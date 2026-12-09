//! Codec for the Eight Sleep adjustable **Base** over BLE / GATT.
//!
//! The hub is the GATT client: it writes 20-byte frames to the Base's
//! characteristic `0000ffe1` (ATT handle `0x000a`, BlueZ path
//! `…/service0008/char0009`) and the Base answers with notifications of the
//! same shape on the same handle.
//!
//! ```text
//! ff ff ff ff 01 00  TT  14  <10-byte payload>  SS SS
//! └──── header ────┘ kind fix └── payload ────┘ sum, u16 LE
//! ```
//!
//! The last two bytes are the sum of the 18 bytes before them, little-endian.
//! Most frames sum to `0x04xx`, which is why the last byte looked like a fixed
//! `0x04` terminator in the first capture; head moves past about 30 sum to
//! `0x05xx`.
//!
//! What each frame does, from captures of the Eight Sleep app on 2026-12-08
//! and 2026-12-09, and a move the hub sent itself on 2026-12-09:
//!
//! | Frame | Direction | Meaning |
//! |---|---|---|
//! | `22 a0` | hub → Base | status poll, every second while moving, every 10 s idle |
//! | `19 a0` / `19 b0` | hub → Base | keepalive (`b0` around moves) |
//! | `23 0f <axis>` | hub → Base | sent before a move of `axis` |
//! | `21 <speed> <axis> <target u16 LE>` | hub → Base | move `axis` to `target` |
//! | `22 <flags> <feet> <head> <feet> <head> <flags>` | Base → hub | position report, u16 LE each |
//!
//! Axis `06` is the head, `05` the feet. The app always sends both axes for a
//! move, the other one usually to its current target or 0.

#![no_std]

/// Total length of an encoded Base frame, in bytes.
pub const FRAME_LEN: usize = 20;

/// Length of the kind-specific payload, in bytes.
pub const PAYLOAD_LEN: usize = 10;

/// The fixed 6-byte header every frame starts with.
pub const HEADER: [u8; 6] = [0xff, 0xff, 0xff, 0xff, 0x01, 0x00];

/// The fixed separator byte that follows the kind byte.
pub const SEPARATOR: u8 = 0x14;

/// The speed byte the Eight Sleep app sends most often (`0x32`). It sent
/// `0x28` to `0x3e`; what the byte changes is not known yet.
pub const DEFAULT_SPEED: u8 = 0x32;

/// A frame: kind byte and payload. Header, separator and sum are fixed or derived.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame {
    /// The kind byte (`TT`).
    pub kind: u8,
    /// The 10 payload bytes.
    pub payload: [u8; PAYLOAD_LEN],
}

/// Why a 20-byte value is not a Base frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError {
    /// The value was not [`FRAME_LEN`] bytes.
    Length {
        /// The length found.
        got: usize,
    },
    /// The first six bytes were not [`HEADER`].
    BadHeader,
    /// The byte after the kind was not [`SEPARATOR`].
    BadSeparator {
        /// The byte found where `0x14` was expected.
        got: u8,
    },
    /// The trailing sum did not match.
    BadChecksum {
        /// The sum carried in the frame.
        got: u16,
        /// The sum of the preceding bytes.
        want: u16,
    },
}

/// The sum of `bytes`, as carried in the last two bytes of a frame.
#[must_use]
pub fn checksum(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0u16, |sum, &b| sum.wrapping_add(u16::from(b)))
}

/// A motor axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    Head,
    Feet,
}

impl Axis {
    /// The axis byte on the wire.
    #[must_use]
    pub const fn byte(self) -> u8 {
        match self {
            Axis::Head => 0x06,
            Axis::Feet => 0x05,
        }
    }

    /// The axis for a wire byte.
    #[must_use]
    pub const fn from_byte(b: u8) -> Option<Axis> {
        match b {
            0x06 => Some(Axis::Head),
            0x05 => Some(Axis::Feet),
            _ => None,
        }
    }
}

/// A position report from the Base (`22` from the Base), raw motor units.
/// Each axis is reported twice; the two copies differ by a few units while
/// moving (perhaps two actuators) and agree once stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    /// First payload byte. `00` idle; `22`, `44`, `55`, `66`, `88`, `99`,
    /// `aa` seen while moving. Not decoded.
    pub flags: u8,
    pub feet: u16,
    pub head: u16,
    pub feet_2: u16,
    pub head_2: u16,
}

impl Frame {
    /// Build a frame from a raw kind byte and payload.
    #[must_use]
    pub const fn new(kind: u8, payload: [u8; PAYLOAD_LEN]) -> Self {
        Self { kind, payload }
    }

    const fn short(kind: u8, a: u8, b: u8) -> Self {
        let mut payload = [0u8; PAYLOAD_LEN];
        payload[0] = a;
        payload[1] = b;
        Self { kind, payload }
    }

    /// Status poll (`22 a0`).
    #[must_use]
    pub const fn poll() -> Self {
        Self::short(0x22, 0xa0, 0)
    }

    /// Keepalive sent around moves (`19 b0`).
    #[must_use]
    pub const fn keepalive() -> Self {
        Self::short(0x19, 0xb0, 0)
    }

    /// Sent before moving `axis` (`23 0f <axis>`).
    #[must_use]
    pub const fn prepare(axis: Axis) -> Self {
        Self::short(0x23, 0x0f, axis.byte())
    }

    /// Move `axis` to `target`, raw motor units (0 is flat).
    #[must_use]
    pub const fn move_to(axis: Axis, target: u16, speed: u8) -> Self {
        let t = target.to_le_bytes();
        let mut payload = [0u8; PAYLOAD_LEN];
        payload[0] = speed;
        payload[1] = axis.byte();
        payload[2] = t[0];
        payload[3] = t[1];
        Self { kind: 0x21, payload }
    }

    /// For a move frame: the axis and target.
    #[must_use]
    pub const fn as_move(&self) -> Option<(Axis, u16)> {
        if self.kind != 0x21 {
            return None;
        }
        match Axis::from_byte(self.payload[1]) {
            Some(axis) => Some((axis, u16::from_le_bytes([self.payload[2], self.payload[3]]))),
            None => None,
        }
    }

    /// For a `22` frame from the Base: the positions. A poll from the hub
    /// (`22 a0` and zeros) also parses; tell them apart by direction.
    #[must_use]
    pub const fn as_position(&self) -> Option<Position> {
        if self.kind != 0x22 {
            return None;
        }
        let p = &self.payload;
        Some(Position {
            flags: p[0],
            feet: u16::from_le_bytes([p[1], p[2]]),
            head: u16::from_le_bytes([p[3], p[4]]),
            feet_2: u16::from_le_bytes([p[5], p[6]]),
            head_2: u16::from_le_bytes([p[7], p[8]]),
        })
    }

    /// Serialize this frame to its 20-byte on-wire form.
    #[must_use]
    pub fn encode(&self) -> [u8; FRAME_LEN] {
        let mut out = [0u8; FRAME_LEN];
        out[0..6].copy_from_slice(&HEADER);
        out[6] = self.kind;
        out[7] = SEPARATOR;
        out[8..8 + PAYLOAD_LEN].copy_from_slice(&self.payload);
        let sum = checksum(&out[0..FRAME_LEN - 2]).to_le_bytes();
        out[FRAME_LEN - 2] = sum[0];
        out[FRAME_LEN - 1] = sum[1];
        out
    }

    /// Parse and validate a 20-byte frame.
    ///
    /// # Errors
    /// Returns a [`DecodeError`] if the length, header, separator or sum is wrong.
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
        let want = checksum(&bytes[0..FRAME_LEN - 2]);
        let got = u16::from_le_bytes([bytes[FRAME_LEN - 2], bytes[FRAME_LEN - 1]]);
        if got != want {
            return Err(DecodeError::BadChecksum { got, want });
        }
        let mut payload = [0u8; PAYLOAD_LEN];
        payload.copy_from_slice(&bytes[8..8 + PAYLOAD_LEN]);
        Ok(Self { kind: bytes[6], payload })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frames captured from real hardware (2026-12-08 and 2026-12-09).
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
        // Sums past 0x04ff: the last byte is 05, not a terminator.
        "ffffffff010021143c069a040000000000001205",
        "ffffffff010021143606c1020000000000003105",
        "ffffffff01002214660000480000004800002905",
    ];

    fn unhex(s: &str) -> [u8; FRAME_LEN] {
        let mut out = [0u8; FRAME_LEN];
        for (i, byte) in out.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap();
        }
        out
    }

    #[test]
    fn round_trips_every_captured_frame() {
        for s in CAPTURED {
            let raw = unhex(s);
            let f = Frame::decode(&raw).unwrap_or_else(|e| panic!("decode {s}: {e:?}"));
            assert_eq!(f.encode(), raw, "re-encode mismatch for {s}");
        }
    }

    #[test]
    fn builds_the_frames_that_moved_the_base() {
        // Sent by the hub on 2026-12-09: the head rose to 277 and came back.
        assert_eq!(Frame::prepare(Axis::Head).encode(), unhex("ffffffff010023140f0600000000000000004904"));
        assert_eq!(Frame::keepalive().encode(), unhex("ffffffff01001914b0000000000000000000da04"));
        assert_eq!(Frame::poll().encode(), unhex("ffffffff01002214a0000000000000000000d304"));
        assert_eq!(
            Frame::move_to(Axis::Feet, 0, DEFAULT_SPEED).encode(),
            unhex("ffffffff01002114320500000000000000006904")
        );
        let up = Frame::move_to(Axis::Head, 277, DEFAULT_SPEED);
        assert_eq!(up.encode(), unhex("ffffffff01002114320615010000000000008004"));
        assert_eq!(up.as_move(), Some((Axis::Head, 277)));
    }

    #[test]
    fn reads_positions() {
        let f = Frame::decode(&unhex("ffffffff0100221466000015010000150100c504")).unwrap();
        assert_eq!(
            f.as_position(),
            Some(Position { flags: 0x66, feet: 0, head: 277, feet_2: 0, head_2: 277 })
        );
        assert_eq!(f.as_move(), None);
    }

    #[test]
    fn rejects_bad_frames() {
        let good = unhex("ffffffff01002214a0000000000000000000d304");
        let mut raw = good;
        raw[FRAME_LEN - 2] ^= 0xff;
        assert!(matches!(Frame::decode(&raw), Err(DecodeError::BadChecksum { .. })));
        let mut raw = good;
        raw[0] = 0;
        assert_eq!(Frame::decode(&raw), Err(DecodeError::BadHeader));
        let mut raw = good;
        raw[7] = 0;
        assert_eq!(Frame::decode(&raw), Err(DecodeError::BadSeparator { got: 0 }));
        assert_eq!(Frame::decode(&good[..19]), Err(DecodeError::Length { got: 19 }));
    }
}
