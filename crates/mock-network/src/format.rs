//! Text as the mock network takes it: markdown markers become entities, as
//! the scenarios write them ("**bold**", "||spoiler||"), and a message is
//! named by its plain text.
//!
//! Markers: `**bold**`, `__italic__`, `~~strike~~`, `||spoiler||`,
//! `<u>underline</u>` and `` `code` ``. The text `:test-custom-emoji:` stays as it is and gets a
//! custom emoji entity from the "Test pack" ([`CUSTOM_EMOJI`]); `@a`
//! (A's handle) gets a mention entity. Offsets and lengths count UTF-16
//! code units, as Telegram's do.

use crm_chat_core::{Entity, EntityKind};
use crm_chat_network::markup::{self, Markup};

/// The custom emoji's alias in a text, its id, and the id of the sticker
/// pack it belongs to.
pub const CUSTOM_EMOJI: (&str, &str, &str) = (":test-custom-emoji:", "mock-emoji-1", "test_pack");

/// A's handle, as a mention names A.
pub const MENTION_A: &str = "@a";

type Marker = (&'static str, &'static str, fn() -> EntityKind);

const MARKERS: [Marker; 6] = [
    ("**", "**", || EntityKind::Bold),
    ("__", "__", || EntityKind::Italic),
    ("~~", "~~", || EntityKind::Strike),
    ("||", "||", || EntityKind::Spoiler),
    ("<u>", "</u>", || EntityKind::Underline),
    ("`", "`", || EntityKind::Code),
];

fn utf16_len(text: &str) -> i32 {
    text.encode_utf16().count() as i32
}

/// The marks each network takes.
pub fn markup_of(network: crm_chat_core::Network) -> Markup {
    match network {
        crm_chat_core::Network::Telegram => Markup::Telegram,
        crm_chat_core::Network::WhatsApp => Markup::WhatsApp,
        crm_chat_core::Network::Discord => Markup::Discord,
        crm_chat_core::Network::Signal => Markup::Signal,
        _ => Markup::Plain,
    }
}

/// [`parse`] for a text written on `network`: WhatsApp's own marks
/// (`*bold*`), and there the scenarios' are only characters.
pub fn parse_on(network: crm_chat_core::Network, source: &str) -> (String, Vec<Entity>) {
    if markup_of(network) != Markup::WhatsApp {
        return parse(source);
    }
    let (text, entities) = markup::read(source, Markup::WhatsApp);
    found(text, entities)
}

/// The plain text and its entities.
pub fn parse(source: &str) -> (String, Vec<Entity>) {
    let mut text = String::new();
    let mut entities = Vec::new();
    let mut rest = source;
    'outer: while !rest.is_empty() {
        for (open, close, kind) in MARKERS {
            if let Some(after) = rest.strip_prefix(open) {
                if let Some(end) = after.find(close) {
                    let inner = &after[..end];
                    if !inner.is_empty() {
                        let offset = utf16_len(&text);
                        text.push_str(inner);
                        entities.push(Entity {
                            offset,
                            length: utf16_len(inner),
                            kind: kind(),
                        });
                        rest = &after[end + close.len()..];
                        continue 'outer;
                    }
                }
            }
        }
        let next = rest.chars().next().map_or(1, char::len_utf8);
        text.push_str(&rest[..next]);
        rest = &rest[next..];
    }
    found(text, entities)
}

/// Adds what is known by its characters: the custom emoji, mentions of A
/// and links.
fn found(text: String, mut entities: Vec<Entity>) -> (String, Vec<Entity>) {
    let mut extra = Vec::new();
    for (start, _) in text.match_indices(CUSTOM_EMOJI.0) {
        extra.push(Entity {
            offset: utf16_len(&text[..start]),
            length: utf16_len(CUSTOM_EMOJI.0),
            kind: EntityKind::CustomEmoji {
                id: CUSTOM_EMOJI.1.into(),
            },
        });
    }
    for (start, _) in text.match_indices(MENTION_A) {
        let after = text[start + MENTION_A.len()..].chars().next();
        if after.is_none_or(|c| !c.is_alphanumeric() && c != '_') {
            extra.push(Entity {
                offset: utf16_len(&text[..start]),
                length: utf16_len(MENTION_A),
                kind: EntityKind::Mention,
            });
        }
    }
    // A link in the text is a link, as the network marks it (Telegram's
    // server does): from http:// or https:// to the next space, less a
    // closing punctuation mark.
    for scheme in ["https://", "http://"] {
        for (start, _) in text.match_indices(scheme) {
            if text[..start]
                .chars()
                .next_back()
                .is_some_and(|c| !c.is_whitespace())
            {
                continue;
            }
            let run = text[start..]
                .split(char::is_whitespace)
                .next()
                .unwrap_or_default()
                .trim_end_matches(['.', ',', '!', '?', ')', ';', ':']);
            if run.len() > scheme.len() {
                extra.push(Entity {
                    offset: utf16_len(&text[..start]),
                    length: utf16_len(run),
                    kind: EntityKind::Url,
                });
            }
        }
    }
    entities.extend(extra);
    entities.sort_by_key(|entity| entity.offset);
    (text, entities)
}

/// The entities as the network has them: a mention is Telegram's @username,
/// a name with no address of its own elsewhere.
pub fn shown_on(network: crm_chat_core::Network, entities: &[Entity]) -> Vec<Entity> {
    let mut shown = entities.to_vec();
    if network != crm_chat_core::Network::Telegram {
        for entity in &mut shown {
            if matches!(entity.kind, EntityKind::Mention) {
                entity.kind = EntityKind::MentionName {
                    user_id: "a".into(),
                };
            }
        }
    }
    shown
}

/// Whether the entities mention A.
pub fn mentions_a(entities: &[Entity]) -> bool {
    entities
        .iter()
        .any(|entity| matches!(entity.kind, EntityKind::Mention))
}

/// A few phrases the mock "translates" into English; anything else comes
/// back as `[<language>] <text>`.
pub fn translate(text: &str, language: &str) -> String {
    const PHRASES: [(&str, &str); 6] = [
        ("добрий ранок", "Good morning"),
        ("доброе утро", "Good morning"),
        ("привіт", "Hello"),
        ("дякую", "Thank you"),
        ("bonjour", "Hello"),
        ("guten morgen", "Good morning"),
    ];
    let lower = text.trim().to_lowercase();
    if language.starts_with("en") {
        if let Some((_, english)) = PHRASES.iter().find(|(from, _)| lower == *from) {
            return (*english).into();
        }
    }
    format!("[{language}] {text}")
}

#[cfg(test)]
mod tests {
    use super::{parse, parse_on, shown_on, translate};
    use crm_chat_core::EntityKind;

    #[test]
    fn whatsapp_has_its_own_marks() {
        let on = |text| parse_on(crm_chat_core::Network::WhatsApp, text);
        let (text, entities) = on("*bold* words");
        assert_eq!(text, "bold words");
        assert_eq!(entities.len(), 1);
        assert_eq!(entities[0].kind, EntityKind::Bold);
        assert_eq!(on("**bold** words").0, "**bold** words");
    }

    #[test]
    fn markers_become_entities() {
        let (text, entities) = parse("**bold** and ||hidden|| 🎉");
        assert_eq!(text, "bold and hidden 🎉");
        assert_eq!(entities.len(), 2);
        assert_eq!((entities[0].offset, entities[0].length), (0, 4));
        assert_eq!(entities[0].kind, EntityKind::Bold);
        assert_eq!((entities[1].offset, entities[1].length), (9, 6));
        assert_eq!(entities[1].kind, EntityKind::Spoiler);
    }

    #[test]
    fn plain_text_is_left_alone() {
        let (text, entities) = parse("日本語 ✅ 👨‍👩‍👧 * a ** b");
        assert_eq!(text, "日本語 ✅ 👨‍👩‍👧 * a ** b");
        assert!(entities.is_empty());
    }

    #[test]
    fn the_custom_emoji_and_mentions_are_marked() {
        let (text, entities) = parse("@a look: :test-custom-emoji:");
        assert_eq!(text, "@a look: :test-custom-emoji:");
        assert!(matches!(entities[0].kind, EntityKind::Mention));
        assert!(matches!(entities[1].kind, EntityKind::CustomEmoji { .. }));
        assert!(parse("@ab").1.is_empty());
        let slack = shown_on(crm_chat_core::Network::Slack, &entities);
        assert!(matches!(slack[0].kind, EntityKind::MentionName { .. }));
    }

    #[test]
    fn links_are_marked() {
        let (text, entities) = parse("see https://t.me/test_channel/1048576.");
        assert_eq!(text, "see https://t.me/test_channel/1048576.");
        assert_eq!(entities.len(), 1);
        assert_eq!((entities[0].offset, entities[0].length), (4, 33));
        assert_eq!(entities[0].kind, EntityKind::Url);
        assert!(parse("xhttps://a.b").1.is_empty());
    }

    #[test]
    fn a_known_phrase_translates() {
        assert!(translate("Добрий ранок", "en").contains("morning"));
        assert_eq!(translate("x", "de"), "[de] x");
    }
}
