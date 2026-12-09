mod common;

use std::fs;

use bedussi_observe::summary::{raw_files, render, summarize};
use common::TempDir;
use raw_sensor::fixtures::{Model, records, write_raw};
use raw_sensor::{Options, RawWriter};

const START: i64 = 1_736_506_800;

#[test]
fn counts_ranges_gaps_and_rates() {
    let t = TempDir::new("summary");
    let dir = t.path();
    let opts = Options::default();
    // Two files with a two-minute hole between them, plus a third that ends
    // mid-wrapper (as after a power cut) and holds a placeholder.
    fs::write(
        dir.join("files-a-000.RAW"),
        write_raw(&records(Model::Pod4, START, 60), &opts),
    )
    .unwrap();
    fs::write(
        dir.join("files-b-000.RAW"),
        write_raw(&records(Model::Pod4, START + 180, 60), &opts),
    )
    .unwrap();
    let mut w = RawWriter::new(Vec::new());
    w.write_empty().unwrap();
    for r in records(Model::Pod4, START + 240, 2) {
        w.write_record(&r).unwrap();
    }
    let mut tail = w.into_inner();
    tail.truncate(tail.len() - 5);
    fs::write(dir.join("files-c-000.RAW"), tail).unwrap();
    fs::write(dir.join("notes.txt"), "ignored").unwrap();

    let files = raw_files(dir).unwrap();
    assert_eq!(files.len(), 3);
    let s = summarize(&files, 5.0).unwrap();
    assert_eq!(s.files, 3);
    assert_eq!(s.placeholders, 1);
    assert_eq!(s.bad, 0);
    assert_eq!(s.problems.len(), 1, "{:?}", s.problems);

    let piezo = &s.types["piezo-dual"];
    // 60 + 60 + 2 records. The record cut off at the end is a capSense one.
    assert_eq!(piezo.count, 122);
    assert_eq!(piezo.first, Some(START as f64));
    assert_eq!(piezo.last, Some((START + 241) as f64));
    assert_eq!(piezo.gaps.len(), 1);
    assert_eq!(piezo.gaps[0].from, (START + 59) as f64);
    assert_eq!(piezo.gaps[0].to, (START + 180) as f64);
    assert!(piezo.bytes > 122 * 4000);
    assert!(s.types.contains_key("capSense"));
    assert!(s.types.contains_key("log"));
    assert_eq!(s.range(), Some((START as f64, (START + 241) as f64)));

    let text = render(&s, 5.0, Some(20));
    assert!(text.contains("piezo-dual"), "{text}");
    assert!(
        text.contains("2025-01-10T11:00:59Z -> 2025-01-10T11:03:00Z (121.0 s)"),
        "{text}"
    );
    assert!(text.contains("MiB/h"));
    assert!(text.contains("8-hour night"));
    assert!(text.contains("unfinished wrapper"));
}

#[test]
fn empty_directory() {
    let t = TempDir::new("summary-empty");
    let s = summarize(&raw_files(t.path()).unwrap(), 5.0).unwrap();
    assert_eq!(s.files, 0);
    assert!(render(&s, 5.0, None).contains("no timestamped records"));
}
