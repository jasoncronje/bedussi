//! A real DEVICE_STATUS reply from a Pod 4 (2026-12-08 cutover probe), left
//! side on at -20 with 596 s left.

use frank_proto::DeviceStatus;

const REPLY: &[u8] = include_bytes!("fixtures/pod4-status-left-on.txt");

#[test]
fn parses_real_pod4_status() {
    let body = REPLY.strip_suffix(b"\n\n").unwrap();
    let s = DeviceStatus::parse(body).unwrap();
    assert_eq!(s.left.target_level, Some(-20));
    assert_eq!(s.left.current_level, Some(-41));
    assert_eq!(s.left.seconds_remaining, Some(596));
    assert_eq!(s.left.is_on(), Some(true));
    assert_eq!(s.right.target_level, Some(0));
    assert_eq!(s.right.current_level, Some(-42));
    assert_eq!(s.right.is_on(), Some(false));
    assert_eq!(s.water_level, Some(true));
    assert_eq!(s.priming, Some(false));
    assert!(s.settings.is_some());
}
