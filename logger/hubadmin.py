"""Hub diagnostics and software updates for the web app's Hub page.

Served next to dashboard.py's data API (port 8080, behind the web session):

  GET  /api/hub                   diagnostics: checks from the hub's state,
                                  update status, storage, paired devices, logs
  GET  /api/hub/update            the update status, the release on offer and
                                  what an install or rollback is doing
  POST /api/hub/update/check      looks for a newer release on GitHub (open,
                                  at most once a minute)
  POST /api/hub/update/install    installs the offered release: {"version": "..."}
  POST /api/hub/update/rollback   goes back to the hub's previous version

Diagnostics only read (GETs to the hub). Install and rollback act on the hub,
so they need BEDUSSI_ADMIN_TOKEN set in the container and the same value in
the X-Admin-Token header; without it they answer 403. A custom header also
keeps other web pages from posting here (no CORS is answered).

The flow is the app's (docs/API.md, Updates): the logger, not the hub, goes
online. It downloads manifest.json and the binary from GitHub Releases,
checks size and SHA-256, uploads the binary (PUT /v1/update/package), hands
the manifest over (POST /v1/update/install) and follows the restart until the
hub confirms or rolls back. The hub checks the signature itself.

Standard library only.
"""
import hashlib, hmac, json, os, re, threading, time, urllib.request

REPO = os.environ.get("BEDUSSI_RELEASES_REPO", "jasoncronje/bedussi")
CHECK_TTL_S = 1800          # GitHub allows 60 unauthenticated requests an hour
MAX_BINARY = 48 * 1024 * 1024
SWITCH_WAIT_S = 120         # the hub confirms or rolls back within 90 s
STALE_HEARTBEAT_MS = 30_000
LOG_LINES = 200
PROBLEM_RE = re.compile(r"\b(error|warn|warning|fail|failed|panic|refused|timeout)\b", re.I)

# Set by the logger at start (configure()).
cfg = {"hub": None, "token": None}
_lock = threading.Lock()
_offer = {"checkedMs": None, "channel": None, "release": None, "error": None}
_job = {"kind": None, "step": None, "running": False, "error": None, "result": None,
        "startedMs": None, "endedMs": None}


def configure(hub_request, admin_token=None):
    """hub_request(method, path, body=None, headers=None, timeout=20) -> (status, bytes)."""
    cfg.update(hub=hub_request, token=admin_token or None)


def now_ms():
    return int(time.time() * 1000)


# --- Versions (docs/RELEASES.md: semver order, never strings) -----------------

def parse_version(text):
    """(major, minor, patch, [prerelease parts]) or None. Takes a leading v and +build."""
    t = (text or "").strip()
    if t.startswith("v"):
        t = t[1:]
    t = t.split("+", 1)[0]
    core, _, pre = t.partition("-")
    nums = core.split(".")
    if len(nums) != 3 or not all(n.isdigit() for n in nums):
        return None
    parts = pre.split(".") if pre else []
    if any(p == "" for p in parts):
        return None
    return int(nums[0]), int(nums[1]), int(nums[2]), parts


def _pre_key(parts):
    # A release sorts after its pre-releases; numeric parts before text ones.
    if not parts:
        return (1,)
    return (0, tuple((0, int(p), "") if p.isdigit() else (1, 0, p) for p in parts), len(parts))


def version_key(text):
    v = parse_version(text)
    if v is None:
        return None
    return (v[0], v[1], v[2], _pre_key(v[3]))


def newer(a, b):
    """Whether version a is newer than b. An unreadable b (a dev build) counts as older."""
    ka, kb = version_key(a), version_key(b)
    if ka is None:
        return False
    return kb is None or ka > kb


def pick_release(releases, channel):
    """The newest GitHub release a hub on `channel` takes: stable tags v<x.y.z>,
    plus nightlies on nightly; no drafts; with a manifest."""
    best = None
    for r in releases:
        if r.get("draft"):
            continue
        v = parse_version(r.get("tag_name", ""))
        if v is None:
            continue
        if v[3] and not (channel == "nightly" and v[3][0] == "nightly"):
            continue
        assets = {a.get("name"): a.get("browser_download_url") for a in r.get("assets") or []}
        if not assets.get("manifest.json"):
            continue
        if best is None or version_key(r["tag_name"]) > version_key(best["tag_name"]):
            best = r
    return best


# --- Talking to the hub and GitHub ---------------------------------------------

def hub_json(method, path, body=None, headers=None, timeout=20):
    status, data = cfg["hub"](method, path, body, headers, timeout)
    try:
        obj = json.loads(data) if data else None
    except ValueError:
        obj = None
    if status >= 400:
        msg = (obj or {}).get("error") if isinstance(obj, dict) else None
        raise HubError(status, msg or (data or b"")[:200].decode("utf-8", "replace"))
    return status, obj


class HubError(Exception):
    def __init__(self, status, msg):
        super().__init__(f"hub {status}: {msg}")
        self.status = status


def fetch(url, limit=2 * 1024 * 1024, timeout=30):
    req = urllib.request.Request(url, headers={"User-Agent": "bedussi-logger",
                                               "Accept": "application/vnd.github+json"})
    with urllib.request.urlopen(req, timeout=timeout) as r:
        data = r.read(limit + 1)
    if len(data) > limit:
        raise IOError(f"{url}: larger than {limit} bytes")
    return data


# --- Diagnostics ----------------------------------------------------------------

def _check(name, ok, value, detail=None):
    return {"name": name, "ok": ok, "value": value, "detail": detail}


def _age(ms, now):
    return None if ms is None else max(0, now - ms)


def _fmt_age(ms):
    if ms is None:
        return "never"
    s = ms / 1000
    return f"{s:.0f} s ago" if s < 120 else f"{s / 60:.0f} min ago" if s < 7200 else f"{s / 3600:.1f} h ago"


def checks_from_state(s, now=None):
    """Pass/fail lines for the bed from one /v1/state. ok None: not known or not applicable."""
    now = now or now_ms()
    s = s or {}
    out = []
    hub = s.get("hub") or {}
    mode = hub.get("mode")
    out.append(_check("Hub", True, f"{hub.get('version') or '?'}, {mode or '?'} mode"))
    meta = s.get("meta") or {}
    frank = s.get("frank") or {}
    hb = _age(meta.get("frankHeartbeatMs"), now)
    frank_ok = bool(frank.get("up")) and hb is not None and hb < STALE_HEARTBEAT_MS
    if mode == "control" and frank.get("connected") is False:
        frank_ok = False
    out.append(_check("Bed controller (frank)", frank_ok,
                      "Up" if frank.get("up") else "Down",
                      f"heartbeat {_fmt_age(hb)}" + ("" if frank.get("connected") is None
                                                     else ", connected" if frank.get("connected") else ", not connected")))
    msg_age = _age(meta.get("lastMessageMs"), now)
    out.append(_check("Sensor messages (NATS)", bool(meta.get("natsConnected")) and msg_age is not None and msg_age < STALE_HEARTBEAT_MS,
                      "Connected" if meta.get("natsConnected") else "Disconnected", f"last {_fmt_age(msg_age)}"))
    w = s.get("water") or {}
    if w:
        level = w.get("level")
        lv = f"{round(level * 100)} %" if isinstance(level, (int, float)) else None
        if w.get("isPriming"):
            out.append(_check("Water", None, "Priming", lv))
        elif w.get("hasWater") is False:
            out.append(_check("Water", False, "Tank empty", "fill the tank and prime"))
        elif w.get("needsPriming"):
            out.append(_check("Water", False, "Needs priming", lv))
        else:
            out.append(_check("Water", None if w.get("hasWater") is None else True, "OK" if w.get("hasWater") else "Unknown", lv))
    for side in ("left", "right"):
        d = s.get(side) or {}
        pres = (d.get("presence") or {}).get("status")
        bed = (d.get("bedC") or {}).get("center")
        water = d.get("waterC")
        temps = ", ".join(x for x in (f"bed {bed:.1f} °C" if isinstance(bed, (int, float)) else "",
                                       f"water {water:.1f} °C" if isinstance(water, (int, float)) else "") if x)
        out.append(_check(f"{side.capitalize()} sensors", None if pres is None else pres == "good",
                          (pres or "no reading").capitalize(), temps or None))
    clock = s.get("clock")
    if clock:
        out.append(_check("Hub clock", bool(clock.get("trusted")), "Trusted" if clock.get("trusted") else "Not trusted",
                          ", ".join(x for x in (clock.get("reason"), "NTP synced" if clock.get("ntpSynced") else "no NTP") if x)))
    base = s.get("base") or {}
    if base:
        out.append(_check("Base", bool(base.get("connected")), "Connected" if base.get("connected") else "Not connected"))
    spk = s.get("speaker") or {}
    if spk:
        out.append(_check("Speaker", bool(spk.get("connected")), "Connected" if spk.get("connected") else "Not connected"))
    room = s.get("room") or {}
    if room.get("ambientC") is not None:
        hum = room.get("humidityPct")
        out.append(_check("Room", None, f"{room['ambientC']:.1f} °C",
                          f"{hum:.0f} % humidity" if isinstance(hum, (int, float)) else None))
    prime = (s.get("dailyPrime") or {})
    last = prime.get("last")
    if prime.get("enabled") and last:
        out.append(_check("Daily prime", last.get("outcome") != "failed", f"{last.get('outcome', '?').capitalize()} {last.get('date', '')}".strip(),
                          last.get("reason")))
    return out


def diagnostics(now=None):
    """Everything the Hub page shows. Each part reports its own error."""
    now = now or now_ms()
    out = {"loggerNowMs": now, "adminEnabled": bool(cfg["token"]), "errors": {}}
    if not cfg["hub"]:
        out["errors"]["hub"] = "not paired"
        return out
    parts = {"state": "/v1/state", "update": "/v1/update", "storage": "/v1/storage",
             "devices": "/v1/devices", "logs": f"/v1/logs?lines={LOG_LINES}"}
    for key, path in parts.items():
        try:
            out[key] = hub_json("GET", path)[1]
        except Exception as e:  # noqa: BLE001 - shown on the page
            out["errors"][key] = str(e)
    st = out.pop("state", None)
    out["checks"] = checks_from_state(st, now) if st else []
    logs = out.get("logs")
    if isinstance(logs, dict):
        if logs.get("nowMs"):
            out["clockOffsetMs"] = logs["nowMs"] - now
        logs["problems"] = sum(1 for line in logs.get("lines") or [] if PROBLEM_RE.search(line))
    return out


# --- Updates ----------------------------------------------------------------------

def check_release(channel, force=False, now=None):
    """Looks for the newest release for `channel` (cached CHECK_TTL_S). The offer."""
    now = now or now_ms()
    with _lock:
        fresh = _offer["checkedMs"] and now - _offer["checkedMs"] < CHECK_TTL_S * 1000 and _offer["channel"] == channel
        if fresh and not force:
            return dict(_offer)
    try:
        releases = json.loads(fetch(f"https://api.github.com/repos/{REPO}/releases?per_page=30"))
        r = pick_release(releases, channel)
        release = None
        if r:
            assets = {a["name"]: a["browser_download_url"] for a in r.get("assets") or []}
            manifest_bytes = fetch(assets["manifest.json"], limit=64 * 1024)
            m = json.loads(manifest_bytes)
            if m.get("file") not in assets:
                raise IOError(f"release {r['tag_name']}: no asset {m.get('file')!r}")
            release = {"manifest": m, "manifestText": manifest_bytes.decode(), "binaryUrl": assets[m["file"]],
                       "pageUrl": r.get("html_url")}
        result = {"checkedMs": now, "channel": channel, "release": release, "error": None}
    except Exception as e:  # noqa: BLE001
        result = {"checkedMs": now, "channel": channel, "release": None, "error": str(e)}
    with _lock:
        _offer.update(result)
        return dict(_offer)


def _public_offer(hub_version):
    o = dict(_offer)
    rel = o.pop("release", None)
    o["release"] = None
    if rel:
        m = rel["manifest"]
        o["release"] = {"version": m.get("version"), "channel": m.get("channel"), "notes": m.get("notes"),
                        "published": m.get("published"), "size": m.get("size"), "pageUrl": rel.get("pageUrl"),
                        "minAppVersion": m.get("minAppVersion"),
                        "newer": newer(m.get("version"), hub_version)}
    return o


def update_view():
    """GET /api/hub/update: the hub's status, the offer and the job."""
    out = {"adminEnabled": bool(cfg["token"]), "status": None, "statusError": None}
    try:
        out["status"] = hub_json("GET", "/v1/update")[1]
    except Exception as e:  # noqa: BLE001
        out["statusError"] = str(e)
    with _lock:
        out["offer"] = _public_offer((out["status"] or {}).get("version"))
        out["job"] = dict(_job)
    return out


def _set_job(**kw):
    with _lock:
        _job.update(kw)


def _last():
    return (hub_json("GET", "/v1/update")[1] or {}).get("last")


def _wait_switch(before, poll_s=3, wait_s=SWITCH_WAIT_S, sleep=time.sleep):
    """Follows the restart: polls /v1/update until pending is null and `last`
    is not `before` (the hub's `last` from before the switch). The new `last`."""
    deadline = time.time() + wait_s
    sleep(poll_s)
    while time.time() < deadline:
        try:
            st = hub_json("GET", "/v1/update", timeout=5)[1]
            last = st.get("last")
            if st.get("pending") is None and last and last != before:
                return last
        except Exception:  # noqa: BLE001 - the hub is restarting
            pass
        sleep(poll_s)
    raise TimeoutError("the hub did not confirm within 2 minutes; check its update status")


def run_install(version, download=None, sleep=time.sleep):
    """Downloads, checks, uploads and installs the offered release. Runs in a thread."""
    try:
        before = _last()
        with _lock:
            rel = _offer.get("release")
        if not rel or rel["manifest"].get("version") != version:
            raise ValueError("that release is no longer on offer; check again")
        m = rel["manifest"]
        _set_job(step="Downloading")
        size = int(m["size"])
        if size > MAX_BINARY:
            raise ValueError(f"binary is {size} bytes, over the hub's 48 MB")
        binary = (download or fetch)(rel["binaryUrl"], limit=MAX_BINARY, timeout=300)
        digest = hashlib.sha256(binary).hexdigest()
        if len(binary) != size or digest != str(m["sha256"]).lower():
            raise ValueError("the download does not match the manifest (size or SHA-256)")
        _set_job(step="Uploading to the hub")
        _, rep = hub_json("PUT", "/v1/update/package", binary,
                          {"Content-Type": "application/octet-stream"}, timeout=300)
        if (rep or {}).get("sha256", "").lower() != digest:
            raise ValueError("the hub received a different file; nothing installed")
        _set_job(step="Installing")
        hub_json("POST", "/v1/update/install", rel["manifestText"].encode(),
                 {"Content-Type": "application/json"}, timeout=60)
        _set_job(step="Restarting the hub")
        last = _wait_switch(before, sleep=sleep)
        _set_job(result=last)
    except Exception as e:  # noqa: BLE001
        _set_job(error=str(e))
    finally:
        _set_job(running=False, step=None, endedMs=now_ms())


def run_rollback(sleep=time.sleep):
    try:
        before = _last()
        _set_job(step="Going back")
        hub_json("POST", "/v1/update/rollback", b"", {"Content-Type": "application/json"}, timeout=60)
        _set_job(step="Restarting the hub")
        _set_job(result=_wait_switch(before, sleep=sleep))
    except Exception as e:  # noqa: BLE001
        _set_job(error=str(e))
    finally:
        _set_job(running=False, step=None, endedMs=now_ms())


def start_job(kind, target, *args):
    """Starts an install or rollback unless one runs. False if one does."""
    with _lock:
        if _job["running"]:
            return False
        _job.update(kind=kind, step="Starting", running=True, error=None, result=None,
                    startedMs=now_ms(), endedMs=None)
    threading.Thread(target=target, args=args, daemon=True).start()
    return True


# --- HTTP ---------------------------------------------------------------------------

def authorized(handler):
    token = cfg["token"]
    given = handler.headers.get("X-Admin-Token") or ""
    return bool(token) and hmac.compare_digest(given.encode(), token.encode())


def handle_get(handler, path, send_json):
    if path == "/api/hub":
        return send_json(handler, diagnostics())
    if path == "/api/hub/update":
        return send_json(handler, update_view())
    return send_json(handler, {"error": "not found"}, 404)


def handle_post(handler, path, send_json):
    n = int(handler.headers.get("Content-Length") or 0)
    if n > 4096:
        return send_json(handler, {"error": "body too large"}, 413)
    raw = handler.rfile.read(n) if n else b""
    try:
        body = json.loads(raw) if raw else {}
    except ValueError:
        return send_json(handler, {"error": "bad JSON"}, 400)
    if path == "/api/hub/update/check":
        # Read-only (GitHub, then GET /v1/update), so open to all, at most once a minute.
        try:
            channel = hub_json("GET", "/v1/update")[1].get("channel") or "stable"
        except Exception as e:  # noqa: BLE001
            return send_json(handler, {"error": str(e)}, 502)
        with _lock:
            recent = _offer["checkedMs"] and now_ms() - _offer["checkedMs"] < 60_000
        check_release(channel, force=not recent)
        return send_json(handler, update_view())
    if not cfg["token"]:
        return send_json(handler, {"error": "updates from this page are off: set BEDUSSI_ADMIN_TOKEN"}, 403)
    if not authorized(handler):
        return send_json(handler, {"error": "wrong admin token"}, 401)
    if path == "/api/hub/update/install":
        version = body.get("version") if isinstance(body, dict) else None
        if not isinstance(version, str):
            return send_json(handler, {"error": "version required"}, 400)
        if not start_job("install", run_install, version):
            return send_json(handler, {"error": "an update is already running"}, 409)
        return send_json(handler, update_view(), 202)
    if path == "/api/hub/update/rollback":
        if not start_job("rollback", run_rollback):
            return send_json(handler, {"error": "an update is already running"}, 409)
        return send_json(handler, update_view(), 202)
    return send_json(handler, {"error": "not found"}, 404)
