//! The hub side of the socket: send a command, read its reply.
//!
//! On the real hub, the hub software is the *server* on `dac.sock` and
//! `frank` connects in. Accepting that connection is the caller's job; this
//! wraps the accepted stream. The server speaks first, one request at a time.

use std::fmt;
use std::io::{self, Read, Write};

use crate::command::Command;
use crate::framing::{FrameReader, Request, write_request};
use crate::status::{DeviceStatus, StatusError};

/// A reply body, terminator removed.
///
/// Only `DEVICE_STATUS` replies have a documented format. What `frank` sends
/// back for every other command is unverified, so it stays raw bytes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Response(pub Vec<u8>);

impl Response {
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// Parses the body as a `DEVICE_STATUS` reply.
    pub fn as_status(&self) -> Result<DeviceStatus, StatusError> {
        DeviceStatus::parse(&self.0)
    }
}

/// A connection to `frank` over any duplex byte stream.
///
/// Timeouts belong to the stream (for a `UnixStream`, `set_read_timeout`).
/// After any error, drop the connection: a late reply would otherwise be
/// read as the answer to the next request. free-sleep does the same.
#[derive(Debug)]
pub struct FrankConnection<S> {
    reader: FrameReader<S>,
}

impl<S: Read + Write> FrankConnection<S> {
    pub fn new(stream: S) -> FrankConnection<S> {
        FrankConnection {
            reader: FrameReader::new(stream),
        }
    }

    /// Sends one request and waits for one reply frame.
    pub fn request(&mut self, request: &Request) -> io::Result<Response> {
        write_request(self.reader.get_mut(), request)?;
        match self.reader.read_frame()? {
            Some(body) => Ok(Response(body)),
            None => Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "frank closed the connection before replying",
            )),
        }
    }

    /// Sends a typed command and waits for its reply.
    pub fn send(&mut self, command: &Command) -> io::Result<Response> {
        self.request(&command.to_request())
    }

    /// Sends `DEVICE_STATUS` and parses the reply.
    pub fn device_status(&mut self) -> Result<DeviceStatus, ClientError> {
        let reply = self.send(&Command::DeviceStatus)?;
        Ok(reply.as_status()?)
    }

    pub fn get_ref(&self) -> &S {
        self.reader.get_ref()
    }

    pub fn into_inner(self) -> S {
        self.reader.into_inner()
    }
}

/// Why a status read failed.
#[derive(Debug)]
pub enum ClientError {
    Io(io::Error),
    Status(StatusError),
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ClientError::Io(e) => write!(f, "dac.sock I/O: {e}"),
            ClientError::Status(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ClientError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ClientError::Io(e) => Some(e),
            ClientError::Status(e) => Some(e),
        }
    }
}

impl From<io::Error> for ClientError {
    fn from(e: io::Error) -> Self {
        ClientError::Io(e)
    }
}

impl From<StatusError> for ClientError {
    fn from(e: StatusError) -> Self {
        ClientError::Status(e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Canned input, captured output.
    struct Duplex {
        input: io::Cursor<Vec<u8>>,
        output: Vec<u8>,
    }

    impl Read for Duplex {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.input.read(buf)
        }
    }

    impl Write for Duplex {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.output.write(buf)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn conn(input: &[u8]) -> FrankConnection<Duplex> {
        FrankConnection::new(Duplex {
            input: io::Cursor::new(input.to_vec()),
            output: Vec::new(),
        })
    }

    #[test]
    fn request_reply_over_byte_buffers() {
        let mut c = conn(b"whatever\n\nheatTimeL = 10\n\n");
        let r = c.send(&Command::Prime).unwrap();
        assert_eq!(r.as_bytes(), b"whatever");
        let s = c.device_status().unwrap();
        assert_eq!(s.left.seconds_remaining, Some(10));
        assert_eq!(c.get_ref().output, b"13\nempty\n\n14\n\n");
    }

    #[test]
    fn eof_before_reply() {
        let mut c = conn(b"");
        let e = c.send(&Command::Prime).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::UnexpectedEof);
        let mut c = conn(b"half");
        assert_eq!(
            c.send(&Command::Prime).unwrap_err().kind(),
            io::ErrorKind::UnexpectedEof
        );
    }

    #[test]
    fn bad_status() {
        let mut c = conn(b"nonsense\n\n");
        assert!(matches!(c.device_status(), Err(ClientError::Status(_))));
    }
}
