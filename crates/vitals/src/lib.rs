//! Heart rate, breathing rate and HRV per side from the Pod's piezo stream
//! (PRD 5.7). All uncalibrated; HRV is experimental.
//!
//! The approach follows free-sleep's vitals code (docs/RESEARCH.md §6), made
//! cheap enough to run on the hub next to frank:
//!
//! - **Input:** each side's first piezo channel, 500 samples a second
//!   (`piezo-dual`). Fill values ([`presence::input::is_fill`]) repeat the
//!   last real sample. Every 5 samples are averaged to 100 Hz.
//! - **Cardiac band:** a 4th-order 1 Hz high-pass (breathing is far
//!   stronger than the heartbeat) and a 2nd-order 10 Hz low-pass (biquads,
//!   run on every sample as it arrives).
//! - **Respiration band:** two 0.8 Hz low-passes, then averaged to 5 Hz.
//! - **Heart rate** (every window, over the last 30 s): the cardiac band's
//!   envelope (rectified, clipped at [`Config::movement_ratio`] times the
//!   median per-second RMS so a turn-over doesn't swamp it, smoothed with a
//!   0.1 s triangle, minus a 2 s moving average); its autocorrelation's
//!   highest peak between 40 and 180 bpm is the beat period. Quality is that
//!   peak's correlation (0 to 1). The rate is the mean of the beat intervals
//!   within 30 % of that period (as HeartPy does), or the period itself when
//!   too few beats were found. free-sleep runs HeartPy's peak detection on a
//!   0.5–20 Hz band; finding the period first is steadier on a
//!   ballistocardiogram, whose beats have several bumps.
//! - **Beats** are the envelope's peaks, each the highest within 0.4 of a
//!   period, then moved to where the cardiac band best matches the window's
//!   average beat (the envelope's peak wanders by tens of ms; the waveform
//!   pins it to a few). Each window adds the beats newer than the last one
//!   stored, up to 1 s before its end (so a peak near the end is
//!   confirmed); only beats matching the average at
//!   [`Config::min_beat_match`] or better go in.
//! - **HRV** is RMSSD, as Eight Sleep reports it: the root mean square of
//!   successive differences between beat intervals in the last 300 s, over
//!   pairs of intervals both within 20 % of the median (missed or extra
//!   beats). Needs 30 % of the 300 s covered by good intervals (strict
//!   beat matching leaves fewer beats). (Until
//!   2026-12-10 it was SDNN, which read 87–106 ms against Eight Sleep's
//!   11–32 ms RMSSD.)
//! - **Breathing** (over the last 60 s, not free-sleep's 30 s: 30 s only
//!   resolves 2 breaths a minute): the respiration band, detrended and
//!   Hann-windowed; the strongest frequency between 6 and 36 breaths a minute
//!   on a 0.005 Hz grid, scored with its 2nd and 3rd harmonics (a breath on
//!   the bed is not a sine: the 2nd harmonic is often the strongest, which
//!   read 2x high). When a peak at half, a third, twice or three times the
//!   winner is nearer the median of the last 10 minutes' rates (6 or more),
//!   it wins instead: breathing doesn't halve or double between windows.
//!   That reference is the lower of two medians, the reported rates and the
//!   score's own picks, so the check can't keep confirming its own mistake.
//!   Quality is the share of the 3–60 /min power within 0.02 Hz of that
//!   peak and its harmonics.
//! - **Movement** (over the last 10 s): the share of seconds that are
//!   *movement seconds*, 0 to 1. A second is one when the cardiac band's RMS
//!   over it is above [`Config::movement_ratio`] times the median RMS of the
//!   300 s before it (a turn-over reads tens of times a heartbeat). `None`
//!   until there are 30 s to take a median of. This is Bedussi's one
//!   definition of movement: the night charts show it and the sleep
//!   detector (`logger/sleepdetect.py`, docs/AUTOPILOT.md) counts the same
//!   seconds.
//!
//! A value below its minimum quality is `None`; the quality is still
//! reported. Breathing is also `None` in a window with no heart rate: on the
//! empty bed the water pump's slow swing looks like 6 or 21 breaths a
//! minute (2026-12-09 sweep).
//!
//! **Which sensor:** one sleeper's heartbeat reaches both sides' piezos,
//! and their own side's can be the worse one: on 2026-12-11 the sleeper's
//! (left) channel swung ten times wider but found the pulse far less often
//! (heart rate 5.2 bpm off Eight Sleep against 1.2 from the right). So
//! when a side's piezo range is [`Config::leak_ratio`] times the other's or
//! more, the other side only hears this one: the side gets whichever of the
//! two channels has the better heart-rate quality, and the other side gets
//! nothing. Unless both channels found a confident heart rate
//! ([`Config::two_hearts_quality`]) and they differ by more than
//! [`Config::same_heart_bpm`]: then those are two hearts, and each side
//! keeps its own. [`Engine::close`] does this per pair of windows; the hub
//! and the replay tool both call it.

use std::collections::VecDeque;
use std::f64::consts::PI;

use presence::Side;
use presence::input::is_fill;
use raw_sensor::{Record, RecordKind};
use serde::{Deserialize, Serialize};

/// Cardiac band sample rate.
pub const CARDIAC_HZ: f64 = 100.0;
/// Respiration band sample rate.
pub const RESP_HZ: f64 = 5.0;
/// Raw samples averaged into one cardiac sample at 500 Hz.
const DECIMATE: usize = 5;
/// Cardiac samples averaged into one respiration sample.
const RESP_EVERY: u32 = 20;
/// A jump between records longer than this restarts a side's filters.
const MAX_GAP_MS: i64 = 2_500;
/// Breathing rates this recent (ms) set the octave check's reference.
const BR_MEMORY_MS: i64 = 600_000;
/// How far a window's end may trail the newest sample (the hub closes a
/// window up to 3 s late).
const SLACK_SECS: usize = 8;
/// Seconds of cardiac RMS behind the movement baseline.
const MOVEMENT_BASELINE_SECS: usize = 300;
/// Fewer seconds than this give no baseline yet.
const MOVEMENT_MIN_BASELINE_SECS: usize = 30;
/// Movement is reported over this many seconds before the window's end.
pub const MOVEMENT_WINDOW_SECS: i64 = 10;
/// By index.
const SIDES: [Side; 2] = [Side::Left, Side::Right];

/// Every tunable number. Change them here or with the replay tool's
/// `--set`, not in code.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    /// Heart rate looks at this many seconds. free-sleep: HeartPy over its
    /// whole batch; 30 s is enough beats for a steady period.
    pub hr_window_secs: u32,
    /// Breathing looks at this many seconds.
    pub br_window_secs: u32,
    /// HRV (RMSSD) looks at this many seconds. Eight Sleep reports it per
    /// 5 minutes too.
    pub hrv_window_secs: u32,
    /// Heart rate below this quality is `None`.
    pub min_hr_quality: f64,
    /// Breathing below this quality is `None`.
    pub min_br_quality: f64,
    /// HRV needs this share of its window covered by good intervals.
    pub min_hrv_coverage: f64,
    /// HRV only uses beats whose waveform matches the window's average beat
    /// at least this well (correlation). Badly placed beats swamp RMSSD.
    pub min_beat_match: f64,
    /// A second whose cardiac RMS is above this many times the window's
    /// median is movement. Over 30 % movement makes heart rate `None`.
    pub movement_ratio: f64,
    /// A side whose piezo range is this many times the other's has the bed
    /// to itself: the other side's channel only carries its heartbeat.
    /// 2026-12-09 and 2026-12-11, one sleeper: median 6 and 11 times; 3 to 6
    /// all did as well.
    pub leak_ratio: f64,
    /// Two channels whose heart rates differ by more than this (bpm), both
    /// at [`Config::two_hearts_quality`] or better, are two people, whatever
    /// their ranges.
    pub same_heart_bpm: f64,
    /// See [`Config::same_heart_bpm`]. A weak channel's rate is often a
    /// wrong lock, not a second heart: on 2026-12-11 the windows that
    /// disagreed had median quality 0.32 against 0.78.
    pub two_hearts_quality: f64,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            hr_window_secs: 30,
            br_window_secs: 60,
            hrv_window_secs: 300,
            min_hr_quality: 0.25,
            min_br_quality: 0.25,
            min_hrv_coverage: 0.3,
            min_beat_match: 0.9,
            movement_ratio: 4.0,
            leak_ratio: 4.0,
            same_heart_bpm: 5.0,
            two_hearts_quality: 0.5,
        }
    }
}

/// One side's vitals for one window. Rates per minute, HRV in ms; quality
/// 0 to 1 (for HRV, the share of its window covered by good intervals).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Vitals {
    pub hr: Option<f64>,
    pub hr_quality: f64,
    pub br: Option<f64>,
    pub br_quality: f64,
    pub hrv: Option<f64>,
    pub hrv_quality: f64,
    /// Share of the window's last 10 s that were movement seconds, 0 to 1.
    pub movement: Option<f64>,
}

/// A 2nd-order IIR filter (RBJ cookbook), transposed direct form II.
#[derive(Debug, Clone, Copy, Default)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    z: [f64; 2],
}

impl Biquad {
    fn new(fs: f64, f0: f64, high: bool) -> Biquad {
        let w = 2.0 * PI * f0 / fs;
        let (sin, cos) = w.sin_cos();
        let alpha = sin / (2.0 * std::f64::consts::FRAC_1_SQRT_2);
        let a0 = 1.0 + alpha;
        let b = if high {
            [(1.0 + cos) / 2.0, -(1.0 + cos), (1.0 + cos) / 2.0]
        } else {
            [(1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0]
        };
        Biquad {
            b: b.map(|v| v / a0),
            a: [-2.0 * cos / a0, (1.0 - alpha) / a0],
            z: [0.0; 2],
        }
    }

    fn run(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// One side's filters, recent samples and beats.
#[derive(Debug, Clone)]
struct SideState {
    /// Subtracted from every sample so the filters start near rest.
    offset: Option<f64>,
    last_raw: f64,
    /// Raw samples toward the next cardiac sample.
    acc: f64,
    acc_n: usize,
    hp: [Biquad; 2],
    lp: Biquad,
    resp_lp: [Biquad; 2],
    resp_acc: f64,
    resp_n: u32,
    cardiac: VecDeque<f32>,
    resp: VecDeque<f32>,
    /// Time just after the newest cardiac sample, Unix ms.
    end_ms: i64,
    /// Same for the newest respiration sample.
    resp_end_ms: i64,
    last_ts_ms: Option<i64>,
    /// Beat times, Unix ms (fractional), oldest first.
    beats: VecDeque<f64>,
    /// Recent breathing rates (window end, per minute), for the octave check.
    br_recent: BrMemory,
    /// Cardiac RMS of each of the last 300 records (one second each).
    activity: VecDeque<f64>,
    /// Recent records: when each began and whether it was a movement second
    /// (None before there was a baseline).
    moves: VecDeque<(i64, Option<bool>)>,
    cardiac_cap: usize,
    resp_cap: usize,
}

impl SideState {
    fn new(cfg: &Config) -> SideState {
        let cardiac_cap = (cfg.hr_window_secs as usize + SLACK_SECS) * CARDIAC_HZ as usize;
        let resp_cap = (cfg.br_window_secs as usize + SLACK_SECS) * RESP_HZ as usize;
        SideState {
            offset: None,
            last_raw: 0.0,
            acc: 0.0,
            acc_n: 0,
            hp: [Biquad::new(CARDIAC_HZ, 1.0, true); 2],
            lp: Biquad::new(CARDIAC_HZ, 10.0, false),
            resp_lp: [Biquad::new(CARDIAC_HZ, 0.8, false); 2],
            resp_acc: 0.0,
            resp_n: 0,
            cardiac: VecDeque::with_capacity(cardiac_cap + 100),
            resp: VecDeque::with_capacity(resp_cap + 5),
            end_ms: 0,
            resp_end_ms: 0,
            last_ts_ms: None,
            beats: VecDeque::new(),
            br_recent: BrMemory::default(),
            activity: VecDeque::with_capacity(MOVEMENT_BASELINE_SECS + 1),
            moves: VecDeque::new(),
            cardiac_cap,
            resp_cap,
        }
    }

    /// One record's samples, covering `ts_ms` to `ts_ms + 1000`.
    fn push(&mut self, cfg: &Config, ts_ms: i64, raw: &[i32]) {
        if let Some(last) = self.last_ts_ms {
            if ts_ms <= last {
                return;
            }
            if ts_ms - last > MAX_GAP_MS {
                *self = SideState::new(cfg);
            }
        }
        self.last_ts_ms = Some(ts_ms);
        let outputs = raw.len() / DECIMATE;
        if outputs == 0 {
            return;
        }
        let step = 1000.0 / outputs as f64;
        let mut k = 0usize;
        let mut power = 0.0;
        for &v in raw {
            let x = if is_fill(v) {
                self.last_raw
            } else {
                f64::from(v)
            };
            self.last_raw = x;
            let off = *self.offset.get_or_insert(x);
            self.acc += x - off;
            self.acc_n += 1;
            if self.acc_n < DECIMATE {
                continue;
            }
            let s = self.acc / DECIMATE as f64;
            self.acc = 0.0;
            self.acc_n = 0;
            k += 1;
            let at = ts_ms + (k as f64 * step).round() as i64;
            let h0 = self.hp[0].run(s);
            let h1 = self.hp[1].run(h0);
            let c = self.lp.run(h1);
            power += c * c;
            self.cardiac.push_back(c as f32);
            if self.cardiac.len() > self.cardiac_cap {
                self.cardiac.pop_front();
            }
            self.end_ms = at;
            let r0 = self.resp_lp[0].run(s);
            let r = self.resp_lp[1].run(r0);
            self.resp_acc += r;
            self.resp_n += 1;
            if self.resp_n == RESP_EVERY {
                self.resp
                    .push_back((self.resp_acc / f64::from(RESP_EVERY)) as f32);
                if self.resp.len() > self.resp_cap {
                    self.resp.pop_front();
                }
                self.resp_end_ms = at;
                self.resp_acc = 0.0;
                self.resp_n = 0;
            }
        }
        // Movement: this second against the median of the 300 before it.
        let act = (power / outputs as f64).sqrt();
        let base = if self.activity.len() >= MOVEMENT_MIN_BASELINE_SECS {
            median(&mut self.activity.iter().copied().collect::<Vec<_>>())
        } else {
            None
        };
        let moving = base.filter(|b| *b > 0.0).map(|b| act > cfg.movement_ratio * b);
        self.moves.push_back((ts_ms, moving));
        while self.moves.len() > MOVEMENT_WINDOW_SECS as usize + SLACK_SECS + 2 {
            self.moves.pop_front();
        }
        self.activity.push_back(act);
        if self.activity.len() > MOVEMENT_BASELINE_SECS {
            self.activity.pop_front();
        }
    }

    /// Share of the known seconds starting in the 10 s before `end_ms` that
    /// were movement seconds. None with under half of them known.
    fn movement(&self, end_ms: i64) -> Option<f64> {
        let from = end_ms - MOVEMENT_WINDOW_SECS * 1000;
        let (mut known, mut moving) = (0u32, 0u32);
        for &(t, m) in &self.moves {
            if let Some(m) = m.filter(|_| t >= from && t < end_ms) {
                known += 1;
                moving += u32::from(m);
            }
        }
        (i64::from(known) * 2 >= MOVEMENT_WINDOW_SECS).then(|| f64::from(moving) / f64::from(known))
    }
}

/// The last `secs` of a buffer sampled at `fs` that ends at `end_ms`, up to
/// `until_ms`. None when under 90 % of it is there.
fn tail(buf: &mut VecDeque<f32>, fs: f64, end_ms: i64, until_ms: i64, secs: u32) -> Option<&[f32]> {
    let want = (f64::from(secs) * fs) as usize;
    let drop = (((end_ms - until_ms).max(0) as f64) * fs / 1000.0).round() as usize;
    let have = buf.len().checked_sub(drop)?;
    if have * 10 < want * 9 {
        return None;
    }
    let s = buf.make_contiguous();
    Some(&s[have.saturating_sub(want)..have])
}

fn median(v: &mut [f64]) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(f64::total_cmp);
    Some(v[v.len() / 2])
}

/// Vertex of a parabola through three equally spaced points, as an offset
/// from the middle one (-0.5 to 0.5).
fn vertex(l: f64, m: f64, r: f64) -> f64 {
    let d = l - 2.0 * m + r;
    if d.abs() < 1e-12 {
        0.0
    } else {
        (0.5 * (l - r) / d).clamp(-0.5, 0.5)
    }
}

/// Centred moving average over `2 * half + 1` samples (fewer at the edges).
fn boxcar(v: &[f64], half: usize) -> Vec<f64> {
    let mut prefix = Vec::with_capacity(v.len() + 1);
    prefix.push(0.0);
    for x in v {
        prefix.push(prefix[prefix.len() - 1] + x);
    }
    (0..v.len())
        .map(|i| {
            let (a, b) = (i.saturating_sub(half), (i + half + 1).min(v.len()));
            (prefix[b] - prefix[a]) / (b - a) as f64
        })
        .collect()
}

/// What heart rate found in one window.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Heart {
    pub bpm: Option<f64>,
    pub quality: f64,
    /// Beat positions, in samples from the slice start.
    pub beats: Vec<f64>,
    /// How well each beat matches the window's average beat (-1 to 1).
    pub matches: Vec<f64>,
    /// Beat period, samples.
    pub period: f64,
}

/// Heart rate from a cardiac-band slice sampled at `fs`.
pub fn heart(x: &[f32], fs: f64, cfg: &Config) -> Heart {
    let none = Heart::default();
    let sec = fs as usize;
    if x.len() < sec * 5 {
        return none;
    }
    let mut rms: Vec<f64> = x
        .chunks(sec)
        .map(|c| (c.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>() / c.len() as f64).sqrt())
        .collect();
    let seconds = rms.len();
    let moving_limit = {
        let Some(med) = median(&mut rms.clone()) else {
            return none;
        };
        if med <= 0.0 {
            return none;
        }
        cfg.movement_ratio * med
    };
    let moving = rms.iter().filter(|&&r| r > moving_limit).count();
    if moving * 10 > seconds * 3 {
        return none;
    }
    rms.clear();
    // Envelope: rectified, clipped at the movement limit, smoothed twice
    // over 0.1 s (a triangle, so the ripple of the rectified burst doesn't
    // move the peaks), minus a 2 s moving average (breathing leaks in).
    let rect: Vec<f64> = x
        .iter()
        .map(|&v| f64::from(v).abs().min(moving_limit))
        .collect();
    let w = ((0.05 * fs) as usize).max(1);
    let smooth = boxcar(&boxcar(&rect, w), w);
    let slow = boxcar(&smooth, sec);
    let env: Vec<f64> = smooth.iter().zip(&slow).map(|(a, b)| a - b).collect();
    let e0: f64 = env.iter().map(|v| v * v).sum();
    if e0 <= 0.0 {
        return none;
    }
    // Autocorrelation over 40 to 180 bpm.
    let lo = (fs * 60.0 / 180.0).floor() as usize;
    let hi = (fs * 60.0 / 40.0).ceil() as usize;
    // Too slow a rate (`lo` under 2) leaves no room around the lags.
    if lo < 2 || hi + 2 >= env.len() {
        return none;
    }
    let acf: Vec<f64> = (lo - 1..=hi + 1)
        .map(|k| {
            env[..env.len() - k]
                .iter()
                .zip(&env[k..])
                .map(|(a, b)| a * b)
                .sum::<f64>()
                / e0
        })
        .collect();
    let mut best: Option<usize> = None;
    for j in 1..acf.len() - 1 {
        if acf[j] >= acf[j - 1] && acf[j] >= acf[j + 1] && best.is_none_or(|b| acf[j] > acf[b]) {
            best = Some(j);
        }
    }
    let Some(j) = best else { return none };
    let quality = acf[j].clamp(0.0, 1.0);
    let lag = (lo - 1 + j) as f64 + vertex(acf[j - 1], acf[j], acf[j + 1]);
    if quality < cfg.min_hr_quality {
        return Heart { quality, ..none };
    }
    // Beats: envelope peaks, each the highest within 0.4 of a period.
    let half = (0.4 * lag) as usize;
    let mut beats = Vec::new();
    let mut i = half;
    while i + half < env.len() {
        let v = env[i];
        if v > 0.0 && env[i - half..=i + half].iter().all(|&o| o <= v) {
            beats.push(i as f64 + vertex(env[i - 1], v, env[i + 1]));
            i += half;
        } else {
            i += 1;
        }
    }
    let matches = refine(x, &mut beats, lag, fs);
    // The rate is the mean of the intervals near the period (as HeartPy
    // does), which follows an uneven rhythm better than the autocorrelation
    // peak; with too few of them, the period.
    let ibis: Vec<f64> = beats
        .windows(2)
        .map(|w| w[1] - w[0])
        .filter(|d| (d - lag).abs() <= 0.3 * lag)
        .collect();
    let expected = env.len() as f64 / lag;
    let period = if ibis.len() as f64 >= 0.5 * expected {
        ibis.iter().sum::<f64>() / ibis.len() as f64
    } else {
        lag
    };
    Heart {
        bpm: Some(60.0 * fs / period),
        quality,
        beats,
        matches,
        period,
    }
}

/// Moves each beat to where the cardiac band best matches the window's
/// average beat. The envelope's peaks wander by tens of ms from beat to beat
/// (each beat has several bumps), which swamps beat-to-beat variability;
/// matching the waveform itself pins them to a few ms. Two passes: the
/// second template is built from the aligned beats.
fn refine(x: &[f32], beats: &mut [f64], lag: f64, fs: f64) -> Vec<f64> {
    let mut score = vec![0.0; beats.len()];
    let pre = (0.3 * lag) as usize;
    let post = (0.5 * lag) as usize;
    let reach = ((0.08 * fs) as usize).max(1);
    let len = pre + post;
    let ok = |c: usize| c > pre + reach && c + post + reach + 1 < x.len();
    for _ in 0..2 {
        let mut tpl = vec![0.0_f64; len];
        let mut n = 0;
        for &b in beats.iter() {
            let c = b.round() as usize;
            if ok(c) {
                for (t, &v) in tpl.iter_mut().zip(&x[c - pre..c + post]) {
                    *t += f64::from(v);
                }
                n += 1;
            }
        }
        if n < 3 {
            return score;
        }
        let tm = tpl.iter().sum::<f64>() / len as f64;
        tpl.iter_mut().for_each(|t| *t -= tm);
        let tn = tpl.iter().map(|t| t * t).sum::<f64>().sqrt().max(1e-12);
        for (b, sc) in beats.iter_mut().zip(score.iter_mut()) {
            let c = b.round() as usize;
            if !ok(c) {
                continue;
            }
            let corr = |s: usize| -> f64 {
                let seg = &x[s - pre..s + post];
                let (mut dot, mut ss, mut sum) = (0.0, 0.0, 0.0);
                for (&t, &v) in tpl.iter().zip(seg) {
                    let v = f64::from(v);
                    dot += t * v;
                    ss += v * v;
                    sum += v;
                }
                let var = ss - sum * sum / len as f64;
                if var > 0.0 { dot / var.sqrt() } else { 0.0 }
            };
            let cs: Vec<f64> = (c - reach - 1..=c + reach + 1).map(corr).collect();
            let mut j = 1;
            for i in 1..cs.len() - 1 {
                if cs[i] > cs[j] {
                    j = i;
                }
            }
            *b = (c - reach - 1 + j) as f64 + vertex(cs[j - 1], cs[j], cs[j + 1]);
            *sc = cs[j] / tn;
        }
    }
    score
}

/// The last ten minutes of breathing rates, kept twice: as reported (after
/// the octave check) and as the harmonic score alone read them.
///
/// The octave check needs a recent rate to lean on. Fed only its own
/// corrected answers it can lock in a mistake: on 2026-12-10 a few doubled
/// readings after a gap seeded the memory at 24, and for an hour and a half
/// every correct 12 was moved up to 24 and stored as 24. The uncorrected
/// readings can't be bent that way, so when the two disagree the lower one
/// is the reference: a doubled rate has to keep winning on the score alone.
#[derive(Debug, Clone, Default)]
struct BrMemory {
    reported: VecDeque<(i64, f64)>,
    scored: VecDeque<(i64, f64)>,
}

impl BrMemory {
    /// The recent rate at `now_ms`, once there are six readings.
    fn prior(&mut self, now_ms: i64) -> Option<f64> {
        let mid = |q: &mut VecDeque<(i64, f64)>| {
            while q.front().is_some_and(|&(t, _)| t < now_ms - BR_MEMORY_MS) {
                q.pop_front();
            }
            if q.len() >= 6 {
                median(&mut q.iter().map(|&(_, v)| v).collect::<Vec<_>>())
            } else {
                None
            }
        };
        match (mid(&mut self.reported), mid(&mut self.scored)) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    fn push(&mut self, now_ms: i64, reported: f64, scored: f64) {
        self.reported.push_back((now_ms, reported));
        self.scored.push_back((now_ms, scored));
    }
}

/// Breathing rate from a respiration-band slice sampled at `fs`: (breaths a
/// minute, quality). `prior` is the recent rate, if any (see below).
pub fn breathing(y: &[f32], fs: f64, cfg: &Config, prior: Option<f64>) -> (Option<f64>, f64) {
    let (br, quality, _) = breathing_scored(y, fs, cfg, prior);
    (br, quality)
}

/// [`breathing`], plus the rate the harmonic score picked before the octave
/// check (set whenever the rate is).
fn breathing_scored(
    y: &[f32],
    fs: f64,
    cfg: &Config,
    prior: Option<f64>,
) -> (Option<f64>, f64, Option<f64>) {
    let none = |q: f64| (None, q, None);
    let n = y.len();
    if n < 16 {
        return none(0.0);
    }
    // Remove the straight-line trend, then a Hann window.
    let nf = n as f64;
    let tm = (nf - 1.0) / 2.0;
    let ym = y.iter().map(|&v| f64::from(v)).sum::<f64>() / nf;
    let (mut sxy, mut sxx) = (0.0, 0.0);
    for (i, &v) in y.iter().enumerate() {
        let t = i as f64 - tm;
        sxy += t * (f64::from(v) - ym);
        sxx += t * t;
    }
    let slope = if sxx > 0.0 { sxy / sxx } else { 0.0 };
    let z: Vec<f64> = y
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            let t = i as f64 - tm;
            let hann = 0.5 - 0.5 * (2.0 * PI * i as f64 / (nf - 1.0)).cos();
            (f64::from(v) - ym - slope * t) * hann
        })
        .collect();
    // Power on a 0.005 Hz grid from 0.05 to 1 Hz (3 to 60 a minute).
    const STEP: f64 = 0.005;
    let bins: Vec<f64> = (10..=200)
        .map(|k| f64::from(k) * STEP)
        .filter(|&f| f < fs / 2.0)
        .collect();
    let power: Vec<f64> = bins
        .iter()
        .map(|&f| {
            let (s, c) = (2.0 * PI * f / fs).sin_cos();
            let (mut pr, mut pi) = (1.0, 0.0);
            let (mut re, mut im) = (0.0, 0.0);
            for &v in &z {
                re += v * pr;
                im += v * pi;
                (pr, pi) = (pr * c - pi * s, pr * s + pi * c);
            }
            re * re + im * im
        })
        .collect();
    let total: f64 = power.iter().sum();
    if total <= 0.0 {
        return none(0.0);
    }
    // Breathing on a ballistocardiogram is not a sine: its second and third
    // harmonics are often stronger than the fundamental (2026-12-09 night:
    // 12, 24 and 36 a minute, 24 the highest). So each local peak at least a
    // fifth of the strongest one is scored with its harmonics, and the best
    // score wins.
    let at = |f: f64| -> Option<usize> {
        let j = ((f - bins[0]) / STEP).round();
        (j >= 0.0 && (j as usize) < bins.len()).then_some(j as usize)
    };
    let near_max = |j: usize, w: usize| {
        power[j.saturating_sub(w)..(j + w + 1).min(power.len())]
            .iter()
            .copied()
            .fold(0.0, f64::max)
    };
    let harmonics = |k: usize| [2.0, 3.0].map(|h| at(bins[k] * h));
    let peaks: Vec<(usize, f64)> = (1..power.len() - 1)
        .filter(|&k| {
            (0.1..=0.6).contains(&bins[k]) && power[k] >= power[k - 1] && power[k] >= power[k + 1]
        })
        .map(|k| {
            (
                k,
                power[k]
                    + harmonics(k)
                        .into_iter()
                        .flatten()
                        .map(|j| near_max(j, 2))
                        .sum::<f64>(),
            )
        })
        .collect();
    let Some(top) = peaks.iter().map(|&(k, _)| power[k]).reduce(f64::max) else {
        return none(0.0);
    };
    let mut best: Option<(usize, f64)> = None;
    for &(k, sc) in &peaks {
        if power[k] >= 0.2 * top && best.is_none_or(|(_, b)| sc > b) {
            best = Some((k, sc));
        }
    }
    let Some((mut k, _)) = best else {
        return none(0.0);
    };
    let scored = k;
    // The harmonic score still picks the wrong octave now and then (a tenth
    // of the windows on 2026-12-09). Breathing doesn't halve or double from
    // one window to the next, so a peak at half, a third, twice or three
    // times the winner takes over when it is nearer the recent rate.
    if let Some(p) = prior.filter(|p| *p > 0.0) {
        let pf = p / 60.0;
        let dist = |j: usize| (bins[j] / pf).ln().abs();
        let k0 = k;
        for &(j, _) in &peaks {
            let r = bins[j] / bins[k0];
            let octave = [0.5, 1.0 / 3.0, 2.0, 3.0]
                .iter()
                .any(|&m| (r / m - 1.0).abs() <= 0.1);
            if octave && power[j] >= 0.05 * top && dist(j) < dist(k) {
                k = j;
            }
        }
    }
    // Quality: the share of all power near the rate and its harmonics.
    let near = (0.02 / STEP).round() as usize;
    let band = |j: usize| {
        power[j.saturating_sub(near)..(j + near + 1).min(power.len())]
            .iter()
            .sum::<f64>()
    };
    // Harmonics are at least 0.1 Hz apart, so their bands don't overlap.
    let around = band(k) + harmonics(k).into_iter().flatten().map(band).sum::<f64>();
    let quality = (around / total).clamp(0.0, 1.0);
    let f = bins[k] + STEP * vertex(power[k - 1], power[k], power[k + 1]);
    if quality < cfg.min_br_quality {
        none(quality)
    } else {
        (Some(f * 60.0), quality, Some(bins[scored] * 60.0))
    }
}

/// RMSSD of the beats' intervals, ms, and the share of `span_ms` its good
/// intervals cover. An interval is good when it is within 20 % of the
/// median (a missed or extra beat is far off); a successive difference
/// counts only between two good intervals in a row.
pub fn rmssd(beats: &VecDeque<f64>, span_ms: f64, cfg: &Config) -> (Option<f64>, f64) {
    let ibis: Vec<f64> = beats
        .iter()
        .zip(beats.iter().skip(1))
        .map(|(a, b)| b - a)
        .collect();
    let mut plausible: Vec<f64> = ibis
        .iter()
        .copied()
        .filter(|d| (333.0..=1500.0).contains(d))
        .collect();
    let Some(med) = median(&mut plausible) else {
        return (None, 0.0);
    };
    let good = |d: f64| (d - med).abs() <= 0.2 * med;
    let covered: f64 = ibis.iter().copied().filter(|&d| good(d)).sum();
    let diffs: Vec<f64> = ibis
        .windows(2)
        .filter(|w| good(w[0]) && good(w[1]))
        .map(|w| w[1] - w[0])
        .collect();
    let coverage = (covered / span_ms).min(1.0);
    if diffs.len() < 20 {
        return (None, coverage);
    }
    let r = (diffs.iter().map(|d| d * d).sum::<f64>() / diffs.len() as f64).sqrt();
    if coverage < cfg.min_hrv_coverage {
        (None, coverage)
    } else {
        (Some(r), coverage)
    }
}

/// One closed window's vitals, from [`Engine::close`]. `vitals` is `None`
/// when the side shows no pulse or only hears the other side.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Window {
    pub side: Side,
    pub start: i64,
    pub range: Option<f64>,
    pub vitals: Option<Vitals>,
}

/// A closed window waiting for the other side's.
#[derive(Debug, Clone, Copy)]
struct Held {
    start: i64,
    end: i64,
    range: Option<f64>,
}

/// Both sides' running state.
#[derive(Debug, Clone)]
pub struct Engine {
    cfg: Config,
    sides: [SideState; 2],
    held: [Option<Held>; 2],
}

impl Engine {
    pub fn new(cfg: Config) -> Engine {
        let sides = [SideState::new(&cfg), SideState::new(&cfg)];
        Engine { cfg, sides, held: [None, None] }
    }

    /// A side's window from `start` to `end_ms` has closed, with this piezo
    /// range. Computes once the other side's window with the same start
    /// closes too (or the other side moves past it), and appends the
    /// results to `out`, in time order per side. Only a side whose range is
    /// `pulse` or more is computed. Call [`Engine::flush`] at the end.
    pub fn close(
        &mut self,
        side: Side,
        start: i64,
        end_ms: i64,
        range: Option<f64>,
        pulse: f64,
        out: &mut Vec<Window>,
    ) {
        let me = side.index();
        let other = 1 - me;
        if let Some(h) = self.held[me].take() {
            self.alone(me, h, pulse, out);
        }
        let w = Held { start, end: end_ms, range };
        match self.held[other] {
            Some(h) if h.start == start => {
                self.held[other] = None;
                let mut pair = [w, w];
                pair[other] = h;
                self.pair(pair, pulse, out);
            }
            Some(h) if h.start < start => {
                self.held[other] = None;
                self.alone(other, h, pulse, out);
                self.held[me] = Some(w);
            }
            Some(_) => self.alone(me, w, pulse, out),
            None => self.held[me] = Some(w),
        }
    }

    /// Computes the windows still waiting for their other side.
    pub fn flush(&mut self, pulse: f64, out: &mut Vec<Window>) {
        let mut held: Vec<(usize, Held)> =
            (0..2).filter_map(|i| self.held[i].take().map(|h| (i, h))).collect();
        held.sort_by_key(|&(_, h)| h.start);
        for (i, h) in held {
            self.alone(i, h, pulse, out);
        }
    }

    fn alone(&mut self, i: usize, h: Held, pulse: f64, out: &mut Vec<Window>) {
        let side = SIDES[i];
        let vitals = h
            .range
            .is_some_and(|r| r >= pulse)
            .then(|| self.compute(side, h.end));
        out.push(Window { side, start: h.start, range: h.range, vitals });
    }

    /// Both sides' windows with the same start.
    fn pair(&mut self, w: [Held; 2], pulse: f64, out: &mut Vec<Window>) {
        let mut v = [None, None];
        for i in 0..2 {
            if w[i].range.is_some_and(|r| r >= pulse) {
                v[i] = Some(self.compute(SIDES[i], w[i].end));
            }
        }
        if let [Some(a), Some(b)] = v {
            let r = w.map(|h| h.range.unwrap_or(0.0));
            let q = self.cfg.two_hearts_quality;
            let two_hearts = matches!((a.hr, b.hr), (Some(x), Some(y)) if (x - y).abs() > self.cfg.same_heart_bpm)
                && a.hr_quality >= q
                && b.hr_quality >= q;
            for i in 0..2 {
                let o = 1 - i;
                if !two_hearts && r[i] >= self.cfg.leak_ratio * r[o] {
                    let (mine, theirs) = (v[i].unwrap(), v[o].unwrap());
                    if theirs.hr_quality > mine.hr_quality {
                        v[i] = Some(Vitals {
                            movement: mine.movement,
                            ..theirs
                        });
                    }
                    v[o] = None;
                    break;
                }
            }
        }
        for i in 0..2 {
            out.push(Window { side: SIDES[i], start: w[i].start, range: w[i].range, vitals: v[i] });
        }
    }

    pub fn config(&self) -> &Config {
        &self.cfg
    }

    /// Feeds one record. Anything but `piezo-dual` is ignored.
    pub fn push(&mut self, rec: &Record) {
        let RecordKind::PiezoDual(p) = &rec.kind else {
            return;
        };
        let Some(ts) = rec.ts.map(|t| t.as_f64()).filter(|t| t.is_finite()) else {
            return;
        };
        let ts_ms = (ts * 1000.0).round() as i64;
        for (side, ch) in [(Side::Left, &p.left1), (Side::Right, &p.right1)] {
            if let Some(ch) = ch {
                self.push_side(side, ts_ms, ch);
            }
        }
    }

    /// One second of one side's raw piezo samples, starting at `ts_ms`.
    pub fn push_side(&mut self, side: Side, ts_ms: i64, raw: &[i32]) {
        self.sides[side.index()].push(&self.cfg, ts_ms, raw);
    }

    /// The side's vitals for the window ending at `end_ms`. Call it once per
    /// window, in time order: it also adds the window's beats for HRV.
    pub fn compute(&mut self, side: Side, end_ms: i64) -> Vitals {
        let cfg = &self.cfg;
        let st = &mut self.sides[side.index()];
        let mut out = Vitals {
            movement: st.movement(end_ms),
            ..Vitals::default()
        };
        let card_end = st.end_ms;
        if let Some(x) = tail(
            &mut st.cardiac,
            CARDIAC_HZ,
            card_end,
            end_ms,
            cfg.hr_window_secs,
        ) {
            let n = x.len();
            let h = heart(x, CARDIAC_HZ, cfg);
            out.hr = h.bpm;
            out.hr_quality = h.quality;
            if h.bpm.is_some() {
                let slice_end = end_ms.min(card_end) as f64;
                let ms = 1000.0 / CARDIAC_HZ;
                let period_ms = h.period * ms;
                // Every new beat up to 1 s before the end (a peak at the very
                // end may not be confirmed yet). The newest stored beat keeps
                // them from repeating, whatever the window length.
                let to = slice_end - 1_000.0;
                for (&b, &m) in h.beats.iter().zip(&h.matches) {
                    let t = slice_end - (n as f64 - b) * ms;
                    if m >= cfg.min_beat_match
                        && t < to
                        && st
                            .beats
                            .back()
                            .is_none_or(|&last| t - last > 0.5 * period_ms)
                    {
                        st.beats.push_back(t);
                    }
                }
            }
        }
        let span = f64::from(cfg.hrv_window_secs) * 1000.0;
        let cut = end_ms as f64 - span;
        while st.beats.front().is_some_and(|&t| t < cut) {
            st.beats.pop_front();
        }
        (out.hrv, out.hrv_quality) = rmssd(&st.beats, span, cfg);
        let resp_end = st.resp_end_ms;
        let mut scored = None;
        if let Some(y) = tail(&mut st.resp, RESP_HZ, resp_end, end_ms, cfg.br_window_secs) {
            let prior = st.br_recent.prior(end_ms);
            (out.br, out.br_quality, scored) = breathing_scored(y, RESP_HZ, cfg, prior);
        }
        // Without a heartbeat the slow swing is the water pump, not a
        // breath (the empty-bed sweep found 6 and 21 a minute that way).
        if out.hr.is_none() {
            out.br = None;
        }
        if let (Some(br), Some(scored)) = (out.br, scored) {
            st.br_recent.push(end_ms, br, scored);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ballistocardiogram-like signal: a damped 6 Hz burst per beat (with a
    /// smaller echo 0.25 s later), a breathing swell, a large DC offset and
    /// some noise. `ibi(k)` is the k-th beat interval in seconds.
    fn synth(secs: usize, ibi: impl Fn(usize) -> f64, breaths_per_min: f64, seed: u64) -> Vec<i32> {
        let n = secs * 500;
        let mut x = vec![0.0_f64; n];
        let (mut t, mut k) = (0.3, 0);
        while t < secs as f64 {
            for (delay, amp) in [(0.0, 40_000.0), (0.25, 15_000.0)] {
                let start = ((t + delay) * 500.0) as usize;
                for j in 0..100 {
                    if start + j < n {
                        let tt = j as f64 / 500.0;
                        x[start + j] += amp * (2.0 * PI * 6.0 * tt).sin() * (-tt / 0.05).exp();
                    }
                }
            }
            t += ibi(k);
            k += 1;
        }
        let mut s = seed;
        for (i, v) in x.iter_mut().enumerate() {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let noise = ((s >> 33) as f64 / (1u64 << 31) as f64 - 0.5) * 6_000.0;
            let tt = i as f64 / 500.0;
            *v += 3_000_000.0 + 200_000.0 * (2.0 * PI * breaths_per_min / 60.0 * tt).sin() + noise;
        }
        x.into_iter().map(|v| v as i32).collect()
    }

    fn run(raw: &[i32], every: usize) -> Vec<Vitals> {
        let mut e = Engine::new(Config::default());
        let t0 = 1_765_000_000_000_i64;
        let mut out = Vec::new();
        for (s, chunk) in raw.chunks(500).enumerate() {
            e.push_side(Side::Left, t0 + s as i64 * 1000, chunk);
            let end = t0 + (s as i64 + 1) * 1000;
            if (s + 1) % every == 0 {
                out.push(e.compute(Side::Left, end));
            }
        }
        out
    }

    #[test]
    fn steady_heart_and_breathing() {
        let raw = synth(400, |_| 60.0 / 62.0, 14.0, 1);
        let v = run(&raw, 10);
        let last = v.last().unwrap();
        let hr = last.hr.unwrap();
        assert!((hr - 62.0).abs() < 1.0, "{last:?}");
        assert!(last.hr_quality > 0.5, "{last:?}");
        let br = last.br.unwrap();
        assert!((br - 14.0).abs() < 0.5, "{last:?}");
        // A metronome heart: almost no variability, but enough beats.
        let hrv = last.hrv.unwrap();
        assert!(hrv < 15.0, "{last:?}");
        // Not enough data yet in the first window.
        assert_eq!(v[0].hr, None);
    }

    #[test]
    fn variable_heart_has_hrv() {
        // Intervals alternate 0.96 and 1.04 s around 60 bpm: every
        // successive difference is 80 ms, so RMSSD is 80 ms.
        let raw = synth(400, |k| if k % 2 == 0 { 0.96 } else { 1.04 }, 12.0, 2);
        let v = run(&raw, 10);
        let last = v.last().unwrap();
        assert!((last.hr.unwrap() - 60.0).abs() < 4.0, "{last:?}");
        let hrv = last.hrv.unwrap();
        assert!((hrv - 80.0).abs() < 10.0, "{last:?}");
    }

    #[test]
    fn breathing_is_the_fundamental_not_its_harmonic() {
        // 12 a minute with a second harmonic stronger than itself, as the
        // 2026-12-09 night showed (12, 24 and 36 a minute, 24 the highest).
        let mut raw = synth(120, |_| 1.0, 12.0, 5);
        for (i, v) in raw.iter_mut().enumerate() {
            let t = i as f64 / 500.0;
            *v += (300_000.0 * (2.0 * PI * 0.4 * t).sin() + 100_000.0 * (2.0 * PI * 0.6 * t).sin())
                as i32;
        }
        let v = run(&raw, 120);
        let br = v[0].br.unwrap();
        assert!((br - 12.0).abs() < 0.5, "{v:?}");
    }

    #[test]
    fn breathing_follows_the_recent_octave() {
        // A rate whose half (9 a minute) or double (24) scores better: the
        // recent rate decides between them.
        let slice = |f1: f64, a1: f64, f2: f64, a2: f64| -> Vec<f32> {
            (0..300)
                .map(|i| {
                    let t = i as f64 / RESP_HZ;
                    (a1 * (2.0 * PI * f1 / 60.0 * t).sin() + a2 * (2.0 * PI * f2 / 60.0 * t).sin())
                        as f32
                })
                .collect()
        };
        let cfg = Config::default();
        let y = slice(18.0, 1.0, 9.0, 0.46);
        let (br, _) = breathing(&y, RESP_HZ, &cfg, Some(18.5));
        assert!((br.unwrap() - 18.0).abs() < 0.5, "{br:?}");
        let y = slice(12.0, 0.4, 24.0, 1.0);
        let (br, _) = breathing(&y, RESP_HZ, &cfg, Some(12.5));
        assert!((br.unwrap() - 12.0).abs() < 0.5, "{br:?}");
        // No recent rate: the score alone, which reads double here.
        let (br, _) = breathing(&y, RESP_HZ, &cfg, None);
        assert!((br.unwrap() - 24.0).abs() < 0.5, "{br:?}");
    }

    #[test]
    fn movement_is_the_share_of_moving_seconds() {
        let mut raw = synth(120, |_| 1.0, 15.0, 9);
        // Thrashing through seconds 103 to 106: 3 of the window 100..110.
        for (i, v) in raw[103 * 500..106 * 500].iter_mut().enumerate() {
            *v += ((i as f64 / 40.0).sin() * 3_000_000.0) as i32;
        }
        let v = run(&raw, 10);
        // No baseline in the first 30 s.
        assert_eq!(v[0].movement, None, "{:?}", v[0]);
        assert_eq!(v[1].movement, None, "{:?}", v[1]);
        assert_eq!(v[5].movement, Some(0.0), "{:?}", v[5]);
        assert_eq!(v[9].movement, Some(0.0), "{:?}", v[9]);
        // The 1 Hz high-pass rings for a second or two after a burst 75
        // times a heartbeat, so it counts 3 to 5 seconds; then still again.
        let m = v[10].movement.unwrap();
        assert!((0.3..=0.5).contains(&m), "{:?}", v[10]);
        assert!(v[11].movement.unwrap() <= 0.1, "{:?}", v[11]);
    }

    #[test]
    fn a_doubled_start_does_not_lock_in() {
        // A few windows read double (the fundamental is too weak to count),
        // then the fundamental is back and the score alone reads it right.
        // The memory of doubled readings must not hold the rate at 24.
        let slice = |a12: f64| -> Vec<f32> {
            (0..300)
                .map(|i| {
                    let t = i as f64 / RESP_HZ;
                    (a12 * (2.0 * PI * 0.2 * t).sin() + (2.0 * PI * 0.4 * t).sin()) as f32
                })
                .collect()
        };
        let cfg = Config::default();
        let mut mem = BrMemory::default();
        let mut read = |a12: f64, s: i64| {
            let now = s * 10_000;
            let prior = mem.prior(now);
            let (br, _, scored) = breathing_scored(&slice(a12), RESP_HZ, &cfg, prior);
            mem.push(now, br.unwrap(), scored.unwrap());
            br.unwrap()
        };
        for s in 0..8 {
            let br = read(0.15, s);
            assert!((br - 24.0).abs() < 0.5, "{br}");
        }
        let later: Vec<f64> = (8..40).map(|s| read(1.5, s)).collect();
        // Held at 24 only until the uncorrected readings outnumber the seed.
        assert!((later[0] - 24.0).abs() < 0.5, "{later:?}");
        assert!(later[10..].iter().all(|br| (br - 12.0).abs() < 0.5), "{later:?}");
    }

    #[test]
    fn fast_breathing_without_harmonics_on_the_grid() {
        // 30 a minute: the 3rd harmonic (90) is past the grid's 60.
        let y: Vec<f32> = (0..300)
            .map(|i| (2.0 * PI * 0.5 * i as f64 / RESP_HZ).sin() as f32)
            .collect();
        let (br, q) = breathing(&y, RESP_HZ, &Config::default(), None);
        assert!((br.unwrap() - 30.0).abs() < 0.5, "{br:?} {q}");
    }

    #[test]
    fn refine_pins_jittered_beats() {
        // Clean beats every 0.8 s, then each start moved up to 40 ms off:
        // refine puts them back within a few ms.
        let raw = synth(30, |_| 0.8, 14.0, 6);
        let mut e = Engine::new(Config::default());
        for (s, chunk) in raw.chunks(500).enumerate() {
            e.push_side(Side::Left, s as i64 * 1000, chunk);
        }
        let x: Vec<f32> = e.sides[0].cardiac.iter().copied().collect();
        let h = heart(&x, CARDIAC_HZ, &Config::default());
        let mut jittered: Vec<f64> = h
            .beats
            .iter()
            .enumerate()
            .map(|(i, &b)| b + [-4.0, 3.0, -2.0, 4.0, 0.0][i % 5])
            .collect();
        let m = refine(&x, &mut jittered, h.period, CARDIAC_HZ);
        assert!(
            m.iter().skip(1).take(jittered.len() - 2).all(|&v| v > 0.9),
            "{m:?}"
        );
        let gaps: Vec<f64> = jittered
            .windows(2)
            .skip(1)
            .take(jittered.len() - 3)
            .map(|w| w[1] - w[0])
            .collect();
        assert!(gaps.iter().all(|g| (g - 80.0).abs() < 0.6), "{gaps:?}");
    }

    #[test]
    fn rmssd_skips_missed_and_extra_beats() {
        // 60 beats alternating 980/1020 ms (RMSSD 40), with one beat missed
        // and one extra beat: the odd intervals drop out, RMSSD stays 40.
        let mut t = 0.0;
        let mut beats = VecDeque::new();
        for k in 0..60 {
            if k != 20 {
                beats.push_back(t);
            }
            if k == 40 {
                beats.push_back(t + 400.0);
            }
            t += if k % 2 == 0 { 980.0 } else { 1020.0 };
        }
        let (r, q) = rmssd(&beats, 60_000.0, &Config::default());
        assert!((r.unwrap() - 40.0).abs() < 0.5, "{r:?}");
        assert!(q > 0.9, "{q}");
        // Too few intervals: no value, but the coverage is still given.
        let few: VecDeque<f64> = beats.iter().copied().take(10).collect();
        let (r, q) = rmssd(&few, 60_000.0, &Config::default());
        assert_eq!(r, None);
        assert!(q > 0.1, "{q}");
    }

    #[test]
    fn heart_does_not_panic_on_a_slow_rate() {
        let x: Vec<f32> = (0..40)
            .map(|i| ((i * 7 % 5) as f32 - 2.0) * (1.0 + (i % 3) as f32))
            .collect();
        assert_eq!(heart(&x, 2.0, &Config::default()).bpm, None);
    }

    /// Feeds both sides for `secs` and closes 10 s windows with the given
    /// ranges; returns each side's last window.
    fn pair(left: &[i32], right: &[i32], ranges: [f64; 2], cfg: Config) -> [Window; 2] {
        let mut e = Engine::new(cfg);
        let t0 = 1_765_000_000_000_i64;
        let mut out = Vec::new();
        for (s, (l, r)) in left.chunks(500).zip(right.chunks(500)).enumerate() {
            let at = t0 + s as i64 * 1000;
            if s > 0 && s % 10 == 0 {
                let start = at - 10_000;
                // Left closes first; right a record later, as can happen.
                e.close(Side::Left, start, at, Some(ranges[0]), 10_000.0, &mut out);
                e.push_side(Side::Left, at, l);
                e.close(Side::Right, start, at, Some(ranges[1]), 10_000.0, &mut out);
                e.push_side(Side::Right, at, r);
            } else {
                e.push_side(Side::Left, at, l);
                e.push_side(Side::Right, at, r);
            }
        }
        e.flush(10_000.0, &mut out);
        let last = |side| *out.iter().rev().find(|w| w.side == side).unwrap();
        [last(Side::Left), last(Side::Right)]
    }

    #[test]
    fn one_sleeper_gets_the_clearer_channel() {
        // The sleeper's own (left) channel swings wide but shows no beat;
        // the right one hears their heart cleanly.
        let left = synth(120, |_| 1_000.0, 15.0, 3);
        let right = synth(120, |_| 1.0, 15.0, 4);
        let [l, r] = pair(&left, &right, [3_000_000.0, 300_000.0], Config::default());
        let hr = l.vitals.and_then(|v| v.hr).expect("left gets the right channel's rate");
        assert!((hr - 60.0).abs() < 2.0, "{hr}");
        assert_eq!(r.vitals, None, "the empty side reports nothing");
        // Without the gap in range, each side keeps its own channel.
        let [l, r] = pair(&left, &right, [3_000_000.0, 1_000_000.0], Config::default());
        assert_eq!(l.vitals.and_then(|v| v.hr), None);
        assert!(r.vitals.and_then(|v| v.hr).is_some());
    }

    #[test]
    fn two_confident_hearts_keep_their_own_sides() {
        let left = synth(120, |_| 1.0, 15.0, 5);
        let right = synth(120, |_| 0.75, 15.0, 6);
        let [l, r] = pair(&left, &right, [3_000_000.0, 300_000.0], Config::default());
        let (lh, rh) = (l.vitals.and_then(|v| v.hr).unwrap(), r.vitals.and_then(|v| v.hr).unwrap());
        assert!((lh - 60.0).abs() < 2.0 && (rh - 80.0).abs() < 2.0, "{lh} {rh}");
    }

    #[test]
    fn empty_bed_gives_nothing() {
        let mut s = 7_u64;
        let raw: Vec<i32> = (0..200 * 500)
            .map(|_| {
                s = s
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                3_000_000 + ((s >> 33) as i64 % 4000) as i32
            })
            .collect();
        let v = run(&raw, 10);
        let last = v.last().unwrap();
        assert_eq!((last.hr, last.hrv), (None, None), "{last:?}");
        assert!(last.hr_quality < 0.25, "{last:?}");
    }

    #[test]
    fn fill_values_and_gaps() {
        let mut raw = synth(120, |_| 1.0, 15.0, 3);
        raw[30_000..30_026].fill(i32::MAX);
        let mut e = Engine::new(Config::default());
        let t0 = 1_765_000_000_000_i64;
        for (s, chunk) in raw.chunks(500).enumerate() {
            e.push_side(Side::Right, t0 + s as i64 * 1000, chunk);
        }
        let v = e.compute(Side::Right, t0 + 120_000);
        assert!((v.hr.unwrap() - 60.0).abs() < 1.5, "{v:?}");
        // A 10 s gap restarts the side: no window until it refills.
        e.push_side(Side::Right, t0 + 130_000, &raw[..500]);
        assert_eq!(e.compute(Side::Right, t0 + 131_000).hr, None);
    }

    #[test]
    fn movement_is_not_a_heartbeat() {
        let mut raw = synth(60, |_| 1.0, 15.0, 4);
        // Ten seconds of thrashing in the last 30.
        for (i, v) in raw[20_000..25_000].iter_mut().enumerate() {
            *v += ((i as f64 / 40.0).sin() * 3_000_000.0) as i32;
        }
        let v = run(&raw, 60);
        assert_eq!(v[0].hr, None, "{v:?}");
    }
}
