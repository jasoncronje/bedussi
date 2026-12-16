//! The hub's view of the bed, built from NATS messages.

use frank_proto::{DeviceStatus, Settings};
use raw_sensor::{Number, RecordKind, decode_record};
use serde::Serialize;

use crate::level;

/// Everything the API serves. `live` changes trigger an event; `meta` only
/// carries timestamps.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HubState {
    pub hub: HubInfo,
    pub limits: Limits,
    #[serde(flatten)]
    pub live: Live,
    /// Profiles, time zone and Cool fast, from the hub's scheduler.
    #[serde(flatten)]
    pub schedule: crate::schedule::View,
    /// Calibrated in-bed detection per side, and open sessions
    /// (`crate::occupancy`).
    pub presence: crate::occupancy::View,
    pub meta: Meta,
    /// frank's last reported settings map, so a change can resend it whole.
    #[serde(skip)]
    pub frank_settings: Option<Settings>,
    /// Tap gestures not yet handled by the scheduler.
    #[serde(skip)]
    pub taps: Vec<crate::taps::Tap>,
    #[serde(skip)]
    pub dismissals: Vec<crate::dismissal::Dismissal>,
    #[serde(skip)]
    last_status_ms: u64,
    #[serde(skip)]
    tap_detector: crate::taps::TapDetector,
    #[serde(skip)]
    accessories: crate::accessories::Accessories,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HubInfo {
    pub name: String,
    pub version: String,
    pub mode: Mode,
}

/// Who runs the bed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    /// Eight Sleep's software runs the bed; the hub only reads NATS.
    Shadow,
    /// The hub serves `dac.sock` and drives `frank`.
    Control,
}

/// Hard limits no client can exceed (PRD 5.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Limits {
    pub min_level: i32,
    pub max_level: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Live {
    pub left: SideState,
    pub right: SideState,
    pub water: Water,
    pub room: Room,
    pub frank: Frank,
    pub base: BaseState,
    pub speaker: crate::speaker::SpeakerState,
    /// When the hub first heard from the Base and its speaker. An accessory
    /// seen once belongs to this bed, even while it is disconnected.
    pub accessories: crate::accessories::Seen,
}

/// The adjustable Base, in the Eight Sleep app's units (head 0-45, feet
/// 0-20), from its position reports (`crate::base`).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BaseState {
    /// A report arrived in the last 35 s. Null before the first.
    pub connected: Option<bool>,
    pub head: Option<f64>,
    pub feet: Option<f64>,
    /// Where it is going: the last move the hub sent, or where it stopped.
    pub target_head: Option<f64>,
    pub target_feet: Option<f64>,
    pub is_moving: Option<bool>,
    pub max_head: f64,
    pub max_feet: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SideState {
    /// The side is heating or cooling. From `frzTherm.enabled`.
    pub is_on: Option<bool>,
    /// The set point as a level, -100 to 100. Control mode: frank's
    /// `tgHeatLevel`. Shadow mode: derived from `target_c` (provisional
    /// calibration, rounded to steps of 10, only while on).
    pub target_level: Option<i32>,
    /// Where the bed is now, as a level. Control mode: frank's `heatLevel`.
    /// Shadow mode: derived from `water_c`.
    pub current_level: Option<i32>,
    /// Seconds until frank switches the side off. Control mode only.
    pub seconds_remaining: Option<u32>,
    /// `frzTherm.target`, °C. Reads 27.0 while off.
    pub target_c: Option<f64>,
    /// `frzTemp`, the water loop, °C.
    pub water_c: Option<f64>,
    /// `frzTherm.power`: + heating, − cooling, about ±0.8 at full drive.
    pub power: Option<f64>,
    /// `bedTemp` surface sensors, °C.
    pub bed_c: BedTemps,
    /// `capSense` raw readings. Not yet calibrated to in-bed / out-of-bed.
    pub presence: Presence,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BedTemps {
    pub side: Option<f64>,
    pub out: Option<f64>,
    pub center: Option<f64>,
    pub inner: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Presence {
    pub out: Option<f64>,
    pub center: Option<f64>,
    pub inner: Option<f64>,
    pub status: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Water {
    pub has_water: Option<bool>,
    pub is_priming: Option<bool>,
    pub needs_priming: Option<bool>,
    /// Tank level, 0 to 1, when the sensor reports it as valid.
    pub level: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Room {
    /// `bedTemp.amb`, °C.
    pub ambient_c: Option<f64>,
    /// `bedTemp.hu`, percent.
    pub humidity_pct: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Frank {
    /// `frank`'s thermal subsystem reports up in its heartbeat.
    pub up: Option<bool>,
    /// Control mode: frank is connected to the hub's `dac.sock`.
    pub connected: Option<bool>,
    /// Control mode: the hub light's brightness from frank's settings (`lb`).
    pub led_brightness: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Meta {
    /// Connected to the hub's NATS server.
    pub nats_connected: bool,
    /// Unix ms of the last message of any kind.
    pub last_message_ms: Option<u64>,
    /// Unix ms of `frank`'s last heartbeat. More than a few seconds old means
    /// `frank` is down.
    pub frank_heartbeat_ms: Option<u64>,
    /// Unix ms of the last change to anything outside `meta`.
    pub changed_ms: Option<u64>,
}

/// The NATS subjects the state is built from. Piezo and pressure arrays are
/// left out: they are large and not needed to show the bed.
pub const SUBJECTS: &[&str] = &[
    "rawmem.frz.therm",
    "rawmem.frz.temp",
    "rawmem.frz.water",
    "rawmem.sens.bedtemp",
    "rawmem.sens.capsense",
    "device.heartbeat.frank",
];

fn centi(n: Option<Number>) -> Option<f64> {
    n.map(|n| round2(n.as_f64() / 100.0))
}

fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

fn flag(n: Option<i64>) -> Option<bool> {
    n.map(|n| n != 0)
}

impl HubState {
    #[must_use]
    pub fn new(name: String, mode: Mode) -> Self {
        HubState {
            hub: HubInfo {
                name,
                version: crate::update::VERSION.to_owned(),
                mode,
            },
            limits: Limits {
                min_level: -100,
                max_level: 100,
            },
            live: Live {
                frank: Frank {
                    up: None,
                    connected: (mode == Mode::Control).then_some(false),
                    led_brightness: None,
                },
                base: BaseState {
                    max_head: crate::base::MAX_HEAD,
                    max_feet: crate::base::MAX_FEET,
                    ..BaseState::default()
                },
                ..Live::default()
            },
            schedule: crate::schedule::View::default(),
            presence: crate::occupancy::View::default(),
            meta: Meta::default(),
            frank_settings: None,
            taps: Vec::new(),
            dismissals: Vec::new(),
            last_status_ms: 0,
            tap_detector: crate::taps::TapDetector::default(),
            accessories: crate::accessories::Accessories::default(),
        }
    }

    /// Loads the accessories seen before, from `DIR/accessories.json`, and
    /// keeps the file current from now on.
    #[must_use]
    pub fn with_accessories(mut self, dir: &std::path::Path) -> Self {
        let (accessories, seen) = crate::accessories::Accessories::load(dir);
        self.accessories = accessories;
        self.live.accessories = seen;
        self
    }

    /// Shows the scheduler's profiles and Cool fast. Returns whether they changed.
    pub fn set_schedule(&mut self, view: crate::schedule::View, now_ms: u64) -> bool {
        if self.schedule == view {
            return false;
        }
        self.schedule = view;
        self.meta.changed_ms = Some(now_ms);
        true
    }

    fn control(&self) -> bool {
        self.hub.mode == Mode::Control
    }

    /// Applies a `DEVICE_STATUS` reply from frank (control mode).
    pub fn apply_status(&mut self, st: &DeviceStatus, now_ms: u64) -> bool {
        let before = self.live.clone();
        for (side, s) in [(&mut self.live.left, &st.left), (&mut self.live.right, &st.right)] {
            side.is_on = s.is_on();
            side.target_level = s.target_level;
            side.current_level = s.current_level;
            side.seconds_remaining = s.seconds_remaining;
        }
        if st.priming.is_some() {
            self.live.water.is_priming = st.priming;
        }
        if st.water_level.is_some() {
            self.live.water.has_water = st.water_level;
        }
        if let Some(settings) = &st.settings {
            self.live.frank.led_brightness = settings.led_brightness;
            self.frank_settings = Some(settings.clone());
        }
        self.live.frank.connected = Some(true);
        let dismissed = self.tap_detector.dismissals(st);
        let taps = self.tap_detector.read(st);
        let previous_ms = std::mem::replace(&mut self.last_status_ms, now_ms);
        for &side in &dismissed {
            self.dismissals.push(crate::dismissal::Dismissal {
                side,
                counted: taps.iter().filter(|t| t.side == side).map(|t| t.gesture).max(),
                previous_ms,
                observed_ms: now_ms,
            });
        }
        for tap in taps {
            // The same gesture as the dismissal, should frank count it both ways.
            if dismissed.contains(&tap.side) {
                continue;
            }
            eprintln!("bedussi-hub: {:?} tap on the {} side", tap.gesture, tap.side);
            self.taps.push(tap);
        }
        self.finish(before, now_ms)
    }

    pub fn set_base_connected(&mut self, connected: bool) -> bool {
        let before = self.live.clone();
        self.live.base.connected = Some(connected);
        self.finish(before, crate::now_ms())
    }

    /// A position report from the Base. Stopped, the targets follow the
    /// position, so moves made from the Eight Sleep app show too.
    pub fn set_base_position(&mut self, p: &base_proto::Position) -> bool {
        use base_proto::Axis;
        let before = self.live.clone();
        let b = &mut self.live.base;
        b.connected = Some(true);
        b.head = Some(crate::base::degrees(Axis::Head, p.head));
        b.feet = Some(crate::base::degrees(Axis::Feet, p.feet));
        let moving = p.flags != 0;
        b.is_moving = Some(moving);
        if !moving {
            b.target_head = b.head;
            b.target_feet = b.feet;
        }
        self.finish(before, crate::now_ms())
    }

    pub fn set_speaker(&mut self, view: crate::speaker::SpeakerState) -> bool {
        let before = self.live.clone();
        self.live.speaker = view;
        self.finish(before, crate::now_ms())
    }

    pub fn set_base_target(&mut self, head: f64, feet: f64) -> bool {
        let before = self.live.clone();
        self.live.base.target_head = Some(head);
        self.live.base.target_feet = Some(feet);
        self.live.base.is_moving = Some(true);
        self.finish(before, crate::now_ms())
    }

    pub fn set_frank_connected(&mut self, connected: bool) -> bool {
        let before = self.live.clone();
        if !connected {
            self.tap_detector.forget();
            self.taps.clear();
            self.dismissals.clear();
        }
        self.live.frank.connected = Some(connected);
        self.finish(before, crate::now_ms())
    }

    fn finish(&mut self, before: Live, now_ms: u64) -> bool {
        let base = self.live.base.connected == Some(true);
        let speaker = self.live.speaker.connected == Some(true);
        self.accessories.mark(&mut self.live.accessories, base, speaker, now_ms);
        let changed = self.live != before;
        if changed {
            self.meta.changed_ms = Some(now_ms);
        }
        changed
    }

    /// Applies one NATS message. Returns whether `live` changed.
    pub fn apply(&mut self, subject: &str, payload: &[u8], now_ms: u64) -> bool {
        self.meta.last_message_ms = Some(now_ms);
        let before = self.live.clone();
        if subject.starts_with("device.heartbeat.frank") {
            self.meta.frank_heartbeat_ms = Some(now_ms);
            if let Ok(v) = serde_json::from_slice::<serde_json::Value>(payload) {
                self.live.frank.up = v["subsystems"]["frozen"]["up"].as_bool();
            }
        } else if let Ok(rec) = decode_record(payload) {
            self.apply_record(rec.kind);
        }
        self.finish(before, now_ms)
    }

    fn apply_record(&mut self, kind: RecordKind) {
        let shadow = !self.control();
        let l = &mut self.live;
        match kind {
            RecordKind::FrzTherm(t) => {
                for (side, s) in [(&mut l.left, t.left), (&mut l.right, t.right)] {
                    let Some(s) = s else { continue };
                    side.target_c = s.target.map(|n| round2(n.as_f64()));
                    side.power = s.power.map(|n| round2(n.as_f64()));
                    if shadow {
                        side.is_on = s.enabled;
                        side.target_level = match (s.enabled, side.target_c) {
                            (Some(true), Some(c)) => Some(level::step_level(c)),
                            _ => None,
                        };
                    }
                }
            }
            RecordKind::FrzTemp(t) => {
                for (side, c) in [(&mut l.left, centi(t.left)), (&mut l.right, centi(t.right))] {
                    side.water_c = c;
                    if shadow {
                        side.current_level = c.map(level::level);
                    }
                }
            }
            RecordKind::FrzWater(w) => {
                l.water.has_water = flag(w.has_water);
                l.water.is_priming = flag(w.is_priming);
                l.water.needs_priming = flag(w.needs_priming);
                l.water.level = match flag(w.cap_valid) {
                    Some(true) => w.cap_level.map(|n| round2(n.as_f64())),
                    _ => None,
                };
            }
            RecordKind::BedTemp(b) => {
                l.room.ambient_c = centi(b.amb);
                l.room.humidity_pct = centi(b.hu);
                for (side, s) in [(&mut l.left, b.left), (&mut l.right, b.right)] {
                    let Some(s) = s else { continue };
                    side.bed_c = BedTemps {
                        side: centi(s.side.map(Number::from)),
                        out: centi(s.out),
                        center: centi(s.cen),
                        inner: centi(s.in_),
                    };
                }
            }
            RecordKind::CapSense(c) => {
                for (side, s) in [(&mut l.left, c.left), (&mut l.right, c.right)] {
                    let Some(s) = s else { continue };
                    side.presence = Presence {
                        out: s.out.map(Number::as_f64),
                        center: s.cen.map(Number::as_f64),
                        inner: s.in_.map(Number::as_f64),
                        status: s.status,
                    };
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Real message bodies from a Pod 4 hub, 2026-12-08.
    const THERM_LEFT_ON: &str = "bf64747970656866727a546865726d6274731a6b18c80e6776657273696f6e01646c656674a466746172676574fa41d970a465706f776572fa3ee6fb826576616c6964f567656e61626c6564f5657269676874a466746172676574fa41d8000065706f776572fa000000006576616c6964f567656e61626c6564f4ff";
    const FRZ_TEMP: &str = "bf64747970656766727a54656d706274731a6b18c6fb646c6566741908d06572696768741908c363616d621908aa6268731908c3ff";
    const FRZ_WATER: &str = "bf64747970656866727a57617465726776657273696f6e016274731a6b18c6f66969735072696d696e6700686861735761746572016863617056616c696401686361704c6576656cfa3f50d2e06c6e656564735072696d696e6700ff";
    const BED_TEMP: &str = "bf64747970656762656454656d706274731a6b18c6f563616d621909b2636d6375190d6e626875191224646c656674a46473696465190a06636f75741909e56363656e190a0a62696e1909f5657269676874a46473696465190994636f75741909596363656e19097b62696e1909a2ff";
    const CAP_SENSE: &str = "bf64747970656863617053656e73656274731a6b18c6f2646c656674a4636f75741903d36363656e1904ce62696e1905e26673746174757364676f6f64657269676874a4636f757419046c6363656e1905b762696e1905ce6673746174757364676f6f64ff";
    const HEARTBEAT: &[u8] = br#"{"subsystems":{"frozen":{"up":true}},"ts":1796785907317,"v":1}"#;

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    fn fed() -> HubState {
        let mut s = HubState::new("eight-pod".into(), Mode::Shadow);
        s.apply("rawmem.frz.therm", &unhex(THERM_LEFT_ON), 1);
        s.apply("rawmem.frz.temp", &unhex(FRZ_TEMP), 2);
        s.apply("rawmem.frz.water", &unhex(FRZ_WATER), 3);
        s.apply("rawmem.sens.bedtemp", &unhex(BED_TEMP), 4);
        s.apply("rawmem.sens.capsense", &unhex(CAP_SENSE), 5);
        s.apply("device.heartbeat.frank", HEARTBEAT, 6);
        s
    }

    #[test]
    fn builds_state_from_real_messages() {
        let s = fed();
        let l = &s.live.left;
        assert_eq!(l.is_on, Some(true));
        assert_eq!(l.target_c, Some(27.18));
        assert_eq!(l.target_level, Some(0));
        assert_eq!(l.power, Some(0.45));
        assert_eq!(l.water_c, Some(22.56));
        assert_eq!(l.current_level, Some(level::level(22.56)));
        assert_eq!(l.bed_c.side, Some(25.66));
        assert_eq!(l.bed_c.out, Some(25.33));
        assert_eq!(l.presence.out, Some(979.0));
        assert_eq!(l.presence.status.as_deref(), Some("good"));
        let r = &s.live.right;
        assert_eq!(r.is_on, Some(false));
        assert_eq!(r.target_level, None);
        assert_eq!(r.water_c, Some(22.43));
        assert_eq!(s.live.water.has_water, Some(true));
        assert_eq!(s.live.water.is_priming, Some(false));
        assert_eq!(s.live.water.level, Some(0.82));
        assert_eq!(s.live.room.ambient_c, Some(24.82));
        assert_eq!(s.live.room.humidity_pct, Some(46.44));
        assert_eq!(s.live.frank.up, Some(true));
        assert_eq!(s.meta.frank_heartbeat_ms, Some(6));
        assert_eq!(s.meta.last_message_ms, Some(6));
    }

    #[test]
    fn only_real_changes_count() {
        let mut s = fed();
        assert!(!s.apply("rawmem.frz.temp", &unhex(FRZ_TEMP), 10));
        assert!(!s.apply("device.heartbeat.frank", HEARTBEAT, 11));
        assert_eq!(s.meta.changed_ms, Some(6));
        assert!(!s.apply("rawmem.frz.therm", b"not cbor", 12));
        assert!(s.apply(
            "device.heartbeat.frank",
            br#"{"subsystems":{"frozen":{"up":false}}}"#,
            13
        ));
        assert_eq!(s.meta.changed_ms, Some(13));
    }

    const STATUS_LEFT_ON: &[u8] = include_bytes!("../../frank-proto/tests/fixtures/pod4-status-left-on.txt");

    #[test]
    fn control_mode_takes_sides_from_frank() {
        let mut s = HubState::new("eight-pod".into(), Mode::Control);
        assert_eq!(s.live.frank.connected, Some(false));
        let st = DeviceStatus::parse(STATUS_LEFT_ON.strip_suffix(b"\n\n").unwrap()).unwrap();
        assert!(s.apply_status(&st, 10));
        // NATS no longer decides on/off or levels, only temperatures.
        s.apply("rawmem.frz.therm", &unhex(THERM_LEFT_ON), 11);
        s.apply("rawmem.frz.temp", &unhex(FRZ_TEMP), 12);
        let l = &s.live.left;
        assert_eq!((l.is_on, l.target_level, l.current_level), (Some(true), Some(-20), Some(-41)));
        assert_eq!(l.seconds_remaining, Some(596));
        assert_eq!(l.target_c, Some(27.18));
        assert_eq!(l.water_c, Some(22.56));
        assert_eq!(s.live.right.is_on, Some(false));
        assert_eq!(s.live.frank.connected, Some(true));
        assert!(!s.apply_status(&st, 13));
        assert!(s.set_frank_connected(false));
    }

    #[test]
    fn frank_status_taps_reach_the_queue() {
        use frank_proto::TapCounts;
        use frank_proto::fake::FakeState;
        let mut fake = FakeState { double_tap: Some(TapCounts { left: 4, right: 2 }), ..FakeState::default() };
        let mut s = HubState::new("eight-pod".into(), Mode::Control);
        s.apply_status(&fake.status(), 1);
        assert!(s.taps.is_empty(), "first reading is a baseline");
        fake.double_tap = Some(TapCounts { left: 5, right: 2 });
        s.apply_status(&fake.status(), 2);
        assert_eq!(s.taps.len(), 1);
        assert_eq!(s.taps[0].side, frank_proto::Side::Left);
        // frank restarts: counters start again from zero.
        s.taps.clear();
        s.set_frank_connected(false);
        fake.double_tap = Some(TapCounts { left: 0, right: 0 });
        s.apply_status(&fake.status(), 3);
        fake.double_tap = Some(TapCounts { left: 0, right: 1 });
        s.apply_status(&fake.status(), 4);
        assert_eq!(s.taps.len(), 1);
        assert_eq!(s.taps[0].side, frank_proto::Side::Right);
    }

    #[test]
    fn json_shape() {
        let v = serde_json::to_value(fed()).unwrap();
        assert_eq!(v["hub"]["mode"], "shadow");
        assert_eq!(v["limits"]["minLevel"], -100);
        assert!(v["frank"]["connected"].is_null());
        assert_eq!(v["left"]["isOn"], true);
        assert_eq!(v["left"]["targetLevel"], 0);
        assert_eq!(v["left"]["bedC"]["center"], 25.7);
        assert_eq!(v["water"]["hasWater"], true);
        assert_eq!(v["room"]["humidityPct"], 46.44);
        assert_eq!(v["meta"]["natsConnected"], false);
        assert!(v["right"]["targetLevel"].is_null());
    }
    #[test]
    fn a_dismissal_takes_the_gesture_counted_with_it() {
        use frank_proto::{Side, TapCounts};
        use crate::taps::{Gesture, Tap};
        let st = |dismiss: (i64, i64), double: (i64, i64), triple: (i64, i64)| {
            let c = |(left, right)| Some(TapCounts { left, right });
            DeviceStatus { dismiss_alarm: c(dismiss), double_tap: c(double), triple_tap: c(triple), ..DeviceStatus::default() }
        };
        let mut s = HubState::new("eight-pod".into(), Mode::Control);
        s.apply_status(&st((0, 0), (0, 0), (0, 0)), 1);
        let resolve = |s: &mut HubState| {
            s.dismissals.drain(..).map(|d| d.resolve_with(|_, _| None)).collect::<Vec<_>>()
        };
        // Without a journal entry or a counter, keep the double-tap fallback.
        s.apply_status(&st((1, 0), (0, 0), (0, 0)), 2);
        assert_eq!(resolve(&mut s), [Tap { side: Side::Left, gesture: Gesture::Double }]);
        // With a triple counted on its side, a triple; that tap is not run again.
        s.apply_status(&st((2, 0), (0, 0), (1, 0)), 3);
        assert_eq!(resolve(&mut s), [Tap { side: Side::Left, gesture: Gesture::Triple }]);
        assert!(s.taps.is_empty());
        // A tap on the other side is its own.
        s.apply_status(&st((2, 1), (1, 0), (1, 0)), 4);
        assert_eq!(resolve(&mut s), [Tap { side: Side::Right, gesture: Gesture::Double }]);
        assert_eq!(s.taps, [Tap { side: Side::Left, gesture: Gesture::Double }]);
    }

}
