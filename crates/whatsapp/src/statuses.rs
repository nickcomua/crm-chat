//! This account's own status updates: putting one up, who saw it, taking it
//! down; and a like on somebody's.
//!
//! What WhatsApp Web does (protocol facts as whatsapp-rust, MIT, implements
//! them):
//!
//! - A status is a message to `status@broadcast`. The server does not know
//!   who may see it: the client encrypts it for each person, so the list of
//!   people is made here, from the address book and the choice under Privacy,
//!   Status, on the phone. That choice comes with the app state; while it
//!   has not come, nothing is taken as "everyone": the person picks.
//! - Taking one down is a revoke, to the same people. They are kept beside
//!   the status, so only one put up from here can be taken down here.
//! - Who saw it comes as read receipts, kept as those of a message are.
//! - A like is a reaction with one emoji, [`LIKE`], for the poster alone. It
//!   tells the poster that this account saw the status, so it goes only at
//!   the person's tap.

use crm_chat_core as core;
use whatsapp_rust::prelude::{Jid, MessageId};
use whatsapp_rust::waproto::codec;
use whatsapp_rust::waproto::protobuf::MessageField;
use whatsapp_rust::waproto::whatsapp as wa;
use whatsapp_rust::{StatusPrivacySetting, StatusSendOptions};

use crate::page::{base64_decode, Accounts, Live};
use crate::people::{STATUS_CHAT, STATUS_LIFETIME};
use crate::session::store_error;
use crate::store::{Db, MessageRow};
use crate::{ids, view, wa_error, Error, Moving, Receipt, Showing, WhatsApp};

/// The one emoji WhatsApp puts on a status.
pub(crate) const LIKE: &str = "💚";
/// A written status's background, WhatsApp's own green (0xAARRGGBB).
const GREEN: u32 = 0xFF1E_6E4F;

/// The choices of [`core::StoryAudience`].
const CONTACTS: &str = "contacts";
const PHONE: &str = "phone";
const PICKED: &str = "picked";

/// The choice made on the phone.
#[derive(Debug, Clone, PartialEq, Eq)]
enum OnPhone {
    /// Not known here, or a list this device cannot read.
    Unknown,
    Contacts,
    Except(Vec<String>),
    Only(Vec<String>),
}

impl OnPhone {
    fn of(action: Option<&wa::sync_action_value::StatusPrivacyAction>) -> Self {
        use wa::sync_action_value::status_privacy_action::StatusDistributionMode as Mode;
        let Some(action) = action else {
            return Self::Unknown;
        };
        let listed = action.user_jid.clone();
        match action.mode.as_ref().and_then(|mode| mode.as_known()) {
            Some(Mode::CONTACTS) => Self::Contacts,
            Some(Mode::DENY_LIST) if listed.is_empty() => Self::Contacts,
            Some(Mode::DENY_LIST) => Self::Except(listed),
            Some(Mode::ALLOW_LIST) if !listed.is_empty() => Self::Only(listed),
            _ => Self::Unknown,
        }
    }
}

/// "1 person", "3 people".
fn people(count: usize) -> String {
    match count {
        1 => "1 person".into(),
        more => format!("{more} people"),
    }
}

fn audience(phone: &OnPhone, contacts: Vec<core::Sender>) -> core::StoryAudience {
    let choice = |id: &str, label: String, picks: bool| core::AudienceChoice {
        id: id.into(),
        label,
        picks,
    };
    let mut choices = vec![choice(CONTACTS, "All my contacts".into(), false)];
    let chosen = match phone {
        OnPhone::Unknown => "",
        OnPhone::Contacts => CONTACTS,
        OnPhone::Except(listed) => {
            let label = format!(
                "My contacts except {}, as set on the phone",
                people(listed.len())
            );
            choices.push(choice(PHONE, label, false));
            PHONE
        }
        OnPhone::Only(listed) => {
            let label = format!("Only {}, as set on the phone", people(listed.len()));
            choices.push(choice(PHONE, label, false));
            PHONE
        }
    };
    choices.push(choice(PICKED, "Only the people I pick".into(), true));
    core::StoryAudience {
        choices,
        chosen: chosen.into(),
        people: contacts,
    }
}

/// Who gets a status, and what its stanza says of the choice.
fn recipients(
    choice: &str,
    picked: &[String],
    phone: &OnPhone,
    contacts: &[core::Sender],
    blocked: &[String],
) -> Result<(StatusPrivacySetting, Vec<String>), Error> {
    let all = |except: &[String]| -> Vec<String> {
        contacts
            .iter()
            .map(|person| person.id.clone())
            .filter(|id| !except.contains(id) && !blocked.contains(id))
            .collect()
    };
    let (setting, people) = match (choice, phone) {
        (CONTACTS, _) => (StatusPrivacySetting::Contacts, all(&[])),
        (PHONE, OnPhone::Except(listed)) => (StatusPrivacySetting::DenyList, all(listed)),
        (PHONE, OnPhone::Only(listed)) => (StatusPrivacySetting::AllowList, listed.clone()),
        (PICKED, _) => (StatusPrivacySetting::AllowList, picked.to_vec()),
        _ => return Err(Error::Unsupported("Choose who sees the status".into())),
    };
    if people.is_empty() {
        return Err(Error::Unsupported(
            "Nobody would see this status: choose who does".into(),
        ));
    }
    Ok((setting, people))
}

/// A status of words alone.
fn written(text: &str) -> wa::Message {
    let mut words = wa::message::ExtendedTextMessage::default();
    words.text = Some(text.to_owned());
    words.background_argb = Some(GREEN);
    words.font = Some(wa::message::extended_text_message::FontType::SYSTEM);
    let mut message = wa::Message::default();
    message.extended_text_message = MessageField::some(words);
    message
}

/// A like on `status` of `poster`'s; not `liked` takes it back.
fn like(status: &str, poster: &str, liked: bool, at: i64) -> wa::Message {
    let mut key = wa::MessageKey::default();
    key.remote_jid = Some(STATUS_CHAT.into());
    key.from_me = Some(false);
    key.id = Some(status.to_owned());
    key.participant = Some(poster.to_owned());
    let mut reaction = wa::message::ReactionMessage::default();
    reaction.key = MessageField::some(key);
    reaction.text = Some(if liked { LIKE } else { "" }.into());
    reaction.sender_timestamp_ms = Some(at * 1000);
    let mut message = wa::Message::default();
    message.reaction_message = MessageField::some(reaction);
    message
}

/// Where the people a status went to are kept.
fn sent_to(status: &str) -> String {
    format!("status-to:{status}")
}

fn addresses(people: &[String]) -> Vec<Jid> {
    people
        .iter()
        .filter_map(|id| ids::parse(id))
        .filter(|jid| jid.is_pn() || jid.is_lid())
        .collect()
}

/// A status's photo or video on this device.
pub(crate) struct Picture<'a> {
    pub path: &'a std::path::Path,
    pub showing: Showing<'a>,
    pub video: bool,
}

impl WhatsApp {
    async fn on_phone(&self) -> Result<OnPhone, Error> {
        let client = self.ready_client().await?;
        let mut phone = OnPhone::of(client.status().audience().as_deref());
        if let OnPhone::Except(listed) | OnPhone::Only(listed) = &mut phone {
            self.inner
                .store
                .read(|db| {
                    for id in listed.iter_mut() {
                        *id = view::person_key(db, id)?;
                    }
                    Ok(())
                })
                .map_err(store_error)?;
        }
        Ok(phone)
    }

    /// The address book, without this account itself.
    fn status_people(&self) -> Result<Vec<core::Sender>, Error> {
        let me = self.account().map(|account| account.id);
        Ok(self
            .contacts()?
            .into_iter()
            .filter(|contact| Some(&contact.user) != me.as_ref())
            .map(|contact| core::Sender {
                id: contact.user,
                name: contact.name,
            })
            .collect())
    }

    pub(crate) async fn status_audience(&self) -> Result<core::StoryAudience, Error> {
        Ok(audience(&self.on_phone().await?, self.status_people()?))
    }

    /// Puts a status up: a picture with words under it, or words alone.
    pub(crate) async fn post_status(
        &self,
        text: &str,
        picture: Option<Picture<'_>>,
        choice: &str,
        picked: &[String],
    ) -> Result<MessageRow, Error> {
        if text.is_empty() && picture.is_none() {
            return Err(Error::Unsupported("The status is empty".into()));
        }
        self.inner.may_write(STATUS_CHAT)?;
        // Before anything is uploaded: who it is for.
        let blocked: Vec<String> = match choice {
            PICKED => Vec::new(),
            _ => {
                let blocked = self.blocked().await?;
                blocked.into_iter().map(|person| person.user).collect()
            }
        };
        let (setting, people) = recipients(
            choice,
            picked,
            &self.on_phone().await?,
            &self.status_people()?,
            &blocked,
        )?;
        let client = self.ready_client().await?;
        let (id, message) = match picture {
            None => (client.generate_message_id(), written(text)),
            Some(picture) => {
                let made = if picture.video {
                    self.video(STATUS_CHAT, picture.path, &picture.showing, Moving::Video)
                        .await
                } else {
                    self.photo(STATUS_CHAT, picture.path, &picture.showing)
                        .await
                };
                made.map_err(|error| match error {
                    Error::Unsupported(_) => Error::Unsupported(
                        "A status takes a JPEG or PNG photo, or an MP4 video".into(),
                    ),
                    other => other,
                })?
            }
        };
        let options = StatusSendOptions::default()
            .with_privacy(setting)
            .with_message_id(id);
        let sent = client
            .status()
            .send_raw(message, &addresses(&people), options)
            .await
            .map_err(wa_error)?;
        let ack = self.taken(&client, sent.message_id.as_str()).await?;
        let row = MessageRow {
            chat: STATUS_CHAT.to_owned(),
            id: sent.message_id.as_str().to_owned(),
            sender: String::new(),
            from_me: true,
            ts: ack.and_then(|ack| ack.at).unwrap_or_else(view::now),
            receipt: Receipt::Sent,
            edited_text: None,
            deleted: false,
            server_id: None,
            body: codec::message_to_vec(&sent.message),
        };
        self.inner
            .store
            .write(|db| {
                db.insert_message(&row)?;
                db.set_meta(&sent_to(&row.id), &people.join(" "))
            })
            .map_err(store_error)?;
        Ok(row)
    }

    fn status_went_to(&self, status: &str) -> Result<Vec<String>, Error> {
        let kept = self
            .inner
            .store
            .read(|db| db.meta(&sent_to(status)))
            .map_err(store_error)?;
        Ok(kept
            .unwrap_or_default()
            .split_whitespace()
            .map(str::to_owned)
            .collect())
    }

    /// Takes a status of this account's down, for everyone it went to.
    pub(crate) async fn delete_status(&self, status: &str) -> Result<(), Error> {
        let row = self.message_row(STATUS_CHAT, status)?;
        let people = self.status_went_to(status)?;
        if !row.from_me || people.is_empty() {
            return Err(Error::Unsupported(
                "This status was put up on another device: delete it there".into(),
            ));
        }
        let client = self.ready_client().await?;
        let sent = client
            .status()
            .revoke(
                MessageId::new(status).map_err(wa_error)?,
                &addresses(&people),
                StatusSendOptions::default(),
            )
            .await
            .map_err(wa_error)?;
        self.taken(&client, sent.stanza_id().as_str()).await?;
        self.inner
            .store
            .write(|db| db.mark_deleted(STATUS_CHAT, &[status.to_owned()]))
            .map_err(store_error)?;
        Ok(())
    }

    /// Likes a status of `poster`'s, or takes the like back.
    pub(crate) async fn like_status(
        &self,
        poster: &str,
        status: &str,
        liked: bool,
    ) -> Result<(), Error> {
        self.inner.may_send(Some(poster))?;
        let row = self.message_row(STATUS_CHAT, status)?;
        let key = self
            .inner
            .store
            .read(|db| view::person_key(db, &row.sender))
            .map_err(store_error)?;
        let person = ids::parse(&row.sender).filter(|_| !row.from_me && key == poster);
        let person = person.ok_or_else(|| Error::NoMessage(status.to_owned()))?;
        let client = self.ready_client().await?;
        let sent = client
            .status()
            .send_raw(
                like(status, &row.sender, liked, view::now()),
                &[person],
                StatusSendOptions::default(),
            )
            .await
            .map_err(wa_error)?;
        self.taken(&client, sent.stanza_id().as_str()).await?;
        let emoji = if liked { LIKE } else { "" };
        self.inner
            .store
            .write(|db| db.set_reaction(STATUS_CHAT, status, view::ME, emoji, view::now()))
            .map_err(store_error)?;
        Ok(())
    }
}

/// Who saw a status of this account's, and who liked it: someone who tells
/// nobody what they read may like one all the same.
fn viewers(db: &Db<'_>, status: &str) -> rusqlite::Result<Vec<core::PersonAt>> {
    let mut seen = db.readers(STATUS_CHAT, status)?;
    let likes = db.reactions(STATUS_CHAT, status)?;
    for (who, _) in &likes {
        if who != view::ME && !seen.iter().any(|(id, _)| id == who) {
            seen.push((who.clone(), 0));
        }
    }
    seen.into_iter()
        .map(|(id, at)| {
            let like = likes.iter().find(|(who, _)| *who == id);
            Ok(core::PersonAt {
                reaction: like.map(|(_, emoji)| emoji.clone()).unwrap_or_default(),
                who: core::Sender {
                    name: view::person_name(db, &id)?,
                    id,
                },
                at: i32::try_from(at).unwrap_or(i32::MAX),
            })
        })
        .collect()
}

impl Live {
    /// A status as the page shows a story.
    pub(crate) fn story(&self, row: &MessageRow) -> Result<core::Story, String> {
        let message = self
            .whatsapp
            .status_message(row)
            .map_err(|error| error.to_string())?;
        let mut message = self.message(&message)?;
        message.outgoing = row.from_me;
        let can_delete = row.from_me
            && !self
                .whatsapp
                .status_went_to(&row.id)
                .map_err(|error| error.to_string())?
                .is_empty();
        Ok(core::Story {
            message,
            until: i32::try_from(row.ts + STATUS_LIFETIME).unwrap_or(i32::MAX),
            can_reply: !row.from_me,
            can_react: !row.from_me,
            reactions: vec![LIKE.into()],
            can_delete,
            link: String::new(),
        })
    }
}

impl Accounts {
    pub async fn story_audience(&self, id: &str) -> Result<core::StoryAudience, String> {
        let live = self.live(id).await?;
        let audience = live.whatsapp.status_audience().await;
        audience.map_err(|error| error.to_string())
    }

    pub async fn post_story(&self, id: &str, new: core::NewStory) -> Result<core::Story, String> {
        let live = self.live(id).await?;
        let text = new.text.trim();
        let Some(upload) = &new.upload else {
            let row = live
                .whatsapp
                .post_status(text, None, &new.audience, &new.people)
                .await
                .map_err(|error| error.to_string())?;
            return live.story(&row);
        };
        let video = match upload.kind {
            core::MediaKind::Photo => false,
            core::MediaKind::Video | core::MediaKind::Animation => true,
            _ => return Err("A status takes a photo or a video".into()),
        };
        let staged = self.staging(id);
        let result = async {
            let path = self.stage(id, upload, &staged).await?;
            let known = |number: i32| u32::try_from(number).unwrap_or(0);
            let still = upload.thumbnail.as_ref();
            let picture = Picture {
                path: &path,
                showing: Showing {
                    caption: text,
                    still: still.and_then(|still| base64_decode(&still.data)),
                    width: known(upload.width),
                    height: known(upload.height),
                    seconds: known(upload.duration),
                    ..Showing::default()
                },
                video,
            };
            let row = live
                .whatsapp
                .post_status(text, Some(picture), &new.audience, &new.people)
                .await
                .map_err(|error| error.to_string())?;
            live.story(&row)
        }
        .await;
        self.unstage(id, upload, &staged, result.is_err()).await;
        result
    }

    pub async fn delete_story(&self, id: &str, story: &str) -> Result<(), String> {
        let live = self.live(id).await?;
        let deleted = live.whatsapp.delete_status(story).await;
        deleted.map_err(|error| error.to_string())
    }

    pub async fn story_viewers(&self, id: &str, story: &str) -> Result<core::ReadBy, String> {
        let live = self.live(id).await?;
        let whatsapp = &live.whatsapp;
        whatsapp
            .message_row(STATUS_CHAT, story)
            .map_err(|error| error.to_string())?;
        let people = whatsapp.inner.store.read(|db| viewers(db, story));
        Ok(core::ReadBy {
            people: people.map_err(|error| error.to_string())?,
            refusal: String::new(),
        })
    }

    pub async fn like_story(
        &self,
        id: &str,
        user: &str,
        story: &str,
        emoji: &str,
    ) -> Result<(), String> {
        if !emoji.is_empty() && emoji != LIKE {
            return Err(format!("WhatsApp takes only {LIKE} on a status"));
        }
        let live = self.live(id).await?;
        let liked = live
            .whatsapp
            .like_status(user, story, !emoji.is_empty())
            .await;
        liked.map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;
    use crate::ChatKind;
    use wa::sync_action_value::status_privacy_action::StatusDistributionMode as Mode;

    const ANN: &str = "15550000001@s.whatsapp.net";
    const BEN: &str = "15550000002@s.whatsapp.net";
    const CAT: &str = "15550000003@s.whatsapp.net";

    fn book() -> Vec<core::Sender> {
        [(ANN, "Ann"), (BEN, "Ben"), (CAT, "Cat")]
            .into_iter()
            .map(|(id, name)| core::Sender {
                id: id.into(),
                name: name.into(),
            })
            .collect()
    }

    fn action(mode: Mode, listed: &[&str]) -> wa::sync_action_value::StatusPrivacyAction {
        let mut action = wa::sync_action_value::StatusPrivacyAction::default();
        action.mode = Some(mode.into());
        action.user_jid = listed.iter().map(|&id| id.to_owned()).collect();
        action
    }

    #[test]
    fn an_unknown_choice_is_never_everyone() {
        for phone in [
            OnPhone::of(None),
            OnPhone::of(Some(&Default::default())),
            OnPhone::of(Some(&action(Mode::ALLOW_LIST, &[]))),
            OnPhone::of(Some(&action(Mode::CLOSE_FRIENDS, &[]))),
            OnPhone::of(Some(&action(Mode::CUSTOM_LIST, &[]))),
        ] {
            assert_eq!(phone, OnPhone::Unknown);
            let shown = audience(&phone, book());
            assert_eq!(shown.chosen, "");
            let ids: Vec<&str> = shown.choices.iter().map(|one| one.id.as_str()).collect();
            assert_eq!(ids, [CONTACTS, PICKED]);
            assert!(recipients("", &[], &phone, &book(), &[]).is_err());
            assert!(recipients(PHONE, &[], &phone, &book(), &[]).is_err());
        }
    }

    #[test]
    fn a_status_goes_to_whom_the_choice_names() {
        let to = |choice: &str, picked: &[String], phone: &OnPhone, blocked: &[String]| {
            recipients(choice, picked, phone, &book(), blocked)
        };
        let except = OnPhone::of(Some(&action(Mode::DENY_LIST, &[BEN])));
        assert_eq!(
            to(PHONE, &[], &except, &[]),
            Ok((
                StatusPrivacySetting::DenyList,
                vec![ANN.to_owned(), CAT.to_owned()]
            ))
        );
        assert_eq!(audience(&except, book()).chosen, PHONE);
        let only = OnPhone::of(Some(&action(Mode::ALLOW_LIST, &[CAT])));
        assert_eq!(
            to(PHONE, &[], &only, &[]),
            Ok((StatusPrivacySetting::AllowList, vec![CAT.to_owned()]))
        );
        let everyone = OnPhone::of(Some(&action(Mode::CONTACTS, &[])));
        assert_eq!(
            to(CONTACTS, &[], &everyone, &[ANN.to_owned()]),
            Ok((
                StatusPrivacySetting::Contacts,
                vec![BEN.to_owned(), CAT.to_owned()]
            ))
        );
        assert_eq!(
            to(PICKED, &[BEN.to_owned()], &everyone, &[]),
            Ok((StatusPrivacySetting::AllowList, vec![BEN.to_owned()]))
        );
        assert!(to(PICKED, &[], &everyone, &[]).is_err());
    }

    #[test]
    fn a_like_names_the_status_and_its_poster() {
        let message = like("STATUS", ANN, true, 5);
        let reaction = message.reaction_message.as_option().unwrap();
        assert_eq!(reaction.text.as_deref(), Some(LIKE));
        assert_eq!(reaction.sender_timestamp_ms, Some(5_000));
        let key = reaction.key.as_option().unwrap();
        assert_eq!(key.remote_jid.as_deref(), Some(STATUS_CHAT));
        assert_eq!(key.participant.as_deref(), Some(ANN));
        assert_eq!(key.id.as_deref(), Some("STATUS"));
        let back = like("STATUS", ANN, false, 5);
        let reaction = back.reaction_message.as_option().unwrap();
        assert_eq!(reaction.text.as_deref(), Some(""));
    }

    #[test]
    fn a_like_shows_on_the_status_and_among_its_viewers() {
        const BEN: &str = "15550002222@s.whatsapp.net";
        Store::memory()
            .write(|db| {
                db.insert_message(&MessageRow {
                    chat: STATUS_CHAT.into(),
                    id: "ONE".into(),
                    sender: String::new(),
                    from_me: true,
                    ts: 10,
                    receipt: Receipt::Sent,
                    edited_text: None,
                    deleted: false,
                    server_id: None,
                    body: codec::message_to_vec(&written("Hello")),
                })?;
                db.read_by(STATUS_CHAT, &["ONE".to_owned()], ANN, 11)?;
                // Ben liked it and tells nobody what they read.
                db.set_reaction(STATUS_CHAT, "ONE", BEN, LIKE, 12)?;
                let seen = viewers(db, "ONE")?;
                let seen: Vec<(&str, &str)> = seen
                    .iter()
                    .map(|one| (one.who.id.as_str(), one.reaction.as_str()))
                    .collect();
                assert_eq!(seen, [(ANN, ""), (BEN, LIKE)]);
                // This account's own like, kept with the status.
                let own = |db: &Db<'_>| -> rusqlite::Result<Vec<String>> {
                    let row = db.message(STATUS_CHAT, "ONE")?.unwrap();
                    let shown = view::message(db, &row, ChatKind::Dialog)?;
                    let chosen = shown.reactions.into_iter().filter(|r| r.chosen);
                    Ok(chosen.map(|r| r.emoji).collect())
                };
                assert!(own(db)?.is_empty());
                db.set_reaction(STATUS_CHAT, "ONE", view::ME, LIKE, 13)?;
                assert_eq!(own(db)?, [LIKE]);
                db.set_reaction(STATUS_CHAT, "ONE", view::ME, "", 14)?;
                assert!(own(db)?.is_empty());
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn a_status_that_ended_takes_its_viewers_and_people_along() {
        Store::memory()
            .write(|db| {
                for (id, ts) in [("OLD", 10), ("NEW", 100)] {
                    db.insert_message(&MessageRow {
                        chat: STATUS_CHAT.into(),
                        id: id.into(),
                        sender: String::new(),
                        from_me: true,
                        ts,
                        receipt: Receipt::Sent,
                        edited_text: None,
                        deleted: false,
                        server_id: None,
                        body: codec::message_to_vec(&written("Hello")),
                    })?;
                    db.set_meta(&sent_to(id), ANN)?;
                    db.read_by(STATUS_CHAT, &[id.to_owned()], ANN, ts + 1)?;
                }
                db.forget_before(STATUS_CHAT, 50)?;
                assert!(db.readers(STATUS_CHAT, "OLD")?.is_empty());
                assert_eq!(db.meta(&sent_to("OLD"))?, None);
                assert_eq!(db.readers(STATUS_CHAT, "NEW")?.len(), 1);
                assert_eq!(db.meta(&sent_to("NEW"))?.as_deref(), Some(ANN));
                let shown = view::message(
                    db,
                    &db.message(STATUS_CHAT, "NEW")?.unwrap(),
                    ChatKind::Dialog,
                )?;
                assert_eq!(shown.text, "Hello");
                Ok(())
            })
            .unwrap();
    }
}
