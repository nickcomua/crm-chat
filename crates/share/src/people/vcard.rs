//! Reading `.vcf` files: vCard 2.1, 3.0 and 4.0 (RFC 2426, RFC 6350), as
//! phones and address books export them. Only what the app keeps of a
//! contact is read: the name, the numbers and the addresses. Folded lines,
//! quoted-printable values (with their soft line breaks, as vCard 2.1 writes
//! them), escapes, groups (`item1.TEL`) and `tel:` / `mailto:` values are
//! understood; everything else is skipped.

use super::Card;

/// Every card in `text`, in order. Cards with neither a name, a number nor
/// an address are left out; a card without `END:VCARD` at the end of the
/// file is kept.
pub fn parse(text: &str) -> Vec<Card> {
    let mut cards = Vec::new();
    let mut card: Option<Draft> = None;
    for line in logical_lines(text) {
        let Some(property) = Property::read(&line) else {
            continue;
        };
        match property.name.as_str() {
            "BEGIN" if property.raw_value.eq_ignore_ascii_case("VCARD") => {
                if let Some(done) = card.take() {
                    cards.extend(done.finish());
                }
                card = Some(Draft::default());
            }
            "END" if property.raw_value.eq_ignore_ascii_case("VCARD") => {
                if let Some(done) = card.take() {
                    cards.extend(done.finish());
                }
            }
            _ => {
                if let Some(draft) = card.as_mut() {
                    draft.take(&property);
                }
            }
        }
    }
    if let Some(done) = card {
        cards.extend(done.finish());
    }
    cards
}

#[derive(Default)]
struct Draft {
    formatted: String,
    structured: String,
    org: String,
    phones: Vec<String>,
    emails: Vec<String>,
}

impl Draft {
    fn take(&mut self, property: &Property) {
        match property.name.as_str() {
            "FN" => self.formatted = property.text(),
            "N" => self.structured = structured_name(&property.decoded()),
            "ORG" => {
                self.org = split_unescaped(&property.decoded(), ';')
                    .into_iter()
                    .map(|part| unescape(&part))
                    .find(|part| !part.trim().is_empty())
                    .unwrap_or_default();
            }
            "TEL" => {
                let phone = property.text();
                let phone = phone.strip_prefix("tel:").unwrap_or(&phone);
                // `tel:+1-555-0102;ext=5`: the number alone.
                let phone = phone.split(';').next().unwrap_or_default().trim();
                if phone.chars().any(|c| c.is_ascii_digit()) {
                    push_new(&mut self.phones, phone.to_owned());
                }
            }
            "EMAIL" => {
                let email = property.text();
                let email = email.strip_prefix("mailto:").unwrap_or(&email).trim();
                if email.contains('@') {
                    push_new(&mut self.emails, email.to_owned());
                }
            }
            _ => {}
        }
    }

    fn finish(self) -> Option<Card> {
        let name = [self.formatted, self.structured, self.org]
            .into_iter()
            .map(|name| name.split_whitespace().collect::<Vec<_>>().join(" "))
            .find(|name| !name.is_empty())
            .or_else(|| self.phones.first().cloned())
            .or_else(|| self.emails.first().cloned())?;
        Some(Card {
            name,
            phones: self.phones,
            emails: self.emails,
        })
    }
}

fn push_new(list: &mut Vec<String>, value: String) {
    if !list.contains(&value) {
        list.push(value);
    }
}

/// `Family;Given;Middle;Prefix;Suffix` as it is said: "Prefix Given Middle
/// Family Suffix".
fn structured_name(value: &str) -> String {
    let parts: Vec<String> = split_unescaped(value, ';')
        .into_iter()
        .map(|part| unescape(&part).replace(',', " "))
        .collect();
    let at = |i: usize| parts.get(i).map(String::as_str).unwrap_or_default();
    [at(3), at(1), at(2), at(0), at(4)]
        .into_iter()
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The file's lines with folding undone: a line that starts with a space or
/// a tab goes on the one before (RFC 6350 3.2), and so does the line after a
/// quoted-printable value's soft break (a last `=`).
fn logical_lines(text: &str) -> Vec<String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines: Vec<String> = Vec::new();
    let mut soft_break = false;
    for raw in text.split('\n') {
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        if soft_break {
            if let Some(last) = lines.last_mut() {
                last.pop(); // the `=`
                last.push_str(raw.trim_start());
                soft_break = is_soft_break(last);
                continue;
            }
        }
        if let (Some(rest), Some(last)) = (
            raw.strip_prefix(' ').or_else(|| raw.strip_prefix('\t')),
            lines.last_mut(),
        ) {
            last.push_str(rest);
        } else if raw.trim().is_empty() {
            continue;
        } else {
            lines.push(raw.to_owned());
        }
        soft_break = lines.last().is_some_and(|line| is_soft_break(line));
    }
    lines
}

/// A quoted-printable line that ends in `=` goes on in the next.
fn is_soft_break(line: &str) -> bool {
    line.ends_with('=')
        && line
            .split_once(':')
            .is_some_and(|(head, _)| head.to_ascii_uppercase().contains("QUOTED-PRINTABLE"))
}

struct Property {
    /// Upper case, without its group.
    name: String,
    params: Vec<(String, String)>,
    raw_value: String,
}

impl Property {
    fn read(line: &str) -> Option<Self> {
        let colon = value_start(line)?;
        let (head, value) = (&line[..colon], &line[colon + 1..]);
        let mut parts = split_unescaped_quoted(head, ';').into_iter();
        let name = parts.next()?;
        let name = name
            .rsplit('.')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_uppercase();
        let params = parts
            .map(|param| match param.split_once('=') {
                Some((key, value)) => (
                    key.trim().to_ascii_uppercase(),
                    value.trim().trim_matches('"').to_owned(),
                ),
                // vCard 2.1's bare `;CELL;QUOTED-PRINTABLE`.
                None => ("TYPE".to_owned(), param.trim().to_owned()),
            })
            .collect();
        Some(Self {
            name,
            params,
            raw_value: value.trim().to_owned(),
        })
    }

    fn param<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.params
            .iter()
            .filter(move |(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    fn quoted_printable(&self) -> bool {
        self.param("ENCODING")
            .chain(self.param("TYPE"))
            .any(|v| v.eq_ignore_ascii_case("QUOTED-PRINTABLE"))
    }

    /// The value with its transfer encoding undone, escapes kept.
    fn decoded(&self) -> String {
        if !self.quoted_printable() {
            return self.raw_value.clone();
        }
        let bytes = quoted_printable(&self.raw_value);
        let latin = self.param("CHARSET").any(|charset| {
            let charset = charset.to_ascii_uppercase();
            charset.starts_with("ISO-8859") || charset.starts_with("WINDOWS-125")
        });
        if latin {
            bytes.iter().map(|&b| char::from(b)).collect()
        } else {
            String::from_utf8_lossy(&bytes).into_owned()
        }
    }

    /// A text value: decoded, unescaped, trimmed.
    fn text(&self) -> String {
        unescape(&self.decoded()).trim().to_owned()
    }
}

/// Where the value begins: the first colon outside a quoted parameter.
fn value_start(line: &str) -> Option<usize> {
    let mut quoted = false;
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ':' if !quoted => return Some(i),
            _ => {}
        }
    }
    None
}

fn quoted_printable(value: &str) -> Vec<u8> {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'=' {
            let hex = bytes.get(i + 1..i + 3).and_then(|pair| {
                std::str::from_utf8(pair)
                    .ok()
                    .and_then(|pair| u8::from_str_radix(pair, 16).ok())
            });
            if let Some(byte) = hex {
                out.push(byte);
                i += 3;
                continue;
            }
            if i + 1 == bytes.len() {
                // A soft break left at the very end.
                break;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

/// Splits at `separator` where it is not escaped with a backslash.
fn split_unescaped(value: &str, separator: char) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut escaped = false;
    for c in value.chars() {
        let last = parts.last_mut().expect("one part");
        if escaped {
            last.push('\\');
            last.push(c);
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == separator {
            parts.push(String::new());
        } else {
            last.push(c);
        }
    }
    parts
}

/// Splits a property's name and parameters, where values may be quoted.
fn split_unescaped_quoted(value: &str, separator: char) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut quoted = false;
    for c in value.chars() {
        if c == '"' {
            quoted = !quoted;
        }
        if c == separator && !quoted {
            parts.push(String::new());
        } else {
            parts.last_mut().expect("one part").push(c);
        }
    }
    parts
}

fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n' | 'N') => out.push('\n'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(name: &str, phones: &[&str], emails: &[&str]) -> Card {
        Card {
            name: name.to_owned(),
            phones: phones.iter().map(|p| (*p).to_owned()).collect(),
            emails: emails.iter().map(|e| (*e).to_owned()).collect(),
        }
    }

    #[test]
    fn reads_a_version_3_card() {
        let text = "BEGIN:VCARD\r\nVERSION:3.0\r\nN:Doe;Jane;;;\r\nFN:Jane Doe\r\n\
                    TEL;TYPE=CELL:+1 555 0101\r\nTEL;TYPE=HOME:+1 555 0109\r\n\
                    EMAIL;TYPE=INTERNET:jane@example.com\r\nEND:VCARD\r\n";
        assert_eq!(
            parse(text),
            [card(
                "Jane Doe",
                &["+1 555 0101", "+1 555 0109"],
                &["jane@example.com"]
            )]
        );
    }

    #[test]
    fn reads_a_version_4_card_with_uris_and_groups() {
        let text = "BEGIN:VCARD\nVERSION:4.0\nFN:Ann Example\n\
                    item1.TEL;VALUE=uri;TYPE=\"voice,cell\":tel:+1-555-0104;ext=7\n\
                    EMAIL;PREF=1:mailto:ann@example.org\nEND:VCARD\n";
        assert_eq!(
            parse(text),
            [card("Ann Example", &["+1-555-0104"], &["ann@example.org"])]
        );
    }

    #[test]
    fn reads_several_cards_and_skips_empty_ones() {
        let text = "BEGIN:VCARD\nVERSION:3.0\nFN:One\nTEL:+1 555 0111\nEND:VCARD\n\
                    BEGIN:VCARD\nVERSION:3.0\nEND:VCARD\n\
                    BEGIN:VCARD\nVERSION:3.0\nFN:Two\nEMAIL:two@example.com\nEND:VCARD\n";
        assert_eq!(
            parse(text),
            [
                card("One", &["+1 555 0111"], &[]),
                card("Two", &[], &["two@example.com"])
            ]
        );
    }

    #[test]
    fn unfolds_folded_lines() {
        let text =
            "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:A very long name that the \r\n writer folded\r\n\
                    EMAIL:folded@exa\r\n\tmple.com\r\nEND:VCARD\r\n";
        assert_eq!(
            parse(text),
            [card(
                "A very long name that the writer folded",
                &[],
                &["folded@example.com"]
            )]
        );
    }

    #[test]
    fn decodes_quoted_printable_with_soft_breaks() {
        // As Android's contacts app exports vCard 2.1.
        let text = "BEGIN:VCARD\r\nVERSION:2.1\r\n\
                    N;CHARSET=UTF-8;ENCODING=QUOTED-PRINTABLE:=D0=9F=D0=B5=D1=82=D1=80=D0=BE;=D0=86=\r\n\
                    =D0=B2=D0=B0=D0=BD;;;\r\n\
                    TEL;CELL:+1 555 0105\r\nEND:VCARD\r\n";
        assert_eq!(parse(text), [card("Іван Петро", &["+1 555 0105"], &[])]);
    }

    #[test]
    fn decodes_bare_quoted_printable_in_latin_1() {
        let text = "BEGIN:VCARD\nVERSION:2.1\nFN;CHARSET=ISO-8859-1;QUOTED-PRINTABLE:Ren=E9e\n\
                    TEL;HOME;VOICE:555-0106\nEND:VCARD\n";
        assert_eq!(parse(text), [card("Renée", &["555-0106"], &[])]);
    }

    #[test]
    fn names_a_card_from_its_parts_its_organisation_or_number() {
        let text = "BEGIN:VCARD\nVERSION:3.0\nN:Example;Bo;Q;Dr.;Jr.\nEND:VCARD\n\
                    BEGIN:VCARD\nVERSION:3.0\nORG:Example Shop\\, Ltd;Sales\nTEL:555-0107\nEND:VCARD\n\
                    BEGIN:VCARD\nVERSION:3.0\nTEL:555-0108\nEND:VCARD\n";
        let names: Vec<String> = parse(text).into_iter().map(|c| c.name).collect();
        assert_eq!(
            names,
            ["Dr. Bo Q Example Jr.", "Example Shop, Ltd", "555-0108"]
        );
    }

    #[test]
    fn unescapes_values_and_ignores_unknown_properties() {
        let text = "\u{feff}BEGIN:VCARD\nVERSION:3.0\nFN:Semi\\; Colon\\, Comma\n\
                    PHOTO;ENCODING=b;TYPE=JPEG:AAAA\nNOTE:x\\ny\nTEL:not a number\n\
                    TEL:+1 555 0110\nTEL:+1 555 0110\nEND:VCARD\n";
        assert_eq!(
            parse(text),
            [card("Semi; Colon, Comma", &["+1 555 0110"], &[])]
        );
    }

    #[test]
    fn keeps_a_card_left_open_at_the_end() {
        let text = "BEGIN:VCARD\nVERSION:3.0\nFN:Open\nTEL:555-0112";
        assert_eq!(parse(text), [card("Open", &["555-0112"], &[])]);
    }

    #[test]
    fn reads_nothing_from_what_is_no_vcard() {
        assert!(parse("").is_empty());
        assert!(parse("hello\nworld").is_empty());
        assert!(parse("FN:Outside\nTEL:555").is_empty());
    }
}
