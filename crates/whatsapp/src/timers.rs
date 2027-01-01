//! Disappearing messages. WhatsApp's own apps erase one when its time is up
//! (24 hours, 7 or 90 days after it was sent, `ContextInfo.expiration`), and
//! no server tells of it: each device goes by its clock. Here it stays with
//! its file, marked deleted by its timer ("expired"): what was sent to the
//! person is theirs (the owner's rule for every network).
//!
//! What is sent from here carries the timer of the chat it goes to
//! ([`put`]), as every client has to put it on itself. The chat's setting is
//! kept (`chat_timer` in the store) from every notice of a change, from the
//! phone's history and from messages, and found out before a send when it is
//! not known ([`Inner::timer_of`]).
//!
//! A file that comes with a timer is fetched without waiting for a tap:
//! WhatsApp's servers drop media after a while.

use std::path::Path;
use std::sync::{Arc, Weak};
use std::time::Duration;

use crm_chat_core::ServiceEvent;
use whatsapp_rust::prelude::{Client, Jid};
use whatsapp_rust::proto_helpers::MessageExt;
use whatsapp_rust::usync::{
    UsyncContext, UsyncMode, UsyncProtocol, UsyncProtocolKind, UsyncProtocolResult, UsyncQuery,
    UsyncUser,
};
use whatsapp_rust::waproto::protobuf::MessageField;
use whatsapp_rust::waproto::whatsapp as wa;

use crate::model::{ChatKind, Receipt, Update};
use crate::session::{store_error, Inner};
use crate::store::{Db, MessageRow};
use crate::{codec, content, ids, service, view, wa_error, Error, WhatsApp};

/// Set in the store once the messages kept before timers were noted are
/// gone through.
const NOTED: &str = "timers_noted";
/// The timers WhatsApp has: 24 hours, 7 days, 90 days.
pub(crate) const TIMES: [i32; 3] = [86_400, 604_800, 7_776_000];
/// Larger files wait for a tap.
const FETCH_LIMIT: u64 = 100_000_000;
/// A file is given up after this many failures while connected.
const TRIES: u32 = 20;
/// How long between looks for files to fetch.
pub(crate) const LOOK: Duration = Duration::from_secs(15);

/// When a message's timer ends. One still waiting to go out has not begun:
/// it gets the chat's timer, and its time, once it is sent.
pub(crate) fn ends(row: &MessageRow, body: &wa::Message) -> Option<i64> {
    if row.receipt == Receipt::Pending {
        return None;
    }
    body.get_base_message()
        .get_ephemeral_expiration()
        .map(|seconds| row.ts + i64::from(seconds))
}

/// Notes a stored message's timer, when it has one. What is to be seen once
/// has none, but its file goes from WhatsApp's servers as early.
pub(crate) fn note(db: &Db<'_>, row: &MessageRow) -> rusqlite::Result<()> {
    let Ok(body) = codec::message_decode(&row.body) else {
        return Ok(());
    };
    let once = row.receipt != Receipt::Pending && body.is_view_once();
    let Some(ends) = ends(row, &body).or(once.then_some(i64::MAX)) else {
        return Ok(());
    };
    let fetch = content::media_of(&body).is_some_and(|media| media.size <= FETCH_LIMIT);
    db.set_timer(&row.chat, &row.id, ends, fetch)
}

/// WhatsApp's times of a setting are in seconds; a newer client's
/// milliseconds are taken too.
pub(crate) fn seconds(at: i64) -> i64 {
    if at > 100_000_000_000 {
        at / 1000
    } else {
        at
    }
}

/// Learns a private chat's setting from a message that came with a timer: a
/// change this device did not hear of, or a chat new to it. One without a
/// timer says nothing here, as it may be from a client that forgot it.
pub(crate) fn learn_from(
    db: &Db<'_>,
    chat: &str,
    message: &wa::Message,
    ts: i64,
) -> rusqlite::Result<bool> {
    let base = message.get_base_message();
    let Some(timer) = base.get_ephemeral_expiration() else {
        return Ok(false);
    };
    // The setting's own time is by the clock of the phone that set it.
    let at = base
        .context_info()
        .and_then(|context| context.ephemeral_setting_timestamp)
        .map(seconds)
        .filter(|at| *at > 0)
        .map_or(ts, |at| at.min(ts));
    db.learn_chat_timer(chat, timer, at)
}

/// How many of a chat's newest messages are looked at for its setting.
const LOOKED_AT: usize = 50;

/// A private chat's setting as its kept messages tell it, and as of when:
/// the timer of the newest one, or none when that came from the other side
/// or from this account's phone. This account's own from a linked device
/// tell nothing without a timer, as this client once left it out.
fn seen(db: &Db<'_>, chat: &str) -> rusqlite::Result<Option<(u32, i64)>> {
    for row in db.page(chat, None, LOOKED_AT)? {
        let Ok(body) = codec::message_decode(&row.body) else {
            continue;
        };
        if let Some(timer) = body.get_base_message().get_ephemeral_expiration() {
            return Ok(Some((timer, row.ts)));
        }
        if !row.from_me || !row.id.starts_with(LINKED_DEVICE) {
            return Ok(Some((0, row.ts)));
        }
    }
    Ok(None)
}

/// How the ids of messages from WhatsApp Web and this client begin.
const LINKED_DEVICE: &str = "3EB0";

/// `message` with the timer of the chat it goes to and nothing of the one
/// it came from (a forwarded message brings its own).
pub(crate) fn put(mut message: wa::Message, seconds: u32) -> Result<wa::Message, Error> {
    let inner = crate::albums::inner_mut(&mut message);
    if let Some(context) = inner.context_info() {
        let mut context = context.clone();
        context.expiration = None;
        context.ephemeral_setting_timestamp = None;
        context.ephemeral_shared_secret = None;
        context.disappearing_mode = MessageField::none();
        inner.set_context_info(context);
    }
    if seconds > 0 && !inner.set_ephemeral_expiration(seconds) {
        return Err(Error::Unsupported(
            "this cannot be sent into a chat with disappearing messages".into(),
        ));
    }
    Ok(message)
}

impl Inner {
    /// How long a message sent into a chat now is to stay (seconds, 0 for
    /// ever). A setting that is not known is found out first: a group's is
    /// asked for; WhatsApp has nothing to ask about a private chat's, so its
    /// messages tell it, and for a chat without any the two people's default
    /// for new chats holds.
    pub(crate) async fn timer_of(
        &self,
        client: &Client,
        chat: &str,
        kind: ChatKind,
    ) -> Result<u32, Error> {
        if kind == ChatKind::Channel {
            return Ok(0);
        }
        let (known, seen) = self
            .store
            .read(|db| {
                let known = db.chat_timer(chat)?;
                Ok(match (known, kind) {
                    (None, ChatKind::Dialog | ChatKind::Saved) => (None, seen(db, chat)?),
                    _ => (known, None),
                })
            })
            .map_err(store_error)?;
        if let Some((timer, _)) = known {
            return Ok(timer);
        }
        // What is asked for is kept as of no time, so that any change heard
        // of later counts: this device's clock may be ahead of WhatsApp's.
        let (timer, at) = match (kind, seen) {
            (_, Some(seen)) => seen,
            (ChatKind::Group, None) => (ask_group(client, chat).await?, 0),
            (ChatKind::Dialog, None) => (self.ask_defaults(client, chat).await?, 0),
            // Notes to oneself stay unless told otherwise.
            _ => (0, 0),
        };
        self.store
            .write(|db| db.found_chat_timer(chat, timer, at))
            .map_err(store_error)
    }

    /// The timer a new chat with `chat` starts with: WhatsApp's "default
    /// message timer" of either side, the shorter when both have one.
    async fn ask_defaults(&self, client: &Client, chat: &str) -> Result<u32, Error> {
        let mut people = vec![crate::parse_chat(chat)?];
        people.extend(self.own().pn.map(|own| ids::bare(&own)));
        Ok(shortest(defaults(client, people).await?.into_iter()))
    }

    /// This account's own default for new chats, in seconds.
    pub(crate) async fn own_default(&self, client: &Client) -> Result<u32, Error> {
        let own = self.own().pn.ok_or(Error::NotLoggedIn)?;
        let own = defaults(client, vec![ids::bare(&own)]).await?;
        Ok(shortest(own.into_iter()))
    }

    /// Marks the messages whose timer ended by `now`, takes off the mutes
    /// that did, and tells the page.
    pub(crate) fn expire(&self, now: i64) -> Result<(), Error> {
        let updates = self
            .store
            .write(|db| {
                if db.meta(NOTED)?.is_none() {
                    db.each_message(|row| note(db, &row))?;
                    db.set_meta(NOTED, "1")?;
                }
                crate::albums::drop_heads(db)?;
                let mut updates = Vec::new();
                for chat_id in db.end_mutes(now)? {
                    if let Some(chat) = db.chat(&chat_id)? {
                        updates.push(Update::Chat {
                            chat: view::chat(db, &chat)?,
                        });
                    }
                }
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

/// These people's "default message timer", of those who have one.
async fn defaults(client: &Client, people: Vec<Jid>) -> Result<Vec<u32>, Error> {
    let query = UsyncQuery::new(
        UsyncMode::Query,
        UsyncContext::Interactive,
        vec![UsyncProtocol::DisappearingMode],
        people.into_iter().map(UsyncUser::from_jid).collect(),
    )
    .map_err(wa_error)?;
    let answer = client.query_usync(query).await.map_err(wa_error)?;
    let defaults = answer.users.iter().filter_map(|user| {
        match user.protocol(UsyncProtocolKind::DisappearingMode)? {
            UsyncProtocolResult::DisappearingMode(outcome) => outcome.value(),
            _ => None,
        }
    });
    Ok(defaults
        .map(|default| {
            if default.ephemerality_disabled {
                0
            } else {
                default.duration_seconds
            }
        })
        .collect())
}

async fn ask_group(client: &Client, chat: &str) -> Result<u32, Error> {
    let metadata = client
        .groups()
        .fetch_metadata(&crate::parse_chat(chat)?)
        .await
        .map_err(wa_error)?;
    Ok(metadata
        .ephemeral
        .and_then(|setting| setting.expiration)
        .unwrap_or(0))
}

/// A timer WhatsApp has.
fn timer_from(seconds: i32) -> Result<u32, Error> {
    u32::try_from(seconds)
        .ok()
        .filter(|_| seconds == 0 || TIMES.contains(&seconds))
        .ok_or_else(|| Error::Unsupported("WhatsApp has 24 hours, 7 days and 90 days".into()))
}

/// The shortest of the timers that are on; 0 when none is.
fn shortest(timers: impl Iterator<Item = u32>) -> u32 {
    timers.filter(|timer| *timer > 0).min().unwrap_or(0)
}

impl WhatsApp {
    /// The timer this account's new chats start with; 0 when it is off.
    pub async fn new_chat_timer(&self) -> Result<i32, Error> {
        let client = self.ready_client().await?;
        let timer = self.inner.own_default(&client).await?;
        Ok(i32::try_from(timer).unwrap_or(i32::MAX))
    }

    /// Changes that timer to one of [`TIMES`], or 0. A private chat without
    /// messages takes it with its first one; a group made here when it is
    /// made.
    pub async fn set_new_chat_timer(&self, seconds: i32) -> Result<i32, Error> {
        let timer = timer_from(seconds)?;
        let client = self.ready_client().await?;
        client
            .set_default_disappearing_mode(timer)
            .await
            .map_err(wa_error)?;
        Ok(seconds)
    }

    /// Sets how long new messages of a chat stay ([`TIMES`]; 0: for ever),
    /// for everyone in it.
    pub async fn set_chat_timer(&self, chat_id: &str, seconds: i32) -> Result<(), Error> {
        self.inner.may_send(Some(chat_id))?;
        let timer = timer_from(seconds)?;
        let client = self.ready_client().await?;
        let chat = crate::parse_chat(chat_id)?;
        let kind = ids::chat_kind(&chat, &self.inner.own().jids())
            .ok_or_else(|| Error::Unsupported("this is not a chat".into()))?;
        match kind {
            ChatKind::Group => client
                .groups()
                .set_ephemeral(chat, timer)
                .await
                .map_err(wa_error)?,
            ChatKind::Dialog | ChatKind::Saved => {
                client
                    .set_chat_disappearing_timer(chat, timer)
                    .await
                    .map_err(wa_error)?;
            }
            ChatKind::Channel => {
                return Err(Error::Unsupported(
                    "a channel has no disappearing messages".into(),
                ))
            }
        }
        // WhatsApp does not send one's own change back.
        let updates = self
            .inner
            .store
            .write(|db| {
                let now = view::now();
                // The newest there is, also where WhatsApp's clock is ahead.
                let at = db
                    .chat_timer(chat_id)?
                    .map_or(now, |(_, known)| now.max(known + 1));
                db.learn_chat_timer(chat_id, timer, at)?;
                let line = service::Line {
                    id: format!("timer:{at}"),
                    by: db.meta("account")?.as_deref().and_then(ids::parse),
                    ts: now,
                    event: ServiceEvent::Timer { seconds },
                };
                let mut updates = service::told(db, chat_id, kind, &line)?;
                if updates.is_empty() {
                    updates.extend(crate::live::chat_update(db, chat_id)?);
                }
                Ok(updates)
            })
            .map_err(store_error)?;
        for update in updates {
            self.inner.emit(update);
        }
        Ok(())
    }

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
    use crate::store::Store;
    use whatsapp_rust::prelude::MessageBuilderExt;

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
    fn what_is_sent_carries_the_chats_timer_and_no_other() {
        let of = |body: &wa::Message| body.get_ephemeral_expiration();
        let text = put(wa::Message::text("hi"), 86_400).expect("takes it");
        assert_eq!(of(&text), Some(86_400));
        assert_eq!(content::text_of(&text), "hi");
        // A forwarded one leaves the timer of the chat it was in behind.
        let mut from_a_week = wa::Message::text("news");
        assert!(from_a_week.set_ephemeral_expiration(604_800));
        let forwarded = from_a_week.prepare_for_forward();
        assert_eq!(of(&put(forwarded.clone(), 0).expect("goes")), None);
        let there = put(forwarded, 86_400).expect("goes");
        assert_eq!(of(&there), Some(86_400));
        assert!(content::forwarded(&there));
        // A reply keeps what it answers.
        let quote = wa::ContextInfo::default().with_stanza_id("Q");
        let reply = put(wa::Message::text_with_context("yes", quote), 86_400).expect("goes");
        assert_eq!(of(&reply), Some(86_400));
        assert_eq!(
            reply.context_info().and_then(|c| c.stanza_id.as_deref()),
            Some("Q")
        );
        // What cannot carry one is not sent without it.
        assert!(put(wa::Message::default(), 86_400).is_err());
        assert!(put(wa::Message::default(), 0).is_ok());
        let carriers: [fn(&mut wa::Message); 7] = [
            |m| m.image_message = MessageField::some(Default::default()),
            |m| m.video_message = MessageField::some(Default::default()),
            |m| m.audio_message = MessageField::some(Default::default()),
            |m| m.document_message = MessageField::some(Default::default()),
            |m| m.sticker_message = MessageField::some(Default::default()),
            |m| m.location_message = MessageField::some(Default::default()),
            |m| m.contact_message = MessageField::some(Default::default()),
        ];
        for fill in carriers {
            let mut message = wa::Message::default();
            fill(&mut message);
            assert_eq!(of(&put(message, 86_400).expect("takes it")), Some(86_400));
        }
    }

    #[test]
    fn a_chats_setting_follows_the_latest_change() {
        Store::memory()
            .write(|db| {
                assert_eq!(db.chat_timer(SAM)?, None);
                assert!(!db.learn_chat_timer(SAM, 0, 10)?, "off, as it looked");
                assert!(db.learn_chat_timer(SAM, 86_400, 20)?);
                assert!(!db.learn_chat_timer(SAM, 0, 15)?, "an older one came late");
                assert_eq!(db.chat_timer(SAM)?, Some((86_400, 20)));
                // One looked up while the change came does not undo it.
                assert_eq!(db.found_chat_timer(SAM, 0, 0)?, 86_400);
                assert_eq!(db.found_chat_timer("new", 604_800, 0)?, 604_800);
                assert!(db.learn_chat_timer("new", 0, 1)?);

                // A message tells of a change that was missed; one without a
                // timer does not turn it off.
                let mut week = wa::Message::text("a");
                assert!(week.set_ephemeral_expiration(604_800));
                assert!(!learn_from(db, SAM, &week, 19)?);
                assert!(!learn_from(db, SAM, &wa::Message::text("b"), 30)?);
                assert!(learn_from(db, SAM, &week, 40)?);
                assert_eq!(db.chat_timer(SAM)?, Some((604_800, 40)));

                // Deleting the chat does not change it, a person's two ids
                // are one chat.
                db.ensure_chat(SAM, ChatKind::Dialog)?;
                db.delete_chat(SAM)?;
                assert!(db.chat_timer(SAM)?.is_some());
                db.ensure_chat("7@lid", ChatKind::Dialog)?;
                db.learn_chat_timer("7@lid", 0, 50)?;
                db.merge_chat("7@lid", SAM)?;
                assert_eq!(db.chat_timer(SAM)?, Some((0, 50)));
                assert_eq!(db.chat_timer("7@lid")?, None);
                Ok(())
            })
            .expect("stored");
    }

    #[test]
    fn kept_messages_tell_a_setting_that_was_never_heard_of() {
        let told = |rows: &[(&str, bool, bool)]| {
            Store::memory()
                .write(|db| {
                    db.ensure_chat(SAM, ChatKind::Dialog)?;
                    for (at, (id, from_me, has_timer)) in (0..).zip(rows) {
                        let body = wa::Message::text(*id);
                        let body = if *has_timer { timed(body) } else { body };
                        db.insert_message(&MessageRow {
                            from_me: *from_me,
                            ts: SENT + at,
                            ..row(id, &body)
                        })?;
                    }
                    seen(db, SAM)
                })
                .expect("stored")
        };
        assert_eq!(told(&[]), None);
        assert_eq!(told(&[("3A1", false, true)]), Some((86_400, SENT)));
        assert_eq!(
            told(&[("3A1", false, true), ("3A2", false, false)]),
            Some((0, SENT + 1))
        );
        // This account's own from a linked device may have left it out.
        assert_eq!(
            told(&[("3A1", false, true), ("3EB02", true, false)]),
            Some((86_400, SENT))
        );
        assert_eq!(told(&[("3EB02", true, false)]), None);
        assert_eq!(told(&[("3A3", true, false)]), Some((0, SENT)));
        assert_eq!(shortest([0, 604_800, 86_400].into_iter()), 86_400);
        assert_eq!(shortest([0, 0].into_iter()), 0);
    }

    #[test]
    fn a_waiting_message_starts_its_timer_when_it_goes_out() {
        Store::memory()
            .write(|db| {
                db.ensure_chat(SAM, ChatKind::Dialog)?;
                let body = timed(wa::Message::text("later"));
                db.insert_message(&MessageRow {
                    from_me: true,
                    receipt: Receipt::Pending,
                    ..row("w", &body)
                })?;
                assert!(db.expire(SENT + DAY)?.is_empty(), "not sent yet");
                let sent = SENT + 2 * DAY;
                let week = put(body, 604_800).expect("takes it");
                let week = codec::message_to_vec(&week);
                assert!(db.went_out(SAM, "w", Receipt::Sent, sent, &week)?);
                let kept = db.message(SAM, "w")?.expect("kept");
                let shown = view::message(db, &kept, ChatKind::Dialog)?;
                assert_eq!(shown.expires, Some(sent + 7 * DAY));
                assert!(db.expire(sent + 7 * DAY - 1)?.is_empty());
                assert_eq!(db.expire(sent + 7 * DAY)?.len(), 1);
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
