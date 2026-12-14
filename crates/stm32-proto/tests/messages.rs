use stm32_proto::*;

// Complete ttyS1 frames and ttyS2 control traffic from serial-20261214T02Z.
fn wire(hex: &str) -> Vec<u8> {
    hex.as_bytes()
        .chunks_exact(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

fn frame(hex: &str) -> stm32_frame::Payload {
    let bytes = wire(hex);
    let payload = stm32_frame::decode(&bytes).unwrap();
    let mut out = [0; stm32_frame::MAX_FRAME_LEN];
    assert_eq!(stm32_frame::encode_into(&payload, &mut out).unwrap(), bytes);
    let mut decoder = Decoder::new();
    let mut received = 0;
    for byte in &bytes {
        decoder.feed(&[*byte], |p| {
            assert_eq!(p, &*payload);
            received += 1;
        });
    }
    assert_eq!(received, 1);
    payload
}

const LEFT: SideSetting = SideSetting {
    side: Side::Left,
    on: true,
    target_centi_c: 2880,
};
const GAINS: Gains = Gains {
    left: 400,
    right: 400,
};

#[test]
fn host_commands() {
    for (hex, command) in [
        ("7e0101dcbd", Command::Ping),
        ("7e054000010b4043a8", Command::SetSide(LEFT)),
        ("7e0352000311c1", Command::Prime { mask: 3 }),
        ("7e022fff8ce8", Command::TemperatureProbe),
        ("7e052b01900190ab80", Command::SetGains(GAINS)),
        (
            "7e082c001e000000000980e8",
            Command::Vibrate {
                side: Side::Left,
                intensity: 30,
                pattern: 9,
            },
        ),
        (
            "7e082c016400000000006a3e",
            Command::Vibrate {
                side: Side::Right,
                intensity: 100,
                pattern: 0,
            },
        ),
        // Documented bootloader vector, outside the live capture.
        ("7e0110dead", Command::JumpToFirmware),
    ] {
        assert_eq!(Command::parse(&frame(hex)), Some(command));
        assert_eq!(command.encode_into(&mut [0; 24]).unwrap(), wire(hex));
    }
    assert_eq!(Command::parse(&[0x51, 0]), None);
    assert_eq!(Command::parse(&[0x40, 0, 2, 0, 0]), None);
    assert_eq!(Command::parse(&[0x40, 2, 0, 0, 0]), None);
}

#[test]
fn replies() {
    let pong = frame("7e038100463564");
    assert_eq!(Thermal::parse(&pong), Thermal::Pong(Pong::Firmware));
    assert_eq!(Sensor::parse(&pong), Sensor::Pong(Pong::Firmware));
    assert_eq!(
        Thermal::parse(&frame("7e06c00000010b402c00")),
        Thermal::SetSideEcho(LEFT)
    );
    assert_eq!(Thermal::parse(&frame("7e02d200f785")), Thermal::PrimeAck);
    assert_eq!(
        Sensor::parse(&frame("7e06ab0001900190adb1")),
        Sensor::GainsAck(GAINS)
    );
    assert_eq!(
        Sensor::parse(&frame("7e0aac00001e0000000009022197")),
        Sensor::VibrationAck(&[0, 0, 30, 0, 0, 0, 0, 9, 2])
    );
    assert_eq!(
        Thermal::parse(&frame(
            "7e2b072946573a20636f6d6d616e64207365745f73696465206c6566742064697361626c6564202832383830299e98"
        )),
        Thermal::Log(b"FW: command set_side left disabled (2880)")
    );
}

#[test]
fn thermal_reports_and_escaped_checksums() {
    assert_eq!(
        Thermal::parse(&frame("7e0a4101092108aa08a4087f7d5edd")),
        Thermal::WaterTemperatures {
            centi_c: [2337, 2218, 2212, 2175]
        }
    );
    assert_eq!(
        Thermal::parse(&frame("7e09530001013f4e7060007d5e5e")),
        Thermal::WaterLevel {
            side: Side::Left,
            header: [1, 1],
            raw: f32::from_bits(0x3f4e7060),
            tail: &[0]
        }
    );
    assert_eq!(
        Thermal::parse(&frame(
            "7e165401000001014208cccd4208cccd00000000000000008631"
        )),
        Thermal::Targets {
            header: [1, 0, 0, 1, 1],
            celsius: [34.2, 34.2],
            tail: &[0; 8]
        }
    );
    let pumps = frame(
        "7e2e55010101010100000000477ffe00477ffe00bf800000bf8000004120ce4c4121d4dc41ba000041b6000001980000ba7d5d",
    );
    assert!(matches!(Thermal::parse(&pumps), Thermal::Pumps {
        rpm:[0,0],flow_c:[23.25,22.75],top_fan_rpm:408,tail:[0,0],tec_amps,..}
        if tec_amps[0].to_bits()==0x4120ce4c));
    assert!(
        matches!(Thermal::parse(&frame("7e14560241ef43b841f01720412704b2000000000000516c")),
        Thermal::Condensation {temperature_c,humidity,dew_point_c,tail} if temperature_c.to_bits()==0x41ef43b8 && humidity.to_bits()==0x41f01720 && dew_point_c.to_bits()==0x412704b2 && tail==[0;6])
    );
}

#[test]
fn synthetic_sensor_layouts() {
    let mut piezo = [0; 216];
    piezo[0] = 0x34;
    piezo[2..6].copy_from_slice(&500u32.to_be_bytes());
    piezo[6..10].copy_from_slice(&123u32.to_be_bytes());
    piezo[12..16].copy_from_slice(&[0, 1, 0, 2]);
    assert!(matches!(Sensor::parse(&piezo),Sensor::Piezo {
        rate_hz:500,timestamp:123,gains:Gains {left:1,right:2},samples,..} if samples.len()==200));
    for (opcode, len) in [(0x33, 27), (0x35, 176), (0xaf, 35)] {
        let mut payload = vec![0; len];
        payload[0] = opcode;
        let expected = match opcode {
            0x33 => Sensor::Data33(&payload[1..]),
            0x35 => Sensor::Presence(&payload[1..]),
            _ => Sensor::TemperatureReport(&payload[1..]),
        };
        assert_eq!(Sensor::parse(&payload), expected);
        assert!(matches!(
            Sensor::parse(&payload[..len - 1]),
            Sensor::Unknown(_)
        ));
    }
    assert_eq!(Sensor::parse(&[7, 2, b'o', b'k']), Sensor::Log(b"ok"));
    for payload in [
        &[][..],
        &[7, 2, 1],
        &[0x55, 1, 1, 1, 1, 1],
        &[0x34, 1],
        &[0x56, 2],
    ] {
        assert_eq!(Sensor::parse(payload), Sensor::Unknown(payload));
        assert_eq!(Thermal::parse(payload), Thermal::Unknown(payload));
    }
}
