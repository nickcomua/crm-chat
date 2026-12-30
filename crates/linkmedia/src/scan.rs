//! Finding data in HTML pages without an HTML parser: the sites embed their
//! state as JSON inside `<script>` elements, and the JSON is read with typed
//! serde structs from where it starts.

use serde::de::DeserializeOwned;

/// Deserializes the first JSON value of type `T` that follows one of the
/// occurrences of `marker` (for example `"xig_polaris_media":`). Occurrences
/// whose value does not fit `T` are skipped. `Err` carries the first error
/// when no occurrence fits.
pub(crate) fn json_after<T: DeserializeOwned>(
    text: &str,
    marker: &str,
) -> Option<Result<T, serde_json::Error>> {
    let mut first_error = None;
    for (index, _) in text.match_indices(marker) {
        let rest = &text[index + marker.len()..];
        match serde_json::Deserializer::from_str(rest)
            .into_iter::<T>()
            .next()
        {
            Some(Ok(value)) => return Some(Ok(value)),
            Some(Err(error)) => {
                first_error.get_or_insert(error);
            }
            None => {}
        }
    }
    first_error.map(Err)
}

/// The text inside the `<script>` element whose `id` attribute is `id`.
pub(crate) fn script_by_id<'a>(html: &'a str, id: &str) -> Option<&'a str> {
    let needle = format!("id=\"{id}\"");
    let mut from = 0;
    while let Some(found) = html[from..].find(&needle) {
        let at = from + found;
        let open = html[..at].rfind('<')?;
        if html[open..].starts_with("<script") {
            let start = at + html[at..].find('>')? + 1;
            let end = start + html[start..].find("</script>")?;
            return Some(&html[start..end]);
        }
        from = at + needle.len();
    }
    None
}

/// The value of attribute `attr` on the element whose `id` is `id`.
pub(crate) fn attr_of_id<'a>(html: &'a str, id: &str, attr: &str) -> Option<&'a str> {
    let needle = format!("id=\"{id}\"");
    let at = html.find(&needle)?;
    let open = html[..at].rfind('<')?;
    let close = at + html[at..].find('>')?;
    let tag = &html[open..close];
    let key = format!("{attr}=\"");
    let mut search = 0;
    while let Some(found) = tag[search..].find(&key) {
        let start = search + found;
        // Match a whole attribute name, not the end of a longer one.
        let boundary = start == 0 || tag.as_bytes()[start - 1].is_ascii_whitespace();
        let value_start = start + key.len();
        if boundary {
            let value_end = value_start + tag[value_start..].find('"')?;
            return Some(&tag[value_start..value_end]);
        }
        search = value_start;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Deserialize, Debug, PartialEq)]
    struct Thing {
        a: u32,
    }

    #[test]
    fn json_after_skips_values_of_another_shape() {
        let text = r#"{"x":"thing","thing":null,"y":{"thing":{"a":7},"z":1}}"#;
        let found: Thing = json_after(text, r#""thing":"#).unwrap().unwrap();
        assert_eq!(found, Thing { a: 7 });
        assert!(json_after::<Thing>(text, "\"nothing\":").is_none());
    }

    #[test]
    fn finds_script_and_attributes() {
        let html = r#"<div id="cs" class="eyJ2Ijp7fX0"></div><script type="application/json" id="__DATA__">{"a":1}</script>"#;
        assert_eq!(script_by_id(html, "__DATA__"), Some(r#"{"a":1}"#));
        assert_eq!(attr_of_id(html, "cs", "class"), Some("eyJ2Ijp7fX0"));
        assert_eq!(attr_of_id(html, "cs", "lass"), None);
        assert_eq!(script_by_id(html, "cs"), None);
    }
}
