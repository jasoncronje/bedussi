//! A small CBOR (RFC 8949) codec, enough for the protocol's payloads.
//!
//! The payloads are tiny maps with short text keys, so this keeps a generic
//! [`Value`] tree instead of pulling in a serde-based crate. Decoding accepts
//! everything RFC 8949 allows except nesting deeper than [`MAX_DEPTH`].
//! Encoding writes definite lengths and the shortest integer form, which is
//! what the Node `cbor` package free-sleep uses does for these payloads.
//! Map entries keep their order in both directions.

use std::fmt;

/// Deepest nesting [`decode`] accepts, so hostile input cannot exhaust the stack.
pub const MAX_DEPTH: usize = 32;

/// One CBOR data item.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// Major type 0: a non-negative integer.
    Unsigned(u64),
    /// Major type 1: the integer `-1 - n`.
    Negative(u64),
    /// Major type 2.
    Bytes(Vec<u8>),
    /// Major type 3.
    Text(String),
    /// Major type 4.
    Array(Vec<Value>),
    /// Major type 5, entries in wire order. Duplicate keys are kept.
    Map(Vec<(Value, Value)>),
    /// Major type 6.
    Tag(u64, Box<Value>),
    Bool(bool),
    Null,
    Undefined,
    /// Any other simple value.
    Simple(u8),
    /// Half, single or double precision float, widened.
    Float(f64),
}

impl Value {
    /// An integer in the smallest CBOR form.
    pub fn int(n: i64) -> Value {
        if n >= 0 {
            Value::Unsigned(n as u64)
        } else {
            Value::Negative(!(n as u64))
        }
    }

    /// A text value.
    pub fn text(s: impl Into<String>) -> Value {
        Value::Text(s.into())
    }

    /// The integer, if this is one that fits in an `i64`.
    pub fn as_i64(&self) -> Option<i64> {
        match *self {
            Value::Unsigned(n) => i64::try_from(n).ok(),
            Value::Negative(n) => i64::try_from(n).ok().map(|n| -1 - n),
            _ => None,
        }
    }

    /// The text, if this is a text value.
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Value::Text(s) => Some(s),
            _ => None,
        }
    }

    /// The entries, if this is a map.
    pub fn as_map(&self) -> Option<&[(Value, Value)]> {
        match self {
            Value::Map(m) => Some(m),
            _ => None,
        }
    }
}

/// Encodes one value.
pub fn encode(value: &Value) -> Vec<u8> {
    let mut out = Vec::new();
    encode_into(value, &mut out);
    out
}

fn head(major: u8, arg: u64, out: &mut Vec<u8>) {
    let m = major << 5;
    if arg < 24 {
        out.push(m | arg as u8);
    } else if let Ok(a) = u8::try_from(arg) {
        out.extend_from_slice(&[m | 24, a]);
    } else if let Ok(a) = u16::try_from(arg) {
        out.push(m | 25);
        out.extend_from_slice(&a.to_be_bytes());
    } else if let Ok(a) = u32::try_from(arg) {
        out.push(m | 26);
        out.extend_from_slice(&a.to_be_bytes());
    } else {
        out.push(m | 27);
        out.extend_from_slice(&arg.to_be_bytes());
    }
}

fn encode_into(value: &Value, out: &mut Vec<u8>) {
    match value {
        Value::Unsigned(n) => head(0, *n, out),
        Value::Negative(n) => head(1, *n, out),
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
            for item in items {
                encode_into(item, out);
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
        Value::Simple(n) => {
            if *n < 24 {
                out.push(0xe0 | n);
            } else {
                out.extend_from_slice(&[0xf8, *n]);
            }
        }
        Value::Float(f) => {
            let single = *f as f32;
            if f64::from(single) == *f || f.is_nan() {
                out.push(0xfa);
                out.extend_from_slice(&single.to_be_bytes());
            } else {
                out.push(0xfb);
                out.extend_from_slice(&f.to_be_bytes());
            }
        }
    }
}

/// Decodes exactly one value that fills the whole input.
pub fn decode(bytes: &[u8]) -> Result<Value, CborError> {
    let (value, used) = decode_prefix(bytes)?;
    if used != bytes.len() {
        return Err(CborError::TrailingBytes(bytes.len() - used));
    }
    Ok(value)
}

/// Decodes one value from the start of the input and returns how many bytes it used.
pub fn decode_prefix(bytes: &[u8]) -> Result<(Value, usize), CborError> {
    let mut d = Decoder { bytes, pos: 0 };
    let v = d.item(0)?;
    Ok((v, d.pos))
}

struct Decoder<'a> {
    bytes: &'a [u8],
    pos: usize,
}

/// What follows an initial byte.
enum Arg {
    Value(u64),
    Indefinite,
}

impl Decoder<'_> {
    fn byte(&mut self) -> Result<u8, CborError> {
        let b = *self.bytes.get(self.pos).ok_or(CborError::UnexpectedEnd)?;
        self.pos += 1;
        Ok(b)
    }

    fn take(&mut self, n: u64) -> Result<&[u8], CborError> {
        let n = usize::try_from(n).map_err(|_| CborError::UnexpectedEnd)?;
        let end = self.pos.checked_add(n).ok_or(CborError::UnexpectedEnd)?;
        let slice = self
            .bytes
            .get(self.pos..end)
            .ok_or(CborError::UnexpectedEnd)?;
        self.pos = end;
        Ok(slice)
    }

    fn be(&mut self, n: u64) -> Result<u64, CborError> {
        Ok(self
            .take(n)?
            .iter()
            .fold(0u64, |acc, &b| (acc << 8) | u64::from(b)))
    }

    fn arg(&mut self, info: u8) -> Result<Arg, CborError> {
        Ok(match info {
            0..=23 => Arg::Value(u64::from(info)),
            24 => Arg::Value(self.be(1)?),
            25 => Arg::Value(self.be(2)?),
            26 => Arg::Value(self.be(4)?),
            27 => Arg::Value(self.be(8)?),
            31 => Arg::Indefinite,
            _ => return Err(CborError::Reserved(info)),
        })
    }

    fn definite(&mut self, info: u8, major: u8) -> Result<u64, CborError> {
        match self.arg(info)? {
            Arg::Value(v) => Ok(v),
            Arg::Indefinite => Err(CborError::BadIndefinite(major)),
        }
    }

    /// Guards preallocation: a claimed length can't exceed the bytes left.
    fn capacity(&self, claimed: u64) -> usize {
        let left = self.bytes.len() - self.pos;
        usize::try_from(claimed).map_or(left, |c| c.min(left))
    }

    fn at_break(&mut self) -> Result<bool, CborError> {
        if *self.bytes.get(self.pos).ok_or(CborError::UnexpectedEnd)? == 0xff {
            self.pos += 1;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    fn item(&mut self, depth: usize) -> Result<Value, CborError> {
        if depth > MAX_DEPTH {
            return Err(CborError::TooDeep);
        }
        let start = self.pos;
        let initial = self.byte()?;
        let major = initial >> 5;
        let info = initial & 0x1f;
        match major {
            0 => Ok(Value::Unsigned(self.definite(info, major)?)),
            1 => Ok(Value::Negative(self.definite(info, major)?)),
            2 | 3 => {
                let raw = match self.arg(info)? {
                    Arg::Value(len) => self.take(len)?.to_vec(),
                    Arg::Indefinite => {
                        let mut buf = Vec::new();
                        while !self.at_break()? {
                            let chunk = self.byte()?;
                            if chunk >> 5 != major {
                                return Err(CborError::BadIndefinite(major));
                            }
                            let len = self.definite(chunk & 0x1f, major)?;
                            buf.extend_from_slice(self.take(len)?);
                        }
                        buf
                    }
                };
                if major == 2 {
                    Ok(Value::Bytes(raw))
                } else {
                    String::from_utf8(raw)
                        .map(Value::Text)
                        .map_err(|_| CborError::InvalidUtf8(start))
                }
            }
            4 => {
                let mut items = Vec::new();
                match self.arg(info)? {
                    Arg::Value(len) => {
                        items.reserve(self.capacity(len));
                        for _ in 0..len {
                            items.push(self.item(depth + 1)?);
                        }
                    }
                    Arg::Indefinite => {
                        while !self.at_break()? {
                            items.push(self.item(depth + 1)?);
                        }
                    }
                }
                Ok(Value::Array(items))
            }
            5 => {
                let mut entries = Vec::new();
                match self.arg(info)? {
                    Arg::Value(len) => {
                        entries.reserve(self.capacity(len));
                        for _ in 0..len {
                            let k = self.item(depth + 1)?;
                            let v = self.item(depth + 1)?;
                            entries.push((k, v));
                        }
                    }
                    Arg::Indefinite => {
                        while !self.at_break()? {
                            let k = self.item(depth + 1)?;
                            let v = self.item(depth + 1)?;
                            entries.push((k, v));
                        }
                    }
                }
                Ok(Value::Map(entries))
            }
            6 => {
                let tag = self.definite(info, major)?;
                Ok(Value::Tag(tag, Box::new(self.item(depth + 1)?)))
            }
            _ => match info {
                20 => Ok(Value::Bool(false)),
                21 => Ok(Value::Bool(true)),
                22 => Ok(Value::Null),
                23 => Ok(Value::Undefined),
                0..=19 => Ok(Value::Simple(info)),
                24 => Ok(Value::Simple(self.byte()?)),
                25 => Ok(Value::Float(half_to_f64(self.be(2)? as u16))),
                26 => Ok(Value::Float(f64::from(f32::from_bits(self.be(4)? as u32)))),
                27 => Ok(Value::Float(f64::from_bits(self.be(8)?))),
                31 => Err(CborError::UnexpectedBreak(start)),
                _ => Err(CborError::Reserved(info)),
            },
        }
    }
}

fn half_to_f64(h: u16) -> f64 {
    let sign = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exp = i32::from((h >> 10) & 0x1f);
    let mant = f64::from(h & 0x3ff);
    let magnitude = match exp {
        0 => mant * 2f64.powi(-24),
        31 if mant == 0.0 => f64::INFINITY,
        31 => f64::NAN,
        _ => (1024.0 + mant) * 2f64.powi(exp - 25),
    };
    sign * magnitude
}

/// Why CBOR bytes could not be decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CborError {
    /// The input ended inside an item.
    UnexpectedEnd,
    /// This many bytes were left after the item.
    TrailingBytes(usize),
    /// A reserved additional-information value (28 to 30).
    Reserved(u8),
    /// Indefinite length where the major type forbids it, or a bad chunk.
    BadIndefinite(u8),
    /// A break byte outside an indefinite-length item, at this offset.
    UnexpectedBreak(usize),
    /// A text string at this offset is not UTF-8.
    InvalidUtf8(usize),
    /// Nested deeper than [`MAX_DEPTH`].
    TooDeep,
}

impl fmt::Display for CborError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CborError::UnexpectedEnd => write!(f, "CBOR input ended inside an item"),
            CborError::TrailingBytes(n) => write!(f, "{n} bytes left after the CBOR item"),
            CborError::Reserved(i) => write!(f, "reserved CBOR additional information {i}"),
            CborError::BadIndefinite(m) => {
                write!(f, "invalid indefinite length for CBOR major type {m}")
            }
            CborError::UnexpectedBreak(o) => write!(f, "unexpected CBOR break at offset {o}"),
            CborError::InvalidUtf8(o) => write!(f, "CBOR text at offset {o} is not UTF-8"),
            CborError::TooDeep => write!(f, "CBOR nested deeper than {MAX_DEPTH}"),
        }
    }
}

impl std::error::Error for CborError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hex;

    fn h(s: &str) -> Vec<u8> {
        hex::decode(s.as_bytes()).unwrap()
    }

    #[test]
    fn rfc8949_integer_vectors() {
        for (n, enc) in [
            (0i64, "00"),
            (1, "01"),
            (23, "17"),
            (24, "1818"),
            (100, "1864"),
            (1000, "1903e8"),
            (1_000_000, "1a000f4240"),
            (1_000_000_000_000, "1b000000e8d4a51000"),
            (-1, "20"),
            (-10, "29"),
            (-100, "3863"),
            (-1000, "3903e7"),
        ] {
            assert_eq!(hex::encode(&encode(&Value::int(n))), enc, "encode {n}");
            assert_eq!(decode(&h(enc)).unwrap().as_i64(), Some(n), "decode {n}");
        }
        assert_eq!(
            decode(&h("1bffffffffffffffff")).unwrap(),
            Value::Unsigned(u64::MAX)
        );
        assert_eq!(
            decode(&h("3bffffffffffffffff")).unwrap(),
            Value::Negative(u64::MAX)
        );
        assert_eq!(Value::Negative(u64::MAX).as_i64(), None);
        assert_eq!(Value::int(i64::MIN).as_i64(), Some(i64::MIN));
    }

    #[test]
    fn rfc8949_other_vectors() {
        assert_eq!(decode(&h("f90000")).unwrap(), Value::Float(0.0));
        assert_eq!(decode(&h("f93c00")).unwrap(), Value::Float(1.0));
        assert_eq!(decode(&h("f97bff")).unwrap(), Value::Float(65504.0));
        assert_eq!(
            decode(&h("f90001")).unwrap(),
            Value::Float(5.960464477539063e-8)
        );
        assert_eq!(decode(&h("f9c400")).unwrap(), Value::Float(-4.0));
        assert_eq!(decode(&h("f97c00")).unwrap(), Value::Float(f64::INFINITY));
        assert!(matches!(decode(&h("f97e00")).unwrap(), Value::Float(f) if f.is_nan()));
        assert_eq!(decode(&h("fa47c35000")).unwrap(), Value::Float(100000.0));
        assert_eq!(decode(&h("fb3ff199999999999a")).unwrap(), Value::Float(1.1));
        assert_eq!(decode(&h("f4")).unwrap(), Value::Bool(false));
        assert_eq!(decode(&h("f5")).unwrap(), Value::Bool(true));
        assert_eq!(decode(&h("f6")).unwrap(), Value::Null);
        assert_eq!(decode(&h("f7")).unwrap(), Value::Undefined);
        assert_eq!(decode(&h("f0")).unwrap(), Value::Simple(16));
        assert_eq!(decode(&h("f8ff")).unwrap(), Value::Simple(255));
        assert_eq!(
            decode(&h("c11a514b67b0")).unwrap(),
            Value::Tag(1, Box::new(Value::Unsigned(1363896240)))
        );
        assert_eq!(
            decode(&h("4401020304")).unwrap(),
            Value::Bytes(vec![1, 2, 3, 4])
        );
        assert_eq!(decode(&h("62c3bc")).unwrap(), Value::text("\u{fc}"));
        assert_eq!(
            decode(&h("a201020304")).unwrap(),
            Value::Map(vec![
                (Value::int(1), Value::int(2)),
                (Value::int(3), Value::int(4))
            ])
        );
    }

    #[test]
    fn indefinite_lengths() {
        assert_eq!(
            decode(&h("5f42010243030405ff")).unwrap(),
            Value::Bytes(vec![1, 2, 3, 4, 5])
        );
        assert_eq!(
            decode(&h("7f657374726561646d696e67ff")).unwrap(),
            Value::text("streaming")
        );
        assert_eq!(
            decode(&h("9f018202039f0405ffff")).unwrap(),
            Value::Array(vec![
                Value::int(1),
                Value::Array(vec![Value::int(2), Value::int(3)]),
                Value::Array(vec![Value::int(4), Value::int(5)]),
            ])
        );
        assert_eq!(
            decode(&h("bf61610161629f0203ffff")).unwrap(),
            Value::Map(vec![
                (Value::text("a"), Value::int(1)),
                (
                    Value::text("b"),
                    Value::Array(vec![Value::int(2), Value::int(3)])
                ),
            ])
        );
        // A text chunk inside an indefinite byte string is invalid.
        assert_eq!(decode(&h("5f6161ff")), Err(CborError::BadIndefinite(2)));
        // Indefinite integers do not exist.
        assert_eq!(decode(&h("1f")), Err(CborError::BadIndefinite(0)));
    }

    #[test]
    fn round_trips() {
        let v = Value::Map(vec![
            (Value::text("pl"), Value::int(100)),
            (Value::text("neg"), Value::int(-300)),
            (Value::text("b"), Value::Bytes(vec![0; 300])),
            (Value::text("t"), Value::Tag(1, Box::new(Value::int(7)))),
            (
                Value::text("a"),
                Value::Array(vec![Value::Null, Value::Undefined, Value::Bool(true)]),
            ),
            (Value::text("f32"), Value::Float(1.5)),
            (Value::text("f64"), Value::Float(1.1)),
            (Value::text("s"), Value::Simple(5)),
            (Value::text("s2"), Value::Simple(200)),
            (Value::text("long"), Value::text("x".repeat(70_000))),
        ]);
        assert_eq!(decode(&encode(&v)).unwrap(), v);
    }

    #[test]
    fn errors() {
        assert_eq!(decode(&[]), Err(CborError::UnexpectedEnd));
        assert_eq!(decode(&h("18")), Err(CborError::UnexpectedEnd));
        assert_eq!(decode(&h("43010203ff")), Err(CborError::TrailingBytes(1)));
        assert_eq!(decode(&h("1c")), Err(CborError::Reserved(28)));
        assert_eq!(decode(&h("ff")), Err(CborError::UnexpectedBreak(0)));
        assert_eq!(decode(&h("62c328")), Err(CborError::InvalidUtf8(0)));
        // A huge claimed length must fail cleanly, not allocate.
        assert_eq!(
            decode(&h("9b7fffffffffffffff")),
            Err(CborError::UnexpectedEnd)
        );
        assert_eq!(
            decode(&h("5bffffffffffffffff")),
            Err(CborError::UnexpectedEnd)
        );
        let deep = vec![0x81u8; MAX_DEPTH + 2];
        assert_eq!(decode(&deep), Err(CborError::TooDeep));
    }

    #[test]
    fn decode_prefix_reports_length() {
        assert_eq!(decode_prefix(&h("0102")).unwrap(), (Value::int(1), 1));
    }
}
