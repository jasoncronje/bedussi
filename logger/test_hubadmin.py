"""Tests for hub diagnostics and updates (hubadmin.py), against a fake hub.

    python3 -m unittest discover -s logger

All data here is made up. Nothing goes online.
"""
import hashlib, http.client, http.server, json, os, sys, threading, unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import hubadmin as ha  # noqa: E402
import dashboard as db  # noqa: E402

BINARY = b"\x7fELF" + b"x" * 1000
MANIFEST = {"schema": 1, "name": "bedussi-hub", "version": "0.3.0", "channel": "stable",
            "target": "aarch64-unknown-linux-musl", "file": "bedussi-hub-0.3.0-aarch64-unknown-linux-musl",
            "size": len(BINARY), "sha256": hashlib.sha256(BINARY).hexdigest(), "minAppVersion": "0.1.0",
            "notes": "Made-up release", "keyId": "00", "signature": "00"}


class FakeHub:
    """Answers the hub routes hubadmin uses; records every call."""

    def __init__(self, switch_to="installed"):
        self.calls = []
        self.status = {"version": "0.2.0", "channel": "stable", "previous": "0.1.0", "package": None,
                       "pending": None, "last": None, "keyIds": ["00"]}
        self.switch_to = switch_to
        self.package_sha = None

    def __call__(self, method, path, body=None, headers=None, timeout=20):
        self.calls.append((method, path))
        if method == "GET" and path == "/v1/update":
            return 200, json.dumps(self.status).encode()
        if method == "GET" and path == "/v1/state":
            return 200, json.dumps(STATE).encode()
        if method == "GET" and path.startswith("/v1/logs"):
            return 200, json.dumps({"lines": ["ok", "frank: error reading"], "journalError": None, "version": "0.2.0",
                                    "mode": "control", "startedMs": 1000, "nowMs": ha.now_ms() + 3000,
                                    "frank": {"up": True}}).encode()
        if method == "GET" and path == "/v1/storage":
            return 200, b'{"retentionDays":30,"stats":{"fileBytes":123}}'
        if method == "GET" and path == "/v1/devices":
            return 500, b'{"error":"boom"}'
        if method == "PUT" and path == "/v1/update/package":
            self.package_sha = hashlib.sha256(body).hexdigest()
            return 200, json.dumps({"size": len(body), "sha256": self.package_sha}).encode()
        if method == "POST" and path == "/v1/update/install":
            m = json.loads(body)
            if m["sha256"] != self.package_sha:
                return 409, b'{"error":"package does not match"}'
            self._switch("install", m["version"])
            return 202, b'{"switching":true}'
        if method == "POST" and path == "/v1/update/rollback":
            self._switch("rollback", self.status["previous"])
            return 202, b'{"switching":true}'
        return 404, b'{"error":"not found"}'

    def _switch(self, kind, to):
        frm = self.status["version"]
        if self.switch_to == "installed":
            self.status.update(version=to, previous=frm)
            self.status["last"] = {"result": "installed", "kind": kind, "from": frm, "to": to, "atMs": 5}
        else:
            self.status["last"] = {"result": "rolledBack", "kind": kind, "from": to, "to": frm, "atMs": 5,
                                   "reason": "did not confirm"}


NOW = 1_800_000_000_000
STATE = {"hub": {"version": "0.2.0", "mode": "control"},
         "left": {"waterC": 21.5, "bedC": {"center": 30.1}, "presence": {"status": "good"}},
         "right": {"presence": {"status": "noisy"}},
         "water": {"hasWater": True, "needsPriming": True, "isPriming": False, "level": 0.5},
         "frank": {"up": True, "connected": True},
         "clock": {"trusted": True, "reason": "ntp", "ntpSynced": True},
         "base": {"connected": False},
         "dailyPrime": {"enabled": True, "last": {"outcome": "failed", "date": "2026-12-09", "reason": "no water"}},
         "meta": {"natsConnected": True, "lastMessageMs": NOW - 1000, "frankHeartbeatMs": NOW - 2000}}


def releases(*tags):
    return [{"tag_name": t, "draft": False, "html_url": f"https://example.invalid/{t}",
             "assets": [{"name": "manifest.json", "browser_download_url": f"https://example.invalid/{t}/manifest.json"},
                        {"name": MANIFEST["file"], "browser_download_url": f"https://example.invalid/{t}/bin"}]}
            for t in tags]


def reset():
    ha._offer.update(checkedMs=None, channel=None, release=None, error=None)
    ha._job.update(kind=None, step=None, running=False, error=None, result=None, startedMs=None, endedMs=None)


class Versions(unittest.TestCase):
    def test_semver_order(self):
        order = ["0.1.0", "0.2.0", "0.3.0-nightly.20261210", "0.3.0-nightly.20261211",
                 "0.3.0-nightly.20261211.2", "0.3.0", "0.10.0"]
        self.assertEqual(sorted(order, key=ha.version_key), order)
        self.assertTrue(ha.newer("v0.3.0", "0.2.0"))
        self.assertFalse(ha.newer("0.2.0", "0.2.0"))
        self.assertTrue(ha.newer("0.2.0", "0.2.0-dev.gabc"))
        self.assertTrue(ha.newer("0.2.0", "garbage"))
        self.assertIsNone(ha.parse_version("1.2"))

    def test_pick_by_channel(self):
        rs = releases("v0.2.0", "v0.3.0-nightly.20261210", "v0.1.0", "v0.4.0-rc.1")
        rs.append({"tag_name": "v9.0.0", "draft": True, "assets": rs[0]["assets"]})
        self.assertEqual(ha.pick_release(rs, "stable")["tag_name"], "v0.2.0")
        self.assertEqual(ha.pick_release(rs, "nightly")["tag_name"], "v0.3.0-nightly.20261210")
        self.assertIsNone(ha.pick_release([], "stable"))


class Diagnostics(unittest.TestCase):
    def test_checks(self):
        c = {x["name"]: x for x in ha.checks_from_state(STATE, NOW)}
        self.assertTrue(c["Bed controller (frank)"]["ok"])
        self.assertTrue(c["Sensor messages (NATS)"]["ok"])
        self.assertEqual(c["Water"]["value"], "Needs priming")
        self.assertFalse(c["Water"]["ok"])
        self.assertTrue(c["Left sensors"]["ok"])
        self.assertIn("bed 30.1 °C", c["Left sensors"]["detail"])
        self.assertFalse(c["Right sensors"]["ok"])
        self.assertFalse(c["Base"]["ok"])
        self.assertFalse(c["Daily prime"]["ok"])
        self.assertNotIn("Speaker", c)

    def test_stale_heartbeat_fails(self):
        s = json.loads(json.dumps(STATE))
        s["meta"]["frankHeartbeatMs"] = NOW - 120_000
        c = {x["name"]: x for x in ha.checks_from_state(s, NOW)}
        self.assertFalse(c["Bed controller (frank)"]["ok"])

    def test_diagnostics_keeps_going_past_errors(self):
        ha.configure(FakeHub())
        d = ha.diagnostics()
        self.assertIn("devices", d["errors"])
        self.assertEqual(d["storage"]["stats"]["fileBytes"], 123)
        self.assertEqual(d["logs"]["problems"], 1)
        self.assertGreater(d["clockOffsetMs"], 2000)
        self.assertTrue(d["checks"])
        self.assertFalse(d["adminEnabled"])


class Updates(unittest.TestCase):
    def setUp(self):
        reset()
        self.hub = FakeHub()
        ha.configure(self.hub, "s3cret")
        self.orig_fetch = ha.fetch
        files = {"https://api.github.com/repos/" + ha.REPO + "/releases?per_page=30":
                 json.dumps(releases("v0.3.0", "v0.2.0")).encode(),
                 "https://example.invalid/v0.3.0/manifest.json": json.dumps(MANIFEST).encode(),
                 "https://example.invalid/v0.3.0/bin": BINARY}
        self.files = files
        ha.fetch = lambda url, limit=0, timeout=0: files[url]

    def tearDown(self):
        ha.fetch = self.orig_fetch

    def offer(self):
        o = ha.check_release("stable", force=True)
        self.assertIsNone(o["error"])
        return o

    def test_check_offers_newer(self):
        self.offer()
        v = ha.update_view()
        self.assertEqual(v["offer"]["release"]["version"], "0.3.0")
        self.assertTrue(v["offer"]["release"]["newer"])
        self.assertNotIn("manifestText", v["offer"]["release"])

    def test_install(self):
        self.offer()
        ha.start_job("install", lambda: None)  # mark running like start_job does
        ha.run_install("0.3.0", download=lambda url, limit=0, timeout=0: self.files[url], sleep=lambda s: None)
        self.assertIsNone(ha._job["error"])
        self.assertEqual(ha._job["result"]["to"], "0.3.0")
        self.assertFalse(ha._job["running"])
        self.assertIn(("PUT", "/v1/update/package"), self.hub.calls)

    def test_install_refuses_bad_download(self):
        self.offer()
        ha.run_install("0.3.0", download=lambda url, limit=0, timeout=0: BINARY + b"!", sleep=lambda s: None)
        self.assertIn("does not match", ha._job["error"])
        self.assertNotIn(("PUT", "/v1/update/package"), self.hub.calls)

    def test_install_refuses_unoffered_version(self):
        self.offer()
        ha.run_install("0.9.0", sleep=lambda s: None)
        self.assertIn("no longer on offer", ha._job["error"])

    def test_rollback_reports_hub_result(self):
        self.hub.switch_to = "rolledBack"
        ha.run_rollback(sleep=lambda s: None)
        self.assertEqual(ha._job["result"]["result"], "rolledBack")


class Routes(unittest.TestCase):
    """POSTs through the real handler: the token gates install and rollback."""

    @classmethod
    def setUpClass(cls):
        import webserver as ws

        ws.configure()
        cls.srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), ws.Handler)
        threading.Thread(target=cls.srv.serve_forever, daemon=True).start()

    @classmethod
    def tearDownClass(cls):
        cls.srv.shutdown()

    def setUp(self):
        reset()
        self.hub = FakeHub()

    def post(self, path, token=None, body=b"{}"):
        c = http.client.HTTPConnection("127.0.0.1", self.srv.server_address[1], timeout=5)
        h = {"Content-Type": "application/json"}
        if token is not None:
            h["X-Admin-Token"] = token
        c.request("POST", path, body, h)
        r = c.getresponse()
        return r.status, json.loads(r.read())

    def test_off_without_token(self):
        ha.configure(self.hub, None)
        self.assertEqual(self.post("/api/hub/update/rollback", "x")[0], 403)
        self.assertNotIn(("POST", "/v1/update/rollback"), self.hub.calls)

    def test_wrong_token(self):
        ha.configure(self.hub, "s3cret")
        self.assertEqual(self.post("/api/hub/update/rollback", "nope")[0], 401)
        self.assertEqual(self.post("/api/hub/update/rollback")[0], 401)
        self.assertNotIn(("POST", "/v1/update/rollback"), self.hub.calls)

    def test_install_needs_version(self):
        ha.configure(self.hub, "s3cret")
        self.assertEqual(self.post("/api/hub/update/install", "s3cret")[0], 400)

    def test_get_hub(self):
        ha.configure(self.hub, "s3cret")
        db.configure("/nonexistent")
        c = http.client.HTTPConnection("127.0.0.1", self.srv.server_address[1], timeout=5)
        c.request("GET", "/api/hub/update")
        r = c.getresponse()
        body = json.loads(r.read())
        self.assertEqual(r.status, 200)
        self.assertTrue(body["adminEnabled"])
        self.assertEqual(body["status"]["version"], "0.2.0")


if __name__ == "__main__":
    unittest.main()
