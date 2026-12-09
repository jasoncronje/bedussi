//! `bedussi-release`: makes and checks signed hub releases.
//!
//! CI signs with it (`.github/workflows/hub-release.yml`), the Mac installer
//! checks with it before anything reaches the hub (`tools/hub/install.sh`).

use std::fs;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::process::ExitCode;

use bedussi_release::{Channel, Manifest, NAME, SCHEMA, SigningKey, TARGET, TRUSTED_KEYS, TrustedKey, Version};

const USAGE: &str = "usage:
  bedussi-release keygen SECRET_FILE
      Make a signing key. Writes the private key (mode 600, never printed)
      and prints the key id and public key for TRUSTED_KEYS.
  bedussi-release sign --key FILE --version V --commit SHA --published RFC3339
                       [--min-app V] [--notes FILE] PACKAGE
      Print the signed manifest for PACKAGE. The channel follows the version.
  bedussi-release verify [--public HEX] MANIFEST PACKAGE
      Check a release against the built-in keys (or HEX). Prints the version.
  bedussi-release nightly-version YYYYMMDD [TAG...]
      The nightly version for that day, given the repo's tags (v*).
  bedussi-release stable-version VERSION
      Exit 0 if VERSION is a plain release version.
  bedussi-release newest stable|nightly [TAG...]
      The newest release version a hub on that channel would take, given
      the release tags (v*). Nightly takes stable releases too.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("keygen") => keygen(&args[1..]),
        Some("sign") => sign(&args[1..]),
        Some("verify") => verify(&args[1..]),
        Some("nightly-version") => nightly_version(&args[1..]),
        Some("stable-version") => stable_version(&args[1..]),
        Some("newest") => newest(&args[1..]),
        _ => Err(USAGE.to_owned()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("bedussi-release: {e}");
            ExitCode::FAILURE
        }
    }
}

/// `--flag value` pairs, and the positional arguments.
type Parsed<'a> = (Vec<(&'a str, &'a str)>, Vec<&'a str>);

fn flags<'a>(args: &'a [String], known: &[&str]) -> Result<Parsed<'a>, String> {
    let (mut f, mut pos) = (Vec::new(), Vec::new());
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if let Some(name) = a.strip_prefix("--") {
            if !known.contains(&name) {
                return Err(format!("unknown flag {a}\n{USAGE}"));
            }
            let v = it.next().ok_or(format!("{a} needs a value"))?;
            f.push((name, v.as_str()));
        } else {
            pos.push(a.as_str());
        }
    }
    Ok((f, pos))
}

fn flag<'a>(f: &[(&str, &'a str)], name: &str) -> Option<&'a str> {
    f.iter().find(|(k, _)| *k == name).map(|(_, v)| *v)
}

fn keygen(args: &[String]) -> Result<(), String> {
    let [out] = args else { return Err(USAGE.into()) };
    let (key, text) = SigningKey::generate()?;
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(out)
        .map_err(|e| format!("{out}: {e}"))?;
    f.write_all(format!("{text}\n").as_bytes()).map_err(|e| e.to_string())?;
    println!("keyId {}\npublic {}", key.id(), key.public_hex());
    Ok(())
}

fn sign(args: &[String]) -> Result<(), String> {
    let (f, pos) = flags(args, &["key", "version", "commit", "published", "min-app", "notes"])?;
    let [package] = pos[..] else { return Err(USAGE.into()) };
    let need = |n: &str| flag(&f, n).ok_or(format!("--{n} is required"));
    let key_file = need("key")?;
    let key = SigningKey::parse(&fs::read_to_string(key_file).map_err(|e| format!("{key_file}: {e}"))?)?;
    let version = Version::parse(need("version")?)?;
    let channel = Channel::of(&version).ok_or(format!("{version} is neither a stable nor a nightly version"))?;
    let (sha256, size) = sha_file(package)?;
    let head = fs::read(package).map_err(|e| format!("{package}: {e}"))?;
    if !bedussi_release::is_aarch64_elf(&head) {
        return Err(format!("{package} is not an aarch64 ELF binary"));
    }
    let notes = match flag(&f, "notes") {
        Some(p) => fs::read_to_string(p).map_err(|e| format!("{p}: {e}"))?.trim().to_owned(),
        None => String::new(),
    };
    let file = Path::new(package)
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("bad package path")?
        .to_owned();
    let mut m = Manifest {
        schema: SCHEMA,
        name: NAME.into(),
        version: version.to_string(),
        channel,
        target: TARGET.into(),
        file,
        size,
        sha256,
        commit: need("commit")?.to_owned(),
        published: need("published")?.to_owned(),
        min_app_version: flag(&f, "min-app").unwrap_or("0.1.0").to_owned(),
        notes,
        key_id: String::new(),
        signature: String::new(),
    };
    m.sign(&key)?;
    m.check_fields()?;
    println!("{}", serde_json::to_string_pretty(&m).map_err(|e| e.to_string())?);
    Ok(())
}

fn verify(args: &[String]) -> Result<(), String> {
    let (f, pos) = flags(args, &["public"])?;
    let [manifest, package] = pos[..] else { return Err(USAGE.into()) };
    let m: Manifest = serde_json::from_slice(&fs::read(manifest).map_err(|e| format!("{manifest}: {e}"))?)
        .map_err(|e| format!("{manifest}: {e}"))?;
    let given;
    let keys: &[TrustedKey] = match flag(&f, "public") {
        Some(hex) => {
            let public = bedussi_release::unhex(hex).filter(|p| p.len() == 32).ok_or("--public must be 64 hex")?;
            let id: &'static str = Box::leak(bedussi_release::key_id(&public).into_boxed_str());
            let public: &'static str = Box::leak(hex.to_owned().into_boxed_str());
            given = [TrustedKey { id, public }];
            &given
        }
        None => TRUSTED_KEYS,
    };
    let v = m.verify(keys)?;
    let (sha, size) = sha_file(package)?;
    m.check_package(size, &sha)?;
    println!("{v}");
    Ok(())
}

fn nightly_version(args: &[String]) -> Result<(), String> {
    let (date, tags) = args.split_first().ok_or(USAGE)?;
    let day: u64 = date.parse().ok().filter(|d| (19_700_101..=99_991_231).contains(d)).ok_or("date must be YYYYMMDD")?;
    let versions: Vec<Version> = tags
        .iter()
        .filter_map(|t| t.strip_prefix('v'))
        .filter_map(|t| Version::parse(t).ok())
        .collect();
    let latest = versions.iter().filter(|v| v.pre.is_empty()).max();
    let mut serial = 1;
    loop {
        let v = Version::nightly(latest, day, serial);
        if !versions.contains(&v) {
            println!("{v}");
            return Ok(());
        }
        serial += 1;
    }
}

fn stable_version(args: &[String]) -> Result<(), String> {
    let [v] = args else { return Err(USAGE.into()) };
    let parsed = Version::parse(v)?;
    if Channel::of(&parsed) == Some(Channel::Stable) {
        Ok(())
    } else {
        Err(format!("{v} is not a plain release version"))
    }
}

fn newest(args: &[String]) -> Result<(), String> {
    let (channel, tags) = args.split_first().ok_or(USAGE)?;
    let channel = Channel::parse(channel)?;
    let best = tags
        .iter()
        .filter_map(|t| Version::parse(t.strip_prefix('v')?).ok())
        .filter(|v| match Channel::of(v) {
            Some(Channel::Stable) => true,
            Some(Channel::Nightly) => channel == Channel::Nightly,
            None => false,
        })
        .max()
        .ok_or(format!("no {} release", channel.as_str()))?;
    println!("{best}");
    Ok(())
}

fn sha_file(path: &str) -> Result<(String, u64), String> {
    let f = fs::File::open(path).map_err(|e| format!("{path}: {e}"))?;
    bedussi_release::sha256_reader(f).map_err(|e| format!("{path}: {e}"))
}
