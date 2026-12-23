//! Changing one field of an encoded protobuf message and nothing else.
//!
//! What the person's devices share has fields this app does not know yet. To
//! read a record and write it back whole would lose those, on the phone too:
//! so a record is changed where it lies.

use std::ops::Range;

/// A field as it lies in the message.
struct Field {
    number: u32,
    /// With its tag.
    whole: Range<usize>,
    /// Without its tag, and without the length of one that has a length.
    value: Range<usize>,
}

const VARINT: u32 = 0;
const LENGTH: u32 = 2;

fn varint(bytes: &[u8], at: &mut usize) -> Option<u64> {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let byte = *bytes.get(*at)?;
        *at += 1;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

fn put_varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push(value as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

/// `None`: this is no protobuf message.
fn fields(bytes: &[u8]) -> Option<Vec<Field>> {
    let mut fields = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let start = at;
        let tag = varint(bytes, &mut at)?;
        let mut from = at;
        match (tag & 7) as u32 {
            VARINT => {
                varint(bytes, &mut at)?;
            }
            1 => at += 8,
            LENGTH => {
                let length = usize::try_from(varint(bytes, &mut at)?).ok()?;
                from = at;
                at = at.checked_add(length)?;
            }
            5 => at += 4,
            _ => return None,
        }
        if at > bytes.len() {
            return None;
        }
        fields.push(Field {
            number: u32::try_from(tag >> 3).ok()?,
            whole: start..at,
            value: from..at,
        });
    }
    Some(fields)
}

/// The values of a field that has a length: a message, bytes or text.
pub fn values(bytes: &[u8], number: u32) -> Option<Vec<&[u8]>> {
    let fields = fields(bytes)?.into_iter();
    Some(
        fields
            .filter(|field| field.number == number)
            .map(|field| &bytes[field.value])
            .collect(),
    )
}

/// The message without the fields of this number that `gone` picks.
fn without(bytes: &[u8], number: u32, gone: impl Fn(&[u8]) -> bool) -> Option<Vec<u8>> {
    let mut left = Vec::with_capacity(bytes.len());
    for field in fields(bytes)? {
        if field.number != number || !gone(&bytes[field.value]) {
            left.extend_from_slice(&bytes[field.whole]);
        }
    }
    Some(left)
}

/// Sets a number or a yes or no; 0 takes the field out, as protobuf has it.
pub fn set_number(bytes: &[u8], number: u32, value: u64) -> Option<Vec<u8>> {
    let mut set = without(bytes, number, |_| true)?;
    if value != 0 {
        put_varint(&mut set, u64::from(number << 3 | VARINT));
        put_varint(&mut set, value);
    }
    Some(set)
}

fn add(bytes: &mut Vec<u8>, number: u32, value: &[u8]) {
    put_varint(bytes, u64::from(number << 3 | LENGTH));
    put_varint(bytes, value.len() as u64);
    bytes.extend_from_slice(value);
}

/// Takes out the values `gone` picks from a list, and puts `new` at its end.
pub fn change_list(
    bytes: &[u8],
    number: u32,
    gone: impl Fn(&[u8]) -> bool,
    new: Option<&[u8]>,
) -> Option<Vec<u8>> {
    let mut changed = without(bytes, number, gone)?;
    if let Some(new) = new {
        add(&mut changed, number, new);
    }
    Some(changed)
}

/// Sets a text, some bytes or a message; an empty one takes the field out.
pub fn set_value(bytes: &[u8], number: u32, value: &[u8]) -> Option<Vec<u8>> {
    change_list(
        bytes,
        number,
        |_| true,
        Some(value).filter(|value| !value.is_empty()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use presage::libsignal_service::prelude::ProtobufMessage;
    use presage::libsignal_service::proto::{ContactRecord, ManifestRecord};

    #[test]
    fn one_field_changes_and_the_rest_stays_even_unknown_ones() {
        let record = ContactRecord {
            aci: "a".into(),
            profile_key: vec![7; 32],
            archived: true,
            muted_until_timestamp: 5,
            note: "hello".into(),
            ..Default::default()
        };
        let mut bytes = record.encode_to_vec();
        // Fields of a later version: a number, bytes, and fixed ones.
        let mut later = Vec::new();
        put_varint(&mut later, 900 << 3);
        put_varint(&mut later, 1 << 40);
        add(&mut later, 901, b"later");
        later.extend([0xb1, 0x38, 1, 2, 3, 4, 5, 6, 7, 8]);
        later.extend([0xb5, 0x38, 1, 2, 3, 4]);
        bytes.extend(&later);

        let set = set_number(&bytes, 11, 0).expect("read");
        let set = set_number(&set, 13, i64::MAX as u64).expect("read");
        let set = set_value(&set, 23, b"").expect("read");
        let holds = set.windows(later.len()).any(|part| part == later);
        assert!(holds, "the later fields are gone");
        assert_eq!(
            ContactRecord::decode(&*set).expect("a record"),
            ContactRecord {
                archived: false,
                muted_until_timestamp: i64::MAX as u64,
                note: String::new(),
                ..record
            }
        );
    }

    #[test]
    fn a_list_changes_by_its_values() {
        let id = |raw: u8| {
            use presage::libsignal_service::proto::manifest_record::Identifier;
            Identifier {
                raw: vec![raw],
                r#type: 1,
            }
        };
        let manifest = ManifestRecord {
            version: 3,
            identifiers: vec![id(1), id(2)],
            ..Default::default()
        };
        let old = id(1).encode_to_vec();
        let new = id(9).encode_to_vec();
        let bytes = manifest.encode_to_vec();
        let bytes = change_list(&bytes, 2, |value| value == old, Some(&new)).expect("read");
        let read = ManifestRecord::decode(&*bytes).expect("a manifest");
        assert_eq!(read.identifiers, [id(2), id(9)]);
        assert_eq!(values(&bytes, 2).expect("read").len(), 2);
    }

    #[test]
    fn what_is_no_message_is_not_changed() {
        for bad in [&[0x0a, 5, 1][..], &[0xff], &[0x0b], &[0x09, 1]] {
            assert_eq!(set_number(bad, 1, 1), None);
        }
    }
}
