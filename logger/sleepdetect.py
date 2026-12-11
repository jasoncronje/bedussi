#!/usr/bin/env python3
"""Sleep/wake detection, version one, in shadow mode (docs/AUTOPILOT.md).

The baseline detector: asleep or awake per side from movement and breathing
regularity, read from the raw piezo feed. It needs no heartbeat timing. It
runs inside the data logger on the live feed (bedussi_logger.py hands it every
raw record and every state event) and over recorded nights (`replay` below).

**It only writes files and log lines**; this module has no network code at
all. The logger posts its verdicts to the hub (`take_verdicts`,
bedussi_logger.py). The hub acts on them only for a profile whose night has
"follow sleep" turned on; for every other profile this is shadow mode, and
nothing on the bed changes.

How it decides, per side:

- **Per second** (one `piezo-dual` record, 500 samples of the side's first
  channel): fill values repeat the last real sample; the samples are averaged
  to 100 Hz. *Activity* is the RMS of the cardiac band, 1 to 10 Hz (heartbeat
  and movement, not breathing), with the filters crates/vitals uses. The
  *breathing band* is the 100 Hz signal averaged to 5 Hz and low-passed at
  0.7 Hz.
- **Movement second:** activity above MOVE_RATIO times the median activity of
  the last BASELINE_S seconds. This is the one definition of movement: the
  hub's `movement` metric (crates/vitals, docs/API.md) is the share of a 10 s
  window's seconds that are movement seconds.
- **Per 30 s epoch:** *mobile* when it has MOBILE_SECONDS or more movement
  seconds. *Breathing regularity* is the highest autocorrelation of the last
  60 s of the breathing band at a lag of 1.6 to 10 s (0 to 1; steady breathing
  repeats itself, talking or shifting does not).
- **In bed:** the hub's own presence for the side (`presence.<side>.state` in
  the state stream), which uses capacitance, so a sleeper's vibration leaking
  to the other side does not count. Without a recent state event: median
  activity above EMPTY_ACTIVITY (the empty bed reads about 5,000, a sleeper
  150,000 or more). In the hub's one-sleeper bed mode only the side with the
  stronger signal can be in bed: a sleeper near the middle loads the other
  side's capacitance too, and would be scored there a second time.
- **Sleep onset:** the start of the first ONSET_MIN minutes in bed with at
  most ONSET_MAX_MOBILE mobile epoch. This is the immobility rule of wrist
  actigraphy (Actiware's "10 immobile minutes" for sleep start and end; the
  Cole-Kripke and Sadeh formulas weigh the same few minutes of movement but
  in one device's count units, which a bed sensor does not have). The night's
  first onset also needs regular breathing (REG_MIN or better in at least
  REG_SHARE of those epochs): lying still with a phone is the case movement
  alone gets wrong. Later returns to sleep use movement only, because
  breathing in REM sleep is irregular by nature.
- **Awake again:** WAKE_MOBILE or more mobile epochs in the last WAKE_EPOCHS,
  or out of bed. The wake starts at the first mobile epoch of those.
- **Final wake:** the end of the night's last asleep stretch.

The numbers come from that literature and from crates/vitals, not from fitting
recorded nights; Eight Sleep's onset and wake only score the result.

What the hub would have done with it (docs/AUTOPILOT.md): Night at the moment
the first onset is known (ONSET_MIN after it began), Dawn the profile's "dawn
after" minutes after onset, pushed back by wakes of DAWN_PAUSE_MIN minutes or
more, by at most DAWN_PAUSE_CAP_MIN minutes a night.

Files, under <data>/sleep/:

  <night>.json   one per night (the evening's local date, noon to noon):
                 per side the onset, would-be Night and Dawn times, final
                 wake, asleep stretches and a label per epoch ("o" out of
                 bed, "w" awake, "s" asleep, "-" no data); and when the clock
                 schedule really entered Night and Dawn (`profileStages`)
  shadow.log     one line per event: "would have switched to Night at ..."

Replay and score a recorded night against Eight Sleep:

  python3 sleepdetect.py replay 2026-12-10            # in the container
  python3 sleepdetect.py replay 2026-12-10 --data DIR [--write] [--json]

Standard library only.
"""
import gzip, json, math, os, struct, sys, threading, time
from collections import deque
from datetime import date, datetime, timedelta

VERSION = 1
DETECTOR = "baseline-1"
SIDES = ("left", "right")
EPOCH_S = 30
MOVE_RATIO = 4.0          # crates/vitals Config::movement_ratio
BASELINE_S = 300          # seconds of activity behind the movement baseline
MOBILE_SECONDS = 2        # movement seconds that make an epoch mobile
ONSET_MIN = 10            # immobile minutes that make sleep (Actiware)
ONSET_MAX_MOBILE = 1      # mobile epochs allowed in them
REG_MIN = 0.5             # breathing regularity that counts as regular
REG_SHARE = 0.5           # share of the onset epochs that must be regular
WAKE_EPOCHS = 10          # look-back for waking, epochs (5 minutes)
WAKE_MOBILE = 5           # mobile epochs in it that mean awake
EMPTY_ACTIVITY = 50_000   # median activity above this is a body (fallback only)
PRESENCE_MAX_AGE_MS = 120_000
DAWN_AFTER_MIN = 240      # used when the profile's own value is unknown
DAWN_PAUSE_MIN = 10       # AUTOPILOT.md, "Waking in the night"
DAWN_PAUSE_CAP_MIN = 60
MAX_GAP_S = 5             # a longer hole in the feed restarts a side's filters
SPLIT_H = 12              # a night runs noon to noon (as dashboard.py)
SAVE_EVERY_S = 300
HOLD_MAX = 3_600          # live records kept while catching up: an hour's (a replay takes a minute), tens of MB

PARAMS = {"epochSeconds": EPOCH_S, "moveRatio": MOVE_RATIO, "baselineSeconds": BASELINE_S,
          "mobileSeconds": MOBILE_SECONDS, "onsetMinutes": ONSET_MIN, "onsetMaxMobile": ONSET_MAX_MOBILE,
          "regMin": REG_MIN, "regShare": REG_SHARE, "wakeEpochs": WAKE_EPOCHS, "wakeMobile": WAKE_MOBILE,
          "dawnPauseMinutes": DAWN_PAUSE_MIN, "dawnPauseCapMinutes": DAWN_PAUSE_CAP_MIN}

# Other onset rules, run beside the baseline on the same epochs and scored the
# same way, so that recorded nights and not a guess decide between them
# (docs/AUTOPILOT.md, "Two detectors, shadow nights pick the winner"). Each
# changes one thing about the night's first onset; waking is the baseline's.
# A longer still stretch is a later verdict: Night would start that much
# after the onset.
VARIANTS = {
    "still-15": {"onsetMinutes": 15},   # 15 still minutes, as stricter actigraphy scoring asks
    "still-20": {"onsetMinutes": 20},   # 20 still minutes
    "move-only": {"regShare": 0.0},     # no breathing condition: what does it add?
}


# --- Raw records: just enough CBOR ----------------------------------------------

def cbor(b, i=0):
    """Decodes one CBOR item of `b` at `i`: (value, next index). Tags are dropped."""
    ib = b[i]
    i += 1
    major, info = ib >> 5, ib & 31
    if major == 7:
        if info == 20:
            return False, i
        if info == 21:
            return True, i
        if info == 25:
            return struct.unpack_from(">e", b, i)[0], i + 2
        if info == 26:
            return struct.unpack_from(">f", b, i)[0], i + 4
        if info == 27:
            return struct.unpack_from(">d", b, i)[0], i + 8
        if info == 24:
            return None, i + 1
        if info == 31:
            raise ValueError("cbor: stray break")
        return None, i
    if info < 24:
        n = info
    elif info < 28:
        size = 1 << (info - 24)
        n = int.from_bytes(b[i:i + size], "big")
        i += size
    elif info == 31 and major in (2, 3, 4, 5):
        n = None
    else:
        raise ValueError("cbor: bad length")
    if major == 0:
        return n, i
    if major == 1:
        return -1 - n, i
    if major in (2, 3):
        if n is None:
            parts = []
            while b[i] != 0xFF:
                v, i = cbor(b, i)
                parts.append(v if isinstance(v, bytes) else str(v).encode())
            data, i = b"".join(parts), i + 1
        else:
            if i + n > len(b):
                raise ValueError("cbor: cut off")
            data, i = bytes(b[i:i + n]), i + n
        return (data if major == 2 else data.decode("utf-8", "replace")), i
    if major == 4:
        out = []
        while (n is None and b[i] != 0xFF) or (n is not None and len(out) < n):
            v, i = cbor(b, i)
            out.append(v)
        return out, i + (n is None)
    if major == 5:
        out, k = {}, 0
        while (n is None and b[i] != 0xFF) or (n is not None and k < n):
            key, i = cbor(b, i)
            v, i = cbor(b, i)
            if isinstance(key, (str, int)):
                out[key] = v
            k += 1
        return out, i + (n is None)
    return cbor(b, i)  # major 6: a tag, then its item


def piezo_record(hexp):
    """(unix ms, {"left": bytes, "right": bytes}) of a piezo-dual record, else None."""
    try:
        rec, _ = cbor(bytes.fromhex(hexp))
    except (ValueError, IndexError, struct.error, RecursionError):
        return None
    if not isinstance(rec, dict) or rec.get("type") != "piezo-dual":
        return None
    ts = rec.get("ts")
    if not isinstance(ts, (int, float)) or isinstance(ts, bool) or not math.isfinite(ts):
        return None
    out = {}
    for side in SIDES:
        raw = rec.get(side + "1")
        if isinstance(raw, bytes) and len(raw) >= 200 and len(raw) % 4 == 0:
            out[side] = raw
    return int(round(ts * 1000)), out


# --- Signal: one second of piezo to activity and the breathing band -----------------

class Biquad:
    """A 2nd-order IIR filter (RBJ cookbook), as crates/vitals."""

    def __init__(self, fs, f0, high):
        w = 2 * math.pi * f0 / fs
        s, c = math.sin(w), math.cos(w)
        alpha = s / (2 * math.sqrt(0.5))
        a0 = 1 + alpha
        b = ((1 + c) / 2, -(1 + c), (1 + c) / 2) if high else ((1 - c) / 2, 1 - c, (1 - c) / 2)
        self.b0, self.b1, self.b2 = b[0] / a0, b[1] / a0, b[2] / a0
        self.a1, self.a2 = -2 * c / a0, (1 - alpha) / a0
        self.z1 = self.z2 = 0.0

    def run(self, x):
        y = self.b0 * x + self.z1
        self.z1 = self.b1 * x - self.a1 * y + self.z2
        self.z2 = self.b2 * x - self.a2 * y
        return y


FILL_HI, FILL_LO = 2147483647, -2147483648  # not readings (crates/presence is_fill)


class Signal:
    """One side's filters."""

    def __init__(self):
        self.offset = None
        self.last = 0
        self.hp = (Biquad(100, 1.0, True), Biquad(100, 1.0, True))
        self.card_lp = Biquad(100, 10.0, False)
        self.lp = (Biquad(5, 0.7, False), Biquad(5, 0.7, False))

    def second(self, raw):
        """(activity, [5 breathing-band samples]) for one record's samples."""
        n = len(raw) // 4
        x = list(struct.unpack_from(f"<{n}i", raw))
        if FILL_HI in x or FILL_LO in x:
            last = self.last
            for i, v in enumerate(x):
                if v == FILL_HI or v == FILL_LO:
                    x[i] = last
                else:
                    last = v
        self.last = x[-1]
        if self.offset is None:
            self.offset = x[0]  # so the filters start near rest
        off, k = self.offset, n // 100
        hp0, hp1, clp = self.hp[0].run, self.hp[1].run, self.card_lp.run
        ss, slow = 0.0, []
        for j in range(100):
            v = sum(x[j * k:(j + 1) * k]) / k - off
            slow.append(v)
            y = clp(hp1(hp0(v)))
            ss += y * y
        lp0, lp1 = self.lp
        resp = [lp1.run(lp0.run(sum(slow[j * 20:(j + 1) * 20]) / 20)) for j in range(5)]
        return math.sqrt(ss / 100), resp


def regularity(y):
    """Breathing regularity of a 5 Hz breathing-band slice, 0 to 1: the highest
    autocorrelation peak at a lag of 1.6 to 10 s (37 to 6 breaths a minute),
    after removing the straight-line trend."""
    n = len(y)
    if n < 150:
        return 0.0
    tm = (n - 1) / 2
    ym = sum(y) / n
    sxy = sum((i - tm) * (v - ym) for i, v in enumerate(y))
    sxx = n * (n * n - 1) / 12
    slope = sxy / sxx
    z = [v - ym - slope * (i - tm) for i, v in enumerate(y)]
    e0 = sum(v * v for v in z)
    if e0 <= 0:
        return 0.0
    acf = [sum(a * b for a, b in zip(z, z[lag:])) / e0 for lag in range(7, 52)]
    best = 0.0
    for j in range(1, len(acf) - 1):
        if acf[j] >= acf[j - 1] and acf[j] >= acf[j + 1] and acf[j] > best:
            best = acf[j]
    return min(best, 1.0)


# --- One side's detector ---------------------------------------------------------

class SideDetector:
    """Seconds in, epochs and sleep/wake events out. Times are Unix ms."""

    def __init__(self, side, dawn_after_min=DAWN_AFTER_MIN, rules=None):
        self.side = side
        self.dawn_after_min = dawn_after_min
        rules = rules or {}
        self.onset_min = rules.get("onsetMinutes", ONSET_MIN)
        self.reg_share = rules.get("regShare", REG_SHARE)
        self.followers = []        # detectors with other rules, fed this one's epochs
        self.sig = Signal()
        self.acts = deque(maxlen=BASELINE_S)
        self.resp = deque(maxlen=60 * 5)
        self.last_ms = None
        self.epoch = None          # index of the epoch being filled (ms // 30 s)
        self.ep_seconds = 0
        self.ep_moves = 0
        self.presence = None       # (ms, "in" / "out" / other) from the hub
        self.rival = None          # the other side's detector
        self.one_sleeper = False   # the hub's bed mode: one person, either side
        # The night so far.
        self.first_epoch = None
        self.labels = []           # one of "o", "w", "s", "-" per epoch from first_epoch
        self.moved = {}            # epoch -> share of its seconds that were movement seconds, in bed only
        self.recent = deque(maxlen=max(self.onset_min * 60 // EPOCH_S, WAKE_EPOCHS))  # (epoch, in bed, mobile, regular)
        self.asleep = False
        self.in_bed_ms = None      # first epoch in bed
        self.onset_ms = None       # first sleep onset
        self.night_at_ms = None    # when that onset was known
        self.dawn_at_ms = None     # when Dawn would have started
        self.stretches = []        # [[asleep from, until]], the last one open (until None) while asleep
        self.events = []           # (ms, kind, detail) since the last take_events()
        self.epochs_done = 0
        self.in_bed = False        # as of the last finished epoch
        self.at_ms = None          # that epoch's end

    # -- input --

    def set_presence(self, ms, state):
        self.presence = (ms, state)

    def push(self, ms, raw):
        """One second of the side's raw piezo samples starting at `ms`."""
        if self.last_ms is not None:
            if ms <= self.last_ms:
                return
            if ms - self.last_ms > MAX_GAP_S * 1000:
                self.sig = Signal()
                self.resp.clear()
        self.last_ms = ms
        ep = ms // (EPOCH_S * 1000)
        if self.epoch is None:
            self.epoch = ep
        elif ep != self.epoch:
            self._close(self.epoch)
            self.epoch, self.ep_seconds, self.ep_moves = ep, 0, 0
        act, resp = self.sig.second(raw)
        base = self.baseline()
        if base > 0 and act > MOVE_RATIO * base:
            self.ep_moves += 1
        self.acts.append(act)
        self.resp.extend(resp)
        self.ep_seconds += 1

    # -- epochs --

    def baseline(self):
        """Median activity of the last BASELINE_S seconds; 0 with under 30 s of them."""
        return sorted(self.acts)[len(self.acts) // 2] if len(self.acts) >= 30 else 0.0

    def _in_bed(self, end_ms):
        base = self.baseline()
        if self.one_sleeper and self.rival is not None and base < self.rival.baseline():
            return False
        p = self.presence
        if p and 0 <= end_ms - p[0] <= PRESENCE_MAX_AGE_MS and p[1] in ("in", "out"):
            return p[1] == "in"
        return base > EMPTY_ACTIVITY

    def _label(self, ep, ch):
        if self.first_epoch is None:
            self.first_epoch = ep
        i = ep - self.first_epoch
        if i < 0:
            return
        while len(self.labels) < i:
            self.labels.append("-")
        if len(self.labels) == i:
            self.labels.append(ch)
        else:
            self.labels[i] = ch

    def _relabel(self, from_ms, ch):
        if self.first_epoch is None:
            return
        for i in range(max(0, from_ms // (EPOCH_S * 1000) - self.first_epoch), len(self.labels)):
            if self.labels[i] in ("w", "s"):
                self.labels[i] = ch

    def _close(self, ep):
        start, end = ep * EPOCH_S * 1000, (ep + 1) * EPOCH_S * 1000
        if self.ep_seconds < EPOCH_S // 2:
            self._label(ep, "-")  # too little data to say anything; the state holds
            for f in self.followers:
                f._label(ep, "-")
            return
        in_bed = self._in_bed(end)
        mobile = self.ep_moves >= MOBILE_SECONDS
        regular = regularity(list(self.resp)) >= REG_MIN if in_bed else False
        if in_bed:
            self.moved[ep] = round(self.ep_moves / self.ep_seconds, 3)
        self.decide(ep, in_bed, mobile, regular)
        for f in self.followers:
            f.decide(ep, in_bed, mobile, regular)

    def decide(self, ep, in_bed, mobile, regular):
        """One finished epoch: is this side asleep now?"""
        start, end = ep * EPOCH_S * 1000, (ep + 1) * EPOCH_S * 1000
        self.epochs_done += 1
        self.in_bed, self.at_ms = in_bed, end
        self.recent.append((ep, in_bed, mobile, regular))
        if in_bed and self.in_bed_ms is None:
            self.in_bed_ms = start
            self.events.append((start, "inBed", None))
        if not in_bed:
            if self.asleep:
                self._wake(start)
            self._label(ep, "o")
        elif self.asleep:
            last = list(self.recent)[-WAKE_EPOCHS:]
            mob = [e for e, _, m, _ in last if m]
            if len(last) == WAKE_EPOCHS and len(mob) >= WAKE_MOBILE:
                self._wake(mob[0] * EPOCH_S * 1000)
                self._label(ep, "w")
            else:
                self._label(ep, "s")
        else:
            self._label(ep, "w")
            # A variant's longer stretch is for the night's first onset only.
            need = (self.onset_min if self.onset_ms is None else ONSET_MIN) * 60 // EPOCH_S
            run = list(self.recent)[-need:]
            if (len(run) == need and run[-1][0] - run[0][0] == need - 1
                    and all(b for _, b, _, _ in run)
                    and sum(1 for _, _, m, _ in run if m) <= ONSET_MAX_MOBILE
                    and (self.onset_ms is not None
                         or sum(1 for _, _, _, r in run if r) >= self.reg_share * need)):
                first = next(e for e, _, m, _ in run if not m)
                self._sleep(first * EPOCH_S * 1000, end)
        self._dawn(end)

    def _sleep(self, onset, now):
        self.asleep = True
        self.stretches.append([onset, None])
        self._relabel(onset, "s")
        if self.onset_ms is None:
            self.onset_ms, self.night_at_ms = onset, now
            self.events.append((now, "night", onset))
        else:
            self.events.append((now, "asleepAgain", onset))

    def _wake(self, at):
        self.asleep = False
        if self.stretches and self.stretches[-1][1] is None:
            self.stretches[-1][1] = max(at, self.stretches[-1][0])
        self._relabel(at, "w")
        self.events.append((at, "awake", None))

    def paused_ms(self, now):
        """How long wakes have held the Dawn timer back so far."""
        total = 0
        for (_, a), (b, _) in zip(self.stretches, self.stretches[1:]):
            if b - a >= DAWN_PAUSE_MIN * 60_000:
                total += b - a
        if self.stretches and self.stretches[-1][1] is not None and not self.asleep:
            a = self.stretches[-1][1]
            if now - a >= DAWN_PAUSE_MIN * 60_000:
                total += now - a
        return min(total, DAWN_PAUSE_CAP_MIN * 60_000)

    def _dawn(self, now):
        if self.onset_ms is None or self.dawn_at_ms is not None:
            return
        due = self.onset_ms + self.dawn_after_min * 60_000 + self.paused_ms(now)
        if now >= due:
            self.dawn_at_ms = now
            self.events.append((now, "dawn", due))

    # -- output --

    def take_events(self):
        ev, self.events = self.events, []
        return ev

    def wake_ms(self):
        """The end of the last asleep stretch; None while still asleep or never asleep."""
        if not self.stretches or self.stretches[-1][1] is None:
            return None
        return self.stretches[-1][1]

    def verdict(self):
        """What the hub is told: asleep or awake as of the last finished epoch,
        and since when asleep; None out of bed (the hub then hears nothing)."""
        if self.at_ms is None or not self.in_bed:
            return None
        v = {"side": self.side, "state": "asleep" if self.asleep else "awake", "atMs": self.at_ms}
        if self.asleep and self.stretches:
            v["sinceMs"] = self.stretches[-1][0]
        return v

    def brief(self):
        """The result without the per-epoch series (what a variant saves)."""
        return {k: v for k, v in self.result().items() if k != "epochs"}

    def result(self):
        return {"inBedMs": self.in_bed_ms, "onsetMs": self.onset_ms, "nightAtMs": self.night_at_ms,
                "dawnAtMs": self.dawn_at_ms, "wakeMs": self.wake_ms(), "asleepNow": self.asleep,
                "stretches": [list(s) for s in self.stretches],
                "dawnAfterMinutes": self.dawn_after_min,
                "epochs": {"startMs": None if self.first_epoch is None else self.first_epoch * EPOCH_S * 1000,
                           "seconds": EPOCH_S, "labels": "".join(self.labels),
                           # Movement per epoch, the hub's unit (crates/vitals): the share
                           # of seconds that were movement seconds; None out of bed.
                           "movement": [self.moved.get((self.first_epoch or 0) + i)
                                        for i in range(len(self.labels))]}}


# --- Nights ------------------------------------------------------------------------

def night_of(ms):
    """The night (evening's local date, TZ) that owns unix ms: noon to noon."""
    dt = datetime.fromtimestamp(ms / 1000)
    return dt.date() - timedelta(days=1) if dt.hour < SPLIT_H else dt.date()


def hhmm(ms):
    return "-" if ms is None else datetime.fromtimestamp(ms / 1000).strftime("%H:%M:%S")


class Shadow:
    """Runs both sides over a feed, night by night, and writes what it finds.

    `on_raw` and `on_state` are the logger's hooks (its raw and events
    threads); neither raises, so a fault here cannot stop the recording.
    """

    def __init__(self, data=None, log=None, write=True):
        self.data, self.log, self.write = data, log or (lambda _m: None), write
        self.lock = threading.Lock()
        self.night = None
        self.sides = {}
        self.clock = {}           # side -> {"nightMs", "dawnMs"}: the clock schedule's own switches
        self.stage = {}           # side -> the profile stage last seen
        self.dawn_after = {}      # side -> the running profile's dawnAfterMinutes
        self.one_sleeper = False  # presence.bedMode == "oneSleeper"
        self.last_save = 0.0
        self.errors = 0
        self.last_error = None
        self.last_epoch_at = None
        self.quiet = False        # catching up from files: no log lines
        self.catching = False     # hold(): the live feed is kept in _held, not fed
        self._held = deque()      # ("raw", ms, subject, hex) / ("state", ms, state), in arrival order
        self._held_dropped = 0
        self._replayed_state_ms = None  # the last state event a replay fed
        self._sent = None         # the verdicts last handed out
        self._start(None)

    def _start(self, night):
        self.night = night
        self.sides = {s: SideDetector(s, self.dawn_after.get(s, DAWN_AFTER_MIN)) for s in SIDES}
        self.sides["left"].rival, self.sides["right"].rival = self.sides["right"], self.sides["left"]
        for d in self.sides.values():
            d.one_sleeper = self.one_sleeper
        # The variants see the baseline's epochs; only their verdicts differ.
        self.variants = {name: {s: SideDetector(s, self.dawn_after.get(s, DAWN_AFTER_MIN), rules) for s in SIDES}
                         for name, rules in VARIANTS.items()}
        for by_side in self.variants.values():
            for s, d in by_side.items():
                self.sides[s].followers.append(d)
        self.clock = {s: {"nightMs": None, "dawnMs": None} for s in SIDES}

    def _roll(self, ms):
        night = night_of(ms)
        if night != self.night:
            if self.night is not None:
                self.save()
            self._start(night)

    # -- hooks --

    def on_raw(self, _seq, ms, subject, hexp):
        if not subject.endswith("piezo"):
            return
        try:
            if self._hold(("raw", ms, subject, hexp)):
                return
            rec = piezo_record(hexp)
            if rec:
                with self.lock:
                    self._feed(rec[0], rec[1])
        except Exception as e:  # noqa: BLE001 - never break the recording
            self._fault(e)

    def on_state(self, ms, state):
        """One state event (the /v1/events `data:` JSON, text or already parsed)."""
        try:
            if self._hold(("state", ms, state)):
                return
            self._take_state(ms, state)
        except Exception as e:  # noqa: BLE001
            self._fault(e)

    def _take_state(self, ms, state):
        if isinstance(state, (str, bytes)):
            state = json.loads(state)
        with self.lock:
            self._state(ms, state)

    # -- catching up while the live feed runs (catch_up below) --

    def hold(self):
        """From now the hooks keep what the live feed hands over instead of
        feeding it, until release(). The logger calls this before its feeds
        start, so a replay of tonight's files can run beside them."""
        with self.lock:
            self.catching = True

    def _hold(self, item):
        if not self.catching:
            return False
        with self.lock:
            if not self.catching:
                return False  # released between the two looks
            if len(self._held) >= HOLD_MAX:
                self._held.popleft()
                self._held_dropped += 1
            self._held.append(item)
            return True

    def release(self):
        """Feeds what was held, in the order it came, then lets the hooks feed
        again. The files a replay read and the held feed overlap: a raw second
        already fed changes nothing (SideDetector.push), and a state event no
        newer than the replay's last is skipped. The feeds are never blocked
        for longer than one record."""
        while True:
            with self.lock:
                if not self._held:
                    self.catching = False
                    dropped, self._held_dropped = self._held_dropped, 0
                    break
                item = self._held.popleft()
            try:
                if item[0] == "raw":
                    rec = piezo_record(item[3])
                    if rec:
                        with self.lock:
                            self._feed(rec[0], rec[1])
                elif self._replayed_state_ms is None or item[1] > self._replayed_state_ms:
                    self._take_state(item[1], item[2])
            except Exception as e:  # noqa: BLE001 - as the hooks: never raise
                self._fault(e)
        if dropped:
            self._fault(OverflowError(f"catching up took too long: {dropped} live records were not scored"))

    def reset(self):
        """Forgets the night so far (a replay that failed half-way): start from now."""
        with self.lock:
            self.stage, self._replayed_state_ms, self._sent = {}, None, None
            self._start(None)

    def _fault(self, e):
        self.errors += 1
        msg = f"{type(e).__name__}: {e}"[:200]
        if msg != self.last_error:
            self.last_error = msg
            self.log(f"sleep: {msg}")

    # -- work --

    def _state(self, ms, s):
        if not isinstance(s, dict):
            return
        self._roll(ms)
        pres = s.get("presence") if isinstance(s.get("presence"), dict) else {}
        stages = s.get("profileStages") if isinstance(s.get("profileStages"), list) else []
        profiles = {p.get("id"): p for p in s.get("profiles") or [] if isinstance(p, dict)}
        if isinstance(pres.get("bedMode"), str):
            self.one_sleeper = pres["bedMode"] == "oneSleeper"
            for d in self.sides.values():
                d.one_sleeper = self.one_sleeper
        for i, side in enumerate(SIDES):
            st = pres.get(side)
            if isinstance(st, dict) and isinstance(st.get("state"), str):
                self.sides[side].set_presence(ms, st["state"])
            cur = stages[i] if i < len(stages) and isinstance(stages[i], dict) else None
            stage = cur.get("stage") if cur else None
            if cur:
                night = (profiles.get(cur.get("profileId")) or {}).get("night") or {}
                after = night.get("dawnAfterMinutes")
                if isinstance(after, (int, float)) and not isinstance(after, bool) and 0 < after <= 720:
                    self.dawn_after[side] = after
                    self.sides[side].dawn_after_min = after
                    for by_side in self.variants.values():
                        by_side[side].dawn_after_min = after
            if stage != self.stage.get(side):
                # The first event after a start only tells where the schedule is, not when it got there.
                seen = side in self.stage
                self.stage[side] = stage
                if seen and stage in ("night", "dawn") and self.clock[side][stage + "Ms"] is None:
                    self.clock[side][stage + "Ms"] = ms
                    if not self.quiet:
                        self._line(ms, side, f"clock schedule switched to {stage.capitalize()} at {hhmm(ms)}")

    def _feed(self, ms, raws):
        self._roll(ms)
        for side, raw in raws.items():
            d = self.sides[side]
            before = d.epochs_done
            d.push(ms, raw)
            if d.epochs_done != before:
                self.last_epoch_at = time.time()
            for at, kind, detail in d.take_events():
                self._event(side, at, kind, detail)
            for f in d.followers:
                f.events.clear()  # the variants are scored, not narrated
        if self.write and not self.quiet and time.time() - self.last_save > SAVE_EVERY_S:
            self.save()

    def _event(self, side, at, kind, detail):
        c = self.clock[side]
        if kind == "night":
            stage = self.stage.get(side) or "no profile running"
            clock = f"clock schedule: Night at {hhmm(c['nightMs'])}" if c["nightMs"] else f"clock schedule is in: {stage}"
            text = f"asleep since {hhmm(detail)}; would have switched to Night at {hhmm(at)} ({clock})"
        elif kind == "dawn":
            clock = f"clock schedule: Dawn at {hhmm(c['dawnMs'])}" if c["dawnMs"] else "clock schedule: no Dawn yet"
            text = f"would have switched to Dawn at {hhmm(at)} (due {hhmm(detail)}; {clock})"
        elif kind == "awake":
            text = f"awake at {hhmm(at)}"
        elif kind == "asleepAgain":
            text = f"asleep again since {hhmm(detail)}"
        elif kind == "inBed":
            text = f"in bed at {hhmm(at)}"
        else:
            return
        if not self.quiet:
            self._line(at, side, text)
            if self.write:
                self.save()

    def _line(self, ms, side, text):
        self.log(f"sleep shadow: {side}: {text}")
        if not (self.write and self.data):
            return
        try:
            os.makedirs(os.path.join(self.data, "sleep"), exist_ok=True)
            with open(os.path.join(self.data, "sleep", "shadow.log"), "a") as f:
                f.write(f"{time.strftime('%Y-%m-%d %H:%M:%S')} night {self.night} {side}: {text}\n")
        except OSError as e:
            self._fault(e)

    # -- output --

    def take_verdicts(self, rule=DETECTOR):
        """The verdicts of `rule` (the baseline or a variant's name) to post to
        the hub: one per side in bed. Empty when no epoch finished since the
        last call, so a stalled feed goes silent and the hub falls back."""
        with self.lock:
            by_side = self.sides if rule == DETECTOR else self.variants.get(rule)
            if by_side is None or self.quiet or self.catching:
                return []  # catching up: the night so far is not known yet
            out = [v for v in (d.verdict() for d in by_side.values()) if v]
            key = [rule] + [(v["side"], v["atMs"]) for v in out]
            if key == self._sent:
                return []
            self._sent = key
            return out

    def result(self):
        return {"v": VERSION, "detector": DETECTOR, "night": None if self.night is None else self.night.isoformat(),
                "updatedMs": int(time.time() * 1000), "timeZone": os.environ.get("TZ", "UTC"),
                "params": PARAMS, "clock": self.clock,
                "sides": {s: d.result() for s, d in self.sides.items()},
                "variants": {name: {"rules": VARIANTS[name], "sides": {s: d.brief() for s, d in by_side.items()}}
                             for name, by_side in self.variants.items()}}

    def save(self):
        """Writes <data>/sleep/<night>.json (nothing for a night with no epochs)."""
        self.last_save = time.time()
        if not (self.write and self.data) or self.night is None:
            return
        if not any(d.epochs_done for d in self.sides.values()):
            return
        try:
            folder = os.path.join(self.data, "sleep")
            os.makedirs(folder, exist_ok=True)
            path = os.path.join(folder, f"{self.night.isoformat()}.json")
            tmp = f"{path}.{os.getpid()}.tmp"
            with open(tmp, "w") as f:
                json.dump(self.result(), f, separators=(",", ":"))
            os.replace(tmp, path)
        except OSError as e:
            self._fault(e)

    def health(self, now=None):
        """For the logger's /health: is it running? No sleep data (that page is open)."""
        now = time.time() if now is None else now
        return {"enabled": True, "detector": DETECTOR, "night": None if self.night is None else self.night.isoformat(),
                # True from the logger's start until tonight's files are replayed (catch_up).
                "catchingUp": self.catching,
                "epochs": sum(d.epochs_done for d in self.sides.values()),
                "lastEpochAgeSeconds": None if self.last_epoch_at is None else round(now - self.last_epoch_at, 1),
                "errors": self.errors, "lastError": self.last_error}


# --- Recorded nights ----------------------------------------------------------------

def _gz_lines(path):
    try:
        with gzip.open(path, "rt", encoding="utf-8", errors="replace") as f:
            for line in f:
                yield line
    except (EOFError, OSError, gzip.BadGzipFile):
        return  # a file still being written ends torn


def _raw_records(files):
    for f in files:
        for line in _gz_lines(f["path"]):
            parts = line.split()
            if len(parts) == 3 and parts[1].endswith("piezo"):
                rec = piezo_record(parts[2])
                if rec:
                    yield rec


def _state_events(files):
    for f in files:
        for line in _gz_lines(f["path"]):
            try:
                d = json.loads(line)
                yield int(d["ms"]), d["state"]
            except (ValueError, KeyError, TypeError):
                continue


def night_files(data, night):
    """(raw files, state files) of a night, oldest first (dashboard.py's naming)."""
    import dashboard
    files = dashboard.nights_files(data).get(night, [])
    return [f for f in files if f["kind"] == "raw"], [f for f in files if f["kind"] == "state"]


def replay(data, night, shadow=None):
    """Runs a recorded night's files through a Shadow (a fresh, non-writing one
    unless given) and returns it. State events are fed in time order with the
    raw records."""
    raw_files, state_files = night_files(data, night)
    sh = shadow or Shadow(data, write=False)
    was_quiet, sh.quiet = sh.quiet, True
    try:
        states = _state_events(state_files)
        nxt = next(states, None)
        for ms, raws in _raw_records(raw_files):
            while nxt is not None and nxt[0] <= ms:
                try:
                    sh._take_state(nxt[0], nxt[1])  # not on_state: that one holds while catching up
                    sh._replayed_state_ms = nxt[0]
                except Exception as e:  # noqa: BLE001 - one bad line, as on the live feed
                    sh._fault(e)
                nxt = next(states, None)
            if night_of(ms) != night:
                continue  # an hour file can straddle noon
            with sh.lock:
                sh._feed(ms, raws)
    finally:
        sh.quiet = was_quiet
    return sh


def catch_up(shadow, now=None):
    """At the logger's start: rebuild tonight's state from the files on disk,
    so a restart in the night does not lose the onset. Never raises.

    It takes a minute for a full night, so the logger runs it in a thread
    beside its feeds (bedussi_logger.start_shadow): after shadow.hold() the
    hooks keep the live records, and when the files are read this feeds them
    and lets the hooks through (shadow.release()). If the replay fails the
    detector starts from now, with what was held."""
    now = time.time() if now is None else now
    t = time.time()
    try:
        replay(shadow.data, night_of(int(now * 1000)), shadow)
        n = sum(d.epochs_done for d in shadow.sides.values())
        if n:
            shadow.save()
        shadow.log(f"sleep: caught up on tonight's files, {n} epochs in {time.time() - t:.1f} s")
    except Exception as e:  # noqa: BLE001 - start from now instead
        shadow.log(f"sleep: catching up failed ({type(e).__name__}: {e}); starting from now")
        shadow.reset()
    finally:
        shadow.release()


# --- Scoring against Eight Sleep ------------------------------------------------------

def _es_ms(iso):
    return int(datetime.fromisoformat(iso.replace("Z", "+00:00")).timestamp() * 1000)


def eightsleep_reference(data, night):
    """Eight Sleep's onset and wake for the night (its file is named by the wake
    date): [{"side", "onsetMs", "wakeMs", "inBedMs"}], the main session of each user."""
    folder = os.path.join(data, "eightsleep")
    wake = (night + timedelta(days=1)).isoformat()
    out = []
    try:
        users = sorted(os.listdir(folder))
    except (FileNotFoundError, NotADirectoryError):
        return out
    for user in users:
        try:
            with open(os.path.join(folder, user, f"{wake}.json")) as f:
                d = json.load(f)
        except (FileNotFoundError, NotADirectoryError, ValueError):
            continue
        sessions = [s for s in d.get("sessions") or [] if isinstance(s, dict)]
        main = [s for s in sessions if str(s.get("id")) == str(d.get("mainSessionId"))] or sessions[:1]
        for s in main:
            try:
                ref = {"onsetMs": _es_ms(s["sleepStart"]), "wakeMs": _es_ms(s["sleepEnd"])}
            except (KeyError, ValueError, TypeError, AttributeError):
                continue
            side = (s.get("device") or {}).get("side") if isinstance(s.get("device"), dict) else None
            ref["side"] = side if side in SIDES else None
            try:
                ref["inBedMs"] = _es_ms(s.get("presenceStart") or s["ts"])
            except (KeyError, ValueError, TypeError, AttributeError):
                ref["inBedMs"] = None
            out.append(ref)
    return out


def score(result, refs, limit_min=10):
    """Onset and wake errors of a night's result against Eight Sleep, minutes
    (positive: we were later). One row per reference session; the side is Eight
    Sleep's, or the side we saw asleep when it names none."""
    rows = []
    for ref in refs:
        side = ref.get("side")
        if side not in SIDES:
            slept = [s for s in SIDES if result["sides"][s]["onsetMs"]]
            side = slept[0] if len(slept) == 1 else None
        ours = result["sides"].get(side) if side else None
        row = {"side": side, "reference": "eightSleep", "refOnsetMs": ref["onsetMs"], "refWakeMs": ref["wakeMs"],
               "onsetMs": ours and ours["onsetMs"], "wakeMs": ours and ours["wakeMs"],
               "onsetErrorMin": None, "wakeErrorMin": None, "onsetWithinLimit": None, "limitMin": limit_min}
        if ours and ours["onsetMs"]:
            row["onsetErrorMin"] = round((ours["onsetMs"] - ref["onsetMs"]) / 60_000, 1)
            row["onsetWithinLimit"] = abs(row["onsetErrorMin"]) <= limit_min
        elif ours:
            row["onsetWithinLimit"] = False  # a night Eight Sleep saw and we did not
        if ours and ours["wakeMs"]:
            row["wakeErrorMin"] = round((ours["wakeMs"] - ref["wakeMs"]) / 60_000, 1)
        rows.append(row)
    return rows


def load_result(data, night):
    try:
        with open(os.path.join(data, "sleep", f"{night.isoformat()}.json")) as f:
            r = json.load(f)
        return r if isinstance(r, dict) and r.get("v") == VERSION else None
    except (FileNotFoundError, ValueError):
        return None


def night_movement(data, night):
    """{side: [(epoch start ms, share of movement seconds)]} from the saved
    result, for a night the hub has no movement for; {} without one."""
    r = load_result(data, night)
    out = {}
    for side, d in ((r or {}).get("sides") or {}).items():
        ep = d.get("epochs") or {}
        start, step, vals = ep.get("startMs"), (ep.get("seconds") or EPOCH_S) * 1000, ep.get("movement")
        if start is None or not isinstance(vals, list):
            continue
        pts = [(start + i * step, v) for i, v in enumerate(vals) if isinstance(v, (int, float))]
        if pts:
            out[side] = pts
    return out


def night_score(data, night):
    """What the night's summary shows: the saved result (without the epoch
    labels) and its score; None when the detector has nothing for the night."""
    r = load_result(data, night)
    if not r:
        return None
    sides = {s: {k: v for k, v in d.items() if k != "epochs"} for s, d in r["sides"].items()}
    refs = eightsleep_reference(data, night)
    variants = {name: {"rules": v.get("rules"), "sides": v["sides"], "score": score(v, refs)}
                for name, v in (r.get("variants") or {}).items()
                if isinstance(v, dict) and isinstance(v.get("sides"), dict)}
    return {"detector": r.get("detector"), "updatedMs": r.get("updatedMs"), "clock": r.get("clock"),
            "sides": sides, "score": score(r, refs), "variants": variants}


def report(result, rows, refs=None):
    """A replayed night as text; with Eight Sleep's `refs`, the variants too."""
    fmt = lambda v: "-" if v is None else f"{v:+.1f} min"
    out = [f"Night of {result['night']} ({result['timeZone']}), detector {result['detector']}"]
    for side in SIDES:
        d, c = result["sides"][side], result["clock"][side]
        if not d["inBedMs"]:
            out.append(f"  {side}: not in bed")
            continue
        out.append(f"  {side}: in bed {hhmm(d['inBedMs'])}, asleep {hhmm(d['onsetMs'])}, "
                   f"final wake {hhmm(d['wakeMs'])}, {len(d['stretches'])} asleep stretches")
        out.append(f"    would have switched to Night at {hhmm(d['nightAtMs'])}, Dawn at {hhmm(d['dawnAtMs'])}; "
                   f"the clock schedule did Night at {hhmm(c['nightMs'])}, Dawn at {hhmm(c['dawnMs'])}")
    if not rows:
        out.append("  no Eight Sleep reference for this night")
    for r in rows:
        ok = {True: "within", False: "OUTSIDE", None: "?"}[r["onsetWithinLimit"]]
        out.append(f"  Eight Sleep ({r['side']}): asleep {hhmm(r['refOnsetMs'])}, awake {hhmm(r['refWakeMs'])}; "
                   f"onset error {fmt(r['onsetErrorMin'])} ({ok} {r['limitMin']} min), "
                   f"wake error {fmt(r['wakeErrorMin'])}")
    for name, v in (result.get("variants") or {}).items():
        if not refs:
            for side, d in v["sides"].items():
                if d.get("inBedMs"):
                    out.append(f"  {name} ({side}): asleep {hhmm(d['onsetMs'])}, Night at {hhmm(d['nightAtMs'])}, "
                               f"final wake {hhmm(d['wakeMs'])}")
        for r in score(v, refs or []):
            d = v["sides"].get(r["side"]) or {}
            ok = {True: "within", False: "OUTSIDE", None: "?"}[r["onsetWithinLimit"]]
            out.append(f"  {name} ({r['side']}): asleep {hhmm(r['onsetMs'])}, Night at {hhmm(d.get('nightAtMs'))}, "
                       f"final wake {hhmm(r['wakeMs'])}; onset error {fmt(r['onsetErrorMin'])} ({ok}), "
                       f"wake error {fmt(r['wakeErrorMin'])}")
    return "\n".join(out)


def main(argv=None):
    import argparse
    ap = argparse.ArgumentParser(description="Replay a recorded night through the sleep detector and score it.")
    sub = ap.add_subparsers(dest="cmd", required=True)
    rp = sub.add_parser("replay", help="replay one night (the evening's date) and score it against Eight Sleep")
    rp.add_argument("night", help="YYYY-MM-DD, the evening the night began")
    rp.add_argument("--data", default=os.environ.get("BEDUSSI_DATA", "/data"),
                    help="the logger's data dir: raw/, state/, eightsleep/ (default $BEDUSSI_DATA or /data)")
    rp.add_argument("--write", action="store_true", help="save the result as <data>/sleep/<night>.json")
    rp.add_argument("--json", action="store_true", help="print the result and score as JSON")
    a = ap.parse_args(argv)
    night = date.fromisoformat(a.night)
    raw_files, _ = night_files(a.data, night)
    if not raw_files:
        print(f"no raw files for the night of {night} in {a.data}/raw", file=sys.stderr)
        return 1
    sh = replay(a.data, night, Shadow(a.data, write=a.write))
    if a.write:
        sh.save()
    result = sh.result()
    refs = eightsleep_reference(a.data, night)
    rows = score(result, refs)
    if a.json:
        print(json.dumps({"result": result, "score": rows,
                          "variants": {n: score(v, refs) for n, v in result["variants"].items()}}))
    else:
        print(report(result, rows, refs))
    return 0


if __name__ == "__main__":
    sys.exit(main())
