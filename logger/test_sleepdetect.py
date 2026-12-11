"""Tests for the sleep detector's shadow run. Run from the repo root or logger/:

    python3 -m unittest discover -s logger

The signals are made up: a heartbeat burst each 0.9 s on a breathing swell,
with whole seconds of large noise as movement. No recorded night is in Git.
"""
import gzip, json, math, os, random, struct, sys, tempfile, time, unittest
from datetime import date, datetime
from zoneinfo import ZoneInfo

os.environ["TZ"] = "America/Los_Angeles"
time.tzset()
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import sleepdetect as sd  # noqa: E402

LA = ZoneInfo("America/Los_Angeles")
T0 = int(datetime(2026, 12, 9, 21, 0, tzinfo=LA).timestamp())  # the night of 2026-12-09
NIGHT = date(2026, 12, 9)


def enc(v):
    """Just enough CBOR to build a raw record."""
    def head(major, n):
        if n < 24:
            return bytes([major << 5 | n])
        if n < 256:
            return bytes([major << 5 | 24, n])
        if n < 65536:
            return bytes([major << 5 | 25]) + n.to_bytes(2, "big")
        return bytes([major << 5 | 26]) + n.to_bytes(4, "big")
    if isinstance(v, int):
        return head(0, v)
    if isinstance(v, bytes):
        return head(2, len(v)) + v
    if isinstance(v, str):
        return head(3, len(v.encode())) + v.encode()
    if isinstance(v, dict):
        return head(5, len(v)) + b"".join(enc(k) + enc(x) for k, x in v.items())
    raise TypeError(v)


class Body:
    """Makes one side's seconds of piezo samples."""

    def __init__(self, seed, amp=1.0):
        self.rnd = random.Random(seed)
        self.amp = amp
        self.n = 0  # samples so far

    def second(self, kind):
        """kind: "empty", "still", "move", or "talk" (still, but breathing all over the place)."""
        out = []
        for _ in range(500):
            t = self.n / 500
            self.n += 1
            if kind == "empty":
                out.append(int(1_000_000 + self.rnd.gauss(0, 3_000)))
                continue
            beat = (t % 0.9)
            v = 2_000_000 * math.sin(2 * math.pi * 6 * beat) * math.exp(-beat / 0.08)
            if kind == "talk":
                v += 2_000_000 * math.sin(2 * math.pi * (0.2 + 0.15 * math.sin(t / 3.1)) * t + 3 * math.sin(t / 1.7))
            else:
                v += 2_000_000 * math.sin(2 * math.pi * 0.22 * t)
            if kind == "move":
                v += 6_000_000 * math.sin(2 * math.pi * 4 * t) + self.rnd.gauss(0, 4_000_000)
            out.append(int(1_000_000 + self.amp * v + self.rnd.gauss(0, 20_000)))
        return struct.pack("<500i", *out)


def record(ts, left, right):
    return enc({"type": "piezo-dual", "ts": ts, "freq": 500, "left1": left, "right1": right}).hex()


def plan_kind(plan, minute, second):
    """`plan`: [(until minute, kind)], kinds "empty", "still", "restless" (one
    second in three moves), "talk"."""
    for until, kind in plan:
        if minute < until:
            if kind == "restless":
                return "move" if second % 3 == 0 else "still"
            return kind
    return "empty"


def state(left="out", right="out", stage=None, mode="twoSleepers"):
    return {"presence": {"bedMode": mode, "left": {"state": left}, "right": {"state": right}},
            "profileStages": [stage and {"stage": stage, "profileId": "p"}, None],
            "profiles": [{"id": "p", "night": {"dawnAfterMinutes": 60}}]}


def run(plan, minutes, right_plan=None, presence=True, shadow=None, stages=(), mode="twoSleepers", right_amp=1.0):
    sh = shadow or sd.Shadow(None, write=False)
    left, right = Body(1), Body(2, right_amp)
    for s in range(minutes * 60):
        ms = (T0 + s) * 1000
        m = s // 60
        lk = plan_kind(plan, m, s)
        rk = plan_kind(right_plan or [], m, s)
        if presence and s % 10 == 0:
            stage = None
            for at, name in stages:
                if m >= at:
                    stage = name
            sh.on_state(ms, state("out" if lk == "empty" else "in", "out" if rk == "empty" else "in", stage, mode))
        sh.on_raw(s, ms, "rawmem.sens.piezo", record(T0 + s, left.second(lk), right.second(rk)))
    return sh


def minute(ms):
    return (ms / 1000 - T0) / 60


class Cbor(unittest.TestCase):
    def test_reads_a_hub_record(self):
        # A real capSense record's shape: an indefinite-length map, nested maps, uint32.
        hexp = "bf64747970656863617053656e73656274731a6b1b9f6f646c656674a2636f75741906f5667374617475736467" \
               "6f6f64ff"
        v, end = sd.cbor(bytes.fromhex(hexp))
        self.assertEqual(v, {"type": "capSense", "ts": 1796972399, "left": {"out": 1781, "status": "good"}})
        self.assertEqual(end, len(hexp) // 2)

    def test_piezo_record(self):
        raw = struct.pack("<500i", *range(500))
        ms, sides = sd.piezo_record(record(1796972400, raw, raw))
        self.assertEqual(ms, 1796972400000)
        self.assertEqual(sides, {"left": raw, "right": raw})

    def test_other_records_and_rubbish_are_none(self):
        self.assertIsNone(sd.piezo_record(enc({"type": "capSense", "ts": 5}).hex()))
        self.assertIsNone(sd.piezo_record("zz"))
        self.assertIsNone(sd.piezo_record("59ffff00"))  # a byte string cut off
        self.assertIsNone(sd.piezo_record(""))

    def test_fill_values_repeat_the_last_sample(self):
        sig = sd.Signal()
        act, _ = sig.second(struct.pack("<500i", *([1000] * 250 + [2147483647] * 26 + [1000] * 224)))
        self.assertLess(act, 1.0)


class Regularity(unittest.TestCase):
    def test_steady_breathing_is_regular_and_noise_is_not(self):
        steady = [math.sin(2 * math.pi * 0.22 * i / 5) + 0.01 * i for i in range(300)]
        self.assertGreater(sd.regularity(steady), 0.8)
        rnd = random.Random(3)
        self.assertLess(sd.regularity([rnd.gauss(0, 1) for _ in range(300)]), 0.4)
        self.assertEqual(sd.regularity([0.0] * 300), 0.0)
        self.assertEqual(sd.regularity([1.0] * 10), 0.0)


class Night(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        # Empty 5 min, restless 20, still 40, restless 12, still 40, restless 8, empty.
        cls.plan = [(5, "empty"), (25, "restless"), (65, "still"), (77, "restless"), (117, "still"),
                    (125, "restless")]
        cls.sh = run(cls.plan, 140, stages=((0, "bedtime"), (40, "night"), (100, "dawn")))
        cls.left = cls.sh.result()["sides"]["left"]

    def test_in_bed_onset_and_when_it_was_known(self):
        self.assertAlmostEqual(minute(self.left["inBedMs"]), 5, delta=0.6)
        self.assertAlmostEqual(minute(self.left["onsetMs"]), 25, delta=1.1)
        self.assertAlmostEqual(minute(self.left["nightAtMs"]), 35, delta=1.1)

    def test_wake_return_to_sleep_and_final_wake(self):
        st = [[minute(a), b and minute(b)] for a, b in self.left["stretches"]]
        self.assertEqual(len(st), 2, st)
        self.assertAlmostEqual(st[0][1], 65, delta=1.1)
        self.assertAlmostEqual(st[1][0], 77, delta=1.1)
        self.assertAlmostEqual(minute(self.left["wakeMs"]), 117, delta=1.1)
        self.assertFalse(self.left["asleepNow"])

    def test_dawn_is_pushed_back_by_the_long_wake(self):
        # dawnAfterMinutes 60 from the profile; the 12-minute wake (10 or more) pauses the timer.
        self.assertEqual(self.left["dawnAfterMinutes"], 60)
        self.assertAlmostEqual(minute(self.left["dawnAtMs"]), 25 + 60 + 12, delta=1.6)

    def test_labels(self):
        ep = self.left["epochs"]
        self.assertEqual(ep["seconds"], 30)
        labels = ep["labels"]
        at = lambda m: labels[int((T0 * 1000 + m * 60_000 - ep["startMs"]) // 30_000)]
        self.assertEqual([at(2), at(15), at(40), at(70), at(105), at(122), at(135)],
                         ["o", "w", "s", "w", "s", "w", "o"])

    def test_movement_per_epoch_in_the_hubs_unit(self):
        ep = self.left["epochs"]
        mv = ep["movement"]
        self.assertEqual(len(mv), len(ep["labels"]))
        at = lambda m: mv[int((T0 * 1000 + m * 60_000 - ep["startMs"]) // 30_000)]
        self.assertIsNone(at(2))                       # out of bed
        self.assertIsNone(at(135))
        still = [at(m) for m in range(35, 60)]
        self.assertLessEqual(max(still), 0.1, still)   # asleep: next to nothing
        restless = [at(m) for m in range(68, 76)]
        self.assertTrue(all(0 <= v <= 1 for v in restless))
        self.assertGreater(sum(restless) / len(restless), 2 * max(still) + 0.03, restless)

    def test_the_clock_schedules_own_switches_are_kept(self):
        c = self.sh.result()["clock"]["left"]
        self.assertAlmostEqual(minute(c["nightMs"]), 40, delta=0.3)
        self.assertAlmostEqual(minute(c["dawnMs"]), 100, delta=0.3)

    def test_the_empty_side_is_never_in_bed(self):
        r = self.sh.result()["sides"]["right"]
        self.assertIsNone(r["inBedMs"])
        self.assertEqual(set(r["epochs"]["labels"]), {"o"})

    def test_health_has_no_sleep_data(self):
        h = self.sh.health()
        self.assertTrue(h["enabled"])
        self.assertGreater(h["epochs"], 500)
        self.assertEqual(h["errors"], 0)
        self.assertFalse({"onsetMs", "wakeMs", "sides"} & set(h))


class Variants(unittest.TestCase):
    def test_a_longer_still_stretch_skips_a_short_doze(self):
        # Still 12 min, restless 4, then still: the baseline's 10 minutes take the
        # first stretch, the 15- and 20-minute rules wait for the second.
        sh = run([(2, "empty"), (8, "restless"), (20, "still"), (24, "restless"), (60, "still")], 62)
        r = sh.result()
        self.assertAlmostEqual(minute(r["sides"]["left"]["onsetMs"]), 8, delta=1.1)
        self.assertEqual(set(r["variants"]), set(sd.VARIANTS))
        for name, known_after in (("still-15", 15), ("still-20", 20)):
            v = r["variants"][name]["sides"]["left"]
            self.assertAlmostEqual(minute(v["onsetMs"]), 24, delta=1.1, msg=name)
            self.assertAlmostEqual(minute(v["nightAtMs"]), 24 + known_after, delta=1.1, msg=name)
            self.assertNotIn("epochs", v)
        self.assertEqual(r["variants"]["move-only"]["sides"]["left"]["onsetMs"], r["sides"]["left"]["onsetMs"])
        self.assertEqual(sh.sides["left"].followers[0].events, [])
        # Scored like the baseline.
        ref = [{"side": "left", "onsetMs": (T0 + 26 * 60) * 1000, "wakeMs": (T0 + 60 * 60) * 1000}]
        self.assertEqual(sd.score(r["variants"]["still-15"], ref)[0]["onsetWithinLimit"], True)
        self.assertEqual(sd.score(r, ref)[0]["onsetWithinLimit"], False)
        self.assertIn("still-15 (left)", sd.report(r, sd.score(r, ref), ref))

    def test_verdicts_for_the_hub(self):
        # In bed and restless, then still: awake, then asleep since the onset.
        sh = run([(2, "empty"), (8, "restless")], 7)
        self.assertEqual(sh.take_verdicts(), [{"side": "left", "state": "awake", "atMs": (T0 + 7 * 60 - 30) * 1000}])
        self.assertEqual(sh.take_verdicts(), [], "nothing new since")
        self.assertEqual(sh.take_verdicts("no-such-rule"), [])
        run([(2, "empty"), (8, "restless"), (40, "still")], 25, shadow=sh)
        base, late = sh.take_verdicts(), sh.take_verdicts("still-20")
        self.assertEqual((base[0]["state"], late[0]["state"]), ("asleep", "awake"))
        self.assertAlmostEqual(minute(base[0]["sinceMs"]), 8, delta=1.1)
        # Out of bed: the hub hears nothing for that side.
        self.assertEqual([v["side"] for v in base], ["left"])


class Rules(unittest.TestCase):
    def test_short_wake_does_not_pause_dawn(self):
        sh = run([(2, "restless"), (40, "still"), (46, "restless"), (120, "still")], 70, stages=((0, "bedtime"),))
        left = sh.result()["sides"]["left"]
        self.assertEqual(len(left["stretches"]), 2)
        self.assertAlmostEqual(minute(left["dawnAtMs"]), 2 + 60, delta=1.6)

    def test_irregular_breathing_holds_the_first_onset(self):
        # Lying still but talking: movement alone would call it sleep.
        sh = run([(30, "talk"), (60, "still")], 60)
        self.assertAlmostEqual(minute(sh.result()["sides"]["left"]["onsetMs"]), 30, delta=6)

    def test_still_asleep_at_the_end_has_no_wake_yet(self):
        left = run([(5, "restless"), (40, "still")], 40).result()["sides"]["left"]
        self.assertTrue(left["asleepNow"])
        self.assertIsNone(left["wakeMs"])
        self.assertIsNone(left["dawnAtMs"])

    def test_without_presence_the_piezo_level_says_in_bed(self):
        left = run([(5, "empty"), (10, "restless"), (40, "still")], 45, presence=False).result()["sides"]["left"]
        # The median of the last 5 minutes takes half of them to rise.
        self.assertAlmostEqual(minute(left["inBedMs"]), 7.5, delta=1.1)
        self.assertAlmostEqual(minute(left["onsetMs"]), 10, delta=1.1)
        self.assertEqual(left["dawnAfterMinutes"], sd.DAWN_AFTER_MIN)

    def test_one_sleeper_mode_takes_the_stronger_side_only(self):
        # The hub says both sides are in; the right side only feels the left sleeper.
        plan = [(5, "restless"), (40, "still")]
        sh = run(plan, 40, right_plan=plan, mode="oneSleeper", right_amp=0.25)
        r = sh.result()["sides"]
        self.assertIsNotNone(r["left"]["onsetMs"])
        self.assertIsNone(r["right"]["inBedMs"])
        two = run(plan, 40, right_plan=plan, right_amp=0.25).result()["sides"]
        self.assertIsNotNone(two["right"]["onsetMs"])

    def test_a_hole_in_the_feed_is_marked_and_holds_the_state(self):
        sh = sd.Shadow(None, write=False)
        left = Body(1)
        for s in list(range(0, 1500)) + list(range(1800, 2400)):
            ms = (T0 + s) * 1000
            sh.on_raw(s, ms, "rawmem.sens.piezo", record(T0 + s, left.second("still"), Body(2).second("empty")))
        d = sh.result()["sides"]["left"]
        self.assertIn("-", d["epochs"]["labels"])
        self.assertEqual(len(d["stretches"]), 1)
        self.assertTrue(d["asleepNow"])

    def test_hooks_never_raise(self):
        sh = sd.Shadow(None, write=False)
        sh.on_raw(1, T0 * 1000, "rawmem.sens.piezo", "not hex")
        sh.on_raw(1, T0 * 1000, "rawmem.sens.capsense", "a0")
        sh.on_state(T0 * 1000, "{not json")
        sh.on_state(T0 * 1000, json.dumps({"presence": 5, "profileStages": "x", "profiles": [3]}))
        sh.on_state(T0 * 1000, "[]")
        self.assertEqual(sh.errors, 1)  # the bad JSON; the rest is simply ignored

    def test_no_network_code(self):
        with open(sd.__file__) as f:
            src = f.read()
        for word in ("http.client", "urllib", "socket", "hub_request", "requests"):
            self.assertNotIn(word, src.split('"""', 2)[2], word)


class Files(unittest.TestCase):
    """Recorded nights: files on disk, replay, catch-up after a restart, the score."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.data = self.tmp.name
        os.makedirs(os.path.join(self.data, "raw"))
        os.makedirs(os.path.join(self.data, "state"))
        plan = [(5, "restless"), (60, "still"), (66, "restless")]
        left = Body(1)
        raw, st = {}, {}
        for s in range(75 * 60):
            ms = (T0 + s) * 1000
            kind = plan_kind(plan, s // 60, s)
            hour = time.strftime("%Y%m%dT%HZ", time.gmtime(T0 + s))
            raw.setdefault(hour, []).append(
                f"{ms} rawmem.sens.piezo {record(T0 + s, left.second(kind), Body(2).second('empty'))}\n")
            if s % 10 == 0:
                st.setdefault(hour, []).append(json.dumps(
                    {"ms": ms, "state": state("out" if kind == "empty" else "in")}) + "\n")
        for hour, lines in raw.items():
            with gzip.open(os.path.join(self.data, "raw", f"night-{hour}.txt.gz"), "wt") as f:
                f.writelines(lines)
        for hour, lines in st.items():
            with gzip.open(os.path.join(self.data, "state", f"state-{hour}.jsonl.gz"), "wt") as f:
                f.writelines(lines)
        self.raw = raw

    def tearDown(self):
        self.tmp.cleanup()

    def es(self, onset_min, wake_min, side="left"):
        iso = lambda m: datetime.fromtimestamp(T0 + m * 60, ZoneInfo("UTC")).strftime("%Y-%m-%dT%H:%M:%S.000Z")
        folder = os.path.join(self.data, "eightsleep", "user0")
        os.makedirs(folder, exist_ok=True)
        with open(os.path.join(folder, "2026-12-10.json"), "w") as f:
            json.dump({"mainSessionId": "1", "sessions": [
                {"id": "0", "sleepStart": iso(0), "sleepEnd": iso(1)},
                {"id": "1", "device": {"side": side}, "ts": iso(0), "sleepStart": iso(onset_min),
                 "sleepEnd": iso(wake_min)}]}, f)

    def test_replay_scores_against_eight_sleep(self):
        self.es(12, 58)
        sh = sd.replay(self.data, NIGHT)
        rows = sd.score(sh.result(), sd.eightsleep_reference(self.data, NIGHT))
        self.assertEqual(len(rows), 1)
        r = rows[0]
        self.assertEqual(r["side"], "left")
        self.assertAlmostEqual(r["onsetErrorMin"], 5 - 12, delta=1.1)
        self.assertAlmostEqual(r["wakeErrorMin"], 60 - 58, delta=1.1)
        self.assertTrue(r["onsetWithinLimit"])
        self.assertIn("onset error -", sd.report(sh.result(), rows))
        self.assertFalse(os.path.exists(os.path.join(self.data, "sleep")))  # replay alone writes nothing

    def test_outside_the_limit_and_a_night_we_missed(self):
        self.es(30, 58, side=None)  # no side named: the one we saw asleep
        sh = sd.replay(self.data, NIGHT)
        r = sd.score(sh.result(), sd.eightsleep_reference(self.data, NIGHT))[0]
        self.assertEqual(r["side"], "left")
        self.assertFalse(r["onsetWithinLimit"])
        self.es(30, 58, side="right")
        r = sd.score(sh.result(), sd.eightsleep_reference(self.data, NIGHT))[0]
        self.assertIsNone(r["onsetErrorMin"])
        self.assertFalse(r["onsetWithinLimit"])

    def test_cli_writes_the_night_and_the_summary_reads_it(self):
        self.es(12, 58)
        import contextlib, io
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            self.assertEqual(sd.main(["replay", "2026-12-09", "--data", self.data, "--write"]), 0)
        self.assertIn("would have switched to Night at", out.getvalue())
        got = sd.night_score(self.data, NIGHT)
        self.assertEqual(got["detector"], sd.DETECTOR)
        self.assertNotIn("epochs", got["sides"]["left"])
        self.assertTrue(got["score"][0]["onsetWithinLimit"])
        self.assertIsNone(sd.night_score(self.data, date(2026, 12, 1)))
        with contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(sd.main(["replay", "2026-12-01", "--data", self.data]), 1)

    def test_a_restart_in_the_night_catches_up_from_the_files(self):
        lines = []
        sh = sd.Shadow(self.data, lines.append)
        sd.catch_up(sh, now=T0 + 50 * 60)
        left = sh.result()["sides"]["left"]
        self.assertAlmostEqual(minute(left["onsetMs"]), 5, delta=1.1)
        self.assertTrue(os.path.exists(os.path.join(self.data, "sleep", "2026-12-09.json")))
        self.assertFalse(os.path.exists(os.path.join(self.data, "sleep", "shadow.log")))  # old news is not logged
        # The live feed resumes with records it already has: they change nothing.
        hour = sorted(self.raw)[-1]
        for line in self.raw[hour][-600:]:
            ms, subject, hexp = line.split()
            sh.on_raw(0, int(ms), subject, hexp)
        self.assertEqual(sh.result()["sides"]["left"]["stretches"], left["stretches"])
        self.assertEqual(sh.errors, 0)

    def test_catching_up_beside_the_live_feed(self):
        # The logger's start: hold, the feeds run, the files are replayed in a thread.
        lines = []
        whole = sd.replay(self.data, NIGHT).result()["sides"]["left"]
        sh = sd.Shadow(self.data, lines.append)
        sh.hold()
        self.assertTrue(sh.health()["catchingUp"])
        # The live feed meanwhile: the files' last minutes again (they overlap
        # what the replay reads), then five seconds the files do not have.
        hour = sorted(self.raw)[-1]
        last_ms = 0
        for line in self.raw[hour][-120:]:
            ms, subject, hexp = line.split()
            sh.on_raw(0, int(ms), subject, hexp)
            last_ms = int(ms)
        sh.on_state(last_ms - 60_000, json.dumps(state("in", "out", "dawn")))  # older than the replay's last: skipped
        body = Body(7)
        for i in range(1, 6):
            sh.on_raw(0, last_ms + i * 1000, "rawmem.sens.piezo", record(last_ms // 1000 + i, body.second("still"), body.second("empty")))
        self.assertEqual(sh.health()["epochs"], 0)  # nothing fed while held
        self.assertEqual(len(sh._held), 126)
        self.assertEqual(sh.take_verdicts(), [])
        sd.catch_up(sh, now=T0 + 50 * 60)
        self.assertFalse(sh.catching)
        self.assertEqual(len(sh._held), 0)
        left = sh.result()["sides"]["left"]
        self.assertEqual(left["onsetMs"], whole["onsetMs"])
        self.assertEqual(left["stretches"], whole["stretches"])
        self.assertEqual(sh.sides["left"].last_ms, last_ms + 5000)  # the held seconds were fed
        self.assertIsNone(sh.clock["left"]["dawnMs"])  # the stale state event was not
        self.assertEqual(sh.errors, 0)
        self.assertIn("caught up on tonight's files", lines[-1])
        # Released: the hooks feed again.
        sh.on_raw(0, last_ms + 6000, "rawmem.sens.piezo", record(last_ms // 1000 + 6, body.second("still"), body.second("empty")))
        self.assertEqual(sh.sides["left"].last_ms, last_ms + 6000)

    def test_a_failed_catch_up_starts_from_now_with_what_was_held(self):
        lines = []
        sh = sd.Shadow(self.data, lines.append)
        sh.hold()
        body = Body(7)
        sh.on_state(T0 * 1000, state("in", "out"))
        for i in range(3):
            sh.on_raw(0, (T0 + i) * 1000, "rawmem.sens.piezo", record(T0 + i, body.second("still"), body.second("empty")))
        real = sd.night_files
        sd.night_files = lambda *_: (_ for _ in ()).throw(OSError("disk gone"))
        try:
            sd.catch_up(sh, now=T0 + 50 * 60)  # does not raise
        finally:
            sd.night_files = real
        self.assertIn("catching up failed (OSError: disk gone); starting from now", "\n".join(lines))
        self.assertFalse(sh.catching)
        self.assertEqual(sh.night, NIGHT)
        self.assertEqual(sh.sides["left"].last_ms, (T0 + 2) * 1000)
        self.assertEqual(sh.sides["left"].presence[1], "in")

    def test_held_records_are_bounded(self):
        real, sd.HOLD_MAX = sd.HOLD_MAX, 3
        try:
            lines = []
            sh = sd.Shadow(None, lines.append, write=False)
            sh.hold()
            for i in range(5):
                sh.on_raw(0, (T0 + i) * 1000, "rawmem.sens.piezo", "zz")
            self.assertEqual(len(sh._held), 3)
            sh.release()
            self.assertFalse(sh.catching)
            self.assertIn("2 live records were not scored", sh.last_error)
        finally:
            sd.HOLD_MAX = real

    def test_live_events_are_logged_and_saved(self):
        lines = []
        sh = run([(5, "restless"), (40, "still")], 40, shadow=sd.Shadow(self.data, lines.append),
                 stages=((0, "bedtime"), (20, "night")))
        text = "\n".join(lines)
        self.assertIn("left: clock schedule switched to Night at 21:20:00", text)
        self.assertIn("would have switched to Night at 21:14:30", text)
        self.assertIn("(clock schedule is in: bedtime)", text)
        with open(os.path.join(self.data, "sleep", "shadow.log")) as f:
            log = f.read()
        self.assertIn("night 2026-12-09 left: asleep since 21:0", log)
        self.assertEqual(sd.load_result(self.data, NIGHT)["sides"]["left"]["onsetMs"],
                         sh.result()["sides"]["left"]["onsetMs"])

    def test_a_new_night_starts_at_noon(self):
        sh = sd.Shadow(self.data, write=True)
        sd.replay(self.data, NIGHT, sh)
        noon = int(datetime(2026, 12, 10, 12, 0, 5, tzinfo=LA).timestamp())
        sh.on_raw(0, noon * 1000, "rawmem.sens.piezo", record(noon, Body(1).second("empty"), Body(2).second("empty")))
        self.assertEqual(sh.night, date(2026, 12, 10))
        self.assertIsNone(sh.result()["sides"]["left"]["onsetMs"])
        self.assertIsNotNone(sd.load_result(self.data, NIGHT)["sides"]["left"]["onsetMs"])


if __name__ == "__main__":
    unittest.main()
