//! Disappearing messages. WhatsApp's own apps erase one when its time is up
//! (24 hours, 7 or 90 days after it was sent, `ContextInfo.expiration`), and
//! no server tells of it: each device goes by its clock. Here it stays with
//! its file, marked deleted by its timer ("expired"): what was sent to the
//! person is theirs (the owner's rule for every network).
//!
//! A file that comes with a timer is fetched without waiting for a tap:
//! WhatsApp's servers drop media after a while.

use std::path::Path;
use std::sync::{Arc, Weak};
use std::time::Duration;

use whatsapp_rust::proto_helpers::MessageExt;

use crate::model::Update;
use crate::session::{store_error, Inner};
use crate::store::{Db, MessageRow};
use crate::{codec, content, view, Error, WhatsApp};

/// Set in the store once the messages kept before timers were noted are
/// gone through.
const NOTED: &str = "timers_noted";
/// Larger files wait for a tap.
const FETCH_LIMIT: u64 = 100_000_000;
/// A file is given up after this many failures while connected.
const TRIES: u32 = 20;
/// How long between looks for files to fetch.
pub(crate) const LOOK: Duration = Duration::from_secs(15);

/// Notes a stored message's timer, when it has one.
pub(crate) fn note(db: &Db<'_>, row: &MessageRow) -> rusqlite::Result<()> {
    let Ok(body) = codec::message_decode(&row.body) else {
        return Ok(());
    };
    let Some(seconds) = body.get_base_message().get_ephemeral_expiration() else {
        return Ok(());
    };
    let fetch = content::media_of(&body).is_some_and(|media| media.size <= FETCH_LIMIT);
    db.set_timer(&row.chat, &row.id, row.ts + i64::from(seconds), fetch)
}

impl Inner {
    /// Marks the messages whose timer ended by `now`, and tells the page.
    pub(crate) fn expire(&self, now: i64) -> Result<(), Error> {
        let updates = self
            .store
            .write(|db| {
                if db.meta(NOTED)?.is_none() {
                    db.each_message(|row| note(db, &row))?;
                    db.set_meta(NOTED, "1")?;
                }
                let mut updates = Vec::new();
                for (chat_id, message_ids) in db.expire(now)? {
                    let chat = db.chat(&chat_id)?;
                    updates.push(Update::Expired {
                        chat_id,
                        message_ids,
                    });
                    if let Some(chat) = chat {
                        updates.push(Update::Chat {
                            chat: view::chat(db, &chat)?,
                        });
                    }
                }
                Ok(updates)
            })
            .map_err(store_error)?;
        for update in updates {
            self.emit(update);
        }
        Ok(())
    }
}

impl WhatsApp {
    /// Fetches the files of messages with a timer into `dir`, where
    /// [`download`](Self::download) keeps them. Does nothing while the
    /// account is not connected.
    pub(crate) async fn fetch_ahead(&self, dir: &Path) -> Result<(), Error> {
        let wanted = self
            .inner
            .store
            .read(|db| db.files_to_fetch())
            .map_err(store_error)?;
        for (chat, message) in wanted {
            if !self
                .inner
                .client()
                .is_ok_and(|client| client.is_logged_in())
            {
                return Ok(());
            }
            let fetched = self.download(&chat, &message, dir).await;
            if let Err(error) = &fetched {
                log::warn!("whatsapp: a file with a timer was not fetched: {error}");
            }
            self.inner
                .store
                .write(|db| db.file_tried(&chat, &message, fetched.is_ok(), TRIES))
                .map_err(store_error)?;
        }
        Ok(())
    }
}

/// Fetches files ahead for as long as `whatsapp` finds its account open.
pub(crate) async fn watch<T: Send + Sync + 'static>(
    live: Weak<T>,
    whatsapp: impl Fn(&T) -> &WhatsApp + Send,
    dir: std::path::PathBuf,
) {
    loop {
        {
            let Some(live): Option<Arc<T>> = live.upgrade() else {
                return;
            };
            if let Err(error) = whatsapp(&live).fetch_ahead(&dir).await {
                log::warn!("whatsapp: {error}");
            }
        }
        tokio::time::sleep(LOOK).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ChatKind, Receipt};
    use crate::store::Store;
    use whatsapp_rust::prelude::MessageBuilderExt;
    use whatsapp_rust::waproto::protobuf::MessageField;
    use whatsapp_rust::waproto::whatsapp as wa;

    const SAM: &str = "15552223333@s.whatsapp.net";
    const DAY: i64 = 86_400;
    const SENT: i64 = 1_800_000_000;

    fn row(id: &str, body: &wa::Message) -> MessageRow {
        MessageRow {
            chat: SAM.into(),
            id: id.into(),
            sender: String::new(),
            from_me: false,
            ts: SENT,
            receipt: Receipt::None,
            edited_text: None,
            deleted: false,
            server_id: None,
            body: codec::message_to_vec(body),
        }
    }

    fn timed(mut body: wa::Message) -> wa::Message {
        assert!(body.set_ephemeral_expiration(86_400));
        body
    }

    #[test]
    fn a_message_whose_timer_ended_stays_marked_expired() {
        Store::memory()
            .write(|db| {
                let (chat, _) = db.ensure_chat(SAM, ChatKind::Dialog)?;
                db.insert_message(&row("plain", &wa::Message::text("stays")))?;
                db.insert_message(&row("byhand", &timed(wa::Message::text("taken back"))))?;
                db.insert_message(&row("timed", &timed(wa::Message::text("soon gone"))))?;
                db.mark_deleted(SAM, &["byhand".into()])?;
                assert!(db.expire(SENT + DAY - 1)?.is_empty());
                assert_eq!(
                    db.expire(SENT + DAY)?,
                    [(SAM.to_owned(), vec!["timed".to_owned()])]
                );
                assert!(db.expire(SENT + DAY)?.is_empty(), "told once");
                let shown = |id: &str| {
                    let row = db.message(SAM, id)?.expect("still here");
                    let shown = view::message(db, &row, ChatKind::Dialog)?;
                    Ok::<_, rusqlite::Error>((shown.text, shown.deleted, shown.expired))
                };
                assert_eq!(shown("plain")?, ("stays".into(), false, false));
                assert_eq!(shown("byhand")?, ("taken back".into(), true, false));
                assert_eq!(shown("timed")?, ("soon gone".into(), true, true));
                // Nobody took it back: the chat's row still says it.
                assert_eq!(view::chat(db, &chat)?.text, "soon gone");
                assert_eq!(db.deleted_messages(SAM)?.len(), 2);
                db.remove_messages(SAM, &["timed".into()])?;
                assert!(!db.expired(SAM, "timed")?);
                Ok(())
            })
            .expect("stored");
    }

    #[test]
    fn a_file_with_a_timer_is_wanted_until_it_is_here_or_given_up() {
        let photo = |size: u64| {
            let mut image = wa::message::ImageMessage::default();
            image.file_length = Some(size);
            let mut body = wa::Message::default();
            body.image_message = MessageField::some(image);
            body
        };
        Store::memory()
            .write(|db| {
                db.ensure_chat(SAM, ChatKind::Dialog)?;
                db.insert_message(&row("plain", &photo(5)))?;
                db.insert_message(&row("text", &timed(wa::Message::text("no file"))))?;
                db.insert_message(&row("large", &timed(photo(FETCH_LIMIT + 1))))?;
                db.insert_message(&row("a", &timed(photo(5))))?;
                db.insert_message(&row("b", &timed(photo(5))))?;
                let wanted = |db: &Db<'_>| {
                    db.files_to_fetch()
                        .map(|all| all.into_iter().map(|(_, id)| id).collect::<Vec<_>>())
                };
                assert_eq!(wanted(db)?, ["a", "b"]);
                db.file_tried(SAM, "a", true, 2)?;
                db.file_tried(SAM, "b", false, 2)?;
                assert_eq!(wanted(db)?, ["b"]);
                db.file_tried(SAM, "b", false, 2)?;
                assert!(wanted(db)?.is_empty());
                Ok(())
            })
            .expect("stored");
    }
}
