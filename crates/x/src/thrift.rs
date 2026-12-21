//! Reads single fields out of Thrift's binary protocol, which X Chat's
//! events are in: a field is its type (one byte), its number (two) and its
//! value; a zero type ends a structure.

const STRUCT: u8 = 12;
const STRING: u8 = 11;
/// No event nests deeper.
const DEEPEST: usize = 32;

fn take<'a>(from: &mut &'a [u8], count: usize) -> Option<&'a [u8]> {
    let (taken, rest) = from.split_at_checked(count)?;
    *from = rest;
    Some(taken)
}

fn length(from: &mut &[u8]) -> Option<usize> {
    let bytes = take(from, 4)?.try_into().ok()?;
    usize::try_from(i32::from_be_bytes(bytes)).ok()
}

/// Goes past one value.
fn skip(from: &mut &[u8], kind: u8, deep: usize) -> Option<()> {
    if deep > DEEPEST {
        return None;
    }
    let size = match kind {
        2 | 3 => 1,
        6 => 2,
        8 => 4,
        4 | 10 => 8,
        STRING => length(from)?,
        STRUCT => loop {
            let kind = take(from, 1)?[0];
            if kind == 0 {
                return Some(());
            }
            take(from, 2)?;
            skip(from, kind, deep + 1)?;
        },
        13 => {
            let kinds = take(from, 2)?;
            for _ in 0..length(from)? {
                skip(from, kinds[0], deep + 1)?;
                skip(from, kinds[1], deep + 1)?;
            }
            return Some(());
        }
        14 | 15 => {
            let kind = take(from, 1)?[0];
            for _ in 0..length(from)? {
                skip(from, kind, deep + 1)?;
            }
            return Some(());
        }
        _ => return None,
    };
    take(from, size).map(drop)
}

/// The bytes of the text or data at `path`: the numbers of the structures
/// to go into, then the field's own.
pub fn find<'a>(mut from: &'a [u8], path: &[u16]) -> Option<&'a [u8]> {
    let (wanted, deeper) = path.split_first()?;
    loop {
        let kind = take(&mut from, 1)?[0];
        if kind == 0 {
            return None;
        }
        let number = u16::from_be_bytes(take(&mut from, 2)?.try_into().ok()?);
        if number != *wanted {
            skip(&mut from, kind, 0)?;
        } else if deeper.is_empty() {
            if kind != STRING {
                return None;
            }
            let length = length(&mut from)?;
            return take(&mut from, length);
        } else if kind == STRUCT {
            return find(from, deeper);
        } else {
            return None;
        }
    }
}

pub fn text<'a>(from: &'a [u8], path: &[u16]) -> Option<&'a str> {
    std::str::from_utf8(find(from, path)?).ok()
}

#[cfg(test)]
pub mod write {
    //! The other way, for the tests.

    pub fn text(number: u16, text: &[u8]) -> Vec<u8> {
        let mut out = vec![super::STRING];
        out.extend(number.to_be_bytes());
        out.extend(u32::try_from(text.len()).unwrap().to_be_bytes());
        out.extend(text);
        out
    }

    pub fn structure(number: u16, fields: &[Vec<u8>]) -> Vec<u8> {
        let mut out = vec![super::STRUCT];
        out.extend(number.to_be_bytes());
        out.extend(whole(fields));
        out
    }

    pub fn whole(fields: &[Vec<u8>]) -> Vec<u8> {
        let mut out = fields.concat();
        out.push(0);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::write::{structure, text as put, whole};
    use super::*;

    #[test]
    fn fields_are_found_past_others() {
        let number = [vec![8, 0, 2], 77_i32.to_be_bytes().to_vec()].concat();
        // A list of two texts, and a map of a byte to a number.
        let list = [
            vec![15, 0, 3, STRING, 0, 0, 0, 2],
            vec![0, 0, 0, 1, b'x', 0, 0, 0, 0],
        ]
        .concat();
        let map = vec![13, 0, 4, 3, 6, 0, 0, 0, 1, 9, 0, 1];
        let inner = structure(
            7,
            &[put(1, b"no"), structure(5, &[put(100, "так".as_bytes())])],
        );
        let bytes = whole(&[put(1, b"first"), number, list, map, inner]);
        assert_eq!(text(&bytes, &[1]), Some("first"));
        assert_eq!(text(&bytes, &[7, 5, 100]), Some("так"));
        assert_eq!(text(&bytes, &[7, 5, 1]), None);
        assert_eq!(text(&bytes, &[2]), None, "not a text");
        assert_eq!(text(&bytes, &[9]), None);
    }

    #[test]
    fn broken_data_is_refused() {
        let bytes = whole(&[put(1, b"first"), structure(7, &[put(1, b"deep")])]);
        for end in 0..bytes.len() {
            let _ = find(&bytes[..end], &[7, 1]);
        }
        assert_eq!(find(&[STRING, 0, 1, 255, 255, 255, 255], &[1]), None);
        let deep = [STRUCT, 0, 1].repeat(5000);
        assert_eq!(find(&deep, &[2]), None);
    }
}
