//! The Instagram account client: its directory, the web session, and the
//! operations the page model needs.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use crm_chat_chrome_net::wreq;
use crm_chat_network::pace::PAGE_LASTS;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::api;
use crate::convert::{self, People};
use crate::model::{ChatPage, HistoryPage};

use crate::meta::graphql::{required_action, Operation, PageRequests};
use crate::meta::http::{Fetch, Http};
use crate::meta::page::PageConfig;
use crate::resume::Position;
use crate::session::Session;
use crate::store::{read_json, write_newest};
use crate::{Error, ORIGIN};

/// Who is logged in, as the inbox page says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Viewer {
    /// Instagram's user id (`ds_user_id`).
    pub user_id: String,
    pub username: String,
    pub name: String,
    /// The `17841…` id Direct knows the account by (`NON_FACEBOOK_USER_ID`).
    pub igid: String,
}

/// The inbox page as this client has it open, kept in the account's
/// directory (`page.json`, private like the session: it holds the page's
/// tokens). A browser's tab does not load its page again because the
/// computer slept, and neither does an app that was closed and opened.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OpenPage {
    /// In Unix seconds.
    loaded_at: i64,
    /// `__s`, and how many requests were made (`__req`).
    session: String,
    made: u64,
    viewer: Viewer,
    page: PageConfig,
    gateway_app: String,
    device_id: String,
}

const PAGE: &str = "page.json";

impl OpenPage {
    fn fresh(&self, now: i64) -> bool {
        u64::try_from(now - self.loaded_at)
            .is_ok_and(|age| std::time::Duration::from_secs(age) < PAGE_LASTS)
    }
}

/// The page in `dir` stopped working: the next connection loads another.
pub(crate) fn forget_page(dir: &Path) {
    let _ = std::fs::remove_file(dir.join(PAGE));
}

/// `PolarisViewer`: the logged-in Instagram user, as the page has it.
#[derive(Debug, Clone, serde::Deserialize)]
struct PolarisViewer {
    data: Option<PolarisViewerData>,
}

#[derive(Debug, Clone, serde::Deserialize)]
struct PolarisViewerData {
    id: String,
    username: String,
    #[serde(default)]
    full_name: String,
}

pub struct Client {
    dir: PathBuf,
    http: Http,
    /// The gateway live changes come over; a test's own.
    gateway: Url,
    page: Mutex<Option<OpenPage>>,
    /// The page's request state, once `connect` loaded the inbox page.
    requests: Mutex<Option<std::sync::Arc<PageRequests>>>,
    /// Who is who, learned from every thread and message read.
    people: Mutex<Option<People>>,
    /// The mailbox id the first chat page named.
    mailbox: Mutex<Option<String>>,
    /// Each thread's legacy `thread_id`, by `thread_fbid`.
    threads: Mutex<HashMap<String, String>>,
    /// What the live session needs from the page.
    live: Mutex<LiveConfig>,
    /// Chats somebody may be looking at: read or written in by this client.
    /// Only their messages' reactions are read again when one changes.
    shown: Mutex<HashSet<String>>,
    /// The page where Instagram wants the person to do something, once it
    /// said so. This client asks for nothing more then.
    asks: tokio::sync::watch::Sender<Option<String>>,
    /// The socket this account's typing is told over.
    teller: crate::typing::Teller,
    /// Another client, or another login, has taken this one's place.
    retired: AtomicBool,
}

#[derive(Debug, Clone, Default)]
struct LiveConfig {
    app_id: String,
    igid: String,
    device_id: String,
    region: Option<String>,
    /// From the first chat page: where the sync resumes.
    position: Option<Position>,
}

/// `IGDMqttWebDeviceID`: the page's device id for Direct's sync.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct IgdDeviceId {
    client_id: String,
}

/// `DGWWebConfig`: the gateway's app id.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct DgwWebConfig {
    app_id: String,
}

/// What an upload is sent as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UploadKind {
    Image,
    Video,
    /// Any other file.
    File,
    /// A voice message.
    Voice,
}

/// A file to send.
#[derive(Debug, Clone)]
pub struct Upload {
    pub kind: UploadKind,
    pub name: String,
    pub mime: String,
    pub data: Vec<u8>,
}

impl Upload {
    /// A file as the composer sends it: images and videos as such, other
    /// files as attachments.
    pub fn file(name: &str, mime: &str, data: Vec<u8>) -> Self {
        let kind = if mime.starts_with("image/") && mime != "image/svg+xml" {
            if mime == "image/gif" {
                UploadKind::File
            } else {
                UploadKind::Image
            }
        } else if mime.starts_with("video/") {
            UploadKind::Video
        } else {
            UploadKind::File
        };
        Self {
            kind,
            name: name.to_owned(),
            mime: mime.to_owned(),
            data,
        }
    }

    /// A voice message.
    pub fn voice(name: &str, mime: &str, data: Vec<u8>) -> Self {
        Self {
            kind: UploadKind::Voice,
            name: name.to_owned(),
            mime: mime.to_owned(),
            data,
        }
    }
}

/// The chat a message is sent on from.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Origin<'a> {
    /// The thread's long legacy id.
    pub thread: &'a str,
    /// The message was this account's.
    pub own: bool,
}

/// A text to send.
#[derive(Debug, Clone, Default)]
pub(crate) struct Outgoing<'a> {
    pub text: &'a str,
    /// The message it answers.
    pub reply_to: Option<&'a str>,
    /// Where it is sent on from.
    pub from: Option<Origin<'a>>,
    /// Who is named in it, and where.
    pub mentions: &'a [api::MentionRange],
}

impl<'a> Outgoing<'a> {
    pub fn text(text: &'a str) -> Self {
        Self {
            text,
            ..Self::default()
        }
    }
}

fn empty_connection<T>() -> api::Connection<T> {
    api::Connection {
        edges: Vec::new(),
        page_info: None,
    }
}

/// A new message's client-side id, as Meta's web clients make it: the
/// time in milliseconds over 22 random bits.
pub(crate) fn offline_threading_id() -> String {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    let random = (uuid::Uuid::new_v4().as_u128() as u64) & ((1 << 22) - 1);
    ((millis << 22) | random).to_string()
}

impl Client {
    /// Saves `session` in `dir` and opens it.
    pub fn login(dir: &Path, session: Session) -> Result<Self, Error> {
        session.save(dir)?;
        Self::from_session(dir, session)
    }

    /// Opens the account saved in `dir`.
    pub fn open(dir: &Path) -> Result<Self, Error> {
        let session = Session::load(dir)?.ok_or_else(|| {
            Error::Session(format!("no session in {}: log in first", dir.display()))
        })?;
        Self::from_session(dir, session)
    }

    fn from_session(dir: &Path, session: Session) -> Result<Self, Error> {
        let origin = Url::parse(ORIGIN).expect("ORIGIN is a URL");
        let gateway = Url::parse(crate::live::GATEWAY).expect("GATEWAY is a URL");
        Self::at(dir, session, origin, gateway)
    }

    /// The account in `dir`, with Instagram's site and gateway at these
    /// addresses.
    pub(crate) fn at(
        dir: &Path,
        session: Session,
        origin: Url,
        gateway: Url,
    ) -> Result<Self, Error> {
        Ok(Self {
            dir: dir.to_owned(),
            http: Http::new(session.cookies, session.identity, origin)?,
            gateway,
            page: Mutex::new(None),
            requests: Mutex::new(None),
            people: Mutex::new(None),
            mailbox: Mutex::new(None),
            threads: Mutex::new(HashMap::new()),
            live: Mutex::new(LiveConfig::default()),
            shown: Mutex::new(HashSet::new()),
            asks: tokio::sync::watch::Sender::new(None),
            teller: crate::typing::Teller::default(),
            retired: AtomicBool::new(false),
        })
    }

    /// Instagram wants the person first: nothing goes out any more.
    pub(crate) fn stopped(&self) -> Result<(), Error> {
        match &*self.asks.borrow() {
            Some(page) => Err(Error::Checkpoint(page.clone())),
            None => Ok(()),
        }
    }

    /// Notes when an answer was that Instagram wants the person first.
    pub(crate) fn heard<T>(&self, answer: Result<T, Error>) -> Result<T, Error> {
        if let Err(Error::Checkpoint(page)) = &answer {
            self.asks.send_replace(Some(page.clone()));
        }
        answer
    }

    /// Waits until Instagram wants the person to do something, at this
    /// page.
    pub(crate) async fn asked(&self) -> String {
        let mut asks = self.asks.subscribe();
        let page = asks.wait_for(Option::is_some).await.ok();
        match page.and_then(|page| page.clone()) {
            Some(page) => page,
            None => std::future::pending().await,
        }
    }

    fn inbox_url(&self) -> Url {
        self.http
            .origin()
            .join("/direct/inbox/")
            .expect("inbox URL")
    }

    /// What a chat list kept from before taught: who this account is in
    /// messages, its mailbox, and each chat's legacy id. A client that
    /// resumes without reading the list knows them from here.
    pub(crate) fn remember<'a>(
        &self,
        me: &str,
        mailbox: &str,
        threads: impl Iterator<Item = (&'a str, &'a str)>,
    ) {
        if !me.is_empty() {
            self.people
                .lock()
                .expect("people lock")
                .get_or_insert_with(|| People::new(me.to_owned(), self.user_id()));
        }
        if !mailbox.is_empty() {
            self.mailbox
                .lock()
                .expect("mailbox lock")
                .get_or_insert_with(|| mailbox.to_owned());
        }
        let mut known = self.threads.lock().expect("threads lock");
        for (chat, legacy) in threads.filter(|(_, legacy)| !legacy.is_empty()) {
            known
                .entry(chat.to_owned())
                .or_insert_with(|| legacy.to_owned());
        }
    }

    /// The people a kept chat list has.
    pub(crate) fn recall<'a>(&self, users: impl Iterator<Item = &'a crate::model::User>) {
        if let Some(people) = self.people.lock().expect("people lock").as_mut() {
            users.for_each(|user| people.recall(user));
        }
    }

    /// The id messages know someone of `chat_id` by, read from the chat
    /// when not known yet; "" when Instagram does not say.
    pub(crate) async fn interop_of(&self, chat_id: &str, user_id: &str) -> Result<String, Error> {
        let known = |people: &People| people.interop_of(user_id).map(str::to_owned);
        if let Some(interop) = known(&self.people()?) {
            return Ok(interop);
        }
        self.history(chat_id, None, 1).await?;
        Ok(known(&self.people()?).unwrap_or_default())
    }

    /// Who this account is in messages, and its mailbox, as the chat list
    /// said ("" before it was read).
    pub(crate) fn learned(&self) -> (String, String) {
        let me = self
            .people
            .lock()
            .expect("people lock")
            .as_ref()
            .map(|people| people.me.clone())
            .unwrap_or_default();
        let mailbox = self.mailbox.lock().expect("mailbox lock").clone();
        (me, mailbox.unwrap_or_default())
    }

    fn show(&self, chat_id: &str) {
        self.shown
            .lock()
            .expect("shown lock")
            .insert(chat_id.to_owned());
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The account's HTTP client, for development tools.
    pub fn http(&self) -> &Http {
        &self.http
    }

    pub(crate) fn gateway(&self) -> &Url {
        &self.gateway
    }

    pub(crate) fn teller(&self) -> &crate::typing::Teller {
        &self.teller
    }

    /// The gateway's app id and the page's device id, "" before the page
    /// was loaded.
    pub(crate) fn gateway_ids(&self) -> (String, String) {
        let live = self.live.lock().expect("live lock");
        (live.app_id.clone(), live.device_id.clone())
    }

    /// Instagram's user id of this account.
    pub fn user_id(&self) -> String {
        self.http.cookie("ds_user_id").unwrap_or_default()
    }

    /// Saves the cookies when a response changed them. Requests run side by
    /// side, so the cookies are read when it is this save's turn.
    pub(crate) fn save_cookies(&self) -> Result<(), Error> {
        let saved = write_newest(&Session::path(&self.dir), || {
            if self.retired.load(Ordering::SeqCst) || !self.http.take_changed() {
                return None;
            }
            let session = Session {
                user_id: self.user_id(),
                cookies: self.http.cookies(),
                identity: self.http.identity().clone(),
            };
            Some(session.bytes())
        });
        if saved.is_err() {
            // The next answer tries again, whether it changes them or not.
            self.http.put_changed();
        }
        saved
    }

    /// The file of the login is another client's from here on: an answer
    /// that is still on its way to this one must not put the old login back.
    pub(crate) fn retire(&self) {
        self.retired.store(true, Ordering::SeqCst);
    }

    /// Loads the inbox page, as the browser does when it opens Direct, and
    /// keeps its configuration for later requests.
    pub async fn connect(&self) -> Result<Viewer, Error> {
        self.load(crm_chat_network::pace::wall_clock()()).await
    }

    /// [`connect`](Self::connect), at `now` in Unix seconds.
    pub(crate) async fn load(&self, now: i64) -> Result<Viewer, Error> {
        let reply = self.http.get(self.inbox_url(), Fetch::Document).await?;
        self.save_cookies()?;
        let path = reply.url.path();
        if path.starts_with("/accounts/login") {
            return Err(Error::LoggedOut(format!(
                "the inbox redirects to {}",
                reply.url
            )));
        }
        if let Some(page) = required_action(&reply.url, &reply.body) {
            return Err(Error::Checkpoint(page));
        }
        if !(200..300).contains(&reply.status) {
            return Err(Error::Status {
                what: "the inbox page".into(),
                status: reply.status,
            });
        }
        let html = reply.text();
        let page = PageConfig::parse(&html)?;
        if !page.logged_in() {
            return Err(Error::LoggedOut(
                "the inbox page has no logged-in user".into(),
            ));
        }
        let data = crate::meta::page::define::<PolarisViewer>(&html, "PolarisViewer")
            .and_then(|v| v.data)
            .ok_or_else(|| Error::Protocol("the inbox page names no viewer".into()))?;
        if data.id != self.user_id() {
            return Err(Error::Protocol(format!(
                "the page is for user {}, the cookies for {}",
                data.id,
                self.user_id()
            )));
        }
        let viewer = Viewer {
            user_id: data.id,
            username: data.username,
            name: data.full_name,
            igid: page.non_facebook_user_id.clone().unwrap_or_default(),
        };
        let gateway_app = crate::meta::page::define::<DgwWebConfig>(&html, "DGWWebConfig")
            .map(|c| c.app_id)
            .unwrap_or_default();
        let device_id = crate::meta::page::define::<IgdDeviceId>(&html, "IGDMqttWebDeviceID")
            .map(|d| d.client_id)
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let requests = self.page_requests(&page, &viewer);
        self.start(OpenPage {
            loaded_at: now,
            session: requests.session().to_owned(),
            made: requests.made(),
            viewer: viewer.clone(),
            page,
            gateway_app,
            device_id,
        });
        self.keep_page();
        Ok(viewer)
    }

    fn page_requests(&self, page: &PageConfig, viewer: &Viewer) -> PageRequests {
        let dpr = self.http.identity().hint("dpr").unwrap_or("1").to_owned();
        PageRequests::new(
            page.clone(),
            viewer.igid.clone(),
            "0".to_owned(),
            vec![("__d".to_owned(), "www".to_owned())],
            vec![("__crn".to_owned(), crate::api::CRN.to_owned())],
            dpr,
        )
    }

    /// Works from this page from now on.
    fn start(&self, open: OpenPage) {
        let requests = self
            .page_requests(&open.page, &open.viewer)
            .going_on(open.session.clone(), open.made);
        {
            let mut live = self.live.lock().expect("live lock");
            live.app_id = open.gateway_app.clone();
            live.device_id = open.device_id.clone();
            live.igid = open.viewer.igid.clone();
            live.region = open.page.messaging_region.clone();
        }
        *self.requests.lock().expect("requests lock") = Some(std::sync::Arc::new(requests));
        *self.page.lock().expect("page lock") = Some(open);
    }

    /// Goes on from the page an earlier run loaded, asking nobody: `None`
    /// when there is none, or it is another user's or a day old.
    pub(crate) fn resume(&self, now: i64) -> Option<Viewer> {
        let open: OpenPage = read_json(&self.dir.join(PAGE)).ok().flatten()?;
        if open.viewer.user_id != self.user_id() || !open.fresh(now) {
            return None;
        }
        let viewer = open.viewer.clone();
        self.start(open);
        Some(viewer)
    }

    /// Whether the page is young enough for another connection.
    pub(crate) fn fresh(&self, now: i64) -> bool {
        let page = self.page.lock().expect("page lock");
        page.as_ref().is_some_and(|open| open.fresh(now))
    }

    /// Keeps the page for a later run, with how far its requests are.
    pub(crate) fn keep_page(&self) {
        let kept = write_newest(&self.dir.join(PAGE), || {
            if self.retired.load(Ordering::SeqCst) {
                return None;
            }
            let mut open = self.page.lock().expect("page lock").clone()?;
            if let Ok(requests) = self.requests() {
                open.made = requests.made();
            }
            Some(serde_json::to_vec(&open).expect("a page serializes"))
        });
        if let Err(error) = kept {
            tracing::warn!("instagram: {error}");
        }
    }

    /// The inbox page's tokens and build, once `connect` loaded it.
    pub(crate) fn page_config(&self) -> Result<PageConfig, Error> {
        self.page
            .lock()
            .expect("page lock")
            .as_ref()
            .map(|open| open.page.clone())
            .ok_or_else(|| Error::Session("not connected: call connect first".into()))
    }

    /// The page load's web session, `X-Web-Session-ID` of `PolarisInstajax`
    /// (the same as the GraphQL form's `__s`), once `connect` loaded the page.
    pub(crate) fn web_session_id(&self) -> Result<String, Error> {
        Ok(self.requests()?.session().to_owned())
    }

    fn requests(&self) -> Result<std::sync::Arc<PageRequests>, Error> {
        self.requests
            .lock()
            .expect("requests lock")
            .clone()
            .ok_or_else(|| Error::Session("not connected: call connect first".into()))
    }

    /// The headers Instagram's page adds to its API calls.
    fn api_headers(
        &self,
        requests: &PageRequests,
        operation: Operation,
    ) -> Vec<(&'static str, String)> {
        let mut headers = vec![
            ("x-asbd-id", crate::api::ASBD_ID.to_owned()),
            (
                "x-csrftoken",
                self.http.cookie("csrftoken").unwrap_or_default(),
            ),
            ("x-root-field-name", String::new()),
        ];
        headers.retain(|(_, v)| !v.is_empty());
        for (name, value) in &requests.page().relay_headers {
            match name.to_ascii_lowercase().as_str() {
                "x-ig-app-id" => headers.push(("x-ig-app-id", value.clone())),
                "x-ig-d" => headers.push(("x-ig-d", value.clone())),
                _ => {}
            }
        }
        // The page's Relay environment adds `navigator.maxTouchPoints`, 0
        // on a desktop without a touch screen (`PolarisRelayEnvironment`).
        headers.push((
            "x-ig-max-touch-points",
            crate::api::MAX_TOUCH_POINTS.to_owned(),
        ));
        let _ = operation;
        headers
    }

    /// Calls a persisted query or mutation as the inbox page does.
    pub(crate) async fn graphql<V: serde::Serialize, R: serde::de::DeserializeOwned>(
        &self,
        operation: Operation,
        variables: &V,
    ) -> Result<R, Error> {
        self.stopped()?;
        let requests = self.requests()?;
        let endpoint = self
            .http
            .origin()
            .join("/graphql/query")
            .expect("graphql URL");
        let headers = self.api_headers(&requests, operation);
        let result = crate::meta::graphql::call(
            &self.http,
            &requests,
            &endpoint,
            &self.inbox_url(),
            operation,
            variables,
            &headers,
        )
        .await;
        self.save_cookies()?;
        self.heard(result)
    }

    fn people(&self) -> Result<People, Error> {
        self.requests()?;
        let me = self.people.lock().expect("people lock").clone();
        Ok(me.unwrap_or_else(|| People::new(String::new(), self.user_id())))
    }

    fn keep_people(&self, people: People) {
        *self.people.lock().expect("people lock") = Some(people);
    }

    /// The newest chats of the main folder, and the cursor for more.
    pub async fn chats(&self, cursor: Option<&str>, limit: u32) -> Result<ChatPage, Error> {
        let mut people = self.people()?;
        let mut position = None;
        let connection = match cursor {
            None => {
                let device = uuid::Uuid::new_v4().to_string();
                let data: api::InboxData = self
                    .graphql(api::INBOX, &api::InboxVariables::new(&device))
                    .await?;
                let mailbox = data.get_slide_mailbox_for_iris_subscription;
                if people.me.is_empty() {
                    people.me = mailbox.id.clone();
                }
                *self.mailbox.lock().expect("mailbox lock") = Some(mailbox.id.clone());
                position = mailbox
                    .iris_inactive_subscription_uq_seq_id
                    .as_deref()
                    .and_then(|s| s.parse().ok())
                    .map(Position::now);
                self.live.lock().expect("live lock").position = position;
                mailbox.threads_by_folder
            }
            Some(cursor) => self.folder_page("INBOX", Some(cursor), limit).await?,
        };
        let chats = self.chats_of(&connection, &mut people);
        self.keep_people(people);
        let cursor = connection
            .page_info
            .filter(|p| p.has_next_page)
            .and_then(|p| p.end_cursor);
        Ok(ChatPage {
            chats,
            cursor,
            position,
        })
    }

    /// A page of one folder of the chat list: `INBOX`, `PENDING` (message
    /// requests)…; the first without `cursor`.
    async fn folder_page(
        &self,
        folder: &str,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<api::Connection<api::ThreadNode>, Error> {
        let mailbox = self.mailbox_id()?;
        let data: api::InboxPageData = self
            .graphql(
                api::INBOX_PAGE,
                &api::InboxPageVariables {
                    count: limit.max(1),
                    cursor,
                    folder,
                    id: &mailbox,
                    newer_than_timestamp_ms: None,
                    pinned_threads: true,
                    max_unread: 5,
                    thread_list_actions: true,
                },
            )
            .await?;
        data.mailbox
            .and_then(|m| m.threads_by_folder)
            .ok_or_else(|| Error::Protocol("the chat-list page has no threads".into()))
    }

    /// The newest message requests, as the requests folder lists them.
    pub async fn message_requests(&self, limit: u32) -> Result<Vec<crate::model::Chat>, Error> {
        if self.mailbox_id().is_err() {
            self.chats(None, 1).await?;
        }
        let mut people = self.people()?;
        let connection = self.folder_page("PENDING", None, limit).await?;
        let mut chats = self.chats_of(&connection, &mut people);
        self.keep_people(people);
        for chat in &mut chats {
            chat.request = true;
        }
        Ok(chats)
    }

    /// The chats of a page of the list; the threads' legacy ids are kept.
    fn chats_of(
        &self,
        connection: &api::Connection<api::ThreadNode>,
        people: &mut People,
    ) -> Vec<crate::model::Chat> {
        let mut chats = Vec::new();
        for edge in &connection.edges {
            if let Some(thread) = &edge.node.as_ig_direct_thread {
                if let Some(viewer) = &thread.viewer {
                    if let Some(interop) = &viewer.interop_messaging_user_fbid {
                        people.me = interop.clone();
                    }
                }
                self.threads.lock().expect("threads lock").insert(
                    thread.thread_fbid.clone(),
                    thread.thread_id.clone().unwrap_or_default(),
                );
                chats.push(convert::chat_from(thread, people));
            }
        }
        chats
    }

    /// Hides a chat from this account's lists, as the web's "Delete chat"
    /// does: the others keep it.
    pub async fn hide_thread(&self, chat_id: &str) -> Result<(), Error> {
        let _: serde_json::Value = self
            .graphql(
                api::HIDE_THREAD,
                &api::HideThreadVariables {
                    should_move_future_requests_to_spam: false,
                    thread_fbid: chat_id,
                },
            )
            .await?;
        Ok(())
    }

    /// Mutes a chat for good, or unmutes it.
    pub async fn mute(&self, chat_id: &str, muted: bool) -> Result<(), Error> {
        let otid = offline_threading_id();
        let _: serde_json::Value = self
            .graphql(
                api::MUTE_THREAD,
                &api::MuteThreadVariables {
                    mute_seconds: if muted { -1 } else { 0 },
                    offline_threading_id: &otid,
                    thread_fbid: chat_id,
                },
            )
            .await?;
        Ok(())
    }

    /// Pins a chat to the top of the list, or unpins it.
    pub async fn pin(&self, chat_id: &str, pinned: bool) -> Result<(), Error> {
        let operation = if pinned {
            api::PIN_THREAD
        } else {
            api::UNPIN_THREAD
        };
        let _: serde_json::Value = self
            .graphql(
                operation,
                &api::PinThreadVariables {
                    pin: pinned,
                    thread_fbid: chat_id,
                },
            )
            .await?;
        Ok(())
    }

    /// Marks a chat unread, or takes the mark away.
    pub async fn mark_unread(&self, chat_id: &str, unread: bool) -> Result<(), Error> {
        let _: serde_json::Value = self
            .graphql(
                api::MARK_UNREAD,
                &api::MarkUnreadVariables {
                    marked: unread,
                    thread_fbid: chat_id,
                },
            )
            .await?;
        Ok(())
    }

    /// Replaces the text of this account's message.
    pub async fn edit(&self, chat_id: &str, message_id: &str, text: &str) -> Result<(), Error> {
        let otid = offline_threading_id();
        let _: serde_json::Value = self
            .graphql(
                api::EDIT_MESSAGE,
                &api::EditMessageVariables {
                    body: api::SensitiveString {
                        sensitive_string_value: text,
                    },
                    offline_threading_id: &otid,
                    target_message_id: message_id,
                    thread_id: chat_id,
                },
            )
            .await?;
        Ok(())
    }

    /// Unsends this account's message: it goes for everyone.
    pub async fn unsend(&self, chat_id: &str, message_id: &str) -> Result<(), Error> {
        let legacy = self.legacy_id(chat_id).await?;
        let _: serde_json::Value = self
            .graphql(
                api::UNSEND_MESSAGE,
                &api::UnsendMessageVariables {
                    message_id,
                    send_data: api::UnsendData { thread_id: &legacy },
                },
            )
            .await?;
        Ok(())
    }

    /// Accepts a message request: the chat joins the inbox.
    pub async fn accept_request(&self, chat_id: &str) -> Result<(), Error> {
        let otid = offline_threading_id();
        let _: serde_json::Value = self
            .graphql(
                api::ACCEPT_REQUEST,
                &api::AcceptRequestVariables {
                    ig_inbox_folder: None,
                    offline_threading_id: &otid,
                    thread_fbid: chat_id,
                },
            )
            .await?;
        Ok(())
    }

    /// Deletes a message request; its sender is not told.
    pub async fn delete_request(&self, chat_id: &str) -> Result<(), Error> {
        let _: serde_json::Value = self
            .graphql(
                api::DELETE_REQUESTS,
                &api::DeleteRequestsVariables {
                    should_move_future_requests_to_spam: false,
                    thread_fbids: &[chat_id],
                },
            )
            .await?;
        Ok(())
    }

    /// A thread's long legacy id, read from the thread when not known yet.
    pub(crate) async fn legacy_id(&self, chat_id: &str) -> Result<String, Error> {
        let known = || {
            self.threads
                .lock()
                .expect("threads lock")
                .get(chat_id)
                .cloned()
                .filter(|id| !id.is_empty())
        };
        if let Some(legacy) = known() {
            return Ok(legacy);
        }
        self.history(chat_id, None, 1).await?;
        known().ok_or_else(|| Error::Protocol(format!("Instagram did not name thread {chat_id}")))
    }

    fn mailbox_id(&self) -> Result<String, Error> {
        self.mailbox
            .lock()
            .expect("mailbox lock")
            .clone()
            .ok_or_else(|| Error::Session("load the first chat page first".into()))
    }

    /// A page of `chat_id`'s messages, newest first; `cursor` (from a
    /// previous page) goes further back.
    pub async fn history(
        &self,
        chat_id: &str,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<HistoryPage, Error> {
        self.show(chat_id);
        let mut people = self.people()?;
        let (mut pinned, mut admins) = (None, None);
        let connection = match cursor {
            None => {
                let data: api::ThreadData = self
                    .graphql(
                        api::THREAD,
                        &api::ThreadVariables::new(chat_id, limit.max(1)),
                    )
                    .await?;
                let thread = data
                    .get_slide_thread_nullable
                    .and_then(|n| n.as_ig_direct_thread)
                    .ok_or_else(|| Error::Protocol(format!("no thread {chat_id}")))?;
                for user in &thread.users {
                    people.learn(user);
                }
                if let Some(interop) = thread
                    .viewer
                    .as_ref()
                    .and_then(|v| v.interop_messaging_user_fbid.clone())
                {
                    people.me = interop;
                }
                self.threads.lock().expect("threads lock").insert(
                    thread.thread_fbid.clone(),
                    thread.thread_id.clone().unwrap_or_default(),
                );
                admins = thread.admin_user_ids;
                pinned = thread.pinned_messages.map(|pins| {
                    let ids = pins.iter().filter_map(api::chats::PinnedMessage::mid);
                    ids.map(str::to_owned).collect()
                });
                thread.slide_messages.unwrap_or_else(empty_connection)
            }
            Some(cursor) => {
                let data: api::MessagesData = self
                    .graphql(
                        api::MESSAGES,
                        &api::MessagesVariables {
                            id: chat_id,
                            first: limit.max(1),
                            after: Some(cursor),
                            before: None,
                            last: None,
                            newer_than_message_id: None,
                            older_than_message_id: None,
                            page_count: limit.max(1),
                            story_reply_grouping: false,
                        },
                    )
                    .await?;
                data.thread
                    .and_then(|n| n.as_ig_direct_thread)
                    .and_then(|t| t.slide_messages)
                    .unwrap_or_else(empty_connection)
            }
        };
        if cursor.is_none() && pinned.is_none() {
            // Then what the messages themselves say.
            let marked = connection
                .edges
                .iter()
                .filter(|edge| edge.node.is_pinned == Some(true));
            pinned = Some(marked.map(|edge| edge.node.mid().to_owned()).collect());
        }
        let messages = connection
            .edges
            .iter()
            .filter(|e| !e.node.is_reaction_log())
            .map(|e| convert::message_from(&e.node, chat_id, &mut people))
            .collect();
        self.keep_people(people);
        let cursor = connection
            .page_info
            .filter(|p| p.has_next_page)
            .and_then(|p| p.end_cursor);
        Ok(HistoryPage {
            messages,
            cursor,
            pinned,
            admins,
        })
    }

    /// The id Direct's messaging knows this account by (its interop
    /// messaging id), as others name it among a group's members.
    pub async fn messaging_id(&self) -> Result<String, Error> {
        let me = self.people()?.me;
        if !me.is_empty() {
            return Ok(me);
        }
        self.chats(None, 1).await?;
        let me = self.people()?.me;
        if me.is_empty() {
            return Err(Error::Protocol("Instagram did not say who this is".into()));
        }
        Ok(me)
    }

    /// Makes a group of this account and `members` (messaging ids) and
    /// names it `title`; answers its thread id.
    pub async fn create_group(&self, title: &str, members: &[String]) -> Result<String, Error> {
        // With one other person Instagram answers the dialog with them (and
        // would name it): a group is three people or more.
        if members.len() < 2 {
            return Err(Error::Protocol(
                "Instagram makes a group of at least two other people".into(),
            ));
        }
        // The page knows people by their user ids.
        let people = self.people()?;
        let members: Vec<String> = members
            .iter()
            .map(|member| people.interop_of(member).unwrap_or(member).to_owned())
            .collect();
        let otid = offline_threading_id();
        let data: api::CreateGroupData = self
            .graphql(
                api::CREATE_GROUP,
                &api::CreateGroupVariables {
                    recipient_eimu_fbids: &members,
                    offline_threading_id: &otid,
                    entry_point: None,
                },
            )
            .await?;
        let thread = data.xig_ig_direct_create_thread.id;
        self.rename(&thread, title).await?;
        Ok(thread)
    }

    /// Leaves a group.
    pub async fn leave_group(&self, thread: &str) -> Result<(), Error> {
        let _: serde_json::Value = self
            .graphql(
                api::LEAVE_THREAD,
                &api::LeaveThreadVariables {
                    thread_fbid: thread,
                },
            )
            .await?;
        Ok(())
    }

    /// Sends `text` to `chat_id`, as a reply to `reply_to` (a message id)
    /// when given. Returns the new message's id.
    pub async fn send_text(
        &self,
        chat_id: &str,
        text: &str,
        reply_to: Option<&str>,
    ) -> Result<String, Error> {
        let text = Outgoing {
            reply_to,
            ..Outgoing::text(text)
        };
        self.send_text_as(&offline_threading_id(), chat_id, &text)
            .await
    }

    /// [`send_text`](Self::send_text) under an id of the caller's
    /// (`offline_threading_id`): tried again under the same one, a text
    /// whose answer was lost is not sent twice.
    pub(crate) async fn send_text_as(
        &self,
        otid: &str,
        chat_id: &str,
        text: &Outgoing<'_>,
    ) -> Result<String, Error> {
        self.show(chat_id);
        let data: api::SendTextData = self
            .graphql(
                api::SEND_TEXT,
                &api::SendTextVariables {
                    ig_thread_igid: Some(chat_id),
                    offline_threading_id: otid,
                    recipient_igids: None,
                    replied_to_client_context: None,
                    replied_to_item_id: None,
                    reply_to_message_id: text.reply_to,
                    sampled: None,
                    text: api::SensitiveString {
                        sensitive_string_value: text.text,
                    },
                    mentions: text.mentions,
                    mentioned_user_ids: text.mentions.iter().map(|m| m.fbid.as_str()).collect(),
                    commands: None,
                    forwarded_from_thread_id: text.from.map(|from| from.thread),
                    is_forwarded_from_own_message: text.from.map(|from| from.own),
                    send_attribution: "direct_thread",
                },
            )
            .await?;
        Ok(data
            .xig_direct_text_send_with_slide_messaging_response
            .message_id)
    }

    /// Sets (`emoji`) or removes (`None`) this account's reaction to a
    /// message.
    pub async fn react(
        &self,
        chat_id: &str,
        message_id: &str,
        emoji: Option<&str>,
    ) -> Result<(), Error> {
        let data: api::ReactData = self
            .graphql(
                api::REACT,
                &api::ReactVariables {
                    input: api::ReactInput {
                        emoji: emoji.unwrap_or(""),
                        item_id: message_id,
                        message_id,
                        reaction_status: if emoji.is_some() {
                            "created"
                        } else {
                            "deleted"
                        },
                        thread_id: chat_id,
                    },
                },
            )
            .await?;
        if !data
            .xig_direct_reaction_send_with_slide_messaging_response
            .success
        {
            return Err(Error::Protocol(
                "Instagram did not accept the reaction".into(),
            ));
        }
        Ok(())
    }

    /// Marks `chat_id` read up to `message_id`.
    pub async fn mark_read(&self, chat_id: &str, message_id: &str) -> Result<(), Error> {
        let legacy = self
            .threads
            .lock()
            .expect("threads lock")
            .get(chat_id)
            .cloned()
            .filter(|id| !id.is_empty())
            .ok_or_else(|| Error::Session(format!("open chat {chat_id} before marking it read")))?;
        let _: serde_json::Value = self
            .graphql(
                api::MARK_READ,
                &api::MarkReadVariables {
                    metadata: api::MarkReadMetadata {
                        ig_thread_igid: &legacy,
                    },
                    data: api::MarkReadData {
                        item_id: message_id,
                        message_id,
                    },
                },
            )
            .await?;
        Ok(())
    }

    /// Uploads a file as the web client's resumable upload does, and
    /// returns its `media_id`, the `attachment_fbid` a media send takes.
    pub async fn upload(&self, upload: &Upload) -> Result<String, Error> {
        self.stopped()?;
        let requests = self.requests()?;
        let (consumer, param, value) = match upload.kind {
            UploadKind::Image => ("messenger_image", "image_type", "FILE_ATTACHMENT"),
            UploadKind::Video => ("messenger_video", "video_type", "FILE_ATTACHMENT"),
            UploadKind::File => ("messenger_file", "file_type", "FILE_ATTACHMENT"),
            UploadKind::Voice => ("messenger_audio", "audio_type", "fb_voice_message"),
        };
        let mut url = Url::parse(&format!(
            "https://{}/{consumer}/{}",
            api::UPLOAD_HOST,
            uuid::Uuid::new_v4()
        ))
        .expect("upload URL");
        url.query_pairs_mut().extend_pairs(requests.params());
        let name: String = url::form_urlencoded::byte_serialize(upload.name.as_bytes()).collect();
        let mut headers = vec![
            ("referer", self.inbox_url().to_string()),
            ("x-entity-name", name.replace('+', "%20")),
            ("x-entity-type", upload.mime.clone()),
            ("x-entity-length", upload.data.len().to_string()),
            ("offset", "0".to_owned()),
            ("ig-u-ds-user-id", self.user_id()),
            (param, value.to_owned()),
        ];
        if upload.kind == UploadKind::Voice {
            headers.push((
                "waveform_data",
                serde_json::json!({"amplitudes": [], "sampling_freq": 10}).to_string(),
            ));
        }
        let response = self
            .http
            .send(
                wreq::Method::POST,
                url,
                Fetch::Api,
                &headers,
                Some(crate::meta::http::Body::Bytes {
                    content_type: "application/octet-stream".to_owned(),
                    data: upload.data.clone(),
                }),
            )
            .await?;
        self.save_cookies()?;
        if let Some(page) = required_action(&response.url, &response.body) {
            return self.heard(Err(Error::Checkpoint(page)));
        }
        if response.status != 200 {
            return Err(Error::Http(format!(
                "upload: {}: {}",
                response.status,
                String::from_utf8_lossy(&response.body[..response.body.len().min(300)])
            )));
        }
        let reply: api::Uploaded =
            serde_json::from_slice(crate::meta::graphql::strip_guard(&response.body))
                .map_err(|e| Error::Protocol(format!("upload reply: {e}")))?;
        reply
            .media_id()
            .ok_or_else(|| Error::Protocol("the upload named no media id".into()))
    }

    /// Uploads `upload` and sends it to `chat_id`, as a reply to
    /// `reply_to` when given. Returns the new message's id.
    pub async fn send_media(
        &self,
        chat_id: &str,
        upload: &Upload,
        reply_to: Option<&str>,
    ) -> Result<String, Error> {
        let media = self.upload(upload).await?;
        self.send_attachment(chat_id, &media, reply_to).await
    }

    /// Sends a file just uploaded.
    async fn send_attachment(
        &self,
        chat_id: &str,
        media: &str,
        reply_to: Option<&str>,
    ) -> Result<String, Error> {
        let otid = offline_threading_id();
        let data: api::SendMediaData = self
            .graphql(
                api::SEND_MEDIA,
                &api::SendMediaVariables {
                    attachment_fbid: media,
                    thread_id: chat_id,
                    offline_threading_id: &otid,
                    reply_to_message_id: reply_to,
                    forwarded_from_thread_id: None,
                    is_forwarded_from_own_message: None,
                },
            )
            .await?;
        Ok(data
            .xig_direct_media_send_with_slide_messaging_response
            .message_id)
    }

    /// Fetches a message's media (a `Media::url` or `preview`) from the
    /// CDN, as the page's `<img>` or `<audio>` does, without cookies.
    pub async fn download(&self, url: &str) -> Result<Vec<u8>, Error> {
        let url = Url::parse(url).map_err(|e| Error::Protocol(format!("bad media URL: {e}")))?;
        let response = self.http.get(url, Fetch::Media).await?;
        if !(200..300).contains(&response.status) {
            return Err(Error::Status {
                what: "media".into(),
                status: response.status,
            });
        }
        Ok(response.body)
    }

    /// Opens the live session from where the first chat page left off.
    pub async fn live(&self) -> Result<crate::live::Live, Error> {
        let position = self.live.lock().expect("live lock").position;
        self.live_from(
            position.ok_or_else(|| Error::Protocol("load the first chat page first".into()))?,
        )
        .await
    }

    /// Opens the live session from `position`: Instagram sends what changed
    /// since, or answers that it cannot (`Connection::Waiting`).
    pub async fn live_from(&self, position: Position) -> Result<crate::live::Live, Error> {
        let config = self.live.lock().expect("live lock").clone();
        if config.app_id.is_empty() {
            return Err(Error::Protocol("the page names no gateway app id".into()));
        }
        crate::live::Live::connect(
            &self.http,
            &self.gateway,
            crate::live::Params {
                app_id: config.app_id,
                igid: config.igid,
                device_id: config.device_id,
                region: config.region,
                seq_id: position.seq_id,
                snapshot_at_ms: position.snapshot_at_ms,
                doc_id: api::DELTAS.doc_id.to_owned(),
            },
        )
        .await
    }

    /// The next live changes as page-model events; `None` once the gateway
    /// closed (open a new session with `live`). A resnapshot reloads the
    /// chat list and reports `Connection::Waiting` so the caller re-reads.
    pub async fn updates(
        &self,
        live: &mut crate::live::Live,
    ) -> Result<Option<Vec<crate::model::LiveEvent>>, Error> {
        use crate::live::Update;
        use crate::model::{Connection, LiveEvent};
        let Some(updates) = live.next().await? else {
            return Ok(None);
        };
        let mut events = Vec::new();
        // Chats whose messages this batch read again for a reaction: each
        // is read once, however many of its reactions changed.
        let mut read = HashMap::new();
        for update in updates {
            match update {
                Update::Subscribed | Update::Caught => events.push(LiveEvent::Connection {
                    state: Connection::Ready,
                }),
                Update::Resnapshot => events.push(LiveEvent::Connection {
                    state: Connection::Waiting,
                }),
                Update::Mutation(value) => {
                    let mutation: api::Mutation = match serde_json::from_value(value) {
                        Ok(m) => m,
                        Err(e) => {
                            tracing::warn!(error = %e, "unreadable live change");
                            continue;
                        }
                    };
                    events.extend(self.events_from(mutation, &mut read).await?);
                }
            }
        }
        Ok(Some(events))
    }

    /// A message a change brings, unless it only repeats a reaction.
    fn said(
        &self,
        thread_fbid: &str,
        message: &api::SlideMessage,
    ) -> Result<Option<crate::model::LiveEvent>, Error> {
        if message.is_reaction_log() {
            return Ok(None);
        }
        let mut people = self.people()?;
        let message = convert::message_from(message, thread_fbid, &mut people);
        self.keep_people(people);
        Ok(Some(crate::model::LiveEvent::Message {
            message: Box::new(message),
        }))
    }

    /// A change as events: what changed of a chat comes before the line
    /// that tells of it.
    async fn events_from(
        &self,
        mutation: api::Mutation,
        read: &mut HashMap<String, Vec<crate::model::Message>>,
    ) -> Result<Vec<crate::model::LiveEvent>, Error> {
        use crate::model::{ChatChange, LiveEvent};
        let (chat_id, change, line) = match mutation {
            api::Mutation::SlideUQPPThreadName {
                thread_fbid,
                thread_name,
                message,
            } => {
                let name = thread_name.unwrap_or_default();
                (thread_fbid, Some(ChatChange::Named(name)), message)
            }
            api::Mutation::SlideUQPPThreadImage {
                thread_fbid,
                thread_image,
                message,
            } => {
                let picture = thread_image.and_then(|image| image.uri);
                let picture = picture.filter(|uri| !uri.is_empty());
                (thread_fbid, Some(ChatChange::Picture(picture)), message)
            }
            api::Mutation::SlideUQPPParticipantsAddedToGroupThread {
                thread_fbid,
                thread,
                message,
            } => {
                let users = thread
                    .and_then(|node| node.as_ig_direct_thread)
                    .map(|thread| thread.users)
                    .unwrap_or_default();
                let mut people = self.people()?;
                for user in &users {
                    people.learn(user);
                }
                self.keep_people(people);
                let me = self.user_id();
                let came = users.iter().filter(|user| user.id != me);
                let came: Vec<_> = came.map(convert::user_from).collect();
                let change = (!came.is_empty()).then_some(ChatChange::Came(came));
                (thread_fbid, change, message)
            }
            api::Mutation::SlideUQPPParticipantLeftGroupThread {
                thread_fbid,
                left_participant_fbid,
                message,
            } => {
                let people = self.people()?;
                let left = left_participant_fbid.map(|who| people.user_id(&who));
                (thread_fbid, left.map(ChatChange::Left), message)
            }
            api::Mutation::SlideUQPPChangeMuteSettings {
                thread_fbid,
                is_muted_now,
            } => (thread_fbid, Some(ChatChange::Muted(is_muted_now)), None),
            api::Mutation::SlideUQPPPinnedThread {
                thread_fbid,
                is_pinned,
            } => (thread_fbid, Some(ChatChange::Pinned(is_pinned)), None),
            api::Mutation::SlideUQPPUpdateThreadTheme {
                thread_fbid,
                theme_data,
            } => {
                let theme = theme_data.and_then(|theme| theme.theme_id);
                (thread_fbid, Some(ChatChange::Themed(theme)), None)
            }
            api::Mutation::SlideUQPPGenericMapAdminsKeyMutation {
                thread_fbid,
                message,
            } => (thread_fbid, Some(ChatChange::Admins), message),
            other => return Ok(self.event_from(other, read).await?.into_iter().collect()),
        };
        let line = match line {
            Some(line) => self.said(&chat_id, &line)?,
            None => None,
        };
        let change = change.map(|change| LiveEvent::Chat { chat_id, change });
        Ok(change.into_iter().chain(line).collect())
    }

    async fn event_from(
        &self,
        mutation: api::Mutation,
        read: &mut HashMap<String, Vec<crate::model::Message>>,
    ) -> Result<Option<crate::model::LiveEvent>, Error> {
        use crate::model::LiveEvent;
        Ok(match mutation {
            api::Mutation::SlideUQPPNewMessage {
                thread_fbid,
                message,
            } => self.said(&thread_fbid, &message)?,
            api::Mutation::SlideUQPPEditMessage {
                thread_fbid,
                message_id,
                text_body,
            } => thread_fbid.map(|chat_id| LiveEvent::Edited {
                chat_id,
                message_id,
                text: text_body.unwrap_or_default(),
            }),
            api::Mutation::SlideUQPPDeleteMessage {
                thread_fbid,
                message_id,
            } => Some(LiveEvent::Deleted {
                chat_id: thread_fbid,
                message_id,
            }),
            api::Mutation::SlideUQPPCreateReaction {
                thread_fbid,
                message_id,
            }
            | api::Mutation::SlideUQPPDeleteReaction {
                thread_fbid,
                message_id,
            } => {
                // The change names one reaction; the event carries the
                // message's full list, so its chat is read again: but only
                // a chat somebody may be looking at, as the chat list shows
                // no reactions.
                if !self
                    .shown
                    .lock()
                    .expect("shown lock")
                    .contains(&thread_fbid)
                {
                    return Ok(None);
                }
                if !read.contains_key(&thread_fbid) {
                    let messages = match self.history(&thread_fbid, None, 40).await {
                        Ok(page) => page.messages,
                        Err(error @ (Error::LoggedOut(_) | Error::Checkpoint(_))) => {
                            return Err(error)
                        }
                        // The messages of this batch count more than one
                        // chat's reactions.
                        Err(error) => {
                            diag!("reading a reaction failed: {}", error.kind());
                            Vec::new()
                        }
                    };
                    read.insert(thread_fbid.clone(), messages);
                }
                read[&thread_fbid]
                    .iter()
                    .find(|m| m.id == message_id)
                    .map(|m| LiveEvent::Reactions {
                        chat_id: thread_fbid,
                        message_id,
                        reactions: m.reactions.clone(),
                    })
            }
            api::Mutation::SlideUQPPReadReceipt {
                thread_fbid,
                read_receipt,
            } => {
                let people = self.people()?;
                Some(LiveEvent::Read {
                    chat_id: thread_fbid,
                    user_id: people.user_id(&read_receipt.participant_fbid),
                    date: read_receipt
                        .watermark_timestamp_ms
                        .parse::<i64>()
                        .unwrap_or(0)
                        / 1000,
                })
            }
            api::Mutation::SlideUQPPMarkRead {
                thread_fbid,
                read_timestamp_ms,
            } => Some(LiveEvent::Read {
                chat_id: thread_fbid,
                user_id: self.user_id(),
                date: read_timestamp_ms.parse::<i64>().unwrap_or(0) / 1000,
            }),
            // `false` comes along with every read, also one that leaves
            // newer messages unread: `SlideUQPPMarkRead` tells the two apart.
            api::Mutation::SlideUQPPIGMarkThreadUnread {
                thread_fbid,
                marked_as_unread,
            } => marked_as_unread.then_some(LiveEvent::MarkedUnread {
                chat_id: thread_fbid,
            }),
            api::Mutation::SlideUQPPPinUnpinMessage {
                thread_fbid,
                pinned_messages,
                unpinned_messages,
            } => Some(LiveEvent::Pins {
                chat_id: thread_fbid,
                pinned: pinned_messages.unwrap_or_default(),
                unpinned: unpinned_messages.unwrap_or_default(),
            }),
            // `events_from` has the changes of a chat itself.
            _ => None,
        })
    }

    /// A query's raw `data`, for development tools.
    pub async fn graphql_raw(
        &self,
        operation: Operation,
        variables: &serde_json::Value,
    ) -> Result<serde_json::Value, Error> {
        self.graphql(operation, variables).await
    }
}
