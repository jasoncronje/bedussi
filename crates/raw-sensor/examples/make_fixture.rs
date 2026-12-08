//! Writes a synthetic RAW file, to try `dump` without hub data.
//!
//! ```text
//! cargo run -p raw-sensor --example make_fixture -- <pod4 | pod5> <out file> [seconds]
//! ```

use std::process::ExitCode;

use raw_sensor::fixtures::{self, Model};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let model = match args.first().map(String::as_str) {
        Some("pod4") => Model::Pod4,
        Some("pod5") => Model::Pod5,
        _ => {
            eprintln!("usage: make_fixture <pod4 | pod5> <out file> [seconds]");
            return ExitCode::from(2);
        }
    };
    let Some(path) = args.get(1) else {
        eprintln!("usage: make_fixture <pod4 | pod5> <out file> [seconds]");
        return ExitCode::from(2);
    };
    let seconds = match args.get(2).map(|s| s.parse::<u32>()) {
        None => 60,
        Some(Ok(n)) => n,
        Some(Err(_)) => {
            eprintln!("seconds must be a whole number");
            return ExitCode::from(2);
        }
    };
    let bytes = fixtures::raw_file(model, 1_736_506_822, seconds);
    if let Err(e) = std::fs::write(path, &bytes) {
        eprintln!("error: {path}: {e}");
        return ExitCode::FAILURE;
    }
    eprintln!("wrote {} bytes to {path}", bytes.len());
    ExitCode::SUCCESS
}
