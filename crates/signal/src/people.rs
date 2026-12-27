//! Who someone is, from what the phone shared with this linked device: its
//! contacts and their Signal profiles, which `Worker::people` keeps as quiet
//! private chats. Signal has no friends or followers. Someone new is found
//! by username (`usernames`) or by number (`numbers`).

use crm_chat_account_kit::model::Chat;
use crm_chat_core::{Person, PersonAction, Relation};

use crate::numbers;

/// At most this many are found at once.
pub const FOUND: usize = 50;

/// What a contact's number is kept under.
pub fn phone_key(user: &str) -> String {
    format!("phone/{user}")
}

/// Whether the row is someone's private chat rather than a group's.
pub fn is_contact(chat: &Chat) -> bool {
    !chat.group && chat.extra.get("group").is_none()
}

/// Whether someone is who `query` asks for: by name or by number, digits
/// alone.
pub fn matches(chat: &Chat, phone: Option<&str>, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return false;
    }
    if chat.title.to_lowercase().contains(&query) {
        return true;
    }
    let digits = |text: &str| {
        text.chars()
            .filter(char::is_ascii_digit)
            .collect::<String>()
    };
    let wanted = digits(&query);
    !wanted.is_empty() && phone.is_some_and(|phone| digits(phone).contains(&wanted))
}

/// Someone as their chat row has them.
pub fn person(
    chat: &Chat,
    me: &str,
    phone: Option<String>,
    username: Option<String>,
    blocked: bool,
) -> Person {
    use PersonAction::{Accept, Block, Decline, Unblock};
    let (relation, actions) = if chat.id == me {
        (Relation::Me, Vec::new())
    } else if numbers::is_number(&chat.id) {
        (Relation::None, Vec::new())
    } else if blocked {
        (Relation::Blocked, vec![Unblock])
    } else if chat.request {
        (Relation::Asks, vec![Accept, Decline, Block])
    } else {
        (Relation::None, vec![Block])
    };
    Person {
        user: chat.id.clone(),
        name: chat.title.clone(),
        username: username.unwrap_or_default(),
        phones: phone
            .into_iter()
            .filter(|phone| !phone.is_empty())
            .collect(),
        photo: chat.photo,
        relation,
        actions,
        chat_id: (!chat.quiet && !chat.left).then(|| chat.id.clone()),
        ..Person::default()
    }
}

/// An "about" as Signal shows it: its emoji, then its text.
pub fn about(text: Option<String>, emoji: Option<String>) -> String {
    let part = |part: Option<String>| part.unwrap_or_default().trim().to_owned();
    format!("{} {}", part(emoji), part(text)).trim().to_owned()
}

/// The text and emoji of a new "about", where `emoji` is the old one's: it
/// stays the emoji while it is still in front.
pub fn apart(about: &str, emoji: Option<&str>) -> (Option<String>, Option<String>) {
    let emoji = emoji.map(str::trim).filter(|emoji| !emoji.is_empty());
    let (text, emoji) = match emoji.and_then(|emoji| Some((about.strip_prefix(emoji)?, emoji))) {
        Some((text, emoji)) => (text.trim(), Some(emoji.to_owned())),
        None => (about.trim(), None),
    };
    ((!text.is_empty()).then(|| text.to_owned()), emoji)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn row(id: &str, title: &str) -> Chat {
        Chat {
            title: title.to_owned(),
            ..Chat::new(id)
        }
    }

    #[test]
    fn people_are_found_by_name_or_number() {
        let ada = row("11111111-1111-4111-8111-111111111111", "Ada Example");
        assert!(matches(&ada, None, "ada"));
        assert!(matches(&ada, None, " EXAMPLE "));
        assert!(!matches(&ada, None, ""));
        assert!(!matches(&ada, None, "bob"));
        assert!(matches(&ada, Some("+1 555 0100"), "5550100"));
        assert!(matches(&ada, Some("+15550100"), "555-0100"));
        assert!(!matches(&ada, Some("+15550100"), "999"));
        // Words without digits are not a number.
        assert!(!matches(&ada, Some("+15550100"), "zed"));
    }

    #[test]
    fn an_about_keeps_its_emoji_while_it_is_in_front() {
        let some = |text: &str| Some(text.to_owned());
        assert_eq!(about(some("At the lake"), some("🌊")), "🌊 At the lake");
        assert_eq!(about(some("At the lake"), None), "At the lake");
        assert_eq!(about(None, some("🌊")), "🌊");
        assert_eq!(about(None, None), "");
        assert_eq!(
            apart("🌊 By the sea", Some("🌊")),
            (some("By the sea"), some("🌊"))
        );
        assert_eq!(apart("By the sea", Some("🌊")), (some("By the sea"), None));
        assert_eq!(apart("🌊", Some("🌊")), (None, some("🌊")));
        assert_eq!(apart("☕ Coffee", None), (some("☕ Coffee"), None));
        assert_eq!(apart("", Some("🌊")), (None, None));
    }

    #[test]
    fn groups_are_not_people() {
        let mut group = row("group-00", "Team");
        group.group = true;
        assert!(!is_contact(&group));
        let mut kept = row("group-01", "Team");
        kept.extra = json!({ "group": "AAAA" });
        assert!(!is_contact(&kept));
        assert!(is_contact(&row(
            "11111111-1111-4111-8111-111111111111",
            "Ada"
        )));
    }

    #[test]
    fn a_person_has_their_chat_only_once_it_is_listed() {
        let me = "22222222-2222-4222-8222-222222222222";
        let mut ada = row("11111111-1111-4111-8111-111111111111", "Ada Example");
        ada.quiet = true;
        ada.photo = Some(7);
        let quiet = person(&ada, me, Some("+15550100".to_owned()), None, false);
        assert_eq!(quiet.name, "Ada Example");
        assert_eq!(quiet.phones, ["+15550100"]);
        assert_eq!(quiet.photo, Some(7));
        assert_eq!(quiet.relation, Relation::None);
        assert_eq!(quiet.chat_id, None);
        ada.quiet = false;
        assert_eq!(
            person(&ada, me, None, None, false).chat_id.as_deref(),
            Some(ada.id.as_str())
        );
        assert_eq!(
            person(&row(me, "Note to Self"), me, None, None, false).relation,
            Relation::Me
        );
    }

    #[test]
    fn a_stranger_can_be_let_in_and_anyone_blocked() {
        use PersonAction::{Accept, Block, Decline, Unblock};
        let mut ada = row("11111111-1111-4111-8111-111111111111", "Ada Example");
        let of = |chat: &Chat, blocked| {
            let person = person(chat, "me", None, None, blocked);
            (person.relation, person.actions)
        };
        assert_eq!(of(&ada, false), (Relation::None, vec![Block]));
        assert_eq!(of(&ada, true), (Relation::Blocked, vec![Unblock]));
        ada.request = true;
        assert_eq!(
            of(&ada, false),
            (Relation::Asks, vec![Accept, Decline, Block])
        );
    }
}
