//! Networks for this crate's own tests: [`Bare`], the core alone, in
//! memory, and [`Everything`], which has every capability (their methods
//! fail). They show the traits can be implemented and used as `dyn`; the
//! real mock network (decision 7) is a crate of its own. With the `testing`
//! feature they are public: the network half's runner
//! (`integration/networks`) runs the scenarios on `Everything` to check
//! itself, and the shell dispatcher's tests use them.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Duration;

use async_trait::async_trait;
use crm_chat_core::{
    Account, Activity, Article, AuthStep, BackupCheck, BackupMethod, BackupState, BioText,
    BlockedPage, BotMenu, ButtonAnswer, Chat, ChatKey, ChatKeyboard, ChatKind, ChatPreview,
    ChatProfile, ChatTheme, ClearRule, CommentThread, CommunityPlace, Connection, Contact,
    ContactMatch, CustomEmoji, DetailChange, DeviceList, EditRule, EmojiPack, FolderRules,
    ForumRule, ForumTopic, Forward, ForwardTarget, FoundChat, FoundMessage, GifItem, GifPage,
    GroupRules, InviteLink, JoinAsk, Joined, LinkCard, LinkPreview, LinkRules, LinkTarget,
    LiveEvent, LivePoint, LiveShare, MediaKind, MemberFilter, MemberPage, MemberRight, Membership,
    Mentionable, Message, MessageDetails, MessageEffect, NamedChats, NewEvent, NewLocation,
    NewPoll, NewStory, NewThread, NewTopic, NotedPage, NoticeLevel, OwnDetails, OwnStatus, Passkey,
    PasswordChange, PasswordState, Person, PersonAction, PhotoPage, PlannedEvent, PostPage,
    Presence, PrivacyKey, PrivacyRule, PrivacySetting, Proxy, ProxyKind, ProxyList, PushAddress,
    QuickReply, ReactorPage, ReadBy, Receipt, Reply, Role, Roster, SavedTopic, Schedule,
    SendOptions, Sender, SharedCount, SharedKind, SharedPage, SpeechAllowance, StatusKind,
    StickerItem, StickerPack, StorageClear, StorageUse, Story, StoryAudience, StoryAuthor,
    TopicGroup, TopicInfo, TopicPage, Transcript, Translation, UnseenKind, Upload, WriteRule,
};

use crate::capabilities::*;
use crate::chat_view::*;
use crate::communities::*;
use crate::extras::*;
use crate::forums::RunForums;
use crate::groups::*;
use crate::inbox::*;
use crate::news::News;
use crate::people::*;
use crate::quick::*;
use crate::rooms::*;
use crate::settings::{
    AccountPassword, BlockedList, ChatKeys, ChatThemes, Devices, OwnProfile, Passkeys, Privacy,
    Proxies, SecretChats, SpamReports, Storage,
};
use crate::speech::SpeechToText;
use crate::{Error, LoginInput, LoginKind, LoginMethod, Network, PrivateReading, Result};

/// A chat row with a title, a line and an unread count.
pub fn preview(id: &str, unread: i32, muted: bool) -> ChatPreview {
    ChatPreview {
        id: id.into(),
        text: "last line".into(),
        label: false,
        by: None,
        by_id: String::new(),
        date: 100,
        unread,
        unread_at_least: false,
        receipt: Receipt::None,
        draft: String::new(),
        photo: None,
        mini: None,
        title: "Ann".into(),
        kind: ChatKind::Dialog,
        pinned: false,
        archived: false,
        order: "0".into(),
        muted,
        folders: Vec::new(),
        marked_unread: false,
        read_outbox: String::new(),
        auto_delete: 0,
        can_delete_for_all: false,
        forum: false,
        thread: None,
        scheduled: false,
        mentions: 0,
        carriage: None,
        closed: None,
        badge: None,
        read_inbox: String::new(),
        reactions: 0,
        sim: None,
        encrypted: false,
        bot: false,
        mute_for_good: false,
        service_line: false,
        shared: false,
        thread_name: None,
        one: None,
    }
}

/// A message from Ann (or to her, `outgoing`).
pub fn message(id: &str, date: i32, outgoing: bool, text: &str) -> Message {
    Message {
        id: id.into(),
        text: text.into(),
        outgoing,
        date,
        sender: Some(Sender {
            id: "u1".into(),
            name: "Ann".into(),
        }),
        ..Message::default()
    }
}

fn no() -> Error {
    Error::new("not in this test network")
}

/// One chat's state in [`Bare`].
#[derive(Default)]
struct Thread {
    messages: Vec<Message>,
    unread: i32,
    /// "" for the default, "Ann", a dialog.
    title: String,
    kind: Option<ChatKind>,
}

/// The core alone: one account `b` with one chat `b:1` ("Ann"), in memory.
#[derive(Default)]
pub struct Bare {
    chats: Mutex<BTreeMap<String, Thread>>,
    /// Bytes taken by `upload_part`.
    uploaded: Mutex<usize>,
    /// Counted at each message from the other side, once it is listened to
    /// ([`Bare::told`]).
    news: std::sync::OnceLock<News>,
}

impl Bare {
    /// One that can be asked for `news`.
    pub fn told() -> Self {
        let bare = Self::default();
        let _ = bare.news.set(News::default());
        bare
    }

    fn with<T>(&self, chat_id: &str, work: impl FnOnce(&mut Thread) -> T) -> T {
        let mut chats = self.chats.lock().expect("not poisoned");
        work(chats.entry(chat_id.to_owned()).or_default())
    }

    /// A message from the other side arrives.
    pub fn receive(&self, chat_id: &str, text: &str) {
        self.with(chat_id, |thread| {
            let n = thread.messages.len() as i32 + 1;
            thread
                .messages
                .push(message(&n.to_string(), n * 10, false, text));
            thread.unread += 1;
        });
        if let Some(news) = self.news.get() {
            news.raise();
        }
    }

    /// A chat with this title and kind is in the list.
    pub fn open(&self, chat_id: &str, title: &str, kind: ChatKind) {
        self.with(chat_id, |thread| {
            thread.title = title.into();
            thread.kind = Some(kind);
        });
    }

    /// How many bytes came up in parts.
    pub fn uploaded(&self) -> usize {
        *self.uploaded.lock().expect("not poisoned")
    }

    /// The chat's unread count.
    pub fn unread(&self, chat_id: &str) -> i32 {
        self.with(chat_id, |thread| thread.unread)
    }
}

#[async_trait]
impl Network for Bare {
    fn network(&self) -> crm_chat_core::Network {
        crm_chat_core::Network::WhatsApp
    }

    fn login_kinds(&self) -> &'static [LoginKind] {
        &[LoginKind::Qr]
    }

    async fn restore(&self) -> Result<Vec<Account>> {
        Ok(Vec::new())
    }

    async fn close(&self) {}

    async fn logout(&self, _id: &str) -> Result<()> {
        Ok(())
    }

    async fn load_account(&self, id: &str) -> Result<Account> {
        Ok(Account {
            id: id.into(),
            title: "B".into(),
            network: self.network(),
            chats: Vec::new(),
            user: String::new(),
            handle: String::new(),
            reach: crm_chat_core::Reach::default(),
            added: 0,
        })
    }

    async fn begin_login(&self, id: &str, method: LoginMethod) -> Result<AuthStep> {
        match method {
            LoginMethod::Qr => Ok(AuthStep::Qr {
                id: id.into(),
                link: "qr".into(),
            }),
            _ => Err(no()),
        }
    }

    async fn submit(&self, _id: &str, _input: LoginInput) -> Result<AuthStep> {
        Err(no())
    }

    async fn poll(&self, id: &str) -> Result<AuthStep> {
        Ok(AuthStep::Authorized {
            account: self.load_account(id).await?,
        })
    }

    async fn connection(&self, _id: &str) -> Result<Connection> {
        Ok(Connection::Ready)
    }

    async fn chat_previews(&self, _id: &str) -> Result<Vec<ChatPreview>> {
        let chats = self.chats.lock().expect("not poisoned");
        Ok(chats
            .iter()
            .map(|(id, thread)| {
                let mut row = preview(id, thread.unread, false);
                if let Some(kind) = thread.kind {
                    row.kind = kind;
                    row.title = thread.title.clone();
                }
                if let Some(last) = thread.messages.last() {
                    row.text = last.text.clone();
                    row.date = last.date;
                    row.receipt = if last.outgoing {
                        Receipt::Sent
                    } else {
                        Receipt::None
                    };
                }
                row
            })
            .collect())
    }

    async fn messages(
        &self,
        _id: &str,
        chat_id: &str,
        _before: Option<&str>,
    ) -> Result<Vec<Message>> {
        Ok(self.with(chat_id, |thread| thread.messages.clone()))
    }

    async fn news(&self, seen: u64, wait: Duration) -> Option<u64> {
        let news = self.news.get()?;
        // No clock here: a wait ends with the next message.
        if !wait.is_zero() {
            news.past(seen).await;
        }
        Some(news.count())
    }

    fn has_news(&self) -> bool {
        self.news.get().is_some()
    }

    async fn updates(&self, _id: &str, _first: bool) -> Result<Vec<LiveEvent>> {
        Ok(Vec::new())
    }

    async fn send_message(
        &self,
        _id: &str,
        chat_id: &str,
        text: &str,
        reply_to: Option<&str>,
        _options: &SendOptions,
    ) -> Result<Message> {
        Ok(self.with(chat_id, |thread| {
            let n = thread.messages.len() as i32 + 1;
            let mut sent = message(&n.to_string(), n * 10, true, text);
            sent.reply = reply_to.map(|to| Reply {
                message_id: to.into(),
                chat_id: String::new(),
                sender: String::new(),
                sender_id: String::new(),
                text: String::new(),
                label: false,
                quoted: false,
            });
            thread.messages.push(sent.clone());
            sent
        }))
    }

    async fn mark_read(&self, _id: &str, chat_id: &str, _message_ids: &[String]) -> Result<()> {
        self.with(chat_id, |thread| thread.unread = 0);
        Ok(())
    }

    async fn react(&self, _: &str, _: &str, _: &str, _: &str, _: bool) -> Result<()> {
        Ok(())
    }

    async fn set_draft(&self, _id: &str, _chat_id: &str, _text: &str) -> Result<()> {
        Ok(())
    }

    async fn file(&self, _id: &str, _file_id: i32) -> Result<String> {
        Err(no())
    }

    async fn file_path(&self, _id: &str, _file_id: i32) -> Result<String> {
        Err(no())
    }

    async fn upload_part(
        &self,
        _id: &str,
        part: Option<&str>,
        _offset: u64,
        data: &str,
    ) -> Result<String> {
        use base64::Engine;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(data)
            .map_err(|error| Error::new(error.to_string()))?;
        *self.uploaded.lock().expect("not poisoned") += bytes.len();
        Ok(part.unwrap_or("part-1").to_owned())
    }

    async fn upload_abort(&self, _id: &str, _part: &str) -> Result<()> {
        Ok(())
    }

    async fn send_media(&self, id: &str, chat_id: &str, upload: Upload) -> Result<Message> {
        self.send_message(id, chat_id, &upload.caption, None, &SendOptions::default())
            .await
    }

    async fn set_push_address(&self, _id: &str, _address: Option<PushAddress>) -> Result<()> {
        Ok(())
    }
}

/// Every capability and behaviour; the core is [`Bare`]'s, the
/// capabilities fail.
#[derive(Default)]
pub struct Everything(Bare);

const EVERYTHING_SENDS: &[MediaKind] = &[
    MediaKind::Photo,
    MediaKind::Video,
    MediaKind::Voice,
    MediaKind::VideoNote,
    MediaKind::Document,
];

#[async_trait]
impl Network for Everything {
    fn network(&self) -> crm_chat_core::Network {
        crm_chat_core::Network::Telegram
    }
    fn login_kinds(&self) -> &'static [LoginKind] {
        &[
            LoginKind::Qr,
            LoginKind::Code,
            LoginKind::PairCode,
            LoginKind::Password,
            LoginKind::Window,
            LoginKind::Keys,
        ]
    }
    fn push_content(&self) -> bool {
        true
    }
    fn read_push(&self) -> bool {
        true
    }
    fn read_receipts(&self) -> bool {
        true
    }
    fn delivery_receipts(&self) -> bool {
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
    fn spoilers(&self) -> bool {
        true
    }
    fn draft_sync(&self) -> bool {
        true
    }
    fn upload_limit(&self) -> Option<u64> {
        Some(2 * 1000 * 1000 * 1000)
    }
    fn requests(&self) -> Option<&dyn Requests> {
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
    fn carrier_text(&self) -> Option<&dyn CarrierTexts> {
        Some(self)
    }
    fn sims(&self) -> Option<&dyn SimCards> {
        Some(self)
    }
    fn address_book(&self) -> Option<&dyn PhoneBook> {
        Some(self)
    }
    fn top_people_of(&self) -> Option<&dyn TopPeople> {
        Some(self)
    }
    fn speech(&self) -> Option<&dyn SpeechToText> {
        Some(self)
    }
    fn own_names(&self) -> Option<&dyn OwnNames> {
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
    fn run_forums(&self) -> Option<&dyn RunForums> {
        Some(self)
    }
    fn mentions_inbox(&self) -> Option<&dyn MentionsInbox> {
        Some(self)
    }
    fn kept(&self) -> Option<&dyn KeptMessages> {
        Some(self)
    }
    fn person_notes(&self) -> Option<&dyn PersonNotes> {
        Some(self)
    }
    fn events(&self) -> Option<&dyn GroupEvents> {
        Some(self)
    }
    fn communities(&self) -> Option<&dyn Communities> {
        Some(self)
    }
    fn keeps_replies(&self) -> Option<&dyn QuickReplies> {
        Some(self)
    }
    fn gifs(&self) -> Option<&dyn Gifs> {
        Some(self)
    }
    fn any_reaction(&self) -> bool {
        true
    }
    fn quotes_parts(&self) -> bool {
        true
    }
    fn replies_elsewhere(&self) -> bool {
        true
    }
    fn bio(&self) -> Option<&dyn OwnBio> {
        Some(self)
    }
    fn member_lists(&self) -> Option<&dyn GroupMembers> {
        Some(self)
    }
    fn device_list(&self) -> Option<&dyn Devices> {
        Some(self)
    }
    fn own_profile(&self) -> Option<&dyn OwnProfile> {
        Some(self)
    }
    fn privacy_rules(&self) -> Option<&dyn Privacy> {
        Some(self)
    }
    fn blocked_list(&self) -> Option<&dyn BlockedList> {
        Some(self)
    }
    fn spam_reports(&self) -> Option<&dyn SpamReports> {
        Some(self)
    }
    fn storage_use(&self) -> Option<&dyn Storage> {
        Some(self)
    }
    fn secret_chats(&self) -> Option<&dyn SecretChats> {
        Some(self)
    }
    fn chat_keys(&self) -> Option<&dyn ChatKeys> {
        Some(self)
    }
    fn through_proxies(&self) -> Option<&dyn Proxies> {
        Some(self)
    }
    fn account_password(&self) -> Option<&dyn AccountPassword> {
        Some(self)
    }
    fn passkey_list(&self) -> Option<&dyn Passkeys> {
        Some(self)
    }
    fn chat_looks(&self) -> Option<&dyn ChatThemes> {
        Some(self)
    }
    fn own_stories(&self) -> Option<&dyn OwnStories> {
        Some(self)
    }
    fn story_feed(&self) -> Option<&dyn Stories> {
        Some(self)
    }
    fn posts_of(&self) -> Option<&dyn Posts> {
        Some(self)
    }
    async fn restore(&self) -> Result<Vec<Account>> {
        self.0.restore().await
    }
    async fn close(&self) {}
    async fn logout(&self, id: &str) -> Result<()> {
        self.0.logout(id).await
    }
    async fn load_account(&self, id: &str) -> Result<Account> {
        self.0.load_account(id).await
    }
    async fn begin_login(&self, id: &str, method: LoginMethod) -> Result<AuthStep> {
        self.0.begin_login(id, method).await
    }
    async fn submit(&self, id: &str, input: LoginInput) -> Result<AuthStep> {
        self.0.submit(id, input).await
    }
    async fn poll(&self, id: &str) -> Result<AuthStep> {
        self.0.poll(id).await
    }
    async fn connection(&self, id: &str) -> Result<Connection> {
        self.0.connection(id).await
    }
    async fn chat_previews(&self, id: &str) -> Result<Vec<ChatPreview>> {
        self.0.chat_previews(id).await
    }
    async fn messages(
        &self,
        id: &str,
        chat_id: &str,
        before: Option<&str>,
    ) -> Result<Vec<Message>> {
        self.0.messages(id, chat_id, before).await
    }
    async fn updates(&self, id: &str, first: bool) -> Result<Vec<LiveEvent>> {
        self.0.updates(id, first).await
    }
    async fn send_message(
        &self,
        id: &str,
        chat_id: &str,
        text: &str,
        reply_to: Option<&str>,
        options: &SendOptions,
    ) -> Result<Message> {
        self.0
            .send_message(id, chat_id, text, reply_to, options)
            .await
    }
    async fn mark_read(&self, id: &str, chat_id: &str, ids: &[String]) -> Result<()> {
        self.0.mark_read(id, chat_id, ids).await
    }
    async fn react(&self, id: &str, chat: &str, m: &str, emoji: &str, add: bool) -> Result<()> {
        self.0.react(id, chat, m, emoji, add).await
    }
    async fn set_draft(&self, id: &str, chat_id: &str, text: &str) -> Result<()> {
        self.0.set_draft(id, chat_id, text).await
    }
    async fn file(&self, id: &str, file_id: i32) -> Result<String> {
        self.0.file(id, file_id).await
    }
    async fn file_path(&self, id: &str, file_id: i32) -> Result<String> {
        self.0.file_path(id, file_id).await
    }
    async fn upload_part(&self, id: &str, p: Option<&str>, o: u64, d: &str) -> Result<String> {
        self.0.upload_part(id, p, o, d).await
    }
    async fn upload_abort(&self, id: &str, part: &str) -> Result<()> {
        self.0.upload_abort(id, part).await
    }
    async fn send_media(&self, id: &str, chat_id: &str, upload: Upload) -> Result<Message> {
        self.0.send_media(id, chat_id, upload).await
    }
    async fn set_push_address(&self, id: &str, address: Option<PushAddress>) -> Result<()> {
        self.0.set_push_address(id, address).await
    }
    fn sendable(&self) -> &'static [MediaKind] {
        EVERYTHING_SENDS
    }
    fn has_news(&self) -> bool {
        true
    }
    fn pushes(&self) -> bool {
        true
    }
    fn push_key(&self) -> Option<&'static str> {
        Some("key")
    }
    fn fcm_sender(&self) -> Option<String> {
        Some("0".to_owned())
    }
    fn sends_silently(&self) -> bool {
        true
    }
    fn proves_talk(&self) -> bool {
        true
    }
    fn tells_service(&self) -> bool {
        true
    }
    fn ghost(&self) -> bool {
        true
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
    fn private_reading(&self) -> Option<&dyn PrivateReading> {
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
    fn group_admin(&self) -> Option<&dyn GroupAdmin> {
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
    fn link_downloads(&self) -> Option<&dyn LinkDownloads> {
        Some(self)
    }
    fn backups(&self) -> Option<&dyn Backup> {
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
    fn clone_logins(&self) -> Option<&dyn CloneLogin> {
        Some(self)
    }
    fn approve_login(&self) -> Option<&dyn ApproveLogin> {
        Some(self)
    }
    fn bots(&self) -> Option<&dyn Bots> {
        Some(self)
    }
    fn readers(&self) -> Option<&dyn Readers> {
        Some(self)
    }
    fn stars(&self) -> Option<&dyn Stars> {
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
    fn covers_media(&self) -> bool {
        true
    }
    fn view_once(&self) -> bool {
        true
    }
    fn media_timer(&self) -> bool {
        true
    }
    fn dice(&self) -> &'static [&'static str] {
        &["🎲"]
    }
}

#[async_trait]
impl Edits for Everything {
    fn captions(&self) -> bool {
        true
    }
    async fn edit_message(&self, _: &str, _: &str, _: &str, _: &str) -> Result<Message> {
        Err(no())
    }
    fn replaces_media(&self) -> bool {
        true
    }
}

#[async_trait]
impl Deletes for Everything {
    async fn delete_messages(&self, _: &str, _: &str, _: &[String], _: bool) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl DeleteChats for Everything {
    async fn delete_chat(&self, _: &str, _: &str, _: bool) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl Forwards for Everything {
    async fn forward_messages(
        &self,
        _: &str,
        _: &str,
        _: &[String],
        _: &str,
    ) -> Result<Vec<Message>> {
        Err(no())
    }
    async fn forward_target(&self, _: &str, _: &Forward) -> Result<ForwardTarget> {
        Err(no())
    }
    fn hides_sender(&self) -> bool {
        true
    }
    fn hides_caption(&self) -> bool {
        true
    }
}

#[async_trait]
impl Resend for Everything {
    async fn resend(&self, _: &str, _: &str, _: &[String]) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl Albums for Everything {
    async fn send_album(&self, _: &str, _: &str, _: Vec<Upload>) -> Result<Vec<Message>> {
        Err(no())
    }
}

#[async_trait]
impl Typing for Everything {
    async fn chat_action(&self, _: &str, _: &str, _: Activity) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl OnlineStatus for Everything {
    async fn presence(&self, _: &str, _: &str) -> Result<Presence> {
        Err(no())
    }
    async fn set_online(&self, _: &str, _: bool) -> Result<()> {
        Err(no())
    }
    fn statuses(&self) -> &'static [StatusKind] {
        &StatusKind::ALL
    }
    fn notes(&self) -> bool {
        true
    }
    async fn own_status(&self, _: &str) -> Result<OwnStatus> {
        Err(no())
    }
    async fn set_own_status(&self, _: &str, _: &OwnStatus) -> Result<()> {
        Err(no())
    }
    fn hides_online(&self) -> bool {
        true
    }
}

#[async_trait]
impl MessagePins for Everything {
    async fn pinned_message(&self, _: &str, _: &str) -> Result<Option<Message>> {
        Err(no())
    }
    async fn set_message_pinned(&self, _: &str, _: &str, _: &str, _: bool) -> Result<()> {
        Err(no())
    }
    fn many_pins(&self) -> bool {
        true
    }
    fn pin_notice(&self) -> bool {
        true
    }
}

#[async_trait]
impl PinChats for Everything {
    async fn set_pinned(&self, _: &str, _: &str, _: bool, _: bool) -> Result<()> {
        Err(no())
    }
    fn orders(&self) -> bool {
        true
    }
}

#[async_trait]
impl Archive for Everything {
    async fn set_archived(&self, _: &str, _: &str, _: bool) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl Mute for Everything {
    async fn set_muted(&self, _: &str, _: &str, _: bool) -> Result<()> {
        Err(no())
    }

    fn for_a_time(&self) -> bool {
        true
    }

    async fn mute_for(&self, _: &str, _: &str, _: u32) -> Result<()> {
        Err(no())
    }

    fn levels(&self) -> &'static [NoticeLevel] {
        &NoticeLevel::ALL
    }

    async fn notice_level(&self, _: &str, _: &str) -> Result<NoticeLevel> {
        Err(no())
    }

    async fn set_notice_level(&self, _: &str, _: &str, _: NoticeLevel) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl MarkUnread for Everything {
    async fn set_chat_read(&self, _: &str, _: &str, _: bool) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl PrivateReading for Everything {
    async fn read_privately(&self, _: &str, _: &str, _: &[String]) -> Result<()> {
        Err(no())
    }

    fn syncs(&self) -> bool {
        true
    }
}

#[async_trait]
impl AutoDelete for Everything {
    fn new_chats(&self) -> bool {
        true
    }

    async fn set_auto_delete(&self, _: &str, _: &str, _: i32) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl Search for Everything {
    fn on_enter(&self) -> bool {
        true
    }

    async fn search_chats(&self, _: &str, _: &str) -> Result<Vec<FoundChat>> {
        Err(no())
    }
    async fn search_messages(&self, _: &str, _: &str) -> Result<Vec<FoundMessage>> {
        Err(no())
    }
    async fn search_chat_messages(&self, _: &str, _: &str, _: &str) -> Result<Vec<Message>> {
        Err(no())
    }
    async fn search_chat_from(
        &self,
        _: &str,
        _: &str,
        _: &str,
        _: Option<&str>,
    ) -> Result<Vec<Message>> {
        Err(no())
    }
    async fn chat_members(&self, _: &str, _: &str, _: &str) -> Result<Vec<Sender>> {
        Err(no())
    }
    fn search_filters(&self) -> bool {
        true
    }
    fn public_posts(&self) -> bool {
        true
    }
}

#[async_trait]
impl Jump for Everything {
    async fn messages_around(&self, _: &str, _: &str, _: &str) -> Result<Vec<Message>> {
        Err(no())
    }
    async fn messages_after(&self, _: &str, _: &str, _: &str) -> Result<Vec<Message>> {
        Err(no())
    }
    fn by_date(&self) -> bool {
        true
    }
}

#[async_trait]
impl Polls for Everything {
    async fn send_poll(&self, _: &str, _: &str, _: &NewPoll, _: &SendOptions) -> Result<Message> {
        Err(no())
    }
    async fn vote(&self, _: &str, _: &str, _: &str, _: &[i32]) -> Result<()> {
        Err(no())
    }
    async fn poll_voters(&self, _: &str, _: &str, _: &str, _: i32) -> Result<Vec<String>> {
        Err(no())
    }
    async fn stop_poll(&self, _: &str, _: &str, _: &str) -> Result<()> {
        Err(no())
    }
    fn open_polls(&self) -> bool {
        true
    }
    fn poll_photos(&self) -> bool {
        true
    }
}

#[async_trait]
impl Bots for Everything {
    async fn press_button(&self, _: &str, _: &str, _: &str, _: &str) -> Result<ButtonAnswer> {
        Err(no())
    }
    async fn bot_menu(&self, _: &str, _: &str) -> Result<BotMenu> {
        Err(no())
    }
    async fn chat_keyboard(&self, _: &str, _: &str) -> Result<Option<ChatKeyboard>> {
        Err(no())
    }
    async fn start_bot(&self, _: &str, _: &str, _: &str) -> Result<Message> {
        Err(no())
    }
    fn runs_commands(&self) -> bool {
        true
    }
    async fn run_command(&self, _: &str, _: &str, _: &str) -> Result<ButtonAnswer> {
        Err(no())
    }
}

#[async_trait]
impl Readers for Everything {
    async fn read_by(&self, _: &str, _: &str, _: &str) -> Result<ReadBy> {
        Err(no())
    }
}

#[async_trait]
impl Stars for Everything {
    async fn set_starred(&self, _: &str, _: &str, _: &str, _: bool) -> Result<()> {
        Err(no())
    }
    async fn starred(&self, _: &str) -> Result<Vec<FoundMessage>> {
        Err(no())
    }
}

#[async_trait]
impl LinkCards for Everything {
    async fn link_card(
        &self,
        _: &str,
        _: &str,
        _: &str,
        _: &LinkCard,
    ) -> Result<Option<LinkPreview>> {
        Err(no())
    }
    fn layouts(&self) -> bool {
        true
    }
}

#[async_trait]
impl Checklists for Everything {
    async fn mark_task(&self, _: &str, _: &str, _: &str, _: i32, _: bool) -> Result<()> {
        Err(no())
    }
    async fn add_task(&self, _: &str, _: &str, _: &str, _: &str) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl Effects for Everything {
    async fn message_effects(&self, _: &str) -> Result<Vec<MessageEffect>> {
        Err(no())
    }
    async fn message_effect(&self, _: &str, _: &str) -> Result<MessageEffect> {
        Err(no())
    }
}

#[async_trait]
impl Articles for Everything {
    async fn article(&self, _: &str, _: &str) -> Result<Option<Article>> {
        Err(no())
    }
}

#[async_trait]
impl Locations for Everything {
    async fn send_location(
        &self,
        _: &str,
        _: &str,
        _: &NewLocation,
        _: &SendOptions,
    ) -> Result<Message> {
        Err(no())
    }
}

#[async_trait]
impl LiveLocations for Everything {
    async fn start_live_location(
        &self,
        _: &str,
        _: &str,
        _: &LivePoint,
        _: i32,
    ) -> Result<Message> {
        Err(no())
    }
    async fn move_live_location(&self, _: &str, _: &str, _: &str, _: &LivePoint) -> Result<()> {
        Err(no())
    }
    async fn stop_live_location(&self, _: &str, _: &str, _: &str) -> Result<()> {
        Err(no())
    }
    async fn live_shares(&self, _: &str) -> Result<Vec<LiveShare>> {
        Err(no())
    }
}

#[async_trait]
impl Contacts for Everything {
    async fn send_contact(
        &self,
        _: &str,
        _: &str,
        _: &Contact,
        _: &SendOptions,
    ) -> Result<Message> {
        Err(no())
    }
    async fn contacts(&self, _: &str) -> Result<Vec<Contact>> {
        Err(no())
    }
    async fn contact_chat(&self, _: &str, _: &Contact) -> Result<Option<ChatPreview>> {
        Err(no())
    }
}

#[async_trait]
impl Scheduling for Everything {
    async fn scheduled_messages(&self, _: &str, _: &str) -> Result<Vec<Message>> {
        Err(no())
    }
    async fn reschedule(&self, _: &str, _: &str, _: &str, _: Option<Schedule>) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl Stickers for Everything {
    async fn sticker_packs(&self, _: &str) -> Result<Vec<StickerPack>> {
        Err(no())
    }
    async fn sticker_pack(&self, _: &str, _: &str) -> Result<StickerPack> {
        Err(no())
    }
    async fn sticker_pack_named(&self, _: &str, _: &str) -> Result<StickerPack> {
        Err(no())
    }
    async fn recent_stickers(&self, _: &str) -> Result<Vec<StickerItem>> {
        Err(no())
    }
    async fn set_sticker_pack_installed(&self, _: &str, _: &str, _: bool) -> Result<()> {
        Err(no())
    }
    async fn send_sticker(
        &self,
        _: &str,
        _: &str,
        _: StickerItem,
        _: Option<&str>,
    ) -> Result<Message> {
        Err(no())
    }
}

#[async_trait]
impl CustomEmojis for Everything {
    async fn custom_emoji(&self, _: &str, _: &[String]) -> Result<Vec<CustomEmoji>> {
        Err(no())
    }

    fn has_packs(&self) -> bool {
        true
    }

    async fn emoji_packs(&self, _: &str, _: &str) -> Result<Vec<EmojiPack>> {
        Err(no())
    }
}

#[async_trait]
impl Forums for Everything {
    async fn forum_topics(&self, _: &str, _: &str, _: Option<&str>) -> Result<TopicPage> {
        Err(no())
    }
    async fn forum_topic(&self, _: &str, _: &str, _: i32) -> Result<ForumTopic> {
        Err(no())
    }
    async fn create_forum(&self, _: &str, _: &str) -> Result<String> {
        Err(no())
    }
    async fn make_forum(&self, _: &str, _: &str) -> Result<()> {
        Err(no())
    }
    async fn create_topic(&self, _: &str, _: &str, _: &str) -> Result<TopicInfo> {
        Err(no())
    }
    fn manages(&self) -> bool {
        true
    }
    fn starts_threads(&self) -> bool {
        true
    }
    async fn start_thread(&self, _: &str, _: &str, _: &NewThread) -> Result<ForumTopic> {
        Err(no())
    }
}

#[async_trait]
impl MentionsInbox for Everything {
    async fn mentions_of_me(&self, _: &str, _: Option<&str>) -> Result<NotedPage> {
        Err(no())
    }
    async fn drop_mention(&self, _: &str, _: &str) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl KeptMessages for Everything {
    async fn kept_messages(&self, _: &str, _: Option<&str>) -> Result<NotedPage> {
        Err(no())
    }
    async fn keep_message(&self, _: &str, _: &str, _: &str, _: bool) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl PersonNotes for Everything {
    async fn person_note(&self, _: &str, _: &str) -> Result<String> {
        Err(no())
    }
    async fn set_person_note(&self, _: &str, _: &str, _: &str) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl GroupEvents for Everything {
    async fn group_events(&self, _: &str, _: &str) -> Result<Vec<PlannedEvent>> {
        Err(no())
    }
    async fn join_event(&self, _: &str, _: &str, _: &str, _: bool) -> Result<()> {
        Err(no())
    }
    fn makes_events(&self) -> bool {
        true
    }
    async fn make_event(&self, _: &str, _: &str, _: &NewEvent) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl QuickReplies for Everything {
    async fn quick_replies(&self, _: &str) -> Result<Vec<QuickReply>> {
        Err(no())
    }
    async fn save_quick_reply(&self, _: &str, _: &QuickReply) -> Result<()> {
        Err(no())
    }
    async fn delete_quick_reply(&self, _: &str, _: &str) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl Communities for Everything {
    async fn community_of(&self, _: &str, _: &str) -> Result<CommunityPlace> {
        Err(no())
    }
    async fn make_community(&self, _: &str, _: &str, _: &str, _: &str) -> Result<()> {
        Err(no())
    }
    async fn put_in_community(&self, _: &str, _: &str, _: &str) -> Result<()> {
        Err(no())
    }
    async fn take_out_of_community(&self, _: &str, _: &str) -> Result<()> {
        Err(no())
    }
    async fn make_community_group(&self, _: &str, _: &str, _: &str) -> Result<ChatPreview> {
        Err(no())
    }
    async fn join_community_group(&self, _: &str, _: &str, _: &str) -> Result<Joined> {
        Err(no())
    }
    async fn end_community(&self, _: &str, _: &str) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl Comments for Everything {
    async fn comment_thread(&self, _: &str, _: &str, _: &str) -> Result<CommentThread> {
        Err(no())
    }
    async fn discussion_group(&self, _: &str, _: &str) -> Result<Option<String>> {
        Err(no())
    }
    async fn set_discussion_group(&self, _: &str, _: &str, _: &str) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl Joining for Everything {
    fn link_hosts(&self) -> &'static [&'static str] {
        &["everything.example"]
    }
    async fn membership(&self, _: &str, _: &str) -> Result<Membership> {
        Err(no())
    }
    async fn open_link(&self, _: &str, _: &str) -> Result<LinkTarget> {
        Err(no())
    }
    async fn join_chat(&self, _: &str, _: &str) -> Result<Joined> {
        Err(no())
    }
    async fn join_by_invite(&self, _: &str, _: &str) -> Result<Joined> {
        Err(no())
    }
    async fn invite_link(&self, _: &str, _: &str) -> Result<String> {
        Err(no())
    }
    async fn create_chat(&self, _: &str, _: &str, _: &str, _: bool) -> Result<ChatPreview> {
        Err(no())
    }
    async fn add_member(&self, _: &str, _: &str, _: &str) -> Result<()> {
        Err(no())
    }
    fn makes_channels(&self) -> bool {
        true
    }
    fn invites_members(&self) -> bool {
        true
    }
}

#[async_trait]
impl GroupAdmin for Everything {
    async fn own_user_id(&self, _: &str) -> Result<String> {
        Err(no())
    }
    async fn create_group(&self, _: &str, _: &str, _: &[String]) -> Result<Chat> {
        Err(no())
    }
    async fn leave_group(&self, _: &str, _: &str) -> Result<()> {
        Err(no())
    }
    async fn delete_group(&self, _: &str, _: &str) -> Result<()> {
        Err(no())
    }
}
#[async_trait]
impl Profiles for Everything {
    async fn chat_profile(&self, _: &str, _: &str) -> Result<ChatProfile> {
        Err(no())
    }
    async fn shared_media(
        &self,
        _: &str,
        _: &str,
        _: SharedKind,
        _: Option<&str>,
        _: Option<&str>,
    ) -> Result<SharedPage> {
        Err(no())
    }
    async fn shared_counts(&self, _: &str, _: &str, _: Option<&str>) -> Result<Vec<SharedCount>> {
        Err(no())
    }
}

#[async_trait]
impl SavedMessages for Everything {
    async fn saved_messages(&self, _: &str) -> Result<Chat> {
        Err(no())
    }
}

#[async_trait]
impl RunForums for Everything {
    async fn new_forum(&self, _: &str, _: &str, _: Option<Upload>) -> Result<String> {
        Err(no())
    }
    async fn forum_rule(&self, _: &str, _: &str) -> Result<ForumRule> {
        Err(no())
    }
    async fn new_topic(&self, _: &str, _: &str, _: &NewTopic) -> Result<TopicInfo> {
        Err(no())
    }
    async fn delete_topic(&self, _: &str, _: &str, _: i32) -> Result<()> {
        Err(no())
    }
    async fn topic_groups(&self, _: &str, _: &str) -> Result<Vec<TopicGroup>> {
        Err(no())
    }
    async fn new_topic_group(&self, _: &str, _: &str, _: &str) -> Result<TopicGroup> {
        Err(no())
    }
    async fn rename_topic_group(&self, _: &str, _: &str, _: &str, _: &str) -> Result<()> {
        Err(no())
    }
    async fn delete_topic_group(&self, _: &str, _: &str, _: &str) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl SavedTopics for Everything {
    async fn saved_topics(&self, _: &str) -> Result<Vec<SavedTopic>> {
        Err(no())
    }
    async fn saved_topic_messages(&self, _: &str, _: &str, _: Option<&str>) -> Result<SharedPage> {
        Err(no())
    }
}

#[async_trait]
impl LinkDownloads for Everything {
    async fn link_target(&self, _: &str, _: &str, _: &str) -> Result<Box<dyn LinkSlot>> {
        Err(no())
    }
}

#[async_trait]
impl Backup for Everything {
    async fn backup(&self, _: &str, _: &str) -> Result<BackupState> {
        Err(no())
    }
    async fn backup_check(&self, _: &str) -> Result<BackupCheck> {
        Err(no())
    }
    async fn backup_restore(&self, _: &str, _: BackupMethod, _: Option<String>) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl Backfill for Everything {
    async fn first_message(&self, _: &str, _: &str) -> Result<Option<String>> {
        Err(no())
    }
    async fn cancel_first_message(&self, _: &str, _: &str) -> Result<()> {
        Err(no())
    }
    async fn set_background_download(&self, _: &str, _: bool) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl Translate for Everything {
    async fn translate(&self, _: &str, _: &str, _: &str, _: &str) -> Result<Translation> {
        Err(no())
    }
}

#[async_trait]
impl Details for Everything {
    async fn message_details(&self, _: &str, _: &str, _: &str) -> Result<MessageDetails> {
        Err(no())
    }
}

#[async_trait]
impl DeletedMessages for Everything {
    async fn deleted_messages(&self, _: &str, _: &str) -> Result<Vec<Message>> {
        Err(no())
    }
    async fn clear_deleted(&self, _: &str, _: &str) -> Result<usize> {
        Err(no())
    }
}

#[async_trait]
impl SecretMedia for Everything {
    async fn open_secret(&self, _: &str, _: &str, _: &str) -> Result<Message> {
        Err(no())
    }
    async fn keep(&self, _: &str, _: &str, _: &str) -> Result<Message> {
        Err(no())
    }
}

#[async_trait]
impl Listened for Everything {
    async fn open_content(&self, _: &str, _: &str, _: &str) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl Requests for Everything {
    async fn message_requests(&self, _: &str) -> Result<Vec<ChatPreview>> {
        Err(no())
    }
}

#[async_trait]
impl People for Everything {
    async fn find_people(&self, _: &str, _: &str) -> Result<Vec<Person>> {
        Err(no())
    }
    async fn person(&self, _: &str, _: &str) -> Result<Person> {
        Err(no())
    }
    async fn person_of_chat(&self, _: &str, _: &str) -> Result<Option<Person>> {
        Err(no())
    }
    async fn relate(&self, _: &str, _: &str, _: PersonAction, _: &str) -> Result<Person> {
        Err(no())
    }
    async fn people_asking(&self, _: &str) -> Result<Vec<Person>> {
        Err(no())
    }
    async fn person_chat(&self, _: &str, _: &str) -> Result<ChatPreview> {
        Err(no())
    }
}

#[async_trait]
impl MatchContacts for Everything {
    async fn match_contacts(&self, _: &str, _: &[Contact]) -> Result<Vec<ContactMatch>> {
        Err(no())
    }
}

#[async_trait]
impl ProfilePhotos for Everything {
    async fn profile_photos(&self, _: &str, _: &str, _: Option<&str>) -> Result<PhotoPage> {
        Err(no())
    }
    async fn chat_photos(&self, _: &str, _: &str, _: Option<&str>) -> Result<PhotoPage> {
        Err(no())
    }
}

#[async_trait]
impl OwnPhotos for Everything {
    async fn add_own_photo(&self, _: &str, _: Upload) -> Result<PhotoPage> {
        Err(no())
    }
    async fn set_own_photo(&self, _: &str, _: &str) -> Result<PhotoPage> {
        Err(no())
    }
    async fn delete_own_photo(&self, _: &str, _: &str) -> Result<PhotoPage> {
        Err(no())
    }
    async fn add_chat_photo(&self, _: &str, _: &str, _: Upload) -> Result<PhotoPage> {
        Err(no())
    }
    async fn delete_chat_photo(&self, _: &str, _: &str, _: &str) -> Result<PhotoPage> {
        Err(no())
    }
}

#[async_trait]
impl TopPeople for Everything {
    async fn top_people(&self, _: &str) -> Result<Vec<Person>> {
        Err(no())
    }
}

#[async_trait]
impl PhoneBook for Everything {
    async fn phone_book(&self, _: &str) -> Result<Vec<ContactMatch>> {
        Err(no())
    }
}

#[async_trait]
impl SimCards for Everything {
    async fn sim_cards(&self, _: &str, _: &str) -> Result<Vec<crm_chat_core::SimCard>> {
        Err(no())
    }
    async fn set_sim_card(&self, _: &str, _: &str, _: &str) -> Result<ChatPreview> {
        Err(no())
    }
}

#[async_trait]
impl CarrierTexts for Everything {
    async fn carrier_texts(&self, _: &str) -> Result<bool> {
        Err(no())
    }
    async fn set_carrier_texts(&self, _: &str, _: bool) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl GroupMembers for Everything {
    async fn group_members(&self, _: &str, _: &str, _: Option<&str>) -> Result<MemberPage> {
        Err(no())
    }
}

#[async_trait]
impl SpeechToText for Everything {
    async fn transcribe(&self, _: &str, _: &str, _: &str) -> Result<Transcript> {
        Err(no())
    }
    async fn speech_allowance(&self, _: &str) -> Result<SpeechAllowance> {
        Err(no())
    }
}

#[async_trait]
impl OwnNames for Everything {
    async fn own_name_in(&self, _: &str, _: &str) -> Result<String> {
        Err(no())
    }
    async fn set_own_name_in(&self, _: &str, _: &str, _: &str) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl WriteRules for Everything {
    async fn write_rule(&self, _: &str, _: &str) -> Result<WriteRule> {
        Err(no())
    }
}

#[async_trait]
impl Moderation for Everything {
    fn rules_of_topics(&self) -> bool {
        true
    }
    async fn set_role(&self, _: &str, _: &str, _: &str, _: Role) -> Result<()> {
        Err(no())
    }
    async fn group_rules(&self, _: &str, _: &str) -> Result<GroupRules> {
        Err(no())
    }
    async fn set_refused(&self, _: &str, _: &str, _: &[MemberRight]) -> Result<()> {
        Err(no())
    }
    async fn set_slow_mode(&self, _: &str, _: &str, _: i32) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl Unseen for Everything {
    fn unseen_kinds(&self) -> &'static [UnseenKind] {
        &UnseenKind::ALL
    }
    async fn unseen(&self, _: &str, _: &str, _: UnseenKind) -> Result<Vec<String>> {
        Err(no())
    }
    async fn see_all(&self, _: &str, _: &str, _: UnseenKind) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl NamePeople for Everything {
    async fn mentionable(&self, _: &str, _: &str, _: &str) -> Result<Vec<Mentionable>> {
        Err(no())
    }
}

#[async_trait]
impl Hashtags for Everything {
    async fn hashtags(&self, _: &str, _: &str) -> Result<Vec<String>> {
        Err(no())
    }
}

#[async_trait]
impl WhoReacted for Everything {
    async fn who_reacted(
        &self,
        _: &str,
        _: &str,
        _: &str,
        _: Option<&str>,
        _: Option<&str>,
    ) -> Result<ReactorPage> {
        Err(no())
    }
}

#[async_trait]
impl QuickReaction for Everything {
    async fn quick_reaction(&self, _: &str) -> Result<String> {
        Err(no())
    }
    async fn set_quick_reaction(&self, _: &str, _: &str) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl Streaming for Everything {
    async fn file_piece(&self, _: &str, _: i32, _: u64, _: u64) -> Result<FilePiece> {
        Err(no())
    }
}

#[async_trait]
impl Gifs for Everything {
    async fn saved_gifs(&self, _: &str) -> Result<Vec<GifItem>> {
        Err(no())
    }
    async fn save_gif(&self, _: &str, _: &str, _: &str) -> Result<()> {
        Err(no())
    }
    async fn unsave_gif(&self, _: &str, _: &GifItem) -> Result<()> {
        Err(no())
    }
    async fn search_gifs(&self, _: &str, _: &str, _: Option<&str>) -> Result<GifPage> {
        Err(no())
    }
    async fn send_gif(
        &self,
        _: &str,
        _: &str,
        _: &GifItem,
        _: Option<&str>,
        _: &SendOptions,
    ) -> Result<Message> {
        Err(no())
    }
}

#[async_trait]
impl Members for Everything {
    async fn members(
        &self,
        _: &str,
        _: &str,
        _: MemberFilter,
        _: &str,
        _: Option<&str>,
    ) -> Result<Roster> {
        Err(no())
    }
    async fn own_role(&self, _: &str, _: &str) -> Result<Role> {
        Err(no())
    }
}

#[async_trait]
impl EditChat for Everything {
    async fn set_title(&self, _: &str, _: &str, _: &str) -> Result<()> {
        Err(no())
    }
    async fn edit_rule(&self, _: &str, _: &str) -> Result<EditRule> {
        Err(no())
    }
}

#[async_trait]
impl InviteLinks for Everything {
    async fn invite_links(&self, _: &str, _: &str) -> Result<Vec<InviteLink>> {
        Err(no())
    }
    async fn make_link(&self, _: &str, _: &str, _: &LinkRules) -> Result<InviteLink> {
        Err(no())
    }
    async fn change_link(&self, _: &str, _: &str, _: &str, _: &LinkRules) -> Result<InviteLink> {
        Err(no())
    }
    async fn end_link(&self, _: &str, _: &str, _: &str) -> Result<()> {
        Err(no())
    }
    async fn join_asks(&self, _: &str, _: &str) -> Result<Vec<JoinAsk>> {
        Err(no())
    }
    async fn answer_ask(&self, _: &str, _: &str, _: &str, _: bool) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl ClearHistory for Everything {
    async fn clear_rule(&self, _: &str, _: &str) -> Result<ClearRule> {
        Err(no())
    }
    async fn clear_history(&self, _: &str, _: &str, _: i64, _: i64, _: bool) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl EditFolders for Everything {
    async fn folder_rules(&self, _: &str, _: i32) -> Result<FolderRules> {
        Err(no())
    }
    async fn save_folder(&self, _: &str, _: Option<i32>, _: &FolderRules) -> Result<i32> {
        Err(no())
    }
    async fn delete_folder(&self, _: &str, _: i32) -> Result<()> {
        Err(no())
    }
    async fn order_folders(&self, _: &str, _: &[i32]) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl Related for Everything {
    async fn common_groups(&self, _: &str, _: &str, _: Option<&str>) -> Result<NamedChats> {
        Err(no())
    }
}

#[async_trait]
impl OwnBio for Everything {
    async fn own_bio(&self, _: &str) -> Result<BioText> {
        Err(no())
    }
    async fn set_own_bio(&self, _: &str, _: &str) -> Result<BioText> {
        Err(no())
    }
}

#[async_trait]
impl Devices for Everything {
    async fn devices(&self, _: &str) -> Result<DeviceList> {
        Err(no())
    }
    async fn end_device(&self, _: &str, _: &str) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl OwnProfile for Everything {
    fn more_details(&self) -> bool {
        true
    }
    fn own_username(&self) -> bool {
        true
    }
    async fn own_details(&self, _: &str) -> Result<OwnDetails> {
        Err(no())
    }
    async fn change_details(&self, _: &str, _: DetailChange) -> Result<OwnDetails> {
        Err(no())
    }
}

#[async_trait]
impl Privacy for Everything {
    async fn privacy(&self, _: &str) -> Result<Vec<PrivacySetting>> {
        Err(no())
    }
    async fn set_privacy(&self, _: &str, _: PrivacyKey, _: PrivacyRule) -> Result<PrivacySetting> {
        Err(no())
    }
}

#[async_trait]
impl SpamReports for Everything {
    async fn report_spam(&self, _: &str, _: &str) -> Result<()> {
        Err(no())
    }
    async fn spam_chats(&self, _: &str) -> Result<Vec<ChatPreview>> {
        Err(no())
    }
    async fn not_spam(&self, _: &str, _: &str) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl BlockedList for Everything {
    async fn blocked(&self, _: &str, _: Option<&str>) -> Result<BlockedPage> {
        Err(no())
    }
    async fn unblock(&self, _: &str, _: &str) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl Storage for Everything {
    async fn storage(&self, _: &str) -> Result<StorageUse> {
        Err(no())
    }
    async fn clear_storage(&self, _: &str, _: &StorageClear) -> Result<StorageUse> {
        Err(no())
    }
}

#[async_trait]
impl SecretChats for Everything {
    async fn start_secret_chat(&self, _: &str, _: &str) -> Result<ChatPreview> {
        Err(no())
    }
    async fn end_secret_chat(&self, _: &str, _: &str) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl ChatKeys for Everything {
    async fn chat_key(&self, _: &str, _: &str) -> Result<Option<ChatKey>> {
        Err(no())
    }
}

#[async_trait]
impl Proxies for Everything {
    fn proxy_kinds(&self) -> &'static [ProxyKind] {
        &[ProxyKind::Socks5]
    }
    async fn proxies(&self) -> Result<ProxyList> {
        Err(no())
    }
    async fn set_proxies(&self, _: ProxyList) -> Result<ProxyList> {
        Err(no())
    }
    async fn test_proxy(&self, _: &Proxy) -> Result<u32> {
        Err(no())
    }
}

#[async_trait]
impl AccountPassword for Everything {
    async fn password_state(&self, _: &str) -> Result<PasswordState> {
        Err(no())
    }
    async fn set_password(&self, _: &str, _: &PasswordChange) -> Result<PasswordState> {
        Err(no())
    }
}

#[async_trait]
impl Passkeys for Everything {
    async fn passkeys(&self, _: &str) -> Result<Vec<Passkey>> {
        Err(no())
    }
    async fn remove_passkey(&self, _: &str, _: &str) -> Result<Vec<Passkey>> {
        Err(no())
    }
}

#[async_trait]
impl ChatThemes for Everything {
    async fn chat_themes(&self, _: &str) -> Result<Vec<ChatTheme>> {
        Err(no())
    }
    async fn chat_theme(&self, _: &str, _: &str) -> Result<Option<String>> {
        Err(no())
    }
    async fn set_chat_theme(&self, _: &str, _: &str, _: Option<&str>) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl Stories for Everything {
    async fn story_authors(&self, _: &str) -> Result<Vec<StoryAuthor>> {
        Err(no())
    }
    async fn stories(&self, _: &str, _: &str) -> Result<Vec<Story>> {
        Err(no())
    }
    async fn reply_to_story(&self, _: &str, _: &str, _: &str, _: &str) -> Result<Message> {
        Err(no())
    }
    async fn react_to_story(&self, _: &str, _: &str, _: &str, _: &str) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl OwnStories for Everything {
    async fn story_audience(&self, _: &str) -> Result<StoryAudience> {
        Err(no())
    }
    async fn post_story(&self, _: &str, _: NewStory) -> Result<Story> {
        Err(no())
    }
    async fn delete_story(&self, _: &str, _: &str) -> Result<()> {
        Err(no())
    }
    async fn story_viewers(&self, _: &str, _: &str) -> Result<ReadBy> {
        Err(no())
    }
}

#[async_trait]
impl Posts for Everything {
    async fn posts(&self, _: &str, _: &str, _: Option<&str>) -> Result<PostPage> {
        Err(no())
    }
}

#[async_trait]
impl CloneLogin for Everything {
    async fn clone_wanted(&self, _: &str) -> Result<bool> {
        Err(no())
    }
    async fn clone_login(&self, _: &str) -> Result<AuthStep> {
        Err(no())
    }
    async fn clone_password(&self, _: &str, _: &str) -> Result<AuthStep> {
        Err(no())
    }
    async fn clone_cancel(&self, _: &str) -> Result<()> {
        Err(no())
    }
}

#[async_trait]
impl ApproveLogin for Everything {
    async fn confirm_qr(&self, _: &str, _: &str) -> Result<()> {
        Err(no())
    }
}

#[cfg(test)]
mod tests {
    use super::{Bare, Everything};
    use crate::{notices, Network};
    use crm_chat_core::SendOptions;
    use std::sync::Arc;

    fn shared<T: Send + Sync>(_: &T) {}

    #[test]
    fn a_network_is_shared_as_dyn() {
        let network: Arc<dyn Network> = Arc::new(Everything::default());
        shared(&network);
        assert!(network.edits().is_some());
        let bare: Arc<dyn Network> = Arc::new(Bare::default());
        assert!(bare.edits().is_none());
    }

    #[tokio::test]
    async fn the_default_notices_come_from_the_unread_chats() {
        let network = Bare::default();
        network.receive("b:1", "one");
        network.receive("b:1", "two");
        network
            .send_message("b", "b:2", "mine", None, &SendOptions::default())
            .await
            .expect("sent");
        let dyn_network: &dyn Network = &network;
        let groups = dyn_network.notices("b").await.expect("notices");
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].chat_id, "b:1");
        assert_eq!(groups[0].group, notices::group_of("b:1"));
        let texts = groups[0]
            .notices
            .iter()
            .map(|n| n.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(texts, ["one", "two"]);
    }

    #[tokio::test]
    async fn reading_from_a_notice_takes_it_down() {
        let network = Bare::default();
        network.receive("b:1", "one");
        network
            .reply_from_notice("b", "b:1", "ok")
            .await
            .expect("replied");
        assert_eq!(network.unread("b:1"), 0);
        assert!(network.notices("b").await.expect("notices").is_empty());
    }

    #[tokio::test]
    async fn after_catching_up_asks_once_ready() {
        let network = Bare::default();
        network.receive("b:1", "one");
        let groups = notices::after_catching_up(
            &network,
            "b",
            std::time::Duration::from_secs(1),
            |_| async {},
        )
        .await
        .expect("notices");
        assert_eq!(groups.len(), 1);
    }

    #[tokio::test]
    async fn default_message_actions_follow_the_capabilities() {
        let bare = Bare::default()
            .message_actions("b", "b:1", "1")
            .await
            .expect("actions");
        // Without a forward of its own, the shell sends a message again.
        assert!(!bare.can_edit && bare.can_reply);
        // Reacting is what every network does.
        assert!(!bare.reactions.is_empty());
        let all = Everything::default()
            .message_actions("b", "b:1", "1")
            .await
            .expect("actions");
        assert!(all.can_edit && all.can_delete_for_all && all.can_pin && all.can_translate);
    }

    #[test]
    fn delivered_is_told_apart_from_sent_and_read() {
        use crm_chat_core::Receipt;
        let json = |receipt| serde_json::to_string(&receipt).expect("serialises");
        assert_eq!(json(Receipt::Delivered), "\"delivered\"");
        assert_eq!(json(Receipt::Sent), "\"sent\"");
        assert_eq!(json(Receipt::Read), "\"read\"");
    }

    #[tokio::test]
    async fn every_network_has_ghost_mode_and_drops_no_connection_by_itself() {
        let network = Bare::default();
        assert!(network.ghost());
        network.set_ghost("b", true).await.expect("ghost");
        assert!(network.drop_connections("b").await.is_err());
        assert!(network.network_changed("b").await.is_ok());
    }
}
