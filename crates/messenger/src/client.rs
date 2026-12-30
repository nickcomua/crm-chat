//! One Messenger account: the mailbox and the encrypted chats together,
//! behind one API in the page's words.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crm_chat_core::{Said, Talk, Talked};
use crm_chat_network::pace::PAGE_LASTS;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

use crate::backup::{Backup, BackupError, Method, Service, Status};
use crate::bootstrap::PageConfig;
use crate::diag::diag;
use crate::e2ee::client::{E2ee, E2eeOptions};
use crate::e2ee::media::MediaType;
use crate::e2ee::payload::{Outgoing, UploadedMedia};
use crate::kept::{chat_list, readable, Overview, Undo};
use crate::mailbox::{Mailbox, Remove, Shelf};
use crate::meta::graphql::{GraphQl, PageTokens};
use crate::meta::http::{Fetch, Http, Report};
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

/// How long after the sending Messenger takes an edit.
const EDIT_WINDOW_MS: i64 = 15 * 60 * 1000;

/// Whether an encrypted dialog's message may be edited (`edit`) or unsent
/// now (`now_ms`): only this account's own, kept here, and an edit within
/// fifteen minutes of the sending.
fn own_message(found: Option<&Message>, now_ms: i64, edit: bool) -> Result<(), Error> {
    let message = found.ok_or(Error::Refused(
        "this message is not kept on this device, so it cannot be changed from here",
    ))?;
    if !message.outgoing {
        return Err(Error::Refused("only your own messages can be changed"));
    }
    if message.deleted {
        return Err(Error::Refused("this message was unsent"));
    }
    if edit && now_ms > message.timestamp_ms + EDIT_WINDOW_MS {
        return Err(Error::Refused(
            "Messenger takes edits within fifteen minutes of the sending",
        ));
    }
    Ok(())
}

/// What Messenger allows for a message: one's own can be edited for a while
/// and unsent, always for everyone.
pub(crate) fn actions_on(message: &Message, now_ms: i64) -> crm_chat_core::MessageActions {
    crm_chat_core::MessageActions {
        can_edit: message.media.is_empty() && own_message(Some(message), now_ms, true).is_ok(),
        can_delete_for_all: own_message(Some(message), now_ms, false).is_ok(),
        can_delete_for_self: false,
        can_reply: true,
        can_translate: false,
        can_pin: false,
        goes_with: Vec::new(),
        reactions: crm_chat_network::usual_reactions(),
        can_replace: false,
        only_listed_reactions: false,
        can_see_readers: false,
    }
}

#[cfg(test)]
mod own_message_tests {
    use super::*;

    #[test]
    fn only_this_accounts_kept_messages_change_and_edits_within_fifteen_minutes() {
        let mine = Message {
            id: "1".into(),
            chat_id: ChatId::encrypted_dialog("7"),
            sender_id: "9".into(),
            outgoing: true,
            timestamp_ms: 1_000_000,
            text: "hi".into(),
            media: Vec::new(),
            reply_to: None,
            reactions: Vec::new(),
            edited: false,
            deleted: false,
            service: false,
            unreadable: false,
            shared: false,
            location: None,
            contacts: Vec::new(),
        };
        let later = mine.timestamp_ms + EDIT_WINDOW_MS;
        assert!(own_message(Some(&mine), later, true).is_ok());
        assert!(own_message(Some(&mine), later + 1, true).is_err());
        // Unsending has no window.
        assert!(own_message(Some(&mine), later * 2, false).is_ok());
        let theirs = Message {
            outgoing: false,
            ..mine.clone()
        };
        assert!(own_message(Some(&theirs), mine.timestamp_ms, false).is_err());
        let unsent = Message {
            deleted: true,
            ..mine
        };
        assert!(own_message(Some(&unsent), 0, true).is_err());
        // The page offers just that.
        let of = |message: &Message, now| {
            let actions = actions_on(message, now);
            assert!(!actions.can_delete_for_self && !actions.reactions.is_empty());
            (actions.can_edit, actions.can_delete_for_all)
        };
        assert_eq!(of(&unsent, 0), (false, false));
        assert_eq!(of(&theirs, later), (false, false));
        let mine = Message {
            deleted: false,
            ..unsent
        };
        assert_eq!(of(&mine, later), (true, true));
        assert_eq!(of(&mine, later + 1), (false, true));
        assert!(own_message(None, 0, false).is_err());
    }
}

/// What connections of an account start from, and what outlives them: the
/// messages page as this client has it open, and the mailbox as the gateway
/// last had it. A new connection from it costs two sockets; making one
/// costs a page load ([`Base::load`]), a full reload.
#[derive(Clone)]
pub struct Base {
    session: Session,
    http: Http,
    gateway: url::Url,
    /// When the page was loaded, in Unix seconds.
    loaded_at: i64,
    page: PageConfig,
    graphql: Arc<GraphQl>,
    shelf: Shelf,
}

/// The page kept in the account's directory (`page.json`, private like the
/// session: it holds the page's tokens), so that a new start of the app
/// goes on from it, as a browser's tab does after the computer slept.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OpenPage {
    loaded_at: i64,
    /// How far the request counter (`__req`) is.
    made: u32,
    page: PageConfig,
}

const PAGE: &str = "page.json";

/// The page in `dir` stopped working: the next connection loads another.
pub(crate) fn forget_page(dir: &Path) {
    let _ = std::fs::remove_file(dir.join(PAGE));
}

impl Base {
    fn saved(dir: &Path) -> Result<Session, Error> {
        Session::load(dir)?.ok_or_else(|| Error::Session("no saved login: log in first".to_owned()))
    }

    /// Loads the messages page with the login saved in `dir`, at `now`.
    pub(crate) async fn load(dir: &Path, now: i64) -> Result<Self, Error> {
        let origin = url::Url::parse("https://www.facebook.com/").expect("a fixed URL parses");
        let gateway = url::Url::parse(crate::mailbox::GATEWAY).expect("a fixed URL parses");
        Self::load_at(dir, origin, gateway, now).await
    }

    /// [`load`](Self::load), with Facebook's site and gateway at these
    /// addresses.
    pub(crate) async fn load_at(
        dir: &Path,
        origin: url::Url,
        gateway: url::Url,
        now: i64,
    ) -> Result<Self, Error> {
        let session = Self::saved(dir)?;
        let http = Http::new(session.cookies.clone(), session.identity.clone(), origin)?;
        let page = step("the messages page", PageConfig::load(&http).await)?;
        if page.user_id != session.user_id {
            let other = "the cookies belong to another account".to_owned();
            return step("the messages page", Err(Error::LoggedOut(other)));
        }
        let base = Self::new(session, http, gateway, now, page, 1);
        base.keep(dir)?;
        Ok(base)
    }

    /// The page an earlier run kept in `dir`, asking nobody. `None` when
    /// there is none, or it is another user's or a day old.
    pub(crate) fn kept(dir: &Path, now: i64) -> Result<Option<Self>, Error> {
        let origin = url::Url::parse("https://www.facebook.com/").expect("a fixed URL parses");
        let gateway = url::Url::parse(crate::mailbox::GATEWAY).expect("a fixed URL parses");
        Self::kept_at(dir, origin, gateway, now)
    }

    pub(crate) fn kept_at(
        dir: &Path,
        origin: url::Url,
        gateway: url::Url,
        now: i64,
    ) -> Result<Option<Self>, Error> {
        let session = Self::saved(dir)?;
        let open = std::fs::read(dir.join(PAGE))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<OpenPage>(&bytes).ok())
            .filter(|open| open.page.user_id == session.user_id);
        let Some(open) = open else {
            return Ok(None);
        };
        let http = Http::new(session.cookies.clone(), session.identity.clone(), origin)?;
        let base = Self::new(session, http, gateway, open.loaded_at, open.page, open.made);
        Ok(base.fresh(now).then_some(base))
    }

    #[cfg(test)]
    pub(crate) fn parts(&self) -> (&Http, &PageConfig, &Shelf) {
        (&self.http, &self.page, &self.shelf)
    }

    /// A page nobody loaded, as `load` keeps it.
    #[cfg(test)]
    pub(crate) fn made_up(dir: &Path, now: i64, page: PageConfig) -> Result<Self, Error> {
        let session = Self::saved(dir)?;
        let nowhere = url::Url::parse("http://127.0.0.1:9/").expect("a fixed URL parses");
        let http = Http::new(
            session.cookies.clone(),
            session.identity.clone(),
            nowhere.clone(),
        )?;
        let base = Self::new(session, http, nowhere, now, page, 1);
        base.keep(dir)?;
        Ok(base)
    }

    fn new(
        session: Session,
        http: Http,
        gateway: url::Url,
        loaded_at: i64,
        page: PageConfig,
        made: u32,
    ) -> Self {
        let tokens = PageTokens {
            user_id: page.user_id.clone(),
            dtsg: page.dtsg.clone(),
            lsd: page.lsd.clone(),
            revision: page.revision,
            haste_session: page.haste_session.clone(),
            hsi: page.hsi.clone(),
            spin_t: page.spin_t,
        };
        let graphql = Arc::new(GraphQl::new(http.clone(), tokens).going_on(made));
        Self {
            session,
            http,
            gateway,
            loaded_at,
            page,
            graphql,
            shelf: Shelf::default(),
        }
    }

    /// Whether the page is young enough for another connection.
    pub(crate) fn fresh(&self, now: i64) -> bool {
        u64::try_from(now - self.loaded_at)
            .is_ok_and(|age| std::time::Duration::from_secs(age) < PAGE_LASTS)
    }

    /// Waits until Facebook wants the person to do something, at this page.
    pub(crate) async fn asked(&self) -> String {
        self.graphql.asked().await
    }

    /// The encrypted chats' server did not take the page's token: the next
    /// connection asks for another.
    pub(crate) fn forget_token(&mut self) {
        self.page.cat = None;
    }

    /// Keeps the page, and the cookies Facebook refreshed.
    fn keep(&self, dir: &Path) -> Result<(), Error> {
        crate::store::write_newest(&Session::path(dir), || {
            let mut session = self.session.clone();
            session.cookies = self.http.cookies();
            Some(session.bytes())
        })?;
        crate::store::write_newest(&dir.join(PAGE), || {
            let open = OpenPage {
                loaded_at: self.loaded_at,
                made: self.graphql.made(),
                page: self.page.clone(),
            };
            Some(serde_json::to_vec(&open).expect("a page serializes"))
        })
    }
}

/// A logged-in Messenger account.
pub struct Client {
    dir: PathBuf,
    base: Base,
    mailbox: Mailbox,
    e2ee: E2ee,
    backup: Backup,
}

/// How much of an encrypted chat is read back to find out what was said.
const TALK_PAGES: usize = 3;
const TALK_PAGE: usize = 40;

impl Client {
    /// Opens the account saved in `dir` (`session.json` from the login),
    /// syncs the mailbox and connects the encrypted-chat device. Events
    /// arrive on the returned channel.
    pub async fn open(
        dir: &Path,
        options: ClientOptions,
    ) -> Result<(Client, mpsc::UnboundedReceiver<Event>), Error> {
        let now = crm_chat_network::pace::wall_clock()();
        Self::connect(dir, Base::load(dir, now).await?, options).await
    }

    /// Connects from `base`: the gateway, going on from the mailbox as it
    /// stands, and the encrypted-chat device.
    pub(crate) async fn connect(
        dir: &Path,
        base: Base,
        options: ClientOptions,
    ) -> Result<(Client, mpsc::UnboundedReceiver<Event>), Error> {
        let (http, page) = (&base.http, &base.page);
        let mut state = ClientState::load(dir);
        if state.gateway_device_id.is_empty() {
            state.gateway_device_id = uuid::Uuid::new_v4().to_string();
        }
        base.shelf
            .remember_names(Overview::load(dir, &page.user_id).names);
        let (events, events_rx) = mpsc::unbounded_channel();
        let mailbox = Mailbox::start(
            http,
            page,
            &base.gateway,
            &state.gateway_device_id,
            &base.shelf,
            events.clone(),
        )
        .await;
        let mailbox = step("the chat list", mailbox)?;
        let half_open = Undo::new({
            let mailbox = mailbox.clone();
            move || mailbox.close()
        });
        let e2ee = E2ee::connect(
            http,
            &base.graphql,
            page,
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
            base,
            mailbox,
            e2ee,
            backup: Backup::new(dir),
        };
        client.base.keep(dir)?;
        client.overview().save(dir)?;
        Ok((client, events_rx))
    }

    /// This account's Facebook id.
    pub fn user_id(&self) -> &str {
        &self.base.page.user_id
    }

    /// This account's name.
    pub fn name(&self) -> &str {
        &self.base.page.name
    }

    /// A person's name, when the mailbox knows them.
    pub fn person_name(&self, user_id: &str) -> Option<String> {
        if user_id == self.user_id() {
            return Some(self.name().to_owned());
        }
        self.mailbox.contact_name(user_id)
    }

    /// The people of the encrypted dialogs whose names nobody told yet, the
    /// newest dialog's first: the server need not list such a chat.
    pub(crate) fn nameless(&self) -> Vec<String> {
        let mut recent = self.e2ee.recent();
        recent.sort_by_key(|recent| std::cmp::Reverse(recent.last.timestamp_ms));
        recent
            .iter()
            .filter_map(|recent| recent.chat.encrypted_user())
            .filter(|user| self.person_name(user).is_none())
            .map(str::to_owned)
            .collect()
    }

    /// Asks Messenger for someone's name.
    pub(crate) async fn ask_name(&self, user_id: &str) -> Result<(), Error> {
        self.mailbox.ask_contact(user_id).await
    }

    /// Tells Facebook where this account's pushes go (`push`).
    pub(crate) async fn register_push(
        &self,
        address: &crm_chat_core::WebPushAddress,
    ) -> Result<(), Error> {
        crate::push::register(&self.base.http, &self.base.graphql, address).await?;
        self.e2ee.register_push(address).await
    }

    /// The encrypted-chat device number of this client.
    pub fn device(&self) -> u16 {
        self.e2ee.device()
    }

    /// Disconnects, and saves what the next run starts from.
    /// The page's GraphQL, for the facebook.com calls of `crate::people`.
    pub(crate) fn graphql(&self) -> &GraphQl {
        &self.base.graphql
    }

    pub fn close(&self) -> Result<(), Error> {
        self.mailbox.close();
        self.e2ee.close();
        self.base.keep(&self.dir)?;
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

    /// Who is in a chat, as the mailbox lists them.
    pub fn members(&self, chat: &ChatId) -> Vec<crate::mailbox::Member> {
        self.mailbox.members(chat)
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
    /// The encrypted chats' messages, which only this device keeps.
    pub(crate) fn encrypted(&self) -> &std::sync::Mutex<crate::e2ee::history::History> {
        self.e2ee.kept()
    }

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

    /// Whether this account ever wrote in a chat (`Network::talk`). An
    /// encrypted chat's messages are only on this device: they are all of it
    /// once the backup was read to its beginning.
    pub(crate) async fn talk(&self, chat: &ChatId) -> Result<Talked, Error> {
        if let Some(key) = chat.thread_key() {
            return Ok(self.mailbox.talk(key).await);
        }
        let Some(peer) = chat.encrypted_user() else {
            return Ok(Talk::Unknown.into());
        };
        let mut before = None;
        for _ in 0..TALK_PAGES {
            let (mut said, mut whole) = self.encrypted_said(chat);
            // What was written before the chat was encrypted is a thread of
            // its own.
            let plain = peer.parse().ok().and_then(|key| self.mailbox.said(key));
            if let Some((plain, all)) = plain {
                said.extend(plain);
                whole &= all;
            }
            let talked = Talked::of(said, whole);
            if talked.talk != Talk::Unknown
                || whole
                || crate::backup::ready_device(&self.dir).is_none()
            {
                return Ok(talked);
            }
            let page = self.history(chat, before.as_ref(), TALK_PAGE).await?;
            let Some(oldest) = page.messages.last() else {
                break;
            };
            before = Some(HistoryCursor {
                timestamp_ms: oldest.timestamp_ms,
                message_id: oldest.id.clone(),
            });
        }
        Ok(Talk::Unknown.into())
    }

    fn encrypted_said(&self, chat: &ChatId) -> (Vec<Said>, bool) {
        let kept = self.e2ee.kept();
        let kept = kept.lock().unwrap_or_else(|poison| poison.into_inner());
        let me = self.user_id();
        let said = kept.page(chat, None, usize::MAX).messages;
        let said = said.iter().map(|message| {
            if message.service {
                Said::Service
            } else if message.outgoing || message.reactions.iter().any(|by| by.sender_id == me) {
                Said::Ours
            } else if message.unreadable && message.sender_id.is_empty() {
                Said::Unclear
            } else if message.shared || crm_chat_core::only_links(&message.text) {
                Said::Shared
            } else {
                Said::Theirs
            }
        });
        let whole = crate::backup::ready_device(&self.dir)
            .is_some_and(|device| kept.reach(chat, &device).done);
        (said.collect(), whole)
    }

    fn backup_service(&self) -> Service<'_> {
        Service {
            graphql: &self.base.graphql,
            app_id: &self.base.page.app_id,
            registration_id: self.base.page.session_id.as_deref(),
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
        if let Some(key) = chat.thread_key() {
            return self.mailbox.send_text(key, text, reply_to).await;
        }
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

    /// Sends a photo, video, voice message, audio or file; a big one tells
    /// `report` how far its upload is.
    pub async fn send_media(
        &self,
        chat: &ChatId,
        upload: Upload<'_>,
        reply_to: Option<&str>,
        report: Report,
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
        let (encrypted, object_id) = crate::e2ee::media::upload(
            &self.base.http,
            &self.base.graphql,
            upload.bytes,
            media_type,
            report,
        )
        .await?;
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

    /// The file of a mailbox message with an address other than `expired`:
    /// the one an answer brought meanwhile, or the one the server gives now.
    pub async fn fresh_media(&self, message_id: &str, expired: &MediaSource) -> Option<Media> {
        let fresh = |message: Option<Message>| {
            let media = message?.media.into_iter().next()?;
            (media.source != *expired).then_some(media)
        };
        if let Some(media) = fresh(self.mailbox.message(message_id)) {
            return Some(media);
        }
        fresh(self.mailbox.asked_anew(message_id).await)
    }

    /// The bytes of a message's file; `report` is told how far they are.
    pub async fn download(&self, media: &Media, report: &Report) -> Result<Vec<u8>, Error> {
        match &media.source {
            MediaSource::Encrypted(encrypted) => {
                crate::e2ee::media::download(&self.base.http, encrypted, report).await
            }
            MediaSource::Url { url } => {
                let url = url::Url::parse(url)
                    .map_err(|e| Error::Protocol(format!("bad media URL: {e}")))?;
                let response = self
                    .base
                    .http
                    .get_reporting(url, Fetch::Media, report)
                    .await?;
                if response.status != 200 {
                    return Err(Error::Status {
                        what: "the file",
                        status: response.status,
                    });
                }
                Ok(response.body.to_vec())
            }
        }
    }

    /// The mailbox thread a chat's tasks act on: a mailbox chat's own, or
    /// an encrypted chat's in the encrypted chats' metadata.
    fn thread(&self, chat: &ChatId) -> Result<i64, Error> {
        self.mailbox.thread_of(chat).ok_or(Error::Refused(
            "Messenger has not listed this chat yet: try again in a moment",
        ))
    }

    /// Deletes a chat from this account's list, and what this device keeps
    /// of it. The other side keeps theirs.
    pub async fn delete_chat(&self, chat: &ChatId) -> Result<(), Error> {
        let key = self.thread(chat)?;
        self.mailbox.remove_thread(key, Remove::Delete).await?;
        if chat.transport() == Transport::Encrypted {
            self.e2ee.forget(chat);
        }
        Ok(())
    }

    /// Moves a chat to the archive, or back to the inbox.
    pub async fn set_archived(&self, chat: &ChatId, archived: bool) -> Result<(), Error> {
        let key = self.thread(chat)?;
        if archived {
            self.mailbox.remove_thread(key, Remove::Archive).await
        } else {
            self.mailbox.unarchive(key).await
        }
    }

    /// Mutes a chat until it is unmuted, or unmutes it.
    pub async fn set_muted(&self, chat: &ChatId, muted: bool) -> Result<(), Error> {
        let key = self.thread(chat)?;
        self.mailbox.mute(key, if muted { -1 } else { 0 }).await
    }

    /// Marks a whole chat read, or unread as "Mark as unread" does.
    pub async fn set_read(&self, chat: &ChatId, read: bool) -> Result<(), Error> {
        let key = self.thread(chat)?;
        if !read {
            return self.mailbox.mark_unread(key).await;
        }
        if let Some(peer) = chat.encrypted_user() {
            // The other person hears it as they hear any read.
            let ids: Vec<String> = self
                .e2ee
                .history(chat, None, 1)
                .messages
                .into_iter()
                .map(|m| m.id)
                .collect();
            self.e2ee.mark_read(peer, &ids);
        }
        self.mailbox.mark_all_read(key).await
    }

    /// Tells a chat this account is typing, or stopped: an encrypted dialog
    /// over the encrypted chats' socket, as Messenger does.
    pub fn typing(&self, chat: &ChatId, typing: bool) -> Result<(), Error> {
        if chat.transport() == Transport::Encrypted {
            if let Some(peer) = chat.encrypted_user() {
                self.e2ee.typing(peer, typing);
            }
            return Ok(());
        }
        let key = self.thread(chat)?;
        self.mailbox.typing(key, typing)
    }

    /// Tells the encrypted chats' server that this device is in use, or not.
    pub fn set_available(&self, available: bool) {
        self.e2ee.set_available(available);
    }

    /// A message kept here, in either kind of chat.
    pub fn message(&self, chat: &ChatId, message_id: &str) -> Option<Message> {
        match chat.thread_key() {
            Some(_) => self.mailbox.message(message_id),
            None => self.e2ee.message(chat, message_id),
        }
    }

    /// Edits one of this account's texts: in a mailbox chat by the web
    /// client's task, in an encrypted dialog by an encrypted edit message.
    pub async fn edit(
        &self,
        chat: &ChatId,
        message_id: &str,
        text: &str,
    ) -> Result<Message, Error> {
        if chat.thread_key().is_some() {
            return self.mailbox.edit(message_id, text).await;
        }
        let peer = Self::peer(chat)?;
        let found = self.e2ee.message(chat, message_id);
        own_message(
            found.as_ref(),
            crate::meta::cookies::unix_now() * 1000,
            true,
        )?;
        let chat_jid = format!("{peer}@msgr");
        self.e2ee
            .send(
                peer,
                Outgoing::Edit {
                    target: message_id,
                    chat_jid: &chat_jid,
                    text,
                },
                None,
            )
            .await?;
        self.e2ee
            .message(chat, message_id)
            .ok_or(Error::Refused("the edited message is not kept here"))
    }

    /// Unsends messages of this account's for everyone: in a mailbox chat
    /// by the web client's task, in an encrypted dialog by an encrypted
    /// revoke.
    pub async fn unsend(&self, chat: &ChatId, message_ids: &[String]) -> Result<(), Error> {
        if let Some(key) = chat.thread_key() {
            for id in message_ids {
                self.mailbox.unsend(key, id).await?;
            }
            return Ok(());
        }
        let peer = Self::peer(chat)?;
        let now = crate::meta::cookies::unix_now() * 1000;
        for id in message_ids {
            own_message(self.e2ee.message(chat, id).as_ref(), now, false)?;
        }
        let chat_jid = format!("{peer}@msgr");
        for id in message_ids {
            self.e2ee
                .send(
                    peer,
                    Outgoing::Revoke {
                        target: id,
                        chat_jid: &chat_jid,
                    },
                    None,
                )
                .await?;
        }
        Ok(())
    }

    /// The chats among the message requests.
    pub fn requests(&self) -> Vec<Chat> {
        self.mailbox.requests()
    }

    /// Accepts a message request, or turns it down: the chat goes, and its
    /// sender is not told.
    pub async fn answer_request(&self, chat: &ChatId, accept: bool) -> Result<(), Error> {
        let key = self.thread(chat)?;
        if accept {
            self.mailbox.accept_request(key).await
        } else {
            self.mailbox.remove_thread(key, Remove::Ignore).await
        }
    }

    /// Leaves a group of the mailbox.
    pub async fn leave_group(&self, chat: &ChatId) -> Result<(), Error> {
        let Some(key) = chat.thread_key() else {
            return Err(Error::Refused(
                "Messenger leaves groups that are not end-to-end encrypted only here",
            ));
        };
        self.mailbox.leave_group(key).await
    }

    /// Marks these messages read: at the server in the mailbox's chats, and
    /// with the other person of an encrypted dialog.
    pub fn mark_read(&self, chat: &ChatId, message_ids: &[String]) -> Result<(), Error> {
        if let Some(key) = chat.thread_key() {
            self.mailbox.mark_read(key, message_ids);
            return Ok(());
        }
        let peer = Self::peer(chat)?;
        if let Some(key) = self.mailbox.thread_of(chat) {
            self.mailbox.unmark(key);
        }
        self.e2ee.mark_read(peer, message_ids);
        Ok(())
    }
}
