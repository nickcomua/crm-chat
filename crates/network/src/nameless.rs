//! Log lines without the ids and numbers of people: a log is passed around.

/// `text` with every run of eight or more digits (and what a UUID or key in
/// hexadecimal is made of) taken out.
pub fn nameless(text: &str) -> String {
    let of_id = |c: char| c.is_ascii_hexdigit() || c == '-';
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let run = rest.find(|c| !of_id(c)).unwrap_or(rest.len());
        if run == 0 {
            out.push(first);
            rest = &rest[first.len_utf8()..];
            continue;
        }
        let (word, after) = rest.split_at(run);
        let digits = word.chars().filter(char::is_ascii_digit).count();
        // Letters alone are a word ("feedback" has a run of them).
        if word.len() >= 8 && digits >= 3 {
            out.push('…');
        } else {
            out.push_str(word);
        }
        rest = after;
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_line_names_nobody() {
        let line = "a message of 1f0c2a44-1111-4111-8111-9a8b7c6d5e4f was not kept: +31612345678";
        assert_eq!(super::nameless(line), "a message of … was not kept: +…");
        let plain = "Signal answered 409: the feedback facade-faced 12 cafés";
        assert_eq!(super::nameless(plain), plain);
    }
}
