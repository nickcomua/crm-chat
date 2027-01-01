//! People named in a message. WhatsApp writes them as "@" and the number
//! (or the LID's) of the person, and lists their JIDs beside the text; every
//! client puts the name it knows in its place ([`shown`]). Written here, a
//! member's name or number after an "@" is made that ([`Inner::name_people`]).
//!
//! A group's row counts its unread messages that name this account: they
//! are noted as they come (`mention` in the store, [`note`]).

use std::collections::HashSet;
use std::ops::Range;

use crm_chat_core::{Entity, EntityKind, Mentionable};
use whatsapp_rust::prelude::{Client, Jid};
use whatsapp_rust::proto_helpers::MessageExt;
use whatsapp_rust::waproto::whatsapp as wa;

use crate::model::ChatKind;
use crate::page::{local, namespaced, Accounts};
use crate::session::{store_error, Inner};
use crate::store::{Db, MessageRow};
use crate::{codec, content, ids, view, Error};

/// How many people a name being typed offers.
const OFFERED: usize = 20;

/// The JIDs a message lists as named in it.
pub(crate) fn listed(message: &wa::Message) -> Vec<String> {
    message
        .context_info()
        .map(|context| context.mentioned_jid.clone())
        .unwrap_or_default()
}

/// Whether an "@" after this names someone: not one inside a word, an
/// e-mail address or a link.
fn opens(before: Option<char>) -> bool {
    before.is_none_or(|char| char.is_whitespace() || "([{*_~>\"'«“".contains(char))
}

/// The "@number"s of a text: their places in bytes, and the numbers.
fn numbers(text: &str) -> Vec<(Range<usize>, &str)> {
    let mut found = Vec::new();
    for (at, _) in text.match_indices('@') {
        let rest = &text[at + 1..];
        let length = rest
            .find(|char: char| !char.is_ascii_digit())
            .unwrap_or(rest.len());
        let ends = !rest[length..].starts_with(char::is_alphanumeric);
        if length >= 5 && ends && opens(text[..at].chars().next_back()) {
            found.push((at..at + 1 + length, &rest[..length]));
        }
    }
    found
}

/// Who a number after an "@" is: one of those listed with the message, or
/// (`listed` not known: an edit, a quote) someone this account knows.
fn person(
    db: &Db<'_>,
    number: &str,
    listed: Option<&[String]>,
) -> rusqlite::Result<Option<String>> {
    if let Some(listed) = listed {
        return Ok(listed
            .iter()
            .find(|jid| ids::parse(jid).is_some_and(|jid| jid.user == number))
            .cloned());
    }
    let own = own(db)?;
    for jid in [format!("{number}@lid"), format!("{number}@s.whatsapp.net")] {
        if own.contains(&jid) || !db.name(&jid)?.is_empty() {
            return Ok(Some(jid));
        }
    }
    Ok(db.pn_for_lid(number)?.map(|_| format!("{number}@lid")))
}

/// This account's JIDs.
fn own(db: &Db<'_>) -> rusqlite::Result<Vec<String>> {
    Ok([db.meta("account")?, db.meta("lid")?]
        .into_iter()
        .flatten()
        .collect())
}

fn units(text: &str) -> i32 {
    i32::try_from(text.encode_utf16().count()).unwrap_or(i32::MAX)
}

/// A text as a person reads it: its marks as formatting, and the people
/// named in it by their names.
pub(crate) fn shown(
    db: &Db<'_>,
    text: &str,
    listed: Option<&[String]>,
) -> rusqlite::Result<(String, Vec<Entity>)> {
    let (plain, mut entities) = content::formatted(text);
    let mut named = Vec::new();
    for (place, number) in numbers(&plain) {
        let Some(jid) = person(db, number, listed)? else {
            continue;
        };
        let name = if own(db)?.contains(&jid) {
            db.meta("name")?.filter(|name| !name.is_empty())
        } else {
            None
        };
        let name = match name {
            Some(name) => name,
            None => view::person_name(db, &jid)?,
        };
        named.push((place, format!("@{name}"), view::person_key(db, &jid)?));
    }
    if named.is_empty() {
        return Ok((plain, entities));
    }
    // Where each name was, by UTF-16 units, and how much longer it is now.
    let grown: Vec<(i32, i32)> = named
        .iter()
        .map(|(place, name, _)| {
            (
                units(&plain[..place.end]),
                units(name) - units(&plain[place.clone()]),
            )
        })
        .collect();
    let moved = |at: i32| -> i32 {
        at + grown
            .iter()
            .filter(|(end, _)| *end <= at)
            .map(|(_, more)| more)
            .sum::<i32>()
    };
    for entity in &mut entities {
        let end = moved(entity.offset + entity.length);
        entity.offset = moved(entity.offset);
        entity.length = end - entity.offset;
    }
    let mut text = String::new();
    let mut from = 0;
    for (place, name, user_id) in named {
        text.push_str(&plain[from..place.start]);
        entities.push(Entity {
            offset: units(&text),
            length: units(&name),
            kind: EntityKind::MentionName { user_id },
        });
        text.push_str(&name);
        from = place.end;
    }
    text.push_str(&plain[from..]);
    Ok((text, entities))
}

/// Notes a new message that names this account.
pub(crate) fn note(db: &Db<'_>, row: &MessageRow) -> rusqlite::Result<()> {
    if row.from_me {
        return Ok(());
    }
    let Ok(body) = codec::message_decode(&row.body) else {
        return Ok(());
    };
    let listed = listed(&body);
    if listed.is_empty() {
        return Ok(());
    }
    let own = own(db)?;
    let named = listed
        .iter()
        .filter_map(|jid| ids::parse(jid))
        .any(|jid| own.contains(&ids::bare(&jid).to_string()));
    if named {
        db.note_mention(&row.chat, &row.id)?;
    }
    Ok(())
}

/// Someone who can be named: how the group knows them, and what they may be
/// called by after an "@".
struct Nameable {
    jid: String,
    user: String,
    called: Vec<String>,
}

/// The names more than one of them has: they name neither.
fn shared(people: &[Nameable]) -> HashSet<&String> {
    let mut seen = HashSet::new();
    people
        .iter()
        .flat_map(|one| &one.called)
        .filter(|name| !seen.insert(*name))
        .collect()
}

/// Those whose name has a word that starts with `query`, or whose number
/// does, each with what names them in a text: the name, or the number where
/// another has the same name. By name.
fn offered<'a>(people: &'a [Nameable], query: &str) -> Vec<(&'a Nameable, String)> {
    let query = query.trim().trim_start_matches('+').to_lowercase();
    let twice = shared(people);
    let mut found: Vec<_> = people
        .iter()
        .filter(|one| {
            one.called.iter().any(|name| {
                let name = name.trim_start_matches('+').to_lowercase();
                name.starts_with(&query)
                    || name
                        .split_whitespace()
                        .any(|word| !query.is_empty() && word.starts_with(&query))
            })
        })
        .map(|one| {
            let name = one.called.first();
            let name = name.filter(|name| !name.is_empty() && !twice.contains(name));
            (one, format!("@{}", name.unwrap_or(&one.user)))
        })
        .collect();
    found.sort_by_key(|(one, _)| one.called.first().map(|name| name.to_lowercase()));
    found.truncate(OFFERED);
    found
}

/// `text` with the people named in it as WhatsApp writes them, and their
/// JIDs. A name two of them have names neither.
fn addressed(text: &str, people: &[Nameable]) -> (String, Vec<String>) {
    let twice = shared(people);
    let mut written = String::new();
    let mut named: Vec<String> = Vec::new();
    let mut from = 0;
    for (at, _) in text.match_indices('@') {
        if at < from || !opens(text[..at].chars().next_back()) {
            continue;
        }
        let rest = &text[at + 1..];
        let found = people
            .iter()
            .flat_map(|one| one.called.iter().map(move |name| (one, name)))
            .filter(|(_, name)| {
                !name.is_empty()
                    && !twice.contains(name)
                    && rest
                        .strip_prefix(name.as_str())
                        .is_some_and(|after| !after.starts_with(char::is_alphanumeric))
            })
            .max_by_key(|(_, name)| name.len());
        if let Some((one, name)) = found {
            written.push_str(&text[from..=at]);
            written.push_str(&one.user);
            from = at + 1 + name.len();
            if !named.contains(&one.jid) {
                named.push(one.jid.clone());
            }
        }
    }
    written.push_str(&text[from..]);
    (written, named)
}

/// The text or caption of a message made here.
fn text_mut(message: &mut wa::Message) -> Option<&mut String> {
    if message.conversation.is_some() {
        return message.conversation.as_mut();
    }
    if let Some(text) = message.extended_text_message.as_option_mut() {
        return text.text.as_mut();
    }
    if let Some(image) = message.image_message.as_option_mut() {
        return image.caption.as_mut();
    }
    if let Some(video) = message.video_message.as_option_mut() {
        return video.caption.as_mut();
    }
    message
        .document_message
        .as_option_mut()
        .and_then(|document| document.caption.as_mut())
}

impl Inner {
    /// A group's members, as they can be named.
    async fn nameable(&self, client: &Client, group: &Jid) -> Result<Vec<Nameable>, Error> {
        let members = self.members(client, group).await?;
        self.store
            .read(|db| {
                members
                    .iter()
                    .map(|(jid, in_group)| {
                        let in_group = ids::bare(in_group);
                        let mut called = vec![
                            view::person_name(db, &in_group.to_string())?,
                            jid.user.to_string(),
                        ];
                        if in_group.user != jid.user {
                            called.push(in_group.user.to_string());
                        }
                        called.dedup();
                        Ok(Nameable {
                            jid: in_group.to_string(),
                            user: in_group.user.to_string(),
                            called,
                        })
                    })
                    .collect()
            })
            .map_err(store_error)
    }

    /// A message to a group with the members named in it named as WhatsApp
    /// does. One whose members cannot be found out goes as it is.
    pub(crate) async fn name_people(
        &self,
        client: &Client,
        chat: &str,
        kind: ChatKind,
        mut message: wa::Message,
    ) -> wa::Message {
        let inner = crate::albums::inner_mut(&mut message);
        let has_at = text_mut(inner).is_some_and(|text| text.contains('@'));
        let Some(group) = ids::parse(chat).filter(|_| kind == ChatKind::Group && has_at) else {
            return message;
        };
        let people = match self.nameable(client, &group).await {
            Ok(people) => people,
            Err(error) => {
                log::warn!("whatsapp: nobody named in a message: {error}");
                return message;
            }
        };
        let inner = crate::albums::inner_mut(&mut message);
        let Some(text) = text_mut(inner) else {
            return message;
        };
        let (written, named) = addressed(text, &people);
        if named.is_empty() {
            return message;
        }
        *text = written;
        let mut context = inner.context_info().cloned().unwrap_or_default();
        context.mentioned_jid = named;
        inner.set_context_info(context);
        message
    }
}

impl Accounts {
    /// Whom a message being written in a group can name: its other members.
    pub async fn mentionable(
        &self,
        id: &str,
        chat_id: &str,
        query: &str,
    ) -> Result<Vec<Mentionable>, String> {
        let group = ids::parse(local(id, chat_id)?).filter(ids::is_group);
        let Some(group) = group else {
            return Ok(Vec::new());
        };
        let live = self.live(id).await?;
        let client = live.whatsapp.ready_client().await;
        let client = client.map_err(|error| error.to_string())?;
        let mut people = live
            .whatsapp
            .inner
            .nameable(&client, &group)
            .await
            .map_err(|error| error.to_string())?;
        let own = live.whatsapp.inner.own();
        people.retain(|one| !own.jids().iter().any(|own| own.user == one.user));
        Ok(offered(&people, query)
            .into_iter()
            .map(|(one, insert)| Mentionable {
                user: namespaced(id, &one.jid),
                name: one.called.first().cloned().unwrap_or_default(),
                username: String::new(),
                photo: None,
                insert,
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Receipt;
    use crate::store::Store;
    use whatsapp_rust::proto_helpers::MessageBuilderExt;

    const GROUP: &str = "120363@g.us";

    fn naming(text: &str, jids: &[&str]) -> wa::Message {
        let mut context = wa::ContextInfo::default();
        context.mentioned_jid = jids.iter().map(|jid| (*jid).to_owned()).collect();
        wa::Message::text_with_context(text, context)
    }

    fn row(id: &str, ts: i64, body: &wa::Message) -> MessageRow {
        MessageRow {
            chat: GROUP.into(),
            id: id.into(),
            sender: "15550001111@s.whatsapp.net".into(),
            from_me: false,
            ts,
            receipt: Receipt::None,
            edited_text: None,
            deleted: false,
            server_id: None,
            body: codec::message_to_vec(body),
        }
    }

    #[test]
    fn a_named_person_shows_by_name() {
        let store = Store::memory();
        store
            .write(|db| {
                db.set_push_name("99887766@lid", "Zoë 😀")?;
                let jids = ["99887766@lid".to_owned()];
                let (text, entities) = shown(db, "hi @99887766, *look*", Some(&jids))?;
                assert_eq!(text, "hi @Zoë 😀, look");
                // The emoji takes two UTF-16 units.
                let at: Vec<_> = entities.iter().map(|e| (e.offset, e.length)).collect();
                assert_eq!(at, [(12, 4), (3, 7)]);
                assert_eq!(entities[0].kind, EntityKind::Bold);
                assert_eq!(
                    entities[1].kind,
                    EntityKind::MentionName {
                        user_id: "99887766@lid".into()
                    }
                );
                // Bold around the name grows with it.
                let (text, entities) = shown(db, "*to @99887766*", Some(&jids))?;
                assert_eq!(text, "to @Zoë 😀");
                assert_eq!((entities[0].offset, entities[0].length), (0, 10));
                // Nobody listed: only a number. Not known who is listed: the
                // people this account knows.
                assert_eq!(shown(db, "@99887766", Some(&[]))?.0, "@99887766");
                assert_eq!(shown(db, "@99887766", None)?.0, "@Zoë 😀");
                assert_eq!(shown(db, "@11112222", None)?.0, "@11112222");
                assert_eq!(shown(db, "a@99887766.com", None)?.0, "a@99887766.com");
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn a_groups_row_counts_unread_messages_that_name_this_account() {
        let store = Store::memory();
        store
            .write(|db| {
                db.set_meta("account", "15559990000@s.whatsapp.net")?;
                db.set_meta("lid", "777000@lid")?;
                db.ensure_chat(GROUP, ChatKind::Group)?;
                db.insert_message(&row("a", 1, &naming("@777000 look", &["777000@lid"])))?;
                db.insert_message(&row("b", 2, &naming("@888000 look", &["888000@lid"])))?;
                db.insert_message(&row("c", 3, &wa::Message::text("hello")))?;
                let mut chat = db.chat(GROUP)?.unwrap();
                chat.unread = 3;
                db.put_chat(&chat)?;
                assert_eq!(view::chat(db, &chat)?.mentions, 1);
                chat.unread = 2;
                assert_eq!(view::chat(db, &chat)?.mentions, 0, "it is read");
                chat.unread = 3;
                db.mark_deleted(GROUP, &["a".to_owned()])?;
                assert_eq!(view::chat(db, &chat)?.mentions, 0, "it is gone");
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn a_members_name_or_number_is_written_as_whatsapp_does() {
        let one = |user: &str, called: &[&str]| Nameable {
            jid: format!("{user}@lid"),
            user: user.into(),
            called: called.iter().map(|name| (*name).to_owned()).collect(),
        };
        let people = [
            one("111", &["Ann", "15550001111", "111"]),
            one("222", &["Ann Lee", "15550002222", "222"]),
            one("333", &["Sam", "333"]),
            one("444", &["Sam", "444"]),
        ];
        let to = |text| addressed(text, &people);
        assert_eq!(
            to("@Ann Lee, @Ann and @15550001111"),
            (
                "@222, @111 and @111".into(),
                vec!["222@lid".into(), "111@lid".into()]
            )
        );
        for text in [
            "@Annette",
            "me@Ann",
            "https://example.org/@Ann",
            "@Sam",
            "@",
            "none",
        ] {
            assert_eq!(to(text), (text.into(), vec![]), "{text}");
        }
        assert_eq!(to("*@Ann*").0, "*@111*");
        let offers = |query| {
            let found = offered(&people, query);
            let texts = found.into_iter().map(|(_, insert)| insert);
            texts.collect::<Vec<_>>()
        };
        assert_eq!(offers("an"), ["@Ann", "@Ann Lee"]);
        assert_eq!(offers("lee"), ["@Ann Lee"]);
        assert_eq!(offers("+1555000222"), ["@Ann Lee"]);
        assert_eq!(offers("sam"), ["@333", "@444"], "two have the name");
        assert_eq!(offers("").len(), 4);
        assert!(offers("zoe").is_empty());
    }
}
