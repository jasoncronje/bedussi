//! Home Assistant over MQTT (PRD 5.15, `docs/HOME-ASSISTANT.md`).
//!
//! Off until the owner sets a broker through `PUT /v1/mqtt`. Then one thread
//! keeps a connection to the broker: it publishes HA discovery and the state
//! of each entity, and runs commands from HA's `set` topics through the same
//! path as the app's `POST /v1/commands`, with the same rules. A last will
//! marks the hub offline when the program stops, so HA can alert (PRD 5.10).
//!
//! The settings, password included, live in `mqtt.json` in the state
//! directory (on the card, mode 600). The password never leaves the hub:
//! not in the API, not in the logs.

pub mod client;
pub mod ha;

use std::collections::{BTreeMap, HashMap};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};

use crate::api::{App, Reply};
use crate::files;

const FILE: &str = "mqtt.json";
const KEEPALIVE: Duration = Duration::from_secs(60);
/// How often states are compared and changes published.
const TICK: Duration = Duration::from_secs(1);
const MAX_CA_BYTES: usize = 64 * 1024;

/// The broker settings, as stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub enabled: bool,
    pub host: String,
    pub port: u16,
    pub tls: bool,
    pub username: Option<String>,
    pub password: Option<String>,
    /// PEM certificate(s) to trust for TLS instead of the system's CAs.
    pub ca_cert: Option<String>,
    pub discovery_prefix: String,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            enabled: false,
            host: String::new(),
            port: 1883,
            tls: false,
            username: None,
            password: None,
            ca_cert: None,
            discovery_prefix: "homeassistant".into(),
        }
    }
}

/// Absent keeps the old value; null or "" clears it.
fn clearable<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Option<String>>, D::Error> {
    Ok(Some(Option::<String>::deserialize(d)?.filter(|s| !s.is_empty())))
}

/// `PUT /v1/mqtt`: only the fields present change.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Change {
    enabled: Option<bool>,
    host: Option<String>,
    port: Option<u16>,
    tls: Option<bool>,
    #[serde(default, deserialize_with = "clearable")]
    username: Option<Option<String>>,
    #[serde(default, deserialize_with = "clearable")]
    password: Option<Option<String>>,
    #[serde(default, deserialize_with = "clearable")]
    ca_cert: Option<Option<String>>,
    discovery_prefix: Option<String>,
}

impl Config {
    fn apply(&self, c: Change) -> Result<Config, String> {
        let mut n = self.clone();
        if let Some(v) = c.enabled {
            n.enabled = v;
        }
        if let Some(v) = c.host {
            n.host = v.trim().to_owned();
        }
        if let Some(v) = c.port {
            n.port = v;
        }
        if let Some(v) = c.tls {
            n.tls = v;
            // The usual ports, unless one was given.
            if c.port.is_none() && (n.port == 1883 || n.port == 8883) {
                n.port = if v { 8883 } else { 1883 };
            }
        }
        if let Some(v) = c.username {
            n.username = v;
        }
        if let Some(v) = c.password {
            n.password = v;
        }
        if let Some(v) = c.ca_cert {
            n.ca_cert = v;
        }
        if let Some(v) = c.discovery_prefix {
            n.discovery_prefix = v.trim().to_owned();
        }
        n.check()?;
        Ok(n)
    }

    fn check(&self) -> Result<(), String> {
        if self.host.len() > 253 || self.host.chars().any(|c| c.is_whitespace() || c == '/') {
            return Err("host must be a hostname or IP address".into());
        }
        if self.enabled && self.host.is_empty() {
            return Err("set host before enabling MQTT".into());
        }
        if self.port == 0 {
            return Err("port must be 1 to 65535".into());
        }
        for (name, v) in [("username", &self.username), ("password", &self.password)] {
            if v.as_ref().is_some_and(|v| v.len() > 1024) {
                return Err(format!("{name} is too long"));
            }
        }
        if self.password.is_some() && self.username.is_none() {
            return Err("a password needs a username".into());
        }
        if let Some(ca) = &self.ca_cert
            && (ca.len() > MAX_CA_BYTES || !ca.contains("-----BEGIN CERTIFICATE-----"))
        {
            return Err("caCert must be PEM certificates".into());
        }
        let p = &self.discovery_prefix;
        if p.is_empty() || p.len() > 64 || p.starts_with('/') || p.ends_with('/') || p.contains(['+', '#']) || p.chars().any(char::is_whitespace) {
            return Err("discoveryPrefix must be a plain topic like homeassistant".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// `off`, `connecting`, `connected` or `error`.
    pub state: &'static str,
    pub connected_since_ms: Option<u64>,
    pub last_error: Option<String>,
    pub last_error_ms: Option<u64>,
}

struct Inner {
    config: Config,
    /// Bumped on every change, so the bridge reconnects.
    generation: u64,
    status: Status,
}

pub struct Mqtt {
    path: PathBuf,
    /// `bedussi_` and the first 12 hex digits of the hub's TLS fingerprint:
    /// stable per hub, and not a serial number.
    pub node: String,
    inner: Mutex<Inner>,
    changed: Condvar,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Mqtt {
    /// Reads `DIR/mqtt.json`. Missing or unreadable: off.
    #[must_use]
    pub fn load(dir: &Path, fingerprint: &str) -> Mqtt {
        let path = dir.join(FILE);
        let config = match std::fs::read(&path) {
            Ok(b) => serde_json::from_slice::<Config>(&b).unwrap_or_else(|e| {
                eprintln!("bedussi-hub: mqtt: {} is unreadable ({e}); MQTT is off", path.display());
                Config::default()
            }),
            Err(_) => Config::default(),
        };
        let node = format!("bedussi_{}", fingerprint.get(..12).unwrap_or(fingerprint));
        let status = Status { state: "off", ..Status::default() };
        Mqtt { path, node, inner: Mutex::new(Inner { config, generation: 0, status }), changed: Condvar::new() }
    }

    fn current(&self) -> (Config, u64) {
        let g = lock(&self.inner);
        (g.config.clone(), g.generation)
    }

    fn generation(&self) -> u64 {
        lock(&self.inner).generation
    }

    /// Waits up to `timeout` for a settings change. True if one came.
    fn wait_change(&self, seen: u64, timeout: Option<Duration>) -> bool {
        let g = lock(&self.inner);
        let g = match timeout {
            Some(t) => self
                .changed
                .wait_timeout_while(g, t, |g| g.generation == seen)
                .map_or_else(|e| e.into_inner().0, |r| r.0),
            None => self.changed.wait_while(g, |g| g.generation == seen).unwrap_or_else(PoisonError::into_inner),
        };
        g.generation != seen
    }

    fn set_status(&self, f: impl FnOnce(&mut Status)) {
        f(&mut lock(&self.inner).status);
    }

    /// `GET /v1/mqtt`: the settings without the password, and the link.
    #[must_use]
    pub fn view(&self) -> Value {
        let g = lock(&self.inner);
        let c = &g.config;
        json!({
            "enabled": c.enabled,
            "host": c.host,
            "port": c.port,
            "tls": c.tls,
            "username": c.username,
            "hasPassword": c.password.is_some(),
            "hasCaCert": c.ca_cert.is_some(),
            "discoveryPrefix": c.discovery_prefix,
            "baseTopic": format!("bedussi/{}", self.node),
            "status": g.status,
        })
    }

    /// `PUT /v1/mqtt`. Saves, then the bridge reconnects with the new settings.
    pub fn change(&self, body: &[u8]) -> Result<Value, (u16, String)> {
        let change: Change = serde_json::from_slice(body).map_err(|e| (400, format!("bad MQTT settings: {e}")))?;
        {
            let mut g = lock(&self.inner);
            let next = g.config.apply(change).map_err(|e| (400, e))?;
            let bytes = serde_json::to_vec_pretty(&next).map_err(|e| (500, e.to_string()))?;
            files::write_private(&self.path, &bytes).map_err(|e| (500, format!("saving MQTT settings: {e}")))?;
            if next != g.config {
                g.config = next;
                g.generation += 1;
                g.status = Status { state: if g.config.enabled { "connecting" } else { "off" }, ..Status::default() };
                self.changed.notify_all();
            }
        }
        Ok(self.view())
    }
}

/// Starts the bridge. It idles while MQTT is off.
pub fn spawn(app: Arc<App>) {
    let (cmd_tx, cmd_rx) = mpsc::channel::<(String, Value)>();
    let (result_tx, result_rx) = mpsc::channel::<Result<(), String>>();
    let worker = app.clone();
    // Commands run here, in order, so a slow Base move or frank answer never
    // stalls the MQTT link.
    thread::spawn(move || {
        for (object, body) in cmd_rx {
            let reply = crate::api::command(&worker, body.to_string().as_bytes());
            let result = match reply {
                Reply::Json(200, _) => Ok(()),
                Reply::Json(code, body) => {
                    let msg = serde_json::from_str::<Value>(&body)
                        .ok()
                        .and_then(|v| v["error"].as_str().map(str::to_owned))
                        .unwrap_or(body);
                    eprintln!("bedussi-hub: mqtt: {object} refused ({code}): {msg}");
                    Err(msg)
                }
                _ => Ok(()),
            };
            if result_tx.send(result).is_err() {
                return;
            }
        }
    });
    thread::spawn(move || run(&app, &cmd_tx, &result_rx));
}

fn run(app: &App, cmd_tx: &Sender<(String, Value)>, results: &Receiver<Result<(), String>>) {
    let mqtt = &app.mqtt;
    let mut delay = Duration::from_secs(2);
    loop {
        let (cfg, generation) = mqtt.current();
        if !cfg.enabled {
            mqtt.set_status(|s| *s = Status { state: "off", ..Status::default() });
            mqtt.wait_change(generation, None);
            continue;
        }
        mqtt.set_status(|s| s.state = "connecting");
        let started = Instant::now();
        let err = match session(app, &cfg, generation, cmd_tx, results) {
            Ok(()) => continue, // settings changed
            Err(e) => e,
        };
        if started.elapsed() > Duration::from_secs(60) {
            delay = Duration::from_secs(2);
        }
        eprintln!("bedussi-hub: mqtt: {}:{}: {err}; retrying in {delay:?}", cfg.host, cfg.port);
        let now = crate::now_ms();
        mqtt.set_status(|s| {
            *s = Status { state: "error", connected_since_ms: None, last_error: Some(err.to_string()), last_error_ms: Some(now) };
        });
        mqtt.wait_change(generation, Some(delay));
        delay = (delay * 2).min(Duration::from_secs(60));
    }
}

fn snapshot(app: &App) -> ha::Snapshot {
    let now = i64::try_from(crate::now_ms()).unwrap_or(i64::MAX);
    let next_alarms = lock(&app.schedule).next_alarms(now);
    ha::Snapshot { state: app.shared.state(), next_alarms }
}

/// One connection, until it fails or the settings change (Ok).
fn session(app: &App, cfg: &Config, generation: u64, cmd_tx: &Sender<(String, Value)>, results: &Receiver<Result<(), String>>) -> io::Result<()> {
    let mqtt = &app.mqtt;
    let t = ha::Topics::new(&mqtt.node, &cfg.discovery_prefix);
    let availability = t.availability();
    let mut c = client::Client::connect(&client::Options {
        host: &cfg.host,
        port: cfg.port,
        tls: cfg.tls,
        ca_cert: cfg.ca_cert.as_deref(),
        client_id: &mqtt.node,
        username: cfg.username.as_deref(),
        password: cfg.password.as_deref(),
        keepalive: KEEPALIVE,
        will: Some((&availability, b"offline")),
    })?;
    c.subscribe(&[&t.ha_status(), &t.set_filter()])?;
    c.publish(&availability, b"online", true)?;
    eprintln!("bedussi-hub: mqtt: connected to {}:{}{}", cfg.host, cfg.port, if cfg.tls { " (TLS)" } else { "" });
    let now = crate::now_ms();
    mqtt.set_status(|s| *s = Status { state: "connected", connected_since_ms: Some(now), last_error: None, last_error_ms: None });
    // Drop results of commands from an earlier connection.
    while results.try_recv().is_ok() {}

    let hub_version = crate::update::VERSION;
    let mut configs: BTreeMap<String, String> = BTreeMap::new();
    let mut sent: BTreeMap<String, String> = BTreeMap::new();
    let mut last_error: Option<String> = None;
    let mut actions: HashMap<String, ha::Action> = HashMap::new();
    let mut entities_key = String::new();
    loop {
        if mqtt.generation() != generation {
            c.publish(&availability, b"offline", true)?;
            c.disconnect();
            return Ok(());
        }
        let snap = snapshot(app);
        // The entity list only changes with profiles, presets and sounds;
        // don't rebuild discovery every second on the Pod's small CPU.
        let key = ha::entities_key(&snap);
        if key != entities_key || configs.is_empty() {
            let entities = ha::entities(&snap);
            let wanted: BTreeMap<String, String> = entities.iter().map(|e| ha::discovery(&t, e, &snap.state.hub.name, hub_version)).collect();
            for gone in configs.keys().filter(|k| !wanted.contains_key(*k)) {
                c.publish(gone, b"", true)?;
            }
            for (topic, body) in &wanted {
                if configs.get(topic) != Some(body) {
                    c.publish(topic, body.as_bytes(), true)?;
                }
            }
            configs = wanted;
            actions = entities.into_iter().filter_map(|e| Some((e.object, e.action?))).collect();
            entities_key = key;
        }

        while let Ok(r) = results.try_recv() {
            last_error = r.err();
        }
        let now = i64::try_from(crate::now_ms()).unwrap_or(i64::MAX);
        let states = ha::states(&snap, now, last_error.as_deref());
        for gone in sent.keys().filter(|k| !states.contains_key(*k)) {
            c.publish(&t.state(gone), b"", true)?;
        }
        sent.retain(|k, _| states.contains_key(k));
        for (object, value) in states {
            if sent.get(&object) != Some(&value) {
                c.publish(&t.state(&object), value.as_bytes(), true)?;
                sent.insert(object, value);
            }
        }
        c.keep_alive()?;

        let deadline = Instant::now() + TICK;
        while let Some(wait) = deadline.checked_duration_since(Instant::now()) {
            let Some(client::Incoming::Publish { topic, payload, retained }) = c.next(wait)? else { continue };
            if topic == t.ha_status() {
                if payload == b"online" {
                    // HA restarted: it forgot discovery, so send it all again.
                    eprintln!("bedussi-hub: mqtt: Home Assistant came online; sending discovery");
                    configs.clear();
                    sent.clear();
                    break;
                }
                continue;
            }
            // A retained command would run again on every reconnect.
            if retained {
                continue;
            }
            let Some(object) = t.object_of(&topic) else { continue };
            let Some(action) = actions.get(object) else { continue };
            let payload = String::from_utf8_lossy(&payload);
            let now = i64::try_from(crate::now_ms()).unwrap_or(i64::MAX);
            match ha::command(action, &payload, &snap, now) {
                Ok(bodies) => {
                    for body in bodies {
                        let _ = cmd_tx.send((object.to_owned(), body));
                    }
                }
                Err(e) => {
                    eprintln!("bedussi-hub: mqtt: {object}: {e}");
                    last_error = Some(e);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
