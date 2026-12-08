//! End-to-end tests over the synthetic fixtures.

use raw_sensor::fixtures::{self, Model};
use raw_sensor::{
    Body, ByteOrder, Options, RawReader, Record, RecordKind, decode_record, decode_record_with,
};

const START: i64 = 1_736_506_822;

fn read_all(bytes: &[u8], opts: Options) -> Vec<Record> {
    RawReader::new(bytes)
        .with_options(opts)
        .map(|e| match e.unwrap().body {
            Body::Record(r) => r,
            other => panic!("unexpected {other:?}"),
        })
        .collect()
}

fn count(records: &[Record], name: &str) -> usize {
    records
        .iter()
        .filter(|r| r.type_name() == Some(name))
        .count()
}

#[test]
fn pod4_round_trip() {
    let records = fixtures::records(Model::Pod4, START, 120);
    let file = fixtures::write_raw(&records, &Options::default());
    let back = read_all(&file, Options::default());
    assert_eq!(back, records);
    assert_eq!(count(&back, "piezo-dual"), 120);
    assert_eq!(count(&back, "capSense"), 120);
    assert_eq!(count(&back, "capSense2"), 0);
    assert_eq!(count(&back, "bedTemp"), 2);
    assert_eq!(count(&back, "frzTemp"), 2);
    assert_eq!(count(&back, "log"), 1);
    for r in &back {
        assert!(r.extra.is_empty(), "{r:?}");
        if let RecordKind::PiezoDual(p) = &r.kind {
            // A Pod 4 has one sensor per side.
            let names: Vec<_> = p.channels().map(|(n, s)| (n, s.len())).collect();
            assert_eq!(names, [("left1", 500), ("right1", 500)]);
        }
    }
}

#[test]
fn pod5_round_trip() {
    let records = fixtures::records(Model::Pod5, START, 30);
    let file = fixtures::write_raw(&records, &Options::default());
    let back = read_all(&file, Options::default());
    assert_eq!(back, records);
    assert_eq!(count(&back, "capSense2"), 30);
    assert_eq!(count(&back, "capSense"), 0);
    let RecordKind::CapSense2(c) = &back[2].kind else {
        panic!("{:?}", back[2])
    };
    assert_eq!(c.version, Some(1));
    assert_eq!(c.left.as_ref().unwrap().values.as_ref().unwrap().len(), 8);
}

#[test]
fn round_trip_big_endian() {
    let opts = Options {
        piezo_byte_order: ByteOrder::Big,
    };
    let records = fixtures::records(Model::Pod4, START, 3);
    let file = fixtures::write_raw(&records, &opts);
    assert_eq!(read_all(&file, opts), records);
    // Read with the wrong order, the samples differ: the choice matters.
    assert_ne!(read_all(&file, Options::default()), records);
}

#[test]
fn wrapper_seq_matches_record_seq() {
    let file = fixtures::raw_file(Model::Pod4, START, 5);
    for e in RawReader::new(&file[..]) {
        let e = e.unwrap();
        let Body::Record(r) = &e.body else { panic!() };
        assert_eq!(e.seq, r.seq);
    }
}

#[test]
fn truncated_fixture_reads_up_to_the_cut_then_resumes() {
    let records = fixtures::records(Model::Pod4, START, 10);
    let file = fixtures::write_raw(&records, &Options::default());
    let cut = file.len() * 2 / 3;

    let mut first = RawReader::new(&file[..cut]);
    let mut got = Vec::new();
    while let Some(e) = first.next_entry().unwrap() {
        let Body::Record(r) = e.body else { panic!() };
        got.push(r);
    }
    assert!(got.len() < records.len());
    assert_eq!(got[..], records[..got.len()]);
    let resume_at = first.offset();
    assert_eq!(resume_at as usize + first.pending_len(), cut);

    // Later, with the whole file: carry on from the saved offset.
    let rest = read_all_from(&file, resume_at);
    got.extend(rest);
    assert_eq!(got, records);
}

fn read_all_from(file: &[u8], offset: u64) -> Vec<Record> {
    RawReader::resume(std::io::Cursor::new(file), offset)
        .unwrap()
        .map(|e| match e.unwrap().body {
            Body::Record(r) => r,
            other => panic!("{other:?}"),
        })
        .collect()
}

#[test]
fn nats_bodies_decode_like_raw_entries() {
    for model in [Model::Pod4, Model::Pod5] {
        for r in fixtures::records(model, START, 2) {
            let body = r.encode(&Options::default());
            assert_eq!(decode_record(&body).unwrap(), r);
            assert_eq!(decode_record_with(&body, &Options::default()).unwrap(), r);
        }
    }
}

#[test]
fn unknown_record_type_in_a_file() {
    use raw_sensor::cbor::{self, Value};
    use raw_sensor::encode_wrapper;

    let unknown = cbor::encode(&Value::Map(vec![
        (Value::text("type"), Value::text("frzHealth")),
        (Value::text("ts"), Value::Integer(START as i128)),
        (
            Value::text("pumpRpm"),
            Value::Array(vec![Value::Integer(1200), Value::Integer(1180)]),
        ),
    ]));
    let mut file = fixtures::raw_file(Model::Pod4, START, 1);
    file.extend(encode_wrapper(99, &unknown));
    file.extend(fixtures::raw_file(Model::Pod4, START + 1, 1));
    let records = read_all(&file, Options::default());
    let unknown: Vec<_> = records
        .iter()
        .filter(|r| matches!(r.kind, RecordKind::Unknown { .. }))
        .collect();
    assert_eq!(unknown.len(), 1);
    assert_eq!(unknown[0].type_name(), Some("frzHealth"));
    assert_eq!(unknown[0].extra[0].0, Value::text("pumpRpm"));
    // Records after the unknown one still decode.
    assert_eq!(count(&records, "piezo-dual"), 2);
}

#[test]
fn summaries_are_one_line() {
    for r in fixtures::records(Model::Pod5, START, 1)
        .into_iter()
        .chain(fixtures::records(Model::Pod4, START, 1))
    {
        let s = r.summary();
        assert!(!s.is_empty() && !s.contains('\n'), "{s}");
    }
}
