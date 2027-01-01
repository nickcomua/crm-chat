//! The network contract: what every network (Telegram, WhatsApp, Messenger,
//! Instagram, TikTok, Discord, and any added later) offers the shells, as
//! one Rust trait. Design and decisions: `docs/plans/network-contract.md`
//! (its section "The trait (as built)" describes this crate).
//!
//! - [`Network`] is the core every network implements (decision 2): its
//!   accounts, login (decision 5), chat list, history, live updates,
//!   sending, reading, reactions, drafts, files and uploads, connection, and
//!   push and notifications (decision 6). The shells hold networks as
//!   `Arc<dyn Network>` and reach every network only through it
//!   (decision 1).
//! - [`capabilities`] are the traits for what only some networks have
//!   (edit, forward, polls, …). A network hands each one out through an
//!   accessor on [`Network`], `None` by default; [`Network::capabilities`]
//!   names what it has in the vocabulary of [`vocabulary`], which the
//!   page's feature list and the scenarios' `@needs:` tags use.
//! - [`notices`] makes notifications from the chat list: the default of
//!   [`Network::notices`].
//! - `peer` (feature `testing`, test builds only) is the interface the
//!   scenario steps drive the other person, and "A elsewhere", through
//!   (decisions 7 and 8).
//!
//! # Shape
//!
//! Construction is outside the trait: each network's crate builds its
//! network from what it needs (a data directory; Telegram's API id and hash
//! too), so every call has the same shape. Every method that concerns an
//! account takes the account id (`id`) first; chat ids are namespaced by
//! their account (`<account id>:<chat>`), as the page has them. Answers are
//! the page model of `crates/core`, so the shells hand them to the page as
//! they do today.
//!
//! # Async and `dyn`
//!
//! The traits are `async` through [`async_trait`](mod@async_trait): each method answers a
//! boxed future, which is what makes `dyn Network` possible. On native
//! targets the futures are `Send` and every network `Send + Sync`, as Tauri
//! and tokio need. The Telegram browser build
//! (`wasm32-unknown-emscripten`, `crates/telegram-web`) runs on one thread
//! with `Rc` and JS promises in its futures (`crates/telegram/src/rt.rs`),
//! so there the traits are `async_trait(?Send)` and [`MaybeSendSync`]
//! asks nothing. An implementation writes both attributes, as this crate's
//! traits do:
//!
//! ```ignore
//! #[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
//! #[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
//! impl crm_chat_network::Network for Accounts { /* … */ }
//! ```
//!
//! # Errors
//!
//! A failed call answers an [`Error`]: the text the page shows, serialised
//! as the bare string. See [`error`] for why it is a type of its own.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

pub use async_trait::async_trait;
use crm_chat_core::{
    Account, AuthStep, ChatPreview, Connection, LiveEvent, MediaKind, Message, MessageActions,
    NoticeGroup, PushAddress, PushState, SendOptions, StickerSpec, Talk, Talked, Upload,
};

pub mod browser;
pub mod capabilities;
pub mod chat_view;
pub mod commands;
pub mod communities;
pub mod error;
pub mod extras;
mod forums;
mod ghosts;
mod groups;
pub mod inbox;
#[cfg(feature = "kept-texts")]
pub mod kept_texts;
pub mod login;
pub mod markup;
pub mod nameless;
pub mod news;
pub mod notices;
pub mod outbox;
pub mod pace;
mod parts;
pub mod paste;
#[cfg(any(test, feature = "testing"))]
pub mod peer;
pub mod people;
mod private;
pub mod quick;
mod recent;
pub mod renewal;
mod rooms;
pub mod settings;
pub mod sound;
pub mod speech;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
pub mod typed;
pub mod vocabulary;
pub mod whole;

pub use capabilities::*;
pub use chat_view::*;
pub use communities::*;
pub use error::{Error, Result};
pub use extras::*;
pub use forums::*;
pub use ghosts::{Asked, Ghosts};
pub use groups::*;
pub use inbox::*;
pub use login::{
    BrowserIdentity, Keys, LoginInput, LoginKind, LoginMethod, LoginPage, WindowCookie, WindowLogin,
};
pub use markup::Markup;
pub use people::*;
pub use private::PrivateReading;
pub use quick::*;
pub use recent::Recent;
pub use rooms::*;
pub use settings::{
    AccountPassword, BlockedList, ChatKeys, ChatThemes, Devices, OwnProfile, Passkeys, Privacy,
    Proxies, SecretChats, SpamReports, Storage,
};
pub use speech::*;
pub use vocabulary::Capabilities;

/// `Send + Sync` on native targets, nothing on the Telegram browser build
/// (see "Async and `dyn`" above). Every network trait has it as a
/// supertrait, so `Arc<dyn Network>` can cross threads where threads
/// exist.
#[cfg(not(target_os = "emscripten"))]
pub trait MaybeSendSync: Send + Sync {}
#[cfg(not(target_os = "emscripten"))]
impl<T: Send + Sync + ?Sized> MaybeSendSync for T {}

/// `Send + Sync` on native targets, nothing on the Telegram browser build
/// (see "Async and `dyn`" above).
#[cfg(target_os = "emscripten")]
pub trait MaybeSendSync {}
#[cfg(target_os = "emscripten")]
impl<T: ?Sized> MaybeSendSync for T {}

/// The media a network sends unless it says otherwise: photos, videos,
/// GIFs, music and files, without voice or round video messages.
pub const SENDABLE: &[MediaKind] = &[
    MediaKind::Photo,
    MediaKind::Video,
    MediaKind::Animation,
    MediaKind::Audio,
    MediaKind::Document,
];

/// How long after `Ready` a woken account is still given by default: a
/// message sent as the push came may still be on its way.
pub const CATCH_UP_GRACE: Duration = Duration::from_millis(800);

/// The file size, in bytes, from which a network has `largeFiles`: 70 MB,
/// what the scenarios send both ways.
pub const LARGE_FILE: u64 = 70 * 1000 * 1000;

/// A kind of private chat with one person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DialogKind {
    /// The network's ordinary chat.
    Plain,
    /// An end-to-end encrypted chat (Messenger's, Telegram's secret chats).
    Encrypted,
}

/// The reactions a message's menu offers where the network names none of its
/// own: the ones WhatsApp, Messenger and Instagram offer first.
pub fn usual_reactions() -> Vec<String> {
    ["👍", "❤️", "😂", "😮", "😢", "🙏"]
        .map(str::to_owned)
        .to_vec()
}

/// Whether ghost mode is on in a chat, by its id ([`Network::ghost_rules`]).
pub type GhostRules = Arc<dyn Fn(&str) -> bool + Send + Sync>;

/// What every network does. See the crate documentation for the shape of
/// the calls; the methods follow `desktop/src/networks.rs`'s contract and
/// Telegram's client, with the page's JSON as answers.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Network: MaybeSendSync {
    /// Which network this is: the page's name for it, and the prefix of its
    /// shell commands.
    fn network(&self) -> crm_chat_core::Network;

    // Accounts.

    /// Opens the accounts this device keeps on the network, at start (or
    /// finds them open), and lists them.
    async fn restore(&self) -> Result<Vec<Account>>;

    /// Closes every open account: connections, databases. `restore` opens
    /// them again.
    async fn close(&self);

    /// Logs the account out on the network and forgets it here.
    async fn logout(&self, id: &str) -> Result<()>;

    /// The account with its chats.
    async fn load_account(&self, id: &str) -> Result<Account>;

    // Login (decision 5).

    /// How an account of this network logs in (`loginQr`, `loginCode`,
    /// `loginPassword`, `loginWindow`).
    fn login_kinds(&self) -> &'static [LoginKind];

    /// Starts logging in a new account `id` (the page makes the id).
    /// Answers the first step: `Qr`, `Code`, `Window`, or `Authorized` at
    /// once. A method the network does not offer is an error.
    async fn begin_login(&self, id: &str, method: LoginMethod) -> Result<AuthStep>;

    /// Says, before [`Self::begin_login`], that the login `id` is by the
    /// person of the account `account`, who chose "Log in again" there. For
    /// a network that cannot always tell by itself whose login it is; by
    /// default nothing.
    fn logs_in_again(&self, id: &str, account: &str) {
        let _ = (id, account);
    }

    /// Says, before [`Self::begin_login`], whether the login `id` is to be
    /// one that works while the network's own website is open too, for a
    /// network that has only one website at a time (Google Messages). By
    /// default nothing: such networks need no other kind of login.
    fn logs_in_beside(&self, id: &str, beside: bool) {
        let _ = (id, beside);
    }

    /// Answers the step the network asked for (a code, a password); answers
    /// the next step. Networks that never ask answer an error.
    async fn submit(&self, id: &str, input: LoginInput) -> Result<AuthStep>;

    /// Where a login stands, at once: the current QR code, the window still
    /// open, the emoji to pick on the phone, or the account once it is in.
    async fn poll(&self, id: &str) -> Result<AuthStep>;

    /// The page a `Window` login opens, and what the shell reads from it;
    /// `None` for a network that never answers `AuthStep::Window`.
    fn login_page(&self) -> Option<LoginPage> {
        None
    }

    /// Takes what the login window holds as account `id`'s login.
    /// `Ok(None)` while the window is not logged in yet (still on the login
    /// or a checkpoint page): the shell keeps it open and asks again.
    /// Any step closes the window: a login that goes on without it (an
    /// emoji to pick on the phone) is followed by [`Self::poll`].
    async fn finish_window(&self, id: &str, login: WindowLogin) -> Result<Option<AuthStep>> {
        let _ = (id, login);
        Err(Error::new("this network has no login window"))
    }

    // The account's state.

    /// How the account's connection stands.
    async fn connection(&self, id: &str) -> Result<Connection>;

    /// The device's network may have changed, or the page was hidden long
    /// enough for a phone to drop connections: reconnect now. By default
    /// nothing: the network waits for its own connection to fail.
    async fn network_changed(&self, id: &str) -> Result<()> {
        let _ = id;
        Ok(())
    }

    /// The person wants the account connected now: "try again" after a
    /// failure, or "it is done" for what the network asked them to do on its
    /// own site (`Connection::ActionRequired`). A network that waits between
    /// its tries, or before it looks again, stops waiting. By default
    /// nothing: the network keeps trying anyway.
    async fn try_again(&self, id: &str) -> Result<()> {
        let _ = id;
        Ok(())
    }

    // Chats and history.

    /// The person reached the end of the chat list, or searches it
    /// (`all`): a network that reads its older chats slowly behind the
    /// connection reads the next ones (all of them) now, and they come as
    /// `LiveEvent::Preview`. By default nothing: the list is whole.
    async fn more_chats(&self, id: &str, all: bool) -> Result<()> {
        let _ = (id, all);
        Ok(())
    }

    /// The chat list.
    async fn chat_previews(&self, id: &str) -> Result<Vec<ChatPreview>>;

    /// A page of a chat's history, oldest first: the newest, or the one
    /// before message `before`.
    async fn messages(&self, id: &str, chat_id: &str, before: Option<&str>)
        -> Result<Vec<Message>>;

    /// Whether this account ever wrote in a private chat, or anybody did
    /// ([`Talk`]). Proven by what the network tells or by the chat's history,
    /// which is read to its start only where that is short; else
    /// [`Talk::Unknown`], and the chat is shown like any other. It tells the
    /// network nothing: no message is marked read. By default unknown: a
    /// client whose device does not have the chat from its first message
    /// (WhatsApp, Signal) cannot say. How many of the newest messages are
    /// without a word is said besides, as far as was read.
    async fn talk(&self, id: &str, chat_id: &str) -> Result<Talked> {
        let _ = (id, chat_id);
        Ok(Talk::Unknown.into())
    }

    /// Whether [`talk`](Self::talk) can prove anything (`talk`).
    fn proves_talk(&self) -> bool {
        false
    }

    /// What happened since the last call (`first`: since the page opened):
    /// waits up to about 25 s for something, then answers, maybe nothing.
    async fn updates(&self, id: &str, first: bool) -> Result<Vec<LiveEvent>>;

    // Sending and reading.

    /// Sends a text, as a reply to `reply_to` when given. `options` asks for
    /// a silent or scheduled send; a network without
    /// [`sends_silently`](Self::sends_silently) or
    /// [`Scheduling`] ignores what it cannot do. Answers the message as
    /// sent: either still `Sending::Pending`, and then `LiveEvent::Sent` (or
    /// `SendFailed`) follows, or without `sending`, and then nothing does.
    /// Either event may bring another id than the answer's, and may come
    /// before the answer, as may the message's own `LiveEvent::Message`: the
    /// page shows it once whichever comes first. The same holds for every
    /// other call that sends.
    async fn send_message(
        &self,
        id: &str,
        chat_id: &str,
        text: &str,
        reply_to: Option<&str>,
        options: &SendOptions,
    ) -> Result<Message>;

    /// The person has seen these messages: the chat's unread count falls,
    /// and the other side sees them read (unless the network keeps
    /// receipts back). With none, the person opened a chat that is unread and
    /// has nothing of the others' to read: what made it so was deleted.
    async fn mark_read(&self, id: &str, chat_id: &str, message_ids: &[String]) -> Result<()>;

    /// Adds (`add`) or takes back a reaction.
    async fn react(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
        emoji: &str,
        add: bool,
    ) -> Result<()>;

    /// Keeps the composer's text with the chat; "" clears it. A network
    /// without drafts keeps nothing and answers `Ok`.
    async fn set_draft(&self, id: &str, chat_id: &str, text: &str) -> Result<()>;

    /// What the person can do with one message: the page offers just this.
    /// By default what the network's capabilities allow, for any message. A
    /// network whose people edit or delete only their own messages, or only
    /// for a while, overrides it: nothing else tells the page. No
    /// `reactions` means the chat takes none.
    async fn message_actions(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
    ) -> Result<MessageActions> {
        let _ = (id, chat_id, message_id);
        Ok(MessageActions {
            can_edit: self.edits().is_some(),
            can_delete_for_all: self.deletes().is_some(),
            can_delete_for_self: self.deletes().is_some(),
            can_reply: true,
            can_translate: self.translation().is_some(),
            can_pin: self.message_pins().is_some(),
            goes_with: Vec::new(),
            can_replace: false,
            only_listed_reactions: false,
            can_see_readers: false,
            reactions: usual_reactions(),
        })
    }

    // Files and uploads.

    /// A file's bytes, base64.
    async fn file(&self, id: &str, file_id: i32) -> Result<String>;

    /// Where a file is on this device, downloading it first.
    async fn file_path(&self, id: &str, file_id: i32) -> Result<String>;

    /// Appends base64 `data` at `offset` to an upload's part (a new part
    /// when `part` is `None`); answers the part's name for `Upload::part`.
    async fn upload_part(
        &self,
        id: &str,
        part: Option<&str>,
        offset: u64,
        data: &str,
    ) -> Result<String>;

    /// Makes an upload's part of a file on this device, for `Upload::part`:
    /// what the shell sends again from another chat or network never passes
    /// through the page.
    async fn upload_file(&self, id: &str, path: &Path) -> Result<String> {
        parts::from_file(self, id, path).await
    }

    /// Forgets an upload's part.
    async fn upload_abort(&self, id: &str, part: &str) -> Result<()>;

    /// Sends a photo, video, file or voice message.
    async fn send_media(&self, id: &str, chat_id: &str, upload: Upload) -> Result<Message>;

    /// The kinds of media [`send_media`](Self::send_media) takes. A voice or
    /// round video message is sent only where it is listed (`voice`,
    /// `roundVideo`).
    fn sendable(&self) -> &'static [MediaKind] {
        SENDABLE
    }

    /// Whether a file of this kind, type and size goes out as that kind. A
    /// shell with such a file sends it as another kind when not, and says
    /// why when none will do.
    fn takes(&self, kind: MediaKind, mime: &str, size: u64) -> bool {
        let _ = mime;
        self.sendable().contains(&kind) && self.upload_limit().is_none_or(|most| size <= most)
    }

    /// What the network takes as a sticker (`MediaKind::Sticker` in
    /// [`send_media`](Self::send_media), the emoji in the caption); `None`
    /// where stickers go as pictures.
    fn sticker_spec(&self) -> Option<StickerSpec> {
        None
    }

    /// The picture that goes in place of a sticker where there are none.
    fn sticker_picture(&self) -> StickerSpec {
        StickerSpec::PICTURE
    }

    // Push and notifications (decision 6).

    /// Where the account's pushes go now; `None` forgets it. A network
    /// without a push service ([`pushes`](Self::pushes) false) answers `Ok`
    /// and keeps nothing.
    async fn set_push_address(&self, id: &str, address: Option<PushAddress>) -> Result<()>;

    /// How the account's pushes stand; `None` where this client keeps no
    /// account of it.
    async fn push_state(&self, id: &str) -> Result<Option<PushState>> {
        let _ = id;
        Ok(None)
    }

    /// A push came for the account, for [`push_state`](Self::push_state).
    fn push_came(&self, id: &str) {
        let _ = id;
    }

    /// What a push (decrypted, as text) shows from the push alone, without
    /// connecting: possibly nothing. Groups carry
    /// [`notices::group_of`] keys. By default nothing: the push only wakes
    /// the account, and [`notices`](Self::notices) answers once it caught
    /// up.
    async fn pushed(&self, id: &str, payload: &str) -> Result<Vec<NoticeGroup>> {
        let _ = (id, payload);
        Ok(Vec::new())
    }

    /// The whole truth once caught up: every chat that shows a
    /// notification, with its last unread messages. Any notification not in
    /// it comes down. By default made from the unread chats and their
    /// history ([`notices::from_chats`]); Telegram answers with TDLib's
    /// notification groups. Waiting until the account caught up is the
    /// caller's ([`notices::after_catching_up`]).
    async fn notices(&self, id: &str) -> Result<Vec<NoticeGroup>> {
        notices::from_chats(self, id).await
    }

    /// Whether an unread, unmuted chat makes notifications: a network has
    /// finer settings of its own (Discord: mentions only, nothing).
    async fn notifies_of(&self, id: &str, chat_id: &str) -> bool {
        let _ = (id, chat_id);
        true
    }

    /// Reply from a chat's notification: sends `text`, then marks the chat
    /// read.
    async fn reply_from_notice(&self, id: &str, chat_id: &str, text: &str) -> Result<()> {
        self.send_message(id, chat_id, text, None, &SendOptions::default())
            .await?;
        self.read_from_notice(id, chat_id).await
    }

    /// Mark read from a chat's notification: its newest messages from
    /// others.
    async fn read_from_notice(&self, id: &str, chat_id: &str) -> Result<()> {
        let messages = self.messages(id, chat_id, None).await?;
        self.mark_read(id, chat_id, &notices::incoming(&messages))
            .await
    }

    /// How long a woken account is still given after its connection says
    /// `Ready` before [`notices`](Self::notices) is asked: WhatsApp says
    /// `Ready` on connecting and then hands over what came while away.
    fn catch_up_grace(&self) -> Duration {
        CATCH_UP_GRACE
    }

    /// Waits up to `wait` for something to happen in any open account since
    /// `seen`, an earlier answer (0 at first: answers at once), and says what
    /// to pass next. It takes nothing from `updates`. A phone app
    /// that stays connected notifies by it where no pushes come
    /// ([`pushes`](Self::pushes)). By default `None`: it cannot be asked
    /// ([`has_news`](Self::has_news)).
    async fn news(&self, seen: u64, wait: Duration) -> Option<u64> {
        let _ = (seen, wait);
        None
    }

    // Behaviours: what a network promises, with no methods of its own.

    /// [`news`](Self::news) answers, so an app that stays connected while it
    /// is closed can notify of messages by itself (`news`).
    fn has_news(&self) -> bool {
        false
    }

    /// The network has a push service: a message to an account whose app is
    /// closed comes as a push to its address (`push`).
    fn pushes(&self) -> bool {
        false
    }

    /// The key a Web Push address for this network is made for, its server's
    /// public one (VAPID's `applicationServerKey`, base64url): a push
    /// service then takes the network's pushes only. `None`, the default:
    /// the network has none, or does without.
    fn push_key(&self) -> Option<&'static str> {
        None
    }

    /// The FCM sender (Firebase project number) the network sends from when
    /// it is given an FCM token: the app mints a token for this sender and
    /// hands it to [`set_push_address`](Self::set_push_address) as
    /// [`PushAddress::Fcm`] (`nativePush`). `None`, the default: Web Push
    /// only, and an FCM token is refused, so the app gives the account a Web
    /// Push address instead (`docs/plans/android-native-push.md`).
    fn fcm_sender(&self) -> Option<String> {
        None
    }

    /// The push carries the message itself, so [`pushed`](Self::pushed)
    /// shows it without connecting (`pushContent`).
    fn push_content(&self) -> bool {
        false
    }

    /// The network also pushes when a chat is read or a message deleted on
    /// another device, so a notification comes down without a new message
    /// or a wake (`readPush`).
    fn read_push(&self) -> bool {
        false
    }

    /// The kind a file sent as `kind` is once it is in the chat, on a network
    /// without that kind of its own (Instagram, Discord: a GIF is a video).
    fn arrives_as(&self, kind: MediaKind) -> MediaKind {
        kind
    }

    /// A photo or a video can be sent as a file, and is one there: not shown
    /// as a picture, and not made smaller (`pictureFiles`). A network that
    /// shows every picture as one, and sends it whole anyway, answers false.
    fn pictures_as_files(&self) -> bool {
        true
    }

    /// A file of `kind` arrives with the bytes sent. A network that makes its
    /// own of a kind (Telegram makes every photo a JPEG of its own) answers
    /// false for it: it arrives as the same picture, video or sound, not the
    /// same file.
    fn keeps_bytes(&self, kind: MediaKind) -> bool {
        let _ = kind;
        true
    }

    /// `SendOptions::silent` is honoured: the other side gets no sound
    /// (`silent`).
    fn sends_silently(&self) -> bool {
        false
    }

    /// A photo, video or GIF can be sent covered, `Upload::spoiler`
    /// (`mediaCover`).
    fn covers_media(&self) -> bool {
        false
    }

    /// A photo or video can be sent to be seen once, `Upload::self_destruct`
    /// 0, in a private chat (`viewOnce`).
    fn view_once(&self) -> bool {
        false
    }

    /// It can be sent to go some seconds after it is opened,
    /// `Upload::self_destruct` 1 to 60, in a private chat (`mediaTimer`).
    fn media_timer(&self) -> bool {
        false
    }

    /// One of these emoji sent alone is thrown as a die
    /// ([`Extras::dice`](crm_chat_core::Extras)) (`dice`).
    fn dice(&self) -> &'static [&'static str] {
        &[]
    }

    /// What happens in a chat (who joined, what was pinned, a missed call)
    /// is among its messages, as [`Message::service`] (`serviceLines`).
    fn tells_service(&self) -> bool {
        false
    }

    /// The network can read, play and type without telling the other side
    /// (`ghost`). Every network can: nothing is told that nobody asks for.
    /// Which chats and people ghost mode is on for is the app's to know
    /// (`web/src/ghost.ts`, `crates/share/src/ghost.rs`): there it asks for
    /// no read marks, played marks and typing. What a client says by itself
    /// is [`stay_hidden`](Self::stay_hidden).
    fn ghost(&self) -> bool {
        true
    }

    /// Whether account `id` stays hidden: while it does, the client shows
    /// it to nobody as online or active of its own accord (Discord's status,
    /// LinkedIn's heartbeats). Kept by the client for its next start, which
    /// has no page yet. By default there is nothing to stop.
    async fn stay_hidden(&self, id: &str, hidden: bool) -> Result<()> {
        let _ = (id, hidden);
        Ok(())
    }

    /// Where ghost mode is on in account `id` from now on; the account need
    /// not be open. Whoever asks for a read mark goes by it already: this is
    /// for a client that tells some later (there was no connection), and has
    /// to ask again before it does. By default none waits.
    fn ghost_rules(&self, id: &str, rules: GhostRules) {
        if let Some(ghosts) = self.ghosts() {
            ghosts.set(id, rules);
        }
    }

    /// Where a network whose client may tell something late keeps the rules.
    fn ghosts(&self) -> Option<&Ghosts> {
        None
    }

    /// Turns ghost mode on or off for the whole of account `id`, as a test
    /// does: [`stay_hidden`](Self::stay_hidden), and a network that would
    /// tell anything else by itself stops that too.
    async fn set_ghost(&self, id: &str, on: bool) -> Result<()> {
        self.ghost_rules(id, Arc::new(move |_| on));
        self.stay_hidden(id, on).await
    }

    /// Read receipts both ways: `mark_read` shows the other side its
    /// messages read, and theirs show here (`readReceipts`; Discord has
    /// none).
    fn read_receipts(&self) -> bool {
        false
    }

    /// A delivered mark between sent and read, `Receipt::Delivered`
    /// (`deliveryReceipts`).
    fn delivery_receipts(&self) -> bool {
        false
    }

    /// Recording status (a voice or round video message being recorded),
    /// both ways, besides typing (`recordingStatus`; needs [`Typing`]).
    fn recording_status(&self) -> bool {
        false
    }

    /// Group chats with several members (`groups`).
    fn groups(&self) -> bool {
        false
    }

    /// A message that mentions the account is marked so, and counts as an
    /// unread mention (`mentions`).
    fn mentions(&self) -> bool {
        false
    }

    /// Any emoji is a reaction (`anyReaction`), and
    /// `MessageActions::reactions` only the ones offered first, unless
    /// `MessageActions::only_listed_reactions` is set. Otherwise that list is
    /// all of them.
    fn any_reaction(&self) -> bool {
        false
    }

    /// `SendOptions::quote` is honoured: a reply answers part of a message
    /// (`quoteReplies`).
    fn quotes_parts(&self) -> bool {
        false
    }

    /// `SendOptions::reply_chat` is honoured: a message is answered in
    /// another chat (`replyElsewhere`).
    fn replies_elsewhere(&self) -> bool {
        false
    }

    /// Bold and other formatting in text, both ways
    /// (`formatting`).
    fn formatting(&self) -> bool {
        false
    }

    /// Text hidden until it is tapped, both ways (`spoilers`): with
    /// formatting, where the network has a mark for it.
    fn spoilers(&self) -> bool {
        self.formatting()
            && matches!(
                self.markup(),
                Markup::Telegram | Markup::Discord | Markup::Signal
            )
    }

    /// The marks for formatting in the texts it sends. A network whose
    /// messages come without [`Entity`](crm_chat_core::Entity)s has the
    /// same marks in the texts it receives.
    fn markup(&self) -> Markup {
        Markup::Plain
    }

    /// A chat's draft is kept with the network, so the account's other
    /// devices have it (`draftSync`).
    fn draft_sync(&self) -> bool {
        false
    }

    /// The largest file, in bytes, the network takes and hands over;
    /// `None` when unknown. At least [`LARGE_FILE`] is `largeFiles`.
    fn upload_limit(&self) -> Option<u64> {
        None
    }

    /// The kinds of private chat with one person the network has
    /// (Messenger: plain and end-to-end encrypted). The network half runs
    /// the shared list once per kind its run configuration picks
    /// (`peer::NetworkRun`). By default one: plain.
    fn dialog_kinds(&self) -> &'static [DialogKind] {
        &[DialogKind::Plain]
    }

    // Test hooks (feature `testing`): never in a shell.

    /// Drops every connection of account `id` without a word, as a phone's
    /// network does when it changes or the carrier cuts an idle link, and
    /// without telling the client (unlike
    /// [`network_changed`](Self::network_changed)). The client must notice
    /// by itself. By default unsupported.
    #[cfg(any(test, feature = "testing"))]
    async fn drop_connections(&self, id: &str) -> Result<()> {
        let _ = id;
        Err(Error::new("dropping connections is not on this network"))
    }

    /// Takes the network from account `id` (`lost`) until it is given back,
    /// without telling the client either time: nothing it sends arrives
    /// meanwhile. By default the connections drop once, and may come back
    /// at once.
    #[cfg(any(test, feature = "testing"))]
    async fn lose_network(&self, id: &str, lost: bool) -> Result<()> {
        if lost {
            self.drop_connections(id).await?;
        }
        Ok(())
    }

    // Capabilities (decision 2): `None` unless the network has the trait.

    /// What the network has, by name ([`vocabulary`]); made from the
    /// accessors below and the behaviours above.
    fn capabilities(&self) -> Capabilities {
        Capabilities::of(self)
    }

    fn edits(&self) -> Option<&dyn Edits> {
        None
    }
    fn deletes(&self) -> Option<&dyn Deletes> {
        None
    }
    fn delete_chats(&self) -> Option<&dyn DeleteChats> {
        None
    }
    fn forwards(&self) -> Option<&dyn Forwards> {
        None
    }
    fn resending(&self) -> Option<&dyn Resend> {
        None
    }
    fn albums(&self) -> Option<&dyn Albums> {
        None
    }
    fn typing(&self) -> Option<&dyn Typing> {
        None
    }
    fn online_status(&self) -> Option<&dyn OnlineStatus> {
        None
    }

    /// Whether the person has the app in front of them, not in ghost mode:
    /// the account then shows as online ([`OnlineStatus::set_online`]). A
    /// network that shows nobody online may still have to tell its server.
    async fn set_in_use(&self, id: &str, in_use: bool) -> Result<()> {
        match self.online_status() {
            Some(status) => status.set_online(id, in_use).await,
            None => Err(Error::unsupported(vocabulary::PRESENCE)),
        }
    }
    fn message_pins(&self) -> Option<&dyn MessagePins> {
        None
    }
    fn pin_chats(&self) -> Option<&dyn PinChats> {
        None
    }
    fn archive(&self) -> Option<&dyn Archive> {
        None
    }
    fn mute(&self) -> Option<&dyn Mute> {
        None
    }
    fn mark_unread(&self) -> Option<&dyn MarkUnread> {
        None
    }

    /// [`PrivateReading`] (`privateReading`).
    fn private_reading(&self) -> Option<&dyn PrivateReading> {
        None
    }
    fn auto_delete(&self) -> Option<&dyn AutoDelete> {
        None
    }
    fn search(&self) -> Option<&dyn Search> {
        None
    }
    fn jump(&self) -> Option<&dyn Jump> {
        None
    }
    fn polls(&self) -> Option<&dyn Polls> {
        None
    }
    fn locations(&self) -> Option<&dyn Locations> {
        None
    }
    fn live_locations(&self) -> Option<&dyn LiveLocations> {
        None
    }
    fn contacts(&self) -> Option<&dyn Contacts> {
        None
    }
    fn scheduling(&self) -> Option<&dyn Scheduling> {
        None
    }
    fn stickers(&self) -> Option<&dyn Stickers> {
        None
    }
    fn custom_emojis(&self) -> Option<&dyn CustomEmojis> {
        None
    }
    fn forums(&self) -> Option<&dyn Forums> {
        None
    }
    fn comments(&self) -> Option<&dyn Comments> {
        None
    }
    fn group_admin(&self) -> Option<&dyn GroupAdmin> {
        None
    }
    fn joining(&self) -> Option<&dyn Joining> {
        None
    }
    fn profiles(&self) -> Option<&dyn Profiles> {
        None
    }
    /// [`SavedMessages`]; named apart from its `saved_messages` method.
    fn saved(&self) -> Option<&dyn SavedMessages> {
        None
    }
    /// [`SavedTopics`]; named apart from its `saved_topics` method.
    fn saved_topic_list(&self) -> Option<&dyn SavedTopics> {
        None
    }
    fn link_downloads(&self) -> Option<&dyn LinkDownloads> {
        None
    }
    /// [`Backup`]; named apart from its `backup` method.
    fn backups(&self) -> Option<&dyn Backup> {
        None
    }
    fn backfill(&self) -> Option<&dyn Backfill> {
        None
    }
    /// [`Translate`]; named apart from its `translate` method.
    fn translation(&self) -> Option<&dyn Translate> {
        None
    }
    fn details(&self) -> Option<&dyn Details> {
        None
    }
    /// [`DeletedMessages`]; named apart from its `deleted_messages` method.
    fn kept_deletes(&self) -> Option<&dyn DeletedMessages> {
        None
    }
    fn secret_media(&self) -> Option<&dyn SecretMedia> {
        None
    }
    fn listened(&self) -> Option<&dyn Listened> {
        None
    }
    fn approve_login(&self) -> Option<&dyn ApproveLogin> {
        None
    }
    fn clone_logins(&self) -> Option<&dyn CloneLogin> {
        None
    }
    fn requests(&self) -> Option<&dyn Requests> {
        None
    }
    /// [`People`] (`people`).
    fn people(&self) -> Option<&dyn People> {
        None
    }
    /// [`MatchContacts`] (`matchContacts`).
    fn match_contact(&self) -> Option<&dyn MatchContacts> {
        None
    }
    /// [`ProfilePhotos`] (`profilePhotos`).
    fn photos_of(&self) -> Option<&dyn ProfilePhotos> {
        None
    }
    /// [`OwnPhotos`] (`ownPhotos`).
    fn own_photos(&self) -> Option<&dyn OwnPhotos> {
        None
    }
    /// [`CarrierTexts`] (`carrierTexts`); named apart from its
    /// `carrier_texts` method.
    fn carrier_text(&self) -> Option<&dyn CarrierTexts> {
        None
    }

    /// [`Unseen`] (`unseenMentions`, `unseenReactions`).
    fn unseen_marks(&self) -> Option<&dyn Unseen> {
        None
    }
    /// [`NamePeople`] (`suggestMentions`).
    fn name_people(&self) -> Option<&dyn NamePeople> {
        None
    }
    /// [`Hashtags`] (`hashtags`).
    fn known_hashtags(&self) -> Option<&dyn Hashtags> {
        None
    }
    /// [`WhoReacted`] (`whoReacted`).
    fn reactors(&self) -> Option<&dyn WhoReacted> {
        None
    }
    /// [`QuickReaction`] (`quickReaction`).
    fn quick_react(&self) -> Option<&dyn QuickReaction> {
        None
    }
    /// [`Streaming`] (`streaming`).
    fn streaming(&self) -> Option<&dyn Streaming> {
        None
    }
    /// [`Gifs`] (`gifs`).
    fn gifs(&self) -> Option<&dyn Gifs> {
        None
    }
    /// [`RunForums`] (`runForums`).
    fn run_forums(&self) -> Option<&dyn RunForums> {
        None
    }
    /// [`MentionsInbox`] (`mentionsInbox`).
    fn mentions_inbox(&self) -> Option<&dyn MentionsInbox> {
        None
    }
    /// [`KeptMessages`] (`keepMessages`).
    fn kept(&self) -> Option<&dyn KeptMessages> {
        None
    }
    /// [`PersonNotes`] (`personNotes`).
    fn person_notes(&self) -> Option<&dyn PersonNotes> {
        None
    }
    /// [`GroupEvents`] (`groupEvents`).
    fn events(&self) -> Option<&dyn GroupEvents> {
        None
    }
    /// [`Communities`] (`communities`).
    fn communities(&self) -> Option<&dyn Communities> {
        None
    }

    /// [`QuickReplies`] (`quickReplies`).
    fn keeps_replies(&self) -> Option<&dyn QuickReplies> {
        None
    }
    /// [`GroupMembers`] (`groupMembers`); named apart from its
    /// `group_members` method.
    fn member_lists(&self) -> Option<&dyn GroupMembers> {
        None
    }

    /// [`SimCards`] (`simCards`); named apart from its `sim_cards` method.
    fn sims(&self) -> Option<&dyn SimCards> {
        None
    }

    /// [`PhoneBook`] (`phoneBook`).
    fn address_book(&self) -> Option<&dyn PhoneBook> {
        None
    }
    /// [`TopPeople`] (`topPeople`); named apart from its `top_people`
    /// method.
    fn top_people_of(&self) -> Option<&dyn TopPeople> {
        None
    }
    /// [`SpeechToText`] (`speechToText`): the network's own recogniser.
    fn speech(&self) -> Option<&dyn SpeechToText> {
        None
    }
    /// [`OwnNames`] (`ownNames`).
    fn own_names(&self) -> Option<&dyn OwnNames> {
        None
    }
    /// [`WriteRules`] (`writeRules`).
    fn write_rules(&self) -> Option<&dyn WriteRules> {
        None
    }

    /// [`Moderation`] (`moderation`).
    fn moderation(&self) -> Option<&dyn Moderation> {
        None
    }
    /// [`Members`] (`members`); named apart from its `members` method.
    fn members_of(&self) -> Option<&dyn Members> {
        None
    }
    /// [`EditChat`] (`editChat`).
    fn edit_chat(&self) -> Option<&dyn EditChat> {
        None
    }
    /// [`InviteLinks`] (`inviteLinks`); named apart from its
    /// `invite_links` method.
    fn invites(&self) -> Option<&dyn InviteLinks> {
        None
    }
    /// [`ClearHistory`] (`clearHistory`).
    fn clears_history(&self) -> Option<&dyn ClearHistory> {
        None
    }
    /// [`EditFolders`] (`editFolders`).
    fn edit_folders(&self) -> Option<&dyn EditFolders> {
        None
    }
    /// [`Related`] (`related`).
    fn related(&self) -> Option<&dyn Related> {
        None
    }

    /// [`OwnBio`] (`ownBio`); named apart from its `own_bio` method.
    fn bio(&self) -> Option<&dyn OwnBio> {
        None
    }
    /// [`Stories`] (`stories`).
    fn story_feed(&self) -> Option<&dyn Stories> {
        None
    }
    /// [`OwnStories`] (`postStories`).
    fn own_stories(&self) -> Option<&dyn OwnStories> {
        None
    }
    /// [`Posts`] (`posts`).
    fn posts_of(&self) -> Option<&dyn Posts> {
        None
    }

    // The account's settings (`settings.rs`).

    /// [`Devices`] (`devices`).
    fn device_list(&self) -> Option<&dyn Devices> {
        None
    }
    /// [`OwnProfile`] (`ownDetails`).
    fn own_profile(&self) -> Option<&dyn OwnProfile> {
        None
    }
    /// [`Privacy`] (`privacy`).
    fn privacy_rules(&self) -> Option<&dyn Privacy> {
        None
    }
    /// [`BlockedList`] (`blockedList`).
    fn blocked_list(&self) -> Option<&dyn BlockedList> {
        None
    }
    /// [`SpamReports`] (`reportSpam`).
    fn spam_reports(&self) -> Option<&dyn SpamReports> {
        None
    }
    /// [`Storage`] (`storage`).
    fn storage_use(&self) -> Option<&dyn Storage> {
        None
    }
    /// [`SecretChats`] (`secretChats`).
    fn secret_chats(&self) -> Option<&dyn SecretChats> {
        None
    }
    /// [`ChatKeys`] (`chatKeys`).
    fn chat_keys(&self) -> Option<&dyn ChatKeys> {
        None
    }
    /// [`Proxies`] (`proxy`).
    fn through_proxies(&self) -> Option<&dyn Proxies> {
        None
    }
    /// [`AccountPassword`] (`accountPassword`).
    fn account_password(&self) -> Option<&dyn AccountPassword> {
        None
    }
    /// [`Passkeys`] (`passkeys`).
    fn passkey_list(&self) -> Option<&dyn Passkeys> {
        None
    }
    /// [`ChatThemes`] (`chatThemes`).
    fn chat_looks(&self) -> Option<&dyn ChatThemes> {
        None
    }
    /// [`Bots`] (`bots`).
    fn bots(&self) -> Option<&dyn Bots> {
        None
    }
    /// [`Readers`] (`readBy`).
    fn readers(&self) -> Option<&dyn Readers> {
        None
    }
    /// [`Stars`] (`starMessages`).
    fn stars(&self) -> Option<&dyn Stars> {
        None
    }
    /// [`LinkCards`] (`linkCard`).
    fn link_cards(&self) -> Option<&dyn LinkCards> {
        None
    }
    /// [`Checklists`] (`checklists`).
    fn checklists(&self) -> Option<&dyn Checklists> {
        None
    }
    /// [`Effects`] (`messageEffects`).
    fn effects(&self) -> Option<&dyn Effects> {
        None
    }
    /// [`Articles`] (`articles`).
    fn articles(&self) -> Option<&dyn Articles> {
        None
    }
}
