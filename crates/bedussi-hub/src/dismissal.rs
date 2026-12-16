//! Pod 4 consumes alarm gestures. DEVICE_STATUS can report only a dismissal,
//! while frank's sensor journal still records the number of taps.
use crate::taps::{Gesture, Tap};
use frank_proto::Side;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dismissal {
    pub side: Side,
    pub counted: Option<Gesture>,
    pub previous_ms: u64,
    pub observed_ms: u64,
}

impl Dismissal {
    pub fn resolve(self) -> Tap {
        self.resolve_with(|start, end| {
            // Bound work on the scheduler thread. Only query on a dismissal
            // without a matching counter, outside the state and dispatch locks.
            let out = std::process::Command::new("timeout")
                .args([
                    "1",
                    "journalctl",
                    "-b",
                    "-t",
                    "frank",
                    "-o",
                    "short-unix",
                    "--no-pager",
                    "-n",
                    "128",
                ])
                .arg(format!("--since=@{}", start / 1000))
                .arg(format!("--until=@{}.{:03}999", end / 1000, end % 1000))
                .output()
                .ok()?;
            out.status
                .success()
                .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
        })
    }

    pub(crate) fn resolve_with(self, read: impl FnOnce(u64, u64) -> Option<String>) -> Tap {
        let side = self.side;
        let gesture = self
            .counted
            .or_else(|| {
                let start = self.previous_ms.max(self.observed_ms.saturating_sub(3000));
                if start >= self.observed_ms {
                    return None;
                }
                let journal = read(start, self.observed_ms)?;
                journal
                    .lines()
                    .rev()
                    .find_map(|line| self.parse(line, start))
            })
            .unwrap_or_else(|| {
                eprintln!("bedussi-hub: no tap count for {side} dismissal, assuming double");
                Gesture::Double
            });
        eprintln!("bedussi-hub: frank dismissed the alarm on the {side} side ({gesture:?} tap)");
        Tap { side, gesture }
    }

    fn parse(self, line: &str, start: u64) -> Option<Gesture> {
        let (secs, micros) = line.split_whitespace().next()?.split_once('.')?;
        let seconds = secs.parse::<u64>().ok()?;
        let ms = seconds
            .checked_mul(1000)?
            .checked_add(micros.get(..3)?.parse().ok()?)?;
        if ms <= start || ms > self.observed_ms {
            return None;
        }
        let (_, event) = line.split_once("handleCommand|[TTC] side ")?;
        let (side, event) = event.split_once(", taps ")?;
        let (count, time) = event.split_once(", time ")?;
        let time = time.strip_suffix(", alarm 1")?.parse::<u64>().ok()?;
        let expected = match self.side {
            Side::Left => "0",
            Side::Right => "1",
        };
        if side != expected || !(start / 1000..=self.observed_ms / 1000).contains(&time) {
            return None;
        }
        match count {
            "2" => Some(Gesture::Double),
            "3" => Some(Gesture::Triple),
            "4" => Some(Gesture::Quad),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVENT: &str = "1797430318.801910 eight-pod frank[636]: DBG:45212251 Sensor.cpp:859 handleCommand|[TTC] side 0, taps 3, time 1797430318, alarm 1";
    const LEFT: Dismissal = Dismissal {
        side: Side::Left,
        counted: None,
        previous_ms: 1797430318200,
        observed_ms: 1797430319200,
    };

    #[test]
    fn pod_alarm_count_is_scoped_to_side_and_poll() {
        let resolve = |line: &str| LEFT.resolve_with(|_, _| Some(line.into())).gesture;
        assert_eq!(resolve(EVENT), Gesture::Triple);
        assert_eq!(resolve(&EVENT.replace("taps 3", "taps 4")), Gesture::Quad);
        for invalid in [
            "garbage".into(),
            EVENT.replace("side 0", "side 1"),
            EVENT.replace("alarm 1", "alarm 0"),
            EVENT.replace("time 1797430318", "time 1797430300"),
            EVENT.replace(".801910", ".101910"),
            EVENT.replace("1797430318.", "1797430320."),
        ] {
            assert_eq!(resolve(&invalid), Gesture::Double);
        }
        let right = Dismissal {
            side: Side::Right,
            ..LEFT
        };
        assert_eq!(
            right
                .resolve_with(|_, _| Some(EVENT.replace("side 0", "side 1")))
                .gesture,
            Gesture::Triple
        );
        assert_eq!(LEFT.resolve_with(|_, _| None).gesture, Gesture::Double);
        let counted = Dismissal {
            counted: Some(Gesture::Quad),
            ..LEFT
        };
        assert_eq!(counted.resolve_with(|_, _| panic!()).gesture, Gesture::Quad);
    }
}
