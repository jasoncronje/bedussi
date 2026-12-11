"""Tests for the data logger. Run from the repo root or logger/:

    python3 -m unittest discover -s logger
"""
import json
import gzip, json, os, sys, tempfile, time, unittest
from datetime import date, datetime
from zoneinfo import ZoneInfo

os.environ["TZ"] = "America/Los_Angeles"
time.tzset()
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import bedussi_logger as bl  # noqa: E402

LA = ZoneInfo("America/Los_Angeles")


def at(*args, tz=LA):
    return datetime(*args, tzinfo=tz).timestamp()


class Lines(unittest.TestCase):
    def test_raw_line_keeps_the_hubs_ms(self):
        self.assertEqual(bl.raw_line(1796911899526, "rawmem.piezo", "a1ff"),
                         b"1796911899526 rawmem.piezo a1ff\n")

    def test_hour_name_is_utc(self):
        ms = int(at(2026, 12, 9, 23, 30) * 1000)  # 07:30 UTC on the 10th
        self.assertEqual(bl.hour_name("night", ms, ".txt.gz"), "night-20261210T07Z.txt.gz")

    def test_hourly_splits_on_utc_hours(self):
        with tempfile.TemporaryDirectory() as d:
            h = bl.Hourly(d, "night", ".txt.gz")
            base = int(datetime(2026, 12, 10, 7, 59, 59, tzinfo=ZoneInfo("UTC")).timestamp() * 1000)
            h.write(base, b"a\n")
            h.write(base + 1000, b"b\n")
            h.close()
            self.assertEqual(sorted(os.listdir(d)), ["night-20261210T07Z.txt.gz", "night-20261210T08Z.txt.gz"])


class Health(unittest.TestCase):
    def setUp(self):
        self.saved = dict(bl.health)

    def tearDown(self):
        bl.health.clear()
        bl.health.update(self.saved)

    def report(self, raw_age, ev_age, free=100e9):
        now = 1_000_000.0
        bl.health["lastRawAt"] = None if raw_age is None else now - raw_age
        bl.health["lastEventsLineAt"] = None if ev_age is None else now - ev_age
        return bl.health_report(now=now, free=int(free))

    def test_ok_when_both_streams_fresh_and_disk_free(self):
        ok, body = self.report(1, 10)
        self.assertTrue(ok)
        self.assertEqual(body["problems"], [])
        self.assertEqual(body["freeBytes"], int(100e9))

    def test_events_stale(self):
        ok, body = self.report(1, bl.STALE_S + 1)
        self.assertFalse(ok)
        self.assertEqual(body["problems"], ["events stream stale"])

    def test_never_connected(self):
        ok, body = self.report(None, None)
        self.assertFalse(ok)
        self.assertEqual(body["problems"], ["raw feed stale", "events stream stale"])

    def test_disk_low(self):
        ok, body = self.report(1, 1, free=bl.MIN_FREE_BYTES - 1)
        self.assertFalse(ok)
        self.assertEqual(body["problems"], ["disk low"])


class HubArchive(unittest.TestCase):
    def test_day_bounds_follow_dst(self):
        s, e = bl.local_day_bounds(date(2026, 11, 1))  # fall back: 25 h
        self.assertEqual(e - s, 25 * 3_600_000)
        s, e = bl.local_day_bounds(date(2026, 12, 10))
        self.assertEqual(s, int(at(2026, 12, 10) * 1000))
        self.assertEqual(e - s, 24 * 3_600_000)

    def test_metrics_once_per_day_and_not_before_the_day_settles(self):
        calls = []

        def get(path):
            calls.append(path)
            return {"uncalibrated": True, "windowSecs": 10, "points": [{"side": "left"}]}

        with tempfile.TemporaryDirectory() as d:
            now = at(2026, 12, 10, 0, 30)  # yesterday ended 30 min ago: not yet
            done = bl.archive_metrics(get, d, now)
            self.assertEqual(len(done), bl.ARCHIVE_DAYS - 1)
            self.assertEqual(done[-1], date(2026, 12, 8))
            now = at(2026, 12, 10, 7, 0)
            self.assertEqual(bl.archive_metrics(get, d, now), [date(2026, 12, 9)])
            self.assertEqual(bl.archive_metrics(get, d, now), [])  # idempotent
            self.assertEqual(len(calls), bl.ARCHIVE_DAYS)
            s, e = bl.local_day_bounds(date(2026, 12, 9))
            self.assertEqual(calls[-1], f"/v1/metrics?fromMs={s}&toMs={e}")
            with gzip.open(os.path.join(d, "metrics-2026-12-09.json.gz"), "rt") as f:
                saved = json.load(f)
            self.assertEqual(saved["metrics"]["points"], [{"side": "left"}])
            self.assertEqual((saved["fromMs"], saved["toMs"]), (s, e))

    def test_sessions_deduped_by_id(self):
        reply = {"sessions": [{"id": 3, "inMs": 30}, {"id": 2, "inMs": 20}]}
        with tempfile.TemporaryDirectory() as d:
            self.assertEqual(bl.archive_sessions(lambda _: reply, d), 2)
            reply["sessions"].insert(0, {"id": 4, "inMs": 40})
            self.assertEqual(bl.archive_sessions(lambda _: reply, d), 1)
            self.assertEqual(bl.archive_sessions(lambda _: reply, d), 0)
            with open(os.path.join(d, "sessions.jsonl")) as f:
                ids = [json.loads(line)["id"] for line in f]
            self.assertEqual(ids, [2, 3, 4])


class EightSleep(unittest.TestCase):
    def test_waits_for_late_morning(self):
        self.assertIsNone(bl.eightsleep_range(None, at(2026, 12, 10, 9, 0)))

    def test_last_three_days_once_a_day(self):
        now = at(2026, 12, 10, 11, 0)
        self.assertEqual(bl.eightsleep_range("2026-12-09", now), (date(2026, 12, 8), date(2026, 12, 10)))
        self.assertIsNone(bl.eightsleep_range("2026-12-10", now))

    def test_catches_up_missed_days(self):
        now = at(2026, 12, 10, 11, 0)
        self.assertEqual(bl.eightsleep_range("2026-12-05", now), (date(2026, 12, 5), date(2026, 12, 10)))
        self.assertEqual(bl.eightsleep_range("2026-01-01", now)[0], date(2026, 11, 10))

    def test_pull_module_loads_and_is_off_without_credentials(self):
        es = bl.eightsleep_module()
        old = {k: os.environ.pop(k, None) for k in ("EIGHT_SLEEP_USERNAME", "EIGHT_SLEEP_PASSWORD")}
        try:
            self.assertIsNone(es.credentials())
        finally:
            os.environ.update({k: v for k, v in old.items() if v is not None})


class SleepShadow(unittest.TestCase):
    """The sleep detector's shadow run hooks into the feeds and into /health."""

    def setUp(self):
        self.saved = (bl.shadow, list(bl.RAW_CONSUMERS), list(bl.STATE_CONSUMERS), bl.DATA,
                      os.environ.get("BEDUSSI_SLEEP"))
        self.tmp = tempfile.TemporaryDirectory()
        bl.DATA = self.tmp.name

    def tearDown(self):
        bl.shadow, raw, st, bl.DATA, env = self.saved
        bl.RAW_CONSUMERS[:] = raw
        bl.STATE_CONSUMERS[:] = st
        os.environ.pop("BEDUSSI_SLEEP", None)
        if env is not None:
            os.environ["BEDUSSI_SLEEP"] = env
        self.tmp.cleanup()

    def test_off_by_setting(self):
        os.environ["BEDUSSI_SLEEP"] = "0"
        bl.shadow = None
        bl.start_shadow()
        self.assertIsNone(bl.shadow)
        self.assertEqual(bl.health_report(now=1.0, free=1)[1]["sleepShadow"], {"enabled": False})

    def test_on_by_default_and_reported_in_health(self):
        os.environ.pop("BEDUSSI_SLEEP", None)
        bl.shadow = None
        bl.start_shadow().join(10)  # the catch-up thread: nothing on disk, done at once
        self.assertIsNotNone(bl.shadow)
        self.assertEqual(bl.RAW_CONSUMERS[-1], bl.shadow.on_raw)
        self.assertEqual(bl.STATE_CONSUMERS[-1], bl.shadow.on_state)
        body = bl.health_report(now=1.0, free=1)[1]["sleepShadow"]
        self.assertEqual((body["enabled"], body["epochs"], body["errors"], body["catchingUp"]), (True, 0, 0, False))
        # Whatever the feeds hand over, the hooks do not raise.
        bl.shadow.on_raw(1, 1796972400000, "rawmem.sens.piezo", "zz")
        bl.shadow.on_state(1796972400000, "{}")

    def test_the_start_does_not_wait_for_the_catch_up(self):
        # Replaying tonight's files takes a minute; the feeds and /health start meanwhile.
        import threading
        import sleepdetect
        started, go = threading.Event(), threading.Event()
        real = sleepdetect.catch_up

        def slow(sh, now=None):
            started.set()
            go.wait(10)
            real(sh, now)
        sleepdetect.catch_up = slow
        os.environ.pop("BEDUSSI_SLEEP", None)
        bl.shadow = None
        try:
            t = bl.start_shadow()  # returns while the replay is still running
            self.assertTrue(started.wait(10))
            self.assertTrue(t.is_alive())
            self.assertEqual(bl.RAW_CONSUMERS[-1], bl.shadow.on_raw)
            body = bl.health_report(now=1.0, free=1)[1]["sleepShadow"]
            self.assertEqual((body["enabled"], body["catchingUp"]), (True, True))
            # The live feed is taken, kept for later, and no verdict goes out yet.
            bl.shadow.on_state(1796972400000, "{}")
            self.assertEqual(len(bl.shadow._held), 1)
            self.assertFalse(bl.post_verdicts({}, lambda *_: self.fail("posted while catching up")))
        finally:
            go.set()
            sleepdetect.catch_up = real
        t.join(10)
        self.assertFalse(t.is_alive())
        self.assertFalse(bl.health_report(now=1.0, free=1)[1]["sleepShadow"]["catchingUp"])
        self.assertEqual(len(bl.shadow._held), 0)

    def test_verdicts_are_posted_to_the_hub_once_each(self):
        class Fake:
            def take_verdicts(self, rule):
                return [{"side": "left", "state": "asleep", "atMs": 5, "sinceMs": 1}] if rule == "still-15" else []
        calls, answer = [], [200]
        def request(hub, method, path, body, headers, timeout):
            calls.append((method, path, json.loads(body)))
            return answer[0], b"{}"
        bl.shadow = Fake()
        bl.verdict_status.update(posted=0, lastPostAt=None, lastError=None)
        self.assertTrue(bl.post_verdicts({}, request))
        self.assertEqual(calls, [("POST", "/v1/sleep/verdicts", {"detector": "still-15", "verdicts": [
            {"side": "left", "state": "asleep", "atMs": 5, "sinceMs": 1}]})])
        # A hub from before the route: said once, and it keeps trying.
        answer[0] = 404
        self.assertFalse(bl.post_verdicts({}, request))
        self.assertIn("404", bl.verdict_status["lastError"])
        self.assertEqual(bl.verdict_status["posted"], 1)
        bl.shadow = None
        self.assertFalse(bl.post_verdicts({}, request))
        self.assertEqual(len(calls), 2)


if __name__ == "__main__":
    unittest.main()
