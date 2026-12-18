//! Values a Facebook or Instagram page embeds for its scripts.
//!
//! The server writes its configuration into the HTML as `define` entries:
//! `["Name",[],{…},123]`. The page's scripts read them at start; so does
//! this client. Shared with Instagram.

use serde::de::DeserializeOwned;

/// The JSON object of the first `["name",[],{…}` entry, as text.
pub fn define_json<'a>(html: &'a str, name: &str) -> Option<&'a str> {
    let marker = format!("[\"{name}\",[],{{");
    let start = html.find(&marker)? + marker.len() - 1;
    json_value_at(html, start)
}

/// The first `["name",[],{…}` entry, decoded.
pub fn define<T: DeserializeOwned>(html: &str, name: &str) -> Option<T> {
    serde_json::from_str(define_json(html, name)?).ok()
}

/// The JSON object or array starting at byte `start` (which must be `{` or
/// `[`), found by matching brackets outside strings.
pub fn json_value_at(text: &str, start: usize) -> Option<&str> {
    let bytes = text.as_bytes();
    let open = *bytes.get(start)?;
    if open != b'{' && open != b'[' {
        return None;
    }
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for (offset, &byte) in bytes[start..].iter().enumerate() {
        if in_string {
            match byte {
                _ if escaped => escaped = false,
                b'\\' => escaped = true,
                b'"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match byte {
            b'"' => in_string = true,
            b'{' | b'[' => depth += 1,
            b'}' | b']' => {
                depth -= 1;
                if depth == 0 {
                    return text.get(start..start + offset + 1);
                }
            }
            _ => {}
        }
    }
    None
}

/// The `jazoest` form field that goes with an `fb_dtsg` token: "2" and the
/// sum of the token's character codes.
pub fn jazoest(dtsg: &str) -> String {
    let sum: u32 = dtsg.chars().map(|c| c as u32).sum();
    format!("2{sum}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_define_entries() {
        let html = r#"<script>require("x",[["LSD",[],{"token":"a}b\"c"},323],["DTSGInitialData",[],{"token":"t:1"},258]])</script>"#;
        #[derive(serde::Deserialize)]
        struct Token {
            token: String,
        }
        assert_eq!(define_json(html, "LSD"), Some(r#"{"token":"a}b\"c"}"#));
        let dtsg: Token = define(html, "DTSGInitialData").unwrap();
        assert_eq!(dtsg.token, "t:1");
        assert!(define_json(html, "Missing").is_none());
    }

    #[test]
    fn computes_jazoest() {
        assert_eq!(jazoest("ab"), "2195");
    }
}
