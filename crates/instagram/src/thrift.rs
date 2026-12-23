//! As much of Thrift's compact protocol as the gateway's other services
//! need: structs of numbers, bytes, lists and structs.
//!
//! A field is a byte with its type in the low half and how far its number
//! is past the last field's in the high half (0: the number follows), then
//! the value. Numbers are zigzag varints; bytes have their length before
//! them; a list has its length in the high half of a byte (15: it follows)
//! and its items' type in the low one. A zero byte ends a struct.

use crate::Error;

const TRUE: u8 = 1;
const FALSE: u8 = 2;
const BYTE: u8 = 3;
const I16: u8 = 4;
const I32: u8 = 5;
const I64: u8 = 6;
const DOUBLE: u8 = 7;
const BINARY: u8 = 8;
const LIST: u8 = 9;
const SET: u8 = 10;
const MAP: u8 = 11;
const STRUCT: u8 = 12;

/// Deeper than any message of the gateway's.
const DEEPEST: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Int(i64),
    Bytes(Vec<u8>),
    /// The items, and the kind an empty list names.
    Texts(Vec<Vec<u8>>),
    List(Vec<Value>),
    Struct(Struct),
    /// A kind nothing here reads.
    Skipped,
}

/// Fields by number, in order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Struct(pub Vec<(i16, Value)>);

impl Struct {
    pub fn get(&self, number: i16) -> Option<&Value> {
        let field = self.0.iter().find(|(at, _)| *at == number);
        field.map(|(_, value)| value)
    }

    pub fn inner(&self, number: i16) -> Option<&Struct> {
        match self.get(number) {
            Some(Value::Struct(inner)) => Some(inner),
            _ => None,
        }
    }

    pub fn int(&self, number: i16) -> Option<i64> {
        match self.get(number) {
            Some(Value::Int(value)) => Some(*value),
            _ => None,
        }
    }

    pub fn bytes(&self, number: i16) -> Option<&[u8]> {
        match self.get(number) {
            Some(Value::Bytes(bytes)) => Some(bytes),
            _ => None,
        }
    }

    pub fn list(&self, number: i16) -> &[Value] {
        match self.get(number) {
            Some(Value::List(items)) => items,
            _ => &[],
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.write(&mut out);
        out
    }

    fn write(&self, out: &mut Vec<u8>) {
        let mut last = 0i16;
        for (number, value) in &self.0 {
            let kind = match value {
                Value::Int(_) => I64,
                Value::Bytes(_) => BINARY,
                Value::Texts(_) | Value::List(_) => LIST,
                Value::Struct(_) => STRUCT,
                Value::Skipped => continue,
            };
            match number - last {
                step @ 1..=15 => out.push((step as u8) << 4 | kind),
                _ => {
                    out.push(kind);
                    varint(zigzag(i64::from(*number)), out);
                }
            }
            last = *number;
            match value {
                Value::Int(value) => varint(zigzag(*value), out),
                Value::Bytes(bytes) => binary(bytes, out),
                Value::Texts(texts) => {
                    list_head(texts.len(), BINARY, out);
                    texts.iter().for_each(|text| binary(text, out));
                }
                Value::List(items) => {
                    // Only structs are listed by what this client sends.
                    list_head(items.len(), STRUCT, out);
                    for item in items {
                        if let Value::Struct(item) = item {
                            item.write(out);
                        }
                    }
                }
                Value::Struct(inner) => inner.write(out),
                Value::Skipped => {}
            }
        }
        out.push(0);
    }

    pub fn decode(mut bytes: &[u8]) -> Result<Self, Error> {
        read_struct(&mut bytes, 0)
    }
}

fn zigzag(value: i64) -> u64 {
    ((value << 1) ^ (value >> 63)) as u64
}

fn varint(mut value: u64, out: &mut Vec<u8>) {
    while value >= 0x80 {
        out.push((value & 0x7f) as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn binary(bytes: &[u8], out: &mut Vec<u8>) {
    varint(bytes.len() as u64, out);
    out.extend_from_slice(bytes);
}

fn list_head(length: usize, kind: u8, out: &mut Vec<u8>) {
    if length < 15 {
        out.push((length as u8) << 4 | kind);
    } else {
        out.push(0xf0 | kind);
        varint(length as u64, out);
    }
}

fn short() -> Error {
    Error::Protocol("a gateway message ends too soon".into())
}

fn byte(bytes: &mut &[u8]) -> Result<u8, Error> {
    let (first, rest) = bytes.split_first().ok_or_else(short)?;
    *bytes = rest;
    Ok(*first)
}

fn take<'a>(bytes: &mut &'a [u8], length: usize) -> Result<&'a [u8], Error> {
    let (taken, rest) = bytes.split_at_checked(length).ok_or_else(short)?;
    *bytes = rest;
    Ok(taken)
}

fn unsigned(bytes: &mut &[u8]) -> Result<u64, Error> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let byte = byte(bytes)?;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err(Error::Protocol("a gateway number is too long".into()))
}

fn signed(bytes: &mut &[u8]) -> Result<i64, Error> {
    let value = unsigned(bytes)?;
    Ok((value >> 1) as i64 ^ -((value & 1) as i64))
}

fn length(bytes: &mut &[u8]) -> Result<usize, Error> {
    let length = usize::try_from(unsigned(bytes)?).map_err(|_| short())?;
    // Everything takes a byte at least.
    if length > bytes.len() {
        return Err(short());
    }
    Ok(length)
}

fn read_struct(bytes: &mut &[u8], depth: usize) -> Result<Struct, Error> {
    if depth > DEEPEST {
        return Err(Error::Protocol("a gateway message is too deep".into()));
    }
    let mut fields = Vec::new();
    let mut last = 0i16;
    loop {
        let head = byte(bytes)?;
        if head == 0 {
            return Ok(Struct(fields));
        }
        let number = match head >> 4 {
            0 => i16::try_from(signed(bytes)?).map_err(|_| short())?,
            step => last.checked_add(i16::from(step)).ok_or_else(short)?,
        };
        last = number;
        let value = match head & 0x0f {
            TRUE => Value::Int(1),
            FALSE => Value::Int(0),
            kind => read_value(bytes, kind, depth)?,
        };
        fields.push((number, value));
    }
}

fn read_value(bytes: &mut &[u8], kind: u8, depth: usize) -> Result<Value, Error> {
    Ok(match kind {
        // A list's booleans are a byte each.
        TRUE | FALSE => Value::Int(i64::from(byte(bytes)? == TRUE)),
        BYTE => Value::Int(i64::from(byte(bytes)? as i8)),
        I16 | I32 | I64 => Value::Int(signed(bytes)?),
        DOUBLE => {
            take(bytes, 8)?;
            Value::Skipped
        }
        BINARY => {
            let length = length(bytes)?;
            Value::Bytes(take(bytes, length)?.to_vec())
        }
        LIST | SET => {
            let head = byte(bytes)?;
            let count = match head >> 4 {
                15 => length(bytes)?,
                count => usize::from(count),
            };
            let items = (0..count).map(|_| read_value(bytes, head & 0x0f, depth + 1));
            Value::List(items.collect::<Result<_, _>>()?)
        }
        MAP => {
            let count = length(bytes)?;
            if count > 0 {
                let kinds = byte(bytes)?;
                for _ in 0..count {
                    read_value(bytes, kinds >> 4, depth + 1)?;
                    read_value(bytes, kinds & 0x0f, depth + 1)?;
                }
            }
            Value::Skipped
        }
        STRUCT => Value::Struct(read_struct(bytes, depth + 1)?),
        kind => return Err(Error::Protocol(format!("a gateway value of kind {kind}"))),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_struct_is_written_as_the_compact_protocol_says() {
        let inner = Struct(vec![(1, Value::Texts(Vec::new()))]);
        let value = Struct(vec![
            (1, Value::Int(0)),
            (2, Value::Int(-1)),
            (4, Value::Bytes(b"dev".to_vec())),
            (6, Value::Struct(inner)),
            (40, Value::Int(300)),
        ]);
        let bytes = value.encode();
        assert_eq!(
            bytes,
            [
                0x16, 0, // 1: 0
                0x16, 1, // 2: -1
                0x28, 3, b'd', b'e', b'v', // 4
                0x2c, 0x19, 0x08, 0, // 6: {1: []}
                0x06, 80, 0xd8, 0x04, // 40: 300
                0,
            ]
        );
        let read = Struct::decode(&bytes).unwrap();
        assert_eq!(read.int(2), Some(-1));
        assert_eq!(read.bytes(4), Some(&b"dev"[..]));
        assert!(read.inner(6).unwrap().list(1).is_empty());
        assert_eq!(read.int(40), Some(300));
    }

    #[test]
    fn what_is_not_read_is_passed_over_and_what_is_cut_is_an_error() {
        // 1: a double, 2: a map of a number to a text, 3: a set of
        // booleans, 4: true, 5: a number.
        let mut bytes = vec![0x17];
        bytes.extend(1.5f64.to_le_bytes());
        bytes.extend([
            0x1b, 1, 0x58, 2, 1, b'x', 0x1a, 0x21, 1, 2, 0x11, 0x15, 6, 0,
        ]);
        let read = Struct::decode(&bytes).unwrap();
        assert_eq!(read.list(3), [Value::Int(1), Value::Int(0)]);
        assert_eq!((read.int(4), read.int(5)), (Some(1), Some(3)));
        for cut in 0..bytes.len() {
            assert!(Struct::decode(&bytes[..cut]).is_err(), "{cut}");
        }
        assert!(Struct::decode(&[0x18, 0xff, 0xff, 0xff, 0xff, 0x7f]).is_err());
        assert!(Struct::decode(&[0x1c; 100]).is_err());
    }
}
