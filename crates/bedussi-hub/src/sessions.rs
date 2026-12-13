//! Sleep sessions: turns a side's in-bed / out-of-bed readings into nights
//! and naps, by the rules in `docs/SESSIONS.md`.
//!
//! Two steps, both incremental so the same code serves the live hub and a
//! rebuild from raw history:
//!
//! 1. [`Debouncer`]: readings become confirmed changes. A change counts once
//!    it has lasted [`DEBOUNCE_MS`], timed from when it began. A pause in
//!    readings longer than that is a data gap (unknown).
//! 2. [`Builder`]: confirmed changes become sessions (joining exits,
//!    closing, keep or drop, night or nap).
//!
//! [`Tracker`] runs both. Bed modes (which side's presence feeds which
//! tracker) are the caller's job, as is presence detection itself.


use jiff::Timestamp;
use jiff::civil;
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};

const MINUTE_MS: i64 = 60_000;

/// A change of presence counts once it has lasted this long (fixed).
pub const DEBOUNCE_MS: i64 = MINUTE_MS;
/// Exits up to this long always join a session (fixed).
pub const SHORT_EXIT_MS: i64 = 15 * MINUTE_MS;
/// A wake signal (alarm stopped, bed turned off by hand) ends the session
/// at once if the sleeper is out of bed by this long after it (fixed).
pub const WAKE_WINDOW_MS: i64 = 60 * MINUTE_MS;

/// What happens to past sessions when a setting changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OnChange {
    #[default]
    ForwardOnly,
    /// Rebuild from raw data, as far back as raw data is kept.
    Rebuild,
}

/// The whole bed's session settings, changeable in the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Sessions with less time in bed than this are dropped.
    pub shortest_minutes: u32,
    /// At least this much time in bed makes a night; it is also when long
    /// exits start to join.
    pub night_minutes: u32,
    /// The longest exit that can join a session that is already a night.
    pub long_exit_minutes: u32,
    pub on_change: OnChange,
}

impl Default for Settings {
    fn default() -> Self {
        Self { shortest_minutes: 15, night_minutes: 180, long_exit_minutes: 120, on_change: OnChange::ForwardOnly }
    }
}

impl Settings {
    fn shortest_ms(&self) -> i64 {
        i64::from(self.shortest_minutes) * MINUTE_MS
    }
    fn night_ms(&self) -> i64 {
        i64::from(self.night_minutes) * MINUTE_MS
    }
    fn long_exit_ms(&self) -> i64 {
        // Never shorter than the short-exit limit.
        (i64::from(self.long_exit_minutes) * MINUTE_MS).max(SHORT_EXIT_MS)
    }

    /// Rejects values the rules can't work with.
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=24 * 60).contains(&self.shortest_minutes) {
            return Err("shortest session must be 1 min to 24 h".into());
        }
        if !(1..=24 * 60).contains(&self.night_minutes) {
            return Err("night cutoff must be 1 min to 24 h".into());
        }
        if self.night_minutes < self.shortest_minutes {
            return Err("night cutoff can't be shorter than the shortest session".into());
        }
        if !(15..=12 * 60).contains(&self.long_exit_minutes) {
            return Err("long-exit limit must be 15 min to 12 h".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Presence {
    In,
    Out,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Night,
    Nap,
}

/// A closed, kept session. Times are Unix milliseconds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub kind: Kind,
    /// Start of the first stretch.
    pub in_at: i64,
    /// End of the last stretch.
    pub out_at: i64,
    pub in_bed_ms: i64,
    pub exits: u32,
    pub exit_ms: i64,
    /// Time with no data inside the session (not in bed, not an exit).
    pub unknown_ms: i64,
    pub data_gap: bool,
    /// The in-bed stretches, `[start, end]` in Unix ms, in time order.
    /// Empty for sessions saved before stretches were kept.
    #[serde(default)]
    pub stretches: Vec<[i64; 2]>,
}

impl Session {
    /// The local date of the out time (wake date), like Apple Health.
    pub fn date(&self, tz: &TimeZone) -> Option<civil::Date> {
        Some(Timestamp::from_millisecond(self.out_at).ok()?.to_zoned(tz.clone()).date())
    }
}

/// A confirmed change of presence, timed from when it began.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Change {
    pub presence: Presence,
    pub at: i64,
}

/// Turns raw in/out readings into confirmed changes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Debouncer {
    confirmed: Option<Presence>,
    /// A different reading seen since this time, not yet confirmed.
    candidate: Option<(Presence, i64)>,
    last_at: Option<i64>,
}

impl Debouncer {
    /// Feeds one reading (`true` = in bed). Readings must come in time order.
    pub fn push(&mut self, at: i64, in_bed: bool, out: &mut Vec<Change>) {
        let reading = if in_bed { Presence::In } else { Presence::Out };
        if let Some(last) = self.last_at {
            if at < last {
                return;
            }
            if at - last > DEBOUNCE_MS {
                // A data gap: unknown from the last reading on. Whatever was
                // pending was seen for under a minute, so it's dropped.
                self.candidate = None;
                if self.confirmed != Some(Presence::Unknown) {
                    self.confirmed = Some(Presence::Unknown);
                    out.push(Change { presence: Presence::Unknown, at: last });
                }
            }
        }
        self.last_at = Some(at);

        if self.confirmed == Some(reading) {
            self.candidate = None;
            return;
        }
        match self.candidate {
            Some((p, since)) if p == reading => {
                if at - since >= DEBOUNCE_MS {
                    self.confirmed = Some(reading);
                    self.candidate = None;
                    out.push(Change { presence: reading, at: since });
                }
            }
            _ => self.candidate = Some((reading, at)),
        }
    }

    /// Marks the readings as stopped after the last one (the hub went
    /// quiet). Later readings start after a data gap.
    pub fn stop(&mut self, out: &mut Vec<Change>) {
        if let Some(last) = self.last_at
            && self.confirmed.is_some_and(|p| p != Presence::Unknown)
        {
            self.confirmed = Some(Presence::Unknown);
            self.candidate = None;
            out.push(Change { presence: Presence::Unknown, at: last });
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Open {
    in_at: i64,
    /// End of the last finished stretch.
    last_out: i64,
    in_bed_ms: i64,
    exits: u32,
    exit_ms: i64,
    unknown_ms: i64,
    data_gap: bool,
    /// Finished stretches. Older tracker state has none.
    #[serde(default)]
    stretches: Vec<[i64; 2]>,
    /// Stored early as it stands now (see [`Builder::take_early`]); cleared
    /// when the sleeper gets back in bed and the session goes on.
    #[serde(default)]
    stored: bool,
}

/// The time since the last stretch ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Away {
    since: i64,
    saw_out: bool,
    saw_unknown: bool,
}

/// What the app shows for a session still going.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Live {
    pub in_at: i64,
    pub in_bed_ms: i64,
    pub exits: u32,
    pub in_bed_now: bool,
}

/// Turns confirmed changes into sessions.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Builder {
    current: Option<(Presence, i64)>,
    open: Option<Open>,
    away: Option<Away>,
    /// The last wake signal (alarm stopped, bed turned off by hand).
    #[serde(default)]
    wake: Option<i64>,
    /// Sessions stored early, still open here; taken by the hub.
    #[serde(skip)]
    early: Vec<Session>,
}

impl Builder {
    pub fn change(&mut self, s: &Settings, c: Change, done: &mut Vec<Session>) {
        let Some((prev, since)) = self.current else {
            self.current = Some((c.presence, c.at));
            if c.presence == Presence::In {
                self.open = Some(Open::new(c.at));
            }
            return;
        };
        if prev == c.presence {
            return;
        }
        match prev {
            Presence::In => {
                if let Some(o) = &mut self.open {
                    o.in_bed_ms += c.at - since;
                    o.last_out = c.at;
                    o.stretches.push([since, c.at]);
                }
                self.away = Some(Away { since: c.at, saw_out: false, saw_unknown: false });
            }
            Presence::Out => {
                if let Some(a) = &mut self.away {
                    a.saw_out = true;
                }
            }
            Presence::Unknown => {
                if let Some(a) = &mut self.away {
                    a.saw_unknown = true;
                }
            }
        }
        self.current = Some((c.presence, c.at));
        if c.presence != Presence::In {
            return;
        }

        let away = self.away.take();
        if let (Some(o), Some(a)) = (self.open.as_mut(), away)
            && c.at - a.since <= max_away(s, o, a)
        {
            let len = c.at - a.since;
            if a.saw_out {
                o.exits += 1;
                o.exit_ms += len;
            } else {
                o.unknown_ms += len;
            }
            o.data_gap |= a.saw_unknown;
            // Back in bed: what was stored early goes on.
            o.stored = false;
            return;
        }
        self.close(s, done);
        self.open = Some(Open::new(c.at));
    }

    /// Closes the open session once the time away is longer than any exit
    /// that could still join it.
    pub fn tick(&mut self, s: &Settings, now: i64, done: &mut Vec<Session>) {
        let (Some(o), Some(mut a)) = (&self.open, self.away) else { return };
        match self.current {
            Some((Presence::Out, _)) => a.saw_out = true,
            Some((Presence::Unknown, _)) => a.saw_unknown = true,
            _ => {}
        }
        if now - a.since > max_away(s, o, a) {
            self.close(s, done);
            self.away = None;
            return;
        }
        self.store_early(s, now, a);
    }

    /// Stores the open session early, while the sleeper is out of bed, so
    /// the app shows it without waiting for it to close: at once after a
    /// wake signal, or once a night has been left for the short-exit limit.
    /// If the sleeper gets back in bed in time, the session goes on and the
    /// hub updates what it stored when it closes (docs/SESSIONS.md rule 9).
    fn store_early(&mut self, s: &Settings, now: i64, a: Away) {
        let Some(o) = self.open.as_mut() else { return };
        if o.stored || o.in_bed_ms < s.shortest_ms() || !matches!(self.current, Some((Presence::Out, _))) {
            return;
        }
        let woke = self.wake.is_some_and(|w| w >= o.in_at && a.since <= w + WAKE_WINDOW_MS);
        let night_left = o.in_bed_ms >= s.night_ms() && now - a.since >= SHORT_EXIT_MS;
        if woke || night_left {
            o.stored = true;
            self.early.push(o.session(s));
        }
    }

    /// A wake signal at `at`: the alarm was stopped or the bed turned off
    /// by hand.
    pub fn wake(&mut self, at: i64) {
        self.wake = Some(self.wake.map_or(at, |w| w.max(at)));
    }

    /// Sessions stored early since the last call. They are still open here
    /// and close as usual later, unchanged or longer.
    pub fn take_early(&mut self) -> Vec<Session> {
        std::mem::take(&mut self.early)
    }

    pub fn live(&self, now: i64) -> Option<Live> {
        let o = self.open.as_ref()?;
        let (in_bed_now, extra) = match self.current {
            Some((Presence::In, since)) => (true, (now - since).max(0)),
            _ => (false, 0),
        };
        Some(Live { in_at: o.in_at, in_bed_ms: o.in_bed_ms + extra, exits: o.exits, in_bed_now })
    }

    fn close(&mut self, s: &Settings, done: &mut Vec<Session>) {
        let Some(o) = self.open.take() else { return };
        if o.in_bed_ms < s.shortest_ms() {
            return;
        }
        done.push(o.session(s));
    }
}

impl Open {
    fn new(at: i64) -> Self {
        Self {
            in_at: at,
            last_out: at,
            in_bed_ms: 0,
            exits: 0,
            exit_ms: 0,
            unknown_ms: 0,
            data_gap: false,
            stretches: Vec::new(),
            stored: false,
        }
    }

    /// The session as it stands, ended at the last stretch.
    fn session(&self, s: &Settings) -> Session {
        Session {
            kind: if self.in_bed_ms >= s.night_ms() { Kind::Night } else { Kind::Nap },
            in_at: self.in_at,
            out_at: self.last_out,
            in_bed_ms: self.in_bed_ms,
            exits: self.exits,
            exit_ms: self.exit_ms,
            unknown_ms: self.unknown_ms,
            data_gap: self.data_gap,
            stretches: self.stretches.clone(),
        }
    }
}

/// The longest time away that still joins `o`. Pure data gaps are capped at
/// the long-exit limit too, so a hub that was off all day doesn't glue two
/// nights together.
fn max_away(s: &Settings, o: &Open, a: Away) -> i64 {
    if !a.saw_out || o.in_bed_ms >= s.night_ms() { s.long_exit_ms() } else { SHORT_EXIT_MS }
}

/// One side's (or one sleeper's) whole pipeline.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tracker {
    debouncer: Debouncer,
    builder: Builder,
}

impl Tracker {
    /// Feeds one reading and returns any sessions it closed.
    pub fn push(&mut self, s: &Settings, at: i64, in_bed: bool) -> Vec<Session> {
        let mut changes = Vec::new();
        self.debouncer.push(at, in_bed, &mut changes);
        let mut done = Vec::new();
        for c in changes {
            self.builder.change(s, c, &mut done);
        }
        self.builder.tick(s, at, &mut done);
        done
    }

    /// Advances time with no reading (call it every minute or so, so
    /// sessions close even when no readings come).
    pub fn tick(&mut self, s: &Settings, now: i64) -> Vec<Session> {
        let mut changes = Vec::new();
        if self.debouncer.last_at.is_some_and(|last| now - last > DEBOUNCE_MS) {
            self.debouncer.stop(&mut changes);
        }
        let mut done = Vec::new();
        for c in changes {
            self.builder.change(s, c, &mut done);
        }
        self.builder.tick(s, now, &mut done);
        done
    }

    pub fn live(&self, now: i64) -> Option<Live> {
        self.builder.live(now)
    }

    /// A wake signal at `at` (see [`Builder::wake`]). The next tick acts on it.
    pub fn wake(&mut self, at: i64) {
        self.builder.wake(at);
    }

    /// Sessions stored early since the last call (see [`Builder::take_early`]).
    pub fn take_early(&mut self) -> Vec<Session> {
        self.builder.take_early()
    }
}

/// Builds sessions from a run of readings. Returns the closed sessions and
/// the tracker, whose open session (if any) is still going at the end of
/// the readings. The hub's rebuild from stored buckets (`rebuild.rs`) feeds
/// its trackers the same way.
#[cfg(test)]
pub fn rebuild(s: &Settings, readings: impl IntoIterator<Item = (i64, bool)>) -> (Vec<Session>, Tracker) {
    let mut t = Tracker::default();
    let mut done = Vec::new();
    for (at, in_bed) in readings {
        done.extend(t.push(s, at, in_bed));
    }
    (done, t)
}

#[cfg(test)]
mod tests {
    use super::*;

    const M: i64 = MINUTE_MS;
    const H: i64 = 60 * M;

    /// Readings every 30 s: `spans` are (start, end, in bed) in minutes,
    /// with `None` meaning no readings (a data gap).
    fn readings(spans: &[(i64, i64, Option<bool>)]) -> Vec<(i64, bool)> {
        let mut out = Vec::new();
        for &(a, b, p) in spans {
            let Some(p) = p else { continue };
            let mut t = a * M;
            while t < b * M {
                out.push((t, p));
                t += 30_000;
            }
        }
        out
    }

    /// Runs the spans, then a long quiet out-of-bed tail so everything closes.
    fn run(spans: &[(i64, i64, Option<bool>)]) -> Vec<Session> {
        let s = Settings::default();
        let end = spans.last().unwrap().1;
        let mut all = spans.to_vec();
        all.push((end, end + 5 * 60, Some(false)));
        let (done, t) = rebuild(&s, readings(&all));
        assert!(t.live((end + 5 * 60) * M).is_none(), "a session is still open");
        done
    }

    fn hm(h: i64, m: i64) -> i64 {
        h * 60 + m
    }

    #[test]
    fn bathroom_trip_is_one_night_with_one_exit() {
        // 23:00 to 07:00 (next day), out 02:10 to 02:18.
        let d = 24 * 60;
        let got = run(&[
            (hm(22, 0), hm(23, 0), Some(false)),
            (hm(23, 0), d + hm(2, 10), Some(true)),
            (d + hm(2, 10), d + hm(2, 18), Some(false)),
            (d + hm(2, 18), d + hm(7, 0), Some(true)),
        ]);
        assert_eq!(got.len(), 1);
        let n = &got[0];
        assert_eq!(n.kind, Kind::Night);
        assert_eq!(n.in_at, hm(23, 0) * M);
        assert_eq!(n.out_at, (d + hm(7, 0)) * M);
        assert_eq!((n.exits, n.exit_ms), (1, 8 * M));
        assert_eq!(
            n.stretches,
            vec![[hm(23, 0) * M, (d + hm(2, 10)) * M], [(d + hm(2, 18)) * M, (d + hm(7, 0)) * M]]
        );
        assert_eq!(n.in_bed_ms, 7 * H + 52 * M);
        assert!(!n.data_gap);
    }

    #[test]
    fn an_hour_up_after_five_hours_joins() {
        let got = run(&[
            (0, 60, Some(false)),
            (60, 60 + 5 * 60, Some(true)),
            (360, 420, Some(false)),
            (420, 570, Some(true)),
        ]);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].kind, Kind::Night);
        assert_eq!((got[0].exits, got[0].exit_ms), (1, H));
        assert_eq!(got[0].in_bed_ms, 7 * H + 30 * M);
    }

    #[test]
    fn an_hour_up_after_two_hours_splits() {
        let got = run(&[
            (0, 60, Some(false)),
            (60, 180, Some(true)),
            (180, 240, Some(false)),
            (240, 540, Some(true)),
        ]);
        assert_eq!(got.len(), 2);
        assert_eq!((got[0].kind, got[0].in_bed_ms), (Kind::Nap, 2 * H));
        assert_eq!((got[1].kind, got[1].in_bed_ms), (Kind::Night, 5 * H));
    }

    #[test]
    fn two_naps_an_hour_apart_stay_apart() {
        let got = run(&[
            (0, 60, Some(false)),
            (60, 100, Some(true)),
            (100, 160, Some(false)),
            (160, 180, Some(true)),
        ]);
        assert_eq!(got.len(), 2);
        assert!(got.iter().all(|n| n.kind == Kind::Nap));
        assert_eq!(got[0].in_bed_ms, 40 * M);
        assert_eq!(got[1].in_bed_ms, 20 * M);
    }

    #[test]
    fn sitting_to_dress_is_dropped() {
        let got = run(&[(0, 60, Some(false)), (60, 68, Some(true))]);
        assert!(got.is_empty());
    }

    #[test]
    fn exit_longer_than_two_hours_splits_a_night() {
        let got = run(&[
            (0, 60, Some(false)),
            (60, 300, Some(true)),
            (300, 300 + 121, Some(false)),
            (421, 600, Some(true)),
        ]);
        assert_eq!(got.len(), 2);
    }

    #[test]
    fn blips_under_a_minute_are_ignored_both_ways() {
        let s = Settings::default();
        // In bed for 4 h with a 40 s out blip, then a 40 s in blip later.
        let mut r = readings(&[(0, 60, Some(false)), (60, 300, Some(true))]);
        r.retain(|&(t, _)| !(150 * M..150 * M + 40_000).contains(&t));
        r.push((150 * M, false));
        r.push((150 * M + 30_000, false));
        r.sort_by_key(|x| x.0);
        r.extend(readings(&[(300, 400, Some(false))]));
        r.retain(|&(t, _)| !(350 * M..350 * M + 40_000).contains(&t));
        r.push((350 * M, true));
        r.push((350 * M + 30_000, true));
        r.sort_by_key(|x| x.0);
        r.extend(readings(&[(400, 1000, Some(false))]));
        let (got, _) = rebuild(&s, r);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].exits, 0);
        assert_eq!(got[0].in_at, 60 * M);
        assert_eq!(got[0].out_at, 300 * M);
    }

    #[test]
    fn a_data_gap_in_bed_continues_the_session() {
        let got = run(&[
            (0, 60, Some(false)),
            (60, 120, Some(true)),
            (120, 125, None),
            (125, 300, Some(true)),
        ]);
        assert_eq!(got.len(), 1);
        let n = &got[0];
        assert!(n.data_gap);
        assert_eq!(n.exits, 0);
        assert_eq!(n.in_at, 60 * M);
        // The gap is counted from the last reading before it.
        assert_eq!(n.in_bed_ms + n.unknown_ms, 240 * M);
        assert!(n.unknown_ms >= 5 * M && n.unknown_ms <= 6 * M);
    }

    #[test]
    fn a_data_gap_next_to_an_exit_counts_as_exit() {
        // Short session, 10 min out, 10 min no data, back: 20 min away > 15.
        let got = run(&[
            (0, 60, Some(false)),
            (60, 120, Some(true)),
            (120, 130, Some(false)),
            (130, 140, None),
            (140, 200, Some(true)),
        ]);
        assert_eq!(got.len(), 2);
    }

    #[test]
    fn a_long_hub_outage_doesnt_glue_sessions() {
        let got = run(&[
            (0, 60, Some(false)),
            (60, 120, Some(true)),
            (120, 120 + 8 * 60, None),
            (600, 700, Some(true)),
        ]);
        assert_eq!(got.len(), 2);
    }

    #[test]
    fn a_session_closes_without_new_readings() {
        let s = Settings::default();
        let (done, mut t) = rebuild(&s, readings(&[(0, 60, Some(false)), (60, 120, Some(true)), (120, 130, Some(false))]));
        assert!(done.is_empty());
        assert!(t.live(130 * M).is_some());
        // Readings stop; ticks carry on.
        assert!(t.tick(&s, 133 * M).is_empty());
        let got = t.tick(&s, 136 * M);
        assert_eq!(got.len(), 1);
        assert!(t.live(200 * M).is_none());
    }

    /// Feeds readings one by one with a tick after each, like the hub,
    /// sending wake signals at the given minutes. Returns (early, closed),
    /// each as (minute it came out, session).
    type Out = Vec<(i64, Session)>;

    fn live_run(spans: &[(i64, i64, Option<bool>)], wakes: &[i64]) -> (Out, Out) {
        let s = Settings::default();
        let mut t = Tracker::default();
        let (mut early, mut closed) = (Vec::new(), Vec::new());
        let mut wakes = wakes.to_vec();
        for (at, v) in readings(spans) {
            wakes.retain(|&w| {
                if w * M <= at {
                    t.wake(w * M);
                }
                w * M > at
            });
            closed.extend(t.push(&s, at, v).into_iter().map(|x| (at / M, x)));
            closed.extend(t.tick(&s, at).into_iter().map(|x| (at / M, x)));
            early.extend(t.take_early().into_iter().map(|x| (at / M, x)));
        }
        (early, closed)
    }

    #[test]
    fn a_night_left_for_the_short_exit_limit_is_stored_early() {
        let (early, closed) = live_run(&[(0, 60, Some(true)), (60, 300, Some(true)), (300, 600, Some(false))], &[]);
        assert_eq!(early.len(), 1, "{early:?}");
        assert_eq!(early[0].0, 315);
        assert_eq!(early[0].1.out_at, 300 * M);
        assert_eq!(early[0].1.kind, Kind::Night);
        // It still closes as usual, the same.
        assert_eq!(closed.len(), 1);
        assert_eq!(closed[0].0, 420);
        assert_eq!(closed[0].1, early[0].1);
    }

    #[test]
    fn a_bathroom_trip_is_not_stored_early() {
        let (early, _) =
            live_run(&[(0, 240, Some(true)), (240, 250, Some(false)), (250, 480, Some(true)), (480, 600, Some(false))], &[]);
        assert_eq!(early.len(), 1, "{early:?}");
        assert_eq!(early[0].1.out_at, 480 * M);
    }

    #[test]
    fn a_wake_signal_stores_it_once_out_of_bed() {
        // Alarm stopped in bed at 6:00, up at 6:05.
        let (early, closed) = live_run(&[(0, 365, Some(true)), (365, 600, Some(false))], &[360]);
        assert_eq!(early.len(), 1);
        assert_eq!(early[0].0, 366, "stored once the exit is confirmed");
        assert_eq!(early[0].1.out_at, 365 * M);
        assert_eq!(closed[0].1, early[0].1);
    }

    #[test]
    fn a_wake_signal_when_already_up_stores_it_at_once() {
        // Up at 5:30, bed turned off by hand at 5:40.
        let (early, _) = live_run(&[(0, 330, Some(true)), (330, 600, Some(false))], &[340]);
        assert_eq!(early[0].0, 340);
    }

    #[test]
    fn back_in_bed_after_storing_early_the_night_goes_on() {
        // Alarm stopped at 6:00, up 6:02, back in bed 6:20 to 7:00.
        let (early, closed) = live_run(
            &[(0, 362, Some(true)), (362, 380, Some(false)), (380, 420, Some(true)), (420, 600, Some(false))],
            &[360],
        );
        assert_eq!(early.len(), 2, "{early:?}");
        assert_eq!(early[0].1.out_at, 362 * M);
        // Out again within the hour after the alarm: stored again, longer.
        assert_eq!(early[1].0, 421);
        assert_eq!(early[1].1.out_at, 420 * M);
        assert_eq!(early[1].1.exits, 1);
        assert_eq!(closed.len(), 1);
        assert_eq!(closed[0].1, early[1].1);
    }

    #[test]
    fn an_old_wake_signal_does_not_end_a_nap() {
        // Bed turned off at 1:00; a nap 3:00 to 3:40.
        let (early, closed) = live_run(&[(0, 10, Some(false)), (180, 220, Some(true)), (220, 300, Some(false))], &[60]);
        assert!(early.is_empty(), "{early:?}");
        assert_eq!(closed.len(), 1);
    }

    #[test]
    fn live_shows_in_bed_since() {
        let s = Settings::default();
        let (_, t) = rebuild(&s, readings(&[(0, 60, Some(false)), (60, 90, Some(true))]));
        let l = t.live(90 * M).unwrap();
        assert_eq!(l.in_at, 60 * M);
        assert!(l.in_bed_now);
        assert_eq!(l.in_bed_ms, 30 * M);
    }

    #[test]
    fn settings_change_the_cutoffs() {
        let s = Settings { shortest_minutes: 5, night_minutes: 60, long_exit_minutes: 30, ..Settings::default() };
        s.validate().unwrap();
        let (got, mut t) = rebuild(&s, readings(&[(0, 60, Some(false)), (60, 68, Some(true)), (68, 200, Some(false))]));
        let mut got = got;
        got.extend(t.tick(&s, 300 * M));
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].kind, Kind::Nap);
        assert!(Settings { night_minutes: 10, shortest_minutes: 15, ..s }.validate().is_err());
    }

    #[test]
    fn date_is_the_wake_date() {
        let tz = jiff::tz::db().get("Europe/Amsterdam").unwrap();
        let start: Timestamp = "2026-12-07T22:00:00Z".parse().unwrap(); // 23:00 Mon local
        let end: Timestamp = "2026-12-08T06:00:00Z".parse().unwrap(); // 07:00 Tue local
        let n = Session {
            kind: Kind::Night,
            in_at: start.as_millisecond(),
            out_at: end.as_millisecond(),
            in_bed_ms: 8 * H,
            exits: 0,
            exit_ms: 0,
            unknown_ms: 0,
            data_gap: false,
            stretches: Vec::new(),
        };
        assert_eq!(n.date(&tz), Some(civil::date(2026, 12, 8)));
    }

    #[test]
    fn settings_round_trip_with_defaults() {
        let s: Settings = serde_json::from_str(r#"{"nightMinutes":240}"#).unwrap();
        assert_eq!(s.night_minutes, 240);
        assert_eq!(s.shortest_minutes, 15);
        assert_eq!(s.on_change, OnChange::ForwardOnly);
    }
}
