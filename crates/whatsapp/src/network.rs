//! WhatsApp behind the network contract (`crm-chat-network`,
//! `docs/plans/network-contract.md`): [`Accounts`] as a
//! [`crm_chat_network::Network`], each method the inherent one of the same
//! name (which the desktop shell's `whatsapp_*` commands still call until
//! its dispatcher goes through the trait).
//!
//! - Login is the QR kind: `begin_login(Qr)` answers WhatsApp's first QR
//!   code, [`poll`](Network::poll) the current one (asking for new ones
//!   once they ran out), then the account once the phone linked it.
//!   Linking with a phone number works the other way round from the
//!   contract's `Phone` (WhatsApp shows a code to type on the phone, it
//!   asks for none), so it is not offered.
//! - Receipts: WhatsApp's ticks, delivered included. A chat-list row's
//!   `receipt` is its last outgoing message's; the thread's ticks follow
//!   `readOutbox`.
//! - Push: the address is registered with WhatsApp (`push.rs`), which has
//!   never sent to it, so `push` is not promised; a push would only wake the
//!   account, so [`pushed`](Network::pushed) is empty
//!   and the notifications come from [`notices`](Network::notices) (the
//!   trait's default, from the chat list) once the woken account caught
//!   up. WhatsApp says `Ready` on connecting and hands over what came while
//!   away after it, hence the longer [`catch_up_grace`](Network::catch_up_grace).
//! - Capabilities: editing and deleting messages (what others delete is
//!   kept, marked deleted), Saved Messages ("Message yourself"), muting,
//!   pinning, archiving and marking chats unread, polls, locations and
//!   contact cards (a live location is only received), making, leaving and (by
//!   emptying and leaving) deleting groups. Voice messages are
//!   sendable; a video or GIF that is not MP4 goes as a document.

use std::time::Duration;

use crm_chat_core::{
    Account, Activity, AuthStep, BioText, BlockedPage, BotMenu, ButtonAnswer, Chat, ChatKeyboard,
    ChatPreview, ChatProfile, ClearRule, CommunityPlace, Connection, Contact, ContactMatch,
    DetailChange, EditRule, FolderRules, Forward, ForwardTarget, FoundChat, FoundMessage,
    GroupRules, InviteLink, JoinAsk, Joined, LinkRules, LinkTarget, LiveEvent, MediaKind,
    MemberFilter, MemberPage, MemberRight, Membership, Mentionable, Message, MessageActions,
    NewEvent, NewLocation, NewPoll, NewStory, NoticeGroup, OwnDetails, Person, PersonAction,
    PhotoPage, PlannedEvent, Presence, PrivacyKey, PrivacyRule, PrivacySetting, PushAddress,
    QuickReply, ReadBy, Role, Roster, SendOptions, Sender, SharedCount, SharedKind, SharedPage,
    StickerItem, StickerPack, StickerSpec, Story, StoryAudience, StoryAuthor, Upload, WriteRule,
};
use crm_chat_network::{
    Albums, Archive, AutoDelete, BlockedList, Bots, ClearHistory, Communities, Contacts,
    DeleteChats, DeletedMessages, Deletes, EditChat, EditFolders, Edits, Error, Forwards,
    GroupAdmin, GroupEvents, GroupMembers, InviteLinks, Joining, Jump, LinkCards, Listened,
    Locations, LoginInput, LoginKind, LoginMethod, MarkUnread, Markup, MatchContacts, Members,
    MessagePins, Moderation, Mute, NamePeople, Network, OnlineStatus, OwnBio, OwnPhotos,
    OwnProfile, OwnStories, People, PinChats, Polls, Privacy, PrivateReading, ProfilePhotos,
    Profiles, QuickReplies, Readers, Result, SavedMessages, Search, Stars, Stickers, Stories,
    Typing, WriteRules,
};

use crate::page::{Accounts, MAX_UPLOAD_BYTES};

/// How long after `Ready` a woken account is still given: WhatsApp's offline
/// messages come after the connection is up.
pub const CATCH_UP_GRACE: Duration = Duration::from_millis(2_500);

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Network for Accounts {
    fn network(&self) -> crm_chat_core::Network {
        crm_chat_core::Network::WhatsApp
    }

    fn any_reaction(&self) -> bool {
        true
    }

    async fn restore(&self) -> Result<Vec<Account>> {
        Ok(Accounts::restore(self).await?)
    }

    async fn close(&self) {
        Accounts::close(self).await;
    }

    async fn logout(&self, id: &str) -> Result<()> {
        Ok(Accounts::logout(self, id).await?)
    }

    async fn load_account(&self, id: &str) -> Result<Account> {
        Ok(Accounts::load_account(self, id).await?)
    }

    fn login_kinds(&self) -> &'static [LoginKind] {
        &[LoginKind::Qr, LoginKind::PairCode]
    }

    async fn begin_login(&self, id: &str, method: LoginMethod) -> Result<AuthStep> {
        match method {
            LoginMethod::Qr => Ok(Accounts::begin_login(self, id).await?),
            LoginMethod::Phone { phone } => {
                Ok(Accounts::begin_login_by_code(self, id, &phone).await?)
            }
            LoginMethod::Window | LoginMethod::Keys { .. } => Err(Error::new(
                "WhatsApp links a device with a QR code, or a code typed on the phone",
            )),
        }
    }

    async fn submit(&self, _id: &str, _input: LoginInput) -> Result<AuthStep> {
        Err(Error::new("WhatsApp asks for no code or password here"))
    }

    async fn poll(&self, id: &str) -> Result<AuthStep> {
        Ok(Accounts::poll(self, id).await?)
    }

    async fn connection(&self, id: &str) -> Result<Connection> {
        Ok(Accounts::connection(self, id).await?)
    }

    async fn network_changed(&self, id: &str) -> Result<()> {
        Ok(Accounts::network_changed(self, id).await?)
    }

    async fn chat_previews(&self, id: &str) -> Result<Vec<ChatPreview>> {
        Ok(Accounts::chat_previews(self, id).await?)
    }

    async fn messages(
        &self,
        id: &str,
        chat_id: &str,
        before: Option<&str>,
    ) -> Result<Vec<Message>> {
        Ok(Accounts::messages(self, id, chat_id, before).await?)
    }

    async fn updates(&self, id: &str, first: bool) -> Result<Vec<LiveEvent>> {
        Ok(Accounts::updates(self, id, first).await?)
    }

    /// WhatsApp has neither silent nor scheduled sends: `options` is not
    /// read.
    async fn send_message(
        &self,
        id: &str,
        chat_id: &str,
        text: &str,
        reply_to: Option<&str>,
        options: &SendOptions,
    ) -> Result<Message> {
        let link = options.link.as_ref();
        Ok(Accounts::send_message(self, id, chat_id, text, reply_to, link).await?)
    }

    fn ghosts(&self) -> Option<&crm_chat_network::Ghosts> {
        Some(&self.ghosts)
    }

    async fn mark_read(&self, id: &str, chat_id: &str, message_ids: &[String]) -> Result<()> {
        Ok(Accounts::mark_read(self, id, chat_id, message_ids).await?)
    }

    async fn react(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
        emoji: &str,
        add: bool,
    ) -> Result<()> {
        Ok(Accounts::react(self, id, chat_id, message_id, emoji, add).await?)
    }

    /// Kept on this device only: WhatsApp syncs no drafts.
    async fn set_draft(&self, id: &str, chat_id: &str, text: &str) -> Result<()> {
        Ok(Accounts::set_draft(self, id, chat_id, text).await?)
    }

    async fn file(&self, id: &str, file_id: i32) -> Result<String> {
        Ok(Accounts::file(self, id, file_id).await?)
    }

    async fn file_path(&self, id: &str, file_id: i32) -> Result<String> {
        Ok(Accounts::file_path(self, id, file_id).await?)
    }

    async fn upload_part(
        &self,
        id: &str,
        part: Option<&str>,
        offset: u64,
        data: &str,
    ) -> Result<String> {
        Ok(Accounts::upload_part(self, id, part, offset, data).await?)
    }

    async fn upload_abort(&self, id: &str, part: &str) -> Result<()> {
        Ok(Accounts::upload_abort(self, id, part).await?)
    }

    async fn send_media(&self, id: &str, chat_id: &str, upload: Upload) -> Result<Message> {
        Ok(Accounts::send_media(self, id, chat_id, upload).await?)
    }

    fn sendable(&self) -> &'static [MediaKind] {
        &[
            MediaKind::Photo,
            MediaKind::Video,
            MediaKind::Animation,
            MediaKind::Audio,
            MediaKind::Document,
            MediaKind::Voice,
            MediaKind::VideoNote,
            MediaKind::Sticker,
        ]
    }

    /// WhatsApp takes photos up to 16 MB and videos and music up to 64 MB
    /// as such; larger ones go as files. A voice message is Opus, and what
    /// plays as a video or GIF is a video file (a `.gif` does not move).
    fn takes(&self, kind: MediaKind, mime: &str, size: u64) -> bool {
        const MB: u64 = 1024 * 1024;
        let most = match kind {
            MediaKind::Photo => 16 * MB,
            MediaKind::Video | MediaKind::Animation | MediaKind::VideoNote | MediaKind::Audio => {
                64 * MB
            }
            _ => MAX_UPLOAD_BYTES,
        };
        let voice = mime.is_empty() || mime.contains("ogg") || mime.contains("opus");
        let video = !matches!(mime, "image/gif" | "video/webm" | "video/x-matroska");
        let plays = match kind {
            MediaKind::Voice => voice,
            MediaKind::Video | MediaKind::Animation | MediaKind::VideoNote => video,
            _ => true,
        };
        self.sendable().contains(&kind) && size <= most && plays
    }

    fn sticker_spec(&self) -> Option<StickerSpec> {
        Some(StickerSpec::WHATSAPP)
    }

    fn view_once(&self) -> bool {
        true
    }

    fn albums(&self) -> Option<&dyn Albums> {
        Some(self)
    }

    fn tells_service(&self) -> bool {
        true
    }

    fn mentions(&self) -> bool {
        true
    }

    fn formatting(&self) -> bool {
        true
    }

    fn markup(&self) -> Markup {
        Markup::WhatsApp
    }

    async fn message_actions(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
    ) -> Result<MessageActions> {
        Ok(Accounts::message_actions(self, id, chat_id, message_id).await?)
    }

    async fn set_push_address(&self, id: &str, address: Option<PushAddress>) -> Result<()> {
        Ok(Accounts::set_push_address(self, id, address).await?)
    }

    /// Nothing: WhatsApp's push to a web client only wakes it; the
    /// account connects and [`notices`](Network::notices) answers once it
    /// caught up.
    async fn pushed(&self, _id: &str, _payload: &str) -> Result<Vec<NoticeGroup>> {
        Ok(Vec::new())
    }

    fn catch_up_grace(&self) -> Duration {
        CATCH_UP_GRACE
    }

    async fn news(&self, seen: u64, wait: Duration) -> Option<u64> {
        Some(Accounts::news(self, seen, wait).await)
    }

    fn has_news(&self) -> bool {
        true
    }

    /// WhatsApp takes the address and never sends to it
    /// (docs/plans/android-native-push.md, "WhatsApp Web Push, tested"). It
    /// stays registered, so that a push still wakes the account should
    /// WhatsApp ever send one; the Android app stays connected instead.
    fn pushes(&self) -> bool {
        false
    }

    fn read_receipts(&self) -> bool {
        true
    }

    fn delivery_receipts(&self) -> bool {
        true
    }

    fn groups(&self) -> bool {
        true
    }

    fn upload_limit(&self) -> Option<u64> {
        Some(MAX_UPLOAD_BYTES)
    }

    /// Loses the account's network for a few seconds
    /// ([`Accounts::lose_network`]): whatsapp-rust has no way to kill the
    /// socket from outside, so the client pauses (its `reconnect()` would
    /// add a back-off penalty that grows with every drop: 5 s, 8 s, 13 s,
    /// …) and resumes by itself.
    #[cfg(feature = "testing")]
    async fn drop_connections(&self, id: &str) -> Result<()> {
        Ok(self.lose_network(id).await?)
    }

    fn search(&self) -> Option<&dyn Search> {
        Some(self)
    }

    fn jump(&self) -> Option<&dyn Jump> {
        Some(self)
    }

    fn group_admin(&self) -> Option<&dyn GroupAdmin> {
        Some(self)
    }

    fn saved(&self) -> Option<&dyn SavedMessages> {
        Some(self)
    }

    fn edits(&self) -> Option<&dyn Edits> {
        Some(self)
    }

    fn deletes(&self) -> Option<&dyn Deletes> {
        Some(self)
    }

    fn forwards(&self) -> Option<&dyn Forwards> {
        Some(self)
    }

    fn stickers(&self) -> Option<&dyn Stickers> {
        Some(self)
    }

    fn kept_deletes(&self) -> Option<&dyn DeletedMessages> {
        Some(self)
    }

    fn mute(&self) -> Option<&dyn Mute> {
        Some(self)
    }

    fn link_cards(&self) -> Option<&dyn LinkCards> {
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

    fn edit_folders(&self) -> Option<&dyn EditFolders> {
        Some(self)
    }

    fn polls(&self) -> Option<&dyn Polls> {
        Some(self)
    }

    fn locations(&self) -> Option<&dyn Locations> {
        Some(self)
    }

    fn contacts(&self) -> Option<&dyn Contacts> {
        Some(self)
    }

    fn typing(&self) -> Option<&dyn Typing> {
        Some(self)
    }

    fn recording_status(&self) -> bool {
        true
    }

    fn online_status(&self) -> Option<&dyn OnlineStatus> {
        Some(self)
    }

    fn readers(&self) -> Option<&dyn Readers> {
        Some(self)
    }

    fn privacy_rules(&self) -> Option<&dyn Privacy> {
        Some(self)
    }

    fn blocked_list(&self) -> Option<&dyn BlockedList> {
        Some(self)
    }

    fn bots(&self) -> Option<&dyn Bots> {
        Some(self)
    }

    fn stars(&self) -> Option<&dyn Stars> {
        Some(self)
    }

    fn listened(&self) -> Option<&dyn Listened> {
        Some(self)
    }

    fn clears_history(&self) -> Option<&dyn ClearHistory> {
        Some(self)
    }

    fn auto_delete(&self) -> Option<&dyn AutoDelete> {
        Some(self)
    }

    fn joining(&self) -> Option<&dyn Joining> {
        Some(self)
    }

    fn members_of(&self) -> Option<&dyn Members> {
        Some(self)
    }

    fn edit_chat(&self) -> Option<&dyn EditChat> {
        Some(self)
    }

    fn write_rules(&self) -> Option<&dyn WriteRules> {
        Some(self)
    }

    fn moderation(&self) -> Option<&dyn Moderation> {
        Some(self)
    }

    fn invites(&self) -> Option<&dyn InviteLinks> {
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

    fn mark_unread(&self) -> Option<&dyn MarkUnread> {
        Some(self)
    }

    fn private_reading(&self) -> Option<&dyn PrivateReading> {
        Some(self)
    }

    fn delete_chats(&self) -> Option<&dyn DeleteChats> {
        Some(self)
    }

    fn people(&self) -> Option<&dyn People> {
        Some(self)
    }

    fn match_contact(&self) -> Option<&dyn MatchContacts> {
        Some(self)
    }

    fn member_lists(&self) -> Option<&dyn GroupMembers> {
        Some(self)
    }

    fn photos_of(&self) -> Option<&dyn ProfilePhotos> {
        Some(self)
    }
    fn own_photos(&self) -> Option<&dyn OwnPhotos> {
        Some(self)
    }

    fn own_profile(&self) -> Option<&dyn OwnProfile> {
        Some(self)
    }

    fn bio(&self) -> Option<&dyn OwnBio> {
        Some(self)
    }

    fn name_people(&self) -> Option<&dyn NamePeople> {
        Some(self)
    }

    fn profiles(&self) -> Option<&dyn Profiles> {
        Some(self)
    }

    fn own_stories(&self) -> Option<&dyn OwnStories> {
        Some(self)
    }

    fn story_feed(&self) -> Option<&dyn Stories> {
        Some(self)
    }
}

/// In the messages this device has: WhatsApp's servers have none
/// (`search.rs`).
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Search for Accounts {
    fn whole(&self) -> bool {
        false
    }

    async fn search_chats(&self, id: &str, query: &str) -> Result<Vec<FoundChat>> {
        Ok(Accounts::search_chats(self, id, query).await?)
    }

    async fn search_messages(&self, id: &str, query: &str) -> Result<Vec<FoundMessage>> {
        Ok(Accounts::search_messages(self, id, query).await?)
    }

    async fn search_chat_messages(
        &self,
        id: &str,
        chat_id: &str,
        query: &str,
    ) -> Result<Vec<Message>> {
        Ok(Accounts::search_chat_from(self, id, chat_id, query, None).await?)
    }

    async fn search_chat_from(
        &self,
        id: &str,
        chat_id: &str,
        query: &str,
        sender: Option<&str>,
    ) -> Result<Vec<Message>> {
        Ok(Accounts::search_chat_from(self, id, chat_id, query, sender).await?)
    }

    async fn chat_members(&self, id: &str, chat_id: &str, query: &str) -> Result<Vec<Sender>> {
        Ok(Accounts::search_members(self, id, chat_id, query).await?)
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Jump for Accounts {
    async fn messages_around(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
    ) -> Result<Vec<Message>> {
        Ok(Accounts::messages_around(self, id, chat_id, message).await?)
    }

    async fn messages_after(&self, id: &str, chat_id: &str, after: &str) -> Result<Vec<Message>> {
        Ok(Accounts::messages_after(self, id, chat_id, after).await?)
    }
}

/// "Delete chat" deletes it on every device of this account (a group is
/// left first); WhatsApp deletes no whole chat for the other side.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl DeleteChats for Accounts {
    async fn delete_chat(&self, id: &str, chat_id: &str, _revoke: bool) -> Result<()> {
        Ok(Accounts::delete_chat(self, id, chat_id).await?)
    }
}

/// People are their JIDs. WhatsApp finds them by number; it has no friend
/// requests or following, and a linked device adds no contacts: blocking
/// is what there is to do (`people.rs`).
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl People for Accounts {
    async fn find_people(&self, id: &str, query: &str) -> Result<Vec<Person>> {
        Ok(Accounts::find_people(self, id, query).await?)
    }

    async fn person(&self, id: &str, user: &str) -> Result<Person> {
        Ok(Accounts::person(self, id, user).await?)
    }

    async fn person_of_chat(&self, id: &str, chat_id: &str) -> Result<Option<Person>> {
        Ok(Accounts::person_of_chat(self, id, chat_id).await?)
    }

    async fn relate(
        &self,
        id: &str,
        user: &str,
        action: PersonAction,
        _note: &str,
    ) -> Result<Person> {
        Ok(Accounts::relate(self, id, user, action).await?)
    }

    async fn people_asking(&self, _id: &str) -> Result<Vec<Person>> {
        Ok(Vec::new())
    }

    async fn person_chat(&self, id: &str, user: &str) -> Result<ChatPreview> {
        Ok(Accounts::person_chat(self, id, user).await?)
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl MatchContacts for Accounts {
    async fn match_contacts(&self, id: &str, contacts: &[Contact]) -> Result<Vec<ContactMatch>> {
        Ok(Accounts::match_contacts(self, id, contacts).await?)
    }
}

/// The account's own about (`bio.rs`).
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl OwnProfile for Accounts {
    async fn own_details(&self, id: &str) -> Result<OwnDetails> {
        Ok(Accounts::own_details(self, id).await?)
    }

    async fn change_details(&self, id: &str, change: DetailChange) -> Result<OwnDetails> {
        Ok(Accounts::change_details(self, id, &change).await?)
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl OwnBio for Accounts {
    async fn own_bio(&self, id: &str) -> Result<BioText> {
        Ok(Accounts::own_bio(self, id).await?)
    }

    async fn set_own_bio(&self, id: &str, text: &str) -> Result<BioText> {
        Ok(Accounts::set_own_bio(self, id, text).await?)
    }
}

/// What was shared is told from the messages this device keeps. WhatsApp
/// has no topics.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Profiles for Accounts {
    async fn chat_profile(&self, id: &str, chat_id: &str) -> Result<ChatProfile> {
        Ok(Accounts::chat_profile(self, id, chat_id).await?)
    }

    async fn shared_media(
        &self,
        id: &str,
        chat_id: &str,
        kind: SharedKind,
        from: Option<&str>,
        _topic: Option<&str>,
    ) -> Result<SharedPage> {
        Ok(Accounts::shared_media(self, id, chat_id, kind, from).await?)
    }

    async fn shared_counts(
        &self,
        id: &str,
        chat_id: &str,
        _topic: Option<&str>,
    ) -> Result<Vec<SharedCount>> {
        Ok(Accounts::shared_counts(self, id, chat_id).await?)
    }

    async fn set_description(&self, id: &str, chat_id: &str, text: &str) -> Result<()> {
        Ok(Accounts::set_description(self, id, chat_id, text).await?)
    }
}

/// The account's own picture and a group's (`own_photos.rs`).
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl OwnPhotos for Accounts {
    async fn add_own_photo(&self, id: &str, photo: Upload) -> Result<PhotoPage> {
        Ok(Accounts::add_own_photo(self, id, photo).await?)
    }
    async fn set_own_photo(&self, id: &str, photo: &str) -> Result<PhotoPage> {
        Ok(Accounts::set_own_photo(self, id, photo).await?)
    }
    async fn delete_own_photo(&self, id: &str, photo: &str) -> Result<PhotoPage> {
        Ok(Accounts::delete_own_photo(self, id, photo).await?)
    }
    async fn add_chat_photo(&self, id: &str, chat_id: &str, photo: Upload) -> Result<PhotoPage> {
        Ok(Accounts::add_chat_photo(self, id, chat_id, photo).await?)
    }
    async fn delete_chat_photo(&self, id: &str, chat_id: &str, photo: &str) -> Result<PhotoPage> {
        Ok(Accounts::delete_chat_photo(self, id, chat_id, photo).await?)
    }
}

/// As WhatsApp answers for a group this account is in.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl GroupMembers for Accounts {
    async fn group_members(
        &self,
        id: &str,
        chat_id: &str,
        _from: Option<&str>,
    ) -> Result<MemberPage> {
        Ok(Accounts::group_members(self, id, chat_id).await?)
    }
}

/// WhatsApp keeps only the current picture.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl ProfilePhotos for Accounts {
    async fn profile_photos(&self, id: &str, user: &str, from: Option<&str>) -> Result<PhotoPage> {
        Ok(Accounts::profile_photos(self, id, user, from).await?)
    }

    async fn chat_photos(&self, id: &str, chat_id: &str, from: Option<&str>) -> Result<PhotoPage> {
        Ok(Accounts::chat_photos(self, id, chat_id, from).await?)
    }
}

/// Status updates, seen without a read receipt; replies quote them in the
/// dialog.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Stories for Accounts {
    async fn story_authors(&self, id: &str) -> Result<Vec<StoryAuthor>> {
        Ok(Accounts::story_authors(self, id).await?)
    }

    async fn stories(&self, id: &str, user: &str) -> Result<Vec<Story>> {
        Ok(Accounts::stories(self, id, user).await?)
    }

    async fn reply_to_story(
        &self,
        id: &str,
        user: &str,
        story: &str,
        text: &str,
    ) -> Result<Message> {
        Ok(Accounts::reply_to_story(self, id, user, story, text).await?)
    }

    async fn react_to_story(&self, id: &str, user: &str, story: &str, emoji: &str) -> Result<()> {
        Ok(Accounts::like_story(self, id, user, story, emoji).await?)
    }
}

// `statuses.rs`.

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl OwnStories for Accounts {
    async fn story_audience(&self, id: &str) -> Result<StoryAudience> {
        Ok(Accounts::story_audience(self, id).await?)
    }

    async fn post_story(&self, id: &str, story: NewStory) -> Result<Story> {
        Ok(Accounts::post_story(self, id, story).await?)
    }

    async fn delete_story(&self, id: &str, story: &str) -> Result<()> {
        Ok(Accounts::delete_story(self, id, story).await?)
    }

    async fn story_viewers(&self, id: &str, story: &str) -> Result<ReadBy> {
        Ok(Accounts::story_viewers(self, id, story).await?)
    }
}

/// WhatsApp's events are messages: the list is of those this device has.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl GroupEvents for Accounts {
    async fn group_events(&self, id: &str, chat_id: &str) -> Result<Vec<PlannedEvent>> {
        Ok(Accounts::group_events(self, id, chat_id).await?)
    }

    async fn join_event(&self, id: &str, chat_id: &str, event: &str, come: bool) -> Result<()> {
        Ok(Accounts::join_event(self, id, chat_id, event, come).await?)
    }

    fn makes_events(&self) -> bool {
        true
    }

    async fn make_event(&self, id: &str, chat_id: &str, event: &NewEvent) -> Result<()> {
        Ok(Accounts::make_event(self, id, chat_id, event).await?)
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl QuickReplies for Accounts {
    async fn quick_replies(&self, id: &str) -> Result<Vec<QuickReply>> {
        Ok(Accounts::quick_replies(self, id).await?)
    }

    async fn save_quick_reply(&self, id: &str, reply: &QuickReply) -> Result<()> {
        Ok(Accounts::save_quick_reply(self, id, reply).await?)
    }

    async fn delete_quick_reply(&self, id: &str, reply: &str) -> Result<()> {
        Ok(Accounts::delete_quick_reply(self, id, reply).await?)
    }
}

/// The account's lists, or a shop's labels (`lists.rs`).
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl EditFolders for Accounts {
    fn takes_kinds(&self) -> bool {
        false
    }

    fn shares(&self) -> bool {
        false
    }

    async fn folder_rules(&self, id: &str, folder: i32) -> Result<FolderRules> {
        Ok(Accounts::folder_rules(self, id, folder).await?)
    }

    async fn save_folder(&self, id: &str, folder: Option<i32>, rules: &FolderRules) -> Result<i32> {
        Ok(Accounts::save_folder(self, id, folder, rules).await?)
    }

    async fn delete_folder(&self, id: &str, folder: i32) -> Result<()> {
        Ok(Accounts::delete_folder(self, id, folder).await?)
    }

    async fn order_folders(&self, id: &str, folders: &[i32]) -> Result<()> {
        Ok(Accounts::order_folders(self, id, folders).await?)
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Communities for Accounts {
    async fn community_of(&self, id: &str, chat_id: &str) -> Result<CommunityPlace> {
        Ok(Accounts::community_of(self, id, chat_id).await?)
    }

    async fn make_community(
        &self,
        id: &str,
        chat_id: &str,
        title: &str,
        description: &str,
    ) -> Result<()> {
        Ok(Accounts::make_community(self, id, chat_id, title, description).await?)
    }

    async fn put_in_community(&self, id: &str, chat_id: &str, community: &str) -> Result<()> {
        Ok(Accounts::put_in_community(self, id, chat_id, community).await?)
    }

    async fn take_out_of_community(&self, id: &str, chat_id: &str) -> Result<()> {
        Ok(Accounts::take_out_of_community(self, id, chat_id).await?)
    }

    async fn make_community_group(
        &self,
        id: &str,
        chat_id: &str,
        title: &str,
    ) -> Result<ChatPreview> {
        Ok(Accounts::make_community_group(self, id, chat_id, title).await?)
    }

    async fn join_community_group(&self, id: &str, chat_id: &str, group: &str) -> Result<Joined> {
        Ok(Accounts::join_community_group(self, id, chat_id, group).await?)
    }

    async fn end_community(&self, id: &str, chat_id: &str) -> Result<()> {
        Ok(Accounts::end_community(self, id, chat_id).await?)
    }
}

/// WhatsApp's polls: one or several answers, votes shown by name. They have
/// no end the author can call; deleting one is what WhatsApp offers.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Polls for Accounts {
    // A quiz has its right answer and no words to explain it.
    fn explains(&self) -> bool {
        false
    }

    fn closes(&self) -> bool {
        false
    }

    async fn send_poll(
        &self,
        id: &str,
        chat_id: &str,
        poll: &NewPoll,
        _options: &SendOptions,
    ) -> Result<Message> {
        Ok(Accounts::send_poll(self, id, chat_id, poll).await?)
    }

    async fn vote(&self, id: &str, chat_id: &str, message: &str, option_ids: &[i32]) -> Result<()> {
        Ok(Accounts::vote(self, id, chat_id, message, option_ids).await?)
    }

    async fn poll_voters(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        option_id: i32,
    ) -> Result<Vec<String>> {
        Ok(Accounts::poll_voters(self, id, chat_id, message, option_id).await?)
    }

    async fn stop_poll(&self, _id: &str, _chat_id: &str, _message: &str) -> Result<()> {
        Err(Error::new("WhatsApp has no closing a poll"))
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Locations for Accounts {
    async fn send_location(
        &self,
        id: &str,
        chat_id: &str,
        location: &NewLocation,
        _options: &SendOptions,
    ) -> Result<Message> {
        Ok(Accounts::send_location(self, id, chat_id, location).await?)
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Contacts for Accounts {
    async fn send_contact(
        &self,
        id: &str,
        chat_id: &str,
        contact: &Contact,
        _options: &SendOptions,
    ) -> Result<Message> {
        Ok(Accounts::send_contact(self, id, chat_id, contact).await?)
    }

    async fn contacts(&self, id: &str) -> Result<Vec<Contact>> {
        Ok(Accounts::contacts(self, id).await?)
    }

    async fn contact_chat(&self, id: &str, contact: &Contact) -> Result<Option<ChatPreview>> {
        Ok(Accounts::contact_chat(self, id, contact).await?)
    }
}

/// Edits go to this account's texts and captions, for 15 minutes after the
/// send (WhatsApp's limit); the earlier text stays here.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Edits for Accounts {
    async fn edit_message(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        text: &str,
    ) -> Result<Message> {
        Ok(Accounts::edit_message(self, id, chat_id, message, text).await?)
    }

    fn captions(&self) -> bool {
        true
    }
}

/// For everyone: one's own messages, or anyone's in a group one runs.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Deletes for Accounts {
    async fn delete_messages(
        &self,
        id: &str,
        chat_id: &str,
        message_ids: &[String],
        revoke: bool,
    ) -> Result<()> {
        Ok(Accounts::delete_messages(self, id, chat_id, message_ids, revoke).await?)
    }
}

/// Marked "Forwarded", without who wrote it: WhatsApp does not say.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Forwards for Accounts {
    async fn forward_messages(
        &self,
        id: &str,
        from_chat_id: &str,
        message_ids: &[String],
        to_chat_id: &str,
    ) -> Result<Vec<Message>> {
        Ok(Accounts::forward_messages(self, id, from_chat_id, message_ids, to_chat_id).await?)
    }

    async fn forwards_itself(&self, id: &str, chat_id: &str, message_id: &str) -> Result<bool> {
        Ok(self.forwardable(id, chat_id, message_id).await?)
    }

    fn names_origin(&self) -> bool {
        false
    }

    async fn forward_target(&self, _id: &str, _forward: &Forward) -> Result<ForwardTarget> {
        Ok(ForwardTarget::Notice {
            reason: "WhatsApp does not say where a message was forwarded from".to_owned(),
        })
    }
}

/// The favourites and the stickers this account was sent, as packs, then the
/// packs added here: WhatsApp keeps those on each device by itself.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Stickers for Accounts {
    async fn sticker_packs(&self, id: &str) -> Result<Vec<StickerPack>> {
        let mut packs = Vec::new();
        for favorite in [true, false] {
            let pack = self.sticker_list(id, favorite).await?;
            if pack.count > 0 {
                packs.push(StickerPack {
                    stickers: Vec::new(),
                    ..pack
                });
            }
        }
        packs.extend(self.added_packs(id).await?);
        Ok(packs)
    }

    async fn sticker_pack(&self, id: &str, set: &str) -> Result<StickerPack> {
        let favorite = set == crate::stickers::FAVORITES.0;
        if !favorite && set != crate::stickers::RECEIVED.0 {
            return Ok(self.open_pack(id, set, false).await?);
        }
        Ok(self.sticker_list(id, favorite).await?)
    }

    async fn sticker_pack_named(&self, id: &str, name: &str) -> Result<StickerPack> {
        Ok(self.open_pack(id, name, true).await?)
    }

    async fn recent_stickers(&self, _id: &str) -> Result<Vec<StickerItem>> {
        Ok(Vec::new())
    }

    async fn set_sticker_pack_installed(&self, id: &str, set: &str, installed: bool) -> Result<()> {
        Ok(self.set_pack_added(id, set, installed).await?)
    }

    async fn send_sticker(
        &self,
        id: &str,
        chat_id: &str,
        sticker: StickerItem,
        reply_to: Option<&str>,
    ) -> Result<Message> {
        let path = Accounts::file_path(self, id, sticker.file_id).await?;
        Ok(self
            .send_sticker_file(id, chat_id, path.as_ref(), reply_to)
            .await?)
    }
}

/// What others deleted for everyone stays here, marked deleted, until it
/// is forgotten.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl DeletedMessages for Accounts {
    async fn deleted_messages(&self, id: &str, chat_id: &str) -> Result<Vec<Message>> {
        Ok(Accounts::deleted_messages(self, id, chat_id).await?)
    }

    async fn clear_deleted(&self, id: &str, chat_id: &str) -> Result<usize> {
        Ok(Accounts::clear_deleted(self, id, chat_id).await?)
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl SavedMessages for Accounts {
    async fn saved_messages(&self, id: &str) -> Result<Chat> {
        Ok(Accounts::saved_messages(self, id).await?)
    }
}

/// Muting is for ever or not at all, as the page offers it; it reaches the
/// account's other devices through WhatsApp's app state.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Mute for Accounts {
    async fn set_muted(&self, id: &str, chat_id: &str, muted: bool) -> Result<()> {
        Ok(Accounts::set_muted(self, id, chat_id, muted).await?)
    }

    fn for_a_time(&self) -> bool {
        true
    }

    async fn mute_for(&self, id: &str, chat_id: &str, seconds: u32) -> Result<()> {
        Ok(Accounts::mute_for(self, id, chat_id, seconds).await?)
    }
}

/// Online and last seen, as each person shares it; this account shows
/// online while the page says it is in the foreground.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl OnlineStatus for Accounts {
    async fn presence(&self, id: &str, chat_id: &str) -> Result<Presence> {
        Ok(Accounts::presence(self, id, chat_id).await?)
    }

    async fn set_online(&self, id: &str, online: bool) -> Result<()> {
        Ok(Accounts::set_online(self, id, online).await?)
    }
}

/// WhatsApp's chat states: typing, recording (voice and round video
/// messages alike), and stopped.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Typing for Accounts {
    async fn chat_action(&self, id: &str, chat_id: &str, action: Activity) -> Result<()> {
        Ok(Accounts::chat_action(self, id, chat_id, action).await?)
    }
}

/// The blue microphone of a voice message that was played.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl NamePeople for Accounts {
    async fn mentionable(&self, id: &str, chat_id: &str, query: &str) -> Result<Vec<Mentionable>> {
        Ok(Accounts::mentionable(self, id, chat_id, query).await?)
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Listened for Accounts {
    async fn open_content(&self, id: &str, chat_id: &str, message_id: &str) -> Result<()> {
        Ok(Accounts::open_content(self, id, chat_id, message_id).await?)
    }
}

/// A chat is emptied on this account's devices only, and as a whole.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl ClearHistory for Accounts {
    async fn clear_rule(&self, _id: &str, chat_id: &str) -> Result<ClearRule> {
        Ok(ClearRule {
            own: !chat_id.ends_with("@newsletter"),
            everyone: false,
            days: false,
            days_everyone: false,
        })
    }

    async fn clear_history(
        &self,
        id: &str,
        chat_id: &str,
        from: i64,
        to: i64,
        everyone: bool,
    ) -> Result<()> {
        if everyone || from != 0 || to != 0 {
            return Err(Error::new(
                "WhatsApp empties a whole chat, and for you only",
            ));
        }
        Ok(Accounts::clear_chat(self, id, chat_id).await?)
    }

    fn for_everyone(&self) -> bool {
        false
    }
}

/// Disappearing messages: a chat's setting, by either side, or in a group by
/// those who may change it (`timers.rs`).
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl AutoDelete for Accounts {
    async fn set_auto_delete(&self, id: &str, chat_id: &str, seconds: i32) -> Result<()> {
        Ok(Accounts::set_auto_delete(self, id, chat_id, seconds).await?)
    }

    fn auto_delete_times(&self) -> &'static [i32] {
        &crate::timers::TIMES
    }

    fn new_chats(&self) -> bool {
        true
    }

    async fn new_chat_timer(&self, id: &str) -> Result<i32> {
        Ok(Accounts::new_chat_timer(self, id).await?)
    }

    async fn set_new_chat_timer(&self, id: &str, seconds: i32) -> Result<i32> {
        Ok(Accounts::set_new_chat_timer(self, id, seconds).await?)
    }
}

/// Up to three on top of a chat, for thirty days (`pins.rs`).
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl MessagePins for Accounts {
    async fn pinned_message(&self, id: &str, chat_id: &str) -> Result<Option<Message>> {
        let pinned = Accounts::pinned_messages(self, id, chat_id).await?;
        Ok(pinned.into_iter().next())
    }

    async fn set_message_pinned(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        pinned: bool,
    ) -> Result<()> {
        Ok(Accounts::set_message_pinned(self, id, chat_id, message, pinned).await?)
    }

    async fn pinned_messages(
        &self,
        id: &str,
        chat_id: &str,
        from: Option<&str>,
    ) -> Result<SharedPage> {
        Ok(SharedPage {
            messages: match from {
                Some(_) => Vec::new(),
                None => Accounts::pinned_messages(self, id, chat_id).await?,
            },
            next: None,
        })
    }

    fn many_pins(&self) -> bool {
        true
    }
}

/// WhatsApp pins in the main list only: a pin in the Archive pins there.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl PinChats for Accounts {
    async fn set_pinned(
        &self,
        id: &str,
        chat_id: &str,
        pinned: bool,
        _archived: bool,
    ) -> Result<()> {
        Ok(Accounts::set_pinned(self, id, chat_id, pinned).await?)
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Archive for Accounts {
    async fn set_archived(&self, id: &str, chat_id: &str, archived: bool) -> Result<()> {
        Ok(Accounts::set_archived(self, id, chat_id, archived).await?)
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl MarkUnread for Accounts {
    async fn set_chat_read(&self, id: &str, chat_id: &str, read: bool) -> Result<()> {
        Ok(Accounts::set_chat_read(self, id, chat_id, read).await?)
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl PrivateReading for Accounts {
    async fn read_privately(&self, id: &str, chat_id: &str, _: &[String]) -> Result<()> {
        Ok(Accounts::read_privately(self, id, chat_id).await?)
    }
}

/// Groups are made with members' JIDs (`<number>@s.whatsapp.net`).
/// WhatsApp has no deleting a group: [`delete_group`](GroupAdmin::delete_group)
/// removes every other member and leaves, which leaves the group with no
/// one in it.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl GroupAdmin for Accounts {
    async fn own_user_id(&self, id: &str) -> Result<String> {
        Ok(Accounts::own_user_id(self, id).await?)
    }

    async fn create_group(&self, id: &str, title: &str, members: &[String]) -> Result<Chat> {
        Ok(Accounts::create_group(self, id, title, members).await?)
    }

    async fn leave_group(&self, id: &str, chat_id: &str) -> Result<()> {
        Ok(Accounts::leave_group(self, id, chat_id).await?)
    }

    async fn delete_group(&self, id: &str, chat_id: &str) -> Result<()> {
        Ok(Accounts::delete_group(self, id, chat_id).await?)
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Readers for Accounts {
    async fn read_by(&self, id: &str, chat_id: &str, message: &str) -> Result<ReadBy> {
        Ok(Accounts::read_by(self, id, chat_id, message).await?)
    }
}

// `buttons.rs`. A business has no commands, no keyboard and nothing to
// start.

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Bots for Accounts {
    async fn press_button(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        button: &str,
    ) -> Result<ButtonAnswer> {
        Ok(Accounts::press_button(self, id, chat_id, message, button).await?)
    }

    async fn bot_menu(&self, _id: &str, _chat_id: &str) -> Result<BotMenu> {
        Ok(BotMenu::default())
    }

    async fn chat_keyboard(&self, _id: &str, _chat_id: &str) -> Result<Option<ChatKeyboard>> {
        Ok(None)
    }

    async fn start_bot(&self, _id: &str, _chat_id: &str, _start: &str) -> Result<Message> {
        Err(Error::unsupported("starting a bot"))
    }

    /// A business shows its buttons under its messages, and nothing else.
    fn starts(&self) -> bool {
        false
    }
}

// `albums.rs`.

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Albums for Accounts {
    async fn send_album(
        &self,
        id: &str,
        chat_id: &str,
        uploads: Vec<Upload>,
    ) -> Result<Vec<Message>> {
        Ok(Accounts::send_album(self, id, chat_id, uploads).await?)
    }
}

// `privacy.rs`.

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Privacy for Accounts {
    async fn privacy(&self, id: &str) -> Result<Vec<PrivacySetting>> {
        Ok(Accounts::privacy(self, id).await?)
    }

    fn names_people(&self) -> bool {
        false
    }

    async fn set_privacy(
        &self,
        id: &str,
        key: PrivacyKey,
        rule: PrivacyRule,
    ) -> Result<PrivacySetting> {
        Ok(Accounts::set_privacy(self, id, key, rule).await?)
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl BlockedList for Accounts {
    async fn blocked(&self, id: &str, _from: Option<&str>) -> Result<BlockedPage> {
        Ok(Accounts::blocked(self, id).await?)
    }

    async fn unblock(&self, id: &str, user: &str) -> Result<()> {
        Ok(Accounts::unblock(self, id, user).await?)
    }
}

// `stars.rs`.

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Stars for Accounts {
    async fn set_starred(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        starred: bool,
    ) -> Result<()> {
        Ok(Accounts::set_starred(self, id, chat_id, message, starred).await?)
    }

    async fn starred(&self, id: &str) -> Result<Vec<FoundMessage>> {
        Ok(Accounts::starred(self, id).await?)
    }
}

// `rooms.rs`.

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Members for Accounts {
    async fn members(
        &self,
        id: &str,
        chat_id: &str,
        filter: MemberFilter,
        query: &str,
        _next: Option<&str>,
    ) -> Result<Roster> {
        Ok(Accounts::roster(self, id, chat_id, filter, query).await?)
    }

    async fn own_role(&self, id: &str, chat_id: &str) -> Result<Role> {
        Ok(Accounts::own_role(self, id, chat_id).await?)
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl EditChat for Accounts {
    async fn edit_rule(&self, id: &str, chat_id: &str) -> Result<EditRule> {
        Ok(Accounts::edit_rule(self, id, chat_id).await?)
    }

    async fn set_title(&self, id: &str, chat_id: &str, title: &str) -> Result<()> {
        Ok(Accounts::set_title(self, id, chat_id, title).await?)
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl WriteRules for Accounts {
    async fn write_rule(&self, id: &str, chat_id: &str) -> Result<WriteRule> {
        Ok(Accounts::write_rule(self, id, chat_id).await?)
    }
}

/// A WhatsApp group has admins, who may do everything, and members.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Moderation for Accounts {
    async fn set_role(&self, id: &str, chat_id: &str, user: &str, role: Role) -> Result<()> {
        Ok(Accounts::set_role(self, id, chat_id, user, role).await?)
    }

    async fn group_rules(&self, id: &str, chat_id: &str) -> Result<GroupRules> {
        Ok(Accounts::group_rules(self, id, chat_id).await?)
    }

    async fn set_refused(&self, id: &str, chat_id: &str, refused: &[MemberRight]) -> Result<()> {
        Ok(Accounts::set_refused(self, id, chat_id, refused).await?)
    }

    async fn set_slow_mode(&self, _: &str, _: &str, _: i32) -> Result<()> {
        Err(Error::unsupported("slowMode"))
    }

    fn slows(&self) -> bool {
        false
    }

    fn refuses_kinds(&self) -> bool {
        false
    }

    fn limits_members(&self) -> bool {
        false
    }

    fn chooses_rights(&self) -> bool {
        false
    }

    fn tags_members(&self) -> bool {
        false
    }

    fn logs_admins(&self) -> bool {
        false
    }
}

/// A group has one link, and "an admin lets each one in" is the group's.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl InviteLinks for Accounts {
    async fn invite_links(&self, id: &str, chat_id: &str) -> Result<Vec<InviteLink>> {
        Ok(Accounts::invite_links(self, id, chat_id).await?)
    }

    fn many_links(&self) -> bool {
        false
    }

    async fn make_link(&self, id: &str, chat_id: &str, rules: &LinkRules) -> Result<InviteLink> {
        Ok(Accounts::rule_link(self, id, chat_id, rules).await?)
    }

    async fn change_link(
        &self,
        id: &str,
        chat_id: &str,
        _link: &str,
        rules: &LinkRules,
    ) -> Result<InviteLink> {
        Ok(Accounts::rule_link(self, id, chat_id, rules).await?)
    }

    async fn end_link(&self, id: &str, chat_id: &str, _link: &str) -> Result<()> {
        Ok(Accounts::end_link(self, id, chat_id).await?)
    }

    async fn join_asks(&self, id: &str, chat_id: &str) -> Result<Vec<JoinAsk>> {
        Ok(Accounts::join_asks(self, id, chat_id).await?)
    }

    async fn answer_ask(&self, id: &str, chat_id: &str, user: &str, accept: bool) -> Result<()> {
        Ok(Accounts::answer_ask(self, id, chat_id, user, accept).await?)
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Joining for Accounts {
    async fn membership(&self, id: &str, chat_id: &str) -> Result<Membership> {
        Ok(Accounts::membership(self, id, chat_id).await?)
    }

    async fn open_link(&self, id: &str, url: &str) -> Result<LinkTarget> {
        Ok(Accounts::open_link(self, id, url).await?)
    }

    fn link_hosts(&self) -> &'static [&'static str] {
        crate::rooms::HOSTS
    }

    fn channel_invites(&self) -> bool {
        false
    }

    fn channel_admins(&self) -> bool {
        false
    }

    fn channel_media(&self) -> bool {
        false
    }

    fn makes_channels(&self) -> bool {
        true
    }

    /// A channel is public from the start, by a link of WhatsApp's.
    async fn set_public_name(&self, id: &str, chat_id: &str, _: &str) -> Result<String> {
        if !crate::channels::is(chat_id) {
            return Err(Error::new("A WhatsApp group has no public name"));
        }
        Ok(Accounts::invite_link(self, id, chat_id).await?)
    }

    async fn join_chat(&self, id: &str, chat_id: &str) -> Result<Joined> {
        Ok(Accounts::join_chat(self, id, chat_id).await?)
    }

    async fn join_by_invite(&self, id: &str, link: &str) -> Result<Joined> {
        Ok(Accounts::join_by_invite(self, id, link).await?)
    }

    async fn invite_link(&self, id: &str, chat_id: &str) -> Result<String> {
        Ok(Accounts::invite_link(self, id, chat_id).await?)
    }

    async fn create_chat(
        &self,
        id: &str,
        title: &str,
        description: &str,
        channel: bool,
    ) -> Result<ChatPreview> {
        if channel {
            return Ok(Accounts::create_channel(self, id, title, description).await?);
        }
        let made = Accounts::create_group(self, id, title, &[]).await?;
        if !description.trim().is_empty() {
            Accounts::set_description(self, id, &made.id, description).await?;
        }
        let rows = Accounts::chat_previews(self, id).await?;
        rows.into_iter()
            .find(|row| row.id == made.id)
            .ok_or_else(|| Error::new("The new group is not listed yet"))
    }

    async fn add_member(&self, id: &str, chat_id: &str, user_id: &str) -> Result<()> {
        Ok(Accounts::add_member(self, id, chat_id, user_id).await?)
    }

    fn invites_members(&self) -> bool {
        true
    }

    async fn invite_member(&self, id: &str, chat_id: &str, user_id: &str) -> Result<()> {
        Ok(Accounts::invite_member(self, id, chat_id, user_id).await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn accounts() -> (Accounts, std::path::PathBuf) {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or_default();
        let root = std::env::temp_dir().join(format!("crm-chat-whatsapp-network-{nanos}"));
        (Accounts::new(&root), root)
    }

    #[test]
    fn what_whatsapp_has() {
        let (accounts, _) = accounts();
        let network: &dyn Network = &accounts;
        assert_eq!(network.network(), crm_chat_core::Network::WhatsApp);
        assert_eq!(network.login_kinds(), [LoginKind::Qr, LoginKind::PairCode]);
        assert_eq!(network.catch_up_grace(), Duration::from_millis(2_500));
        let capabilities = network.capabilities();
        // The page's row for WhatsApp (`web/src/networks.ts`).
        assert_eq!(
            capabilities.page_features(),
            [
                "polls",
                "albums",
                "locations",
                "contacts",
                "stickers",
                "archive",
                "pinChats",
                "mute",
                "markUnread",
                "privateReading",
                "savedMessages",
                "photos",
                "files",
                "pictureFiles",
                "voice",
                "roundVideo",
                "autoDelete",
                "ghost",
                "presence",
                "kept",
                "search",
                "profile",
                "deleteChat",
                "groupAdmin",
                "people",
                "matchContacts",
                "profilePhotos",
                "ownPhotos",
                "ownBio",
                "invites",
                "inviteMembers",
                "groupMembers",
                "writeRules",
                "moderation",
                "groupRules",
                "newChannel",
                "members",
                "editChat",
                "inviteLinks",
                "clearHistory",
                "editFolders",
                "stories",
                "postStories",
                "undoStoryReaction",
                "suggestMentions",
                "anyReaction",
                "muteFor",
                "groupEvents",
                "makeEvents",
                "communities",
                "quickReplies",
                "ownDetails",
                "privacy",
                "blockedList",
                "newChatTimer",
                "manyPins",
                "bots",
                "readBy",
                "starMessages",
                "linkCard",
                "viewOnce"
            ]
        );
        for name in [
            "join",
            "loginQr",
            "loginPairCode",
            "stickerPacks",
            "news",
            "storyNews",
            "readReceipts",
            "deliveryReceipts",
            "groups",
            "largeFiles",
            "edit",
            "delete",
            "forward",
            "kept",
            "typing",
            "recordingStatus",
            "presence",
            "profile",
            "jump",
        ] {
            assert!(capabilities.has(name), "{name}");
        }
        for name in [
            "channelInvites",
            "channelAdmins",
            "channelMedia",
            "push",
            "pushContent",
            "loginCode",
            "silent",
            "draftSync",
            "wholeSearch",
        ] {
            assert!(!capabilities.has(name), "{name}");
        }
    }

    #[tokio::test]
    async fn only_a_qr_code_or_a_phones_code_links_it() {
        let (accounts, root) = accounts();
        let network: &dyn Network = &accounts;
        let phone = LoginMethod::Phone {
            phone: "12".to_owned(),
        };
        // No whole number: a whole one would be asked of WhatsApp itself.
        assert!(network.begin_login("a", phone).await.is_err());
        assert!(network.begin_login("a", LoginMethod::Window).await.is_err());
        let code = LoginInput::Code {
            code: "1".to_owned(),
        };
        assert!(network.submit("a", code).await.is_err());
        assert!(network.poll("a").await.is_err(), "no login under way");
        assert_eq!(network.restore().await, Ok(Vec::new()));
        assert!(!root.exists(), "nothing is kept before a login begins");
    }
}
