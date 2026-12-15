"""Tests for the dashboard: summaries from synthetic files, and the routes.

    python3 -m unittest discover -s logger

All data here is made up.
"""
import gzip, http.client, json, math, os, sys, tempfile, threading, time, unittest
from datetime import date, datetime, timedelta, timezone
from zoneinfo import ZoneInfo

os.environ["TZ"] = "America/Los_Angeles"
time.tzset()
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import bedussi_logger as bl  # noqa: E402
import dashboard as db  # noqa: E402
import webserver as ws  # noqa: E402

LA = ZoneInfo("America/Los_Angeles")
NIGHT = date(2026, 12, 7)


def ms_at(day, h, m=0, s=0):
    return int(datetime(day.year, day.month, day.day, h, m, s, tzinfo=LA).timestamp() * 1000)


def utc_name(prefix, ms, suffix):
    return f"{prefix}-{time.strftime('%Y%m%dT%HZ', time.gmtime(ms / 1000))}{suffix}"


def state(in_left, on=True, ringing=False, schedule=1):
    side = lambda p: {"isOn": on, "targetLevel": -20, "currentLevel": -18, "waterC": 24.5,
                      "bedC": {"center": 30.0 if p else 26.0, "inner": 29.0},
                      "presence": {"center": 3000.0 if p else 1300.0, "inner": 3400.0 if p else 1500.0}}
    return {"hub": {"mode": "control"}, "left": side(in_left), "right": side(False),
            "room": {"ambientC": 21.0},
            "alarmRingingUntilMs": [1 if ringing else None, None],
            "presence": {"left": {"state": "in" if in_left else "out"}, "right": {"state": "out"}},
            "profiles": [{"night": {"bedtime": {"minutes": 1290 + schedule}}}]}


def make_night(data, day=NIGHT, gap=(ms_at(NIGHT, 23, 0), ms_at(NIGHT, 23, 5)), old_first_hour=True):
    """A synthetic night: raw records every 10 s from 20:00 to 08:00 (none in
    `gap`), a state line every 5 s (left in bed 22:00-02:00 and 02:10-06:30, an
    alarm at 06:15, a schedule edit at 21:00), hub metrics, Eight Sleep, gaps.log.
    The first raw and state hours use the old (local hour) names and lines."""
    raw, st = os.path.join(data, "raw"), os.path.join(data, "state")
    os.makedirs(raw, exist_ok=True)
    os.makedirs(st, exist_ok=True)
    start, end = ms_at(day, 20), ms_at(day + timedelta(days=1), 8)
    first_hour_end = start + 3_600_000
    outs = {}

    def out(path):
        if path not in outs:
            outs[path] = gzip.open(path, "at")
        return outs[path]

    for ms in range(start, end, 10_000):
        if gap[0] <= ms < gap[1]:
            continue
        if old_first_hour and ms < first_hour_end:
            name = f"night-{datetime.fromtimestamp(ms / 1000).strftime('%Y%m%d-%H')}.txt.gz"
            out(os.path.join(raw, name)).write(time.strftime("%H:%M:%S", time.gmtime(ms / 1000)) + " rawmem.piezo a1\n")
        else:
            out(os.path.join(raw, utc_name("night", ms, ".txt.gz"))).write(f"{ms} rawmem.piezo a1\n")
    in1 = (ms_at(day, 22), ms_at(day + timedelta(days=1), 2))
    in2 = (ms_at(day + timedelta(days=1), 2, 10), ms_at(day + timedelta(days=1), 6, 30))
    alarm = (ms_at(day + timedelta(days=1), 6, 15), ms_at(day + timedelta(days=1), 6, 16))
    for ms in range(start, end, 5_000):
        s = state(in1[0] <= ms < in1[1] or in2[0] <= ms < in2[1], ringing=alarm[0] <= ms < alarm[1],
                  schedule=2 if ms >= ms_at(day, 21) else 1)
        if old_first_hour and ms < first_hour_end:
            name = f"state-{datetime.fromtimestamp(ms / 1000).strftime('%Y%m%d-%H')}.jsonl.gz"
        else:
            name = utc_name("state", ms, ".jsonl.gz")
        out(os.path.join(st, name)).write(json.dumps({"ms": ms, "state": s}) + "\n")
    for f in outs.values():
        f.close()
    # Use the synthetic night's clock so the files settle before Summary.now.
    old = end / 1000
    for folder in (raw, st):
        for n in os.listdir(folder):
            os.utime(os.path.join(folder, n), (old, old))

    hub = os.path.join(data, "hub")
    os.makedirs(hub, exist_ok=True)
    for d in (day, day + timedelta(days=1)):
        lo, hi = bl.local_day_bounds(d)
        pts = []
        for ms in range(max(lo, in1[0]), min(hi, in2[1]), 10_000):
            pts.append({"side": "left", "startMs": ms, "hr": 60 + 5 * math.sin(ms / 3e6), "hrQuality": 0.7,
                        "br": 14.0, "brQuality": 0.6, "hrv": 40.0, "hrvQuality": 0.5, "bedTemp": 30.0})
            pts.append({"side": "right", "startMs": ms, "hr": None, "hrQuality": 0.0, "br": None,
                        "brQuality": 0.0, "hrv": None, "hrvQuality": 0.0, "bedTemp": 26.0})
        with gzip.open(os.path.join(hub, f"metrics-{d.isoformat()}.json.gz"), "wt") as f:
            json.dump({"day": d.isoformat(), "fromMs": lo, "toMs": hi,
                       "metrics": {"uncalibrated": True, "windowSecs": 10, "points": pts}}, f)

    es = os.path.join(data, "eightsleep", "user0")
    os.makedirs(es, exist_ok=True)
    iso = lambda ms: datetime.fromtimestamp(ms / 1000, timezone.utc).strftime("%Y-%m-%dT%H:%M:%S.000Z")
    hr = [[iso(ms), 62] for ms in range(in1[0], in2[1], 300_000)]
    with open(os.path.join(es, f"{(day + timedelta(days=1)).isoformat()}.json"), "w") as f:
        json.dump({"score": 88, "sessions": [{
            "device": {"side": "left"}, "presenceStart": iso(in1[0]), "presenceEnd": iso(in2[1]),
            "stageSummary": {"sleepDuration": 27000},
            "timeseries": {"heartRate": hr, "nemeanRespiratoryRate": [[iso(in1[0] + 3_600_000), 13.5]],
                           "rmssd": [[iso(in1[0] + 600_000), 38.0], ["bad", 1]]}}]}, f)
    with open(os.path.join(data, "gaps.log"), "a") as f:
        f.write("2020-01-01 00:00:00 raw: long ago\n")
        f.write(datetime.fromtimestamp(gap[0] / 1000).strftime("%Y-%m-%d %H:%M:%S") + " raw: hub kept from seq 1\n")
    return {"in1": in1, "in2": in2, "alarm": alarm}


class Files(unittest.TestCase):
    def test_file_hour_new_names_are_utc_old_ones_local(self):
        kind, ms, fmt = db.file_hour("night-20261208T05Z.txt.gz")
        self.assertEqual((kind, fmt), ("raw", "new"))
        self.assertEqual(ms, int(datetime(2026, 12, 8, 5, tzinfo=timezone.utc).timestamp() * 1000))
        kind, ms, fmt = db.file_hour("state-20261207-21.jsonl.gz")
        self.assertEqual((kind, fmt), ("state", "old"))
        self.assertEqual(ms, ms_at(NIGHT, 21))
        self.assertIsNone(db.file_hour("night-20261208T05Z.txt.gz.tmp"))
        self.assertIsNone(db.file_hour("../night-20261208T05Z.txt.gz"))

    def test_night_runs_noon_to_noon(self):
        self.assertEqual(db.night_of(ms_at(NIGHT, 12)), NIGHT)
        self.assertEqual(db.night_of(ms_at(NIGHT + timedelta(days=1), 11, 59)), NIGHT)
        self.assertEqual(db.night_of(ms_at(NIGHT, 11, 59)), NIGHT - timedelta(days=1))

    def test_old_raw_line_time_is_dated_from_the_file_hour(self):
        start = ms_at(NIGHT, 23)  # 07:00 UTC on the 8th
        self.assertEqual(db.raw_line_ms("07:00:05 rawmem.x ab", start, "old"), start + 5000)
        self.assertEqual(db.raw_line_ms("1796900000123 rawmem.x ab", 0, "new"), 1796900000123)

    def test_safe_data_file_refuses_anything_but_hour_files(self):
        with tempfile.TemporaryDirectory() as d:
            os.makedirs(os.path.join(d, "raw"))
            good = "night-20261208T05Z.txt.gz"
            open(os.path.join(d, "raw", good), "w").close()
            open(os.path.join(d, "gaps.log"), "w").close()
            self.assertEqual(db.safe_data_file(d, "raw", good), os.path.realpath(os.path.join(d, "raw", good)))
            for kind, name in (("raw", "../gaps.log"), ("raw", "..%2Fgaps.log"), ("hub", good),
                               ("raw", "night-20261208T06Z.txt.gz"), ("state", good), ("raw", "")):
                self.assertIsNone(db.safe_data_file(d, kind, name), (kind, name))
            # A symlink that looks like an hour file but points outside is refused.
            os.symlink("/etc/hosts", os.path.join(d, "raw", "night-20261208T07Z.txt.gz"))
            self.assertIsNone(db.safe_data_file(d, "raw", "night-20261208T07Z.txt.gz"))


class Summary(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        cls.data = cls.tmp.name
        cls.t = make_night(cls.data)
        cls.now = ms_at(NIGHT + timedelta(days=3), 12) / 1000
        cls.s = db.build_summary(cls.data, NIGHT, now=cls.now)

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def test_window_and_grid(self):
        s = self.s
        self.assertEqual(s["window"]["fromMs"], ms_at(NIGHT, 18))
        self.assertEqual(s["window"]["toMs"], ms_at(NIGHT + timedelta(days=1), 12))
        self.assertEqual(len(s["series"]["x"]), 18 * 3600 // 30)
        for k, col in s["series"].items():
            self.assertEqual(len(col), len(s["series"]["x"]), k)

    def test_coverage_finds_the_gap_and_the_unrecorded_hours(self):
        c = self.s["coverage"]
        self.assertEqual(c["minutes"], 18 * 60)
        self.assertEqual(c["covered"], 12 * 60 - 5)  # 20:00-08:00 less the 5 min gap
        self.assertIn([ms_at(NIGHT, 23), ms_at(NIGHT, 23, 5)], c["gaps"])
        self.assertEqual(c["gaps"][0], [ms_at(NIGHT, 18), ms_at(NIGHT, 20)])  # before recording began
        self.assertEqual(self.s["records"], 12 * 360 - 30)

    def test_in_bed_from_presence_states(self):
        ib = self.s["inBed"]
        self.assertEqual(ib["source"], "state")
        left = ib["sides"]["left"]
        self.assertEqual(left["stretches"], [list(self.t["in1"]), list(self.t["in2"])])
        self.assertEqual(left["exits"], 1)
        self.assertEqual(left["inBedMs"], (4 * 60 + 4 * 60 + 20) * 60_000)
        self.assertNotIn("right", ib["sides"])

    def test_sessions_win_over_states(self):
        with tempfile.TemporaryDirectory() as d:
            make_night(d)
            with open(os.path.join(d, "hub", "sessions.jsonl"), "w") as f:
                f.write(json.dumps({"id": 1, "who": "bed", "inMs": ms_at(NIGHT, 22), "outMs": ms_at(NIGHT, 23),
                                    "inBedMs": 3_000_000, "exits": 2, "stretches": [[1, 2]]}) + "\n")
                f.write(json.dumps({"id": 2, "who": "bed", "inMs": ms_at(NIGHT, 10)}) + "\n")  # the night before
            s = db.build_summary(d, NIGHT, now=self.now)
            self.assertEqual(s["inBed"]["source"], "sessions")
            self.assertEqual(s["inBed"]["sides"], {"bed": {"inBedMs": 3_000_000, "exits": 2, "stretches": [[1, 2]],
                                                           "inMs": ms_at(NIGHT, 22), "outMs": ms_at(NIGHT, 23)}})

    def test_state_series_and_markers(self):
        s = self.s
        i = (ms_at(NIGHT, 23) - s["window"]["fromMs"]) // 30_000
        self.assertEqual(s["series"]["left.presenceCenter"][i], 3000.0)
        self.assertEqual(s["series"]["right.presenceCenter"][i], 1300.0)
        self.assertEqual(s["series"]["left.targetLevel"][i], -20)
        self.assertIsNone(s["series"]["left.bedC"][0])  # 18:00: nothing recorded yet
        texts = [m[1] for m in s["markers"]]
        self.assertIn("Alarm left", texts)
        self.assertIn([ms_at(NIGHT, 21), "Schedule changed"], s["markers"])
        self.assertEqual(texts.count("Schedule changed"), 1)  # no repeat at each hour boundary

    def test_vitals_and_eight_sleep(self):
        s = self.s
        self.assertEqual(s["sources"], {"state": True, "metrics": "archive", "eightSleep": True, "movement": None})
        i = (ms_at(NIGHT, 23) - s["window"]["fromMs"]) // 30_000
        self.assertIsNotNone(s["series"]["left.hr"][i])
        self.assertIsNone(s["series"]["right.hr"][i])
        self.assertEqual(s["series"]["left.hrv"][i], 40.0)
        self.assertEqual(sum(v is not None for v in s["series"]["es.hr"]), len(range(self.t["in1"][0], self.t["in2"][1], 300_000)))
        self.assertEqual(sum(v is not None for v in s["series"]["es.hrv"]), 1)
        self.assertEqual(s["eightSleep"][0]["score"], 88)
        self.assertEqual(s["eightSleep"][0]["side"], "left")

    def test_a_line_missing_a_field_is_not_a_change(self):
        with tempfile.TemporaryDirectory() as d:
            os.makedirs(os.path.join(d, "state"))
            ms = ms_at(NIGHT, 22)
            path = os.path.join(d, "state", utc_name("state", ms, ".jsonl.gz"))
            partial = state(True)
            del partial["left"]["isOn"], partial["profiles"]
            with gzip.open(path, "wt") as f:
                for i, s in enumerate((state(True), partial, state(True), state(True, on=False))):
                    f.write(json.dumps({"ms": ms + i * 1000, "state": s}) + "\n")
            dg = db.digest_state(db.hour_files(d)[0])
            self.assertEqual(dg["changes"], [[ms + 3000, "on.left", False], [ms + 3000, "on.right", False]])

    def test_marks_on_both_sides_and_repeats_merge(self):
        m = db.merge_markers([[0, "Alarm left"], [5_000, "Alarm right"], [10_000, "Alarm left"],
                              [20_000, "Schedule changed"], [60_000, "Schedule changed"],
                              [70_000, "Heating left off"], [900_000, "Heating right off"]])
        self.assertEqual(m, [[0, "Alarm, both sides"], [20_000, "Schedule changed"],
                             [70_000, "Heating left off"], [900_000, "Heating right off"]])

    def test_gaps_log_only_this_night(self):
        self.assertEqual([g["text"] for g in self.s["gapsLog"]], ["raw: hub kept from seq 1"])

    def test_files_and_sizes(self):
        s = self.s
        self.assertEqual(len([f for f in s["files"] if f["kind"] == "raw"]), 12)
        self.assertTrue(all(f["url"] == f"/files/{f['kind']}/{f['name']}" for f in s["files"]))
        self.assertEqual(s["rawBytes"], sum(f["bytes"] for f in s["files"] if f["kind"] == "raw"))
        self.assertIsNone(s["expiresMs"])  # an old, archived night is final

    def test_cache_is_reused_and_dropped_when_an_input_changes(self):
        with tempfile.TemporaryDirectory() as d:
            make_night(d)
            a = db.get_summary(d, NIGHT, now=self.now)
            self.assertTrue(os.path.exists(os.path.join(d, "summary", f"{NIGHT}.json")))
            self.assertTrue(os.listdir(os.path.join(d, "summary", "hours")))
            self.assertEqual(db.get_summary(d, NIGHT, now=self.now)["builtMs"], a["builtMs"])
            with open(os.path.join(d, "gaps.log"), "a") as f:
                f.write("2026-12-07 23:30:00 raw: another\n")
            b = db.build_summary(d, NIGHT, now=self.now + 1)
            self.assertIsNone(db.cached_summary(d, NIGHT, now=self.now + 1))
            self.assertEqual(len(b["gapsLog"]), 2)

    def test_missing_metrics_come_live_from_the_hub_and_expire(self):
        with tempfile.TemporaryDirectory() as d:
            make_night(d)
            os.remove(os.path.join(d, "hub", f"metrics-{NIGHT + timedelta(days=1)}.json.gz"))
            asked = []

            def hub_get(path):
                asked.append(path)
                return {"points": [{"side": "left", "startMs": ms_at(NIGHT + timedelta(days=1), 3), "hr": 99.0}]}
            now = ms_at(NIGHT + timedelta(days=1), 14) / 1000
            s = db.build_summary(d, NIGHT, now=now, hub_get=hub_get)
            self.assertEqual(len(asked), 1)
            self.assertIn(f"fromMs={ms_at(NIGHT + timedelta(days=1), 0)}", asked[0])
            self.assertEqual(s["sources"]["metrics"], "hub")
            self.assertIn(99.0, s["series"]["left.hr"])
            self.assertIsNotNone(s["expiresMs"])

    def test_a_torn_file_being_written_is_read_up_to_its_end(self):
        with tempfile.TemporaryDirectory() as d:
            os.makedirs(os.path.join(d, "raw"))
            ms = ms_at(NIGHT, 22)
            path = os.path.join(d, "raw", utc_name("night", ms, ".txt.gz"))
            body = gzip.compress("".join(f"{ms + i * 1000} rawmem.x a\n" for i in range(600)).encode())
            with open(path, "wb") as f:
                f.write(body[:-12])  # no gzip trailer yet
            f = db.hour_files(d)[0]
            self.assertGreater(db.digest_raw(f)["records"], 0)


class Sleep(unittest.TestCase):
    """The sleep detector's shadow verdict in a night's summary, and the tally."""

    def test_the_summary_has_the_saved_verdict_and_its_score(self):
        with tempfile.TemporaryDirectory() as d:
            t = make_night(d)
            now = ms_at(NIGHT + timedelta(days=3), 12) / 1000
            s = db.get_summary(d, NIGHT, now=now)
            self.assertIsNone(s["sleep"])  # the detector has nothing for this night yet
            # Eight Sleep's file gets a sleep onset and wake; the detector's night lands.
            es = os.path.join(d, "eightsleep", "user0", f"{(NIGHT + timedelta(days=1)).isoformat()}.json")
            with open(es) as f:
                night = json.load(f)
            iso = lambda ms: datetime.fromtimestamp(ms / 1000, timezone.utc).strftime("%Y-%m-%dT%H:%M:%S.000Z")
            night["sessions"][0].update(sleepStart=iso(t["in1"][0] + 20 * 60_000), sleepEnd=iso(t["in2"][1] - 60_000))
            with open(es, "w") as f:
                json.dump(night, f)
            side = {"inBedMs": t["in1"][0], "onsetMs": t["in1"][0] + 26 * 60_000, "nightAtMs": t["in1"][0] + 36 * 60_000,
                    "dawnAtMs": None, "wakeMs": t["in2"][1] - 5 * 60_000, "asleepNow": False, "stretches": [],
                    "dawnAfterMinutes": 240, "epochs": {"startMs": t["in1"][0], "seconds": 30, "labels": "wws"}}
            empty = dict(side, inBedMs=None, onsetMs=None, nightAtMs=None, wakeMs=None)
            os.makedirs(os.path.join(d, "sleep"))
            with open(os.path.join(d, "sleep", f"{NIGHT.isoformat()}.json"), "w") as f:
                json.dump({"v": 1, "detector": "baseline-1", "night": NIGHT.isoformat(), "updatedMs": 5,
                           "clock": {"left": {"nightMs": 1, "dawnMs": 2}, "right": {"nightMs": None, "dawnMs": None}},
                           "sides": {"left": side, "right": empty}}, f)
            s = db.get_summary(d, NIGHT, now=now)  # the new file changes the signature: rebuilt
            sl = s["sleep"]
            self.assertEqual(sl["detector"], "baseline-1")
            self.assertEqual(sl["clock"]["left"], {"nightMs": 1, "dawnMs": 2})
            self.assertEqual(sl["sides"]["left"]["onsetMs"], side["onsetMs"])
            self.assertNotIn("epochs", sl["sides"]["left"])
            self.assertEqual(len(sl["score"]), 1)
            sc = sl["score"][0]
            self.assertEqual((sc["side"], sc["onsetErrorMin"], sc["wakeErrorMin"], sc["onsetWithinLimit"]),
                             ("left", 6.0, -4.0, True))
            self.assertEqual(db.head_of(s)["sleep"], sl)  # the nights list carries it
            tally = db.sleep_tally(db.nights_list(d, now=now))
            self.assertEqual((tally["scored"], tally["within"], tally["needed"], tally["of"]), (1, 1, 12, 14))
            self.assertEqual(tally["nights"][0]["night"], NIGHT.isoformat())

    def test_movement_comes_from_the_raw_files_until_the_hub_has_it(self):
        with tempfile.TemporaryDirectory() as d:
            t = make_night(d)
            now = ms_at(NIGHT + timedelta(days=3), 12) / 1000
            s = db.get_summary(d, NIGHT, now=now)
            self.assertIsNone(s["sources"]["movement"])
            self.assertEqual(set(s["series"]["left.movement"]), {None})
            # The detector's saved night: 4 epochs in bed, one of them 9 s of movement.
            start = t["in1"][0] - t["in1"][0] % 30_000 + 30_000
            side = {"inBedMs": start, "onsetMs": None, "nightAtMs": None, "dawnAtMs": None, "wakeMs": None,
                    "asleepNow": False, "stretches": [], "dawnAfterMinutes": 240,
                    "epochs": {"startMs": start, "seconds": 30, "labels": "wwwwo", "movement": [0, 0.3, 0, 0.033, None]}}
            os.makedirs(os.path.join(d, "sleep"))
            with open(os.path.join(d, "sleep", f"{NIGHT.isoformat()}.json"), "w") as f:
                json.dump({"v": 1, "detector": "baseline-1", "night": NIGHT.isoformat(), "updatedMs": 5, "clock": {},
                           "sides": {"left": side}}, f)
            s = db.get_summary(d, NIGHT, now=now)
            self.assertEqual(s["sources"]["movement"], "raw")
            i = (start - s["window"]["fromMs"]) // 30_000
            self.assertEqual(s["series"]["left.movement"][i - 1:i + 5], [None, 0, 0.3, 0, 0.033, None])
            self.assertEqual(set(s["series"]["right.movement"]), {None})
            # A hub that reports movement wins: its 10 s points are averaged per 30 s bin.
            for day in (NIGHT, NIGHT + timedelta(days=1)):
                path = os.path.join(d, "hub", f"metrics-{day.isoformat()}.json.gz")
                with gzip.open(path, "rt") as f:
                    m = json.load(f)
                for p in m["metrics"]["points"]:
                    if p["side"] == "left":
                        p["movement"] = 0.6 if start + 30_000 <= p["startMs"] < start + 40_000 else 0.0
                with gzip.open(path, "wt") as f:
                    json.dump(m, f)
            s = db.get_summary(d, NIGHT, now=now)
            self.assertEqual(s["sources"]["movement"], "hub")
            self.assertEqual(s["series"]["left.movement"][i:i + 3], [0.0, 0.2, 0.0])

    def test_tally_counts_the_newest_fourteen_scored_nights(self):
        rows = [{"night": f"2026-11-{30 - i:02d}", "sleep": {"score": [
            {"side": "left", "onsetErrorMin": 3.0 if i % 5 else 14.0, "wakeErrorMin": 1.0,
             "onsetWithinLimit": bool(i % 5)}]}} for i in range(20)]
        rows.insert(0, {"night": "2026-12-01", "pending": True})
        rows.insert(1, {"night": "2026-12-01", "sleep": None})
        rows.insert(2, {"night": "2026-12-01", "sleep": {"score": [{"onsetWithinLimit": None}]}})
        tally = db.sleep_tally(rows)
        self.assertEqual((tally["scored"], tally["within"]), (14, 11))
        self.assertEqual(tally["nights"][0]["night"], "2026-11-30")
        self.assertEqual(db.sleep_tally([]), {"scored": 0, "within": 0, "needed": 12, "of": 14, "limitMin": 10,
                                              "nights": [], "variants": {}})

    def test_tally_counts_each_onset_rule_on_the_same_nights(self):
        row = lambda night, base, other: {"night": night, "sleep": {
            "score": [{"side": "left", "onsetErrorMin": base, "onsetWithinLimit": abs(base) <= 10}],
            "variants": {"still-15": {"score": [{"side": "left", "onsetErrorMin": other,
                                                 "onsetWithinLimit": abs(other) <= 10}]}}}}
        tally = db.sleep_tally([row("2026-12-10", -25.0, 5.0), row("2026-12-09", -6.5, 2.0),
                                {"night": "2026-12-08", "sleep": {"score": []}}])
        self.assertEqual((tally["scored"], tally["within"]), (2, 1))
        v = tally["variants"]["still-15"]
        self.assertEqual((v["scored"], v["within"], v["nights"][0]["onsetErrorMin"]), (2, 2, 5.0))


class Routes(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        cls.data = cls.tmp.name
        make_night(cls.data)
        with open(os.path.join(cls.data, "secret.txt"), "w") as f:
            f.write("not for the web")
        cls.saved, cls.saved_data = dict(bl.health), bl.DATA
        bl.DATA = cls.data
        bl.health["lastRawAt"] = bl.health["lastEventsLineAt"] = time.time()
        bl.health["rawConnected"] = True
        db.configure(cls.data, status=lambda: bl.health_report(free=100_000_000_000)[1])
        # The recorder's /health on its own port; the web server passes it through.
        cls.rec = bl.http.server.ThreadingHTTPServer(("127.0.0.1", 0), bl.HealthHandler)
        threading.Thread(target=cls.rec.serve_forever, daemon=True).start()
        ws.configure(health_url=f"http://127.0.0.1:{cls.rec.server_address[1]}/health")
        cls.srv = bl.http.server.ThreadingHTTPServer(("127.0.0.1", 0), ws.Handler)
        cls.port = cls.srv.server_address[1]
        threading.Thread(target=cls.srv.serve_forever, daemon=True).start()

    @classmethod
    def tearDownClass(cls):
        for s in (cls.srv, cls.rec):
            s.shutdown()
            s.server_close()
        bl.health.clear()
        bl.health.update(cls.saved)
        bl.DATA = cls.saved_data
        cls.tmp.cleanup()

    def get(self, path, headers=None):
        c = http.client.HTTPConnection("127.0.0.1", self.port, timeout=30)
        c.request("GET", path, headers=headers or {})
        r = c.getresponse()
        body = r.read()
        c.close()
        return r, body

    def test_health_is_unchanged(self):
        r, body = self.get("/health")
        self.assertEqual(r.status, 200)
        self.assertEqual(r.getheader("Content-Type"), "application/json")
        b = json.loads(body)
        self.assertTrue(b["ok"])
        self.assertIn("lastRecordAgeSeconds", b)

    def test_no_page_or_static(self):
        for p in ("/static/app.js", "/static/../dashboard.py", "/dashboard"):
            self.assertEqual(self.get(p)[0].status, 404, p)

    def test_status(self):
        r, body = self.get("/api/status")
        s = json.loads(body)
        self.assertEqual(r.status, 200)
        self.assertTrue(s["recording"])
        self.assertEqual(s["rawFiles"], 12)
        self.assertEqual(s["recentGaps"][-1]["text"], "raw: hub kept from seq 1")
        self.assertTrue(s["health"]["ok"])

    def test_nights_and_night(self):
        r, body = self.get("/api/nights")
        nights = json.loads(body)["nights"]
        self.assertEqual([n["night"] for n in nights], [NIGHT.isoformat()])
        self.assertNotIn("series", nights[0])
        self.assertEqual(nights[0]["inBed"]["sides"]["left"]["exits"], 1)
        r, body = self.get(f"/api/night/{NIGHT}", {"Accept-Encoding": "gzip"})
        self.assertEqual(r.getheader("Content-Encoding"), "gzip")
        s = json.loads(gzip.decompress(body))
        self.assertEqual(s["night"], NIGHT.isoformat())
        self.assertLess(len(body), 300_000)  # small enough for a phone
        for p in ("/api/night/2026-12-01", "/api/night/2026-13-01", "/api/night/../../etc", "/api/night/x"):
            self.assertEqual(self.get(p)[0].status, 404, p)

    def test_downloads_only_hour_files(self):
        name = sorted(os.listdir(os.path.join(self.data, "raw")))[-1]
        r, body = self.get(f"/files/raw/{name}")
        self.assertEqual(r.status, 200)
        with open(os.path.join(self.data, "raw", name), "rb") as f:
            self.assertEqual(body, f.read())
        self.assertIn("attachment", r.getheader("Content-Disposition"))
        for p in ("/files/raw/../secret.txt", "/files/raw/..%2Fsecret.txt", "/files/../secret.txt",
                  "/files/hub/sessions.jsonl", "/files/raw/%2e%2e/secret.txt", "/files/raw//etc/passwd",
                  "/files/state/" + name, "/secret.txt", "/files/raw"):
            self.assertEqual(self.get(p)[0].status, 404, p)


if __name__ == "__main__":
    unittest.main()
