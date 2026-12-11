//! Paired phones and one-time pairing codes (PRD 5.11).
//!
//! A pairing code is shown once as a QR code. A phone that presents it over
//! TLS gets its own random token, which the hub stores only as a SHA-256 hash.
//! Every request but health and pairing must carry a paired token.
//!
//! Each code comes with a 6-digit short code for typing by hand. It has only
//! 20 bits, so after [`MAX_SHORT_FAILURES`] wrong codes in a row every
//! outstanding short code is voided; the long codes keep working.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::files;

/// How long a pairing code works.
pub const CODE_TTL_MS: u64 = 10 * 60 * 1000;
const MAX_NAME: usize = 64;
/// Wrong codes in a row that void every outstanding short code.
pub const MAX_SHORT_FAILURES: u32 = 5;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: String,
    pub name: String,
    pub token_sha256: String,
    pub created_ms: u64,
    #[serde(default)]
    pub last_seen_ms: Option<u64>,
}

/// What the API shows about a device: never the token hash.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub created_ms: u64,
    pub last_seen_ms: Option<u64>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct DeviceFile {
    devices: Vec<Device>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Code {
    code_sha256: String,
    expires_ms: u64,
    #[serde(default)]
    short: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CodeFile {
    codes: Vec<Code>,
    /// Wrong codes since the last success, new code or voiding.
    #[serde(default)]
    failures: u32,
}

/// A new pairing code and its short twin. Either one pairs a phone once.
#[derive(Debug, Clone)]
pub struct NewCode {
    /// 32 hex characters, for the QR code.
    pub code: String,
    /// 6 decimal digits, for typing by hand.
    pub short_code: String,
    pub expires_ms: u64,
}

/// 6 uniformly random decimal digits.
fn short_code() -> io::Result<String> {
    loop {
        let b = files::random(4)?;
        let n = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        // Reject the top sliver so every code is equally likely.
        if n < u32::MAX - u32::MAX % 1_000_000 {
            return Ok(format!("{:06}", n % 1_000_000));
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum PairError {
    /// Unknown, used or expired code. Deliberately one case.
    BadCode,
    BadName,
    Io(String),
}

pub struct Devices {
    dir: PathBuf,
    list: Vec<Device>,
}

fn devices_path(dir: &Path) -> PathBuf {
    dir.join("devices.json")
}

fn codes_path(dir: &Path) -> PathBuf {
    dir.join("pairing-codes.json")
}

fn read_json<T: Default + for<'de> Deserialize<'de>>(path: &Path) -> io::Result<T> {
    match fs::read(path) {
        Ok(b) => serde_json::from_slice(&b).map_err(io::Error::other),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(e),
    }
}

fn write_json<T: Serialize>(path: &Path, v: &T) -> io::Result<()> {
    files::write_private(path, &serde_json::to_vec_pretty(v).map_err(io::Error::other)?)
}

/// Makes a pairing code and a short code, both valid for [`CODE_TTL_MS`].
/// Used by the `pair` command and by an already-paired phone. Expired codes
/// are dropped and the wrong-code count starts again.
pub fn create_code(dir: &Path, now_ms: u64) -> io::Result<NewCode> {
    let code = files::hex(&files::random(16)?);
    let mut f: CodeFile = read_json(&codes_path(dir))?;
    f.codes.retain(|c| c.expires_ms > now_ms);
    let short_code = loop {
        let s = short_code()?;
        let h = files::sha256_hex(s.as_bytes());
        if !f.codes.iter().any(|c| c.code_sha256 == h) {
            break s;
        }
    };
    let expires_ms = now_ms + CODE_TTL_MS;
    for (c, short) in [(&code, false), (&short_code, true)] {
        f.codes.push(Code {
            code_sha256: files::sha256_hex(c.as_bytes()),
            expires_ms,
            short,
        });
    }
    f.failures = 0;
    write_json(&codes_path(dir), &f)?;
    Ok(NewCode {
        code,
        short_code,
        expires_ms,
    })
}

impl Devices {
    pub fn load(dir: &Path) -> io::Result<Devices> {
        let f: DeviceFile = read_json(&devices_path(dir))?;
        Ok(Devices {
            dir: dir.to_owned(),
            list: f.devices,
        })
    }

    fn save(&self) -> io::Result<()> {
        write_json(
            &devices_path(&self.dir),
            &DeviceFile {
                devices: self.list.clone(),
            },
        )
    }

    /// The device id for a token, if paired. Notes when it was last seen.
    pub fn authenticate(&mut self, token: &str, now_ms: u64) -> Option<String> {
        let hash = files::sha256_hex(token.as_bytes());
        let d = self
            .list
            .iter_mut()
            .find(|d| files::ct_eq(d.token_sha256.as_bytes(), hash.as_bytes()))?;
        d.last_seen_ms = Some(now_ms);
        Some(d.id.clone())
    }

    /// Uses up a pairing code and registers a device. Returns it and its token.
    pub fn pair(&mut self, code: &str, name: &str, now_ms: u64) -> Result<(Device, String), PairError> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > MAX_NAME || name.chars().any(char::is_control) {
            return Err(PairError::BadName);
        }
        let io = |e: io::Error| PairError::Io(e.to_string());
        let mut f: CodeFile = read_json(&codes_path(&self.dir)).map_err(io)?;
        let hash = files::sha256_hex(code.trim().as_bytes());
        let found = f
            .codes
            .iter()
            .position(|c| c.expires_ms > now_ms && files::ct_eq(c.code_sha256.as_bytes(), hash.as_bytes()));
        let Some(i) = found else {
            f.codes.retain(|c| c.expires_ms > now_ms);
            f.failures += 1;
            if f.failures >= MAX_SHORT_FAILURES {
                let before = f.codes.len();
                f.codes.retain(|c| !c.short);
                if f.codes.len() < before {
                    eprintln!("bedussi-hub: {MAX_SHORT_FAILURES} wrong pairing codes, short codes voided");
                }
                f.failures = 0;
            }
            write_json(&codes_path(&self.dir), &f).map_err(io)?;
            return Err(PairError::BadCode);
        };
        f.codes.remove(i);
        f.codes.retain(|c| c.expires_ms > now_ms);
        f.failures = 0;
        write_json(&codes_path(&self.dir), &f).map_err(io)?;

        let token = files::hex(&files::random(32).map_err(io)?);
        let device = Device {
            id: files::hex(&files::random(8).map_err(io)?),
            name: name.to_owned(),
            token_sha256: files::sha256_hex(token.as_bytes()),
            created_ms: now_ms,
            last_seen_ms: Some(now_ms),
        };
        self.list.push(device.clone());
        self.save().map_err(io)?;
        Ok((device, token))
    }

    /// Removes a device. Its token stops working at once.
    pub fn revoke(&mut self, id: &str) -> io::Result<bool> {
        let before = self.list.len();
        self.list.retain(|d| d.id != id);
        if self.list.len() == before {
            return Ok(false);
        }
        self.save()?;
        Ok(true)
    }

    /// Whether a device is still paired.
    #[must_use]
    pub fn has(&self, id: &str) -> bool {
        self.list.iter().any(|d| d.id == id)
    }

    #[must_use]
    pub fn list(&self) -> Vec<DeviceInfo> {
        self.list
            .iter()
            .map(|d| DeviceInfo {
                id: d.id.clone(),
                name: d.name.clone(),
                created_ms: d.created_ms,
                last_seen_ms: d.last_seen_ms,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pair_authenticate_revoke() {
        let dir = files::test_dir("devices");
        let mut d = Devices::load(&dir).unwrap();
        let NewCode { code, expires_ms: exp, .. } = create_code(&dir, 1000).unwrap();
        assert_eq!(exp, 1000 + CODE_TTL_MS);
        assert_eq!(d.pair("nope", "phone", 1001), Err(PairError::BadCode));
        assert_eq!(d.pair(&code, " ", 1001), Err(PairError::BadName));
        let (dev, token) = d.pair(&code, "Alex's iPhone", 1002).unwrap();
        // The code works once.
        assert_eq!(d.pair(&code, "again", 1003), Err(PairError::BadCode));
        assert_eq!(d.authenticate(&token, 2000), Some(dev.id.clone()));
        assert_eq!(d.authenticate("wrong", 2000), None);
        // Survives a restart; the file holds no token.
        let raw = fs::read_to_string(dir.join("devices.json")).unwrap();
        assert!(!raw.contains(&token));
        let mut d2 = Devices::load(&dir).unwrap();
        assert!(d2.authenticate(&token, 3000).is_some());
        assert_eq!(d2.list()[0].name, "Alex's iPhone");
        assert!(d2.revoke(&dev.id).unwrap());
        assert!(!d2.revoke(&dev.id).unwrap());
        assert_eq!(d2.authenticate(&token, 4000), None);
    }

    #[test]
    fn codes_expire() {
        let dir = files::test_dir("codes");
        let mut d = Devices::load(&dir).unwrap();
        let new = create_code(&dir, 0).unwrap();
        assert_eq!(d.pair(&new.code, "late", CODE_TTL_MS + 1), Err(PairError::BadCode));
        assert_eq!(d.pair(&new.short_code, "late", CODE_TTL_MS + 1), Err(PairError::BadCode));
    }

    #[test]
    fn short_code_pairs_once() {
        let dir = files::test_dir("short");
        let mut d = Devices::load(&dir).unwrap();
        let new = create_code(&dir, 0).unwrap();
        assert_eq!(new.short_code.len(), 6);
        assert!(new.short_code.bytes().all(|b| b.is_ascii_digit()));
        d.pair(&format!(" {} ", new.short_code), "typed", 1).unwrap();
        assert_eq!(d.pair(&new.short_code, "again", 2), Err(PairError::BadCode));
        // Its long twin is a separate code and still works.
        d.pair(&new.code, "scanned", 3).unwrap();
    }

    #[test]
    fn wrong_guesses_void_short_codes_only() {
        let dir = files::test_dir("guesses");
        let mut d = Devices::load(&dir).unwrap();
        let a = create_code(&dir, 0).unwrap();
        let b = create_code(&dir, 0).unwrap();
        let wrong = |n: u32| format!("{:06}", (a.short_code.parse::<u32>().unwrap() + n) % 1_000_000);
        for n in 1..MAX_SHORT_FAILURES {
            if wrong(n) != b.short_code {
                assert_eq!(d.pair(&wrong(n), "guess", 1), Err(PairError::BadCode));
            } else {
                assert_eq!(d.pair("000000x", "guess", 1), Err(PairError::BadCode));
            }
        }
        // One short of the limit: still works, and a success resets the count.
        d.pair(&a.short_code, "ok", 2).unwrap();
        for _ in 0..MAX_SHORT_FAILURES {
            assert_eq!(d.pair("nope", "guess", 3), Err(PairError::BadCode));
        }
        assert_eq!(d.pair(&b.short_code, "late", 4), Err(PairError::BadCode));
        d.pair(&b.code, "scanned", 5).unwrap();
        d.pair(&a.code, "scanned", 5).unwrap();
        // A new code gets a fresh count.
        let c = create_code(&dir, 6).unwrap();
        d.pair(&c.short_code, "fresh", 7).unwrap();
    }
}
