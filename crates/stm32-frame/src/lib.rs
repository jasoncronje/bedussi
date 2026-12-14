//! Allocation-free UART framing for the Pod STM32s.
//! A raw flag precedes a byte-stuffed length, payload and big-endian CRC.
//! Use one [Decoder] per stream. Only the payload contributes to the CRC.

#![no_std]

pub const FLAG: u8 = 0x7e;
const ESCAPE: u8 = 0x7d;
pub const MAX_PAYLOAD_LEN: usize = 255;
/// Conservative bound if every byte after the flag needs escaping.
pub const MAX_FRAME_LEN: usize = 1 + 2 * (MAX_PAYLOAD_LEN + 3);

/// Compute the STM32 frame CRC: CRC-16/AUG-CCITT (poly `0x1021`, init
/// `0x1D0F`, no reflection, no final xor) over `payload`.
#[must_use]
pub const fn crc16(payload: &[u8]) -> u16 {
    let mut crc: u16 = 0x1D0F;
    let mut i = 0;
    while i < payload.len() {
        crc ^= (payload[i] as u16) << 8;
        let mut b = 0;
        while b < 8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
            b += 1;
        }
        i += 1;
    }
    crc
}

/// Why a byte slice is not a valid STM32 frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError {
    /// The slice was shorter than the minimum frame (flag + len + 2 CRC).
    TooShort,
    /// The first byte was not the [`FLAG`] (`0x7e`).
    BadFlag {
        /// The byte found where `0x7e` was expected.
        got: u8,
    },
    BadEscape,
    UnexpectedFlag,
    /// The unstuffed slice length did not equal `2 + LEN + 2` for the declared `LEN`.
    LengthMismatch {
        /// The `LEN` byte the frame declared.
        declared: usize,
        /// The unstuffed frame length.
        got: usize,
    },
    /// The CRC carried in the frame did not match the computed CRC.
    BadCrc {
        /// The CRC carried in the frame.
        got: u16,
        /// The CRC computed over the payload.
        want: u16,
    },
}

/// Why a payload could not be encoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncodeError {
    /// The payload was longer than 255 bytes, so its length does not fit `LEN`.
    PayloadTooLong {
        /// The payload length that was given.
        got: usize,
    },
    /// The output buffer was too small for the stuffed frame.
    BufferTooSmall {
        /// The buffer length that was given.
        got: usize,
        /// The length that would have been needed.
        need: usize,
    },
}

/// A contiguous payload, including any bytes that were escaped on the wire.
#[derive(Debug, PartialEq, Eq)]
pub struct Payload {
    body: [u8; MAX_PAYLOAD_LEN + 3],
}

impl core::ops::Deref for Payload {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.body[1..1 + self.body[0] as usize]
    }
}

#[derive(Default)]
struct Unstuff {
    escaped: bool,
}

impl Unstuff {
    fn push(&mut self, byte: u8) -> Result<Option<u8>, DecodeError> {
        if byte == FLAG {
            return Err(DecodeError::UnexpectedFlag);
        }
        if self.escaped {
            self.escaped = false;
            return match byte {
                0x5e | 0x5d => Ok(Some(byte ^ 0x20)),
                _ => Err(DecodeError::BadEscape),
            };
        }
        self.escaped = byte == ESCAPE;
        Ok((!self.escaped).then_some(byte))
    }
}

fn checked(body: &[u8]) -> Result<&[u8], DecodeError> {
    let [_, payload @ .., hi, lo] = body else {
        return Err(DecodeError::TooShort);
    };
    let got = u16::from_be_bytes([*hi, *lo]);
    let want = crc16(payload);
    if got != want {
        return Err(DecodeError::BadCrc { got, want });
    }
    Ok(payload)
}

/// Decode exactly one wire frame. The returned payload owns its fixed buffer.
pub fn decode(frame: &[u8]) -> Result<Payload, DecodeError> {
    if frame.len() < 4 {
        return Err(DecodeError::TooShort);
    }
    if frame[0] != FLAG {
        return Err(DecodeError::BadFlag { got: frame[0] });
    }
    let mut body = [0; MAX_PAYLOAD_LEN + 3];
    let mut unstuff = Unstuff::default();
    let mut len = 0;
    for &byte in &frame[1..] {
        if let Some(value) = unstuff.push(byte)? {
            if let Some(slot) = body.get_mut(len) {
                *slot = value;
            }
            len += 1;
        }
    }
    if unstuff.escaped {
        return Err(DecodeError::BadEscape);
    }
    let declared = body[0] as usize;
    if len != declared + 3 {
        return Err(DecodeError::LengthMismatch {
            declared,
            got: len + 1,
        });
    }
    checked(&body[..len])?;
    Ok(Payload { body })
}

/// Incremental decoder. A raw flag always starts a new frame, even mid-escape.
pub struct Decoder {
    body: [u8; MAX_PAYLOAD_LEN + 3],
    used: usize,
    active: bool,
    unstuff: Unstuff,
}

impl Default for Decoder {
    fn default() -> Self {
        Self::new()
    }
}

impl Decoder {
    pub const fn new() -> Self {
        Self {
            body: [0; MAX_PAYLOAD_LEN + 3],
            used: 0,
            active: false,
            unstuff: Unstuff { escaped: false },
        }
    }

    /// Call `receive` once per valid frame. Drop noise and corrupt frames.
    pub fn feed(&mut self, chunk: &[u8], mut receive: impl FnMut(&[u8])) {
        for &byte in chunk {
            if byte == FLAG {
                self.active = true;
                self.used = 0;
                self.unstuff.escaped = false;
                continue;
            }
            if !self.active {
                continue;
            }
            match self.unstuff.push(byte) {
                Err(_) => self.active = false,
                Ok(None) => {}
                Ok(Some(value)) => {
                    self.body[self.used] = value;
                    self.used += 1;
                    if self.used == self.body[0] as usize + 3 {
                        self.active = false;
                        if let Ok(payload) = checked(&self.body[..self.used]) {
                            receive(payload);
                        }
                    }
                }
            }
        }
    }
}

/// Write one frame. On error the output stays untouched.
pub fn encode_into<'a>(payload: &[u8], out: &'a mut [u8]) -> Result<&'a [u8], EncodeError> {
    let len = u8::try_from(payload.len())
        .map_err(|_| EncodeError::PayloadTooLong { got: payload.len() })?;
    let body = core::iter::once(len)
        .chain(payload.iter().copied())
        .chain(crc16(payload).to_be_bytes());
    let escapes = body.clone().filter(|&b| matches!(b, FLAG | ESCAPE)).count();
    let need = payload.len() + 4 + escapes;
    if out.len() < need {
        return Err(EncodeError::BufferTooSmall {
            got: out.len(),
            need,
        });
    }
    out[0] = FLAG;
    let mut pos = 1;
    for byte in body {
        if matches!(byte, FLAG | ESCAPE) {
            out[pos] = ESCAPE;
            pos += 1;
            out[pos] = byte ^ 0x20;
        } else {
            out[pos] = byte;
        }
        pos += 1;
    }
    Ok(&out[..pos])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every ttyS1 frame captured from real hardware on 2026-12-08.
    const CAPTURED: &[&[u8]] = &[
        &[0x7e, 0x01, 0x01, 0xdc, 0xbd],
        &[0x7e, 0x05, 0x40, 0x01, 0x00, 0x0a, 0x8c, 0x29, 0xdd],
        &[0x7e, 0x05, 0x40, 0x00, 0x01, 0x0a, 0x9e, 0x5a, 0x2a],
        &[0x7e, 0x05, 0x40, 0x00, 0x00, 0x0a, 0x8c, 0x5f, 0x69],
        &[0x7e, 0x05, 0x40, 0x00, 0x01, 0x0a, 0x8c, 0x68, 0x59],
    ];

    #[test]
    fn decodes_every_captured_frame() {
        for f in CAPTURED {
            decode(f).unwrap_or_else(|e| panic!("decode {f:02x?}: {e:?}"));
        }
    }

    #[test]
    fn round_trips_every_captured_frame() {
        let mut buf = [0u8; MAX_FRAME_LEN];
        for f in CAPTURED {
            let payload = decode(f).unwrap();
            let out = encode_into(&payload, &mut buf).unwrap();
            assert_eq!(out, *f, "re-encode mismatch for {f:02x?}");
        }
    }

    #[test]
    fn rejects_corrupted_crc() {
        let mut f = *b"\x7e\x05\x40\x01\x00\x0a\x8c\x29\xdd";
        let last = f.len() - 1;
        f[last] ^= 0xff;
        assert!(matches!(decode(&f), Err(DecodeError::BadCrc { .. })));
    }

    #[test]
    fn rejects_bad_flag_and_length() {
        assert!(matches!(
            decode(&[0x00, 0x01, 0x01, 0xdc, 0xbd]),
            Err(DecodeError::BadFlag { got: 0x00 })
        ));
        // Declares LEN=5 but is one byte short.
        assert!(matches!(
            decode(&[0x7e, 0x05, 0x40, 0x01, 0x00, 0x0a, 0x29, 0xdd]),
            Err(DecodeError::LengthMismatch { declared: 5, .. })
        ));
        assert!(matches!(decode(&[0x7e]), Err(DecodeError::TooShort)));
    }

    #[test]
    fn empty_payload_round_trips() {
        let mut buf = [0u8; MAX_FRAME_LEN];
        let frame = encode_into(&[], &mut buf).unwrap();
        assert_eq!(frame[0], FLAG);
        assert_eq!(frame[1], 0);
        assert_eq!(&*decode(frame).unwrap(), &[] as &[u8]);
    }

    #[test]
    fn all_lengths_and_every_split() {
        let mut out = [0; MAX_FRAME_LEN];
        let data = core::array::from_fn::<_, 256, _>(|i| if i % 2 == 0 { FLAG } else { ESCAPE });
        assert!(matches!(
            encode_into(&data, &mut out),
            Err(EncodeError::PayloadTooLong { .. })
        ));
        for n in 0..=255 {
            let frame = encode_into(&data[..n], &mut out).unwrap();
            assert_eq!(&*decode(frame).unwrap(), &data[..n]);
            if matches!(n, 125 | 126) {
                assert_eq!(&frame[..3], &[FLAG, ESCAPE, n as u8 ^ 0x20]);
            }
            if matches!(n, 0 | 125 | 126 | 255) {
                for split in 0..=frame.len() {
                    let mut decoder = Decoder::new();
                    let mut count = 0;
                    for chunk in [&frame[..split], &frame[split..]] {
                        decoder.feed(chunk, |p| {
                            assert_eq!(p, &data[..n]);
                            count += 1;
                        });
                    }
                    assert_eq!(count, 1);
                }
            }
        }
    }

    #[test]
    fn resync_after_noise_bad_crc_and_broken_escapes() {
        let mut decoder = Decoder::new();
        decoder.feed(
            &[9, FLAG, 0, 0, 0, FLAG, 1, ESCAPE, 3, FLAG, 255, ESCAPE],
            |_| panic!(),
        );
        let mut count = 0;
        decoder.feed(&[FLAG, 1, 1, 0xdc, 0xbd, FLAG, 1, 1, 0xdc, 0xbd], |p| {
            assert_eq!(p, &[1]);
            count += 1;
        });
        assert_eq!(count, 2);
        assert_eq!(decode(&[FLAG, 1, ESCAPE, 0]), Err(DecodeError::BadEscape));
        assert_eq!(decode(&[FLAG, 1, 1, ESCAPE]), Err(DecodeError::BadEscape));
        assert_eq!(
            decode(&[FLAG, 1, FLAG, 0]),
            Err(DecodeError::UnexpectedFlag)
        );
        let mut short = [0; 5];
        assert!(matches!(
            encode_into(&[FLAG], &mut short),
            Err(EncodeError::BufferTooSmall { need: 6, .. })
        ));
        assert_eq!(short, [0; 5]);
    }
}
