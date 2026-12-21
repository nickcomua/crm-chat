//! One Messenger account: the mailbox and the encrypted chats together,
//! behind one API in the page's words.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

use crate::backup::{Backup, BackupError, Method, Service, Status};
use crate::bootstrap::PageConfig;
use crate::diag::diag;
use crate::e2ee::client::{E2ee, E2eeOptions};
use crate::e2ee::media::MediaType;
use crate::e2ee::payload::{Outgoing, UploadedMedia};
use crate::kept::{chat_list, readable, Overview, Undo};
use crate::mailbox::Mailbox;
use crate::meta::graphql::{GraphQl, PageTokens};
use crate::meta::http::{Fetch, Http};
use crate::types::{
    Chat, ChatId, Event, HistoryCursor, HistoryPage, Media, MediaKind, MediaSource, Message,
    ReplyTo, Transport,
};
use crate::{Error, Session};

pub use crate::e2ee::client::ReceiptPolicy;

/// How the client behaves.
#[derive(Debug, Clone, Default)]
pub struct ClientOptions {
    /// Which chats get delivery receipts from the encrypted-chat device.
    pub receipts: ReceiptPolicy,
}

/// What the client keeps between runs besides the login and the device.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClientState {
    /// The gateway's device id for this client (a UUID).
    gateway_device_id: String,
}

/// A step of opening the account: says in the log that it failed, and why.
fn step<T>(what: &str, done: Result<T, Error>) -> Result<T, Error> {
    if let Err(error) = &done {
        diag!("opening: {what}: {}", error.reason());
    }
    done
}

const STATE_FILE: &str = "state.json";

impl ClientState {
    fn load(dir: &Path) -> Self {
        std::fs::read(dir.join(STATE_FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    fn save(&self, dir: &Path) -> Result<(), Error> {
        let bytes = serde_json::to_vec_pretty(self).expect("state serializes");
        crate::store::write_private(&dir.join(STATE_FILE), &bytes)
    }
}

/// A file to send.
pub struct Upload<'a> {
    pub kind: MediaKind,
    pub bytes: &'a [u8],
    pub name: &'a str,
    pub mime: &'a str,
    pub width: u32,
    pub height: u32,
    pub seconds: u32,
    /// Sent with the file where Messenger takes one (a photo or a
    /// video, [`takes_caption`]); "" for none.
    pub caption: &'a str,
}

/// Whether Messenger sends a caption with a file of this kind: with a photo
/// or a video. Other files go without, and a caption as a message of its own.
pub fn takes_caption(kind: MediaKind) -> bool {
    matches!(
        kind,
        MediaKind::Photo | MediaKind::Video | MediaKind::Animation
    )
}

/// A logged-in Messenger account.
pub struct Client {
    dir: PathBuf,
    session: Session,
    http: Http,
    page: PageConfig,
    graphql: GraphQl,
    mailbox: Mailbox,
    e2ee: E2ee,
    backup: Backup,
}

impl Client {
    /// Opens the account saved in `dir` (`session.json` from the login),
    /// syncs the mailbox and connects the encrypted-chat device. Events
    /// arrive on the returned channel.
    pub async fn open(
        dir: &Path,
        options: ClientOptions,
    ) -> Result<(Client, mpsc::UnboundedReceiver<Event>), Error> {
        let session = Session::load(dir)?
            .ok_or_else(|| Error::Session("no saved login: log in first".to_owned()))?;
        let http = Http::new(
            session.cookies.clone(),
            session.identity.clone(),
            url::Url::parse("https://www.facebook.com/").expect("a fixed URL parses"),
        )?;
        let page = step("the messages page", PageConfig::load(&http).await)?;
        if page.user_id != session.user_id {
            let other = "the cookies belong to another account".to_owned();
            return step("the messages page", Err(Error::LoggedOut(other)));
        }
        let graphql = GraphQl::new(
            http.clone(),
            PageTokens {
                user_id: page.user_id.clone(),
                dtsg: page.dtsg.clone(),
                lsd: page.lsd.clone(),
                revision: page.revision,
                haste_session: page.haste_session.clone(),
                hsi: page.hsi.clone(),
                spin_t: page.spin_t,
            },
        );
        let mut state = ClientState::load(dir);
        if state.gateway_device_id.is_empty() {
            state.gateway_device_id = uuid::Uuid::new_v4().to_string();
        }
        let (events, events_rx) = mpsc::unbounded_channel();
        let mailbox = Mailbox::start(&http, &page, &state.gateway_device_id, events.clone()).await;
        let mailbox = step("the chat list", mailbox)?;
        let half_open = Undo::new({
            let mailbox = mailbox.clone();
            move || mailbox.close()
        });
        let e2ee = E2ee::connect(
            &http,
            &graphql,
            &page,
            dir,
            events,
            E2eeOptions {
                receipts: options.receipts,
            },
        )
        .await;
        let e2ee = step("the encrypted chats", e2ee)?;
        half_open.done();
        let counts = mailbox.counts();
        diag!(
            "connected: {} chats listed, {} of them encrypted{}; {} not listed",
            counts.listed,
            counts.encrypted,
            if counts.encrypted_synced {
                ""
            } else {
                " (their list has not come)"
            },
            counts.left_out,
        );
        state.save(dir)?;
        let client = Client {
            dir: dir.to_owned(),
            session,
            http,
            page,
            graphql,
            mailbox,
            e2ee,
            backup: Backup::new(dir),
        };
        client.save_cookies()?;
        client.overview().save(dir)?;
        Ok((client, events_rx))
    }

    /// This account's Facebook id.
    pub fn user_id(&self) -> &str {
        &self.page.user_id
    }

    /// This account's name.
    pub fn name(&self) -> &str {
        &self.page.name
    }

    /// A person's name, when the mailbox knows them.
    pub fn person_name(&self, user_id: &str) -> Option<String> {
        if user_id == self.user_id() {
            return Some(self.name().to_owned());
        }
        self.mailbox.contact_name(user_id)
    }

    /// Tells Facebook where this account's pushes go (`push`).
    pub(crate) async fn register_push(
        &self,
        address: &crm_chat_core::WebPushAddress,
    ) -> Result<(), Error> {
        crate::push::register(&self.http, &self.graphql, address).await?;
        self.e2ee.register_push(address).await
    }

    /// The encrypted-chat device number of this client.
    pub fn device(&self) -> u16 {
        self.e2ee.device()
    }

    /// Keeps the cookies Facebook refreshed.
    fn save_cookies(&self) -> Result<(), Error> {
        let mut session = self.session.clone();
        session.cookies = self.http.cookies();
        session.save(&self.dir)
    }

    /// Disconnects, and saves what the next run starts from.
    pub fn close(&self) -> Result<(), Error> {
        self.mailbox.close();
        self.e2ee.close();
        self.save_cookies()?;
        self.overview().save(&self.dir)
    }

    /// Closes both sockets and nothing else, as a lost network would end
    /// them: the account notices, and connects again by itself.
    #[cfg(feature = "testing")]
    pub(crate) fn drop_connections(&self) {
        self.close_sockets();
    }

    /// Closes both sockets: the device's network changed, and they may
    /// lead nowhere now. The account connects again.
    pub(crate) fn close_sockets(&self) {
        self.mailbox.close();
        self.e2ee.close();
    }

    /// The chat list: every chat the server tells of, and the encrypted
    /// dialogs this device has messages of, newest first.
    pub fn chats(&self) -> Vec<Chat> {
        chat_list(self.mailbox.chats(), self.e2ee.recent(), |id| {
            self.mailbox.contact_name(id)
        })
    }

    /// What to show of the account before the next connect.
    fn overview(&self) -> Overview {
        Overview {
            user_id: self.user_id().to_owned(),
            name: self.name().to_owned(),
            chats: self.mailbox.chats(),
            names: self.mailbox.names(),
        }
    }

    /// A page of a chat's history, newest first.
    pub async fn history(
        &self,
        chat: &ChatId,
        before: Option<&HistoryCursor>,
        limit: usize,
    ) -> Result<HistoryPage, Error> {
        match chat.transport() {
            Transport::Mailbox => {
                let key = chat
                    .thread_key()
                    .ok_or_else(|| Error::Protocol(format!("not a mailbox chat: {chat}")))?;
                self.mailbox.history(key, before, limit).await
            }
            Transport::Encrypted => {
                readable(chat)?;
                let page = self.e2ee.history(chat, before, limit);
                if !page.messages.is_empty() {
                    return Ok(page);
                }
                let older = self
                    .backup
                    .older(&self.backup_service(), self.e2ee.kept(), chat, before)
                    .await;
                match older {
                    // What came from a backup that is gone stays here.
                    Ok(()) | Err(BackupError::Gone) => Ok(self.e2ee.history(chat, before, limit)),
                    Err(error) => Err(error.into()),
                }
            }
        }
    }

    fn backup_service(&self) -> Service<'_> {
        Service {
            graphql: &self.graphql,
            app_id: &self.page.app_id,
            registration_id: self.page.session_id.as_deref(),
        }
    }

    /// Asks Messenger whether the encrypted chats have a backup with a PIN,
    /// and how many attempts are left. Changes nothing.
    pub async fn backup_check(&self) -> Result<Status, BackupError> {
        self.backup.check(&self.backup_service()).await
    }

    /// Opens the backup and adds this device to it: one attempt, never
    /// repeated. Older messages then come with [`Client::history`].
    pub async fn backup_restore(&self, method: Method) -> Result<(), BackupError> {
        let identity = self.e2ee.identity().ok_or(BackupError::Storage)?;
        self.backup
            .restore(&self.backup_service(), &identity, method)
            .await
    }

    /// The other person of an encrypted dialog.
    fn peer(chat: &ChatId) -> Result<&str, Error> {
        chat.encrypted_user().ok_or_else(|| {
            Error::Protocol(format!(
                "sending is implemented for encrypted dialogs; {chat} is not one"
            ))
        })
    }

    /// The reply reference for a message of this chat.
    fn reply_ref(&self, chat: &ChatId, message_id: &str) -> ReplyTo {
        let found = self.e2ee.message(chat, message_id);
        ReplyTo {
            message_id: message_id.to_owned(),
            sender_id: found.as_ref().map(|m| m.sender_id.clone()),
            text: found.map(|m| m.text).filter(|t| !t.is_empty()),
        }
    }

    /// Sends text, as a reply to `reply_to` when given.
    pub async fn send_text(
        &self,
        chat: &ChatId,
        text: &str,
        reply_to: Option<&str>,
    ) -> Result<Message, Error> {
        let peer = Self::peer(chat)?;
        let reply = reply_to.map(|id| self.reply_ref(chat, id));
        self.e2ee
            .send(peer, Outgoing::Text(text), reply.as_ref())
            .await
    }

    /// Puts `emoji` on a message, or takes this account's reaction back.
    pub async fn react(
        &self,
        chat: &ChatId,
        message_id: &str,
        emoji: Option<&str>,
    ) -> Result<(), Error> {
        let peer = Self::peer(chat)?;
        let from_me = self
            .e2ee
            .message(chat, message_id)
            .map(|m| m.outgoing)
            .unwrap_or(false);
        let chat_jid = format!("{peer}@msgr");
        self.e2ee
            .send(
                peer,
                Outgoing::Reaction {
                    target: message_id,
                    target_from_me: from_me,
                    chat_jid: &chat_jid,
                    emoji,
                },
                None,
            )
            .await?;
        Ok(())
    }

    /// Sends a photo, video, voice message, audio or file.
    pub async fn send_media(
        &self,
        chat: &ChatId,
        upload: Upload<'_>,
        reply_to: Option<&str>,
    ) -> Result<Message, Error> {
        let peer = Self::peer(chat)?;
        // A GIF file is a picture to Messenger, and moves there.
        let kind = match upload.kind {
            MediaKind::Animation if upload.mime == "image/gif" => MediaKind::Photo,
            kind => kind,
        };
        let media_type = match kind {
            MediaKind::Photo => MediaType::Image,
            MediaKind::Video | MediaKind::Animation => MediaType::Video,
            MediaKind::Voice | MediaKind::Audio => MediaType::Audio,
            MediaKind::Document | MediaKind::Sticker => MediaType::Document,
        };
        let (encrypted, object_id) =
            crate::e2ee::media::upload(&self.http, &self.graphql, upload.bytes, media_type).await?;
        let uploaded = UploadedMedia {
            kind,
            direct_path: encrypted.direct_path.clone(),
            encrypted,
            object_id,
            size: upload.bytes.len() as u64,
            mime: upload.mime.to_owned(),
            name: upload.name.to_owned(),
            width: upload.width,
            height: upload.height,
            seconds: upload.seconds,
            key_timestamp: crate::meta::cookies::unix_now(),
            caption: if takes_caption(kind) {
                upload.caption.to_owned()
            } else {
                String::new()
            },
        };
        let reply = reply_to.map(|id| self.reply_ref(chat, id));
        self.e2ee
            .send(peer, Outgoing::Media(&uploaded), reply.as_ref())
            .await
    }

    /// The bytes of a message's file.
    pub async fn download(&self, media: &Media) -> Result<Vec<u8>, Error> {
        match &media.source {
            MediaSource::Encrypted(encrypted) => {
                crate::e2ee::media::download(&self.http, encrypted).await
            }
            MediaSource::Url { url } => {
                let url = url::Url::parse(url)
                    .map_err(|e| Error::Protocol(format!("bad media URL: {e}")))?;
                let response = self.http.get(url, Fetch::Media).await?;
                if response.status != 200 {
                    return Err(Error::Http(format!(
                        "the file answered HTTP {}",
                        response.status
                    )));
                }
                Ok(response.body.to_vec())
            }
        }
    }

    /// Tells the other person of an encrypted dialog that these messages
    /// were read.
    pub fn mark_read(&self, chat: &ChatId, message_ids: &[String]) -> Result<(), Error> {
        let peer = Self::peer(chat)?;
        self.e2ee.mark_read(peer, message_ids);
        Ok(())
    }
}
