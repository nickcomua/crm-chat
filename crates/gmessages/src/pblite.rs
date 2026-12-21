//! Protobuf as Google's web clients write it: a JSON array in which field
//! `n` is item `n - 1`, bytes are base64 and 64-bit numbers are strings.
//! Only the relay's envelope is in this form; what the phone reads is
//! ordinary protobuf (`wire`).

use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE_NO_PAD};
use base64::Engine;
use serde_json::Value;

/// A message of the given fields.
pub fn message<const N: usize>(fields: [(usize, Value); N]) -> Value {
    let mut items = Vec::new();
    for (number, value) in fields {
        if items.len() < number {
            items.resize(number, Value::Null);
        }
        items[number - 1] = value;
    }
    Value::Array(items)
}

pub fn bytes(value: &[u8]) -> Value {
    Value::String(STANDARD.encode(value))
}

/// The value at a path of field numbers.
pub fn at<'a>(value: &'a Value, path: &[usize]) -> &'a Value {
    path.iter().fold(value, |value, number| {
        value.get(number - 1).unwrap_or(&Value::Null)
    })
}

pub fn read_text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

pub fn read_int(value: &Value) -> i64 {
    match value {
        Value::Number(number) => number.as_i64().unwrap_or_default(),
        Value::String(text) => text.parse().unwrap_or_default(),
        _ => 0,
    }
}

pub fn read_bytes(value: &Value) -> Vec<u8> {
    let Some(text) = value.as_str() else {
        return Vec::new();
    };
    STANDARD
        .decode(text)
        .or_else(|_| STANDARD_NO_PAD.decode(text))
        .or_else(|_| URL_SAFE_NO_PAD.decode(text.trim_end_matches('=')))
        .unwrap_or_default()
}

/// The long poll's answer, `[[item,item,…]]`, which arrives a piece at a
/// time over many minutes: gives each item once it is whole.
#[derive(Default)]
pub struct Items {
    held: Vec<u8>,
    depth: usize,
    in_text: bool,
    escaped: bool,
}

impl Items {
    pub fn feed(&mut self, piece: &[u8]) -> Vec<Value> {
        let mut found = Vec::new();
        for &byte in piece {
            if self.depth > 2 || (self.depth == 2 && byte == b'[') {
                self.held.push(byte);
            }
            if self.in_text {
                match byte {
                    _ if self.escaped => self.escaped = false,
                    b'\\' => self.escaped = true,
                    b'"' => self.in_text = false,
                    _ => {}
                }
                continue;
            }
            match byte {
                b'"' => self.in_text = true,
                b'[' | b'{' => self.depth += 1,
                b']' | b'}' => {
                    self.depth = self.depth.saturating_sub(1);
                    if self.depth == 2 {
                        if let Ok(item) = serde_json::from_slice(&self.held) {
                            found.push(item);
                        }
                        self.held.clear();
                    }
                }
                _ => {}
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn fields_go_to_their_places() {
        let value = message([(1, json!("a")), (4, bytes(&[1, 2, 255]))]);
        assert_eq!(value, json!(["a", null, null, "AQL/"]));
        assert_eq!(read_bytes(at(&value, &[4])), [1, 2, 255]);
        assert_eq!(at(&value, &[9, 3]), &Value::Null);
        assert_eq!(read_int(&json!("86400000000")), 86_400_000_000);
        assert_eq!(read_int(&json!(7)), 7);
    }

    #[test]
    fn items_come_whole_however_the_answer_is_cut() {
        let answer = br#"[[[null,null,[]],[null,["a]\"[,b",19]],[null,null,null,[3]]]]"#;
        for size in 1..answer.len() {
            let mut items = Items::default();
            let found: Vec<Value> = answer.chunks(size).flat_map(|c| items.feed(c)).collect();
            assert_eq!(
                found,
                [
                    json!([null, null, []]),
                    json!([null, ["a]\"[,b", 19]]),
                    json!([null, null, null, [3]]),
                ],
                "in pieces of {size}"
            );
        }
    }
}
