//! A small MQTT 3.1.1 client: what the bridge needs and nothing else.
//!
//! QoS 0 publish and subscribe, a QoS 1 retained last will, keepalive, plain
//! TCP or TLS through the rustls the API already uses. Written here rather
//! than taken from a crate: the MQTT crates bring an async runtime or their
//! own TLS stack, and this is a few hundred lines on the Pod's small CPU.

use std::io::{self, ErrorKind, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName};
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};

/// Where the hub's Linux keeps the public CA bundle, tried in order.
const SYSTEM_CAS: &[&str] = &[
    "/etc/ssl/certs/ca-certificates.crt",
    "/etc/ssl/cert.pem",
    "/etc/pki/tls/certs/ca-bundle.crt",
];

/// The largest packet the hub accepts from the broker. Commands are short;
/// anything bigger is someone else's traffic and is skipped.
const MAX_PACKET: usize = 64 * 1024;

/// What to connect with. Never logged: it holds the password.
pub struct Options<'a> {
    pub host: &'a str,
    pub port: u16,
    pub tls: bool,
    /// PEM certificates to trust instead of the system bundle.
    pub ca_cert: Option<&'a str>,
    pub client_id: &'a str,
    pub username: Option<&'a str>,
    pub password: Option<&'a str>,
    pub keepalive: Duration,
    /// Published (retained, QoS 1) by the broker if the hub goes away.
    pub will: Option<(&'a str, &'a [u8])>,
}

/// A packet from the broker that the bridge cares about.
#[derive(Debug, PartialEq, Eq)]
pub enum Incoming {
    Publish { topic: String, payload: Vec<u8>, retained: bool },
    /// CONNACK, SUBACK, PINGRESP and the rest: proof the link is alive.
    Other,
}

enum Stream {
    Plain(TcpStream),
    Tls(Box<StreamOwned<ClientConnection, TcpStream>>),
}

impl Stream {
    fn tcp(&self) -> &TcpStream {
        match self {
            Stream::Plain(s) => s,
            Stream::Tls(s) => &s.sock,
        }
    }
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Stream::Plain(s) => s.read(buf),
            Stream::Tls(s) => s.read(buf),
        }
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Stream::Plain(s) => s.write(buf),
            Stream::Tls(s) => s.write(buf),
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        match self {
            Stream::Plain(s) => s.flush(),
            Stream::Tls(s) => s.flush(),
        }
    }
}

pub struct Client {
    stream: Stream,
    /// Bytes read but not yet a whole packet.
    buf: Vec<u8>,
    next_id: u16,
    last_sent: Instant,
    last_heard: Instant,
    last_ping: Instant,
    keepalive: Duration,
}

fn bad(msg: impl Into<String>) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, msg.into())
}

/// MQTT's variable-length "remaining length".
fn put_len(out: &mut Vec<u8>, mut n: usize) {
    loop {
        let mut b = u8::try_from(n % 128).unwrap_or(0);
        n /= 128;
        if n > 0 {
            b |= 0x80;
        }
        out.push(b);
        if n == 0 {
            break;
        }
    }
}

fn put_str(out: &mut Vec<u8>, s: &[u8]) -> io::Result<()> {
    let n = u16::try_from(s.len()).map_err(|_| bad("string too long for MQTT"))?;
    out.extend_from_slice(&n.to_be_bytes());
    out.extend_from_slice(s);
    Ok(())
}

fn packet(kind: u8, body: &[u8]) -> Vec<u8> {
    let mut out = vec![kind];
    put_len(&mut out, body.len());
    out.extend_from_slice(body);
    out
}

/// The CONNECT packet.
pub fn connect_packet(o: &Options) -> io::Result<Vec<u8>> {
    let mut flags = 0x02; // clean session
    if o.will.is_some() {
        flags |= 0x04 | 0x08 | 0x20; // will, QoS 1, retained
    }
    if o.username.is_some() {
        flags |= 0x80;
    }
    if o.password.is_some() {
        flags |= 0x40;
    }
    let mut body = Vec::new();
    put_str(&mut body, b"MQTT")?;
    body.push(4); // 3.1.1
    body.push(flags);
    let keepalive = u16::try_from(o.keepalive.as_secs()).unwrap_or(u16::MAX);
    body.extend_from_slice(&keepalive.to_be_bytes());
    put_str(&mut body, o.client_id.as_bytes())?;
    if let Some((topic, msg)) = o.will {
        put_str(&mut body, topic.as_bytes())?;
        put_str(&mut body, msg)?;
    }
    if let Some(u) = o.username {
        put_str(&mut body, u.as_bytes())?;
    }
    if let Some(p) = o.password {
        put_str(&mut body, p.as_bytes())?;
    }
    Ok(packet(0x10, &body))
}

/// A QoS 0 PUBLISH.
pub fn publish_packet(topic: &str, payload: &[u8], retain: bool) -> io::Result<Vec<u8>> {
    let mut body = Vec::with_capacity(topic.len() + payload.len() + 2);
    put_str(&mut body, topic.as_bytes())?;
    body.extend_from_slice(payload);
    Ok(packet(0x30 | u8::from(retain), &body))
}

fn subscribe_packet(id: u16, filters: &[&str]) -> io::Result<Vec<u8>> {
    let mut body = id.to_be_bytes().to_vec();
    for f in filters {
        put_str(&mut body, f.as_bytes())?;
        body.push(0); // QoS 0
    }
    Ok(packet(0x82, &body))
}

/// Splits one whole packet off the front of `buf`: (first byte, body, size).
/// None while the packet is still arriving.
pub fn split(buf: &[u8]) -> io::Result<Option<(u8, &[u8], usize)>> {
    let Some(&kind) = buf.first() else { return Ok(None) };
    let mut len = 0usize;
    let mut shift = 0;
    let mut i = 1;
    loop {
        let Some(&b) = buf.get(i) else { return Ok(None) };
        len |= usize::from(b & 0x7f) << shift;
        i += 1;
        if b & 0x80 == 0 {
            break;
        }
        shift += 7;
        if shift > 21 {
            return Err(bad("bad MQTT length"));
        }
    }
    if buf.len() < i + len {
        return Ok(None);
    }
    Ok(Some((kind, &buf[i..i + len], i + len)))
}

/// Reads a PUBLISH body (any QoS; the hub subscribes at QoS 0).
pub fn parse_publish(kind: u8, body: &[u8]) -> io::Result<Incoming> {
    let n = usize::from(u16::from_be_bytes([*body.first().ok_or_else(|| bad("short PUBLISH"))?, *body.get(1).ok_or_else(|| bad("short PUBLISH"))?]));
    let topic = body.get(2..2 + n).ok_or_else(|| bad("short PUBLISH"))?;
    let mut rest = 2 + n;
    if (kind >> 1) & 0x03 > 0 {
        rest += 2; // packet id
    }
    let payload = body.get(rest..).ok_or_else(|| bad("short PUBLISH"))?;
    Ok(Incoming::Publish {
        topic: String::from_utf8_lossy(topic).into_owned(),
        payload: payload.to_vec(),
        retained: kind & 1 == 1,
    })
}

/// Why the broker turned the hub away (CONNACK return codes).
#[must_use]
pub fn refusal(code: u8) -> &'static str {
    match code {
        1 => "the broker does not speak MQTT 3.1.1",
        2 => "the broker refused the client id",
        3 => "the broker is unavailable",
        4 => "wrong username or password",
        5 => "not authorized: check the username and password",
        _ => "the broker refused the connection",
    }
}

fn tls_config(ca_cert: Option<&str>) -> io::Result<Arc<ClientConfig>> {
    let mut roots = RootCertStore::empty();
    let pem = match ca_cert {
        Some(pem) => pem.as_bytes().to_vec(),
        None => SYSTEM_CAS
            .iter()
            .find_map(|p| std::fs::read(p).ok())
            .ok_or_else(|| bad("no CA bundle on this system; set caCert"))?,
    };
    for cert in CertificateDer::pem_slice_iter(&pem) {
        let cert = cert.map_err(|e| bad(format!("caCert: {e}")))?;
        // A bundle can hold certificates webpki can't use; skip those.
        let _ = roots.add(cert);
    }
    if roots.is_empty() {
        return Err(bad("caCert holds no usable certificate"));
    }
    // ring, as for the API's server side (`crate::tls`).
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let cfg = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(io::Error::other)?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Arc::new(cfg))
}

impl Client {
    /// Connects and waits for the broker's CONNACK.
    pub fn connect(o: &Options) -> io::Result<Client> {
        // Every address the name has, in order: `localhost` is often ::1
        // first while the broker listens on 127.0.0.1 only.
        let mut last = bad(format!("cannot resolve {}", o.host));
        let mut tcp = None;
        for addr in (o.host, o.port).to_socket_addrs()? {
            match TcpStream::connect_timeout(&addr, Duration::from_secs(10)) {
                Ok(t) => {
                    tcp = Some(t);
                    break;
                }
                Err(e) => last = e,
            }
        }
        let tcp = tcp.ok_or(last)?;
        tcp.set_nodelay(true)?;
        tcp.set_write_timeout(Some(Duration::from_secs(10)))?;
        let stream = if o.tls {
            let name = ServerName::try_from(o.host.to_owned()).map_err(|e| bad(format!("host: {e}")))?;
            let conn = ClientConnection::new(tls_config(o.ca_cert)?, name).map_err(io::Error::other)?;
            Stream::Tls(Box::new(StreamOwned::new(conn, tcp)))
        } else {
            Stream::Plain(tcp)
        };
        let now = Instant::now();
        let mut c = Client { stream, buf: Vec::new(), next_id: 1, last_sent: now, last_heard: now, last_ping: now, keepalive: o.keepalive };
        c.send(&connect_packet(o)?)?;
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if Instant::now() > deadline {
                return Err(io::Error::new(ErrorKind::TimedOut, "no answer from the broker"));
            }
            if let Some((kind, body)) = c.next_raw(Duration::from_secs(1))? {
                if kind != 0x20 || body.len() < 2 {
                    return Err(bad("the broker did not answer CONNECT"));
                }
                if body[1] != 0 {
                    return Err(io::Error::new(ErrorKind::PermissionDenied, refusal(body[1])));
                }
                return Ok(c);
            }
        }
    }

    fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.stream.write_all(bytes)?;
        self.stream.flush()?;
        self.last_sent = Instant::now();
        Ok(())
    }

    pub fn publish(&mut self, topic: &str, payload: &[u8], retain: bool) -> io::Result<()> {
        self.send(&publish_packet(topic, payload, retain)?)
    }

    pub fn subscribe(&mut self, filters: &[&str]) -> io::Result<()> {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        self.send(&subscribe_packet(id, filters)?)
    }

    pub fn disconnect(mut self) {
        let _ = self.send(&[0xe0, 0]);
    }

    /// Sends PINGREQ when quiet, and fails when the broker has been silent
    /// for one and a half keepalives.
    pub fn keep_alive(&mut self) -> io::Result<()> {
        if self.last_heard.elapsed() > self.keepalive + self.keepalive / 2 {
            return Err(io::Error::new(ErrorKind::TimedOut, "the broker stopped answering"));
        }
        if needs_ping(self.keepalive, self.last_sent.elapsed(), self.last_heard.elapsed(), self.last_ping.elapsed()) {
            self.send(&[0xc0, 0])?;
            self.last_ping = Instant::now();
        }
        Ok(())
    }

    /// The next packet, waiting up to `wait`. None when nothing came.
    pub fn next(&mut self, wait: Duration) -> io::Result<Option<Incoming>> {
        let Some((kind, body)) = self.next_raw(wait)? else { return Ok(None) };
        if kind >> 4 == 3 {
            return parse_publish(kind, &body).map(Some);
        }
        Ok(Some(Incoming::Other))
    }

    fn next_raw(&mut self, wait: Duration) -> io::Result<Option<(u8, Vec<u8>)>> {
        loop {
            if let Some((kind, body, used)) = split(&self.buf)? {
                let out = (kind, body.to_vec());
                self.buf.drain(..used);
                self.last_heard = Instant::now();
                return Ok(Some(out));
            }
            if self.buf.len() > MAX_PACKET + 8 {
                return Err(bad("packet too large"));
            }
            self.stream.tcp().set_read_timeout(Some(wait.max(Duration::from_millis(10))))?;
            let mut chunk = [0u8; 4096];
            match self.stream.read(&mut chunk) {
                Ok(0) => return Err(io::Error::new(ErrorKind::UnexpectedEof, "the broker closed the connection")),
                Ok(n) => self.buf.extend_from_slice(&chunk[..n]),
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => return Ok(None),
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
    }
}

/// Whether to send PINGREQ now. Ping when we have sent nothing for half a
/// keepalive, and also when the broker has said nothing for half a keepalive:
/// a hub that publishes state every few seconds never goes quiet, and QoS 0
/// publishes get no reply, so without the second rule the broker's silence
/// reads as a dead link after one and a half keepalives (the ~90 s reconnects).
/// At most one ping per half keepalive.
fn needs_ping(keepalive: Duration, since_sent: Duration, since_heard: Duration, since_ping: Duration) -> bool {
    let half = keepalive / 2;
    since_sent >= half || (since_heard >= half && since_ping >= half)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_round_trip() {
        for n in [0usize, 1, 127, 128, 16_383, 16_384, 2_097_151] {
            let mut p = vec![0x30];
            put_len(&mut p, n);
            let header = p.len();
            p.resize(header + n, 0);
            let (kind, body, used) = split(&p).unwrap().unwrap();
            assert_eq!((kind, body.len(), used), (0x30, n, header + n));
            assert_eq!(split(&p[..p.len() - 1]).unwrap(), None, "{n}");
        }
        assert!(split(&[0x30, 0xff, 0xff, 0xff, 0xff, 0x01]).is_err());
    }

    #[test]
    fn connect_packet_carries_will_and_login() {
        let o = Options {
            host: "192.168.1.50",
            port: 1883,
            tls: false,
            ca_cert: None,
            client_id: "bedussi_x",
            username: Some("alex"),
            password: Some("pw"),
            keepalive: Duration::from_secs(60),
            will: Some(("b/availability", b"offline")),
        };
        let p = connect_packet(&o).unwrap();
        let (kind, body, _) = split(&p).unwrap().unwrap();
        assert_eq!(kind, 0x10);
        assert_eq!(&body[..7], b"\0\x04MQTT\x04");
        assert_eq!(body[7], 0x80 | 0x40 | 0x20 | 0x08 | 0x04 | 0x02);
        assert_eq!(&body[8..10], &[0, 60]);
        assert!(body.ends_with(b"\0\x04alex\0\x02pw"));
    }

    #[test]
    fn publish_round_trips() {
        let p = publish_packet("a/b", b"on", true).unwrap();
        let (kind, body, _) = split(&p).unwrap().unwrap();
        assert_eq!(kind, 0x31);
        assert_eq!(parse_publish(kind, body).unwrap(), Incoming::Publish { topic: "a/b".into(), payload: b"on".to_vec(), retained: true });
        // QoS 1 carries a packet id before the payload.
        let qos1 = [0x32, 9, 0, 3, b'a', b'/', b'b', 0, 7, b'o', b'n'];
        let (kind, body, _) = split(&qos1).unwrap().unwrap();
        assert_eq!(parse_publish(kind, body).unwrap(), Incoming::Publish { topic: "a/b".into(), payload: b"on".to_vec(), retained: false });
        assert!(parse_publish(0x30, &[0, 9, b'a']).is_err());
    }

    #[test]
    fn pings_a_silent_broker_even_while_publishing() {
        let ka = Duration::from_secs(60);
        let s = Duration::from_secs;
        // Publishing every second, broker silent for 31 s: ping.
        assert!(needs_ping(ka, s(1), s(31), s(31)));
        // Just pinged: wait for the answer, don't flood.
        assert!(!needs_ping(ka, s(0), s(40), s(5)));
        // Broker answered recently and we're publishing: nothing to do.
        assert!(!needs_ping(ka, s(1), s(10), s(40)));
        // Quiet on our side: ping as before.
        assert!(needs_ping(ka, s(30), s(0), s(0)));
    }
}
