#!/usr/bin/env python3
"""The logger container's web side: its own process, next to the recorder.

run.py starts it beside bedussi_logger.py and restarts it if it dies, so a
crash here never stops a night's recording. It serves port 8080
(BEDUSSI_WEB_PORT):

  /health                 the recorder's /health, passed through unchanged
                          (the recorder answers it on BEDUSSI_HEALTH_PORT)
  GET  /auth/session      {"enabled", "loggedIn"} for the web app
  POST /auth/login        {"password"} -> a session cookie
  POST /auth/logout       ends the session
  /v1/...                 the hub's API, passed through unchanged (method,
                          path, query, body, status; /v1/events streams).
                          Needs a session. The container pins the hub's
                          certificate and adds the hub token; the browser
                          never sees the token.
  /api/..., /files/...    the recorder's data (dashboard.py: status, nights,
                          a night's summary, hour-file downloads) and hub
                          diagnostics and updates (hubadmin.py). The web app's
                          Nights, Recording and Hub pages read them. Need a
                          session when a password is set (401 JSON without);
                          hub installs also need the admin token.
  anything else           the web app (the Expo web export in
                          BEDUSSI_WEB_ROOT, else the one built into the
                          image at /app/webapp); unknown routes get index.html.
                          Without a web app, / says so in plain text.

Login: one password, BEDUSSI_WEB_PASSWORD. Without it the web app's control
(/v1 and login) is off, not open. Sessions live in this process's memory
(restarting it logs everyone out), last 30 days, and ride in an HttpOnly,
Secure, SameSite=Strict cookie, so the page has to be served over HTTPS (a
reverse proxy with a LAN name). Failed logins are limited per client
address and overall. Every POST, PUT, PATCH and DELETE here must carry an
Origin that matches the Host (or X-Forwarded-Host, or one listed in
BEDUSSI_WEB_ORIGINS).

Environment: BEDUSSI_WEB_PORT (8080), BEDUSSI_WEB_PASSWORD, BEDUSSI_WEB_ROOT,
BEDUSSI_WEB_ORIGINS (comma-separated, e.g. https://bedussi.lan),
BEDUSSI_HEALTH_PORT (the recorder's, 8079), BEDUSSI_ADMIN_TOKEN (hubadmin.py),
and the recorder's BEDUSSI_STATE, BEDUSSI_DATA, BEDUSSI_HUB.

Standard library only.
"""
import hashlib, hmac, http.client, http.server, json, mimetypes, os, secrets, ssl, sys, threading, time
import urllib.error, urllib.request
from collections import deque
from urllib.parse import unquote, urlsplit

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import bedussi_logger as bl  # noqa: E402 - the hub client (Pinned, hub_request, get_json)
import dashboard  # noqa: E402
import hubadmin  # noqa: E402

COOKIE = "bedussi_session"
SESSION_TTL_S = 30 * 86400
MAX_BODY = 64 * 1024 * 1024        # a hub update binary is at most 48 MB
STREAM_TIMEOUT_S = 60              # the hub sends an events keepalive every 15 s
LOGIN_MAX_PER_CLIENT = 10          # failed logins per client address per window
LOGIN_MAX_TOTAL = 30               # failed logins from everyone per window
LOGIN_WINDOW_S = 600
CHUNK = 64 * 1024
REQUEST_HEADERS = ("Content-Type", "Accept", "Last-Event-ID", "If-None-Match", "If-Match")
RESPONSE_HEADERS = ("Content-Type", "Cache-Control", "ETag", "Last-Modified", "Retry-After",
                    "Content-Disposition", "Location")
UNSAFE = ("POST", "PUT", "PATCH", "DELETE")
BUILT_IN_WEB_ROOT = "/app/webapp"  # deploy.sh puts the Expo web export here (Dockerfile)


def load_hub():
    """The paired hub (<state>/hub.json, written by the recorder), or None."""
    try:
        return bl.read_json(os.path.join(bl.STATE, "hub.json"))
    except (OSError, ValueError):
        return None


def pinned(hub, timeout):
    return bl.Pinned(bl.hub_host(hub), hub["port"], hub["fingerprint"], timeout)


def fetch_health(url):
    """(status, body) of the recorder's /health; 503 if it doesn't answer."""
    try:
        with urllib.request.urlopen(url, timeout=5) as r:
            return r.status, r.read()
    except urllib.error.HTTPError as e:
        return e.code, e.read()
    except (OSError, ValueError) as e:
        return 503, json.dumps({"ok": False, "problems": ["recorder not answering"],
                                "lastError": f"{type(e).__name__}: {e}"[:300]}).encode()


# Set by configure(); tests replace "hub", "connect" and "health".
cfg = {"password": None, "web_root": None, "origins": set(), "hub": load_hub, "connect": pinned,
       "health": None}


class Sessions:
    """Session ids in memory, kept as SHA-256 hashes with their expiry."""

    def __init__(self, ttl=SESSION_TTL_S):
        self.ttl, self.items, self.lock = ttl, {}, threading.Lock()

    @staticmethod
    def _key(sid):
        return hashlib.sha256(sid.encode()).hexdigest()

    def create(self, now=None):
        now = time.time() if now is None else now
        sid = secrets.token_urlsafe(32)
        with self.lock:
            self.items = {k: v for k, v in self.items.items() if v > now}
            self.items[self._key(sid)] = now + self.ttl
        return sid

    def valid(self, sid, now=None):
        if not sid:
            return False
        now = time.time() if now is None else now
        with self.lock:
            exp = self.items.get(self._key(sid))
        return exp is not None and exp > now

    def drop(self, sid):
        if sid:
            with self.lock:
                self.items.pop(self._key(sid), None)

    def clear(self):
        with self.lock:
            self.items.clear()


class Limiter:
    """Failed logins in a sliding window, per client address and overall."""

    def __init__(self, per_client=LOGIN_MAX_PER_CLIENT, total=LOGIN_MAX_TOTAL, window_s=LOGIN_WINDOW_S):
        self.per_client, self.total, self.window = per_client, total, window_s
        self.fails, self.lock = {}, threading.Lock()

    def _prune(self, key, now):
        q = self.fails.get(key)
        while q and q[0] <= now - self.window:
            q.popleft()
        return q or ()

    def retry_after(self, client, now=None):
        """Seconds until this client may try again; 0 if it may now."""
        now = time.time() if now is None else now
        with self.lock:
            waits = []
            for key, limit in ((client, self.per_client), ("*", self.total)):
                q = self._prune(key, now)
                if len(q) >= limit:
                    waits.append(q[0] + self.window - now)
            return int(max(waits)) + 1 if waits else 0

    def fail(self, client, now=None):
        now = time.time() if now is None else now
        with self.lock:
            for key in (client, "*"):
                self.fails.setdefault(key, deque()).append(now)

    def clear(self):
        with self.lock:
            self.fails.clear()


sessions = Sessions()
limiter = Limiter()


def pick_web_root(value, built_in=BUILT_IN_WEB_ROOT):
    """BEDUSSI_WEB_ROOT if set; else the image's own export when it has one.

    The host's compose passes the variable through empty when it's unset, so
    an empty value means "not set", not "no web app".
    """
    if value and value.strip():
        return value.strip()
    return built_in if os.path.isfile(os.path.join(built_in, "index.html")) else None


def configure(password=None, web_root=None, origins=(), health_url=None):
    cfg.update(password=password or None, origins={o.strip().rstrip("/").lower() for o in origins if o.strip()})
    root = os.path.realpath(web_root) if web_root else None
    cfg["web_root"] = root if root and os.path.isfile(os.path.join(root, "index.html")) else None
    if health_url:
        cfg["health"] = lambda: fetch_health(health_url)


# --- Helpers ----------------------------------------------------------------------

def _send(handler, code, body=b"", ctype="application/json", extra=None):
    if isinstance(body, str):
        body = body.encode()
    handler.send_response(code)
    handler.send_header("Content-Type", ctype)
    handler.send_header("Content-Length", str(len(body)))
    handler.send_header("X-Content-Type-Options", "nosniff")
    handler.send_header("Cache-Control", "no-store")
    for k, v in (extra or {}).items():
        handler.send_header(k, v)
    handler.end_headers()
    handler.wfile.write(body)


def _json(handler, obj, code=200, extra=None):
    _send(handler, code, json.dumps(obj, separators=(",", ":")), "application/json", extra)


def session_id(handler):
    for part in (handler.headers.get("Cookie") or "").split(";"):
        name, _, value = part.strip().partition("=")
        if name == COOKIE:
            return value
    return None


def logged_in(handler):
    return bool(cfg["password"]) and sessions.valid(session_id(handler))


def _host_key(netloc):
    netloc = netloc.strip().lower()
    for port in (":443", ":80"):
        if netloc.endswith(port):
            return netloc[: -len(port)]
    return netloc


def same_origin(handler):
    """Whether a state-changing request comes from this site's own pages."""
    if (handler.headers.get("Sec-Fetch-Site") or "") == "cross-site":
        return False
    origin = (handler.headers.get("Origin") or "").strip().rstrip("/").lower()
    if not origin or origin == "null":
        return False
    if origin in cfg["origins"]:
        return True
    u = urlsplit(origin)
    if u.scheme not in ("http", "https") or not u.netloc:
        return False
    hosts = {_host_key(h.split(",")[0]) for h in (handler.headers.get("Host"),
                                                  handler.headers.get("X-Forwarded-Host")) if h}
    return _host_key(u.netloc) in hosts


def cookie(sid, max_age):
    return f"{COOKIE}={sid}; Path=/; Max-Age={max_age}; HttpOnly; Secure; SameSite=Strict"


def read_small_json(handler, limit=4096):
    n = int(handler.headers.get("Content-Length") or 0)
    if n > limit:
        return None, "body too large"
    raw = handler.rfile.read(n) if n else b""
    try:
        return (json.loads(raw) if raw else {}), None
    except ValueError:
        return None, "bad JSON"


# --- Login --------------------------------------------------------------------------

def handle_auth(handler, method, path):
    enabled = bool(cfg["password"])
    if path == "/auth/session" and method == "GET":
        return _json(handler, {"enabled": enabled, "loggedIn": logged_in(handler)})
    if method != "POST" or path not in ("/auth/login", "/auth/logout"):
        return _json(handler, {"error": "not found"}, 404)
    if not same_origin(handler):
        return _json(handler, {"error": "cross-origin request refused"}, 403)
    if path == "/auth/logout":
        sessions.drop(session_id(handler))
        return _json(handler, {"ok": True}, extra={"Set-Cookie": cookie("", 0)})
    if not enabled:
        return _json(handler, {"error": "web control is off: set BEDUSSI_WEB_PASSWORD"}, 503)
    client = handler.client_address[0]
    wait = limiter.retry_after(client)
    if wait:
        return _json(handler, {"error": "too many attempts", "retryAfterSeconds": wait}, 429,
                     {"Retry-After": str(wait)})
    body, err = read_small_json(handler)
    if err:
        return _json(handler, {"error": err}, 400)
    given = body.get("password") if isinstance(body, dict) else None
    if not isinstance(given, str) or not hmac.compare_digest(given.encode(), cfg["password"].encode()):
        limiter.fail(client)
        return _json(handler, {"error": "wrong password"}, 401)
    sessions.drop(session_id(handler))  # a fresh id on every login
    sid = sessions.create()
    return _json(handler, {"ok": True}, extra={"Set-Cookie": cookie(sid, SESSION_TTL_S)})


# --- /v1 pass-through -------------------------------------------------------------------

class LimitedReader:
    """The request body, n bytes of it, read in blocks as http.client sends them."""

    def __init__(self, f, n):
        self.f, self.left = f, n

    def read(self, amt=-1):
        if self.left <= 0:
            return b""
        amt = self.left if amt is None or amt < 0 else min(amt, self.left)
        data = self.f.read(amt)
        self.left -= len(data)
        if not data:
            self.left = 0
        return data


def proxy(handler, method):
    if not cfg["password"]:
        return _json(handler, {"error": "web control is off: set BEDUSSI_WEB_PASSWORD"}, 503)
    if not logged_in(handler):
        return _json(handler, {"error": "login required"}, 401)
    if method in UNSAFE and not same_origin(handler):
        return _json(handler, {"error": "cross-origin request refused"}, 403)
    if handler.headers.get("Transfer-Encoding"):
        return _json(handler, {"error": "send a Content-Length"}, 411)
    try:
        n = int(handler.headers.get("Content-Length") or 0)
    except ValueError:
        return _json(handler, {"error": "bad Content-Length"}, 400)
    if n < 0 or n > MAX_BODY:
        return _json(handler, {"error": "body too large"}, 413)
    hub = cfg["hub"]()
    if not hub:
        return _json(handler, {"error": "the logger is not paired with the hub yet"}, 503)
    headers = {k: handler.headers[k] for k in REQUEST_HEADERS if handler.headers.get(k)}
    headers["Authorization"] = f"Bearer {hub['token']}"
    if n or method in UNSAFE:
        headers["Content-Length"] = str(n)
    c = None
    try:
        c = cfg["connect"](hub, STREAM_TIMEOUT_S)
        c.request(method, handler.path, body=LimitedReader(handler.rfile, n) if n else None, headers=headers)
        r = c.getresponse()
    except (OSError, http.client.HTTPException, ssl.SSLError) as e:
        if c:
            c.close()
        return _json(handler, {"error": "hub unreachable", "detail": f"{type(e).__name__}: {e}"[:300]}, 502)
    try:
        handler.send_response(r.status)
        for k in RESPONSE_HEADERS:
            v = r.getheader(k)
            if v:
                handler.send_header(k, v)
        length = r.getheader("Content-Length")
        if length and not r.chunked:
            handler.send_header("Content-Length", length)
        handler.send_header("X-Content-Type-Options", "nosniff")
        handler.send_header("X-Accel-Buffering", "no")  # nginx: don't hold back the events stream
        handler.end_headers()
        # read1 hands over whatever has arrived, so /v1/events reaches the browser
        # line by line; the connection closes at the end (HTTP/1.0 here).
        while True:
            chunk = r.read1(CHUNK)
            if not chunk:
                break
            handler.wfile.write(chunk)
    except (OSError, http.client.HTTPException):
        pass  # the browser left, or the hub dropped: either way this request is over
    finally:
        c.close()
    return None


# --- The web app (Expo web export) --------------------------------------------------------

def static_file(root, path):
    """The file under root for a URL path, or None. Never leaves root."""
    rel = unquote(path).lstrip("/")
    if "\x00" in rel or any(p in ("..", ".") for p in rel.split("/")):
        return None
    for cand in ([rel] if rel else []) + [rel + ".html", os.path.join(rel, "index.html")]:
        full = os.path.realpath(os.path.join(root, cand))
        if full.startswith(root + os.sep) and os.path.isfile(full):
            return full
    return None


def serve_app(handler, path):
    root = cfg["web_root"]
    full = static_file(root, path)
    if not full:
        last = path.rsplit("/", 1)[-1]
        if os.path.splitext(last)[1] not in ("", ".html"):
            return _json(handler, {"error": "not found"}, 404)
        full = os.path.join(root, "index.html")  # SPA fallback: the app routes it
    ctype = mimetypes.guess_type(full)[0] or "application/octet-stream"
    if ctype.startswith("text/") or ctype in ("application/javascript", "application/json"):
        ctype += "; charset=utf-8"
    immutable = path.startswith("/_expo/static/")
    size = os.path.getsize(full)
    handler.send_response(200)
    handler.send_header("Content-Type", ctype)
    handler.send_header("Content-Length", str(size))
    handler.send_header("Cache-Control", "public, max-age=31536000, immutable" if immutable else "no-cache")
    handler.send_header("X-Content-Type-Options", "nosniff")
    handler.send_header("X-Frame-Options", "DENY")
    handler.send_header("Referrer-Policy", "same-origin")
    handler.end_headers()
    with open(full, "rb") as fh:
        while True:
            chunk = fh.read(CHUNK)
            if not chunk:
                break
            handler.wfile.write(chunk)
    return None


# --- Routing ------------------------------------------------------------------------------

def is_data(path):
    return path.startswith(("/api/", "/files/"))


def data_gate(handler, method):
    """None when the request may read the recorder's data; else the refusal, sent.

    With a password set, /api and /files are the web app's and need its
    session, like /v1. Without one the web app is off and they stay open on
    the LAN, as the logger's data always was (Gatus only reads /health).
    """
    if not cfg["password"]:
        return None
    if not logged_in(handler):
        return _json(handler, {"error": "login required"}, 401) or True
    if method in UNSAFE and not same_origin(handler):
        return _json(handler, {"error": "cross-origin request refused"}, 403) or True
    return None


class Handler(http.server.BaseHTTPRequestHandler):
    def _route(self, method):
        path = self.path.split("?", 1)[0]
        try:
            if path == "/v1" or path.startswith("/v1/"):
                return proxy(self, method)
            if path == "/health" and method == "GET":
                code, body = cfg["health"]()
                return _send(self, code, body)
            if path.startswith("/auth/"):
                return handle_auth(self, method, path)
            if is_data(path) and data_gate(self, method):
                return None
            if method == "POST" and path.startswith("/api/hub/"):
                return hubadmin.handle_post(self, path, dashboard._json)
            if method != "GET":
                return _json(self, {"error": "not found"}, 404)
            if is_data(path):
                return dashboard.handle(self, path)
            if cfg["web_root"]:
                return serve_app(self, path)
            if path == "/":
                return _send(self, 200, "Bedussi logger: recording. No web app is installed "
                             "(see logger/README.md).\n", "text/plain; charset=utf-8")
            return _json(self, {"error": "not found"}, 404)
        except (BrokenPipeError, ConnectionResetError):
            return None

    def do_GET(self):
        self._route("GET")

    def do_POST(self):
        self._route("POST")

    def do_PUT(self):
        self._route("PUT")

    def do_PATCH(self):
        self._route("PATCH")

    def do_DELETE(self):
        self._route("DELETE")

    def log_message(self, *_):
        pass


def main():
    try:
        with open("/proc/self/oom_score_adj", "w") as f:
            f.write("1000")  # if the container runs out of memory, the kernel takes this, not the recorder
    except OSError:
        pass
    configure(os.environ.get("BEDUSSI_WEB_PASSWORD"), pick_web_root(os.environ.get("BEDUSSI_WEB_ROOT")),
              os.environ.get("BEDUSSI_WEB_ORIGINS", "").split(","),
              f"http://127.0.0.1:{bl.HEALTH_PORT}/health")
    def paired():
        hub = load_hub()
        if not hub:
            raise IOError("not paired with the hub yet")
        return hub
    dashboard.configure(bl.DATA, status=lambda: json.loads(cfg["health"]()[1]),
                        hub_get=lambda p: bl.get_json(paired(), p))
    hubadmin.configure(lambda *a, **k: bl.hub_request(paired(), *a, **k), os.environ.get("BEDUSSI_ADMIN_TOKEN"))
    stop = threading.Event()
    threading.Thread(target=dashboard.run_builder, args=(stop, bl.log), daemon=True).start()
    port = int(os.environ.get("BEDUSSI_WEB_PORT", "8080"))
    srv = http.server.ThreadingHTTPServer(("", port), Handler)
    srv.daemon_threads = True
    bl.log(f"web: port {port}; control {'on' if cfg['password'] else 'off (no BEDUSSI_WEB_PASSWORD)'}; "
           f"web app {cfg['web_root'] or 'none'}")
    srv.serve_forever()


if __name__ == "__main__":
    main()
