//! Bonjour: the hub advertises itself on the LAN over mDNS (RFC 6762) as
//! a DNS-SD service (RFC 6763), `_bedussi._tcp`, so the apps and Home
//! Assistant find it without an address typed in (PRD 5.11). Finding is all
//! it does: pairing stays by QR code, and the certificate is still checked
//! against the pin (`docs/API.md`, Discovery).
//!
//! The responder is this file; the Pod needs no avahi or other package. It
//! answers on UDP 5353 with the address shared (`SO_REUSEADDR` and
//! `SO_REUSEPORT`), so it runs next to a responder the system may have. To
//! stay out of that one's way it uses its own host name,
//! `bedussi-<12 hex of the certificate's fingerprint>.local`, never the
//! Pod's.
//!
//! What it does not do, to stay small: IPv6, probing for name conflicts
//! (the names carry the certificate's fingerprint, so two hubs differ),
//! goodbye packets when the hub stops (records expire by their TTL, the
//! address ones in 2 minutes), and known-answer suppression other than for
//! the browse answer.

use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::thread;
use std::time::{Duration, Instant};

use socket2::{Domain, Protocol, Socket, Type};

/// The service type the apps browse for.
pub const SERVICE_TYPE: &str = "_bedussi._tcp.local";
/// The name a browser of all service types asks for.
const META: &str = "_services._dns-sd._udp.local";
const GROUP: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 251);
const PORT: u16 = 5353;

const TYPE_A: u16 = 1;
const TYPE_PTR: u16 = 12;
const TYPE_TXT: u16 = 16;
const TYPE_SRV: u16 = 33;
const TYPE_ANY: u16 = 255;
const CLASS_IN: u16 = 1;
const CLASS_ANY: u16 = 255;
/// In a question's class: answer by unicast. In a record's: flush the cache.
const TOP_BIT: u16 = 0x8000;

/// Records that hold the address (SRV, A): short, so a hub that moved is
/// found again soon.
const TTL_ADDRESS: u32 = 120;
const TTL_OTHER: u32 = 4500;
/// A legacy resolver (not from port 5353) must not cache for long.
const TTL_LEGACY: u32 = 10;

/// Hex digits of the certificate's fingerprint in the TXT record's `fp`.
pub const FP_PREFIX: usize = 16;

/// A DNS name as its labels. Compared without regard to ASCII case.
type Name = Vec<String>;

fn name(dotted: &str) -> Name {
    dotted.split('.').map(str::to_owned).collect()
}

fn same(a: &Name, b: &Name) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.eq_ignore_ascii_case(y))
}

/// `s` cut to at most `max` bytes at a character boundary.
fn cut(s: &str, max: usize) -> &str {
    let mut end = s.len().min(max);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn put_name(out: &mut Vec<u8>, name: &Name) {
    for label in name {
        let label = cut(label, 63).as_bytes();
        #[allow(clippy::cast_possible_truncation)]
        out.push(label.len() as u8);
        out.extend_from_slice(label);
    }
    out.push(0);
}

/// Reads a name at `pos`, following compression pointers, and moves `pos`
/// past it.
fn read_name(packet: &[u8], pos: &mut usize) -> Option<Name> {
    let mut name = Name::new();
    let mut at = *pos;
    let mut jumps = 0;
    loop {
        let len = usize::from(*packet.get(at)?);
        match len & 0xC0 {
            0xC0 => {
                let low = usize::from(*packet.get(at + 1)?);
                if jumps == 0 {
                    *pos = at + 2;
                }
                jumps += 1;
                if jumps > 16 {
                    return None;
                }
                at = ((len & 0x3F) << 8) | low;
            }
            0 if len == 0 => {
                if jumps == 0 {
                    *pos = at + 1;
                }
                return Some(name);
            }
            0 => {
                let label = packet.get(at + 1..at + 1 + len)?;
                name.push(String::from_utf8_lossy(label).into_owned());
                if name.len() > 32 {
                    return None;
                }
                at += 1 + len;
            }
            _ => return None,
        }
    }
}

fn read_u16(packet: &[u8], pos: &mut usize) -> Option<u16> {
    let b = packet.get(*pos..*pos + 2)?;
    *pos += 2;
    Some(u16::from_be_bytes([b[0], b[1]]))
}

fn read_u32(packet: &[u8], pos: &mut usize) -> Option<u32> {
    let b = packet.get(*pos..*pos + 4)?;
    *pos += 4;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    name: Name,
    qtype: u16,
    /// The asker wants the answer sent to it alone (the QU bit).
    unicast: bool,
}

/// A PTR record the asker already has (owner, target, TTL in seconds).
type Known = (Name, Name, u32);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    id: u16,
    questions: Vec<Question>,
    known: Vec<Known>,
}

/// A record as it is in a packet: its owner, type, class, TTL and where
/// its data is.
struct Raw {
    name: Name,
    rtype: u16,
    /// Read by the tests only.
    #[cfg_attr(not(test), expect(dead_code))]
    class: u16,
    ttl: u32,
    data: std::ops::Range<usize>,
}

fn read_record(packet: &[u8], pos: &mut usize) -> Option<Raw> {
    let name = read_name(packet, pos)?;
    let rtype = read_u16(packet, pos)?;
    let class = read_u16(packet, pos)?;
    let ttl = read_u32(packet, pos)?;
    let len = usize::from(read_u16(packet, pos)?);
    let data = *pos..*pos + len;
    packet.get(data.clone())?;
    *pos += len;
    Some(Raw { name, rtype, class, ttl, data })
}

/// The questions of a standard query, and the PTR answers it carries. None
/// for a response, another opcode, or a packet that does not parse.
#[must_use]
pub fn parse_query(packet: &[u8]) -> Option<Query> {
    let mut pos = 0;
    let id = read_u16(packet, &mut pos)?;
    let flags = read_u16(packet, &mut pos)?;
    // QR set: a response. Opcode other than 0: not a standard query.
    if flags & 0xF800 != 0 {
        return None;
    }
    let questions_n = read_u16(packet, &mut pos)?;
    let answers_n = read_u16(packet, &mut pos)?;
    pos += 4;
    let mut questions = Vec::new();
    for _ in 0..questions_n {
        let name = read_name(packet, &mut pos)?;
        let qtype = read_u16(packet, &mut pos)?;
        let class = read_u16(packet, &mut pos)?;
        if class & !TOP_BIT == CLASS_IN || class & !TOP_BIT == CLASS_ANY {
            questions.push(Question { name, qtype, unicast: class & TOP_BIT != 0 });
        }
    }
    // Known answers. One that does not parse only ends the list.
    let mut known = Vec::new();
    for _ in 0..answers_n {
        let Some(r) = read_record(packet, &mut pos) else { break };
        let mut at = r.data.start;
        if r.rtype == TYPE_PTR
            && let Some(target) = read_name(packet, &mut at)
        {
            known.push((r.name, target, r.ttl));
        }
    }
    Some(Query { id, questions, known })
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Record {
    name: Name,
    rtype: u16,
    /// Ours alone, so a receiver replaces what it had (the cache-flush
    /// bit). Not set on the PTR records, which other hubs share.
    unique: bool,
    ttl: u32,
    data: Vec<u8>,
}

/// What to send for a query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    answers: Vec<Record>,
    additionals: Vec<Record>,
    /// Every question answered asked for a unicast reply.
    pub unicast: bool,
}

/// What the hub advertises.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Service {
    /// `<hub name> <4 hex>._bedussi._tcp.local`.
    instance: Name,
    /// `bedussi-<12 hex>.local`.
    host: Name,
    port: u16,
    txt: Vec<u8>,
    ip: Ipv4Addr,
}

impl Service {
    /// `fingerprint` is the certificate's SHA-256 in hex (`tls::Identity`),
    /// `port` the API's, `ip` the hub's address on the LAN.
    #[must_use]
    pub fn new(hub_name: &str, fingerprint: &str, version: &str, port: u16, ip: Ipv4Addr) -> Service {
        let fp = |n: usize| fingerprint.get(..n).unwrap_or(fingerprint);
        // Unique on the LAN without probing: the name ends in the start of
        // the fingerprint, as pairing by hand shows it (`A1B2`).
        let hub_name = hub_name.trim();
        let label = format!("{} {}", cut(hub_name, 58), fp(4).to_ascii_uppercase());
        let mut instance = vec![label];
        instance.extend(name(SERVICE_TYPE));
        let host = vec![format!("bedussi-{}", fp(12).to_ascii_lowercase()), "local".to_owned()];
        let mut txt = Vec::new();
        for entry in [
            "txtvers=1".to_owned(),
            format!("name={}", cut(hub_name, 200)),
            format!("fp={}", fp(FP_PREFIX).to_ascii_lowercase()),
            format!("version={}", cut(version, 32)),
            "api=v1".to_owned(),
        ] {
            #[allow(clippy::cast_possible_truncation)]
            txt.push(entry.len() as u8);
            txt.extend_from_slice(entry.as_bytes());
        }
        Service { instance, host, port, txt, ip }
    }

    /// The instance name, for the log.
    #[must_use]
    pub fn instance(&self) -> String {
        self.instance.join(".")
    }

    fn ptr(owner: &str, target: &Name) -> Record {
        let mut data = Vec::new();
        put_name(&mut data, target);
        Record { name: name(owner), rtype: TYPE_PTR, unique: false, ttl: TTL_OTHER, data }
    }

    fn meta(&self) -> Record {
        Self::ptr(META, &name(SERVICE_TYPE))
    }

    fn browse(&self) -> Record {
        Self::ptr(SERVICE_TYPE, &self.instance)
    }

    fn srv(&self) -> Record {
        // Priority 0, weight 0.
        let mut data = vec![0, 0, 0, 0];
        data.extend_from_slice(&self.port.to_be_bytes());
        put_name(&mut data, &self.host);
        Record { name: self.instance.clone(), rtype: TYPE_SRV, unique: true, ttl: TTL_ADDRESS, data }
    }

    fn txt(&self) -> Record {
        Record { name: self.instance.clone(), rtype: TYPE_TXT, unique: true, ttl: TTL_OTHER, data: self.txt.clone() }
    }

    fn a(&self) -> Record {
        Record { name: self.host.clone(), rtype: TYPE_A, unique: true, ttl: TTL_ADDRESS, data: self.ip.octets().to_vec() }
    }

    /// Everything, unasked: sent when the hub starts or its address changes.
    #[must_use]
    pub fn announcement(&self) -> Reply {
        Reply {
            answers: vec![self.meta(), self.browse(), self.srv(), self.txt(), self.a()],
            additionals: Vec::new(),
            unicast: false,
        }
    }

    /// The records `query` asks for, with the ones a browser needs next as
    /// additionals. None when it asks nothing of this hub, or already has
    /// the answer.
    #[must_use]
    pub fn answer(&self, query: &Query) -> Option<Reply> {
        let knows = |r: &Record| {
            query.known.iter().any(|(owner, target, ttl)| {
                let mut data = Vec::new();
                put_name(&mut data, target);
                r.rtype == TYPE_PTR && same(owner, &r.name) && data.eq_ignore_ascii_case(&r.data) && *ttl >= r.ttl / 2
            })
        };
        let (mut answers, mut additionals): (Vec<Record>, Vec<Record>) = (Vec::new(), Vec::new());
        let mut unicast = true;
        for q in &query.questions {
            let wants = |t: u16| q.qtype == t || q.qtype == TYPE_ANY;
            let before = answers.len();
            if same(&q.name, &name(META)) && wants(TYPE_PTR) {
                answers.push(self.meta());
            } else if same(&q.name, &name(SERVICE_TYPE)) && wants(TYPE_PTR) {
                answers.push(self.browse());
                additionals.extend([self.srv(), self.txt(), self.a()]);
            } else if same(&q.name, &self.instance) {
                if wants(TYPE_SRV) {
                    answers.push(self.srv());
                    additionals.push(self.a());
                }
                if wants(TYPE_TXT) {
                    answers.push(self.txt());
                }
            } else if same(&q.name, &self.host) && wants(TYPE_A) {
                answers.push(self.a());
            }
            if answers.len() > before {
                unicast &= q.unicast;
            }
        }
        answers.retain(|r| !knows(r));
        let mut seen: Vec<Record> = Vec::new();
        answers.retain(|r| !seen.contains(r) && { seen.push(r.clone()); true });
        additionals.retain(|r| !seen.contains(r) && { seen.push(r.clone()); true });
        (!answers.is_empty()).then_some(Reply { answers, additionals, unicast })
    }
}

/// A response packet. `legacy` is for an asker that is not an mDNS
/// responder (it asked from another port than 5353): its id and questions
/// come back, TTLs are short and no record says to flush a cache.
#[must_use]
pub fn encode(reply: &Reply, legacy: Option<&Query>) -> Vec<u8> {
    let count = |n: usize| u16::try_from(n).unwrap_or(u16::MAX).to_be_bytes();
    let questions = legacy.map_or(&[][..], |q| &q.questions[..]);
    let mut out = Vec::with_capacity(512);
    out.extend_from_slice(&legacy.map_or(0, |q| q.id).to_be_bytes());
    // A response, authoritative.
    out.extend_from_slice(&0x8400_u16.to_be_bytes());
    out.extend_from_slice(&count(questions.len()));
    out.extend_from_slice(&count(reply.answers.len()));
    out.extend_from_slice(&[0, 0]);
    out.extend_from_slice(&count(reply.additionals.len()));
    for q in questions {
        put_name(&mut out, &q.name);
        out.extend_from_slice(&q.qtype.to_be_bytes());
        out.extend_from_slice(&CLASS_IN.to_be_bytes());
    }
    for r in reply.answers.iter().chain(&reply.additionals) {
        put_name(&mut out, &r.name);
        out.extend_from_slice(&r.rtype.to_be_bytes());
        let class = if r.unique && legacy.is_none() { CLASS_IN | TOP_BIT } else { CLASS_IN };
        out.extend_from_slice(&class.to_be_bytes());
        let ttl = if legacy.is_some() { r.ttl.min(TTL_LEGACY) } else { r.ttl };
        out.extend_from_slice(&ttl.to_be_bytes());
        out.extend_from_slice(&count(r.data.len()));
        out.extend_from_slice(&r.data);
    }
    out
}

/// The mDNS socket on the interface that has `ip`: port 5353 shared with
/// any other responder, in the multicast group, sending with TTL 255.
fn open(ip: Ipv4Addr) -> io::Result<UdpSocket> {
    let s = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    s.set_reuse_address(true)?;
    s.set_reuse_port(true)?;
    s.bind(&SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, PORT).into())?;
    s.join_multicast_v4(&GROUP, &ip)?;
    s.set_multicast_if_v4(&ip)?;
    s.set_multicast_ttl_v4(255)?;
    s.set_ttl_v4(255)?;
    s.set_multicast_loop_v4(false)?;
    s.set_read_timeout(Some(Duration::from_secs(1)))?;
    Ok(s.into())
}

fn lan_ip() -> Option<Ipv4Addr> {
    crate::lan_ip()?.parse::<Ipv4Addr>().ok().filter(|ip| !ip.is_loopback() && !ip.is_unspecified())
}

/// Advertises the hub from its own thread for as long as the hub runs. It
/// waits for a LAN address, announces, answers queries, and starts over
/// when the address changes. A socket that cannot be opened (the port
/// refused, no multicast) is tried again every minute; the hub runs on
/// without discovery meanwhile.
pub fn spawn(hub_name: String, fingerprint: String, port: u16) {
    thread::spawn(move || {
        let mut warned = false;
        loop {
            let Some(ip) = lan_ip() else {
                thread::sleep(Duration::from_secs(30));
                continue;
            };
            let socket = match open(ip) {
                Ok(s) => s,
                Err(e) => {
                    if !warned {
                        eprintln!("bedussi-hub: mdns: cannot listen on {ip}:{PORT}: {e}; the hub is not advertised, trying again every minute");
                        warned = true;
                    }
                    thread::sleep(Duration::from_secs(60));
                    continue;
                }
            };
            warned = false;
            let service = Service::new(&hub_name, &fingerprint, crate::update::VERSION, port, ip);
            eprintln!("bedussi-hub: mdns: advertising {:?} at {ip}:{port}", service.instance());
            serve(&socket, &service, ip);
        }
    });
}

/// Announces three times a second apart, then answers queries until the
/// hub's address is no longer `ip` or the socket fails.
fn serve(socket: &UdpSocket, service: &Service, ip: Ipv4Addr) {
    let group = SocketAddr::from((GROUP, PORT));
    let announcement = encode(&service.announcement(), None);
    let mut announcements = 3;
    let mut next_announcement = Instant::now();
    let mut checked = Instant::now();
    // What went to the group in the last second: not sent twice.
    let mut sent: Vec<(Vec<u8>, Instant)> = Vec::new();
    let mut buf = [0_u8; 9000];
    loop {
        if announcements > 0 && Instant::now() >= next_announcement {
            if let Err(e) = socket.send_to(&announcement, group) {
                eprintln!("bedussi-hub: mdns: announcing: {e}");
            }
            announcements -= 1;
            next_announcement = Instant::now() + Duration::from_secs(1);
        }
        if checked.elapsed() >= Duration::from_secs(30) {
            checked = Instant::now();
            if lan_ip() != Some(ip) {
                eprintln!("bedussi-hub: mdns: the hub's address changed from {ip}");
                return;
            }
        }
        let (n, from) = match socket.recv_from(&mut buf) {
            Ok(received) => received,
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted) => continue,
            Err(e) => {
                eprintln!("bedussi-hub: mdns: {e}; starting over");
                thread::sleep(Duration::from_secs(5));
                return;
            }
        };
        let Some(query) = parse_query(&buf[..n]) else { continue };
        let Some(reply) = service.answer(&query) else { continue };
        let result = if from.port() != PORT {
            socket.send_to(&encode(&reply, Some(&query)), from)
        } else if reply.unicast {
            socket.send_to(&encode(&reply, None), from)
        } else {
            let packet = encode(&reply, None);
            sent.retain(|(_, at)| at.elapsed() < Duration::from_secs(1));
            if sent.iter().any(|(p, _)| *p == packet) {
                continue;
            }
            let result = socket.send_to(&packet, group);
            sent.push((packet, Instant::now()));
            result
        };
        if let Err(e) = result {
            eprintln!("bedussi-hub: mdns: answering {from}: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FP: &str = "a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90";

    fn hub() -> Service {
        Service::new("Bedroom", FP, "0.4.0", 8790, Ipv4Addr::new(192, 0, 2, 50))
    }

    /// A query packet for (name, type, QU) questions, with known answers
    /// (owner, PTR target, TTL).
    fn query(id: u16, questions: &[(&str, u16, bool)], known: &[(&str, &Name, u32)]) -> Vec<u8> {
        let mut p = Vec::new();
        p.extend_from_slice(&id.to_be_bytes());
        p.extend_from_slice(&[0, 0]);
        p.extend_from_slice(&u16::try_from(questions.len()).unwrap().to_be_bytes());
        p.extend_from_slice(&u16::try_from(known.len()).unwrap().to_be_bytes());
        p.extend_from_slice(&[0, 0, 0, 0]);
        for (n, t, qu) in questions {
            put_name(&mut p, &name(n));
            p.extend_from_slice(&t.to_be_bytes());
            p.extend_from_slice(&(CLASS_IN | if *qu { TOP_BIT } else { 0 }).to_be_bytes());
        }
        for (owner, target, ttl) in known {
            put_name(&mut p, &name(owner));
            p.extend_from_slice(&TYPE_PTR.to_be_bytes());
            p.extend_from_slice(&CLASS_IN.to_be_bytes());
            p.extend_from_slice(&ttl.to_be_bytes());
            let mut data = Vec::new();
            put_name(&mut data, target);
            p.extend_from_slice(&u16::try_from(data.len()).unwrap().to_be_bytes());
            p.extend_from_slice(&data);
        }
        p
    }

    fn ask(service: &Service, questions: &[(&str, u16, bool)]) -> Option<Reply> {
        service.answer(&parse_query(&query(0, questions, &[])).unwrap())
    }

    /// A response as a resolver reads it: (id, questions, answers,
    /// additionals), each record as (owner, type, class, TTL, data).
    type Read = (String, u16, u16, u32, Vec<u8>);
    fn read(packet: &[u8]) -> (u16, u16, Vec<Read>, Vec<Read>) {
        let mut pos = 0;
        let id = read_u16(packet, &mut pos).unwrap();
        assert_eq!(read_u16(packet, &mut pos), Some(0x8400), "an authoritative response");
        let counts: Vec<u16> = (0..4).map(|_| read_u16(packet, &mut pos).unwrap()).collect();
        for _ in 0..counts[0] {
            read_name(packet, &mut pos).unwrap();
            pos += 4;
        }
        let mut records = |n: u16| -> Vec<Read> {
            (0..n)
                .map(|_| {
                    let r = read_record(packet, &mut pos).unwrap();
                    (r.name.join("."), r.rtype, r.class, r.ttl, packet[r.data].to_vec())
                })
                .collect()
        };
        let answers = records(counts[1]);
        assert_eq!(counts[2], 0);
        let additionals = records(counts[3]);
        assert_eq!(pos, packet.len(), "nothing after the records");
        (id, counts[0], answers, additionals)
    }

    const INSTANCE: &str = "Bedroom A1B2._bedussi._tcp.local";
    const HOST: &str = "bedussi-a1b2c3d4e5f6.local";

    #[test]
    fn names_carry_the_fingerprint_and_the_txt_says_how_to_reach_it() {
        let s = hub();
        assert_eq!(s.instance(), INSTANCE);
        assert_eq!(s.host.join("."), HOST);
        let mut entries = Vec::new();
        let mut rest = &s.txt[..];
        while let Some((&len, tail)) = rest.split_first() {
            let (entry, tail) = tail.split_at(usize::from(len));
            entries.push(String::from_utf8(entry.to_vec()).unwrap());
            rest = tail;
        }
        assert_eq!(entries, ["txtvers=1", "name=Bedroom", "fp=a1b2c3d4e5f60718", "version=0.4.0", "api=v1"]);
    }

    #[test]
    fn a_long_or_odd_name_still_fits() {
        // 80 two-byte characters: the label holds at most 63 bytes, whole
        // characters only.
        let s = Service::new(&"é".repeat(80), "ab", "0.4.0", 8790, Ipv4Addr::LOCALHOST);
        assert_eq!(s.instance[0], format!("{} AB", "é".repeat(29)));
        assert!(s.instance[0].len() <= 63);
        assert_eq!(s.host[0], "bedussi-ab", "a short fingerprint is used whole");
        let (.., answers, _) = read(&encode(&s.announcement(), None));
        assert_eq!(answers.len(), 5);
        // A dot in the name stays inside its one label.
        let s = Service::new("Guest room. Left", FP, "0.4.0", 8790, Ipv4Addr::LOCALHOST);
        assert_eq!(s.instance.len(), 4);
        let (.., answers, _) = read(&encode(&s.announcement(), None));
        let mut at = 0;
        assert_eq!(read_name(&answers[1].4, &mut at).unwrap(), s.instance);
    }

    #[test]
    fn a_browse_gets_the_instance_and_all_it_takes_to_connect() {
        let reply = ask(&hub(), &[(SERVICE_TYPE, TYPE_PTR, false)]).unwrap();
        assert!(!reply.unicast);
        let (id, questions, answers, additionals) = read(&encode(&reply, None));
        assert_eq!((id, questions), (0, 0));
        let mut ptr = Vec::new();
        put_name(&mut ptr, &name(INSTANCE));
        assert_eq!(answers, [(SERVICE_TYPE.to_owned(), TYPE_PTR, CLASS_IN, 4500, ptr)], "shared: no cache flush");
        let (srv, txt, a) = (&additionals[0], &additionals[1], &additionals[2]);
        assert_eq!((srv.0.as_str(), srv.1, srv.2, srv.3), (INSTANCE, TYPE_SRV, CLASS_IN | TOP_BIT, 120));
        assert_eq!(srv.4[..6], [0, 0, 0, 0, 0x22, 0x56], "priority 0, weight 0, port 8790");
        assert_eq!(read_name(&srv.4, &mut 6).unwrap().join("."), HOST);
        assert_eq!((txt.0.as_str(), txt.1, txt.2, txt.3), (INSTANCE, TYPE_TXT, CLASS_IN | TOP_BIT, 4500));
        assert_eq!(*a, (HOST.to_owned(), TYPE_A, CLASS_IN | TOP_BIT, 120, vec![192, 0, 2, 50]));
        assert_eq!(additionals.len(), 3);
    }

    #[test]
    fn it_resolves_its_instance_and_host_in_any_case() {
        let s = hub();
        let types = |r: Option<Reply>| r.map(|r| (r.answers.iter().map(|x| x.rtype).collect::<Vec<_>>(), r.additionals.iter().map(|x| x.rtype).collect::<Vec<_>>()));
        assert_eq!(types(ask(&s, &[("Bedroom A1B2._bedussi._tcp.local", TYPE_SRV, false)])), Some((vec![TYPE_SRV], vec![TYPE_A])));
        assert_eq!(types(ask(&s, &[("BEDROOM a1b2._BEDUSSI._TCP.LOCAL", TYPE_TXT, false)])), Some((vec![TYPE_TXT], vec![])));
        assert_eq!(types(ask(&s, &[(INSTANCE, TYPE_ANY, false)])), Some((vec![TYPE_SRV, TYPE_TXT], vec![TYPE_A])));
        assert_eq!(types(ask(&s, &[("Bedussi-A1B2C3D4E5F6.Local", TYPE_A, false)])), Some((vec![TYPE_A], vec![])));
        // Both in one query: each record once.
        let both = ask(&s, &[(INSTANCE, TYPE_SRV, false), (HOST, TYPE_A, false)]);
        assert_eq!(types(both), Some((vec![TYPE_SRV, TYPE_A], vec![])));
        // A browser of every service type learns ours.
        let meta = ask(&s, &[(META, TYPE_PTR, false)]).unwrap();
        assert_eq!(read_name(&meta.answers[0].data, &mut 0).unwrap().join("."), SERVICE_TYPE);
    }

    #[test]
    fn it_keeps_quiet_about_what_is_not_its_own() {
        let s = hub();
        assert_eq!(ask(&s, &[("_airplay._tcp.local", TYPE_PTR, false)]), None);
        assert_eq!(ask(&s, &[("Other A1B2._bedussi._tcp.local", TYPE_SRV, false)]), None);
        assert_eq!(ask(&s, &[("eight-pod.local", TYPE_A, false)]), None, "the Pod's own name is not ours to answer");
        assert_eq!(ask(&s, &[(HOST, 28, false)]), None, "no IPv6 address");
        assert_eq!(ask(&s, &[(SERVICE_TYPE, TYPE_SRV, false)]), None);
        // A response (another hub's announcement) is not a question.
        assert_eq!(parse_query(&encode(&s.announcement(), None)), None);
    }

    #[test]
    fn a_unicast_question_is_answered_to_the_asker_alone() {
        let s = hub();
        assert!(ask(&s, &[(SERVICE_TYPE, TYPE_PTR, true)]).unwrap().unicast);
        // One asker in the packet wants the group told: the group it is.
        assert!(!ask(&s, &[(SERVICE_TYPE, TYPE_PTR, true), (HOST, TYPE_A, false)]).unwrap().unicast);
        // A question for someone else does not decide.
        assert!(ask(&s, &[(SERVICE_TYPE, TYPE_PTR, true), ("_airplay._tcp.local", TYPE_PTR, false)]).unwrap().unicast);
    }

    #[test]
    fn a_browser_that_already_has_the_answer_gets_none() {
        let s = hub();
        let asks = |ttl: u32, target: &Name| s.answer(&parse_query(&query(0, &[(SERVICE_TYPE, TYPE_PTR, false)], &[(SERVICE_TYPE, target, ttl)])).unwrap());
        assert_eq!(asks(4000, &s.instance), None);
        assert!(asks(1000, &s.instance).is_some(), "its copy is past half its life: refreshed");
        let mut other = s.instance.clone();
        other[0] = "Guest C3D4".into();
        assert!(asks(4000, &other).is_some(), "it knows another hub, not this one");
    }

    #[test]
    fn a_legacy_resolver_gets_its_id_and_question_back_and_short_ttls() {
        let s = hub();
        let q = parse_query(&query(0x1234, &[(SERVICE_TYPE, TYPE_PTR, false)], &[])).unwrap();
        let reply = s.answer(&q).unwrap();
        let (id, questions, answers, additionals) = read(&encode(&reply, Some(&q)));
        assert_eq!((id, questions), (0x1234, 1));
        for r in answers.iter().chain(&additionals) {
            assert_eq!((r.2, r.3), (CLASS_IN, 10), "{}: no cache flush, 10 s", r.0);
        }
    }

    /// The socket itself, on the loopback interface so nothing reaches the
    /// LAN: a resolver asks the group and gets its answer back.
    #[test]
    #[ignore = "binds the real mDNS port, on loopback; run by hand with --ignored"]
    fn answers_over_a_real_socket_on_loopback() {
        let lo = Ipv4Addr::LOCALHOST;
        let socket = open(lo).unwrap();
        let service = Service::new("Bedroom", FP, "0.4.0", 8790, lo);
        thread::spawn(move || serve(&socket, &service, lo));
        let asker = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP)).unwrap();
        asker.bind(&SocketAddrV4::new(lo, 0).into()).unwrap();
        asker.set_multicast_if_v4(&lo).unwrap();
        asker.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let asker: UdpSocket = asker.into();
        asker.send_to(&query(0x4242, &[(SERVICE_TYPE, TYPE_PTR, false)], &[]), (GROUP, PORT)).unwrap();
        let mut buf = [0_u8; 1500];
        let (n, _) = asker.recv_from(&mut buf).unwrap();
        let (id, questions, answers, additionals) = read(&buf[..n]);
        assert_eq!((id, questions, answers.len(), additionals.len()), (0x4242, 1, 1, 3));
    }

    #[test]
    fn the_announcement_holds_every_record() {
        let (id, questions, answers, additionals) = read(&encode(&hub().announcement(), None));
        assert_eq!((id, questions, additionals.len()), (0, 0, 0));
        let got: Vec<(&str, u16, bool)> = answers.iter().map(|r| (r.0.as_str(), r.1, r.2 & TOP_BIT != 0)).collect();
        assert_eq!(
            got,
            [
                (META, TYPE_PTR, false),
                (SERVICE_TYPE, TYPE_PTR, false),
                (INSTANCE, TYPE_SRV, true),
                (INSTANCE, TYPE_TXT, true),
                (HOST, TYPE_A, true),
            ]
        );
    }

    #[test]
    fn reads_compressed_names_as_real_queries_send_them() {
        // `_bedussi._tcp.local` PTR (QU), then `_services._dns-sd._udp` +
        // a pointer to `local` in the first name (offset 12 + 14).
        let mut p = vec![0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0];
        put_name(&mut p, &name(SERVICE_TYPE));
        p.extend_from_slice(&[0, 12, 0x80, 1]);
        for label in ["_services", "_dns-sd", "_udp"] {
            p.push(u8::try_from(label.len()).unwrap());
            p.extend_from_slice(label.as_bytes());
        }
        p.extend_from_slice(&[0xC0, 26, 0, 12, 0, 1]);
        let q = parse_query(&p).unwrap();
        assert_eq!(
            q.questions,
            [
                Question { name: name(SERVICE_TYPE), qtype: TYPE_PTR, unicast: true },
                Question { name: name(META), qtype: TYPE_PTR, unicast: false },
            ]
        );
    }

    #[test]
    fn broken_packets_are_dropped_without_a_panic() {
        let s = hub();
        let whole = query(7, &[(SERVICE_TYPE, TYPE_PTR, false), (INSTANCE, TYPE_ANY, true)], &[(SERVICE_TYPE, &s.instance, 4000)]);
        // Cut anywhere: no panic. Cut inside the questions: no query.
        for n in 0..whole.len() {
            let q = parse_query(&whole[..n]);
            if n < 12 + 21 + 4 {
                assert_eq!(q, None, "cut at {n}");
            }
            if let Some(q) = q {
                let _ = s.answer(&q);
            }
        }
        // A pointer to itself, a pointer past the end, a bad label type.
        for name in [&[0xC0, 12][..], &[0xC0, 0xFF], &[0x80, 1, 2]] {
            let mut p = vec![0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
            p.extend_from_slice(name);
            p.extend_from_slice(&[0, 12, 0, 1]);
            assert_eq!(parse_query(&p), None);
        }
        assert_eq!(parse_query(&[]), None);
        // Counts that promise more than the packet holds.
        assert_eq!(parse_query(&[0, 0, 0, 0, 0xFF, 0xFF, 0, 0, 0, 0, 0, 0]), None);
    }
}
