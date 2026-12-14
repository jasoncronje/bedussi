//! A fake `frank` for tests. Enabled by the `fake` cargo feature.
//!
//! It plays `frank`'s side of `dac.sock`: connects to the socket, reads
//! requests, answers each with one frame, and keeps enough state that a
//! `DEVICE_STATUS` reply reflects earlier commands.
//!
//! **It is not a model of real `frank`.** Only the status format is
//! documented. Everything below marked *fake* is this crate's choice:
//!
//! - Replies to every command except `DEVICE_STATUS` are
//!   [`FakeState::ack_reply`] (default `ok`). Real replies are unverified.
//! - Levels jump to the target at once; there is no thermal model.
//! - Durations only count down when a test calls [`FakeFrank::advance`].
//! - `PRIME` sets `priming = true` until `STOP_PRIME` or
//!   [`FakeFrank::finish_priming`].
//! - `SET_SETTINGS` merges into the current settings.
//! - `ALARM_CLEAR` clears both sides' alarms. Alarms never fire on their own.
//! - Commands with unknown effects, unknown numbers and malformed requests
//!   change nothing and get the ack reply. All are logged.

use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};

use crate::command::{Command, CommandError};
use crate::framing::{FrameReader, Request, RequestError, write_response};
use crate::level::Side;
use crate::payload::{AlarmPayload, Settings};
use crate::status::{DeviceStatus, SideStatus, TapCounts};

/// One side of the fake.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FakeSide {
    pub target_level: i32,
    pub current_level: i32,
    pub seconds_remaining: u32,
    /// The last alarm sent to this side, until `ALARM_CLEAR`.
    pub alarm: Option<AlarmPayload>,
}

/// One frame the fake received, and what it made of it.
#[derive(Debug, Clone, PartialEq)]
pub enum Received {
    /// A request that parsed as a typed command.
    Command(Command),
    /// A known command number with an argument that didn't fit.
    Rejected(Request, CommandError),
    /// A frame that isn't a request at all.
    Unparsed(Vec<u8>, RequestError),
}

/// Everything the fake knows. Tests can read and change it at any time.
#[derive(Debug, Clone, PartialEq)]
pub struct FakeState {
    pub left: FakeSide,
    pub right: FakeSide,
    /// Fake default `00000-0000-I00-00000`: a Pod 4 cover by free-sleep's rule.
    pub sensor_label: String,
    pub water_level: bool,
    pub priming: bool,
    /// Fake default `{v: 1, gl: 0, gr: 0, lb: 50}`.
    pub settings: Settings,
    /// Tap counters to report. `None` leaves the key out of the reply.
    pub double_tap: Option<TapCounts>,
    pub triple_tap: Option<TapCounts>,
    pub quad_tap: Option<TapCounts>,
    pub dismiss_alarm: Option<TapCounts>,
    /// Extra `key = value` lines to add to every status reply.
    pub extra_status: Vec<(String, String)>,
    /// Reply body for every command except `DEVICE_STATUS`. Fake: real
    /// replies are unverified.
    pub ack_reply: Vec<u8>,
    /// When false, the fake reads requests but never replies, to test
    /// timeouts.
    pub respond: bool,
    /// Every frame received, in order.
    pub received: Vec<Received>,
}

impl Default for FakeState {
    fn default() -> Self {
        FakeState {
            left: FakeSide::default(),
            right: FakeSide::default(),
            sensor_label: "00000-0000-I00-00000".into(),
            water_level: true,
            priming: false,
            settings: Settings {
                version: Some(1),
                gain_left: Some(0),
                gain_right: Some(0),
                led_brightness: Some(50),
                extra: Vec::new(),
            },
            double_tap: None,
            triple_tap: None,
            quad_tap: None,
            dismiss_alarm: None,
            extra_status: Vec::new(),
            ack_reply: b"ok".to_vec(),
            respond: true,
            received: Vec::new(),
        }
    }
}

impl FakeState {
    pub fn side(&self, side: Side) -> &FakeSide {
        match side {
            Side::Left => &self.left,
            Side::Right => &self.right,
        }
    }

    pub fn side_mut(&mut self, side: Side) -> &mut FakeSide {
        match side {
            Side::Left => &mut self.left,
            Side::Right => &mut self.right,
        }
    }

    /// The status the fake would report now.
    pub fn status(&self) -> DeviceStatus {
        let side = |s: &FakeSide| SideStatus {
            target_level: Some(s.target_level),
            current_level: Some(s.current_level),
            seconds_remaining: Some(s.seconds_remaining),
        };
        DeviceStatus {
            left: side(&self.left),
            right: side(&self.right),
            sensor_label: Some(self.sensor_label.clone()),
            water_level: Some(self.water_level),
            priming: Some(self.priming),
            settings: Some(self.settings.clone()),
            double_tap: self.double_tap,
            triple_tap: self.triple_tap,
            quad_tap: self.quad_tap,
            dismiss_alarm: self.dismiss_alarm,
            extra: self.extra_status.clone(),
        }
    }

    /// Applies one request frame body and returns the reply body.
    pub fn handle(&mut self, body: &[u8]) -> Vec<u8> {
        let request = match Request::parse(body) {
            Ok(r) => r,
            Err(e) => {
                self.received.push(Received::Unparsed(body.to_vec(), e));
                return self.ack_reply.clone();
            }
        };
        let command = match Command::from_request(&request) {
            Ok(c) => c,
            Err(e) => {
                self.received.push(Received::Rejected(request, e));
                return self.ack_reply.clone();
            }
        };
        let reply = match &command {
            Command::DeviceStatus => self.status().to_body().into_bytes(),
            Command::TempDuration { side, seconds } => {
                self.side_mut(*side).seconds_remaining = *seconds;
                self.ack_reply.clone()
            }
            Command::TempLevel { side, level } => {
                let s = self.side_mut(*side);
                s.target_level = level.get();
                s.current_level = level.get();
                self.ack_reply.clone()
            }
            Command::Alarm { side, payload } => {
                self.side_mut(*side).alarm = Some(payload.clone());
                self.ack_reply.clone()
            }
            Command::AlarmClear => {
                self.left.alarm = None;
                self.right.alarm = None;
                self.ack_reply.clone()
            }
            Command::Prime => {
                self.priming = true;
                self.ack_reply.clone()
            }
            Command::StopPrime { .. } => {
                self.priming = false;
                self.ack_reply.clone()
            }
            Command::SetSettings(update) => {
                self.settings.merge(update);
                self.ack_reply.clone()
            }
            Command::Hello { .. }
            | Command::SetTemp { .. }
            | Command::SetAlarm { .. }
            | Command::Reset { .. }
            | Command::ForceReset { .. }
            | Command::Format { .. }
            | Command::AlarmSolo { .. }
            | Command::Unknown(_) => self.ack_reply.clone(),
        };
        self.received.push(Received::Command(command));
        reply
    }

    /// The typed commands received, in order.
    pub fn commands(&self) -> Vec<Command> {
        self.received
            .iter()
            .filter_map(|r| match r {
                Received::Command(c) => Some(c.clone()),
                _ => None,
            })
            .collect()
    }
}

/// A handle to a fake `frank`. Clones share one state.
#[derive(Debug, Clone, Default)]
pub struct FakeFrank {
    state: Arc<Mutex<FakeState>>,
}

impl FakeFrank {
    pub fn new() -> FakeFrank {
        FakeFrank::default()
    }

    pub fn with_state(state: FakeState) -> FakeFrank {
        FakeFrank {
            state: Arc::new(Mutex::new(state)),
        }
    }

    /// Locks the state. A panic in another holder doesn't poison it for tests.
    pub fn state(&self) -> MutexGuard<'_, FakeState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Counts both sides' durations down by `seconds`.
    pub fn advance(&self, seconds: u32) {
        let mut s = self.state();
        for side in Side::BOTH {
            let t = &mut s.side_mut(side).seconds_remaining;
            *t = t.saturating_sub(seconds);
        }
    }

    pub fn finish_priming(&self) {
        self.state().priming = false;
    }

    /// Serves one connection until the peer closes it.
    ///
    /// Ends with `Ok(())` on a clean close, and with an error on I/O failure
    /// or a close in the middle of a request.
    pub fn serve<S: Read + Write>(&self, stream: S) -> io::Result<()> {
        let mut reader = FrameReader::new(stream);
        while let Some(body) = reader.read_frame()? {
            let (reply, respond) = {
                let mut s = self.state();
                (s.handle(&body), s.respond)
            };
            if respond {
                write_response(reader.get_mut(), &reply)?;
            }
        }
        Ok(())
    }

    /// Connects to a listening socket, as real `frank` does, and serves the
    /// connection on a new thread.
    pub fn connect(&self, path: impl AsRef<Path>) -> io::Result<JoinHandle<io::Result<()>>> {
        let stream = UnixStream::connect(path)?;
        Ok(self.spawn(stream))
    }

    /// Serves an already-connected stream on a new thread.
    pub fn spawn(&self, stream: UnixStream) -> JoinHandle<io::Result<()>> {
        let fake = self.clone();
        thread::spawn(move || fake.serve(stream))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::FrankConnection;
    use crate::level::Level;
    use crate::payload::VibrationPattern;
    use std::os::unix::net::UnixListener;
    use std::time::Duration;

    fn pair() -> (
        FakeFrank,
        FrankConnection<UnixStream>,
        JoinHandle<io::Result<()>>,
    ) {
        let (hub, frank) = UnixStream::pair().unwrap();
        hub.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let fake = FakeFrank::new();
        let handle = fake.spawn(frank);
        (fake, FrankConnection::new(hub), handle)
    }

    #[test]
    fn status_reflects_commands() {
        let (fake, mut hub, handle) = pair();

        let s = hub.device_status().unwrap();
        assert_eq!(s.left.is_on(), Some(false));
        assert_eq!(s.priming, Some(false));
        assert_eq!(s.cover_model(), Some(crate::PodModel::Pod4));

        hub.send(&Command::turn_on(Side::Left)).unwrap();
        let reply = hub
            .send(&Command::TempLevel {
                side: Side::Left,
                level: Level::new(-40).unwrap(),
            })
            .unwrap();
        assert_eq!(reply.as_bytes(), b"ok");
        hub.send(&Command::TempLevel {
            side: Side::Right,
            level: Level::MAX,
        })
        .unwrap();
        hub.send(&Command::Prime).unwrap();
        hub.send(&Command::SetSettings(Settings {
            led_brightness: Some(0),
            ..Settings::default()
        }))
        .unwrap();

        let s = hub.device_status().unwrap();
        assert_eq!(s.left.seconds_remaining, Some(43_200));
        assert_eq!(s.left.is_on(), Some(true));
        assert_eq!(s.left.target_level, Some(-40));
        assert_eq!(s.left.current_level, Some(-40));
        assert_eq!(s.right.target_fahrenheit(), Some(110.0));
        assert_eq!(s.right.is_on(), Some(false));
        assert_eq!(s.priming, Some(true));
        let settings = s.settings.unwrap();
        assert_eq!(settings.led_brightness, Some(0));
        assert_eq!(settings.version, Some(1), "partial update keeps other keys");

        fake.advance(43_000);
        hub.send(&Command::stop_prime()).unwrap();
        let s = hub.device_status().unwrap();
        assert_eq!(s.left.seconds_remaining, Some(200));
        assert_eq!(s.priming, Some(false));

        hub.send(&Command::turn_off(Side::Left)).unwrap();
        assert_eq!(hub.device_status().unwrap().left.is_on(), Some(false));

        drop(hub);
        handle.join().unwrap().unwrap();
        assert_eq!(fake.state().commands().len(), 11);
    }

    #[test]
    fn alarms_set_and_clear() {
        let (fake, mut hub, _handle) = pair();
        let alarm = AlarmPayload::new(80, 30, VibrationPattern::Double, 1_765_000_000);
        hub.send(&Command::Alarm {
            side: Side::Right,
            payload: alarm.clone(),
        })
        .unwrap();
        assert_eq!(fake.state().right.alarm, Some(alarm));
        assert_eq!(fake.state().left.alarm, None);
        hub.send(&Command::AlarmClear).unwrap();
        assert_eq!(fake.state().right.alarm, None);
    }

    #[test]
    fn unknown_and_malformed_are_logged() {
        let (fake, mut hub, _handle) = pair();
        let r = hub
            .request(&Request::new(42, Some(b"what".to_vec())))
            .unwrap();
        assert_eq!(r.as_bytes(), b"ok");
        hub.request(&Request::new(11, Some(b"500".to_vec())))
            .unwrap();
        hub.get_ref().write_all(b"garbage\n\n").unwrap();
        let mut reader = FrameReader::new(hub.get_ref());
        assert_eq!(reader.read_frame().unwrap().unwrap(), b"ok");
        let s = fake.state();
        assert!(matches!(
            &s.received[0],
            Received::Command(Command::Unknown(_))
        ));
        assert!(matches!(&s.received[1], Received::Rejected(..)));
        assert!(matches!(&s.received[2], Received::Unparsed(..)));
        assert_eq!(s.left.target_level, 0, "rejected command changed nothing");
    }

    #[test]
    fn taps_and_extra_keys_reach_the_status() {
        let state = FakeState {
            double_tap: Some(TapCounts { left: 2, right: 1 }),
            extra_status: vec![("fwVersion".into(), "1.2.3".into())],
            ack_reply: b"custom".to_vec(),
            ..FakeState::default()
        };
        let fake = FakeFrank::with_state(state);
        let (hub, frank) = UnixStream::pair().unwrap();
        let _h = fake.spawn(frank);
        let mut hub = FrankConnection::new(hub);
        let s = hub.device_status().unwrap();
        assert_eq!(s.double_tap, Some(TapCounts { left: 2, right: 1 }));
        assert_eq!(s.triple_tap, None);
        assert_eq!(s.extra, vec![("fwVersion".into(), "1.2.3".into())]);
        assert_eq!(hub.send(&Command::hello()).unwrap().as_bytes(), b"custom");
    }

    #[test]
    fn silent_fake_times_out() {
        let state = FakeState {
            respond: false,
            ..FakeState::default()
        };
        let fake = FakeFrank::with_state(state);
        let (hub, frank) = UnixStream::pair().unwrap();
        hub.set_read_timeout(Some(Duration::from_millis(100)))
            .unwrap();
        let _h = fake.spawn(frank);
        let mut hub = FrankConnection::new(hub);
        let e = hub.send(&Command::Prime).unwrap_err();
        assert!(
            matches!(
                e.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
            ),
            "{e:?}"
        );
        // The request still reached the fake.
        for _ in 0..100 {
            if fake.state().priming {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("fake never saw PRIME");
    }

    #[test]
    fn connects_to_a_listening_socket_like_frank() {
        let dir = std::env::temp_dir().join(format!("fp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("dac.sock");
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();

        let fake = FakeFrank::new();
        let handle = fake.connect(&path).unwrap();
        let (stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let mut hub = FrankConnection::new(stream);
        hub.send(&Command::turn_on(Side::Right)).unwrap();
        assert_eq!(hub.device_status().unwrap().right.is_on(), Some(true));
        drop(hub);
        handle.join().unwrap().unwrap();
        std::fs::remove_file(&path).unwrap();
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn handle_without_a_socket() {
        let mut s = FakeState::default();
        let reply = s.handle(b"14");
        let status = DeviceStatus::parse(&reply).unwrap();
        assert_eq!(status, FakeState::default().status());
        assert_eq!(s.handle(b"9\n60"), b"ok");
        assert_eq!(s.left.seconds_remaining, 60);
    }
}
