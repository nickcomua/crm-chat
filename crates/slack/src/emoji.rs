//! Slack's names for emoji (`:thumbsup:`), both ways. The list is Slack's
//! own source, emoji-data (`emoji.tsv`, made from its `emoji.json`; MIT,
//! `emoji.LICENSE`): names, the emoji, and it in the five skin tones.

use std::collections::HashMap;
use std::sync::OnceLock;

struct Table {
    emoji: HashMap<String, &'static str>,
    names: HashMap<String, String>,
}

/// Without the selector that only asks for a coloured picture: some write
/// it, some do not.
fn bare(emoji: &str) -> String {
    emoji.replace('\u{fe0f}', "")
}

fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = Table {
            emoji: HashMap::new(),
            names: HashMap::new(),
        };
        for line in include_str!("emoji.tsv").lines() {
            let mut columns = line.split('\t');
            let names: Vec<&str> = columns.next().unwrap_or_default().split(' ').collect();
            for (tone, emoji) in columns.enumerate().filter(|(_, emoji)| !emoji.is_empty()) {
                // The plain one, then tones 2 to 6.
                let end = match tone {
                    0 => String::new(),
                    tone => format!("::skin-tone-{}", tone + 1),
                };
                for name in &names {
                    table.emoji.insert(format!("{name}{end}"), emoji);
                }
                table
                    .names
                    .entry(bare(emoji))
                    .or_insert_with(|| format!("{}{end}", names[0]));
            }
        }
        table
    })
}

/// The emoji of a name (without its colons).
pub fn of_name(name: &str) -> Option<&'static str> {
    table().emoji.get(name).copied()
}

/// How a reaction with this name shows: the emoji, or `:name:` for one the
/// workspace made itself.
pub fn shown(name: &str) -> String {
    of_name(name).map_or_else(|| format!(":{name}:"), str::to_owned)
}

/// The name Slack takes for what [`shown`] gave, or for any emoji.
pub fn name_of(emoji: &str) -> Option<String> {
    let own = emoji
        .strip_prefix(':')
        .and_then(|rest| rest.strip_suffix(':'))
        .filter(|name| !name.is_empty());
    match own {
        Some(name) => Some(name.to_owned()),
        None => table().names.get(&bare(emoji)).cloned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_emoji_go_both_ways() {
        assert_eq!(of_name("thumbsup"), Some("👍"));
        assert_eq!(of_name("+1::skin-tone-4"), Some("👍🏽"));
        assert_eq!(name_of("👍").as_deref(), Some("+1"));
        assert_eq!(name_of("👍🏽").as_deref(), Some("+1::skin-tone-4"));
        // With and without the picture selector.
        assert_eq!(name_of("❤️").as_deref(), Some("heart"));
        assert_eq!(name_of("❤").as_deref(), Some("heart"));
        assert_eq!(shown("party_parrot"), ":party_parrot:");
        assert_eq!(name_of(":party_parrot:").as_deref(), Some("party_parrot"));
        assert_eq!(name_of("not an emoji"), None);
    }

    #[test]
    fn the_reactions_the_app_offers_have_names() {
        for emoji in ["👍", "❤️", "😂", "😮", "😢", "🙏", "🔥"] {
            assert!(name_of(emoji).is_some(), "{emoji}");
        }
    }
}
