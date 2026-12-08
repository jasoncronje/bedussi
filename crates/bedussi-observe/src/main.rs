use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use bedussi_observe::cli::{self, Cli, USAGE};
use bedussi_observe::{record, strace, summary};

fn main() -> ExitCode {
    let cli = match cli::parse(std::env::args().skip(1)) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("error: {e}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match cli {
        Cli::Help => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        Cli::Record(cfg) => {
            let shutdown = Arc::new(AtomicBool::new(false));
            for sig in [signal_hook::consts::SIGTERM, signal_hook::consts::SIGINT] {
                if let Err(e) = signal_hook::flag::register(sig, shutdown.clone()) {
                    eprintln!("error: cannot handle signal {sig}: {e}");
                    return ExitCode::FAILURE;
                }
            }
            match record::run(&cfg, shutdown) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("error: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        Cli::Summary {
            path,
            gap_secs,
            all_gaps,
        } => {
            let result =
                summary::raw_files(&path).and_then(|files| summary::summarize(&files, gap_secs));
            match result {
                Ok(s) => {
                    print!(
                        "{}",
                        summary::render(&s, gap_secs, (!all_gaps).then_some(20))
                    );
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("error: {}: {e}", path.display());
                    ExitCode::FAILURE
                }
            }
        }
        Cli::DecodeFrank { path, fd } => {
            let text = match std::fs::read(&path) {
                Ok(b) => String::from_utf8_lossy(&b).into_owned(),
                Err(e) => {
                    eprintln!("error: {}: {e}", path.display());
                    return ExitCode::FAILURE;
                }
            };
            let map = strace::by_fd(strace::parse_log(&text));
            for (n, t) in &map {
                eprintln!(
                    "fd {n}: {} reads, {} writes{}",
                    t.reads.len(),
                    t.writes.len(),
                    t.annotation
                        .as_deref()
                        .map(|a| format!(" <{a}>"))
                        .unwrap_or_default()
                );
            }
            let Some(fd) = fd.or_else(|| strace::pick_fd(&map)) else {
                eprintln!(
                    "error: no descriptor carries dac.sock requests; pass --fd N (descriptors listed above)"
                );
                return ExitCode::FAILURE;
            };
            let Some(t) = map.get(&fd) else {
                eprintln!("error: fd {fd} does not appear in the log");
                return ExitCode::FAILURE;
            };
            eprintln!("decoding fd {fd}");
            print!("{}", strace::render(t, fd));
            ExitCode::SUCCESS
        }
    }
}
