//! Messenger behind the network contract (`crm-chat-network`,
//! `docs/plans/network-contract.md`): [`Accounts`] as a
//! [`crm_chat_network::Network`], each method the inherent one of the same
//! name (which the desktop shell still calls until its dispatcher goes
//! through the trait).
//!
//! - Login is the window kind: `begin_login(Window)` answers
//!   `AuthStep::Window`, the shell opens [`login_page`](Network::login_page)
//!   and hands what the window holds to
//!   [`finish_window`](Network::finish_window) until Facebook has let the
//!   person in.
//! - Two kinds of dialog: the mailbox's plain ones and the end-to-end
//!   encrypted ones.
//! - Push: the address is registered with Meta (`push.rs`), but a push to a
//!   cookie session carries nothing readable, so [`pushed`](Network::pushed)
//!   is empty and the notifications come from
//!   [`notices`](Network::notices) once the woken account caught up (the
//!   trait's default, from the chat list).
//! - Capabilities: the encrypted backup ([`Backup`]). Voice messages are
//!   sendable.

use crm_chat_core::{
    Account, Activity, AuthStep, BackupCheck, BackupMethod, BackupState, ChatPreview, Connection,
    FoundChat, FoundMessage, LiveEvent, MediaKind, MemberPage, Message, MessageActions,
    NoticeGroup, Person, PersonAction, PhotoPage, PushAddress, SendOptions, Sender, Talked, Upload,
};
use crm_chat_network::paste::{self, Wanted};
use crm_chat_network::{
    chats_named, Archive, Backup, DeleteChats, Deletes, DialogKind, Edits, Error, GroupMembers,
    LoginInput, LoginKind, LoginMethod, LoginPage, MarkUnread, Mute, Network, People,
    ProfilePhotos, Requests, Result, Search, Typing, WindowLogin,
};

use crate::page::{valid_id, Accounts};
use crate::{BrowserIdentity, Cookie, CookieJar};

/// Facebook's login page, where the login window opens.
pub const LOGIN_PAGE: &str = "https://www.facebook.com/login/";

/// Where the login window may go: Facebook's pages, and the frames its
/// login puts its own checks in.
const LOGIN_SITES: [&str; 2] = ["facebook.com", "fbsbx.com"];

/// The paths of a login still under way: Facebook sets the session's cookies
/// before it asks for a code or to confirm who it is, and they are good only
/// once the person is through.
const LOGIN_STEPS: [&str; 6] = [
    "/login",
    "/checkpoint",
    "/two_step_verification",
    "/two_factor",
    "/recover",
    "/auth_platform",
];

/// Whether the login window has left the login: an https page of
/// Facebook's, not one of its login steps.
fn past_login(url: &str) -> bool {
    let Ok(url) = url::Url::parse(url) else {
        return false;
    };
    let facebook = url.host_str().is_some_and(|host| {
        LOGIN_SITES
            .iter()
            .any(|site| host == *site || host.ends_with(&format!(".{site}")))
    });
    facebook
        && url.scheme() == "https"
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
                    "" | "facebook.com" => ".facebook.com".to_owned(),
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
        name: "Facebook",
        page: "https://www.facebook.com/".to_owned(),
        site: "facebook.com".to_owned(),
        needed: &["c_user", "xs"],
        also: &["datr", "sb", "fr", "ps_l", "ps_n", "locale"],
        host_only: &[],
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Network for Accounts {
    fn network(&self) -> crm_chat_core::Network {
        crm_chat_core::Network::Messenger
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

    /// It shows nobody online here, but its server must know (typing).
    async fn set_in_use(&self, id: &str, in_use: bool) -> Result<()> {
        Ok(Accounts::set_in_use(self, id, in_use).await?)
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
                "Messenger logs in on Facebook's own page, or with a pasted session",
            )),
        }
    }

    async fn submit(&self, _id: &str, _input: LoginInput) -> Result<AuthStep> {
        Err(Error::new(
            "Messenger asks for codes on Facebook's own page",
        ))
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
        if cookies.get("c_user").is_none() || cookies.get("xs").is_none() {
            return Ok(None);
        }
        Ok(Accounts::finish_login(self, id, cookies, identity(login.identity)).await?)
    }

    async fn connection(&self, id: &str) -> Result<Connection> {
        Ok(Accounts::connection(self, id).await?)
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

    /// Messenger has neither silent nor scheduled sends: `options` is not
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

    async fn set_push_address(&self, id: &str, address: Option<PushAddress>) -> Result<()> {
        Ok(Accounts::set_push_address(self, id, address).await?)
    }

    /// Nothing: Meta's pushes to a cookie session carry no readable content
    /// (`push.rs`); the push wakes the account and
    /// [`notices`](Network::notices) answers once it caught up.
    async fn pushed(&self, _id: &str, _payload: &str) -> Result<Vec<NoticeGroup>> {
        Ok(Vec::new())
    }

    async fn talk(&self, id: &str, chat_id: &str) -> Result<Talked> {
        Ok(Accounts::talk(self, id, chat_id).await?)
    }

    fn proves_talk(&self) -> bool {
        true
    }

    fn tells_service(&self) -> bool {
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

    /// Read receipts go out and come in for the encrypted dialogs (the
    /// mailbox's are not sent).
    fn read_receipts(&self) -> bool {
        true
    }

    fn groups(&self) -> bool {
        true
    }

    fn dialog_kinds(&self) -> &'static [DialogKind] {
        &[DialogKind::Plain, DialogKind::Encrypted]
    }

    async fn network_changed(&self, id: &str) -> Result<()> {
        Ok(Accounts::network_changed(self, id).await?)
    }

    async fn try_again(&self, id: &str) -> Result<()> {
        Ok(Accounts::try_again(self, id).await?)
    }

    /// Closes the account's sockets from this side without a word to the
    /// page: the connection drops, and the account opens a new one by
    /// itself, as after any other drop.
    #[cfg(feature = "testing")]
    async fn drop_connections(&self, id: &str) -> Result<()> {
        let client = self
            .connected_client(id)
            .await
            .ok_or_else(|| Error::new("Messenger account is not connected"))?;
        client.drop_connections();
        Ok(())
    }

    fn backups(&self) -> Option<&dyn Backup> {
        Some(self)
    }

    fn search(&self) -> Option<&dyn Search> {
        Some(self)
    }

    fn delete_chats(&self) -> Option<&dyn DeleteChats> {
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

    fn typing(&self) -> Option<&dyn Typing> {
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
}

/// In the messages this device was given: a client of this kind has no
/// search of Messenger's to ask that it is known to answer.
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

/// Deletes for this account only: the other side keeps the chat.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl DeleteChats for Accounts {
    async fn delete_chat(&self, id: &str, chat_id: &str, revoke: bool) -> Result<()> {
        if revoke {
            return Err(Error::new(
                "Messenger deletes a chat for you only; the other side keeps theirs",
            ));
        }
        Ok(Accounts::delete_chat(self, id, chat_id).await?)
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
impl Mute for Accounts {
    async fn set_muted(&self, id: &str, chat_id: &str, muted: bool) -> Result<()> {
        Ok(Accounts::set_muted(self, id, chat_id, muted).await?)
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl MarkUnread for Accounts {
    async fn set_chat_read(&self, id: &str, chat_id: &str, read: bool) -> Result<()> {
        Ok(Accounts::set_chat_read(self, id, chat_id, read).await?)
    }
}

/// Typing only: Messenger has no other activity to tell.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Typing for Accounts {
    async fn chat_action(&self, id: &str, chat_id: &str, action: Activity) -> Result<()> {
        match action {
            Activity::Typing => Ok(Accounts::chat_action(self, id, chat_id, true).await?),
            Activity::Cancel => Ok(Accounts::chat_action(self, id, chat_id, false).await?),
            _ => Ok(()),
        }
    }
}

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

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Backup for Accounts {
    async fn backup(&self, id: &str, chat_id: &str) -> Result<BackupState> {
        Ok(Accounts::backup(self, id, chat_id).await?)
    }

    async fn backup_check(&self, id: &str) -> Result<BackupCheck> {
        Ok(Accounts::backup_check(self, id).await?)
    }

    async fn backup_restore(
        &self,
        id: &str,
        method: BackupMethod,
        secret: Option<String>,
    ) -> Result<()> {
        Ok(Accounts::backup_restore(self, id, method, secret).await?)
    }
}

/// Facebook's friends, as facebook.com's pages show them. The friend
/// buttons are pressed on the person's tap only.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl People for Accounts {
    fn blocks(&self) -> bool {
        false
    }

    async fn find_people(&self, id: &str, query: &str) -> Result<Vec<Person>> {
        Ok(Accounts::find_people(self, id, query).await?)
    }

    async fn person(&self, id: &str, user: &str) -> Result<Person> {
        Ok(Accounts::person(self, id, user).await?)
    }

    async fn person_of_chat(&self, id: &str, chat_id: &str) -> Result<Option<Person>> {
        Ok(Accounts::person_of_chat(self, id, chat_id).await?)
    }

    /// Facebook's friend requests take no note.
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

/// As the mailbox lists a group.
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

/// Only the current photo: the header names no others.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl ProfilePhotos for Accounts {
    async fn profile_photos(&self, id: &str, user: &str, from: Option<&str>) -> Result<PhotoPage> {
        Ok(Accounts::profile_photos(self, id, user, from).await?)
    }

    /// Messenger's groups have no photo pages here.
    async fn chat_photos(
        &self,
        id: &str,
        _chat_id: &str,
        _from: Option<&str>,
    ) -> Result<PhotoPage> {
        valid_id(id)?;
        Ok(PhotoPage::default())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use crm_chat_network::WindowCookie;

    use super::*;
    use crate::ReceiptPolicy;

    fn accounts() -> (Accounts, std::path::PathBuf) {
        let root = std::env::temp_dir().join(format!("crm-chat-network-{}", uuid::Uuid::new_v4()));
        (Accounts::new(&root, ReceiptPolicy::None), root)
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
    fn what_messenger_has() {
        let (accounts, _) = accounts();
        let network: &dyn Network = &accounts;
        assert_eq!(network.network(), crm_chat_core::Network::Messenger);
        assert_eq!(
            network.dialog_kinds(),
            [DialogKind::Plain, DialogKind::Encrypted]
        );
        assert_eq!(network.login_kinds(), [LoginKind::Window, LoginKind::Keys]);
        let capabilities = network.capabilities();
        // The page's row for Messenger (`web/src/networks.ts`).
        assert_eq!(
            capabilities.page_features(),
            [
                "archive",
                "mute",
                "markUnread",
                "photos",
                "files",
                "pictureFiles",
                "voice",
                "ghost",
                "search",
                "requests",
                "talk",
                "deleteChat",
                "people",
                "profilePhotos",
                "groupMembers",
                "anyReaction"
            ]
        );
        for name in [
            "backup",
            "loginWindow",
            "push",
            "readReceipts",
            "groups",
            "edit",
            "delete",
            "typing",
        ] {
            assert!(capabilities.has(name), "{name}");
        }
        for name in [
            "pushContent",
            "silent",
            "pinChats",
            "groupAdmin",
            "wholeSearch",
        ] {
            assert!(!capabilities.has(name), "{name}");
        }
        let page = network.login_page().expect("a login window");
        assert_eq!(page.url, LOGIN_PAGE);
        assert_eq!(page.cookie_sites, ["facebook.com", "fbsbx.com"]);
    }

    #[tokio::test]
    async fn login_is_the_window_until_facebook_lets_the_person_in() {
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
        // Still on a login step, or without the session's cookies: not yet.
        let full = || {
            vec![
                cookie("c_user", ".facebook.com"),
                cookie("xs", "facebook.com"),
            ]
        };
        for (url, cookies) in [
            (LOGIN_PAGE, full()),
            ("https://www.facebook.com/checkpoint/1/", full()),
            ("https://notfacebook.com/", full()),
            ("http://www.facebook.com/", full()),
            (
                "https://www.facebook.com/",
                vec![cookie("c_user", ".facebook.com")],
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
            cookie("c_user", "facebook.com"),
            cookie("xs", ".facebook.com"),
            cookie("m", "www.facebook.com"),
        ]);
        let domains: Vec<&str> = jar.cookies().iter().map(|c| c.domain.as_str()).collect();
        assert_eq!(
            domains,
            [".facebook.com", ".facebook.com", "www.facebook.com"]
        );
        assert!(past_login("https://www.facebook.com/messages/"));
        assert!(past_login("https://m.facebook.com/"));
        assert!(!past_login(
            "https://www.facebook.com/two_step_verification/two_factor/"
        ));
        assert!(!past_login("about:blank"));
    }
}
