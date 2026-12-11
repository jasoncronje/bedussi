"""The logger's data API (read-only but for hubadmin.py).

Served by the logger's web server (webserver.py, port 8080, behind the web
session when a password is set) for the web app's Nights, Recording and Hub
pages (expo/src/web/loggerApi.ts):

  /api/status             recording state, data rates, disk, gaps, daily jobs
  /api/nights             one row per night, and the sleep detector's tally
                          against Eight Sleep (`sleepShadow`)
  /api/night/<day>        a night's summary: in-bed times, coverage, charts,
                          and `sleep`: the detector's shadow verdict and its
                          onset and wake error against Eight Sleep
  /files/raw/<name>       download a raw hour file
  /files/state/<name>     download a state hour file
  /api/hub, /api/hub/...  hub diagnostics and updates (hubadmin.py; the only
                          part that writes to the hub, behind an admin token)

Nights are keyed by the evening's local date (TZ): the night of 2026-12-09 owns
the files from 12:00 on the 9th to 12:00 on the 10th, and its charts run from
18:00 to 12:00. Summaries are worked out from the files the logger writes and
cached as <data>/summary/<day>.json; each hour file's digest is cached under
<data>/summary/hours/ once the hour is over, so tonight's summary only
re-reads the current hour. Nothing here writes outside <data>/summary, and
nothing talks to the hub except, for a night whose metrics are not archived
yet, one read-only GET /v1/metrics.

Standard library only.
"""
import gzip, hashlib, json, os, re, threading, time
import hubadmin
import sleepdetect
from datetime import date, datetime, timedelta, timezone

SUMMARY_VERSION = 3
BIN_S = 30                 # chart resolution
CHART_FROM_H = 18          # charts run 18:00 -> 12:00 local
SPLIT_H = 12               # a night owns the files from noon to noon
LIVE_TTL_S = 600           # a summary that used live hub data is rebuilt after this
HOUR_SETTLE_S = 600        # an hour file is final this long after its hour ended

RAW_NEW = re.compile(r"^night-(\d{8})T(\d{2})Z\.txt\.gz$")
RAW_OLD = re.compile(r"^night-(\d{8})-(\d{2})\.txt\.gz$")
STATE_NEW = re.compile(r"^state-(\d{8})T(\d{2})Z\.jsonl\.gz$")
STATE_OLD = re.compile(r"^state-(\d{8})-(\d{2})\.jsonl\.gz$")
DAY_RE = re.compile(r"^\d{4}-\d{2}-\d{2}$")
FILE_NAME_RE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,127}$")
SIDES = ("left", "right")

# Set by the logger at start (configure()).
cfg = {"data": "/data", "status": None, "hub_get": None}
_build_lock = threading.Lock()
_heads = {}  # day -> (signature, head) for the nights list
wake_builder = threading.Event()


def configure(data, status=None, hub_get=None):
    cfg.update(data=data, status=status, hub_get=hub_get)


# --- Time ---------------------------------------------------------------------

def local_ms(day, hour):
    """Unix ms of local (TZ) `hour`:00 on `day`."""
    return int(datetime(day.year, day.month, day.day, hour).astimezone().timestamp() * 1000)


def night_of(ms):
    """The night (evening's local date) that owns unix ms."""
    dt = datetime.fromtimestamp(ms / 1000)
    d = dt.date()
    return d - timedelta(days=1) if dt.hour < SPLIT_H else d


def own_bounds(day):
    return local_ms(day, SPLIT_H), local_ms(day + timedelta(days=1), SPLIT_H)


def chart_bounds(day):
    return local_ms(day, CHART_FROM_H), local_ms(day + timedelta(days=1), SPLIT_H)


# --- Files --------------------------------------------------------------------

def file_hour(name):
    """(kind, hour start unix ms, format) for a raw or state hour file name, else None.
    New names are UTC hours, old ones local hours."""
    for kind, new, old in (("raw", RAW_NEW, RAW_OLD), ("state", STATE_NEW, STATE_OLD)):
        m = new.match(name)
        if m:
            dt = datetime.strptime(m[1] + m[2], "%Y%m%d%H").replace(tzinfo=timezone.utc)
            return kind, int(dt.timestamp() * 1000), "new"
        m = old.match(name)
        if m:
            dt = datetime.strptime(m[1] + m[2], "%Y%m%d%H").astimezone()
            return kind, int(dt.timestamp() * 1000), "old"
    return None


def hour_files(data):
    """Every raw and state hour file: dicts with kind, name, path, startMs, bytes, mtime."""
    out = []
    for kind in ("raw", "state"):
        folder = os.path.join(data, kind)
        try:
            names = os.listdir(folder)
        except FileNotFoundError:
            continue
        for name in names:
            h = file_hour(name)
            if not h or h[0] != kind:
                continue
            path = os.path.join(folder, name)
            try:
                st = os.stat(path)
            except FileNotFoundError:
                continue
            out.append({"kind": kind, "name": name, "path": path, "startMs": h[1], "fmt": h[2],
                        "bytes": st.st_size, "mtime": st.st_mtime})
    out.sort(key=lambda f: (f["startMs"], f["kind"]))
    return out


def nights_files(data):
    """{night date: [hour files]}"""
    by = {}
    for f in hour_files(data):
        by.setdefault(night_of(f["startMs"]), []).append(f)
    return by


def safe_data_file(data, kind, name):
    """The path of <data>/<kind>/<name> if it is an existing raw/state hour file
    inside the data dir, else None. No other file can be served."""
    if kind not in ("raw", "state") or not FILE_NAME_RE.match(name or ""):
        return None
    h = file_hour(name)
    if not h or h[0] != kind:
        return None
    root = os.path.realpath(data)
    path = os.path.realpath(os.path.join(root, kind, name))
    if os.path.dirname(path) != os.path.join(root, kind) or not os.path.isfile(path):
        return None
    return path


def read_gz_lines(path):
    """Lines of a gzip file, stopping quietly at a torn end (a file being written)."""
    try:
        with gzip.open(path, "rt", encoding="utf-8", errors="replace") as f:
            for line in f:
                yield line
    except (EOFError, OSError, gzip.BadGzipFile):
        return


# --- Hour digests ---------------------------------------------------------------

def raw_line_ms(line, start_ms, fmt):
    """Unix ms of a raw file line. New lines start with ms; old ones with the
    logger's UTC HH:MM:SS, dated from the file's hour."""
    head = line.split(" ", 1)[0]
    if fmt == "new":
        return int(head)
    hh, mm, ss = head.split(":")
    day0 = start_ms - start_ms % 86_400_000
    ms = day0 + (int(hh) * 3600 + int(mm) * 60 + int(ss)) * 1000
    if ms < start_ms - 3_600_000:
        ms += 86_400_000
    elif ms > start_ms + 7_200_000:
        ms -= 86_400_000
    return ms


def digest_raw(f):
    """Records per minute: {"perMinute": {"<unix minute>": n}, "records": n}."""
    per = {}
    n = 0
    for line in read_gz_lines(f["path"]):
        try:
            ms = raw_line_ms(line, f["startMs"], f["fmt"])
        except (ValueError, IndexError):
            continue
        k = ms // 60_000
        per[k] = per.get(k, 0) + 1
        n += 1
    return {"perMinute": {str(k): v for k, v in per.items()}, "records": n}


def _get(d, *keys):
    for k in keys:
        if not isinstance(d, dict):
            return None
        d = d.get(k)
    return d


def _num(v):
    return v if isinstance(v, (int, float)) and not isinstance(v, bool) else None


# Numbers charted from each state line, averaged into BIN_S bins.
STATE_FIELDS = []
for _s in SIDES:
    STATE_FIELDS += [(f"{_s}.presenceCenter", (_s, "presence", "center")),
                     (f"{_s}.presenceInner", (_s, "presence", "inner")),
                     (f"{_s}.bedC", (_s, "bedC", "center")),
                     (f"{_s}.targetLevel", (_s, "targetLevel")),
                     (f"{_s}.currentLevel", (_s, "currentLevel")),
                     (f"{_s}.waterC", (_s, "waterC"))]
STATE_FIELDS.append(("roomC", ("room", "ambientC")))


def state_flags(s):
    """The values whose changes the night page marks."""
    out = {}
    for i, side in enumerate(SIDES):
        out[f"in.{side}"] = _get(s, "presence", side, "state")
        out[f"on.{side}"] = _get(s, side, "isOn")
        ring = _get(s, "alarmRingingUntilMs")
        out[f"alarm.{side}"] = bool(ring[i]) if isinstance(ring, list) and len(ring) > i else None
    prof = s.get("profiles")
    out["profiles"] = None if prof is None else hashlib.sha1(
        json.dumps(prof, sort_keys=True).encode()).hexdigest()[:12]
    out["mode"] = _get(s, "hub", "mode")
    return out


def digest_state(f):
    """30 s bins of the charted numbers, and every change of state_flags():
    {"bins": {"<unix bin>": {field: [sum, n]}}, "first": {...}, "firstMs",
     "changes": [[ms, key, value]], "lines": n}"""
    bins, changes, first, first_ms, prev = {}, [], None, None, None
    n = 0
    for line in read_gz_lines(f["path"]):
        try:
            d = json.loads(line)
            ms, s = int(d["ms"]), d["state"]
        except (ValueError, KeyError, TypeError):
            continue
        n += 1
        b = bins.setdefault(str(ms // (BIN_S * 1000)), {})
        for name, path in STATE_FIELDS:
            v = _num(_get(s, *path))
            if v is not None:
                acc = b.setdefault(name, [0.0, 0])
                acc[0] += v
                acc[1] += 1
        flags = state_flags(s)
        if prev is None:
            first, first_ms, prev = flags, ms, dict(flags)
        else:
            for k, v in flags.items():
                if v is None:
                    continue  # missing from this line: keep the last known value
                if v != prev.get(k):
                    changes.append([ms, k, v])
                    prev[k] = v
    return {"bins": bins, "first": first, "firstMs": first_ms, "changes": changes, "lines": n}


def hour_digest(data, f, now=None):
    """The digest of an hour file, cached once the hour is over and the file settled."""
    now = time.time() if now is None else now
    cache_dir = os.path.join(data, "summary", "hours")
    cache = os.path.join(cache_dir, f["name"] + ".json")
    key = [f["bytes"], int(f["mtime"])]
    try:
        with open(cache) as fh:
            c = json.load(fh)
        if c.get("v") == SUMMARY_VERSION and c.get("key") == key:
            return c["digest"]
    except (FileNotFoundError, ValueError):
        pass
    digest = digest_raw(f) if f["kind"] == "raw" else digest_state(f)
    hour_over = now * 1000 > f["startMs"] + 3_600_000
    if hour_over and now - f["mtime"] > HOUR_SETTLE_S:
        os.makedirs(cache_dir, exist_ok=True)
        _write_json(cache, {"v": SUMMARY_VERSION, "key": key, "digest": digest})
    return digest


def _write_json(path, obj):
    tmp = f"{path}.{os.getpid()}.{threading.get_ident()}.tmp"
    with open(tmp, "w") as fh:
        json.dump(obj, fh, separators=(",", ":"))
    os.replace(tmp, path)


# --- Other sources ----------------------------------------------------------------

def metrics_days(day):
    return [day, day + timedelta(days=1)]


def load_metrics(data, day, now, hub_get):
    """Hub 10 s points for the night's chart window, and where they came from
    ("archive", "hub" or None). Archived days first; a day not archived yet
    (the logger writes a day an hour after it ends) comes live from the hub."""
    lo, hi = chart_bounds(day)
    points, sources = [], set()
    for d in metrics_days(day):
        path = os.path.join(data, "hub", f"metrics-{d.isoformat()}.json.gz")
        try:
            with gzip.open(path, "rt") as fh:
                pts = json.load(fh)["metrics"].get("points", [])
            sources.add("archive")
            points += pts
            continue
        except (FileNotFoundError, EOFError, OSError, ValueError, KeyError, AttributeError):
            pass
        d_lo = max(lo, local_ms(d, 0))
        d_hi = min(hi, local_ms(d + timedelta(days=1), 0), int(now * 1000))
        if hub_get and d_lo < d_hi and now * 1000 - d_lo < 28 * 86_400_000:
            try:
                pts = hub_get(f"/v1/metrics?fromMs={d_lo}&toMs={d_hi}").get("points", [])
                sources.add("hub")
                points += pts
            except Exception:  # noqa: BLE001 - the hub may be down; the page says what's missing
                pass
    pts = [p for p in points if isinstance(p, dict) and lo <= (p.get("startMs") or 0) < hi]
    src = "hub" if "hub" in sources else ("archive" if sources else None)
    return pts, src


def es_ms(iso):
    return int(datetime.fromisoformat(iso.replace("Z", "+00:00")).timestamp() * 1000)


def load_eightsleep(data, day):
    """Eight Sleep's figures for the night: its file is named by the wake date.
    [{"side", "score", "sleepSeconds", "presenceStartMs", "presenceEndMs", "series"}]"""
    folder = os.path.join(data, "eightsleep")
    wake = (day + timedelta(days=1)).isoformat()
    out = []
    try:
        users = sorted(os.listdir(folder))
    except FileNotFoundError:
        return out
    for user in users:
        path = os.path.join(folder, user, f"{wake}.json")
        try:
            with open(path) as fh:
                d = json.load(fh)
        except (FileNotFoundError, NotADirectoryError, ValueError):
            continue
        for s in d.get("sessions") or []:
            ts = s.get("timeseries") or {}
            series = {}
            for key in ("heartRate", "nemeanRespiratoryRate", "rmssd"):
                pts = []
                for p in ts.get(key) or []:
                    try:
                        pts.append([es_ms(p[0]), float(p[1])])
                    except (ValueError, TypeError, IndexError):
                        pass
                series[key] = pts
            entry = {"side": _get(s, "device", "side"), "series": series}
            try:
                entry["presenceStartMs"] = es_ms(s["presenceStart"])
                entry["presenceEndMs"] = es_ms(s["presenceEnd"])
            except (KeyError, ValueError, TypeError, AttributeError):
                pass
            entry["score"] = d.get("score")
            entry["sleepSeconds"] = _get(s, "stageSummary", "sleepDuration")
            out.append(entry)
    return out


def load_sessions(data, day):
    """Archived hub sessions that start in the night's noon-to-noon window."""
    lo, hi = own_bounds(day)
    out = []
    try:
        with open(os.path.join(data, "hub", "sessions.jsonl")) as fh:
            for line in fh:
                try:
                    s = json.loads(line)
                except ValueError:
                    continue
                if isinstance(s, dict) and lo <= (s.get("inMs") or 0) < hi:
                    out.append(s)
    except FileNotFoundError:
        pass
    return out


def gaps_log_lines(data, lo_ms=None, hi_ms=None, last=None):
    """gaps.log lines ("YYYY-mm-dd HH:MM:SS text", local time), optionally only
    those in [lo, hi), or only the last `last`."""
    out = []
    try:
        with open(os.path.join(data, "gaps.log")) as fh:
            for line in fh:
                line = line.rstrip("\n")
                try:
                    ms = int(datetime.strptime(line[:19], "%Y-%m-%d %H:%M:%S").timestamp() * 1000)
                except ValueError:
                    continue
                if lo_ms is not None and not lo_ms <= ms < hi_ms:
                    continue
                out.append({"ms": ms, "text": line[20:]})
    except FileNotFoundError:
        pass
    return out[-last:] if last else out


# --- A night's summary ------------------------------------------------------------

def _signature(data, day, files):
    """What the summary was built from: changes when any input changes."""
    parts = [[f["name"], f["bytes"], int(f["mtime"])] for f in files]
    paths = [os.path.join(data, "hub", f"metrics-{d.isoformat()}.json.gz") for d in metrics_days(day)]
    paths.append(os.path.join(data, "hub", "sessions.jsonl"))
    paths.append(os.path.join(data, "gaps.log"))
    paths.append(os.path.join(data, "sleep", f"{day.isoformat()}.json"))
    es = os.path.join(data, "eightsleep")
    try:
        paths += [os.path.join(es, u, f"{(day + timedelta(days=1)).isoformat()}.json") for u in sorted(os.listdir(es))]
    except FileNotFoundError:
        pass
    for p in paths:
        try:
            st = os.stat(p)
            parts.append([os.path.relpath(p, data), st.st_size, int(st.st_mtime)])
        except (FileNotFoundError, NotADirectoryError):
            pass
    return hashlib.sha1(json.dumps([SUMMARY_VERSION, parts]).encode()).hexdigest()


def stretches_from_changes(first, first_ms, changes, lo, hi, side):
    """In-bed [start, end] stretches of one side from presence state changes, clipped to [lo, hi)."""
    out, start = [], None
    key = f"in.{side}"
    events = ([[first_ms, key, first.get(key)]] if first else []) + [c for c in changes if c[1] == key]
    for ms, _, v in events:
        if v == "in" and start is None:
            start = ms
        elif v != "in" and start is not None:
            out.append([start, ms])
            start = None
    if start is not None:
        out.append([start, None])
    clipped = []
    for a, b in out:
        b = hi if b is None else b
        a, b = max(a, lo), min(b, hi)
        if b > a:
            clipped.append([a, b])
    return clipped


def merge_markers(markers, within_ms=120_000):
    """One mark for the same thing on both sides ("Alarm left" and "Alarm
    right" a moment apart: "Alarm, both sides"), and none repeated within
    `within_ms`."""
    out = []
    for ms, text in sorted(markers):
        both = None
        for side, other in (("left", "right"), ("right", "left")):
            if f" {side}" in text:
                both = text.replace(f" {side}", f" {other}")
        merged = False
        for m in reversed(out):
            if ms - m[0] > within_ms:
                break
            if m[1] == text or m[1].replace(",", "") == text.replace(" left", "").replace(" right", "") + " both sides":
                merged = True
                break
            if both and m[1] == both:
                m[1] = text.replace(" left", "").replace(" right", "") + ", both sides"
                merged = True
                break
        if not merged:
            out.append([ms, text])
    return out


def build_summary(data, day, now=None, hub_get=None):
    """Works out a night's summary from the files (see the module doc)."""
    now = time.time() if now is None else now
    files = nights_files(data).get(day, [])
    lo, hi = chart_bounds(day)
    own_lo, own_hi = own_bounds(day)
    now_ms = int(now * 1000)
    n_bins = (hi - lo) // (BIN_S * 1000)

    # Raw coverage: records per minute, over the chart window up to now.
    per_min = {}
    records = 0
    for f in files:
        if f["kind"] == "raw":
            d = hour_digest(data, f, now)
            records += d["records"]
            for k, v in d["perMinute"].items():
                per_min[int(k)] = per_min.get(int(k), 0) + v
    m_lo, m_hi = lo // 60_000, min(hi, now_ms) // 60_000
    minutes = max(0, m_hi - m_lo)
    covered = sum(1 for m in range(m_lo, m_hi) if per_min.get(m))
    gaps, run = [], None
    for m in range(m_lo, m_hi):
        if per_min.get(m):
            if run is not None:
                gaps.append([run * 60_000, m * 60_000])
                run = None
        elif run is None:
            run = m
    if run is not None:
        gaps.append([run * 60_000, m_hi * 60_000])

    # State: bins and changes, merged across hours in order.
    bins, changes, first, first_ms, prev = {}, [], None, None, None
    for f in files:
        if f["kind"] != "state":
            continue
        d = hour_digest(data, f, now)
        for k, fields in d["bins"].items():
            b = bins.setdefault(int(k), {})
            for name, (s, n) in fields.items():
                acc = b.setdefault(name, [0.0, 0])
                acc[0] += s
                acc[1] += n
        if d["first"] is None:
            continue
        if first is None:
            first, first_ms = d["first"], d["firstMs"]
        elif prev is not None:
            for k, v in d["first"].items():
                if v is not None and v != prev.get(k):
                    changes.append([d["firstMs"], k, v])
        changes += d["changes"]
        prev = {} if prev is None else prev
        for k, v in d["first"].items():
            if v is not None:
                prev[k] = v
        for _, k, v in d["changes"]:
            prev[k] = v

    x = [(lo // 1000) + i * BIN_S for i in range(n_bins)]
    series = {"x": x}
    b0 = lo // (BIN_S * 1000)
    for name, _ in STATE_FIELDS:
        col = [None] * n_bins
        for i in range(n_bins):
            acc = bins.get(b0 + i, {}).get(name)
            if acc and acc[1]:
                col[i] = round(acc[0] / acc[1], 2)
        series[name] = col

    # Hub vitals, averaged into bins per side.
    pts, metrics_src = load_metrics(data, day, now, hub_get)
    acc = {}
    for p in pts:
        side = p.get("side")
        if side not in SIDES:
            continue
        i = (p["startMs"] - lo) // (BIN_S * 1000)
        if not 0 <= i < n_bins:
            continue
        for k in ("hr", "br", "hrv"):
            v = _num(p.get(k))
            if v is not None:
                a = acc.setdefault((f"{side}.{k}", i), [0.0, 0])
                a[0] += v
                a[1] += 1
    for side in SIDES:
        for k in ("hr", "br", "hrv"):
            col = [None] * n_bins
            for i in range(n_bins):
                a = acc.get((f"{side}.{k}", i))
                if a:
                    col[i] = round(a[0] / a[1], 1)
            series[f"{side}.{k}"] = col

    # Movement: the share of each bin's seconds the sleeper was moving
    # (0 to 1). From the hub's points when it has any for the night (hubs
    # from 2026-12-11); else from the raw files, which the sleep detector
    # reads with the same definition (sleepdetect.py).
    mov = {}
    for p in pts:
        v = _num(p.get("movement"))
        if v is not None and p.get("side") in SIDES:
            mov.setdefault(p["side"], []).append((p["startMs"], v))
    movement_src = "hub" if mov else None
    if not mov:
        mov = sleepdetect.night_movement(data, day)
        movement_src = "raw" if mov else None
    for side in SIDES:
        col, acc = [None] * n_bins, {}
        for ms, v in mov.get(side, []):
            i = (ms - lo) // (BIN_S * 1000)
            if 0 <= i < n_bins:
                a = acc.setdefault(i, [0.0, 0])
                a[0] += v
                a[1] += 1
        for i, (s, n) in acc.items():
            col[i] = round(s / n, 3)
        series[f"{side}.movement"] = col

    # Eight Sleep: sparse samples placed in their bins.
    es = load_eightsleep(data, day)
    for key, name in (("heartRate", "es.hr"), ("nemeanRespiratoryRate", "es.br"), ("rmssd", "es.hrv")):
        col = [None] * n_bins
        for e in es:
            for ms, v in e["series"].get(key, []):
                i = (ms - lo) // (BIN_S * 1000)
                if 0 <= i < n_bins:
                    col[i] = round(v, 1)
        series[name] = col

    # In bed: archived hub sessions, else the presence states.
    sessions = load_sessions(data, day)
    in_bed = {}
    if sessions:
        source = "sessions"
        for s in sessions:
            who = s.get("who") or "bed"
            e = in_bed.setdefault(who, {"inBedMs": 0, "exits": 0, "stretches": [], "inMs": None, "outMs": None})
            e["inBedMs"] += s.get("inBedMs") or 0
            e["exits"] += s.get("exits") or 0
            a, b = s.get("inMs"), s.get("outMs")
            e["stretches"] += s.get("stretches") or ([[a, b]] if a and b else [])
            if a and (e["inMs"] is None or a < e["inMs"]):
                e["inMs"] = a
            if b and (e["outMs"] is None or b > e["outMs"]):
                e["outMs"] = b
    else:
        source = "state" if first else None
        for side in SIDES:
            st = stretches_from_changes(first, first_ms, changes, own_lo, min(own_hi, now_ms), side) if first else []
            if st:
                in_bed[side] = {"inBedMs": sum(b - a for a, b in st), "exits": len(st) - 1,
                                "stretches": st, "inMs": st[0][0], "outMs": st[-1][1]}

    # Marks: alarms ringing, heating on/off, schedule edits, mode changes.
    markers = []
    for ms, k, v in changes:
        if not own_lo <= ms < own_hi:
            continue
        if k.startswith("alarm.") and v:
            markers.append([ms, f"Alarm {k[6:]}"])
        elif k.startswith("on."):
            markers.append([ms, f"Heating {k[3:]} {'on' if v else 'off'}"])
        elif k == "profiles":
            markers.append([ms, "Schedule changed"])
        elif k == "mode":
            markers.append([ms, f"Hub mode {v}"])

    markers = merge_markers(markers)

    raw_files = [f for f in files if f["kind"] == "raw"]
    state_files = [f for f in files if f["kind"] == "state"]
    live = metrics_src == "hub" or own_hi > now_ms - HOUR_SETTLE_S * 1000
    return {
        "v": SUMMARY_VERSION, "night": day.isoformat(), "builtMs": now_ms,
        "timeZone": os.environ.get("TZ", "UTC"),
        "signature": _signature(data, day, files),
        "expiresMs": now_ms + LIVE_TTL_S * 1000 if live else None,
        "window": {"fromMs": lo, "toMs": hi, "binSeconds": BIN_S},
        "files": [{"kind": f["kind"], "name": f["name"], "bytes": f["bytes"], "startMs": f["startMs"],
                   "url": f"/files/{f['kind']}/{f['name']}"} for f in files],
        "rawBytes": sum(f["bytes"] for f in raw_files), "stateBytes": sum(f["bytes"] for f in state_files),
        "records": records,
        "coverage": {"minutes": minutes, "covered": covered,
                     "ratio": round(covered / minutes, 4) if minutes else None, "gaps": gaps},
        "gapsLog": gaps_log_lines(data, own_lo, own_hi),
        "inBed": {"source": source, "sides": in_bed},
        "markers": markers,
        "sources": {"state": bool(state_files), "metrics": metrics_src, "eightSleep": bool(es),
                    "movement": movement_src},
        "eightSleep": [{k: e.get(k) for k in ("side", "score", "sleepSeconds", "presenceStartMs", "presenceEndMs")}
                       for e in es],
        # The sleep detector's shadow verdict for the night and its score
        # against Eight Sleep (sleepdetect.py); None before it has one.
        "sleep": sleepdetect.night_score(data, day),
        "series": series,
    }


def head_of(summary):
    """A summary without its chart series: one row of the nights list."""
    return {k: v for k, v in summary.items() if k not in ("series", "gapsLog")} | {
        "gapCount": len(summary["coverage"]["gaps"])}


def _cache_path(data, day):
    return os.path.join(data, "summary", f"{day.isoformat()}.json")


def cached_summary(data, day, files=None, now=None):
    """The cached summary if it is still current, else None."""
    now = time.time() if now is None else now
    try:
        with open(_cache_path(data, day)) as fh:
            s = json.load(fh)
    except (FileNotFoundError, ValueError):
        return None
    if s.get("v") != SUMMARY_VERSION:
        return None
    if s.get("expiresMs") and s["expiresMs"] < now * 1000:
        return None
    if files is None:
        files = nights_files(data).get(day, [])
    if s.get("signature") != _signature(data, day, files):
        return None
    return s


def get_summary(data, day, now=None, hub_get=None):
    """The night's summary: cached, or built (and cached) now."""
    s = cached_summary(data, day, now=now)
    if s:
        return s
    with _build_lock:
        s = cached_summary(data, day, now=now)
        if s:
            return s
        s = build_summary(data, day, now=now, hub_get=hub_get)
        os.makedirs(os.path.join(data, "summary"), exist_ok=True)
        _write_json(_cache_path(data, day), s)
        _heads[day] = (s["signature"], head_of(s))
        return s


def nights_list(data, now=None):
    """One row per night, newest first. Nights whose summary isn't built yet
    have "pending": true (the builder thread is woken to do them)."""
    now = time.time() if now is None else now
    by = nights_files(data)
    rows = []
    newest = max(by) if by else None
    for day in sorted(by, reverse=True):
        files = by[day]
        sig = _signature(data, day, files)
        cached = _heads.get(day)
        head = cached[1] if cached and cached[0] == sig and not _expired(cached[1], now) else None
        if head is None:
            s = cached_summary(data, day, files, now)
            if s is None and day == newest:
                s = get_summary(data, day, now, cfg["hub_get"])  # tonight: quick, hours are cached
            if s:
                head = head_of(s)
                _heads[day] = (s["signature"], head)
        if head:
            rows.append(head)
        else:
            wake_builder.set()
            rows.append({"night": day.isoformat(), "pending": True,
                         "rawBytes": sum(f["bytes"] for f in files if f["kind"] == "raw"),
                         "stateBytes": sum(f["bytes"] for f in files if f["kind"] == "state"),
                         "files": [{"kind": f["kind"], "name": f["name"], "bytes": f["bytes"],
                                    "url": f"/files/{f['kind']}/{f['name']}"} for f in files]})
    return rows


def sleep_tally(rows, limit=14):
    """The shadow-mode pass mark (docs/AUTOPILOT.md: sleep onset within 10
    minutes of Eight Sleep on 12 of 14 nights) over the newest `limit` scored
    nights: {"scored", "within", "needed", "of", "nights": [...]}"""
    nights = []
    for row in rows:  # newest first
        for sc in (row.get("sleep") or {}).get("score") or []:
            if sc.get("onsetWithinLimit") is None:
                continue
            nights.append({"night": row["night"], "side": sc.get("side"), "onsetErrorMin": sc.get("onsetErrorMin"),
                           "wakeErrorMin": sc.get("wakeErrorMin"), "within": sc["onsetWithinLimit"]})
    nights = nights[:limit]
    # The other onset rules on the same nights (sleepdetect.VARIANTS), so the
    # nights can pick between them: {"<name>": {"scored", "within", "nights"}}.
    variants = {}
    for row in rows:
        for name, v in ((row.get("sleep") or {}).get("variants") or {}).items():
            for sc in v.get("score") or []:
                if sc.get("onsetWithinLimit") is None:
                    continue
                variants.setdefault(name, []).append(
                    {"night": row["night"], "side": sc.get("side"), "onsetErrorMin": sc.get("onsetErrorMin"),
                     "wakeErrorMin": sc.get("wakeErrorMin"), "within": sc["onsetWithinLimit"]})
    variants = {name: {"scored": len(ns[:limit]), "within": sum(1 for n in ns[:limit] if n["within"]),
                       "nights": ns[:limit]} for name, ns in variants.items()}
    return {"scored": len(nights), "within": sum(1 for n in nights if n["within"]),
            "needed": 12, "of": 14, "limitMin": 10, "nights": nights, "variants": variants}


def _expired(head, now):
    return bool(head.get("expiresMs") and head["expiresMs"] < now * 1000)


def run_builder(stop, log=print, every_s=600):
    """Keeps every night's summary current, one at a time, oldest work last."""
    while not stop.is_set():
        try:
            data = cfg["data"]
            for day in sorted(nights_files(data), reverse=True):
                if stop.is_set():
                    break
                if cached_summary(data, day) is None:
                    t = time.time()
                    get_summary(data, day, hub_get=cfg["hub_get"])
                    log(f"dashboard: summary for {day} in {time.time() - t:.1f} s")
                    stop.wait(1)  # leave the CPU to the streams between nights
        except Exception as e:  # noqa: BLE001 - the page builds on demand anyway
            log(f"dashboard: builder: {type(e).__name__}: {e}")
        wake_builder.wait(every_s)
        wake_builder.clear()


# --- Status ---------------------------------------------------------------------

def status(data, health=None, now=None):
    """The status page's numbers. `health` is the logger's /health body."""
    now = time.time() if now is None else now
    now_ms = int(now * 1000)
    raw = [f for f in hour_files(data) if f["kind"] == "raw"]
    # On-disk MB in the last hour: the current file plus the rest of the previous one.
    last_hour = 0.0
    for f in raw:
        end = f["startMs"] + 3_600_000
        overlap = min(end, now_ms) - max(f["startMs"], now_ms - 3_600_000)
        if overlap > 0:
            if f["startMs"] <= now_ms < end:
                last_hour += f["bytes"]
            else:
                last_hour += f["bytes"] * overlap / 3_600_000
    midnight = local_ms(datetime.fromtimestamp(now).date(), 0)
    today = [f for f in raw if f["startMs"] >= midnight]
    today_bytes = sum(f["bytes"] for f in today)
    hours = (now_ms - max(midnight, min((f["startMs"] for f in today), default=now_ms))) / 3_600_000
    revision = None
    try:
        with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "REVISION")) as fh:
            revision = fh.read().strip()
    except FileNotFoundError:
        pass
    es_last = None
    try:
        for user in os.listdir(os.path.join(data, "eightsleep")):
            for name in os.listdir(os.path.join(data, "eightsleep", user)):
                if name.endswith(".json"):
                    es_last = max(es_last or "", name[:-5])
    except (FileNotFoundError, NotADirectoryError):
        pass
    metrics_last = None
    try:
        days = [n[8:18] for n in os.listdir(os.path.join(data, "hub")) if n.startswith("metrics-")]
        metrics_last = max(days) if days else None
    except FileNotFoundError:
        pass
    h = health or {}
    return {
        "nowMs": now_ms, "timeZone": os.environ.get("TZ", "UTC"), "revision": revision,
        "recording": bool(h.get("ok") and h.get("rawConnected")),
        "health": h,
        "rawMBLastHour": round(last_hour / 1e6, 1),
        "rawMBToday": round(today_bytes / 1e6, 1),
        "rawMBPerHourToday": round(today_bytes / 1e6 / hours, 1) if hours > 0.05 else None,
        "rawFiles": len(raw), "rawBytesTotal": sum(f["bytes"] for f in raw),
        "recentGaps": gaps_log_lines(data, last=10),
        "lastMetricsDay": metrics_last, "lastEightSleepDay": es_last,
    }


# --- HTTP -------------------------------------------------------------------------

def _send(handler, code, body, ctype, extra=None):
    if isinstance(body, str):
        body = body.encode()
    gz = "gzip" in (handler.headers.get("Accept-Encoding") or "") and len(body) > 1024 \
        and not ctype.startswith("application/gzip")
    if gz:
        body = gzip.compress(body, 5)
    handler.send_response(code)
    handler.send_header("Content-Type", ctype)
    handler.send_header("Content-Length", str(len(body)))
    if gz:
        handler.send_header("Content-Encoding", "gzip")
    handler.send_header("X-Content-Type-Options", "nosniff")
    for k, v in (extra or {}).items():
        handler.send_header(k, v)
    handler.end_headers()
    handler.wfile.write(body)


def _json(handler, obj, code=200):
    _send(handler, code, json.dumps(obj, separators=(",", ":")), "application/json",
          {"Cache-Control": "no-store"})


def _not_found(handler):
    _json(handler, {"error": "not found"}, 404)


def handle(handler, path):
    """Answers one GET under /api or /files. `handler` is a BaseHTTPRequestHandler."""
    data = cfg["data"]
    try:
        if path == "/api/status":
            health = cfg["status"]() if cfg["status"] else None
            return _json(handler, status(data, health))
        if path.startswith("/api/hub"):
            return hubadmin.handle_get(handler, path, _json)
        if path == "/api/nights":
            rows = nights_list(data)
            return _json(handler, {"timeZone": os.environ.get("TZ", "UTC"), "nights": rows,
                                   "sleepShadow": sleep_tally(rows)})
        if path.startswith("/api/night/"):
            day = path[len("/api/night/"):]
            if not DAY_RE.match(day):
                return _not_found(handler)
            try:
                d = date.fromisoformat(day)
            except ValueError:
                return _not_found(handler)
            if d not in nights_files(data):
                return _not_found(handler)
            return _json(handler, get_summary(data, d, hub_get=cfg["hub_get"]))
        if path.startswith("/files/"):
            parts = path.split("/")
            if len(parts) != 4:
                return _not_found(handler)
            full = safe_data_file(data, parts[2], parts[3])
            if not full:
                return _not_found(handler)
            size = os.path.getsize(full)
            handler.send_response(200)
            handler.send_header("Content-Type", "application/gzip")
            handler.send_header("Content-Length", str(size))
            handler.send_header("Content-Disposition", f'attachment; filename="{parts[3]}"')
            handler.end_headers()
            with open(full, "rb") as fh:
                remaining = size  # a file being written may grow; send what we announced
                while remaining > 0:
                    chunk = fh.read(min(1 << 16, remaining))
                    if not chunk:
                        break
                    handler.wfile.write(chunk)
                    remaining -= len(chunk)
            return None
        return _not_found(handler)
    except (BrokenPipeError, ConnectionResetError):
        return None
