//! Pod 4 UART messages. Feed one [Decoder] per port and direction.
//! Parse its payloads with [Command::parse], [Thermal::parse] or [Sensor::parse].
//! Unknown layouts stay available as the complete original payload.

#![no_std]

pub use stm32_frame::{Decoder, EncodeError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Side {
    Left = 0,
    Right = 1,
}

fn side(byte: u8) -> Option<Side> {
    match byte {
        0 => Some(Side::Left),
        1 => Some(Side::Right),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SideSetting {
    pub side: Side,
    pub on: bool,
    pub target_centi_c: u16,
}

impl SideSetting {
    fn parse(bytes: &[u8]) -> Option<Self> {
        let &[id, on @ 0..=1, hi, lo] = bytes else {
            return None;
        };
        Some(Self {
            side: side(id)?,
            on: on == 1,
            target_centi_c: u16::from_be_bytes([hi, lo]),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gains {
    pub left: u16,
    pub right: u16,
}

impl Gains {
    fn parse(bytes: &[u8]) -> Self {
        Self {
            left: word(bytes),
            right: word(&bytes[2..]),
        }
    }
}

/// Host requests. Only these known opcodes can be encoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Ping,
    JumpToFirmware,
    SetSide(SideSetting),
    Prime {
        mask: u8,
    },
    TemperatureProbe,
    SetGains(Gains),
    Vibrate {
        side: Side,
        intensity: u8,
        pattern: u8,
    },
}

impl Command {
    /// Parse a host payload from either UART.
    pub fn parse(payload: &[u8]) -> Option<Self> {
        match *payload {
            [1] => Some(Self::Ping),
            [0x10] => Some(Self::JumpToFirmware),
            [0x40, ref fields @ ..] => Some(Self::SetSide(SideSetting::parse(fields)?)),
            [0x52, 0, mask] => Some(Self::Prime { mask }),
            [0x2f, 0xff] => Some(Self::TemperatureProbe),
            [0x2b, _, _, _, _] => Some(Self::SetGains(Gains::parse(&payload[1..]))),
            [0x2c, id, intensity, 0, 0, 0, 0, pattern] => Some(Self::Vibrate {
                side: side(id)?,
                intensity,
                pattern,
            }),
            _ => None,
        }
    }

    /// Encode a complete wire frame, including escapes and CRC.
    pub fn encode_into(self, out: &mut [u8]) -> Result<&[u8], EncodeError> {
        use stm32_frame::encode_into;
        match self {
            Self::Ping => encode_into(&[1], out),
            Self::JumpToFirmware => encode_into(&[0x10], out),
            Self::SetSide(setting) => {
                let [hi, lo] = setting.target_centi_c.to_be_bytes();
                encode_into(&[0x40, setting.side as u8, setting.on as u8, hi, lo], out)
            }
            Self::Prime { mask } => encode_into(&[0x52, 0, mask], out),
            Self::TemperatureProbe => encode_into(&[0x2f, 0xff], out),
            Self::SetGains(gains) => {
                let [a, b] = gains.left.to_be_bytes();
                let [c, d] = gains.right.to_be_bytes();
                encode_into(&[0x2b, a, b, c, d], out)
            }
            Self::Vibrate {
                side,
                intensity,
                pattern,
            } => encode_into(&[0x2c, side as u8, intensity, 0, 0, 0, 0, pattern], out),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pong {
    Firmware,
    Bootloader,
    Other(u8),
}

impl From<u8> for Pong {
    fn from(value: u8) -> Self {
        match value {
            0x46 => Self::Firmware,
            0x42 => Self::Bootloader,
            other => Self::Other(other),
        }
    }
}

// Callers match the complete layout or a minimum length before field access.
fn word(bytes: &[u8]) -> u16 {
    u16::from_be_bytes([bytes[0], bytes[1]])
}

fn float(bytes: &[u8]) -> f32 {
    f32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

/// All pairs are in left, right order unless indexed by sensor number.
#[derive(Debug, PartialEq)]
pub enum Thermal<'a> {
    Pong(Pong),
    SetSideEcho(SideSetting),
    PrimeAck,
    WaterTemperatures {
        centi_c: [u16; 4],
    },
    WaterLevel {
        side: Side,
        header: [u8; 2],
        raw: f32,
        tail: &'a [u8],
    },
    Targets {
        header: [u8; 5],
        celsius: [f32; 2],
        tail: &'a [u8],
    },
    Pumps {
        rpm: [u16; 2],
        unknown: &'a [u8],
        tec_amps: [f32; 2],
        flow_c: [f32; 2],
        top_fan_rpm: u16,
        tail: &'a [u8],
    },
    Condensation {
        temperature_c: f32,
        humidity: f32,
        dew_point_c: f32,
        tail: &'a [u8],
    },
    Log(&'a [u8]),
    Unknown(&'a [u8]),
}

impl<'a> Thermal<'a> {
    pub fn parse(payload: &'a [u8]) -> Self {
        match payload {
            [0x81, 0, mode] => Self::Pong((*mode).into()),
            [0xc0, 0, fields @ ..] => {
                SideSetting::parse(fields).map_or(Self::Unknown(payload), Self::SetSideEcho)
            }
            [0xd2, 0] => Self::PrimeAck,
            [0x41, 1, data @ ..] if data.len() == 8 => Self::WaterTemperatures {
                centi_c: core::array::from_fn(|i| word(&data[i * 2..])),
            },
            [0x53, id, a, b, data @ ..] if data.len() >= 4 => {
                let Some(side) = side(*id) else {
                    return Self::Unknown(payload);
                };
                Self::WaterLevel {
                    side,
                    header: [*a, *b],
                    raw: float(data),
                    tail: &data[4..],
                }
            }
            [0x54, a, b, c, d, e, data @ ..] if data.len() >= 8 => Self::Targets {
                header: [*a, *b, *c, *d, *e],
                celsius: [float(data), float(&data[4..])],
                tail: &data[8..],
            },
            [0x55, 1, 1, 1, 1, 1, data @ ..] if data.len() >= 38 => Self::Pumps {
                rpm: [word(data), word(&data[2..])],
                unknown: &data[4..20],
                tec_amps: [float(&data[20..]), float(&data[24..])],
                flow_c: [float(&data[28..]), float(&data[32..])],
                top_fan_rpm: word(&data[36..]),
                tail: &data[38..],
            },
            [0x56, 2, data @ ..] if data.len() >= 12 => Self::Condensation {
                temperature_c: float(data),
                humidity: float(&data[4..]),
                dew_point_c: float(&data[8..]),
                tail: &data[12..],
            },
            [7, len, text @ ..] if *len as usize == text.len() => Self::Log(text),
            _ => Self::Unknown(payload),
        }
    }
}

/// Sensor data variants borrow the bytes after the opcode or parsed header.
#[derive(Debug, PartialEq)]
pub enum Sensor<'a> {
    Pong(Pong),
    GainsAck(Gains),
    VibrationAck(&'a [u8]),
    Data33(&'a [u8]),
    Piezo {
        tag: u8,
        rate_hz: u32,
        timestamp: u32,
        unknown: &'a [u8],
        gains: Gains,
        samples: &'a [u8],
    },
    Presence(&'a [u8]),
    TemperatureReport(&'a [u8]),
    Log(&'a [u8]),
    Unknown(&'a [u8]),
}

impl<'a> Sensor<'a> {
    pub fn parse(payload: &'a [u8]) -> Self {
        match payload {
            [0x81, 0, mode] => Self::Pong((*mode).into()),
            [0xab, 0, data @ ..] if data.len() == 4 => Self::GainsAck(Gains::parse(data)),
            [0xac, data @ ..] if data.len() == 9 => Self::VibrationAck(data),
            [0x33, data @ ..] if data.len() == 26 => Self::Data33(data),
            [0x34, tag, a, b, c, d, e, f, g, h, data @ ..] if data.len() == 206 => Self::Piezo {
                tag: *tag,
                rate_hz: u32::from_be_bytes([*a, *b, *c, *d]),
                timestamp: u32::from_be_bytes([*e, *f, *g, *h]),
                unknown: &data[..2],
                gains: Gains::parse(&data[2..6]),
                samples: &data[6..],
            },
            [0x35, data @ ..] if data.len() == 175 => Self::Presence(data),
            [0xaf, data @ ..] if data.len() == 34 => Self::TemperatureReport(data),
            [7, len, text @ ..] if *len as usize == text.len() => Self::Log(text),
            _ => Self::Unknown(payload),
        }
    }
}
