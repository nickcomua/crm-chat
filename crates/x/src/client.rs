//! An account of X's direct messages.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crm_chat_account_kit::model::{Chat, Message};
use crm_chat_account_kit::{
    async_trait, files, Accounts, Client, DeleteScope, End, Features, Hub, Identity, OutFile,
    Outgoing, Protocol, Sent,
};
use crm_chat_core::{
    Activity, BioRule, MediaKind, MemberPage, One, Person, PersonAction, PhotoPage, Reach, Relation,
};
use crm_chat_network::paste::Wanted;
use crm_chat_network::{Error, LoginKind, LoginPage, Result, WindowLogin};
use crm_chat_web_session::{now, Session};
use futures::StreamExt;
use serde_json::{json, Value};
use tokio::sync::{watch, Notify};
use url::Url;
use uuid::Uuid;

use crate::convert::{self, after, list_of, moment, text_of, time_of};
use crate::web::{self, Failed, Sites, Web, CHAT_ONLY};
use crate::xchat;

pub const LOGIN_PAGE: &str = "https://x.com/i/flow/login";
/// Whose cookies are the session.
pub const COOKIE_SITE: &str = "x.com";

/// X takes pictures up to 5 MB, moving ones to 15 MB and videos to 512 MB;
/// it says itself when one is too large.
const UPLOAD_LIMIT: u64 = 512_000_000;
/// Pages of older chats fetched after the login.
const OLDER_PAGES: usize = 3;
/// Between two looks for news, in seconds: this, and up to this much again.
const LOOK: u32 = 60;
/// X Chat's conversations are listed this often, in seconds.
const LIST_LOCKED: u32 = 900;
/// How long after the person last did something in a chat its events are
/// listened to, in seconds.
const WATCHED: i64 = 600;

const CURSOR: &str = "cursor";
const LISTED: &str = "xchat";

// Changes and questions of the web client, by their names and hashes there.
const REACT: (&str, &str) = ("VyDyV9pC2oZEj6g52hgnhA", "useDMReactionMutationAddMutation");
const UNREACT: (&str, &str) = (
    "bV_Nim3RYHsaJwMkTXJ6ew",
    "useDMReactionMutationRemoveMutation",
);
const TYPE: (&str, &str) = ("HL96-xZ3Y81IEzAdczDokg", "useTypingNotifierMutation");
const DELETE: (&str, &str) = ("BJ6DtxA2llfjnRoRjaiIiw", "DMMessageDeleteMutation");
const LOCKED: (&str, &str) = ("CXJ0arxEfWa5ey3fpUd0zQ", "GetInitialXChatPageQuery");

/// What the web client asks for with every question about messages.
const WITH: [(&str, &str); 24] = [
    ("nsfw_filtering_enabled", "false"),
    ("filter_low_quality", "false"),
    ("include_quality", "all"),
    ("include_profile_interstitial_type", "1"),
    ("include_blocking", "1"),
    ("include_blocked_by", "1"),
    ("include_can_dm", "1"),
    ("skip_status", "1"),
    ("dm_secret_conversations_enabled", "false"),
    ("krs_registration_enabled", "false"),
    ("cards_platform", "Web-12"),
    ("include_cards", "1"),
    ("include_ext_alt_text", "true"),
    ("include_quote_count", "true"),
    ("include_reply_count", "1"),
    ("tweet_mode", "extended"),
    ("dm_users", "true"),
    ("include_groups", "true"),
    ("include_inbox_timelines", "true"),
    ("include_ext_media_color", "true"),
    ("supports_reactions", "true"),
    ("supports_edit", "true"),
    ("include_conversation_info", "true"),
    (
        "ext",
        "mediaColor,altText,mediaStats,highlightedLabel,voiceInfo,editControl",
    ),
];

static FEATURES: Features = Features {
    login: &[LoginKind::Window, LoginKind::Keys],
    // X takes voice messages only as videos, and no other files.
    sendable: &[MediaKind::Photo, MediaKind::Video, MediaKind::Animation],
    upload_limit: Some(UPLOAD_LIMIT),
    edit: false,
    // X hides a message from this account only.
    delete: Some(DeleteScope::Me),
    typing: true,
    // Notifications of the conversation are switched off at X.
    mute: true,
    archive: false,
    read_receipts: true,
    delivery_receipts: false,
    // For this account only, as X's "Delete conversation".
    delete_chat: true,
    // Strangers' conversations are X's message requests.
    requests: true,
    // Found by X's typeahead, followed and blocked as on their profile.
    people: true,
    // The picture someone has now, large: X keeps no earlier ones.
    photos: true,
    group_members: true,
    own_bio: Some(BioRule::lines(160)),
    ..Features::NONE
};

/// The accounts, each in a directory of `root`.
pub fn accounts(root: impl Into<PathBuf>) -> Accounts<X> {
    Accounts::new(root, X::default())
}

pub struct X {
    pub(crate) sites: Sites,
    /// What the waits are counted in.
    pub(crate) second: Duration,
}

impl Default for X {
    fn default() -> Self {
        Self {
            sites: Sites::default(),
            second: Duration::from_secs(1),
        }
    }
}

#[async_trait]
impl Protocol for X {
    fn network(&self) -> crm_chat_core::Network {
        crm_chat_core::Network::X
    }

    /// A private conversation's id is both users' ids.
    fn one(&self, user: &str, chat: &Chat) -> Option<One> {
        if chat.group {
            One::group(&chat.id)
        } else {
            One::with(chat.id.split('-').find(|one| *one != user)?)
        }
    }

    fn features(&self) -> &'static Features {
        &FEATURES
    }

    fn login_page(&self) -> Option<LoginPage> {
        Some(LoginPage {
            url: LOGIN_PAGE.to_owned(),
            cookie_sites: vec![COOKIE_SITE.to_owned()],
            storage: Vec::new(),
        })
    }

    fn pasted(&self) -> Option<Wanted> {
        let site = Url::parse(&self.sites.page).ok()?.host_str()?.to_owned();
        Some(Wanted {
            name: "X",
            page: format!("{}/home", self.sites.page.trim_end_matches('/')),
            site,
            needed: &["auth_token", "ct0", "twid"],
            also: &["kdt", "att", "guest_id", "lang"],
            host_only: &[],
        })
    }

    async fn finish_window(&self, dir: &Path, login: WindowLogin) -> Result<Option<Identity>> {
        let (Ok(at), Ok(site)) = (Url::parse(&login.url), Url::parse(&self.sites.page)) else {
            return Ok(None);
        };
        // Still logging in, or at one of X's checks.
        if at.host_str() != site.host_str()
            || web::login_page(at.path())
            || web::wants_the_person(at.path())
        {
            return Ok(None);
        }
        let hosts: Vec<&str> = [Some(COOKIE_SITE), site.host_str()]
            .into_iter()
            .flatten()
            .collect();
        let web = Web::new(
            self.sites.clone(),
            Session::new(login, &hosts),
            dir.to_owned(),
        )?;
        let Some(me) = web.me().filter(|_| web.has_login()) else {
            return Ok(None);
        };
        let mut answer = match web.get("inbox_initial_state", &WITH).await {
            Ok(answer) => answer,
            Err(Failed::LoggedOut) => return Ok(None),
            Err(failed) => return Err(failed.into()),
        };
        let user = answer["inbox_initial_state"]["users"][&me].take();
        web.save()?;
        Ok(Some(Identity {
            title: match (convert::name_of(&user), text_of(&user, "screen_name")) {
                ("", _) => "X".to_owned(),
                (name, "") => name.to_owned(),
                (name, handle) => format!("{name} (@{handle})"),
            },
            me,
            reach: Reach::by_username(text_of(&user, "screen_name")),
        }))
    }

    async fn open(&self, dir: &Path, hub: Hub) -> Result<Arc<dyn Client>> {
        let session = Session::load(dir)?;
        // A login from before the name was kept by itself has it in its title.
        let (_, name) = hub.title().rsplit_once(" (@").unwrap_or_default();
        if let (true, Some(name)) = (hub.reach() == Reach::default(), name.strip_suffix(')')) {
            hub.know_reach(Reach::by_username(name))?;
        }
        Ok(Arc::new(Online {
            web: Web::new(self.sites.clone(), session, dir.to_owned())?,
            hub,
            second: self.second,
            behind: Notify::new(),
            doubt: AtomicBool::new(false),
            typed: AtomicI64::new(0),
            watched: watch::Sender::new(None),
            stopped: watch::Sender::new(None),
        }))
    }
}

struct Online {
    web: Web,
    hub: Hub,
    second: Duration,
    /// There is news: X is asked at once.
    behind: Notify,
    /// X said that the login is over. Believed when it says so again.
    doubt: AtomicBool,
    /// When X was last told that this person types.
    typed: AtomicI64,
    /// The chat the person last did something in, and until when it is
    /// listened to.
    watched: watch::Sender<Option<(String, i64)>>,
    /// How something the person did was stopped, for the connection.
    stopped: watch::Sender<Option<Failed>>,
}

/// Adds `more` to what is asked for with every question.
fn with<'a>(more: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    more.iter().copied().chain(WITH).collect()
}

fn topics(chat: &str) -> String {
    format!("/dm_update/{chat},/dm_typing/{chat}")
}

fn user_key(id: &str) -> String {
    format!("user/{id}")
}

/// The id X gives the conversation of two people.
fn one_to_one(me: &str, other: &str) -> String {
    let number = |id: &str| id.parse::<u64>().unwrap_or(0);
    if number(me) <= number(other) {
        format!("{me}-{other}")
    } else {
        format!("{other}-{me}")
    }
}

/// What X's web client sends with a change of who is followed or blocked.
const RELATED: [(&str, &str); 6] = [
    ("include_profile_interstitial_type", "1"),
    ("include_blocking", "1"),
    ("include_blocked_by", "1"),
    ("include_followed_by", "1"),
    ("include_can_dm", "1"),
    ("skip_status", "1"),
];

impl Online {
    // The connection.

    /// Asks for news: at once, now and then, and when an event tells of it.
    async fn look(&self) -> Failed {
        loop {
            match self.sync().await {
                Ok(()) => {
                    self.doubt.store(false, Ordering::Relaxed);
                    self.hub.ready();
                }
                Err(Failed::Tired(seconds)) => {
                    let seconds = u32::try_from(seconds.clamp(1, 3600)).unwrap_or(3600);
                    tokio::time::sleep(self.second * seconds).await;
                    continue;
                }
                Err(failed) => return failed,
            }
            // Not at the same moment each time.
            let more = u32::from_str_radix(&files::random_hex(4), 16).unwrap_or(0) % (LOOK + 1);
            tokio::select! {
                () = tokio::time::sleep(self.second * (LOOK + more)) => {}
                () = self.behind.notified() => {
                    // Several events come together.
                    tokio::time::sleep(self.second).await;
                }
            }
        }
    }

    async fn sync(&self) -> Result<(), Failed> {
        let cursor = self.hub.kept(CURSOR).filter(|cursor| !cursor.is_empty());
        if let Some(cursor) = cursor {
            let more = with(&[("cursor", &cursor)]);
            let mut answer = self.web.get("user_updates", &more).await?;
            // After a long absence X begins anew.
            let whole = answer["inbox_initial_state"].take();
            if whole.is_object() {
                return self.begin(&whole).await;
            }
            let news = &answer["user_events"];
            self.take(news, true).await?;
            return Ok(self.go_on(news)?);
        }
        let mut answer = self.web.get("inbox_initial_state", &WITH).await?;
        self.begin(&answer["inbox_initial_state"].take()).await
    }

    fn go_on(&self, news: &Value) -> Result<()> {
        match text_of(news, "cursor") {
            "" => Ok(()),
            cursor => self.hub.keep(CURSOR, cursor),
        }
    }

    /// Takes the first page of the inbox, and a few older ones.
    async fn begin(&self, inbox: &Value) -> Result<(), Failed> {
        self.take(inbox, false).await?;
        let timeline = &inbox["inbox_timelines"]["trusted"];
        let mut more = text_of(timeline, "status") == "HAS_MORE";
        let mut oldest = text_of(timeline, "min_entry_id").to_owned();
        for _ in 0..OLDER_PAGES {
            if !more || oldest.is_empty() {
                break;
            }
            tokio::time::sleep(self.second).await;
            let asked = with(&[("max_id", &oldest)]);
            let mut page = self.web.get("inbox_timeline/trusted", &asked).await?;
            let page = page["inbox_timeline"].take();
            self.take(&page, false).await?;
            let next = text_of(&page, "min_entry_id");
            more = text_of(&page, "status") == "HAS_MORE" && after(&oldest, next);
            next.clone_into(&mut oldest);
        }
        // Only now: what broke halfway is asked for again.
        Ok(self.go_on(inbox)?)
    }

    /// Listens to the chat the person is in: its events tell of news sooner,
    /// and of typing.
    async fn listen(&self) -> Failed {
        let mut watched = self.watched.subscribe();
        loop {
            let chat = match watched.borrow_and_update().clone() {
                Some((chat, until)) if until > now() => Some(chat),
                _ => None,
            };
            let Some(chat) = chat else {
                if watched.changed().await.is_err() {
                    return Failed::Other("X is not listened to".to_owned());
                }
                continue;
            };
            let other = async {
                loop {
                    let still = watched
                        .borrow_and_update()
                        .as_ref()
                        .is_some_and(|(now_in, until)| *now_in == chat && *until > now());
                    if !still {
                        return;
                    }
                    let _ = tokio::time::timeout(self.second * 30, watched.changed()).await;
                }
            };
            let failed = tokio::select! {
                () = other => continue,
                failed = self.hear(&chat) => failed,
            };
            match failed {
                Err(failed @ (Failed::LoggedOut | Failed::Action(_))) => return failed,
                Err(failed) => tracing::debug!("a chat is not heard: {}", Error::from(failed)),
                Ok(()) => {}
            }
            // The looks go on meanwhile.
            tokio::time::sleep(self.second * 30).await;
        }
    }

    async fn hear(&self, chat: &str) -> Result<(), Failed> {
        let topics = topics(chat);
        let mut answer = self.web.listen(&topics).await?.bytes_stream();
        let mut held = Vec::new();
        let mut session = String::new();
        let mut every = self.second * 25;
        let mut renewed = tokio::time::Instant::now();
        loop {
            let piece = tokio::select! {
                piece = answer.next() => piece.transpose().map_err(web::unreachable)?,
                () = tokio::time::sleep_until(renewed + every), if !session.is_empty() => {
                    self.web.renew(&session, &topics).await?;
                    renewed = tokio::time::Instant::now();
                    continue;
                }
            };
            let Some(piece) = piece else {
                return Ok(());
            };
            held.extend_from_slice(&piece);
            while let Some(end) = held.iter().position(|byte| *byte == b'\n') {
                let line: Vec<u8> = held.drain(..=end).collect();
                let Some(data) = line.strip_prefix(b"data:") else {
                    continue;
                };
                let said: Value = serde_json::from_slice(data).unwrap_or_default();
                let said = &said["payload"];
                let config = &said["config"];
                if let Some(id) = config["session_id"].as_str() {
                    id.clone_into(&mut session);
                    if let Some(millis) = config["heartbeat_millis"].as_u64() {
                        let seconds = u32::try_from(millis / 1000).unwrap_or(25).clamp(5, 300);
                        every = self.second * seconds;
                    }
                }
                if said["dm_update"].is_object() {
                    self.behind.notify_one();
                }
                let who = text_of(&said["dm_typing"], "user_id");
                if !who.is_empty() && who != self.hub.me() {
                    let chat = text_of(&said["dm_typing"], "conversation_id");
                    self.hub.typing(chat, who, Activity::Typing);
                }
            }
            if held.len() > 1 << 20 {
                return Err(Failed::Other("X sent an endless event".to_owned()));
            }
        }
    }

    /// The person is in this chat.
    fn watch(&self, chat: &str) {
        let next = Some((chat.to_owned(), now() + WATCHED));
        self.watched.send_replace(next);
    }

    // X Chat.

    async fn list_locked(&self) -> Failed {
        // The older messages come first: most chats are known then.
        tokio::time::sleep(self.second * 5).await;
        loop {
            match self.locked().await {
                Err(failed @ (Failed::LoggedOut | Failed::Action(_))) => return failed,
                Err(failed) => tracing::debug!("X Chat is not listed: {}", Error::from(failed)),
                Ok(()) => {}
            }
            tokio::time::sleep(self.second * LIST_LOCKED).await;
        }
    }

    /// Lists the conversations of X Chat, with who wrote last and when.
    async fn locked(&self) -> Result<(), Failed> {
        let mut answer = self.web.ask(LOCKED.0, LOCKED.1, &xchat::question()).await?;
        let page = answer["get_initial_chat_page"].take();
        // What was there at the first look is not news.
        let looked = self.hub.kept(LISTED).is_some();
        for item in list_of(&page, "items") {
            let detail = &item["conversation_detail"];
            let id = xchat::id(detail);
            let notes = xchat::notes(item);
            let Some(last) = notes.last() else {
                continue;
            };
            if id.is_empty() {
                continue;
            }
            let mut photo = None;
            let mut names = Vec::new();
            let mut people = Vec::new();
            for (person, name, picture) in xchat::people(detail) {
                self.hub.person(&person, &name)?;
                people.push(person.clone());
                if person == self.hub.me() {
                    continue;
                }
                names.push(name);
                if !picture.is_empty() {
                    let source = json!({ "url": convert::picture(&picture) });
                    let key = format!("person/{person}");
                    photo = Some(self.hub.file(&key, "photo.jpg", &source)?);
                }
            }
            let known = self.hub.find_chat(&id)?;
            let group = detail["group_metadata"].is_object() || names.len() > 1;
            let locked = notes.iter().any(|note| note.text == xchat::LOCKED);
            self.hub.chat(&id, |row| {
                if known.is_none() {
                    row.group = group;
                    row.read_in = if looked { 0 } else { last.at };
                    row.extra = json!({ "only": true });
                }
                if row.title.is_empty() {
                    // The names of groups are encrypted too.
                    row.title = match names.join(", ") {
                        none if none.is_empty() => "X Chat group".to_owned(),
                        names => names,
                    };
                }
                if !row.group {
                    row.photo = photo.or(row.photo);
                }
                if detail["is_muted"] == true {
                    row.muted = true;
                }
                row.date = row.date.max(last.at);
                row.extra["locked"] = json!(locked);
                if !people.is_empty() {
                    row.extra["people"] = json!(people);
                }
            })?;
            for note in notes {
                if self.hub.find_message(&id, &note.id)?.is_some() {
                    continue;
                }
                let mine = note.sender == self.hub.me();
                let message = Message {
                    id: note.id,
                    chat: id.clone(),
                    at: note.at,
                    outgoing: mine,
                    sender: note.sender,
                    text: note.text,
                    ..Message::default()
                };
                let read = known.as_ref().map_or(0, |row| row.read_in);
                if looked && (mine || message.at > read) {
                    self.hub.message(message, None)?;
                } else {
                    self.hub.old_message(message)?;
                }
            }
        }
        self.hub.keep(LISTED, "1")?;
        Ok(())
    }

    fn told(&self, chat: &str, key: &str) -> bool {
        let row = self.hub.find_chat(chat).ok().flatten();
        row.is_some_and(|row| row.extra[key] == true)
    }

    // People.

    /// Keeps what X said of someone, for their profile. What it leaves out
    /// stays as X said it before: not every answer has all of a person.
    fn know(&self, id: &str, user: &Value) -> Result<()> {
        let Some(said) = user.as_object().filter(|_| !id.is_empty()) else {
            return Ok(());
        };
        let mut all = match self.known(id) {
            Some(Value::Object(old)) => old,
            _ => serde_json::Map::new(),
        };
        all.extend(said.clone());
        self.hub
            .keep(&user_key(id), &Value::Object(all).to_string())
    }

    fn known(&self, id: &str) -> Option<Value> {
        let kept = self.hub.kept(&user_key(id))?;
        serde_json::from_str(&kept).ok()
    }

    /// Someone as X last told of them.
    fn someone(&self, user: &Value) -> Result<Person> {
        let id = match text_of(user, "id_str") {
            "" => user["id"]
                .as_u64()
                .map(|id| id.to_string())
                .unwrap_or_default(),
            id => id.to_owned(),
        };
        let picture = text_of(user, "profile_image_url_https");
        let photo = if picture.is_empty() {
            None
        } else {
            let source = json!({ "url": convert::picture(picture) });
            Some(
                self.hub
                    .file(&format!("person/{id}"), "photo.jpg", &source)?,
            )
        };
        let relation = if id == self.hub.me() {
            Relation::Me
        } else if user["blocking"] == true {
            Relation::Blocked
        } else if user["following"] == true {
            Relation::Following
        } else if user["follow_request_sent"] == true {
            Relation::Asked
        } else {
            Relation::None
        };
        let actions = match relation {
            Relation::Me => Vec::new(),
            Relation::Blocked => vec![PersonAction::Unblock],
            Relation::Following => vec![PersonAction::Unfollow, PersonAction::Block],
            Relation::Asked => vec![PersonAction::Cancel, PersonAction::Block],
            _ => vec![PersonAction::Follow, PersonAction::Block],
        };
        let chat = one_to_one(self.hub.me(), &id);
        let screen = text_of(user, "screen_name");
        Ok(Person {
            name: convert::name_of(user).to_owned(),
            username: screen.to_owned(),
            bio: convert::bio(user),
            photo,
            link: if screen.is_empty() {
                String::new()
            } else {
                format!("https://x.com/{screen}")
            },
            relation,
            actions,
            chat_id: self.hub.find_chat(&chat)?.map(|_| chat),
            private: user["protected"] == true,
            user: id,
            ..Person::default()
        })
    }
    // What X tells.

    /// Keeps people, conversations and what happened in them.
    async fn take(&self, news: &Value, new: bool) -> Result<(), Failed> {
        if let Some(users) = news["users"].as_object() {
            for (id, user) in users {
                self.know(id, user)?;
                self.hub.person(id, convert::name_of(user))?;
                let name = text_of(user, "screen_name");
                if id == self.hub.me() && !name.is_empty() {
                    self.hub.know_reach(Reach::by_username(name))?;
                }
                let picture = text_of(user, "profile_image_url_https");
                if !picture.is_empty() {
                    let source = json!({ "url": convert::picture(picture) });
                    self.hub
                        .file(&format!("person/{id}"), "photo.jpg", &source)?;
                }
            }
        }
        if let Some(conversations) = news["conversations"].as_object() {
            for (id, conversation) in conversations {
                self.list(id, conversation)?;
            }
        }
        let mut entries: Vec<(&str, &Value)> = list_of(news, "entries")
            .iter()
            .filter_map(|entry| entry.as_object()?.iter().next())
            .map(|(kind, entry)| (kind.as_str(), entry))
            .collect();
        entries.sort_by_key(|(_, entry)| text_of(entry, "id").parse::<u64>().unwrap_or(0));
        for (kind, entry) in entries {
            self.happened(kind, entry, new).await?;
        }
        Ok(())
    }

    fn list(&self, id: &str, conversation: &Value) -> Result<()> {
        // X hides these requests from the person too.
        let known = self.hub.find_chat(id)?;
        if known.is_none() && conversation["low_quality"] == true {
            return Ok(());
        }
        let me = self.hub.me();
        let people = list_of(conversation, "participants")
            .iter()
            .map(|one| text_of(one, "user_id"));
        let others: Vec<&str> = people.filter(|id| *id != me).collect();
        let names: Vec<String> = others
            .iter()
            .filter_map(|id| self.hub.name_of(id))
            .collect();
        let photo = match others[..] {
            [other] => self.hub.find_file(&format!("person/{other}"))?,
            _ => None,
        };
        self.hub.chat(id, |row| {
            let locked = row.extra["locked"].take();
            let people = row.extra["people"].take();
            convert::chat(row, conversation, me, &names);
            if locked == true {
                row.extra["locked"] = locked;
            }
            if row.extra["people"].is_null() {
                row.extra["people"] = people;
            }
            if !row.group {
                row.photo = photo.or(row.photo);
            }
        })
    }

    /// Learns of a chat an event names first; `false` when it is one X
    /// hides.
    async fn acquaint(&self, chat: &str) -> Result<bool, Failed> {
        if self.hub.find_chat(chat)?.is_some_and(|row| !row.left) {
            return Ok(true);
        }
        self.ask_for(chat).await?;
        Ok(self.hub.find_chat(chat)?.is_some_and(|row| !row.left))
    }

    /// Lists a chat as X has it now, with the people in it.
    async fn ask_for(&self, chat: &str) -> Result<(), Failed> {
        let path = format!("conversation/{chat}");
        let asked = with(&[("context", "FETCH_DM_CONVERSATION")]);
        let mut answer = self.web.get(&path, &asked).await?;
        let page = answer["conversation_timeline"].take();
        // The messages in it come as events, or when the chat is opened.
        for (id, user) in page["users"].as_object().into_iter().flatten() {
            self.hub.person(id, convert::name_of(user))?;
            self.know(id, user)?;
        }
        for (id, conversation) in page["conversations"].as_object().into_iter().flatten() {
            self.list(id, conversation)?;
        }
        Ok(())
    }

    async fn happened(&self, kind: &str, entry: &Value, new: bool) -> Result<(), Failed> {
        let hub = &self.hub;
        let chat = text_of(entry, "conversation_id");
        match kind {
            "message" => {
                let shown = if new {
                    self.acquaint(chat).await?
                } else {
                    hub.find_chat(chat)?.is_some()
                };
                let Some(message) = convert::message(hub, entry)?.filter(|_| shown) else {
                    return Ok(());
                };
                let read = hub.find_chat(chat)?.map_or(0, |row| row.read_in);
                let known = hub.find_message(chat, &message.id)?.is_some();
                if new && !known && (message.outgoing || message.at > read) {
                    hub.message(message, None)?;
                } else {
                    hub.old_message(message)?;
                }
            }
            "message_edit" => {
                let data = &entry["message_data"];
                let id = match text_of(data, "id") {
                    "" => text_of(entry, "id"),
                    id => id,
                };
                let (text, entities) = convert::words(data);
                hub.edited(chat, id, &text, entities)?;
            }
            "reaction_create" | "reaction_delete" => {
                let emoji = convert::emoji(entry);
                let given = (kind == "reaction_create" && !emoji.is_empty()).then_some(emoji);
                let (id, who) = (text_of(entry, "message_id"), text_of(entry, "sender_id"));
                hub.reaction(chat, id, who, given)?;
            }
            "message_delete" => {
                let gone: Vec<String> = list_of(entry, "messages")
                    .iter()
                    .map(|one| text_of(one, "message_id").to_owned())
                    .collect();
                hub.deleted(chat, &gone)?;
            }
            "conversation_read" if hub.find_chat(chat)?.is_some() => {
                // Only this account's own marks are told so.
                let at = moment(text_of(entry, "last_read_event_id"));
                hub.chat(chat, |row| row.read_in = row.read_in.max(at))?;
            }
            "remove_conversation" if hub.find_chat(chat)?.is_some() => {
                hub.chat(chat, |row| row.left = true)?;
            }
            "conversation_name_update" if hub.find_chat(chat)?.is_some() => {
                let name = text_of(entry, "conversation_name");
                hub.chat(chat, |row| name.clone_into(&mut row.title))?;
            }
            "trust_conversation" if hub.find_chat(chat)?.is_some() => {
                hub.chat(chat, |row| {
                    row.extra["asks"] = json!(false);
                    row.request = false;
                })?;
            }
            "participants_leave" => {
                let me = list_of(entry, "participants")
                    .iter()
                    .any(|one| text_of(one, "user_id") == hub.me());
                if me && hub.find_chat(chat)?.is_some() {
                    hub.chat(chat, |row| row.left = true)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    // What the person does.

    /// Passes a refusal on. When X wants the person first, or has ended the
    /// login, the connection stops too, and with it all further calls.
    fn done<T>(&self, done: Result<T, Failed>) -> Result<T> {
        if let Err(failed @ (Failed::LoggedOut | Failed::Action(_))) = &done {
            self.stopped.send_replace(Some(failed.clone()));
        }
        Ok(done?)
    }

    /// Waits until something the person did was stopped.
    async fn trouble(&self) -> Failed {
        let mut stopped = self.stopped.subscribe();
        let found = stopped.wait_for(Option::is_some).await;
        let failed = found.ok().and_then(|failed| failed.clone());
        self.stopped.send_replace(None);
        failed.unwrap_or(Failed::LoggedOut)
    }

    async fn uploaded(&self, file: &OutFile) -> Result<String, Failed> {
        let category = match (file.kind, file.mime.as_str()) {
            (_, "image/gif") => "dm_gif",
            (MediaKind::Photo, _) => "dm_image",
            _ => "dm_video",
        };
        self.web
            .upload(category, &file.mime, &file.bytes, self.second)
            .await
    }

    async fn post(&self, message: &Outgoing) -> Result<Sent, Failed> {
        let chat = message.chat.as_str();
        if self.told(chat, "locked") || self.told(chat, "only") {
            return Err(Failed::Other(xchat::CLOSED.to_owned()));
        }
        if self.told(chat, "closed") {
            let why = "X does not take messages in this conversation";
            return Err(Failed::Other(why.to_owned()));
        }
        // Answering someone's request is accepting it.
        if self.told(chat, "asks") {
            self.web
                .post(&format!("conversation/{chat}/accept"), &[])
                .await?;
            self.hub.chat(chat, |row| {
                row.extra["asks"] = json!(false);
                row.request = false;
            })?;
        }
        let mut body = json!({
            "conversation_id": chat,
            "recipient_ids": false,
            "request_id": Uuid::new_v4().to_string(),
            "text": message.text,
            "cards_platform": "Web-12",
            "include_cards": 1,
            "include_quote_count": true,
            "dm_users": false,
        });
        if let Some(original) = &message.reply {
            body["reply_to_dm_id"] = json!(original.id);
        }
        if let Some(file) = &message.file {
            body["media_id"] = json!(self.uploaded(file).await?);
        }
        let asked = [
            ("include_ext_alt_text", "true"),
            ("include_reply_count", "1"),
            ("tweet_mode", "extended"),
            ("include_groups", "true"),
            ("include_inbox_timelines", "true"),
            ("supports_reactions", "true"),
            ("supports_edit", "true"),
        ];
        let answer = self.web.write(&asked, &body).await?;
        let made = list_of(&answer, "entries")
            .iter()
            .map(|entry| &entry["message"])
            .find(|made| !text_of(made, "id").is_empty())
            .ok_or_else(|| Failed::Other("X did not confirm the message".to_owned()))?;
        let id = text_of(made, "id");
        Ok(Sent {
            id: id.to_owned(),
            at: match time_of(made, "time") {
                0 => moment(id),
                time => time,
            },
            pending: false,
            link: None,
            expires: None,
            extra: Value::Null,
        })
    }
}

#[async_trait]
impl Client for Online {
    async fn run(&self) -> End {
        self.hub.updating();
        let failed = tokio::select! {
            failed = self.look() => failed,
            failed = self.listen() => failed,
            failed = self.list_locked() => failed,
            failed = self.trouble() => failed,
        };
        match failed {
            Failed::LoggedOut if self.doubt.swap(true, Ordering::Relaxed) => End::LoggedOut,
            Failed::Action(page) => End::ActionRequired { page },
            failed if failed.is(CHAT_ONLY) => End::Refused(Error::from(failed).to_string()),
            failed => End::Lost(Error::from(failed).to_string()),
        }
    }

    async fn send(&self, message: Outgoing) -> Result<Sent> {
        self.watch(&message.chat);
        self.done(self.post(&message).await)
    }

    async fn read(&self, chat: &str, newest: &Message, _: &[Message]) -> Result<()> {
        self.watch(chat);
        // X Chat's marks are signed with keys this app does not have.
        if self.told(chat, "only") || self.told(chat, "locked") {
            return Ok(());
        }
        let fields = [
            ("conversationId", chat),
            ("last_read_event_id", newest.id.as_str()),
        ];
        let path = format!("conversation/{chat}/mark_read");
        self.done(self.web.post(&path, &fields).await).map(drop)
    }

    async fn react(&self, message: &Message, emoji: &str, add: bool) -> Result<()> {
        if self.told(&message.chat, "only") {
            return Err(Error::new(xchat::CLOSED));
        }
        let (id, name) = if add { REACT } else { UNREACT };
        let with = json!({
            "conversationId": message.chat,
            "messageId": message.id,
            "reactionTypes": ["Emoji"],
            "emojiReactions": [emoji],
        });
        self.done(self.web.change(id, name, with).await).map(drop)
    }

    async fn delete(&self, messages: &[Message], _: bool) -> Result<()> {
        for message in messages {
            // What X Chat has is taken off this device only.
            if !self.told(&message.chat, "only") {
                let with = json!({
                    "messageId": message.id,
                    "requestId": Uuid::new_v4().to_string(),
                });
                self.done(self.web.change(DELETE.0, DELETE.1, with).await)?;
            }
            self.hub
                .deleted(&message.chat, std::slice::from_ref(&message.id))?;
        }
        Ok(())
    }

    async fn typing(&self, chat: &str, activity: Activity) -> Result<()> {
        self.watch(chat);
        let at = now();
        if activity != Activity::Typing
            || at - self.typed.load(Ordering::Relaxed) < 5
            || self.told(chat, "only")
            || self.told(chat, "locked")
        {
            return Ok(());
        }
        self.typed.store(at, Ordering::Relaxed);
        let with = json!({ "conversationId": chat });
        self.done(self.web.change(TYPE.0, TYPE.1, with).await)
            .map(drop)
    }

    async fn set_muted(&self, chat: &str, muted: bool) -> Result<()> {
        let path = if muted {
            format!("conversation/{chat}/disable_notifications")
        } else {
            format!("conversation/{chat}/enable_notifications")
        };
        self.done(self.web.post(&path, &[]).await).map(drop)
    }

    /// X's "Delete conversation": gone for this account; the others keep it.
    async fn delete_chat(&self, chat: &str, everyone: bool) -> Result<()> {
        if everyone {
            return Err(Error::new("X deletes a conversation for you only"));
        }
        let path = format!("conversation/{chat}/delete");
        self.done(self.web.post(&path, &WITH).await).map(drop)
    }

    /// Accepting is X's "Accept"; turning down is its "Delete".
    async fn answer_request(&self, chat: &str, accept: bool) -> Result<()> {
        let path = if accept {
            format!("conversation/{chat}/accept")
        } else {
            format!("conversation/{chat}/delete")
        };
        self.done(self.web.post(&path, &[]).await)?;
        if accept {
            self.hub.chat(chat, |row| {
                row.extra["asks"] = json!(false);
                row.request = false;
            })?;
        }
        Ok(())
    }

    /// The people X's box for a new message suggests.
    async fn find_people(&self, query: &str) -> Result<Vec<Person>> {
        let asked = [
            ("q", query),
            ("src", "compose_message"),
            ("result_type", "users"),
        ];
        let answer = self.done(self.web.get_api("search/typeahead", &asked).await)?;
        let mut found = Vec::new();
        for user in list_of(&answer, "users") {
            let id = text_of(user, "id_str");
            self.hub.person(id, convert::name_of(user))?;
            self.know(id, user)?;
            let known = self.known(id);
            found.push(self.someone(known.as_ref().unwrap_or(user))?);
        }
        Ok(found)
    }

    async fn person(&self, user: &str) -> Result<Person> {
        let known = self
            .known(user)
            .ok_or_else(|| Error::new("X has not shown this person here yet"))?;
        self.someone(&known)
    }

    /// As X has them now; of a chat only X Chat has, as it was last listed.
    async fn group_members(&self, chat: &str, _from: Option<&str>) -> Result<MemberPage> {
        if !self.told(chat, "only") {
            self.done(self.ask_for(chat).await)?;
        }
        let row = self.hub.find_chat(chat)?;
        let people = row.map(|mut row| row.extra["people"].take());
        let people: Vec<String> = people
            .and_then(|people| serde_json::from_value(people).ok())
            .filter(|people: &Vec<String>| !people.is_empty())
            .ok_or_else(|| Error::new("X did not say who is in this group"))?;
        let mut members = self.hub.members(&people)?;
        for member in &mut members {
            if let Some(known) = self.known(&member.person.user) {
                member.person = self.someone(&known)?;
            }
        }
        Ok(MemberPage::whole(members))
    }

    /// As X last told of this account: it comes with every conversation.
    async fn own_bio(&self) -> Result<String> {
        let me = self
            .known(self.hub.me())
            .ok_or_else(|| Error::new("X has not shown this account's profile here yet"))?;
        Ok(convert::bio(&me))
    }

    /// The profile's form. What is not named in it stays as it is.
    async fn set_own_bio(&self, text: &str) -> Result<()> {
        let fields = [("description", text)];
        let answer = self.done(self.web.post_api("account/update_profile", &fields).await)?;
        let me = self.hub.me();
        let mut known = self.known(me).unwrap_or_else(|| json!({}));
        // The links in it as X shortened them, where it says so.
        known["description"] = match answer["description"].as_str() {
            Some(description) => json!(description),
            None => json!(text),
        };
        known["entities"]["description"] = answer["entities"]["description"].clone();
        self.know(me, &known)
    }

    async fn user_of_chat(&self, chat: &str) -> Result<Option<String>> {
        let me = self.hub.me();
        let row = self.hub.find_chat(chat)?;
        if row.is_none_or(|row| row.group) {
            return Ok(None);
        }
        Ok(chat.split('-').find(|one| *one != me).map(str::to_owned))
    }

    /// Follows, blocks and the rest, as on their profile.
    async fn relate(&self, user: &str, action: PersonAction, _: &str) -> Result<Person> {
        let path = match action {
            PersonAction::Follow => "friendships/create",
            PersonAction::Unfollow => "friendships/destroy",
            PersonAction::Cancel => "friendships/cancel",
            PersonAction::Block => "blocks/create",
            PersonAction::Unblock => "blocks/destroy",
            _ => return Err(Error::new("X has no such thing to do about someone")),
        };
        let mut fields = RELATED.to_vec();
        fields.push(("user_id", user));
        let answer = self.done(self.web.post_api(path, &fields).await)?;
        let mut known = self.known(user).unwrap_or_else(|| answer.clone());
        if let (Value::Object(known), Value::Object(answer)) = (&mut known, &answer) {
            known.extend(answer.clone());
        }
        // X answers with the person as they were before.
        let private = known["protected"] == true;
        let flags = match action {
            PersonAction::Follow => (!private, private, false),
            PersonAction::Block => (false, false, true),
            _ => (false, false, false),
        };
        known["following"] = json!(flags.0);
        known["follow_request_sent"] = json!(flags.1);
        known["blocking"] = json!(flags.2);
        self.know(user, &known)?;
        self.someone(&known)
    }

    /// The chat with someone: X makes it with the first message, under the
    /// id it gives every conversation of two.
    async fn person_chat(&self, user: &str) -> Result<String> {
        let chat = one_to_one(self.hub.me(), user);
        if self.hub.find_chat(&chat)?.is_some() {
            return Ok(chat);
        }
        let name = self.hub.name_of(user);
        let photo = self.hub.find_file(&format!("person/{user}"))?;
        self.hub.chat(&chat, |row| {
            row.title = name.unwrap_or_else(|| "Someone on X".to_owned());
            row.photo = photo;
            row.quiet = true;
        })?;
        Ok(chat)
    }

    /// The picture someone has now, at the size X keeps it.
    async fn profile_photos(&self, user: &str, from: Option<&str>) -> Result<PhotoPage> {
        let picture = self
            .known(user)
            .map(|known| text_of(&known, "profile_image_url_https").to_owned())
            .unwrap_or_default();
        // X's egg is no photo.
        if from.is_some() || picture.is_empty() || picture.contains("default_profile") {
            return Ok(PhotoPage::default());
        }
        let url = picture.replace("_normal.", ".");
        let name = url.rsplit('/').next().unwrap_or_default();
        let key = format!("photo/{user}/{name}");
        let photo = self
            .hub
            .photo_of(user, &key, &json!({ "url": url }), (0, 0))?;
        Ok(PhotoPage {
            photos: vec![photo],
            next: None,
        })
    }

    async fn history(&self, chat: &str, before: Option<&Message>) -> Result<bool> {
        self.watch(chat);
        if self.told(chat, "only") {
            return Ok(false);
        }
        // A message of X Chat's has another kind of id: its time will do.
        let oldest = before.map(|message| match message.id.parse::<u64>() {
            Ok(_) => message.id.clone(),
            Err(_) => convert::id_at(message.at),
        });
        let mut asked = with(&[("context", "FETCH_DM_CONVERSATION_HISTORY")]);
        asked.extend(oldest.as_deref().map(|id| ("max_id", id)));
        let path = format!("conversation/{chat}");
        let mut answer = self.done(self.web.get(&path, &asked).await)?;
        let page = answer["conversation_timeline"].take();
        self.done(self.take(&page, false).await)?;
        Ok(text_of(&page, "status") == "HAS_MORE")
    }

    async fn download(&self, source: &Value) -> Result<Vec<u8>> {
        Ok(self.web.fetch(text_of(source, "url")).await?)
    }

    async fn logout(&self) -> Result<()> {
        Ok(self.web.logout().await?)
    }

    async fn close(&self) {
        if let Err(error) = self.web.close() {
            tracing::warn!("the login's cookies were not saved: {error}");
        }
    }
}
