//! Quick replies: words a shop keeps for its answers. WhatsApp Business has
//! them, and its devices share them as they share the lists (`lists.rs`).
//!
//! The usual app has none, and nothing says what it makes of one it is told
//! of. So an account that is no shop keeps them in this app only.

use whatsapp_rust::prelude::Client;
use whatsapp_rust::waproto::protobuf::Message as _;
use whatsapp_rust::waproto::whatsapp as wa;

use crm_chat_core::QuickReply;

use crate::page::Accounts;
use crate::session::{store_error, Inner};
use crate::store::Db;
use crate::{view, wa_error, Error, WhatsApp};

use wa::sync_action_value::QuickReplyAction;

fn refused(text: &str) -> Error {
    Error::Unsupported(text.into())
}

/// The name as typed after the "/".
fn bare(shortcut: &str) -> &str {
    shortcut.trim().trim_start_matches('/')
}

/// Every reply with what WhatsApp says of it, by the shortcuts.
fn known(db: &Db<'_>) -> rusqlite::Result<Vec<(QuickReply, QuickReplyAction)>> {
    let mut known: Vec<_> = db
        .quick_replies()?
        .into_iter()
        .filter_map(|(id, body)| {
            let action = QuickReplyAction::decode_from_slice(&body).ok()?;
            let reply = QuickReply {
                id,
                shortcut: bare(action.shortcut.as_deref()?).to_owned(),
                text: action.message.clone()?,
            };
            Some((reply, action))
        })
        .collect();
    known.sort_by_cached_key(|(reply, _)| (reply.shortcut.to_lowercase(), reply.id.clone()));
    Ok(known)
}

/// Keeps what WhatsApp says of a reply; one without words is none.
fn keep(db: &Db<'_>, id: &str, action: &QuickReplyAction) -> rusqlite::Result<()> {
    let has = |words: &Option<String>| words.as_deref().is_some_and(|words| !words.is_empty());
    if action.deleted == Some(true) || !has(&action.shortcut) || !has(&action.message) {
        return db.delete_quick_reply(id);
    }
    db.put_quick_reply(id, &action.encode_to_vec())
}

/// A reply was made, changed or deleted on another device.
pub(crate) fn on_reply(inner: &Inner, id: &str, action: &QuickReplyAction) -> Result<(), Error> {
    inner
        .store
        .write(|db| keep(db, id, action))
        .map_err(store_error)
}

/// The reply as it is to be kept, and its id: new, or `old` changed.
fn changed(
    known: &[(QuickReply, QuickReplyAction)],
    reply: &QuickReply,
    new_id: String,
) -> Result<(String, QuickReplyAction), Error> {
    let shortcut = bare(&reply.shortcut);
    if shortcut.is_empty() || reply.text.trim().is_empty() {
        return Err(refused("A quick reply needs a shortcut and a text"));
    }
    if shortcut.contains(char::is_whitespace) {
        return Err(refused("A shortcut is one word"));
    }
    let taken = |(one, _): &(QuickReply, QuickReplyAction)| {
        one.id != reply.id && one.shortcut.to_lowercase() == shortcut.to_lowercase()
    };
    if known.iter().any(taken) {
        return Err(refused("Another quick reply has this shortcut"));
    }
    let (id, mut action) = if reply.id.is_empty() {
        (new_id, QuickReplyAction::default())
    } else {
        let old = known.iter().find(|(one, _)| one.id == reply.id);
        let (old, action) = old.ok_or_else(|| refused("This quick reply is gone"))?;
        (old.id.clone(), action.clone())
    };
    action.shortcut = Some(shortcut.to_owned());
    action.message = Some(reply.text.clone());
    action.deleted = Some(false);
    Ok((id, action))
}

impl WhatsApp {
    /// Whether the account is a shop's: WhatsApp has a business's profile
    /// of it. Asked each time, for a number may become one.
    async fn is_shop(&self, client: &Client) -> Result<bool, Error> {
        let own = self.own_jid()?;
        let profile = client.get_business_profile(&own).await.map_err(wa_error)?;
        Ok(profile.is_some())
    }

    fn known_replies(&self) -> Result<Vec<(QuickReply, QuickReplyAction)>, Error> {
        self.inner.store.read(known).map_err(store_error)
    }

    async fn save_reply(&self, reply: &QuickReply) -> Result<(), Error> {
        // The time, as nothing says how the phone counts them.
        let new_id = (view::now() * 1000).to_string();
        let (id, action) = changed(&self.known_replies()?, reply, new_id)?;
        let client = self.ready_client().await?;
        if self.is_shop(&client).await? {
            client
                .quick_replies()
                .set_quick_reply(
                    &id,
                    action.shortcut.as_deref().unwrap_or_default(),
                    &reply.text,
                    action.keywords.clone(),
                    action.count.unwrap_or(0).max(0),
                )
                .await
                .map_err(wa_error)?;
        }
        on_reply(&self.inner, &id, &action)
    }

    async fn delete_reply(&self, id: &str) -> Result<(), Error> {
        if !self.known_replies()?.iter().any(|(one, _)| one.id == id) {
            return Ok(());
        }
        let client = self.ready_client().await?;
        if self.is_shop(&client).await? {
            client
                .quick_replies()
                .delete_quick_reply(id)
                .await
                .map_err(wa_error)?;
        }
        self.inner
            .store
            .write(|db| db.delete_quick_reply(id))
            .map_err(store_error)
    }
}

impl Accounts {
    pub async fn quick_replies(&self, id: &str) -> Result<Vec<QuickReply>, String> {
        let live = self.live(id).await?;
        let known = live.whatsapp.known_replies();
        let known = known.map_err(|error| error.to_string())?;
        Ok(known.into_iter().map(|(reply, _)| reply).collect())
    }

    pub async fn save_quick_reply(&self, id: &str, reply: &QuickReply) -> Result<(), String> {
        let live = self.live(id).await?;
        let saved = live.whatsapp.save_reply(reply).await;
        saved.map_err(|error| error.to_string())
    }

    pub async fn delete_quick_reply(&self, id: &str, reply: &str) -> Result<(), String> {
        let live = self.live(id).await?;
        let deleted = live.whatsapp.delete_reply(reply).await;
        deleted.map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    fn told(shortcut: &str, text: &str) -> QuickReplyAction {
        let mut action = QuickReplyAction::default();
        action.shortcut = Some(shortcut.into());
        action.message = Some(text.into());
        action.count = Some(4);
        action
    }

    fn reply(id: &str, shortcut: &str, text: &str) -> QuickReply {
        QuickReply {
            id: id.into(),
            shortcut: shortcut.into(),
            text: text.into(),
        }
    }

    #[test]
    fn replies_come_from_the_phone_and_go_again() {
        Store::memory()
            .write(|db| {
                keep(db, "1", &told("/thanks", "Thank you!"))?;
                keep(db, "2", &told("hours", "9 to 5"))?;
                let known: Vec<_> = known(db)?.into_iter().map(|(reply, _)| reply).collect();
                let both = [
                    reply("2", "hours", "9 to 5"),
                    reply("1", "thanks", "Thank you!"),
                ];
                assert_eq!(known, both);

                let mut gone = QuickReplyAction::default();
                gone.deleted = Some(true);
                keep(db, "1", &gone)?;
                keep(db, "2", &told("", ""))?;
                assert!(super::known(db)?.is_empty());
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn a_change_keeps_what_the_page_does_not_know() {
        let known = [(reply("1", "hours", "9 to 5"), told("hours", "9 to 5"))];
        let new = || "7".to_owned();
        let (id, action) = changed(&known, &reply("1", "/open", "10 to 6"), new()).unwrap();
        assert_eq!((id.as_str(), action.count), ("1", Some(4)));
        assert_eq!(action.shortcut.as_deref(), Some("open"));
        let (id, _) = changed(&known, &reply("", "bye", "See you"), new()).unwrap();
        assert_eq!(id, "7");
        for wrong in [
            reply("", "Hours", "again"),
            reply("", "two words", "x"),
            reply("", "/", "x"),
            reply("", "x", " "),
            reply("9", "x", "gone"),
        ] {
            assert!(changed(&known, &wrong, new()).is_err(), "{wrong:?}");
        }
    }
}
