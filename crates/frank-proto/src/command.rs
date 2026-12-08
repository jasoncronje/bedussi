//! Typed commands, one per number in the protocol.
//!
//! The command table comes from free-sleep's `frankenCommands`. Commands
//! free-sleep never sends have unknown arguments, so they carry the raw
//! argument bytes. [`Request`] stays the lossless wire form: a capture that
//! doesn't fit the typed view still decodes as a `Request`.

use std::fmt;

use crate::framing::Request;
use crate::level::{Level, Side};
use crate::payload::{AlarmPayload, PayloadError, Settings};

/// The argument free-sleep sends when a command takes none: the string `empty`.
pub const EMPTY_ARG: &[u8] = b"empty";

/// Every command number the protocol is known to define.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CommandId {
    Hello = 0,
    SetTemp = 1,
    SetAlarm = 2,
    Reset = 3,
    ForceReset = 4,
    AlarmLeft = 5,
    AlarmRight = 6,
    Format = 7,
    SetSettings = 8,
    LeftTempDuration = 9,
    RightTempDuration = 10,
    TempLevelLeft = 11,
    TempLevelRight = 12,
    Prime = 13,
    DeviceStatus = 14,
    AlarmClear = 16,
    AlarmSolo = 17,
    StopPrime = 18,
}

impl CommandId {
    pub const ALL: [CommandId; 18] = [
        CommandId::Hello,
        CommandId::SetTemp,
        CommandId::SetAlarm,
        CommandId::Reset,
        CommandId::ForceReset,
        CommandId::AlarmLeft,
        CommandId::AlarmRight,
        CommandId::Format,
        CommandId::SetSettings,
        CommandId::LeftTempDuration,
        CommandId::RightTempDuration,
        CommandId::TempLevelLeft,
        CommandId::TempLevelRight,
        CommandId::Prime,
        CommandId::DeviceStatus,
        CommandId::AlarmClear,
        CommandId::AlarmSolo,
        CommandId::StopPrime,
    ];

    pub fn number(self) -> u32 {
        self as u32
    }

    /// `None` for numbers the protocol isn't known to define (15, 19 and up).
    pub fn from_number(n: u32) -> Option<CommandId> {
        CommandId::ALL.into_iter().find(|c| c.number() == n)
    }

    /// The name free-sleep uses.
    pub fn name(self) -> &'static str {
        match self {
            CommandId::Hello => "HELLO",
            CommandId::SetTemp => "SET_TEMP",
            CommandId::SetAlarm => "SET_ALARM",
            CommandId::Reset => "RESET",
            CommandId::ForceReset => "FORCE_RESET",
            CommandId::AlarmLeft => "ALARM_LEFT",
            CommandId::AlarmRight => "ALARM_RIGHT",
            CommandId::Format => "FORMAT",
            CommandId::SetSettings => "SET_SETTINGS",
            CommandId::LeftTempDuration => "LEFT_TEMP_DURATION",
            CommandId::RightTempDuration => "RIGHT_TEMP_DURATION",
            CommandId::TempLevelLeft => "TEMP_LEVEL_LEFT",
            CommandId::TempLevelRight => "TEMP_LEVEL_RIGHT",
            CommandId::Prime => "PRIME",
            CommandId::DeviceStatus => "DEVICE_STATUS",
            CommandId::AlarmClear => "ALARM_CLEAR",
            CommandId::AlarmSolo => "ALARM_SOLO",
            CommandId::StopPrime => "STOP_PRIME",
        }
    }
}

impl fmt::Display for CommandId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// A command, with its argument typed where the argument is known.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Number 0. Argument unverified; free-sleep never sends it. [`Command::hello`]
    /// uses `empty`, free-sleep's default for every command.
    Hello { arg: Option<Vec<u8>> },
    /// Number 1. Defined in free-sleep, never sent. Argument unverified.
    SetTemp { arg: Option<Vec<u8>> },
    /// Number 2. Defined in free-sleep, never sent. Argument unverified.
    SetAlarm { arg: Option<Vec<u8>> },
    /// Number 3. Commented out in free-sleep. Argument and effect unverified.
    Reset { arg: Option<Vec<u8>> },
    /// Number 4. Commented out in free-sleep. Argument and effect unverified.
    ForceReset { arg: Option<Vec<u8>> },
    /// Numbers 5 (left) and 6 (right): start an alarm. Argument is hex CBOR.
    Alarm { side: Side, payload: AlarmPayload },
    /// Number 7. Commented out in free-sleep. Argument and effect unverified.
    /// Possibly destructive; never send it to real hardware untested.
    Format { arg: Option<Vec<u8>> },
    /// Number 8. Argument is hex CBOR of the (possibly partial) settings map.
    SetSettings(Settings),
    /// Numbers 9 (left) and 10 (right). Seconds the side stays on; 0 turns it off.
    TempDuration { side: Side, seconds: u32 },
    /// Numbers 11 (left) and 12 (right). Target level as a decimal string.
    TempLevel { side: Side, level: Level },
    /// Number 13. Start priming. Argument `empty`.
    Prime,
    /// Number 14. Read status. No argument: the frame is `14\n\n`.
    DeviceStatus,
    /// Number 16. Stop a running alarm. Argument `empty`. It names no side; whether
    /// it stops both sides' alarms is unverified.
    AlarmClear,
    /// Number 17. Commented out in free-sleep. Argument and effect unverified.
    AlarmSolo { arg: Option<Vec<u8>> },
    /// Number 18. Commented out in free-sleep. Argument unverified.
    /// [`Command::stop_prime`] uses `empty`.
    StopPrime { arg: Option<Vec<u8>> },
    /// A number with no known meaning (15, or 19 and up).
    Unknown(Request),
}

fn empty() -> Option<Vec<u8>> {
    Some(EMPTY_ARG.to_vec())
}

impl Command {
    pub fn hello() -> Command {
        Command::Hello { arg: empty() }
    }

    pub fn stop_prime() -> Command {
        Command::StopPrime { arg: empty() }
    }

    /// Turns a side on for free-sleep's default 12 hours.
    pub fn turn_on(side: Side) -> Command {
        Command::TempDuration {
            side,
            seconds: crate::level::DURATION_ON_SECONDS,
        }
    }

    pub fn turn_off(side: Side) -> Command {
        Command::TempDuration {
            side,
            seconds: crate::level::DURATION_OFF_SECONDS,
        }
    }

    /// The command number, or `None` for [`Command::Unknown`].
    pub fn id(&self) -> Option<CommandId> {
        Some(match self {
            Command::Hello { .. } => CommandId::Hello,
            Command::SetTemp { .. } => CommandId::SetTemp,
            Command::SetAlarm { .. } => CommandId::SetAlarm,
            Command::Reset { .. } => CommandId::Reset,
            Command::ForceReset { .. } => CommandId::ForceReset,
            Command::Alarm {
                side: Side::Left, ..
            } => CommandId::AlarmLeft,
            Command::Alarm {
                side: Side::Right, ..
            } => CommandId::AlarmRight,
            Command::Format { .. } => CommandId::Format,
            Command::SetSettings(_) => CommandId::SetSettings,
            Command::TempDuration {
                side: Side::Left, ..
            } => CommandId::LeftTempDuration,
            Command::TempDuration {
                side: Side::Right, ..
            } => CommandId::RightTempDuration,
            Command::TempLevel {
                side: Side::Left, ..
            } => CommandId::TempLevelLeft,
            Command::TempLevel {
                side: Side::Right, ..
            } => CommandId::TempLevelRight,
            Command::Prime => CommandId::Prime,
            Command::DeviceStatus => CommandId::DeviceStatus,
            Command::AlarmClear => CommandId::AlarmClear,
            Command::AlarmSolo { .. } => CommandId::AlarmSolo,
            Command::StopPrime { .. } => CommandId::StopPrime,
            Command::Unknown(_) => return None,
        })
    }

    pub fn number(&self) -> u32 {
        match self {
            Command::Unknown(r) => r.number,
            other => other.id().map_or(0, CommandId::number),
        }
    }

    /// The wire form.
    pub fn to_request(&self) -> Request {
        let number = self.number();
        let arg = match self {
            Command::Hello { arg }
            | Command::SetTemp { arg }
            | Command::SetAlarm { arg }
            | Command::Reset { arg }
            | Command::ForceReset { arg }
            | Command::Format { arg }
            | Command::AlarmSolo { arg }
            | Command::StopPrime { arg } => arg.clone(),
            Command::Alarm { payload, .. } => Some(payload.to_hex().into_bytes()),
            Command::SetSettings(s) => Some(s.to_hex().into_bytes()),
            Command::TempDuration { seconds, .. } => Some(seconds.to_string().into_bytes()),
            Command::TempLevel { level, .. } => Some(level.to_arg().into_bytes()),
            Command::Prime | Command::AlarmClear => empty(),
            Command::DeviceStatus => None,
            Command::Unknown(r) => return r.clone(),
        };
        Request { number, arg }
    }

    /// The typed view of a request. Unknown numbers give
    /// [`Command::Unknown`]; known numbers with an argument that doesn't fit
    /// give an error, and the caller still has the `Request`.
    pub fn from_request(request: &Request) -> Result<Command, CommandError> {
        let Some(id) = CommandId::from_number(request.number) else {
            return Ok(Command::Unknown(request.clone()));
        };
        let arg = request.arg.clone();
        let raw = || arg.clone();
        let required = || {
            request
                .arg
                .as_deref()
                .ok_or(CommandError::MissingArgument(id))
        };
        let expect_empty = |cmd: Command| match request.arg.as_deref() {
            Some(EMPTY_ARG) => Ok(cmd),
            other => Err(CommandError::BadArgument {
                id,
                arg: other.map(<[u8]>::to_vec),
                reason: "expected `empty`".into(),
            }),
        };
        let bad = |reason: String| CommandError::BadArgument {
            id,
            arg: request.arg.clone(),
            reason,
        };
        Ok(match id {
            CommandId::Hello => Command::Hello { arg: raw() },
            CommandId::SetTemp => Command::SetTemp { arg: raw() },
            CommandId::SetAlarm => Command::SetAlarm { arg: raw() },
            CommandId::Reset => Command::Reset { arg: raw() },
            CommandId::ForceReset => Command::ForceReset { arg: raw() },
            CommandId::Format => Command::Format { arg: raw() },
            CommandId::AlarmSolo => Command::AlarmSolo { arg: raw() },
            CommandId::StopPrime => Command::StopPrime { arg: raw() },
            CommandId::AlarmLeft | CommandId::AlarmRight => Command::Alarm {
                side: if id == CommandId::AlarmLeft {
                    Side::Left
                } else {
                    Side::Right
                },
                payload: AlarmPayload::from_hex(required()?)
                    .map_err(|e| CommandError::Payload(id, e))?,
            },
            CommandId::SetSettings => Command::SetSettings(
                Settings::from_hex(required()?).map_err(|e| CommandError::Payload(id, e))?,
            ),
            CommandId::LeftTempDuration | CommandId::RightTempDuration => {
                let text = required()?;
                if text.is_empty() || !text.iter().all(u8::is_ascii_digit) {
                    return Err(bad("expected whole seconds".into()));
                }
                let seconds = std::str::from_utf8(text)
                    .ok()
                    .and_then(|s| s.parse().ok())
                    .ok_or_else(|| bad("seconds out of range".into()))?;
                Command::TempDuration {
                    side: if id == CommandId::LeftTempDuration {
                        Side::Left
                    } else {
                        Side::Right
                    },
                    seconds,
                }
            }
            CommandId::TempLevelLeft | CommandId::TempLevelRight => {
                let text = required()?;
                let n: i32 = std::str::from_utf8(text)
                    .ok()
                    .filter(|s| {
                        let digits = s.strip_prefix('-').unwrap_or(s);
                        !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
                    })
                    .and_then(|s| s.parse().ok())
                    .ok_or_else(|| bad("expected an integer".into()))?;
                Command::TempLevel {
                    side: if id == CommandId::TempLevelLeft {
                        Side::Left
                    } else {
                        Side::Right
                    },
                    level: Level::new(n).ok_or_else(|| bad("level outside -100..=100".into()))?,
                }
            }
            CommandId::Prime => expect_empty(Command::Prime)?,
            CommandId::AlarmClear => expect_empty(Command::AlarmClear)?,
            CommandId::DeviceStatus => match request.arg {
                None => Command::DeviceStatus,
                Some(_) => return Err(bad("DEVICE_STATUS takes no argument".into())),
            },
        })
    }
}

impl fmt::Display for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let r = self.to_request();
        match self.id() {
            Some(id) => write!(f, "{id}")?,
            None => write!(f, "UNKNOWN({})", r.number)?,
        }
        match self {
            Command::Alarm { payload, .. } => write!(
                f,
                " intensity={} duration={}s pattern={} tt={}",
                payload.intensity,
                payload.duration_seconds,
                payload.pattern.as_str(),
                payload.trigger_time
            ),
            Command::SetSettings(s) => write!(f, " {s:?}"),
            Command::TempDuration { seconds, .. } => write!(f, " {seconds}s"),
            Command::TempLevel { level, .. } => {
                write!(f, " {level} ({:.1}°F)", level.fahrenheit())
            }
            _ => match r.arg_lossy() {
                Some(a) => write!(f, " {a:?}"),
                None => Ok(()),
            },
        }
    }
}

/// Why a request does not fit its command's typed argument.
#[derive(Debug, Clone, PartialEq)]
pub enum CommandError {
    MissingArgument(CommandId),
    BadArgument {
        id: CommandId,
        arg: Option<Vec<u8>>,
        reason: String,
    },
    Payload(CommandId, PayloadError),
}

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CommandError::MissingArgument(id) => write!(f, "{id} needs an argument"),
            CommandError::BadArgument { id, arg, reason } => write!(
                f,
                "{id} argument {:?}: {reason}",
                arg.as_deref().map(String::from_utf8_lossy)
            ),
            CommandError::Payload(id, e) => write!(f, "{id}: {e}"),
        }
    }
}

impl std::error::Error for CommandError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::payload::VibrationPattern;

    fn wire(c: &Command) -> Vec<u8> {
        c.to_request().encode().unwrap()
    }

    fn back(c: &Command) -> Command {
        Command::from_request(&c.to_request()).unwrap()
    }

    #[test]
    fn ids_and_names() {
        for id in CommandId::ALL {
            assert_eq!(CommandId::from_number(id.number()), Some(id));
        }
        assert_eq!(CommandId::from_number(15), None);
        assert_eq!(CommandId::from_number(19), None);
        assert_eq!(CommandId::DeviceStatus.number(), 14);
        assert_eq!(CommandId::AlarmClear.number(), 16);
        assert_eq!(CommandId::StopPrime.name(), "STOP_PRIME");
    }

    #[test]
    fn wire_forms_match_free_sleep() {
        assert_eq!(wire(&Command::DeviceStatus), b"14\n\n");
        assert_eq!(wire(&Command::Prime), b"13\nempty\n\n");
        assert_eq!(wire(&Command::AlarmClear), b"16\nempty\n\n");
        assert_eq!(wire(&Command::turn_on(Side::Left)), b"9\n43200\n\n");
        assert_eq!(wire(&Command::turn_off(Side::Right)), b"10\n0\n\n");
        assert_eq!(
            wire(&Command::TempLevel {
                side: Side::Left,
                level: Level::new(-30).unwrap()
            }),
            b"11\n-30\n\n"
        );
        assert_eq!(
            wire(&Command::TempLevel {
                side: Side::Right,
                level: Level::MAX
            }),
            b"12\n100\n\n"
        );
        assert_eq!(wire(&Command::hello()), b"0\nempty\n\n");
        assert_eq!(wire(&Command::stop_prime()), b"18\nempty\n\n");
        let settings = Settings {
            led_brightness: Some(60),
            ..Settings::default()
        };
        assert_eq!(
            wire(&Command::SetSettings(settings)),
            b"8\na1626c62183c\n\n"
        );
    }

    #[test]
    fn every_command_round_trips() {
        let alarm = AlarmPayload::new(50, 120, VibrationPattern::Double, 1_700_000_000);
        let commands = vec![
            Command::hello(),
            Command::Hello { arg: None },
            Command::SetTemp {
                arg: Some(b"x".to_vec()),
            },
            Command::SetAlarm { arg: None },
            Command::Reset { arg: empty() },
            Command::ForceReset { arg: empty() },
            Command::Alarm {
                side: Side::Left,
                payload: alarm.clone(),
            },
            Command::Alarm {
                side: Side::Right,
                payload: alarm,
            },
            Command::Format { arg: empty() },
            Command::SetSettings(Settings {
                gain_left: Some(3),
                gain_right: Some(4),
                ..Settings::default()
            }),
            Command::turn_on(Side::Left),
            Command::turn_off(Side::Right),
            Command::TempLevel {
                side: Side::Left,
                level: Level::MIN,
            },
            Command::TempLevel {
                side: Side::Right,
                level: Level::NEUTRAL,
            },
            Command::Prime,
            Command::DeviceStatus,
            Command::AlarmClear,
            Command::AlarmSolo { arg: empty() },
            Command::stop_prime(),
            Command::Unknown(Request::new(15, None)),
            Command::Unknown(Request::new(99, Some(b"abc".to_vec()))),
        ];
        let mut seen = std::collections::BTreeSet::new();
        for c in &commands {
            assert_eq!(&back(c), c, "{c}");
            let bytes = wire(c);
            let parsed = Request::parse(&bytes[..bytes.len() - 2]).unwrap();
            assert_eq!(parsed, c.to_request());
            if let Some(id) = c.id() {
                seen.insert(id);
            }
        }
        assert_eq!(seen.len(), CommandId::ALL.len(), "every number covered");
    }

    #[test]
    fn bad_arguments() {
        let parse = |n: u32, arg: Option<&[u8]>| {
            Command::from_request(&Request::new(n, arg.map(<[u8]>::to_vec)))
        };
        assert!(matches!(
            parse(9, None),
            Err(CommandError::MissingArgument(_))
        ));
        assert!(matches!(
            parse(9, Some(b"-1")),
            Err(CommandError::BadArgument { .. })
        ));
        assert!(matches!(
            parse(9, Some(b"1.5")),
            Err(CommandError::BadArgument { .. })
        ));
        assert!(matches!(
            parse(9, Some(b"99999999999")),
            Err(CommandError::BadArgument { .. })
        ));
        assert!(matches!(
            parse(11, Some(b"101")),
            Err(CommandError::BadArgument { .. })
        ));
        assert!(matches!(
            parse(11, Some(b"+5")),
            Err(CommandError::BadArgument { .. })
        ));
        assert!(matches!(
            parse(11, Some(b"-")),
            Err(CommandError::BadArgument { .. })
        ));
        assert!(matches!(
            parse(13, None),
            Err(CommandError::BadArgument { .. })
        ));
        assert!(matches!(
            parse(13, Some(b"go")),
            Err(CommandError::BadArgument { .. })
        ));
        assert!(matches!(
            parse(14, Some(b"empty")),
            Err(CommandError::BadArgument { .. })
        ));
        assert!(matches!(
            parse(5, Some(b"zz")),
            Err(CommandError::Payload(..))
        ));
        assert!(matches!(
            parse(8, None),
            Err(CommandError::MissingArgument(_))
        ));
        assert_eq!(
            parse(12, Some(b"-100")).unwrap(),
            Command::TempLevel {
                side: Side::Right,
                level: Level::MIN
            }
        );
    }

    #[test]
    fn display() {
        assert_eq!(
            Command::turn_on(Side::Left).to_string(),
            "LEFT_TEMP_DURATION 43200s"
        );
        assert_eq!(
            Command::TempLevel {
                side: Side::Right,
                level: Level::NEUTRAL
            }
            .to_string(),
            "TEMP_LEVEL_RIGHT 0 (82.5°F)"
        );
        assert_eq!(Command::Prime.to_string(), "PRIME \"empty\"");
        assert_eq!(
            Command::Unknown(Request::new(42, None)).to_string(),
            "UNKNOWN(42)"
        );
    }
}
