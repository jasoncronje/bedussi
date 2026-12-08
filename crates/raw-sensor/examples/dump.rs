//! Prints one line per entry of a RAW file: time, type and a short summary.
//!
//! ```text
//! cargo run -p raw-sensor --example dump -- [--be] [--from OFFSET] [--offsets] <file | ->
//! ```
//!
//! - `--be` decodes piezo samples as big-endian instead of the default
//!   little-endian. Try it if piezo min/max look like noise.
//! - `--from OFFSET` starts at a byte offset printed by an earlier run.
//! - `--offsets` adds each entry's byte offset and wrapper seq.
//! - `-` reads from standard input, e.g. a file still being copied.
//!
//! A summary line goes to standard error at the end.

use std::fs::File;
use std::io::{self, BufWriter, Read, Write};
use std::process::ExitCode;

use raw_sensor::{Body, ByteOrder, Options, RawReader, time::format_unix};

struct Args {
    path: String,
    opts: Options,
    from: u64,
    offsets: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut path = None;
    let mut opts = Options::default();
    let mut from = 0;
    let mut offsets = false;
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--be" => opts.piezo_byte_order = ByteOrder::Big,
            "--offsets" => offsets = true,
            "--from" => {
                let v = it.next().ok_or("--from needs a byte offset")?;
                from = v.parse().map_err(|_| format!("bad offset: {v}"))?;
            }
            "-h" | "--help" => return Err(String::new()),
            _ if path.is_none() => path = Some(a),
            _ => return Err(format!("unexpected argument: {a}")),
        }
    }
    Ok(Args {
        path: path.ok_or("no file given")?,
        opts,
        from,
        offsets,
    })
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            if !e.is_empty() {
                eprintln!("error: {e}");
            }
            eprintln!("usage: dump [--be] [--from OFFSET] [--offsets] <file | ->");
            return ExitCode::from(2);
        }
    };
    let result = if args.path == "-" {
        let mut stdin = io::stdin().lock();
        // Standard input cannot seek, so skip to the offset by reading.
        match io::copy(&mut (&mut stdin).take(args.from), &mut io::sink()) {
            Ok(_) => run(RawReader::starting_at(stdin, args.from), &args),
            Err(e) => Err(e),
        }
    } else {
        match File::open(&args.path).and_then(|f| RawReader::resume(f, args.from)) {
            Ok(r) => run(r, &args),
            Err(e) => Err(e),
        }
    };
    match result {
        Ok(code) => code,
        // The reader of our output went away, as with `dump file | head`.
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {}: {e}", args.path);
            ExitCode::FAILURE
        }
    }
}

fn run<R: Read>(reader: RawReader<R>, args: &Args) -> io::Result<ExitCode> {
    let mut reader = reader.with_options(args.opts);
    let mut out = BufWriter::new(io::stdout().lock());
    let mut count = 0u64;
    let mut code = ExitCode::SUCCESS;
    loop {
        let entry = match reader.next_entry() {
            Ok(Some(e)) => e,
            Ok(None) => break,
            Err(e) => {
                out.flush()?;
                eprintln!("error: {e}");
                code = ExitCode::FAILURE;
                break;
            }
        };
        count += 1;
        if args.offsets {
            let seq = entry.seq.map_or_else(|| "-".to_owned(), |s| s.to_string());
            write!(out, "@{} seq={seq} ", entry.offset)?;
        }
        let line = match &entry.body {
            Body::Record(r) => format!(
                "{}  {:<10}  {}",
                r.ts.map_or_else(|| "-".to_owned(), |t| format_unix(t.as_f64())),
                r.type_name().unwrap_or("?"),
                r.summary()
            ),
            Body::Empty => "-  (empty)".to_owned(),
            Body::BadRecord { error, data } => {
                format!("-  (bad record: {error}, {} bytes)", data.len())
            }
            Body::BadWrapper(v) => format!("-  (bad wrapper: {v:?})"),
        };
        writeln!(out, "{line}")?;
    }
    out.flush()?;
    eprintln!("{count} entries; resume with --from {}", reader.offset());
    if code == ExitCode::SUCCESS && reader.pending_len() > 0 {
        eprintln!(
            "note: the last {} bytes are an unfinished entry (file still being written, or cut short)",
            reader.pending_len()
        );
    }
    Ok(code)
}
