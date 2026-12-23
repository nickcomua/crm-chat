//! Formatting carried from one network's text to another's.
//!
//! Every network sends formatting as marks typed in the text (`**bold**`),
//! but not the same marks. A message to send again on another network is
//! read into characters and [`Entity`]s ([`read`], for networks whose
//! messages arrive with the marks still in them), and written with the
//! other's marks ([`write`]). What a network has no mark for is left out;
//! a link behind other text is written out where it cannot be hidden.

use crm_chat_core::{Entity, EntityKind};

/// How a network marks formatting in the text it is given to send.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Markup {
    /// No formatting.
    #[default]
    Plain,
    /// TDLib's `parseMarkdown`, as Telegram's desktop app takes it, with
    /// `<u>underline</u>` and `> quote` besides.
    Telegram,
    /// `*bold*`, `_italic_`, `~strike~`, `` `code` ``, `> quote`.
    WhatsApp,
    /// Discord's Markdown.
    Discord,
    /// Telegram's marks, which leave the text before it goes
    /// ([`typed`](crate::typed::typed)); no links or quotes.
    Signal,
}

impl Markup {
    /// Its name for the page (`Markup` in `web/src/networks.ts`).
    pub fn name(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::Telegram => "telegram",
            Self::WhatsApp => "whatsapp",
            Self::Discord => "discord",
            Self::Signal => "signal",
        }
    }
}

/// What closes a run opened with this mark.
fn end_of(mark: &'static str) -> &'static str {
    if mark == "<u>" {
        "</u>"
    } else {
        mark
    }
}

/// The mark before a run, `None` for a kind the network cannot mark.
fn marks(kind: &EntityKind, to: Markup) -> Option<&'static str> {
    Some(match (to, kind) {
        (Markup::Plain, _) => return None,
        (Markup::WhatsApp, EntityKind::Bold) => "*",
        (_, EntityKind::Bold) => "**",
        (Markup::Telegram | Markup::Signal, EntityKind::Italic) => "__",
        (Markup::Discord, EntityKind::Italic) => "*",
        (_, EntityKind::Italic) => "_",
        (Markup::Discord, EntityKind::Underline) => "__",
        (Markup::Telegram, EntityKind::Underline) => "<u>",
        (Markup::WhatsApp, EntityKind::Strike) => "~",
        (_, EntityKind::Strike) => "~~",
        (Markup::Telegram | Markup::Discord | Markup::Signal, EntityKind::Spoiler) => "||",
        (_, EntityKind::Code) => "`",
        (_, EntityKind::Pre) => "```",
        _ => return None,
    })
}

/// A UTF-16 offset's place in `text`, in bytes; the end when past it.
fn byte_at(text: &str, offset: i32) -> usize {
    let offset = usize::try_from(offset).unwrap_or(0);
    let mut units = 0;
    for (at, char) in text.char_indices() {
        if units >= offset {
            return at;
        }
        units += char.len_utf16();
    }
    text.len()
}

fn units(text: &str) -> i32 {
    i32::try_from(text.encode_utf16().count()).unwrap_or(i32::MAX)
}

/// `text` with its formatting in the marks of `to`.
pub fn write(text: &str, entities: &[Entity], to: Markup) -> String {
    // What goes in at each place, with the length of its run: at one place,
    // ends come before starts, the shorter run's end first and the longer
    // run's start first, so marks nest.
    let mut starts: Vec<(usize, usize, String)> = Vec::new();
    let mut ends: Vec<(usize, usize, String)> = Vec::new();
    for entity in entities {
        let from = byte_at(text, entity.offset);
        let until = byte_at(text, entity.offset.saturating_add(entity.length));
        if let EntityKind::TextUrl { url } = &entity.kind {
            let shown = text[from..until].trim();
            if shown.is_empty()
                || shown == url
                || shown.trim_end_matches('/') == url.trim_end_matches('/')
            {
                continue;
            }
            if matches!(to, Markup::Telegram | Markup::Discord) {
                starts.push((from, until - from, "[".into()));
                ends.push((until, until - from, format!("]({url})")));
            } else {
                ends.push((until, until - from, format!(" ({url})")));
            }
            continue;
        }
        if entity.kind == EntityKind::Quote {
            if to != Markup::Plain {
                let mut at = from;
                for line in text[from..until].split_inclusive('\n') {
                    starts.push((at, usize::MAX, "> ".into()));
                    at += line.len();
                }
            }
            continue;
        }
        let Some(mark) = marks(&entity.kind, to) else {
            continue;
        };
        // Marks hold on to what they mark, without spaces between, and
        // WhatsApp's do not cross lines.
        let whole = entity.kind == EntityKind::Pre || to != Markup::WhatsApp;
        let mut at = from;
        let run = &text[from..until];
        let lines: Vec<&str> = if whole {
            vec![run]
        } else {
            run.split_inclusive('\n').collect()
        };
        for line in lines {
            let start = at + (line.len() - line.trim_start().len());
            let end = at + line.trim_end().len();
            at += line.len();
            if start < end {
                starts.push((start, end - start, mark.into()));
                ends.push((end, end - start, end_of(mark).into()));
            }
        }
    }
    starts.sort_by_key(|(at, length, _)| (*at, std::cmp::Reverse(*length)));
    // Runs of one length close in the opposite order they opened.
    ends.reverse();
    ends.sort_by_key(|(at, length, _)| (*at, *length));
    let mut written = String::with_capacity(text.len());
    let (mut starts, mut ends) = (starts.into_iter().peekable(), ends.into_iter().peekable());
    let places = text.char_indices().map(|(at, char)| (at, Some(char)));
    for (at, char) in places.chain([(text.len(), None)]) {
        while let Some((_, _, mark)) = ends.next_if(|(place, _, _)| *place <= at) {
            written.push_str(&mark);
        }
        while let Some((_, _, mark)) = starts.next_if(|(place, _, _)| *place <= at) {
            written.push_str(&mark);
        }
        written.extend(char);
    }
    written
}

/// The characters and formatting of a text whose marks are still in it.
/// Telegram's and Signal's texts come without marks, and are answered as
/// they are.
pub fn read(text: &str, from: Markup) -> (String, Vec<Entity>) {
    let mut plain = Plain::default();
    let mut entities = Vec::new();
    match from {
        Markup::Plain | Markup::Telegram | Markup::Signal => plain.push_str(text),
        Markup::WhatsApp | Markup::Discord => {
            blocks(text, from, &mut plain, &mut entities);
        }
    }
    (plain.text, entities)
}

/// The characters read so far, with their number in UTF-16, which entities
/// count in: counted anew at each mark, a long text would take seconds.
#[derive(Default)]
struct Plain {
    text: String,
    units: i32,
}

impl Plain {
    fn push_str(&mut self, text: &str) {
        self.text.push_str(text);
        self.units = self.units.saturating_add(units(text));
    }
}

fn push(entities: &mut Vec<Entity>, start: i32, end: i32, kind: EntityKind) {
    let length = end - start;
    if length > 0 {
        entities.push(Entity {
            offset: start,
            length,
            kind,
        });
    }
}

/// Code blocks and quoted lines, then the marks within lines.
fn blocks(text: &str, from: Markup, plain: &mut Plain, entities: &mut Vec<Entity>) {
    let mut rest = text;
    while let Some(open) = rest.find("```") {
        let Some(length) = rest[open + 3..]
            .find("```")
            .filter(|length| !rest[open + 3..open + 3 + length].trim().is_empty())
        else {
            break;
        };
        lines(&rest[..open], from, plain, entities);
        let mut code = &rest[open + 3..open + 3 + length];
        // Discord's blocks may name their language on the first line.
        if let Some((first, body)) = code.split_once('\n') {
            if from == Markup::Discord && !first.contains(' ') && !body.trim().is_empty() {
                code = body;
            }
        }
        let start = plain.units;
        plain.push_str(code.trim_matches('\n'));
        push(entities, start, plain.units, EntityKind::Pre);
        rest = &rest[open + 3 + length + 3..];
    }
    lines(rest, from, plain, entities);
}

fn lines(text: &str, from: Markup, plain: &mut Plain, entities: &mut Vec<Entity>) {
    let mut quote = None;
    for line in text.split_inclusive('\n') {
        // Only at a real line's start, not after a code block.
        let quoted = line
            .strip_prefix("> ")
            .filter(|_| plain.text.is_empty() || plain.text.ends_with('\n'));
        if quoted.is_none() {
            if let Some(start) = quote.take() {
                end_quote(entities, start, plain);
            }
        } else if quote.is_none() {
            quote = Some(plain.units);
        }
        inline(quoted.unwrap_or(line), from, plain, entities);
    }
    if let Some(start) = quote {
        end_quote(entities, start, plain);
    }
}

fn end_quote(entities: &mut Vec<Entity>, start: i32, plain: &Plain) {
    let lines = plain.text.len() - plain.text.trim_end_matches('\n').len();
    let end = plain.units - i32::try_from(lines).unwrap_or(i32::MAX);
    push(entities, start, end, EntityKind::Quote);
}

fn inline(text: &str, from: Markup, plain: &mut Plain, entities: &mut Vec<Entity>) {
    let marks: &[(&str, EntityKind)] = if from == Markup::WhatsApp {
        &[
            ("`", EntityKind::Code),
            ("*", EntityKind::Bold),
            ("_", EntityKind::Italic),
            ("~", EntityKind::Strike),
        ]
    } else {
        &[
            ("`", EntityKind::Code),
            ("**", EntityKind::Bold),
            ("__", EntityKind::Underline),
            ("~~", EntityKind::Strike),
            ("||", EntityKind::Spoiler),
            ("*", EntityKind::Italic),
            ("_", EntityKind::Italic),
        ]
    };
    let mut at = 0;
    let mut before = None;
    // Up to where each mark is known to have no end, so that a line of
    // nothing but marks is not searched from each of them.
    let mut endless = [0; 7];
    'chars: while let Some(char) = text[at..].chars().next() {
        let rest = &text[at..];
        // An address keeps its characters: what looks like marks in it is
        // part of it.
        if (rest.starts_with("https://") || rest.starts_with("http://"))
            && !before.is_some_and(char::is_alphanumeric)
        {
            let length = rest.find(char::is_whitespace).unwrap_or(rest.len());
            plain.push_str(&rest[..length]);
            before = rest[..length].chars().last();
            at += length;
            continue;
        }
        for ((mark, kind), endless) in marks.iter().zip(&mut endless) {
            let Some(inner) = rest.strip_prefix(mark) else {
                continue;
            };
            // Inside a word (snake_case, 2*3*4) single marks are characters.
            let single = mark.len() == 1 && *kind != EntityKind::Code;
            if single && before.is_some_and(char::is_alphanumeric) {
                continue;
            }
            if at < *endless || inner.starts_with(char::is_whitespace) {
                continue;
            }
            let Some(length) = closing(inner, mark, single) else {
                *endless = at + rest.find('\n').unwrap_or(rest.len());
                continue;
            };
            let start = plain.units;
            if *kind == EntityKind::Code {
                plain.push_str(&inner[..length]);
            } else {
                inline(&inner[..length], from, plain, entities);
            }
            push(entities, start, plain.units, kind.clone());
            at += mark.len() * 2 + length;
            before = mark.chars().last();
            continue 'chars;
        }
        if from == Markup::Discord && char == '[' {
            if let Some((shown, url, length)) = link(rest) {
                let start = plain.units;
                inline(shown, from, plain, entities);
                push(
                    entities,
                    start,
                    plain.units,
                    EntityKind::TextUrl { url: url.into() },
                );
                at += length;
                before = Some(')');
                continue;
            }
        }
        plain.push_str(char.encode_utf8(&mut [0; 4]));
        before = Some(char);
        at += char.len_utf8();
    }
}

/// Where the run a mark opened (no space follows it) ends: at the same mark, on the same line,
/// right after something that is no space.
fn closing(inner: &str, mark: &str, single: bool) -> Option<usize> {
    let line = inner;
    let mut from = 0;
    while let Some(found) = line[from..].find(mark) {
        let at = from + found;
        if line[from..at].contains('\n') {
            return None;
        }
        let after = line[at + mark.len()..].chars().next();
        let own = mark.chars().next();
        // A longer mark of the same character is not this one.
        let longer = (single || mark == "`") && (after == own || line[..at].chars().last() == own);
        if at > 0
            && !longer
            && !line[..at].ends_with(char::is_whitespace)
            && !(single && after.is_some_and(char::is_alphanumeric))
        {
            return Some(at);
        }
        from = at + mark.len();
        if longer {
            from += line[from..].len() - line[from..].trim_start_matches(own?).len();
        }
    }
    None
}

/// `[shown](url)` at the start of `text`: both, and its length.
fn link(text: &str) -> Option<(&str, &str, usize)> {
    let middle = text.find("](")?;
    let shown = &text[1..middle];
    let end = middle + 2 + text[middle + 2..].find(')')?;
    let url = text[middle + 2..end].trim_matches(['<', '>']);
    let web = url.starts_with("https://") || url.starts_with("http://");
    (web && !shown.trim().is_empty() && !shown.contains(['\n', '[']) && !url.contains(' '))
        .then_some((shown, url, end + 1))
}

#[cfg(test)]
mod tests {
    use super::{read, write, Markup};
    use crm_chat_core::{Entity, EntityKind};

    fn entity(offset: i32, length: i32, kind: EntityKind) -> Entity {
        Entity {
            offset,
            length,
            kind,
        }
    }

    /// A sender picks the marks. Each kind holds no other of its own, so
    /// reading goes no deeper than there are kinds, and over each part of
    /// the text a few times only: 65,000 characters, which WhatsApp allows,
    /// took ten seconds before.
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
                        read(&text, Markup::WhatsApp);
                        read(&text, Markup::Discord);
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
    fn telegrams_formatting_in_each_networks_marks() {
        // The emoji takes two UTF-16 units.
        let text = "😀 bold and both, code, here";
        let entities = [
            entity(3, 13, EntityKind::Bold),
            entity(12, 4, EntityKind::Italic),
            entity(18, 4, EntityKind::Code),
            entity(
                24,
                4,
                EntityKind::TextUrl {
                    url: "https://example.org/a".into(),
                },
            ),
        ];
        assert_eq!(
            write(text, &entities, Markup::Telegram),
            "😀 **bold and __both__**, `code`, [here](https://example.org/a)"
        );
        assert_eq!(
            write(text, &entities, Markup::WhatsApp),
            "😀 *bold and _both_*, `code`, here (https://example.org/a)"
        );
        assert_eq!(
            write(text, &entities, Markup::Discord),
            "😀 **bold and *both***, `code`, [here](https://example.org/a)"
        );
        assert_eq!(
            write(text, &entities, Markup::Plain),
            "😀 bold and both, code, here (https://example.org/a)"
        );
    }

    #[test]
    fn marks_hug_their_words_and_stay_on_their_line() {
        let entities = [entity(0, 9, EntityKind::Bold)];
        assert_eq!(
            write("one \ntwo ", &entities, Markup::WhatsApp),
            "*one* \n*two* "
        );
        assert_eq!(
            write("one \ntwo ", &entities, Markup::Telegram),
            "**one \ntwo** "
        );
        let quote = [entity(0, 7, EntityKind::Quote)];
        assert_eq!(
            write("one\ntwo\nx", &quote, Markup::WhatsApp),
            "> one\n> two\nx"
        );
        assert_eq!(
            write("one\ntwo\nx", &quote, Markup::Telegram),
            "> one\n> two\nx"
        );
        assert_eq!(write("one\ntwo\nx", &quote, Markup::Plain), "one\ntwo\nx");
        let under = [entity(0, 3, EntityKind::Underline)];
        assert_eq!(write("one two", &under, Markup::Telegram), "<u>one</u> two");
        // A link that is its own text needs no second copy.
        let url = EntityKind::TextUrl {
            url: "https://example.org/".into(),
        };
        let link = [entity(0, 19, url)];
        assert_eq!(
            write("https://example.org", &link, Markup::Plain),
            "https://example.org"
        );
    }

    #[test]
    fn offsets_past_the_text_do_no_harm() {
        let entities = [
            entity(-4, 900, EntityKind::Bold),
            entity(50, 2, EntityKind::Italic),
        ];
        assert_eq!(write("hé", &entities, Markup::WhatsApp), "*hé*");
        assert_eq!(write("", &entities, Markup::WhatsApp), "");
    }

    #[test]
    fn marks_in_a_text_are_read() {
        let (plain, entities) = read(
            "> *said* so\nthen _that_ and `x*y*z` ```let a\nb```",
            Markup::WhatsApp,
        );
        assert_eq!(plain, "said so\nthen that and x*y*z let a\nb");
        assert_eq!(
            entities,
            [
                entity(0, 4, EntityKind::Bold),
                entity(0, 7, EntityKind::Quote),
                entity(13, 4, EntityKind::Italic),
                entity(22, 5, EntityKind::Code),
                entity(28, 7, EntityKind::Pre),
            ]
        );
        let (plain, entities) = read(
            "**a *b* c** __u__ ||s|| [here](https://example.org) ```rust\nfn```",
            Markup::Discord,
        );
        assert_eq!(plain, "a b c u s here fn");
        assert_eq!(
            entities.iter().map(|e| e.kind.clone()).collect::<Vec<_>>(),
            [
                EntityKind::Italic,
                EntityKind::Bold,
                EntityKind::Underline,
                EntityKind::Spoiler,
                EntityKind::TextUrl {
                    url: "https://example.org".into()
                },
                EntityKind::Pre,
            ]
        );
    }

    #[test]
    fn an_address_within_marks_is_whole() {
        let (plain, entities) = read("*see https://example.org/_a_/b* now", Markup::WhatsApp);
        assert_eq!(plain, "see https://example.org/_a_/b now");
        assert_eq!(entities, [entity(0, 29, EntityKind::Bold)]);
    }

    #[test]
    fn what_only_looks_like_a_mark_stays() {
        for text in [
            "snake_case_name",
            "2*3*4 = 24",
            "* one\n* two",
            "a * b * c",
            "__init__.py",
            "*open",
            "~",
            "```",
            "```\n```",
            "https://example.org/_a_/*b* c",
            "[x](javascript:alert)",
        ] {
            assert_eq!(read(text, Markup::WhatsApp).0, text, "{text}");
        }
        for text in ["snake_case_name", "2*3*4", "* one\n* two", "[x](y)", "**"] {
            assert_eq!(read(text, Markup::Discord).0, text, "{text}");
        }
        assert_eq!(
            read("**raw**", Markup::Telegram),
            ("**raw**".into(), vec![])
        );
    }
}
