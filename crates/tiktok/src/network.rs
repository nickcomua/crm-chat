//! TikTok behind the network contract (`crm-chat-network`,
//! `docs/plans/network-contract.md`): [`Accounts`] as a
//! [`crm_chat_network::Network`], each method the inherent one of the same
//! name.
//!
//! - Login is the window kind: `begin_login(Window)` answers
//!   `AuthStep::Window`, the shell opens [`login_page`](Network::login_page)
//!   (TikTok's own login, with its captcha and identity checks) and hands
//!   what the window holds to [`finish_window`](Network::finish_window)
//!   until the person is through and the page has stored the key it signs
//!   sent messages with (or the shell gave up waiting for it: `late`).
//! - One kind of dialog, plain: TikTok's direct messages are not end-to-end
//!   encrypted. Groups are read and written like dialogs.
//! - Sending: texts, replies, reactions, read marks both ways. Photos and
//!   files cannot be sent yet (`docs/plans/tiktok-dm.md`): [`sendable`]
//!   lists nothing and every upload is refused with the reason, so a media
//!   scenario fails for what it is rather than passing on a fake.
//! - Capabilities: deleting ([`Deletes`], for this account only: TikTok's
//!   web client has no delete for everyone) and sending a refused message
//!   again ([`Resend`]), and groups made, left and dissolved
//!   ([`GroupAdmin`]). No edits, forwards, typing, pins, mute or drafts.
//! - Push: none. TikTok has no push service an app outside its own can
//!   register with, so [`pushes`](Network::pushes) is false and
//!   [`set_push_address`](Network::set_push_address) keeps nothing;
//!   notifications come from the default [`notices`](Network::notices),
//!   made from the chat list.
//!
//! [`sendable`]: Network::sendable

use crm_chat_core::{
    Account, AuthStep, Chat, ChatPreview, Connection, FoundChat, FoundMessage, LiveEvent,
    MediaKind, MemberPage, Message, MessageActions, Person, PersonAction, PhotoPage, PushAddress,
    SendOptions, Sender, Upload,
};
use crm_chat_network::paste::{self, Wanted};
use crm_chat_network::{
    chats_named, Deletes, Error, GroupAdmin, GroupMembers, LoginInput, LoginKind, LoginMethod,
    LoginPage, Network, People, ProfilePhotos, Resend, Result, Search, WindowLogin,
};

use crate::page::{self, valid_id, Accounts};
use crate::web::{Browser, Jar};
use crate::Guard;

/// TikTok's login page, where the login window opens.
pub const LOGIN_PAGE: &str = "https://www.tiktok.com/login";

/// The site whose pages the login window shows and whose cookies it hands
/// over.
const LOGIN_SITE: &str = "tiktok.com";

/// The paths of a login still under way.
const LOGIN_STEPS: [&str; 3] = ["/login", "/signup", "/passport"];

/// Whether the login window has left the login and its checks: an https
/// page of TikTok's, not one of its login steps.
fn past_login(url: &str) -> bool {
    let Ok(url) = url::Url::parse(url) else {
        return false;
    };
    let tiktok = url
        .host_str()
        .is_some_and(|host| host == LOGIN_SITE || host.ends_with(&format!(".{LOGIN_SITE}")));
    tiktok
        && url.scheme() == "https"
        && !LOGIN_STEPS.iter().any(|step| url.path().starts_with(step))
}

/// The window's TikTok cookies.
fn jar(cookies: Vec<crm_chat_network::WindowCookie>) -> Jar {
    let mut jar = Jar::default();
    for cookie in cookies {
        let domain = if cookie.domain.is_empty() {
            LOGIN_SITE
        } else {
            cookie.domain.as_str()
        };
        jar.insert(domain, &cookie.name, &cookie.value, cookie.expires);
    }
    jar
}

/// The login window's browser, so later requests present the same one.
fn browser(identity: crm_chat_network::BrowserIdentity) -> Browser {
    let mut browser = Browser::new(&identity.time_zone);
    browser.user_agent = identity.user_agent;
    browser.client_hints = identity.client_hints;
    browser.accept_language = identity.accept_language;
    browser
}

/// What the login window holds as the crate's login, once TikTok has let the
/// person in and the page stored its signing key (or the key is `late`).
/// `None` while it is not that far.
fn window_login(login: WindowLogin) -> Option<page::WindowLogin> {
    if !past_login(&login.url) {
        return None;
    }
    let cookies = jar(login.cookies);
    cookies.get("sessionid")?;
    let stored = match (
        login.stored.get(Guard::KEYS),
        login.stored.get(Guard::TICKET),
    ) {
        (Some(keys), Some(ticket)) => Some((keys.clone(), ticket.clone())),
        _ if login.late => None,
        _ => return None,
    };
    Some(page::WindowLogin {
        browser: browser(login.identity),
        cookies,
        stored,
    })
}

/// What a pasted session has to hold. The key TikTok's page signs messages
/// with is in the page's database, not in a cookie: a pasted session has
/// none.
pub fn pasted() -> Wanted {
    Wanted {
        name: "TikTok",
        page: "https://www.tiktok.com/".to_owned(),
        site: LOGIN_SITE.to_owned(),
        needed: &["sessionid"],
        also: &[
            "sessionid_ss",
            "sid_tt",
            "sid_guard",
            "uid_tt",
            "uid_tt_ss",
            "sid_ucp_v1",
            "ssid_ucp_v1",
            "cmpl_token",
            "multi_sids",
            "odin_tt",
            "passport_csrf_token",
            "passport_csrf_token_default",
            "tt_csrf_token",
            "tt_chain_token",
            "tt-target-idc",
            "tt-target-idc-sign",
            "store-idc",
            "store-country-code",
            "store-country-code-src",
            "store-country-sign",
            "ttwid",
            "msToken",
            "s_v_web_id",
        ],
        host_only: &["tt_csrf_token", "s_v_web_id"],
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Network for Accounts {
    fn network(&self) -> crm_chat_core::Network {
        crm_chat_core::Network::TikTok
    }

    async fn restore(&self) -> Result<Vec<Account>> {
        Ok(Accounts::restore(self).await?)
    }

    async fn close(&self) {
        Accounts::close(self).await;
    }

    /// Forgets the account here. TikTok's web session itself stays valid
    /// until it ends there.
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
                "TikTok logs in on its own page, or with a pasted session",
            )),
        }
    }

    async fn submit(&self, _id: &str, _input: LoginInput) -> Result<AuthStep> {
        Err(Error::new("TikTok asks for codes on its own page"))
    }

    async fn poll(&self, id: &str) -> Result<AuthStep> {
        Ok(Accounts::poll(self, id)
            .await?
            .unwrap_or_else(|| AuthStep::Window { id: id.to_owned() }))
    }

    fn login_page(&self) -> Option<LoginPage> {
        Some(LoginPage {
            url: LOGIN_PAGE.to_owned(),
            cookie_sites: vec![LOGIN_SITE.to_owned()],
            storage: vec![Guard::KEYS.to_owned(), Guard::TICKET.to_owned()],
        })
    }

    async fn finish_window(&self, id: &str, login: WindowLogin) -> Result<Option<AuthStep>> {
        valid_id(id)?;
        let Some(login) = window_login(login) else {
            return Ok(None);
        };
        Ok(Some(Accounts::finish_login(self, id, login).await?))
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

    /// TikTok has neither silent nor scheduled sends: `options` is not read.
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

    /// TikTok keeps no drafts: nothing is kept.
    async fn set_draft(&self, id: &str, chat_id: &str, text: &str) -> Result<()> {
        Ok(Accounts::set_draft(self, id, chat_id, text).await?)
    }

    /// TikTok's own: delete for this account only, reply and react once the
    /// message is TikTok's.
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

    /// Nothing can be sent yet: refused, with the reason, before the page
    /// streams a file here.
    async fn upload_part(
        &self,
        id: &str,
        _part: Option<&str>,
        _offset: u64,
        _data: &str,
    ) -> Result<String> {
        Ok(Accounts::send_media(self, id).await?.id)
    }

    /// No part is ever kept.
    async fn upload_abort(&self, id: &str, _part: &str) -> Result<()> {
        valid_id(id)?;
        Ok(())
    }

    async fn send_media(&self, id: &str, _chat_id: &str, _upload: Upload) -> Result<Message> {
        Ok(Accounts::send_media(self, id).await?)
    }

    /// None yet: see the module documentation.
    fn sendable(&self) -> &'static [MediaKind] {
        &[]
    }

    async fn news(&self, seen: u64, wait: std::time::Duration) -> Option<u64> {
        let _ = tokio::time::timeout(wait, self.news.past(seen)).await;
        Some(self.news.count())
    }

    fn has_news(&self) -> bool {
        true
    }

    /// TikTok has no push service: the address is not kept.
    async fn set_push_address(&self, id: &str, _address: Option<PushAddress>) -> Result<()> {
        valid_id(id)?;
        Ok(())
    }

    /// The other side's read position shows as `Receipt::Read`, and
    /// `mark_read` moves this account's.
    fn read_receipts(&self) -> bool {
        true
    }

    fn groups(&self) -> bool {
        true
    }

    /// Nothing is uploaded yet.
    fn upload_limit(&self) -> Option<u64> {
        Some(0)
    }

    fn deletes(&self) -> Option<&dyn Deletes> {
        Some(self)
    }

    fn search(&self) -> Option<&dyn Search> {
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

    fn group_admin(&self) -> Option<&dyn GroupAdmin> {
        Some(self)
    }

    fn resending(&self) -> Option<&dyn Resend> {
        Some(self)
    }
}

/// Deleting for this account only: `revoke` of a message TikTok has is
/// refused with the reason. A message never sent is dropped either way.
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

    fn for_all(&self) -> bool {
        false
    }
}

/// In the messages this device was given. TikTok's web client has no search
/// of messages, and TikTok is not asked for one.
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
        Ok(Accounts::search_messages(self, id, None, query, None).await?)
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
        let found = Accounts::search_messages(self, id, Some(chat_id), query, sender).await?;
        Ok(found.into_iter().map(|found| found.message).collect())
    }

    async fn chat_members(&self, id: &str, chat_id: &str, query: &str) -> Result<Vec<Sender>> {
        Ok(Accounts::search_members(self, id, chat_id, query).await?)
    }
}

/// Groups by TikTok user ids, as the web client's "New group" makes them
/// (`CreateConversationV2`), left (`LeaveConversation`) and dissolved
/// (`DissolveConversation`). Not checked live: the test accounts are
/// blocked. A new group is listed once it has a message.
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
impl Resend for Accounts {
    async fn resend(&self, id: &str, chat_id: &str, message_ids: &[String]) -> Result<()> {
        Ok(Accounts::resend(self, id, chat_id, message_ids).await?)
    }
}

/// Who the people in the chats are, as TikTok's IM names them. Finding
/// anyone else and following are TikTok's signed web calls, never tried from
/// this app (no live runs on TikTok): they say so.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl People for Accounts {
    fn blocks(&self) -> bool {
        false
    }

    async fn find_people(&self, id: &str, _query: &str) -> Result<Vec<Person>> {
        valid_id(id)?;
        Err(Error::new(
            "Finding people on TikTok is not here yet: search in TikTok itself",
        ))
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
        _user: &str,
        _action: PersonAction,
        _note: &str,
    ) -> Result<Person> {
        valid_id(id)?;
        Err(Error::new(
            "Following and blocking on TikTok are done in TikTok itself for now",
        ))
    }

    async fn people_asking(&self, id: &str) -> Result<Vec<Person>> {
        valid_id(id)?;
        Ok(Vec::new())
    }

    async fn person_chat(&self, id: &str, user: &str) -> Result<ChatPreview> {
        Ok(Accounts::person_chat(self, id, user).await?)
    }
}

/// As the inbox lists a group: the first page of its people, which is all
/// the page itself shows.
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

/// Someone's picture, the largest the IM's profile answer has. TikTok keeps
/// no older ones, and groups have none.
#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl ProfilePhotos for Accounts {
    async fn profile_photos(&self, id: &str, user: &str, from: Option<&str>) -> Result<PhotoPage> {
        if from.is_some() {
            valid_id(id)?;
            return Ok(PhotoPage::default());
        }
        Ok(Accounts::profile_photos(self, id, user).await?)
    }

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

    fn accounts() -> (Accounts, std::path::PathBuf) {
        let root = std::env::temp_dir().join(format!(
            "crm-chat-tiktok-network-{}-{}",
            std::process::id(),
            crate::web::random_text(8, crate::web::ALNUM_LOWER)
        ));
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

    fn window(url: &str, cookies: Vec<WindowCookie>, stored: &[&str], late: bool) -> WindowLogin {
        WindowLogin {
            url: url.to_owned(),
            cookies,
            identity: crm_chat_network::BrowserIdentity {
                user_agent: "Mozilla/5.0".to_owned(),
                client_hints: vec![("sec-ch-ua".to_owned(), "x".to_owned())],
                accept_language: "nl-NL".to_owned(),
                time_zone: "Europe/Amsterdam".to_owned(),
            },
            stored: stored
                .iter()
                .map(|key| ((*key).to_owned(), "{}".to_owned()))
                .collect::<BTreeMap<_, _>>(),
            late,
        }
    }

    #[test]
    fn what_tiktok_has() {
        let (accounts, _) = accounts();
        let network: &dyn Network = &accounts;
        assert_eq!(network.network(), crm_chat_core::Network::TikTok);
        assert_eq!(network.login_kinds(), [LoginKind::Window, LoginKind::Keys]);
        assert!(network.sendable().is_empty());
        let capabilities = network.capabilities();
        // The page's row for TikTok (`web/src/networks.ts`).
        assert_eq!(
            capabilities.page_features(),
            [
                "ghost",
                "search",
                "groupAdmin",
                "people",
                "profilePhotos",
                "groupMembers",
                "resend"
            ]
        );
        for name in ["delete", "resend", "loginWindow", "readReceipts", "groups"] {
            assert!(capabilities.has(name), "{name}");
        }
        for name in [
            "wholeSearch",
            "push",
            "edit",
            "deleteForAll",
            "forward",
            "voice",
            "typing",
            "mute",
            "draftSync",
            "largeFiles",
            "silent",
        ] {
            assert!(!capabilities.has(name), "{name}");
        }
        let page = network.login_page().expect("a login window");
        assert_eq!(page.url, LOGIN_PAGE);
        assert_eq!(page.cookie_sites, ["tiktok.com"]);
        assert_eq!(page.storage, [Guard::KEYS, Guard::TICKET]);
    }

    #[tokio::test]
    async fn login_is_the_window_until_tiktok_lets_the_person_in() {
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
        let session = || vec![cookie("sessionid", ".tiktok.com")];
        let both = [Guard::KEYS, Guard::TICKET];
        for login in [
            window(LOGIN_PAGE, session(), &both, false),
            window(
                "https://www.tiktok.com/passport/web/",
                session(),
                &both,
                false,
            ),
            window("https://nottiktok.com/foryou", session(), &both, false),
            window("http://www.tiktok.com/foryou", session(), &both, false),
            window(
                "https://www.tiktok.com/foryou",
                vec![cookie("ttwid", ".tiktok.com")],
                &both,
                false,
            ),
            // The key is still awaited.
            window(
                "https://www.tiktok.com/foryou",
                session(),
                &[Guard::KEYS],
                false,
            ),
        ] {
            let url = login.url.clone();
            assert_eq!(network.finish_window("a", login).await, Ok(None), "{url}");
        }
        assert!(!root.exists(), "nothing is kept before the login is done");
    }

    #[test]
    fn the_window_becomes_the_crates_login() {
        let both = [Guard::KEYS, Guard::TICKET];
        let session = || vec![cookie("sessionid", ".tiktok.com"), cookie("tt", "")];
        let login = window_login(window(
            "https://www.tiktok.com/foryou",
            session(),
            &both,
            false,
        ))
        .expect("through");
        assert_eq!(login.cookies.get("sessionid"), Some("1"));
        assert_eq!(
            login.cookies.header("im-api.tiktok.com"),
            "sessionid=1; tt=1"
        );
        assert!(login.stored.is_some());
        assert_eq!(login.browser.time_zone, "Europe/Amsterdam");
        assert_eq!(login.browser.user_agent, "Mozilla/5.0");
        assert_eq!(login.browser.accept_language, "nl-NL");
        // Late: without the key.
        let late = window_login(window(
            "https://www.tiktok.com/foryou",
            session(),
            &[],
            true,
        ))
        .expect("through");
        assert!(late.stored.is_none());
        assert!(past_login("https://m.tiktok.com/messages"));
        assert!(!past_login("https://tiktok.com.example.org/"));
        assert!(!past_login("about:blank"));
    }

    #[tokio::test]
    async fn an_account_not_open_is_an_error_and_media_is_refused() {
        let (accounts, _) = accounts();
        let network: &dyn Network = &accounts;
        assert!(network.connection("a").await.is_err());
        assert!(network.upload_part("a", None, 0, "").await.is_err());
        assert!(network.set_push_address("a", None).await.is_ok());
        assert!(network.set_push_address("../a", None).await.is_err());
    }
}
