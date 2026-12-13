//! Home Assistant MQTT discovery: which entities the hub shows, what their
//! state topics carry, and what a command on their `set` topic does.
//!
//! Pure functions of the hub's state, so tests need no broker. The list is in
//! `docs/HOME-ASSISTANT.md`.

use std::collections::BTreeMap;

use presence::detect::State as Presence;
use serde_json::{Value, json};

use crate::control::Zone;
use crate::state::HubState;

/// What HA shows for "no value": both sensors and binary sensors read it as
/// unknown.
const NONE: &str = "None";

/// What the bridge reads each tick.
pub struct Snapshot {
    pub state: HubState,
    /// Per side, left then right, Unix ms (`Scheduler::next_alarms`).
    pub next_alarms: [Option<i64>; 2],
}

/// What a command on an entity's `set` topic does.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Level(Zone),
    Power(Zone),
    BaseHead,
    BaseFeet,
    BasePreset { head: f64, feet: f64 },
    Volume,
    Sound,
    StopAlarm,
    SnoozeAlarm,
    /// Pause (`away` false) or Away for the profile with this id.
    ProfileFlag { id: String, away: bool },
}

/// One HA entity.
pub struct Entity {
    pub component: &'static str,
    /// Unique within the hub; also the topic segment.
    pub object: String,
    /// The discovery config, without the parts every entity shares.
    pub config: Value,
    pub action: Option<Action>,
}

/// Topics for one hub: `base` is `bedussi/<node>`.
pub struct Topics {
    pub node: String,
    pub base: String,
    pub prefix: String,
}

impl Topics {
    #[must_use]
    pub fn new(node: &str, prefix: &str) -> Topics {
        Topics { node: node.to_owned(), base: format!("bedussi/{node}"), prefix: prefix.to_owned() }
    }
    #[must_use]
    pub fn availability(&self) -> String {
        format!("{}/availability", self.base)
    }
    #[must_use]
    pub fn state(&self, object: &str) -> String {
        format!("{}/{object}", self.base)
    }
    #[must_use]
    pub fn set(&self, object: &str) -> String {
        format!("{}/{object}/set", self.base)
    }
    /// The filter every command matches.
    #[must_use]
    pub fn set_filter(&self) -> String {
        format!("{}/+/set", self.base)
    }
    /// HA's birth and last will (`online` / `offline`).
    #[must_use]
    pub fn ha_status(&self) -> String {
        format!("{}/status", self.prefix)
    }
    #[must_use]
    pub fn config(&self, component: &str, object: &str) -> String {
        format!("{}/{component}/{}/{object}/config", self.prefix, self.node)
    }
    /// The object a `set` topic is for.
    #[must_use]
    pub fn object_of<'a>(&self, topic: &'a str) -> Option<&'a str> {
        topic.strip_prefix(&self.base)?.strip_prefix('/')?.strip_suffix("/set").filter(|o| !o.contains('/'))
    }
}

/// An id made safe for topics and HA object ids.
#[must_use]
pub fn slug(id: &str) -> String {
    id.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
        .collect()
}

fn side_name(side: &str) -> &'static str {
    if side == "left" { "Left" } else { "Right" }
}

/// What the entity list depends on beyond the fixed entities. Discovery is
/// rebuilt only when this changes.
#[must_use]
pub fn entities_key(s: &Snapshot) -> String {
    use std::fmt::Write as _;
    let st = &s.state;
    let mut k = st.hub.name.clone();
    for p in &st.schedule.profiles {
        let _ = write!(k, "|p{}:{}", p.id, p.name);
    }
    for p in &st.schedule.presets {
        let _ = write!(k, "|b{}:{}:{}:{}", p.id, p.name, p.head, p.feet);
    }
    for x in &st.live.speaker.soundscapes {
        let _ = write!(k, "|s{}:{}", x.id, x.name);
    }
    k
}

/// Every entity for this state: fixed ones plus one switch pair per profile
/// and one button per Base preset.
#[must_use]
pub fn entities(s: &Snapshot) -> Vec<Entity> {
    let mut out = Vec::new();
    let mut add = |component: &'static str, object: String, config: Value, action: Option<Action>| {
        out.push(Entity { component, object, config, action });
    };
    for (side, zone) in [("left", Zone::Left), ("right", Zone::Right)] {
        let dev = side;
        add(
            "number",
            format!("{side}_level"),
            json!({"name": "Temperature level", "dev": dev, "min": -100, "max": 100, "step": 1, "mode": "slider", "icon": "mdi:thermometer"}),
            Some(Action::Level(zone)),
        );
        add("switch", format!("{side}_power"), json!({"name": "Power", "dev": dev, "icon": "mdi:power"}), Some(Action::Power(zone)));
        add(
            "sensor",
            format!("{side}_current_level"),
            json!({"name": "Current level", "dev": dev, "state_class": "measurement", "icon": "mdi:thermometer-lines"}),
            None,
        );
        add("sensor", format!("{side}_water_temp"), temperature("Water temperature", dev), None);
        add("sensor", format!("{side}_bed_temp"), temperature("Bed temperature", dev), None);
        add(
            "sensor",
            format!("{side}_presence"),
            json!({"name": "Presence", "dev": dev, "device_class": "enum", "options": ["in", "out", "unknown"], "icon": "mdi:bed"}),
            None,
        );
        add("binary_sensor", format!("{side}_occupancy"), json!({"name": "Occupied", "dev": dev, "device_class": "occupancy"}), None);
        add(
            "binary_sensor",
            format!("{side}_calibration_stale"),
            json!({"name": "Presence calibration stale", "dev": dev, "device_class": "problem", "entity_category": "diagnostic"}),
            None,
        );
        add("sensor", format!("{side}_next_alarm"), json!({"name": "Next alarm", "dev": dev, "device_class": "timestamp", "icon": "mdi:alarm"}), None);
        add("binary_sensor", format!("{side}_alarm_ringing"), json!({"name": "Alarm ringing", "dev": dev, "icon": "mdi:alarm-bell"}), None);
    }
    add("sensor", "room_temp".into(), temperature("Room temperature", "hub"), None);
    add(
        "sensor",
        "room_humidity".into(),
        json!({"name": "Room humidity", "dev": "hub", "device_class": "humidity", "unit_of_measurement": "%", "state_class": "measurement"}),
        None,
    );
    add("binary_sensor", "water_empty".into(), json!({"name": "Water tank", "dev": "hub", "device_class": "problem"}), None);
    add("binary_sensor", "priming".into(), json!({"name": "Priming", "dev": "hub", "device_class": "running"}), None);
    add("sensor", "mode".into(), json!({"name": "Mode", "dev": "hub", "entity_category": "diagnostic", "icon": "mdi:cog"}), None);
    add(
        "sensor",
        "last_error".into(),
        json!({"name": "Last command error", "dev": "hub", "entity_category": "diagnostic", "icon": "mdi:alert-circle-outline"}),
        None,
    );
    add("button", "stop_alarm".into(), json!({"name": "Stop alarm", "dev": "hub", "icon": "mdi:alarm-off"}), Some(Action::StopAlarm));
    add("button", "snooze_alarm".into(), json!({"name": "Snooze alarm", "dev": "hub", "icon": "mdi:alarm-snooze"}), Some(Action::SnoozeAlarm));

    add(
        "number",
        "base_head".into(),
        json!({"name": "Head", "dev": "base", "min": 0, "max": crate::base::MAX_HEAD, "step": 1, "mode": "slider", "icon": "mdi:angle-acute"}),
        Some(Action::BaseHead),
    );
    add(
        "number",
        "base_feet".into(),
        json!({"name": "Feet", "dev": "base", "min": 0, "max": crate::base::MAX_FEET, "step": 1, "mode": "slider", "icon": "mdi:angle-acute"}),
        Some(Action::BaseFeet),
    );
    add("binary_sensor", "base_moving".into(), json!({"name": "Moving", "dev": "base", "device_class": "moving"}), None);
    for p in &s.state.schedule.presets {
        add(
            "button",
            format!("base_preset_{}", slug(&p.id)),
            json!({"name": format!("Preset {}", p.name.trim()), "dev": "base", "icon": "mdi:bed-king-outline"}),
            Some(Action::BasePreset { head: p.head, feet: p.feet }),
        );
    }

    add(
        "number",
        "speaker_volume".into(),
        json!({"name": "Volume", "dev": "speaker", "min": 0, "max": 100, "step": 1, "mode": "slider", "icon": "mdi:volume-high"}),
        Some(Action::Volume),
    );
    let mut options = vec!["Off".to_owned()];
    options.extend(s.state.live.speaker.soundscapes.iter().map(|x| x.name.clone()));
    add("select", "speaker_sound".into(), json!({"name": "Sound", "dev": "speaker", "options": options, "icon": "mdi:music"}), Some(Action::Sound));

    for p in &s.state.schedule.profiles {
        let id = slug(&p.id);
        let name = p.name.trim();
        add(
            "switch",
            format!("profile_{id}_paused"),
            json!({"name": format!("{name} paused"), "dev": "profiles", "icon": "mdi:pause-circle-outline"}),
            Some(Action::ProfileFlag { id: p.id.clone(), away: false }),
        );
        add(
            "switch",
            format!("profile_{id}_away"),
            json!({"name": format!("{name} away"), "dev": "profiles", "icon": "mdi:airplane"}),
            Some(Action::ProfileFlag { id: p.id.clone(), away: true }),
        );
    }
    out
}

fn temperature(name: &str, dev: &str) -> Value {
    json!({"name": name, "dev": dev, "device_class": "temperature", "unit_of_measurement": "°C", "state_class": "measurement", "suggested_display_precision": 1})
}

/// The HA device an entity belongs to.
fn device(t: &Topics, dev: &str, hub_name: &str, version: &str) -> Value {
    let (id, name) = match dev {
        "left" | "right" => (format!("{}_{dev}", t.node), format!("Bedussi {} side", side_name(dev).to_lowercase())),
        "base" => (format!("{}_base", t.node), "Bedussi Base".to_owned()),
        "speaker" => (format!("{}_speaker", t.node), "Bedussi speaker".to_owned()),
        "profiles" => (format!("{}_profiles", t.node), "Bedussi profiles".to_owned()),
        _ => (t.node.clone(), "Bedussi".to_owned()),
    };
    let mut d = json!({"identifiers": [id], "name": name, "manufacturer": "Bedussi", "model": "Pod hub", "sw_version": version});
    if id == t.node {
        d["hw_version"] = json!(hub_name);
    } else {
        d["via_device"] = json!(t.node);
    }
    d
}

/// The full discovery message for `e`, by config topic.
#[must_use]
pub fn discovery(t: &Topics, e: &Entity, hub_name: &str, version: &str) -> (String, String) {
    let mut c = e.config.clone();
    let dev = c.as_object_mut().and_then(|m| m.remove("dev")).and_then(|d| d.as_str().map(str::to_owned)).unwrap_or_default();
    c["unique_id"] = json!(format!("{}_{}", t.node, e.object));
    // HA 2025.10 replaced `object_id` with `default_entity_id`; older
    // versions only know the first. Both give `<component>.bedussi_<object>`.
    c["object_id"] = json!(format!("bedussi_{}", e.object));
    c["default_entity_id"] = json!(format!("{}.bedussi_{}", e.component, e.object));
    c["state_topic"] = json!(t.state(&e.object));
    c["availability_topic"] = json!(t.availability());
    c["device"] = device(t, &dev, hub_name, version);
    c["origin"] = json!({"name": "Bedussi", "sw_version": version, "support_url": "https://github.com/jasoncronje/bedussi"});
    if e.action.is_some() {
        c["command_topic"] = json!(t.set(&e.object));
    }
    if e.component == "button" {
        // A button has no state.
        if let Some(m) = c.as_object_mut() {
            m.remove("state_topic");
        }
    }
    (t.config(e.component, &e.object), c.to_string())
}

fn num(v: Option<f64>, decimals: i32) -> String {
    v.filter(|v| v.is_finite()).map_or_else(|| NONE.to_owned(), |v| {
        let f = 10f64.powi(decimals);
        let r = (v * f).round() / f;
        if decimals == 0 { format!("{r:.0}") } else { format!("{r}") }
    })
}

fn int(v: Option<i32>) -> String {
    v.map_or_else(|| NONE.to_owned(), |v| v.to_string())
}

fn on_off(v: Option<bool>) -> String {
    v.map_or_else(|| NONE.to_owned(), |b| if b { "ON" } else { "OFF" }.to_owned())
}

fn timestamp(ms: Option<i64>) -> String {
    ms.and_then(|ms| jiff::Timestamp::from_millisecond(ms).ok())
        .map_or_else(|| NONE.to_owned(), |t| t.to_string())
}

/// Every entity's state, by object. `last_error` is the bridge's own.
#[must_use]
pub fn states(s: &Snapshot, now_ms: i64, last_error: Option<&str>) -> BTreeMap<String, String> {
    let st = &s.state;
    let mut out = BTreeMap::new();
    let mut put = |k: String, v: String| {
        out.insert(k, v);
    };
    for (i, (side, live, p)) in [("left", &st.live.left, &st.presence.left), ("right", &st.live.right, &st.presence.right)]
        .into_iter()
        .enumerate()
    {
        put(format!("{side}_level"), int(live.target_level));
        put(format!("{side}_power"), on_off(live.is_on));
        put(format!("{side}_current_level"), int(live.current_level));
        put(format!("{side}_water_temp"), num(live.water_c, 1));
        put(format!("{side}_bed_temp"), num(live.bed_c.side, 1));
        let (word, occupied) = match p.state {
            Presence::In => ("in", Some(true)),
            Presence::Out => ("out", Some(false)),
            Presence::Unknown => ("unknown", None),
        };
        put(format!("{side}_presence"), word.to_owned());
        put(format!("{side}_occupancy"), on_off(occupied));
        put(format!("{side}_calibration_stale"), on_off(Some(p.calibration.as_ref().is_some_and(|c| c.stale))));
        put(format!("{side}_next_alarm"), timestamp(s.next_alarms[i]));
        let ringing = st.schedule.alarm_ringing_until_ms[i].is_some_and(|until| now_ms < until);
        put(format!("{side}_alarm_ringing"), on_off(Some(ringing)));
    }
    put("room_temp".into(), num(st.live.room.ambient_c, 1));
    put("room_humidity".into(), num(st.live.room.humidity_pct, 0));
    put("water_empty".into(), on_off(st.live.water.has_water.map(|w| !w)));
    put("priming".into(), on_off(st.live.water.is_priming));
    put("mode".into(), serde_json::to_value(st.hub.mode).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default());
    put("last_error".into(), last_error.unwrap_or(NONE).to_owned());
    let b = &st.live.base;
    put("base_head".into(), num(b.target_head.or(b.head), 0));
    put("base_feet".into(), num(b.target_feet.or(b.feet), 0));
    put("base_moving".into(), on_off(b.is_moving));
    let sp = &st.live.speaker;
    put("speaker_volume".into(), sp.volume.to_string());
    let sound = sp
        .playing_id
        .as_ref()
        .and_then(|id| sp.soundscapes.iter().find(|x| &x.id == id))
        .map_or_else(|| "Off".to_owned(), |x| x.name.clone());
    put("speaker_sound".into(), sound);
    for p in &st.schedule.profiles {
        let id = slug(&p.id);
        put(format!("profile_{id}_paused"), on_off(Some(p.is_paused)));
        put(format!("profile_{id}_away"), on_off(Some(p.is_away)));
    }
    out
}

/// The API commands for `payload` on an entity with `action`, as
/// `POST /v1/commands` takes them. Err for a payload that makes no sense.
pub fn command(action: &Action, payload: &str, s: &Snapshot, now_ms: i64) -> Result<Vec<Value>, String> {
    let p = payload.trim();
    let number = || p.parse::<f64>().ok().filter(|v| v.is_finite()).ok_or_else(|| format!("expected a number, got {p:?}"));
    let switch = || match p {
        "ON" => Ok(true),
        "OFF" => Ok(false),
        _ => Err(format!("expected ON or OFF, got {p:?}")),
    };
    #[allow(clippy::cast_possible_truncation)]
    let round = |v: f64| v.round() as i32;
    let base = &s.state.live.base;
    if *action == Action::SnoozeAlarm {
        // Every alarm ringing now; the app snoozes one at a time.
        let ringing: Vec<Value> = s
            .state
            .schedule
            .alarms
            .iter()
            .filter(|a| a.ringing_until_ms.is_some_and(|until| now_ms < until))
            .map(|a| json!({"type": "snoozeAlarm", "alarmId": a.id}))
            .collect();
        if ringing.is_empty() {
            return Err("no alarm is ringing".into());
        }
        return Ok(ringing);
    }
    Ok(vec![match action {
        Action::Level(zone) => json!({"type": "setLevel", "zone": zone, "level": round(number()?)}),
        Action::Power(zone) => json!({"type": "setPower", "zone": zone, "isOn": switch()?}),
        Action::BaseHead => json!({"type": "moveBase", "head": number()?, "feet": base.target_feet.or(base.feet).unwrap_or(0.0)}),
        Action::BaseFeet => json!({"type": "moveBase", "head": base.target_head.or(base.head).unwrap_or(0.0), "feet": number()?}),
        Action::BasePreset { head, feet } => json!({"type": "moveBase", "head": head, "feet": feet}),
        Action::Volume => json!({"type": "setVolume", "volume": round(number()?)}),
        Action::Sound => {
            if p == "Off" {
                json!({"type": "stopSound"})
            } else {
                let id = s
                    .state
                    .live
                    .speaker
                    .soundscapes
                    .iter()
                    .find(|x| x.name == p)
                    .map(|x| x.id.clone())
                    .ok_or_else(|| format!("no sound called {p:?}"))?;
                json!({"type": "playSound", "id": id})
            }
        }
        Action::StopAlarm => json!({"type": "stopAlarm"}),
        Action::SnoozeAlarm => unreachable!("handled above"),
        Action::ProfileFlag { id, away } => {
            let on = switch()?;
            let mut profile = s
                .state
                .schedule
                .profiles
                .iter()
                .find(|p| &p.id == id)
                .cloned()
                .ok_or("that profile is gone")?;
            if *away {
                profile.is_away = on;
            } else {
                profile.is_paused = on;
            }
            json!({"type": "saveProfile", "profile": profile})
        }
    }])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Mode;

    fn snapshot() -> Snapshot {
        let mut state = HubState::new("pod".into(), Mode::Control);
        state.live.left.target_level = Some(-20);
        state.live.left.is_on = Some(true);
        state.live.left.water_c = Some(24.456);
        state.live.room.ambient_c = Some(21.04);
        state.live.water.has_water = Some(true);
        state.live.speaker.soundscapes = crate::speaker::soundscapes();
        state.schedule.profiles = vec![crate::schedule::tests::alex("left")];
        state.schedule.presets = vec![serde_json::from_value(json!({"id": "P-1", "name": "Sleep", "head": 10, "feet": 5})).unwrap()];
        state.schedule.alarm_ringing_until_ms = [Some(2_000), None];
        Snapshot { state, next_alarms: [Some(1_765_177_200_000), None] }
    }

    #[test]
    fn topics() {
        let t = Topics::new("bedussi_abc", "homeassistant");
        assert_eq!(t.config("switch", "left_power"), "homeassistant/switch/bedussi_abc/left_power/config");
        assert_eq!(t.object_of("bedussi/bedussi_abc/left_power/set"), Some("left_power"));
        assert_eq!(t.object_of("bedussi/bedussi_abc/a/b/set"), None);
        assert_eq!(t.object_of("bedussi/other/left_power/set"), None);
        assert_eq!(slug("4F1C-2D3E"), "4f1c_2d3e");
    }

    #[test]
    fn discovery_messages() {
        let s = snapshot();
        let t = Topics::new("bedussi_abc", "homeassistant");
        let es = entities(&s);
        let objects: Vec<&str> = es.iter().map(|e| e.object.as_str()).collect();
        for want in ["left_level", "right_presence", "left_occupancy", "base_preset_p_1", "profile_a1_paused", "profile_a1_away", "snooze_alarm"] {
            assert!(objects.contains(&want), "{want} missing");
        }
        let unique: std::collections::HashSet<_> = objects.iter().collect();
        assert_eq!(unique.len(), objects.len(), "duplicate objects");
        let level = es.iter().find(|e| e.object == "left_level").unwrap();
        let (topic, body) = discovery(&t, level, "pod", "1.0");
        assert_eq!(topic, "homeassistant/number/bedussi_abc/left_level/config");
        let v: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["command_topic"], "bedussi/bedussi_abc/left_level/set");
        assert_eq!(v["state_topic"], "bedussi/bedussi_abc/left_level");
        assert_eq!(v["availability_topic"], "bedussi/bedussi_abc/availability");
        assert_eq!(v["default_entity_id"], "number.bedussi_left_level");
        assert_eq!(v["device"]["identifiers"][0], "bedussi_abc_left");
        assert_eq!(v["device"]["via_device"], "bedussi_abc");
        assert!(v.get("dev").is_none());
        let button = es.iter().find(|e| e.object == "stop_alarm").unwrap();
        let v: Value = serde_json::from_str(&discovery(&t, button, "pod", "1.0").1).unwrap();
        assert!(v.get("state_topic").is_none());
        assert_eq!(v["device"]["identifiers"][0], "bedussi_abc");
    }

    #[test]
    fn state_payloads() {
        let s = snapshot();
        let st = states(&s, 1_000, None);
        assert_eq!(st["left_level"], "-20");
        assert_eq!(st["left_power"], "ON");
        assert_eq!(st["right_power"], "None");
        assert_eq!(st["left_water_temp"], "24.5");
        assert_eq!(st["room_temp"], "21");
        assert_eq!(st["left_presence"], "unknown");
        assert_eq!(st["left_occupancy"], "None");
        assert_eq!(st["left_calibration_stale"], "OFF");
        assert_eq!(st["left_next_alarm"], "2025-12-08T07:00:00Z");
        assert_eq!(st["right_next_alarm"], "None");
        assert_eq!(st["left_alarm_ringing"], "ON");
        assert_eq!(states(&s, 2_000, Some("x"))["left_alarm_ringing"], "OFF");
        assert_eq!(st["water_empty"], "OFF");
        assert_eq!(st["mode"], "control");
        assert_eq!(st["speaker_sound"], "Off");
        assert_eq!(st["profile_a1_paused"], "OFF");
        assert_eq!(st["last_error"], "None");
    }

    fn command1(a: &Action, p: &str, s: &Snapshot) -> Result<Value, String> {
        command(a, p, s, 1_000).map(|mut v| {
            assert_eq!(v.len(), 1);
            v.remove(0)
        })
    }

    #[test]
    fn snooze_every_ringing_alarm() {
        let mut s = snapshot();
        assert_eq!(command(&Action::SnoozeAlarm, "PRESS", &s, 1_000).unwrap_err(), "no alarm is ringing");
        let alarm = |id: &str, ringing: Option<i64>, snoozed: Option<i64>| crate::schedule::ActiveAlarm {
            profile_id: None,
            is_nap: false,
            id: id.into(),
            sides: vec!["left"],
            started_at_ms: ringing.map(|_| 0),
            ringing_until_ms: ringing,
            snoozed_until_ms: snoozed,
        };
        s.state.schedule.alarms = vec![alarm("W1", Some(5_000), None), alarm("W2", None, Some(9_000))];
        assert_eq!(command(&Action::SnoozeAlarm, "PRESS", &s, 1_000).unwrap(), [json!({"type":"snoozeAlarm","alarmId":"W1"})]);
    }

    #[test]
    fn commands() {
        let s = snapshot();
        assert_eq!(command1(&Action::Level(Zone::Left), "-35.4", &s).unwrap(), json!({"type":"setLevel","zone":"left","level":-35}));
        assert_eq!(command1(&Action::Power(Zone::Right), "OFF", &s).unwrap(), json!({"type":"setPower","zone":"right","isOn":false}));
        assert!(command1(&Action::Power(Zone::Right), "maybe", &s).is_err());
        assert!(command1(&Action::Level(Zone::Left), "warm", &s).is_err());
        assert_eq!(command1(&Action::BaseFeet, "12", &s).unwrap(), json!({"type":"moveBase","head":0.0,"feet":12.0}));
        let first = &s.state.live.speaker.soundscapes[0];
        assert_eq!(command1(&Action::Sound, &first.name, &s).unwrap(), json!({"type":"playSound","id":first.id}));
        assert_eq!(command1(&Action::Sound, "Off", &s).unwrap(), json!({"type":"stopSound"}));
        assert!(command1(&Action::Sound, "Jazz", &s).is_err());
        let c = command1(&Action::ProfileFlag { id: "A1".into(), away: true }, "ON", &s).unwrap();
        assert_eq!(c["type"], "saveProfile");
        assert_eq!(c["profile"]["isAway"], true);
        assert_eq!(c["profile"]["isPaused"], false);
        assert_eq!(c["profile"]["alarms"][0]["id"], "W1", "the whole profile goes back");
    }
}
