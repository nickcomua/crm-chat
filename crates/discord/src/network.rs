//! Discord behind the network contract (`crm-chat-network`,
//! `docs/plans/network-contract.md`): [`Accounts`] as a
//! [`crm_chat_network::Network`], each method the inherent one of the same
//! name.
//!
//! - Login is the QR kind: `begin_login(Qr)` answers the link Discord's app
//!   scans, and [`poll`](Network::poll) answers it again (renewed) until the
//!   person approves it, then the account.
//! - Push: none. Discord has no push service for a client of ours, so
//!   [`pushes`](Network::pushes) is false and the notifications are the
//!   trait's default, made from the chat list once the account is connected.
//! - No read receipts: Discord shows nobody what anyone read.
//! - Capabilities: editing and deleting one's own messages ([`Edits`],
//!   [`Deletes`]), typing ([`Typing`]), pinned messages ([`MessagePins`]),
//!   the servers' channels and threads as forum topics ([`Forums`]: listed
//!   and opened; servers and channels are made in Discord's own app), and
//!   several files at once ([`Albums`], one message each), and group DMs
//!   made, left and ended ([`GroupAdmin`]), Discord's search ([`Search`],
//!   [`Jump`]), and polls ([`Polls`]). Voice messages
//!   are sendable.
//! - The servers' own stickers ([`Stickers`](crm_chat_network::Stickers)),
//!   and Discord's forward ([`Forwards`](crm_chat_network::Forwards)):
//!   `stickers.rs`.
//! - Muting and what a server tells of, the servers' emoji, whom "@" names,
//!   who reacted, GIFs, online status and message requests:
//!   `page/servers.rs`.
//! - Not here: played marks (Discord has none).

use crm_chat_core::{
    Account, Activity, AuthStep, BioText, Chat, ChatPreview, Connection, ForumTopic, FoundChat,
    FoundMessage, LiveEvent, MediaKind, MemberPage, Message, MessageActions, NewPoll, Person,
    PersonAction, PhotoPage, PushAddress, SendOptions, Sender, Talked, TopicInfo, TopicPage,
    Upload,
};
use crm_chat_network::RunForums;
use crm_chat_network::{
    chats_named, Albums, DeleteChats, Deletes, Edits, Error, Forums, GroupAdmin, GroupMembers,
    Joining, Jump, LoginInput, LoginKind, LoginMethod, LoginPage, MarkUnread, MessagePins, Mute,
    Network, OwnBio, People, Polls, PrivateReading, ProfilePhotos, Result, Search, Typing,
    WindowLogin,
};

use crate::page::{valid_id, Accounts};
use crate::window_login;

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Network for Accounts {
    fn network(&self) -> crm_chat_core::Network {
        crm_chat_core::Network::Discord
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

    /// A QR code scanned with Discord's app, or Discord's own login page in
    /// a window (email or phone and password; Discord's second step and
    /// captcha are its page's).
    fn login_kinds(&self) -> &'static [LoginKind] {
        &[LoginKind::Qr, LoginKind::Window, LoginKind::Keys]
    }

    async fn begin_login(&self, id: &str, method: LoginMethod) -> Result<AuthStep> {
        valid_id(id)?;
        match method {
            LoginMethod::Qr => Ok(Accounts::begin_login(self, id).await?),
            LoginMethod::Window => Ok(AuthStep::Window { id: id.to_owned() }),
            LoginMethod::Keys { keys } => Ok(Accounts::paste_login(self, id, &keys).await?),
            LoginMethod::Phone { .. } => Err(Error::new(
                "Discord logs in with a QR code, on its own page, or with a pasted token",
            )),
        }
    }

    async fn submit(&self, _id: &str, _input: LoginInput) -> Result<AuthStep> {
        Err(Error::new(
            "Discord asks for what it wants typed on its own page",
        ))
    }

    async fn poll(&self, id: &str) -> Result<AuthStep> {
        Ok(Accounts::poll(self, id).await?)
    }

    fn login_page(&self) -> Option<LoginPage> {
        Some(LoginPage {
            url: window_login::LOGIN_PAGE.to_owned(),
            cookie_sites: window_login::COOKIE_SITES
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
            storage: window_login::STORED
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
        })
    }

    async fn finish_window(&self, id: &str, login: WindowLogin) -> Result<Option<AuthStep>> {
        valid_id(id)?;
        Ok(Accounts::finish_window(self, id, login).await?)
    }

    async fn connection(&self, id: &str) -> Result<Connection> {
        Ok(Accounts::connection(self, id).await?)
    }

    async fn network_changed(&self, id: &str) -> Result<()> {
        Ok(Accounts::network_changed(self, id).await?)
    }

    async fn try_again(&self, id: &str) -> Result<()> {
        Ok(Accounts::try_again(self, id).await?)
    }

    async fn stay_hidden(&self, id: &str, hidden: bool) -> Result<()> {
        Ok(Accounts::stay_hidden(self, id, hidden).await?)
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

    /// "@silent"; no other of the `options` is read.
    async fn send_message(
        &self,
        id: &str,
        chat_id: &str,
        text: &str,
        reply_to: Option<&str>,
        options: &SendOptions,
    ) -> Result<Message> {
        Ok(Accounts::send_message(self, id, chat_id, text, reply_to, options.silent).await?)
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

    async fn set_draft(&self, id: &str, chat_id: &str, text: &str) -> Result<()> {
        Ok(Accounts::set_draft(self, id, chat_id, text).await?)
    }

    /// One's own messages are edited and deleted, and in a server others'
    /// deleted and all pinned by right.
    async fn message_actions(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
    ) -> Result<MessageActions> {
        Ok(Accounts::message_actions(self, id, chat_id, message_id).await?)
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

    fn tells_service(&self) -> bool {
        true
    }

    async fn send_media(&self, id: &str, chat_id: &str, upload: Upload) -> Result<Message> {
        Ok(Accounts::send_media(self, id, chat_id, upload).await?)
    }

    /// A GIF as phones have it is an MP4, and Discord shows that as a video.
    fn arrives_as(&self, kind: MediaKind) -> MediaKind {
        match kind {
            MediaKind::Animation => MediaKind::Video,
            kind => kind,
        }
    }

    /// Discord goes by what a file is: a picture is shown as one, however it
    /// was sent, and its bytes are kept (seen 2026-12-23).
    fn pictures_as_files(&self) -> bool {
        false
    }

    /// Discord blanks what an MP4 says of itself (its `meta` box becomes
    /// zeros), and keeps the picture and the sound (seen 2026-12-23).
    fn keeps_bytes(&self, kind: MediaKind) -> bool {
        !matches!(kind, MediaKind::Video | MediaKind::Animation)
    }

    fn sendable(&self) -> &'static [MediaKind] {
        &[
            MediaKind::Photo,
            MediaKind::Video,
            MediaKind::Animation,
            MediaKind::Audio,
            MediaKind::Document,
            MediaKind::Voice,
        ]
    }

    fn upload_limit(&self) -> Option<u64> {
        Some(crate::page::MAX_UPLOAD_BYTES)
    }

    fn markup(&self) -> crm_chat_network::Markup {
        crm_chat_network::Markup::Discord
    }

    fn stickers(&self) -> Option<&dyn crm_chat_network::Stickers> {
        Some(self)
    }

    fn forwards(&self) -> Option<&dyn crm_chat_network::Forwards> {
        Some(self)
    }

    /// Discord has no push service for this client: nothing is kept.
    async fn set_push_address(&self, _id: &str, _address: Option<PushAddress>) -> Result<()> {
        Ok(())
    }

    /// Group DMs.
    fn groups(&self) -> bool {
        true
    }

    /// Drops the account's gateway connection from this side without a
    /// word to the page; it connects again, resuming, by itself.
    #[cfg(feature = "testing")]
    async fn drop_connections(&self, id: &str) -> Result<()> {
        Ok(Accounts::drop_connections(self, id).await?)
    }

    #[cfg(feature = "testing")]
    async fn lose_network(&self, id: &str, lost: bool) -> Result<()> {
        Ok(Accounts::lose_network(self, id, lost).await?)
    }

    fn write_rules(&self) -> Option<&dyn crm_chat_network::WriteRules> {
        Some(self)
    }

    fn edit_chat(&self) -> Option<&dyn crm_chat_network::EditChat> {
        Some(self)
    }

    fn moderation(&self) -> Option<&dyn crm_chat_network::Moderation> {
        Some(self)
    }

    fn members_of(&self) -> Option<&dyn crm_chat_network::Members> {
        Some(self)
    }

    fn own_names(&self) -> Option<&dyn crm_chat_network::OwnNames> {
        Some(self)
    }

    fn edits(&self) -> Option<&dyn Edits> {
        Some(self)
    }

    fn deletes(&self) -> Option<&dyn Deletes> {
        Some(self)
    }

    fn albums(&self) -> Option<&dyn Albums> {
        Some(self)
    }

    fn polls(&self) -> Option<&dyn Polls> {
        Some(self)
    }

    fn typing(&self) -> Option<&dyn Typing> {
        Some(self)
    }

    fn message_pins(&self) -> Option<&dyn MessagePins> {
        Some(self)
    }

    fn group_admin(&self) -> Option<&dyn GroupAdmin> {
        Some(self)
    }

    fn forums(&self) -> Option<&dyn Forums> {
        Some(self)
    }

    fn mute(&self) -> Option<&dyn Mute> {
        Some(self)
    }

    fn online_status(&self) -> Option<&dyn crm_chat_network::OnlineStatus> {
        Some(self)
    }

    fn requests(&self) -> Option<&dyn crm_chat_network::Requests> {
        Some(self)
    }

    /// `page/servers.rs`, as the next.
    fn custom_emojis(&self) -> Option<&dyn crm_chat_network::CustomEmojis> {
        Some(self)
    }

    /// `page/account.rs`, as the next.
    fn device_list(&self) -> Option<&dyn crm_chat_network::Devices> {
        Some(self)
    }

    fn own_profile(&self) -> Option<&dyn crm_chat_network::OwnProfile> {
        Some(self)
    }

    fn blocked_list(&self) -> Option<&dyn crm_chat_network::BlockedList> {
        Some(self)
    }

    fn own_photos(&self) -> Option<&dyn crm_chat_network::OwnPhotos> {
        Some(self)
    }

    fn run_forums(&self) -> Option<&dyn crm_chat_network::RunForums> {
        Some(self)
    }

    fn invites(&self) -> Option<&dyn crm_chat_network::InviteLinks> {
        Some(self)
    }

    fn mentions_inbox(&self) -> Option<&dyn crm_chat_network::MentionsInbox> {
        Some(self)
    }

    fn kept(&self) -> Option<&dyn crm_chat_network::KeptMessages> {
        Some(self)
    }

    fn person_notes(&self) -> Option<&dyn crm_chat_network::PersonNotes> {
        Some(self)
    }

    fn events(&self) -> Option<&dyn crm_chat_network::GroupEvents> {
        Some(self)
    }

    fn name_people(&self) -> Option<&dyn crm_chat_network::NamePeople> {
        Some(self)
    }

    fn reactors(&self) -> Option<&dyn crm_chat_network::WhoReacted> {
        Some(self)
    }

    fn bots(&self) -> Option<&dyn crm_chat_network::Bots> {
        Some(self)
    }

    fn gifs(&self) -> Option<&dyn crm_chat_network::Gifs> {
        Some(self)
    }

    fn sends_silently(&self) -> bool {
        true
    }

    fn mentions(&self) -> bool {
        true
    }

    fn formatting(&self) -> bool {
        true
    }

    fn any_reaction(&self) -> bool {
        true
    }

    async fn talk(&self, id: &str, chat_id: &str) -> Result<Talked> {
        Ok(Accounts::talk(self, id, chat_id).await?)
    }

    fn proves_talk(&self) -> bool {
        true
    }

    async fn news(&self, seen: u64, wait: std::time::Duration) -> Option<u64> {
        let _ = tokio::time::timeout(wait, self.news.past(seen)).await;
        Some(self.news.count())
    }

    fn has_news(&self) -> bool {
        true
    }

    /// Not of the chats this account set Discord not to tell of.
    async fn notifies_of(&self, id: &str, chat_id: &str) -> bool {
        self.told_of(id, chat_id).await
    }

    fn joining(&self) -> Option<&dyn Joining> {
        Some(self)
    }

    fn delete_chats(&self) -> Option<&dyn DeleteChats> {
        Some(self)
    }

    fn mark_unread(&self) -> Option<&dyn MarkUnread> {
        Some(self)
    }

    fn private_reading(&self) -> Option<&dyn PrivateReading> {
        Some(self)
    }

    fn people(&self) -> Option<&dyn People> {
        Some(self)
    }

    fn search(&self) -> Option<&dyn Search> {
        Some(self)
    }

    fn jump(&self) -> Option<&dyn Jump> {
        Some(self)
    }

    fn member_lists(&self) -> Option<&dyn GroupMembers> {
        Some(self)
    }

    fn photos_of(&self) -> Option<&dyn ProfilePhotos> {
        Some(self)
    }

    fn bio(&self) -> Option<&dyn OwnBio> {
        Some(self)
    }
}

/// Discord's own search (`search.rs`): every DM and group DM at once, or
/// one chat, server or channel of a server.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Search for Accounts {
    fn on_enter(&self) -> bool {
        true
    }

    async fn search_chats(&self, id: &str, query: &str) -> Result<Vec<FoundChat>> {
        Ok(chats_named(Accounts::chat_previews(self, id).await?, query))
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

/// "Close DM" and leaving a group DM: for this account only.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl DeleteChats for Accounts {
    async fn delete_chat(&self, id: &str, chat_id: &str, revoke: bool) -> Result<()> {
        Ok(Accounts::delete_chat(self, id, chat_id, revoke).await?)
    }

    fn forgets_history(&self) -> bool {
        false
    }
}

/// "Mark Unread" on a chat's newest message.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl MarkUnread for Accounts {
    async fn set_chat_read(&self, id: &str, chat_id: &str, read: bool) -> Result<()> {
        Ok(Accounts::set_chat_read(self, id, chat_id, read).await?)
    }
}

/// Nobody sees what one reads on Discord: an ack goes to the account's own
/// devices alone.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl PrivateReading for Accounts {
    async fn read_privately(&self, id: &str, chat_id: &str, message_ids: &[String]) -> Result<()> {
        Ok(Accounts::read_privately(self, id, chat_id, message_ids).await?)
    }

    fn syncs(&self) -> bool {
        true
    }
}

/// Friends: the people of the DMs and relationships, their profiles,
/// friend requests and blocks, each only on the person's tap.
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

    async fn people_asking(&self, id: &str) -> Result<Vec<Person>> {
        Ok(Accounts::people_asking(self, id).await?)
    }

    async fn person_chat(&self, id: &str, user: &str) -> Result<ChatPreview> {
        Ok(Accounts::person_chat(self, id, user).await?)
    }
}

/// The account's own "About Me".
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

/// A group DM's people. A server's members are not given to a client
/// that is no bot.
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

/// The picture someone has now; group DMs' icons are their chat photos.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl ProfilePhotos for Accounts {
    async fn profile_photos(&self, id: &str, user: &str, from: Option<&str>) -> Result<PhotoPage> {
        if from.is_some() {
            return Ok(PhotoPage::default());
        }
        Ok(Accounts::profile_photos(self, id, user).await?)
    }

    async fn chat_photos(&self, id: &str, chat_id: &str, from: Option<&str>) -> Result<PhotoPage> {
        if from.is_some() {
            return Ok(PhotoPage::default());
        }
        Ok(Accounts::chat_photos(self, id, chat_id).await?)
    }
}

/// Group DMs: members are user ids, and only the account's friends can be
/// added. Discord has no deleting a group DM;
/// [`delete_group`](GroupAdmin::delete_group) removes every other member
/// and leaves, which ends it.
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
impl Edits for Accounts {
    /// The words of a message with files are its text.
    fn captions(&self) -> bool {
        true
    }

    async fn edit_message(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        text: &str,
    ) -> Result<Message> {
        Ok(Accounts::edit_message(self, id, chat_id, message, text).await?)
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Polls for Accounts {
    fn quizzes(&self) -> bool {
        false
    }

    fn counts_answers(&self) -> bool {
        true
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

    async fn stop_poll(&self, id: &str, chat_id: &str, message: &str) -> Result<()> {
        Ok(Accounts::stop_poll(self, id, chat_id, message).await?)
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Deletes for Accounts {
    /// Always for everyone: Discord deletes a message for all or not at
    /// all, so `revoke` changes nothing.
    async fn delete_messages(
        &self,
        id: &str,
        chat_id: &str,
        message_ids: &[String],
        _revoke: bool,
    ) -> Result<()> {
        Ok(Accounts::delete_messages(self, id, chat_id, message_ids).await?)
    }
}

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

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Typing for Accounts {
    async fn chat_action(&self, id: &str, chat_id: &str, action: Activity) -> Result<()> {
        Ok(Accounts::chat_action(self, id, chat_id, action).await?)
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl MessagePins for Accounts {
    async fn pinned_message(&self, id: &str, chat_id: &str) -> Result<Option<Message>> {
        Ok(Accounts::pinned_message(self, id, chat_id).await?)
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
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Forums for Accounts {
    async fn forum_topics(&self, id: &str, chat_id: &str, next: Option<&str>) -> Result<TopicPage> {
        Ok(Accounts::forum_topics(self, id, chat_id, next).await?)
    }

    async fn forum_topic(&self, id: &str, chat_id: &str, topic_id: i32) -> Result<ForumTopic> {
        Ok(Accounts::forum_topic(self, id, chat_id, topic_id).await?)
    }

    async fn create_forum(&self, id: &str, title: &str) -> Result<String> {
        self.new_forum(id, title, None).await
    }

    async fn make_forum(&self, _id: &str, _chat_id: &str) -> Result<()> {
        Err(Error::new("A Discord group cannot become a server"))
    }

    async fn create_topic(&self, id: &str, chat_id: &str, name: &str) -> Result<TopicInfo> {
        let topic = crm_chat_core::NewTopic {
            name: name.to_owned(),
            ..Default::default()
        };
        self.new_topic(id, chat_id, &topic).await
    }

    /// A channel has a name and no picture.
    async fn edit_topic(
        &self,
        id: &str,
        chat_id: &str,
        topic_id: i32,
        name: &str,
        icon: Option<&str>,
    ) -> Result<()> {
        if icon.is_some_and(|icon| !icon.is_empty()) {
            return Err(Error::unsupported("manageTopics"));
        }
        self.rename_topic(id, chat_id, topic_id, name).await
    }

    fn starts_threads(&self) -> bool {
        true
    }

    async fn start_thread(
        &self,
        id: &str,
        chat_id: &str,
        thread: &crm_chat_core::NewThread,
    ) -> Result<ForumTopic> {
        self.thread_started(id, chat_id, thread).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn accounts() -> (Accounts, std::path::PathBuf) {
        let root = std::env::temp_dir().join(format!(
            "crm-chat-discord-network-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default()
        ));
        (Accounts::new(&root), root)
    }

    #[test]
    fn what_discord_has() {
        let (accounts, _) = accounts();
        let network: &dyn Network = &accounts;
        assert_eq!(network.network(), crm_chat_core::Network::Discord);
        assert_eq!(
            network.login_kinds(),
            [LoginKind::Qr, LoginKind::Window, LoginKind::Keys]
        );
        assert_eq!(
            network.login_page().map(|page| page.url),
            Some("https://discord.com/login".to_owned())
        );
        let capabilities = network.capabilities();
        // The page's row for Discord (`web/src/networks.ts`).
        assert_eq!(
            capabilities.page_features(),
            [
                "polls",
                "albums",
                "stickers",
                "silent",
                "mute",
                "markUnread",
                "privateReading",
                "privateReadingSync",
                "photos",
                "files",
                "voice",
                "ghost",
                "presence",
                "search",
                "wholeSearch",
                "searchOnEnter",
                "requests",
                "talk",
                "deleteChat",
                "groupAdmin",
                "people",
                "profilePhotos",
                "ownPhotos",
                "ownBio",
                "invites",
                "groupMembers",
                "writeRules",
                "moderation",
                "groupRules",
                "members",
                "editChat",
                "inviteLinks",
                "suggestMentions",
                "whoReacted",
                "anyReaction",
                "gifs",
                "saveGifs",
                "muteFor",
                "noticeLevels",
                "emojiPacks",
                "ownStatus",
                "startThreads",
                "mentionsInbox",
                "keepMessages",
                "personNotes",
                "groupEvents",
                "makeEvents",
                "ownNames",
                "devices",
                "ownDetails",
                "blockedList",
                "bots",
                "runCommands",
                "slowMode",
                "limitMembers",
                "adminLog",
                "manyLinks",
                "topicRules",
                "runForums",
            ]
        );
        for name in [
            "edit",
            "delete",
            "albums",
            "typing",
            "pinMessages",
            "forums",
            "loginQr",
            "loginWindow",
            "groups",
            "forward",
            "presence",
            "customEmoji",
            "serviceLines",
            "talk",
            "jump",
        ] {
            assert!(capabilities.has(name), "{name}");
        }
        for name in [
            "push",
            "readReceipts",
            "listened",
            "largeFiles",
            "adminRights",
            "memberTags",
        ] {
            assert!(!capabilities.has(name), "{name}");
        }
    }

    #[tokio::test]
    async fn login_is_a_qr_code_or_discords_page() {
        let (accounts, root) = accounts();
        let network: &dyn Network = &accounts;
        assert_eq!(
            network.begin_login("a", LoginMethod::Window).await,
            Ok(AuthStep::Window { id: "a".to_owned() })
        );
        // A window that has not logged in yet is no account.
        let waiting = WindowLogin {
            url: "https://discord.com/login".to_owned(),
            cookies: Vec::new(),
            identity: crm_chat_network::BrowserIdentity {
                user_agent: "UA".to_owned(),
                client_hints: Vec::new(),
                accept_language: String::new(),
                time_zone: String::new(),
            },
            stored: Default::default(),
            late: false,
        };
        assert_eq!(network.finish_window("a", waiting).await, Ok(None));
        let phone = LoginMethod::Phone {
            phone: "+31600000000".to_owned(),
        };
        assert!(network.begin_login("a", phone).await.is_err());
        assert!(network.begin_login("../a", LoginMethod::Qr).await.is_err());
        let code = LoginInput::Code {
            code: "1".to_owned(),
        };
        assert!(network.submit("a", code).await.is_err());
        // No login under way, no account.
        assert!(network.poll("a").await.is_err());
        assert!(!root.exists(), "nothing is kept before a login is done");
    }

    #[tokio::test]
    async fn an_unknown_account_is_not_logged_in() {
        let (accounts, root) = accounts();
        let network: &dyn Network = &accounts;
        assert_eq!(network.restore().await, Ok(Vec::new()));
        let not_in = Error::new("Discord account is not logged in");
        assert_eq!(network.chat_previews("a").await, Err(not_in.clone()));
        assert_eq!(
            network
                .edits()
                .expect("edits")
                .edit_message("a", "a:1", "2", "new")
                .await
                .map(|_| ()),
            Err(not_in)
        );
        assert_eq!(network.set_push_address("a", None).await, Ok(()));
        assert!(network.pushed("a", "{}").await.expect("nothing").is_empty());
        assert!(!root.exists());
    }

    #[tokio::test]
    async fn one_account_of_a_directory_is_the_one_opened() {
        let root =
            std::env::temp_dir().join(format!("crm-chat-discord-single-{}", std::process::id()));
        let _ = tokio::fs::remove_dir_all(&root).await;
        for (id, name) in [("account1", "One"), ("account2", "Two")] {
            let session = crate::Session::new(
                "not-a-token".into(),
                "1".into(),
                name.into(),
                Some(name.into()),
                None,
                1,
            );
            crate::SessionStore::new(root.join(id))
                .save(&session)
                .await
                .expect("session saved");
            // Discord refused it before: it is listed and never tried.
            tokio::fs::write(root.join(id).join("logged-out"), b"")
                .await
                .expect("marked");
        }
        let accounts = Accounts::single(root.join("account2"));
        let listed = Network::restore(&accounts).await.expect("restored");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, "account2");
        assert_eq!(listed[0].title, "Two");
        assert_eq!(
            Network::connection(&accounts, "account2").await,
            Ok(Connection::LoggedOut)
        );
        Network::close(&accounts).await;
        assert!(Network::connection(&accounts, "account2").await.is_err());
        let _ = tokio::fs::remove_dir_all(&root).await;
    }
}
