//! Telegram behind the network contract (`crm-chat-network`,
//! `docs/plans/network-contract.md`): [`Telegram`], a [`Client`] with the
//! application's API id and hash, as a [`crm_chat_network::Network`]. Each
//! method is the client's own of the same name, which the desktop shell's
//! `telegram_*` commands still call until its dispatcher goes through the
//! trait.
//!
//! - Telegram is the reference network: the scenarios were written from its
//!   behaviour, so it has nearly every capability. Not here: message
//!   requests, the encrypted backup, link downloads (the shell's), and
//!   secret chats as a dialog kind.
//! - Login: QR, phone code and two-step password. The API id and hash are
//!   given when the network is built, so every login call has the trait's
//!   shape.
//! - One TDLib per process: [`Client::open`] may be called once. A
//!   [`Telegram`] covers every account in the client's root, or, built with
//!   [`Telegram::accounts`], only the ones named (and those it logs in):
//!   the network half opens each test account as a network of its own on
//!   one client, and closing one of them must not close the others.
//! - Push: the address is registered with Telegram (`registerDevice`,
//!   `push.rs`); [`pushed`](Network::pushed) hands the push to TDLib and
//!   answers the account's notification groups it changed. The client keeps
//!   them only after [`Client::enable_push`]. [`notices`](Network::notices)
//!   is the trait's default, from the chat list.
//! - Ghost mode ([`set_ghost`](Network::set_ghost)): Telegram is told of no
//!   read, play, typing or view-once opening, and the account stays
//!   offline. Telegram has no read that stays on the device, so a chat read
//!   in ghost mode shows read here (the chat list hides what was unread)
//!   until more comes.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

use crm_chat_core::{
    Account, Activity, AdminLog, Article, AuthStep, BigEmoji, BioText, BotMenu, ButtonAnswer, Chat,
    ChatKeyboard, ChatPreview, ChatProfile, ClearRule, CommentThread, Connection, Contact,
    ContactMatch, CustomEmoji, EditRule, FolderRules, ForumTopic, Forward, ForwardHow,
    ForwardTarget, FoundChat, FoundMessage, FoundPage, GifItem, GifPage, GroupRules, InviteLink,
    JoinAsk, Joined, LinkCard, LinkPreview, LinkRules, LinkTarget, LiveEvent, LivePoint, LiveShare,
    MediaKind, MemberFilter, MemberPage, MemberRight, Membership, Mentionable, Message,
    MessageActions, MessageDetails, MessageEffect, NamedChats, NewLocation, NewPoll, NoticeGroup,
    PeoplePage, Person, PersonAction, PhotoPage, PostPage, Presence, PushAddress, ReactorPage,
    ReadBy, Role, Roster, Said, SavedTopic, Schedule, SearchQuery, SendOptions, Sender,
    SharedCount, SharedKind, SharedPage, SpeechAllowance, StickerItem, StickerPack, Story,
    StoryAuthor, Talk, Talked, TopicIcon, TopicInfo, TopicPage, Transcript, Translation,
    UnseenKind, Upload, VideoQuality, WriteRule,
};
use crm_chat_network::{
    Albums, ApproveLogin, Archive, Articles, AutoDelete, Backfill, Bots, Checklists, ClearHistory,
    CloneLogin, Comments, Contacts, CustomEmojis, DeleteChats, DeletedMessages, Deletes, Details,
    EditChat, EditFolders, Edits, Effects, Error, FilePiece, Forums, Forwards, Gifs, GroupAdmin,
    GroupMembers, Hashtags, InviteLinks, Joining, Jump, LinkCards, Listened, LiveLocations,
    Locations, LoginInput, LoginKind, LoginMethod, MarkUnread, MatchContacts, Members, MessagePins,
    Moderation, Mute, NamePeople, Network, OnlineStatus, OwnBio, OwnPhotos, People, PersonNotes,
    PinChats, Polls, Posts, ProfilePhotos, Profiles, QuickReaction, Readers, Related, Resend,
    Result, SavedMessages, SavedTopics, Scheduling, Search, SecretMedia, SpeechToText, Stickers,
    Stories, Streaming, Translate, Typing, Unseen, WhoReacted, WriteRules,
};

use crate::Client;

/// The largest file Telegram takes from an account without Premium:
/// 2000 MiB.
pub const UPLOAD_LIMIT: u64 = 2000 * 1024 * 1024;

/// What Telegram sends with `send_media`: every kind but stickers, which go
/// through [`Stickers::send_sticker`].
const SENDABLE: &[MediaKind] = &[
    MediaKind::Photo,
    MediaKind::Video,
    MediaKind::Animation,
    MediaKind::Voice,
    MediaKind::VideoNote,
    MediaKind::Audio,
    MediaKind::Document,
    MediaKind::Sticker,
];

/// Telegram as a network: the client and the application's credentials.
pub struct Telegram {
    client: Arc<Client>,
    api_id: i32,
    api_hash: String,
    /// `Some`: only these accounts of the root (see [`Telegram::accounts`]).
    only: Option<Mutex<BTreeSet<String>>>,
    /// The accounts in ghost mode, and what they read in it.
    ghost: Mutex<Ghost>,
}

/// Ghost mode as the trait has it: the network sends no read receipts,
/// played marks, typing or online status of its own accord. Telegram tells
/// the other side whenever a chat is read, so a read in ghost mode stays
/// here instead: the chat list shows the chat read until more comes.
#[derive(Default)]
struct Ghost {
    accounts: BTreeSet<String>,
    /// Unread messages read in ghost mode, by chat id (which names its
    /// account).
    read: HashMap<String, i32>,
}

impl Telegram {
    /// A login's step for the page: in the app a login of a user already
    /// here renews that account (`renewal.rs`).
    async fn settled(
        &self,
        id: &str,
        step: std::result::Result<AuthStep, String>,
    ) -> Result<AuthStep> {
        if self.only.is_some() {
            return Ok(step?);
        }
        Ok(self.client.renew_login(id, step).await?)
    }

    /// Every account in the client's root.
    pub fn new(client: Arc<Client>, api_id: i32, api_hash: impl Into<String>) -> Self {
        Self {
            client,
            api_id,
            api_hash: api_hash.into(),
            only: None,
            ghost: Mutex::default(),
        }
    }

    /// Only the accounts `ids` of the client's root, and those this network
    /// logs in: `restore` opens and lists them alone, `close` closes them
    /// alone. For several networks on one client (TDLib is one per
    /// process).
    pub fn accounts(
        client: Arc<Client>,
        api_id: i32,
        api_hash: impl Into<String>,
        ids: impl IntoIterator<Item = String>,
    ) -> Self {
        Self {
            only: Some(Mutex::new(ids.into_iter().collect())),
            ..Self::new(client, api_id, api_hash)
        }
    }

    pub fn client(&self) -> &Arc<Client> {
        &self.client
    }

    fn own(&self, id: &str) {
        if let Some(only) = &self.only {
            only.lock().expect("accounts").insert(id.to_owned());
        }
    }

    fn ghost_on(&self, id: &str) -> bool {
        self.ghost.lock().expect("ghost").accounts.contains(id)
    }

    fn owned(&self) -> Option<Vec<String>> {
        self.only
            .as_ref()
            .map(|only| only.lock().expect("accounts").iter().cloned().collect())
    }
}

/// The pages of a chat read to find out whether it was ever answered.
const TALK_PAGES: usize = 3;

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Network for Telegram {
    fn network(&self) -> crm_chat_core::Network {
        crm_chat_core::Network::Telegram
    }

    async fn restore(&self) -> Result<Vec<Account>> {
        Ok(match self.owned() {
            None => self.client.restore(self.api_id, &self.api_hash).await?,
            Some(ids) => {
                self.client
                    .restore_accounts(&ids, self.api_id, &self.api_hash)
                    .await?
            }
        })
    }

    async fn close(&self) {
        match self.owned() {
            None => self.client.close().await,
            Some(ids) => {
                for id in ids {
                    // Going away shows at once, not when Telegram's online
                    // status runs out minutes later. Closing at once would
                    // drop the request that says so.
                    if self.client.set_online(&id, false).await.is_ok() {
                        crate::rt::sleep(std::time::Duration::from_secs(1)).await;
                    }
                    self.client.close_account(&id).await;
                }
            }
        }
    }

    async fn logout(&self, id: &str) -> Result<()> {
        self.client.logout(id).await?;
        if let Some(only) = &self.only {
            only.lock().expect("accounts").remove(id);
        }
        Ok(())
    }

    async fn load_account(&self, id: &str) -> Result<Account> {
        Ok(self.client.load_account(id).await?)
    }

    fn login_kinds(&self) -> &'static [LoginKind] {
        &[LoginKind::Qr, LoginKind::Code, LoginKind::Password]
    }

    async fn begin_login(&self, id: &str, method: LoginMethod) -> Result<AuthStep> {
        self.own(id);
        let step = match method {
            LoginMethod::Qr => self.client.begin_qr(id, self.api_id, &self.api_hash).await,
            LoginMethod::Phone { phone } => {
                self.client
                    .begin_phone(id, self.api_id, &self.api_hash, &phone)
                    .await
            }
            LoginMethod::Window => {
                return Err(Error::new("Telegram has no login window"));
            }
            LoginMethod::Keys { .. } => {
                return Err(Error::new("Telegram takes no keys"));
            }
        };
        self.settled(id, step).await
    }

    async fn submit(&self, id: &str, input: LoginInput) -> Result<AuthStep> {
        let step = match input {
            LoginInput::Code { code } => self.client.submit_code(id, &code).await,
            LoginInput::Email { address } => self.client.submit_email(id, &address).await,
            LoginInput::Password { password } => self.client.submit_password(id, &password).await,
        };
        self.settled(id, step).await
    }

    async fn poll(&self, id: &str) -> Result<AuthStep> {
        let step = self.client.poll(id).await;
        self.settled(id, step).await
    }

    async fn connection(&self, id: &str) -> Result<Connection> {
        Ok(self.client.connection(id)?)
    }

    async fn network_changed(&self, id: &str) -> Result<()> {
        Ok(self.client.network_changed(id).await?)
    }

    #[cfg(all(feature = "testing", not(target_os = "emscripten")))]
    async fn drop_connections(&self, id: &str) -> Result<()> {
        Ok(self.client.drop_connections(id).await?)
    }

    async fn chat_previews(&self, id: &str) -> Result<Vec<ChatPreview>> {
        let mut previews = self.client.chat_previews(id).await?;
        // What was read here in ghost mode shows read until more comes.
        let mut ghost = self.ghost.lock().expect("ghost");
        if !ghost.read.is_empty() {
            for preview in &mut previews {
                if let Some(read) = ghost.read.get_mut(&preview.id) {
                    // Read on another device meanwhile: less to hide.
                    *read = (*read).min(preview.unread);
                    preview.unread -= *read;
                }
            }
        }
        Ok(previews)
    }

    async fn messages(
        &self,
        id: &str,
        chat_id: &str,
        before: Option<&str>,
    ) -> Result<Vec<Message>> {
        Ok(self.client.messages(id, chat_id, before).await?)
    }

    async fn updates(&self, id: &str, first: bool) -> Result<Vec<LiveEvent>> {
        Ok(self.client.updates(id, first).await?)
    }

    async fn send_message(
        &self,
        id: &str,
        chat_id: &str,
        text: &str,
        reply_to: Option<&str>,
        options: &SendOptions,
    ) -> Result<Message> {
        Ok(self
            .client
            .send_message_with(id, chat_id, text, reply_to, options)
            .await?)
    }

    async fn mark_read(&self, id: &str, chat_id: &str, message_ids: &[String]) -> Result<()> {
        if self.ghost_on(id) {
            let unread = self
                .client
                .chat_previews(id)
                .await?
                .into_iter()
                .find(|preview| preview.id == chat_id)
                .map_or(0, |preview| preview.unread);
            self.ghost
                .lock()
                .expect("ghost")
                .read
                .insert(chat_id.to_owned(), unread);
            return Ok(());
        }
        Ok(self.client.mark_read(id, chat_id, message_ids).await?)
    }

    async fn react(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
        emoji: &str,
        add: bool,
    ) -> Result<()> {
        Ok(self
            .client
            .react(id, chat_id, message_id, emoji, add)
            .await?)
    }

    async fn set_draft(&self, id: &str, chat_id: &str, text: &str) -> Result<()> {
        Ok(self.client.set_draft(id, chat_id, text).await?)
    }

    async fn message_actions(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
    ) -> Result<MessageActions> {
        Ok(self.client.message_actions(id, chat_id, message_id).await?)
    }

    async fn file(&self, id: &str, file_id: i32) -> Result<String> {
        Ok(self.client.file(id, file_id).await?)
    }

    async fn file_path(&self, id: &str, file_id: i32) -> Result<String> {
        Ok(self.client.file_path(id, file_id).await?)
    }

    async fn upload_part(
        &self,
        id: &str,
        part: Option<&str>,
        offset: u64,
        data: &str,
    ) -> Result<String> {
        Ok(self.client.upload_part(id, part, offset, data).await?)
    }

    async fn upload_abort(&self, id: &str, part: &str) -> Result<()> {
        Ok(self.client.upload_abort(id, part).await?)
    }

    async fn upload_file(&self, id: &str, path: &std::path::Path) -> Result<String> {
        Ok(self.client.upload_copy(id, path).await?)
    }

    async fn send_media(&self, id: &str, chat_id: &str, upload: Upload) -> Result<Message> {
        Ok(self.client.send_media(id, chat_id, upload).await?)
    }

    fn sendable(&self) -> &'static [MediaKind] {
        SENDABLE
    }

    /// Photos up to 10 MB; larger ones go as files. A voice message is Opus
    /// in Ogg, as Telegram's own are.
    fn takes(&self, kind: MediaKind, mime: &str, size: u64) -> bool {
        let photo = kind != MediaKind::Photo || size <= 10 * 1024 * 1024;
        let voice = kind != MediaKind::Voice
            || mime.is_empty()
            || mime.contains("ogg")
            || mime.contains("opus");
        SENDABLE.contains(&kind) && size <= UPLOAD_LIMIT && photo && voice
    }

    fn sticker_spec(&self) -> Option<crm_chat_core::StickerSpec> {
        Some(crm_chat_core::StickerSpec::TELEGRAM)
    }

    fn markup(&self) -> crm_chat_network::Markup {
        crm_chat_network::Markup::Telegram
    }

    async fn set_push_address(&self, id: &str, address: Option<PushAddress>) -> Result<()> {
        Ok(self.client.set_push_address(id, address).await?)
    }

    /// TDLib reads the push (`processPushNotification`) and makes its
    /// notifications; the account's groups it changed, keyed as the trait
    /// keys them.
    async fn pushed(&self, id: &str, payload: &str) -> Result<Vec<NoticeGroup>> {
        let groups = self.client.process_push(id, payload).await?;
        Ok(groups
            .into_iter()
            .filter(|group| group.account == id)
            .map(|group| NoticeGroup {
                group: crm_chat_network::notices::group_of(&group.chat_id),
                ..group
            })
            .collect())
    }

    /// By the chat's history, which TDLib reads back to its first message.
    async fn talk(&self, id: &str, chat_id: &str) -> Result<Talked> {
        let mut said = Vec::new();
        let mut oldest: Option<String> = None;
        for pages in 1..=TALK_PAGES {
            let page = self.client.messages(id, chat_id, oldest.as_deref()).await?;
            let whole = page.is_empty();
            let of = |message: &Message| Said::of(message, crate::service::is_joined);
            said.extend(page.iter().rev().map(of));
            let talked = Talked::of(said.iter().copied(), whole);
            if talked.talk != Talk::Unknown || whole || pages == TALK_PAGES {
                return Ok(talked);
            }
            oldest = page.into_iter().next().map(|message| message.id);
        }
        Ok(Talk::Unknown.into())
    }

    fn proves_talk(&self) -> bool {
        true
    }

    async fn news(&self, seen: u64, wait: std::time::Duration) -> Option<u64> {
        Some(self.client.news(seen, wait).await)
    }

    fn has_news(&self) -> bool {
        true
    }

    fn pushes(&self) -> bool {
        true
    }

    /// When Telegram sends FCM for the application the accounts log in as
    /// (`Client::fcm_sender`); Web Push otherwise.
    fn fcm_sender(&self) -> Option<String> {
        self.client.fcm_sender().map(str::to_owned)
    }

    fn push_content(&self) -> bool {
        true
    }

    // No `read_push`: no push was seen at a Web Push address when a chat was
    // read or a message deleted elsewhere (`docs/plans/web-push.md`). The
    // notification comes down at the next wake.

    fn sends_silently(&self) -> bool {
        true
    }

    fn covers_media(&self) -> bool {
        true
    }

    fn dice(&self) -> &'static [&'static str] {
        &crate::extras::DICE
    }

    fn view_once(&self) -> bool {
        true
    }

    fn media_timer(&self) -> bool {
        true
    }

    fn tells_service(&self) -> bool {
        true
    }

    /// Telegram stores every photo as a JPEG of its own.
    fn keeps_bytes(&self, kind: MediaKind) -> bool {
        kind != MediaKind::Photo
    }

    fn ghost(&self) -> bool {
        true
    }

    fn ghosts(&self) -> Option<&crm_chat_network::Ghosts> {
        Some(self.client.ghosts())
    }

    async fn set_ghost(&self, id: &str, on: bool) -> Result<()> {
        self.ghost_rules(id, Arc::new(move |_| on));
        {
            let mut ghost = self.ghost.lock().expect("ghost");
            if on {
                ghost.accounts.insert(id.to_owned());
            } else {
                ghost.accounts.remove(id);
                let prefix = format!("{id}:");
                ghost.read.retain(|chat, _| !chat.starts_with(&prefix));
            }
        }
        if on {
            self.client.set_online(id, false).await?;
        }
        Ok(())
    }

    fn read_receipts(&self) -> bool {
        true
    }

    fn recording_status(&self) -> bool {
        true
    }

    fn groups(&self) -> bool {
        true
    }

    fn mentions(&self) -> bool {
        true
    }

    fn formatting(&self) -> bool {
        true
    }

    fn draft_sync(&self) -> bool {
        true
    }

    fn upload_limit(&self) -> Option<u64> {
        Some(UPLOAD_LIMIT)
    }

    fn edits(&self) -> Option<&dyn Edits> {
        Some(self)
    }
    fn deletes(&self) -> Option<&dyn Deletes> {
        Some(self)
    }
    fn delete_chats(&self) -> Option<&dyn DeleteChats> {
        Some(self)
    }
    fn forwards(&self) -> Option<&dyn Forwards> {
        Some(self)
    }
    fn resending(&self) -> Option<&dyn Resend> {
        Some(self)
    }
    fn albums(&self) -> Option<&dyn Albums> {
        Some(self)
    }
    fn typing(&self) -> Option<&dyn Typing> {
        Some(self)
    }
    fn online_status(&self) -> Option<&dyn OnlineStatus> {
        Some(self)
    }
    fn message_pins(&self) -> Option<&dyn MessagePins> {
        Some(self)
    }
    fn pin_chats(&self) -> Option<&dyn PinChats> {
        Some(self)
    }
    fn archive(&self) -> Option<&dyn Archive> {
        Some(self)
    }
    fn mute(&self) -> Option<&dyn Mute> {
        Some(self)
    }
    fn mark_unread(&self) -> Option<&dyn MarkUnread> {
        Some(self)
    }
    fn auto_delete(&self) -> Option<&dyn AutoDelete> {
        Some(self)
    }
    fn search(&self) -> Option<&dyn Search> {
        Some(self)
    }
    fn jump(&self) -> Option<&dyn Jump> {
        Some(self)
    }
    fn polls(&self) -> Option<&dyn Polls> {
        Some(self)
    }
    fn bots(&self) -> Option<&dyn Bots> {
        Some(self)
    }
    fn readers(&self) -> Option<&dyn Readers> {
        Some(self)
    }
    fn link_cards(&self) -> Option<&dyn LinkCards> {
        Some(self)
    }
    fn checklists(&self) -> Option<&dyn Checklists> {
        Some(self)
    }
    fn effects(&self) -> Option<&dyn Effects> {
        Some(self)
    }
    fn articles(&self) -> Option<&dyn Articles> {
        Some(self)
    }
    fn locations(&self) -> Option<&dyn Locations> {
        Some(self)
    }
    fn live_locations(&self) -> Option<&dyn LiveLocations> {
        Some(self)
    }
    fn contacts(&self) -> Option<&dyn Contacts> {
        Some(self)
    }
    fn scheduling(&self) -> Option<&dyn Scheduling> {
        Some(self)
    }
    fn stickers(&self) -> Option<&dyn Stickers> {
        Some(self)
    }
    fn custom_emojis(&self) -> Option<&dyn CustomEmojis> {
        Some(self)
    }
    fn forums(&self) -> Option<&dyn Forums> {
        Some(self)
    }
    fn comments(&self) -> Option<&dyn Comments> {
        Some(self)
    }
    fn joining(&self) -> Option<&dyn Joining> {
        Some(self)
    }
    fn profiles(&self) -> Option<&dyn Profiles> {
        Some(self)
    }
    fn saved(&self) -> Option<&dyn SavedMessages> {
        Some(self)
    }
    fn saved_topic_list(&self) -> Option<&dyn SavedTopics> {
        Some(self)
    }
    fn backfill(&self) -> Option<&dyn Backfill> {
        Some(self)
    }
    fn translation(&self) -> Option<&dyn Translate> {
        Some(self)
    }
    fn details(&self) -> Option<&dyn Details> {
        Some(self)
    }
    fn kept_deletes(&self) -> Option<&dyn DeletedMessages> {
        Some(self)
    }
    fn secret_media(&self) -> Option<&dyn SecretMedia> {
        Some(self)
    }
    fn listened(&self) -> Option<&dyn Listened> {
        Some(self)
    }
    /// Not in the browser, whose file system cannot put one session's folder
    /// in another's place.
    fn clone_logins(&self) -> Option<&dyn CloneLogin> {
        if cfg!(target_os = "emscripten") {
            None
        } else {
            Some(self)
        }
    }

    fn approve_login(&self) -> Option<&dyn ApproveLogin> {
        Some(self)
    }

    fn group_admin(&self) -> Option<&dyn GroupAdmin> {
        Some(self)
    }
    fn people(&self) -> Option<&dyn People> {
        Some(self)
    }
    fn match_contact(&self) -> Option<&dyn MatchContacts> {
        Some(self)
    }
    fn photos_of(&self) -> Option<&dyn ProfilePhotos> {
        Some(self)
    }
    fn own_photos(&self) -> Option<&dyn OwnPhotos> {
        Some(self)
    }
    fn unseen_marks(&self) -> Option<&dyn Unseen> {
        Some(self)
    }
    fn name_people(&self) -> Option<&dyn NamePeople> {
        Some(self)
    }
    fn known_hashtags(&self) -> Option<&dyn Hashtags> {
        Some(self)
    }
    fn reactors(&self) -> Option<&dyn WhoReacted> {
        Some(self)
    }
    fn quick_react(&self) -> Option<&dyn QuickReaction> {
        Some(self)
    }
    fn streaming(&self) -> Option<&dyn Streaming> {
        Some(self)
    }
    fn gifs(&self) -> Option<&dyn Gifs> {
        Some(self)
    }
    fn quotes_parts(&self) -> bool {
        true
    }
    fn replies_elsewhere(&self) -> bool {
        true
    }
    fn speech(&self) -> Option<&dyn SpeechToText> {
        Some(self)
    }
    fn write_rules(&self) -> Option<&dyn WriteRules> {
        Some(self)
    }
    fn moderation(&self) -> Option<&dyn Moderation> {
        Some(self)
    }
    fn members_of(&self) -> Option<&dyn Members> {
        Some(self)
    }
    fn edit_chat(&self) -> Option<&dyn EditChat> {
        Some(self)
    }
    fn invites(&self) -> Option<&dyn InviteLinks> {
        Some(self)
    }
    fn clears_history(&self) -> Option<&dyn ClearHistory> {
        Some(self)
    }
    fn edit_folders(&self) -> Option<&dyn EditFolders> {
        Some(self)
    }
    fn related(&self) -> Option<&dyn Related> {
        Some(self)
    }
    fn person_notes(&self) -> Option<&dyn PersonNotes> {
        Some(self)
    }
    fn bio(&self) -> Option<&dyn OwnBio> {
        Some(self)
    }
    fn member_lists(&self) -> Option<&dyn GroupMembers> {
        Some(self)
    }
    // The settings: network/settings.rs.
    fn device_list(&self) -> Option<&dyn crm_chat_network::Devices> {
        Some(self)
    }
    fn own_profile(&self) -> Option<&dyn crm_chat_network::OwnProfile> {
        Some(self)
    }
    fn privacy_rules(&self) -> Option<&dyn crm_chat_network::Privacy> {
        Some(self)
    }
    fn blocked_list(&self) -> Option<&dyn crm_chat_network::BlockedList> {
        Some(self)
    }
    fn storage_use(&self) -> Option<&dyn crm_chat_network::Storage> {
        Some(self)
    }
    fn secret_chats(&self) -> Option<&dyn crm_chat_network::SecretChats> {
        Some(self)
    }
    fn chat_looks(&self) -> Option<&dyn crm_chat_network::ChatThemes> {
        Some(self)
    }
    fn chat_keys(&self) -> Option<&dyn crm_chat_network::ChatKeys> {
        Some(self)
    }
    /// Not in the browser, whose TDLib has none.
    fn through_proxies(&self) -> Option<&dyn crm_chat_network::Proxies> {
        if cfg!(target_os = "emscripten") {
            None
        } else {
            Some(self)
        }
    }
    fn account_password(&self) -> Option<&dyn crm_chat_network::AccountPassword> {
        Some(self)
    }
    fn passkey_list(&self) -> Option<&dyn crm_chat_network::Passkeys> {
        Some(self)
    }
    fn story_feed(&self) -> Option<&dyn Stories> {
        Some(self)
    }
    fn posts_of(&self) -> Option<&dyn Posts> {
        Some(self)
    }
}

/// One capability trait for [`Telegram`]: each method calls the client's
/// method of the same name with the same arguments. `says`: what else of the
/// trait it does.
macro_rules! capability {
    (
        $trait:ident { $(fn $name:ident(&self $(, $arg:ident: $ty:ty)*) -> $out:ty;)* }
        $(says { $($says:ident),* })?
    ) => {
        #[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
        #[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
        impl $trait for Telegram {
            $(
                async fn $name(&self $(, $arg: $ty)*) -> Result<$out> {
                    Ok(self.client.$name($($arg),*).await?)
                }
            )*
            $($(
                fn $says(&self) -> bool {
                    true
                }
            )*)?
        }
    };
}

mod settings;

capability!(Edits {
    fn edit_message(&self, id: &str, chat_id: &str, message: &str, text: &str) -> Message;
    fn replace_media(&self, id: &str, chat_id: &str, message: &str, upload: Upload) -> Message;
} says { captions, replaces_media });

capability!(WriteRules {
    fn write_rule(&self, id: &str, chat_id: &str) -> WriteRule;
});

capability!(Moderation {
    fn set_role(&self, id: &str, chat_id: &str, user: &str, role: Role) -> ();
    fn group_rules(&self, id: &str, chat_id: &str) -> GroupRules;
    fn set_refused(&self, id: &str, chat_id: &str, refused: &[MemberRight]) -> ();
    fn set_slow_mode(&self, id: &str, chat_id: &str, seconds: i32) -> ();
    fn set_tag(&self, id: &str, chat_id: &str, user: &str, tag: &str) -> ();
    fn admin_log(&self, id: &str, chat_id: &str, next: Option<&str>) -> AdminLog;
});

capability!(Members {
    fn members(&self, id: &str, chat_id: &str, filter: MemberFilter, query: &str, next: Option<&str>) -> Roster;
    fn own_role(&self, id: &str, chat_id: &str) -> Role;
});

capability!(EditChat {
    fn edit_rule(&self, id: &str, chat_id: &str) -> EditRule;
    fn set_title(&self, id: &str, chat_id: &str, title: &str) -> ();
});

capability!(InviteLinks {
    fn invite_links(&self, id: &str, chat_id: &str) -> Vec<InviteLink>;
    fn make_link(&self, id: &str, chat_id: &str, rules: &LinkRules) -> InviteLink;
    fn change_link(&self, id: &str, chat_id: &str, link: &str, rules: &LinkRules) -> InviteLink;
    fn end_link(&self, id: &str, chat_id: &str, link: &str) -> ();
    fn join_asks(&self, id: &str, chat_id: &str) -> Vec<JoinAsk>;
    fn answer_ask(&self, id: &str, chat_id: &str, user: &str, accept: bool) -> ();
});

capability!(ClearHistory {
    fn clear_rule(&self, id: &str, chat_id: &str) -> ClearRule;
    fn clear_history(&self, id: &str, chat_id: &str, from: i64, to: i64, everyone: bool) -> ();
});

capability!(EditFolders {
    fn folder_rules(&self, id: &str, folder: i32) -> FolderRules;
    fn save_folder(&self, id: &str, folder: Option<i32>, rules: &FolderRules) -> i32;
    fn delete_folder(&self, id: &str, folder: i32) -> ();
    fn order_folders(&self, id: &str, folders: &[i32]) -> ();
    fn folder_link(&self, id: &str, folder: i32) -> String;
});

capability!(Related {
    fn common_groups(&self, id: &str, chat_id: &str, next: Option<&str>) -> NamedChats;
    fn similar_channels(&self, id: &str, chat_id: &str) -> NamedChats;
});

capability!(PersonNotes {
    fn person_note(&self, id: &str, user: &str) -> String;
    fn set_person_note(&self, id: &str, user: &str, text: &str) -> ();
});

capability!(Deletes {
    fn delete_messages(&self, id: &str, chat_id: &str, message_ids: &[String], revoke: bool) -> ();
});

capability!(DeleteChats {
    fn delete_chat(&self, id: &str, chat_id: &str, revoke: bool) -> ();
});

capability!(Forwards {
    fn forward_messages(&self, id: &str, from_chat_id: &str, message_ids: &[String], to_chat_id: &str) -> Vec<Message>;
    fn forward_how(&self, id: &str, from_chat_id: &str, message_ids: &[String], to_chat_id: &str, how: &ForwardHow) -> Vec<Message>;
    fn forwards_itself(&self, id: &str, chat_id: &str, message_id: &str) -> bool;
    fn forward_target(&self, id: &str, forward: &Forward) -> ForwardTarget;
} says { hides_sender, hides_caption });

capability!(Resend {
    fn resend(&self, id: &str, chat_id: &str, message_ids: &[String]) -> ();
});

capability!(Albums {
    fn send_album(&self, id: &str, chat_id: &str, uploads: Vec<Upload>) -> Vec<Message>;
});

capability!(MessagePins {
    fn pinned_message(&self, id: &str, chat_id: &str) -> Option<Message>;
    fn set_message_pinned(&self, id: &str, chat_id: &str, message: &str, pinned: bool) -> ();
    fn pinned_messages(&self, id: &str, chat_id: &str, from: Option<&str>) -> SharedPage;
    fn unpin_all(&self, id: &str, chat_id: &str) -> ();
    fn pin_with_notice(&self, id: &str, chat_id: &str, message: &str) -> ();
} says { many_pins, pin_notice });

capability!(PinChats {
    fn set_pinned(&self, id: &str, chat_id: &str, pinned: bool, archived: bool) -> ();
    fn order_pinned(&self, id: &str, chat_ids: &[String], archived: bool) -> ();
} says { orders });

capability!(Archive {
    fn set_archived(&self, id: &str, chat_id: &str, archived: bool) -> ();
});

capability!(Mute {
    fn set_muted(&self, id: &str, chat_id: &str, muted: bool) -> ();
    fn mute_for(&self, id: &str, chat_id: &str, seconds: u32) -> ();
} says { for_a_time });

capability!(MarkUnread {
    fn set_chat_read(&self, id: &str, chat_id: &str, read: bool) -> ();
});

capability!(AutoDelete {
    fn set_auto_delete(&self, id: &str, chat_id: &str, seconds: i32) -> ();
    fn new_chat_timer(&self, id: &str) -> i32;
    fn set_new_chat_timer(&self, id: &str, seconds: i32) -> i32;
} says { new_chats });

capability!(Search {
    fn search_chats(&self, id: &str, query: &str) -> Vec<FoundChat>;
    fn search_messages(&self, id: &str, query: &str) -> Vec<FoundMessage>;
    fn search_chat_messages(&self, id: &str, chat_id: &str, query: &str) -> Vec<Message>;
    fn search_chat_from(&self, id: &str, chat_id: &str, query: &str, sender: Option<&str>) -> Vec<Message>;
    fn chat_members(&self, id: &str, chat_id: &str, query: &str) -> Vec<Sender>;
    fn find_messages(&self, id: &str, query: &SearchQuery) -> FoundPage;
} says { search_filters, public_posts });

capability!(Jump {
    fn messages_around(&self, id: &str, chat_id: &str, message: &str) -> Vec<Message>;
    fn messages_after(&self, id: &str, chat_id: &str, after: &str) -> Vec<Message>;
    fn message_at(&self, id: &str, chat_id: &str, date: i32) -> Option<String>;
} says { by_date });

capability!(Polls {
    fn send_poll(&self, id: &str, chat_id: &str, poll: &NewPoll, options: &SendOptions) -> Message;
    fn vote(&self, id: &str, chat_id: &str, message: &str, option_ids: &[i32]) -> ();
    fn poll_voters(&self, id: &str, chat_id: &str, message: &str, option_id: i32) -> Vec<String>;
    fn stop_poll(&self, id: &str, chat_id: &str, message: &str) -> ();
    fn poll_voters_page(&self, id: &str, chat_id: &str, message: &str, option_id: i32, from: Option<&str>) -> PeoplePage;
    fn add_poll_option(&self, id: &str, chat_id: &str, message: &str, text: &str) -> ();
} says { open_polls, poll_photos });

capability!(Bots {
    fn press_button(&self, id: &str, chat_id: &str, message: &str, button: &str) -> ButtonAnswer;
    fn bot_menu(&self, id: &str, chat_id: &str) -> BotMenu;
    fn chat_keyboard(&self, id: &str, chat_id: &str) -> Option<ChatKeyboard>;
    fn start_bot(&self, id: &str, chat_id: &str, start: &str) -> Message;
});

capability!(Readers {
    fn read_by(&self, id: &str, chat_id: &str, message: &str) -> ReadBy;
});

capability!(LinkCards {
    fn link_card(&self, id: &str, chat_id: &str, text: &str, choice: &LinkCard) -> Option<LinkPreview>;
} says { layouts });

capability!(Checklists {
    fn mark_task(&self, id: &str, chat_id: &str, message: &str, task: i32, done: bool) -> ();
    fn add_task(&self, id: &str, chat_id: &str, message: &str, text: &str) -> ();
});

capability!(Effects {
    fn message_effects(&self, id: &str) -> Vec<MessageEffect>;
    fn message_effect(&self, id: &str, effect: &str) -> MessageEffect;
    fn reaction_animation(&self, id: &str, emoji: &str) -> Option<BigEmoji>;
});

capability!(Articles {
    fn article(&self, id: &str, url: &str) -> Option<Article>;
    fn whole_message(&self, id: &str, chat_id: &str, message: &str) -> Article;
});

capability!(Locations {
    fn send_location(&self, id: &str, chat_id: &str, location: &NewLocation, options: &SendOptions) -> Message;
});

capability!(LiveLocations {
    fn start_live_location(&self, id: &str, chat_id: &str, point: &LivePoint, seconds: i32) -> Message;
    fn move_live_location(&self, id: &str, chat_id: &str, message: &str, point: &LivePoint) -> ();
    fn stop_live_location(&self, id: &str, chat_id: &str, message: &str) -> ();
    fn live_shares(&self, id: &str) -> Vec<LiveShare>;
});

capability!(Contacts {
    fn send_contact(&self, id: &str, chat_id: &str, contact: &Contact, options: &SendOptions) -> Message;
    fn contacts(&self, id: &str) -> Vec<Contact>;
    fn contact_chat(&self, id: &str, contact: &Contact) -> Option<ChatPreview>;
});

capability!(Scheduling {
    fn scheduled_messages(&self, id: &str, chat_id: &str) -> Vec<Message>;
    fn reschedule(&self, id: &str, chat_id: &str, message: &str, schedule: Option<Schedule>) -> ();
});

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Stickers for Telegram {
    async fn sticker_packs(&self, id: &str) -> Result<Vec<StickerPack>> {
        Ok(self.client.sticker_packs(id).await?)
    }
    async fn sticker_pack(&self, id: &str, set: &str) -> Result<StickerPack> {
        Ok(self.client.sticker_pack(id, set).await?)
    }
    async fn sticker_pack_named(&self, id: &str, name: &str) -> Result<StickerPack> {
        Ok(self.client.sticker_pack_named(id, name).await?)
    }
    async fn recent_stickers(&self, id: &str) -> Result<Vec<StickerItem>> {
        Ok(self.client.recent_stickers(id).await?)
    }
    async fn set_sticker_pack_installed(&self, id: &str, set: &str, installed: bool) -> Result<()> {
        Ok(self
            .client
            .set_sticker_pack_installed(id, set, installed)
            .await?)
    }
    async fn search_stickers(&self, id: &str, query: &str) -> Result<Vec<StickerItem>> {
        Ok(self.client.search_stickers(id, query).await?)
    }
    async fn send_sticker(
        &self,
        id: &str,
        chat_id: &str,
        sticker: StickerItem,
        reply_to: Option<&str>,
    ) -> Result<Message> {
        let options = SendOptions::default();
        self.send_sticker_as(id, chat_id, sticker, reply_to, &options)
            .await
    }
    async fn send_sticker_as(
        &self,
        id: &str,
        chat_id: &str,
        sticker: StickerItem,
        reply_to: Option<&str>,
        options: &SendOptions,
    ) -> Result<Message> {
        Ok(self
            .client
            .send_sticker(id, chat_id, sticker, reply_to, options)
            .await?)
    }
}

// `chat_view.rs`.

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Unseen for Telegram {
    fn unseen_kinds(&self) -> &'static [UnseenKind] {
        &UnseenKind::ALL
    }
    async fn unseen(&self, id: &str, chat_id: &str, kind: UnseenKind) -> Result<Vec<String>> {
        Ok(self.client.unseen(id, chat_id, kind).await?)
    }
    async fn see_all(&self, id: &str, chat_id: &str, kind: UnseenKind) -> Result<()> {
        Ok(self.client.see_all(id, chat_id, kind).await?)
    }
}

capability!(NamePeople {
    fn mentionable(&self, id: &str, chat_id: &str, query: &str) -> Vec<Mentionable>;
});

capability!(Hashtags {
    fn hashtags(&self, id: &str, prefix: &str) -> Vec<String>;
});

capability!(WhoReacted {
    fn who_reacted(&self, id: &str, chat_id: &str, message_id: &str, emoji: Option<&str>, from: Option<&str>) -> ReactorPage;
});

capability!(QuickReaction {
    fn quick_reaction(&self, id: &str) -> String;
    fn set_quick_reaction(&self, id: &str, emoji: &str) -> ();
});

capability!(Streaming {
    fn file_piece(&self, id: &str, file_id: i32, offset: u64, length: u64) -> FilePiece;
    fn stop_streaming(&self, id: &str, file_id: i32) -> ();
    fn video_qualities(&self, id: &str, chat_id: &str, message_id: &str) -> Vec<VideoQuality>;
});

capability!(Gifs {
    fn saved_gifs(&self, id: &str) -> Vec<GifItem>;
    fn save_gif(&self, id: &str, chat_id: &str, message_id: &str) -> ();
    fn unsave_gif(&self, id: &str, gif: &GifItem) -> ();
    fn search_gifs(&self, id: &str, query: &str, from: Option<&str>) -> GifPage;
    fn send_gif(&self, id: &str, chat_id: &str, gif: &GifItem, reply_to: Option<&str>, options: &SendOptions) -> Message;
});

capability!(CustomEmojis {
    fn custom_emoji(&self, id: &str, ids: &[String]) -> Vec<CustomEmoji>;
});

capability!(GroupAdmin {
    fn own_user_id(&self, id: &str) -> String;
    fn create_group(&self, id: &str, title: &str, members: &[String]) -> Chat;
    fn leave_group(&self, id: &str, chat_id: &str) -> ();
    fn delete_group(&self, id: &str, chat_id: &str) -> ();
});

capability!(MatchContacts {
    fn match_contacts(&self, id: &str, contacts: &[Contact]) -> Vec<ContactMatch>;
});

capability!(ProfilePhotos {
    fn profile_photos(&self, id: &str, user: &str, from: Option<&str>) -> PhotoPage;
    fn chat_photos(&self, id: &str, chat_id: &str, from: Option<&str>) -> PhotoPage;
});

capability!(OwnPhotos {
    fn add_own_photo(&self, id: &str, photo: Upload) -> PhotoPage;
    fn set_own_photo(&self, id: &str, photo: &str) -> PhotoPage;
    fn delete_own_photo(&self, id: &str, photo: &str) -> PhotoPage;
    fn add_chat_photo(&self, id: &str, chat_id: &str, photo: Upload) -> PhotoPage;
    fn delete_chat_photo(&self, id: &str, chat_id: &str, photo: &str) -> PhotoPage;
});

capability!(GroupMembers {
    fn group_members(&self, id: &str, chat_id: &str, from: Option<&str>) -> MemberPage;
});

capability!(OwnBio {
    fn own_bio(&self, id: &str) -> BioText;
    fn own_bio_now(&self, id: &str) -> BioText;
    fn set_own_bio(&self, id: &str, text: &str) -> BioText;
});

capability!(Stories {
    fn story_authors(&self, id: &str) -> Vec<StoryAuthor>;
    fn stories(&self, id: &str, user: &str) -> Vec<Story>;
    fn reply_to_story(&self, id: &str, user: &str, story: &str, text: &str) -> Message;
    fn react_to_story(&self, id: &str, user: &str, story: &str, emoji: &str) -> ();
});

capability!(Posts {
    fn posts(&self, id: &str, user: &str, from: Option<&str>) -> PostPage;
});

/// Telegram has no friend requests or following: nobody asks this account,
/// and it asks nobody.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl People for Telegram {
    async fn find_people(&self, id: &str, query: &str) -> Result<Vec<Person>> {
        Ok(self.client.find_people(id, query).await?)
    }

    async fn person(&self, id: &str, user: &str) -> Result<Person> {
        Ok(self.client.person(id, user).await?)
    }

    async fn person_of_chat(&self, id: &str, chat_id: &str) -> Result<Option<Person>> {
        Ok(self.client.person_of_chat(id, chat_id).await?)
    }

    /// Telegram takes no note with a contact.
    async fn relate(
        &self,
        id: &str,
        user: &str,
        action: PersonAction,
        _note: &str,
    ) -> Result<Person> {
        Ok(self.client.relate(id, user, action).await?)
    }

    async fn people_asking(&self, _id: &str) -> Result<Vec<Person>> {
        Ok(Vec::new())
    }

    async fn person_chat(&self, id: &str, user: &str) -> Result<ChatPreview> {
        Ok(self.client.person_chat(id, user).await?)
    }
}

capability!(Forums {
    fn forum_topics(&self, id: &str, chat_id: &str, next: Option<&str>) -> TopicPage;
    fn forum_topic(&self, id: &str, chat_id: &str, topic_id: i32) -> ForumTopic;
    fn create_forum(&self, id: &str, title: &str) -> String;
    fn make_forum(&self, id: &str, chat_id: &str) -> ();
    fn create_topic(&self, id: &str, chat_id: &str, name: &str) -> TopicInfo;
    fn topic_icons(&self, id: &str) -> Vec<TopicIcon>;
    fn edit_topic(&self, id: &str, chat_id: &str, topic_id: i32, name: &str, icon: Option<&str>) -> ();
    fn set_topic_closed(&self, id: &str, chat_id: &str, topic_id: i32, closed: bool) -> ();
    fn set_topic_pinned(&self, id: &str, chat_id: &str, topic_id: i32, pinned: bool) -> ();
    fn set_topic_muted(&self, id: &str, chat_id: &str, topic_id: i32, muted: bool) -> ();
} says { manages });

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Comments for Telegram {
    async fn comment_thread(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
    ) -> Result<CommentThread> {
        Ok(self.client.comment_thread(id, chat_id, message).await?)
    }

    async fn discussion_group(&self, id: &str, chat_id: &str) -> Result<Option<String>> {
        Ok(self.client.discussion_group(id, chat_id).await?)
    }

    async fn set_discussion_group(&self, id: &str, channel_id: &str, group_id: &str) -> Result<()> {
        Ok(self
            .client
            .set_discussion_group(id, channel_id, group_id)
            .await?)
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Joining for Telegram {
    fn link_hosts(&self) -> &'static [&'static str] {
        &["t.me", "telegram.me", "telegram.dog", "tg:"]
    }

    fn makes_channels(&self) -> bool {
        true
    }

    async fn membership(&self, id: &str, chat_id: &str) -> Result<Membership> {
        Ok(self.client.membership(id, chat_id).await?)
    }

    async fn open_link(&self, id: &str, url: &str) -> Result<LinkTarget> {
        Ok(self.client.open_link(id, url).await?)
    }

    async fn join_chat(&self, id: &str, chat_id: &str) -> Result<Joined> {
        Ok(self.client.join_chat(id, chat_id).await?)
    }

    async fn join_by_invite(&self, id: &str, link: &str) -> Result<Joined> {
        Ok(self.client.join_by_invite(id, link).await?)
    }

    async fn invite_link(&self, id: &str, chat_id: &str) -> Result<String> {
        Ok(self.client.invite_link(id, chat_id).await?)
    }

    async fn create_chat(
        &self,
        id: &str,
        title: &str,
        description: &str,
        channel: bool,
    ) -> Result<ChatPreview> {
        Ok(self
            .client
            .create_chat(id, title, description, channel)
            .await?)
    }

    /// Telegram's user ids are numbers.
    async fn add_member(&self, id: &str, chat_id: &str, user_id: &str) -> Result<()> {
        let user_id = crm_chat_network::user_id(user_id)
            .parse::<i64>()
            .map_err(|_| Error::new("user id is not a Telegram id"))?;
        Ok(self.client.add_member(id, chat_id, user_id).await?)
    }

    async fn set_public_name(&self, id: &str, chat_id: &str, name: &str) -> Result<String> {
        Ok(self.client.set_public_name(id, chat_id, name).await?)
    }
}

capability!(Profiles {
    fn chat_profile(&self, id: &str, chat_id: &str) -> ChatProfile;
    fn count_online(&self, id: &str, chat_id: &str, on: bool) -> ();
    fn shared_media(&self, id: &str, chat_id: &str, kind: SharedKind, from: Option<&str>, topic: Option<&str>) -> SharedPage;
    fn shared_counts(&self, id: &str, chat_id: &str, topic: Option<&str>) -> Vec<SharedCount>;
    fn set_username(&self, id: &str, name: &str) -> String;
    fn set_description(&self, id: &str, chat_id: &str, text: &str) -> ();
});

capability!(SavedMessages {
    fn saved_messages(&self, id: &str) -> Chat;
});

capability!(SavedTopics {
    fn saved_topics(&self, id: &str) -> Vec<SavedTopic>;
    fn saved_topic_messages(&self, id: &str, topic: &str, from: Option<&str>) -> SharedPage;
});

capability!(Backfill {
    fn first_message(&self, id: &str, chat_id: &str) -> Option<String>;
    fn cancel_first_message(&self, id: &str, chat_id: &str) -> ();
    fn set_background_download(&self, id: &str, on: bool) -> ();
});

capability!(Translate {
    fn translate(&self, id: &str, chat_id: &str, message: &str, language: &str) -> Translation;
});

capability!(SpeechToText {
    fn transcribe(&self, id: &str, chat_id: &str, message_id: &str) -> Transcript;
    fn speech_allowance(&self, id: &str) -> SpeechAllowance;
});

capability!(Details {
    fn message_details(&self, id: &str, chat_id: &str, message_id: &str) -> MessageDetails;
});

capability!(DeletedMessages {
    fn deleted_messages(&self, id: &str, chat_id: &str) -> Vec<Message>;
    fn clear_deleted(&self, id: &str, chat_id: &str) -> usize;
});

capability!(ApproveLogin {
    fn confirm_qr(&self, id: &str, link: &str) -> ();
    fn this_session(&self, id: &str) -> String;
    fn end_session(&self, id: &str, session: &str) -> ();
});

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl CloneLogin for Telegram {
    async fn clone_wanted(&self, id: &str) -> Result<bool> {
        Ok(self.client.session_application(id).await? != self.api_id)
    }

    async fn clone_login(&self, id: &str) -> Result<AuthStep> {
        Ok(self
            .client
            .clone_login(id, self.api_id, &self.api_hash)
            .await?)
    }

    async fn clone_password(&self, id: &str, password: &str) -> Result<AuthStep> {
        Ok(self.client.clone_password(id, password).await?)
    }

    async fn clone_cancel(&self, id: &str) -> Result<()> {
        Ok(self.client.clone_cancel(id).await?)
    }
}

// In ghost mode Telegram is not told of typing, playing or opening, and the
// account stays offline (`Ghost`).

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Typing for Telegram {
    async fn chat_action(&self, id: &str, chat_id: &str, action: Activity) -> Result<()> {
        if self.ghost_on(id) {
            return Ok(());
        }
        Ok(self.client.chat_action(id, chat_id, action).await?)
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl OnlineStatus for Telegram {
    async fn presence(&self, id: &str, chat_id: &str) -> Result<Presence> {
        Ok(self.client.presence(id, chat_id).await?)
    }

    async fn set_online(&self, id: &str, online: bool) -> Result<()> {
        let online = online && !self.ghost_on(id);
        Ok(self.client.set_online(id, online).await?)
    }

    fn hides_online(&self) -> bool {
        true
    }

    async fn hide_online(&self, id: &str, chat_id: &str, hidden: bool) -> Result<bool> {
        Ok(self.client.hide_online(id, chat_id, hidden).await?)
    }
}

/// In ghost mode secret media is kept without opening it: Telegram's timer
/// does not start and the sender does not see it opened.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl SecretMedia for Telegram {
    async fn open_secret(&self, id: &str, chat_id: &str, message_id: &str) -> Result<Message> {
        if self.ghost_on(id) {
            return Ok(self.client.keep(id, chat_id, message_id).await?);
        }
        Ok(self.client.open_secret(id, chat_id, message_id).await?)
    }

    async fn keep(&self, id: &str, chat_id: &str, message_id: &str) -> Result<Message> {
        Ok(self.client.keep(id, chat_id, message_id).await?)
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Listened for Telegram {
    async fn open_content(&self, id: &str, chat_id: &str, message_id: &str) -> Result<()> {
        if self.ghost_on(id) {
            return Ok(());
        }
        Ok(self.client.open_content(id, chat_id, message_id).await?)
    }
}
