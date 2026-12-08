//! Writing RAW files, for test fixtures.
//!
//! The output follows the format [`crate::reader`] reads: definite-length CBOR
//! maps `{seq, data}` one after another. Whether the hub's own writer uses the
//! same key order or integer widths is unverified; the reader does not care.

use std::io::{self, Write};

use crate::cbor::{self, Value};
use crate::record::{Options, Record};

/// Encodes one wrapper `{seq, data}`.
pub fn encode_wrapper(seq: u64, data: &[u8]) -> Vec<u8> {
    cbor::encode(&Value::Map(vec![
        (Value::text("seq"), Value::Integer(i128::from(seq))),
        (Value::text("data"), Value::Bytes(data.to_vec())),
    ]))
}

/// Writes wrappers to any [`Write`], numbering them from a starting `seq`.
pub struct RawWriter<W> {
    inner: W,
    opts: Options,
    next_seq: u64,
}

impl<W: Write> RawWriter<W> {
    /// A writer whose first wrapper has `seq` 0.
    pub fn new(inner: W) -> Self {
        RawWriter {
            inner,
            opts: Options::default(),
            next_seq: 0,
        }
    }

    /// Sets the encoding options, such as the piezo byte order.
    pub fn with_options(mut self, opts: Options) -> Self {
        self.opts = opts;
        self
    }

    /// Sets the `seq` of the next wrapper.
    pub fn with_next_seq(mut self, seq: u64) -> Self {
        self.next_seq = seq;
        self
    }

    /// The `seq` the next wrapper will get.
    pub fn next_seq(&self) -> u64 {
        self.next_seq
    }

    /// Writes a record. Returns the wrapper's `seq`.
    pub fn write_record(&mut self, record: &Record) -> io::Result<u64> {
        let data = record.encode(&self.opts);
        self.write_data(&data)
    }

    /// Writes a wrapper around arbitrary bytes, valid or not. Returns its `seq`.
    pub fn write_data(&mut self, data: &[u8]) -> io::Result<u64> {
        let seq = self.next_seq;
        self.inner.write_all(&encode_wrapper(seq, data))?;
        self.next_seq += 1;
        Ok(seq)
    }

    /// Writes a placeholder wrapper with empty `data`. Returns its `seq`.
    pub fn write_empty(&mut self) -> io::Result<u64> {
        self.write_data(&[])
    }

    pub fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }

    /// Gives back the underlying writer.
    pub fn into_inner(self) -> W {
        self.inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::{Body, RawReader};
    use crate::record::{ByteOrder, PiezoDual, RecordKind};

    #[test]
    fn writes_what_the_reader_reads() {
        let record = Record {
            ts: Some(100.into()),
            seq: Some(7),
            kind: RecordKind::PiezoDual(PiezoDual {
                freq: Some(500),
                left1: Some(vec![1, -2, 3]),
                ..Default::default()
            }),
            extra: vec![(Value::text("new"), Value::Bool(true))],
        };
        for order in [ByteOrder::Little, ByteOrder::Big] {
            let opts = Options {
                piezo_byte_order: order,
            };
            let mut w = RawWriter::new(Vec::new())
                .with_options(opts)
                .with_next_seq(41);
            assert_eq!(w.write_record(&record).unwrap(), 41);
            assert_eq!(w.write_empty().unwrap(), 42);
            assert_eq!(w.next_seq(), 43);
            let bytes = w.into_inner();
            let entries: Vec<_> = RawReader::new(&bytes[..])
                .with_options(opts)
                .map(Result::unwrap)
                .collect();
            assert_eq!(entries.len(), 2);
            assert_eq!(entries[0].seq, Some(41));
            assert_eq!(entries[0].body, Body::Record(record.clone()));
            assert_eq!(entries[1].body, Body::Empty);
        }
    }
}
