//! Reading RAW files.
//!
//! A RAW file is CBOR maps written one after another with nothing between
//! them. Each map is a wrapper `{seq: int, data: bytes}`, and `data` holds one
//! encoded record (see [`crate::record`]).
//!
//! The hub writes these files while it runs, so the last wrapper in a file may
//! be cut short. [`RawReader`] treats a cut-short tail as "no more records yet",
//! not as an error: it keeps the partial bytes, and a later call picks up where
//! it left off if the file has grown. [`RawReader::offset`] is always the end of
//! the last complete wrapper, so a new reader can resume from it later.
//!
//! **Unverified:** how the hub rotates files. free-sleep's notes say each file
//! covers about 15 minutes and that `SEQNO.RAW` is not a data file; neither has
//! been checked on this hub.

use std::fmt;
use std::io::{self, ErrorKind, Read, Seek, SeekFrom};

use crate::cbor::{self, CborError, Value};
use crate::record::{DecodeError, Fields, Options, Record};

/// How many bytes to ask the underlying reader for at a time.
const CHUNK: usize = 64 * 1024;

/// Default limit on one wrapper's size. A piezo record with four channels is
/// about 8 KB, so 16 MiB only trips on damaged data.
pub const DEFAULT_MAX_ENTRY_LEN: usize = 16 * 1024 * 1024;

/// One wrapper read from a RAW file.
#[derive(Debug, Clone, PartialEq)]
pub struct RawEntry {
    /// Byte offset of the wrapper from the start of the file.
    pub offset: u64,
    /// Length of the wrapper in bytes.
    pub len: usize,
    /// The wrapper's `seq`, if it had an unsigned integer one.
    pub seq: Option<u64>,
    /// What the wrapper held.
    pub body: Body,
    /// Wrapper fields other than `seq` and `data`, as raw CBOR.
    pub extra: Fields,
}

/// The contents of a wrapper.
#[derive(Debug, Clone, PartialEq)]
#[allow(
    clippy::large_enum_variant,
    reason = "Record is the common case; boxing it would add an allocation per entry"
)]
pub enum Body {
    /// A decoded record.
    Record(Record),
    /// No record: `data` was missing, null or an empty byte string. free-sleep
    /// skips these as placeholders.
    Empty,
    /// `data` was present but did not decode. The bytes are kept.
    BadRecord { error: DecodeError, data: Vec<u8> },
    /// The wrapper was a complete CBOR item, but not a map with byte-string
    /// `data`. The whole item is kept.
    BadWrapper(Value),
}

/// An error that stops a [`RawReader`].
#[derive(Debug)]
pub enum ReadError {
    /// The underlying reader failed. Reading may be retried.
    Io(io::Error),
    /// The bytes at `offset` can never be a valid wrapper, so there is no
    /// reliable place to find the next one. The reader stops here.
    Malformed { offset: u64, reason: &'static str },
    /// The wrapper at `offset` is still unfinished after `limit` bytes.
    TooLarge { offset: u64, limit: usize },
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReadError::Io(e) => write!(f, "read failed: {e}"),
            ReadError::Malformed { offset, reason } => {
                write!(f, "malformed RAW data at byte {offset}: {reason}")
            }
            ReadError::TooLarge { offset, limit } => {
                write!(f, "RAW entry at byte {offset} is larger than {limit} bytes")
            }
        }
    }
}

impl std::error::Error for ReadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ReadError::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for ReadError {
    fn from(e: io::Error) -> Self {
        ReadError::Io(e)
    }
}

/// Reads [`RawEntry`] values from any [`Read`].
///
/// Use [`RawReader::next_entry`], or iterate. The iterator returns `None` when
/// the data runs out, but it is not fused: if the source is a file that is
/// still being written, calling it again later returns the new entries.
pub struct RawReader<R> {
    inner: R,
    opts: Options,
    max_entry_len: usize,
    /// Unparsed bytes. `buf[..]` starts at `offset`.
    buf: Vec<u8>,
    /// File offset of the end of the last complete wrapper.
    offset: u64,
    /// Set after a `Malformed` or `TooLarge` error.
    stopped: bool,
}

impl<R: Read> RawReader<R> {
    /// Reads from the start of `inner`.
    pub fn new(inner: R) -> Self {
        Self::starting_at(inner, 0)
    }

    /// Reads from `inner`, which the caller has already positioned at byte
    /// `offset` of the file. `offset` must be a wrapper boundary, such as a
    /// value [`RawReader::offset`] returned earlier. Offsets in entries and
    /// errors count from the start of the file.
    pub fn starting_at(inner: R, offset: u64) -> Self {
        RawReader {
            inner,
            opts: Options::default(),
            max_entry_len: DEFAULT_MAX_ENTRY_LEN,
            buf: Vec::new(),
            offset,
            stopped: false,
        }
    }

    /// Sets the record decoding options.
    pub fn with_options(mut self, opts: Options) -> Self {
        self.opts = opts;
        self
    }

    /// Sets the largest wrapper accepted, in bytes.
    pub fn with_max_entry_len(mut self, limit: usize) -> Self {
        self.max_entry_len = limit;
        self
    }

    /// Byte offset just past the last complete wrapper. Resume from here.
    pub fn offset(&self) -> u64 {
        self.offset
    }

    /// Bytes read after the last complete wrapper: the start of an unfinished
    /// one. Non-zero after `next_entry` returns `None` means the file ended
    /// mid-wrapper: it is still being written, or it was cut short.
    pub fn pending_len(&self) -> usize {
        self.buf.len()
    }

    /// Gives back the underlying reader.
    pub fn into_inner(self) -> R {
        self.inner
    }

    /// Reads the next wrapper.
    ///
    /// Returns `Ok(None)` when the source has no more complete wrappers. The
    /// partial bytes of an unfinished one are kept (see
    /// [`RawReader::pending_len`]), and a later call continues from them.
    pub fn next_entry(&mut self) -> Result<Option<RawEntry>, ReadError> {
        if self.stopped {
            return Ok(None);
        }
        loop {
            if !self.buf.is_empty() {
                match cbor::decode_prefix(&self.buf) {
                    Ok((value, used)) => {
                        let entry = self.entry(value, used);
                        self.buf.drain(..used);
                        self.offset += used as u64;
                        return Ok(Some(entry));
                    }
                    Err(CborError::Incomplete) => {
                        if self.buf.len() > self.max_entry_len {
                            self.stopped = true;
                            return Err(ReadError::TooLarge {
                                offset: self.offset,
                                limit: self.max_entry_len,
                            });
                        }
                    }
                    Err(CborError::Malformed(reason)) => {
                        self.stopped = true;
                        return Err(ReadError::Malformed {
                            offset: self.offset,
                            reason,
                        });
                    }
                }
            }
            if self.fill()? == 0 {
                return Ok(None);
            }
        }
    }

    /// Reads one chunk into the buffer. Returns the number of bytes read.
    fn fill(&mut self) -> io::Result<usize> {
        let start = self.buf.len();
        self.buf.resize(start + CHUNK, 0);
        loop {
            match self.inner.read(&mut self.buf[start..]) {
                Ok(n) => {
                    self.buf.truncate(start + n);
                    return Ok(n);
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => {
                    self.buf.truncate(start);
                    return Err(e);
                }
            }
        }
    }

    fn entry(&self, value: Value, len: usize) -> RawEntry {
        let offset = self.offset;
        let Value::Map(fields) = value else {
            return RawEntry {
                offset,
                len,
                seq: None,
                body: Body::BadWrapper(value),
                extra: Vec::new(),
            };
        };
        let mut seq = None;
        let mut data = None;
        let mut extra = Vec::new();
        for (k, v) in fields {
            match (k.as_text(), &v) {
                (Some("seq"), _) if seq.is_none() && v.as_u64().is_some() => seq = v.as_u64(),
                (Some("data"), _) if data.is_none() => data = Some(v),
                _ => extra.push((k, v)),
            }
        }
        let body = match data {
            None | Some(Value::Null) => Body::Empty,
            Some(Value::Bytes(b)) if b.is_empty() => Body::Empty,
            Some(Value::Bytes(b)) => match crate::record::decode_record_with(&b, &self.opts) {
                Ok(r) => Body::Record(r),
                Err(error) => Body::BadRecord { error, data: b },
            },
            Some(other) => {
                // Rebuild the wrapper so nothing is lost.
                let mut all = vec![(Value::text("data"), other)];
                if let Some(s) = seq {
                    all.insert(0, (Value::text("seq"), Value::Integer(i128::from(s))));
                }
                all.append(&mut extra);
                Body::BadWrapper(Value::Map(all))
            }
        };
        RawEntry {
            offset,
            len,
            seq,
            body,
            extra,
        }
    }
}

impl<R: Read + Seek> RawReader<R> {
    /// Seeks `inner` to `offset` and reads from there. `offset` must be a
    /// wrapper boundary, such as a value [`RawReader::offset`] returned earlier.
    pub fn resume(mut inner: R, offset: u64) -> io::Result<Self> {
        inner.seek(SeekFrom::Start(offset))?;
        Ok(Self::starting_at(inner, offset))
    }
}

impl<R: Read> Iterator for RawReader<R> {
    type Item = Result<RawEntry, ReadError>;

    fn next(&mut self) -> Option<Self::Item> {
        self.next_entry().transpose()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::RecordKind;
    use std::io::Cursor;

    fn wrapper(seq: u64, data: &[u8]) -> Vec<u8> {
        cbor::encode(&Value::Map(vec![
            (Value::text("seq"), Value::Integer(i128::from(seq))),
            (Value::text("data"), Value::Bytes(data.to_vec())),
        ]))
    }

    fn log_record(msg: &str) -> Vec<u8> {
        cbor::encode(&Value::Map(vec![
            (Value::text("type"), Value::text("log")),
            (Value::text("msg"), Value::text(msg)),
        ]))
    }

    fn msgs(entries: &[RawEntry]) -> Vec<String> {
        entries
            .iter()
            .map(|e| match &e.body {
                Body::Record(r) => match &r.kind {
                    RecordKind::Log(l) => l.msg.clone().unwrap(),
                    _ => panic!(),
                },
                other => format!("{other:?}"),
            })
            .collect()
    }

    /// A reader that hands out at most `step` bytes per call.
    struct Trickle {
        data: Vec<u8>,
        pos: usize,
        step: usize,
    }

    impl Read for Trickle {
        fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
            let n = self.step.min(out.len()).min(self.data.len() - self.pos);
            out[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
            self.pos += n;
            Ok(n)
        }
    }

    #[test]
    fn reads_concatenated_wrappers() {
        let mut file = wrapper(1, &log_record("a"));
        let second = file.len() as u64;
        file.extend(wrapper(2, &log_record("b")));
        let entries: Vec<_> = RawReader::new(Cursor::new(&file))
            .map(Result::unwrap)
            .collect();
        assert_eq!(msgs(&entries), ["a", "b"]);
        assert_eq!(entries[0].seq, Some(1));
        assert_eq!(entries[1].offset, second);
        assert_eq!(entries[1].offset + entries[1].len as u64, file.len() as u64);
    }

    #[test]
    fn empty_input() {
        let mut r = RawReader::new(Cursor::new(Vec::new()));
        assert!(r.next_entry().unwrap().is_none());
        assert_eq!(r.pending_len(), 0);
    }

    #[test]
    fn one_byte_reads() {
        let mut file = Vec::new();
        for i in 0..5 {
            file.extend(wrapper(i, &log_record(&i.to_string())));
        }
        let r = RawReader::new(Trickle {
            data: file,
            pos: 0,
            step: 1,
        });
        let entries: Vec<_> = r.map(Result::unwrap).collect();
        assert_eq!(msgs(&entries), ["0", "1", "2", "3", "4"]);
    }

    #[test]
    fn truncated_tail_at_every_cut() {
        let first = wrapper(1, &log_record("first"));
        let second = wrapper(2, &log_record("second"));
        for cut in 0..second.len() {
            let mut file = first.clone();
            file.extend_from_slice(&second[..cut]);
            let mut r = RawReader::new(Cursor::new(file));
            assert_eq!(msgs(&[r.next_entry().unwrap().unwrap()]), ["first"]);
            assert!(r.next_entry().unwrap().is_none(), "cut {cut}");
            assert_eq!(r.offset(), first.len() as u64);
            assert_eq!(r.pending_len(), cut);
        }
    }

    #[test]
    fn follows_a_growing_file() {
        let first = wrapper(1, &log_record("first"));
        let second = wrapper(2, &log_record("second"));
        let split = second.len() / 2;
        // A cursor over a Vec we can append to between calls, like a file being written.
        let mut r = RawReader::new(Cursor::new(Vec::new()));
        r.inner.get_mut().extend_from_slice(&first);
        r.inner.get_mut().extend_from_slice(&second[..split]);
        assert_eq!(msgs(&[r.next_entry().unwrap().unwrap()]), ["first"]);
        assert!(r.next_entry().unwrap().is_none());
        r.inner.get_mut().extend_from_slice(&second[split..]);
        assert_eq!(msgs(&[r.next_entry().unwrap().unwrap()]), ["second"]);
        assert!(r.next_entry().unwrap().is_none());
        assert_eq!(r.pending_len(), 0);
    }

    #[test]
    fn resume_from_offset() {
        let mut file = Vec::new();
        for i in 0..4 {
            file.extend(wrapper(i, &log_record(&i.to_string())));
        }
        let mut r = RawReader::new(Cursor::new(&file));
        r.next_entry().unwrap();
        r.next_entry().unwrap();
        let offset = r.offset();
        let entries: Vec<_> = RawReader::resume(Cursor::new(&file), offset)
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(msgs(&entries), ["2", "3"]);
        assert_eq!(entries[0].offset, offset);
        // starting_at with a reader already positioned gives the same offsets.
        let entries: Vec<_> = RawReader::starting_at(&file[offset as usize..], offset)
            .map(Result::unwrap)
            .collect();
        assert_eq!(entries[1].offset + entries[1].len as u64, file.len() as u64);
    }

    #[test]
    fn placeholders_and_bad_records_do_not_stop_reading() {
        let mut file = wrapper(1, b"");
        file.extend(cbor::encode(&Value::Map(vec![(
            Value::text("seq"),
            Value::Integer(2),
        )])));
        file.extend(wrapper(3, &[0xa1])); // truncated inner map
        file.extend(wrapper(4, &cbor::encode(&Value::Integer(5)))); // not a map
        file.extend(cbor::encode(&Value::Array(vec![]))); // wrapper not a map
        file.extend(cbor::encode(&Value::Map(vec![
            (Value::text("seq"), Value::Integer(6)),
            (Value::text("data"), Value::text("oops")),
        ])));
        file.extend(wrapper(7, &log_record("ok")));
        let entries: Vec<_> = RawReader::new(Cursor::new(file))
            .map(Result::unwrap)
            .collect();
        assert_eq!(entries.len(), 7);
        assert_eq!(entries[0].body, Body::Empty);
        assert_eq!(entries[1].body, Body::Empty);
        assert_eq!(entries[1].seq, Some(2));
        assert!(matches!(
            &entries[2].body,
            Body::BadRecord { error: DecodeError::Cbor(CborError::Incomplete), data } if data == &[0xa1]
        ));
        assert!(matches!(
            &entries[3].body,
            Body::BadRecord {
                error: DecodeError::NotAMap,
                ..
            }
        ));
        assert_eq!(entries[4].body, Body::BadWrapper(Value::Array(vec![])));
        let Body::BadWrapper(w) = &entries[5].body else {
            panic!()
        };
        assert_eq!(w.get("data"), Some(&Value::text("oops")));
        assert_eq!(w.get("seq"), Some(&Value::Integer(6)));
        assert_eq!(msgs(&entries[6..]), ["ok"]);
    }

    #[test]
    fn wrapper_extra_fields_and_key_order() {
        let file = cbor::encode(&Value::Map(vec![
            (Value::text("data"), Value::Bytes(log_record("x"))),
            (Value::text("crc"), Value::Integer(9)),
            (Value::text("seq"), Value::Integer(u64::MAX as i128)),
        ]));
        let e = RawReader::new(Cursor::new(file)).next().unwrap().unwrap();
        assert_eq!(e.seq, Some(u64::MAX));
        assert_eq!(e.extra, vec![(Value::text("crc"), Value::Integer(9))]);
        assert_eq!(msgs(&[e]), ["x"]);
    }

    #[test]
    fn indefinite_length_wrapper() {
        // {_ "data": (_ h'..', h'..'), "seq": 1}
        let rec = log_record("indef");
        let (a, b) = rec.split_at(3);
        let mut file = vec![0xbf, 0x64, b'd', b'a', b't', b'a', 0x5f];
        file.push(0x40 | a.len() as u8);
        file.extend_from_slice(a);
        file.push(0x40 | b.len() as u8);
        file.extend_from_slice(b);
        file.extend_from_slice(&[0xff, 0x63, b's', b'e', b'q', 0x01, 0xff]);
        let e = RawReader::new(Cursor::new(file)).next().unwrap().unwrap();
        assert_eq!(msgs(&[e]), ["indef"]);
    }

    #[test]
    fn malformed_wrapper_stops_with_offset() {
        let mut file = wrapper(1, &log_record("a"));
        let at = file.len() as u64;
        file.push(0xff);
        file.extend(wrapper(2, &log_record("b")));
        let mut r = RawReader::new(Cursor::new(file));
        assert!(r.next_entry().unwrap().is_some());
        match r.next_entry() {
            Err(ReadError::Malformed { offset, .. }) => assert_eq!(offset, at),
            other => panic!("{other:?}"),
        }
        assert!(r.next_entry().unwrap().is_none());
        assert_eq!(r.offset(), at);
    }

    #[test]
    fn oversized_entry_is_refused() {
        // A damaged length makes a wrapper that never finishes. The limit only
        // applies while waiting for more bytes; a complete wrapper is returned.
        let mut file = wrapper(1, &vec![0; 1000]);
        file.truncate(500);
        let mut r = RawReader::new(Cursor::new(file)).with_max_entry_len(100);
        assert!(matches!(
            r.next_entry(),
            Err(ReadError::TooLarge {
                offset: 0,
                limit: 100
            })
        ));
        assert!(r.next().is_none());
    }

    #[test]
    fn io_errors_are_returned_and_reading_can_continue() {
        struct Flaky {
            fail_next: bool,
            data: Cursor<Vec<u8>>,
        }
        impl Read for Flaky {
            fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
                if std::mem::take(&mut self.fail_next) {
                    return Err(io::Error::other("boom"));
                }
                self.data.read(out)
            }
        }
        let mut r = RawReader::new(Flaky {
            fail_next: true,
            data: Cursor::new(wrapper(1, &log_record("after"))),
        });
        assert!(matches!(r.next_entry(), Err(ReadError::Io(_))));
        assert_eq!(msgs(&[r.next_entry().unwrap().unwrap()]), ["after"]);
    }
}
