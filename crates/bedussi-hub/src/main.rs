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

mod api;
mod control;
mod devices;
mod files;
mod level;
mod nats;
mod state;
mod tls;

use std::fs;
use std::net::{TcpListener, UdpSocket};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use state::Mode;

const USAGE: &str = "usage:
  bedussi-hub [serve] [--listen ADDR] [--nats ADDR] [--dir DIR] [--name NAME] [--socket PATH]
  bedussi-hub pair [--dir DIR] [--host HOST] [--port PORT] [--name NAME]

  --listen  HTTPS address (default 0.0.0.0:8790)
  --nats    hub NATS server (default 127.0.0.1:4222)
  --dir     state directory (default /persistent/bedussi). `DIR/mode` holds
            `control` to drive frank; anything else is shadow mode.
  --socket  dac.sock path for control mode (default /persistent/deviceinfo/dac.sock)
  --name    hub name (default: hostname)
  pair      print a one-time pairing URL (valid 10 minutes) for the QR code";

struct Args {
    pair: bool,
    listen: String,
    nats: String,
    dir: PathBuf,
    name: Option<String>,
    socket: PathBuf,
    host: Option<String>,
    port: u16,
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
    let (code, expires_ms) = devices::create_code(&args.dir, now_ms())
        .unwrap_or_else(|e| die(&format!("pairing code: {e}")));
    let out = serde_json::json!({
        "url": api::pair_url(&host, args.port, &identity.fingerprint(), &code, name),
        "host": host,
        "port": args.port,
        "fingerprint": identity.fingerprint(),
        "spkiPin": format!("sha256//{}", identity.spki_pin()),
        "code": code,
        "expiresMs": expires_ms,
    });
    println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
}

fn serve(args: &Args, identity: &tls::Identity, name: String) {
    let wants_control = fs::read_to_string(args.dir.join("mode")).is_ok_and(|m| m.trim() == "control");
    let mode = if wants_control && control::dac_service_active() {
        eprintln!("bedussi-hub: mode is control but Eight Sleep's dac.service is running; staying in shadow mode");
        Mode::Shadow
    } else if wants_control {
        Mode::Control
    } else {
        Mode::Shadow
    };
    let shared = api::Shared::new(state::HubState::new(name, mode));

    let reader = shared.clone();
    let nats_addr = args.nats.clone();
    thread::spawn(move || {
        let mut delay = Duration::from_secs(1);
        loop {
            let err = nats::run(&nats_addr, state::SUBJECTS, |m| {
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

    let control = (mode == Mode::Control)
        .then(|| Mutex::new(control::spawn(args.socket.clone(), shared.clone())));
    let devices = devices::Devices::load(&args.dir)
        .unwrap_or_else(|e| die(&format!("devices in {}: {e}", args.dir.display())));
    let cfg = identity
        .server_config()
        .unwrap_or_else(|e| die(&format!("TLS: {e}")));
    let listener = TcpListener::bind(&args.listen)
        .unwrap_or_else(|e| die(&format!("listen {}: {e}", args.listen)));
    let port = listener.local_addr().map_or(args.port, |a| a.port());
    let app = Arc::new(api::App {
        shared,
        devices: Mutex::new(devices),
        control,
        dir: args.dir.clone(),
        port,
        fingerprint: identity.fingerprint(),
    });
    eprintln!(
        "bedussi-hub {} ({mode:?} mode) on https://{}, cert sha256 {}, reading nats {}",
        env!("CARGO_PKG_VERSION"),
        args.listen,
        identity.fingerprint(),
        args.nats
    );
    let err = api::serve(&listener, &cfg, &app);
    die(&err.to_string());
}
