"""Tests for the web server (webserver.py) and the process split (run.py),
against a fake hub on plain HTTP. Nothing here talks to a real hub.

    python3 -m unittest discover -s logger
"""
import hashlib, http.client, http.server, json, os, subprocess, sys, tempfile, textwrap, threading, unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import bedussi_logger as bl  # noqa: E402
import webserver as ws  # noqa: E402

PASSWORD = "correct horse battery staple"
HUB_TOKEN = "hub-token-never-in-the-browser"
SITE = "https://bedussi.test"


class FakeHub(http.server.BaseHTTPRequestHandler):
    """The few /v1 routes the tests use. Records each request."""
    protocol_version = "HTTP/1.1"
    calls = []
    release = threading.Event()  # /v1/events sends its second event once this is set

    def _record(self, body=b""):
        FakeHub.calls.append({"method": self.command, "path": self.path, "headers": dict(self.headers),
                              "body": body})

    def _reply(self, code, obj, extra=None):
        data = json.dumps(obj).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        for k, v in (extra or {}).items():
            self.send_header(k, v)
        self.end_headers()
        self.wfile.write(data)

    def _chunk(self, data):
        self.wfile.write(b"%x\r\n%s\r\n" % (len(data), data))
        self.wfile.flush()

    def do_GET(self):
        self._record()
        if self.path.startswith("/v1/state"):
            return self._reply(200, {"left": {"level": -20}}, {"ETag": '"s1"', "Set-Cookie": "hub=1"})
        if self.path == "/v1/events":
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream")
            self.send_header("Transfer-Encoding", "chunked")
            self.end_headers()
            self._chunk(b'data: {"n":1}\n\n')
            FakeHub.release.wait(10)
            self._chunk(b'data: {"n":2}\n\n')
            self.wfile.write(b"0\r\n\r\n")
            self.close_connection = True
            return None
        return self._reply(404, {"error": "no such route"})

    def _with_body(self):
        body = self.rfile.read(int(self.headers.get("Content-Length") or 0))
        self._record(body)
        if self.path == "/v1/update/package":
            return self._reply(200, {"size": len(body), "sha256": hashlib.sha256(body).hexdigest()})
        return self._reply(202, {"echo": json.loads(body or b"null")})

    do_POST = do_PUT = do_DELETE = _with_body

    def log_message(self, *_):
        pass


def serve(handler):
    srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
    srv.daemon_threads = True
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    return srv


class Web(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.hub = serve(FakeHub)
        cls.srv = serve(ws.Handler)
        cls.port = cls.srv.server_address[1]
        cls.saved = dict(ws.cfg)
        cls.tmp = tempfile.TemporaryDirectory()
        cls.app = r = os.path.join(cls.tmp.name, "app")
        os.makedirs(os.path.join(r, "_expo", "static", "js"))
        for name, text in (("index.html", "<!doctype html><div id=root>app</div>"),
                           ("settings.html", "settings page"),
                           ("_expo/static/js/entry-abc.js", "console.log(1)")):
            with open(os.path.join(r, name), "w") as f:
                f.write(text)
        with open(os.path.join(cls.tmp.name, "secret-next-to-root.txt"), "w") as f:
            f.write("secret")

    @classmethod
    def tearDownClass(cls):
        for s in (cls.hub, cls.srv):
            s.shutdown()
            s.server_close()
        ws.cfg.clear()
        ws.cfg.update(cls.saved)
        cls.tmp.cleanup()

    def setUp(self):
        FakeHub.calls.clear()
        FakeHub.release.clear()
        ws.sessions.clear()
        ws.limiter.clear()
        ws.configure(PASSWORD, None, [], None)
        ws.cfg["health"] = lambda: (503, b'{"ok":false,"problems":["raw feed stale"]}')
        ws.cfg["hub"] = lambda: {"token": HUB_TOKEN}
        hub_port = self.hub.server_address[1]
        ws.cfg["connect"] = lambda hub, timeout: http.client.HTTPConnection("127.0.0.1", hub_port, timeout=timeout)

    def req(self, method, path, body=None, headers=None, origin=SITE, cookie=None):
        c = http.client.HTTPConnection("127.0.0.1", self.port, timeout=10)
        h = {"Host": "bedussi.test", **(headers or {})}
        if origin:
            h["Origin"] = origin
        if cookie:
            h["Cookie"] = f"other=1; {ws.COOKIE}={cookie}"
        if isinstance(body, (dict, list)):
            body = json.dumps(body).encode()
            h.setdefault("Content-Type", "application/json")
        c.request(method, path, body=body, headers=h)
        r = c.getresponse()
        data = r.read()
        c.close()
        return r, data

    def login(self):
        r, _ = self.req("POST", "/auth/login", {"password": PASSWORD})
        self.assertEqual(r.status, 200)
        return r.getheader("Set-Cookie").split(";")[0].split("=", 1)[1]

    # --- Login ---------------------------------------------------------------------

    def test_login_sets_a_strict_cookie(self):
        r, _ = self.req("POST", "/auth/login", {"password": PASSWORD})
        self.assertEqual(r.status, 200)
        c = r.getheader("Set-Cookie")
        for part in ("HttpOnly", "Secure", "SameSite=Strict", "Path=/"):
            self.assertIn(part, c)
        sid = c.split(";")[0].split("=", 1)[1]
        self.assertGreater(len(sid), 30)
        r, body = self.req("GET", "/auth/session", cookie=sid)
        self.assertEqual(json.loads(body), {"enabled": True, "loggedIn": True})
        r, body = self.req("GET", "/auth/session")
        self.assertEqual(json.loads(body), {"enabled": True, "loggedIn": False})

    def test_wrong_password(self):
        for body in ({"password": "nope"}, {"password": 1}, {}, [PASSWORD]):
            r, _ = self.req("POST", "/auth/login", body)
            self.assertEqual(r.status, 401, body)
            self.assertIsNone(r.getheader("Set-Cookie"))

    def test_login_needs_same_origin(self):
        for origin in (None, "https://evil.test", "null", "https://bedussi.test.evil.test"):
            r, _ = self.req("POST", "/auth/login", {"password": PASSWORD}, origin=origin)
            self.assertEqual(r.status, 403, origin)
        r, _ = self.req("POST", "/auth/login", {"password": PASSWORD},
                        headers={"Sec-Fetch-Site": "cross-site"})
        self.assertEqual(r.status, 403)
        # Behind a proxy that rewrites Host: X-Forwarded-Host, or a listed origin.
        r, _ = self.req("POST", "/auth/login", {"password": PASSWORD}, origin="https://bed.lan",
                        headers={"Host": "127.0.0.1:8080", "X-Forwarded-Host": "bed.lan"})
        self.assertEqual(r.status, 200)
        ws.configure(PASSWORD, None, ["https://other.lan/"], None)
        r, _ = self.req("POST", "/auth/login", {"password": PASSWORD}, origin="https://other.lan")
        self.assertEqual(r.status, 200)

    def test_login_is_rate_limited(self):
        for _ in range(ws.LOGIN_MAX_PER_CLIENT):
            self.assertEqual(self.req("POST", "/auth/login", {"password": "guess"})[0].status, 401)
        r, body = self.req("POST", "/auth/login", {"password": PASSWORD})
        self.assertEqual(r.status, 429)  # even the right password, until the window passes
        self.assertGreater(int(r.getheader("Retry-After")), 0)
        self.assertGreater(json.loads(body)["retryAfterSeconds"], 0)

    def test_limiter_window_and_total(self):
        lim = ws.Limiter(per_client=2, total=3, window_s=100)
        lim.fail("a", now=0)
        lim.fail("a", now=10)
        self.assertEqual(lim.retry_after("a", now=20), 81)
        self.assertEqual(lim.retry_after("b", now=20), 0)
        lim.fail("b", now=20)
        self.assertGreater(lim.retry_after("c", now=21), 0)  # three from everyone
        self.assertEqual(lim.retry_after("a", now=101), 0)  # the first has aged out

    def test_sessions_expire(self):
        s = ws.Sessions(ttl=100)
        sid = s.create(now=0)
        self.assertTrue(s.valid(sid, now=99))
        self.assertFalse(s.valid(sid, now=100))
        self.assertFalse(s.valid(sid + "x", now=1))
        self.assertFalse(s.valid("", now=1))
        self.assertNotIn(sid, s.items)  # only hashes are kept

    def test_logout(self):
        sid = self.login()
        self.assertEqual(self.req("GET", "/v1/state", cookie=sid)[0].status, 200)
        self.assertEqual(self.req("POST", "/auth/logout", cookie=sid, origin="https://evil.test")[0].status, 403)
        r, _ = self.req("POST", "/auth/logout", cookie=sid)
        self.assertEqual(r.status, 200)
        self.assertIn("Max-Age=0", r.getheader("Set-Cookie"))
        self.assertEqual(self.req("GET", "/v1/state", cookie=sid)[0].status, 401)

    def test_no_password_means_off_not_open(self):
        ws.configure(None, None, [], None)
        r, body = self.req("GET", "/auth/session")
        self.assertEqual(json.loads(body), {"enabled": False, "loggedIn": False})
        self.assertEqual(self.req("POST", "/auth/login", {"password": ""})[0].status, 503)
        self.assertEqual(self.req("GET", "/v1/state")[0].status, 503)
        self.assertEqual(FakeHub.calls, [])

    # --- /v1 needs a session ----------------------------------------------------------------

    def test_v1_without_a_session_is_401(self):
        for method, path, cookie in (("GET", "/v1/state", None), ("GET", "/v1/events", None),
                                     ("GET", "/v1/state", "made-up"), ("POST", "/v1/sides/left", None),
                                     ("DELETE", "/v1/alarms/1", "made-up"), ("GET", "/v1", None)):
            r, body = self.req(method, path, {"x": 1} if method == "POST" else None, cookie=cookie)
            self.assertEqual(r.status, 401, (method, path))
            self.assertEqual(json.loads(body)["error"], "login required")
        self.assertEqual(FakeHub.calls, [])

    def test_v1_writes_need_same_origin(self):
        sid = self.login()
        for origin in (None, "https://evil.test"):
            r, _ = self.req("POST", "/v1/sides/left", {"level": 10}, cookie=sid, origin=origin)
            self.assertEqual(r.status, 403, origin)
        self.assertEqual(FakeHub.calls, [])
        # Reads don't need an Origin (SameSite=Strict keeps the cookie off cross-site requests).
        self.assertEqual(self.req("GET", "/v1/state", cookie=sid, origin=None)[0].status, 200)

    # --- Pass-through --------------------------------------------------------------------------

    def test_get_passes_through_with_the_hub_token(self):
        sid = self.login()
        r, body = self.req("GET", "/v1/state?side=left&x=%20y", cookie=sid,
                           headers={"Authorization": "Bearer from-the-browser", "Accept": "application/json"})
        self.assertEqual(r.status, 200)
        self.assertEqual(json.loads(body), {"left": {"level": -20}})
        self.assertEqual(r.getheader("ETag"), '"s1"')
        self.assertIsNone(r.getheader("Set-Cookie"))  # the hub's headers are an allowlist
        call = FakeHub.calls[-1]
        self.assertEqual(call["path"], "/v1/state?side=left&x=%20y")
        self.assertEqual(call["headers"]["Authorization"], f"Bearer {HUB_TOKEN}")
        self.assertEqual(call["headers"]["Accept"], "application/json")
        self.assertNotIn("Cookie", call["headers"])
        self.assertNotIn(HUB_TOKEN.encode(), body)

    def test_status_and_body_unchanged(self):
        sid = self.login()
        r, body = self.req("POST", "/v1/sides/left", {"level": 10}, cookie=sid)
        self.assertEqual(r.status, 202)
        self.assertEqual(json.loads(body), {"echo": {"level": 10}})
        self.assertEqual(FakeHub.calls[-1]["body"], b'{"level": 10}')
        self.assertEqual(FakeHub.calls[-1]["headers"]["Content-Type"], "application/json")
        r, body = self.req("GET", "/v1/nope", cookie=sid)
        self.assertEqual((r.status, json.loads(body)), (404, {"error": "no such route"}))
        r, _ = self.req("DELETE", "/v1/alarms/7", cookie=sid)
        self.assertEqual(r.status, 202)
        self.assertEqual(FakeHub.calls[-1]["method"], "DELETE")

    def test_large_upload_streams_through(self):
        sid = self.login()
        blob = os.urandom(3 * 1024 * 1024 + 17)
        r, body = self.req("PUT", "/v1/update/package", blob, cookie=sid,
                           headers={"Content-Type": "application/octet-stream"})
        self.assertEqual(r.status, 200)
        self.assertEqual(json.loads(body), {"size": len(blob), "sha256": hashlib.sha256(blob).hexdigest()})

    def test_body_limits(self):
        sid = self.login()
        r, _ = self.req("PUT", "/v1/update/package", b"", cookie=sid,
                        headers={"Content-Length": str(ws.MAX_BODY + 1)})
        self.assertEqual(r.status, 413)
        self.assertEqual(FakeHub.calls, [])

    def test_events_stream_is_not_buffered(self):
        sid = self.login()
        c = http.client.HTTPConnection("127.0.0.1", self.port, timeout=5)
        c.request("GET", "/v1/events", headers={"Cookie": f"{ws.COOKIE}={sid}"})
        r = c.getresponse()
        self.assertEqual(r.status, 200)
        self.assertEqual(r.getheader("Content-Type"), "text/event-stream")
        self.assertEqual(r.getheader("X-Accel-Buffering"), "no")
        # The hub is holding its second event until release: the first must already be here.
        self.assertEqual(r.readline(), b'data: {"n":1}\n')
        self.assertEqual(r.readline(), b"\n")
        FakeHub.release.set()
        self.assertEqual(r.read(), b'data: {"n":2}\n\n')
        c.close()

    def test_hub_down_is_502_and_unpaired_is_503(self):
        sid = self.login()
        dead = http.server.ThreadingHTTPServer(("127.0.0.1", 0), FakeHub)
        port = dead.server_address[1]
        dead.server_close()
        ws.cfg["connect"] = lambda hub, timeout: http.client.HTTPConnection("127.0.0.1", port, timeout=timeout)
        r, body = self.req("GET", "/v1/state", cookie=sid)
        self.assertEqual(r.status, 502)
        self.assertEqual(json.loads(body)["error"], "hub unreachable")
        ws.cfg["hub"] = lambda: None
        self.assertEqual(self.req("GET", "/v1/state", cookie=sid)[0].status, 503)

    # --- Static web app and the dashboard -------------------------------------------------------------

    def test_spa_files_and_fallback(self):
        ws.configure(PASSWORD, self.app, [], None)
        r, body = self.req("GET", "/")
        self.assertEqual((r.status, body), (200, b"<!doctype html><div id=root>app</div>"))
        self.assertTrue(r.getheader("Content-Type").startswith("text/html"))
        self.assertEqual(r.getheader("Cache-Control"), "no-cache")
        r, body = self.req("GET", "/_expo/static/js/entry-abc.js")
        self.assertEqual(body, b"console.log(1)")
        self.assertIn("javascript", r.getheader("Content-Type"))
        self.assertIn("immutable", r.getheader("Cache-Control"))
        self.assertEqual(self.req("GET", "/settings")[1], b"settings page")
        for p in ("/night/2026-12-09", "/temperature?side=left", "/a/b/c/"):
            r, body = self.req("GET", p)
            self.assertEqual((r.status, body), (200, b"<!doctype html><div id=root>app</div>"), p)
        for p in ("/missing.png", "/_expo/static/js/gone.js"):
            self.assertEqual(self.req("GET", p)[0].status, 404, p)
        for p in ("/../secret-next-to-root.txt", "/%2e%2e/secret-next-to-root.txt",
                  "/..%2fsecret-next-to-root.txt", "/x/../../secret-next-to-root.txt"):
            r, body = self.req("GET", p)
            self.assertNotIn(b"secret", body, p)

    def test_no_dashboard_page_and_plain_root_without_a_web_app(self):
        ws.configure(PASSWORD, self.app, [], None)
        # /dashboard is gone: with a web app it is just another app route.
        self.assertEqual(self.req("GET", "/dashboard")[1], b"<!doctype html><div id=root>app</div>")
        self.assertEqual(self.req("GET", "/static/app.js")[0].status, 404)
        ws.configure(PASSWORD, None, [], None)
        r, body = self.req("GET", "/")
        self.assertEqual(r.status, 200)
        self.assertIn(b"No web app", body)
        self.assertEqual(self.req("GET", "/dashboard")[0].status, 404)
        # A web root without index.html counts as none.
        ws.configure(PASSWORD, os.path.join(self.app, "_expo"), [], None)
        self.assertIsNone(ws.cfg["web_root"])

    # --- /api and /files behind the session --------------------------------------------------------

    def test_data_needs_a_session_when_a_password_is_set(self):
        seen = []
        saved = ws.dashboard.handle
        ws.dashboard.handle = lambda h, path: (seen.append(path), ws._json(h, {"ok": True}))
        try:
            for p in ("/api/status", "/api/nights", "/api/night/2026-12-09", "/api/hub", "/files/raw/x.txt.gz"):
                r, body = self.req("GET", p)
                self.assertEqual(r.status, 401, p)
                self.assertEqual(json.loads(body)["error"], "login required")
                self.assertTrue(r.getheader("Content-Type").startswith("application/json"))
            self.assertEqual(self.req("POST", "/api/hub/update/check", {})[0].status, 401)
            self.assertEqual(seen, [])
            sid = self.login()
            for p in ("/api/status", "/files/raw/x.txt.gz"):
                self.assertEqual(self.req("GET", p, cookie=sid)[0].status, 200, p)
            self.assertEqual(seen, ["/api/status", "/files/raw/x.txt.gz"])
            # Writes need this site's own pages, like /v1.
            r, _ = self.req("POST", "/api/hub/update/check", {}, origin="https://evil.example", cookie=sid)
            self.assertEqual(r.status, 403)
            # No password: the web app is off and the data stays open, as before.
            ws.configure(None, None, [], None)
            self.assertEqual(self.req("GET", "/api/status")[0].status, 200)
        finally:
            ws.dashboard.handle = saved

    def test_health_stays_open(self):
        r, _ = self.req("GET", "/health")
        self.assertEqual(r.status, 503)  # the recorder's answer, not a login refusal

    def test_web_root_falls_back_to_the_built_in_export(self):
        with tempfile.TemporaryDirectory() as built_in:
            # No export in the image yet: nothing, so the dashboard keeps /.
            for value in (None, "", "  "):
                self.assertIsNone(ws.pick_web_root(value, built_in), repr(value))
            with open(os.path.join(built_in, "index.html"), "w") as f:
                f.write("<!doctype html>")
            # Unset or empty (the host's compose passes it empty): the image's export.
            for value in (None, "", "  "):
                self.assertEqual(ws.pick_web_root(value, built_in), built_in, repr(value))
            # Set: that folder wins, even over a built-in export.
            self.assertEqual(ws.pick_web_root(self.app, built_in), self.app)
            ws.configure(PASSWORD, ws.pick_web_root("", built_in), [], None)
            self.assertEqual(ws.cfg["web_root"], os.path.realpath(built_in))

    # --- /health --------------------------------------------------------------------------------------

    def test_desktop_stays_available_when_pod_is_offline(self):
        ws.configure(PASSWORD, self.app, [], None)
        r, body = self.req("GET", "/health")
        self.assertEqual(r.status, 503)
        self.assertEqual(json.loads(body)["problems"], ["raw feed stale"])

        # Run the image's actual probe. A 503 here removes the Traefik route.
        dockerfile = os.path.join(os.path.dirname(__file__), "Dockerfile")
        with open(dockerfile) as f:
            probe = next(line.strip()[4:] for line in f if line.strip().startswith("CMD "))
        subprocess.run(["sh", "-ec", probe], check=True, timeout=5,
                       env={**os.environ, "BEDUSSI_WEB_PORT": str(self.port)})
        r, body = self.req("GET", "/")
        self.assertEqual(r.status, 200)
        self.assertIn(b"<div id=root>", body)
        r, _ = self.req("GET", "/v1/state")
        self.assertEqual(r.status, 401)

    def test_health_passes_through(self):
        r, body = self.req("GET", "/health")
        self.assertEqual(r.status, 503)
        self.assertEqual(json.loads(body)["problems"], ["raw feed stale"])
        ws.configure(PASSWORD, None, [], "http://127.0.0.1:9/health")  # nothing listens there
        r, body = self.req("GET", "/health")
        self.assertEqual(r.status, 503)
        self.assertEqual(json.loads(body)["problems"], ["recorder not answering"])

    def test_recorder_serves_only_health(self):
        rec = serve(bl.HealthHandler)
        try:
            for p in ("/", "/api/status", "/dashboard", "/v1/state"):
                c = http.client.HTTPConnection("127.0.0.1", rec.server_address[1], timeout=5)
                c.request("GET", p)
                self.assertEqual(c.getresponse().status, 404, p)
                c.close()
        finally:
            rec.shutdown()
            rec.server_close()


class Supervisor(unittest.TestCase):
    """run.py with stand-in scripts: the web server restarts, the recorder decides."""

    def test_restarts_web_and_exits_with_the_recorder(self):
        here = os.path.dirname(os.path.abspath(__file__))
        with tempfile.TemporaryDirectory() as d:
            starts = os.path.join(d, "starts")
            with open(os.path.join(d, "bedussi_logger.py"), "w") as f:
                f.write("import sys, time\ntime.sleep(2.5)\nsys.exit(3)\n")
            with open(os.path.join(d, "webserver.py"), "w") as f:
                f.write(f"open({starts!r}, 'a').write('x')\nraise SystemExit(1)\n")
            code = textwrap.dedent(f"""
                import sys; sys.path.insert(0, {here!r})
                import run; run.HERE = {d!r}; run.main()
            """)
            p = subprocess.run([sys.executable, "-c", code], capture_output=True, timeout=30)
            self.assertEqual(p.returncode, 3)
            with open(starts) as f:
                self.assertGreaterEqual(len(f.read()), 2)  # died, came back
            self.assertIn(b"restarting in", p.stdout)


if __name__ == "__main__":
    unittest.main()
