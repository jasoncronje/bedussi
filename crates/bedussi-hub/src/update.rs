//! Updates (PRD 5.13): install a signed release the phone or the Mac hands
//! over, keep the previous binary, and switch back by itself when the new
//! one does not come up. The hub never downloads anything.
//!
//! Files under the state directory (`/persistent/bedussi`, on the card):
//!
//! | Path | What |
//! |---|---|
//! | `bin/bedussi-hub` | the binary systemd runs |
//! | `bin/bedussi-hub.previous` | the one before it, for a rollback |
//! | `bin/bedussi-hub.failed` | the last one that was rolled back |
//! | `update/package` | an uploaded release binary, not installed yet |
//! | `update/versions.json` | `{"current","previous"}` |
//! | `update/pending.json` | a switch the new binary has not confirmed yet |
//! | `update/last.json` | how the last switch ended |
//! | `update/channel` | `stable` (default) or `nightly` |
//! | `update/bedussi.db.backup` | the database as one version left it |
//! | `update/db-backup.json` | `{"version","atMs"}`: which version that was |
//! | `update/restore-db.json` | a rollback's request to put the backup back |
//!
//! **The database.** Before a switch the database is copied (`VACUUM INTO`)
//! to the one backup slot, tagged with the running version. A rollback,
//! automatic or manual, asks for it back; the version gone back to swaps it
//! in at its next start, before it opens the database, and the database it
//! replaces takes the backup slot. A version without this code (0.1.0)
//! ignores the request and keeps the newer database.
//!
//! **A switch:** check the manifest's signature against the built-in keys
//! and the package against the manifest; rename the current binary to
//! `.previous` and the package into place; write `pending.json`; start the
//! guard in its own transient systemd unit. The guard runs from the
//! *previous* binary, the one known to work, restarts `bedussi-hub.service`
//! and watches it. The new binary confirms itself after
//! [`CONFIRM_AFTER`] of serving (it removes `pending.json`). If that has not
//! happened by [`DEADLINE`], or the service keeps restarting, the guard puts
//! the previous binary back and restarts again. Whoever renames
//! `pending.json` away first, the confirmation or the guard, decides.
//!
//! A crash loop with no guard running (say, after a power cut mid-update)
//! hits the unit's start limit, and `bedussi-rollback.service` does the same
//! rollback (`tools/hub/boot/bedussi-recover.sh`). With nothing to roll back
//! it starts the hub again a minute later, for as long as the crash loop
//! lasts. None of this touches `frank`: while the hub restarts, the bed
//! keeps its last setting.

use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;

use bedussi_release::{Channel, Manifest, TARGET, TRUSTED_KEYS};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::files;

/// The largest package accepted. The hub binary is about 5 MB.
pub const MAX_PACKAGE_BYTES: u64 = 48 * 1024 * 1024;
/// How long a new binary serves before it confirms itself.
pub const CONFIRM_AFTER: Duration = Duration::from_secs(15);
/// How long the guard waits for that confirmation.
pub const DEADLINE: Duration = Duration::from_secs(90);
pub(crate) const SERVICE: &str = "bedussi-hub.service";

/// The hub's own version: the release version CI built it as, else the
/// crate's.
pub const VERSION: &str = match option_env!("BEDUSSI_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

fn update_dir(dir: &Path) -> PathBuf {
    dir.join("update")
}
fn bin(dir: &Path, suffix: &str) -> PathBuf {
    dir.join("bin").join(format!("bedussi-hub{suffix}"))
}
fn package(dir: &Path) -> PathBuf {
    update_dir(dir).join("package")
}
fn pending_path(dir: &Path) -> PathBuf {
    update_dir(dir).join("pending.json")
}

fn db(dir: &Path) -> PathBuf {
    dir.join("bedussi.db")
}
fn db_backup(dir: &Path) -> PathBuf {
    update_dir(dir).join("bedussi.db.backup")
}
fn db_backup_info(dir: &Path) -> PathBuf {
    update_dir(dir).join("db-backup.json")
}
fn db_restore_path(dir: &Path) -> PathBuf {
    update_dir(dir).join("restore-db.json")
}

/// Which version left the database in the backup slot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DbBackup {
    pub version: String,
    pub at_ms: u64,
}

/// A rollback's request: when `version` next starts, swap the backup in
/// (it must be `version`'s) and keep the live one, `live_from`'s, as the
/// backup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DbRestore {
    version: String,
    live_from: String,
}

/// Copies the live database to the backup slot, tagged with `version`.
/// With no database yet, clears the slot.
pub fn back_up_db(dir: &Path, version: &str, now_ms: u64) -> io::Result<()> {
    let _ = fs::remove_file(db_restore_path(dir));
    if !db(dir).exists() {
        let _ = fs::remove_file(db_backup_info(dir));
        let _ = fs::remove_file(db_backup(dir));
        return Ok(());
    }
    fs::create_dir_all(update_dir(dir))?;
    let part = update_dir(dir).join("bedussi.db.backup.part");
    crate::store::copy_file(&db(dir), &part).map_err(io::Error::other)?;
    // Untag first: a crash between the two never pairs a tag with the wrong copy.
    let _ = fs::remove_file(db_backup_info(dir));
    fs::rename(&part, db_backup(dir))?;
    write_json(&db_backup_info(dir), &DbBackup { version: version.to_owned(), at_ms: now_ms })
}

fn ask_db_restore(dir: &Path, version: &str, live_from: &str) {
    let r = DbRestore { version: version.to_owned(), live_from: live_from.to_owned() };
    if let Err(e) = write_json(&db_restore_path(dir), &r) {
        eprintln!("bedussi-hub: update: cannot ask for the database back: {e}");
    }
}

/// At start, before the database opens: carries out a rollback's request
/// for the database this version left. Returns whether it swapped.
pub fn restore_db(dir: &Path, version: &str, now_ms: u64) -> io::Result<bool> {
    let Some(r) = read_json::<DbRestore>(&db_restore_path(dir)) else {
        return Ok(false);
    };
    let tag = read_json::<DbBackup>(&db_backup_info(dir));
    if r.version != version || tag.as_ref().map(|t| t.version.as_str()) != Some(version) || !db_backup(dir).exists() {
        eprintln!(
            "bedussi-hub: update: no backup of {version}'s database for the rollback (wanted {}, have {:?}); keeping the current one",
            r.version,
            tag.map(|t| t.version)
        );
        fs::remove_file(db_restore_path(dir))?;
        return Ok(false);
    }
    let part = update_dir(dir).join("bedussi.db.backup.part");
    if db(dir).exists() {
        crate::store::copy_file(&db(dir), &part).map_err(io::Error::other)?;
    }
    for suffix in ["", "-wal", "-shm"] {
        match fs::remove_file(dir.join(format!("bedussi.db{suffix}"))) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    let _ = fs::remove_file(db_backup_info(dir));
    fs::rename(db_backup(dir), db(dir))?;
    sync_dir(dir);
    if part.exists() {
        fs::rename(&part, db_backup(dir))?;
        write_json(&db_backup_info(dir), &DbBackup { version: r.live_from.clone(), at_ms: now_ms })?;
    }
    fs::remove_file(db_restore_path(dir))?;
    eprintln!("bedussi-hub: update: database back as {version} left it; {}'s kept as the backup", r.live_from);
    Ok(true)
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Versions {
    pub current: Option<String>,
    pub previous: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Install,
    Rollback,
}

/// A switch the new binary has not confirmed yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pending {
    pub kind: Kind,
    pub from: String,
    pub to: String,
    pub started_ms: u64,
    pub deadline_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    Installed,
    RolledBack,
}

/// How the last switch ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Last {
    pub result: Outcome,
    pub kind: Kind,
    pub from: String,
    pub to: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub at_ms: u64,
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

fn write_json<T: Serialize>(path: &Path, v: &T) -> io::Result<()> {
    files::write_atomic(path, &serde_json::to_vec(v).map_err(io::Error::other)?)
}

fn sync_dir(path: &Path) {
    if let Ok(d) = fs::File::open(path) {
        let _ = d.sync_all();
    }
}

#[must_use]
pub fn versions(dir: &Path) -> Versions {
    read_json(&update_dir(dir).join("versions.json")).unwrap_or_default()
}

fn save_versions(dir: &Path, v: &Versions) -> io::Result<()> {
    write_json(&update_dir(dir).join("versions.json"), v)
}

#[must_use]
pub fn pending(dir: &Path) -> Option<Pending> {
    read_json(&pending_path(dir))
}

/// A pending switch still in play: one whose guard may still act. An old
/// one (the hub lost power mid-update and nobody confirmed it) does not
/// block the next update.
pub(crate) fn active_pending(dir: &Path, now_ms: u64) -> Option<Pending> {
    pending(dir).filter(|p| now_ms < p.deadline_ms + 60_000)
}

#[must_use]
pub fn channel(dir: &Path) -> Channel {
    fs::read_to_string(update_dir(dir).join("channel"))
        .ok()
        .and_then(|c| Channel::parse(c.trim()).ok())
        .unwrap_or(Channel::Stable)
}

pub fn set_channel(dir: &Path, c: Channel) -> io::Result<()> {
    files::write_atomic(&update_dir(dir).join("channel"), c.as_str().as_bytes())
}

/// What `GET /v1/update` shows.
#[must_use]
pub fn status(dir: &Path, now_ms: u64) -> Value {
    let v = versions(dir);
    let package = read_json::<Value>(&update_dir(dir).join("package.json")).filter(|_| package(dir).exists());
    json!({
        "version": VERSION,
        "channel": channel(dir),
        "target": TARGET,
        "previous": v.previous.filter(|_| bin(dir, ".previous").exists()),
        "package": package,
        "pending": active_pending(dir, now_ms),
        "last": read_json::<Last>(&update_dir(dir).join("last.json")),
        "keyIds": TRUSTED_KEYS.iter().map(|k| k.id).collect::<Vec<_>>(),
    })
}

/// An error with the HTTP status that fits it.
pub type Fail = (u16, String);

fn io500(e: io::Error) -> Fail {
    (500, e.to_string())
}

/// Takes an uploaded release binary (`PUT /v1/update/package`): streams
/// `len` bytes to `update/package`, hashing as it goes. Replaces any
/// earlier package.
pub fn receive<R: Read>(dir: &Path, mut body: R, len: u64, now_ms: u64) -> Result<Value, Fail> {
    if len > MAX_PACKAGE_BYTES {
        return Err((413, format!("package larger than {MAX_PACKAGE_BYTES} bytes")));
    }
    if len == 0 {
        return Err((400, "empty package".into()));
    }
    if active_pending(dir, now_ms).is_some() {
        return Err((409, "an update is in progress".into()));
    }
    fs::create_dir_all(update_dir(dir)).map_err(io500)?;
    let part = update_dir(dir).join("package.part");
    let result = (|| -> Result<(String, u64), Fail> {
        let mut f = fs::File::create(&part).map_err(io500)?;
        let mut ctx = ring::digest::Context::new(&ring::digest::SHA256);
        let mut buf = vec![0u8; 64 * 1024];
        let mut n = 0u64;
        let mut head = Vec::new();
        while n < len {
            let want = usize::try_from((len - n).min(buf.len() as u64)).unwrap_or(buf.len());
            let k = body.read(&mut buf[..want]).map_err(|e| (400, format!("upload: {e}")))?;
            if k == 0 {
                return Err((400, format!("upload ended after {n} of {len} bytes")));
            }
            if head.len() < 20 {
                head.extend_from_slice(&buf[..k.min(20 - head.len())]);
            }
            ctx.update(&buf[..k]);
            f.write_all(&buf[..k]).map_err(io500)?;
            n += k as u64;
        }
        if !bedussi_release::is_aarch64_elf(&head) {
            return Err((400, "package is not an aarch64 Linux binary".into()));
        }
        f.sync_all().map_err(io500)?;
        Ok((bedussi_release::hex(ctx.finish().as_ref()), n))
    })();
    let (sha256, size) = match result {
        Ok(r) => r,
        Err(e) => {
            let _ = fs::remove_file(&part);
            return Err(e);
        }
    };
    fs::rename(&part, package(dir)).map_err(io500)?;
    let info = json!({"size": size, "sha256": sha256, "receivedMs": now_ms});
    write_json(&update_dir(dir).join("package.json"), &info).map_err(io500)?;
    Ok(info)
}

/// Checks a manifest and the uploaded package against it. The package is
/// hashed again, not trusted from the upload.
fn check(dir: &Path, manifest: &[u8]) -> Result<Manifest, Fail> {
    let m: Manifest = serde_json::from_slice(manifest).map_err(|e| (400, format!("manifest: {e}")))?;
    m.verify(TRUSTED_KEYS).map_err(|e| (403, e))?;
    let f = fs::File::open(package(dir)).map_err(|_| (409, "upload the package first (PUT /v1/update/package)".to_owned()))?;
    let (sha, size) = bedussi_release::sha256_reader(f).map_err(io500)?;
    m.check_package(size, &sha).map_err(|e| (409, e))?;
    Ok(m)
}

/// Starts the guard for a switch. In the hub: [`spawn_guard`].
pub type Spawn = fn(&Path) -> io::Result<()>;

/// `POST /v1/update/install`: installs the uploaded package if `manifest`
/// is a signed release for this hub's channel.
pub fn install(dir: &Path, manifest: &[u8], now_ms: u64, spawn: Spawn) -> Result<Value, Fail> {
    if active_pending(dir, now_ms).is_some() {
        return Err((409, "an update is in progress".into()));
    }
    let m = check(dir, manifest)?;
    let ch = channel(dir);
    if !accepts(ch, m.channel) {
        return Err((409, format!("this hub follows {}; {} is {}", ch.as_str(), m.version, m.channel.as_str())));
    }
    back_up(dir, now_ms)?;
    let p = switch(dir, &package(dir), &m.version, Kind::Install, now_ms).map_err(io500)?;
    start_guard(dir, &p, now_ms, spawn)
}

/// Whether a hub on channel `hub` takes a release from `release`: its own
/// channel, and on nightly also a stable (newer than every nightly once it
/// is cut, docs/RELEASES.md). A stable hub never takes a nightly.
#[must_use]
pub fn accepts(hub: Channel, release: Channel) -> bool {
    hub == release || (hub == Channel::Nightly && release == Channel::Stable)
}

/// Backs the database up for the running version, or refuses the switch.
fn back_up(dir: &Path, now_ms: u64) -> Result<(), Fail> {
    let from = versions(dir).current.unwrap_or_else(|| VERSION.to_owned());
    back_up_db(dir, &from, now_ms).map_err(|e| (500, format!("could not back up the database: {e}")))
}

/// `POST /v1/update/rollback`: switches to the previous binary, with the
/// same guard, so a previous binary that no longer starts is undone too.
pub fn rollback(dir: &Path, now_ms: u64, spawn: Spawn) -> Result<Value, Fail> {
    if active_pending(dir, now_ms).is_some() {
        return Err((409, "an update is in progress".into()));
    }
    let v = versions(dir);
    let (true, Some(prev)) = (bin(dir, ".previous").exists(), v.previous) else {
        return Err((409, "no previous version kept".into()));
    };
    // Current to .swap, previous to current, .swap to previous.
    let swap = bin(dir, ".swap");
    fs::rename(bin(dir, ""), &swap).map_err(io500)?;
    fs::rename(bin(dir, ".previous"), bin(dir, "")).map_err(io500)?;
    fs::rename(&swap, bin(dir, ".previous")).map_err(io500)?;
    sync_dir(&dir.join("bin"));
    let from = v.current.unwrap_or_else(|| "unknown".into());
    save_versions(dir, &Versions { current: Some(prev.clone()), previous: Some(from.clone()) }).map_err(io500)?;
    let p = Pending { kind: Kind::Rollback, from, to: prev, started_ms: now_ms, deadline_ms: now_ms + deadline_ms() };
    write_json(&pending_path(dir), &p).map_err(io500)?;
    ask_db_restore(dir, &p.to, &p.from);
    start_guard(dir, &p, now_ms, spawn)
}

fn deadline_ms() -> u64 {
    u64::try_from(DEADLINE.as_millis()).unwrap_or(u64::MAX)
}

fn start_guard(dir: &Path, p: &Pending, now_ms: u64, spawn: Spawn) -> Result<Value, Fail> {
    if let Err(e) = spawn(dir) {
        // Without a guard nobody would restart or watch: undo.
        let _ = take_back(dir, &format!("could not start the guard: {e}"), now_ms);
        return Err((500, format!("could not start the update guard: {e}")));
    }
    eprintln!("bedussi-hub: update: {:?} {} -> {}, guard started", p.kind, p.from, p.to);
    Ok(json!({"switching": true, "kind": p.kind, "from": p.from, "to": p.to, "deadlineMs": p.deadline_ms}))
}

/// Puts `source` in place of the running binary, keeping the current one as
/// `.previous`, and records the switch as pending.
fn switch(dir: &Path, source: &Path, to: &str, kind: Kind, now_ms: u64) -> io::Result<Pending> {
    fs::create_dir_all(dir.join("bin"))?;
    let new = bin(dir, ".new");
    fs::rename(source, &new)?;
    fs::set_permissions(&new, fs::Permissions::from_mode(0o755))?;
    let v = versions(dir);
    let had_current = bin(dir, "").exists();
    if had_current {
        fs::rename(bin(dir, ""), bin(dir, ".previous"))?;
    }
    fs::rename(&new, bin(dir, ""))?;
    sync_dir(&dir.join("bin"));
    let _ = fs::remove_file(update_dir(dir).join("package.json"));
    let from = v.current.unwrap_or_else(|| "unknown".into());
    save_versions(dir, &Versions { current: Some(to.to_owned()), previous: had_current.then(|| from.clone()) })?;
    let p = Pending { kind, from, to: to.to_owned(), started_ms: now_ms, deadline_ms: now_ms + deadline_ms() };
    write_json(&pending_path(dir), &p)?;
    Ok(p)
}

/// Claims the pending switch: renames `pending.json` away. Only one of the
/// confirmation and the guard can succeed.
fn claim(dir: &Path) -> Option<Pending> {
    let taken = update_dir(dir).join(format!("pending.{}.taken", std::process::id()));
    fs::rename(pending_path(dir), &taken).ok()?;
    let p = read_json(&taken);
    let _ = fs::remove_file(&taken);
    p
}

fn record(dir: &Path, p: &Pending, result: Outcome, reason: Option<&str>, now_ms: u64) {
    let last = Last { result, kind: p.kind, from: p.from.clone(), to: p.to.clone(), reason: reason.map(str::to_owned), at_ms: now_ms };
    if let Err(e) = write_json(&update_dir(dir).join("last.json"), &last) {
        eprintln!("bedussi-hub: update: cannot write last.json: {e}");
    }
}

/// Undoes a pending switch if it can claim it: the current binary becomes
/// `.failed` and `.previous` comes back. Returns whether it did.
pub fn take_back(dir: &Path, reason: &str, now_ms: u64) -> io::Result<bool> {
    let Some(p) = claim(dir) else { return Ok(false) };
    if !bin(dir, ".previous").exists() {
        record(dir, &p, Outcome::RolledBack, Some(&format!("{reason}; no previous binary to go back to")), now_ms);
        return Ok(false);
    }
    fs::rename(bin(dir, ""), bin(dir, ".failed"))?;
    fs::rename(bin(dir, ".previous"), bin(dir, ""))?;
    sync_dir(&dir.join("bin"));
    save_versions(dir, &Versions { current: Some(p.from.clone()), previous: None })?;
    ask_db_restore(dir, &p.from, &p.to);
    record(dir, &p, Outcome::RolledBack, Some(reason), now_ms);
    eprintln!("bedussi-hub: update: rolled back {} -> {}: {reason}", p.to, p.from);
    Ok(true)
}

/// Called once the API is listening. Records this binary's version, and if
/// it is the target of a pending switch, confirms it after [`CONFIRM_AFTER`]
/// if the listener still accepts connections.
pub fn confirm_when_healthy(dir: PathBuf, port: u16) {
    let mut v = versions(&dir);
    if v.current.as_deref() != Some(VERSION) {
        // A dev install, or the first start of an updated binary.
        v.current = Some(VERSION.to_owned());
        let _ = save_versions(&dir, &v);
    }
    let Some(p) = pending(&dir).filter(|p| p.to == VERSION) else { return };
    thread::spawn(move || {
        thread::sleep(CONFIRM_AFTER);
        if std::net::TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_secs(3)).is_err() {
            eprintln!("bedussi-hub: update: own listener does not answer; not confirming {}", p.to);
            return;
        }
        if let Some(p) = claim(&dir) {
            record(&dir, &p, Outcome::Installed, None, crate::now_ms());
            eprintln!("bedussi-hub: update: {} confirmed (was {})", p.to, p.from);
        }
    });
}

/// Starts the guard in a transient systemd unit, so it outlives the
/// service it restarts. It runs from the previous binary when that one has
/// a guard (any release from this one on), else from the new one.
pub fn spawn_guard(dir: &Path) -> io::Result<()> {
    let prev = bin(dir, ".previous");
    let has_guard = |b: &Path| {
        Command::new(b)
            .args(["guard", "--probe"])
            .output()
            .is_ok_and(|o| o.status.success())
    };
    let guard = if has_guard(&prev) { prev } else { bin(dir, "") };
    let unit = format!("bedussi-update-guard-{}", crate::now_ms());
    let out = Command::new("systemd-run")
        .args(["--unit", &unit, "--collect", "--quiet", "--property=Nice=10"])
        .arg(&guard)
        .args(["guard", "--dir"])
        .arg(dir)
        .output()?;
    if out.status.success() {
        Ok(())
    } else {
        Err(io::Error::other(String::from_utf8_lossy(&out.stderr).trim().to_owned()))
    }
}

fn systemctl(args: &[&str]) -> bool {
    Command::new("systemctl").args(args).status().is_ok_and(|s| s.success())
}

fn service_prop(name: &str) -> Option<String> {
    let out = Command::new("systemctl").args(["show", "-p", name, "--value", SERVICE]).output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn restarts() -> u64 {
    service_prop("NRestarts").and_then(|n| n.parse().ok()).unwrap_or(0)
}

/// `bedussi-hub guard --dir DIR`: restarts the service onto the new binary
/// and watches it; see the module notes. `--now REASON` only rolls back a
/// pending switch (for `bedussi-rollback.service`). `--probe` exits 0, so a
/// switch can tell this binary has a guard.
pub fn guard_main(args: &[String]) -> i32 {
    let mut dir = PathBuf::from("/persistent/bedussi");
    let mut now_reason = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--probe" => return 0,
            "--dir" => dir = it.next().map_or(dir, PathBuf::from),
            "--now" => now_reason = it.next().cloned(),
            other => {
                eprintln!("bedussi-hub guard: unknown argument {other}");
                return 2;
            }
        }
    }
    if let Some(reason) = now_reason {
        return match take_back(&dir, &reason, crate::now_ms()) {
            Ok(_) => 0,
            Err(e) => {
                eprintln!("bedussi-hub guard: {e}");
                1
            }
        };
    }
    let Some(p) = pending(&dir) else {
        eprintln!("bedussi-hub guard: nothing pending");
        return 0;
    };
    // Let the API answer the request that started this before the restart.
    thread::sleep(Duration::from_secs(2));
    eprintln!("bedussi-hub guard: restarting onto {} (from {})", p.to, p.from);
    let roll = |reason: &str| {
        match take_back(&dir, reason, crate::now_ms()) {
            Ok(true) => {
                let _ = systemctl(&["reset-failed", SERVICE]);
                let _ = systemctl(&["restart", SERVICE]);
            }
            Ok(false) => {}
            Err(e) => eprintln!("bedussi-hub guard: rollback failed: {e}"),
        }
    };
    let _ = systemctl(&["reset-failed", SERVICE]);
    if !systemctl(&["restart", SERVICE]) {
        roll("the service did not restart");
        return 1;
    }
    let base = restarts();
    loop {
        thread::sleep(Duration::from_secs(1));
        if !pending_path(&dir).exists() {
            eprintln!("bedussi-hub guard: {} confirmed itself", p.to);
            return 0;
        }
        if restarts() >= base + 2 || service_prop("ActiveState").as_deref() == Some("failed") {
            roll("the new version kept crashing");
            return 1;
        }
        if crate::now_ms() > p.deadline_ms {
            roll(&format!("the new version did not confirm itself within {} s", DEADLINE.as_secs()));
            return 1;
        }
    }
}

/// `bedussi-hub install --dir DIR MANIFEST`: what the Mac installer runs on
/// the hub, from the new binary, after copying it to `update/package`. Checks
/// the signature, switches the hub to the release's channel and installs.
/// With no binary installed before, it just starts the service.
pub fn install_main(args: &[String]) -> i32 {
    let mut dir = PathBuf::from("/persistent/bedussi");
    let mut manifest = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--dir" => dir = it.next().map_or(dir, PathBuf::from),
            m if manifest.is_none() && !m.starts_with('-') => manifest = Some(PathBuf::from(m)),
            other => {
                eprintln!("bedussi-hub install: unknown argument {other}");
                return 2;
            }
        }
    }
    let Some(manifest) = manifest else {
        eprintln!("usage: bedussi-hub install [--dir DIR] MANIFEST");
        return 2;
    };
    let now = crate::now_ms();
    let run = || -> Result<String, Fail> {
        let bytes = fs::read(&manifest).map_err(|e| (400, format!("{}: {e}", manifest.display())))?;
        if active_pending(&dir, now).is_some() {
            return Err((409, "an update is in progress".into()));
        }
        let m = check(&dir, &bytes)?;
        set_channel(&dir, m.channel).map_err(io500)?;
        let fresh = !bin(&dir, "").exists();
        if !fresh {
            back_up(&dir, now)?;
        }
        let p = switch(&dir, &package(&dir), &m.version, Kind::Install, now).map_err(io500)?;
        if fresh {
            // Nothing to go back to: start it and let it confirm itself.
            let _ = systemctl(&["reset-failed", SERVICE]);
            if !systemctl(&["restart", SERVICE]) {
                return Err((500, "the service did not start".into()));
            }
            return Ok(format!("installed {} (first install)", p.to));
        }
        start_guard(&dir, &p, now, spawn_guard)?;
        Ok(format!("switching {} -> {}; the guard checks it within {} s", p.from, p.to, DEADLINE.as_secs()))
    };
    match run() {
        Ok(msg) => {
            println!("{msg}");
            0
        }
        Err((_, e)) => {
            eprintln!("bedussi-hub install: {e}");
            1
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use bedussi_release::{SCHEMA, SigningKey};

    pub fn no_guard(_: &Path) -> io::Result<()> {
        Ok(())
    }
    fn failing_guard(_: &Path) -> io::Result<()> {
        Err(io::Error::other("no systemd-run"))
    }

    /// A fake aarch64 binary with a marker.
    pub fn elf(marker: &str) -> Vec<u8> {
        let mut b = vec![0x7f, b'E', b'L', b'F', 2, 1, 1, 0];
        b.resize(18, 0);
        b.extend([183, 0]);
        b.extend(marker.as_bytes());
        b
    }

    /// A manifest for `body`, signed with a throwaway key: it verifies only
    /// where the check uses that key, so `check` must refuse it.
    fn manifest(body: &[u8], version: &str, channel: Channel) -> Manifest {
        let (sha256, size) = bedussi_release::sha256_reader(body).unwrap();
        let mut m = Manifest {
            schema: SCHEMA,
            name: "bedussi-hub".into(),
            version: version.into(),
            channel,
            target: TARGET.into(),
            file: "bedussi-hub".into(),
            size,
            sha256,
            commit: "c".into(),
            published: "2026-12-09T00:00:00Z".into(),
            min_app_version: "0.1.0".into(),
            notes: String::new(),
            key_id: String::new(),
            signature: String::new(),
        };
        m.sign(&SigningKey::generate().unwrap().0).unwrap();
        m
    }

    fn installed(dir: &Path, marker: &str, version: &str) {
        fs::create_dir_all(dir.join("bin")).unwrap();
        fs::write(bin(dir, ""), elf(marker)).unwrap();
        save_versions(dir, &Versions { current: Some(version.into()), previous: None }).unwrap();
    }

    fn upload(dir: &Path, body: &[u8]) -> Result<Value, Fail> {
        receive(dir, body, body.len() as u64, 1)
    }

    #[test]
    fn upload_checks_and_hashes() {
        let dir = files::test_dir("update-upload");
        let body = elf("new");
        let info = upload(&dir, &body).unwrap();
        assert_eq!(info["size"], body.len());
        assert_eq!(info["sha256"], bedussi_release::sha256_reader(&body[..]).unwrap().0);
        assert_eq!(fs::read(package(&dir)).unwrap(), body);
        assert_eq!(status(&dir, 1)["package"]["size"], body.len());
        // Not a hub binary, short, too big, empty.
        assert_eq!(upload(&dir, b"<html>not found</html>").unwrap_err().0, 400);
        assert_eq!(receive(&dir, &body[..5], 10, 1).unwrap_err().0, 400);
        assert_eq!(receive(&dir, &body[..], MAX_PACKAGE_BYTES + 1, 1).unwrap_err().0, 413);
        assert_eq!(upload(&dir, b"").unwrap_err().0, 400);
        assert!(!update_dir(&dir).join("package.part").exists());
        // The earlier good package is still there.
        assert_eq!(fs::read(package(&dir)).unwrap(), body);
    }

    #[test]
    fn install_refuses_unsigned_and_mismatched() {
        let dir = files::test_dir("update-refuse");
        installed(&dir, "old", "0.1.0");
        let body = elf("new");
        // No package yet: signature is checked first, and this one is signed
        // with a key the hub does not trust.
        let m = manifest(&body, "0.2.0", Channel::Stable);
        let raw = serde_json::to_vec(&m).unwrap();
        upload(&dir, &body).unwrap();
        let (code, msg) = install(&dir, &raw, 1, no_guard).unwrap_err();
        assert_eq!(code, 403, "{msg}");
        assert!(msg.contains("unknown key"), "{msg}");
        assert_eq!(install(&dir, b"{", 1, no_guard).unwrap_err().0, 400);
        // Nothing moved.
        assert_eq!(fs::read(bin(&dir, "")).unwrap(), elf("old"));
        assert!(pending(&dir).is_none());
    }

    /// Runs the switch itself, past the signature check (which the tests
    /// above and bedussi-release cover).
    fn switch_to(dir: &Path, body: &[u8], version: &str, now: u64) -> Pending {
        upload(dir, body).unwrap();
        let p = switch(dir, &package(dir), version, Kind::Install, now).unwrap();
        start_guard(dir, &p, now, no_guard).unwrap();
        p
    }

    #[test]
    fn switch_confirm_and_rollback() {
        let dir = files::test_dir("update-switch");
        installed(&dir, "old", "0.1.0");
        let p = switch_to(&dir, &elf("new"), "0.2.0", 1000);
        assert_eq!((p.from.as_str(), p.to.as_str(), p.deadline_ms), ("0.1.0", "0.2.0", 1000 + deadline_ms()));
        assert_eq!(fs::read(bin(&dir, "")).unwrap(), elf("new"));
        assert_eq!(fs::read(bin(&dir, ".previous")).unwrap(), elf("old"));
        assert!(fs::metadata(bin(&dir, "")).unwrap().permissions().mode() & 0o111 != 0);
        assert_eq!(versions(&dir), Versions { current: Some("0.2.0".into()), previous: Some("0.1.0".into()) });
        let s = status(&dir, 2000);
        assert_eq!(s["pending"]["to"], "0.2.0");
        assert_eq!(s["previous"], "0.1.0");
        assert!(s["package"].is_null());

        // A second install waits for this one.
        upload(&dir, &elf("other")).unwrap_err();
        assert_eq!(install(&dir, b"{}", 2000, no_guard).unwrap_err().0, 409);
        assert_eq!(rollback(&dir, 2000, no_guard).unwrap_err().0, 409);

        // The guard times out first: the old binary comes back.
        assert!(take_back(&dir, "timeout", 3000).unwrap());
        assert_eq!(fs::read(bin(&dir, "")).unwrap(), elf("old"));
        assert_eq!(fs::read(bin(&dir, ".failed")).unwrap(), elf("new"));
        assert!(!bin(&dir, ".previous").exists());
        assert_eq!(versions(&dir).current.as_deref(), Some("0.1.0"));
        let last: Last = read_json(&update_dir(&dir).join("last.json")).unwrap();
        assert_eq!((last.result, last.reason.as_deref()), (Outcome::RolledBack, Some("timeout")));
        // The new binary's confirmation, too late, finds nothing to claim.
        assert!(claim(&dir).is_none());
        assert!(!take_back(&dir, "again", 4000).unwrap());

        // Again, and this time the new binary confirms first.
        switch_to(&dir, &elf("new2"), "0.2.1", 5000);
        let p = claim(&dir).unwrap();
        record(&dir, &p, Outcome::Installed, None, 6000);
        assert!(!take_back(&dir, "late guard", 7000).unwrap());
        assert_eq!(fs::read(bin(&dir, "")).unwrap(), elf("new2"));
        assert_eq!(status(&dir, 8000)["last"]["result"], "installed");

        // Manual rollback swaps current and previous, guarded the same way.
        let r = rollback(&dir, 9000, no_guard).unwrap();
        assert_eq!((r["from"].as_str(), r["to"].as_str()), (Some("0.2.1"), Some("0.1.0")));
        assert_eq!(fs::read(bin(&dir, "")).unwrap(), elf("old"));
        assert_eq!(fs::read(bin(&dir, ".previous")).unwrap(), elf("new2"));
        // ...and if the old one does not come up, the guard undoes that.
        assert!(take_back(&dir, "timeout", 10_000).unwrap());
        assert_eq!(fs::read(bin(&dir, "")).unwrap(), elf("new2"));
    }

    /// Writes `v` into a WAL database and returns the open connection, so
    /// the write can stay in the WAL.
    fn put(dir: &Path, v: i64) -> rusqlite::Connection {
        let c = rusqlite::Connection::open(db(dir)).unwrap();
        c.execute_batch("PRAGMA journal_mode = WAL; CREATE TABLE IF NOT EXISTS t (v INTEGER); DELETE FROM t;").unwrap();
        c.execute("INSERT INTO t VALUES (?1)", [v]).unwrap();
        c
    }
    fn get(path: &Path) -> i64 {
        rusqlite::Connection::open(path).unwrap().query_row("SELECT v FROM t", [], |r| r.get(0)).unwrap()
    }
    fn tag(dir: &Path) -> Option<String> {
        read_json::<DbBackup>(&db_backup_info(dir)).map(|t| t.version)
    }

    #[test]
    fn rollback_brings_the_database_back() {
        let dir = files::test_dir("update-db");
        installed(&dir, "old", "0.1.0");
        // No database yet: nothing to keep.
        back_up(&dir, 1).unwrap();
        assert!(!db_backup(&dir).exists());

        // The running hub holds the database open; the copy has its WAL too.
        let live = put(&dir, 1);
        back_up(&dir, 1000).unwrap();
        drop(live);
        assert_eq!((get(&db_backup(&dir)), tag(&dir).as_deref()), (1, Some("0.1.0")));
        switch_to(&dir, &elf("new"), "0.2.0", 1000);
        drop(put(&dir, 2)); // the new version changes the database

        // It never confirms: the old binary is back and asks for its database.
        assert!(take_back(&dir, "timeout", 3000).unwrap());
        assert!(db_restore_path(&dir).exists());
        // A version that is not the one asked for leaves it.
        assert!(!restore_db(&dir, "0.2.0", 3500).unwrap());
        assert_eq!(get(&db(&dir)), 2);
        ask_db_restore(&dir, "0.1.0", "0.2.0");
        assert!(restore_db(&dir, "0.1.0", 4000).unwrap());
        assert_eq!(get(&db(&dir)), 1);
        // The newer database is kept, one backup only.
        assert_eq!((get(&db_backup(&dir)), tag(&dir).as_deref()), (2, Some("0.2.0")));
        assert!(!db_restore_path(&dir).exists());
        assert!(!update_dir(&dir).join("bedussi.db.backup.part").exists());
        // Nothing asked: nothing done.
        assert!(!restore_db(&dir, "0.1.0", 4500).unwrap());

        // Installed and confirmed, then a manual rollback: same swap.
        drop(put(&dir, 3));
        back_up(&dir, 5000).unwrap();
        assert_eq!((get(&db_backup(&dir)), tag(&dir).as_deref()), (3, Some("0.1.0")));
        switch_to(&dir, &elf("new2"), "0.2.1", 5000);
        let p = claim(&dir).unwrap();
        record(&dir, &p, Outcome::Installed, None, 6000);
        drop(put(&dir, 4));
        rollback(&dir, 9000, no_guard).unwrap();
        assert!(restore_db(&dir, "0.1.0", 9500).unwrap());
        assert_eq!((get(&db(&dir)), get(&db_backup(&dir)), tag(&dir).as_deref()), (3, 4, Some("0.2.1")));
        // ...and when that is undone too, 0.2.1 gets its own back.
        assert!(take_back(&dir, "timeout", 10_000).unwrap());
        assert!(restore_db(&dir, "0.2.1", 10_500).unwrap());
        assert_eq!((get(&db(&dir)), get(&db_backup(&dir)), tag(&dir).as_deref()), (4, 3, Some("0.1.0")));
    }

    #[test]
    fn a_backup_of_another_version_is_not_restored() {
        let dir = files::test_dir("update-db-other");
        installed(&dir, "old", "0.1.0");
        drop(put(&dir, 1));
        back_up(&dir, 1).unwrap();
        // The slot holds 0.1.0's database, but 0.0.9 is asked for.
        ask_db_restore(&dir, "0.0.9", "0.1.0");
        assert!(!restore_db(&dir, "0.0.9", 2).unwrap());
        assert_eq!((get(&db(&dir)), tag(&dir).as_deref()), (1, Some("0.1.0")));
        assert!(!db_restore_path(&dir).exists());
        // A new backup cancels an old request.
        ask_db_restore(&dir, "0.1.0", "0.2.0");
        back_up(&dir, 3).unwrap();
        assert!(!db_restore_path(&dir).exists());
    }

    #[test]
    fn guard_that_cannot_start_undoes_the_switch() {
        let dir = files::test_dir("update-noguard");
        installed(&dir, "old", "0.1.0");
        upload(&dir, &elf("new")).unwrap();
        let p = switch(&dir, &package(&dir), "0.2.0", Kind::Install, 1).unwrap();
        assert_eq!(start_guard(&dir, &p, 1, failing_guard).unwrap_err().0, 500);
        assert_eq!(fs::read(bin(&dir, "")).unwrap(), elf("old"));
        assert!(pending(&dir).is_none());
    }

    #[test]
    fn stale_pending_does_not_block() {
        let dir = files::test_dir("update-stale");
        installed(&dir, "old", "0.1.0");
        let p = switch_to(&dir, &elf("new"), "0.2.0", 1000);
        let late = p.deadline_ms + 61_000;
        assert!(status(&dir, late)["pending"].is_null());
        assert_eq!(upload(&dir, &elf("newer")).unwrap_err().0, 409);
        receive(&dir, &elf("newer")[..], elf("newer").len() as u64, late).unwrap();
    }

    #[test]
    fn channel_setting() {
        let dir = files::test_dir("update-channel");
        assert_eq!(channel(&dir), Channel::Stable);
        set_channel(&dir, Channel::Nightly).unwrap();
        assert_eq!(channel(&dir), Channel::Nightly);
        assert_eq!(status(&dir, 0)["channel"], "nightly");
        assert!(accepts(Channel::Stable, Channel::Stable));
        assert!(!accepts(Channel::Stable, Channel::Nightly));
        assert!(accepts(Channel::Nightly, Channel::Nightly));
        assert!(accepts(Channel::Nightly, Channel::Stable));
    }
}
