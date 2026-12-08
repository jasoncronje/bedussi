//! Decoding recorded `dac.sock` traffic.
//!
//! A recording holds the bytes of one direction of a session: hub to
//! `frank` (requests) or `frank` to hub (responses). Requests and responses
//! alternate one for one, so [`pair`] lines the two directions up.
//!
//! A recording may start or stop in the middle of a frame. Bytes after the
//! last terminator come back as [`Decoded::trailing`], not as an error.
//! A recording that starts mid-frame decodes its first frame wrongly; there
//! is no way to tell from the bytes alone.

use std::io::{self, Read};

use crate::client::Response;
use crate::command::{Command, CommandError};
use crate::framing::{Frame, FrameDecoder, FrameReader, FrameTooLong, Request, RequestError};

/// One request frame from a recording.
#[derive(Debug, Clone, PartialEq)]
pub struct RequestRecord {
    /// Stream offset of the frame's first byte.
    pub offset: u64,
    /// The frame body, exactly as recorded.
    pub body: Vec<u8>,
    /// The parsed request, or why the body isn't one.
    pub request: Result<Request, RequestError>,
}

impl RequestRecord {
    pub fn from_frame(frame: Frame) -> RequestRecord {
        RequestRecord {
            offset: frame.offset,
            request: Request::parse(&frame.body),
            body: frame.body,
        }
    }

    /// The typed command, if the frame parsed as a request.
    pub fn command(&self) -> Option<Result<Command, CommandError>> {
        self.request.as_ref().ok().map(Command::from_request)
    }
}

/// One response frame from a recording.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResponseRecord {
    pub offset: u64,
    pub response: Response,
}

impl ResponseRecord {
    pub fn from_frame(frame: Frame) -> ResponseRecord {
        ResponseRecord {
            offset: frame.offset,
            response: Response(frame.body),
        }
    }
}

/// Bytes after the last complete frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trailing {
    pub offset: u64,
    pub bytes: Vec<u8>,
}

/// Everything decoded from one recorded direction.
#[derive(Debug, Clone, PartialEq)]
pub struct Decoded<T> {
    pub records: Vec<T>,
    /// An incomplete frame at the end, if any.
    pub trailing: Option<Trailing>,
    /// Set if decoding stopped at a run of bytes longer than the frame limit
    /// with no terminator. `trailing` then holds those bytes.
    pub too_long: Option<FrameTooLong>,
}

fn decode_all<T>(stream: &[u8], f: impl Fn(Frame) -> T) -> Decoded<T> {
    let mut d = FrameDecoder::new();
    d.push(stream);
    let mut records = Vec::new();
    let mut too_long = None;
    loop {
        match d.next_frame() {
            Ok(Some(frame)) => records.push(f(frame)),
            Ok(None) => break,
            Err(e) => {
                too_long = Some(e);
                break;
            }
        }
    }
    let trailing = (!d.pending().is_empty()).then(|| Trailing {
        offset: d.pending_offset(),
        bytes: d.pending().to_vec(),
    });
    Decoded {
        records,
        trailing,
        too_long,
    }
}

/// Decodes a recording of the hub-to-`frank` direction.
pub fn decode_requests(stream: &[u8]) -> Decoded<RequestRecord> {
    decode_all(stream, RequestRecord::from_frame)
}

/// Decodes a recording of the `frank`-to-hub direction.
pub fn decode_responses(stream: &[u8]) -> Decoded<ResponseRecord> {
    decode_all(stream, ResponseRecord::from_frame)
}

/// A request and the response that followed it.
#[derive(Debug, Clone, PartialEq)]
pub struct Exchange<'a> {
    pub request: &'a RequestRecord,
    /// `None` when the recording of responses ran out first.
    pub response: Option<&'a ResponseRecord>,
}

/// Lines up requests and responses by position. This relies on the protocol
/// being strictly one request, one reply; a request `frank` never answered
/// would shift every later pair, so check the result against the commands.
pub fn pair<'a>(
    requests: &'a [RequestRecord],
    responses: &'a [ResponseRecord],
) -> Vec<Exchange<'a>> {
    requests
        .iter()
        .enumerate()
        .map(|(i, request)| Exchange {
            request,
            response: responses.get(i),
        })
        .collect()
}

/// Streams frames with offsets from a reader, for recordings too big to
/// load at once. Ends at end of stream; an incomplete last frame is an
/// `UnexpectedEof` error, after which [`FrameStream::pending`] holds it.
#[derive(Debug)]
pub struct FrameStream<R> {
    reader: FrameReader<R>,
    done: bool,
}

impl<R: Read> FrameStream<R> {
    pub fn new(reader: R) -> FrameStream<R> {
        FrameStream {
            reader: FrameReader::new(reader),
            done: false,
        }
    }

    /// Bytes after the last complete frame.
    pub fn pending(&self) -> &[u8] {
        self.reader.pending()
    }
}

impl<R: Read> Iterator for FrameStream<R> {
    type Item = io::Result<Frame>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        match self.reader.read_frame_at() {
            Ok(Some(f)) => Some(Ok(f)),
            Ok(None) => {
                self.done = true;
                None
            }
            Err(e) => {
                self.done = true;
                Some(Err(e))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::{Level, Side};

    fn requests_stream() -> Vec<u8> {
        let mut s = Vec::new();
        for c in [
            Command::DeviceStatus,
            Command::turn_on(Side::Left),
            Command::TempLevel {
                side: Side::Left,
                level: Level::new(-25).unwrap(),
            },
            Command::Unknown(Request::new(21, Some(b"mystery".to_vec()))),
        ] {
            s.extend(c.to_request().encode().unwrap());
        }
        s.extend_from_slice(b"x\n\n"); // not a request
        s.extend_from_slice(b"13\nem"); // cut off
        s
    }

    #[test]
    fn decodes_requests_with_offsets() {
        let d = decode_requests(&requests_stream());
        assert_eq!(d.records.len(), 5);
        assert_eq!(d.records[0].offset, 0);
        assert_eq!(d.records[1].offset, 4);
        assert_eq!(
            d.records[0].command().unwrap().unwrap(),
            Command::DeviceStatus
        );
        assert_eq!(
            d.records[2].command().unwrap().unwrap(),
            Command::TempLevel {
                side: Side::Left,
                level: Level::new(-25).unwrap()
            }
        );
        assert!(matches!(
            d.records[3].command().unwrap().unwrap(),
            Command::Unknown(Request { number: 21, .. })
        ));
        assert!(d.records[4].request.is_err());
        assert!(d.records[4].command().is_none());
        assert_eq!(d.records[4].body, b"x");
        let t = d.trailing.unwrap();
        assert_eq!(t.bytes, b"13\nem");
        assert_eq!(t.offset as usize, requests_stream().len() - 5);
        assert_eq!(d.too_long, None);
    }

    #[test]
    fn decodes_and_pairs_responses() {
        let reqs = decode_requests(b"14\n\n13\nempty\n\n16\nempty\n\n");
        let resps = decode_responses(b"heatTimeL = 3\n\nack\n\n");
        let pairs = pair(&reqs.records, &resps.records);
        assert_eq!(pairs.len(), 3);
        let status = pairs[0].response.unwrap().response.as_status().unwrap();
        assert_eq!(status.left.seconds_remaining, Some(3));
        assert_eq!(pairs[1].response.unwrap().response.as_bytes(), b"ack");
        assert_eq!(pairs[1].response.unwrap().offset, 15);
        assert!(pairs[2].response.is_none());
        assert_eq!(resps.trailing, None);
    }

    #[test]
    fn stream_matches_slice_decoding() {
        let bytes = requests_stream();
        let frames: Vec<_> = FrameStream::new(&bytes[..]).collect();
        // 5 frames, then the cut-off tail as an error.
        assert_eq!(frames.len(), 6);
        let d = decode_requests(&bytes);
        for (f, r) in frames.iter().zip(&d.records) {
            let f = f.as_ref().unwrap();
            assert_eq!((f.offset, &f.body), (r.offset, &r.body));
        }
        assert_eq!(
            frames[5].as_ref().unwrap_err().kind(),
            io::ErrorKind::UnexpectedEof
        );
        let mut s = FrameStream::new(&b"a\n\n"[..]);
        assert!(s.next().unwrap().is_ok());
        assert!(s.next().is_none());
        assert!(s.next().is_none());
    }

    #[test]
    fn runaway_frame() {
        let bytes = vec![b'a'; crate::framing::DEFAULT_MAX_FRAME + 10];
        let d = decode_responses(&bytes);
        assert!(d.records.is_empty());
        assert!(d.too_long.is_some());
        assert_eq!(d.trailing.unwrap().bytes.len(), bytes.len());
    }

    #[test]
    fn empty_recording() {
        let d = decode_requests(b"");
        assert!(d.records.is_empty());
        assert_eq!(d.trailing, None);
    }
}
