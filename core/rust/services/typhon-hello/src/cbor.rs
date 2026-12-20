// SPDX-License-Identifier: GPL-3.0-or-later
//! Minimal, deterministic CBOR encoder/decoder tailored to CTAP2 canonical form.
//!
//! CTAP2 requires map keys to be sorted in canonical order: first by encoded key byte length,
//! then lexicographically by the encoded key bytes.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cbor {
    Int(i64),
    Bytes(Vec<u8>),
    Text(String),
    Array(Vec<Cbor>),
    Map(Vec<(Cbor, Cbor)>),
    Bool(bool),
    Null,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CborError(pub &'static str);

impl Cbor {
    pub fn as_int(&self) -> Option<i64> {
        match self {
            Cbor::Int(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            Cbor::Bytes(b) => Some(b),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Cbor::Text(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Cbor::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Cbor]> {
        match self {
            Cbor::Array(a) => Some(a),
            _ => None,
        }
    }

    pub fn as_map(&self) -> Option<&[(Cbor, Cbor)]> {
        match self {
            Cbor::Map(m) => Some(m),
            _ => None,
        }
    }

    pub fn get_int(&self, key: i64) -> Option<&Cbor> {
        let map = self.as_map()?;
        for (k, v) in map {
            if k.as_int() == Some(key) {
                return Some(v);
            }
        }
        None
    }

    pub fn get_str(&self, key: &str) -> Option<&Cbor> {
        let map = self.as_map()?;
        for (k, v) in map {
            if k.as_str() == Some(key) {
                return Some(v);
            }
        }
        None
    }
}

fn write_head(out: &mut Vec<u8>, major: u8, n: u64) {
    let tag = major << 5;
    if n < 24 {
        out.push(tag | (n as u8));
    } else if n <= u8::MAX as u64 {
        out.push(tag | 24);
        out.push(n as u8);
    } else if n <= u16::MAX as u64 {
        out.push(tag | 25);
        out.extend_from_slice(&(n as u16).to_be_bytes());
    } else if n <= u32::MAX as u64 {
        out.push(tag | 26);
        out.extend_from_slice(&(n as u32).to_be_bytes());
    } else {
        out.push(tag | 27);
        out.extend_from_slice(&n.to_be_bytes());
    }
}

pub fn encode(val: &Cbor) -> Vec<u8> {
    let mut out = Vec::new();
    encode_into(val, &mut out);
    out
}

fn encode_into(val: &Cbor, out: &mut Vec<u8>) {
    match val {
        Cbor::Bool(true) => out.push(0xf5),
        Cbor::Bool(false) => out.push(0xf4),
        Cbor::Null => out.push(0xf6),
        Cbor::Int(n) => {
            if *n >= 0 {
                write_head(out, 0, *n as u64);
            } else {
                let neg = (-1i128 - (*n as i128)) as u64;
                write_head(out, 1, neg);
            }
        }
        Cbor::Bytes(b) => {
            write_head(out, 2, b.len() as u64);
            out.extend_from_slice(b);
        }
        Cbor::Text(s) => {
            let b = s.as_bytes();
            write_head(out, 3, b.len() as u64);
            out.extend_from_slice(b);
        }
        Cbor::Array(items) => {
            write_head(out, 4, items.len() as u64);
            for item in items {
                encode_into(item, out);
            }
        }
        Cbor::Map(entries) => {
            // CTAP2 canonical form: sort keys by (encoded_key.len(), encoded_key).
            let mut encoded_pairs: Vec<(Vec<u8>, Vec<u8>)> = entries
                .iter()
                .map(|(k, v)| (encode(k), encode(v)))
                .collect();
            encoded_pairs.sort_by(|a, b| a.0.len().cmp(&b.0.len()).then_with(|| a.0.cmp(&b.0)));
            write_head(out, 5, encoded_pairs.len() as u64);
            for (k, v) in encoded_pairs {
                out.extend_from_slice(&k);
                out.extend_from_slice(&v);
            }
        }
    }
}

pub fn decode(bytes: &[u8]) -> Result<Cbor, CborError> {
    let (val, _end) = decode_item(bytes, 0, 0)?;
    Ok(val)
}

const MAX_DEPTH: usize = 32;

fn decode_item(b: &[u8], mut i: usize, depth: usize) -> Result<(Cbor, usize), CborError> {
    if depth > MAX_DEPTH {
        return Err(CborError("nesting too deep"));
    }
    if i >= b.len() {
        return Err(CborError("unexpected eof"));
    }
    let ib = b[i];
    let major = ib >> 5;
    let ai = ib & 31;
    i += 1;

    let n: u64 = if ai < 24 {
        ai as u64
    } else if ai == 24 {
        if i + 1 > b.len() {
            return Err(CborError("truncated u8"));
        }
        let v = b[i] as u64;
        i += 1;
        v
    } else if ai == 25 {
        if i + 2 > b.len() {
            return Err(CborError("truncated u16"));
        }
        let v = u16::from_be_bytes([b[i], b[i + 1]]) as u64;
        i += 2;
        v
    } else if ai == 26 {
        if i + 4 > b.len() {
            return Err(CborError("truncated u32"));
        }
        let v = u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as u64;
        i += 4;
        v
    } else if ai == 27 {
        if i + 8 > b.len() {
            return Err(CborError("truncated u64"));
        }
        let v = u64::from_be_bytes([
            b[i],
            b[i + 1],
            b[i + 2],
            b[i + 3],
            b[i + 4],
            b[i + 5],
            b[i + 6],
            b[i + 7],
        ]);
        i += 8;
        v
    } else {
        return Err(CborError("indefinite length unsupported"));
    };

    match major {
        0 => {
            let v = i64::try_from(n).map_err(|_| CborError("u64 overflow"))?;
            Ok((Cbor::Int(v), i))
        }
        1 => {
            let neg = -1i128 - (n as i128);
            let v = i64::try_from(neg).map_err(|_| CborError("negative int overflow"))?;
            Ok((Cbor::Int(v), i))
        }
        2 => {
            let len = usize::try_from(n).map_err(|_| CborError("bytes len overflow"))?;
            if i.checked_add(len).map_or(true, |end| end > b.len()) {
                return Err(CborError("truncated bytes"));
            }
            Ok((Cbor::Bytes(b[i..i + len].to_vec()), i + len))
        }
        3 => {
            let len = usize::try_from(n).map_err(|_| CborError("text len overflow"))?;
            if i.checked_add(len).map_or(true, |end| end > b.len()) {
                return Err(CborError("truncated text"));
            }
            let s = std::str::from_utf8(&b[i..i + len])
                .map_err(|_| CborError("invalid utf-8"))?
                .to_string();
            Ok((Cbor::Text(s), i + len))
        }
        4 => {
            let len = usize::try_from(n).map_err(|_| CborError("array len overflow"))?;
            if len > b.len().saturating_sub(i) {
                return Err(CborError("array len exceeds input"));
            }
            let mut arr = Vec::with_capacity(len.min(256));
            for _ in 0..len {
                let (v, next) = decode_item(b, i, depth + 1)?;
                arr.push(v);
                i = next;
            }
            Ok((Cbor::Array(arr), i))
        }
        5 => {
            let len = usize::try_from(n).map_err(|_| CborError("map len overflow"))?;
            if len > b.len().saturating_sub(i) / 2 {
                return Err(CborError("map len exceeds input"));
            }
            let mut map = Vec::with_capacity(len.min(128));
            for _ in 0..len {
                let (k, next_k) = decode_item(b, i, depth + 1)?;
                let (v, next_v) = decode_item(b, next_k, depth + 1)?;
                // Overwrite duplicate key if present (matching Python dict semantics)
                if let Some(existing) = map.iter_mut().find(|(ek, _)| *ek == k) {
                    existing.1 = v;
                } else {
                    map.push((k, v));
                }
                i = next_v;
            }
            Ok((Cbor::Map(map), i))
        }
        6 => {
            // Semantic tag: unwrap inner value just like Python `cbor_dec`
            decode_item(b, i, depth + 1)
        }
        7 => match n {
            20 => Ok((Cbor::Bool(false), i)),
            21 => Ok((Cbor::Bool(true), i)),
            22 => Ok((Cbor::Null, i)),
            _ => Ok((Cbor::Null, i)),
        },
        _ => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_map_key_ordering() {
        // CTAP2 canonical order: positive 1-byte keys before negative 1-byte keys before longer keys.
        // COSE key example: {1: 2, 3: -7, -1: 1, -2: [32 bytes], -3: [32 bytes]}
        // Encoded keys:
        //  1  -> 0x01 (len 1)
        //  3  -> 0x03 (len 1)
        // -1  -> 0x20 (len 1)
        // -2  -> 0x21 (len 1)
        // -3  -> 0x22 (len 1)
        // 100 -> 0x18 0x64 (len 2)
        let map = Cbor::Map(vec![
            (Cbor::Int(100), Cbor::Bool(true)),
            (Cbor::Int(-2), Cbor::Bytes(vec![0xaa; 4])),
            (Cbor::Int(3), Cbor::Int(-7)),
            (Cbor::Int(-1), Cbor::Int(1)),
            (Cbor::Int(1), Cbor::Int(2)),
        ]);
        let enc = encode(&map);
        assert_eq!(enc[0], 0xa5); // map(5)
        assert_eq!(enc[1], 0x01); // key 1 first
        assert_eq!(enc[3], 0x03); // key 3 second
        assert_eq!(enc[5], 0x20); // key -1 third
        assert_eq!(enc[7], 0x21); // key -2 fourth
        let dec = decode(&enc).unwrap();
        assert_eq!(dec.get_int(1).unwrap().as_int(), Some(2));
        assert_eq!(dec.get_int(3).unwrap().as_int(), Some(-7));
        assert_eq!(dec.get_int(-1).unwrap().as_int(), Some(1));
        assert_eq!(dec.get_int(100).unwrap().as_bool(), Some(true));
    }

    #[test]
    fn roundtrip_scalars_and_nested() {
        for v in [
            0i64,
            23,
            24,
            255,
            256,
            65535,
            65536,
            -1,
            -7,
            -24,
            -25,
            -257,
            -100_000,
            i64::MAX,
            i64::MIN,
        ] {
            let enc = encode(&Cbor::Int(v));
            assert_eq!(decode(&enc).unwrap(), Cbor::Int(v));
        }

        let complex = Cbor::Map(vec![
            (
                Cbor::Text("rp".into()),
                Cbor::Text("example.com".into()),
            ),
            (
                Cbor::Text("list".into()),
                Cbor::Array(vec![
                    Cbor::Bool(true),
                    Cbor::Bool(false),
                    Cbor::Null,
                    Cbor::Bytes(vec![1, 2, 3]),
                ]),
            ),
        ]);
        let enc = encode(&complex);
        let dec = decode(&enc).unwrap();
        assert_eq!(dec.get_str("rp").unwrap().as_str(), Some("example.com"));
        assert_eq!(dec.get_str("list").unwrap().as_array().unwrap().len(), 4);
    }

    #[test]
    fn rejects_malformed_cbor() {
        assert!(decode(&[]).is_err());
        assert!(decode(&[0x58, 0x10, 0x01]).is_err()); // truncated bytes
        assert!(decode(&[0x5f]).is_err()); // indefinite length
        assert!(decode(&[0x62, 0xff, 0xff]).is_err()); // invalid utf-8
    }
}
