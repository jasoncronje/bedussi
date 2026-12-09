//! The bridge against a real broker: a local mosquitto on a free port.
//!
//! mosquitto comes from `MOSQUITTO` (path to the binary), else from PATH
//! (`nix build nixpkgs#mosquitto` or `brew install mosquitto`). Without it
//! these tests print a note and pass, so a plain `cargo test` still works.

use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;

use super::client::{Client, Incoming, Options};
use super::*;
use crate::api::tests::app;
use crate::control;
use frank_proto::{Command as Frank, Level, Side};

fn mosquitto() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("MOSQUITTO") {
        return Some(p.into());
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .chain(["/opt/homebrew/sbin".into(), "/usr/local/sbin".into(), "/usr/sbin".into()])
        .map(|d| d.join("mosquitto"))
        .find(|p| p.is_file())
}

struct Broker {
    child: Child,
    port: u16,
}

impl Drop for Broker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// Starts mosquitto with `extra` config lines. None (and a note) without it.
fn broker(dir: &Path, extra: &str) -> Option<Broker> {
    let Some(bin) = mosquitto() else {
        eprintln!("mosquitto not found: skipping the broker test (set MOSQUITTO or put it on PATH)");
        return None;
    };
    let port = free_port();
    let conf = dir.join("mosquitto.conf");
    std::fs::write(&conf, format!("listener {port} 127.0.0.1\n{extra}\n")).unwrap();
    let child = Command::new(bin).arg("-c").arg(&conf).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    let b = Broker { child, port };
    for _ in 0..100 {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return Some(b);
        }
        thread::sleep(Duration::from_millis(50));
    }
    panic!("mosquitto did not start on {port}");
}

/// A client playing Home Assistant.
fn ha(port: u16) -> Client {
    let mut c = Client::connect(&Options {
        host: "127.0.0.1",
        port,
        tls: false,
        ca_cert: None,
        client_id: &format!("ha-{}", files::hex(&files::random(4).unwrap())),
        username: None,
        password: None,
        keepalive: Duration::from_secs(30),
        will: None,
    })
    .unwrap();
    c.subscribe(&["homeassistant/#", "bedussi/#"]).unwrap();
    c
}

/// Reads until `topic` carries a payload `want` accepts, or fails after 10 s.
fn wait_for(c: &mut Client, topic: &str, want: impl Fn(&str) -> bool) -> String {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut seen = Vec::new();
    while Instant::now() < deadline {
        if let Some(Incoming::Publish { topic: t, payload, .. }) = c.next(Duration::from_millis(200)).unwrap() {
            let p = String::from_utf8_lossy(&payload).into_owned();
            if t == topic && want(&p) {
                return p;
            }
            seen.push(t);
        }
    }
    panic!("{topic} never came; saw {seen:?}");
}

fn wait_status(app: &App, state: &str) -> Value {
    for _ in 0..100 {
        let v = app.mqtt.view();
        if v["status"]["state"] == state {
            return v;
        }
        thread::sleep(Duration::from_millis(100));
    }
    panic!("status never became {state}: {}", app.mqtt.view());
}

/// A fake control thread that says yes to everything and reports what frank got.
fn control_fake() -> (Sender<control::Request>, Receiver<Vec<Frank>>) {
    let (tx, rx) = mpsc::channel::<control::Request>();
    let (seen_tx, seen_rx) = mpsc::channel();
    thread::spawn(move || {
        for r in rx {
            let _ = seen_tx.send(r.cmds);
            let _ = r.reply.send(Ok(()));
        }
    });
    (tx, seen_rx)
}

fn profile(id: &str, zone: &str, paused: bool) -> String {
    format!(
        r#"{{"type":"saveProfile","profile":{{"id":"{id}","name":"Alex {id}","zone":"{zone}","isPaused":{paused},"isAway":false,
        "night":{{"bedtime":{{"minutes":1320}},"bedtimeLevel":0,"nightLevel":-20,"dawnLevel":0,"leadMinutes":30,
        "nightAfterMinutes":60,"dawnAfterMinutes":240,"offAfterAlarmMinutes":30,"fallbackMinutes":600}},"alarms":[]}}}}"#
    )
}

#[test]
fn settings_are_checked_and_the_password_stays_on_the_hub() {
    let a = app(None);
    let v = a.mqtt.view();
    assert_eq!((v["enabled"].as_bool(), v["status"]["state"].as_str()), (Some(false), Some("off")));
    assert_eq!(a.mqtt.change(br#"{"enabled":true}"#).unwrap_err().0, 400, "no host yet");
    assert_eq!(a.mqtt.change(br#"{"host":"a b"}"#).unwrap_err().0, 400);
    assert_eq!(a.mqtt.change(br#"{"discoveryPrefix":"ha/#"}"#).unwrap_err().0, 400);
    assert_eq!(a.mqtt.change(br#"{"password":"x"}"#).unwrap_err().0, 400, "a password needs a username");
    assert_eq!(a.mqtt.change(br#"{"caCert":"nope"}"#).unwrap_err().0, 400);
    assert_eq!(a.mqtt.change(br#"{"colour":"red"}"#).unwrap_err().0, 400);
    let v = a.mqtt.change(br#"{"host":"192.168.1.50","username":"alex","password":"hunter2","tls":true}"#).unwrap();
    assert_eq!(v["port"], 8883, "TLS moves the default port");
    assert_eq!(v["hasPassword"], true);
    assert!(!v.to_string().contains("hunter2"));
    let file = a.dir.join("mqtt.json");
    assert!(std::fs::read_to_string(&file).unwrap().contains("hunter2"));
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    // Absent keeps, empty clears.
    let v = a.mqtt.change(br#"{"port":1884}"#).unwrap();
    assert_eq!((v["port"].as_u64(), v["hasPassword"].as_bool()), (Some(1884), Some(true)));
    let v = a.mqtt.change(br#"{"password":""}"#).unwrap();
    assert_eq!(v["hasPassword"], false);
    // Kept across a restart.
    let again = Mqtt::load(&a.dir, &"ab".repeat(32));
    assert_eq!(again.view()["host"], "192.168.1.50");
    assert_eq!(again.node, "bedussi_abababababab");
}

#[test]
fn routes() {
    use crate::api::{Request, route};
    let a = app(None);
    let call = |m: &str, bearer: Option<&str>, body: &str| {
        let r = Request { method: m.into(), path: "/v1/mqtt".into(), bearer: bearer.map(Into::into), body: body.as_bytes().to_vec(), ..Request::default() };
        match route(&a, &r, 1000) {
            Reply::Json(c, b) => (c, serde_json::from_str::<Value>(&b).unwrap()),
            _ => panic!(),
        }
    };
    assert_eq!(call("GET", None, "").0, 401);
    let code = crate::devices::create_code(&a.dir, 900).unwrap().code;
    let r = Request { method: "POST".into(), path: "/v1/pair".into(), body: format!(r#"{{"code":"{code}","deviceName":"p"}}"#).into_bytes(), ..Request::default() };
    let Reply::Json(200, b) = route(&a, &r, 1000) else { panic!() };
    let token = serde_json::from_str::<Value>(&b).unwrap()["token"].as_str().unwrap().to_owned();
    assert_eq!(call("GET", Some(&token), "").0, 200);
    let (c, v) = call("PUT", Some(&token), r#"{"host":"192.168.1.50","username":"u","password":"p"}"#);
    assert_eq!((c, v["hasPassword"].as_bool()), (200, Some(true)));
    assert!(v.get("password").is_none());
    assert_eq!(call("PUT", Some(&token), "nonsense").0, 400);
    assert_eq!(call("DELETE", Some(&token), "").0, 405);
}

/// Discovery, states, a command from HA reaching frank, a refused profile
/// change, HA's birth and the offline message, against a real mosquitto.
#[test]
fn bridge_against_mosquitto() {
    let (tx, frank) = control_fake();
    let a = Arc::new(app(Some(tx)));
    let Some(b) = broker(&a.dir, "allow_anonymous true") else { return };
    let node = a.mqtt.node.clone();
    let base = format!("bedussi/{node}");
    let mut h = ha(b.port);

    // Two profiles on the left, the second paused.
    assert!(matches!(crate::api::command(&a, profile("P1", "left", false).as_bytes()), Reply::Json(200, _)));
    assert!(matches!(crate::api::command(&a, profile("P2", "left", true).as_bytes()), Reply::Json(200, _)));
    a.shared.update(|s| {
        s.live.left.target_level = Some(-10);
        s.live.left.is_on = Some(true);
        true
    });

    // A retained command, there before the hub connects, is not run.
    h.publish(&format!("{base}/right_power/set"), b"ON", true).unwrap();
    spawn(a.clone());
    a.mqtt.change(format!(r#"{{"enabled":true,"host":"127.0.0.1","port":{}}}"#, b.port).as_bytes()).unwrap();
    wait_status(&a, "connected");
    wait_for(&mut h, &format!("{base}/availability"), |p| p == "online");
    let cfg = wait_for(&mut h, &format!("homeassistant/number/{node}/left_level/config"), |_| true);
    let cfg: Value = serde_json::from_str(&cfg).unwrap();
    assert_eq!(cfg["command_topic"], format!("{base}/left_level/set"));
    wait_for(&mut h, &format!("homeassistant/switch/{node}/profile_p2_paused/config"), |_| true);
    wait_for(&mut h, &format!("{base}/left_level"), |p| p == "-10");
    wait_for(&mut h, &format!("{base}/left_presence"), |p| p == "unknown");
    wait_for(&mut h, &format!("{base}/profile_p2_paused"), |p| p == "ON");

    // A level from HA goes through the command path to frank.
    h.publish(&format!("{base}/left_level/set"), b"-30", false).unwrap();
    let cmds = frank.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(cmds, [Frank::TempLevel { side: Side::Left, level: Level::clamped(-30) }]);

    // Unpausing P2 would put two active profiles on the left: refused, as in the app.
    h.publish(&format!("{base}/profile_p2_paused/set"), b"OFF", false).unwrap();
    let err = wait_for(&mut h, &format!("{base}/last_error"), |p| p != "None");
    assert!(err.contains("is already on the left side"), "{err}");
    assert!(lock(&a.schedule).view().profiles[1].is_paused);
    assert!(frank.try_recv().is_err(), "nothing else reached frank");
    h.publish(&format!("{base}/right_power/set"), b"", true).unwrap();

    // A sound HA doesn't know is refused without reaching the speaker.
    h.publish(&format!("{base}/speaker_sound/set"), b"Jazz", false).unwrap();
    wait_for(&mut h, &format!("{base}/last_error"), |p| p.contains("Jazz"));

    // HA restarts: discovery comes again.
    h.publish("homeassistant/status", b"online", false).unwrap();
    wait_for(&mut h, &format!("homeassistant/number/{node}/left_level/config"), |_| true);

    // A new state reaches HA within a tick or two.
    a.shared.update(|s| {
        s.live.room.ambient_c = Some(19.26);
        true
    });
    wait_for(&mut h, &format!("{base}/room_temp"), |p| p == "19.3");

    // Turned off from the API: HA sees the hub go offline.
    a.mqtt.change(br#"{"enabled":false}"#).unwrap();
    wait_for(&mut h, &format!("{base}/availability"), |p| p == "offline");
    wait_status(&a, "off");
}

/// If the hub vanishes without a goodbye, the broker publishes its will.
#[test]
fn last_will_marks_the_hub_offline() {
    let dir = files::test_dir("mqtt-will");
    let Some(b) = broker(&dir, "allow_anonymous true") else { return };
    let mut h = ha(b.port);
    let hub = Client::connect(&Options {
        host: "127.0.0.1",
        port: b.port,
        tls: false,
        ca_cert: None,
        client_id: "bedussi_will",
        username: None,
        password: None,
        keepalive: Duration::from_secs(30),
        will: Some(("bedussi/bedussi_will/availability", b"offline")),
    })
    .unwrap();
    drop(hub); // like a crash: no DISCONNECT
    wait_for(&mut h, "bedussi/bedussi_will/availability", |p| p == "offline");
}

#[test]
fn login_is_checked() {
    let a = Arc::new(app(None));
    let Some(bin) = mosquitto() else {
        eprintln!("mosquitto not found: skipping");
        return;
    };
    let passwd = a.dir.join("passwd");
    let tool = bin.with_file_name("mosquitto_passwd");
    let ok = Command::new(tool).arg("-c").arg("-b").arg(&passwd).arg("alex").arg("s3cret").status().unwrap();
    assert!(ok.success());
    let Some(b) = broker(&a.dir, &format!("allow_anonymous false\npassword_file {}", passwd.display())) else { return };
    spawn(a.clone());
    a.mqtt
        .change(format!(r#"{{"enabled":true,"host":"127.0.0.1","port":{},"username":"alex","password":"wrong"}}"#, b.port).as_bytes())
        .unwrap();
    let v = wait_status(&a, "error");
    // mosquitto 2 answers "not authorized" (5) rather than "bad login" (4).
    let e = v["status"]["lastError"].as_str().unwrap();
    assert!(e.contains("username") && e.contains("password"), "{e}");
    assert!(!v.to_string().contains("wrong\""), "no password in the view");
    a.mqtt.change(br#"{"password":"s3cret"}"#).unwrap();
    wait_status(&a, "connected");
    a.mqtt.change(br#"{"enabled":false}"#).unwrap();
}

fn pem(label: &str, der: &[u8]) -> String {
    let b = files::base64(der);
    let lines: Vec<&str> = b.as_bytes().chunks(64).map(|c| std::str::from_utf8(c).unwrap()).collect();
    format!("-----BEGIN {label}-----\n{}\n-----END {label}-----\n", lines.join("\n"))
}

/// TLS with the owner's own CA: trusted with `caCert`, refused without it.
#[test]
fn tls_with_a_private_ca() {
    let a = Arc::new(app(None));
    if mosquitto().is_none() {
        eprintln!("mosquitto not found: skipping");
        return;
    }
    let ca_key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).unwrap();
    let mut ca = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
    ca.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    ca.distinguished_name.push(rcgen::DnType::CommonName, "Test home CA");
    let ca_cert = ca.self_signed(&ca_key).unwrap();
    let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).unwrap();
    let server = rcgen::CertificateParams::new(vec!["localhost".to_owned()]).unwrap().signed_by(&key, &ca_cert, &ca_key).unwrap();
    let ca_pem = pem("CERTIFICATE", ca_cert.der());
    std::fs::write(a.dir.join("ca.pem"), &ca_pem).unwrap();
    std::fs::write(a.dir.join("server.pem"), pem("CERTIFICATE", server.der())).unwrap();
    std::fs::write(a.dir.join("server.key"), pem("PRIVATE KEY", &key.serialize_der())).unwrap();
    let d = a.dir.display();
    let Some(b) = broker(
        &a.dir,
        &format!("allow_anonymous true\ncafile {d}/ca.pem\ncertfile {d}/server.pem\nkeyfile {d}/server.key"),
    ) else {
        return;
    };
    spawn(a.clone());
    // Without the CA the hub must not trust the broker.
    let wrong = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).unwrap();
    let mut other = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
    other.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    let other = other.self_signed(&wrong).unwrap();
    let body = json!({"enabled": true, "host": "localhost", "port": b.port, "tls": true, "caCert": pem("CERTIFICATE", other.der())});
    a.mqtt.change(body.to_string().as_bytes()).unwrap();
    let v = wait_status(&a, "error");
    assert!(v["status"]["lastError"].as_str().unwrap().to_lowercase().contains("certificate"), "{v}");
    a.mqtt.change(json!({"caCert": ca_pem}).to_string().as_bytes()).unwrap();
    wait_status(&a, "connected");
    a.mqtt.change(br#"{"enabled":false}"#).unwrap();
}
