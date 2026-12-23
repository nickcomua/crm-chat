//! The settings an account keeps at Discord for all its apps: protocol
//! buffers, `/users/@me/settings-proto/<kind>` (1 the account's own, 2 what
//! is used often). Only the fields this client knows are read, and a change
//! sends one field whole, with what is not known in it as it was.

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use http::Method;
use serde::Deserialize;
use serde_json::json;

use crate::rest::RestClient;

/// One field of a protocol buffer: its number, and its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Held<'a> {
    Number(u64),
    Bytes(&'a [u8]),
    Fixed(&'a [u8]),
}

fn varint(bytes: &mut &[u8]) -> Option<u64> {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let (first, rest) = bytes.split_first()?;
        *bytes = rest;
        value |= u64::from(first & 0x7f) << shift;
        if first & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

fn take<'a>(bytes: &mut &'a [u8], count: u64) -> Option<&'a [u8]> {
    let (taken, rest) = bytes.split_at_checked(usize::try_from(count).ok()?)?;
    *bytes = rest;
    Some(taken)
}

pub fn fields(mut bytes: &[u8]) -> Option<Vec<(u64, Held<'_>)>> {
    let mut found = Vec::new();
    while !bytes.is_empty() {
        let tag = varint(&mut bytes)?;
        let held = match tag & 7 {
            0 => Held::Number(varint(&mut bytes)?),
            1 => Held::Fixed(take(&mut bytes, 8)?),
            2 => {
                let length = varint(&mut bytes)?;
                Held::Bytes(take(&mut bytes, length)?)
            }
            5 => Held::Fixed(take(&mut bytes, 4)?),
            _ => return None,
        };
        found.push((tag >> 3, held));
    }
    Some(found)
}

fn put_varint(out: &mut Vec<u8>, mut value: u64) {
    while value > 0x7f {
        out.push((value & 0x7f) as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

pub fn put(out: &mut Vec<u8>, number: u64, held: &Held<'_>) {
    let kind = match held {
        Held::Number(_) => 0,
        Held::Bytes(_) => 2,
        Held::Fixed(bytes) if bytes.len() == 8 => 1,
        Held::Fixed(_) => 5,
    };
    put_varint(out, (number << 3) | kind);
    match held {
        Held::Number(value) => put_varint(out, *value),
        Held::Bytes(bytes) => {
            put_varint(out, bytes.len() as u64);
            out.extend_from_slice(bytes);
        }
        Held::Fixed(bytes) => out.extend_from_slice(bytes),
    }
}

pub fn text_of(held: &Held<'_>) -> Option<String> {
    match held {
        Held::Bytes(bytes) => String::from_utf8(bytes.to_vec()).ok(),
        _ => None,
    }
}

pub fn number_of(held: &Held<'_>) -> u32 {
    match held {
        Held::Number(value) => u32::try_from(*value).unwrap_or(0),
        _ => 0,
    }
}

/// The bytes of field `wanted`, the last one: empty when it is not there.
pub fn field(bytes: &[u8], wanted: u64) -> Option<&[u8]> {
    let mut found: &[u8] = &[];
    for (number, held) in fields(bytes)? {
        match held {
            Held::Bytes(bytes) if number == wanted => found = bytes,
            _ => {}
        }
    }
    Some(found)
}

/// `bytes` with field `number` as `value`, or without it for none.
pub fn with(bytes: &[u8], number: u64, value: Option<&Held<'_>>) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    for (known, held) in fields(bytes)? {
        if known != number {
            put(&mut out, known, &held);
        }
    }
    if let Some(value) = value {
        put(&mut out, number, value);
    }
    Some(out)
}

pub fn unread() -> crate::Error {
    crate::Error::Protocol("Discord's settings of this account could not be read".into())
}

#[derive(Deserialize)]
struct Settings {
    #[serde(default)]
    settings: String,
    #[serde(default)]
    out_of_date: bool,
}

impl RestClient {
    pub(crate) async fn settings(&self, kind: u8) -> crate::Result<Vec<u8>> {
        let path = format!("/users/@me/settings-proto/{kind}");
        let answer: Settings = self
            .request_json(
                Method::GET,
                &format!("GET {path}"),
                &path,
                Option::<&()>::None,
                true,
            )
            .await?;
        STANDARD.decode(answer.settings).map_err(|_| unread())
    }

    /// Sends the fields that changed, each whole.
    pub(crate) async fn change_settings(&self, kind: u8, changed: &[u8]) -> crate::Result<()> {
        let path = format!("/users/@me/settings-proto/{kind}");
        let body = json!({ "settings": STANDARD.encode(changed) });
        let answer: Settings = self
            .request_json(
                Method::PATCH,
                &format!("PATCH {path}"),
                &path,
                Some(&body),
                true,
            )
            .await?;
        if answer.out_of_date {
            return Err(crate::Error::Protocol(
                "The settings changed on another device: try again".into(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_is_changed_and_the_others_stay() {
        let mut bytes = Vec::new();
        put(&mut bytes, 1, &Held::Bytes(b"one"));
        put(&mut bytes, 3, &Held::Number(300));
        put(&mut bytes, 4, &Held::Fixed(&[1, 2, 3, 4, 5, 6, 7, 8]));
        put(&mut bytes, 5, &Held::Fixed(&[1, 2, 3, 4]));
        assert_eq!(field(&bytes, 1), Some(&b"one"[..]));
        assert_eq!(field(&bytes, 9), Some(&b""[..]));
        let changed = with(&bytes, 1, Some(&Held::Bytes(b"two"))).expect("changed");
        assert_eq!(field(&changed, 1), Some(&b"two"[..]));
        assert_eq!(fields(&changed).expect("fields").len(), 4);
        assert!(fields(&changed)
            .expect("fields")
            .contains(&(3, Held::Number(300))));
        let gone = with(&bytes, 1, None).expect("changed");
        assert_eq!(fields(&gone).expect("fields").len(), 3);
        assert_eq!(with(&[0x12, 0x7f, 1], 1, None), None);
    }
}
