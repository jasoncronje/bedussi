//! A small CBOR (RFC 8949) codec.
//!
//! The crate needs two things a general CBOR library does not give directly:
//! telling "this item is not finished yet" apart from "these bytes are wrong",
//! and keeping any value it does not understand. So it carries its own codec.
//!
//! Decoding accepts everything RFC 8949 allows: all integer widths, definite and
//! indefinite lengths, tags, half, single and double floats, and simple values.
//! Indefinite-length items are decoded into their definite form, and every float
//! is held as an `f64`, so re-encoding a value gives the same value but not
//! always the same bytes.

use std::fmt;

/// Deepest nesting accepted. The hub's records are at most three levels deep;
/// the limit only stops a damaged file from overflowing the stack.
const MAX_DEPTH: usize = 64;

/// A decoded CBOR value. Maps keep their keys in the order they were read.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// Major types 0 and 1. `i128` holds the full range, -2^64 to 2^64 - 1.
    Integer(i128),
    Bytes(Vec<u8>),
    Text(String),
    Array(Vec<Value>),
    Map(Vec<(Value, Value)>),
    Tag(u64, Box<Value>),
    Bool(bool),
    Null,
    Undefined,
    /// Simple values other than false, true, null and undefined.
    Simple(u8),
    Float(f64),
}

impl Value {
    /// Shorthand for a text value.
    pub fn text(s: impl Into<String>) -> Self {
        Value::Text(s.into())
    }

    pub fn as_text(&self) -> Option<&str> {
        match self {
            Value::Text(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            Value::Bytes(b) => Some(b),
            _ => None,
        }
    }

    pub fn as_i128(&self) -> Option<i128> {
        match self {
            Value::Integer(i) => Some(*i),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        self.as_i128().and_then(|i| i64::try_from(i).ok())
    }

    pub fn as_u64(&self) -> Option<u64> {
        self.as_i128().and_then(|i| u64::try_from(i).ok())
    }

    /// An integer or a float, as `f64`.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Float(f) => Some(*f),
            Value::Integer(i) => Some(*i as f64),
            _ => None,
        }
    }

    pub fn as_map(&self) -> Option<&[(Value, Value)]> {
        match self {
            Value::Map(m) => Some(m),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(a) => Some(a),
            _ => None,
        }
    }

    /// The value of the first entry with text key `key`, if this is a map.
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.as_map()?
            .iter()
            .find(|(k, _)| k.as_text() == Some(key))
            .map(|(_, v)| v)
    }
}

/// Why a buffer could not be decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CborError {
    /// The bytes so far are a valid start of an item, but it is not finished.
    /// More bytes may complete it.
    Incomplete,
    /// The bytes can never be valid CBOR, whatever follows.
    Malformed(&'static str),
}

impl fmt::Display for CborError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CborError::Incomplete => f.write_str("incomplete CBOR item"),
            CborError::Malformed(why) => write!(f, "malformed CBOR: {why}"),
        }
    }
}

impl std::error::Error for CborError {}

/// Decodes the first item in `buf`. Returns it and the number of bytes it used.
pub fn decode_prefix(buf: &[u8]) -> Result<(Value, usize), CborError> {
    let mut d = Decoder { buf, pos: 0 };
    let v = d.item(0)?;
    Ok((v, d.pos))
}

/// Decodes `buf` as exactly one item. Extra bytes after it are an error.
pub fn decode_exact(buf: &[u8]) -> Result<Value, CborError> {
    let (v, used) = decode_prefix(buf)?;
    if used != buf.len() {
        return Err(CborError::Malformed("trailing bytes after the item"));
    }
    Ok(v)
}

/// What the head of an item said.
enum Head {
    /// Major type and argument.
    Definite(u8, u64),
    /// Major type with additional information 31.
    Indefinite(u8),
    /// The "break" stop code, 0xff.
    Break,
    /// A float of major type 7.
    Float(f64),
}

struct Decoder<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl Decoder<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], CborError> {
        let end = self.pos.checked_add(n).ok_or(CborError::Incomplete)?;
        if end > self.buf.len() {
            return Err(CborError::Incomplete);
        }
        let s = &self.buf[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    fn byte(&mut self) -> Result<u8, CborError> {
        Ok(self.take(1)?[0])
    }

    fn uint(&mut self, n: usize) -> Result<u64, CborError> {
        Ok(self
            .take(n)?
            .iter()
            .fold(0u64, |acc, b| (acc << 8) | u64::from(*b)))
    }

    fn head(&mut self) -> Result<Head, CborError> {
        let initial = self.byte()?;
        let major = initial >> 5;
        let info = initial & 0x1f;
        if major == 7 {
            return match info {
                0..=23 => Ok(Head::Definite(7, u64::from(info))),
                24 => {
                    let v = self.byte()?;
                    if v < 32 {
                        return Err(CborError::Malformed("two-byte simple value below 32"));
                    }
                    Ok(Head::Definite(7, u64::from(v)))
                }
                25 => {
                    let bits = self.uint(2)? as u16;
                    Ok(Head::Float(f16_to_f64(bits)))
                }
                26 => Ok(Head::Float(f64::from(f32::from_bits(self.uint(4)? as u32)))),
                27 => Ok(Head::Float(f64::from_bits(self.uint(8)?))),
                31 => Ok(Head::Break),
                _ => Err(CborError::Malformed("reserved additional information")),
            };
        }
        let arg = match info {
            0..=23 => u64::from(info),
            24 => self.uint(1)?,
            25 => self.uint(2)?,
            26 => self.uint(4)?,
            27 => self.uint(8)?,
            31 if (2..=5).contains(&major) => return Ok(Head::Indefinite(major)),
            31 => {
                return Err(CborError::Malformed(
                    "indefinite length on an integer or tag",
                ));
            }
            _ => return Err(CborError::Malformed("reserved additional information")),
        };
        Ok(Head::Definite(major, arg))
    }

    fn len(&self, arg: u64) -> Result<usize, CborError> {
        // A length longer than memory can hold can never complete.
        usize::try_from(arg).map_err(|_| CborError::Malformed("length does not fit in memory"))
    }

    fn item(&mut self, depth: usize) -> Result<Value, CborError> {
        if depth > MAX_DEPTH {
            return Err(CborError::Malformed("nested too deeply"));
        }
        match self.head()? {
            Head::Break => Err(CborError::Malformed("unexpected break")),
            Head::Float(f) => Ok(Value::Float(f)),
            Head::Indefinite(major) => self.indefinite(major, depth),
            Head::Definite(major, arg) => match major {
                0 => Ok(Value::Integer(i128::from(arg))),
                1 => Ok(Value::Integer(-1 - i128::from(arg))),
                2 => {
                    let n = self.len(arg)?;
                    Ok(Value::Bytes(self.take(n)?.to_vec()))
                }
                3 => {
                    let n = self.len(arg)?;
                    let s = std::str::from_utf8(self.take(n)?)
                        .map_err(|_| CborError::Malformed("text is not UTF-8"))?;
                    Ok(Value::Text(s.to_owned()))
                }
                4 => {
                    let n = self.len(arg)?;
                    // Never trust a count for allocation: each item is at least one byte.
                    let mut items = Vec::with_capacity(n.min(self.buf.len() - self.pos));
                    for _ in 0..n {
                        items.push(self.item(depth + 1)?);
                    }
                    Ok(Value::Array(items))
                }
                5 => {
                    let n = self.len(arg)?;
                    let mut entries = Vec::with_capacity(n.min(self.buf.len() - self.pos));
                    for _ in 0..n {
                        let k = self.item(depth + 1)?;
                        let v = self.item(depth + 1)?;
                        entries.push((k, v));
                    }
                    Ok(Value::Map(entries))
                }
                6 => Ok(Value::Tag(arg, Box::new(self.item(depth + 1)?))),
                _ => Ok(match arg {
                    20 => Value::Bool(false),
                    21 => Value::Bool(true),
                    22 => Value::Null,
                    23 => Value::Undefined,
                    other => Value::Simple(other as u8),
                }),
            },
        }
    }

    /// Returns true and consumes the byte if the next byte is a break.
    fn at_break(&mut self) -> Result<bool, CborError> {
        match self.buf.get(self.pos) {
            None => Err(CborError::Incomplete),
            Some(0xff) => {
                self.pos += 1;
                Ok(true)
            }
            Some(_) => Ok(false),
        }
    }

    fn indefinite(&mut self, major: u8, depth: usize) -> Result<Value, CborError> {
        match major {
            2 | 3 => {
                let mut out = Vec::new();
                while !self.at_break()? {
                    match self.head()? {
                        Head::Definite(m, arg) if m == major => {
                            let n = self.len(arg)?;
                            out.extend_from_slice(self.take(n)?);
                        }
                        _ => return Err(CborError::Malformed("bad chunk in indefinite string")),
                    }
                }
                if major == 2 {
                    Ok(Value::Bytes(out))
                } else {
                    String::from_utf8(out)
                        .map(Value::Text)
                        .map_err(|_| CborError::Malformed("text is not UTF-8"))
                }
            }
            4 => {
                let mut items = Vec::new();
                while !self.at_break()? {
                    items.push(self.item(depth + 1)?);
                }
                Ok(Value::Array(items))
            }
            _ => {
                let mut entries = Vec::new();
                while !self.at_break()? {
                    let k = self.item(depth + 1)?;
                    if self.at_break()? {
                        return Err(CborError::Malformed("map key without a value"));
                    }
                    let v = self.item(depth + 1)?;
                    entries.push((k, v));
                }
                Ok(Value::Map(entries))
            }
        }
    }
}

/// IEEE 754 half precision to `f64`.
fn f16_to_f64(bits: u16) -> f64 {
    let sign = if bits & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exp = i32::from((bits >> 10) & 0x1f);
    let mant = f64::from(bits & 0x3ff);
    let magnitude = match exp {
        0 => mant * 2f64.powi(-24),
        31 if mant == 0.0 => f64::INFINITY,
        31 => f64::NAN,
        e => (1.0 + mant / 1024.0) * 2f64.powi(e - 15),
    };
    sign * magnitude
}

/// Encodes a value, always with definite lengths and the shortest integer heads.
/// Floats are written as doubles.
pub fn encode(value: &Value) -> Vec<u8> {
    let mut out = Vec::new();
    encode_into(value, &mut out);
    out
}

/// Appends the encoding of `value` to `out`.
pub fn encode_into(value: &Value, out: &mut Vec<u8>) {
    match value {
        Value::Integer(i) => {
            if *i >= 0 {
                head(0, *i as u64, out);
            } else {
                head(1, (-1 - *i) as u64, out);
            }
        }
        Value::Bytes(b) => {
            head(2, b.len() as u64, out);
            out.extend_from_slice(b);
        }
        Value::Text(s) => {
            head(3, s.len() as u64, out);
            out.extend_from_slice(s.as_bytes());
        }
        Value::Array(items) => {
            head(4, items.len() as u64, out);
            for v in items {
                encode_into(v, out);
            }
        }
        Value::Map(entries) => {
            head(5, entries.len() as u64, out);
            for (k, v) in entries {
                encode_into(k, out);
                encode_into(v, out);
            }
        }
        Value::Tag(tag, inner) => {
            head(6, *tag, out);
            encode_into(inner, out);
        }
        Value::Bool(false) => out.push(0xf4),
        Value::Bool(true) => out.push(0xf5),
        Value::Null => out.push(0xf6),
        Value::Undefined => out.push(0xf7),
        Value::Simple(v) => head(7, u64::from(*v), out),
        Value::Float(f) => {
            out.push(0xfb);
            out.extend_from_slice(&f.to_bits().to_be_bytes());
        }
    }
}

fn head(major: u8, arg: u64, out: &mut Vec<u8>) {
    let m = major << 5;
    if arg < 24 {
        out.push(m | arg as u8);
    } else if arg <= 0xff {
        out.extend_from_slice(&[m | 24, arg as u8]);
    } else if arg <= 0xffff {
        out.push(m | 25);
        out.extend_from_slice(&(arg as u16).to_be_bytes());
    } else if arg <= 0xffff_ffff {
        out.push(m | 26);
        out.extend_from_slice(&(arg as u32).to_be_bytes());
    } else {
        out.push(m | 27);
        out.extend_from_slice(&arg.to_be_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip(v: Value) {
        let bytes = encode(&v);
        assert_eq!(decode_exact(&bytes), Ok(v));
    }

    #[test]
    fn integers_of_every_width() {
        for i in [
            0i128,
            1,
            23,
            24,
            255,
            256,
            65535,
            65536,
            u32::MAX as i128,
            u32::MAX as i128 + 1,
            u64::MAX as i128,
            -1,
            -24,
            -25,
            -256,
            -257,
            -(u64::MAX as i128) - 1,
        ] {
            roundtrip(Value::Integer(i));
        }
    }

    #[test]
    fn known_encodings() {
        // Examples from RFC 8949 appendix A.
        assert_eq!(decode_exact(&[0x18, 0x64]), Ok(Value::Integer(100)));
        assert_eq!(decode_exact(&[0x39, 0x03, 0xe7]), Ok(Value::Integer(-1000)));
        assert_eq!(decode_exact(&[0xf9, 0x3c, 0x00]), Ok(Value::Float(1.0)));
        assert_eq!(decode_exact(&[0xf9, 0xc4, 0x00]), Ok(Value::Float(-4.0)));
        assert_eq!(
            decode_exact(&[0xf9, 0x00, 0x01]),
            Ok(Value::Float(5.960464477539063e-8))
        );
        assert_eq!(
            decode_exact(&[0xf9, 0x7c, 0x00]),
            Ok(Value::Float(f64::INFINITY))
        );
        assert_eq!(
            decode_exact(&[0xfa, 0x47, 0xc3, 0x50, 0x00]),
            Ok(Value::Float(100000.0))
        );
        assert_eq!(decode_exact(&[0xf8, 0xff]), Ok(Value::Simple(255)));
        assert_eq!(
            decode_exact(&[0xc1, 0x1a, 0x51, 0x4b, 0x67, 0xb0]),
            Ok(Value::Tag(1, Box::new(Value::Integer(1363896240))))
        );
    }

    #[test]
    fn indefinite_lengths() {
        // (_ h'0102', h'030405')
        assert_eq!(
            decode_exact(&[0x5f, 0x42, 1, 2, 0x43, 3, 4, 5, 0xff]),
            Ok(Value::Bytes(vec![1, 2, 3, 4, 5]))
        );
        // {_ "a": 1, "b": [_ 2, 3]}
        assert_eq!(
            decode_exact(&[
                0xbf, 0x61, b'a', 0x01, 0x61, b'b', 0x9f, 0x02, 0x03, 0xff, 0xff
            ]),
            Ok(Value::Map(vec![
                (Value::text("a"), Value::Integer(1)),
                (
                    Value::text("b"),
                    Value::Array(vec![Value::Integer(2), Value::Integer(3)])
                ),
            ]))
        );
        // (_ "strea", "ming")
        assert_eq!(
            decode_exact(&[
                0x7f, 0x65, b's', b't', b'r', b'e', b'a', 0x64, b'm', b'i', b'n', b'g', 0xff
            ]),
            Ok(Value::text("streaming"))
        );
    }

    #[test]
    fn nested_values_roundtrip() {
        roundtrip(Value::Map(vec![
            (Value::text("type"), Value::text("x")),
            (
                Value::Integer(7),
                Value::Array(vec![Value::Null, Value::Bool(true)]),
            ),
            (Value::text("f"), Value::Float(-12.5)),
            (Value::text("b"), Value::Bytes(vec![0; 300])),
            (Value::text("t"), Value::Tag(42, Box::new(Value::Undefined))),
            (Value::text("s"), Value::Simple(99)),
        ]));
    }

    #[test]
    fn every_prefix_is_incomplete() {
        let bytes = encode(&Value::Map(vec![
            (Value::text("seq"), Value::Integer(1 << 40)),
            (Value::text("data"), Value::Bytes(vec![9; 70000])),
            (Value::text("f"), Value::Float(1.5)),
        ]));
        for cut in 0..bytes.len() {
            assert_eq!(
                decode_prefix(&bytes[..cut]),
                Err(CborError::Incomplete),
                "cut {cut}"
            );
        }
        assert!(decode_prefix(&bytes).is_ok());
    }

    #[test]
    fn malformed_inputs() {
        for bad in [
            &[0x1c][..],               // reserved info
            &[0xff],                   // lone break
            &[0x1f],                   // indefinite integer
            &[0x62, 0xff, 0xfe],       // bad UTF-8
            &[0xf8, 0x10],             // two-byte simple below 32
            &[0x5f, 0x61, b'a', 0xff], // text chunk in a byte string
            &[0xbf, 0x01, 0xff],       // key without value
        ] {
            assert!(
                matches!(decode_prefix(bad), Err(CborError::Malformed(_))),
                "{bad:02x?}"
            );
        }
        assert!(matches!(
            decode_exact(&[0x01, 0x02]),
            Err(CborError::Malformed(_))
        ));
    }

    #[test]
    fn deep_nesting_is_refused() {
        let bytes = vec![0x81; 10_000];
        assert!(matches!(
            decode_prefix(&bytes),
            Err(CborError::Malformed(_))
        ));
    }

    #[test]
    fn huge_declared_count_does_not_allocate() {
        // An array claiming 2^63 items, with one present.
        let mut bytes = vec![0x9b];
        bytes.extend_from_slice(&(1u64 << 63).to_be_bytes());
        bytes.push(0x01);
        assert_eq!(decode_prefix(&bytes), Err(CborError::Incomplete));
    }

    #[test]
    fn map_lookup() {
        let v = Value::Map(vec![(Value::text("a"), Value::Integer(-3))]);
        assert_eq!(v.get("a").and_then(Value::as_i64), Some(-3));
        assert_eq!(v.get("b"), None);
        assert_eq!(Value::Integer(5).as_f64(), Some(5.0));
    }
}
