#!/usr/bin/env python3
"""Bedussi data logger ("deep metrics mode", docs/AUTOPILOT.md).

Runs next to the hub on an always-on machine. Pairs with the hub once, like
a phone, then streams two things into hourly gzip files, forever:

- the raw feed, `GET /v1/raw`: every rawmem.> NATS message, stored as
  `<data>/raw/night-YYYYmmdd-HH.txt.gz` in the night recorder's line format
  ("HH:MM:SS subject hex", UTC time), so cbordec.py, presence-replay and
  vitals-replay read it unchanged;
- the state stream, `GET /v1/events`: `<data>/state/state-YYYYmmdd-HH.jsonl.gz`,
  one `{"ms": <unix ms>, "state": {...}}` line per event.

File hours are local time (TZ). It resumes the raw feed after the last record
it stored (`<state>/cursor.json`); the hub keeps the last 10 minutes, so a
short drop or a restart loses nothing. Gaps it could not fill are logged to
`<data>/gaps.log`.

Environment:
  BEDUSSI_STATE     state dir (token, pinned cert, cursor), default /state
  BEDUSSI_DATA      data dir, default /data
  BEDUSSI_PAIR_URL  bedussi://pair?... from `bedussi-hub pair` (tools/hub/pair.sh),
                    needed only for the first start; or put it in <state>/pair-url
  BEDUSSI_HUB       hub address, overrides the paired one (if the hub moves)
  BEDUSSI_NAME      device name shown on the hub, default "Bedussi logger"

Health: GET http://<container>:8080/health (BEDUSSI_HEALTH_PORT) answers 200
while a raw record arrived in the last 120 s (BEDUSSI_STALE_SECONDS), else
503, with a JSON body saying why. For Gatus or any HTTP monitor.

Uses only the Python standard library.
"""
import gzip, hashlib, http.client, http.server, json, os, signal, ssl, sys, threading, time
from urllib.parse import parse_qs, urlparse

STATE = os.environ.get("BEDUSSI_STATE", "/state")
DATA = os.environ.get("BEDUSSI_DATA", "/data")
READ_TIMEOUT = 60  # the hub sends a keepalive every 15 s
HEALTH_PORT = int(os.environ.get("BEDUSSI_HEALTH_PORT", "8080"))
STALE_S = int(os.environ.get("BEDUSSI_STALE_SECONDS", "120"))
stop = threading.Event()
# What /health reports; written by the stream threads.
health = {"rawConnected": False, "eventsConnected": False, "lastRawAt": None,
          "lastEventAt": None, "lastError": None, "gaps": 0, "startedAt": time.time()}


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


def open_stream(hub, path):
    host = os.environ.get("BEDUSSI_HUB") or hub["host"]
    c = Pinned(host, hub["port"], hub["fingerprint"], READ_TIMEOUT)
    c.request("GET", path, headers={"Authorization": f"Bearer {hub['token']}"})
    r = c.getresponse()
    if r.status != 200:
        msg = r.read(500)
        c.close()
        raise IOError(f"{path}: {r.status} {msg!r}")
    return c, r


# --- Hourly gzip files ------------------------------------------------------

class Hourly:
    """Appends lines to <dir>/<prefix>-YYYYmmdd-HH<suffix>, a new file each hour."""

    def __init__(self, folder, prefix, suffix):
        self.folder, self.prefix, self.suffix = folder, prefix, suffix
        os.makedirs(folder, exist_ok=True)
        self.out, self.hour, self.bytes = None, None, 0

    def write(self, ms, line):
        h = time.strftime("%Y%m%d-%H", time.localtime(ms / 1000))
        if h != self.hour:
            if self.out:
                self.out.close()
            self.out = gzip.open(os.path.join(self.folder, f"{self.prefix}-{h}{self.suffix}"), "ab")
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


# Seam for autopilot verdicts (docs/AUTOPILOT.md, out of scope here): anything
# that wants each raw record as it arrives appends a callable
# (seq, ms, subject, payload_hex) to RAW_CONSUMERS. They run on the raw
# thread, so keep them quick or hand off to a queue.
RAW_CONSUMERS = []


# --- Raw feed ---------------------------------------------------------------

def run_raw(hub):
    cursor_path = os.path.join(STATE, "cursor.json")
    cur = read_json(cursor_path) or {"epoch": None, "seq": None}
    files = Hourly(os.path.join(DATA, "raw"), "night", ".txt.gz")
    gaps = open(os.path.join(DATA, "gaps.log"), "a")
    count, last_save, last_rate, rate_bytes = 0, time.time(), time.time(), 0
    delay = 1

    def save():
        files.flush()
        write_json(cursor_path, cur)
        write_json(os.path.join(DATA, "status.json"),
                   {"lastRecordMs": cur.get("ms"), "epoch": cur["epoch"], "seq": cur["seq"], "savedAt": time.time()})

    def gap(text):
        health["gaps"] += 1
        gaps.write(f"{time.strftime('%Y-%m-%d %H:%M:%S')} {text}\n")
        gaps.flush()
        log(f"GAP {text}")

    while not stop.is_set():
        q = ""
        if cur["seq"] is not None and cur["epoch"]:
            q = f"?after={cur['seq']}&epoch={cur['epoch']}"
        try:
            c, r = open_stream(hub, "/v1/raw" + q)
            log(f"raw: connected{(' resuming after ' + str(cur['seq'])) if q else ''}")
            health["rawConnected"] = True
            delay = 1
            for raw in r:
                if stop.is_set():
                    break
                line = raw.decode("ascii", "replace").rstrip("\n")
                if line.startswith("# bedussi-raw"):
                    h = dict(kv.split("=", 1) for kv in line.split()[2:])
                    if h.get("gap") == "1":
                        gap(f"raw: hub kept from seq {h['oldest']} (epoch {h['epoch']}); "
                            f"had {cur['seq']} (epoch {cur['epoch']})")
                    elif cur["epoch"] and h["epoch"] != cur["epoch"]:
                        log(f"raw: hub restarted (epoch {cur['epoch']} -> {h['epoch']})")
                    cur["epoch"] = h["epoch"]
                    continue
                if line.startswith("# gap"):
                    gap("raw: " + line[2:])
                    continue
                if not line or line.startswith(":"):
                    continue
                seq, ms, subject, hexp = line.split(" ", 3)
                seq, ms = int(seq), int(ms)
                files.write(ms, f"{time.strftime('%H:%M:%S', time.gmtime(ms / 1000))} {subject} {hexp}\n".encode())
                for f in RAW_CONSUMERS:
                    f(seq, ms, subject, hexp)
                cur["seq"], cur["ms"] = seq, ms
                health["lastRawAt"] = time.time()
                count += 1
                now = time.time()
                if count % 2000 == 0 or now - last_save > 5:
                    save()
                    last_save = now
                if now - last_rate >= 600:
                    mb = (files.bytes - rate_bytes) / 1e6 / ((now - last_rate) / 3600)
                    log(f"raw: {count} records, {mb:.1f} MB/h uncompressed")
                    last_rate, rate_bytes = now, files.bytes
            c.close()
            if not stop.is_set():
                log("raw: hub closed the stream")
        except Exception as e:  # noqa: BLE001 - reconnect on anything
            if stop.is_set():
                break
            log(f"raw: {type(e).__name__}: {e}; retrying in {delay} s")
            health["lastError"] = f"raw: {type(e).__name__}: {e}"[:300]
        health["rawConnected"] = False
        save()
        stop.wait(delay)
        delay = min(delay * 2, 30)
    save()
    files.close()
    log(f"raw: stopped after {count} records")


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
                if line.startswith("data:"):
                    data.append(line[5:].lstrip())
                elif line == "" and data:
                    ms = int(time.time() * 1000)
                    files.write(ms, (f'{{"ms":{ms},"state":' + "\n".join(data) + "}\n").encode())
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
        health["eventsConnected"] = False
        files.flush()
        stop.wait(delay)
        delay = min(delay * 2, 30)
    files.close()


# --- /health for monitoring (Gatus) ------------------------------------------

def health_report():
    now = time.time()
    age = None if health["lastRawAt"] is None else round(now - health["lastRawAt"], 1)
    ok = age is not None and age <= STALE_S
    return ok, {"ok": ok, "lastRecordAgeSeconds": age, "staleAfterSeconds": STALE_S,
                "rawConnected": health["rawConnected"], "eventsConnected": health["eventsConnected"],
                "lastEventAgeSeconds": None if health["lastEventAt"] is None else round(now - health["lastEventAt"], 1),
                "gapsSinceStart": health["gaps"], "lastError": health["lastError"],
                "uptimeSeconds": round(now - health["startedAt"])}


class HealthHandler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path.split("?")[0] not in ("/health", "/"):
            self.send_error(404)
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
    srv = http.server.ThreadingHTTPServer(("", HEALTH_PORT), HealthHandler)
    threading.Thread(target=srv.serve_forever, daemon=True).start()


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
    ev = threading.Thread(target=run_events, args=(hub,), daemon=True)
    ev.start()
    raw = threading.Thread(target=run_raw, args=(hub,), daemon=True)
    raw.start()
    while raw.is_alive():
        raw.join(1)
    ev.join(3)


if __name__ == "__main__":
    main()
