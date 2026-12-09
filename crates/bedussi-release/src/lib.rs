//! Signed releases of the Bedussi hub (PRD 5.12, 5.13).
//!
//! A release is two files: the static `bedussi-hub` binary and a
//! [`Manifest`] that names it by size and SHA-256 and carries an ed25519
//! signature over its fields. The hub, the Mac installer and the app all
//! check the same signature against the keys in [`TRUSTED_KEYS`].
//!
//! Versions follow semver order ([`Version`]). Stable releases are plain
//! (`0.2.0`); nightlies are pre-releases of the next minor version
//! (`0.3.0-nightly.20261210`), so they sort after the stable they were built
//! on and before the next stable. See `docs/RELEASES.md`.

use std::cmp::Ordering;
use std::fmt;

use ring::signature::{ED25519, Ed25519KeyPair, KeyPair, UnparsedPublicKey};
use serde::{Deserialize, Serialize};

/// The only thing released so far.
pub const NAME: &str = "bedussi-hub";
/// The Pod 4 hub: aarch64 Linux, static musl binary.
pub const TARGET: &str = "aarch64-unknown-linux-musl";
/// Manifest format.
pub const SCHEMA: u32 = 1;

/// A public key releases may be signed with.
#[derive(Debug, Clone, Copy)]
pub struct TrustedKey {
    /// [`key_id`] of `public`.
    pub id: &'static str,
    /// The 32-byte ed25519 public key, hex.
    pub public: &'static str,
}

/// The keys a hub built from this source accepts. The private half of each
/// lives only in the `HUB_SIGNING_KEY` GitHub Actions secret and the owner's
/// backup. To rotate, add the new key here, release with the old key, then
/// sign with the new one and drop the old (docs/RELEASES.md).
pub const TRUSTED_KEYS: &[TrustedKey] = &[TrustedKey {
    // Made 2026-12-09.
    id: "6baf337a0aa36179",
    public: "0db4f80e818d5157c5932cb737a447863d68c73c82ee4e07d1084f2c4b74d5b1",
}];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    Stable,
    Nightly,
}

impl Channel {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Channel::Stable => "stable",
            Channel::Nightly => "nightly",
        }
    }

    /// `stable` or `nightly`.
    pub fn parse(s: &str) -> Result<Channel, String> {
        match s {
            "stable" => Ok(Channel::Stable),
            "nightly" => Ok(Channel::Nightly),
            _ => Err(format!("unknown channel {s:?}")),
        }
    }

    /// The channel a version belongs to: nightly for `-nightly.*`
    /// pre-releases, stable for plain versions, none for anything else
    /// (dev builds).
    #[must_use]
    pub fn of(v: &Version) -> Option<Channel> {
        match v.pre.first() {
            None => Some(Channel::Stable),
            Some(Ident::Alpha(a)) if a == "nightly" && v.pre.len() >= 2 => Some(Channel::Nightly),
            Some(_) => None,
        }
    }
}

/// One release, as published next to the binary (`manifest.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
/// Unknown fields are ignored (and not signed), so a newer manifest still
/// reads; incompatible changes bump `schema`.
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub schema: u32,
    pub name: String,
    pub version: String,
    pub channel: Channel,
    pub target: String,
    /// The binary's file name in the release.
    pub file: String,
    pub size: u64,
    /// SHA-256 of the binary, lower-case hex.
    pub sha256: String,
    /// The git commit it was built from.
    pub commit: String,
    /// When it was built, RFC 3339 UTC.
    pub published: String,
    /// The oldest app (`CFBundleShortVersionString`) that can drive it.
    pub min_app_version: String,
    /// What changed. Not signed.
    #[serde(default)]
    pub notes: String,
    pub key_id: String,
    /// ed25519 over [`Manifest::signed_message`], hex.
    pub signature: String,
}

impl Manifest {
    /// The bytes the signature covers: every field but `notes` and
    /// `signature`, one `key=value` per line. Refuses values with line breaks
    /// so no field can pose as another.
    pub fn signed_message(&self) -> Result<Vec<u8>, String> {
        let fields = [
            ("schema", self.schema.to_string()),
            ("name", self.name.clone()),
            ("version", self.version.clone()),
            ("channel", self.channel.as_str().to_owned()),
            ("target", self.target.clone()),
            ("file", self.file.clone()),
            ("size", self.size.to_string()),
            ("sha256", self.sha256.clone()),
            ("commit", self.commit.clone()),
            ("published", self.published.clone()),
            ("minAppVersion", self.min_app_version.clone()),
            ("keyId", self.key_id.clone()),
        ];
        let mut out = String::from("bedussi-release-v1\n");
        for (k, v) in fields {
            if v.contains(['\n', '\r']) {
                return Err(format!("{k} has a line break"));
            }
            out.push_str(k);
            out.push('=');
            out.push_str(&v);
            out.push('\n');
        }
        Ok(out.into_bytes())
    }

    /// Checks the fields make sense together: schema, name, target, a valid
    /// version on the stated channel, a SHA-256, a file name without paths.
    pub fn check_fields(&self) -> Result<Version, String> {
        if self.schema != SCHEMA {
            return Err(format!("manifest schema {} (this build reads {SCHEMA})", self.schema));
        }
        if self.name != NAME {
            return Err(format!("release is {:?}, not {NAME}", self.name));
        }
        if self.target != TARGET {
            return Err(format!("release is for {}, not {TARGET}", self.target));
        }
        let v = Version::parse(&self.version)?;
        if Channel::of(&v) != Some(self.channel) {
            return Err(format!("version {} is not a {} version", self.version, self.channel.as_str()));
        }
        Version::parse(&self.min_app_version).map_err(|e| format!("minAppVersion: {e}"))?;
        if !is_hex(&self.sha256, 64) {
            return Err("sha256 must be 64 lower-case hex characters".into());
        }
        if self.file.is_empty() || self.file.contains(['/', '\\']) || self.file.starts_with('.') {
            return Err(format!("bad file name {:?}", self.file));
        }
        Ok(v)
    }

    /// Signs in place with `key`.
    pub fn sign(&mut self, key: &SigningKey) -> Result<(), String> {
        self.key_id = key.id();
        let msg = self.signed_message()?;
        self.signature = hex(key.pair.sign(&msg).as_ref());
        Ok(())
    }

    /// Checks the fields and the signature against `keys`. Returns the
    /// version.
    pub fn verify(&self, keys: &[TrustedKey]) -> Result<Version, String> {
        let v = self.check_fields()?;
        let key = keys
            .iter()
            .find(|k| k.id == self.key_id)
            .ok_or_else(|| format!("signed with unknown key {:?}", self.key_id))?;
        let public = unhex(key.public).ok_or("bad trusted key")?;
        let sig = unhex(&self.signature).ok_or("signature is not hex")?;
        UnparsedPublicKey::new(&ED25519, public)
            .verify(&self.signed_message()?, &sig)
            .map_err(|_| "bad signature".to_owned())?;
        Ok(v)
    }

    /// Checks a downloaded binary against the manifest.
    pub fn check_package(&self, size: u64, sha256: &str) -> Result<(), String> {
        if size != self.size {
            return Err(format!("package is {size} bytes, manifest says {}", self.size));
        }
        if sha256 != self.sha256 {
            return Err("package SHA-256 does not match the manifest".into());
        }
        Ok(())
    }
}

/// An ed25519 private key, kept as hex PKCS#8 (one line) in a file or the
/// `HUB_SIGNING_KEY` secret.
pub struct SigningKey {
    pair: Ed25519KeyPair,
}

impl SigningKey {
    /// A new key: `(key, the hex PKCS#8 to store)`.
    pub fn generate() -> Result<(SigningKey, String), String> {
        let rng = ring::rand::SystemRandom::new();
        let doc = Ed25519KeyPair::generate_pkcs8(&rng).map_err(|_| "no randomness")?;
        let text = hex(doc.as_ref());
        Ok((SigningKey::parse(&text)?, text))
    }

    pub fn parse(text: &str) -> Result<SigningKey, String> {
        let bytes = unhex(text.trim()).ok_or("signing key is not hex PKCS#8")?;
        let pair = Ed25519KeyPair::from_pkcs8(&bytes).map_err(|_| "signing key is not ed25519 PKCS#8")?;
        Ok(SigningKey { pair })
    }

    /// The public key, hex.
    #[must_use]
    pub fn public_hex(&self) -> String {
        hex(self.pair.public_key().as_ref())
    }

    #[must_use]
    pub fn id(&self) -> String {
        key_id(self.pair.public_key().as_ref())
    }
}

/// The first 8 bytes of SHA-256 of the public key, hex.
#[must_use]
pub fn key_id(public: &[u8]) -> String {
    hex(&ring::digest::digest(&ring::digest::SHA256, public).as_ref()[..8])
}

#[must_use]
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[must_use]
pub fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}

fn is_hex(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// SHA-256 of a byte stream, hex, and its length.
pub fn sha256_reader<R: std::io::Read>(mut r: R) -> std::io::Result<(String, u64)> {
    let mut ctx = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buf = vec![0u8; 64 * 1024];
    let mut n = 0u64;
    loop {
        let k = r.read(&mut buf)?;
        if k == 0 {
            break;
        }
        ctx.update(&buf[..k]);
        n += k as u64;
    }
    Ok((hex(ctx.finish().as_ref()), n))
}

/// True for a 64-bit little-endian ELF executable for aarch64: a cheap
/// check that a package is a hub binary and not, say, an HTML error page.
#[must_use]
pub fn is_aarch64_elf(head: &[u8]) -> bool {
    head.len() >= 20 && head[..4] == *b"\x7fELF" && head[4] == 2 && head[5] == 1 && head[18..20] == [183, 0]
}

/// A semver pre-release identifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ident {
    Num(u64),
    Alpha(String),
}

impl Ord for Ident {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Ident::Num(a), Ident::Num(b)) => a.cmp(b),
            (Ident::Num(_), Ident::Alpha(_)) => Ordering::Less,
            (Ident::Alpha(_), Ident::Num(_)) => Ordering::Greater,
            (Ident::Alpha(a), Ident::Alpha(b)) => a.cmp(b),
        }
    }
}

impl PartialOrd for Ident {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// `MAJOR.MINOR.PATCH[-PRE]`, ordered the semver way. Build metadata
/// (`+...`) is not accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Vec<Ident>,
}

impl Version {
    pub fn parse(s: &str) -> Result<Version, String> {
        let bad = || format!("bad version {s:?}");
        let (core, pre) = match s.split_once('-') {
            Some((c, p)) => (c, Some(p)),
            None => (s, None),
        };
        let num = |p: &str| -> Result<u64, String> {
            if p.is_empty() || (p.len() > 1 && p.starts_with('0')) || !p.bytes().all(|b| b.is_ascii_digit()) {
                return Err(bad());
            }
            p.parse().map_err(|_| bad())
        };
        let mut parts = core.split('.');
        let (Some(a), Some(b), Some(c), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else {
            return Err(bad());
        };
        let mut v = Version { major: num(a)?, minor: num(b)?, patch: num(c)?, pre: Vec::new() };
        if let Some(pre) = pre {
            for id in pre.split('.') {
                if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
                    return Err(bad());
                }
                v.pre.push(if id.bytes().all(|b| b.is_ascii_digit()) { Ident::Num(num(id)?) } else { Ident::Alpha(id.to_owned()) });
            }
        }
        Ok(v)
    }

    /// The nightly version for `date` (`YYYYMMDD`) built after stable
    /// `latest` (or after nothing): the next minor, as a pre-release.
    /// `serial` above 1 tells apart several nightlies on one day.
    #[must_use]
    pub fn nightly(latest: Option<&Version>, date: u64, serial: u64) -> Version {
        let (major, minor) = latest.map_or((0, 0), |v| (v.major, v.minor));
        let mut pre = vec![Ident::Alpha("nightly".into()), Ident::Num(date)];
        if serial > 1 {
            pre.push(Ident::Num(serial));
        }
        Version { major, minor: minor + 1, patch: 0, pre }
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => self.pre.cmp(&other.pre),
            })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        for (i, id) in self.pre.iter().enumerate() {
            f.write_str(if i == 0 { "-" } else { "." })?;
            match id {
                Ident::Num(n) => write!(f, "{n}")?,
                Ident::Alpha(a) => f.write_str(a)?,
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap()
    }

    #[test]
    fn version_order() {
        let order = [
            "0.1.0-dev.abc1234",
            "0.1.0",
            "0.1.1",
            "0.2.0-nightly.20261210",
            "0.2.0-nightly.20261210.2",
            "0.2.0-nightly.20261211",
            "0.2.0",
            "0.10.0",
            "1.0.0",
        ];
        for w in order.windows(2) {
            assert!(v(w[0]) < v(w[1]), "{} < {}", w[0], w[1]);
        }
        for s in order {
            assert_eq!(v(s).to_string(), s);
        }
        for bad in ["1", "1.2", "1.2.3.4", "01.2.3", "1.2.3-", "1.2.3-a..b", "1.2.3+meta", "v1.2.3", "1.2.3-01"] {
            assert!(Version::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn nightly_versions() {
        assert_eq!(Version::nightly(None, 20261210, 1).to_string(), "0.1.0-nightly.20261210");
        let stable = v("0.2.3");
        let n = Version::nightly(Some(&stable), 20261210, 1);
        assert_eq!(n.to_string(), "0.3.0-nightly.20261210");
        assert!(n > stable && n < v("0.3.0"));
        assert_eq!(Version::nightly(Some(&stable), 20261210, 2).to_string(), "0.3.0-nightly.20261210.2");
        assert_eq!(Channel::of(&n), Some(Channel::Nightly));
        assert_eq!(Channel::of(&stable), Some(Channel::Stable));
        assert_eq!(Channel::of(&v("0.1.0-dev.abc")), None);
        assert_eq!(Channel::of(&v("0.1.0-nightly")), None);
    }

    fn manifest(body: &[u8]) -> Manifest {
        Manifest {
            schema: SCHEMA,
            name: NAME.into(),
            version: "0.2.0".into(),
            channel: Channel::Stable,
            target: TARGET.into(),
            file: "bedussi-hub-0.2.0-aarch64-unknown-linux-musl".into(),
            size: body.len() as u64,
            sha256: sha256_reader(body).unwrap().0,
            commit: "0123456789abcdef0123456789abcdef01234567".into(),
            published: "2026-12-09T12:00:00Z".into(),
            min_app_version: "0.1.0".into(),
            notes: "First release.".into(),
            key_id: String::new(),
            signature: String::new(),
        }
    }

    fn trusted(key: &SigningKey) -> Vec<TrustedKey> {
        // Leaked on purpose: tests only.
        let id: &'static str = Box::leak(key.id().into_boxed_str());
        let public: &'static str = Box::leak(key.public_hex().into_boxed_str());
        vec![TrustedKey { id, public }]
    }

    #[test]
    fn sign_and_verify() {
        let (key, text) = SigningKey::generate().unwrap();
        assert_eq!(SigningKey::parse(&format!("{text}\n")).unwrap().public_hex(), key.public_hex());
        let keys = trusted(&key);
        let body = b"\x7fELF binary";
        let mut m = manifest(body);
        m.sign(&key).unwrap();
        assert_eq!(m.verify(&keys).unwrap(), v("0.2.0"));
        let (sha, size) = sha256_reader(&body[..]).unwrap();
        m.check_package(size, &sha).unwrap();
        assert!(m.check_package(size - 1, &sha).is_err());

        // Round trip through JSON keeps it valid.
        let back: Manifest = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        back.verify(&keys).unwrap();

        // Notes are not signed; everything else is.
        let mut t = m.clone();
        t.notes = "changed".into();
        t.verify(&keys).unwrap();
        for tamper in [
            |m: &mut Manifest| m.version = "0.2.1".into(),
            |m: &mut Manifest| m.sha256 = "0".repeat(64),
            |m: &mut Manifest| m.size += 1,
            |m: &mut Manifest| m.min_app_version = "9.0.0".into(),
            |m: &mut Manifest| m.commit = "x".into(),
        ] {
            let mut t = m.clone();
            tamper(&mut t);
            assert_eq!(t.verify(&keys).unwrap_err(), "bad signature");
        }

        // Another key, or no trusted key, fails.
        let (other, _) = SigningKey::generate().unwrap();
        let mut t = m.clone();
        t.sign(&other).unwrap();
        assert!(t.verify(&keys).unwrap_err().contains("unknown key"));
        assert!(m.verify(&[]).is_err());
        assert!(m.verify(&trusted(&other)).is_err());
    }

    #[test]
    fn field_checks() {
        let (key, _) = SigningKey::generate().unwrap();
        let keys = trusted(&key);
        let bad: [fn(&mut Manifest); 7] = [
            |m| m.channel = Channel::Nightly,
            |m| m.target = "x86_64-unknown-linux-gnu".into(),
            |m| m.name = "other".into(),
            |m| m.file = "../bin".into(),
            |m| m.sha256 = "ABC".into(),
            |m| m.version = "0.2.0-dev.1".into(),
            |m| m.commit = "a\nversion=9.9.9".into(),
        ];
        for f in bad {
            let mut m = manifest(b"x");
            f(&mut m);
            assert!(m.sign(&key).is_err() || m.verify(&keys).is_err(), "{m:?}");
        }
        let mut m = manifest(b"x");
        m.version = "0.3.0-nightly.20261210".into();
        m.channel = Channel::Nightly;
        m.sign(&key).unwrap();
        m.verify(&keys).unwrap();
    }

    #[test]
    fn trusted_keys_are_well_formed() {
        for k in TRUSTED_KEYS {
            let public = unhex(k.public).expect("hex");
            assert_eq!(public.len(), 32);
            assert_eq!(key_id(&public), k.id);
        }
    }

    #[test]
    fn elf_check() {
        let mut head = vec![0x7f, b'E', b'L', b'F', 2, 1, 1, 0];
        head.resize(18, 0);
        head.extend([183, 0]);
        assert!(is_aarch64_elf(&head));
        head[18] = 62; // x86-64
        assert!(!is_aarch64_elf(&head));
        assert!(!is_aarch64_elf(b"<html>"));
    }
}
