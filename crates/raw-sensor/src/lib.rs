//! Decoder for the raw sensor data an Eight Sleep Pod hub records.
//!
//! Eight Sleep's low-level process on the hub publishes sensor readings as
//! CBOR records. Older firmware writes them to `/persistent/*.RAW` files;
//! newer firmware publishes them on a local NATS JetStream stream called
//! `raw`. This crate decodes both, without doing any I/O of its own beyond
//! [`std::io::Read`] and [`std::io::Write`]:
//!
//! - [`RawReader`] reads a RAW file entry by entry, copes with a last entry
//!   that is still being written, and resumes from a byte offset.
//! - [`decode_record`] decodes one NATS message body (or one RAW entry's
//!   `data`). This crate has no NATS client.
//! - [`Record`] is a typed record: `piezo-dual`, `capSense`, `capSense2`,
//!   `bedTemp`, `frzTemp` or `log`. Unknown types and unknown fields are kept
//!   as raw [`cbor::Value`]s.
//! - [`RawWriter`] and [`fixtures`] produce RAW files for tests.
//!
//! Unverified points (piezo byte order, temperature units, file rotation) are
//! marked where they apply. See `docs/RESEARCH.md` section 6.
//!
//! ```
//! use raw_sensor::{fixtures, Body, RawReader, RecordKind};
//!
//! let file = fixtures::raw_file(fixtures::Model::Pod4, 1_736_506_822, 2);
//! for entry in RawReader::new(&file[..]) {
//!     let entry = entry.unwrap();
//!     if let Body::Record(r) = entry.body {
//!         if let RecordKind::PiezoDual(p) = &r.kind {
//!             assert_eq!(p.left1.as_ref().unwrap().len(), 500);
//!         }
//!     }
//! }
//! ```

pub mod cbor;
pub mod fixtures;
pub mod reader;
pub mod record;
pub mod time;
pub mod writer;

pub use reader::{Body, RawEntry, RawReader, ReadError};
pub use record::{
    BedTemp, BedTempSide, ByteOrder, CapSense, CapSense2, CapSense2Side, CapSenseSide, DecodeError,
    Fields, FrzTemp, FrzTherm, FrzThermSide, FrzWater, Log, Number, Options, PiezoDual, Record, RecordKind, decode_record,
    decode_record_with,
};
pub use writer::{RawWriter, encode_wrapper};
