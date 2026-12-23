//! Slack's text, both ways: rich text blocks (what people write) and
//! mrkdwn (what apps write) to words with marks, and words to rich text.

use crm_chat_core::{Entity, EntityKind};
use serde_json::{json, Value};

use crate::emoji;

/// What the ids in a text stand for.
pub trait Names {
    fn person(&self, id: &str) -> Option<String>;
    fn channel(&self, id: &str) -> Option<String>;
}

/// Words with marks, as they are put together.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Text {
    pub text: String,
    pub entities: Vec<Entity>,
    /// `text` in UTF-16 units, which entities count in.
    units: i32,
}

impl Text {
    fn push(&mut self, words: &str) {
        self.text.push_str(words);
        self.units += i32::try_from(words.encode_utf16().count()).unwrap_or(0);
    }

    /// Marks everything since `start`.
    fn mark(&mut self, start: i32, kind: EntityKind) {
        let length = self.units - start;
        if length > 0 {
            self.entities.push(Entity {
                offset: start,
                length,
                kind,
            });
        }
    }

    fn marked(&mut self, words: &str, kind: EntityKind) {
        let start = self.units;
        self.push(words);
        self.mark(start, kind);
    }

    /// Begins a line of its own.
    pub fn line(&mut self) {
        if !self.text.is_empty() && !self.text.ends_with('\n') {
            self.push("\n");
        }
    }

    /// Without the empty lines at its end, and with its marks in order.
    pub fn done(mut self) -> (String, Vec<Entity>) {
        let kept = self.text.trim_end().len();
        self.text.truncate(kept);
        let units = i32::try_from(self.text.encode_utf16().count()).unwrap_or(0);
        for entity in &mut self.entities {
            entity.length = entity.length.min(units - entity.offset);
        }
        self.entities.retain(|entity| entity.length > 0);
        self.entities
            .sort_by_key(|entity| (entity.offset, -entity.length));
        (self.text, self.entities)
    }
}

fn str_of<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}

fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value[key].as_array().map_or(&[], Vec::as_slice)
}

/// A link: marked as one, with its address when the words are others.
fn link(out: &mut Text, url: &str, words: &str) {
    if words.is_empty() || words == url {
        out.marked(url, EntityKind::Url);
    } else {
        out.marked(
            words,
            EntityKind::TextUrl {
                url: url.to_owned(),
            },
        );
    }
}

fn person(out: &mut Text, id: &str, label: &str, names: &dyn Names) {
    let name = names
        .person(id)
        .or_else(|| (!label.is_empty()).then(|| label.to_owned()))
        .unwrap_or_else(|| "someone".to_owned());
    out.marked(&format!("@{name}"), named(id));
}

/// A person's mention, or with no id a channel's or everybody's.
fn named(id: &str) -> EntityKind {
    EntityKind::MentionName {
        user_id: id.to_owned(),
    }
}

fn channel(out: &mut Text, id: &str, label: &str, names: &dyn Names) {
    let name = names
        .channel(id)
        .or_else(|| (!label.is_empty()).then(|| format!("#{label}")))
        .unwrap_or_else(|| "#private-channel".to_owned());
    out.marked(&name, named(""));
}

/// One piece of a line of rich text.
fn piece(out: &mut Text, piece: &Value, names: &dyn Names) {
    let start = out.units;
    match str_of(piece, "type") {
        "link" => link(out, str_of(piece, "url"), str_of(piece, "text")),
        "emoji" => {
            // The tone comes apart from the name.
            let name = str_of(piece, "name");
            let toned = piece["skin_tone"]
                .as_i64()
                .and_then(|tone| emoji::of_name(&format!("{name}::skin-tone-{tone}")));
            out.push(&toned.map_or_else(|| emoji::shown(name), str::to_owned));
        }
        "user" => person(out, str_of(piece, "user_id"), "", names),
        "channel" => channel(out, str_of(piece, "channel_id"), "", names),
        "broadcast" => {
            let to = format!("@{}", str_of(piece, "range"));
            out.marked(&to, named(""));
        }
        "usergroup" => out.marked("@group", named("")),
        "color" => out.push(str_of(piece, "value")),
        "date" => out.push(str_of(piece, "fallback")),
        _ => out.push(str_of(piece, "text")),
    }
    let style = &piece["style"];
    for (name, kind) in [
        ("bold", EntityKind::Bold),
        ("italic", EntityKind::Italic),
        ("strike", EntityKind::Strike),
        ("underline", EntityKind::Underline),
        ("code", EntityKind::Code),
    ] {
        if style[name] == true {
            out.mark(start, kind);
        }
    }
}

fn pieces(out: &mut Text, holder: &Value, names: &dyn Names) {
    for one in list(holder, "elements") {
        piece(out, one, names);
    }
}

/// A `rich_text` block: lines, lists, quotes and code.
fn rich(out: &mut Text, block: &Value, names: &dyn Names) {
    for part in list(block, "elements") {
        out.line();
        let start = out.units;
        match str_of(part, "type") {
            "rich_text_list" => {
                let indent = "  ".repeat(
                    usize::try_from(part["indent"].as_u64().unwrap_or(0).min(8)).unwrap_or(0),
                );
                let first = part["offset"].as_u64().unwrap_or(0) + 1;
                for (number, item) in (first..).zip(list(part, "elements")) {
                    out.line();
                    let mark = if str_of(part, "style") == "ordered" {
                        format!("{indent}{number}. ")
                    } else {
                        format!("{indent}• ")
                    };
                    out.push(&mark);
                    pieces(out, item, names);
                }
            }
            "rich_text_preformatted" => {
                pieces(out, part, names);
                out.mark(start, EntityKind::Pre);
            }
            "rich_text_quote" => {
                pieces(out, part, names);
                out.mark(start, EntityKind::Quote);
            }
            _ => pieces(out, part, names),
        }
    }
}

/// A message's blocks. Those only Slack can show (buttons, inputs) are left
/// out.
pub fn blocks(out: &mut Text, blocks: &[Value], names: &dyn Names) {
    let words = |out: &mut Text, text: &Value| {
        if str_of(text, "type") == "mrkdwn" {
            mrkdwn(out, str_of(text, "text"), names);
        } else {
            out.push(str_of(text, "text"));
        }
    };
    for block in blocks {
        out.line();
        match str_of(block, "type") {
            "rich_text" => rich(out, block, names),
            "section" => {
                words(out, &block["text"]);
                for field in list(block, "fields") {
                    out.line();
                    words(out, field);
                }
            }
            "header" => {
                let start = out.units;
                words(out, &block["text"]);
                out.mark(start, EntityKind::Bold);
            }
            "context" => {
                for part in list(block, "elements") {
                    if str_of(part, "type") != "image" {
                        words(out, part);
                        out.push(" ");
                    }
                }
            }
            "markdown" => out.push(str_of(block, "text")),
            "image" => {
                let title = str_of(&block["title"], "text");
                let words = if title.is_empty() {
                    str_of(block, "alt_text")
                } else {
                    title
                };
                link(out, str_of(block, "image_url"), words);
            }
            _ => {}
        }
    }
}

/// `&lt;`, `&gt;` and `&amp;`: the only characters Slack escapes.
fn plain(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// What stands between `<` and `>`.
fn bracket(out: &mut Text, inside: &str, names: &dyn Names) {
    let (what, label) = inside.split_once('|').unwrap_or((inside, ""));
    let label = plain(label);
    if let Some(id) = what.strip_prefix('@') {
        person(out, id, &label, names);
    } else if let Some(id) = what.strip_prefix('#') {
        channel(out, id, &label, names);
    } else if let Some(special) = what.strip_prefix('!') {
        let name = special.split('^').next().unwrap_or_default();
        if !label.is_empty() {
            out.push(&label);
        } else {
            out.marked(&format!("@{name}"), named(""));
        }
    } else {
        link(out, &plain(what), &label);
    }
}

/// The marks of mrkdwn, and what they make of the words between them.
fn style_of(mark: char) -> Option<EntityKind> {
    match mark {
        '*' => Some(EntityKind::Bold),
        '_' => Some(EntityKind::Italic),
        '~' => Some(EntityKind::Strike),
        _ => None,
    }
}

/// Where the closing `mark` is in `rest`, which begins after the opening
/// one: on the same line, not after a space, and not inside a word.
fn closing(rest: &str, mark: char) -> Option<usize> {
    let mut before = ' ';
    for (at, c) in rest.char_indices() {
        if c == '\n' {
            return None;
        }
        if c == mark && at > 0 && !before.is_whitespace() {
            let after = rest[at + c.len_utf8()..].chars().next();
            if after.is_none_or(|c| !c.is_alphanumeric()) {
                return Some(at);
            }
        }
        before = c;
    }
    None
}

/// Slack's own markup, as apps write it.
pub fn mrkdwn(out: &mut Text, text: &str, names: &dyn Names) {
    let mut rest = text;
    let mut before = ' ';
    // The marks known to have no end on this line: a line of nothing but
    // marks is not searched from each of them.
    let mut endless: Vec<char> = Vec::new();
    while let Some(c) = rest.chars().next() {
        if c == '\n' {
            endless.clear();
        }
        let after = &rest[c.len_utf8()..];
        if c == '<' {
            if let Some(end) = after.find('>') {
                bracket(out, &after[..end], names);
                rest = &after[end + 1..];
                before = '>';
                // It may have gone on to another line.
                endless.clear();
                continue;
            }
        }
        if let Some(code) = rest.strip_prefix("```") {
            if let Some(end) = code.find("```") {
                out.marked(
                    plain(code[..end].trim_matches('\n')).as_str(),
                    EntityKind::Pre,
                );
                rest = &code[end + 3..];
                before = '`';
                endless.clear();
                continue;
            }
        }
        if c == '`' {
            if let Some(end) = after.find(['`', '\n']).filter(|end| *end > 0) {
                if after[end..].starts_with('`') {
                    out.marked(&plain(&after[..end]), EntityKind::Code);
                    rest = &after[end + 1..];
                    before = '`';
                    continue;
                }
            }
        }
        if let Some(kind) = style_of(c).filter(|_| !before.is_alphanumeric()) {
            let opens =
                after.chars().next().is_some_and(|c| !c.is_whitespace()) && !endless.contains(&c);
            let end = opens.then(|| closing(after, c)).flatten();
            if opens && end.is_none() {
                endless.push(c);
            }
            if let Some(end) = end {
                let start = out.units;
                mrkdwn(out, &after[..end], names);
                out.mark(start, kind);
                rest = &after[end + 1..];
                before = c;
                continue;
            }
        }
        if c == ':' {
            if let Some(end) = after.find(':') {
                if let Some(emoji) = emoji::of_name(&after[..end]) {
                    out.push(emoji);
                    rest = &after[end + 1..];
                    before = ':';
                    continue;
                }
            }
        }
        if c == '&' {
            if let Some((word, short)) = [("&lt;", "<"), ("&gt;", ">"), ("&amp;", "&")]
                .into_iter()
                .find(|(word, _)| rest.starts_with(word))
            {
                out.push(short);
                rest = &rest[word.len()..];
                before = '&';
                continue;
            }
        }
        out.push(c.encode_utf8(&mut [0; 4]));
        rest = after;
        before = c;
    }
}

// Out.

/// Where the web addresses in what a person typed are.
fn addresses(text: &str) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = ["https://", "http://"]
        .iter()
        .filter_map(|scheme| text[from..].find(scheme))
        .min()
    {
        let start = from + at;
        let end = text[start..]
            .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"'))
            .map_or(text.len(), |end| start + end);
        // The full stop after an address is the sentence's.
        let address = text[start..end].trim_end_matches(['.', ',', ';', ':', '!', '?', ')', '\'']);
        let whole = start + address.len();
        if address.len() > "https://".len() {
            found.push((start, whole));
        }
        from = end.max(start + 1);
    }
    found
}

/// What a person typed, as rich text: Slack shows it to the letter, and
/// makes no marks of their `*` and `_`.
pub fn typed(text: &str) -> Value {
    let words = |part: &str| (!part.is_empty()).then(|| json!({ "type": "text", "text": part }));
    let mut all = Vec::new();
    let mut from = 0;
    for (start, end) in addresses(text) {
        all.extend(words(&text[from..start]));
        all.push(json!({ "type": "link", "url": &text[start..end] }));
        from = end;
    }
    all.extend(words(&text[from..]));
    json!([{ "type": "rich_text", "elements": [{ "type": "rich_text_section", "elements": all }] }])
}

/// The same for notifications and old clients, where only these count.
pub fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Known;

    impl Names for Known {
        fn person(&self, id: &str) -> Option<String> {
            (id == "U1").then(|| "Ann".to_owned())
        }
        fn channel(&self, id: &str) -> Option<String> {
            (id == "C1").then(|| "#garden".to_owned())
        }
    }

    fn marks(text: &(String, Vec<Entity>)) -> Vec<(String, EntityKind)> {
        let units: Vec<u16> = text.0.encode_utf16().collect();
        let run = |entity: &Entity| {
            let start = usize::try_from(entity.offset).unwrap();
            let end = start + usize::try_from(entity.length).unwrap();
            String::from_utf16(&units[start..end]).unwrap()
        };
        text.1
            .iter()
            .map(|entity| (run(entity), entity.kind.clone()))
            .collect()
    }

    fn from_mrkdwn(text: &str) -> (String, Vec<Entity>) {
        let mut out = Text::default();
        mrkdwn(&mut out, text, &Known);
        out.done()
    }

    /// A sender picks the marks. Each kind holds no other of its own, so
    /// reading goes no deeper than there are kinds, and over each part of
    /// the text a few times only.
    #[test]
    fn a_text_of_nothing_but_marks_is_read() {
        let read_all = || {
            let marks = ["*", "**", "_", "__", "~", "~~", "||", "`"];
            for one in marks {
                for other in marks {
                    let (open, close) = ([one, other].concat(), [other, one].concat());
                    for text in [
                        open.repeat(4_000) + "x" + &close.repeat(4_000),
                        format!(" {open}x").repeat(4_000),
                        format!("{open}x{close} ").repeat(4_000),
                    ] {
                        mrkdwn(&mut Text::default(), &text, &Known);
                    }
                }
            }
        };
        std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(read_all)
            .unwrap()
            .join()
            .unwrap();
    }

    #[test]
    fn rich_text_keeps_its_marks_and_lines() {
        let mut out = Text::default();
        let all = json!([{ "type": "rich_text", "elements": [
            { "type": "rich_text_section", "elements": [
                { "type": "emoji", "name": "wave", "skin_tone": 3 },
                { "type": "text", "text": " hi " },
                { "type": "user", "user_id": "U1" },
                { "type": "text", "text": " see " },
                { "type": "link", "url": "https://a.example", "text": "this", "style": { "bold": true } },
            ]},
            { "type": "rich_text_list", "style": "ordered", "offset": 1, "elements": [
                { "type": "rich_text_section", "elements": [{ "type": "text", "text": "two" }] },
                { "type": "rich_text_section", "elements": [{ "type": "text", "text": "three" }] },
            ]},
            { "type": "rich_text_preformatted", "elements": [{ "type": "text", "text": "let x;\n" }] },
        ]}]);
        blocks(&mut out, all.as_array().unwrap(), &Known);
        let text = out.done();
        assert_eq!(text.0, "👋🏼 hi @Ann see this\n2. two\n3. three\nlet x;");
        assert_eq!(
            marks(&text),
            [
                ("@Ann".to_owned(), named("U1")),
                (
                    "this".to_owned(),
                    EntityKind::TextUrl {
                        url: "https://a.example".into()
                    }
                ),
                ("this".to_owned(), EntityKind::Bold),
                ("let x;".to_owned(), EntityKind::Pre),
            ]
        );
    }

    #[test]
    fn an_apps_markup_is_read() {
        let text = from_mrkdwn(
            "*Build* of <#C1|x> by <@U1> _failed_: <https://ci.example/?a=1&amp;b=2|log> :fire: `a*b*` 2*3*4 &lt;3",
        );
        assert_eq!(
            text.0,
            "Build of #garden by @Ann failed: log 🔥 a*b* 2*3*4 <3"
        );
        assert_eq!(
            marks(&text),
            [
                ("Build".to_owned(), EntityKind::Bold),
                ("#garden".to_owned(), named("")),
                ("@Ann".to_owned(), named("U1")),
                ("failed".to_owned(), EntityKind::Italic),
                (
                    "log".to_owned(),
                    EntityKind::TextUrl {
                        url: "https://ci.example/?a=1&b=2".into()
                    }
                ),
                ("a*b*".to_owned(), EntityKind::Code),
            ]
        );
        // Unknown people and unfinished marks stay readable.
        assert_eq!(from_mrkdwn("<@U9> * a < b ` _x").0, "@someone * a < b ` _x");
        assert_eq!(
            from_mrkdwn("<!here> <!date^1^{date}|today>").0,
            "@here today"
        );
    }

    #[test]
    fn what_was_typed_goes_out_to_the_letter() {
        let out = typed("see *this* https://a.example/x?y=1. ok <b>");
        let pieces = out[0]["elements"][0]["elements"].as_array().unwrap();
        assert_eq!(
            pieces,
            json!([
                { "type": "text", "text": "see *this* " },
                { "type": "link", "url": "https://a.example/x?y=1" },
                { "type": "text", "text": ". ok <b>" },
            ])
            .as_array()
            .unwrap()
        );
        let mut back = Text::default();
        blocks(&mut back, out.as_array().unwrap(), &Known);
        assert_eq!(back.done().0, "see *this* https://a.example/x?y=1. ok <b>");
        assert_eq!(escaped("a<b&c"), "a&lt;b&amp;c");
    }
}
