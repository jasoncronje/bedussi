//! Codec for the Eight Sleep adjustable **Base** over BLE / GATT.
//!
//! The app controls the Base by writing a fixed-shape 20-byte value to the
//! control characteristic (ATT handle `0x000a`). The Base reports position
//! back as a Handle Value Notification using the same frame on the same
//! characteristic. This crate builds and parses that frame and verifies its
//! checksum.
//!
//! Frame layout (20 bytes):
//!
//! ```text
//! ff ff ff ff 01 00  TT  14  <10-byte payload>  CS  04
//! └──── header ────┘ kind fix └── payload ────┘ sum  end
//! ```
//!
//! * `ff ff ff ff 01 00` — fixed header.
//! * `TT` — frame kind (`0x19`, `0x21`, `0x22`, `0x23` seen).
//! * `14` — fixed separator.
//! * 10-byte payload — kind-specific (motion axes for `0x21`).
//! * `CS` — checksum: the low byte of the sum of every preceding byte.
//! * `04` — terminator.
//!
//! The checksum and frame shape are verified against every frame captured on
//! real hardware (2026-12-08); see the tests. Payload *semantics* beyond the
//! motion axes are not yet fully decoded, so the typed accessors are marked
//! provisional and the raw payload is always exposed.

#![no_std]

/// Total length of an encoded Base frame, in bytes.
pub const FRAME_LEN: usize = 20;

/// Length of the kind-specific payload, in bytes.
pub const PAYLOAD_LEN: usize = 10;

/// The fixed 6-byte header every frame starts with.
pub const HEADER: [u8; 6] = [0xff, 0xff, 0xff, 0xff, 0x01, 0x00];

/// The fixed separator byte that follows the kind byte.
pub const SEPARATOR: u8 = 0x14;

/// The fixed terminator byte.
pub const TERMINATOR: u8 = 0x04;

/// Frame kinds observed on the wire.
///
/// `0x21` carries motion/position; `0x19`/`0x22`/`0x23` appear as status and
/// idle keepalive traffic. Any other value is still representable via
/// [`Frame::kind`] — this enum is a convenience, not an exhaustive contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    /// Status / keepalive variant seen at idle.
    Status19 = 0x19,
    /// Motion / position frame: payload carries the axis targets.
    Motion = 0x21,
    /// Status / keepalive variant seen at idle (high count).
    Status22 = 0x22,
    /// Status variant.
    Status23 = 0x23,
}

impl Kind {
    /// Map a raw kind byte to a known [`Kind`], if recognised.
    #[must_use]
    pub const fn from_byte(b: u8) -> Option<Self> {
        match b {
            0x19 => Some(Self::Status19),
            0x21 => Some(Self::Motion),
            0x22 => Some(Self::Status22),
            0x23 => Some(Self::Status23),
            _ => None,
        }
    }
}

/// A decoded Base control frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame {
    /// The frame kind byte (`TT`). See [`Kind`] for known values.
    pub kind: u8,
    /// The 10-byte kind-specific payload.
    pub payload: [u8; PAYLOAD_LEN],
}

/// Why a byte slice is not a valid Base frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError {
    /// The slice was not exactly [`FRAME_LEN`] bytes.
    Length {
        /// The length that was given.
        got: usize,
    },
    /// The fixed [`HEADER`] did not match.
    BadHeader,
    /// The fixed [`SEPARATOR`] byte (`0x14`) was wrong.
    BadSeparator {
        /// The byte found where `0x14` was expected.
        got: u8,
    },
    /// The fixed [`TERMINATOR`] byte (`0x04`) was wrong.
    BadTerminator {
        /// The byte found where `0x04` was expected.
        got: u8,
    },
    /// The checksum byte did not match the computed sum.
    BadChecksum {
        /// The checksum carried in the frame.
        got: u8,
        /// The checksum computed over the preceding bytes.
        want: u8,
    },
}

/// Compute the Base frame checksum: the low byte of the sum of `bytes`.
///
/// In a full frame this is taken over every byte before the checksum itself
/// (i.e. header through payload, indices `0..FRAME_LEN - 2`).
#[must_use]
pub fn checksum(bytes: &[u8]) -> u8 {
    let mut sum: u8 = 0;
    let mut i = 0;
    while i < bytes.len() {
        sum = sum.wrapping_add(bytes[i]);
        i += 1;
    }
    sum
}

impl Frame {
    /// Build a frame from a raw kind byte and payload.
    #[must_use]
    pub const fn new(kind: u8, payload: [u8; PAYLOAD_LEN]) -> Self {
        Self { kind, payload }
    }

    /// Serialize this frame to its 20-byte on-wire form, including checksum.
    #[must_use]
    pub fn encode(&self) -> [u8; FRAME_LEN] {
        let mut out = [0u8; FRAME_LEN];
        out[0..6].copy_from_slice(&HEADER);
        out[6] = self.kind;
        out[7] = SEPARATOR;
        out[8..8 + PAYLOAD_LEN].copy_from_slice(&self.payload);
        out[FRAME_LEN - 2] = checksum(&out[0..FRAME_LEN - 2]);
        out[FRAME_LEN - 1] = TERMINATOR;
        out
    }

    /// Parse and validate a 20-byte frame.
    ///
    /// # Errors
    /// Returns a [`DecodeError`] if the length, header, separator, terminator
    /// or checksum does not match.
    pub fn decode(bytes: &[u8]) -> Result<Self, DecodeError> {
        if bytes.len() != FRAME_LEN {
            return Err(DecodeError::Length { got: bytes.len() });
        }
        if bytes[0..6] != HEADER {
            return Err(DecodeError::BadHeader);
        }
        if bytes[7] != SEPARATOR {
            return Err(DecodeError::BadSeparator { got: bytes[7] });
        }
        if bytes[FRAME_LEN - 1] != TERMINATOR {
            return Err(DecodeError::BadTerminator {
                got: bytes[FRAME_LEN - 1],
            });
        }
        let want = checksum(&bytes[0..FRAME_LEN - 2]);
        let got = bytes[FRAME_LEN - 2];
        if got != want {
            return Err(DecodeError::BadChecksum { got, want });
        }
        let mut payload = [0u8; PAYLOAD_LEN];
        payload.copy_from_slice(&bytes[8..8 + PAYLOAD_LEN]);
        Ok(Self {
            kind: bytes[6],
            payload,
        })
    }

    /// The recognised [`Kind`] of this frame, if any.
    #[must_use]
    pub const fn kind(&self) -> Option<Kind> {
        Kind::from_byte(self.kind)
    }

    /// **Provisional.** For a motion (`0x21`) frame, the first payload field as
    /// a little-endian `u16`.
    ///
    /// Head-only moves changed this field. The raw-unit → degrees scale has not
    /// been captured yet, so this is the raw axis value, not an angle.
    #[must_use]
    pub const fn axis_a_raw(&self) -> u16 {
        u16::from_le_bytes([self.payload[0], self.payload[1]])
    }

    /// **Provisional.** For a motion (`0x21`) frame, the second payload field as
    /// a little-endian `u16`.
    ///
    /// Feet moves and the "Sleep" preset changed this field. Scale uncaptured;
    /// this is the raw axis value, not an angle.
    #[must_use]
    pub const fn axis_b_raw(&self) -> u16 {
        u16::from_le_bytes([self.payload[2], self.payload[3]])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every frame captured from real hardware on 2026-12-08 (base btsnoop).
    /// These are the exact 20-byte GATT values seen on handle 0x000a.
    const CAPTURED: &[&str] = &[
        "ffffffff01002214a0000000000000000000d304",
        "ffffffff01001914a0000000000000000000ca04",
        "ffffffff01001914000000000000001501004004",
        "ffffffff01002214000000150100001501005f04",
        "ffffffff01001914b0000000000000000000da04",
        "ffffffff0100221466000015010000150100c504",
        "ffffffff010021143c067105000000000000ea04",
        "ffffffff010021142e0500000000000000006504",
        "ffffffff01002214000b000b000b000b00005f04",
        "ffffffff0100191400000000000b000b00004004",
        "ffffffff010023140f0600000000000000004904",
        "ffffffff0100211446067105000000000000f404",
        "ffffffff0100211432067105000000000000e004",
        "ffffffff01002114320500000000000000006904",
        "ffffffff0100211430062e010000000000009704",
    ];

    fn unhex(s: &str) -> [u8; FRAME_LEN] {
        let mut out = [0u8; FRAME_LEN];
        let b = s.as_bytes();
        let mut i = 0;
        while i < FRAME_LEN {
            let hi = (b[i * 2] as char).to_digit(16).unwrap() as u8;
            let lo = (b[i * 2 + 1] as char).to_digit(16).unwrap() as u8;
            out[i] = (hi << 4) | lo;
            i += 1;
        }
        out
    }

    #[test]
    fn decodes_every_captured_frame() {
        for s in CAPTURED {
            let raw = unhex(s);
            Frame::decode(&raw).unwrap_or_else(|e| panic!("decode {s}: {e:?}"));
        }
    }

    #[test]
    fn round_trips_every_captured_frame() {
        for s in CAPTURED {
            let raw = unhex(s);
            let f = Frame::decode(&raw).unwrap();
            assert_eq!(f.encode(), raw, "re-encode mismatch for {s}");
        }
    }

    #[test]
    fn checksum_matches_captured() {
        for s in CAPTURED {
            let raw = unhex(s);
            assert_eq!(checksum(&raw[0..FRAME_LEN - 2]), raw[FRAME_LEN - 2]);
        }
    }

    #[test]
    fn motion_frames_are_kind_0x21() {
        let m = Frame::decode(&unhex("ffffffff010021143c067105000000000000ea04")).unwrap();
        assert_eq!(m.kind(), Some(Kind::Motion));
        assert_eq!(m.axis_a_raw(), 0x063c);
        assert_eq!(m.axis_b_raw(), 0x0571);
    }

    #[test]
    fn rejects_bad_checksum() {
        let mut raw = unhex("ffffffff01002214a0000000000000000000d304");
        raw[FRAME_LEN - 2] ^= 0xff;
        assert!(matches!(
            Frame::decode(&raw),
            Err(DecodeError::BadChecksum { .. })
        ));
    }

    #[test]
    fn rejects_bad_header_and_terminator() {
        let mut raw = unhex("ffffffff01002214a0000000000000000000d304");
        raw[0] = 0x00;
        assert_eq!(Frame::decode(&raw), Err(DecodeError::BadHeader));
        let mut raw = unhex("ffffffff01002214a0000000000000000000d304");
        raw[FRAME_LEN - 1] = 0x00;
        assert!(matches!(
            Frame::decode(&raw),
            Err(DecodeError::BadTerminator { got: 0x00 })
        ));
    }

    #[test]
    fn rejects_wrong_length() {
        assert!(matches!(
            Frame::decode(&[0u8; 10]),
            Err(DecodeError::Length { got: 10 })
        ));
    }
}
