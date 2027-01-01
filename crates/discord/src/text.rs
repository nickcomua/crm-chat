//! A Discord text as the page shows it: characters and entities, names
//! where Discord has numbers.
//!
//! Discord sends what its writer typed (`**bold**`) and names people,
//! channels, roles and its servers' emoji by id (`<@1>`, `<#2>`, `<@&3>`,
//! `<:wave:4>`), as its public documentation lists ("Message Formatting").
//! The marks are read by `crm_chat_network::markup`; each of Discord's own
//! tokens stands in the text as one character while they are, and is written
//! out afterwards, so a mark inside a link or a name marks nothing.
//!
//! What was typed is kept beside it (`Message::typed` of the page model) for
//! the account's own messages: an edit starts from that.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use crm_chat_core::{Entity, EntityKind};
use crm_chat_network::markup::{read, Markup};
use regex::Regex;

/// What Discord's ids are called, as far as this connection has heard.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Names {
    /// People, by user id.
    pub people: HashMap<String, String>,
    /// The servers' channels and threads.
    pub channels: HashMap<String, String>,
    pub roles: HashMap<String, String>,
    /// The servers' emoji seen to move: their pictures are asked for so.
    pub moving: HashSet<String>,
    /// Usernames, by user id, and the other way.
    pub handles: HashMap<String, String>,
    pub by_handle: HashMap<String, String>,
    /// The servers' emoji by name, each as a text has it.
    pub emoji: HashMap<String, String>,
}

impl Names {
    pub fn know(&mut self, id: &str, name: &str, handle: &str) {
        self.people.insert(id.to_owned(), name.to_owned());
        if !handle.is_empty() {
            let handle = handle.to_lowercase();
            self.handles.insert(id.to_owned(), handle.clone());
            self.by_handle.insert(handle, id.to_owned());
        }
    }
}

/// Stands for the tokens: one UTF-16 unit each, in the private use area.
const FIRST: u32 = 0xE000;
const LAST: u32 = 0xF8FF;

static TOKENS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        // The shrug, which Discord does not read for marks.
        r"(?P<shrug>¯\\_\(ツ\)_/¯)",
        r"|(?P<escaped>\\[!-/:-@\[-`{-~])",
        r"|<@!?(?P<user>\d+)>",
        r"|<@&(?P<role>\d+)>",
        r"|<#(?P<channel>\d+)>",
        r"|<(?P<moves>a?):(?P<emoji>\w+):(?P<emoji_id>\d+)>",
        r"|<t:(?P<time>-?\d{1,12})(?::(?P<style>[tTdDfFsSR]))?>",
        r"|<(?P<command>/[^:<>\n]+):\d+>",
        r"|<id:(?P<place>customize|browse|guide|linked-roles)[^<>\n]*>",
        r"|(?P<everyone>@(?:everyone|here)\b)",
        r"|<(?P<quiet>https?://[^\s<>]+)>",
        r"|(?P<url>https?://[^\s<>]+)",
        r"|(?P<own>[\x{E000}-\x{F8FF}])",
    ))
    .expect("the tokens' pattern")
});

struct Token {
    /// As it was typed, for code.
    typed: String,
    shown: String,
    kind: Option<EntityKind>,
}

fn named(user: &str) -> Option<EntityKind> {
    Some(EntityKind::MentionName {
        user_id: user.to_owned(),
    })
}

/// A moment as the text's reader is told it. The page cannot be asked for
/// this device's time zone here, so the zone is said.
fn moment(seconds: i64, style: &str) -> Option<String> {
    let at = time::OffsetDateTime::from_unix_timestamp(seconds).ok()?;
    let day = format!("{} {} {}", at.day(), at.month(), at.year());
    let clock = format!("{:02}:{:02}", at.hour(), at.minute());
    Some(match style {
        "t" => format!("{clock} UTC"),
        "T" => format!("{clock}:{:02} UTC", at.second()),
        "d" | "D" => day,
        "F" => format!("{}, {day}, {clock} UTC", at.weekday()),
        _ => format!("{day}, {clock} UTC"),
    })
}

/// A link's end: Discord's, too, leaves out what closes the sentence, and a
/// bracket it did not open.
fn link_end(url: &str) -> usize {
    let mut end = url.len();
    while let Some(last) = url[..end].chars().next_back() {
        let kept = &url[..end];
        let closes = match last {
            '.' | ',' | ':' | ';' | '!' | '?' | '\'' | '"' | '*' | '~' | '|' | '`' => true,
            ')' => kept.matches(')').count() > kept.matches('(').count(),
            _ => false,
        };
        if !closes {
            break;
        }
        end -= last.len_utf8();
    }
    end
}

fn tokens(text: &str, names: &Names) -> (String, Vec<Token>) {
    let mut held = String::with_capacity(text.len());
    let mut found: Vec<Token> = Vec::new();
    let mut at = 0;
    while let Some(token) = TOKENS.captures_at(text, at) {
        let whole = token.get(0).expect("a match has its whole");
        held.push_str(&text[at..whole.start()]);
        let mut end = whole.end();
        let part = |name: &str| token.name(name).map(|part| part.as_str());
        let room = FIRST + u32::try_from(found.len()).unwrap_or(LAST) <= LAST;
        let mut shown = String::new();
        let mut kind = None;
        let mut hold = true;
        if let Some(shrug) = part("shrug") {
            shown = shrug.to_owned();
        } else if let Some(escaped) = part("escaped") {
            shown = escaped[1..].to_owned();
        } else if let Some(user) = part("user") {
            let name = names.people.get(user).map_or("someone", String::as_str);
            shown = format!("@{name}");
            kind = named(user);
        } else if let Some(role) = part("role") {
            let name = names.roles.get(role).map_or("role", String::as_str);
            shown = format!("@{}", name.trim_start_matches('@'));
            kind = named("");
        } else if let Some(channel) = part("channel") {
            let name = names
                .channels
                .get(channel)
                .map_or("channel", String::as_str);
            shown = format!("#{name}");
            kind = named("");
        } else if let (Some(name), Some(id)) = (part("emoji"), part("emoji_id")) {
            shown = format!(":{name}:");
            kind = Some(EntityKind::CustomEmoji { id: id.to_owned() });
        } else if let Some(seconds) = part("time") {
            let style = part("style").unwrap_or("f");
            shown = seconds
                .parse()
                .ok()
                .and_then(|seconds| moment(seconds, style))
                .unwrap_or_else(|| whole.as_str().to_owned());
        } else if let Some(command) = part("command") {
            shown = command.to_owned();
            kind = named("");
        } else if let Some(place) = part("place") {
            shown = match place {
                "guide" => "#Server Guide",
                "linked-roles" => "#Linked Roles",
                _ => "#Channels & Roles",
            }
            .to_owned();
            kind = named("");
        } else if let Some(everyone) = part("everyone") {
            shown = everyone.to_owned();
            kind = named("");
        } else if let Some(url) = part("quiet") {
            // `[words](<link>)` is one link, read with its words.
            hold = !text[..whole.start()].ends_with("](");
            shown = url.to_owned();
            kind = Some(EntityKind::Url);
        } else if let Some(url) = part("url") {
            hold = !text[..whole.start()].ends_with("](");
            let length = link_end(url);
            end = whole.start() + length;
            shown = url[..length].to_owned();
            kind = Some(EntityKind::Url);
        } else if let Some(own) = part("own") {
            shown = own.to_owned();
        }
        let typed = &text[whole.start()..end];
        match char::from_u32(FIRST + u32::try_from(found.len()).unwrap_or(0)) {
            Some(stand_in) if hold && room => {
                held.push(stand_in);
                found.push(Token {
                    typed: typed.to_owned(),
                    shown,
                    kind,
                });
            }
            _ => held.push_str(typed),
        }
        at = end;
    }
    held.push_str(&text[at..]);
    (held, found)
}

/// Discord's marks for whole lines, which other networks have not: a
/// heading is bold, small print is print, `>>>` quotes all that follows, a
/// list's items have a dot. None of it within a block of code.
fn lines(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut code = false;
    let mut quoted = false;
    let mut left = text;
    for line in text.split_inclusive('\n') {
        left = &left[line.len()..];
        let fences = line.matches("```").count();
        if code || fences > 0 {
            out.push_str(line);
            // One that nothing closes is no block.
            code = if fences % 2 == 1 {
                !code && left.contains("```")
            } else {
                code
            };
            continue;
        }
        let mut line = line;
        if let Some(rest) = line.strip_prefix(">>> ").filter(|_| !quoted) {
            quoted = true;
            line = rest;
        }
        if quoted {
            out.push_str("> ");
        } else if let Some(rest) = line.strip_prefix("> ") {
            out.push_str("> ");
            line = rest;
        }
        let (words, end) = match line.strip_suffix('\n') {
            Some(words) => (words, "\n"),
            None => (line, ""),
        };
        let heading = ["# ", "## ", "### "]
            .iter()
            .find_map(|mark| words.strip_prefix(mark))
            .map(str::trim)
            .filter(|heading| !heading.is_empty());
        let item = words.trim_start_matches(' ');
        if let Some(heading) = heading {
            if heading.contains("**") {
                out.push_str(heading);
            } else {
                out.push_str("**");
                out.push_str(heading);
                out.push_str("**");
            }
        } else if let Some(small) = words.strip_prefix("-# ") {
            out.push_str(small);
        } else if let Some(item) = item.strip_prefix("- ").or_else(|| item.strip_prefix("* ")) {
            let indent = words.len() - item.len() - 2;
            out.extend(std::iter::repeat_n(' ', indent));
            out.push_str("• ");
            out.push_str(item);
        } else {
            out.push_str(words);
        }
        out.push_str(end);
    }
    out
}

fn units(text: &str) -> i32 {
    i32::try_from(text.encode_utf16().count()).unwrap_or(i32::MAX)
}

/// The characters of a Discord text, and what each run of them is.
pub fn shown(text: &str, names: &Names) -> (String, Vec<Entity>) {
    if text.is_empty() {
        return (String::new(), Vec::new());
    }
    let (held, tokens) = tokens(text, names);
    let (plain, mut entities) = read(&lines(&held), Markup::Discord);
    if tokens.is_empty() {
        in_order(&mut entities);
        return (plain, entities);
    }
    let code: Vec<(i32, i32)> = entities
        .iter()
        .filter(|entity| matches!(entity.kind, EntityKind::Code | EntityKind::Pre))
        .map(|entity| (entity.offset, entity.offset + entity.length))
        .collect();
    let mut written = String::with_capacity(plain.len());
    let mut own = Vec::new();
    // Where each stand-in was, and how much longer the text is after it.
    let mut longer: Vec<(i32, i32)> = Vec::new();
    let (mut was, mut now) = (0, 0);
    for char in plain.chars() {
        let token = u32::from(char)
            .checked_sub(FIRST)
            .and_then(|at| tokens.get(usize::try_from(at).ok()?));
        let Some(token) = token else {
            written.push(char);
            let width = i32::try_from(char.len_utf16()).unwrap_or(1);
            was += width;
            now += width;
            continue;
        };
        let coded = code.iter().any(|(from, to)| (*from..*to).contains(&was));
        let words = if coded { &token.typed } else { &token.shown };
        let length = units(words);
        if let Some(kind) = token.kind.clone().filter(|_| !coded) {
            own.push(Entity {
                offset: now,
                length,
                kind,
            });
        }
        written.push_str(words);
        was += 1;
        now += length;
        longer.push((was, now - was));
    }
    let moved = |at: i32| {
        let before = longer.partition_point(|(after, _)| *after <= at);
        at + before.checked_sub(1).map_or(0, |last| longer[last].1)
    };
    for entity in &mut entities {
        let end = moved(entity.offset + entity.length);
        entity.offset = moved(entity.offset);
        entity.length = end - entity.offset;
        if let EntityKind::TextUrl { url } = &mut entity.kind {
            *url = typed_again(url, &tokens);
        }
    }
    // A link's words are a link already.
    let linked: Vec<(i32, i32)> = entities
        .iter()
        .filter(|entity| matches!(entity.kind, EntityKind::TextUrl { .. }))
        .map(|entity| (entity.offset, entity.offset + entity.length))
        .collect();
    own.retain(|entity| {
        entity.kind != EntityKind::Url
            || !linked
                .iter()
                .any(|(from, to)| (*from..*to).contains(&entity.offset))
    });
    entities.extend(own);
    in_order(&mut entities);
    (written, entities)
}

/// By where they start, what holds another first.
fn in_order(entities: &mut [Entity]) {
    entities.sort_by_key(|entity| (entity.offset, std::cmp::Reverse(entity.length)));
}

/// A text with its stand-ins as they were typed.
fn typed_again(text: &str, tokens: &[Token]) -> String {
    let mut out = String::with_capacity(text.len());
    for char in text.chars() {
        let token = u32::from(char)
            .checked_sub(FIRST)
            .and_then(|at| tokens.get(usize::try_from(at).ok()?));
        match token {
            Some(token) => out.push_str(&token.typed),
            None => out.push(char),
        }
    }
    out
}

/// The servers' emoji a text has that move, by id.
pub fn moving(text: &str) -> impl Iterator<Item = &str> {
    text.match_indices("<a:").filter_map(|(at, _)| {
        let inner = text[at + 3..].split('>').next()?;
        let (_, id) = inner.split_once(':')?;
        (!id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit())).then_some(id)
    })
}

/// Where a server's emoji is as a picture, and its type. Discord's own site
/// asks for WebP, which also moves.
pub fn emoji_source(id: &str, moves: bool) -> (String, &'static str) {
    let moving = if moves { "&animated=true" } else { "" };
    (
        format!("https://cdn.discordapp.com/emojis/{id}.webp?size=96{moving}"),
        "image/webp",
    )
}

/// What a person types that Discord takes by id; code, addresses and what is
/// spelled already are passed over.
static TYPED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?s)(?P<asis>```.*?```|`[^`\n]+`|<[^<>\s]+>|https?://\S+)",
        r"|@(?P<handle>[A-Za-z0-9_.]+)",
        r"|:(?P<emoji>\w{2,32}):",
    ))
    .expect("the pattern of what is typed")
});

/// A text as Discord takes it: "@ann" and ":party:" by their ids, when the
/// person or a server's emoji is known.
pub fn spelled(text: &str, names: &Names) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(found) = TYPED.captures_at(text, at) {
        let whole = found.get(0).expect("a match has its whole");
        out.push_str(&text[at..whole.start()]);
        let before = text[..whole.start()].chars().next_back();
        let mut end = whole.end();
        if let Some(handle) = found.name("handle") {
            // A name may end in a dot, and a sentence too.
            let mut handle = handle.as_str();
            let inside = before.is_some_and(|before| before.is_alphanumeric());
            while !inside && !names.by_handle.contains_key(&handle.to_lowercase()) {
                match handle.strip_suffix('.') {
                    Some(shorter) => handle = shorter,
                    None => break,
                }
            }
            match names.by_handle.get(&handle.to_lowercase()) {
                Some(id) if !inside => {
                    end = whole.start() + 1 + handle.len();
                    out.push_str("<@");
                    out.push_str(id);
                    out.push('>');
                }
                _ => out.push_str(whole.as_str()),
            }
        } else if let Some(emoji) = found.name("emoji") {
            match names.emoji.get(emoji.as_str()) {
                Some(emoji) => out.push_str(emoji),
                None => {
                    // Its last colon may open the next.
                    end -= 1;
                    out.push_str(&text[whole.start()..end]);
                }
            }
        } else {
            out.push_str(whole.as_str());
        }
        at = end;
    }
    out.push_str(&text[at..]);
    out
}

/// A text of this account's as it was typed; as Discord has it when typing
/// that would not give the same.
pub fn typed(text: &str, names: &Names) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(token) = TOKENS.captures_at(text, at) {
        let whole = token.get(0).expect("a match has its whole");
        out.push_str(&text[at..whole.start()]);
        at = whole.end();
        let part = |name: &str| token.name(name).map(|part| part.as_str());
        if let Some(handle) = part("user").and_then(|user| names.handles.get(user)) {
            out.push('@');
            out.push_str(handle);
        } else if let Some(emoji) = part("emoji") {
            out.push(':');
            out.push_str(emoji);
            out.push(':');
        } else {
            out.push_str(whole.as_str());
        }
    }
    out.push_str(&text[at..]);
    if spelled(&out, names) == text {
        out
    } else {
        text.to_owned()
    }
}

#[cfg(test)]
mod spelling {
    use super::{spelled, typed, Names};

    fn names() -> Names {
        let mut names = Names::default();
        names.know("7", "Ann Lee", "ann.lee");
        names.know("8", "Bob", "bob");
        names.emoji.insert("party".into(), "<a:party:50>".into());
        names
    }

    #[test]
    fn names_and_emoji_go_out_by_id_and_come_back() {
        for (typing, sent) in [
            ("hi @ann.lee, @Bob!", "hi <@7>, <@8>!"),
            ("see @bob.", "see <@8>."),
            (":party: x:party:party:", "<a:party:50> x<a:party:50>party:"),
            (
                "a:b @nobody bob@bob.com 10:30:15",
                "a:b @nobody bob@bob.com 10:30:15",
            ),
            (
                "`@bob` ```\n:party:\n``` https://x.example/@bob",
                "`@bob` ```\n:party:\n``` https://x.example/@bob",
            ),
            ("<@8> <:party:9>", "<@8> <:party:9>"),
        ] {
            assert_eq!(spelled(typing, &names()), sent);
        }
        assert_eq!(
            typed("hi <@7>, <a:party:50>", &names()),
            "hi @ann.lee, :party:"
        );
        // Another server's emoji of that name, and someone not known.
        assert_eq!(typed("<:party:9>", &names()), "<:party:9>");
        assert_eq!(typed("<@99> @", &names()), "<@99> @");
    }
}

#[cfg(test)]
mod tests {
    use super::{emoji_source, moving, shown, Names};
    use crm_chat_core::{Entity, EntityKind};

    fn names() -> Names {
        let named = |id: &str, name: &str| [(id.to_owned(), name.to_owned())].into();
        Names {
            people: named("1", "Ann 😀"),
            channels: named("2", "general"),
            roles: named("3", "Mods"),
            moving: std::collections::HashSet::new(),
            ..Names::default()
        }
    }

    fn entity(offset: i32, length: i32, kind: EntityKind) -> Entity {
        Entity {
            offset,
            length,
            kind,
        }
    }

    fn person(id: &str) -> EntityKind {
        EntityKind::MentionName { user_id: id.into() }
    }

    fn plain(text: &str) -> String {
        shown(text, &names()).0
    }

    #[test]
    fn ids_are_shown_by_name() {
        let (text, entities) = shown("**hi <@1>**, see <#2> <@&3> <@!9> @everyone", &names());
        assert_eq!(text, "hi @Ann 😀, see #general @Mods @someone @everyone");
        assert_eq!(
            entities,
            [
                entity(0, 10, EntityKind::Bold),
                entity(3, 7, person("1")),
                entity(16, 8, person("")),
                entity(25, 5, person("")),
                entity(31, 8, person("9")),
                entity(40, 9, person("")),
            ]
        );
    }

    #[test]
    fn server_emoji_are_custom_emoji() {
        let (text, entities) = shown("<:wave:44> *<a:party_x:55>*", &names());
        assert_eq!(text, ":wave: :party_x:");
        let emoji = |id: &str| EntityKind::CustomEmoji { id: id.into() };
        assert_eq!(
            entities,
            [
                entity(0, 6, emoji("44")),
                entity(7, 9, EntityKind::Italic),
                entity(7, 9, emoji("55")),
            ]
        );
        assert_eq!(
            moving("<:wave:44> <a:party_x:55> <a:b").collect::<Vec<_>>(),
            ["55"]
        );
        assert!(emoji_source("55", true)
            .0
            .ends_with("/55.webp?size=96&animated=true"));
    }

    #[test]
    fn links_keep_their_underscores_and_lose_their_brackets() {
        let (text, entities) = shown(
            "(https://a.example/x_y_z). <https://b.example/_q_>",
            &names(),
        );
        assert_eq!(text, "(https://a.example/x_y_z). https://b.example/_q_");
        assert_eq!(
            entities,
            [
                entity(1, 23, EntityKind::Url),
                entity(27, 21, EntityKind::Url),
            ]
        );
        let (text, entities) = shown(
            "[the *page*](https://a.example/x_y_z) and [b](<https://b.example>)",
            &names(),
        );
        assert_eq!(text, "the page and b");
        let link = |url: &str| EntityKind::TextUrl { url: url.into() };
        assert_eq!(
            entities,
            [
                entity(0, 8, link("https://a.example/x_y_z")),
                entity(4, 4, EntityKind::Italic),
                entity(13, 1, link("https://b.example")),
            ]
        );
    }

    #[test]
    fn code_says_what_was_typed() {
        let (text, entities) = shown("`<@1> \\*` ```\n# <#2>\n- x```", &names());
        assert_eq!(text, "<@1> \\* # <#2>\n- x");
        assert_eq!(
            entities,
            [
                entity(0, 7, EntityKind::Code),
                entity(8, 10, EntityKind::Pre)
            ]
        );
    }

    #[test]
    fn an_escaped_mark_is_a_character() {
        assert_eq!(
            shown(r"\*not\* \_this\_ ¯\_(ツ)_/¯", &names()),
            (r"*not* _this_ ¯\_(ツ)_/¯".into(), vec![])
        );
        assert_eq!(plain(r"C:\dir"), r"C:\dir");
    }

    #[test]
    fn headings_lists_and_long_quotes() {
        let (text, entities) = shown("# Rules\n- one\n  * two\n-# small\n>>> a\nb", &names());
        assert_eq!(text, "Rules\n• one\n  • two\nsmall\na\nb");
        assert_eq!(
            entities,
            [
                entity(0, 5, EntityKind::Bold),
                entity(26, 3, EntityKind::Quote)
            ]
        );
        // No heading, no list, no block.
        assert_eq!(plain("#1 -x ```"), "#1 -x ```");
        assert_eq!(
            plain("```\n# still a heading"),
            "```\n**still a heading**".replace("**", "")
        );
    }

    #[test]
    fn moments_and_commands_are_written_out() {
        assert_eq!(plain("<t:0>"), "1 January 1970, 00:00 UTC");
        assert_eq!(
            plain("<t:1766444400:D> <t:1766444400:R>"),
            "22 December 2025 22 December 2025, 23:00 UTC"
        );
        assert_eq!(
            plain("</play song:77> in <id:customize>"),
            "/play song in #Channels & Roles"
        );
        assert_eq!(plain("<t:999999999999>"), "<t:999999999999>");
    }

    #[test]
    fn odd_texts_come_through() {
        for text in [
            "",
            "a\u{E000}b\u{F8FF}",
            "<@>",
            "<:x:>",
            "1 < 2 > 0",
            "@everyones",
            "\\",
        ] {
            assert_eq!(plain(text), text);
        }
        let many = "<@1> ".repeat(7_000);
        assert!(plain(&many).starts_with("@Ann 😀 @Ann"));
    }
}
