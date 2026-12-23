//! The marks for what TDLib's markdown has none for: `<u>underline</u>`,
//! and `> ` at the start of a line for a quote. Read after TDLib read its
//! own, so an edit keeps both, and the page's formatting has them.

use tdlib_rs::enums::TextEntityType;
use tdlib_rs::types::{FormattedText, TextEntity};

const OPEN: &str = "<u>";
const CLOSE: &str = "</u>";
const QUOTE: &str = "> ";

/// Whether the text at `at` is code: marks in it are its own characters.
fn in_code(entities: &[TextEntity], at: usize) -> bool {
    entities.iter().any(|entity| {
        let from = usize::try_from(entity.offset).unwrap_or(0);
        let until = from + usize::try_from(entity.length).unwrap_or(0);
        matches!(
            entity.r#type,
            TextEntityType::Code | TextEntityType::Pre | TextEntityType::PreCode(_)
        ) && (from..until).contains(&at)
    })
}

/// Where `mark` begins next in `text`, in UTF-16 units, outside code.
fn find(text: &[u16], mark: &[u16], from: usize, entities: &[TextEntity]) -> Option<usize> {
    (from..=text.len().checked_sub(mark.len())?)
        .find(|&at| text[at..].starts_with(mark) && !in_code(entities, at))
}

/// Takes the marks out of a text, and puts their formatting in.
pub(crate) fn read(parsed: FormattedText) -> FormattedText {
    let text: Vec<u16> = parsed.text.encode_utf16().collect();
    let units = |mark: &str| mark.encode_utf16().collect::<Vec<u16>>();
    let (open, close, quote) = (units(OPEN), units(CLOSE), units(QUOTE));
    // What goes, and what is formatted, both by the text as it is.
    let mut gone: Vec<(usize, usize)> = Vec::new();
    let mut runs: Vec<(usize, usize, TextEntityType)> = Vec::new();

    let mut at = 0;
    while let Some(start) = find(&text, &open, at, &parsed.entities) {
        let inner = start + open.len();
        let Some(end) = find(&text, &close, inner, &parsed.entities) else {
            break;
        };
        if end > inner {
            gone.push((start, open.len()));
            gone.push((end, close.len()));
            runs.push((inner, end, TextEntityType::Underline));
        }
        at = end + close.len();
    }

    let newline = u16::from(b'\n');
    let mut start = 0;
    let mut quoted: Option<(usize, usize)> = None;
    for line in text.split_inclusive(|unit| *unit == newline) {
        let end = start + line.len() - usize::from(line.last() == Some(&newline));
        if line.starts_with(&quote)
            && end > start + quote.len()
            && !in_code(&parsed.entities, start)
        {
            gone.push((start, quote.len()));
            quoted = Some((quoted.map_or(start, |(from, _)| from), end));
        } else if let Some((from, until)) = quoted.take() {
            runs.push((from, until, TextEntityType::BlockQuote));
        }
        start += line.len();
    }
    if let Some((from, until)) = quoted {
        runs.push((from, until, TextEntityType::BlockQuote));
    }
    if gone.is_empty() {
        return parsed;
    }

    gone.sort_unstable();
    let moved = |at: usize| {
        at - gone
            .iter()
            .map(|&(from, length)| length.min(at.saturating_sub(from)))
            .sum::<usize>()
    };
    let mut left = Vec::with_capacity(text.len());
    let mut from = 0;
    for &(at, length) in &gone {
        left.extend_from_slice(&text[from..at]);
        from = at + length;
    }
    left.extend_from_slice(&text[from..]);

    let known = parsed.entities.into_iter().map(|entity| {
        let from = usize::try_from(entity.offset).unwrap_or(0);
        let until = from + usize::try_from(entity.length).unwrap_or(0);
        (from, until, entity.r#type)
    });
    let mut entities: Vec<TextEntity> = known
        .chain(runs)
        .filter_map(|(from, until, kind)| {
            let (from, until) = (moved(from), moved(until));
            (until > from).then(|| TextEntity {
                offset: i32::try_from(from).unwrap_or(i32::MAX),
                length: i32::try_from(until - from).unwrap_or(i32::MAX),
                r#type: kind,
            })
        })
        .collect();
    // The longer of two that begin together encloses the other, and a quote
    // what is as long.
    entities.sort_by_key(|entity| {
        let quote = matches!(entity.r#type, TextEntityType::BlockQuote);
        (entity.offset, -entity.length, !quote)
    });
    FormattedText {
        text: String::from_utf16_lossy(&left),
        entities,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str, entities: &[(i32, i32, TextEntityType)]) -> FormattedText {
        FormattedText {
            text: text.into(),
            entities: entities
                .iter()
                .cloned()
                .map(|(offset, length, r#type)| TextEntity {
                    offset,
                    length,
                    r#type,
                })
                .collect(),
        }
    }

    #[test]
    fn underline_and_quotes_are_read_from_their_marks() {
        // As TDLib leaves it once its own marks are read ("😀" is two units).
        let parsed = text("😀 <u>under</u> bold", &[(16, 4, TextEntityType::Bold)]);
        assert_eq!(
            read(parsed),
            text(
                "😀 under bold",
                &[
                    (3, 5, TextEntityType::Underline),
                    (9, 4, TextEntityType::Bold)
                ]
            )
        );
        assert_eq!(
            read(text(
                "a\n> one\n> two\nb",
                &[(4, 9, TextEntityType::Italic)]
            )),
            text(
                "a\none\ntwo\nb",
                &[
                    (2, 7, TextEntityType::BlockQuote),
                    (2, 7, TextEntityType::Italic)
                ]
            )
        );
    }

    #[test]
    fn what_is_no_mark_stays() {
        for plain in ["a > b", ">", "> ", "<u>open", "<u></u>", ">x"] {
            assert_eq!(read(text(plain, &[])), text(plain, &[]), "{plain}");
        }
        let code = text("<u>x</u>", &[(0, 8, TextEntityType::Code)]);
        assert_eq!(read(code.clone()), code);
    }
}
