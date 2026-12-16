//! `bedussi-hub`: the Bedussi hub program.
//!
//! - **Shadow mode** reads the Pod's live state from the hub's NATS bus and
//!   changes nothing; Eight Sleep's software runs the bed.
//! - **Control mode** also serves `dac.sock` in place of Eight Sleep's `dac`
//!   and drives `frank`. `tools/hub/takeover.sh` switches to it and
//!   `tools/hub/restore.sh` switches back.
//!
//! The API is HTTPS with a pinned self-signed certificate and per-phone
//! tokens from QR pairing. See `docs/API.md`.

mod accessories;
mod admin;
mod api;
mod base;
mod endel;
mod speaker;
mod store;
mod clock;
mod control;
mod dismissal;
mod devices;
mod files;
mod flash;
mod free_sleep;
mod free_sleep_history;
mod history;
mod imports;
mod labels;
mod level;
mod mdns;
mod metrics;
mod mqtt;
mod nats;
mod raw;
mod rebuild;
mod occupancy;
mod schedule;
mod serial;
mod sessions;
mod state;
mod taps;
mod tones;
mod tls;
mod update;

use std::fs;
use std::net::{TcpListener, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use state::Mode;

const USAGE: &str = "usage:
  bedussi-hub [serve] [--listen ADDR] [--nats ADDR] [--dir DIR] [--name NAME] [--socket PATH] [--no-mdns]
  bedussi-hub pair [--dir DIR] [--host HOST] [--port PORT] [--name NAME]
  bedussi-hub install [--dir DIR] MANIFEST   install DIR/update/package (signed)
  bedussi-hub guard [--dir DIR]              watch a switch (started by one)
  bedussi-hub import-free-sleep [--dir DIR] [--write] SETTINGS SCHEDULES
                                             free-sleep settings as profiles
  bedussi-hub import-free-sleep-history [--dir DIR] [--write] DB
                                             free-sleep's sleep records and vitals
  bedussi-hub version

  --listen  HTTPS address (default 0.0.0.0:8790)
  --nats    hub NATS server (default 127.0.0.1:4222)
  --dir     state directory (default /persistent/bedussi). `DIR/mode` holds
            `control` to drive frank; anything else is shadow mode.
  --socket  dac.sock path for control mode (default /persistent/deviceinfo/dac.sock)
  --name    hub name (default: hostname)
  --no-mdns do not advertise the hub on the LAN (Bonjour, `_bedussi._tcp`)
  pair      print a one-time pairing URL (valid 10 minutes) for the QR code
  install   check and install a signed release the Mac copied over (docs/RELEASES.md)";

struct Args {
    pair: bool,
    listen: String,
    nats: String,
    dir: PathBuf,
    name: Option<String>,
    socket: PathBuf,
    host: Option<String>,
    port: u16,
    /// Advertise the hub over mDNS (`mdns`).
    mdns: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args {
        pair: false,
        listen: "0.0.0.0:8790".into(),
        nats: "127.0.0.1:4222".into(),
        dir: "/persistent/bedussi".into(),
        name: None,
        socket: control::DAC_SOCKET.into(),
        host: None,
        port: 8790,
        mdns: true,
    };
    let mut it = std::env::args().skip(1).peekable();
    match it.peek().map(String::as_str) {
        Some("pair") => {
            a.pair = true;
            it.next();
        }
        Some("serve") => {
            it.next();
        }
        _ => {}
    }
    while let Some(flag) = it.next() {
        let mut val = || it.next().ok_or(format!("{flag} needs a value"));
        match flag.as_str() {
            "--listen" => a.listen = val()?,
            "--nats" => a.nats = val()?,
            "--dir" => a.dir = val()?.into(),
            "--name" => a.name = Some(val()?),
            "--socket" => a.socket = val()?.into(),
            "--host" => a.host = Some(val()?),
            "--port" => a.port = val()?.parse().map_err(|_| "bad --port".to_owned())?,
            "--no-mdns" => a.mdns = false,
            "-h" | "--help" => return Err(String::new()),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(a)
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn now_ms_i64() -> i64 {
    i64::try_from(now_ms()).unwrap_or(i64::MAX)
}

/// Control mode: moves the schedule along once a second and sends what it
/// wants to frank. A failed send is retried every 10 seconds; frank keeps
/// the side as it was meanwhile. While `clock` does not trust the wall
/// clock, nothing scheduled runs (`crate::clock`). Base moves go to `base`.
/// The alarm the speaker should sound goes to `alarm_sound` whenever it
/// changes.
fn spawn_scheduler(
    shared: Arc<api::Shared>,
    schedule: Arc<Mutex<schedule::Scheduler>>,
    tx: std::sync::mpsc::Sender<control::Request>,
    alarm_sound: std::sync::mpsc::Sender<Option<speaker::AlarmSound>>,
    mut clock: clock::Guard,
    base: Arc<base::Base>,
    speaker: Arc<speaker::Speaker>,
) {
    let control = Mutex::new(tx);
    let start = Instant::now();
    thread::spawn(move || {
        let mut sounding: Option<speaker::AlarmSound> = None;
        loop {
            thread::sleep(Duration::from_secs(1));
            let dismissals: Vec<_> = shared.take_dismissals().into_iter().map(dismissal::Dismissal::resolve).collect();
            let dispatch = shared.dispatch();
            let limits = shared.limits();
            let (effects, tapped, stop_offs, buzzes, prime, base_move, wanted, bedtime_sound) = {
                let mut s = schedule.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                let now = now_ms_i64();
                let mono = i64::try_from(start.elapsed().as_millis()).unwrap_or(i64::MAX);
                let check = clock.check(now, mono);
                if let Some(by) = check.jump_ms {
                    s.clock_jumped(by);
                }
                s.set_clock(clock.view());
                // What frank reports, to check it still has what the
                // schedule applied (`schedule::watch`).
                s.frank_reported(shared.frank_report());
                let retry_clear = check.trusted && s.retry_alarm_clear(now);
                let effects = if check.trusted {
                    s.tick(now, limits).0
                } else {
                    s.hold(now);
                    Vec::new()
                };
                // frank's own stop of a vibration first: the tap behind it
                // must not also run the gesture's usual action.
                let mut tapped: Vec<_> = dismissals
                    .into_iter()
                    .filter_map(|tap| s.dismissed(tap, now))
                    .collect();
                tapped.extend(
                    shared
                        .take_taps()
                        .into_iter()
                        .filter_map(|t| s.tap(t, shared.target_level(t.side), now, limits)),
                );
                // A stopped alarm ends the night on its sides, as a manual Off.
                let stop_offs = s.take_stop_offs();
                for &side in &stop_offs {
                    if s.turned_off(control::Zone::of(side), now) && !tapped.contains(&schedule::TapEffect::StopAlarm) {
                        tapped.push(schedule::TapEffect::StopAlarm);
                    }
                }
                // No prime on a clock that is not trusted.
                let prime = check.trusted && s.prime_due(now, &shared.prime_conditions(now), &effects);
                if tapped.contains(&schedule::TapEffect::StopAlarm) {
                    s.save_before_dispatch(now, &effects);
                } else if retry_clear {
                    tapped.push(schedule::TapEffect::StopAlarm);
                }
                api::publish(&shared, &s);
                (effects, tapped, stop_offs, s.take_buzzes(), prime, s.take_base_move(), s.alarm_sound(now), s.take_bedtime_sound(now))
            };
            // Same alarm and sound: the speaker carries on. A snooze or a
            // clock jump that moves its end does not restart it.
            let key = |a: &Option<speaker::AlarmSound>| a.as_ref().map(|a| (a.alarm.clone(), a.sound.clone()));
            if key(&wanted) != key(&sounding) {
                let _ = alarm_sound.send(wanted.clone());
            }
            sounding = wanted;
            if let Some(m) = base_move {
                move_base(&shared, &base, m);
            }
            if let Some(b) = bedtime_sound {
                play_bedtime_sound(&shared, &speaker, b, &effects);
            }
            if prime {
                let result = api::run_frank(&control, vec![frank_proto::Command::Prime]).map_err(|(_, e)| e);
                let mut s = schedule.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                s.prime_sent(now_ms_i64(), result);
                api::publish(&shared, &s);
                // Presence calibrates once a day on its own thread
                // (`spawn_presence`) and skips priming windows; free-sleep
                // instead recalibrates right after a prime.
            }
            for effect in tapped {
                eprintln!("bedussi-hub: tap: {effect:?}");
                match api::run_frank(&control, control::tap_commands(effect)) {
                    Ok(()) if effect == schedule::TapEffect::StopAlarm => {
                        schedule.lock().unwrap_or_else(std::sync::PoisonError::into_inner).alarm_cleared();
                    }
                    Ok(()) => {}
                    Err((_, e)) => eprintln!("bedussi-hub: tap could not reach frank: {e}"),
                }
            }
            for side in stop_offs {
                eprintln!("bedussi-hub: alarm stopped: turning the {side} side off");
                let off = control::Cmd::SetPower { zone: control::Zone::of(side), is_on: false };
                let cmds = control::frank_commands(&off, limits.0, limits.1).unwrap_or_default();
                if let Err((_, e)) = api::run_frank(&control, cmds) {
                    eprintln!("bedussi-hub: could not turn the {side} side off: {e}");
                }
            }
            if !buzzes.is_empty() {
                eprintln!("bedussi-hub: alarm: {buzzes:?}");
                if let Err((_, e)) = api::run_frank(&control, control::buzz_commands(&buzzes)) {
                    eprintln!("bedussi-hub: alarm could not reach frank: {e}; retrying");
                    schedule
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .buzz_failed(buzzes, now_ms_i64());
                }
            }
            let mut retry = false;
            if !effects.is_empty() {
                eprintln!("bedussi-hub: schedule: {effects:?}");
                let cmds = control::effect_commands(&effects, limits.0, limits.1);
                if let Err((_, e)) = api::run_frank(&control, cmds) {
                    eprintln!("bedussi-hub: schedule could not reach frank: {e}; retrying");
                    schedule
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .failed(&effects);
                    retry = true;
                }
            }
            // After the sends, so the file never holds a level frank was
            // not sent (`schedule::runtime`).
            schedule
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .save_runtime(now_ms_i64());
            drop(dispatch);
            if retry {
                thread::sleep(Duration::from_secs(9));
            }
        }
    });
}

/// The bed's time zone, for session dates. UTC until one is set.
fn bed_tz(name: Option<&str>) -> jiff::tz::TimeZone {
    name.and_then(|n| jiff::tz::db().get(n).ok()).unwrap_or(jiff::tz::TimeZone::UTC)
}

/// Live presence: every 10 s, classifies the buckets the recorder closed,
/// feeds the session trackers for the bed mode in use, stores
/// sessions that close, runs the daily calibration when due and publishes
/// the result in the state. Reads the schedule only for the profiles and
/// time zone; never sends anything to frank.
fn spawn_presence(
    shared: Arc<api::Shared>,
    recorder: Arc<store::Recorder>,
    presence: Arc<Mutex<occupancy::Occupancy>>,
    schedule: Arc<Mutex<schedule::Scheduler>>,
    store: Arc<store::Store>,
    dir: PathBuf,
) {
    let mut night_start = schedule::night_start::Watcher::default();
    thread::spawn(move || loop {
        thread::sleep(Duration::from_secs(10));
        let now = now_ms_i64();
        let buckets = recorder.drain(now);
        let (view, tz, manual_on, wakes) = {
            let mut s = schedule.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            (s.view(), s.tz(), s.manual_on(), s.take_wakes())
        };
        let mut o = presence.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        // The bed-mode setting, or on `auto` what the profiles imply.
        let mode = o.mode_for(occupancy::BedMode::from_profiles(&view.profiles));
        let mut closed = o.on_buckets(buckets, mode);
        for (side, at) in ::presence::Side::BOTH.into_iter().zip(wakes) {
            if let Some(at) = at {
                o.wake(side, at);
            }
        }
        closed.extend(o.tick(now));
        if !closed.is_empty() {
            // The vitals of a closing session are long in the database: a
            // session closes, or is stored early, a minute or more after its
            // last stretch. One stored early is updated when it closes.
            let tz = bed_tz(view.time_zone.as_deref());
            for c in &closed {
                if let Err(e) = store.add_session(c.who, &c.session, &tz) {
                    eprintln!("bedussi-hub: storing a {} session: {e}", c.who.name());
                }
            }
        }
        if o.auto_due(now) {
            for line in o.auto_calibrate(now, occupancy::daytime(view.time_zone.as_deref())) {
                eprintln!("bedussi-hub: presence calibration: {line}");
            }
            o.save_if_due(now, true);
        }
        o.save_if_due(now, false);
        let next = o.view(now);
        drop(o);
        {
            // Follow sleep takes "asleep" only from a profile in bed.
            let seen: Vec<_> =
                view.profiles.iter().map(|p| (p.id.clone(), schedule::night_start::seen(&next, p.zone))).collect();
            schedule.lock().unwrap_or_else(std::sync::PoisonError::into_inner).sleep_seen(&seen, now);
        }
        if let Some(tz) = tz {
            let events =
                night_start.step(now, &tz, &view.profiles, |zone| schedule::night_start::seen(&next, zone), manual_on);
            log_night_start(&dir, &tz, &events, view.night_start.mode);
            if !events.is_empty() {
                // In `on` mode the schedule acts on them; its next tick
                // (within a second) sends the level.
                let mut s = schedule.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                if s.night_start_events(&events) {
                    api::publish(&shared, &s);
                }
            }
        }
        shared.update(|s| {
            let changed = !s.presence.same_shape(&next);
            s.presence = next;
            changed
        });
    });
}

/// Each night start event goes to the log and to `night-start.jsonl`, for
/// scoring against real nights (`docs/NIGHT-START.md`).
fn log_night_start(
    dir: &Path,
    tz: &jiff::tz::TimeZone,
    events: &[schedule::night_start::Event],
    mode: schedule::night_start::Mode,
) {
    use std::io::Write;
    if events.is_empty() {
        return;
    }
    let file = fs::OpenOptions::new().create(true).append(true).open(dir.join("night-start.jsonl"));
    let mut file = file.map_err(|e| eprintln!("bedussi-hub: night start: {e}")).ok();
    for e in events {
        let label = match mode {
            schedule::night_start::Mode::Shadow => "shadow",
            schedule::night_start::Mode::On => "on",
        };
        eprintln!("bedussi-hub: night start ({label}): {}", e.describe(tz));
        if let (Some(f), Ok(line)) = (file.as_mut(), serde_json::to_string(e)) {
            let _ = writeln!(f, "{line}");
        }
    }
}

/// Moves the Base for the schedule on its own thread, since a move takes
/// over a second. A move that fails is not retried: the Base may be gone.
fn move_base(shared: &Arc<api::Shared>, base: &Arc<base::Base>, m: schedule::BaseMove) {
    let (shared, base) = (shared.clone(), base.clone());
    thread::spawn(move || match base.move_to(m.head, m.feet) {
        Ok(()) => {
            shared.update(|s| s.set_base_target(m.head, m.feet));
            eprintln!("bedussi-hub: Base to head {}, feet {} ({:?})", m.head, m.feet, m.reason);
        }
        Err(e) => eprintln!("bedussi-hub: Base move {:?} failed: {e}", m.reason),
    });
}

/// Why a profile's bedtime sound does not play, if so: only in control
/// mode (in shadow mode Eight Sleep's software runs the bed and the hub
/// starts nothing), and only while a side of the profile is on, as frank
/// reports it (`is_on`, left then right) or as this tick's `effects` switch it.
fn bedtime_sound_held(
    mode: Mode,
    zone: control::Zone,
    is_on: [Option<bool>; 2],
    effects: &[schedule::Effect],
) -> Option<&'static str> {
    if mode != Mode::Control {
        Some("the hub is in shadow mode")
    } else if !schedule::bedtime_sound::zone_on(zone, is_on, effects) {
        Some("its side is off")
    } else {
        None
    }
}

/// A profile's sound at its bedtime (`schedule::bedtime_sound`).
fn play_bedtime_sound(
    shared: &Arc<api::Shared>,
    speaker: &Arc<speaker::Speaker>,
    b: schedule::BedtimeSound,
    effects: &[schedule::Effect],
) {
    let mode = shared.state().hub.mode;
    if let Some(why) = bedtime_sound_held(mode, b.zone, shared.prime_conditions(now_ms_i64()).is_on, effects) {
        eprintln!("bedussi-hub: bedtime of {:?}: {why}, so {} does not play", b.profile, b.sound);
        return;
    }
    let until_ms = b.until_ms.map(|u| u64::try_from(u).unwrap_or(0));
    speaker::spawn_bedtime(shared.clone(), speaker.clone(), b.profile, b.sound, until_ms);
}

fn hostname() -> String {
    fs::read_to_string("/etc/hostname")
        .map(|s| s.trim().to_owned())
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "bedussi-hub".into())
}

/// The address other machines on the LAN reach this one at. Connecting a UDP
/// socket sends nothing; it only picks the outgoing interface.
fn lan_ip() -> Option<String> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    Some(s.local_addr().ok()?.ip().to_string())
}

fn die(msg: &str) -> ! {
    eprintln!("bedussi-hub: {msg}");
    std::process::exit(1);
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    match argv.first().map(String::as_str) {
        Some("guard") => std::process::exit(update::guard_main(&argv[1..])),
        Some("install") => std::process::exit(update::install_main(&argv[1..])),
        Some("serial-tap") => std::process::exit(serial::tap_main(&argv[1..])),
        Some("import-free-sleep") => std::process::exit(free_sleep::main(&argv[1..])),
        Some("import-free-sleep-history") => std::process::exit(free_sleep_history::main(&argv[1..])),
        Some("version" | "--version") => {
            println!("{}", update::VERSION);
            return;
        }
        _ => {}
    }
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            if !e.is_empty() {
                eprintln!("bedussi-hub: {e}");
            }
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    };
    let name = args.name.clone().unwrap_or_else(hostname);
    let identity = tls::Identity::load_or_create(&args.dir, &name)
        .unwrap_or_else(|e| die(&format!("TLS identity in {}: {e}", args.dir.display())));
    if args.pair {
        pair(&args, &identity, &name);
    } else {
        serve(&args, &identity, name);
    }
}

fn pair(args: &Args, identity: &tls::Identity, name: &str) {
    let host = args
        .host
        .clone()
        .or_else(lan_ip)
        .unwrap_or_else(|| die("cannot tell this hub's address; pass --host"));
    let new = devices::create_code(&args.dir, now_ms())
        .unwrap_or_else(|e| die(&format!("pairing code: {e}")));
    let out = serde_json::json!({
        "url": api::pair_url(&host, args.port, &identity.fingerprint(), &new.code, name),
        "host": host,
        "port": args.port,
        "fingerprint": identity.fingerprint(),
        "spkiPin": format!("sha256//{}", identity.spki_pin()),
        "code": new.code,
        "shortCode": new.short_code,
        "expiresMs": new.expires_ms,
    });
    println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
}

fn serve(args: &Args, identity: &tls::Identity, name: String) {
    let wants_control = fs::read_to_string(args.dir.join("mode")).is_ok_and(|m| m.trim() == "control");
    let other = if wants_control { control::other_controller_active() } else { None };
    let mode = if let Some(other) = other {
        eprintln!("bedussi-hub: mode is control but {other} is running; staying in shadow mode");
        Mode::Shadow
    } else if wants_control {
        Mode::Control
    } else {
        Mode::Shadow
    };
    let shared = api::Shared::new(state::HubState::new(name.clone(), mode).with_accessories(&args.dir));

    if let Err(e) = update::restore_db(&args.dir, update::VERSION, now_ms()) {
        eprintln!("bedussi-hub: update: putting the database back failed: {e}");
    }
    let store = Arc::new(
        store::Store::open(&args.dir).unwrap_or_else(|e| die(&format!("database in {}: {e}", args.dir.display()))),
    );
    let recorder = Arc::new(store::Recorder::new(store.clone()));
    store::spawn_writer(recorder.clone(), store.clone());
    let mut presence = occupancy::Occupancy::load(&args.dir, presence::Config::default());
    match store.buckets(now_ms_i64() - 86_400_000, i64::MAX) {
        Ok(day) => presence.seed(day),
        Err(e) => eprintln!("bedussi-hub: loading the last day of buckets: {e}"),
    }
    shared.update(|s| {
        s.presence = presence.view(now_ms_i64());
        true
    });
    let presence = Arc::new(Mutex::new(presence));

    let reader = shared.clone();
    let sink = recorder.clone();
    let nats_addr = args.nats.clone();
    let mut subjects: Vec<&str> = state::SUBJECTS.to_vec();
    subjects.extend(store::SUBJECTS.iter().filter(|s| !state::SUBJECTS.contains(s)));
    thread::spawn(move || {
        let mut delay = Duration::from_secs(1);
        loop {
            let err = nats::run(&nats_addr, &subjects, |m| {
                sink.push(&m.subject, &m.payload);
                reader.update(|s| {
                    let first = !s.meta.nats_connected;
                    s.meta.nats_connected = true;
                    s.apply(&m.subject, &m.payload, now_ms()) || first
                });
                delay = Duration::from_secs(1);
            });
            reader.update(|s| std::mem::replace(&mut s.meta.nats_connected, false));
            eprintln!("bedussi-hub: nats {nats_addr}: {err}; retrying in {delay:?}");
            thread::sleep(delay);
            delay = (delay * 2).min(Duration::from_secs(30));
        }
    });

    let raw_feed = raw::Feed::new(format!("{:x}", now_ms()));
    raw::spawn(args.nats.clone(), raw_feed.clone());
    let serial_feed = raw::Feed::with_limits(format!("{:x}", now_ms()), serial::KEEP_MS, serial::KEEP_BYTES);
    serial::spawn(args.dir.clone(), serial_feed.clone());

    let mut schedule = schedule::Scheduler::load(&args.dir, now_ms_i64())
        .unwrap_or_else(|e| die(&format!("schedule in {}: {e}", args.dir.display())));
    if mode == Mode::Control {
        // Alarms ringing or snoozed, Cool fast, the levels applied tonight
        // (docs/notes/crash-recovery.md).
        for line in schedule.restore_runtime(&args.dir, schedule::runtime::boot_id(), now_ms_i64()) {
            eprintln!("bedussi-hub: restored: {line}");
        }
    }
    api::publish(&shared, &schedule);
    match history::import_jsonl(&store, &args.dir, &bed_tz(schedule.view().time_zone.as_deref())) {
        Ok(0) => {}
        Ok(n) => eprintln!("bedussi-hub: moved {n} sessions from sessions.jsonl into the database"),
        Err(e) => eprintln!("bedussi-hub: importing sessions.jsonl: {e}"),
    }
    let schedule = Arc::new(Mutex::new(schedule));
    spawn_presence(shared.clone(), recorder.clone(), presence.clone(), schedule.clone(), store.clone(), args.dir.clone());
    rebuild::spawn_hindsight(presence.clone(), store.clone(), schedule.clone());
    let base = Arc::new(base::Base::new());
    let speaker = Arc::new(speaker::Speaker::new(&args.dir));
    speaker.set_time_zone(schedule.lock().unwrap_or_else(std::sync::PoisonError::into_inner).view().time_zone.as_deref());
    let control = (mode == Mode::Control).then(|| {
        let tx = control::spawn(args.socket.clone(), shared.clone(), args.dir.clone());
        let alarm_sound = speaker::spawn_alarm(shared.clone(), speaker.clone());
        spawn_scheduler(
            shared.clone(),
            schedule.clone(),
            tx.clone(),
            alarm_sound,
            clock::Guard::load(&args.dir),
            base.clone(),
            speaker.clone(),
        );
        Mutex::new(tx)
    });
    let devices = devices::Devices::load(&args.dir)
        .unwrap_or_else(|e| die(&format!("devices in {}: {e}", args.dir.display())));
    let cfg = identity
        .server_config()
        .unwrap_or_else(|e| die(&format!("TLS: {e}")));
    let listener = TcpListener::bind(&args.listen)
        .unwrap_or_else(|e| die(&format!("listen {}: {e}", args.listen)));
    let port = listener.local_addr().map_or(args.port, |a| a.port());
    // Bonjour, unless switched off or the API listens on this machine only.
    if args.mdns && !listener.local_addr().is_ok_and(|a| a.ip().is_loopback()) {
        mdns::spawn(name, identity.fingerprint(), port);
    }
    base::spawn_watch(shared.clone(), base.clone());
    speaker::spawn_watch(shared.clone(), speaker.clone());
    let app = Arc::new(api::App {
        shared,
        devices: Mutex::new(devices),
        control,
        schedule,
        base,
        speaker,
        store,
        presence,
        dir: args.dir.clone(),
        port,
        fingerprint: identity.fingerprint(),
        update_lock: Mutex::new(()),
        spawn_guard: update::spawn_guard,
        mqtt: Arc::new(mqtt::Mqtt::load(&args.dir, &identity.fingerprint())),
        journal: admin::journal,
        restart: admin::spawn_restart,
        raw: raw_feed,
        serial: serial_feed,
    });
    admin::mark_started(now_ms());
    mqtt::spawn(app.clone());
    eprintln!(
        "bedussi-hub {} ({mode:?} mode) on https://{}, cert sha256 {}, reading nats {}",
        update::VERSION,
        args.listen,
        identity.fingerprint(),
        args.nats
    );
    update::confirm_when_healthy(args.dir.clone(), port);
    let err = api::serve(&listener, &cfg, &app);
    die(&err.to_string());
}

#[cfg(test)]
mod tests {
    use super::*;
    use frank_proto::Side;
    use frank_proto::fake::{FakeFrank, FakeState};

    #[test]
    fn a_bedtime_sound_plays_only_in_control_mode_on_a_side_that_is_on() {
        use control::Zone;
        let on = [Some(true), Some(false)];
        assert_eq!(bedtime_sound_held(Mode::Control, Zone::Left, on, &[]), None);
        // Shadow mode: Eight Sleep's software may have the side on.
        assert_eq!(bedtime_sound_held(Mode::Shadow, Zone::Left, on, &[]), Some("the hub is in shadow mode"));
        // Switched off by hand before bedtime, or the partner's side only.
        assert_eq!(bedtime_sound_held(Mode::Control, Zone::Right, on, &[]), Some("its side is off"));
        // Bedtime itself switches the side on in the same tick.
        let effect = schedule::Effect { side: Side::Right, level: Some(0), seconds: 3600 };
        assert_eq!(bedtime_sound_held(Mode::Control, Zone::Right, on, &[effect]), None);
    }

    /// The scheduler drives a fake frank through the control thread: a night
    /// that starts now sets the bedtime level and a duration to the night's end.
    #[test]
    fn schedule_reaches_frank() {
        let dir = files::test_dir("e2e");
        let socket = PathBuf::from(format!("/tmp/bedussi-hub-e2e-{}.sock", std::process::id()));
        let shared = api::Shared::new(state::HubState::new("pod".into(), Mode::Control));
        let tx = control::spawn(socket.clone(), shared.clone(), dir.clone());

        let now = now_ms_i64();
        let minute_of_day = (now / 60_000).rem_euclid(1440);
        let mut schedule = schedule::Scheduler::load(&dir, now).unwrap();
        schedule.set_time_zone("UTC").unwrap();
        let profile = format!(
            r#"{{"id":"P","name":"Test","zone":"left","isPaused":false,"isAway":false,
            "routines":[{{"id":"R1","weekdays":[1,2,3,4,5,6,7],"bedtime":{{"minutes":{minute_of_day}}}}}],
            "night":{{"bedtime":{{"minutes":{minute_of_day}}},"bedtimeLevel":-30,"nightLevel":-20,"dawnLevel":0,
              "leadMinutes":30,"nightAfterMinutes":60,"dawnAfterMinutes":240,"offAfterAlarmMinutes":30,"fallbackMinutes":600}},
            "alarms":[]}}"#
        );
        schedule.save_profile(serde_json::from_str(&profile).unwrap(), (-100, 100)).unwrap();
        spawn_scheduler(shared.clone(), Arc::new(Mutex::new(schedule)), tx, std::sync::mpsc::channel().0, clock::Guard::new(None, None, 0), Arc::new(base::Base::new()), Arc::new(speaker::Speaker::new(&dir)));

        let fake = FakeFrank::with_state(FakeState { ack_reply: b"0".to_vec(), ..FakeState::default() });
        for _ in 0..50 {
            if socket.exists() {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        fake.connect(&socket).unwrap();
        let mut left = None;
        for _ in 0..100 {
            let s = fake.state().side(Side::Left).clone();
            if s.target_level == -30 && s.seconds_remaining > 0 {
                left = Some(s);
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        let _ = std::fs::remove_file(&socket);
        let left = left.expect("frank never got the bedtime level");
        // About 10 hours: from bedtime to the fallback end.
        assert!((35_900..=36_000).contains(&left.seconds_remaining), "{}", left.seconds_remaining);
    }

    /// A tap counted by a fake frank reaches the bed: a triple tap set to
    /// "warmer by 2" raises the left side from -30 to -10.
    #[test]
    fn a_tap_reaches_frank() {
        use frank_proto::TapCounts;
        let dir = files::test_dir("e2e-tap");
        let socket = PathBuf::from(format!("/tmp/bedussi-hub-tap-{}.sock", std::process::id()));
        let shared = api::Shared::new(state::HubState::new("pod".into(), Mode::Control));
        let tx = control::spawn(socket.clone(), shared.clone(), dir.clone());
        let mut schedule = schedule::Scheduler::load(&dir, now_ms_i64()).unwrap();
        schedule
            .set_tap_action(control::Zone::Left, taps::Gesture::Triple, Some(taps::TapAction::Warmer { steps: 2 }))
            .unwrap();
        spawn_scheduler(shared.clone(), Arc::new(Mutex::new(schedule)), tx, std::sync::mpsc::channel().0, clock::Guard::new(None, None, 0), Arc::new(base::Base::new()), Arc::new(speaker::Speaker::new(&dir)));

        let mut state = FakeState { ack_reply: b"0".to_vec(), triple_tap: Some(TapCounts { left: 7, right: 0 }), ..FakeState::default() };
        state.left.target_level = -30;
        let fake = FakeFrank::with_state(state);
        for _ in 0..50 {
            if socket.exists() {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        fake.connect(&socket).unwrap();
        // Let the hub take its baseline reading, then tap.
        thread::sleep(Duration::from_millis(2500));
        assert_eq!(fake.state().left.target_level, -30);
        fake.state().triple_tap = Some(TapCounts { left: 8, right: 0 });
        let mut level = -30;
        for _ in 0..50 {
            level = fake.state().left.target_level;
            if level != -30 {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        let _ = std::fs::remove_file(&socket);
        assert_eq!(level, -10);
        assert_eq!(fake.state().right.target_level, 0);
    }

    /// The daily prime reaches a fake frank: set for the current minute, the
    /// scheduler sends `PRIME` once and shows it ran.
    #[test]
    fn daily_prime_reaches_frank() {
        let dir = files::test_dir("e2e-prime");
        let socket = PathBuf::from(format!("/tmp/bedussi-hub-e2e-prime-{}.sock", std::process::id()));
        let shared = api::Shared::new(state::HubState::new("pod".into(), Mode::Control));
        let tx = control::spawn(socket.clone(), shared.clone(), dir.clone());

        let now = now_ms_i64();
        let minutes = i32::try_from((now / 60_000).rem_euclid(1440)).unwrap();
        let mut schedule = schedule::Scheduler::load(&dir, now).unwrap();
        schedule.set_time_zone("UTC").unwrap();
        let time = schedule::TimeOfDay { minutes };
        schedule.set_daily_prime(schedule::DailyPrime { enabled: true, time }, now).unwrap();
        let schedule = Arc::new(Mutex::new(schedule));

        // frank first, so the first try reaches it.
        let fake = FakeFrank::with_state(FakeState { ack_reply: b"0".to_vec(), ..FakeState::default() });
        for _ in 0..50 {
            if socket.exists() {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        fake.connect(&socket).unwrap();
        thread::sleep(Duration::from_millis(1500));
        spawn_scheduler(shared.clone(), schedule.clone(), tx, std::sync::mpsc::channel().0, clock::Guard::new(None, None, 0), Arc::new(base::Base::new()), Arc::new(speaker::Speaker::new(&dir)));
        let mut ran = None;
        for _ in 0..100 {
            let last = schedule.lock().unwrap().view().daily_prime.last;
            if last.is_some() {
                ran = last;
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        thread::sleep(Duration::from_millis(1500));
        let _ = std::fs::remove_file(&socket);
        let ran = ran.expect("the daily prime never ran");
        assert_eq!(ran.outcome, schedule::prime::Outcome::Ran, "{ran:?}");
        let primes = fake.state().commands().into_iter().filter(|c| *c == frank_proto::Command::Prime).count();
        assert_eq!(primes, 1);
        assert!(fake.state().priming);
    }
}
