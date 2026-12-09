//! Codec for the frame `frankenfirmware` exchanges with the Pod's STM32
//! microcontrollers over the `ttyS1`/`ttyS2` UARTs.
//!
//! Frame layout:
//!
//! ```text
//! 7e  LEN  <LEN-byte payload>  CRC_hi  CRC_lo
//! ```
//!
//! * `7e` — start-of-frame flag.
//! * `LEN` — payload length, one byte (so a payload is at most 255 bytes).
//! * payload — `LEN` bytes.
//! * CRC — **CRC-16/AUG-CCITT** over the payload only (not the flag or LEN),
//!   appended big-endian (high byte first).
//!
//! The CRC algorithm and byte order are verified against every frame captured
//! on real hardware (2026-12-08); see the tests.
//!
//! `frankenfirmware` owns these UARTs, so Bedussi does not normally drive the
//! STM32s directly — this codec is for decoding captures and understanding the
//! layer beneath the `dac.sock` API. It is zero-allocation and `no_std`:
//! [`decode`] borrows the payload out of the caller's slice and [`encode_into`]
//! writes into a caller-provided buffer.

#![no_std]

/// Start-of-frame flag byte.
pub const FLAG: u8 = 0x7e;

/// Largest frame on the wire: flag + len + 255-byte payload + 2-byte CRC.
pub const MAX_FRAME_LEN: usize = 1 + 1 + 255 + 2;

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
    /// The slice length did not equal `2 + LEN + 2` for the declared `LEN`.
    LengthMismatch {
        /// The `LEN` byte the frame declared.
        declared: usize,
        /// The actual slice length.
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
    /// The output buffer was smaller than `4 + payload.len()`.
    BufferTooSmall {
        /// The buffer length that was given.
        got: usize,
        /// The length that would have been needed.
        need: usize,
    },
}

/// Parse a frame and return a borrow of its payload.
///
/// # Errors
/// Returns a [`DecodeError`] if the flag, length or CRC is wrong.
pub fn decode(frame: &[u8]) -> Result<&[u8], DecodeError> {
    if frame.len() < 4 {
        return Err(DecodeError::TooShort);
    }
    if frame[0] != FLAG {
        return Err(DecodeError::BadFlag { got: frame[0] });
    }
    let declared = frame[1] as usize;
    if frame.len() != 2 + declared + 2 {
        return Err(DecodeError::LengthMismatch {
            declared,
            got: frame.len(),
        });
    }
    let payload = &frame[2..2 + declared];
    let got = u16::from_be_bytes([frame[2 + declared], frame[3 + declared]]);
    let want = crc16(payload);
    if got != want {
        return Err(DecodeError::BadCrc { got, want });
    }
    Ok(payload)
}

/// Encode `payload` as a full frame into `out`, returning the written slice.
///
/// # Errors
/// Returns an [`EncodeError`] if the payload exceeds 255 bytes or `out` is
/// smaller than `4 + payload.len()`.
pub fn encode_into<'a>(payload: &[u8], out: &'a mut [u8]) -> Result<&'a [u8], EncodeError> {
    if payload.len() > 255 {
        return Err(EncodeError::PayloadTooLong { got: payload.len() });
    }
    let need = 4 + payload.len();
    if out.len() < need {
        return Err(EncodeError::BufferTooSmall {
            got: out.len(),
            need,
        });
    }
    out[0] = FLAG;
    out[1] = payload.len() as u8;
    out[2..2 + payload.len()].copy_from_slice(payload);
    let crc = crc16(payload).to_be_bytes();
    out[2 + payload.len()] = crc[0];
    out[3 + payload.len()] = crc[1];
    Ok(&out[..need])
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
            let out = encode_into(payload, &mut buf).unwrap();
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
        assert_eq!(decode(frame).unwrap(), &[] as &[u8]);
    }
}
