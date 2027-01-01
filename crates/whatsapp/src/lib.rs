//! WhatsApp accounts: a linked device on the multi-device protocol, mapped into the page model in `crm-chat-core`.
//!
//! Design: `docs/plans/networks.md`.
//!
//! The protocol is `whatsapp-rust` (Noise socket, Signal sessions, app
//! state, history sync, media crypto). This crate is the account as the
//! page sees it: [`WhatsApp::open`] starts a linked device on a session in
//! a directory the caller gives, [`Update`]s stream in, and the chats and
//! messages it has seen are kept in that directory (`messages.db`), since
//! WhatsApp's servers keep no history for a linked device.
//!
//! The directory holds `session.db` (whatsapp-rust's keys and device),
//! `messages.db` (this crate's chats and messages) and, while linking,
//! `qr.png`. Both databases are SQLite, compiled in.

// whatsapp-rust's app-state futures (muting) nest deeper than the default
// limit lets the compiler prove them `Send`.
#![recursion_limit = "256"]

mod albums;
mod bio;
mod buttons;
mod cards;
mod channels;
mod communities;
mod content;
mod details;
mod events;
mod history;
mod ids;
mod limits;
mod lists;
mod live;
mod mentions;
pub mod model;
pub mod network;
mod ogg;
mod outbox;
mod own_photos;
mod packs;
pub mod page;
pub mod people;
mod pictures;
mod pins;
mod places;
mod polls;
mod presence;
mod privacy;
mod progress;
mod push;
pub mod qr;
mod quick;
mod renewal;
mod rooms;
mod search;
mod service;
mod session;
mod shop;
mod stars;
mod statuses;
mod stickers;
mod store;
mod timers;
mod transport;
mod view;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use tokio::sync::mpsc;
use whatsapp_rust::download::DownloadLimits;
use whatsapp_rust::media::{self, AudioOptions, DocumentOptions, ImageOptions, VideoOptions};
use whatsapp_rust::prelude::{Jid, MessageId, MessageRef};
use whatsapp_rust::proto_helpers::{build_quote_context, MessageBuilderExt, MessageExt};
use whatsapp_rust::wacore::download::{Downloadable, MediaType};
use whatsapp_rust::waproto::codec;
use whatsapp_rust::waproto::whatsapp as wa;
use whatsapp_rust::{GroupCreateOptions, GroupParticipantOptions};

pub use albums::{Moving, Showing};
pub use model::*;

use progress::Counting;
use session::{store_error, Inner};
use store::MessageRow;

/// What went wrong.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// No account is linked, or the client is closed.
    #[error("not logged in")]
    NotLoggedIn,
    /// WhatsApp ended the login ([`Connection::LoggedOut`]).
    #[error("WhatsApp logged this account out. Log in again under Accounts.")]
    LoggedOut,
    #[error("no such chat: {0}")]
    NoChat(String),
    #[error("no such message: {0}")]
    NoMessage(String),
    /// The message carries no media to download.
    #[error("the message has no media")]
    NoMedia,
    /// The request does not fit WhatsApp (a voice message that is not Ogg
    /// Opus, a photo that is not JPEG or PNG…).
    #[error("{0}")]
    Unsupported(String),
    #[error("store: {0}")]
    Store(String),
    #[error("io: {0}")]
    Io(String),
    /// WhatsApp restricted the account for a while (`limits`): not sent.
    #[error("{0}")]
    Restricted(String),
    /// WhatsApp or the protocol library refused or failed.
    #[error("whatsapp: {0}")]
    WhatsApp(String),
}

/// Makes the folder `dir` of an account, whose own folder must be there: a
/// download that ends after the account was removed does not bring it back.
pub(crate) fn make_folder(dir: &std::path::Path) -> Result<(), Error> {
    let account = dir.parent().unwrap_or(dir);
    crm_chat_network::whole::make_inside(account, dir).map_err(|error| io_error(dir, error))
}

fn io_error(path: &Path, error: std::io::Error) -> Error {
    Error::Io(format!("{}: {error}", path.display()))
}

fn wa_error(error: impl std::fmt::Display) -> Error {
    Error::WhatsApp(error.to_string())
}

/// How to log in when the directory holds no linked session.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    /// The account's phone number (digits, country code first) to link with
    /// an 8-character code typed on the phone, alongside the QR code.
    pub pair_phone: Option<String>,
}

/// One WhatsApp account, linked as a companion device.
#[derive(Clone)]
pub struct WhatsApp {
    inner: Arc<Inner>,
}

/// Most messages [`WhatsApp::load_older`] asks the phone for at once
/// (WhatsApp Web asks for 50).
pub const OLDER_PAGE: u32 = 50;

/// How long a request waits for a session still connecting.
pub(crate) const SESSION_WAIT: std::time::Duration = std::time::Duration::from_secs(15);
/// How long a send waits for the server to take the message (its ack),
/// which is what its single tick means. Past it the message is kept as
/// sent: whatsapp-rust has handed it to the socket.
pub(crate) const ACK_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

impl WhatsApp {
    /// Opens the account in `dir` and connects. A linked session connects
    /// and catches up; otherwise [`Update::Login`] steps follow (QR codes,
    /// and a pairing code when [`Options::pair_phone`] is set). Updates
    /// arrive on the returned receiver until [`WhatsApp::close`].
    pub async fn open(
        dir: impl Into<PathBuf>,
        options: Options,
    ) -> Result<(Self, mpsc::UnboundedReceiver<Update>), Error> {
        let (updates, receiver) = mpsc::unbounded_channel();
        let inner = Arc::new(Inner::new(dir.into(), options, updates)?);
        inner.start().await?;
        Ok((Self { inner }, receiver))
    }

    /// The client, once its session is up: a request made while it is
    /// still connecting (just opened, or dialling again after a drop) waits
    /// up to [`SESSION_WAIT`] for it rather than failing at once. Past
    /// that, the request goes and fails as it would.
    async fn ready_client(&self) -> Result<Arc<whatsapp_rust::prelude::Client>, Error> {
        let client = self.inner.client()?;
        if !client.is_logged_in() {
            let _ = client.wait_for_session_ready(SESSION_WAIT).await;
        }
        Ok(client)
    }

    /// What the person has to know about the account now: a restriction and
    /// its end, or a phone away for long. Empty for nothing.
    pub fn notice(&self) -> String {
        self.inner.limits.notice()
    }

    /// The linked account, once known.
    pub fn account(&self) -> Option<Account> {
        self.inner.own().account()
    }

    /// Whether WhatsApp ended the login: the chats stay, nothing connects.
    pub fn logged_out(&self) -> bool {
        self.inner.logged_out()
    }

    /// New QR codes after they ran out ([`LoginStep::QrExpired`]):
    /// reconnects, as WhatsApp Web's "Click to reload the QR code" does.
    pub async fn login_again(&self) -> Result<(), Error> {
        self.inner.stop().await;
        self.inner.start().await
    }

    /// Forgets a session WhatsApp logged out ([`Connection::LoggedOut`]) and
    /// starts linking again.
    pub async fn relink(&self) -> Result<(), Error> {
        self.inner.stop().await;
        self.inner.forget_session()?;
        self.inner.start().await
    }

    /// Unlinks this device from the phone. The chats kept here stay until
    /// another account is linked in this directory.
    pub async fn logout(&self) -> Result<(), Error> {
        self.inner.logout().await
    }

    /// Disconnects; the session stays for the next [`WhatsApp::open`].
    pub async fn close(&self) {
        self.inner.stop().await;
    }

    /// Every chat kept here: pinned first, then by last activity.
    pub fn chats(&self) -> Result<Vec<Chat>, Error> {
        self.inner
            .store
            .read(|db| db.chats()?.iter().map(|row| view::chat(db, row)).collect())
            .map_err(store_error)
    }

    /// The chat with oneself ("Message yourself"), made if it is not here
    /// yet.
    pub fn saved_chat(&self) -> Result<Chat, Error> {
        let account = self.account().ok_or(Error::NotLoggedIn)?;
        self.inner
            .store
            .write(|db| {
                let (row, _) = db.ensure_chat(&account.id, ChatKind::Saved)?;
                view::chat(db, &row)
            })
            .map_err(store_error)
    }

    /// Makes a group titled `title` of this account and `members` (their
    /// JIDs, `<number>@s.whatsapp.net`); the account is its admin. Kept
    /// and listed at once, as WhatsApp's own notice of it may come late.
    pub async fn create_group(&self, title: &str, members: &[String]) -> Result<Chat, Error> {
        self.inner.may_send(None)?;
        let client = self.ready_client().await?;
        let mut participants = Vec::new();
        for member in members {
            participants.push(GroupParticipantOptions::new(parse_chat(member)?));
        }
        let mut options = GroupCreateOptions::new(title);
        options.participants = participants;
        // As WhatsApp's own apps do; a group without one is better than none.
        let timer = self.inner.own_default(&client).await.unwrap_or(0);
        options.ephemeral_expiration = Some(timer).filter(|timer| *timer > 0);
        let made = client
            .groups()
            .create_group(options)
            .await
            .map_err(|error| Error::WhatsApp(error.to_string()))?;
        let id = ids::bare(&made.metadata.id).to_string();
        let chat = self
            .inner
            .store
            .write(|db| {
                let (mut row, _) = db.ensure_chat(&id, ChatKind::Group)?;
                row.title = made
                    .metadata
                    .subject
                    .clone()
                    .filter(|subject| !subject.is_empty())
                    .unwrap_or_else(|| title.to_owned());
                row.last_ts = row.last_ts.max(view::now());
                db.put_chat(&row)?;
                db.found_chat_timer(&id, timer, 0)?;
                view::chat(db, &row)
            })
            .map_err(store_error)?;
        self.inner.emit(Update::Chat { chat: chat.clone() });
        Ok(chat)
    }

    /// Leaves a group; its chat goes from here.
    pub async fn leave_group(&self, chat_id: &str) -> Result<(), Error> {
        if channels::is(chat_id) {
            return self.unfollow(chat_id).await;
        }
        let client = self.ready_client().await?;
        let jid = self.group_jid(chat_id)?;
        client
            .groups()
            .leave(jid)
            .await
            .map_err(|error| Error::WhatsApp(error.to_string()))?;
        self.forget_chat(chat_id)
    }

    /// Takes a group down as far as WhatsApp allows, which has no deleting
    /// a group: its admin removes every other member, then leaves it. A
    /// channel of one's own is deleted.
    pub async fn delete_group(&self, chat_id: &str) -> Result<(), Error> {
        if channels::is(chat_id) {
            return self.delete_channel(chat_id).await;
        }
        let client = self.ready_client().await?;
        let jid = self.group_jid(chat_id)?;
        let metadata = client
            .groups()
            .fetch_metadata(&jid)
            .await
            .map_err(|error| Error::WhatsApp(error.to_string()))?;
        let own = self.inner.own();
        let mine: Vec<Jid> = own.jids().into_iter().map(ids::bare).collect();
        let others: Vec<Jid> = metadata
            .participants
            .iter()
            .map(|p| p.jid.clone())
            .filter(|jid| !mine.contains(&ids::bare(jid)))
            .collect();
        if !others.is_empty() {
            let removed = client
                .groups()
                .remove_participants(jid.clone(), &others)
                .await
                .map_err(|error| Error::WhatsApp(error.to_string()))?;
            if let Some(failed) = removed.iter().find(|change| !change.is_ok()) {
                return Err(Error::WhatsApp(format!(
                    "{} was not removed from the group: {}",
                    failed.jid,
                    failed.error.as_deref().unwrap_or("refused")
                )));
            }
        }
        client
            .groups()
            .leave(jid)
            .await
            .map_err(|error| Error::WhatsApp(error.to_string()))?;
        self.forget_chat(chat_id)
    }

    fn group_jid(&self, chat_id: &str) -> Result<Jid, Error> {
        let jid = parse_chat(chat_id)?;
        let own = self.inner.own();
        match ids::chat_kind(&jid, &own.jids()) {
            Some(ChatKind::Group) => Ok(jid),
            _ => Err(Error::WhatsApp(format!("{chat_id} is not a group"))),
        }
    }

    /// Drops a chat this device no longer has.
    fn forget_chat(&self, chat_id: &str) -> Result<(), Error> {
        self.inner
            .store
            .write(|db| db.delete_chat(chat_id))
            .map_err(store_error)?;
        self.inner.emit(Update::ChatRemoved {
            chat_id: chat_id.to_owned(),
        });
        Ok(())
    }

    pub fn chat(&self, chat_id: &str) -> Result<Chat, Error> {
        self.inner
            .store
            .read(|db| {
                db.chat(chat_id)?
                    .map(|row| view::chat(db, &row))
                    .transpose()
            })
            .map_err(store_error)?
            .ok_or_else(|| Error::NoChat(chat_id.to_owned()))
    }

    /// Up to `limit` messages of a chat older than `before` (or the newest
    /// ones), newest first. Only what this client has: when the page runs
    /// out, [`WhatsApp::load_older`] asks for more.
    pub fn history(
        &self,
        chat_id: &str,
        before: Option<&str>,
        limit: usize,
    ) -> Result<Vec<Message>, Error> {
        if before.is_none() {
            self.watch_presence(chat_id);
        }
        self.inner
            .store
            .read(|db| {
                let Some(chat) = db.chat(chat_id)? else {
                    return Ok(None);
                };
                db.page(chat_id, before, limit)?
                    .iter()
                    .map(|row| view::message(db, row, chat.kind))
                    .collect::<rusqlite::Result<Vec<_>>>()
                    .map(Some)
            })
            .map_err(store_error)?
            .ok_or_else(|| Error::NoChat(chat_id.to_owned()))
    }

    /// Asks for messages older than the oldest one kept: from the phone
    /// (they arrive later as [`Update::History`]), or from the server for
    /// a channel (stored before this returns, also announced as
    /// [`Update::History`]). False when there is nothing older.
    pub async fn load_older(&self, chat_id: &str) -> Result<bool, Error> {
        let client = self.ready_client().await?;
        let (chat, oldest) = self
            .inner
            .store
            .read(|db| Ok((db.chat(chat_id)?, db.oldest_message(chat_id)?)))
            .map_err(store_error)?;
        let chat = chat.ok_or_else(|| Error::NoChat(chat_id.to_owned()))?;
        let jid = parse_chat(chat_id)?;
        if chat.kind == ChatKind::Channel {
            let (stored, more) = self.older_posts(&client, &chat, jid).await?;
            self.inner.emit(Update::History {
                chats: 1,
                messages: stored,
                progress: None,
            });
            return Ok(more);
        }
        if chat.history_complete {
            return Ok(false);
        }
        // The phone answers relative to a message it has.
        let Some(oldest) = oldest else {
            return Ok(false);
        };
        // The phone keys a dialog by the person's LID once the account has
        // moved to LIDs (as WhatsApp Web does), and finds nothing under the
        // phone number then.
        let mut target = jid.clone();
        if chat.kind == ChatKind::Dialog
            && jid.server.is_pn_family()
            && client.is_lid_migrated().await
        {
            let lid = self
                .inner
                .store
                .read(|db| db.lid_for_pn(&jid.user))
                .map_err(store_error)?;
            if let Some(lid) = lid {
                target = Jid::lid(lid);
            }
        }
        client
            .fetch_message_history(
                &target,
                &oldest.id,
                oldest.from_me,
                oldest.ts.saturating_mul(1000),
                OLDER_PAGE as i32,
            )
            .await
            .map_err(wa_error)?;
        Ok(true)
    }

    /// Sends a text, as a reply when `reply_to` names a message.
    pub async fn send_text(
        &self,
        chat_id: &str,
        text: &str,
        reply_to: Option<&str>,
        link: Option<&crm_chat_core::LinkCard>,
    ) -> Result<Message, Error> {
        let mut message = match self.quote(chat_id, reply_to)? {
            Some(context) => wa::Message::text_with_context(text, context),
            None => wa::Message::text(text),
        };
        self.inner.may_write(chat_id)?;
        let id = self.put_card(chat_id, &mut message, link).await;
        let sent = self.send_as(chat_id, message, id).await?;
        // What was typed is sent: the chat's draft goes, as on the phone.
        self.set_draft(chat_id, "")?;
        Ok(sent)
    }

    /// Sends a photo (JPEG or PNG) with an optional caption.
    pub async fn send_photo(
        &self,
        chat_id: &str,
        path: &Path,
        showing: &Showing<'_>,
    ) -> Result<Message, Error> {
        let (id, message) = self.photo(chat_id, path, showing).await?;
        self.send_as(chat_id, showing.dress(message), Some(id))
            .await
    }

    /// A photo's message, its file uploaded.
    async fn photo(
        &self,
        chat_id: &str,
        path: &Path,
        showing: &Showing<'_>,
    ) -> Result<(MessageId, wa::Message), Error> {
        let data = tokio::fs::read(path)
            .await
            .map_err(|error| io_error(path, error))?;
        let mime = match imagesize::image_type(&data) {
            Ok(imagesize::ImageType::Jpeg) => "image/jpeg",
            Ok(imagesize::ImageType::Png) => "image/png",
            _ => {
                return Err(Error::Unsupported(
                    "a photo must be JPEG or PNG; send it as a file".into(),
                ))
            }
        };
        let size =
            imagesize::blob_size(&data).map_err(|error| Error::Unsupported(error.to_string()))?;
        let mut options = ImageOptions::default().with_mimetype(mime);
        if !showing.caption.is_empty() {
            options = options.with_caption(showing.caption);
        }
        if let Some(context) = self.quote(chat_id, showing.reply_to)? {
            options = options.with_context_info(Box::new(context));
        }
        let (id, upload) = self.upload(chat_id, data, MediaType::Image).await?;
        let mut message = media::image_message(upload, options);
        if let Some(image) = message.image_message.as_option_mut() {
            image.width = u32::try_from(size.width).ok();
            image.height = u32::try_from(size.height).ok();
        }
        Ok((id, message))
    }

    /// Sends any file as a document, under its own file name.
    pub async fn send_file(
        &self,
        chat_id: &str,
        path: &Path,
        caption: &str,
        reply_to: Option<&str>,
    ) -> Result<Message, Error> {
        let data = tokio::fs::read(path)
            .await
            .map_err(|error| io_error(path, error))?;
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "file".into());
        let mut options = DocumentOptions::default()
            .with_mimetype(mime_of(&name))
            .with_file_name(name.clone())
            .with_title(name);
        if !caption.is_empty() {
            options = options.with_caption(caption);
        }
        if let Some(context) = self.quote(chat_id, reply_to)? {
            options = options.with_context_info(Box::new(context));
        }
        let (id, upload) = self.upload(chat_id, data, MediaType::Document).await?;
        self.send_as(chat_id, media::document_message(upload, options), Some(id))
            .await
    }

    /// Sends a voice message: an Ogg Opus file, as the phone records them,
    /// with its loudness (64 samples, 0–100; empty for none).
    pub async fn send_voice(
        &self,
        chat_id: &str,
        path: &Path,
        waveform: Vec<u8>,
        reply_to: Option<&str>,
    ) -> Result<Message, Error> {
        let data = tokio::fs::read(path)
            .await
            .map_err(|error| io_error(path, error))?;
        let seconds = ogg::opus_seconds(&data).ok_or_else(|| {
            Error::Unsupported("a voice message must be Opus in an Ogg file".into())
        })?;
        let mut options = AudioOptions::default()
            .with_mimetype("audio/ogg; codecs=opus")
            .with_ptt(true)
            .with_duration_seconds(seconds);
        if !waveform.is_empty() {
            options = options.with_waveform(waveform);
        }
        if let Some(context) = self.quote(chat_id, reply_to)? {
            options = options.with_context_info(Box::new(context));
        }
        let (id, upload) = self.upload(chat_id, data, MediaType::Audio).await?;
        self.send_as(chat_id, media::audio_message(upload, options), Some(id))
            .await
    }

    /// Sends an MP4 video, as a video, a GIF or a round video message.
    pub async fn send_video(
        &self,
        chat_id: &str,
        path: &Path,
        showing: &Showing<'_>,
        moving: Moving,
    ) -> Result<Message, Error> {
        let (id, message) = self.video(chat_id, path, showing, moving).await?;
        self.send_as(chat_id, showing.dress(message), Some(id))
            .await
    }

    /// A video's message, its file uploaded.
    async fn video(
        &self,
        chat_id: &str,
        path: &Path,
        showing: &Showing<'_>,
        moving: Moving,
    ) -> Result<(MessageId, wa::Message), Error> {
        let data = tokio::fs::read(path)
            .await
            .map_err(|error| io_error(path, error))?;
        if !is_mp4(&data) {
            return Err(Error::Unsupported(
                "a video must be MP4; send it as a file".into(),
            ));
        }
        let mut options = VideoOptions::default().with_mimetype("video/mp4");
        if moving == Moving::Gif {
            options = options.with_gif_playback(true);
        }
        if !showing.caption.is_empty() && moving != Moving::Round {
            options = options.with_caption(showing.caption);
        }
        if showing.seconds > 0 {
            options = options.with_duration_seconds(showing.seconds);
        }
        if let Some(still) = &showing.still {
            options = options.with_jpeg_thumbnail(still.clone());
        }
        if let Some(context) = self.quote(chat_id, showing.reply_to)? {
            options = options.with_context_info(Box::new(context));
        }
        let (id, upload) = self.upload(chat_id, data, MediaType::Video).await?;
        let mut message = media::video_message(upload, options);
        if let Some(video) = message.video_message.as_option_mut() {
            video.width = Some(showing.width).filter(|width| *width > 0);
            video.height = Some(showing.height).filter(|height| *height > 0);
        }
        if moving == Moving::Round {
            message.ptv_message = std::mem::take(&mut message.video_message);
        }
        Ok((id, message))
    }

    /// Sends a music file (MP3, M4A, Ogg) as audio rather than a voice
    /// message, with its length when known (0 when not). WhatsApp's audio
    /// has no caption, title or artist.
    pub async fn send_audio(
        &self,
        chat_id: &str,
        path: &Path,
        seconds: u32,
        reply_to: Option<&str>,
    ) -> Result<Message, Error> {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mime = match mime_of(&name) {
            mime @ ("audio/mpeg" | "audio/mp4" | "audio/ogg") => mime,
            _ => {
                return Err(Error::Unsupported(
                    "music must be MP3, M4A or Ogg; send it as a file".into(),
                ))
            }
        };
        let data = tokio::fs::read(path)
            .await
            .map_err(|error| io_error(path, error))?;
        let mut options = AudioOptions::default().with_mimetype(mime).with_ptt(false);
        if seconds > 0 {
            options = options.with_duration_seconds(seconds);
        }
        if let Some(context) = self.quote(chat_id, reply_to)? {
            options = options.with_context_info(Box::new(context));
        }
        let (id, upload) = self.upload(chat_id, data, MediaType::Audio).await?;
        self.send_as(chat_id, media::audio_message(upload, options), Some(id))
            .await
    }

    /// Who read a message of this account's, and when, as their receipts
    /// told this device; those that came before it was linked are the
    /// phone's word. People who turned read receipts off never show in a
    /// private chat.
    pub fn read_by(
        &self,
        chat_id: &str,
        message_id: &str,
    ) -> Result<Vec<crm_chat_core::PersonAt>, Error> {
        self.message_row(chat_id, message_id)?;
        self.inner
            .store
            .read(|db| {
                db.readers(chat_id, message_id)?
                    .into_iter()
                    .map(|(id, at)| {
                        Ok(crm_chat_core::PersonAt {
                            reaction: String::new(),
                            who: crm_chat_core::Sender {
                                name: view::person_name(db, &id)?,
                                id,
                            },
                            at: i32::try_from(at).unwrap_or(i32::MAX),
                        })
                    })
                    .collect()
            })
            .map_err(store_error)
    }

    /// Puts this account's reaction on a message; "" takes it back.
    pub async fn react(&self, chat_id: &str, message_id: &str, emoji: &str) -> Result<(), Error> {
        self.inner.may_send(Some(chat_id))?;
        if channels::is(chat_id) {
            return self.react_to_post(chat_id, message_id, emoji).await;
        }
        let client = self.ready_client().await?;
        let row = self.message_row(chat_id, message_id)?;
        let chat = parse_chat(chat_id)?;
        let sender = match row.sender.as_str() {
            "" => None,
            sender => {
                Some(ids::parse(sender).ok_or_else(|| Error::NoMessage(message_id.to_owned()))?)
            }
        };
        let reference = MessageRef::new(
            &chat,
            MessageId::new(message_id).map_err(wa_error)?,
            sender.as_ref(),
            row.from_me,
        )
        .map_err(wa_error)?;
        client
            .send_reaction(&reference, emoji)
            .await
            .map_err(wa_error)?;
        let reactions = self
            .inner
            .store
            .write(|db| {
                db.set_reaction(chat_id, message_id, view::ME, emoji, view::now())?;
                view::reactions(db, chat_id, message_id)
            })
            .map_err(store_error)?;
        self.inner.emit(Update::Reactions {
            chat_id: chat_id.to_owned(),
            message_id: message_id.to_owned(),
            reactions,
        });
        Ok(())
    }

    /// Replaces the text of one of this account's messages, or the words
    /// under its photo, video or file (WhatsApp
    /// takes edits for 15 minutes after the send). The earlier text stays
    /// here ([`Message::earlier`]).
    pub async fn edit_text(
        &self,
        chat_id: &str,
        message_id: &str,
        text: &str,
    ) -> Result<Message, Error> {
        let client = self.ready_client().await?;
        let row = self.message_row(chat_id, message_id)?;
        self.inner.may_send(Some(chat_id))?;
        if !row.from_me {
            return Err(Error::Unsupported(
                "WhatsApp edits only this account's messages".into(),
            ));
        }
        let body = codec::message_decode(&row.body).map_err(wa_error)?;
        let edited = content::rewritten(&body, text).ok_or_else(|| {
            Error::Unsupported("WhatsApp edits only texts, and words under a file".into())
        })?;
        if channels::is(chat_id) {
            let text = content::text_of(&edited);
            return self.edit_post(chat_id, message_id, &text, edited).await;
        }
        let chat = parse_chat(chat_id)?;
        let kind = ids::chat_kind(&chat, &self.inner.own().jids())
            .ok_or_else(|| Error::NoChat(chat_id.to_owned()))?;
        let reference = MessageRef::new(
            &chat,
            MessageId::new(message_id).map_err(wa_error)?,
            None,
            true,
        )
        .map_err(wa_error)?;
        let seconds = self.inner.timer_of(&client, chat_id, kind).await?;
        let edited = self.inner.name_people(&client, chat_id, kind, edited).await;
        let text = content::text_of(&edited);
        let edited = timers::put(edited, seconds)?;
        client
            .edit_message(whatsapp_rust::EditRequest::new(reference, edited))
            .await
            .map_err(wa_error)?;
        let message = self
            .inner
            .store
            .write(|db| {
                db.edit_message(chat_id, message_id, &text)?;
                let row = db
                    .message(chat_id, message_id)?
                    .unwrap_or_else(|| row.clone());
                view::message(db, &row, kind)
            })
            .map_err(store_error)?;
        self.inner.emit(Update::Edited {
            chat_id: chat_id.to_owned(),
            message_id: message_id.to_owned(),
            text: message.text.clone(),
            entities: message.entities.clone(),
        });
        Ok(message)
    }

    /// What WhatsApp allows for a message.
    pub fn message_actions(
        &self,
        chat_id: &str,
        message_id: &str,
    ) -> Result<crm_chat_core::MessageActions, Error> {
        let mut actions = actions_on(&self.message_row(chat_id, message_id)?, view::now());
        // A channel may take fewer, as its admins chose.
        let takes = self.inner.channel_takes.of(chat_id);
        actions.reactions.retain(|emoji| takes.allows(emoji));
        actions.only_listed_reactions = takes != channels::Takes::Any;
        Ok(actions)
    }

    /// The grey lines among messages (`service.rs`), and the others.
    fn apart(
        &self,
        chat_id: &str,
        message_ids: &[String],
    ) -> Result<(Vec<String>, Vec<String>), Error> {
        let is_line = |id: &String| {
            self.inner
                .store
                .read(|db| db.message(chat_id, id))
                .map(|row| row.is_some_and(|row| row.body.is_empty()))
                .map_err(store_error)
        };
        let (mut lines, mut others) = (Vec::new(), Vec::new());
        for id in message_ids {
            if is_line(id)? {
                lines.push(id.clone());
            } else {
                others.push(id.clone());
            }
        }
        Ok((lines, others))
    }

    /// Deletes messages: for everyone with `revoke` (one's own, or anyone's
    /// in a group one runs), else only here. Either way they go from here.
    pub async fn delete_messages(
        &self,
        chat_id: &str,
        message_ids: &[String],
        revoke: bool,
    ) -> Result<(), Error> {
        // The grey lines are on this device only.
        let (lines, message_ids) = self.apart(chat_id, message_ids)?;
        if !lines.is_empty() {
            let gone = self
                .inner
                .store
                .write(|db| db.remove_messages(chat_id, &lines))
                .map_err(store_error)?;
            self.inner.emit(Update::Deleted {
                chat_id: chat_id.to_owned(),
                message_ids: gone,
                kept: false,
            });
            if message_ids.is_empty() {
                return Ok(());
            }
        }
        let message_ids = message_ids.as_slice();
        if revoke {
            self.inner.may_send(Some(chat_id))?;
            let client = self.ready_client().await?;
            let chat = parse_chat(chat_id)?;
            for message_id in message_ids {
                if channels::is(chat_id) {
                    self.take_down_post(chat_id, message_id).await?;
                    continue;
                }
                let row = self.message_row(chat_id, message_id)?;
                let sender = match row.sender.as_str() {
                    "" => None,
                    sender => Some(
                        ids::parse(sender)
                            .ok_or_else(|| Error::NoMessage(message_id.to_owned()))?,
                    ),
                };
                let reference = MessageRef::new(
                    &chat,
                    MessageId::new(message_id.as_str()).map_err(wa_error)?,
                    sender.as_ref(),
                    row.from_me,
                )
                .map_err(wa_error)?;
                client.revoke_message(&reference).await.map_err(wa_error)?;
            }
        }
        let (removed, chat) = self
            .inner
            .store
            .write(|db| {
                let removed = db.remove_messages(chat_id, message_ids)?;
                let chat = db
                    .chat(chat_id)?
                    .map(|chat| view::chat(db, &chat))
                    .transpose()?;
                Ok((removed, chat))
            })
            .map_err(store_error)?;
        if !removed.is_empty() {
            self.inner.emit(Update::Deleted {
                chat_id: chat_id.to_owned(),
                message_ids: removed,
                kept: false,
            });
        }
        if let Some(chat) = chat {
            self.inner.emit(Update::Chat { chat });
        }
        Ok(())
    }

    /// The messages of a chat this client kept after others deleted them,
    /// newest first.
    pub fn deleted_messages(&self, chat_id: &str) -> Result<Vec<Message>, Error> {
        let jid = parse_chat(chat_id)?;
        let kind = ids::chat_kind(&jid, &self.inner.own().jids())
            .ok_or_else(|| Error::NoChat(chat_id.to_owned()))?;
        self.inner
            .store
            .read(|db| {
                db.deleted_messages(chat_id)?
                    .iter()
                    .map(|row| view::message(db, row, kind))
                    .collect()
            })
            .map_err(store_error)
    }

    /// Forgets the kept deleted messages of a chat; answers how many went.
    pub fn forget_deleted(&self, chat_id: &str) -> Result<usize, Error> {
        let ids: Vec<String> = self
            .inner
            .store
            .read(|db| db.deleted_messages(chat_id))
            .map_err(store_error)?
            .into_iter()
            .map(|row| row.id)
            .collect();
        let removed = self
            .inner
            .store
            .write(|db| db.remove_messages(chat_id, &ids))
            .map_err(store_error)?;
        if !removed.is_empty() {
            self.inner.emit(Update::Deleted {
                chat_id: chat_id.to_owned(),
                message_ids: removed.clone(),
                kept: false,
            });
        }
        Ok(removed.len())
    }

    /// Marks a chat read: its unread count goes to 0 here, and the senders
    /// of `message_ids` get read receipts (blue ticks). A channel gets none.
    pub async fn mark_read(&self, chat_id: &str, message_ids: &[String]) -> Result<(), Error> {
        let client = self.ready_client().await?;
        let jid = parse_chat(chat_id)?;
        let (unread_by_sender, kind, chat) = self
            .inner
            .store
            .write(|db| {
                let Some(mut row) = db.chat(chat_id)? else {
                    return Ok((Vec::new(), None, None));
                };
                let mut told = Vec::new();
                for id in message_ids {
                    let Some(message) = db.message(chat_id, id)? else {
                        continue;
                    };
                    // A line about the chat is no message of anyone's.
                    if message.from_me || message.body.is_empty() {
                        continue;
                    }
                    told.push((message.sender, message.ts, message.id));
                }
                let by_sender = newest_first(told);
                row.unread = 0;
                row.marked_unread = false;
                db.put_chat(&row)?;
                Ok((by_sender, Some(row.kind), Some(view::chat(db, &row)?)))
            })
            .map_err(store_error)?;
        let kind = kind.ok_or_else(|| Error::NoChat(chat_id.to_owned()))?;
        if kind != ChatKind::Channel {
            for (sender, ids) in &unread_by_sender {
                let sender = ids::parse(sender);
                let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
                client
                    .mark_as_read(&jid, sender.as_ref(), &ids)
                    .await
                    .map_err(wa_error)?;
            }
        }
        if let Some(chat) = chat {
            self.inner.emit(Update::Chat { chat });
        }
        Ok(())
    }

    /// Marks a chat read on this device and tells nobody. The account's other
    /// devices are not told either: whether WhatsApp keeps the mark they would
    /// get from the sender is not known.
    pub fn read_privately(&self, chat_id: &str) -> Result<(), Error> {
        self.change_chat(chat_id, |row| {
            row.unread = 0;
            row.marked_unread = false;
        })
    }

    /// Tells the sender of a voice or video message that it was played, once.
    pub async fn mark_played(&self, chat_id: &str, message_id: &str) -> Result<(), Error> {
        let row = self.message_row(chat_id, message_id)?;
        if row.from_me || row.receipt == Receipt::Played {
            return Ok(());
        }
        // A channel is told of nobody.
        if channels::is(chat_id) {
            return self.inner.played(chat_id, &[message_id.to_owned()]);
        }
        let client = self.ready_client().await?;
        client
            .mark_as_played(
                &parse_chat(chat_id)?,
                ids::parse(&row.sender).as_ref(),
                &[message_id],
            )
            .await
            .map_err(wa_error)?;
        self.inner.played(chat_id, &[message_id.to_owned()])
    }

    /// Keeps what is typed in a chat but not sent, on this device: WhatsApp
    /// has no drafts to sync.
    pub fn set_draft(&self, chat_id: &str, text: &str) -> Result<(), Error> {
        let chat = self
            .inner
            .store
            .write(|db| {
                db.set_draft(chat_id, text)?;
                db.chat(chat_id)?
                    .map(|row| view::chat(db, &row))
                    .transpose()
            })
            .map_err(store_error)?;
        if let Some(chat) = chat {
            self.inner.emit(Update::Chat { chat });
        }
        Ok(())
    }

    /// Mutes a chat for ever, or unmutes it, as WhatsApp Web does: an app
    /// state mutation, which the account's other devices take too. WhatsApp
    /// does not send one's own mutation back, so the chat is changed here.
    pub async fn set_muted(&self, chat_id: &str, muted: bool) -> Result<(), Error> {
        if channels::is(chat_id) {
            return self.mute_channel(chat_id, muted).await;
        }
        let client = self.ready_client().await?;
        let jid = self.app_state_jid(&client, chat_id).await?;
        let actions = client.chat_actions();
        let sent = if muted {
            actions.mute_chat(&jid).await
        } else {
            actions.unmute_chat(&jid).await
        };
        sent.map_err(wa_error)?;
        self.change_chat(chat_id, |row| row.muted_until = if muted { -1 } else { 0 })
    }

    /// Pins a chat to the top of the list, or unpins it, on every device of
    /// the account (an app state mutation, as [`set_muted`](Self::set_muted)).
    pub async fn set_pinned(&self, chat_id: &str, pinned: bool) -> Result<(), Error> {
        let client = self.ready_client().await?;
        let jid = self.app_state_jid(&client, chat_id).await?;
        let actions = client.chat_actions();
        let sent = if pinned {
            actions.pin_chat(&jid).await
        } else {
            actions.unpin_chat(&jid).await
        };
        sent.map_err(wa_error)?;
        let at = view::now().max(1);
        self.change_chat(chat_id, |row| row.pinned = if pinned { at } else { 0 })
    }

    /// Moves a chat to the Archive, or back, on every device of the account.
    /// An archived chat is not pinned, as on the phone.
    pub async fn set_archived(&self, chat_id: &str, archived: bool) -> Result<(), Error> {
        let client = self.ready_client().await?;
        let jid = self.app_state_jid(&client, chat_id).await?;
        let actions = client.chat_actions();
        let sent = if archived {
            actions.archive_chat(&jid, None).await
        } else {
            actions.unarchive_chat(&jid, None).await
        };
        sent.map_err(wa_error)?;
        self.change_chat(chat_id, |row| {
            row.archived = archived;
            if archived {
                row.pinned = 0;
            }
        })
    }

    /// Marks a whole chat read, or unread as the phone's "Mark as unread"
    /// does, on every device of the account.
    pub async fn set_chat_read(&self, chat_id: &str, read: bool) -> Result<(), Error> {
        let client = self.ready_client().await?;
        let jid = self.app_state_jid(&client, chat_id).await?;
        client
            .chat_actions()
            .mark_chat_as_read(&jid, read, None)
            .await
            .map_err(wa_error)?;
        self.change_chat(chat_id, |row| {
            if read {
                row.unread = 0;
            }
            row.marked_unread = !read;
        })
    }

    /// Subscribes to a person's presence, as WhatsApp Web does when their
    /// chat opens: only a subscribed device hears that they are typing or
    /// recording. Once per chat (whatsapp-rust renews it on every
    /// reconnect); one that could not be sent is tried at the next opening.
    fn watch_presence(&self, chat_id: &str) {
        let Ok(jid) = parse_chat(chat_id) else {
            return;
        };
        if ids::chat_kind(&jid, &self.inner.own().jids()) != Some(ChatKind::Dialog) {
            return;
        }
        let (Ok(client), Ok(runtime)) =
            (self.inner.client(), tokio::runtime::Handle::try_current())
        else {
            return;
        };
        if !self.inner.watch(chat_id) {
            return;
        }
        let account = self.clone();
        let chat_id = chat_id.to_owned();
        runtime.spawn(async move {
            // The person as WhatsApp Web addresses them: by LID once the
            // account has moved to LIDs.
            let subscribed = match account.app_state_jid(&client, &chat_id).await {
                Ok(jid) => client.presence().subscribe(jid).await.map_err(wa_error),
                Err(error) => Err(error),
            };
            if let Err(error) = subscribed {
                log::warn!("whatsapp: presence subscription: {error}");
                account.inner.unwatch(&chat_id);
            }
        });
    }

    /// Whether the person of a dialog is online, and when they were last
    /// seen (Unix seconds) when they share it; `None` until they said. Asks
    /// for it (a presence subscription) the first time.
    pub fn presence(&self, chat_id: &str) -> Option<(bool, Option<i64>)> {
        self.watch_presence(chat_id);
        self.inner.presence_of(chat_id)
    }

    /// Shows this account online to its contacts (as an app in the
    /// foreground does), or not. Kept, and said again on every connect: an
    /// account not connected now says so once it is.
    pub async fn set_online(&self, online: bool) -> Result<(), Error> {
        self.inner.presence.want(online);
        let client = self.inner.client()?;
        self.inner.tell_presence(&client).await
    }

    /// The app went to the background: the account does not show online,
    /// whatever [`set_online`](Self::set_online) said, until it is back.
    pub async fn set_hidden(&self, hidden: bool) -> Result<(), Error> {
        self.inner.presence.hide(hidden);
        let client = self.inner.client()?;
        self.inner.tell_presence(&client).await
    }

    /// Tells a chat this account is typing, recording a voice message, or
    /// stopped (WhatsApp's chat state).
    pub async fn set_activity(&self, chat_id: &str, activity: Activity) -> Result<(), Error> {
        // Nobody sees an admin of a channel type.
        if channels::is(chat_id) {
            return Ok(());
        }
        let client = self.ready_client().await?;
        let jid = self.app_state_jid(&client, chat_id).await?;
        let state = match activity {
            Activity::Typing => whatsapp_rust::types::presence::ChatActivity::Typing,
            Activity::Recording => whatsapp_rust::types::presence::ChatActivity::RecordingAudio,
            Activity::Idle => whatsapp_rust::types::presence::ChatActivity::Idle,
        };
        client.chatstate().send(&jid, state).await.map_err(wa_error)
    }

    /// Changes a chat's row here after one of this account's app state
    /// mutations: WhatsApp does not send one's own back.
    fn change_chat(
        &self,
        chat_id: &str,
        change: impl FnOnce(&mut store::ChatRow),
    ) -> Result<(), Error> {
        let chat = self
            .inner
            .store
            .write(|db| {
                let Some(mut row) = db.chat(chat_id)? else {
                    return Ok(None);
                };
                change(&mut row);
                db.put_chat(&row)?;
                view::chat(db, &row).map(Some)
            })
            .map_err(store_error)?;
        if let Some(chat) = chat {
            self.inner.emit(Update::Chat { chat });
        }
        Ok(())
    }

    /// The JID a chat's app state is kept under, and a person's presence and
    /// chat states go to: a dialog by the person's LID once the account has
    /// moved to LIDs, as WhatsApp Web addresses them.
    async fn app_state_jid(
        &self,
        client: &whatsapp_rust::prelude::Client,
        chat_id: &str,
    ) -> Result<Jid, Error> {
        let chat = self
            .inner
            .store
            .read(|db| db.chat(chat_id))
            .map_err(store_error)?
            .ok_or_else(|| Error::NoChat(chat_id.to_owned()))?;
        let jid = parse_chat(chat_id)?;
        if chat.kind == ChatKind::Dialog
            && jid.server.is_pn_family()
            && client.is_lid_migrated().await
        {
            let lid = self
                .inner
                .store
                .read(|db| db.lid_for_pn(&jid.user))
                .map_err(store_error)?;
            if let Some(lid) = lid {
                return Ok(Jid::lid(lid));
            }
        }
        Ok(jid)
    }

    /// Downloads and decrypts a message's photo, video, voice message,
    /// sticker or file into `dir`, and returns the file's path. A file
    /// already downloaded there is not fetched again.
    pub async fn download(
        &self,
        chat_id: &str,
        message_id: &str,
        dir: &Path,
    ) -> Result<PathBuf, Error> {
        self.download_reporting(chat_id, message_id, dir, |_, _| {})
            .await
    }

    /// [`download`](Self::download), telling `progress` how many bytes of
    /// how many (0 when WhatsApp does not say) have come, as they come. A
    /// file already downloaded reports nothing.
    pub async fn download_reporting(
        &self,
        chat_id: &str,
        message_id: &str,
        dir: &Path,
        progress: impl Fn(u64, u64) + Send + 'static,
    ) -> Result<PathBuf, Error> {
        let body = if chat_id == stickers::CHAT {
            self.inner
                .store
                .read(|db| db.sticker(message_id))
                .map_err(store_error)?
                .ok_or(Error::NoMedia)?
        } else {
            self.message_row(chat_id, message_id)?.body
        };
        let message = codec::message_decode(&body).map_err(wa_error)?;
        let media = content::media_of(&message).ok_or(Error::NoMedia)?;
        let message = buttons::pictured(&message);
        let base = message.get_base_message();
        let cover = base.sticker_pack_message.as_option().map(packs::Cover);
        let sticker = base.sticker_message.as_option();
        let downloadable: &dyn Downloadable = if let Some(image) = base.image_message.as_option() {
            image
        } else if let Some(video) = base.video_message.as_option() {
            video
        } else if let Some(video) = base.ptv_message.as_option() {
            video
        } else if let Some(audio) = base.audio_message.as_option() {
            audio
        } else if let Some(document) = base.document_message.as_option() {
            document
        } else if let Some(sticker) = base.sticker_message.as_option() {
            sticker
        } else if let Some(cover) = cover.as_ref() {
            cover
        } else {
            return Err(Error::NoMedia);
        };
        let path = dir.join(file_name(message_id, &media));
        // One download per file: another one of it may be writing it now.
        let lock = self.inner.download_lock(&path);
        let _writing = lock.lock().await;
        if let Ok(existing) = std::fs::metadata(&path) {
            if media.size == 0 || existing.len() == media.size {
                if let Some(hash) = sticker.and_then(|sticker| sticker.file_sha256.as_deref()) {
                    self.learn_pack(chat_id, message_id, hash, &path).await;
                }
                return Ok(path);
            }
        }
        if chat_id == stickers::CHAT && downloadable.direct_path().is_none() {
            self.unpack_sticker(message_id, dir, &path).await?;
            return Ok(path);
        }
        // Only now: what is here already needs no connection.
        let client = self.ready_client().await?;
        make_folder(dir)?;
        let partial = path.with_extension("part");
        let file = std::fs::File::create(&partial).map_err(|error| io_error(&partial, error))?;
        // Boxed: proving the download Send is deep, and callers need not
        // repeat it.
        let downloading: std::pin::Pin<Box<dyn std::future::Future<Output = _> + Send + '_>> =
            Box::pin(client.download_to_writer(
                downloadable,
                Counting::new(file, media.size, progress),
                DownloadLimits::default(),
            ));
        let result = downloading.await;
        if let Err(error) = result {
            let _ = std::fs::remove_file(&partial);
            return Err(wa_error(error));
        }
        std::fs::rename(&partial, &path).map_err(|error| io_error(&path, error))?;
        if let Some(hash) = sticker.and_then(|sticker| sticker.file_sha256.as_deref()) {
            self.learn_pack(chat_id, message_id, hash, &path).await;
        }
        Ok(path)
    }

    fn message_row(&self, chat_id: &str, message_id: &str) -> Result<MessageRow, Error> {
        self.inner
            .store
            .read(|db| db.message(chat_id, message_id))
            .map_err(store_error)?
            .ok_or_else(|| Error::NoMessage(message_id.to_owned()))
    }

    /// The quote a reply carries: the replied message's id, author and
    /// content.
    fn quote(
        &self,
        chat_id: &str,
        reply_to: Option<&str>,
    ) -> Result<Option<wa::ContextInfo>, Error> {
        let Some(reply_to) = reply_to else {
            return Ok(None);
        };
        let row = self.message_row(chat_id, reply_to)?;
        let quoted = codec::message_decode(&row.body).map_err(wa_error)?;
        let author = if row.from_me {
            self.account().ok_or(Error::NotLoggedIn)?.id
        } else if row.sender.is_empty() {
            chat_id.to_owned()
        } else {
            row.sender.clone()
        };
        Ok(Some(build_quote_context(reply_to, &author, &quoted)))
    }

    /// Encrypts and uploads media for a message to `chat_id`, reporting how
    /// far it is ([`Update::Progress`]) under the file number the message's
    /// media will have: the message's id is chosen here, before it exists.
    async fn upload(
        &self,
        chat_id: &str,
        data: Vec<u8>,
        media_type: MediaType,
    ) -> Result<(MessageId, whatsapp_rust::upload::UploadResponse), Error> {
        self.inner.may_write(chat_id)?;
        if channels::is(chat_id) {
            return Err(channels::only_words());
        }
        let client = self.ready_client().await?;
        let id = client.generate_message_id();
        let file_id = self
            .inner
            .store
            .write(|db| db.file_id(chat_id, id.as_str()))
            .map_err(store_error)?;
        let (ciphertext, info) = tokio::task::spawn_blocking(move || {
            let mut ciphertext = Vec::with_capacity(data.len() + 64);
            whatsapp_rust::wacore::upload::encrypt_media_streaming(
                data.as_slice(),
                &mut ciphertext,
                media_type,
            )
            .map(|info| (ciphertext, info))
        })
        .await
        .map_err(wa_error)?
        .map_err(wa_error)?;
        let inner = Arc::downgrade(&self.inner);
        let report = move |done: u64, total: u64| {
            if let Some(inner) = inner.upgrade() {
                inner.emit(Update::Progress {
                    file_id,
                    done,
                    total,
                    upload: true,
                });
            }
        };
        let source = progress::Sending::new(ciphertext, Arc::new(report));
        let uploaded = client
            .upload_stream(source, info, media_type)
            .await
            .map_err(wa_error)?;
        Ok((id, uploaded))
    }

    /// Sends a message and keeps it as sent.
    async fn send(&self, chat_id: &str, message: wa::Message) -> Result<Message, Error> {
        self.send_as(chat_id, message, None).await
    }

    /// [`send`](Self::send) under the message id `id` when it is chosen.
    async fn send_as(
        &self,
        chat_id: &str,
        message: wa::Message,
        id: Option<MessageId>,
    ) -> Result<Message, Error> {
        if channels::is(chat_id) {
            channels::may_post(&message)?;
        }
        let client = self.inner.client()?;
        let jid = parse_chat(chat_id)?;
        let own = self.inner.own();
        let kind =
            ids::chat_kind(&jid, &own.jids()).ok_or_else(|| Error::NoChat(chat_id.to_owned()))?;
        self.inner.may_write(chat_id)?;
        // A first message to a person makes the dialog.
        self.inner
            .store
            .write(|db| db.ensure_chat(chat_id, kind))
            .map_err(store_error)?;
        let id = id.unwrap_or_else(|| client.generate_message_id());
        if !client.is_logged_in() {
            // Not connected: kept, and sent once the session is back.
            return self.keep_for_later(chat_id, kind, &message, &id);
        }
        // The chat's disappearing timer; not known and not to be found out,
        // the message is not sent rather than sent to stay.
        let seconds = match self.inner.timer_of(&client, chat_id, kind).await {
            Ok(seconds) => seconds,
            Err(_) if !client.is_logged_in() => {
                return self.keep_for_later(chat_id, kind, &message, &id);
            }
            Err(error) => return Err(error),
        };
        let message = self
            .inner
            .name_people(&client, chat_id, kind, message)
            .await;
        let message = timers::put(message, seconds)?;
        let options = whatsapp_rust::SendOptions::default().with_message_id(id.clone());
        let sent = match client
            .send(whatsapp_rust::SendRequest::new(&jid, message.clone()).with_options(options))
            .await
        {
            Ok(sent) => sent,
            // The connection went while it was being sent.
            Err(_) if !client.is_logged_in() => {
                return self.keep_for_later(chat_id, kind, &message, &id);
            }
            Err(error) => return Err(wa_error(error)),
        };
        // Written to the socket is not taken by the server: an account closed
        // at once could lose it.
        let ack = self.taken(&client, sent.message_id.as_str()).await?;
        if ack.is_none() && !client.is_logged_in() {
            // The connection dropped before the server said it has it: it
            // may never have got out. Kept as pending and sent again under
            // its id once the session is back; the other side keeps one.
            return self.keep_for_later(chat_id, kind, &sent.message, &id);
        }
        self.keep(
            chat_id,
            kind,
            MessageRow {
                chat: chat_id.to_owned(),
                id: sent.message_id.as_str().to_owned(),
                sender: String::new(),
                from_me: true,
                // The server's time, which the other side sees too.
                ts: ack.and_then(|ack| ack.at).unwrap_or_else(view::now),
                receipt: Receipt::Sent,
                edited_text: None,
                deleted: false,
                server_id: None,
                body: codec::message_to_vec(&sent.message),
            },
        )
    }

    /// Waits for the server's word on a message: an error when it refused
    /// it, `None` when it did not answer in time.
    async fn taken(
        &self,
        client: &Arc<whatsapp_rust::prelude::Client>,
        id: &str,
    ) -> Result<Option<session::Ack>, Error> {
        let ack = self.inner.acks.wait(id, ACK_WAIT).await;
        if let Some(code) = ack.as_ref().and_then(|ack| ack.refused.as_ref()) {
            if code == limits::STRANGER_REFUSED {
                if let Some(restricted) = self.inner.ask_time_lock(client).await {
                    return Err(restricted);
                }
            }
            return Err(Error::WhatsApp(format!(
                "WhatsApp refused the message (error {code})"
            )));
        }
        Ok(ack)
    }

    /// Keeps a message the client cannot send now (it is not connected):
    /// it is drawn as sending and goes out once the session is back
    /// (`outbox`).
    fn keep_for_later(
        &self,
        chat_id: &str,
        kind: ChatKind,
        message: &wa::Message,
        id: &MessageId,
    ) -> Result<Message, Error> {
        let kept = self.keep(
            chat_id,
            kind,
            MessageRow {
                chat: chat_id.to_owned(),
                id: id.as_str().to_owned(),
                sender: String::new(),
                from_me: true,
                ts: view::now(),
                receipt: Receipt::Pending,
                edited_text: None,
                deleted: false,
                server_id: None,
                body: codec::message_to_vec(message),
            },
        )?;
        // The session may have come back in the meantime.
        outbox::flush_later(&self.inner);
        Ok(kept)
    }

    /// Stores a message this account wrote and tells the page.
    fn keep(&self, chat_id: &str, kind: ChatKind, mut row: MessageRow) -> Result<Message, Error> {
        let (message, chat) = self
            .inner
            .store
            .write(|db| {
                // The channel may have told of the post already.
                if let Some(known) = db.sent_under(chat_id, &row.id)? {
                    row.id = known;
                }
                db.insert_message(&row)?;
                if let Some(mut chat) = db.chat(chat_id)? {
                    chat.unread = 0;
                    chat.marked_unread = false;
                    chat.last_ts = chat.last_ts.max(row.ts);
                    db.put_chat(&chat)?;
                }
                let chat = db
                    .chat(chat_id)?
                    .map(|chat| view::chat(db, &chat))
                    .transpose()?;
                Ok((view::message(db, &row, kind)?, chat))
            })
            .map_err(store_error)?;
        self.inner.emit(Update::Sent {
            message: Box::new(message.clone()),
        });
        if let Some(chat) = chat {
            self.inner.emit(Update::Chat { chat });
        }
        if kind == ChatKind::Channel && message.receipt == Receipt::Sent {
            self.learn_number(chat_id);
        }
        Ok(message)
    }
}

/// The dialog id of a phone number (`+1 555 222 3333` →
/// `15552223333@s.whatsapp.net`), to write to someone not in the chat list
/// yet. `None` when there are no digits.
pub fn dialog_id(phone: &str) -> Option<String> {
    let digits: String = phone.chars().filter(char::is_ascii_digit).collect();
    (!digits.is_empty()).then(|| format!("{digits}@s.whatsapp.net"))
}

fn parse_chat(chat_id: &str) -> Result<Jid, Error> {
    ids::parse(chat_id).ok_or_else(|| Error::NoChat(chat_id.to_owned()))
}

/// What read receipts name: per sender the messages, the newest first.
///
/// A receipt goes by the id of its first message, and of two by one id that
/// come soon after each other WhatsApp confirms both and passes on only the
/// first (seen live 2026-12-24). The page marks all it has loaded each time,
/// so with the oldest first the reading of what came last would get lost.
fn newest_first(mut read: Vec<(String, i64, String)>) -> Vec<(String, Vec<String>)> {
    // Of two in one second the later one in the page's order.
    read.reverse();
    read.sort_by_key(|(_, ts, _)| std::cmp::Reverse(*ts));
    let mut by_sender: Vec<(String, Vec<String>)> = Vec::new();
    for (sender, _, id) in read {
        match by_sender.iter_mut().find(|(known, _)| *known == sender) {
            Some((_, ids)) => ids.push(id),
            None => by_sender.push((sender, vec![id])),
        }
    }
    by_sender
}

/// A file name for downloaded media: a document's own name (made safe),
/// else the message id with the type's extension.
/// A name as part of a file's name.
fn safe_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c == '/' || c == '\\' || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect::<String>()
        .trim_start_matches('.')
        .to_owned()
}

fn file_name(message_id: &str, media: &Media) -> String {
    let id = safe_name(message_id);
    if !media.name.is_empty() {
        let name = safe_name(&media.name);
        if !name.is_empty() {
            return format!("{id}-{name}");
        }
    }
    named(&id, &media.mime)
}

/// A file's name with the ending of its type.
fn named(id: &str, mime: &str) -> String {
    let extension = match mime.split(';').next().unwrap_or("").trim() {
        "image/jpeg" => "jpg",
        "image/png" => "png",
        "image/webp" => "webp",
        "video/mp4" => "mp4",
        "audio/ogg" => "ogg",
        "audio/mpeg" => "mp3",
        "audio/mp4" | "audio/aac" => "m4a",
        "application/pdf" => "pdf",
        _ => "bin",
    };
    format!("{id}.{extension}")
}

/// A document's MIME type from its file name; WhatsApp shows the type.
/// Whether `data` is an ISO media file (MP4, MOV): its first box is `ftyp`.
fn is_mp4(data: &[u8]) -> bool {
    data.get(4..8) == Some(b"ftyp".as_slice())
}

fn mime_of(name: &str) -> &'static str {
    let extension = name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase());
    match extension.as_deref() {
        Some("pdf") => "application/pdf",
        Some("txt") | Some("md") => "text/plain",
        Some("csv") => "text/csv",
        Some("json") => "application/json",
        Some("zip") => "application/zip",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("png") => "image/png",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("mp4") => "video/mp4",
        Some("mp3") => "audio/mpeg",
        Some("m4a") => "audio/mp4",
        Some("ogg") | Some("opus") => "audio/ogg",
        Some("doc") => "application/msword",
        Some("docx") => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        Some("xlsx") => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        Some("pptx") => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        _ => "application/octet-stream",
    }
}

/// WhatsApp takes edits for this long after the send.
const EDIT_WINDOW: i64 = 15 * 60;

/// One's own texts can be edited for a while, one's own messages taken back
/// from everyone, and any message dropped from here. An admin could take
/// others' messages back from a group too; who runs it is not known here, so
/// that is not offered.
fn actions_on(row: &MessageRow, now: i64) -> crm_chat_core::MessageActions {
    if row.body.is_empty() {
        // A grey line (`service.rs`): WhatsApp knows of no such message.
        return crm_chat_core::MessageActions {
            can_edit: false,
            can_delete_for_all: false,
            can_delete_for_self: true,
            can_reply: false,
            can_translate: false,
            goes_with: Vec::new(),
            can_pin: false,
            reactions: Vec::new(),
            can_replace: false,
            only_listed_reactions: false,
            can_see_readers: false,
        };
    }
    let words =
        codec::message_decode(&row.body).is_ok_and(|body| content::rewritten(&body, "").is_some());
    let channel = channels::is(&row.chat);
    let window = if channel {
        channels::EDIT_WINDOW
    } else {
        EDIT_WINDOW
    };
    crm_chat_core::MessageActions {
        can_edit: row.from_me && words && now <= row.ts + window,
        can_delete_for_all: row.from_me,
        can_delete_for_self: true,
        can_reply: !channel,
        can_translate: false,
        goes_with: Vec::new(),
        // Channels have no pins.
        can_pin: !channel,
        reactions: crm_chat_network::usual_reactions(),
        can_replace: false,
        only_listed_reactions: false,
        can_see_readers: row.from_me && !channel,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Another message read is another receipt: by its first id.
    #[test]
    fn a_read_receipt_names_the_newest_message_first() {
        let read = |ids: &[(&str, i64, &str)]| {
            let named = |(who, ts, id): &(&str, i64, &str)| (who.to_string(), *ts, id.to_string());
            newest_first(ids.iter().map(named).collect())
        };
        let page = [("a", 1, "1"), ("b", 2, "2"), ("a", 3, "3"), ("a", 3, "4")];
        let of = |who: &str, ids: &[&str]| {
            let ids = ids.iter().map(ToString::to_string).collect::<Vec<_>>();
            (who.to_owned(), ids)
        };
        assert_eq!(read(&page[..3]), [of("a", &["3", "1"]), of("b", &["2"])]);
        assert_eq!(read(&page), [of("a", &["4", "3", "1"]), of("b", &["2"])]);
    }

    #[test]
    fn a_message_offers_what_its_author_can_do() {
        let row = |from_me: bool, body: wa::Message| MessageRow {
            chat: "316@s.whatsapp.net".into(),
            id: "3EB0".into(),
            sender: String::new(),
            from_me,
            ts: 1_000,
            receipt: Receipt::None,
            edited_text: None,
            deleted: false,
            server_id: None,
            body: codec::message_to_vec(&body),
        };
        let of = |row: &MessageRow, now| {
            let actions = actions_on(row, now);
            assert!(actions.can_delete_for_self && !actions.reactions.is_empty());
            (actions.can_edit, actions.can_delete_for_all)
        };
        let mine = row(true, wa::Message::text("hi"));
        assert_eq!(of(&mine, 1_000 + EDIT_WINDOW), (true, true));
        assert_eq!(of(&mine, 1_001 + EDIT_WINDOW), (false, true));
        let theirs = row(false, wa::Message::text("hi"));
        assert_eq!(of(&theirs, 1_000), (false, false));
        let mut photo = wa::Message::default();
        photo.image_message = whatsapp_rust::waproto::protobuf::MessageField::some(
            wa::message::ImageMessage::default(),
        );
        assert_eq!(of(&row(true, photo), 1_000), (true, true));
    }

    fn media(kind: MediaKind, mime: &str, name: &str) -> Media {
        Media {
            kind,
            mime: mime.into(),
            size: 0,
            width: 0,
            height: 0,
            duration: 0,
            name: name.into(),
            thumbnail: None,
            waveform: Vec::new(),
            view_once: false,
            set: None,
        }
    }

    #[test]
    fn download_names() {
        assert_eq!(
            file_name("ABC", &media(MediaKind::Photo, "image/jpeg", "")),
            "ABC.jpg"
        );
        assert_eq!(
            file_name(
                "ABC",
                &media(MediaKind::Voice, "audio/ogg; codecs=opus", "")
            ),
            "ABC.ogg"
        );
        assert_eq!(
            file_name(
                "ABC",
                &media(MediaKind::Document, "application/pdf", "../../etc/passwd")
            ),
            "ABC-_.._etc_passwd"
        );
        assert_eq!(mime_of("Report.PDF"), "application/pdf");
        assert_eq!(
            dialog_id("+1 555 222-3333").as_deref(),
            Some("15552223333@s.whatsapp.net")
        );
        assert_eq!(dialog_id("none"), None);
        assert_eq!(mime_of("noext"), "application/octet-stream");
    }
}
