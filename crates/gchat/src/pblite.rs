//! Google's JSON form of protobuf ("pblite"): a message is a list whose
//! place `n - 1` holds field `n`; an object at its end holds fields further
//! on, by number. The event channel speaks it, the API plain protobuf, both
//! with the messages of [`crate::wire`].

use serde_json::{json, Map, Value};

/// A field's value, or a message, in that form.
pub trait Pblite {
    fn read(&mut self, value: &Value);
    fn write(&self) -> Value;
}

impl Pblite for String {
    fn read(&mut self, value: &Value) {
        if let Some(text) = value.as_str() {
            text.clone_into(self);
        }
    }

    fn write(&self) -> Value {
        json!(self)
    }
}

impl Pblite for i64 {
    /// 64-bit numbers come as strings, flags as `true` too.
    fn read(&mut self, value: &Value) {
        let number = match value {
            Value::String(text) => text.parse().ok(),
            Value::Bool(flag) => Some(i64::from(*flag)),
            _ => value.as_i64(),
        };
        *self = number.unwrap_or_default();
    }

    fn write(&self) -> Value {
        json!(self)
    }
}

impl Pblite for bool {
    fn read(&mut self, value: &Value) {
        *self = value.as_bool().unwrap_or(value.as_i64() == Some(1));
    }

    fn write(&self) -> Value {
        json!(self)
    }
}

/// A message this app only hands on, in protobuf; this form of it is not
/// read.
impl Pblite for Vec<u8> {
    fn read(&mut self, _: &Value) {}

    fn write(&self) -> Value {
        Value::Null
    }
}

impl<T: Pblite + Default> Pblite for Option<T> {
    fn read(&mut self, value: &Value) {
        let mut found = T::default();
        found.read(value);
        *self = Some(found);
    }

    fn write(&self) -> Value {
        self.as_ref().map_or(Value::Null, Pblite::write)
    }
}

/// Repeated messages.
pub trait Item: Pblite + Default {}

impl<T: Item> Pblite for Vec<T> {
    fn read(&mut self, value: &Value) {
        for value in value.as_array().into_iter().flatten() {
            let mut found = T::default();
            found.read(value);
            self.push(found);
        }
    }

    fn write(&self) -> Value {
        self.iter().map(Pblite::write).collect()
    }
}

impl Pblite for Vec<i64> {
    fn read(&mut self, value: &Value) {
        for value in value.as_array().into_iter().flatten() {
            let mut found = 0;
            found.read(value);
            self.push(found);
        }
    }

    fn write(&self) -> Value {
        json!(self)
    }
}

/// Field `tag` of a message.
pub fn field(message: &Value, tag: usize) -> Option<&Value> {
    let list = message.as_array()?;
    let further = list.last().and_then(Value::as_object);
    let place = list.get(tag - 1).filter(|value| {
        // The closing object is not a field.
        further.is_none() || tag < list.len() || !value.is_object()
    });
    place
        .or_else(|| further?.get(&tag.to_string()))
        .filter(|value| !value.is_null())
}

pub fn read_field(message: &Value, tag: usize, into: &mut impl Pblite) {
    if let Some(value) = field(message, tag) {
        into.read(value);
    }
}

/// Puts a field in its place; one left out stays `null`.
pub fn put<T: Pblite + Default + PartialEq>(list: &mut Vec<Value>, tag: usize, value: &T) {
    if *value == T::default() {
        return;
    }
    if tag <= 50 {
        if list.len() < tag {
            list.resize(tag, Value::Null);
        }
        list[tag - 1] = value.write();
    } else {
        list.push(Value::Object(Map::from_iter([(
            tag.to_string(),
            value.write(),
        )])));
    }
}

/// Splits the channel's stream: each piece is its length in UTF-16 units, a
/// line break, and that much JSON.
#[derive(Default)]
pub struct Pieces(Vec<u8>);

impl Pieces {
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Value> {
        self.0.extend_from_slice(bytes);
        let mut found = Vec::new();
        while let Some((end, piece)) = self.next() {
            self.0.drain(..end);
            match piece {
                Some(piece) => found.push(piece),
                None => tracing::warn!("a piece of Google Chat's channel was not JSON"),
            }
        }
        found
    }

    fn next(&self) -> Option<(usize, Option<Value>)> {
        let line = self.0.iter().position(|byte| *byte == b'\n')?;
        let start = line + 1;
        let Some(length) = std::str::from_utf8(&self.0[..line])
            .ok()
            .and_then(|text| text.trim().parse::<usize>().ok())
        else {
            return Some((start, None));
        };
        let text = match std::str::from_utf8(&self.0[start..]) {
            Ok(text) => text,
            // A character is still on its way.
            Err(error) => std::str::from_utf8(&self.0[start..start + error.valid_up_to()]).ok()?,
        };
        let mut units = 0;
        let mut end = 0;
        for character in text.chars() {
            if units >= length {
                break;
            }
            units += character.len_utf16();
            end += character.len_utf8();
        }
        (units >= length).then(|| (start + end, serde_json::from_str(&text[..end]).ok()))
    }
}

/// `text` as a piece of the stream.
#[cfg(test)]
pub fn piece(text: &str) -> Vec<u8> {
    format!("{}\n{text}", text.encode_utf16().count()).into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire;

    #[test]
    fn pieces_come_whole_however_they_are_cut() {
        let mut stream = piece(r#"[[1,["héllo 🦊"]]]"#);
        stream.extend(piece("[[2,[\"noop\"]]]\n"));
        for size in 1..stream.len() {
            let mut pieces = Pieces::default();
            let found: Vec<Value> = stream
                .chunks(size)
                .flat_map(|cut| pieces.feed(cut))
                .collect();
            assert_eq!(
                found,
                [json!([[1, ["héllo 🦊"]]]), json!([[2, ["noop"]]])],
                "cut at {size}"
            );
        }
    }

    #[test]
    fn fields_are_read_by_place_and_by_number() {
        let list = json!(["a", null, {"3": "c", "9": "i"}]);
        assert_eq!(field(&list, 1), Some(&json!("a")));
        assert_eq!(field(&list, 2), None);
        assert_eq!(field(&list, 3), Some(&json!("c")));
        assert_eq!(field(&list, 9), Some(&json!("i")));
        assert_eq!(field(&json!("x"), 1), None);
    }

    #[test]
    fn a_message_is_the_same_in_both_forms() {
        let mut user = wire::User {
            id: Some(wire::UserId {
                id: "42".into(),
                kind: 0,
            }),
            name: "Ann".into(),
            ..Default::default()
        };
        assert_eq!(user.write(), json!([["42"], "Ann"]));
        let read = |value: Value| {
            let mut found = wire::User::default();
            found.read(&value);
            found
        };
        assert_eq!(read(user.write()), user);
        user.email = "a@example.org".into();
        let bytes = prost::Message::encode_to_vec(&user);
        assert_eq!(<wire::User as prost::Message>::decode(&bytes[..]), Ok(user));
        // Numbers come as text.
        let mut seen = wire::Viewed::default();
        seen.read(&json!([null, "1766300000000000"]));
        assert_eq!(seen.at, 1_766_300_000_000_000);
    }
}
