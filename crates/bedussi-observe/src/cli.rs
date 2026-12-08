//! Command-line parsing. Hand-written to keep the hub binary small and free
//! of dependencies; the options are few and flat.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use crate::files::FilesConfig;
use crate::nats::NatsConfig;
use crate::output::Rotation;
use crate::record::{RecordConfig, Source};

pub const USAGE: &str = "\
bedussi-observe: phase 1 recorder for the Eight Sleep hub. Watches only.

usage:
  bedussi-observe record [options]
  bedussi-observe summary [--gap SECS] [--all-gaps] <dir or .RAW file>
  bedussi-observe decode-frank [--fd N] <strace log from capture-frank.sh>
  bedussi-observe help

record options (defaults in brackets):
  --out DIR            output directory [/persistent/bedussi-captures/observe]
  --state-dir DIR      progress files [/persistent/bedussi-observe]
  --source S           auto, files or nats [auto: both, each when present]
  --raw-dir DIR        where the hub writes RAW files [/persistent]
  --exclude NAME       RAW file name to skip, repeatable [SEQNO.RAW]
  --skip-existing      don't copy RAW data already there at startup
  --nats ADDR          NATS server, loopback only [127.0.0.1:4222]
  --subject SUBJ       NATS subject to subscribe to [raw.>]
  --max-total MIB      cap on our files in --out, oldest deleted first [1024]
  --min-free MIB       pause when free space drops below this [1024]
  --resume-free MIB    resume when free space is back above this [min-free + 128]
  --rotate-size MIB    start a new output file at this size [32]
  --rotate-mins MIN    start a new output file after this long [60]
  --poll-secs N        how often to look at RAW files [2]
  --sync-secs N        how often to fsync and save progress [30]
  --copy-budget MIB    most RAW data copied per poll [4]
";

const MIB: u64 = 1024 * 1024;

#[derive(Debug)]
pub enum Cli {
    Record(Box<RecordConfig>),
    Summary {
        path: PathBuf,
        gap_secs: f64,
        all_gaps: bool,
    },
    DecodeFrank {
        path: PathBuf,
        fd: Option<u32>,
    },
    Help,
}

fn value<T: std::str::FromStr>(
    it: &mut impl Iterator<Item = String>,
    flag: &str,
) -> Result<T, String> {
    let v = it.next().ok_or_else(|| format!("{flag} needs a value"))?;
    v.parse().map_err(|_| format!("bad value for {flag}: {v}"))
}

pub fn default_record() -> RecordConfig {
    RecordConfig {
        out_dir: "/persistent/bedussi-captures/observe".into(),
        state_dir: "/persistent/bedussi-observe".into(),
        source: Source::Auto,
        files: FilesConfig {
            raw_dir: "/persistent".into(),
            exclude: vec!["SEQNO.RAW".into()],
            skip_existing: false,
            budget_per_poll: 4 * MIB,
        },
        nats: NatsConfig {
            addr: SocketAddr::from(([127, 0, 0, 1], 4222)),
            subject: "raw.>".into(),
            idle_timeout: Duration::from_secs(300),
        },
        max_total: 1024 * MIB,
        min_free: 1024 * MIB,
        resume_free: 1152 * MIB,
        rotation: Rotation {
            max_bytes: 32 * MIB,
            max_age: Duration::from_secs(3600),
        },
        poll: Duration::from_secs(2),
        sync: Duration::from_secs(30),
        limits_every: Duration::from_secs(5),
        status_every: Duration::from_secs(3600),
    }
}

pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Cli, String> {
    let mut it = args.into_iter();
    let cmd = it.next().ok_or("no command given")?;
    match cmd.as_str() {
        "record" => parse_record(it).map(|c| Cli::Record(Box::new(c))),
        "summary" => {
            let (mut path, mut gap_secs, mut all_gaps) = (None, 5.0, false);
            while let Some(a) = it.next() {
                match a.as_str() {
                    "--gap" => gap_secs = value(&mut it, "--gap")?,
                    "--all-gaps" => all_gaps = true,
                    _ if path.is_none() && !a.starts_with("--") => path = Some(a.into()),
                    _ => return Err(format!("unexpected argument: {a}")),
                }
            }
            Ok(Cli::Summary {
                path: path.ok_or("summary needs a directory or file")?,
                gap_secs,
                all_gaps,
            })
        }
        "decode-frank" => {
            let (mut path, mut fd) = (None, None);
            while let Some(a) = it.next() {
                match a.as_str() {
                    "--fd" => fd = Some(value(&mut it, "--fd")?),
                    _ if path.is_none() && !a.starts_with("--") => path = Some(a.into()),
                    _ => return Err(format!("unexpected argument: {a}")),
                }
            }
            Ok(Cli::DecodeFrank {
                path: path.ok_or("decode-frank needs a log file")?,
                fd,
            })
        }
        "help" | "-h" | "--help" => Ok(Cli::Help),
        other => Err(format!("unknown command: {other}")),
    }
}

fn parse_record(mut it: impl Iterator<Item = String>) -> Result<RecordConfig, String> {
    let mut c = default_record();
    let mut resume_free = None;
    let mut excludes: Option<Vec<String>> = None;
    while let Some(a) = it.next() {
        match a.as_str() {
            "--out" => c.out_dir = value::<String>(&mut it, &a)?.into(),
            "--state-dir" => c.state_dir = value::<String>(&mut it, &a)?.into(),
            "--source" => {
                c.source = match value::<String>(&mut it, &a)?.as_str() {
                    "auto" => Source::Auto,
                    "files" => Source::Files,
                    "nats" => Source::Nats,
                    v => return Err(format!("bad --source: {v}")),
                }
            }
            "--raw-dir" => c.files.raw_dir = value::<String>(&mut it, &a)?.into(),
            "--exclude" => excludes
                .get_or_insert_with(Vec::new)
                .push(value(&mut it, &a)?),
            "--skip-existing" => c.files.skip_existing = true,
            "--nats" => c.nats.addr = value(&mut it, &a)?,
            "--subject" => c.nats.subject = value(&mut it, &a)?,
            "--max-total" => c.max_total = value::<u64>(&mut it, &a)? * MIB,
            "--min-free" => c.min_free = value::<u64>(&mut it, &a)? * MIB,
            "--resume-free" => resume_free = Some(value::<u64>(&mut it, &a)? * MIB),
            "--rotate-size" => c.rotation.max_bytes = value::<u64>(&mut it, &a)? * MIB,
            "--rotate-mins" => {
                c.rotation.max_age = Duration::from_secs(value::<u64>(&mut it, &a)? * 60)
            }
            "--poll-secs" => c.poll = Duration::from_secs(value(&mut it, &a)?),
            "--sync-secs" => c.sync = Duration::from_secs(value(&mut it, &a)?),
            "--copy-budget" => c.files.budget_per_poll = value::<u64>(&mut it, &a)? * MIB,
            _ => return Err(format!("unexpected argument: {a}")),
        }
    }
    if let Some(x) = excludes {
        c.files.exclude = x;
    }
    c.resume_free = resume_free.unwrap_or(c.min_free + 128 * MIB);
    if c.nats.subject.is_empty() || c.nats.subject.contains(char::is_whitespace) {
        return Err("--subject must be one NATS subject without spaces".into());
    }
    c.validate()?;
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Result<Cli, String> {
        parse(s.split_whitespace().map(String::from))
    }

    #[test]
    fn record_defaults_and_flags() {
        let Cli::Record(c) = p("record").unwrap() else {
            panic!()
        };
        assert_eq!(c.resume_free, 1152 * MIB);
        assert_eq!(c.files.exclude, ["SEQNO.RAW"]);
        let Cli::Record(c) = p(
            "record --source nats --max-total 100 --rotate-size 10 --min-free 5 --exclude A.RAW --exclude B.RAW",
        )
        .unwrap() else {
            panic!()
        };
        assert_eq!(c.source, Source::Nats);
        assert_eq!(c.max_total, 100 * MIB);
        assert_eq!(c.resume_free, 133 * MIB);
        assert_eq!(c.files.exclude, ["A.RAW", "B.RAW"]);
    }

    #[test]
    fn refuses_unsafe_settings() {
        assert!(p("record --nats 192.168.1.5:4222").is_err());
        assert!(p("record --max-total 10 --rotate-size 8").is_err());
        assert!(p("record --source bogus").is_err());
        assert!(p("record --out /persistent").is_err());
        assert!(p("record --bogus").is_err());
    }

    #[test]
    fn other_commands() {
        assert!(matches!(
            p("decode-frank --fd 7 x.log").unwrap(),
            Cli::DecodeFrank { fd: Some(7), .. }
        ));
        assert!(matches!(
            p("summary --gap 2.5 dir").unwrap(),
            Cli::Summary { gap_secs, .. } if gap_secs == 2.5
        ));
        assert!(p("summary").is_err());
        assert!(p("nope").is_err());
    }
}
