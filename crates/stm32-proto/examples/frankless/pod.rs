use rustix::termios::{self, OptionalActions, SpecialCodeIndex};
use std::fs::{File, OpenOptions};
use std::io::{Error, Read, Result, Write};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use stm32_proto::{Command, Decoder, Gains, Pong, Sensor, Side, SideSetting, Thermal};

const SECOND: Duration = Duration::from_secs(1);
const GAINS: Gains = Gains {
    left: 400,
    right: 400,
};

fn side(side: Side, on: bool) -> Command {
    Command::SetSide(SideSetting {
        side,
        on,
        target_centi_c: if on { 3000 } else { 3420 },
    })
}

fn motor(on: bool) -> Command {
    Command::Vibrate {
        side: Side::Left,
        intensity: 30,
        pattern: if on { 9 } else { 0 },
    }
}

struct Port {
    file: File,
    name: &'static str,
    decoder: Decoder,
}

impl Port {
    fn open(name: &'static str, baud: u32, local: u32) -> Result<Self> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(format!("/dev/{name}"))?;
        // TCSETS in the startup trace. Preserve the inherited control characters.
        let mut t = termios::tcgetattr(&file)?;
        t.input_modes = termios::InputModes::from_bits_retain(1);
        t.output_modes = termios::OutputModes::from_bits_retain(4);
        t.control_modes = termios::ControlModes::from_bits_retain(0xcb0);
        t.local_modes = termios::LocalModes::from_bits_retain(local);
        t.special_codes[SpecialCodeIndex::VMIN] = 0;
        t.special_codes[SpecialCodeIndex::VTIME] = 0;
        t.set_output_speed(baud)?;
        termios::tcsetattr(&file, OptionalActions::Flush, &t)?;
        let actual = termios::tcgetattr(&file)?;
        if actual.output_speed() != baud
            || actual.local_modes != t.local_modes
            || actual.control_modes != t.control_modes
            || actual.input_modes != t.input_modes
            || actual.output_modes != t.output_modes
            || actual.special_codes[SpecialCodeIndex::VMIN] != 0
            || actual.special_codes[SpecialCodeIndex::VTIME] != 0
        {
            return Err(Error::other("termios mismatch"));
        }
        Ok(Self {
            file,
            name,
            decoder: Decoder::new(),
        })
    }

    fn send(&mut self, command: Command) -> Result<()> {
        let mut buf = [0; 24];
        let wire = command
            .encode_into(&mut buf)
            .map_err(|_| Error::other("encode"))?;
        if !matches!(wire[2], 1 | 0x10 | 0x40 | 0x2f | 0x2c)
            || wire[1..].iter().any(|b| matches!(b, 0x7d | 0x7e))
        {
            return Err(Error::other("forbidden or stuffed request"));
        }
        self.file.write_all(wire)?;
        log(self.name, "w", wire);
        Ok(())
    }

    fn read(&mut self, mut accept: impl FnMut(&[u8]) -> Result<()>) -> Result<()> {
        let mut buf = [0; 4096];
        let n = self.file.read(&mut buf)?;
        if n > 0 {
            log(self.name, "r", &buf[..n]);
            let mut result = Ok(());
            self.decoder.feed(&buf[..n], |p| {
                if result.is_ok() {
                    result = accept(p);
                }
            });
            result?;
        }
        Ok(())
    }
}

// Keep raw chunks so that a partial frame or bad CRC survives in the trace.
fn log(name: &str, direction: &str, wire: &[u8]) {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let mut out = std::io::stdout().lock();
    let _ = write!(out, "{ms} serial.{name}.{direction} ");
    for b in wire {
        let _ = write!(out, "{b:02x}");
    }
    let _ = writeln!(out);
}

#[derive(Default)]
struct Observations {
    reply: Option<Command>,
    sensor_ping: bool,
    boot: bool,
    pumping: bool,
    enabled: bool,
    last_sample: Option<Instant>,
}

impl Observations {
    fn thermal(&mut self, p: &[u8]) -> Result<()> {
        match (self.reply, Thermal::parse(p)) {
            (Some(Command::Ping), Thermal::Pong(Pong::Firmware)) if !self.sensor_ping => {
                self.boot = false
            }
            (Some(Command::Ping), Thermal::Pong(Pong::Bootloader)) if !self.sensor_ping => {
                self.boot = true
            }
            (Some(Command::JumpToFirmware), _) if p == [0x90, 0] => (),
            (Some(Command::SetSide(want)), Thermal::SetSideEcho(got)) if got == want => (),
            (_, Thermal::Log(bytes)) => {
                let line = String::from_utf8_lossy(bytes);
                eprintln!("{line}");
                self.enabled |= line.contains("command set_side left enabled (3000)");
                return Ok(());
            }
            (_, Thermal::Pumps { rpm, .. }) => {
                eprintln!("rpm {rpm:?}");
                self.pumping |= rpm[0] > 0;
                return Ok(());
            }
            (
                _,
                Thermal::WaterTemperatures { .. }
                | Thermal::WaterLevel { .. }
                | Thermal::Condensation { .. }
                | Thermal::Targets { .. },
            ) => return Ok(()),
            _ => return Err(Error::other(format!("unexpected thermal {p:02x?}"))),
        }
        self.reply = None;
        Ok(())
    }

    fn sensor(&mut self, p: &[u8]) -> Result<()> {
        match (self.reply, Sensor::parse(p)) {
            (Some(Command::Ping), Sensor::Pong(Pong::Firmware)) if self.sensor_ping => (),
            (Some(Command::TemperatureProbe), Sensor::TemperatureReport(_)) => (),
            (Some(Command::Vibrate { .. }), Sensor::VibrationAck([0, ..])) => (),
            (
                _,
                Sensor::Piezo {
                    rate_hz: 500,
                    gains: GAINS,
                    ..
                },
            ) => {
                self.last_sample = Some(Instant::now());
                return Ok(());
            }
            (_, Sensor::Presence(_) | Sensor::Data33(_) | Sensor::Log(_)) => return Ok(()),
            _ => return Err(Error::other(format!("unexpected sensor {p:02x?}"))),
        }
        self.reply = None;
        Ok(())
    }
}

struct Test {
    thermal: Port,
    sensor: Port,
    seen: Observations,
    vibrating: bool,
}

impl Test {
    fn wait(&mut self, until: Instant, stream: bool) -> Result<()> {
        let expecting = self.seen.reply.is_some();
        while Instant::now() < until {
            self.thermal.read(|p| self.seen.thermal(p))?;
            self.sensor.read(|p| self.seen.sensor(p))?;
            if expecting && self.seen.reply.is_none() {
                return Ok(());
            }
            if stream && self.seen.last_sample.is_none_or(|t| t.elapsed() > SECOND) {
                return Err(Error::other("missing piezo stream"));
            }
            std::thread::sleep(Duration::from_millis(3));
        }
        if expecting {
            return Err(Error::other(format!("missing {:?}", self.seen.reply)));
        }
        Ok(())
    }

    fn request(&mut self, command: Command) -> Result<()> {
        let port = match command {
            Command::Ping | Command::JumpToFirmware | Command::SetSide(_) => &mut self.thermal,
            Command::TemperatureProbe | Command::Vibrate { .. } => &mut self.sensor,
            _ => return Err(Error::other("unsupported command")),
        };
        port.send(command)?;
        self.seen.reply = Some(command);
        self.wait(Instant::now() + SECOND, false)
    }

    fn pair(&mut self, on: bool) -> Result<()> {
        self.request(side(Side::Left, on))?;
        self.request(side(Side::Right, false))
    }

    fn exercise(&mut self) -> Result<()> {
        self.request(Command::Ping)?;
        if self.seen.boot {
            self.request(Command::JumpToFirmware)?;
            self.wait(Instant::now() + 5 * SECOND, false)?;
            self.request(Command::Ping)?;
            if self.seen.boot {
                return Err(Error::other("still in bootloader"));
            }
        }
        let start = Instant::now();
        for tick in 0..6 {
            self.pair(true)?;
            self.wait(start + (10 * tick + 5) * SECOND, false)?;
            self.request(Command::Ping)?;
            if self.seen.boot {
                return Err(Error::other("thermal reset"));
            }
            self.wait(start + (10 * tick + 10) * SECOND, false)?;
        }
        self.pair(false)?;
        if !self.seen.pumping || !self.seen.enabled {
            return Err(Error::other("missing pump or set_side evidence"));
        }

        self.sensor.send(Command::Ping)?;
        self.seen.sensor_ping = true;
        self.seen.reply = Some(Command::Ping);
        self.wait(Instant::now() + SECOND, false)?;
        self.request(Command::TemperatureProbe)?;
        let sampling = Instant::now();
        for tick in 1..=3 {
            self.wait(sampling + 10 * tick * SECOND, true)?;
            self.pair(false)?;
        }
        self.vibrating = true;
        self.request(motor(true))?;
        self.wait(Instant::now() + SECOND, true)?;
        self.request(motor(false))?;
        self.vibrating = false;
        Ok(())
    }
}

pub fn run() -> Result<()> {
    if std::env::args().nth(1).as_deref() != Some("--supervised") {
        return Err(Error::other("requires supervised run"));
    }
    let mut test = Test {
        thermal: Port::open("ttyS1", 38400, 0x8a20)?,
        sensor: Port::open("ttyS2", 921600, 0xa00)?,
        seen: Observations::default(),
        vibrating: false,
    };
    if let Err(error) = test.exercise() {
        if test.vibrating {
            let _ = test.sensor.send(motor(false));
        }
        for zone in [Side::Left, Side::Right] {
            let _ = test.thermal.send(side(zone, false));
        }
        let _ = termios::tcdrain(&test.thermal.file);
        let _ = termios::tcdrain(&test.sensor.file);
        return Err(error);
    }
    Ok(())
}
