//! The dac.sock decoder against a hand-written strace log in the format
//! `capture-frank.sh` records (`strace -f -tt -xx -s 65535`). The log mixes
//! in serial-port traffic on another descriptor, a call split by
//! `<unfinished ...>`, a reply sent with `sendmsg` in two pieces, a short
//! write, an `EAGAIN`, a signal and a request cut off at the end.

use bedussi_observe::strace::{Dir, by_fd, parse_log, pick_fd, render};

const LOG: &str = include_str!("data/frank-strace.log");

#[test]
fn parses_every_data_call() {
    let ios = parse_log(LOG);
    let on7: Vec<_> = ios.iter().filter(|i| i.fd == 7).collect();
    assert_eq!(on7.len(), 8);
    assert!(ios.iter().all(|i| !i.truncated));
    // The resumed read carries the resume line's time.
    let resumed = on7.iter().find(|i| i.bytes == b"-25\n\n").unwrap();
    assert_eq!(resumed.time, "22:01:02.000100");
    assert_eq!(resumed.dir, Dir::In);
    // sendmsg pieces are joined; a short write keeps only what was written.
    assert!(
        on7.iter()
            .any(|i| i.bytes == b"ok\n\n" && i.dir == Dir::Out && i.line == 11)
    );
    assert!(on7.iter().any(|i| i.bytes == b"ok\n\n" && i.line == 14));
}

#[test]
fn picks_the_dac_sock_descriptor() {
    let map = by_fd(parse_log(LOG));
    assert_eq!(map.keys().copied().collect::<Vec<_>>(), [3, 7]);
    assert_eq!(map[&3].request_score(), 0);
    assert_eq!(pick_fd(&map), Some(7));
}

#[test]
fn prints_requests_and_replies_in_order() {
    let map = by_fd(parse_log(LOG));
    let out = render(&map[&7], 7);
    println!("{out}");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[0], "fd 7: 4 requests, 3 replies");
    assert_eq!(lines[1], "22:01:00.000200 -> DEVICE_STATUS");
    assert_eq!(
        lines[2],
        "22:01:00.004000 <- status: L on level -18->-20 (3600 s left); R off level 0->0 (0 s left); priming false"
    );
    assert!(lines[3].ends_with("tgHeatLevelL = -20"));
    let rest: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|l| !l.starts_with(' '))
        .skip(3)
        .collect();
    assert!(rest[0].starts_with("22:01:02.000100 -> "), "{}", rest[0]);
    assert!(rest[0].contains("-25"));
    assert_eq!(rest[1], "22:01:02.002000 <- ok");
    assert!(
        rest[2].starts_with("22:01:03.000000 -> PRIME"),
        "{}",
        rest[2]
    );
    assert_eq!(rest[3], "22:01:03.001000 <- ok");
    assert!(
        rest[4].starts_with("22:01:04.000000 -> UNKNOWN(99)"),
        "{}",
        rest[4]
    );
    assert!(rest[4].contains("mystery"));
    assert_eq!(rest[5], "unfinished request at the end: 14");
    assert!(rest[6].starts_with("note: 4 requests but 3 replies"));
}
