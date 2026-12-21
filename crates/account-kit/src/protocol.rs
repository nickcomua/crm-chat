//! What a network's crate supplies: how to log in, and a connected client.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crm_chat_core::{Activity, MediaKind, Network};
pub use crm_chat_network::async_trait;
use crm_chat_network::paste::Wanted;
use crm_chat_network::{Error, LoginKind, LoginMethod, LoginPage, Result, WindowLogin};
use serde::{Deserialize, Serialize};
use tokio::sync::watch;

use crate::hub::Hub;
use crate::model::Message;

/// Whom a message can be deleted for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteScope {
    /// This account's devices only (or this device only).
    Me,
    /// Own messages for everyone; any message for this account.
    Everyone,
    /// Own messages, always for everyone; no others.
    Own,
}

/// What the network can do; the page hides the rest.
#[derive(Debug, Clone, Copy)]
pub struct Features {
    pub login: &'static [LoginKind],
    pub sendable: &'static [MediaKind],
    pub upload_limit: Option<u64>,
    pub edit: bool,
    pub delete: Option<DeleteScope>,
    pub typing: bool,
    pub mute: bool,
    pub archive: bool,
    pub read_receipts: bool,
    pub delivery_receipts: bool,
}

/// Who logged in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    /// The account's name in the page.
    pub title: String,
    /// The network's id of this person: their own messages and reactions.
    pub me: String,
}

/// What the person needs for a login now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Shown {
    /// A QR code to scan.
    Qr(String),
    /// The emoji to pick on the phone; "" until the phone has answered.
    Emoji(String),
}

/// Where a login leaves its session, and how it shows the person what to
/// scan or to pick.
#[derive(Clone)]
pub struct LoginDesk {
    pub(crate) dir: PathBuf,
    pub(crate) shown: watch::Sender<Option<Shown>>,
}

impl LoginDesk {
    /// The account's directory. The login leaves its session here before it
    /// answers.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The QR code to scan now; a later one replaces it.
    pub fn qr(&self, link: &str) {
        self.shown.send_replace(Some(Shown::Qr(link.to_owned())));
    }

    /// The emoji the person has to pick on their phone.
    pub fn emoji(&self, emoji: &str) {
        self.shown
            .send_replace(Some(Shown::Emoji(emoji.to_owned())));
    }
}

/// A network's protocol. One value serves all its accounts.
#[async_trait]
pub trait Protocol: Send + Sync + 'static {
    fn network(&self) -> Network;

    fn features(&self) -> &'static Features;

    /// Logs in by QR code: shows it through `desk`, renews it while it runs
    /// out, and answers once the phone has approved and the session is in
    /// [`LoginDesk::dir`]. Dropped when the person gives up.
    async fn login(&self, method: LoginMethod, desk: LoginDesk) -> Result<Identity> {
        let _ = (method, desk);
        Err(Error::new("This network logs in on its own page"))
    }

    fn login_page(&self) -> Option<LoginPage> {
        None
    }

    /// What a pasted session has to hold (`LoginMethod::Keys`); `None` where
    /// keys are something else (Slack) or nothing. [`Protocol::finish_window`]
    /// takes it over, as it does a login window's.
    fn pasted(&self) -> Option<Wanted> {
        None
    }

    /// The network's id of the account's user, over all of the network: a
    /// login of a user already here renews that account. "" where the
    /// network does not say who it is; no login is a renewal then.
    fn user(&self, dir: &Path, identity: &Identity) -> String {
        let _ = dir;
        identity.me.clone()
    }

    /// Whether a login that was replaced is ended at the network
    /// ([`Client::logout`]). Only where each login is a device of its own,
    /// so that ending the old one cannot touch the new one: logins on a web
    /// page may share the browser's session, and stay for the person to end.
    fn ends_replaced(&self) -> bool {
        false
    }

    /// Takes over a window login: `None` while the person is not in yet.
    async fn finish_window(&self, dir: &Path, login: WindowLogin) -> Result<Option<Identity>> {
        let _ = (dir, login);
        Err(Error::new("This network has no login window"))
    }

    /// Whether the window has done its part of a login that goes on without
    /// it, in [`Self::after_window`]. While not,
    /// [`Self::finish_window`] is asked, which such a network answers with
    /// `None`.
    fn window_is_done(&self, login: &WindowLogin) -> bool {
        let _ = login;
        false
    }

    /// Goes on with a login whose window is closed: shows the emoji to pick
    /// on the phone through `desk`, and answers once the session is in
    /// [`LoginDesk::dir`]. Dropped when the person gives up.
    async fn after_window(&self, login: WindowLogin, desk: LoginDesk) -> Result<Identity> {
        let _ = (login, desk);
        Err(Error::new("This network has no login window"))
    }

    /// The client of a saved session. Makes no connection yet.
    async fn open(&self, dir: &Path, hub: Hub) -> Result<Arc<dyn Client>>;
}

/// A file going out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutFile {
    pub kind: MediaKind,
    pub name: String,
    pub mime: String,
    pub bytes: Vec<u8>,
    pub width: i32,
    pub height: i32,
    pub duration: i32,
    /// Loudness, 0–31 a sample.
    pub waveform: Vec<u8>,
    /// A JPEG still, and its size.
    pub thumb: Option<(Vec<u8>, i32, i32)>,
}

/// A message going out.
#[derive(Debug, Clone)]
pub struct Outgoing {
    pub chat: String,
    /// This device's id for it until the network gives one; unique, so a
    /// network that takes a client's id (against sending twice) can have it.
    pub local: String,
    /// The text, or the file's caption.
    pub text: String,
    pub reply: Option<Message>,
    pub file: Option<OutFile>,
}

/// What the network said to a sent message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sent {
    pub id: String,
    pub at: i64,
    /// The network has only taken it in; [`Hub::message`] with
    /// `replaces: Some(id)`, or [`Hub::failed`], ends it.
    pub pending: bool,
    pub extra: serde_json::Value,
}

/// How a connection ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End {
    /// It broke: tried again, later each time.
    Lost(String),
    /// The network ended this login.
    LoggedOut,
    /// The network will not have this client; not tried again.
    Refused(String),
    /// The network wants the person to do something on its own site first
    /// (a check, a consent, a verification). The account sends nothing until
    /// it has looked again (`crm_chat_network::pace`), or the person says it
    /// is done. `page` is the network's page for it.
    ActionRequired { page: String },
}

/// One account's client. Calls may come at any time, also while not
/// connected: they then fail with a reason. Futures may be dropped halfway.
#[async_trait]
pub trait Client: Send + Sync {
    /// Connects and stays connected, telling the hub what happens
    /// ([`Hub::ready`] once up to date), until the connection ends.
    async fn run(&self) -> End;

    async fn send(&self, message: Outgoing) -> Result<Sent>;

    /// Marks the chat read up to `newest`; `ids` are the messages newly
    /// read, oldest first.
    async fn read(&self, chat: &str, newest: &Message, read: &[Message]) -> Result<()>;

    async fn react(&self, message: &Message, emoji: &str, add: bool) -> Result<()>;

    async fn edit(&self, message: &Message, text: &str) -> Result<()> {
        let _ = (message, text);
        Err(Error::new("Messages cannot be edited here"))
    }

    /// Deletes `messages`; for everyone when `everyone` (own ones only).
    async fn delete(&self, messages: &[Message], everyone: bool) -> Result<()> {
        let _ = (messages, everyone);
        Err(Error::new("Messages cannot be deleted here"))
    }

    async fn typing(&self, chat: &str, activity: Activity) -> Result<()> {
        let _ = (chat, activity);
        Ok(())
    }

    async fn set_muted(&self, chat: &str, muted: bool) -> Result<()> {
        let _ = (chat, muted);
        Err(Error::new("Chats cannot be muted here"))
    }

    async fn set_archived(&self, chat: &str, archived: bool) -> Result<()> {
        let _ = (chat, archived);
        Err(Error::new("Chats cannot be archived here"))
    }

    /// Fetches messages older than `before` (the newest when `None`) into
    /// the hub. Answers whether there may be older ones still.
    async fn history(&self, chat: &str, before: Option<&Message>) -> Result<bool> {
        let _ = (chat, before);
        Ok(false)
    }

    /// Fetches the file a [`Hub::file`] was given `source` for.
    async fn download(&self, source: &serde_json::Value) -> Result<Vec<u8>>;

    /// Ends the login at the network, as far as this client may.
    async fn logout(&self) -> Result<()>;

    /// The app ends: write what is still held.
    async fn close(&self) {}
}
