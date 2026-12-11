//! `tools/hub/boot/bedussi-recover.sh`: what `bedussi-rollback.service` runs
//! when the hub hit its start limit (docs/notes/crash-recovery.md, gap 3).
//! The script runs here as it does on the hub, with `systemctl` and `sleep`
//! replaced by stubs that write what they were asked to a log, and with this
//! build's `bedussi-hub` as the previous binary doing the rollback.

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;

const HUB: &str = env!("CARGO_BIN_EXE_bedussi-hub");
const PENDING: &str = r#"{"kind":"install","from":"1.0.0","to":"1.1.0","startedMs":1,"deadlineMs":2}"#;

struct Hub {
    root: PathBuf,
}

impl Hub {
    /// A state directory with a current binary, and stubs for the commands.
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("bedussi-recover-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for d in ["dir/bin", "dir/update", "stubs"] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
        let hub = Self { root };
        fs::write(hub.dir().join("bin/bedussi-hub"), "the crashing binary").unwrap();
        hub.stub("systemctl", "echo \"systemctl $*\" >> \"$LOG\"\nif [ \"$1\" = is-failed ]; then [ \"$STILL_FAILED\" = 1 ]; fi\n");
        hub.stub("sleep", "echo \"sleep $*\" >> \"$LOG\"\n");
        hub
    }

    fn dir(&self) -> PathBuf {
        self.root.join("dir")
    }

    fn stub(&self, name: &str, body: &str) {
        executable(&self.root.join("stubs").join(name), body);
    }

    fn pending(&self) -> PathBuf {
        self.dir().join("update/pending.json")
    }

    /// Runs the script; returns what it asked `systemctl` and `sleep` for.
    fn recover(&self, still_failed: bool) -> Vec<String> {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/hub/boot/bedussi-recover.sh");
        let log = self.root.join("log");
        let path = format!("{}:{}", self.root.join("stubs").display(), std::env::var("PATH").unwrap());
        let out = Command::new("/bin/sh")
            .arg(script)
            .env("PATH", path)
            .env("BEDUSSI_DIR", self.dir())
            .env("LOG", &log)
            .env("STILL_FAILED", if still_failed { "1" } else { "0" })
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        fs::read_to_string(&log).unwrap_or_default().lines().map(str::to_owned).collect()
    }
}

impl Drop for Hub {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn executable(path: &Path, body: &str) {
    fs::write(path, format!("#!/bin/sh\n{body}")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

const START: [&str; 2] = ["systemctl reset-failed bedussi-hub.service", "systemctl start --no-block bedussi-hub.service"];

fn waited_then_started() -> Vec<String> {
    let mut v = vec!["sleep 60".to_owned(), "systemctl is-failed --quiet bedussi-hub.service".to_owned()];
    v.extend(START.map(str::to_owned));
    v
}

#[test]
fn a_crash_loop_is_retried_after_a_pause() {
    let hub = Hub::new("retry");
    assert_eq!(hub.recover(true), waited_then_started());
    // Nothing to roll back, so the binary stays.
    assert_eq!(fs::read_to_string(hub.dir().join("bin/bedussi-hub")).unwrap(), "the crashing binary");
}

#[test]
fn a_hub_someone_else_brought_back_is_left_alone() {
    // The update guard restarted it, or it was started or reset by hand,
    // while this waited.
    let hub = Hub::new("left-alone");
    assert_eq!(hub.recover(false), ["sleep 60", "systemctl is-failed --quiet bedussi-hub.service"]);
}

#[test]
fn an_unconfirmed_update_is_rolled_back_and_started_at_once() {
    let hub = Hub::new("rollback");
    fs::write(hub.pending(), PENDING).unwrap();
    symlink(HUB, hub.dir().join("bin/bedussi-hub.previous")).unwrap();

    assert_eq!(hub.recover(true), START, "no pause: the binary that worked is back");

    assert!(!hub.pending().exists());
    assert_eq!(fs::read_to_string(hub.dir().join("bin/bedussi-hub.failed")).unwrap(), "the crashing binary");
    assert_eq!(fs::read_link(hub.dir().join("bin/bedussi-hub")).unwrap(), Path::new(HUB));
    assert!(!hub.dir().join("bin/bedussi-hub.previous").exists());
    let last = fs::read_to_string(hub.dir().join("update/last.json")).unwrap();
    assert!(last.contains(r#""result":"rolledBack""#) && last.contains("start limit"), "{last}");

    // The binary gone back to crash-loops as well: nothing is pending any
    // more, so from here on it is the slow retry.
    fs::remove_file(hub.root.join("log")).unwrap();
    assert_eq!(hub.recover(true), waited_then_started());
    assert!(hub.dir().join("bin/bedussi-hub.failed").exists(), "a second failure does not roll back again");
}

#[test]
fn an_unconfirmed_update_with_nothing_to_go_back_to_is_retried() {
    // A first install: pending, but no previous binary.
    let hub = Hub::new("no-previous");
    fs::write(hub.pending(), PENDING).unwrap();
    assert_eq!(hub.recover(true), waited_then_started());
    assert!(hub.pending().exists());
}

#[test]
fn a_previous_binary_that_cannot_roll_back_does_not_stop_the_retry() {
    // 0.1.0 has no `guard`: it fails, and the update stays pending.
    let hub = Hub::new("old-previous");
    fs::write(hub.pending(), PENDING).unwrap();
    executable(&hub.dir().join("bin/bedussi-hub.previous"), "exit 2\n");
    assert_eq!(hub.recover(true), waited_then_started());
    assert_eq!(fs::read_to_string(hub.dir().join("bin/bedussi-hub")).unwrap(), "the crashing binary");
}
