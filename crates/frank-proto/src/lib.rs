//! The `dac.sock` protocol between the Eight Sleep hub software and `frank`,
//! the process that drives the Pod's pumps, heaters and sensors.
//!
//! On the hub, the hub software listens on `dac.sock` and `frank` connects
//! in. The hub sends one request at a time and reads one reply:
//!
//! - [`framing`]: `<number>\n<argument>\n\n` requests, replies up to `\n\n`.
//! - [`command`]: every known command number, typed where the argument is known.
//! - [`status`]: the `DEVICE_STATUS` reply.
//! - [`payload`]: the hex-wrapped CBOR alarm and settings payloads.
//! - [`level`]: levels to temperatures, sides, Pod model detection.
//! - [`client`]: send commands over any `Read + Write` stream.
//! - [`capture`]: decode recorded traffic from the real hub.
//! - `fake` (feature `fake`): an in-process fake `frank` for tests.
//!
//! The protocol facts come from free-sleep (MIT). Anything not documented
//! there is marked *unverified* where it appears. No I/O beyond `std::io`,
//! except the fake, which uses `std::os::unix::net`.

pub mod capture;
pub mod cbor;
pub mod client;
pub mod command;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
pub mod framing;
pub mod hex;
pub mod level;
pub mod payload;
pub mod status;

pub use client::{ClientError, FrankConnection, Response};
pub use command::{Command, CommandError, CommandId};
pub use framing::{FrameDecoder, FrameReader, Request, RequestError};
pub use level::{Level, PodModel, Side, cover_model, hub_model};
pub use payload::{AlarmPayload, PayloadError, Settings, VibrationPattern};
pub use status::{DeviceStatus, SideStatus, StatusError, TapCounts};
