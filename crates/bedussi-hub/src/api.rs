//! The local API, HTTPS only. Routes are listed in `docs/API.md`.
//!
//! The certificate is self-signed and pinned by the app through the pairing
//! QR code. Every route but `/v1/health` and `/v1/pair` needs a paired
//! device's token.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use rustls::{ServerConfig, ServerConnection, StreamOwned};
use serde::Deserialize;
use serde_json::json;

use crate::control::{self, Cmd};
use crate::schedule::{Effect, Scheduler};
use crate::devices::{self, Devices, PairError};
use crate::state::HubState;

/// The state plus a counter bumped on every change, for SSE clients to wait on.
pub struct Shared {
    inner: Mutex<(HubState, u64)>,
    changed: Condvar,
    dispatch: Mutex<()>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    #[must_use]
    pub fn new(state: HubState) -> Arc<Self> {
        Arc::new(Shared {
            inner: Mutex::new((state, 0)),
            changed: Condvar::new(),
            dispatch: Mutex::new(()),
        })
    }

    /// Order a scheduler tick and manual commands through the controller
    /// reply. The status reader and SSE clients never need this lock.
    pub fn dispatch(&self) -> MutexGuard<'_, ()> {
        lock(&self.dispatch)
    }

    /// Wakes every SSE client, e.g. so a revoked device's stream ends now.
    fn wake(&self) {
        self.update(|_| true);
    }

    pub fn update(&self, f: impl FnOnce(&mut HubState) -> bool) {
        let mut g = lock(&self.inner);
        if f(&mut g.0) {
            g.1 += 1;
            self.changed.notify_all();
        }
    }

    fn snapshot(&self) -> (String, u64) {
        let g = lock(&self.inner);
        (serde_json::to_string(&g.0).unwrap_or_default(), g.1)
    }

    /// A copy of the whole state (the MQTT bridge reads it once a second).
    pub fn state(&self) -> HubState {
        lock(&self.inner).0.clone()
    }

    /// The hub's name, version and mode, `frank`'s status and its last heartbeat.
    fn admin_view(&self) -> (crate::state::HubInfo, crate::state::Frank, Option<u64>) {
        let g = lock(&self.inner);
        (g.0.hub.clone(), g.0.live.frank.clone(), g.0.meta.frank_heartbeat_ms)
    }

    fn health(&self) -> String {
        let g = lock(&self.inner);
        json!({"ok": true, "name": g.0.hub.name, "version": g.0.hub.version, "mode": g.0.hub.mode})
            .to_string()
    }

    pub fn speaker_connected(&self) -> Option<bool> {
        lock(&self.inner).0.live.speaker.connected
    }

    pub fn frank_settings(&self) -> Option<frank_proto::Settings> {
        lock(&self.inner).0.frank_settings.clone()
    }

    /// Tap gestures frank reported since the last call.
    pub fn take_taps(&self) -> Vec<crate::taps::Tap> {
        std::mem::take(&mut lock(&self.inner).0.taps)
    }

    /// Sides where frank stopped an alarm's vibration itself since the last call.
    pub fn take_dismissals(&self) -> Vec<crate::dismissal::Dismissal> {
        std::mem::take(&mut lock(&self.inner).0.dismissals)
    }

    /// A side's set point as frank last reported it.
    pub fn target_level(&self, side: frank_proto::Side) -> Option<i32> {
        let g = lock(&self.inner);
        match side {
            frank_proto::Side::Left => g.0.live.left.target_level,
            frank_proto::Side::Right => g.0.live.right.target_level,
        }
    }

    /// Read both physical sides, even when only one has a sleep tracker.
    pub fn prime_conditions(&self, now: i64) -> crate::schedule::Conditions {
        use crate::schedule::Presence;
        use presence::detect::State;

        let g = lock(&self.inner);
        let live = &g.0.live;
        let view = &g.0.presence;
        let presence = [&view.left, &view.right].map(|side| {
            // Occupancy retains the last sample across gaps. Use the same
            // gap limit as the session tracker and reject future samples.
            let Some(at) = side.at_ms else { return Presence::Unknown };
            if !(0..=crate::sessions::DEBOUNCE_MS).contains(&now.saturating_sub(at)) {
                return Presence::Unknown;
            }
            match side.state {
                State::In => Presence::Occupied,
                State::Out => Presence::Empty,
                State::Unknown => Presence::Unknown,
            }
        });
        crate::schedule::Conditions {
            is_on: [live.left.is_on, live.right.is_on],
            is_priming: live.water.is_priming,
            has_water: live.water.has_water,
            presence,
        }
    }

    /// frank's last status, for the check that it still has what the
    /// schedule applied. None in shadow mode (the hub never writes then) and
    /// while frank is not connected (the last status is stale).
    pub fn frank_report(&self) -> Option<crate::schedule::Report> {
        let g = lock(&self.inner);
        let live = &g.0.live;
        if g.0.hub.mode != crate::state::Mode::Control || live.frank.connected != Some(true) {
            return None;
        }
        let side = |s: &crate::state::SideState| crate::schedule::SideReport { is_on: s.is_on, target_level: s.target_level };
        Some(crate::schedule::Report { priming: live.water.is_priming, sides: [side(&live.left), side(&live.right)] })
    }

    pub fn limits(&self) -> (i32, i32) {
        let g = lock(&self.inner);
        (g.0.limits.min_level, g.0.limits.max_level)
    }

    fn name(&self) -> String {
        lock(&self.inner).0.hub.name.clone()
    }

    /// Waits up to `timeout` for the counter to move past `seen`.
    fn wait_change(&self, seen: u64, timeout: Duration) -> bool {
        let g = lock(&self.inner);
        let (g, _) = self
            .changed
            .wait_timeout_while(g, timeout, |g| g.1 == seen)
            .unwrap_or_else(PoisonError::into_inner);
        g.1 != seen
    }
}

pub struct App {
    pub shared: Arc<Shared>,
    pub devices: Mutex<Devices>,
    /// Present in control mode.
    pub control: Option<Mutex<Sender<control::Request>>>,
    pub schedule: Arc<Mutex<Scheduler>>,
    pub base: Arc<crate::base::Base>,
    pub speaker: Arc<crate::speaker::Speaker>,
    pub store: Arc<crate::store::Store>,
    /// Live presence, for the calibrate route.
    pub presence: Arc<Mutex<crate::occupancy::Occupancy>>,
    pub dir: PathBuf,
    pub port: u16,
    pub fingerprint: String,
    /// One update action at a time.
    pub update_lock: Mutex<()>,
    /// Starts the update guard (`update::spawn_guard`; a no-op in tests).
    pub spawn_guard: crate::update::Spawn,
    /// Home Assistant over MQTT: settings and link status.
    pub mqtt: Arc<crate::mqtt::Mqtt>,
    /// Reads the hub's journal (`admin::journal`; a fake in tests).
    pub journal: crate::admin::Journal,
    /// Restarts the hub service (`admin::spawn_restart`; a no-op in tests).
    pub restart: crate::admin::Restart,
    /// Every `rawmem.>` message of the last few minutes (`GET /v1/raw`).
    pub raw: Arc<crate::raw::Feed>,
    /// frank's serial traffic with the STM32s, when the tap is on (`GET /v1/serial`, serial.rs).
    pub serial: Arc<crate::raw::Feed>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub bearer: Option<String>,
    pub host: Option<String>,
    /// The part after `?`, undecoded.
    pub query: String,
    pub body: Vec<u8>,
}

const MAX_HEADER_BYTES: usize = 8 * 1024;
/// Large enough for a batch of imported nights (`imports.rs`).
const MAX_BODY_BYTES: usize = 512 * 1024;
const MAX_CONNECTIONS: usize = 16;
const COMMAND_TIMEOUT: Duration = Duration::from_secs(10);

fn bad(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.to_owned())
}

/// Reads a request line, headers and a `Content-Length` body of at most
/// [`MAX_BODY_BYTES`]. (`handle` does the same, streaming the update
/// package.)
#[cfg(test)]
pub fn read_request<R: BufRead>(r: &mut R) -> io::Result<Request> {
    let (mut req, length) = read_head(r)?;
    if length > MAX_BODY_BYTES as u64 {
        return Err(bad("body too large"));
    }
    req.body = vec![0; usize::try_from(length).map_err(|_| bad("body too large"))?];
    r.read_exact(&mut req.body)?;
    Ok(req)
}

/// Reads the request line and headers, and returns the `Content-Length`
/// without reading the body.
pub fn read_head<R: BufRead>(r: &mut R) -> io::Result<(Request, u64)> {
    let mut total = 0;
    let mut line = String::new();
    let mut next = |r: &mut R, line: &mut String| -> io::Result<()> {
        line.clear();
        let n = r.read_line(line)?;
        total += n;
        if n == 0 || total > MAX_HEADER_BYTES {
            return Err(bad("bad request"));
        }
        Ok(())
    };
    next(r, &mut line)?;
    let mut parts = line.split_ascii_whitespace();
    let (Some(method), Some(target)) = (parts.next(), parts.next()) else {
        return Err(bad("bad request line"));
    };
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let mut req = Request {
        method: method.to_owned(),
        path: path.to_owned(),
        query: query.to_owned(),
        ..Request::default()
    };
    let mut length = 0u64;
    loop {
        next(r, &mut line)?;
        let l = line.trim_end();
        if l.is_empty() {
            break;
        }
        let Some((k, v)) = l.split_once(':') else { continue };
        let (k, v) = (k.trim(), v.trim());
        if k.eq_ignore_ascii_case("authorization") {
            if let Some(t) = v.get(7..).filter(|_| v[..7].eq_ignore_ascii_case("bearer ")) {
                req.bearer = Some(t.trim().to_owned());
            }
        } else if k.eq_ignore_ascii_case("host") {
            req.host = Some(v.to_owned());
        } else if k.eq_ignore_ascii_case("content-length") {
            length = v.parse().map_err(|_| bad("bad content-length"))?;
        }
    }
    Ok((req, length))
}

/// What to send back: a plain response or the event stream.
#[derive(Debug, PartialEq, Eq)]
pub enum Reply {
    Json(u16, String),
    /// The state stream, for this device id.
    Events(String),
    /// The raw-data feed, resuming after `after` from `epoch` (raw.rs), for this device id.
    Raw(Option<u64>, Option<String>, String),
    /// The serial-tap feed (serial.rs), the same way.
    Serial(Option<u64>, Option<String>, String),
    /// A file to stream and then delete, with the name to save it as.
    TempFile(PathBuf, String),
    /// Plain text (`text/plain; charset=utf-8`), 200.
    Text(String),
}

fn err(code: u16, msg: &str) -> Reply {
    Reply::Json(code, json!({ "error": msg }).to_string())
}

fn ok(v: &serde_json::Value) -> Reply {
    Reply::Json(200, v.to_string())
}

/// Percent-encodes everything but unreserved characters.
fn query_escape(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// The URL a pairing QR code holds.
#[must_use]
pub fn pair_url(host: &str, port: u16, fingerprint: &str, code: &str, name: &str) -> String {
    format!(
        "bedussi://pair?host={}&port={port}&fp={fingerprint}&code={code}&name={}",
        query_escape(host),
        query_escape(name)
    )
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PairBody {
    code: String,
    device_name: String,
}

pub fn route(app: &App, req: &Request, now_ms: u64) -> Reply {
    let m = req.method.as_str();
    match req.path.as_str() {
        "/v1/health" => {
            return if m == "GET" { Reply::Json(200, app.shared.health()) } else { err(405, "method not allowed") };
        }
        "/v1/pair" => {
            if m != "POST" {
                return err(405, "method not allowed");
            }
            let Ok(body) = serde_json::from_slice::<PairBody>(&req.body) else {
                return err(400, "expected {\"code\": ..., \"deviceName\": ...}");
            };
            return match lock(&app.devices).pair(&body.code, &body.device_name, now_ms) {
                Ok((device, token)) => {
                    eprintln!("bedussi-hub: paired {:?} as {}", device.name, device.id);
                    ok(&json!({"deviceId": device.id, "token": token}))
                }
                Err(PairError::BadCode) => {
                    // Slow down guessing. Long codes are 128-bit; short codes
                    // are voided after a few wrong tries (devices.rs).
                    thread::sleep(Duration::from_millis(250));
                    err(403, "invalid or expired pairing code")
                }
                Err(PairError::BadName) => err(400, "deviceName must be 1 to 64 printable characters"),
                Err(PairError::Io(e)) => err(500, &e),
            };
        }
        _ => {}
    }

    let Some(device) = authenticate(app, req, now_ms) else {
        return err(401, "unauthorized");
    };

    match (m, req.path.as_str()) {
        ("GET", "/v1/state") => Reply::Json(200, app.shared.snapshot().0),
        ("GET", "/v1/events") => Reply::Events(device.clone()),
        ("GET", RAW) => match crate::raw::parse_query(&req.query) {
            Ok((after, epoch)) => Reply::Raw(after, epoch, device.clone()),
            Err(e) => err(400, &e),
        },
        ("GET", SERIAL) => match crate::raw::parse_query(&req.query) {
            Ok((after, epoch)) => Reply::Serial(after, epoch, device.clone()),
            Err(e) => err(400, &e),
        },
        ("GET", "/v1/storage") => match app.store.stats() {
            Ok(s) => ok(&json!({
                "retentionDays": crate::store::RETENTION_DAYS,
                "stats": s,
                "flash": crate::flash::read(std::path::Path::new("/")),
            })),
            Err(e) => err(500, &e.to_string()),
        },
        ("GET", "/v1/export") => {
            // /tmp is RAM on the hub, roomy (2 GB) and gone at reboot.
            let tmp = std::env::temp_dir().join(format!("bedussi-export-{now_ms}.db"));
            match app.store.export(&tmp) {
                Ok(()) => Reply::TempFile(tmp, format!("bedussi-{}.db", now_ms / 1000)),
                Err(e) => err(500, &e.to_string()),
            }
        }
        ("POST", "/v1/commands") => command(app, &req.body),
        ("POST", PRESENCE_CALIBRATE) => calibrate(app, &req.body, now_ms),
        ("POST", SLEEP_VERDICTS) => sleep_verdicts(app, &req.body, now_ms),
        ("GET", MQTT) => ok(&app.mqtt.view()),
        ("PUT", MQTT) => match app.mqtt.change(&req.body) {
            Ok(v) => {
                eprintln!("bedussi-hub: MQTT settings changed");
                ok(&v)
            }
            Err((code, e)) => err(code, &e),
        },
        ("POST", "/v1/pairing-codes") => match devices::create_code(&app.dir, now_ms) {
            Ok(new) => {
                let host = req
                    .host
                    .as_deref()
                    .map(|h| h.rsplit_once(':').map_or(h, |(h, _)| h))
                    .unwrap_or_default();
                let name = app.shared.name();
                ok(&json!({
                    "code": new.code,
                    "shortCode": new.short_code,
                    "expiresMs": new.expires_ms,
                    "url": pair_url(host, app.port, &app.fingerprint, &new.code, &name),
                }))
            }
            Err(e) => err(500, &e.to_string()),
        },
        ("GET", "/v1/devices") => {
            let list = lock(&app.devices).list();
            ok(&json!({"devices": list, "you": device}))
        }
        ("DELETE", p) if p.starts_with("/v1/devices/") => {
            let id = &p["/v1/devices/".len()..];
            match lock(&app.devices).revoke(id) {
                Ok(true) => {
                    eprintln!("bedussi-hub: revoked device {id}");
                    // Its open streams check on waking and end.
                    app.shared.wake();
                    ok(&json!({"ok": true}))
                }
                Ok(false) => err(404, "no such device"),
                Err(e) => err(500, &e.to_string()),
            }
        }
        (_, p) if p == SESSIONS || p.starts_with(SESSIONS_ONE) || p == METRICS => metrics_route(app, m, p, &req.query, &req.body, now_ms),
        (_, p) if p == LABELS || p == LABELS_TEXT || p.starts_with(LABELS_ONE) => labels_route(app, m, p, &req.query, &req.body, &device, now_ms),
        (_, p) if p == IMPORTS || p.starts_with(IMPORTS_PROFILE) => imports_route(app, m, p, &req.query, &req.body),
        (_, p) if p == UPDATE || p.starts_with("/v1/update/") => update_route(app, m, p, &req.body, now_ms),
        (_, p) if p == SOUNDS || p.starts_with(SOUNDS_ONE) => sounds_route(app, m, p, &req.body),
        ("GET", LOGS) => logs(app, &req.query, now_ms),
        ("POST", RESTART) => restart(app, now_ms),
        (_, "/v1/state" | "/v1/events" | "/v1/commands" | "/v1/pairing-codes" | "/v1/devices" | "/v1/storage" | "/v1/export" | PRESENCE_CALIBRATE | SLEEP_VERDICTS | MQTT | LOGS | RESTART | RAW | SERIAL) => {
            err(405, "method not allowed")
        }
        _ => err(404, "not found"),
    }
}

const PRESENCE_CALIBRATE: &str = "/v1/presence/calibrate";
const RAW: &str = "/v1/raw";
const SERIAL: &str = "/v1/serial";
const SESSIONS: &str = "/v1/sessions";
const SESSIONS_ONE: &str = "/v1/sessions/";
const METRICS: &str = "/v1/metrics";
const SESSION_SETTINGS: &str = "/v1/sessions/settings";
const SESSION_REBUILD: &str = "/v1/sessions/rebuild";

/// `PUT /v1/sessions/settings`: only the fields sent change.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SessionSettingsBody {
    shortest_minutes: Option<u32>,
    night_minutes: Option<u32>,
    long_exit_minutes: Option<u32>,
    on_change: Option<crate::sessions::OnChange>,
    bed_mode: Option<crate::occupancy::ModeSetting>,
}

/// The session settings, the bed-mode setting and the rebuild's status.
fn session_settings_view(app: &App) -> serde_json::Value {
    let (auto, _) = crate::rebuild::context(&app.schedule);
    let o = lock(&app.presence);
    let (running, last) = o.rebuild_state();
    json!({
        "settings": o.settings(),
        "bedMode": o.mode_setting(),
        "bedModeInUse": o.mode_for(auto),
        "rebuild": {"running": running, "last": last, "retentionDays": crate::store::RETENTION_DAYS},
    })
}

/// Session settings and rebuilds (docs/SESSIONS.md, Settings and
/// Rebuilding). A rebuild runs on its own thread; `GET` shows how it went.
fn session_settings_route(app: &App, m: &str, path: &str, body: &[u8], now_ms: u64) -> Reply {
    use crate::rebuild::{self, Reason};
    use crate::sessions::{OnChange, Settings};
    let now = i64::try_from(now_ms).unwrap_or(i64::MAX);
    match (m, path) {
        ("GET", SESSION_SETTINGS) => ok(&session_settings_view(app)),
        ("PUT", SESSION_SETTINGS) => {
            let b = match serde_json::from_slice::<SessionSettingsBody>(body) {
                Ok(b) => b,
                Err(e) => return err(400, &format!("bad settings: {e}")),
            };
            let context = rebuild::context(&app.schedule);
            let (rules_changed, settings) = {
                let mut o = lock(&app.presence);
                let old = o.settings();
                let new = Settings {
                    shortest_minutes: b.shortest_minutes.unwrap_or(old.shortest_minutes),
                    night_minutes: b.night_minutes.unwrap_or(old.night_minutes),
                    long_exit_minutes: b.long_exit_minutes.unwrap_or(old.long_exit_minutes),
                    on_change: b.on_change.unwrap_or(old.on_change),
                };
                let mode = b.bed_mode.unwrap_or(o.mode_setting());
                match o.set_settings(new, mode, now) {
                    Ok(changed) => (changed, new),
                    Err(e) => return err(400, &e),
                }
            };
            eprintln!("bedussi-hub: session settings changed");
            // Busy: the rebuild that is running started under the old
            // values; the app can ask for another when it ends.
            let job = (rules_changed && settings.on_change == OnChange::Rebuild)
                .then(|| rebuild::start(&app.presence, &app.store, context, Reason::Settings, None, now).ok())
                .flatten();
            let view = session_settings_view(app);
            if let Some(job) = job {
                job.spawn();
            }
            ok(&view)
        }
        ("POST", SESSION_REBUILD) => {
            let context = rebuild::context(&app.schedule);
            match rebuild::start(&app.presence, &app.store, context, Reason::Manual, None, now) {
                Ok(job) => {
                    let view = session_settings_view(app);
                    job.spawn();
                    Reply::Json(202, view.to_string())
                }
                Err(e) => err(409, &e),
            }
        }
        _ => err(405, "method not allowed"),
    }
}

/// Hand edits (docs/SESSIONS.md): `PATCH /v1/sessions/<id>` flips night and
/// nap, moves the in and out times or brings a deleted session back;
/// `DELETE` marks it deleted.
fn session_edit_route(app: &App, m: &str, path: &str, body: &[u8]) -> Reply {
    use crate::history::{Edit, EditError};
    let Ok(id) = path[SESSIONS_ONE.len()..].parse::<i64>() else { return err(404, "no such session") };
    let edit = match m {
        "DELETE" => Edit { deleted: Some(true), ..Edit::default() },
        "PATCH" => match serde_json::from_slice::<Edit>(body) {
            Ok(e) => e,
            Err(e) => return err(400, &format!("bad edit: {e}")),
        },
        _ => return err(405, "method not allowed"),
    };
    let tz = lock(&app.schedule).tz().unwrap_or(jiff::tz::TimeZone::UTC);
    match app.store.edit_session(id, &edit, &tz) {
        Ok(s) => {
            eprintln!("bedussi-hub: session {id} {} by hand", if s.deleted { "deleted" } else { "edited" });
            ok(&json!({"session": s}))
        }
        Err(EditError::NotFound) => err(404, "no such session"),
        Err(EditError::Bad(e)) => err(400, &e),
        Err(EditError::Conflict(e)) => err(409, &e),
        Err(EditError::Db(e)) => err(500, &e.to_string()),
    }
}

/// A query parameter as a number; Err when present but not one.
fn num_param(query: &str, name: &str) -> Result<Option<i64>, Reply> {
    query_param(query, name)
        .map(|v| v.parse::<i64>().map_err(|_| err(400, &format!("{name} must be a whole number"))))
        .transpose()
}

/// Sessions, one session with its windows, and the 10 s metrics series
/// (`history.rs`, `metrics.rs`, docs/API.md); all uncalibrated. Also where
/// the session settings, rebuilds and hand edits come in.
fn metrics_route(app: &App, m: &str, path: &str, query: &str, body: &[u8], now_ms: u64) -> Reply {
    use crate::history::{Filter, MAX_LIMIT, Who};
    use crate::metrics::MAX_RANGE_MS;
    if path == SESSION_SETTINGS || path == SESSION_REBUILD {
        return session_settings_route(app, m, path, body, now_ms);
    }
    if path.starts_with(SESSIONS_ONE) && m != "GET" {
        return session_edit_route(app, m, path, body);
    }
    if m != "GET" {
        return err(405, "method not allowed");
    }
    let side = match query_param(query, "side") {
        None => None,
        Some(v) => match Who::parse(v) {
            Some(w) => Some(w),
            None => return err(400, "side must be left, right or bed"),
        },
    };
    let (from_ms, to_ms) = match (num_param(query, "fromMs"), num_param(query, "toMs")) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(e), _) | (_, Err(e)) => return e,
    };
    if path == METRICS {
        let (Some(from), Some(to)) = (from_ms, to_ms) else { return err(400, "fromMs and toMs are required") };
        if to <= from || to - from > MAX_RANGE_MS {
            return err(400, &format!("toMs must be after fromMs, at most {} h later", MAX_RANGE_MS / 3_600_000));
        }
        let side = match side {
            Some(Who::Bed) => return err(400, "side must be left or right (or left out for both)"),
            s => s.and_then(Who::side),
        };
        return match app.store.series(side, from, to) {
            Ok(points) => ok(&json!({"uncalibrated": true, "windowSecs": 10, "points": points})),
            Err(e) => err(500, &e.to_string()),
        };
    }
    if path == SESSIONS {
        let date = |name: &str| -> Result<Option<String>, Reply> {
            query_param(query, name)
                .map(|v| {
                    v.parse::<jiff::civil::Date>()
                        .map(|d| d.to_string())
                        .map_err(|_| err(400, &format!("{name} must be a date, YYYY-MM-DD")))
                })
                .transpose()
        };
        let (from_date, to_date) = match (date("from"), date("to")) {
            (Ok(a), Ok(b)) => (a, b),
            (Err(e), _) | (_, Err(e)) => return e,
        };
        let limit = match num_param(query, "limit") {
            Ok(l) => l.map_or(100, |l| usize::try_from(l).unwrap_or(0).clamp(1, MAX_LIMIT)),
            Err(e) => return e,
        };
        let deleted = match query_param(query, "deleted") {
            None | Some("false" | "0") => false,
            Some("true" | "1") => true,
            Some(_) => return err(400, "deleted must be true or false"),
        };
        let f = Filter { who: side, from_ms, to_ms, from_date, to_date, limit, deleted };
        return match app.store.sessions(&f) {
            Ok(list) => ok(&json!({"sessions": list})),
            Err(e) => err(500, &e.to_string()),
        };
    }
    let Ok(id) = path[SESSIONS_ONE.len()..].parse::<i64>() else { return err(404, "no such session") };
    let s = match app.store.session(id) {
        Ok(Some(s)) => s,
        Ok(None) => return err(404, "no such session"),
        Err(e) => return err(500, &e.to_string()),
    };
    // The whole night, exits included, so the app can draw it; capped like
    // the series route.
    let to = s.out_ms.min(s.in_ms + MAX_RANGE_MS);
    // An imported session has the other program's readings, at its own
    // irregular times, instead of the hub's 10 s windows.
    if s.source != crate::history::OWN {
        return match app.store.imported_points(&s, to) {
            Ok(points) => ok(&json!({"session": s, "windowSecs": null, "points": points})),
            Err(e) => err(500, &e.to_string()),
        };
    }
    match app.store.series(s.who.side(), s.in_ms, to) {
        Ok(points) => ok(&json!({"session": s, "windowSecs": 10, "points": points})),
        Err(e) => err(500, &e.to_string()),
    }
}
const MQTT: &str = "/v1/mqtt";

const LOGS: &str = "/v1/logs";
const RESTART: &str = "/v1/restart";

/// `GET /v1/logs`: the hub's recent journal lines, how `frank` stands, and
/// the hub's clock and uptime. A journal that can't be read still answers,
/// with `journalError` set.
fn logs(app: &App, query: &str, now_ms: u64) -> Reply {
    let Some(n) = crate::admin::parse_lines(query_param(query, "lines")) else {
        return err(400, "lines must be a number");
    };
    let (lines, journal_error) = match (app.journal)(n) {
        Ok(lines) => (lines, None),
        Err(e) => (Vec::new(), Some(e.to_string())),
    };
    let (hub, frank, heartbeat) = app.shared.admin_view();
    ok(&json!({
        "lines": lines,
        "journalError": journal_error,
        "version": hub.version,
        "mode": hub.mode,
        "startedMs": crate::admin::started_ms(),
        "nowMs": now_ms,
        "frank": {
            "up": frank.up,
            "connected": frank.connected,
            "heartbeatMs": heartbeat,
        },
    }))
}

/// `POST /v1/restart`: restarts the hub service about 2 s after the reply.
/// `frank` keeps the bed as it is meanwhile. Refused while an update
/// switches, since the update guard owns restarts then.
fn restart(app: &App, now_ms: u64) -> Reply {
    let _one = lock(&app.update_lock);
    if crate::update::active_pending(&app.dir, now_ms).is_some() {
        return err(409, "an update is in progress");
    }
    match (app.restart)() {
        Ok(()) => {
            eprintln!("bedussi-hub: restart asked for from the app");
            Reply::Json(202, json!({"restarting": true, "inSeconds": crate::admin::RESTART_DELAY_S}).to_string())
        }
        Err(e) => err(500, &format!("could not restart: {e}")),
    }
}

/// "Bed is empty, calibrate now" (docs/PRESENCE.md, Calibration). Body
/// `{"side": "left" | "right" | "both"}`; empty means both.
const SLEEP_VERDICTS: &str = "/v1/sleep/verdicts";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct VerdictBody {
    side: control::Zone,
    state: crate::schedule::follow_sleep::SleepState,
    #[serde(default)]
    since_ms: Option<i64>,
    at_ms: i64,
}

#[derive(Deserialize)]
struct VerdictsBody {
    verdicts: Vec<VerdictBody>,
}

/// A sleep detector's verdicts, asleep or awake per side
/// (`schedule::follow_sleep`). The hub only notes them; whether a night
/// follows them is each profile's setting. One applying to a time more
/// than 5 minutes back, or more than a minute ahead of the hub's clock, is
/// ignored.
fn sleep_verdicts(app: &App, body: &[u8], now_ms: u64) -> Reply {
    use crate::schedule::follow_sleep::VERDICT_MAX_AGE_MS;
    let body = match serde_json::from_slice::<VerdictsBody>(body) {
        Ok(b) if b.verdicts.len() <= 8 && b.verdicts.iter().all(|v| v.side != control::Zone::Both) => b,
        _ => {
            return err(
                400,
                "expected {\"verdicts\": [{\"side\": \"left\" | \"right\", \"state\": \"asleep\" | \"awake\", \"atMs\": ..., \"sinceMs\": ...}]}",
            );
        }
    };
    let now = i64::try_from(now_ms).unwrap_or(i64::MAX);
    let (mut accepted, mut changed) = (0, false);
    let mut s = lock(&app.schedule);
    for v in &body.verdicts {
        if now - v.at_ms > VERDICT_MAX_AGE_MS || v.at_ms - now > 60_000 {
            continue;
        }
        changed |= s.sleep_verdict(v.side.sides()[0], v.state, v.since_ms, v.at_ms, now);
        accepted += 1;
    }
    if changed {
        publish(&app.shared, &s);
    }
    ok(&json!({"accepted": accepted, "ignored": body.verdicts.len() - accepted}))
}

fn calibrate(app: &App, body: &[u8], now_ms: u64) -> Reply {
    let side = if body.iter().all(u8::is_ascii_whitespace) {
        Some("both".to_owned())
    } else {
        serde_json::from_slice::<serde_json::Value>(body).ok().and_then(|v| v["side"].as_str().map(str::to_owned))
    };
    let sides: &[presence::Side] = match side.as_deref() {
        Some("left") => &[presence::Side::Left],
        Some("right") => &[presence::Side::Right],
        Some("both") => &presence::Side::BOTH,
        _ => return err(400, "expected {\"side\": \"left\" | \"right\" | \"both\"}"),
    };
    let now = i64::try_from(now_ms).unwrap_or(i64::MAX);
    let mut o = lock(&app.presence);
    if let Err(e) = o.calibrate_now(sides, now) {
        return err(409, &e);
    }
    let view = o.view(now);
    drop(o);
    let reply = serde_json::to_string(&view).unwrap_or_default();
    app.shared.update(|s| {
        s.presence = view;
        true
    });
    Reply::Json(200, reply)
}

fn authenticate(app: &App, req: &Request, now_ms: u64) -> Option<String> {
    req.bearer
        .as_deref()
        .and_then(|t| lock(&app.devices).authenticate(t, now_ms))
}

const UPDATE: &str = "/v1/update";
/// Streamed to the card, not read into memory (`handle`).
const UPDATE_PACKAGE: &str = "/v1/update/package";

fn update_reply(r: Result<serde_json::Value, crate::update::Fail>, code: u16) -> Reply {
    match r {
        Ok(v) => Reply::Json(code, v.to_string()),
        Err((c, e)) => err(c, &e),
    }
}

/// Updates (`crate::update`, docs/API.md "Updates").
fn update_route(app: &App, m: &str, path: &str, body: &[u8], now_ms: u64) -> Reply {
    use crate::update;
    let _one = lock(&app.update_lock);
    match (m, path) {
        ("GET", UPDATE) => ok(&update::status(&app.dir, now_ms)),
        ("PUT", UPDATE_PACKAGE) => update_reply(update::receive(&app.dir, body, body.len() as u64, now_ms), 200),
        ("POST", "/v1/update/install") => update_reply(update::install(&app.dir, body, now_ms, app.spawn_guard), 202),
        ("POST", "/v1/update/rollback") => update_reply(update::rollback(&app.dir, now_ms, app.spawn_guard), 202),
        ("POST", "/v1/update/channel") => {
            let channel = serde_json::from_slice::<serde_json::Value>(body)
                .ok()
                .and_then(|v| v["channel"].as_str().and_then(|c| bedussi_release::Channel::parse(c).ok()));
            let Some(channel) = channel else {
                return err(400, "expected {\"channel\": \"stable\" | \"nightly\"}");
            };
            match update::set_channel(&app.dir, channel) {
                Ok(()) => ok(&update::status(&app.dir, now_ms)),
                Err(e) => err(500, &e.to_string()),
            }
        }
        (_, UPDATE | UPDATE_PACKAGE | "/v1/update/install" | "/v1/update/rollback" | "/v1/update/channel") => {
            err(405, "method not allowed")
        }
        _ => err(404, "not found"),
    }
}

/// `PUT /v1/update/package`, streamed from the connection to the card.
/// Checks the token before reading any of the body.
fn upload<R: Read>(app: &App, req: &Request, body: R, len: u64, now_ms: u64) -> Reply {
    if authenticate(app, req, now_ms).is_none() {
        return err(401, "unauthorized");
    }
    let _one = lock(&app.update_lock);
    update_reply(crate::update::receive(&app.dir, body.take(len), len, now_ms), 200)
}

const SOUNDS: &str = "/v1/sounds";
const SOUNDS_ONE: &str = "/v1/sounds/";

fn tone_reply(app: &App, r: Result<serde_json::Value, crate::tones::Fail>) -> Reply {
    match r {
        Ok(v) => {
            crate::speaker::show(&app.shared, &app.speaker);
            ok(&v)
        }
        Err((code, e)) => err(code, &e),
    }
}

fn tone_json(t: &crate::tones::Tone) -> serde_json::Value {
    json!({"sound": {"id": t.id, "name": t.name, "symbol": "music.note", "custom": true}})
}

/// Renames or deletes a custom tone (`tones.rs`). Adding one streams the
/// file (`upload_tone`).
fn sounds_route(app: &App, m: &str, path: &str, body: &[u8]) -> Reply {
    let tones = &app.speaker.tones;
    let Some(id) = path.strip_prefix(SOUNDS_ONE).filter(|id| !id.is_empty()) else {
        return err(405, "method not allowed");
    };
    match m {
        "PATCH" => {
            let name = serde_json::from_slice::<serde_json::Value>(body)
                .ok()
                .and_then(|v| v["name"].as_str().map(str::to_owned));
            let Some(name) = name else {
                return err(400, "expected {\"name\": ...}");
            };
            tone_reply(app, tones.rename(id, &name).map(|t| tone_json(&t)))
        }
        "DELETE" => tone_reply(app, tones.remove(id).map(|()| json!({"ok": true}))),
        _ => err(405, "method not allowed"),
    }
}

/// Decodes `%XX` in a query value. `+` stays a plus: Foundation sends a
/// space as `%20` and leaves `+` as it is.
fn query_unescape(s: &str) -> Option<String> {
    let mut out = Vec::with_capacity(s.len());
    let mut bytes = s.bytes();
    while let Some(b) = bytes.next() {
        match b {
            b'%' => {
                let hex = [bytes.next()?, bytes.next()?];
                out.push(u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?);
            }
            _ => out.push(b),
        }
    }
    String::from_utf8(out).ok()
}

/// `POST /v1/sounds?name=...`, the audio streamed from the connection.
/// Checks the token before reading any of the body.
fn upload_tone<R: Read>(app: &App, req: &Request, body: R, len: u64, now_ms: u64) -> Reply {
    if authenticate(app, req, now_ms).is_none() {
        return err(401, "unauthorized");
    }
    let Some(name) = query_param(&req.query, "name").and_then(query_unescape) else {
        return err(400, "expected ?name=");
    };
    tone_reply(app, app.speaker.tones.add(&name, body, len).map(|t| tone_json(&t)))
}

const LABELS: &str = "/v1/presence/labels";
const LABELS_TEXT: &str = "/v1/presence/labels.txt";
const LABELS_ONE: &str = "/v1/presence/labels/";

/// Presence labels: "in bed" / "out of bed" taps (`labels.rs`). They change
/// nothing on the bed, so they work in shadow mode too.
fn labels_route(app: &App, m: &str, path: &str, query: &str, body: &[u8], device: &str, now_ms: u64) -> Reply {
    let now = i64::try_from(now_ms).unwrap_or(i64::MAX);
    match (m, path) {
        ("POST", LABELS) => {
            let new: crate::labels::NewLabel = match serde_json::from_slice(body) {
                Ok(n) => n,
                Err(e) => return err(400, &format!("expected {{\"side\":\"left\",\"state\":\"in\"}}: {e}")),
            };
            let at = match new.time(now) {
                Ok(at) => at,
                Err(e) => return err(400, &e),
            };
            match app.store.add_label(new.side, new.state, at, device, now) {
                Ok(label) => ok(&json!({ "label": label })),
                Err(e) => err(500, &e.to_string()),
            }
        }
        ("GET", LABELS) => {
            let limit = query_param(query, "limit")
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(100)
                .min(crate::labels::MAX_LIMIT);
            let since = query_param(query, "sinceMs").and_then(|v| v.parse().ok()).unwrap_or(0);
            match app.store.labels(since, limit) {
                Ok(labels) => ok(&json!({ "labels": labels })),
                Err(e) => err(500, &e.to_string()),
            }
        }
        ("GET", LABELS_TEXT) => match app.store.labels_text() {
            Ok(text) => Reply::Text(text),
            Err(e) => err(500, &e.to_string()),
        },
        ("DELETE", p) if p.starts_with(LABELS_ONE) => {
            let Ok(id) = p[LABELS_ONE.len()..].parse::<i64>() else {
                return err(404, "not found");
            };
            match app.store.remove_label(id) {
                Ok(Some(label)) => ok(&json!({ "removed": label })),
                Ok(None) => err(404, "no such label"),
                Err(e) => err(500, &e.to_string()),
            }
        }
        (_, p) if p.starts_with(LABELS_ONE) && p[LABELS_ONE.len()..].parse::<i64>().is_err() => err(404, "not found"),
        _ => err(405, "method not allowed"),
    }
}

const IMPORTS: &str = "/v1/imports/eight-sleep";
const IMPORTS_PROFILE: &str = "/v1/imports/eight-sleep/";

/// A query parameter's raw value.
fn query_param<'a>(query: &'a str, name: &str) -> Option<&'a str> {
    query.split('&').find_map(|kv| kv.split_once('=').filter(|(k, _)| *k == name).map(|(_, v)| v))
}

/// Nights imported from Eight Sleep, per profile (`imports.rs`, `docs/IMPORT.md`).
fn imports_route(app: &App, m: &str, path: &str, query: &str, body: &[u8]) -> Reply {
    use crate::imports::{self, Upload};
    if path == IMPORTS {
        return match m {
            "POST" => {
                let upload: Upload = match serde_json::from_slice(body) {
                    Ok(u) => u,
                    Err(e) => return err(400, &format!("bad import: {e}")),
                };
                match imports::save(&app.dir, &upload) {
                    Ok(n) => {
                        eprintln!("bedussi-hub: imported {n} Eight Sleep nights for profile {}", upload.profile_id);
                        ok(&json!({"saved": n}))
                    }
                    Err((code, e)) => err(code, &e),
                }
            }
            "GET" => match imports::summaries(&app.dir) {
                Ok(profiles) => ok(&json!({"profiles": profiles})),
                Err(e) => err(500, &e.to_string()),
            },
            _ => err(405, "method not allowed"),
        };
    }
    let Some(profile) = imports::profile_dir_name(&path[IMPORTS_PROFILE.len()..]) else {
        return err(404, "not found");
    };
    match m {
        "GET" => {
            let limit = query_param(query, "limit").and_then(|v| v.parse().ok()).unwrap_or(30);
            let before = query_param(query, "before");
            match imports::list(&app.dir, &profile, limit, before) {
                Ok(nights) => ok(&json!({"nights": nights})),
                Err(e) => err(500, &e.to_string()),
            }
        }
        "DELETE" => match imports::remove(&app.dir, &profile) {
            Ok(n) => {
                eprintln!("bedussi-hub: removed {n} imported nights of profile {profile}");
                ok(&json!({"removed": n}))
            }
            Err(e) => err(500, &e.to_string()),
        },
        _ => err(405, "method not allowed"),
    }
}

/// Shows the scheduler's state in the API state.
pub fn publish(shared: &Shared, schedule: &Scheduler) {
    let mut view = schedule.view();
    for profile in &mut view.profiles {
        profile.extra.insert("revision".into(), profile.revision().into());
    }
    #[allow(clippy::cast_possible_wrap)]
    let now = crate::now_ms() as i64;
    view.next_alarms_ms = schedule.next_alarms(now);
    view.skipped_alarms = schedule.skipped_alarms(now);
    view.profile_stages = schedule.stages(now);
    view.sleep_verdicts = schedule.sleep_verdicts(now);
    shared.update(|s| s.set_schedule(view, crate::now_ms()));
}

/// Runs frank commands on the control thread and waits for frank's answer.
pub fn run_frank(control: &Mutex<Sender<control::Request>>, cmds: Vec<frank_proto::Command>) -> Result<(), (u16, String)> {
    if cmds.is_empty() {
        return Ok(());
    }
    let (tx, rx) = mpsc::channel();
    if lock(control).send(control::Request { cmds, reply: tx }).is_err() {
        return Err((503, "control thread is not running".into()));
    }
    match rx.recv_timeout(COMMAND_TIMEOUT) {
        Ok(Ok(())) => Ok(()),
        Ok(Err(e)) => Err((502, e)),
        Err(_) => Err((504, "frank did not answer in time".into())),
    }
}

const SHADOW: &str = "shadow mode: Eight Sleep's software is running the bed, so this hub only reads";

/// The scheduler retries a global stop until frank acknowledges it.
fn send_control(
    app: &App,
    control: &Mutex<Sender<control::Request>>,
    cmds: Vec<frank_proto::Command>,
) -> Result<(), (u16, String)> {
    let clear = matches!(cmds.as_slice(), [frank_proto::Command::AlarmClear]);
    run_frank(control, cmds)?;
    if clear {
        let mut schedule = lock(&app.schedule);
        schedule.alarm_cleared();
        schedule.save_runtime(crate::now_ms_i64());
    }
    Ok(())
}

/// Send each side independently: frank can accept one and reject the other.
/// A failed Off must leave that side's alarm armed.
fn manual_control(
    app: &App,
    control: &Mutex<Sender<control::Request>>,
    zone: control::Zone,
    cmd: &Cmd,
    limits: (i32, i32),
) -> Result<(), (u16, String)> {
    use control::Zone;
    use frank_proto::{Command, Side};

    let zone = lock(&app.schedule).manual_zone(zone);
    let live = app.shared.state().live;
    let mut clear = false;
    let mut result = Ok(());
    for &side in zone.sides() {
        let (single, was_on) = match side {
            Side::Left => (Zone::Left, live.left.is_on == Some(true)),
            Side::Right => (Zone::Right, live.right.is_on == Some(true)),
        };
        let was_on = was_on && !lock(&app.schedule).has_cancelled_wake(side);
        let mut cmds = Vec::new();
        let command = match *cmd {
            Cmd::SetPower { is_on, .. } => {
                if is_on && !was_on {
                    let level = lock(&app.schedule).start_level(side, None, crate::now_ms_i64(), limits);
                    cmds.push(Command::TempLevel { side, level: frank_proto::Level::clamped(level) });
                }
                Cmd::SetPower { zone: single, is_on }
            }
            Cmd::SetLevel { level, .. } => Cmd::SetLevel { zone: single, level },
            _ => unreachable!("manual power or temperature command"),
        };
        cmds.extend(control::frank_commands(&command, limits.0, limits.1).map_err(|e| (400, e))?);
        if matches!(command, Cmd::SetLevel { .. })
            && let Some(seconds) = lock(&app.schedule).duration_after_cooling(side, crate::now_ms_i64())
        {
            cmds.push(Command::TempDuration { side, seconds });
        }
        if let Err(error) = run_frank(control, cmds) {
            result = Err(error);
            break;
        }
        let now = crate::now_ms_i64();
        let mut schedule = lock(&app.schedule);
        if matches!(command, Cmd::SetPower { is_on: false, .. }) {
            clear |= schedule.turned_off(single, now);
        } else {
            schedule.manual(single);
            if !was_on || matches!(command, Cmd::SetPower { .. }) {
                schedule.turned_on(single, now);
            }
        }
        schedule.save_runtime(now);
        publish(&app.shared, &schedule);
    }
    if clear {
        send_control(app, control, vec![Command::AlarmClear])?;
    }
    result
}

/// `POST /v1/commands`. The MQTT bridge sends Home Assistant's commands
/// here too, so they get the same checks.
pub fn command(app: &App, body: &[u8]) -> Reply {
    let mut cmd: Cmd = match serde_json::from_slice(body) {
        Ok(c) => c,
        Err(e) => return err(400, &format!("bad command: {e}")),
    };
    let limits = app.shared.limits();
    // Profile edits can cancel snoozes. Serialize them with the tick that
    // writes runtime state, just like a manual alarm command.
    let profile_edit = matches!(cmd, Cmd::SaveProfile { .. } | Cmd::ClaimProfile { .. } | Cmd::DeleteProfile { .. });
    let edit = (profile_edit || matches!(cmd, Cmd::SetTimeZone { .. } | Cmd::CancelNap { .. }))
        .then(|| app.shared.dispatch());
    let now = crate::now_ms_i64();

    // Schedule changes are stored in either mode; the hub runs them once it
    // controls the bed.
    let stored = {
        let mut schedule = lock(&app.schedule);
        // Compare and save under the same lock, even for commands from MQTT.
        if let Cmd::SaveProfile { profile } | Cmd::ClaimProfile { profile, .. } = &mut cmd {
            let revision = profile.extra.remove("revision");
            let expected = match &revision {
                Some(serde_json::Value::String(s)) => Some(s.as_str()),
                None | Some(serde_json::Value::Null) => None,
                _ => return err(400, "The profile revision must be a string."),
            };
            if !schedule.matches_revision(&profile.id, expected) {
                if expected.is_none() {
                    return err(409, "Open this profile in an updated app before saving.");
                }
                return err(409, "This profile changed. Reopen it and try again.");
            }
        }
        if let Cmd::ClaimProfile { conflicts, .. } = &cmd
            && conflicts.iter().any(|owner| !schedule.matches_revision(&owner.id, Some(&owner.revision)))
        {
            return err(409, crate::schedule::OWNERS_CHANGED);
        }
        let result = match &cmd {
            Cmd::SaveProfile { profile } => Some(schedule.save_profile((**profile).clone(), limits)),
            Cmd::ClaimProfile { profile, conflicts } => {
                Some(schedule.claim_profile((**profile).clone(), conflicts, limits))
            }
            Cmd::DeleteProfile { id } => Some(schedule.delete_profile(id)),
            Cmd::SavePreset { preset } => Some(schedule.save_preset((**preset).clone())),
            Cmd::DeletePreset { id } => Some(schedule.delete_preset(id)),
            Cmd::CancelNap { profile_id } => Some(schedule.cancel_nap(profile_id)),
            Cmd::SetTimeZone { time_zone } => Some(schedule.set_time_zone(time_zone)),
            Cmd::SetDailyPrime(setting) => Some(schedule.set_daily_prime(*setting, now)),
            Cmd::SetNightStart { mode } => Some(schedule.set_night_start(*mode)),
            Cmd::SetTapAction { zone, gesture, action } => Some(schedule.set_tap_action(*zone, *gesture, *action)),
            _ => None,
        };
        if edit.is_some() && app.control.is_some() && matches!(result, Some(Ok(()))) {
            schedule.save_runtime(now);
        }
        if result.as_ref().is_some_and(|outcome| outcome.is_ok() || !profile_edit) {
            publish(&app.shared, &schedule);
        }
        if let (Cmd::SetTimeZone { time_zone }, Some(Ok(()))) = (&cmd, &result) {
            app.speaker.set_time_zone(Some(time_zone));
        }
        result
    };
    if let Some(result) = stored {
        return match result {
            Ok(()) => {
                eprintln!("bedussi-hub: {}", describe(&cmd));
                ok(&json!({"ok": true}))
            }
            Err(e) if e == "no such profile" || e == "no such preset" => err(404, &e),
            Err(e) if e.contains(crate::schedule::CONFLICT)
                || e == crate::schedule::OWNERS_CHANGED
                || e.starts_with(crate::schedule::NAME_TAKEN) => err(409, &e),
            Err(e) => err(400, &e),
        };
    }

    // The Base is Capybara's Bluetooth link, not frank's: it moves in either mode.
    if let Cmd::MoveBase { head, feet } = cmd {
        if !head.is_finite() || !feet.is_finite() {
            return err(400, "head and feet must be numbers");
        }
        let head = head.clamp(0.0, crate::base::MAX_HEAD);
        let feet = feet.clamp(0.0, crate::base::MAX_FEET);
        return match app.base.move_to(head, feet) {
            Ok(()) => {
                app.shared.update(|s| s.set_base_target(head, feet));
                eprintln!("bedussi-hub: Base to head {head}, feet {feet}");
                ok(&json!({"ok": true}))
            }
            Err(e) => err(502, &e),
        };
    }

    // The speaker works in either mode, like the Base.
    let speaker = match &cmd {
        Cmd::SetVolume { volume } => Some(app.speaker.set_volume(*volume)),
        Cmd::PlaySound { id, minutes } => Some(app.speaker.play(id, *minutes, crate::now_ms())),
        Cmd::StopSound => {
            app.speaker.stop();
            Some(Ok(()))
        }
        Cmd::SetEndel { enabled } => {
            app.speaker.set_endel(*enabled);
            Some(Ok(()))
        }
        _ => None,
    };
    if let Some(result) = speaker {
        crate::speaker::show(&app.shared, &app.speaker);
        return match result {
            Ok(()) => ok(&json!({"ok": true})),
            Err(e) if e.starts_with("unknown sound") || e.starts_with("minutes") => err(400, &e),
            Err(e) => err(502, &e),
        };
    }

    if cmd == Cmd::Unsupported {
        return err(501, "not supported by the hub yet");
    }
    let Some(control) = &app.control else {
        return err(409, SHADOW);
    };
    let _dispatch = app.shared.dispatch();
    let now = crate::now_ms_i64();
    if let Cmd::SetPower { zone, .. } | Cmd::SetLevel { zone, .. } = cmd {
        return match manual_control(app, control, zone, &cmd, limits) {
            Ok(()) => {
                eprintln!("bedussi-hub: {} done", describe(&cmd));
                ok(&json!({"ok": true}))
            }
            Err((code, e)) => err(code, &e),
        };
    }
    let cmds = if let Cmd::SetLedBrightness { level } = cmd {
        match app.shared.frank_settings() {
            Some(current) => vec![control::led_command(&current, level)],
            None => return err(502, "frank has not reported its settings yet"),
        }
    } else {
        let mut schedule = lock(&app.schedule);
        let effects: Result<Vec<Effect>, String> = match &cmd {
            Cmd::CoolFast { zone, minutes } => {
                schedule.frank_reported(app.shared.frank_report());
                let zone = schedule.manual_zone(*zone);
                Ok(schedule.cool_fast(zone, *minutes, now, limits))
            }
            Cmd::StartNap { profile_id, minutes } => schedule.start_nap(profile_id, *minutes, now),
            Cmd::StopAlarm { alarm_id: None } => {
                schedule.alarm_stopped(now);
                Ok(Vec::new())
            }
            _ => Ok(Vec::new()),
        };
        // One alarm's stop or snooze: frank stops vibrating only when that
        // alarm rang, since its stop has no side.
        let one_alarm = match &cmd {
            Cmd::StopAlarm { alarm_id: Some(id) } => Some(schedule.stop_alarm(id, now)),
            Cmd::SnoozeAlarm { alarm_id, minutes } => Some(schedule.snooze_alarm(alarm_id, *minutes, now)),
            _ => None,
        };
        let preview = match &cmd {
            Cmd::PreviewAlarm { zone, preview } => Some(schedule.preview(*zone, preview, now)),
            _ => None,
        };
        if matches!(cmd, Cmd::StopAlarm { .. } | Cmd::SnoozeAlarm { .. } | Cmd::StartNap { .. } | Cmd::CoolFast { .. }) {
            schedule.save_runtime(now);
        }
        publish(&app.shared, &schedule);
        if let Some(result) = preview {
            // The scheduler sends the vibration and sound within a second.
            return match result {
                Ok(()) => {
                    eprintln!("bedussi-hub: {}", describe(&cmd));
                    ok(&json!({"ok": true}))
                }
                Err(e) if e == crate::schedule::PREVIEW_BUSY => err(409, &e),
                Err(e) => err(400, &e),
            };
        }
        // Sides that a nap switches on start at the bedtime level;
        // frank would otherwise pick +10. Sides already on keep theirs.
        let starting: Vec<(frank_proto::Side, Option<&str>)> = match (&cmd, &effects) {
            (Cmd::StartNap { profile_id, .. }, Ok(e)) => e.iter().map(|e| (e.side, Some(profile_id.as_str()))).collect(),
            _ => Vec::new(),
        };
        let live = app.shared.state().live;
        let start_levels: Vec<frank_proto::Command> = starting
            .into_iter()
            .filter(|(side, _)| schedule.duration_after_cooling(*side, now).is_none())
            .filter(|(side, _)| match side {
                frank_proto::Side::Left => live.left.is_on != Some(true),
                frank_proto::Side::Right => live.right.is_on != Some(true),
            })
            .map(|(side, id)| frank_proto::Command::TempLevel {
                side,
                level: frank_proto::Level::clamped(schedule.start_level(side, id, now, limits)),
            })
            .collect();
        let cmds = match (one_alarm, effects) {
            (Some(effect), _) => effect.map(control::tap_commands).unwrap_or_default(),
            (None, Ok(e)) if !e.is_empty() => control::effect_commands(&e, limits.0, limits.1),
            (None, Ok(_)) => match control::frank_commands(&cmd, limits.0, limits.1) {
                Ok(c) => c,
                Err(e) => return err(400, &e),
            },
            (None, Err(e)) if e == "no such profile" => return err(404, &e),
            (None, Err(e)) => return err(400, &e),
        };
        start_levels.into_iter().chain(cmds).collect()
    };
    match send_control(app, control, cmds) {
        Ok(()) => {
            if let Cmd::SetLedBrightness { level } = cmd {
                if let Err(e) = control::save_led(&app.dir, level) {
                    eprintln!("bedussi-hub: cannot save the light level: {e}");
                }
            }
            eprintln!("bedussi-hub: {} done", describe(&cmd));
            ok(&json!({"ok": true}))
        }
        Err((code, e)) => err(code, &e),
    }
}

/// A log line for a command, without whole profiles.
fn describe(cmd: &Cmd) -> String {
    match cmd {
        Cmd::SaveProfile { profile } => format!("saved profile {:?}", profile.name),
        Cmd::ClaimProfile { profile, .. } => format!("activated profile {:?}", profile.name),
        Cmd::DeleteProfile { id } => format!("deleted profile {id}"),
        Cmd::SavePreset { preset } => format!("saved Base preset {:?}", preset.name),
        Cmd::DeletePreset { id } => format!("deleted Base preset {id}"),
        other => format!("command {other:?}"),
    }
}

fn status_text(code: u16) -> &'static str {
    match code {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        413 => "Content Too Large",
        501 => "Not Implemented",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        _ => "Internal Server Error",
    }
}

fn write_file<W: Write>(w: &mut W, path: &std::path::Path, name: &str) -> io::Result<()> {
    let mut f = std::fs::File::open(path)?;
    let len = f.metadata()?.len();
    write!(
        w,
        "HTTP/1.1 200 OK\r\nContent-Type: application/vnd.sqlite3\r\nContent-Disposition: attachment; filename=\"{name}\"\r\nCache-Control: no-store\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n"
    )?;
    io::copy(&mut f, w)?;
    w.flush()
}

fn write_text<W: Write>(w: &mut W, body: &str) -> io::Result<()> {
    write!(
        w,
        "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )?;
    w.flush()
}

fn write_json<W: Write>(w: &mut W, code: u16, body: &str) -> io::Result<()> {
    write!(
        w,
        "HTTP/1.1 {code} {}\r\nContent-Type: application/json\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        status_text(code),
        body.len()
    )?;
    w.flush()
}

fn handle(tcp: TcpStream, cfg: Arc<ServerConfig>, app: &App) -> io::Result<()> {
    tcp.set_read_timeout(Some(Duration::from_secs(10)))?;
    tcp.set_write_timeout(Some(Duration::from_secs(10)))?;
    let conn = ServerConnection::new(cfg).map_err(io::Error::other)?;
    let mut tls = StreamOwned::new(conn, tcp);
    let reply = {
        let mut r = BufReader::new(&mut tls);
        match read_head(&mut r) {
            Err(_) => None,
            Ok((req, len)) if req.method == "PUT" && req.path == UPDATE_PACKAGE => {
                Some(upload(app, &req, &mut r, len, crate::now_ms()))
            }
            Ok((req, len)) if req.method == "POST" && req.path == SOUNDS => {
                Some(upload_tone(app, &req, &mut r, len, crate::now_ms()))
            }
            Ok((_, len)) if len > MAX_BODY_BYTES as u64 => Some(err(413, "body too large")),
            Ok((mut req, len)) => {
                req.body = vec![0; usize::try_from(len).unwrap_or(0)];
                match r.read_exact(&mut req.body) {
                    Ok(()) => Some(route(app, &req, crate::now_ms())),
                    Err(_) => None,
                }
            }
        }
    };
    let result = match reply {
        None => write_json(&mut tls, 400, r#"{"error":"bad request"}"#),
        Some(reply) => match reply {
            Reply::Json(code, body) => write_json(&mut tls, code, &body),
            Reply::Events(device) => events(&mut tls, &app.shared, || lock(&app.devices).has(&device)),
            Reply::Raw(after, epoch, device) => crate::raw::stream(
                &mut tls,
                &app.raw,
                after,
                epoch.as_deref(),
                Duration::from_secs(15),
                || lock(&app.devices).has(&device),
            ),
            Reply::Serial(after, epoch, device) => crate::raw::stream(
                &mut tls,
                &app.serial,
                after,
                epoch.as_deref(),
                Duration::from_secs(15),
                || lock(&app.devices).has(&device),
            ),
            Reply::Text(body) => write_text(&mut tls, &body),
            Reply::TempFile(path, name) => {
                let r = write_file(&mut tls, &path, &name);
                let _ = std::fs::remove_file(&path);
                r
            }
        },
    };
    tls.conn.send_close_notify();
    let _ = tls.flush();
    result
}

/// Streams state until the client goes away or its device is revoked.
fn events<W: Write>(w: &mut W, shared: &Shared, paired: impl Fn() -> bool) -> io::Result<()> {
    w.write_all(
        b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nConnection: keep-alive\r\n\r\n",
    )?;
    let (mut body, mut seen) = shared.snapshot();
    loop {
        if !paired() {
            return Ok(());
        }
        w.write_all(format!("event: state\ndata: {body}\n\n").as_bytes())?;
        w.flush()?;
        // Coalesce bursts: at most one event a second.
        thread::sleep(Duration::from_secs(1));
        while !shared.wait_change(seen, Duration::from_secs(15)) {
            if !paired() {
                return Ok(());
            }
            w.write_all(b": keepalive\n\n")?;
            w.flush()?;
        }
        (body, seen) = shared.snapshot();
    }
}

/// Serves until the listener fails.
pub fn serve(listener: &TcpListener, cfg: &Arc<ServerConfig>, app: &Arc<App>) -> io::Error {
    let active = Arc::new(AtomicUsize::new(0));
    for conn in listener.incoming() {
        let Ok(stream) = conn else { continue };
        if active.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
            active.fetch_sub(1, Ordering::SeqCst);
            continue;
        }
        let (cfg, app, active) = (cfg.clone(), app.clone(), active.clone());
        thread::spawn(move || {
            let _ = handle(stream, cfg, &app);
            active.fetch_sub(1, Ordering::SeqCst);
        });
    }
    io::Error::other("listener closed")
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::files;
    use crate::state::Mode;
    use std::io::Cursor;

    fn req(raw: &str) -> Request {
        read_request(&mut Cursor::new(raw.as_bytes())).unwrap()
    }

    #[test]
    fn prime_uses_fresh_readings_on_both_sides() {
        use crate::schedule::Presence::{Empty, Occupied, Unknown};
        use presence::detect::State;

        let shared = app(None).shared;
        let now = 100_000;
        assert_eq!(shared.prime_conditions(now).presence, [Unknown; 2]);
        shared.update(|s| {
            s.presence.left.state = State::Out;
            s.presence.right.state = State::In;
            s.presence.left.at_ms = Some(now - 10_000);
            s.presence.right.at_ms = Some(now - 10_000);
            true
        });
        assert_eq!(shared.prime_conditions(now).presence, [Empty, Occupied]);
        assert_eq!(shared.prime_conditions(now - 20_000).presence, [Unknown; 2]);
        assert_eq!(shared.prime_conditions(now + crate::sessions::DEBOUNCE_MS).presence, [Unknown; 2]);
    }

    #[test]
    fn parses_request() {
        let r = req("POST /v1/pair?x=1 HTTP/1.1\r\nHost: 10.0.0.2:8790\r\nauthorization: Bearer  abc \r\nContent-Length: 2\r\n\r\n{}");
        assert_eq!(r.method, "POST");
        assert_eq!(r.path, "/v1/pair");
        assert_eq!(r.query, "x=1");
        assert_eq!(r.bearer.as_deref(), Some("abc"));
        assert_eq!(r.host.as_deref(), Some("10.0.0.2:8790"));
        assert_eq!(r.body, b"{}");
        assert!(read_request(&mut Cursor::new(&b"GET\r\n\r\n"[..])).is_err());
        assert!(read_request(&mut Cursor::new(&b"GET / HTTP/1.1\r\n"[..])).is_err());
        let huge = format!("GET / HTTP/1.1\r\nX: {}\r\n\r\n", "a".repeat(9000));
        assert!(read_request(&mut Cursor::new(huge.as_bytes())).is_err());
        assert!(read_request(&mut Cursor::new(&b"POST / HTTP/1.1\r\nContent-Length: 999999\r\n\r\n"[..])).is_err());
        assert!(read_request(&mut Cursor::new(&b"POST / HTTP/1.1\r\nContent-Length: 5\r\n\r\nab"[..])).is_err());
    }

    pub(crate) fn app(control: Option<Sender<control::Request>>) -> App {
        let dir = files::test_dir("api");
        App {
            shared: Shared::new(HubState::new("pod".into(), if control.is_some() { Mode::Control } else { Mode::Shadow })),
            devices: Mutex::new(Devices::load(&dir).unwrap()),
            control: control.map(Mutex::new),
            schedule: Arc::new(Mutex::new(Scheduler::load(&dir, 0).unwrap())),
            base: Arc::new(crate::base::Base::new()),
            speaker: Arc::new(crate::speaker::Speaker::new(&dir)),
            store: Arc::new(crate::store::Store::open(&dir).unwrap()),
            presence: Arc::new(Mutex::new(crate::occupancy::Occupancy::load(&dir, presence::Config::default()))),
            mqtt: Arc::new(crate::mqtt::Mqtt::load(&dir, &"ab".repeat(32))),
            dir,
            port: 8790,
            fingerprint: "ab".repeat(32),
            update_lock: Mutex::new(()),
            spawn_guard: crate::update::tests::no_guard,
            journal: crate::admin::tests::fake_journal,
            restart: crate::admin::tests::no_restart,
            raw: crate::raw::Feed::new("test".into()),
            serial: crate::raw::Feed::new("test".into()),
        }
    }

    fn call(app: &App, m: &str, p: &str, bearer: Option<&str>, body: &str) -> (u16, serde_json::Value) {
        let r = Request {
            method: m.into(),
            path: p.split('?').next().unwrap_or_default().into(),
            bearer: bearer.map(Into::into),
            host: Some("10.0.0.2:8790".into()),
            query: p.split_once('?').map(|(_, q)| q.to_owned()).unwrap_or_default(),
            body: body.as_bytes().to_vec(),
        };
        match route(app, &r, 1000) {
            Reply::Json(c, b) => (c, serde_json::from_str(&b).unwrap()),
            Reply::Events(_) => (0, serde_json::Value::Null),
            Reply::Raw(after, epoch, _) => (1, json!({"after": after, "epoch": epoch})),
            Reply::Serial(after, epoch, _) => (2, json!({"after": after, "epoch": epoch})),
            Reply::Text(t) => (200, serde_json::Value::String(t)),
            Reply::TempFile(p, _) => {
                let ok = p.exists();
                let _ = std::fs::remove_file(&p);
                (if ok { 200 } else { 500 }, serde_json::Value::Null)
            }
        }
    }

    fn paired(app: &App) -> String {
        let code = devices::create_code(&app.dir, 900).unwrap().code;
        let (c, v) = call(app, "POST", "/v1/pair", None, &format!(r#"{{"code":"{code}","deviceName":"phone"}}"#));
        assert_eq!(c, 200);
        v["token"].as_str().unwrap().to_owned()
    }

    #[test]
    fn logs_route() {
        let mut a = app(None);
        let t = paired(&a);
        assert_eq!(call(&a, "GET", "/v1/logs", None, "").0, 401);
        assert_eq!(call(&a, "POST", "/v1/logs", Some(&t), "").0, 405);
        assert_eq!(call(&a, "GET", "/v1/logs?lines=many", Some(&t), "").0, 400);
        let (c, v) = call(&a, "GET", "/v1/logs?lines=2", Some(&t), "");
        assert_eq!(c, 200, "{v}");
        assert_eq!(v["lines"].as_array().unwrap().len(), 2);
        assert!(v["lines"][1].as_str().unwrap().ends_with("line 1"));
        assert!(v["journalError"].is_null());
        assert_eq!(v["mode"], "shadow");
        assert_eq!(v["nowMs"], 1000);
        assert!(v["frank"]["up"].is_null());
        assert!(v["frank"].get("heartbeatMs").is_some());
        // A journal that can't be read still answers, saying why.
        a.journal = |_| Err(io::Error::other("no journal here"));
        let (c, v) = call(&a, "GET", "/v1/logs", Some(&t), "");
        assert_eq!(c, 200);
        assert_eq!(v["lines"].as_array().unwrap().len(), 0);
        assert_eq!(v["journalError"], "no journal here");
    }

    fn tone_request(bearer: Option<&str>, query: &str) -> Request {
        Request {
            method: "POST".into(),
            path: SOUNDS.into(),
            bearer: bearer.map(Into::into),
            host: None,
            query: query.into(),
            body: Vec::new(),
        }
    }

    fn json_of(r: Reply) -> (u16, serde_json::Value) {
        match r {
            Reply::Json(c, b) => (c, serde_json::from_str(&b).unwrap()),
            _ => panic!("not json"),
        }
    }

    #[test]
    fn sounds_routes() {
        assert_eq!(query_unescape("C++%20birds%20%C3%A9").as_deref(), Some("C++ birds é"));
        assert_eq!(query_unescape("bad%2"), None);
        let a = app(None);
        let t = paired(&a);
        let audio = b"not audio";
        assert_eq!(json_of(upload_tone(&a, &tone_request(None, "name=x"), &audio[..], 9, 1000)).0, 401);
        assert_eq!(json_of(upload_tone(&a, &tone_request(Some(&t), ""), &audio[..], 9, 1000)).0, 400);
        assert_eq!(call(&a, "GET", "/v1/sounds", Some(&t), "").0, 405);
        assert_eq!(call(&a, "PATCH", "/v1/sounds/custom-x", Some(&t), r#"{"name":"y"}"#).0, 404);
        assert_eq!(call(&a, "PATCH", "/v1/sounds/custom-x", Some(&t), "{}").0, 400);
        assert_eq!(call(&a, "DELETE", "/v1/sounds/custom-x", Some(&t), "").0, 404);
        assert_eq!(call(&a, "DELETE", "/v1/sounds/custom-x", None, "").0, 401);

        // A real upload, when ffmpeg is installed.
        let wav = a.dir.join("in.wav");
        let made = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i", "sine=f=660:d=2"])
            .arg(&wav)
            .status()
            .is_ok_and(|s| s.success());
        if !made {
            return;
        }
        let bytes = std::fs::read(&wav).unwrap();
        let (c, v) = json_of(upload_tone(&a, &tone_request(Some(&t), "name=Wake%20up"), &bytes[..], bytes.len() as u64, 1000));
        assert_eq!(c, 200, "{v}");
        assert_eq!(v["sound"]["name"], "Wake up");
        assert_eq!(v["sound"]["custom"], true);
        let id = v["sound"]["id"].as_str().unwrap().to_owned();
        let tones = a.speaker.view(None).alarm_tones;
        assert!(tones.iter().any(|s| s.id == id && s.custom));
        let (c, v) = call(&a, "PATCH", &format!("/v1/sounds/{id}"), Some(&t), r#"{"name":"Rise and shine"}"#);
        assert_eq!((c, v["sound"]["name"].as_str()), (200, Some("Rise and shine")));
        assert_eq!(call(&a, "DELETE", &format!("/v1/sounds/{id}"), Some(&t), "").0, 200);
        assert!(!a.speaker.view(None).alarm_tones.iter().any(|s| s.custom));
    }

    #[test]
    fn restart_route() {
        let mut a = app(None);
        let t = paired(&a);
        assert_eq!(call(&a, "POST", "/v1/restart", None, "").0, 401);
        assert_eq!(call(&a, "GET", "/v1/restart", Some(&t), "").0, 405);
        let (c, v) = call(&a, "POST", "/v1/restart", Some(&t), "");
        assert_eq!(c, 202, "{v}");
        assert_eq!(v["restarting"], true);
        a.restart = || Err(io::Error::other("systemd-run missing"));
        let (c, v) = call(&a, "POST", "/v1/restart", Some(&t), "");
        assert_eq!(c, 500);
        assert!(v["error"].as_str().unwrap().contains("systemd-run missing"));
        // While an update switches, the guard owns restarts.
        a.restart = crate::admin::tests::no_restart;
        let update = a.dir.join("update");
        std::fs::create_dir_all(&update).unwrap();
        std::fs::write(
            update.join("pending.json"),
            r#"{"kind":"install","from":"0.1.0","to":"0.2.0","startedMs":0,"deadlineMs":90000}"#,
        )
        .unwrap();
        let (c, v) = call(&a, "POST", "/v1/restart", Some(&t), "");
        assert_eq!(c, 409, "{v}");
    }

    #[test]
    fn sleep_verdicts_route() {
        let a = app(None);
        let t = paired(&a);
        let p = "/v1/sleep/verdicts";
        assert_eq!(call(&a, "POST", p, None, "{}").0, 401);
        assert_eq!(call(&a, "GET", p, Some(&t), "").0, 405);
        assert_eq!(call(&a, "POST", p, Some(&t), "{}").0, 400);
        assert_eq!(call(&a, "POST", p, Some(&t), r#"{"verdicts":[{"side":"both","state":"asleep","atMs":1000}]}"#).0, 400);
        assert_eq!(call(&a, "POST", p, Some(&t), r#"{"verdicts":[{"side":"left","state":"dozing","atMs":1000}]}"#).0, 400);
        // Route time is 1 s. One fresh verdict, one from too far ahead.
        let body = r#"{"detector":"still-15","verdicts":[
            {"side":"left","state":"asleep","sinceMs":400,"atMs":900},
            {"side":"right","state":"awake","atMs":120000}]}"#;
        let (c, v) = call(&a, "POST", p, Some(&t), body);
        assert_eq!((c, v["accepted"].as_i64(), v["ignored"].as_i64()), (200, Some(1), Some(1)), "{v}");
        let got = lock(&a.schedule).sleep_verdicts(1000);
        assert_eq!(serde_json::to_value(got).unwrap(), json!([{"state": "asleep", "sinceMs": 400, "atMs": 900}, null]));
    }

    #[test]
    fn calibrate_now_route() {
        let a = app(None);
        let t = paired(&a);
        let p = "/v1/presence/calibrate";
        assert_eq!(call(&a, "POST", p, None, "").0, 401);
        assert_eq!(call(&a, "GET", p, Some(&t), "").0, 405);
        assert_eq!(call(&a, "POST", p, Some(&t), r#"{"side":"middle"}"#).0, 400);
        let (c, v) = call(&a, "POST", p, Some(&t), "");
        assert_eq!(c, 409, "{v}");
        // Five empty minutes on the left, ending now (route time is 1 s).
        let buckets = (-30..0)
            .map(|k| {
                let mut b = presence::bucket::Bucket::new(presence::Side::Left, k * 10_000, false);
                b.add_cap([1000.0, 1200.0, 1500.0]);
                b
            })
            .collect();
        lock(&a.presence).seed(buckets);
        assert_eq!(call(&a, "POST", p, Some(&t), r#"{"side":"right"}"#).0, 409);
        let (c, v) = call(&a, "POST", p, Some(&t), r#"{"side":"left"}"#);
        assert_eq!(c, 200, "{v}");
        assert_eq!(v["left"]["calibration"]["manual"], true);
        assert!(v["right"]["calibration"].is_null());
        let (_, s) = call(&a, "GET", "/v1/state", Some(&t), "");
        assert_eq!(s["presence"]["left"]["why"], "noCap");
        assert_eq!(s["presence"]["uncalibrated"], true);
        assert_eq!(s["nextAlarmsMs"], json!([null, null]), "no time zone, no alarm");
        assert_eq!(s["skippedAlarms"], json!([]));
    }

    #[test]
    fn pairing_and_auth() {
        let a = app(None);
        assert_eq!(call(&a, "GET", "/v1/health", None, "").0, 200);
        assert_eq!(call(&a, "GET", "/v1/state", None, "").0, 401);
        assert_eq!(call(&a, "GET", "/nope", None, "").0, 401);
        assert_eq!(call(&a, "POST", "/v1/pair", None, r#"{"code":"x","deviceName":"p"}"#).0, 403);
        assert_eq!(call(&a, "POST", "/v1/pair", None, "nonsense").0, 400);
        let t = paired(&a);
        assert_eq!(call(&a, "GET", "/v1/state", Some(&t), "").0, 200);
        assert_eq!(call(&a, "GET", "/v1/events", Some(&t), "").0, 0);
        assert_eq!(call(&a, "GET", "/v1/raw", None, "").0, 401);
        assert_eq!(call(&a, "POST", "/v1/raw", Some(&t), "").0, 405);
        assert_eq!(call(&a, "GET", "/v1/raw?after=x", Some(&t), "").0, 400);
        assert_eq!(call(&a, "GET", "/v1/serial", None, "").0, 401);
        assert_eq!(call(&a, "POST", "/v1/serial", Some(&t), "").0, 405);
        assert_eq!(call(&a, "GET", "/v1/serial?after=7&epoch=ab", Some(&t), ""), (2, json!({"after": 7, "epoch": "ab"})));
        let (c, v) = call(&a, "GET", "/v1/raw?after=41&epoch=abc", Some(&t), "");
        assert_eq!((c, v["after"].as_u64(), v["epoch"].as_str()), (1, Some(41), Some("abc")));
        assert_eq!(call(&a, "GET", "/v1/export", Some(&t), "").0, 200);
        assert_eq!(call(&a, "GET", "/v1/export", None, "").0, 401);
        let (c, v) = call(&a, "GET", "/v1/storage", Some(&t), "");
        assert_eq!((c, v["retentionDays"].as_i64()), (200, Some(30)));
        assert_eq!(call(&a, "GET", "/nope", Some(&t), "").0, 404);
        assert_eq!(call(&a, "PUT", "/v1/state", Some(&t), "").0, 405);

        // A paired phone can invite another, with a QR URL for this host.
        let (c, v) = call(&a, "POST", "/v1/pairing-codes", Some(&t), "");
        assert_eq!(c, 200);
        let url = v["url"].as_str().unwrap();
        assert!(url.starts_with("bedussi://pair?host=10.0.0.2&port=8790&fp=abab"), "{url}");
        let short = v["shortCode"].as_str().unwrap();
        assert!(short.len() == 6 && short.bytes().all(|b| b.is_ascii_digit()), "{short}");
        let (c, v) = call(&a, "POST", "/v1/pair", None, &format!(r#"{{"code":"{}","deviceName":"second"}}"#, v["code"].as_str().unwrap()));
        assert_eq!(c, 200);
        let second = v["deviceId"].as_str().unwrap().to_owned();

        let (_, v) = call(&a, "GET", "/v1/devices", Some(&t), "");
        assert_eq!(v["devices"].as_array().unwrap().len(), 2);
        assert!(v.to_string().find("tokenSha256").is_none());
        assert_eq!(call(&a, "DELETE", &format!("/v1/devices/{second}"), Some(&t), "").0, 200);
        assert_eq!(call(&a, "DELETE", &format!("/v1/devices/{second}"), Some(&t), "").0, 404);
    }

    #[test]
    fn commands_in_shadow_and_control() {
        let a = app(None);
        let t = paired(&a);
        let set = r#"{"type":"setLevel","zone":"left","level":-20}"#;
        assert_eq!(call(&a, "POST", "/v1/commands", Some(&t), set).0, 409);

        let (tx, rx) = mpsc::channel::<control::Request>();
        let a = app(Some(tx));
        let t = paired(&a);
        let worker = thread::spawn(move || {
            let r = rx.recv().unwrap();
            assert_eq!(
                r.cmds,
                [frank_proto::Command::TempLevel { side: frank_proto::Side::Left, level: frank_proto::Level::clamped(-20) }]
            );
            r.reply.send(Ok(())).unwrap();
            let r = rx.recv().unwrap();
            r.reply.send(Err("frank is not connected".into())).unwrap();
        });
        assert_eq!(call(&a, "POST", "/v1/commands", Some(&t), set).0, 200);
        let (c, v) = call(&a, "POST", "/v1/commands", Some(&t), set);
        assert_eq!((c, v["error"].as_str()), (502, Some("frank is not connected")));
        worker.join().unwrap();
        assert_eq!(call(&a, "POST", "/v1/commands", Some(&t), r#"{"type":"dance"}"#).0, 501);
        assert_eq!(call(&a, "POST", "/v1/commands", Some(&t), r#"{"type":"setLevel"}"#).0, 400);
    }

    #[test]
    fn cool_fast_command_restores_a_nap_after_an_immediate_restart_without_a_time_zone() {
        use frank_proto::status::{DeviceStatus, SideStatus};
        use frank_proto::{Command, Side};

        let (tx, rx) = mpsc::channel::<control::Request>();
        let a = app(Some(tx));
        let token = paired(&a);
        let limits = a.shared.limits();
        let start = crate::now_ms_i64();
        {
            let mut s = lock(&a.schedule);
            s.save_profile(crate::schedule::tests::alex("left"), limits).unwrap();
            s.start_nap("A1", 60, start).unwrap();
        }
        let status = DeviceStatus {
            left: SideStatus { target_level: Some(-30), current_level: None, seconds_remaining: Some(3600) },
            ..DeviceStatus::default()
        };
        a.shared.update(|state| state.apply_status(&status, 1));
        let worker = thread::spawn(move || {
            let request = rx.recv().unwrap();
            request.reply.send(Ok(())).unwrap();
            request.cmds
        });
        let body = r#"{"type":"coolFast","zone":"left","minutes":5}"#;
        assert_eq!(call(&a, "POST", "/v1/commands", Some(&token), body).0, 200);
        let side = Side::Left;
        assert_eq!(worker.join().unwrap(), [
            Command::TempLevel { side, level: frank_proto::Level::clamped(limits.0) },
            Command::TempDuration { side, seconds: 300 },
        ]);

        // The command succeeded, but the scheduler has not ticked since.
        let now = crate::now_ms_i64();
        let mut restarted = Scheduler::load(&a.dir, now).unwrap();
        restarted.restore_runtime(&a.dir, None, now);
        assert!(restarted.tz().is_none());
        let end = lock(&a.schedule).view().cool_fast_until_ms[0].unwrap();
        assert_eq!(restarted.view().cool_fast_until_ms[0], Some(end));
        assert!(restarted.tick(end - 1, limits).0.is_empty());
        let resumed = restarted.tick(start + 6 * 60_000, limits).0;
        assert_eq!(resumed, [Effect { side, level: Some(-30), seconds: 54 * 60 }]);
        assert!(restarted.view().alarms.is_empty());
        restarted.tick(start + 60 * 60_000, limits);
        assert!(restarted.view().alarms[0].is_nap);
    }

    #[test]
    fn only_a_successful_off_cancels_that_sides_wake_across_restart() {
        use frank_proto::{Command, Side};
        let (tx, rx) = mpsc::channel::<control::Request>();
        let a = app(Some(tx));
        let token = paired(&a);
        let now = crate::now_ms_i64();
        let fire = (now / 60_000 + 3) * 60_000;
        let mut profile = crate::schedule::tests::alex("both");
        profile.routines = Some(vec![]);
        profile.alarms[0].weekdays.clear();
        profile.alarms[0].time.minutes = i32::try_from(fire / 60_000 % 1440).unwrap();
        let limits = a.shared.limits();
        {
            let mut s = lock(&a.schedule);
            s.set_time_zone("UTC").unwrap();
            s.save_profile(profile, limits).unwrap();
            s.hold(now - 1000);
            s.tick(now, limits);
        }
        let worker = thread::spawn(move || {
            for side in Side::BOTH {
                let request = rx.recv().unwrap();
                assert_eq!(request.cmds, [Command::TempDuration { side, seconds: 0 }]);
                let reply = if side == Side::Left { Ok(()) } else { Err("disconnected".into()) };
                request.reply.send(reply).unwrap();
            }
        });
        let body = r#"{"type":"setPower","zone":"left","isOn":false}"#;
        assert_eq!(call(&a, "POST", "/v1/commands", Some(&token), body).0, 502);
        worker.join().unwrap();
        assert_eq!(lock(&a.schedule).next_alarms(now), [None, Some(fire)]);
        let state = || call(&a, "GET", "/v1/state", Some(&token), "").1;
        assert_eq!(state()["skippedAlarms"], json!([]));
        let mut restarted = Scheduler::load(&a.dir, now).unwrap();
        restarted.restore_runtime(&a.dir, None, now);
        {
            let mut schedule = lock(&a.schedule);
            schedule.turned_off(crate::control::Zone::Right, now);
            publish(&a.shared, &schedule);
        }
        let skipped = state()["skippedAlarms"].clone();
        assert_eq!(skipped[0]["profileId"], "A1");
        assert_eq!(skipped[0]["alarmId"], "W1");
        assert_eq!(skipped[0]["fireMs"], fire);
        assert_eq!(skipped[0]["nextWeekMs"], json!(null));
        restarted.tick(fire, limits);
        let buzzes = restarted.take_buzzes();
        assert_eq!(buzzes.len(), 1);
        assert_eq!(buzzes[0].side, Side::Right);
    }

    #[test]
    fn power_off_clears_vibration_and_persists_the_stop_before_reply() {
        for accepted in [false, true] {
            power_off_during_vibration(accepted);
        }
    }

    fn power_off_during_vibration(accepted: bool) {
        use frank_proto::{Command, Side};
        let (tx, rx) = mpsc::channel::<control::Request>();
        let a = app(Some(tx));
        let token = paired(&a);
        let now = crate::now_ms_i64();
        let mut p = crate::schedule::tests::alex("left");
        p.alarms[0].time.minutes = i32::try_from(now / 60_000 % 1440).unwrap();
        p.alarms[0].weekdays.clear();
        {
            let mut s = lock(&a.schedule);
            s.set_time_zone("UTC").unwrap();
            s.save_profile(p, a.shared.limits()).unwrap();
            s.hold(now - 60_000);
            s.tick(now, a.shared.limits());
            assert_eq!(s.take_buzzes().len(), 1);
        }
        let worker = thread::spawn(move || {
            for command in [Command::TempDuration { side: Side::Left, seconds: 0 }, Command::AlarmClear] {
                let request = rx.recv().unwrap();
                let failed = command == Command::AlarmClear && !accepted;
                assert_eq!(request.cmds, [command]);
                request.reply.send(if failed { Err("disconnected".into()) } else { Ok(()) }).unwrap();
            }
        });
        let body = r#"{"type":"setPower","zone":"left","isOn":false}"#;
        let status = call(&a, "POST", "/v1/commands", Some(&token), body).0;
        assert_eq!(status, if accepted { 200 } else { 502 });
        worker.join().unwrap();
        let mut restarted = Scheduler::load(&a.dir, now).unwrap();
        restarted.restore_runtime(&a.dir, None, now);
        assert_eq!(restarted.retry_alarm_clear(now + 1000), !accepted);
        restarted.tick(now + 1000, a.shared.limits());
        assert!(restarted.view().alarms.is_empty());
        assert!(restarted.take_buzzes().is_empty());
    }

    #[test]
    fn frank_is_reported_to_the_schedule_only_when_it_can_be_trusted() {
        use frank_proto::status::{DeviceStatus, SideStatus};
        let status = DeviceStatus {
            left: SideStatus { target_level: Some(-20), current_level: None, seconds_remaining: Some(900) },
            right: SideStatus { target_level: Some(27), current_level: Some(27), seconds_remaining: Some(0) },
            priming: Some(false),
            ..DeviceStatus::default()
        };
        // Shadow mode: never, whatever the state holds.
        let shadow = Shared::new(HubState::new("pod".into(), Mode::Shadow));
        shadow.update(|s| s.apply_status(&status, 1));
        assert_eq!(shadow.frank_report(), None);
        // Control mode: not before frank's first status, nor once it is gone.
        let shared = Shared::new(HubState::new("pod".into(), Mode::Control));
        assert_eq!(shared.frank_report(), None);
        shared.update(|s| s.apply_status(&status, 1));
        let r = shared.frank_report().unwrap();
        assert_eq!(r.priming, Some(false));
        assert_eq!((r.sides[0].is_on, r.sides[0].target_level), (Some(true), Some(-20)));
        assert_eq!((r.sides[1].is_on, r.sides[1].target_level), (Some(false), Some(27)));
        shared.update(|s| s.set_frank_connected(false));
        assert_eq!(shared.frank_report(), None);
    }

    #[test]
    fn stale_saves_cannot_restore_disabled_alarms_or_undo_a_rename() {
        for disable_first in [true, false] {
            let a = app(None);
            let token = paired(&a);
            let state = || call(&a, "GET", "/v1/state", Some(&token), "").1["profiles"][0].clone();
            let save = |profile: &serde_json::Value| {
                let body = json!({"type":"saveProfile","profile":profile});
                call(&a, "POST", "/v1/commands", Some(&token), &body.to_string()).0
            };
            let original = json!(crate::schedule::tests::alex("left"));
            assert_eq!(save(&original), 200);
            let mut first = state();
            let mut second = first.clone();
            let (disable, rename) = if disable_first { (&mut first, &mut second) } else { (&mut second, &mut first) };
            disable["alarms"][0]["isEnabled"] = false.into();
            rename["name"] = "Sam".into();
            assert_eq!(save(&first), 200);
            assert_eq!(save(&second), 409);
            assert_eq!(save(&original), 409);
            let mut latest = state();
            assert_eq!(latest["name"], first["name"]);
            assert_eq!(latest["alarms"], first["alarms"]);
            assert_ne!(latest["revision"], first["revision"]);

            // The current revision survives restart. Reapply only the intended edit.
            *lock(&a.schedule) = Scheduler::load(&a.dir, crate::now_ms_i64()).unwrap();
            latest["name"] = "Sam".into();
            latest["alarms"][0]["isEnabled"] = false.into();
            assert_eq!(save(&latest), 200);
            assert_eq!(state()["alarms"][0]["isEnabled"], false);
            assert_eq!(state()["name"], "Sam");
            let deleted = state();
            assert_eq!(call(&a, "POST", "/v1/commands", Some(&token), r#"{"type":"deleteProfile","id":"A1"}"#).0, 200);
            assert_eq!(save(&deleted), 409);
            assert!(state().is_null());
        }
    }

    #[test]
    fn failed_alarm_removal_keeps_the_same_revision_live_and_on_disk() {
        let a = app(None);
        let token = paired(&a);
        let state = || call(&a, "GET", "/v1/state", Some(&token), "").1["profiles"][0].clone();
        let save = |profile: &serde_json::Value| {
            let body = json!({"type":"saveProfile","profile":profile});
            call(&a, "POST", "/v1/commands", Some(&token), &body.to_string())
        };
        assert_eq!(save(&json!(crate::schedule::tests::alex("left"))).0, 200);
        let saved = state();
        let mut draft = saved.clone();
        draft["alarms"] = json!([]);
        let tmp = a.dir.join("schedule.tmp");
        std::fs::create_dir(&tmp).unwrap();
        let (status, error) = save(&draft);
        assert_eq!(status, 400);
        assert!(error["error"].as_str().unwrap().starts_with("saving the schedule:"));
        assert_eq!(state(), saved);
        assert_eq!(lock(&a.schedule).view().profiles[0].alarms.len(), 1);
        *lock(&a.schedule) = Scheduler::load(&a.dir, crate::now_ms_i64()).unwrap();
        publish(&a.shared, &lock(&a.schedule));
        assert_eq!(state(), saved);
        std::fs::remove_dir(tmp).unwrap();
        assert_eq!(save(&draft).0, 200);
        assert_eq!(state()["alarms"], json!([]));
    }

    #[test]
    fn a_consumed_alarm_invalidates_an_open_profile_editor() {
        let a = app(None);
        let mut s = lock(&a.schedule);
        let limits = a.shared.limits();
        s.set_time_zone("UTC").unwrap();
        let mut p = crate::schedule::tests::alex("left");
        p.alarms[0].weekdays.clear();
        s.save_profile(p, limits).unwrap();
        let fire = 7 * 60 * 60 * 1000;
        s.hold(fire - 1000);
        publish(&a.shared, &s);
        let mut draft = a.shared.state().schedule.profiles[0].clone();
        draft.name = "New name".into();
        s.tick(fire, limits);
        drop(s);
        let body = json!({"type":"saveProfile","profile":draft});
        assert_eq!(json_of(command(&a, &serde_json::to_vec(&body).unwrap())).0, 409);
        assert!(!lock(&a.schedule).view().profiles[0].alarms[0].is_enabled);
    }

    #[test]
    fn claim_profile_publishes_only_the_confirmed_switch() {
        let a = app(None);
        let t = paired(&a);
        let post = |body: serde_json::Value| call(&a, "POST", "/v1/commands", Some(&t), &body.to_string()).0;
        let state = || call(&a, "GET", "/v1/state", Some(&t), "").1;
        let mut profile = crate::schedule::tests::alex("left");
        assert_eq!(post(json!({"type":"saveProfile","profile":profile})), 200);
        let original = state()["profiles"].clone();
        profile.id = "B2".into();
        profile.name = "Sam".into();
        let mut claim = json!({"type":"claimProfile","profile":profile,"conflicts":[]});
        assert_eq!(post(claim.clone()), 409);
        assert_eq!(state()["profiles"], original);
        claim["conflicts"] = json!([{"id":"A1","revision":original[0]["revision"]}]);
        assert_eq!(post(claim), 200);
        let profiles = state()["profiles"].clone();
        assert_eq!(profiles[0]["isPaused"], true);
        assert_eq!(profiles[1]["isPaused"], false);
        assert_eq!(profiles[1]["id"], "B2");
    }

    #[test]
    fn a_switch_requires_current_revisions_for_both_sleepers() {
        let a = app(None);
        let token = paired(&a);
        let post = |body: serde_json::Value| call(&a, "POST", "/v1/commands", Some(&token), &body.to_string()).0;
        let profiles = || call(&a, "GET", "/v1/state", Some(&token), "").1["profiles"].clone();
        let mut p = crate::schedule::tests::alex("left");
        assert_eq!(post(json!({"type":"saveProfile","profile":p})), 200);
        p.id = "B2".into();
        p.name = "Sam".into();
        p.is_paused = true;
        assert_eq!(post(json!({"type":"saveProfile","profile":p})), 200);
        let original = profiles();
        for mut profile in original.as_array().unwrap().clone() {
            profile["alarms"][0]["isEnabled"] = false.into();
            assert_eq!(post(json!({"type":"saveProfile","profile":profile})), 200);
        }
        let current = profiles();
        let claim = |owner: &serde_json::Value, target: &serde_json::Value| {
            post(json!({"type":"claimProfile","profile":target,
                        "conflicts":[{"id":owner["id"],"revision":owner["revision"]}]}))
        };
        assert_eq!(claim(&original[0], &current[1]), 409);
        assert_eq!(claim(&current[0], &original[1]), 409);
        assert_eq!(profiles(), current);
        assert_eq!(claim(&current[0], &current[1]), 200);
        let switched = profiles();
        assert_eq!(switched[0]["isPaused"], true);
        assert_eq!(switched[1]["isPaused"], false);
        assert_eq!(switched[0]["alarms"][0]["isEnabled"], false);
        assert_eq!(switched[1]["alarms"][0]["isEnabled"], false);
    }

    #[test]
    fn schedules_are_kept_in_shadow_mode() {
        let a = app(None);
        let t = paired(&a);
        let post = |body: &str| call(&a, "POST", "/v1/commands", Some(&t), body);
        assert_eq!(post(r#"{"type":"setTimeZone","timeZone":"Europe/Nowhere"}"#).0, 400);
        assert_eq!(post(r#"{"type":"setTimeZone","timeZone":"America/Los_Angeles"}"#).0, 200);
        let profile = r#"{"type":"saveProfile","profile":{"id":"P1","name":"Alex","zone":"left","isPaused":false,"isAway":false,
            "night":{"bedtime":{"minutes":1320},"bedtimeLevel":0,"nightLevel":-20,"dawnLevel":0,"leadMinutes":30,
            "nightAfterMinutes":60,"dawnAfterMinutes":240,"offAfterAlarmMinutes":30,"fallbackMinutes":600},
            "alarms":[],"base":{"x":1},"audio":{}}}"#;
        assert_eq!(post(profile).0, 200);
        let (_, state) = call(&a, "GET", "/v1/state", Some(&t), "");
        assert_eq!(state["timeZone"], "America/Los_Angeles");
        assert_eq!(state["profiles"][0]["name"], "Alex");
        assert_eq!(state["profiles"][0]["base"]["x"], 1);
        assert_eq!(state["coolFastUntilMs"], serde_json::json!([null, null]));
        assert_eq!(state["profileConflicts"], serde_json::json!([]));
        assert_eq!(state["profileNameClashes"], serde_json::json!([]));
        // A second active profile on the left is refused with 409, naming Alex.
        let (status, body) = post(&profile.replace("\"P1\"", "\"P2\"").replace("\"zone\":\"left\"", "\"zone\":\"both\""));
        assert_eq!(status, 409);
        assert!(body["error"].as_str().unwrap().starts_with("Alex is already on the left side"), "{body}");
        assert_eq!(post(r#"{"type":"deleteProfile","id":"nope"}"#).0, 404);
        assert_eq!(post(r#"{"type":"startNap","profileId":"P1","minutes":20}"#).0, 409);
        assert_eq!(post(r#"{"type":"deleteProfile","id":"p1"}"#).0, 200);
        // Base presets: the built-ins, then the app's own, in either mode.
        let (_, state) = call(&a, "GET", "/v1/state", Some(&t), "");
        assert_eq!(state["presets"].as_array().unwrap().len(), 4);
        assert_eq!(state["presets"][1]["name"], "Sleep");
        let preset = r#"{"type":"savePreset","preset":{"id":"P9","name":"TV","head":30,"feet":50,"symbol":"tv"}}"#;
        assert_eq!(post(preset).0, 200);
        let (_, state) = call(&a, "GET", "/v1/state", Some(&t), "");
        assert_eq!(state["presets"][4]["feet"], 20.0);
        assert_eq!(post(r#"{"type":"savePreset","preset":{"id":"P9","name":" ","head":1,"feet":1}}"#).0, 400);
        assert_eq!(post(r#"{"type":"deletePreset","id":"nope"}"#).0, 404);
        assert_eq!(post(r#"{"type":"deletePreset","id":"p9"}"#).0, 200);
    }

    #[test]
    fn eight_sleep_imports() {
        let a = app(None);
        let t = paired(&a);
        let me = "4F1C2D3E-0000-4000-8000-00000000000A";
        let night = |day: &str, side: &str| {
            format!(r#"{{"day":"{day}","side":"{side}","presenceStartMs":1,"presenceEndMs":2,"heartRate":70,"series":{{"hrv":[[1,40]]}}}}"#)
        };
        assert_eq!(call(&a, "POST", "/v1/imports/eight-sleep", None, "{}").0, 401);
        let body = format!(r#"{{"profileId":"{me}","nights":[{},{}]}}"#, night("2026-12-07", "left"), night("2026-12-08", "right"));
        let (c, v) = call(&a, "POST", "/v1/imports/eight-sleep", Some(&t), &body);
        assert_eq!((c, v["saved"].as_u64()), (200, Some(2)));
        assert_eq!(call(&a, "POST", "/v1/imports/eight-sleep", Some(&t), r#"{"profileId":"p","nights":[{"day":"x"}]}"#).0, 400);
        assert_eq!(call(&a, "POST", "/v1/imports/eight-sleep", Some(&t), r#"{"nights":[]}"#).0, 400);
        let (_, v) = call(&a, "GET", "/v1/imports/eight-sleep", Some(&t), "");
        assert_eq!(v["profiles"][me.to_ascii_lowercase()], json!({"nights": 2, "first": "2026-12-07", "last": "2026-12-08"}));
        let (_, v) = call(&a, "GET", &format!("/v1/imports/eight-sleep/{me}?limit=1"), Some(&t), "");
        assert_eq!(v["nights"].as_array().unwrap().len(), 1);
        assert_eq!(v["nights"][0]["day"], "2026-12-08");
        assert_eq!(v["nights"][0]["side"], "right");
        assert_eq!(v["nights"][0]["series"]["hrv"], json!([[1, 40.0]]));
        let (_, v) = call(&a, "GET", &format!("/v1/imports/eight-sleep/{me}?before=2026-12-08"), Some(&t), "");
        assert_eq!(v["nights"][0]["day"], "2026-12-07");
        assert_eq!(call(&a, "GET", "/v1/imports/eight-sleep/a%2Fb", Some(&t), "").0, 404);
        assert_eq!(call(&a, "PUT", "/v1/imports/eight-sleep", Some(&t), "").0, 405);
        let (_, v) = call(&a, "DELETE", &format!("/v1/imports/eight-sleep/{}", me.to_ascii_lowercase()), Some(&t), "");
        assert_eq!(v["removed"], 2);
        let (_, v) = call(&a, "GET", "/v1/imports/eight-sleep", Some(&t), "");
        assert_eq!(v["profiles"], json!({}));
    }

    #[test]
    fn presence_labels() {
        // Shadow mode: labels change nothing on the bed, so they are taken.
        let a = app(None);
        let t = paired(&a);
        assert_eq!(call(&a, "GET", "/v1/presence/labels", None, "").0, 401);
        assert_eq!(call(&a, "POST", "/v1/presence/labels", None, r#"{"side":"left","state":"in"}"#).0, 401);

        let (c, v) = call(&a, "POST", "/v1/presence/labels", Some(&t), r#"{"side":"left","state":"in"}"#);
        assert_eq!(c, 200, "{v}");
        let first = v["label"]["id"].as_i64().unwrap();
        assert_eq!(v["label"]["atMs"], 1000, "the hub's clock when atMs is left out");
        assert_eq!(v["label"]["side"], "left");
        assert_eq!(v["label"]["state"], "in");
        let (_, devices) = call(&a, "GET", "/v1/devices", Some(&t), "");
        assert_eq!(v["label"]["device"], devices["you"]);

        let (c, _) = call(&a, "POST", "/v1/presence/labels", Some(&t), r#"{"side":"right","state":"out","atMs":900}"#);
        assert_eq!(c, 200);
        for bad in [
            r#"{"side":"both","state":"in"}"#,
            r#"{"side":"left","state":"asleep"}"#,
            r#"{"side":"left"}"#,
            r#"{"side":"left","state":"in","atMs":999999999}"#,
            r#"{"side":"left","state":"in","extra":1}"#,
            "nonsense",
        ] {
            assert_eq!(call(&a, "POST", "/v1/presence/labels", Some(&t), bad).0, 400, "{bad}");
        }

        let (_, v) = call(&a, "GET", "/v1/presence/labels", Some(&t), "");
        let ids: Vec<i64> = v["labels"].as_array().unwrap().iter().map(|l| l["id"].as_i64().unwrap()).collect();
        assert_eq!(ids.len(), 2);
        assert_eq!(ids[0], first, "newest first");
        let (_, v) = call(&a, "GET", "/v1/presence/labels?limit=1", Some(&t), "");
        assert_eq!(v["labels"].as_array().unwrap().len(), 1);
        let (_, v) = call(&a, "GET", "/v1/presence/labels?sinceMs=950", Some(&t), "");
        assert_eq!(v["labels"].as_array().unwrap().len(), 1);

        let (c, v) = call(&a, "GET", "/v1/presence/labels.txt", Some(&t), "");
        assert_eq!(c, 200);
        assert_eq!(
            v.as_str().unwrap(),
            "# bedussi presence labels: <unix secs> <side> <in|out>\n0 right out\n1 left in\n"
        );

        let (c, v) = call(&a, "DELETE", &format!("/v1/presence/labels/{first}"), Some(&t), "");
        assert_eq!((c, v["removed"]["id"].as_i64()), (200, Some(first)));
        assert_eq!(call(&a, "DELETE", &format!("/v1/presence/labels/{first}"), Some(&t), "").0, 404);
        assert_eq!(call(&a, "DELETE", "/v1/presence/labels/abc", Some(&t), "").0, 404);
        assert_eq!(call(&a, "PUT", "/v1/presence/labels", Some(&t), "").0, 405);
        assert_eq!(call(&a, "POST", "/v1/presence/labels.txt", Some(&t), "").0, 405);
        let (_, v) = call(&a, "GET", "/v1/presence/labels", Some(&t), "");
        assert_eq!(v["labels"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn sessions_and_metrics_routes() {
        use crate::history::Who;
        use crate::sessions::{Kind, Session};
        let a = app(None);
        let t = paired(&a);
        assert_eq!(call(&a, "GET", "/v1/sessions", None, "").0, 401);
        let t0 = 1_796_800_000_000_i64;
        let mut b = presence::bucket::Bucket::new(presence::Side::Left, t0, false);
        b.temp_n = 2;
        b.temp_sum = 61.0;
        a.store.insert(&[b, presence::bucket::Bucket::new(presence::Side::Right, t0, false)]).unwrap();
        let v = vitals::Vitals { hr: Some(58.04), hr_quality: 0.712, movement: Some(0.304), ..Default::default() };
        a.store.insert_vitals(&[crate::metrics::Row { side: presence::Side::Left, start: t0, vitals: v }]).unwrap();
        let s = Session {
            kind: Kind::Nap,
            in_at: t0,
            out_at: t0 + 1_200_000,
            in_bed_ms: 1_200_000,
            exits: 0,
            exit_ms: 0,
            unknown_ms: 0,
            data_gap: false,
            stretches: vec![[t0, t0 + 1_200_000]],
        };
        let id = a.store.add_session(Who::Left, &s, &jiff::tz::TimeZone::UTC).unwrap().unwrap();

        let (c, v) = call(&a, "GET", "/v1/sessions?side=left&from=2026-12-01", Some(&t), "");
        assert_eq!(c, 200, "{v}");
        let list = v["sessions"].as_array().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0]["kind"], "nap");
        assert_eq!(list[0]["summary"]["hr"]["avg"], 58.0);
        assert_eq!(list[0]["uncalibrated"], true);
        assert_eq!(call(&a, "GET", "/v1/sessions?side=right", Some(&t), "").1["sessions"].as_array().unwrap().len(), 0);
        assert_eq!(call(&a, "GET", "/v1/sessions?to=2026-01-01", Some(&t), "").1["sessions"].as_array().unwrap().len(), 0);
        for bad in ["?side=middle", "?from=yesterday", "?fromMs=abc", "?limit=x"] {
            assert_eq!(call(&a, "GET", &format!("/v1/sessions{bad}"), Some(&t), "").0, 400, "{bad}");
        }

        let (c, v) = call(&a, "GET", &format!("/v1/sessions/{id}"), Some(&t), "");
        assert_eq!(c, 200, "{v}");
        assert_eq!(v["session"]["id"], id);
        let pts = v["points"].as_array().unwrap();
        assert_eq!(pts.len(), 1, "left only: {v}");
        assert_eq!(pts[0]["movement"].as_f64(), Some(0.3));
        assert_eq!((pts[0]["hr"].as_f64(), pts[0]["hrQuality"].as_f64(), pts[0]["bedTemp"].as_f64()), (Some(58.0), Some(0.71), Some(30.5)));
        assert_eq!(call(&a, "GET", "/v1/sessions/999", Some(&t), "").0, 404);
        assert_eq!(call(&a, "GET", "/v1/sessions/x", Some(&t), "").0, 404);

        let q = format!("/v1/metrics?fromMs={t0}&toMs={}", t0 + 10_000);
        let (c, v) = call(&a, "GET", &q, Some(&t), "");
        assert_eq!(c, 200, "{v}");
        let pts = v["points"].as_array().unwrap();
        assert_eq!(pts.len(), 2);
        assert_eq!((pts[0]["movement"].as_f64(), pts[1]["movement"].is_null()), (Some(0.3), true));
        assert_eq!((pts[1]["side"].as_str(), pts[1]["hr"].is_null(), pts[1]["bedTemp"].is_null()), (Some("right"), true, true));
        assert_eq!(call(&a, "GET", &format!("{q}&side=right"), Some(&t), "").1["points"].as_array().unwrap().len(), 1);
        assert_eq!(call(&a, "GET", &format!("{q}&side=bed"), Some(&t), "").0, 400);
        assert_eq!(call(&a, "GET", "/v1/metrics?fromMs=0", Some(&t), "").0, 400);
        assert_eq!(call(&a, "GET", &format!("/v1/metrics?fromMs=0&toMs={}", 200_000_000), Some(&t), "").0, 400);
        assert_eq!(call(&a, "POST", "/v1/sessions", Some(&t), "").0, 405);
    }

    #[test]
    fn session_settings_edits_and_rebuild_routes() {
        use crate::history::Who;
        use crate::sessions::{Kind, Session};
        let a = app(None);
        let t = paired(&a);
        let p = "/v1/sessions/settings";
        assert_eq!(call(&a, "GET", p, None, "").0, 401);
        let (c, v) = call(&a, "GET", p, Some(&t), "");
        assert_eq!(c, 200, "{v}");
        assert_eq!(v["settings"], json!({"shortestMinutes": 15, "nightMinutes": 180, "longExitMinutes": 120, "onChange": "forwardOnly"}));
        assert_eq!((v["bedMode"].as_str(), v["bedModeInUse"].as_str()), (Some("auto"), Some("twoSleepers")));
        assert_eq!(v["rebuild"], json!({"running": false, "last": null, "retentionDays": 30}));

        // Only the fields sent change.
        let (c, v) = call(&a, "PUT", p, Some(&t), r#"{"nightMinutes":240,"bedMode":"leftOnly"}"#);
        assert_eq!(c, 200, "{v}");
        assert_eq!((v["settings"]["nightMinutes"].as_i64(), v["settings"]["shortestMinutes"].as_i64()), (Some(240), Some(15)));
        assert_eq!((v["bedMode"].as_str(), v["bedModeInUse"].as_str()), (Some("leftOnly"), Some("leftOnly")));
        assert_eq!(v["rebuild"]["running"], false, "forward only");
        for bad in [r#"{"nightMinutes":5}"#, r#"{"longExitMinutes":5}"#, r#"{"onChange":"sometimes"}"#, r#"{"bedMode":"middle"}"#, r#"{"nights":1}"#, "x"] {
            assert_eq!(call(&a, "PUT", p, Some(&t), bad).0, 400, "{bad}");
        }
        assert_eq!(call(&a, "GET", p, Some(&t), "").1["settings"]["nightMinutes"], 240, "a bad change changes nothing");
        assert_eq!(call(&a, "POST", p, Some(&t), "").0, 405);

        // A rebuild runs on its own thread; with no baseline it says so.
        let wait = || {
            for _ in 0..200 {
                let v = call(&a, "GET", p, Some(&t), "").1;
                if v["rebuild"]["running"] == false {
                    return v;
                }
                thread::sleep(Duration::from_millis(10));
            }
            panic!("the rebuild never ended");
        };
        let (c, v) = call(&a, "POST", "/v1/sessions/rebuild", Some(&t), "");
        assert_eq!(c, 202, "{v}");
        assert_eq!(v["rebuild"]["running"], true);
        let v = wait();
        assert_eq!(v["rebuild"]["last"]["reason"], "manual");
        assert!(v["rebuild"]["last"]["error"].as_str().is_some_and(|e| e.contains("no baseline")), "{v}");
        // "Rebuild history" on a settings change starts one too.
        let (c, v) = call(&a, "PUT", p, Some(&t), r#"{"onChange":"rebuild","shortestMinutes":20}"#);
        assert_eq!((c, v["rebuild"]["running"].as_bool()), (200, Some(true)), "{v}");
        assert_eq!(wait()["rebuild"]["last"]["reason"], "settings");
        assert_eq!(call(&a, "GET", "/v1/sessions/rebuild", Some(&t), "").0, 405);

        // Hand edits.
        let t0 = 1_796_800_000_000_i64;
        let s = Session {
            kind: Kind::Nap,
            in_at: t0,
            out_at: t0 + 1_200_000,
            in_bed_ms: 1_200_000,
            exits: 0,
            exit_ms: 0,
            unknown_ms: 0,
            data_gap: false,
            stretches: vec![[t0, t0 + 1_200_000]],
        };
        let id = a.store.add_session(Who::Left, &s, &jiff::tz::TimeZone::UTC).unwrap().unwrap();
        let one = format!("/v1/sessions/{id}");
        assert_eq!(call(&a, "PATCH", &one, None, r#"{"kind":"night"}"#).0, 401);
        let (c, v) = call(&a, "PATCH", &one, Some(&t), &format!(r#"{{"kind":"night","outMs":{}}}"#, t0 + 600_000));
        assert_eq!(c, 200, "{v}");
        let got = &v["session"];
        assert_eq!((got["kind"].as_str(), got["edited"].as_bool(), got["inBedMs"].as_i64()), (Some("night"), Some(true), Some(600_000)));
        assert_eq!(got["original"], json!({"kind": "nap", "inMs": t0, "outMs": t0 + 1_200_000}));
        for bad in ["{}", r#"{"kind":"siesta"}"#, r#"{"inMs":"now"}"#, r#"{"id":3}"#, &format!(r#"{{"outMs":{}}}"#, t0 - 1)] {
            assert_eq!(call(&a, "PATCH", &one, Some(&t), bad).0, 400, "{bad}");
        }
        assert_eq!(call(&a, "PATCH", "/v1/sessions/999", Some(&t), r#"{"kind":"nap"}"#).0, 404);
        assert_eq!(call(&a, "PUT", &one, Some(&t), "{}").0, 405);

        let (c, v) = call(&a, "DELETE", &one, Some(&t), "");
        assert_eq!((c, v["session"]["deleted"].as_bool()), (200, Some(true)), "{v}");
        assert_eq!(call(&a, "DELETE", &one, Some(&t), "").0, 409, "already deleted");
        assert_eq!(call(&a, "GET", "/v1/sessions", Some(&t), "").1["sessions"].as_array().unwrap().len(), 0);
        assert_eq!(call(&a, "GET", "/v1/sessions?deleted=true", Some(&t), "").1["sessions"].as_array().unwrap().len(), 1);
        assert_eq!(call(&a, "GET", "/v1/sessions?deleted=maybe", Some(&t), "").0, 400);
        assert_eq!(call(&a, "GET", &one, Some(&t), "").1["session"]["deleted"], true);
        let (c, v) = call(&a, "PATCH", &one, Some(&t), r#"{"deleted":false}"#);
        assert_eq!((c, v["session"]["deleted"].as_bool()), (200, Some(false)), "{v}");
        assert_eq!(call(&a, "GET", "/v1/sessions", Some(&t), "").1["sessions"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn update_routes() {
        use crate::update::tests::elf;
        let a = app(None);
        assert_eq!(call(&a, "GET", "/v1/update", None, "").0, 401);
        let t = paired(&a);
        let (c, v) = call(&a, "GET", "/v1/update", Some(&t), "");
        assert_eq!(c, 200);
        assert_eq!(v["version"], crate::update::VERSION);
        assert_eq!(v["channel"], "stable");
        assert_eq!(v["keyIds"].as_array().unwrap().len(), bedussi_release::TRUSTED_KEYS.len());
        let (c, v) = call(&a, "POST", "/v1/update/channel", Some(&t), r#"{"channel":"nightly"}"#);
        assert_eq!((c, v["channel"].as_str()), (200, Some("nightly")));
        assert_eq!(call(&a, "POST", "/v1/update/channel", Some(&t), r#"{"channel":"beta"}"#).0, 400);
        assert_eq!(call(&a, "POST", "/v1/update/rollback", Some(&t), "").0, 409);
        assert_eq!(call(&a, "POST", "/v1/update/install", Some(&t), "{}").0, 400);
        assert_eq!(call(&a, "GET", "/v1/update/install", Some(&t), "").0, 405);
        assert_eq!(call(&a, "GET", "/v1/update/nope", Some(&t), "").0, 404);

        // The streamed upload checks the token before it reads anything.
        let body = elf("hub");
        let mut head = Request { method: "PUT".into(), path: UPDATE_PACKAGE.into(), ..Request::default() };
        let Reply::Json(c, _) = upload(&a, &head, &body[..], body.len() as u64, 1) else { panic!() };
        assert_eq!(c, 401);
        head.bearer = Some(t.clone());
        let Reply::Json(c, v) = upload(&a, &head, &body[..], body.len() as u64, 1) else { panic!() };
        assert_eq!(c, 200, "{v}");
        let (_, v) = call(&a, "GET", "/v1/update", Some(&t), "");
        assert_eq!(v["package"]["size"], body.len());

        // A raw request through the parser keeps the body for the stream.
        let raw = format!("PUT /v1/update/package HTTP/1.1\r\nContent-Length: {}\r\n\r\n", 600_000);
        let (req, len) = read_head(&mut Cursor::new(raw.as_bytes())).unwrap();
        assert_eq!((req.path.as_str(), len, req.body.len()), (UPDATE_PACKAGE, 600_000, 0));
    }

    #[test]
    fn change_wakes_waiters() {
        let shared = Shared::new(HubState::new("pod".into(), Mode::Shadow));
        assert!(!shared.wait_change(0, Duration::from_millis(10)));
        shared.update(|_| false);
        assert!(!shared.wait_change(0, Duration::from_millis(10)));
        shared.update(|_| true);
        assert!(shared.wait_change(0, Duration::from_millis(10)));
    }

    #[test]
    fn revoking_ends_the_device_stream() {
        let a = app(None);
        let t = paired(&a);
        let (_, v) = call(&a, "GET", "/v1/devices", Some(&t), "");
        let id = v["you"].as_str().unwrap().to_owned();
        let started = std::time::Instant::now();
        thread::scope(|s| {
            let stream = s.spawn(|| {
                let mut out = Vec::new();
                events(&mut out, &a.shared, || lock(&a.devices).has(&id)).map(|()| out)
            });
            thread::sleep(Duration::from_millis(200));
            assert_eq!(call(&a, "DELETE", &format!("/v1/devices/{id}"), Some(&t), "").0, 200);
            let out = String::from_utf8(stream.join().unwrap().unwrap()).unwrap();
            assert_eq!(out.matches("event: state").count(), 1, "{out}");
        });
        // Ended on the revoke's wake-up, not the 15 s keepalive.
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn url_escaping() {
        assert_eq!(pair_url("h", 1, "f", "c", "eight pod&x"), "bedussi://pair?host=h&port=1&fp=f&code=c&name=eight%20pod%26x");
    }
}
