//! What the person typed, for a network that takes its formatting apart
//! from the text (Signal's ranges): the marks come out of the text and
//! become [`Entity`]s. The marks are Telegram's: `**bold**`, `__italic__`,
//! `~~strike~~`, `||spoiler||`, `` `code` ``, and `[Name](tg://user?id=…)`
//! for a mention. A name typed after "@" is a mention too
//! ([`mention_names`]).

use crm_chat_core::{Entity, EntityKind, Sender};

const MARKS: [(&str, EntityKind); 6] = [
    ("```", EntityKind::Pre),
    ("`", EntityKind::Code),
    ("**", EntityKind::Bold),
    ("__", EntityKind::Italic),
    ("~~", EntityKind::Strike),
    ("||", EntityKind::Spoiler),
];

fn units(text: &str) -> i32 {
    i32::try_from(text.encode_utf16().count()).unwrap_or(i32::MAX)
}

/// The text without its marks, and what they marked.
pub fn typed(text: &str) -> (String, Vec<Entity>) {
    let (mut plain, mut entities) = (String::new(), Vec::new());
    take(text, &mut plain, &mut entities);
    // The outer of two that start together first.
    entities.sort_by_key(|entity| (entity.offset, std::cmp::Reverse(entity.length)));
    (plain, entities)
}

fn take(text: &str, plain: &mut String, entities: &mut Vec<Entity>) {
    let mut rest = text;
    'text: while let Some(char) = rest.chars().next() {
        for (mark, kind) in &MARKS {
            let Some(length) = rest.strip_prefix(mark).and_then(|run| end(run, mark)) else {
                continue;
            };
            let inner = &rest[mark.len()..mark.len() + length];
            let start = units(plain);
            match kind {
                // Marks in code are its own characters.
                EntityKind::Pre => plain.push_str(inner.trim_matches('\n')),
                EntityKind::Code => plain.push_str(inner),
                _ => take(inner, plain, entities),
            }
            push(entities, start, plain, kind.clone());
            rest = &rest[mark.len() * 2 + length..];
            continue 'text;
        }
        if let Some((name, user, length)) = named(rest) {
            let start = units(plain);
            if !name.starts_with('@') {
                plain.push('@');
            }
            plain.push_str(name);
            let user_id = user.to_owned();
            push(entities, start, plain, EntityKind::MentionName { user_id });
            rest = &rest[length..];
            continue;
        }
        plain.push(char);
        rest = &rest[char.len_utf8()..];
    }
}

fn push(entities: &mut Vec<Entity>, offset: i32, plain: &str, kind: EntityKind) {
    let length = units(plain) - offset;
    if length > 0 {
        entities.push(Entity {
            offset,
            length,
            kind,
        });
    }
}

/// Where the run ends that `mark` opened just before `run`: at the next such
/// mark, with no space inside at either end. Only a block goes over lines.
fn end(run: &str, mark: &str) -> Option<usize> {
    if mark == "```" {
        return run.find(mark).filter(|at| !run[..*at].trim().is_empty());
    }
    if run.starts_with(char::is_whitespace) {
        return None;
    }
    let line = run.split('\n').next()?;
    let mut from = 0;
    while let Some(found) = line[from..].find(mark) {
        let at = from + found;
        // The last of a longer row of the same character closes, so
        // `**a *b***` keeps its star.
        let more = line[at + mark.len()..]
            .chars()
            .take_while(|char| mark.starts_with(*char))
            .count();
        let at = at + if mark.len() == 2 { more } else { 0 };
        // A row of backticks has no code in it.
        let empty = mark == "`" && line[..at].bytes().all(|byte| byte == b'`');
        if at > 0 && !empty && !line[..at].ends_with(char::is_whitespace) {
            return Some(at);
        }
        from = at + mark.len();
    }
    None
}

/// `[Name](tg://user?id=…)` at the start of `text`: the name, who it is, and
/// its length.
fn named(text: &str) -> Option<(&str, &str, usize)> {
    let inner = text.strip_prefix('[')?;
    let middle = inner.find("](tg://user?id=")?;
    let name = &inner[..middle];
    let user = &inner[middle + "](tg://user?id=".len()..];
    let user = &user[..user.find(')')?];
    let whole = !name.trim().is_empty() && !name.contains(['\n', '[', ']']) && !user.is_empty();
    whole.then(|| {
        (
            name,
            user,
            1 + middle + "](tg://user?id=".len() + user.len() + 1,
        )
    })
}

/// Marks "@Name" as a mention wherever it is the name of one of `people`:
/// the longest that fits, in any case of letters.
pub fn mention_names(text: &str, entities: &mut Vec<Entity>, people: &[Sender]) {
    let mut before = None;
    for (at, char) in text.char_indices() {
        let starts = char == '@' && !before.is_some_and(char::is_alphanumeric);
        before = Some(char);
        if !starts {
            continue;
        }
        let rest = &text[at + 1..];
        let fits = people
            .iter()
            .filter_map(|person| Some((person, spelled(rest, &person.name)?)))
            .max_by_key(|(_, length)| *length);
        let Some((person, length)) = fits else {
            continue;
        };
        let offset = units(&text[..at]);
        let length = 1 + units(&rest[..length]);
        // Code stays as typed, and a mention is made once.
        let taken = entities.iter().any(|entity| {
            entity.offset < offset + length
                && offset < entity.offset + entity.length
                && matches!(
                    entity.kind,
                    EntityKind::Code | EntityKind::Pre | EntityKind::MentionName { .. }
                )
        });
        if !taken {
            let user_id = person.id.strip_prefix("user:").unwrap_or(&person.id);
            entities.push(Entity {
                offset,
                length,
                kind: EntityKind::MentionName {
                    user_id: user_id.to_owned(),
                },
            });
        }
    }
    entities.sort_by_key(|entity| (entity.offset, std::cmp::Reverse(entity.length)));
}

/// How much of `text` is `name`, as a word of its own.
fn spelled(text: &str, name: &str) -> Option<usize> {
    if name.is_empty() {
        return None;
    }
    let mut rest = text.chars();
    for wanted in name.chars() {
        let char = rest.next()?;
        if char != wanted && !char.to_lowercase().eq(wanted.to_lowercase()) {
            return None;
        }
    }
    let left = rest.as_str();
    let ends = !left.starts_with(|char: char| char.is_alphanumeric());
    ends.then(|| text.len() - left.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(entities: &[Entity]) -> Vec<(i32, i32, EntityKind)> {
        entities
            .iter()
            .map(|entity| (entity.offset, entity.length, entity.kind.clone()))
            .collect()
    }

    fn who(user_id: &str) -> EntityKind {
        EntityKind::MentionName {
            user_id: user_id.to_owned(),
        }
    }

    #[test]
    fn marks_come_out_and_count_as_the_page_counts() {
        let (text, entities) = typed("🙂 **bold __both__** ||no|| `**raw**`");
        assert_eq!(text, "🙂 bold both no **raw**");
        assert_eq!(
            told(&entities),
            [
                (3, 9, EntityKind::Bold),
                (8, 4, EntityKind::Italic),
                (13, 2, EntityKind::Spoiler),
                (16, 7, EntityKind::Code),
            ]
        );
        let (text, entities) = typed("so:\n```\nlet a;\nlet b;\n```");
        assert_eq!(text, "so:\nlet a;\nlet b;");
        assert_eq!(told(&entities), [(4, 13, EntityKind::Pre)]);
        assert_eq!(typed("~~***a***~~").0, "*a*");
    }

    #[test]
    fn what_only_looks_like_a_mark_stays() {
        for text in [
            "2 ** 3 ** 4",
            "**open",
            "****",
            "** a **",
            "one **two\nthree** four",
            "a || b || c",
            "``````",
            "snake_case_name",
            "[x](https://example.org)",
            "[](tg://user?id=1)",
        ] {
            assert_eq!(typed(text), (text.to_owned(), vec![]), "{text}");
        }
    }

    #[test]
    fn a_name_picked_from_the_list_is_a_mention() {
        let (text, entities) = typed("**hey [Ann B](tg://user?id=u-1)!**");
        assert_eq!(text, "hey @Ann B!");
        assert_eq!(
            told(&entities),
            [(0, 11, EntityKind::Bold), (4, 6, who("u-1"))]
        );
    }

    #[test]
    fn a_name_typed_after_an_at_is_a_mention() {
        let person = |id: &str, name: &str| Sender {
            id: format!("user:{id}"),
            name: name.to_owned(),
        };
        let people = [
            person("1", "Ann"),
            person("2", "Ann Bell"),
            person("3", "Örs"),
        ];
        let marked = |text: &str| {
            let mut entities = Vec::new();
            mention_names(text, &mut entities, &people);
            told(&entities)
        };
        assert_eq!(marked("🙂 @ann bell, look"), [(3, 9, who("2"))]);
        assert_eq!(
            marked("@Ann and @örs"),
            [(0, 4, who("1")), (9, 4, who("3"))]
        );
        assert!(marked("@Annabel, ann@Ann.org, @").is_empty());
        let mut code = vec![Entity {
            offset: 0,
            length: 4,
            kind: EntityKind::Code,
        }];
        mention_names("@Ann", &mut code, &people);
        assert_eq!(code.len(), 1);
    }
}
