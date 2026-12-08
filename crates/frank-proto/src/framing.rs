//! Framing on `dac.sock`: every message, in both directions, ends at `\n\n`.
//!
//! A request is ASCII `<number>\n<argument>\n\n`, or `<number>\n\n` when there
//! is no argument (`DEVICE_STATUS`). A response is every byte up to the next
//! `\n\n`. Frames split at the *first* `\n\n`, as free-sleep's `binary-split`
//! does. So a body can never contain `\n\n`, and a body that ends in `\n`
//! cannot be framed: `a\n` + `\n\n` reads back as `a` followed by a frame that
//! starts with `\n`. Whether real `frank` ever sends such a body is unverified.

use std::fmt;
use std::io::{self, Read, Write};

/// The frame terminator.
pub const SEPARATOR: &[u8] = b"\n\n";

/// Largest frame body [`FrameDecoder`] buffers before giving up. A
/// `DEVICE_STATUS` reply is a few hundred bytes; this only stops a stream
/// with no terminator from eating memory.
pub const DEFAULT_MAX_FRAME: usize = 1 << 20;

/// One request on the wire: a command number and an optional argument.
///
/// This is the lossless form. [`crate::Command`] is the typed view of it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Request {
    pub number: u32,
    /// `None` encodes as `<number>\n\n`. `Some` encodes as `<number>\n<arg>\n\n`.
    pub arg: Option<Vec<u8>>,
}

impl Request {
    pub fn new(number: u32, arg: Option<Vec<u8>>) -> Request {
        Request { number, arg }
    }

    /// The frame body, without the terminator.
    ///
    /// Fails if the argument cannot be framed: it is empty, or contains `\n`.
    /// (free-sleep silently strips newlines from arguments; we refuse instead.)
    pub fn body(&self) -> Result<Vec<u8>, RequestError> {
        let mut out = self.number.to_string().into_bytes();
        if let Some(arg) = &self.arg {
            if arg.is_empty() {
                return Err(RequestError::EmptyArgument);
            }
            if arg.contains(&b'\n') {
                return Err(RequestError::NewlineInArgument);
            }
            out.push(b'\n');
            out.extend_from_slice(arg);
        }
        Ok(out)
    }

    /// The full frame, terminator included.
    pub fn encode(&self) -> Result<Vec<u8>, RequestError> {
        let mut out = self.body()?;
        out.extend_from_slice(SEPARATOR);
        Ok(out)
    }

    /// Parses a frame body (terminator already removed).
    pub fn parse(body: &[u8]) -> Result<Request, RequestError> {
        let (number, arg) = match body.iter().position(|&b| b == b'\n') {
            Some(i) => (&body[..i], Some(body[i + 1..].to_vec())),
            None => (body, None),
        };
        if number.is_empty() || !number.iter().all(u8::is_ascii_digit) {
            return Err(RequestError::BadNumber(number.to_vec()));
        }
        let number = std::str::from_utf8(number)
            .ok()
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| RequestError::BadNumber(number.to_vec()))?;
        Ok(Request { number, arg })
    }

    /// The argument as text, for logs. Invalid UTF-8 is replaced.
    pub fn arg_lossy(&self) -> Option<std::borrow::Cow<'_, str>> {
        self.arg.as_deref().map(String::from_utf8_lossy)
    }
}

/// Why a request could not be encoded or parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RequestError {
    /// The command number is not a decimal number that fits a `u32`.
    BadNumber(Vec<u8>),
    /// An argument of zero bytes cannot be framed; use `None`.
    EmptyArgument,
    /// An argument containing `\n` would break the framing.
    NewlineInArgument,
}

impl fmt::Display for RequestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RequestError::BadNumber(n) => {
                write!(f, "bad command number {:?}", String::from_utf8_lossy(n))
            }
            RequestError::EmptyArgument => write!(f, "empty argument cannot be framed"),
            RequestError::NewlineInArgument => write!(f, "argument contains a newline"),
        }
    }
}

impl std::error::Error for RequestError {}

impl From<RequestError> for io::Error {
    fn from(e: RequestError) -> io::Error {
        io::Error::new(io::ErrorKind::InvalidInput, e)
    }
}

/// Writes one request frame and flushes.
pub fn write_request<W: Write>(w: &mut W, request: &Request) -> io::Result<()> {
    w.write_all(&request.encode()?)?;
    w.flush()
}

/// Writes one response frame (body plus terminator) and flushes.
///
/// Fails with `InvalidInput` if the body contains `\n\n` or ends in `\n`,
/// because the peer could not read it back as one frame.
pub fn write_response<W: Write>(w: &mut W, body: &[u8]) -> io::Result<()> {
    if find(body, SEPARATOR).is_some() || body.last() == Some(&b'\n') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "response body would break the \\n\\n framing",
        ));
    }
    let mut frame = Vec::with_capacity(body.len() + 2);
    frame.extend_from_slice(body);
    frame.extend_from_slice(SEPARATOR);
    w.write_all(&frame)?;
    w.flush()
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Splits a byte stream into frames, with no I/O. Feed it bytes in pieces
/// of any size; a terminator split across pieces is handled.
#[derive(Debug, Clone)]
pub struct FrameDecoder {
    buf: Vec<u8>,
    /// Start of the unconsumed bytes in `buf`. Consumed bytes are dropped
    /// lazily, so decoding a large recording stays linear.
    start: usize,
    /// Unconsumed bytes already searched without finding a terminator.
    scanned: usize,
    /// Stream offset of `buf[start]`.
    offset: u64,
    max_frame: usize,
}

/// A frame body and where it started in the stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// Byte offset of the first body byte, counted from the start of the stream.
    pub offset: u64,
    /// The body, terminator removed.
    pub body: Vec<u8>,
}

impl Default for FrameDecoder {
    fn default() -> Self {
        Self::new()
    }
}

impl FrameDecoder {
    pub fn new() -> FrameDecoder {
        Self::with_max_frame(DEFAULT_MAX_FRAME)
    }

    pub fn with_max_frame(max_frame: usize) -> FrameDecoder {
        FrameDecoder {
            buf: Vec::new(),
            start: 0,
            scanned: 0,
            offset: 0,
            max_frame,
        }
    }

    /// Adds bytes read from the stream.
    pub fn push(&mut self, bytes: &[u8]) {
        if self.start > 0 && self.start >= self.buf.len() / 2 {
            self.buf.drain(..self.start);
            self.start = 0;
        }
        self.buf.extend_from_slice(bytes);
    }

    /// The next complete frame, if one is buffered.
    ///
    /// Errors with [`FrameTooLong`] when more than the limit is buffered with
    /// no terminator; the decoder is then stuck and should be dropped.
    pub fn next_frame(&mut self) -> Result<Option<Frame>, FrameTooLong> {
        // Back up one byte so a terminator split across pushes is found.
        let pending = &self.buf[self.start..];
        let from = self.scanned.saturating_sub(1);
        match find(&pending[from..], SEPARATOR) {
            Some(i) => {
                let end = from + i;
                let frame = Frame {
                    offset: self.offset,
                    body: pending[..end].to_vec(),
                };
                let used = end + SEPARATOR.len();
                self.start += used;
                self.offset += used as u64;
                self.scanned = 0;
                Ok(Some(frame))
            }
            None => {
                self.scanned = pending.len();
                if pending.len() > self.max_frame {
                    Err(FrameTooLong {
                        offset: self.offset,
                        limit: self.max_frame,
                    })
                } else {
                    Ok(None)
                }
            }
        }
    }

    /// Bytes buffered after the last complete frame.
    pub fn pending(&self) -> &[u8] {
        &self.buf[self.start..]
    }

    /// Stream offset of the first pending byte.
    pub fn pending_offset(&self) -> u64 {
        self.offset
    }
}

/// More than the limit was buffered without a `\n\n`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameTooLong {
    pub offset: u64,
    pub limit: usize,
}

impl fmt::Display for FrameTooLong {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "no \\n\\n within {} bytes of stream offset {}",
            self.limit, self.offset
        )
    }
}

impl std::error::Error for FrameTooLong {}

/// Reads frames from anything that implements [`Read`].
#[derive(Debug)]
pub struct FrameReader<R> {
    inner: R,
    decoder: FrameDecoder,
}

impl<R: Read> FrameReader<R> {
    pub fn new(inner: R) -> FrameReader<R> {
        FrameReader {
            inner,
            decoder: FrameDecoder::new(),
        }
    }

    pub fn with_decoder(inner: R, decoder: FrameDecoder) -> FrameReader<R> {
        FrameReader { inner, decoder }
    }

    /// Reads until a full frame is available and returns its body.
    ///
    /// Returns `Ok(None)` on end of stream between frames, and an
    /// `UnexpectedEof` error on end of stream inside a frame. Errors from
    /// the reader, timeouts included, are passed through; buffered bytes are
    /// kept, so the call can be retried after `WouldBlock` or `TimedOut`.
    pub fn read_frame(&mut self) -> io::Result<Option<Vec<u8>>> {
        Ok(self.read_frame_at()?.map(|f| f.body))
    }

    /// Like [`FrameReader::read_frame`], with the frame's stream offset.
    pub fn read_frame_at(&mut self) -> io::Result<Option<Frame>> {
        let mut chunk = [0u8; 4096];
        loop {
            if let Some(frame) = self
                .decoder
                .next_frame()
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?
            {
                return Ok(Some(frame));
            }
            let n = match self.inner.read(&mut chunk) {
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            };
            if n == 0 {
                return if self.decoder.pending().is_empty() {
                    Ok(None)
                } else {
                    Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        format!(
                            "stream ended inside a frame ({} bytes pending)",
                            self.decoder.pending().len()
                        ),
                    ))
                };
            }
            self.decoder.push(&chunk[..n]);
        }
    }

    /// Bytes read but not yet part of a complete frame.
    pub fn pending(&self) -> &[u8] {
        self.decoder.pending()
    }

    pub fn get_ref(&self) -> &R {
        &self.inner
    }

    /// The underlying stream, for writing on a duplex socket.
    pub fn get_mut(&mut self) -> &mut R {
        &mut self.inner
    }

    pub fn into_inner(self) -> R {
        self.inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A reader that hands out a fixed sequence of chunks, then EOF.
    struct Chunked {
        chunks: Vec<Vec<u8>>,
    }

    impl Read for Chunked {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if self.chunks.is_empty() {
                return Ok(0);
            }
            let chunk = &mut self.chunks[0];
            let n = chunk.len().min(buf.len());
            buf[..n].copy_from_slice(&chunk[..n]);
            chunk.drain(..n);
            if chunk.is_empty() {
                self.chunks.remove(0);
            }
            Ok(n)
        }
    }

    fn reader(chunks: &[&[u8]]) -> FrameReader<Chunked> {
        FrameReader::new(Chunked {
            chunks: chunks.iter().map(|c| c.to_vec()).collect(),
        })
    }

    #[test]
    fn request_encoding() {
        assert_eq!(Request::new(14, None).encode().unwrap(), b"14\n\n");
        assert_eq!(
            Request::new(13, Some(b"empty".to_vec())).encode().unwrap(),
            b"13\nempty\n\n"
        );
        assert_eq!(
            Request::new(11, Some(b"-42".to_vec())).encode().unwrap(),
            b"11\n-42\n\n"
        );
        assert_eq!(
            Request::new(1, Some(Vec::new())).encode(),
            Err(RequestError::EmptyArgument)
        );
        assert_eq!(
            Request::new(1, Some(b"a\nb".to_vec())).encode(),
            Err(RequestError::NewlineInArgument)
        );
    }

    #[test]
    fn request_parsing() {
        assert_eq!(Request::parse(b"14").unwrap(), Request::new(14, None));
        assert_eq!(
            Request::parse(b"9\n43200").unwrap(),
            Request::new(9, Some(b"43200".to_vec()))
        );
        // Only the first newline separates; the argument keeps the rest.
        assert_eq!(
            Request::parse(b"9\na\nb").unwrap(),
            Request::new(9, Some(b"a\nb".to_vec()))
        );
        assert_eq!(
            Request::parse(b"9\n").unwrap(),
            Request::new(9, Some(Vec::new()))
        );
        for bad in [
            &b""[..],
            b"\n13\nempty",
            b"x",
            b"-1",
            b"+1",
            b"99999999999",
            b" 1",
        ] {
            assert!(
                matches!(Request::parse(bad), Err(RequestError::BadNumber(_))),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn frames_in_one_read() {
        let mut r = reader(&[b"a\n\nb\n\nc\n\n"]);
        assert_eq!(r.read_frame().unwrap().unwrap(), b"a");
        assert_eq!(r.read_frame().unwrap().unwrap(), b"b");
        assert_eq!(r.read_frame().unwrap().unwrap(), b"c");
        assert_eq!(r.read_frame().unwrap(), None);
        assert_eq!(r.read_frame().unwrap(), None);
    }

    #[test]
    fn frame_split_across_reads() {
        let mut r = reader(&[b"key = 1\nkey2", b" = 2", b"\n", b"\n", b"next\n", b"\nx"]);
        assert_eq!(r.read_frame().unwrap().unwrap(), b"key = 1\nkey2 = 2");
        assert_eq!(r.read_frame().unwrap().unwrap(), b"next");
        let err = r.read_frame().unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::UnexpectedEof);
    }

    #[test]
    fn byte_at_a_time() {
        let stream = b"tgHeatLevelL = 10\nheatLevelL = -3\n\n14\n\n";
        let chunks: Vec<&[u8]> = stream.chunks(1).collect();
        let mut r = reader(&chunks);
        assert_eq!(
            r.read_frame().unwrap().unwrap(),
            b"tgHeatLevelL = 10\nheatLevelL = -3"
        );
        assert_eq!(r.read_frame().unwrap().unwrap(), b"14");
        assert_eq!(r.read_frame().unwrap(), None);
    }

    #[test]
    fn empty_frame_and_triple_newline() {
        // "\n\n" alone is an empty frame. Three newlines split at the first
        // pair and leave a lone "\n" at the start of the next frame.
        let mut r = reader(&[b"\n\na\n\n\nb\n\n"]);
        assert_eq!(r.read_frame().unwrap().unwrap(), b"");
        assert_eq!(r.read_frame().unwrap().unwrap(), b"a");
        assert_eq!(r.read_frame().unwrap().unwrap(), b"\nb");
    }

    #[test]
    fn interrupted_reads_are_retried() {
        struct Flaky(u8, Chunked);
        impl Read for Flaky {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                self.0 += 1;
                if self.0 % 2 == 1 {
                    Err(io::ErrorKind::Interrupted.into())
                } else {
                    self.1.read(buf)
                }
            }
        }
        let inner = Chunked {
            chunks: vec![b"o".to_vec(), b"k\n\n".to_vec()],
        };
        let mut r = FrameReader::new(Flaky(0, inner));
        assert_eq!(r.read_frame().unwrap().unwrap(), b"ok");
    }

    #[test]
    fn timeouts_keep_buffered_bytes() {
        struct Stalls(Vec<io::Result<Vec<u8>>>);
        impl Read for Stalls {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                match self.0.remove(0) {
                    Ok(b) => {
                        buf[..b.len()].copy_from_slice(&b);
                        Ok(b.len())
                    }
                    Err(e) => Err(e),
                }
            }
        }
        let mut r = FrameReader::new(Stalls(vec![
            Ok(b"par".to_vec()),
            Err(io::ErrorKind::WouldBlock.into()),
            Ok(b"t\n\n".to_vec()),
        ]));
        assert_eq!(
            r.read_frame().unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        assert_eq!(r.read_frame().unwrap().unwrap(), b"part");
    }

    #[test]
    fn decoder_offsets_and_limit() {
        let mut d = FrameDecoder::with_max_frame(8);
        d.push(b"ab\n");
        assert_eq!(d.next_frame().unwrap(), None);
        d.push(b"\ncd\n\nef");
        assert_eq!(
            d.next_frame().unwrap(),
            Some(Frame {
                offset: 0,
                body: b"ab".to_vec()
            })
        );
        assert_eq!(
            d.next_frame().unwrap(),
            Some(Frame {
                offset: 4,
                body: b"cd".to_vec()
            })
        );
        assert_eq!(d.next_frame().unwrap(), None);
        assert_eq!(d.pending(), b"ef");
        assert_eq!(d.pending_offset(), 8);
        d.push(b"0123456");
        assert_eq!(
            d.next_frame(),
            Err(FrameTooLong {
                offset: 8,
                limit: 8
            })
        );
    }

    #[test]
    fn too_long_is_invalid_data() {
        let mut r = FrameReader::with_decoder(
            Chunked {
                chunks: vec![vec![b'x'; 100]],
            },
            FrameDecoder::with_max_frame(10),
        );
        assert_eq!(
            r.read_frame().unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn write_helpers() {
        let mut out = Vec::new();
        write_request(&mut out, &Request::new(14, None)).unwrap();
        write_response(&mut out, b"ok").unwrap();
        assert_eq!(out, b"14\n\nok\n\n");
        assert!(write_response(&mut out, b"a\n\nb").is_err());
        assert!(write_response(&mut out, b"a\n").is_err());
        assert!(write_request(&mut out, &Request::new(1, Some(b"\n".to_vec()))).is_err());
    }
}
