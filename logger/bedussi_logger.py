#!/usr/bin/env python3
"""Bedussi data logger ("deep metrics mode", docs/AUTOPILOT.md).

Runs next to the hub on an always-on machine. Pairs with the hub once, like
a phone, then keeps, forever:

- the raw feed, `GET /v1/raw`: every rawmem.> NATS message, in hourly files
  `<data>/raw/night-YYYYmmddTHHZ.txt.gz` (UTC hours), one
  "<unix ms> <subject> <hex>" line per message, the hub's own timestamp.
  Files from before 2026-12-10 are `night-YYYYmmdd-HH.txt.gz` (local hours)
  with "HH:MM:SS subject hex" lines (UTC seconds); every reader takes both;
- the state stream, `GET /v1/events`: `<data>/state/state-YYYYmmddTHHZ.jsonl.gz`,
  one `{"ms": <unix ms>, "state": {...}}` line per event;
- the hub's derived data, which the hub prunes after 30 days: each local day's
  10 s metrics (`GET /v1/metrics`) in `<data>/hub/metrics-YYYY-MM-DD.json.gz`
  and every closed session (`GET /v1/sessions`) once in `<data>/hub/sessions.jsonl`;
- Eight Sleep's nightly figures, if EIGHT_SLEEP_USERNAME/PASSWORD are set:
  once a day after 10:30 Pacific, the last 3 days into
  `<data>/eightsleep/<user id>/<YYYY-MM-DD>.json` (tools/eightsleep/pull.py).

It resumes the raw feed after the last record it stored (`<state>/cursor.json`);
the hub keeps the last 10 minutes, so a short drop or a restart loses nothing.
Gaps it could not fill are logged to `<data>/gaps.log`. Archives catch up on
missed days at start.

It also runs the sleep detector on the live feed (sleepdetect.py,
docs/AUTOPILOT.md): asleep or awake per side, and when the night's phases
would have switched, into `<data>/sleep/`. Its verdicts go to the hub
(`POST /v1/sleep/verdicts`) about every 30 s. The hub acts on them only for
a profile with "follow sleep" on; otherwise nothing on the bed changes.

Environment:
  BEDUSSI_STATE     state dir (token, pinned cert, cursor), default /state
  BEDUSSI_DATA      data dir, default /data
  BEDUSSI_PAIR_URL  bedussi://pair?... from `bedussi-hub pair` (tools/hub/pair.sh),
                    needed only for the first start; or put it in <state>/pair-url
  BEDUSSI_HUB       hub address, overrides the paired one (if the hub moves)
  BEDUSSI_NAME      device name shown on the hub, default "Bedussi logger"
  TZ                the bed's time zone: metrics days are local days
  EIGHT_SLEEP_USERNAME, EIGHT_SLEEP_PASSWORD   turn the Eight Sleep pull on
  EIGHT_SLEEP_TZ    zone for Eight Sleep days and the pull time, default
                    America/Los_Angeles
  BEDUSSI_SLEEP     0 turns the sleep detector off
  BEDUSSI_SLEEP_VERDICTS  the rule whose verdicts go to the hub (default still-15;
                    baseline-1, still-20, move-only), or off

Health: GET http://<container>:8079/health (BEDUSSI_HEALTH_PORT) answers 200
while a raw record and an events line (state or keepalive) arrived in the last
120 s (BEDUSSI_STALE_SECONDS) and /data has at least 5 GB free
(BEDUSSI_MIN_FREE_GB), else 503; the JSON body says why. It is the only thing
this process serves. The web server (webserver.py, its own process, started
next to this one by run.py) passes it through at :8080/health for Gatus, and
serves the dashboard and the web app.

Uses only the Python standard library.
"""
import gzip, hashlib, http.client, http.server, json, os, signal, ssl, sys, threading, time
from datetime import date, datetime, timedelta
from datetime import time as dtime
from pathlib import Path
from urllib.parse import parse_qs, urlparse
from zoneinfo import ZoneInfo

STATE = os.environ.get("BEDUSSI_STATE", "/state")
DATA = os.environ.get("BEDUSSI_DATA", "/data")
READ_TIMEOUT = 60  # the hub sends a keepalive every 15 s
HEALTH_PORT = int(os.environ.get("BEDUSSI_HEALTH_PORT", "8079"))
STALE_S = int(os.environ.get("BEDUSSI_STALE_SECONDS", "120"))
MIN_FREE_BYTES = int(float(os.environ.get("BEDUSSI_MIN_FREE_GB", "5")) * 1e9)
ARCHIVE_DAYS = 28        # the hub prunes 10 s buckets after 30 days
ARCHIVE_EVERY_S = 600    # how often the daily jobs look for work
ES_TZ = os.environ.get("EIGHT_SLEEP_TZ", "America/Los_Angeles")
ES_AFTER = dtime(10, 30)  # Eight Sleep finalises a night by late morning
ES_DAYS = 3               # re-pulled each day, so processing nights get final figures
stop = threading.Event()
# What /health reports; written by the stream threads.
health = {"rawConnected": False, "eventsConnected": False, "lastRawAt": None,
          "lastEventAt": None, "lastEventsLineAt": None, "lastError": None, "gaps": 0,
          "startedAt": time.time(),
          "hubArchive": {"lastDay": None, "sessions": None, "lastError": None},
          "eightSleep": {"enabled": False, "lastPull": None, "lastError": None}}
shadow = None  # the sleep detector's shadow run (sleepdetect.Shadow), set in main()


def log(msg):
    print(time.strftime("%Y-%m-%d %H:%M:%S"), msg, flush=True)


def write_json(path, obj):
    tmp = path + ".tmp"
    with open(tmp, "w") as f:
        json.dump(obj, f)
        f.flush()
        os.fsync(f.fileno())
    os.replace(tmp, path)


def read_json(path):
    try:
        with open(path) as f:
            return json.load(f)
    except FileNotFoundError:
        return None


# --- Hub connection: pinned self-signed cert, bearer token ------------------

class Pinned(http.client.HTTPSConnection):
    """HTTPS to the hub, trusting only the certificate with this SHA-256."""

    def __init__(self, host, port, fingerprint, timeout):
        ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
        ctx.check_hostname = False
        ctx.verify_mode = ssl.CERT_NONE  # checked by fingerprint below
        super().__init__(host, port, timeout=timeout, context=ctx)
        self.fingerprint = fingerprint.lower()

    def connect(self):
        super().connect()
        der = self.sock.getpeercert(binary_form=True)
        got = hashlib.sha256(der).hexdigest()
        if got != self.fingerprint:
            self.sock.close()
            raise ssl.SSLError(f"hub certificate {got[:16]}… is not the paired one")


def pair():
    """Pairs with BEDUSSI_PAIR_URL once and keeps the token in hub.json."""
    path = os.path.join(STATE, "hub.json")
    hub = read_json(path)
    if hub:
        return hub
    url = os.environ.get("BEDUSSI_PAIR_URL", "")
    url_file = os.path.join(STATE, "pair-url")
    if not url and os.path.exists(url_file):
        url = open(url_file).read().strip()
    if not url:
        sys.exit("not paired: set BEDUSSI_PAIR_URL or write it to <state>/pair-url "
                 "(tools/hub/pair.sh prints one)")
    q = {k: v[0] for k, v in parse_qs(urlparse(url).query).items()}
    host, port, fp, code = q["host"], int(q.get("port", 8790)), q["fp"], q["code"]
    name = os.environ.get("BEDUSSI_NAME", "Bedussi logger")
    c = Pinned(host, port, fp, 20)
    c.request("POST", "/v1/pair", json.dumps({"code": code, "deviceName": name}),
              {"Content-Type": "application/json"})
    r = c.getresponse()
    body = json.loads(r.read() or b"{}")
    if r.status != 200:
        sys.exit(f"pairing failed: {r.status} {body}")
    hub = {"host": host, "port": port, "fingerprint": fp, "token": body["token"], "deviceId": body["deviceId"]}
    write_json(path, hub)
    os.chmod(path, 0o600)
    if os.path.exists(url_file):
        os.remove(url_file)  # used up
    log(f"paired as {body['deviceId']}")
    return hub


def hub_host(hub):
    return os.environ.get("BEDUSSI_HUB") or hub["host"]


def open_stream(hub, path):
    c = Pinned(hub_host(hub), hub["port"], hub["fingerprint"], READ_TIMEOUT)
    c.request("GET", path, headers={"Authorization": f"Bearer {hub['token']}"})
    r = c.getresponse()
    if r.status != 200:
        msg = r.read(500)
        c.close()
        raise IOError(f"{path}: {r.status} {msg!r}")
    return c, r


def get_json(hub, path):
    """One read-only GET to the hub, its JSON body."""
    c, r = open_stream(hub, path)
    try:
        return json.loads(r.read())
    finally:
        c.close()


def hub_request(hub, method, path, body=None, headers=None, timeout=20):
    """One request to the hub: (status, body bytes). For hubadmin.py (webserver.py)."""
    c = Pinned(hub_host(hub), hub["port"], hub["fingerprint"], timeout)
    try:
        h = {"Authorization": f"Bearer {hub['token']}", **(headers or {})}
        if body is not None:
            h["Content-Length"] = str(len(body))
        c.request(method, path, body=body, headers=h)
        r = c.getresponse()
        return r.status, r.read()
    finally:
        c.close()


# --- Hourly gzip files ------------------------------------------------------

def hour_name(prefix, ms, suffix):
    """<prefix>-YYYYmmddTHHZ<suffix>: the UTC hour that holds unix ms."""
    return f"{prefix}-{time.strftime('%Y%m%dT%HZ', time.gmtime(ms / 1000))}{suffix}"


def raw_line(ms, subject, hexp):
    """A raw file line: "<unix ms> <subject> <hex>", ms as the hub stamped it."""
    return f"{ms} {subject} {hexp}\n".encode()


class Hourly:
    """Appends lines to <dir>/<prefix>-YYYYmmddTHHZ<suffix>, a new file each UTC hour."""

    def __init__(self, folder, prefix, suffix):
        self.folder, self.prefix, self.suffix = folder, prefix, suffix
        os.makedirs(folder, exist_ok=True)
        self.out, self.hour, self.bytes = None, None, 0

    def write(self, ms, line):
        h = hour_name(self.prefix, ms, self.suffix)
        if h != self.hour:
            if self.out:
                self.out.close()
            self.out = gzip.open(os.path.join(self.folder, h), "ab")
            self.hour = h
        self.out.write(line)
        self.bytes += len(line)

    def flush(self):
        if self.out:
            self.out.flush()  # a sync-flush: what is written stays readable

    def close(self):
        if self.out:
            self.out.close()
            self.out = None
            self.hour = None


# Anything that wants each raw record as it arrives appends a callable
# (seq, ms, subject, payload_hex) to RAW_CONSUMERS; each state event, a
# callable (ms, json text) to STATE_CONSUMERS. They run on the raw and events
# threads, so they must be quick and must not raise. The sleep detector's
# shadow run (sleepdetect.py, docs/AUTOPILOT.md) is the one user so far.
RAW_CONSUMERS = []
STATE_CONSUMERS = []


# --- Raw feed ---------------------------------------------------------------

def run_raw(hub):
    run_feed(hub, "raw", "/v1/raw", "cursor.json", Hourly(os.path.join(DATA, "raw"), "night", ".txt.gz"),
             RAW_CONSUMERS, main_feed=True)


def run_serial(hub):
    """frank's serial traffic with the STM32s (`GET /v1/serial`), when the hub's
    serial tap is on: <data>/serial/serial-YYYYmmddTHHZ.txt.gz, same line format
    as raw. Outside /health: an old hub (404) or a tap left off is normal."""
    run_feed(hub, "serial", "/v1/serial", "serial-cursor.json",
             Hourly(os.path.join(DATA, "serial"), "serial", ".txt.gz"), [], main_feed=False)


def run_feed(hub, name, path, cursor_file, files, consumers, main_feed):
    cursor_path = os.path.join(STATE, cursor_file)
    cur = read_json(cursor_path) or {"epoch": None, "seq": None}
    gaps = open(os.path.join(DATA, "gaps.log"), "a")
    count, last_save, last_rate, rate_bytes = 0, time.time(), time.time(), 0
    delay = 1

    def save():
        files.flush()
        write_json(cursor_path, cur)
        if main_feed:
            write_json(os.path.join(DATA, "status.json"),
                       {"lastRecordMs": cur.get("ms"), "epoch": cur["epoch"], "seq": cur["seq"], "savedAt": time.time()})

    def gap(text):
        if main_feed:
            health["gaps"] += 1
        gaps.write(f"{time.strftime('%Y-%m-%d %H:%M:%S')} {text}\n")
        gaps.flush()
        log(f"GAP {text}")

    while not stop.is_set():
        q = ""
        if cur["seq"] is not None and cur["epoch"]:
            q = f"?after={cur['seq']}&epoch={cur['epoch']}"
        try:
            c, r = open_stream(hub, path + q)
            log(f"{name}: connected{(' resuming after ' + str(cur['seq'])) if q else ''}")
            if main_feed:
                health["rawConnected"] = True
            delay = 1
            for raw in r:
                if stop.is_set():
                    break
                line = raw.decode("ascii", "replace").rstrip("\n")
                if line.startswith("# bedussi-raw"):
                    h = dict(kv.split("=", 1) for kv in line.split()[2:])
                    if h.get("gap") == "1":
                        gap(f"{name}: hub kept from seq {h['oldest']} (epoch {h['epoch']}); "
                            f"had {cur['seq']} (epoch {cur['epoch']})")
                    elif cur["epoch"] and h["epoch"] != cur["epoch"]:
                        log(f"{name}: hub restarted (epoch {cur['epoch']} -> {h['epoch']})")
                    cur["epoch"] = h["epoch"]
                    continue
                if line.startswith("# gap"):
                    gap(f"{name}: " + line[2:])
                    continue
                if not line or line.startswith(":"):
                    continue
                seq, ms, subject, hexp = line.split(" ", 3)
                seq, ms = int(seq), int(ms)
                files.write(ms, raw_line(ms, subject, hexp))
                for f in consumers:
                    f(seq, ms, subject, hexp)
                cur["seq"], cur["ms"] = seq, ms
                if main_feed:
                    health["lastRawAt"] = time.time()
                count += 1
                now = time.time()
                if count % 2000 == 0 or now - last_save > 5:
                    save()
                    last_save = now
                if now - last_rate >= 600:
                    mb = (files.bytes - rate_bytes) / 1e6 / ((now - last_rate) / 3600)
                    log(f"{name}: {count} records, {mb:.1f} MB/h uncompressed")
                    last_rate, rate_bytes = now, files.bytes
            c.close()
            if not stop.is_set():
                log(f"{name}: hub closed the stream")
        except Exception as e:  # noqa: BLE001 - reconnect on anything
            if stop.is_set():
                break
            if not main_feed and " 404 " in f" {e} ":
                # A hub without the serial tap: look again in 10 minutes, quietly.
                delay = 600
            else:
                log(f"{name}: {type(e).__name__}: {e}; retrying in {delay} s")
            if main_feed:
                health["lastError"] = f"{name}: {type(e).__name__}: {e}"[:300]
        if main_feed:
            health["rawConnected"] = False
        save()
        stop.wait(delay)
        delay = min(delay * 2, 30) if delay < 600 else 600
    save()
    files.close()
    log(f"{name}: stopped after {count} records")


# --- State stream (/v1/events) ----------------------------------------------

def run_events(hub):
    files = Hourly(os.path.join(DATA, "state"), "state", ".jsonl.gz")
    delay = 1
    while not stop.is_set():
        try:
            c, r = open_stream(hub, "/v1/events")
            log("events: connected")
            health["eventsConnected"] = True
            delay = 1
            data, n = [], 0
            for raw in r:
                if stop.is_set():
                    break
                line = raw.decode("utf-8", "replace").rstrip("\r\n")
                health["lastEventsLineAt"] = time.time()  # keepalives too: the stream is alive
                if line.startswith("data:"):
                    data.append(line[5:].lstrip())
                elif line == "" and data:
                    ms = int(time.time() * 1000)
                    text = "\n".join(data)
                    files.write(ms, (f'{{"ms":{ms},"state":' + text + "}\n").encode())
                    for f in STATE_CONSUMERS:
                        f(ms, text)
                    data = []
                    health["lastEventAt"] = time.time()
                    n += 1
                    if n % 30 == 0:
                        files.flush()
            c.close()
        except Exception as e:  # noqa: BLE001
            if stop.is_set():
                break
            log(f"events: {type(e).__name__}: {e}; retrying in {delay} s")
            health["lastError"] = f"events: {type(e).__name__}: {e}"[:300]
        health["eventsConnected"] = False
        files.flush()
        stop.wait(delay)
        delay = min(delay * 2, 30)
    files.close()


# --- Daily archives: the hub's derived data, Eight Sleep --------------------

def write_gz_json(path, obj):
    tmp = path + ".tmp"
    with gzip.open(tmp, "wt") as f:
        json.dump(obj, f, separators=(",", ":"))
    os.replace(tmp, path)


def local_day_bounds(day):
    """[start, end) of a local calendar day (TZ) in unix ms; 23 or 25 h on DST days."""
    start = datetime.combine(day, dtime.min).astimezone()
    end = datetime.combine(day + timedelta(days=1), dtime.min).astimezone()
    return int(start.timestamp() * 1000), int(end.timestamp() * 1000)


def days_to_archive(folder, now_s):
    """Local days, oldest first, that ended at least an hour ago, are still on the
    hub (the last ARCHIVE_DAYS) and have no metrics file yet."""
    today = datetime.fromtimestamp(now_s).date()
    out = []
    for back in range(ARCHIVE_DAYS, 0, -1):
        day = today - timedelta(days=back)
        _, end = local_day_bounds(day)
        if now_s * 1000 < end + 3_600_000:
            continue  # the hub may still be filling its last buckets
        if not os.path.exists(os.path.join(folder, f"metrics-{day.isoformat()}.json.gz")):
            out.append(day)
    return out


def archive_metrics(get, folder, now_s):
    """Saves each missing day's /v1/metrics. Returns the days written."""
    os.makedirs(folder, exist_ok=True)
    done = []
    for day in days_to_archive(folder, now_s):
        start, end = local_day_bounds(day)
        body = get(f"/v1/metrics?fromMs={start}&toMs={end}")
        write_gz_json(os.path.join(folder, f"metrics-{day.isoformat()}.json.gz"),
                      {"day": day.isoformat(), "timeZone": os.environ.get("TZ", "UTC"),
                       "fromMs": start, "toMs": end, "archivedMs": int(now_s * 1000), "metrics": body})
        done.append(day)
    return done


def archive_sessions(get, folder):
    """Appends closed sessions not yet in sessions.jsonl (by id), oldest first.
    Returns how many it added."""
    os.makedirs(folder, exist_ok=True)
    path = os.path.join(folder, "sessions.jsonl")
    seen = set()
    if os.path.exists(path):
        with open(path) as f:
            for line in f:
                try:
                    seen.add(json.loads(line)["id"])
                except (ValueError, KeyError, TypeError):
                    pass  # a torn last line from a hard kill; the session comes again
    sessions = get("/v1/sessions?limit=1000").get("sessions", [])
    new = sorted((x for x in sessions if x.get("id") is not None and x["id"] not in seen),
                 key=lambda x: (x.get("inMs") or 0, x["id"]))
    if new:
        with open(path, "a") as f:
            for x in new:
                f.write(json.dumps(x, separators=(",", ":")) + "\n")
            f.flush()
            os.fsync(f.fileno())
    return len(new)


def eightsleep_module():
    """tools/eightsleep/pull.py: /app/eightsleep_pull.py in the image, the repo copy otherwise."""
    try:
        import eightsleep_pull
        return eightsleep_pull
    except ImportError:
        here = os.path.dirname(os.path.abspath(__file__))
        sys.path.insert(0, os.path.join(here, "..", "tools", "eightsleep"))
        import pull
        return pull


def eightsleep_range(last_pull, now_s, tz=ES_TZ):
    """(from, to) days to pull now, or None. Once a day after ES_AFTER in tz:
    the last ES_DAYS days, reaching back to cover days missed since last_pull."""
    now = datetime.fromtimestamp(now_s, ZoneInfo(tz))
    today = now.date()
    if now.time() < ES_AFTER or last_pull == today.isoformat():
        return None
    start = today - timedelta(days=ES_DAYS - 1)
    if last_pull:
        start = min(start, date.fromisoformat(last_pull))  # its night may have been processing
    return max(start, today - timedelta(days=30)), today


def run_daily(hub):
    """Every ARCHIVE_EVERY_S: archive what the hub will prune, pull Eight Sleep."""
    folder = os.path.join(DATA, "hub")
    es_state = os.path.join(STATE, "eightsleep.json")
    es = None
    try:
        es = eightsleep_module()
    except ImportError as e:
        log(f"eightsleep: pull.py not found ({e}); pull off")
    es_on = bool(es and es.credentials())
    health["eightSleep"]["enabled"] = es_on
    if es and not es_on:
        log("eightsleep: no credentials; pull off")
    es_retry_at = 0
    while not stop.is_set():
        a = health["hubArchive"]
        try:
            days = archive_metrics(lambda p: get_json(hub, p), folder, time.time())
            if days:
                a["lastDay"] = days[-1].isoformat()
                log(f"hub archive: metrics for {', '.join(d.isoformat() for d in days)}")
            n = archive_sessions(lambda p: get_json(hub, p), folder)
            a["sessions"] = time.time()
            if n:
                log(f"hub archive: {n} new sessions")
            a["lastError"] = None
        except Exception as e:  # noqa: BLE001 - the hub may be down; next round tries again
            a["lastError"] = f"{type(e).__name__}: {e}"[:300]
            log(f"hub archive: {a['lastError']}")
        if es_on and time.time() >= es_retry_at:
            st = read_json(es_state) or {}
            span = eightsleep_range(st.get("lastPull"), time.time())
            if span:
                try:
                    saved, _ = es.pull(span[0], span[1], ES_TZ, Path(DATA, "eightsleep"))
                    st["lastPull"] = span[1].isoformat()
                    write_json(es_state, st)
                    health["eightSleep"].update(lastPull=st["lastPull"], lastError=None)
                    log(f"eightsleep: {saved} days from {span[0]} to {span[1]}")
                except Exception as e:  # noqa: BLE001 - PullError, or anything else: retry in an hour
                    health["eightSleep"]["lastError"] = f"{type(e).__name__}: {e}"[:300]
                    log(f"eightsleep: {health['eightSleep']['lastError']}; retrying in 1 h")
                    es_retry_at = time.time() + 3600
        stop.wait(ARCHIVE_EVERY_S)


# --- /health for monitoring (Gatus) ------------------------------------------

def free_bytes(path=None):
    st = os.statvfs(path or DATA)
    return st.f_bavail * st.f_frsize


def health_report(now=None, free=None):
    now = time.time() if now is None else now
    free = free_bytes() if free is None else free

    def age(key):
        return None if health[key] is None else round(now - health[key], 1)

    raw_age, ev_age = age("lastRawAt"), age("lastEventsLineAt")
    problems = []
    if raw_age is None or raw_age > STALE_S:
        problems.append("raw feed stale")
    if ev_age is None or ev_age > STALE_S:
        problems.append("events stream stale")
    if free < MIN_FREE_BYTES:
        problems.append("disk low")
    ok = not problems
    return ok, {"ok": ok, "problems": problems,
                "lastRecordAgeSeconds": raw_age, "eventsLineAgeSeconds": ev_age,
                "lastEventAgeSeconds": age("lastEventAt"), "staleAfterSeconds": STALE_S,
                "rawConnected": health["rawConnected"], "eventsConnected": health["eventsConnected"],
                "freeBytes": free, "minFreeBytes": MIN_FREE_BYTES,
                "gapsSinceStart": health["gaps"], "lastError": health["lastError"],
                "hubArchive": health["hubArchive"], "eightSleep": health["eightSleep"],
                "sleepShadow": ({**shadow.health(now), "verdicts": {
                    "rule": VERDICT_RULE, "posted": verdict_status["posted"], "lastError": verdict_status["lastError"],
                    "lastPostAgeSeconds": None if verdict_status["lastPostAt"] is None
                    else round(now - verdict_status["lastPostAt"], 1)}}
                                if shadow else {"enabled": False}),
                "uptimeSeconds": round(now - health["startedAt"])}


class HealthHandler(http.server.BaseHTTPRequestHandler):
    """/health for monitoring, and nothing else: the web lives in webserver.py."""

    def do_GET(self):
        if self.path.split("?")[0] != "/health":
            data = b'{"error":"not found"}'
            self.send_response(404)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)
            return
        ok, body = health_report()
        data = json.dumps(body).encode()
        self.send_response(200 if ok else 503)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *_):
        pass


def serve_health():
    """/health on HEALTH_PORT."""
    srv = http.server.ThreadingHTTPServer(("", HEALTH_PORT), HealthHandler)
    srv.daemon_threads = True
    threading.Thread(target=srv.serve_forever, daemon=True).start()


VERDICT_RULE = os.environ.get("BEDUSSI_SLEEP_VERDICTS", "still-15")  # "off": post nothing
VERDICT_EVERY_S = 10
verdict_status = {"rule": VERDICT_RULE, "posted": 0, "lastPostAt": None, "lastError": None}


def post_verdicts(hub, request=None):
    """Posts the detector's new verdicts, if any. True when the hub took them."""
    vs = shadow.take_verdicts(VERDICT_RULE) if shadow else []
    if not vs:
        return False
    body = json.dumps({"detector": VERDICT_RULE, "verdicts": vs}).encode()
    try:
        status, data = (request or hub_request)(hub, "POST", "/v1/sleep/verdicts", body,
                                                {"Content-Type": "application/json"}, 10)
        err = None if status == 200 else f"hub answered {status}" + (
            " (a hub from before follow sleep)" if status == 404 else f": {data[:120]!r}")
    except (OSError, http.client.HTTPException) as e:
        err = f"{type(e).__name__}: {e}"
    if err != verdict_status["lastError"]:
        log(f"sleep: verdicts ({VERDICT_RULE}): {err or 'the hub takes them'}")
    verdict_status["lastError"] = err
    if err is None:
        verdict_status["posted"] += len(vs)
        verdict_status["lastPostAt"] = time.time()
    return err is None


def run_verdicts(hub):
    """Tells the hub asleep or awake per side as the detector's epochs finish."""
    while not stop.is_set():
        try:
            post_verdicts(hub)
        except Exception as e:  # noqa: BLE001 - never stop over a verdict
            log(f"sleep: verdicts: {type(e).__name__}: {e}")
        stop.wait(VERDICT_EVERY_S)


def sleepdetect_rule_names():
    import sleepdetect
    return [sleepdetect.DETECTOR, *sleepdetect.VARIANTS]


def start_shadow():
    """Starts the sleep detector's shadow run: tonight's files first (a restart
    in the night keeps the onset), then the live feed. The files are replayed
    in a thread (about a minute for a full night) while the feeds start, so
    recording and /health do not wait for it; the detector holds the live
    records meanwhile and takes them when the replay is done. It writes
    <data>/sleep/ and log lines only. A fault here never stops the recording.
    Returns the catch-up thread (None when the detector is off)."""
    global shadow
    if os.environ.get("BEDUSSI_SLEEP", "1") == "0":
        log("sleep: shadow run off (BEDUSSI_SLEEP=0)")
        return None
    try:
        import sleepdetect
        sh = sleepdetect.Shadow(DATA, log)
        sh.hold()
        RAW_CONSUMERS.append(sh.on_raw)
        STATE_CONSUMERS.append(sh.on_state)
        shadow = sh
        t = threading.Thread(target=sleepdetect.catch_up, args=(sh,), daemon=True, name="sleep-catch-up")
        t.start()
        log(f"sleep: detector on ({sleepdetect.DETECTOR} and {len(sleepdetect.VARIANTS)} variants), "
            "catching up on tonight's files")
        return t
    except Exception as e:  # noqa: BLE001
        log(f"sleep: shadow run not started: {type(e).__name__}: {e}")
        return None


def main():
    os.makedirs(STATE, exist_ok=True)
    os.makedirs(DATA, exist_ok=True)
    hub = pair()

    def on_term(*_):
        stop.set()  # the threads see it at the next line (data or keepalive) and save
    signal.signal(signal.SIGTERM, on_term)
    signal.signal(signal.SIGINT, on_term)

    serve_health()
    log(f"logging hub {os.environ.get('BEDUSSI_HUB') or hub['host']}:{hub['port']} to {DATA}")
    start_shadow()
    ev = threading.Thread(target=run_events, args=(hub,), daemon=True)
    ev.start()
    raw = threading.Thread(target=run_raw, args=(hub,), daemon=True)
    raw.start()
    if os.environ.get("BEDUSSI_SERIAL", "1") != "0":
        threading.Thread(target=run_serial, args=(hub,), daemon=True).start()
    threading.Thread(target=run_daily, args=(hub,), daemon=True).start()
    if shadow and VERDICT_RULE != "off":
        if VERDICT_RULE not in sleepdetect_rule_names():
            log(f"sleep: BEDUSSI_SLEEP_VERDICTS={VERDICT_RULE!r} is not a rule {sleepdetect_rule_names()}; posting nothing")
        else:
            threading.Thread(target=run_verdicts, args=(hub,), daemon=True).start()
            log(f"sleep: posting {VERDICT_RULE} verdicts to the hub")
    while raw.is_alive():
        raw.join(1)
    ev.join(3)
    if shadow and not shadow.catching:  # half a replay must not replace tonight's saved file
        shadow.save()


if __name__ == "__main__":
    main()
