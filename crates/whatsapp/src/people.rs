//! People on WhatsApp (`docs/plans/people.md`): someone by their number,
//! which of the person's contacts are on WhatsApp, blocking, profile
//! pictures, deleting a chat, and status updates as stories.
//!
//! What WhatsApp Web asks at each tap (protocol facts as whatsapp-rust,
//! MIT, implements them):
//!
//! - A number: the usync "exists" query (`is_on_whatsapp`), many numbers in
//!   one query, as WhatsApp Web checks a contact list. A name finds only the
//!   account's own address book: WhatsApp has no directory of people.
//! - A username, written with its `@`: the usync query by username.
//! - A person's "about" (`bio.rs`) and the block list when their
//!   profile opens; blocking and unblocking (`blocklist` IQ).
//! - Profile pictures: `pictures.rs`.
//! - Deleting a chat: the `deleteChat` app state mutation, for every device
//!   of this account; WhatsApp deletes no whole chat for the other side. A
//!   group is left first, as WhatsApp asks ("Exit group", then "Delete").
//! - Status updates come as messages to `status@broadcast` from contacts.
//!   This device keeps them for their day (WhatsApp's status lasts 24
//!   hours) and sends only what whatsapp-rust sends of any message: the
//!   delivery receipt. Viewing one sends no `read` receipt (only
//!   `mark_as_read`, never called for a status, does), so the poster's
//!   viewer list does not show this account. A reply goes into the dialog
//!   with the poster, quoting the status (`contextInfo.remoteJid` is
//!   `status@broadcast`), as WhatsApp's own reply does. This account's own
//!   status updates and likes: `statuses.rs`.

use crm_chat_core as core;
use whatsapp_rust::prelude::Jid;
use whatsapp_rust::proto_helpers::{build_quote_context, MessageBuilderExt};
use whatsapp_rust::waproto::codec;
use whatsapp_rust::waproto::whatsapp as wa;
use whatsapp_rust::{ClearChatOptions, MediaDeletion, StarredMessages, UsernameLookup};

use crate::live::{self, Incoming};
use crate::page::{local, namespaced, Accounts, FILES};
use crate::session::{store_error, Inner};
use crate::store::MessageRow;
use crate::{
    ids, parse_chat, view, wa_error, ChatKind, Error, Message, Receipt, Update, WhatsApp,
};

/// Where status updates are kept: their own chat key, with no chat row, so
/// no chat list shows them.
pub(crate) const STATUS_CHAT: &str = "status@broadcast";
/// How long a status update is up: WhatsApp's day.
pub const STATUS_LIFETIME: i64 = 24 * 60 * 60;
/// The shortest username WhatsApp takes a question about.
const USERNAME_MIN: usize = 3;

/// Someone as this device and WhatsApp know them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Someone {
    /// Their dialog's key: the phone-number JID when known, else the LID.
    pub key: String,
    pub name: String,
    /// Without an `@`, when they were found by it.
    pub username: String,
    /// `+<digits>` for a phone-number JID.
    pub phone: String,
    /// Their "about", when it was asked for and they share it.
    pub about: String,
    /// In the account's address book.
    pub contact: bool,
    /// Their dialog is in the chat list.
    pub chat: bool,
    pub blocked: bool,
    pub me: bool,
    /// The file number of their small picture, when they have one.
    pub photo: Option<i64>,
}

fn now() -> i64 {
    view::now()
}

/// The digits of a number typed or kept anyhow; `None` when too short to be
/// one.
fn number(text: &str) -> Option<String> {
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    let only_number = text
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '+' | ' ' | '-' | '(' | ')' | '.'));
    (only_number && digits.len() >= 7).then_some(digits)
}

/// The username typed with its `@`, and the key some accounts want with it
/// ("@ann 1234").
fn username(text: &str) -> Option<(&str, Option<&str>)> {
    let mut words = text.strip_prefix('@')?.split_whitespace();
    let name = words.next()?;
    let key = words.next();
    let digits = |key: &str| key.chars().all(|c| c.is_ascii_digit());
    (words.next().is_none() && key.is_none_or(digits)).then_some((name, key))
}

/// Keeps a status update a contact posted, or this account from another of
/// its devices. Nothing is shown or counted, and nothing is told to anybody.
pub(crate) fn on_status(
    inner: &Inner,
    info: &whatsapp_rust::types::message::MessageInfo,
    message: &wa::Message,
) -> Result<(), Error> {
    let ts = info.timestamp.as_secs();
    if ts < now() - STATUS_LIFETIME {
        return Ok(());
    }
    let from_me = info.source.is_from_me;
    let sender = if from_me {
        String::new()
    } else {
        ids::bare(&info.source.sender).to_string()
    };
    let id = info.id.as_str().to_owned();
    inner
        .store
        .write(|db| {
            if !from_me && !info.push_name.is_empty() {
                db.set_push_name(&sender, &info.push_name)?;
            }
            let incoming = Incoming {
                id: &id,
                sender: &sender,
                from_me,
                ts,
                receipt: if from_me {
                    Receipt::Sent
                } else {
                    Receipt::None
                },
                server_id: None,
            };
            live::apply_content(db, STATUS_CHAT, ChatKind::Group, &incoming, message)?;
            Ok(())
        })
        .map_err(store_error)?;
    inner.emit(Update::Statuses);
    Ok(())
}

/// What can be done about someone, and what they are to this account.
fn relation(someone: &Someone) -> (core::Relation, Vec<core::PersonAction>) {
    if someone.me {
        (core::Relation::Me, Vec::new())
    } else if someone.blocked {
        (core::Relation::Blocked, vec![core::PersonAction::Unblock])
    } else if someone.contact {
        (core::Relation::Friend, vec![core::PersonAction::Block])
    } else {
        (core::Relation::None, vec![core::PersonAction::Block])
    }
}

/// Someone as the page shows them.
pub(crate) fn person(account: &str, someone: &Someone) -> core::Person {
    let (relation, actions) = relation(someone);
    let digits: String = someone.phone.chars().filter(char::is_ascii_digit).collect();
    core::Person {
        user: someone.key.clone(),
        name: someone.name.clone(),
        username: someone.username.clone(),
        phones: Some(someone.phone.clone())
            .filter(|phone| !phone.is_empty())
            .into_iter()
            .collect(),
        emails: Vec::new(),
        bio: someone.about.clone(),
        photo: someone.photo.and_then(|file| i32::try_from(file).ok()),
        mini: None,
        // WhatsApp's own link to a chat with a number.
        link: if digits.is_empty() {
            String::new()
        } else {
            format!("https://wa.me/{digits}")
        },
        relation,
        actions,
        chat_id: someone.chat.then(|| namespaced(account, &someone.key)),
        private: false,
    }
}

/// The status updates still up, by poster (their dialog's key), each
/// poster's oldest first; the posters with the newest first.
fn by_poster(rows: Vec<(String, MessageRow)>) -> Vec<(String, Vec<MessageRow>)> {
    let mut posters: Vec<(String, Vec<MessageRow>)> = Vec::new();
    for (poster, row) in rows {
        match posters.iter_mut().find(|(known, _)| *known == poster) {
            Some((_, rows)) => rows.push(row),
            None => posters.push((poster, vec![row])),
        }
    }
    for (_, rows) in &mut posters {
        rows.sort_by_key(|row| row.ts);
    }
    posters.sort_by_key(|(_, rows)| std::cmp::Reverse(rows.last().map_or(0, |row| row.ts)));
    posters
}

impl WhatsApp {
    /// Someone as this device knows them, asking nobody.
    pub fn someone(&self, jid: &Jid) -> Result<Someone, Error> {
        let own = self.inner.own();
        let me = own
            .jids()
            .iter()
            .any(|own| own.user == jid.user && own.server == jid.server);
        self.inner
            .store
            .read(|db| {
                let key = view::chat_key(db, jid)?;
                let (contact, _) = db.names(&key)?;
                let parsed = ids::parse(&key);
                Ok(Someone {
                    name: view::person_name(db, &key)?,
                    phone: parsed
                        .as_ref()
                        .filter(|jid| jid.server.is_pn_family())
                        .map(ids::phone)
                        .unwrap_or_default(),
                    contact: !contact.is_empty(),
                    chat: db.chat(&key)?.is_some(),
                    me,
                    key,
                    ..Someone::default()
                })
            })
            .map_err(store_error)
    }

    /// Someone in a group, whose name may be known by either address: the
    /// number, or the one the group's messages come from.
    pub(crate) fn member(&self, jid: &Jid, in_group: &Jid) -> Result<Someone, Error> {
        let mut someone = self.someone(jid)?;
        if someone.name == ids::phone(jid) && jid != in_group {
            let other = self.someone(in_group)?;
            if other.name != ids::phone(in_group) {
                someone.name = other.name;
            }
        }
        Ok(someone)
    }

    /// Who a number is on WhatsApp; `None` when nobody.
    pub async fn on_whatsapp(&self, numbers: &[String]) -> Result<Vec<(String, Jid)>, Error> {
        let asked: Vec<Jid> = numbers.iter().map(Jid::pn).collect();
        if asked.is_empty() {
            return Ok(Vec::new());
        }
        let client = self.ready_client().await?;
        let answers = client
            .contacts()
            .is_on_whatsapp(&asked)
            .await
            .map_err(wa_error)?;
        Ok(answers
            .into_iter()
            .filter(|answer| answer.is_registered)
            .filter_map(|answer| {
                let number = if answer.jid.server.is_pn_family() {
                    answer.jid.user.to_string()
                } else {
                    answer.pn_jid.as_ref()?.user.to_string()
                };
                Some((number, answer.pn_jid.unwrap_or(answer.jid)))
            })
            .collect())
    }

    /// Who has a username. WhatsApp limits accounts that look up many.
    async fn by_username(&self, name: &str, key: Option<&str>) -> Result<Vec<Someone>, Error> {
        let client = self.ready_client().await?;
        let found = client.contacts().find_by_username(name, key).await;
        match found.map_err(wa_error)? {
            UsernameLookup::Found(user) => {
                let mut someone = self.someone(user.pn_jid.as_ref().unwrap_or(&user.jid))?;
                someone.username = user
                    .username
                    .map_or_else(|| name.to_owned(), |name| name.to_string());
                if someone.name.is_empty() || someone.name == ids::phone(&user.jid) {
                    someone.name = format!("@{}", someone.username);
                }
                Ok(vec![someone])
            }
            UsernameLookup::KeyRequired { .. } => Err(Error::Unsupported(format!(
                "They are found only with their key: write \"@{name} 1234\", with their numbers"
            ))),
            _ => Ok(Vec::new()),
        }
    }

    /// People by a number or a username with its `@` (asking WhatsApp), or
    /// by a name in the account's address book (asking nobody).
    pub async fn find_people(&self, query: &str) -> Result<Vec<Someone>, Error> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        if let Some(digits) = number(query) {
            let mut found = Vec::new();
            for (_, jid) in self.on_whatsapp(&[digits]).await? {
                found.push(self.someone(&jid)?);
            }
            return Ok(found);
        }
        if query.starts_with('@') {
            // One still being typed is nobody's yet.
            return match username(query).filter(|(name, _)| name.len() >= USERNAME_MIN) {
                Some((name, key)) => self.by_username(name, key).await,
                None => Ok(Vec::new()),
            };
        }
        let words = query.to_lowercase();
        let mut found = Vec::new();
        for contact in self.contacts()? {
            if contact.name.to_lowercase().contains(&words) {
                if let Some(jid) = ids::parse(&contact.user) {
                    found.push(self.someone(&jid)?);
                }
            }
        }
        Ok(found)
    }

    /// Someone as they are now: their about, whether they are blocked, and
    /// whether they show a picture, as their profile asks WhatsApp.
    pub async fn someone_now(&self, jid: &Jid) -> Result<Someone, Error> {
        let mut someone = self.someone(jid)?;
        if someone.me {
            someone.about = self.about(jid).await.unwrap_or_default();
            return Ok(someone);
        }
        let client = self.ready_client().await?;
        someone.blocked = client.blocking().is_blocked(jid).await.map_err(wa_error)?;
        // Without it the rest still shows.
        someone.about = self.about(jid).await.unwrap_or_default();
        someone.photo = self.small_picture(jid).await?;
        Ok(someone)
    }

    /// Blocks or unblocks someone.
    pub async fn set_blocked(&self, jid: &Jid, blocked: bool) -> Result<(), Error> {
        let client = self.ready_client().await?;
        let blocking = client.blocking();
        if blocked {
            blocking.block(jid).await.map_err(wa_error)
        } else {
            blocking.unblock(jid).await.map_err(wa_error)
        }
    }

    /// Deletes a chat on every device of the account; a group is left
    /// first. The other side keeps theirs.
    pub async fn delete_chat(&self, chat_id: &str) -> Result<(), Error> {
        if crate::channels::is(chat_id) {
            return self.unfollow(chat_id).await;
        }
        let client = self.ready_client().await?;
        let jid = parse_chat(chat_id)?;
        if ids::chat_kind(&jid, &self.inner.own().jids()) == Some(ChatKind::Group) {
            // One already left has nothing to leave.
            if let Err(error) = client.groups().leave(jid.clone()).await {
                log::info!("whatsapp: leaving a group to delete it: {error}");
            }
        }
        let target = match self.app_state_jid(&client, chat_id).await {
            Ok(target) => target,
            Err(Error::NoChat(_)) => jid,
            Err(error) => return Err(error),
        };
        client
            .chat_actions()
            .delete_chat(&target, false, None)
            .await
            .map_err(wa_error)?;
        self.forget_chat(chat_id)
    }

    /// Empties a chat on every device of the account; it stays in the list,
    /// and the other side keeps theirs. What others deleted before is kept.
    pub async fn clear_chat(&self, chat_id: &str) -> Result<(), Error> {
        if crate::channels::is(chat_id) {
            return Err(Error::Unsupported(
                "A channel's posts are WhatsApp's to keep: they cannot be cleared".into(),
            ));
        }
        let client = self.ready_client().await?;
        let target = self.app_state_jid(&client, chat_id).await?;
        let newest = self
            .inner
            .store
            .read(|db| db.last_message(chat_id))
            .map_err(store_error)?
            .map_or_else(now, |row| row.ts);
        // The other devices clear what is not newer than this.
        let range = whatsapp_rust::features::message_range(newest, None, []);
        let options = ClearChatOptions::default()
            .with_starred_messages(StarredMessages::Keep)
            .with_media(MediaDeletion::Keep);
        client
            .chat_actions()
            .clear_chat_with_options(&target, options, Some(range))
            .await
            .map_err(wa_error)?;
        self.inner.cleared(chat_id, newest, false)
    }

    /// Mutes a chat for so many seconds from now, on every device of the
    /// account.
    pub async fn mute_for(&self, chat_id: &str, seconds: u32) -> Result<(), Error> {
        if crate::channels::is(chat_id) {
            return Err(Error::Unsupported(
                "WhatsApp mutes a channel for good or not at all".into(),
            ));
        }
        let client = self.ready_client().await?;
        let target = self.app_state_jid(&client, chat_id).await?;
        let until = now() + i64::from(seconds);
        client
            .chat_actions()
            .mute_chat_until(&target, until * 1000)
            .await
            .map_err(wa_error)?;
        self.change_chat(chat_id, |row| row.muted_until = until)
    }

    /// The status updates still up, by poster, newest poster first. Older
    /// ones are dropped here.
    fn statuses(&self) -> Result<Vec<(String, Vec<MessageRow>)>, Error> {
        let since = now() - STATUS_LIFETIME;
        let me = self.account().map(|account| account.id);
        let rows = self
            .inner
            .store
            .write(|db| {
                db.forget_before(STATUS_CHAT, since)?;
                let mut rows = Vec::new();
                for row in db.messages_since(STATUS_CHAT, since)? {
                    if row.deleted {
                        continue;
                    }
                    let poster = match (row.from_me, &me) {
                        (true, Some(me)) => me.clone(),
                        (true, None) => continue,
                        (false, _) => view::person_key(db, &row.sender)?,
                    };
                    rows.push((poster, row));
                }
                Ok(rows)
            })
            .map_err(store_error)?;
        Ok(by_poster(rows))
    }

    /// A status update as a message.
    pub(crate) fn status_message(&self, row: &MessageRow) -> Result<Message, Error> {
        self.inner
            .store
            .read(|db| view::message(db, row, ChatKind::Dialog))
            .map_err(store_error)
    }

    /// Answers someone's status update in the dialog with them, quoting it.
    pub async fn reply_to_status(
        &self,
        poster: &str,
        status: &str,
        text: &str,
    ) -> Result<Message, Error> {
        let row = self.message_row(STATUS_CHAT, status)?;
        let key = self
            .inner
            .store
            .read(|db| view::person_key(db, &row.sender))
            .map_err(store_error)?;
        if key != poster {
            return Err(Error::NoMessage(status.to_owned()));
        }
        let quoted = codec::message_decode(&row.body).map_err(wa_error)?;
        let mut context = build_quote_context(status, &row.sender, &quoted);
        context.remote_jid = Some(STATUS_CHAT.to_owned());
        self.send(&key, wa::Message::text_with_context(text, context))
            .await
    }
}

impl Accounts {
    pub async fn find_people(&self, id: &str, query: &str) -> Result<Vec<core::Person>, String> {
        let live = self.live(id).await?;
        let found = live
            .whatsapp
            .find_people(query)
            .await
            .map_err(|error| error.to_string())?;
        Ok(found.iter().map(|someone| person(id, someone)).collect())
    }

    pub async fn person(&self, id: &str, user: &str) -> Result<core::Person, String> {
        let live = self.live(id).await?;
        let jid = ids::parse(user).ok_or("This is nobody on WhatsApp")?;
        let someone = live
            .whatsapp
            .someone_now(&jid)
            .await
            .map_err(|error| error.to_string())?;
        Ok(person(id, &someone))
    }

    pub async fn person_of_chat(
        &self,
        id: &str,
        chat_id: &str,
    ) -> Result<Option<core::Person>, String> {
        let chat = local(id, chat_id)?;
        let jid = ids::parse(chat).ok_or("This is nobody on WhatsApp")?;
        let live = self.live(id).await?;
        if ids::chat_kind(&jid, &live.whatsapp.inner.own().jids()) != Some(ChatKind::Dialog) {
            return Ok(None);
        }
        self.person(id, chat).await.map(Some)
    }

    /// Blocks or unblocks; WhatsApp has nothing else to do about someone
    /// from a linked device.
    pub async fn relate(
        &self,
        id: &str,
        user: &str,
        action: core::PersonAction,
    ) -> Result<core::Person, String> {
        let blocked = match action {
            core::PersonAction::Block => true,
            core::PersonAction::Unblock => false,
            _ => return Err("WhatsApp only blocks and unblocks here".into()),
        };
        let live = self.live(id).await?;
        let jid = ids::parse(user).ok_or("This is nobody on WhatsApp")?;
        live.whatsapp
            .set_blocked(&jid, blocked)
            .await
            .map_err(|error| error.to_string())?;
        self.person(id, user).await
    }

    /// The dialog with someone, as it will be once a message goes; nothing
    /// is sent.
    pub async fn person_chat(&self, id: &str, user: &str) -> Result<core::ChatPreview, String> {
        let live = self.live(id).await?;
        let contact = core::Contact {
            user: user.to_owned(),
            ..core::Contact::default()
        };
        let chat = live
            .whatsapp
            .contact_chat(&contact)
            .await
            .map_err(|error| error.to_string())?
            .ok_or("This is nobody on WhatsApp")?;
        Ok(crate::page::preview(id, &chat))
    }

    /// Which of the person's contacts are on WhatsApp: all their numbers in
    /// one query.
    pub async fn match_contacts(
        &self,
        id: &str,
        contacts: &[core::Contact],
    ) -> Result<Vec<core::ContactMatch>, String> {
        let live = self.live(id).await?;
        let mut asked: Vec<(String, String)> = Vec::new();
        for contact in contacts {
            for phone in &contact.phones {
                if let Some(digits) = number(phone) {
                    if !asked.iter().any(|(known, _)| *known == digits) {
                        asked.push((digits, phone.clone()));
                    }
                }
            }
        }
        let numbers: Vec<String> = asked.iter().map(|(digits, _)| digits.clone()).collect();
        let found = live
            .whatsapp
            .on_whatsapp(&numbers)
            .await
            .map_err(|error| error.to_string())?;
        let mut matches: Vec<core::ContactMatch> = Vec::new();
        for (digits, jid) in found {
            let Some((_, by)) = asked.iter().find(|(asked, _)| *asked == digits) else {
                continue;
            };
            let someone = live
                .whatsapp
                .someone(&jid)
                .map_err(|error| error.to_string())?;
            if !matches.iter().any(|known| known.person.user == someone.key) {
                matches.push(core::ContactMatch {
                    by: by.clone(),
                    person: person(id, &someone),
                });
            }
        }
        Ok(matches)
    }

    async fn photos(&self, id: &str, jid: &Jid) -> Result<core::PhotoPage, String> {
        let live = self.live(id).await?;
        let found = live
            .whatsapp
            .pictures_of(jid)
            .await
            .map_err(|error| error.to_string())?;
        Ok(core::PhotoPage {
            photos: found
                .into_iter()
                .filter_map(|(picture, file)| {
                    Some(core::Message {
                        id: picture,
                        media: Some(core::Media {
                            kind: core::MediaKind::Photo,
                            file_id: i32::try_from(file).ok()?,
                            thumb_file_id: None,
                            mini: None,
                            width: 0,
                            height: 0,
                            duration: 0,
                            name: String::new(),
                            mime: "image/jpeg".into(),
                            size: 0,
                            caption: String::new(),
                            secret: false,
                            spoiler: false,
                            destruct: None,
                            kept: false,
                            waveform: Vec::new(),
                            destroyed: false,
                            set_id: None,
                            listened: false,
                        }),
                        ..core::Message::default()
                    })
                })
                .collect(),
            next: None,
        })
    }

    /// Someone's picture: WhatsApp keeps only the current one.
    pub async fn profile_photos(
        &self,
        id: &str,
        user: &str,
        from: Option<&str>,
    ) -> Result<core::PhotoPage, String> {
        if from.is_some() {
            return Ok(core::PhotoPage::default());
        }
        let jid = ids::parse(user).ok_or("This is nobody on WhatsApp")?;
        self.photos(id, &jid).await
    }

    pub async fn chat_photos(
        &self,
        id: &str,
        chat_id: &str,
        from: Option<&str>,
    ) -> Result<core::PhotoPage, String> {
        if from.is_some() {
            return Ok(core::PhotoPage::default());
        }
        let jid = ids::parse(local(id, chat_id)?).ok_or("no such chat")?;
        self.photos(id, &jid).await
    }

    pub async fn story_authors(&self, id: &str) -> Result<Vec<core::StoryAuthor>, String> {
        let live = self.live(id).await?;
        let posters = live
            .whatsapp
            .statuses()
            .map_err(|error| error.to_string())?;
        let mut authors = Vec::with_capacity(posters.len());
        for (poster, rows) in posters {
            let Some(jid) = ids::parse(&poster) else {
                continue;
            };
            let someone = live
                .whatsapp
                .someone(&jid)
                .map_err(|error| error.to_string())?;
            let newest = rows.last().map_or(0, |row| row.ts);
            let seconds = |at: i64| i32::try_from(at).unwrap_or(i32::MAX);
            authors.push(core::StoryAuthor {
                person: person(id, &someone),
                count: i32::try_from(rows.len()).unwrap_or(i32::MAX),
                newest: seconds(newest),
                until: seconds(newest + STATUS_LIFETIME),
                seen: 0,
            });
        }
        Ok(authors)
    }

    pub async fn stories(&self, id: &str, user: &str) -> Result<Vec<core::Story>, String> {
        let live = self.live(id).await?;
        let posters = live
            .whatsapp
            .statuses()
            .map_err(|error| error.to_string())?;
        let Some((_, rows)) = posters.into_iter().find(|(poster, _)| poster == user) else {
            return Ok(Vec::new());
        };
        let mut stories = Vec::with_capacity(rows.len());
        for row in rows {
            stories.push(live.story(&row)?);
        }
        Ok(stories)
    }

    pub async fn reply_to_story(
        &self,
        id: &str,
        user: &str,
        story: &str,
        text: &str,
    ) -> Result<core::Message, String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("message is empty".into());
        }
        let live = self.live(id).await?;
        let sent = live
            .whatsapp
            .reply_to_status(user, story, text)
            .await
            .map_err(|error| error.to_string())?;
        live.message(&sent)
    }

    /// Deletes a chat here and on the account's other devices.
    pub async fn delete_chat(&self, id: &str, chat_id: &str) -> Result<(), String> {
        let live = self.live(id).await?;
        live.whatsapp
            .delete_chat(local(id, chat_id)?)
            .await
            .map_err(|error| error.to_string())
    }

    /// Mutes a chat for so many seconds, here and on the account's other
    /// devices.
    pub async fn mute_for(&self, id: &str, chat_id: &str, seconds: u32) -> Result<(), String> {
        let live = self.live(id).await?;
        live.whatsapp
            .mute_for(local(id, chat_id)?, seconds)
            .await
            .map_err(|error| error.to_string())
    }

    /// Empties a chat here and on the account's other devices.
    pub async fn clear_chat(&self, id: &str, chat_id: &str) -> Result<(), String> {
        let live = self.live(id).await?;
        live.whatsapp
            .clear_chat(local(id, chat_id)?)
            .await
            .map_err(|error| error.to_string())
    }

    /// Where a person's picture is on this device (`photo:` files).
    pub(crate) async fn picture_path(
        &self,
        id: &str,
        key: &str,
        size: &str,
    ) -> Result<String, String> {
        let live = self.live(id).await?;
        let path = live
            .whatsapp
            .download_picture(key, size, &self.dir(id).join(FILES))
            .await
            .map_err(|error| error.to_string())?;
        Ok(path.to_string_lossy().into_owned())
    }
}

/// Test hooks for the live check (`integration/networks/examples/people_live.rs`):
/// a text status only one person may see, taking it down, and the status
/// read receipts this process heard.
#[cfg(feature = "testing")]
pub(crate) static TEST_STATUS_READS: std::sync::Mutex<Vec<String>> =
    std::sync::Mutex::new(Vec::new());

#[cfg(feature = "testing")]
impl Accounts {
    /// Posts `text` as a status that only `to` (`<number>@s.whatsapp.net`)
    /// receives, and returns its message id.
    pub async fn post_test_status(&self, id: &str, text: &str, to: &str) -> Result<String, String> {
        let client = self.connected_client(id).await.ok_or("not connected")?;
        let to: Jid = to
            .parse()
            .map_err(|_| "not a WhatsApp address".to_owned())?;
        let sent = client
            .status()
            .send_text(
                text,
                0xFF1E_6E4F,
                wa::message::extended_text_message::FontType::SYSTEM,
                &[to],
                whatsapp_rust::StatusSendOptions::default(),
            )
            .await
            .map_err(|error| error.to_string())?;
        Ok(sent.message_id.as_str().to_owned())
    }

    /// Takes a status [`Accounts::post_test_status`] posted down.
    pub async fn revoke_test_status(
        &self,
        id: &str,
        message: &str,
        to: &str,
    ) -> Result<(), String> {
        let client = self.connected_client(id).await.ok_or("not connected")?;
        let to: Jid = to
            .parse()
            .map_err(|_| "not a WhatsApp address".to_owned())?;
        let message =
            whatsapp_rust::prelude::MessageId::new(message).map_err(|error| error.to_string())?;
        client
            .status()
            .revoke(message, &[to], whatsapp_rust::StatusSendOptions::default())
            .await
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    /// Sets the disappearing-messages timer of the chat with `to`
    /// (`<number>@s.whatsapp.net`), as its phone does; 0 turns it off.
    pub async fn set_test_timer(&self, id: &str, to: &str, seconds: u32) -> Result<(), String> {
        let client = self.connected_client(id).await.ok_or("not connected")?;
        let chat: Jid = to
            .parse()
            .map_err(|_| "not a WhatsApp address".to_owned())?;
        client
            .set_chat_disappearing_timer(chat, seconds)
            .await
            .map_err(|error| error.to_string())?;
        // WhatsApp does not send one's own change back.
        let live = self.live(id).await?;
        live.whatsapp
            .inner
            .store
            .write(|db| db.learn_chat_timer(to, seconds, view::now()))
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    /// The emoji `id` was told others gave its status.
    pub async fn test_status_reactions(
        &self,
        id: &str,
        status: &str,
    ) -> Result<Vec<String>, String> {
        let live = self.live(id).await?;
        let given = live
            .whatsapp
            .inner
            .store
            .read(|db| db.reactions(STATUS_CHAT, status))
            .map_err(|error| error.to_string())?;
        Ok(given
            .into_iter()
            .filter(|(who, _)| who != view::ME)
            .map(|(_, emoji)| emoji)
            .collect())
    }

    /// The status messages someone in this process was told were read
    /// (or played).
    pub fn test_status_reads(&self) -> Vec<String> {
        TEST_STATUS_READS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    #[test]
    fn numbers_and_names() {
        assert_eq!(number("+1 555 000-1111").as_deref(), Some("15550001111"));
        assert_eq!(number("Ann"), None);
        assert_eq!(number("12345"), None);
    }

    fn someone() -> Someone {
        Someone {
            key: "15550001111@s.whatsapp.net".into(),
            name: "Ann".into(),
            phone: "+15550001111".into(),
            ..Someone::default()
        }
    }

    #[test]
    fn someone_is_a_person_to_block() {
        let shown = person("a", &someone());
        assert_eq!(shown.user, "15550001111@s.whatsapp.net");
        assert_eq!(shown.phones, vec!["+15550001111".to_owned()]);
        assert_eq!(shown.link, "https://wa.me/15550001111");
        assert_eq!(shown.relation, core::Relation::None);
        assert_eq!(shown.actions, vec![core::PersonAction::Block]);
        assert_eq!(shown.chat_id, None);

        let contact = person(
            "a",
            &Someone {
                contact: true,
                chat: true,
                ..someone()
            },
        );
        assert_eq!(contact.relation, core::Relation::Friend);
        assert_eq!(
            contact.chat_id.as_deref(),
            Some("a:15550001111@s.whatsapp.net")
        );

        let blocked = person(
            "a",
            &Someone {
                blocked: true,
                ..someone()
            },
        );
        assert_eq!(blocked.relation, core::Relation::Blocked);
        assert_eq!(blocked.actions, vec![core::PersonAction::Unblock]);

        let me = person(
            "a",
            &Someone {
                me: true,
                ..someone()
            },
        );
        assert_eq!(me.relation, core::Relation::Me);
        assert!(me.actions.is_empty());
    }

    #[test]
    fn a_username_has_its_sign_and_maybe_a_key() {
        assert_eq!(username("@ann"), Some(("ann", None)));
        assert_eq!(username("@ann 1234"), Some(("ann", Some("1234"))));
        assert_eq!(username("ann"), None);
        assert_eq!(username("@ann lee"), None);
        assert_eq!(username("@"), None);
    }

    fn status(id: &str, sender: &str, ts: i64) -> MessageRow {
        MessageRow {
            chat: STATUS_CHAT.into(),
            id: id.into(),
            sender: sender.into(),
            from_me: false,
            ts,
            receipt: Receipt::None,
            edited_text: None,
            deleted: false,
            server_id: None,
            body: codec::message_to_vec(&wa::Message::text("Made-up status")),
        }
    }

    #[test]
    fn statuses_go_by_poster_newest_poster_first() {
        let rows = vec![
            ("ann".to_owned(), status("1", "ann", 10)),
            ("bob".to_owned(), status("2", "bob", 20)),
            ("ann".to_owned(), status("3", "ann", 30)),
        ];
        let posters = by_poster(rows);
        let order: Vec<(&str, Vec<&str>)> = posters
            .iter()
            .map(|(poster, rows)| {
                (
                    poster.as_str(),
                    rows.iter().map(|row| row.id.as_str()).collect(),
                )
            })
            .collect();
        assert_eq!(order, vec![("ann", vec!["1", "3"]), ("bob", vec!["2"])]);
    }

    #[test]
    fn a_status_is_kept_for_its_day_and_out_of_the_chat_list() {
        let store = Store::memory();
        let now = now();
        store
            .write(|db| {
                db.insert_message(&status(
                    "old",
                    "15550001111@s.whatsapp.net",
                    now - STATUS_LIFETIME - 5,
                ))?;
                db.insert_message(&status("new", "15550001111@s.whatsapp.net", now - 60))?;
                Ok(())
            })
            .unwrap();
        let kept = store
            .write(|db| {
                db.forget_before(STATUS_CHAT, now - STATUS_LIFETIME)?;
                db.messages_since(STATUS_CHAT, now - STATUS_LIFETIME)
            })
            .unwrap();
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].id, "new");
        assert!(store.read(|db| db.chats()).unwrap().is_empty());
    }
}
