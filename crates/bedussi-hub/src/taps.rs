//! Tap gestures on the bed (control mode).
//!
//! frank's `DEVICE_STATUS` carries three counters, `doubleTap`, `tripleTap`
//! and `quadTap`, each `{"l":n,"r":n}`. A counter that goes up is a gesture
//! on that side; the hub runs the action set for that side and gesture.
//! The idea comes from free-sleep (`frankenMonitor.ts`, MIT).
//!
//! On a Pod 4 (2026-12-14) a double tap during a vibration is handled inside
//! frank: it stops that side's vibration ("dismissing alarm (2 taps)") and
//! `doubleTap` does not move. frank's `dismissAlarm` counter is read as
//! that dismissal ([`TapDetector::dismissals`]); the scheduler then runs the
//! gesture's `ringing` action (by default a double tap snoozes, a triple tap
//! stops) everywhere the alarm rings. Still unverified on the Pod: that the
//! tap counters move outside an alarm, and what frank does with a triple tap
//! during one.

use frank_proto::{DeviceStatus, Side, TapCounts};
use serde::{Deserialize, Serialize};

/// Levels per temperature step: the app's −10..+10 scale × 10.
pub const LEVELS_PER_STEP: i32 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Gesture {
    Double,
    Triple,
    Quad,
}

impl Gesture {
    pub const ALL: [Gesture; 3] = [Gesture::Double, Gesture::Triple, Gesture::Quad];

    fn counts(self, st: &DeviceStatus) -> Option<TapCounts> {
        match self {
            Gesture::Double => st.double_tap,
            Gesture::Triple => st.triple_tap,
            Gesture::Quad => st.quad_tap,
        }
    }

    fn index(self) -> usize {
        match self {
            Gesture::Double => 0,
            Gesture::Triple => 1,
            Gesture::Quad => 2,
        }
    }
}

/// One gesture on one side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tap {
    pub side: Side,
    pub gesture: Gesture,
}

/// Turns counter readings into taps. A counter seen for the first time, or
/// lower than before (frank restarted), is a reset, not a tap. A counter
/// missing from a reading is forgotten, so its return is a reset too.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TapDetector {
    last: [Option<TapCounts>; 3],
    last_dismiss: Option<TapCounts>,
}

impl TapDetector {
    /// The taps since the last reading. A counter that rose by more than one
    /// within a poll still counts once, so a glitch cannot run an action
    /// several times.
    pub fn read(&mut self, st: &DeviceStatus) -> Vec<Tap> {
        let mut taps = Vec::new();
        for gesture in Gesture::ALL {
            let now = gesture.counts(st);
            let before = std::mem::replace(&mut self.last[gesture.index()], now);
            let (Some(before), Some(now)) = (before, now) else { continue };
            for side in Side::BOTH {
                if now.get(side) > before.get(side) {
                    taps.push(Tap { side, gesture });
                }
            }
        }
        taps
    }

    /// Sides where frank stopped a vibration itself (a double tap during an
    /// alarm) since the last reading. Resets count as in [`Self::read`].
    pub fn dismissals(&mut self, st: &DeviceStatus) -> Vec<Side> {
        let before = std::mem::replace(&mut self.last_dismiss, st.dismiss_alarm);
        let (Some(before), Some(now)) = (before, st.dismiss_alarm) else { return Vec::new() };
        Side::BOTH.into_iter().filter(|&side| now.get(side) > before.get(side)).collect()
    }

    /// frank went away: the next reading starts fresh.
    pub fn forget(&mut self) {
        self.last = [None; 3];
        self.last_dismiss = None;
    }
}

/// What a gesture does. JSON `{"type": ..., ...}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum TapAction {
    /// Raises the side's set point by `steps` (1–10), within the hub's limits.
    Warmer { steps: i32 },
    /// Lowers the side's set point by `steps` (1–10), within the hub's limits.
    Cooler { steps: i32 },
    /// Stops a ringing alarm. Does nothing when none rings on that side.
    StopAlarm,
    /// Stops a ringing alarm and rings it again after `minutes` (1–30).
    /// Does nothing when none rings on that side.
    SnoozeAlarm { minutes: i32 },
}

impl TapAction {
    #[must_use]
    pub fn checked(self) -> TapAction {
        match self {
            TapAction::Warmer { steps } => TapAction::Warmer { steps: steps.clamp(1, 10) },
            TapAction::Cooler { steps } => TapAction::Cooler { steps: steps.clamp(1, 10) },
            TapAction::SnoozeAlarm { minutes } => TapAction::SnoozeAlarm { minutes: minutes.clamp(1, 30) },
            TapAction::StopAlarm => TapAction::StopAlarm,
        }
    }

    /// The level change, for temperature actions.
    #[must_use]
    pub fn level_change(self) -> Option<i32> {
        match self {
            TapAction::Warmer { steps } => Some(steps * LEVELS_PER_STEP),
            TapAction::Cooler { steps } => Some(-steps * LEVELS_PER_STEP),
            _ => None,
        }
    }
}

fn cooler() -> Option<TapAction> {
    Some(TapAction::Cooler { steps: 1 })
}

fn warmer() -> Option<TapAction> {
    Some(TapAction::Warmer { steps: 1 })
}

fn snooze() -> Option<TapAction> {
    Some(TapAction::SnoozeAlarm { minutes: DEFAULT_SNOOZE_MINUTES })
}

fn stop() -> Option<TapAction> {
    Some(TapAction::StopAlarm)
}

/// A snooze tap's minutes unless set otherwise (the app's Snooze button too).
pub const DEFAULT_SNOOZE_MINUTES: i32 = 9;

/// What each gesture does while an alarm rings on the side: `stopAlarm`,
/// `snoozeAlarm` or `null`. A `null` falls back to the gesture's usual
/// action when that is a stop or snooze, else the tap does nothing (it never
/// changes the temperature mid-alarm). By default a double tap snoozes for
/// 9 minutes and a triple tap stops the alarm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RingingTaps {
    #[serde(default = "snooze")]
    pub double: Option<TapAction>,
    #[serde(default = "stop")]
    pub triple: Option<TapAction>,
    #[serde(default)]
    pub quad: Option<TapAction>,
}

impl RingingTaps {
    const DEFAULT: RingingTaps = RingingTaps {
        double: Some(TapAction::SnoozeAlarm { minutes: DEFAULT_SNOOZE_MINUTES }),
        triple: Some(TapAction::StopAlarm),
        quad: None,
    };

    #[must_use]
    pub fn get(self, gesture: Gesture) -> Option<TapAction> {
        match gesture {
            Gesture::Double => self.double,
            Gesture::Triple => self.triple,
            Gesture::Quad => self.quad,
        }
    }

    /// Only stops and snoozes, clamped; anything else is no action.
    #[must_use]
    pub fn checked(self) -> RingingTaps {
        let alarm_only = |a: Option<TapAction>| {
            a.map(TapAction::checked)
                .filter(|a| matches!(a, TapAction::StopAlarm | TapAction::SnoozeAlarm { .. }))
        };
        RingingTaps { double: alarm_only(self.double), triple: alarm_only(self.triple), quad: alarm_only(self.quad) }
    }
}

impl Default for RingingTaps {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// One side's gestures. `null` is no action. By default a double tap cools
/// by one step and a triple tap warms by one. While an alarm rings on that
/// side, `ringing` decides instead (`Scheduler::tap`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SideTaps {
    #[serde(default = "cooler")]
    pub double: Option<TapAction>,
    #[serde(default = "warmer")]
    pub triple: Option<TapAction>,
    #[serde(default)]
    pub quad: Option<TapAction>,
    /// The gestures while an alarm rings on the side. Absent: the defaults.
    #[serde(default)]
    pub ringing: RingingTaps,
}

impl Default for SideTaps {
    fn default() -> Self {
        SideTaps { double: cooler(), triple: warmer(), quad: None, ringing: RingingTaps::DEFAULT }
    }
}

impl SideTaps {
    /// The defaults before 2026-12-12: a double tap stopped the alarm, the
    /// rest did nothing.
    const OLD_DEFAULT: SideTaps =
        SideTaps { double: Some(TapAction::StopAlarm), triple: None, quad: None, ringing: RingingTaps::DEFAULT };

    /// The old defaults become the new ones; anything else set by hand stays.
    #[must_use]
    pub fn upgraded(self) -> SideTaps {
        if self == Self::OLD_DEFAULT { SideTaps::default() } else { self }
    }
}

impl SideTaps {
    #[must_use]
    pub fn get(self, gesture: Gesture) -> Option<TapAction> {
        match gesture {
            Gesture::Double => self.double,
            Gesture::Triple => self.triple,
            Gesture::Quad => self.quad,
        }
    }

    /// The same, with every action within the hub's ranges.
    #[must_use]
    pub fn checked(self) -> SideTaps {
        SideTaps {
            double: self.double.map(TapAction::checked),
            triple: self.triple.map(TapAction::checked),
            quad: self.quad.map(TapAction::checked),
            ringing: self.ringing.checked(),
        }
    }

    fn slot(&mut self, gesture: Gesture) -> &mut Option<TapAction> {
        match gesture {
            Gesture::Double => &mut self.double,
            Gesture::Triple => &mut self.triple,
            Gesture::Quad => &mut self.quad,
        }
    }
}

/// Tap actions per side, stored with the schedule (`schedule.json`). Used
/// on a side no unpaused profile has; a profile's own taps win
/// (`Profile::taps`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TapSettings {
    #[serde(default)]
    pub left: SideTaps,
    #[serde(default)]
    pub right: SideTaps,
}

impl TapSettings {
    /// [`SideTaps::upgraded`] on both sides.
    #[must_use]
    pub fn upgraded(self) -> TapSettings {
        TapSettings { left: self.left.upgraded(), right: self.right.upgraded() }
    }

    fn side(&mut self, side: Side) -> &mut SideTaps {
        match side {
            Side::Left => &mut self.left,
            Side::Right => &mut self.right,
        }
    }

    #[must_use]
    pub fn get(mut self, tap: Tap) -> Option<TapAction> {
        *self.side(tap.side).slot(tap.gesture)
    }

    #[must_use]
    pub fn side_taps(mut self, side: Side) -> SideTaps {
        *self.side(side)
    }

    pub fn set(&mut self, side: Side, gesture: Gesture, action: Option<TapAction>) {
        *self.side(side).slot(gesture) = action.map(TapAction::checked);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(double: Option<(i64, i64)>, triple: Option<(i64, i64)>) -> DeviceStatus {
        let c = |(left, right)| TapCounts { left, right };
        DeviceStatus { double_tap: double.map(c), triple_tap: triple.map(c), ..DeviceStatus::default() }
    }

    fn tap(side: Side, gesture: Gesture) -> Tap {
        Tap { side, gesture }
    }

    #[test]
    fn a_rising_counter_is_a_tap_on_its_side() {
        let mut d = TapDetector::default();
        assert!(d.read(&status(Some((3, 7)), Some((0, 0)))).is_empty(), "first reading is a baseline");
        assert!(d.read(&status(Some((3, 7)), Some((0, 0)))).is_empty());
        assert_eq!(d.read(&status(Some((4, 7)), Some((0, 0)))), [tap(Side::Left, Gesture::Double)]);
        assert_eq!(
            d.read(&status(Some((4, 8)), Some((1, 0)))),
            [tap(Side::Right, Gesture::Double), tap(Side::Left, Gesture::Triple)]
        );
        // A jump of several counts once.
        assert_eq!(d.read(&status(Some((4, 11)), Some((1, 0)))), [tap(Side::Right, Gesture::Double)]);
    }

    #[test]
    fn resets_are_not_taps() {
        let mut d = TapDetector::default();
        d.read(&status(Some((5, 5)), None));
        // frank restarted: counters drop to zero, then count again.
        assert!(d.read(&status(Some((0, 0)), None)).is_empty());
        assert_eq!(d.read(&status(Some((1, 0)), None)), [tap(Side::Left, Gesture::Double)]);
        // A counter appearing for the first time is a baseline.
        assert!(d.read(&status(Some((1, 0)), Some((9, 9)))).is_empty());
        // A counter that vanishes and comes back is a baseline again.
        assert!(d.read(&status(None, Some((9, 9)))).is_empty());
        assert!(d.read(&status(Some((6, 6)), Some((9, 9)))).is_empty());
        // frank reconnects.
        d.forget();
        assert!(d.read(&status(Some((7, 7)), Some((10, 10)))).is_empty());
        assert_eq!(d.read(&status(Some((7, 8)), Some((10, 10)))), [tap(Side::Right, Gesture::Double)]);
    }

    #[test]
    fn a_rising_dismiss_counter_is_a_dismissal_on_its_side() {
        let mut d = TapDetector::default();
        let st = |l, r| DeviceStatus { dismiss_alarm: Some(TapCounts { left: l, right: r }), ..DeviceStatus::default() };
        assert!(d.dismissals(&st(0, 0)).is_empty(), "first reading is a baseline");
        assert_eq!(d.dismissals(&st(1, 0)), [Side::Left]);
        assert!(d.dismissals(&st(1, 0)).is_empty());
        assert_eq!(d.dismissals(&st(2, 3)), [Side::Left, Side::Right]);
        assert!(d.dismissals(&st(0, 0)).is_empty(), "frank restarted");
        d.forget();
        assert!(d.dismissals(&st(5, 5)).is_empty());
        assert!(d.dismissals(&DeviceStatus::default()).is_empty());
        assert!(d.dismissals(&st(6, 6)).is_empty(), "a counter that comes back is a baseline");
    }

    #[test]
    fn settings_default_to_double_cooler_and_triple_warmer() {
        let s = TapSettings::default();
        assert_eq!(s.get(tap(Side::Left, Gesture::Double)), Some(TapAction::Cooler { steps: 1 }));
        assert_eq!(s.get(tap(Side::Right, Gesture::Triple)), Some(TapAction::Warmer { steps: 1 }));
        assert_eq!(s.get(tap(Side::Right, Gesture::Quad)), None);
        // Missing fields take the defaults; an explicit null clears.
        let s: TapSettings = serde_json::from_str(r#"{"left":{"double":null,"quad":{"type":"warmer","steps":2}}}"#).unwrap();
        assert_eq!(s.left.double, None);
        assert_eq!(s.left.quad, Some(TapAction::Warmer { steps: 2 }));
        assert_eq!(s.right, SideTaps::default());
        let json = serde_json::to_value(TapSettings::default()).unwrap();
        assert_eq!(json["left"]["double"]["type"], "cooler");
        assert_eq!(json["left"]["triple"]["type"], "warmer");
        assert!(json["left"]["quad"].is_null());
    }

    #[test]
    fn ringing_taps_default_to_snooze_and_stop_and_keep_only_alarm_actions() {
        let old: SideTaps = serde_json::from_str(r#"{"double": null, "triple": null, "quad": null}"#).unwrap();
        assert_eq!(old.ringing.double, Some(TapAction::SnoozeAlarm { minutes: 9 }));
        assert_eq!(old.ringing.triple, Some(TapAction::StopAlarm));
        assert_eq!(old.ringing.quad, None);
        let set: SideTaps = serde_json::from_str(
            r#"{"ringing": {"double": {"type": "stopAlarm"}, "triple": null, "quad": {"type": "warmer", "steps": 1}}}"#,
        )
        .unwrap();
        let checked = set.checked();
        assert_eq!(checked.ringing.double, Some(TapAction::StopAlarm));
        assert_eq!(checked.ringing.triple, None);
        assert_eq!(checked.ringing.quad, None, "no temperature while ringing");
        let round: SideTaps = serde_json::from_value(serde_json::to_value(checked).unwrap()).unwrap();
        assert_eq!(round, checked);
    }

    #[test]
    fn the_old_defaults_upgrade_and_hand_set_taps_stay() {
        let old = SideTaps { double: Some(TapAction::StopAlarm), triple: None, quad: None, ringing: RingingTaps::default() };
        assert_eq!(old.upgraded(), SideTaps::default());
        let mine = SideTaps { double: Some(TapAction::StopAlarm), triple: None, quad: Some(TapAction::Warmer { steps: 2 }), ringing: RingingTaps::default() };
        assert_eq!(mine.upgraded(), mine);
        let none = SideTaps { double: None, triple: None, quad: None, ringing: RingingTaps::default() };
        assert_eq!(none.upgraded(), none);
    }

    #[test]
    fn set_clamps_amounts() {
        let mut s = TapSettings::default();
        s.set(Side::Right, Gesture::Triple, Some(TapAction::Cooler { steps: 40 }));
        s.set(Side::Right, Gesture::Quad, Some(TapAction::SnoozeAlarm { minutes: 0 }));
        assert_eq!(s.right.triple, Some(TapAction::Cooler { steps: 10 }));
        assert_eq!(s.right.quad, Some(TapAction::SnoozeAlarm { minutes: 1 }));
        assert_eq!(TapAction::Cooler { steps: 2 }.level_change(), Some(-20));
    }
}
