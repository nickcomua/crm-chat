//! Instagram behind the network contract (`crm-chat-network`,
//! `docs/plans/network-contract.md`): [`Accounts`] as a
//! [`crm_chat_network::Network`], each method the inherent one of the same
//! name (which the desktop shell's `instagram_link_media` and login window
//! still call).
//!
//! - Login is the window kind: `begin_login(Window)` answers
//!   `AuthStep::Window`, the shell opens [`login_page`](Network::login_page)
//!   and hands what the window holds to
//!   [`finish_window`](Network::finish_window) until Instagram has let the
//!   person in (the checks of `desktop/src/instagram_login.rs`).
//! - Push: the address is registered with Instagram (`push.rs`), and a
//!   message's push carries its text, so [`pushed`](Network::pushed) shows
//!   it from the push and the chat list as last kept, without connecting.
//!   Its group is keyed as [`notices`](Network::notices) keys the chat's
//!   (`notices::group_of` of the page's chat id), with the message's date as
//!   the notice's id, so the catch-up after the wake replaces it rather than
//!   adding a second.
//! - Read receipts both ways: `mark_read` tells Instagram the chat is seen,
//!   and the other side's seen mark comes as the chat's `read_outbox` (`@`
//!   and Unix seconds: Instagram's message ids are not numbers).
//! - Group chats, made, named and left, their people and admins changed
//!   (`network/groups.rs`; Instagram deletes none, and changes a group's
//!   picture by a call of the phone app's only);
//!   voice messages are sendable; a message's link can be
//!   downloaded ([`LinkDownloads`]).
//! - Chat actions as the web inbox's menus do them: "Delete chat" hides
//!   the chat for this account alone, mute, pin, mark unread, edit (15
//!   minutes) and unsend, and the message requests. No drafts or Archive.
//! - In a chat (`network/chats.rs`): up to three pinned messages, forwards,
//!   people named in groups, and typing both ways, over two gateway sockets
//!   beside the one for changes (`typing.rs`). Stickers of Instagram's own
//!   panel; its GIF search is not known.

use std::path::PathBuf;

use crm_chat_core::{
    Account, AuthStep, Chat, ChatPreview, Connection, FoundChat, FoundMessage, LinkMedia,
    LiveEvent, MediaKind, MemberPage, Message, MessageActions, NoticeGroup, Person, PersonAction,
    PhotoPage, PostPage, PushAddress, SendOptions, Sender, Story, StoryAuthor, Talked, Upload,
};
use crm_chat_network::paste::{self, Wanted};
use crm_chat_network::{
    chats_named, notices, DeleteChats, Deletes, EditChat, Edits, Error, Forwards, Gifs, GroupAdmin,
    GroupMembers, LinkDownloads, LinkSlot, LoginInput, LoginKind, LoginMethod, LoginPage,
    MarkUnread, Members, MessagePins, Moderation, Mute, NamePeople, Network, OnlineStatus, People,
    PinChats, Posts, ProfilePhotos, Requests, Result, Search, Stickers, Stories, Translate, Typing,
    WindowLogin,
};

mod chats;
mod groups;
mod settings;
mod stickers;
mod themes;

use crate::page::{valid_id, Accounts, LinkTarget};
use crate::{BrowserIdentity, Cookie, CookieJar, REQUIRED_COOKIES};

/// Instagram's login page, where the login window opens.
pub const LOGIN_PAGE: &str = "https://www.instagram.com/accounts/login/";

/// Where the login window may go: Instagram's pages, and the frames its
/// login puts its own checks in.
const LOGIN_SITES: [&str; 2] = ["instagram.com", "fbsbx.com"];

/// The paths of a login still under way: Instagram may set the session's
/// cookies before it asks for a code or who the person is, and they are
/// good only once the person is through.
const LOGIN_STEPS: [&str; 11] = [
    "/accounts/login",
    "/accounts/two_factor",
    "/accounts/password",
    "/accounts/recovery",
    "/accounts/emailsignup",
    "/accounts/suspended",
    "/accounts/disabled",
    "/auth_platform",
    "/challenge",
    "/consent",
    "/two_step_verification",
];

/// Whether the login window has left the login: an https page of
/// Instagram's own site, not one of its login steps.
fn past_login(url: &str) -> bool {
    let Ok(url) = url::Url::parse(url) else {
        return false;
    };
    url.scheme() == "https"
        && matches!(url.host_str(), Some("www.instagram.com" | "instagram.com"))
        && !LOGIN_STEPS.iter().any(|step| url.path().starts_with(step))
}

/// The window's cookies as the session keeps them: a domain cookie with its
/// leading dot.
fn jar(cookies: Vec<crm_chat_network::WindowCookie>) -> CookieJar {
    CookieJar::new(
        cookies
            .into_iter()
            .map(|cookie| Cookie {
                domain: match cookie.domain.as_str() {
                    "" | "instagram.com" => ".instagram.com".to_owned(),
                    _ => cookie.domain,
                },
                name: cookie.name,
                value: cookie.value,
                path: if cookie.path.is_empty() {
                    "/".to_owned()
                } else {
                    cookie.path
                },
                expires: cookie.expires,
                secure: cookie.secure,
                http_only: cookie.http_only,
            })
            .collect(),
    )
}

fn identity(identity: crm_chat_network::BrowserIdentity) -> BrowserIdentity {
    BrowserIdentity {
        user_agent: identity.user_agent,
        client_hints: identity.client_hints,
        accept_language: if identity.accept_language.is_empty() {
            BrowserIdentity::default().accept_language
        } else {
            identity.accept_language
        },
    }
}

/// What a pasted session has to hold.
pub fn pasted() -> Wanted {
    Wanted {
        name: "Instagram",
        page: "https://www.instagram.com/".to_owned(),
        site: "instagram.com".to_owned(),
        needed: REQUIRED_COOKIES,
        also: &["datr", "mid", "ig_did", "rur", "ig_nrcb", "ps_l", "ps_n"],
        host_only: &[],
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Network for Accounts {
    fn network(&self) -> crm_chat_core::Network {
        crm_chat_core::Network::Instagram
    }

    fn any_reaction(&self) -> bool {
        true
    }

    fn tells_service(&self) -> bool {
        true
    }

    fn mentions(&self) -> bool {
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
        &[LoginKind::Window, LoginKind::Keys]
    }

    async fn begin_login(&self, id: &str, method: LoginMethod) -> Result<AuthStep> {
        valid_id(id)?;
        match method {
            LoginMethod::Window => Ok(AuthStep::Window { id: id.to_owned() }),
            LoginMethod::Keys { keys } => {
                let wanted = pasted();
                self.finish_window(id, wanted.login(&keys)?)
                    .await?
                    .ok_or_else(|| paste::refused(wanted.name))
            }
            LoginMethod::Qr | LoginMethod::Phone { .. } => Err(Error::new(
                "Instagram logs in on its own page, or with a pasted session",
            )),
        }
    }

    async fn submit(&self, _id: &str, _input: LoginInput) -> Result<AuthStep> {
        Err(Error::new("Instagram asks for codes on its own page"))
    }

    async fn poll(&self, id: &str) -> Result<AuthStep> {
        Ok(Accounts::poll(self, id)
            .await?
            .unwrap_or_else(|| AuthStep::Window { id: id.to_owned() }))
    }

    fn login_page(&self) -> Option<LoginPage> {
        Some(LoginPage {
            url: LOGIN_PAGE.to_owned(),
            cookie_sites: LOGIN_SITES.iter().map(|site| (*site).to_owned()).collect(),
            storage: Vec::new(),
        })
    }

    async fn finish_window(&self, id: &str, login: WindowLogin) -> Result<Option<AuthStep>> {
        if !past_login(&login.url) {
            return Ok(None);
        }
        let cookies = jar(login.cookies);
        let has = |name: &str| cookies.get(name).is_some_and(|value| !value.is_empty());
        if !REQUIRED_COOKIES.iter().all(|name| has(name)) {
            return Ok(None);
        }
        Ok(Accounts::finish_login(self, id, cookies, identity(login.identity)).await?)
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

    async fn more_chats(&self, id: &str, all: bool) -> Result<()> {
        Ok(Accounts::more_chats(self, id, all).await?)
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

    /// Instagram has neither silent nor scheduled sends: `options` is not
    /// read.
    async fn send_message(
        &self,
        id: &str,
        chat_id: &str,
        text: &str,
        reply_to: Option<&str>,
        _options: &SendOptions,
    ) -> Result<Message> {
        Ok(Accounts::send_message(self, id, chat_id, text, reply_to).await?)
    }

    fn ghosts(&self) -> Option<&crm_chat_network::Ghosts> {
        Some(&self.ghosts)
    }

    async fn mark_read(&self, id: &str, chat_id: &str, message_ids: &[String]) -> Result<()> {
        Ok(Accounts::mark_read(self, id, chat_id, message_ids).await?)
    }

    async fn message_actions(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
    ) -> Result<MessageActions> {
        Ok(Accounts::message_actions(self, id, chat_id, message_id).await?)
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

    /// Instagram keeps no drafts on the web: nothing is kept.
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

    fn upload_limit(&self) -> Option<u64> {
        Some(crate::page::MAX_UPLOAD_BYTES)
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

    /// A GIF from the phone is an MP4, which Instagram shows as a video.
    fn arrives_as(&self, kind: MediaKind) -> MediaKind {
        match kind {
            MediaKind::Animation => MediaKind::Video,
            kind => kind,
        }
    }

    /// Instagram encodes pictures and videos anew, and packs a voice message
    /// into an Ogg file of its own, with the same sound (seen 2026-12-22).
    fn keeps_bytes(&self, kind: MediaKind) -> bool {
        !matches!(
            kind,
            MediaKind::Photo | MediaKind::Video | MediaKind::Animation | MediaKind::Voice
        )
    }

    /// Instagram's web client sends a GIF as a file, not as a picture.
    fn sticker_picture(&self) -> crm_chat_core::StickerSpec {
        crm_chat_core::StickerSpec::STILL_PICTURE
    }

    async fn set_push_address(&self, id: &str, address: Option<PushAddress>) -> Result<()> {
        Ok(Accounts::set_push_address(self, id, address).await?)
    }

    /// The push's message, from the push and the chat list as last kept:
    /// nothing for a push that is not a message, or is in a chat not known
    /// yet or muted. Keyed as [`notices`](Network::notices) keys the chat.
    async fn pushed(&self, id: &str, payload: &str) -> Result<Vec<NoticeGroup>> {
        valid_id(id)?;
        Ok(Accounts::pushed(self, id, payload)
            .await
            .map(|mut group| {
                group.group = notices::group_of(&group.chat_id);
                group
            })
            .into_iter()
            .collect())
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

    fn pushes(&self) -> bool {
        true
    }

    fn push_content(&self) -> bool {
        true
    }

    fn read_receipts(&self) -> bool {
        true
    }

    fn groups(&self) -> bool {
        true
    }

    /// Cuts the account's live session from this side without a word to
    /// the page: the account waits for the network and connects again by
    /// itself, as after any other drop.
    #[cfg(feature = "testing")]
    async fn drop_connections(&self, id: &str) -> Result<()> {
        Ok(Accounts::drop_connections(self, id).await?)
    }

    #[cfg(feature = "testing")]
    async fn lose_network(&self, id: &str, lost: bool) -> Result<()> {
        Ok(Accounts::lose_network(self, id, lost).await?)
    }

    fn search(&self) -> Option<&dyn Search> {
        Some(self)
    }

    fn group_admin(&self) -> Option<&dyn GroupAdmin> {
        Some(self)
    }

    fn link_downloads(&self) -> Option<&dyn LinkDownloads> {
        Some(self)
    }

    fn delete_chats(&self) -> Option<&dyn DeleteChats> {
        Some(self)
    }

    fn mute(&self) -> Option<&dyn Mute> {
        Some(self)
    }

    fn stickers(&self) -> Option<&dyn Stickers> {
        Some(self)
    }

    fn gifs(&self) -> Option<&dyn Gifs> {
        Some(self)
    }

    fn members_of(&self) -> Option<&dyn Members> {
        Some(self)
    }

    fn edit_chat(&self) -> Option<&dyn EditChat> {
        Some(self)
    }

    fn moderation(&self) -> Option<&dyn Moderation> {
        Some(self)
    }

    fn translation(&self) -> Option<&dyn Translate> {
        Some(self)
    }

    fn chat_looks(&self) -> Option<&dyn crm_chat_network::ChatThemes> {
        Some(self)
    }

    fn online_status(&self) -> Option<&dyn OnlineStatus> {
        Some(self)
    }

    fn privacy_rules(&self) -> Option<&dyn crm_chat_network::Privacy> {
        Some(self)
    }

    fn typing(&self) -> Option<&dyn Typing> {
        Some(self)
    }

    fn name_people(&self) -> Option<&dyn NamePeople> {
        Some(self)
    }

    fn forwards(&self) -> Option<&dyn Forwards> {
        Some(self)
    }

    fn message_pins(&self) -> Option<&dyn MessagePins> {
        Some(self)
    }

    fn pin_chats(&self) -> Option<&dyn PinChats> {
        Some(self)
    }

    fn mark_unread(&self) -> Option<&dyn MarkUnread> {
        Some(self)
    }

    fn edits(&self) -> Option<&dyn Edits> {
        Some(self)
    }

    fn deletes(&self) -> Option<&dyn Deletes> {
        Some(self)
    }

    fn requests(&self) -> Option<&dyn Requests> {
        Some(self)
    }

    fn people(&self) -> Option<&dyn People> {
        Some(self)
    }

    fn member_lists(&self) -> Option<&dyn GroupMembers> {
        Some(self)
    }

    fn photos_of(&self) -> Option<&dyn ProfilePhotos> {
        Some(self)
    }

    fn story_feed(&self) -> Option<&dyn Stories> {
        Some(self)
    }

    fn posts_of(&self) -> Option<&dyn Posts> {
        Some(self)
    }
}

/// Members are named by their messaging (interop) id. Instagram has no
/// deleting a group, only leaving it (and hiding the thread), so
/// [`deletes_groups`](GroupAdmin::deletes_groups) is false.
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

    async fn delete_group(&self, _: &str, _: &str) -> Result<()> {
        Err(Error::unsupported("deleteGroup"))
    }

    fn deletes_groups(&self) -> bool {
        false
    }

    async fn add_to_group(&self, id: &str, chat_id: &str, user: &str) -> Result<()> {
        Ok(Accounts::add_to_group(self, id, chat_id, user).await?)
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl LinkDownloads for Accounts {
    async fn link_target(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
    ) -> Result<Box<dyn LinkSlot>> {
        Ok(Box::new(
            Accounts::link_target(self, id, chat_id, message_id).await?,
        ))
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl LinkSlot for LinkTarget {
    fn file(&self, index: usize) -> Result<(i32, PathBuf)> {
        Ok(LinkTarget::file(self, index)?)
    }

    fn staging(&self) -> PathBuf {
        LinkTarget::staging(self)
    }

    fn progress(&self, file_id: i32, done: i64, total: i64, complete: bool) {
        LinkTarget::progress(self, file_id, done, total, complete);
    }

    async fn kept(&self, url: &str) -> Result<Option<Message>> {
        Ok(LinkTarget::kept(self, url)?)
    }

    async fn keep(&self, media: LinkMedia) -> Result<Message> {
        Ok(LinkTarget::keep(self, media)?)
    }
}

/// "Delete chat" hides the chat from this account's lists; the others keep
/// it (`revoke` is refused).
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl DeleteChats for Accounts {
    async fn delete_chat(&self, id: &str, chat_id: &str, revoke: bool) -> Result<()> {
        Ok(Accounts::delete_chat(self, id, chat_id, revoke).await?)
    }
}

/// In the messages this device was given: a client of this kind has no
/// search of Instagram's to ask that it is known to answer.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Search for Accounts {
    fn whole(&self) -> bool {
        false
    }

    async fn search_chats(&self, id: &str, query: &str) -> Result<Vec<FoundChat>> {
        Ok(chats_named(Accounts::chat_previews(self, id).await?, query))
    }

    async fn search_messages(&self, id: &str, query: &str) -> Result<Vec<FoundMessage>> {
        self.search_texts(id, None, query, None).await
    }

    async fn search_chat_messages(
        &self,
        id: &str,
        chat_id: &str,
        query: &str,
    ) -> Result<Vec<Message>> {
        self.search_chat_from(id, chat_id, query, None).await
    }

    async fn search_chat_from(
        &self,
        id: &str,
        chat_id: &str,
        query: &str,
        sender: Option<&str>,
    ) -> Result<Vec<Message>> {
        let found = self.search_texts(id, Some(chat_id), query, sender).await?;
        Ok(found.into_iter().map(|found| found.message).collect())
    }

    async fn chat_members(&self, id: &str, chat_id: &str, query: &str) -> Result<Vec<Sender>> {
        self.writers(id, chat_id, query).await
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Mute for Accounts {
    async fn set_muted(&self, id: &str, chat_id: &str, muted: bool) -> Result<()> {
        Ok(Accounts::set_muted(self, id, chat_id, muted).await?)
    }
}

/// Instagram has no Archive: a chat is pinned in the one list.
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
impl MarkUnread for Accounts {
    async fn set_chat_read(&self, id: &str, chat_id: &str, read: bool) -> Result<()> {
        Ok(Accounts::set_chat_read(self, id, chat_id, read).await?)
    }
}

/// The account's own texts, in their first 15 minutes.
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
}

/// Unsending: a message goes for everyone (`revoke`), never for this
/// account alone.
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

/// The requests folder; turning one down deletes it, and its sender is not
/// told.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Requests for Accounts {
    async fn message_requests(&self, id: &str) -> Result<Vec<ChatPreview>> {
        Ok(Accounts::message_requests(self, id).await?)
    }

    async fn answer_request(&self, id: &str, chat_id: &str, accept: bool) -> Result<()> {
        Ok(Accounts::answer_request(self, id, chat_id, accept).await?)
    }
}

/// Instagram's search box, profile cards and follows. Who asked to follow
/// this account comes from the activity feed's follow requests; there is
/// no list of whom it asked, and none known of whom it blocked.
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

    /// Instagram's follows take no note.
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

/// As the inbox lists a group; who its admins are is asked once.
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

/// Only the current photo: Instagram keeps no others.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl ProfilePhotos for Accounts {
    async fn profile_photos(&self, id: &str, user: &str, from: Option<&str>) -> Result<PhotoPage> {
        Ok(Accounts::profile_photos(self, id, user, from).await?)
    }

    /// A group's own photo.
    async fn chat_photos(&self, id: &str, chat_id: &str, from: Option<&str>) -> Result<PhotoPage> {
        Ok(Accounts::chat_photos(self, id, chat_id, from).await?)
    }
}

/// Seen unseen: the viewer's seen calls are never sent. An answer or a
/// reaction is a DM to the author (`IGDirectStoryShareReplyMutation`).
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
        if text.trim().is_empty() {
            return Err(Error::new("an answer needs words"));
        }
        Ok(Accounts::answer_story(self, id, user, story, Some(text), None).await?)
    }

    /// The emoji goes to the author's DMs, as the viewer's quick
    /// reactions do; Instagram cannot take one back.
    async fn react_to_story(&self, id: &str, user: &str, story: &str, emoji: &str) -> Result<()> {
        if emoji.is_empty() {
            return Err(Error::new("Instagram cannot take a story reaction back"));
        }
        Accounts::answer_story(self, id, user, story, None, Some(emoji)).await?;
        Ok(())
    }

    fn undoes_reactions(&self) -> bool {
        false
    }

    /// Its realtime says nothing of them: the tray shows them once asked.
    fn tells_of_stories(&self) -> bool {
        false
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Posts for Accounts {
    async fn posts(&self, id: &str, user: &str, from: Option<&str>) -> Result<PostPage> {
        Ok(Accounts::posts(self, id, user, from).await?)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use crm_chat_network::WindowCookie;

    use super::*;

    fn accounts() -> (Accounts, PathBuf) {
        let root =
            std::env::temp_dir().join(format!("crm-chat-ig-network-{}", uuid::Uuid::new_v4()));
        (Accounts::new(&root), root)
    }

    fn cookie(name: &str, domain: &str) -> WindowCookie {
        WindowCookie {
            name: name.to_owned(),
            value: "1".to_owned(),
            domain: domain.to_owned(),
            path: "/".to_owned(),
            expires: None,
            secure: true,
            http_only: true,
        }
    }

    fn window(url: &str, cookies: Vec<WindowCookie>) -> WindowLogin {
        WindowLogin {
            url: url.to_owned(),
            cookies,
            identity: crm_chat_network::BrowserIdentity {
                user_agent: "Mozilla/5.0".to_owned(),
                client_hints: Vec::new(),
                accept_language: String::new(),
                time_zone: String::new(),
            },
            stored: BTreeMap::new(),
            late: false,
        }
    }

    #[test]
    fn what_instagram_has() {
        let (accounts, _) = accounts();
        let network: &dyn Network = &accounts;
        assert_eq!(network.network(), crm_chat_core::Network::Instagram);
        assert_eq!(network.login_kinds(), [LoginKind::Window, LoginKind::Keys]);
        let capabilities = network.capabilities();
        // The page's row for Instagram (`web/src/networks.ts`).
        assert_eq!(
            capabilities.page_features(),
            [
                "stickers",
                "pinChats",
                "mute",
                "markUnread",
                "photos",
                "files",
                "pictureFiles",
                "voice",
                "ghost",
                "presence",
                "search",
                "requests",
                "talk",
                "deleteChat",
                "groupAdmin",
                "people",
                "profilePhotos",
                "groupMembers",
                "moderation",
                "members",
                "editChat",
                "stories",
                "posts",
                "suggestMentions",
                "anyReaction",
                "gifs",
                "ownNote",
                "privacy",
                "chatThemes",
                "manyPins"
            ]
        );
        for name in [
            "loginWindow",
            "push",
            "pushContent",
            "readReceipts",
            "groups",
            "linkMedia",
            "edit",
            "delete",
            "serviceLines",
            "talk",
            "pinMessages",
            "blocking",
            "forward",
            "mentions",
            "typing",
            "translate",
        ] {
            assert!(capabilities.has(name), "{name}");
        }
        for name in [
            "recordingStatus",
            "silent",
            "readPush",
            "wholeSearch",
            "stickerPacks",
            "saveGifs",
            "groupRules",
            "invites",
            "privacyNames",
        ] {
            assert!(!capabilities.has(name), "{name}");
        }
        let page = network.login_page().expect("a login window");
        assert_eq!(page.url, LOGIN_PAGE);
        assert_eq!(page.cookie_sites, ["instagram.com", "fbsbx.com"]);
    }

    #[tokio::test]
    async fn login_is_the_window_until_instagram_lets_the_person_in() {
        let (accounts, root) = accounts();
        let network: &dyn Network = &accounts;
        let window_step = AuthStep::Window { id: "a".to_owned() };
        assert_eq!(
            network.begin_login("a", LoginMethod::Window).await,
            Ok(window_step.clone())
        );
        assert!(network.begin_login("a", LoginMethod::Qr).await.is_err());
        assert!(network
            .begin_login("../a", LoginMethod::Window)
            .await
            .is_err());
        let code = LoginInput::Code {
            code: "1".to_owned(),
        };
        assert!(network.submit("a", code).await.is_err());
        assert_eq!(network.poll("a").await, Ok(window_step));
        let full = || {
            vec![
                cookie("sessionid", ".instagram.com"),
                cookie("csrftoken", "instagram.com"),
                cookie("ds_user_id", ".instagram.com"),
            ]
        };
        // Still on a login step, off the site, or without the session's
        // cookies: not yet.
        for (url, cookies) in [
            (LOGIN_PAGE, full()),
            ("https://www.instagram.com/challenge/1/", full()),
            ("https://www.instagram.com/accounts/two_factor", full()),
            ("https://www.fbsbx.com/captcha/", full()),
            ("http://www.instagram.com/", full()),
            ("about:blank", full()),
            (
                "https://www.instagram.com/",
                vec![
                    cookie("sessionid", ".instagram.com"),
                    cookie("csrftoken", ".instagram.com"),
                ],
            ),
        ] {
            let said = network.finish_window("a", window(url, cookies)).await;
            assert_eq!(said, Ok(None), "{url}");
        }
        assert!(!root.exists(), "nothing is kept before the login is done");
    }

    #[test]
    fn the_window_cookies_become_the_sessions() {
        let jar = jar(vec![
            cookie("sessionid", "instagram.com"),
            cookie("csrftoken", ".instagram.com"),
            cookie("mid", "www.instagram.com"),
        ]);
        let domains: Vec<&str> = jar.cookies().iter().map(|c| c.domain.as_str()).collect();
        assert_eq!(
            domains,
            [".instagram.com", ".instagram.com", "www.instagram.com"]
        );
        assert!(past_login("https://www.instagram.com/"));
        assert!(past_login("https://www.instagram.com/accounts/onetap/"));
        assert!(past_login("https://instagram.com/direct/inbox/"));
        assert!(!past_login("https://notinstagram.com/"));
    }

    #[tokio::test]
    async fn a_push_is_keyed_as_the_catch_up_keys_its_chat() {
        let (accounts, root) = accounts();
        let dir = root.join("acc");
        let cookies = CookieJar::import(
            r#"{"sessionid":"s","csrftoken":"c","ds_user_id":"1001"}"#,
            ".instagram.com",
        )
        .unwrap();
        crate::Session::from_cookies(cookies, BrowserIdentity::default())
            .and_then(|session| session.save(&dir))
            .unwrap();
        let overview = serde_json::json!({
            "userId": "1001",
            "chats": [{
                "id": "900", "kind": "Dialog", "title": "Ann",
                "members": [{"id": "2002", "username": "ann", "name": "Ann"}],
                "text": "", "date": 1797687900, "unread": true, "muted": false,
                "pinned": false, "request": false, "read_outbox": 0, "legacy_id": ""
            }]
        });
        std::fs::write(
            dir.join("overview.json"),
            serde_json::to_vec(&overview).unwrap(),
        )
        .unwrap();
        let network: &dyn Network = &accounts;
        let push = r#"{"type":"direct_v2_text","time":1797687946,"message":"hello there","t":"ann","params":{"t_id":"1","s":"2002","u":"1001"}}"#;
        let groups = network.pushed("acc", push).await.expect("read");
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].chat_id, "acc:900");
        // The key and notice id `notices` gives the same chat and message.
        assert_eq!(groups[0].group, notices::group_of("acc:900"));
        assert_eq!(groups[0].notices[0].id, 1_797_687_946);
        let like = push.replace("direct_v2_text", "like");
        assert_eq!(network.pushed("acc", &like).await, Ok(Vec::new()));
        assert!(network.pushed("../x", push).await.is_err());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
