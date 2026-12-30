//! An account of LinkedIn's messaging.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crm_chat_account_kit::model::{Chat, Message};
use crm_chat_account_kit::{
    async_trait, crowd, files, Accounts, Client, DeleteScope, End, Features, Hub, Identity,
    OutFile, Outgoing, Protocol, Sent,
};
use crm_chat_core::{
    Activity, Entity, MediaKind, MemberPage, One, Person, PhotoPage, Reach, Relation,
};
use crm_chat_network::paste::Wanted;
use crm_chat_network::{Error, LoginKind, LoginPage, Result, WindowLogin};
use crm_chat_web_session::{now, Session};
use serde_json::{json, Value};
use tokio::sync::{watch, Notify};
use url::Url;
use uuid::Uuid;

use crate::convert::{self, list_of, text_of, time_of};
use crate::stream::{Heard, Stream};
use crate::urn;
use crate::web::{self, quoted, Beat, Failed, Web, SITE};

pub const LOGIN_PAGE: &str = "https://www.linkedin.com/login";
/// Whose cookies are the session.
pub const COOKIE_SITE: &str = "www.linkedin.com";

/// LinkedIn takes files up to 20 MB in a message.
const UPLOAD_LIMIT: u64 = 20_000_000;

// LinkedIn's own queries, by their names in its web client.
const CHATS: &str = "messengerConversations.0d5e6781bbee71c3e51c8843c6519f48";
const CHATS_SINCE: &str = "messengerConversations.74c17e85611b60b7ba2700481151a316";
const CHATS_PAGE: &str = "messengerConversations.9501074288a12f3ae9e3c7ea243bccbf";
const MESSAGES: &str = "messengerMessages.d8ea76885a52fd5dc5c317078ab7c977";

const CONVERSATIONS: &str = "voyagerMessagingDashMessengerConversations";
const SENT: &str = "voyagerMessagingDashMessengerMessages";
const RECEIVED: &str = "voyagerMessagingDashMessengerMessageDeliveryAcknowledgements";

/// Pages of older chats fetched after the login, of 20 each.
const OLDER_PAGES: usize = 3;
const PAGE: usize = 20;
/// After an absence: chats whose missed messages are fetched, and the pages
/// of each. What is beyond comes when the chat is opened.
const MISSED_CHATS: usize = 20;
const MISSED_PAGES: usize = 5;
/// The messaging page is opened again after this many seconds.
const PAGE_AGE: i64 = 24 * 60 * 60;

const TOKEN: &str = "sync";
const OPENED: &str = "page";
/// The version it said then.
const VERSION: &str = "version";

static FEATURES: Features = Features {
    login: &[LoginKind::Window, LoginKind::Keys],
    // LinkedIn takes a voice message only as AAC, which this app does not
    // record.
    sendable: &[
        MediaKind::Photo,
        MediaKind::Video,
        MediaKind::Animation,
        MediaKind::Audio,
        MediaKind::Document,
    ],
    upload_limit: Some(UPLOAD_LIMIT),
    edit: true,
    delete: Some(DeleteScope::Own),
    typing: true,
    mute: true,
    archive: false,
    read_receipts: true,
    delivery_receipts: false,
    // LinkedIn's "Mark as unread".
    mark_unread: true,
    // For this account only, as LinkedIn's "Delete conversation".
    delete_chat: true,
    // Message requests: conversations LinkedIn keeps pending.
    requests: true,
    // Those in the conversations, as LinkedIn describes them there. Finding
    // others and inviting them is not here yet (docs/plans/networks-features.md).
    people: true,
    // The picture someone has now: LinkedIn shows no earlier ones.
    photos: true,
    group_members: true,
    whole_history: true,
    // "Ann named the group" and the like (`convert::said`).
    drops_lines: true,
    ..Features::NONE
};

/// The accounts, each in a directory of `root`.
pub fn accounts(root: impl Into<PathBuf>) -> Accounts<LinkedIn> {
    Accounts::new(root, LinkedIn::default())
}

pub struct LinkedIn {
    pub(crate) site: String,
    /// What the waits are counted in.
    pub(crate) second: Duration,
}

impl Default for LinkedIn {
    fn default() -> Self {
        Self {
            site: SITE.to_owned(),
            second: Duration::from_secs(1),
        }
    }
}

#[async_trait]
impl Protocol for LinkedIn {
    fn network(&self) -> crm_chat_core::Network {
        crm_chat_core::Network::LinkedIn
    }

    fn one(&self, _: &str, chat: &Chat) -> Option<One> {
        if chat.group {
            One::group(&chat.id)
        } else {
            One::with(chat.extra["with"].as_str()?)
        }
    }

    fn blocks(&self) -> bool {
        false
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
        let site = Url::parse(&self.site)
            .ok()?
            .host_str()?
            .trim_start_matches("www.")
            .to_owned();
        Some(Wanted {
            name: "LinkedIn",
            page: format!("{}/feed/", self.site.trim_end_matches('/')),
            site,
            needed: &["li_at", "JSESSIONID"],
            also: &[
                "bcookie", "bscookie", "lidc", "liap", "li_rm", "li_mc", "lang", "timezone",
            ],
            host_only: &[],
        })
    }

    async fn finish_window(&self, dir: &Path, login: WindowLogin) -> Result<Option<Identity>> {
        let (Ok(at), Ok(site)) = (Url::parse(&login.url), Url::parse(&self.site)) else {
            return Ok(None);
        };
        // Still logging in, or at one of LinkedIn's checks.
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
        let web = Web::new(&self.site, Session::new(login, &hosts), dir.to_owned())?;
        if !web.has_login() {
            return Ok(None);
        }
        let who = match web.get("/voyager/api/me").await {
            Ok(who) => who,
            Err(Failed::LoggedOut) => return Ok(None),
            Err(failed) => return Err(failed.into()),
        };
        let profile = &who["miniProfile"];
        let me = [
            text_of(profile, "dashEntityUrn"),
            text_of(profile, "entityUrn"),
        ]
        .into_iter()
        .find(|name| !name.is_empty())
        .map(|name| urn::id(name).to_owned())
        .ok_or_else(|| Error::new("LinkedIn did not say whose account this is"))?;
        let name = format!(
            "{} {}",
            text_of(profile, "firstName"),
            text_of(profile, "lastName")
        );
        web.save()?;
        Ok(Some(Identity {
            title: match name.trim() {
                "" => "LinkedIn".to_owned(),
                name => name.to_owned(),
            },
            me,
            reach: reach_of(profile),
        }))
    }

    async fn open(&self, dir: &Path, hub: Hub) -> Result<Arc<dyn Client>> {
        let session = Session::load(dir)?;
        Ok(Arc::new(Online {
            web: Web::new(&self.site, session, dir.to_owned())?,
            hub,
            second: self.second,
            behind: Notify::new(),
            doubt: AtomicBool::new(false),
            stopped: watch::Sender::new(None),
            typed: AtomicI64::new(0),
        }))
    }
}

struct Online {
    web: Web,
    hub: Hub,
    second: Duration,
    /// Something changed that no event told in full: the chats are asked for.
    behind: Notify,
    /// A call was told the login is over, or was led to a check. Only the
    /// messaging page decides.
    doubt: AtomicBool,
    /// How something the person did was stopped, for the connection.
    stopped: watch::Sender<Option<Failed>>,
    /// When LinkedIn was last told that this person types.
    typed: AtomicI64,
}

fn end(failed: Failed) -> End {
    match failed {
        Failed::LoggedOut => End::LoggedOut,
        Failed::Action(page) => End::ActionRequired { page },
        failed => End::Lost(Error::from(failed).to_string()),
    }
}

/// The address of the page of whoever the profile is.
fn reach_of(profile: &Value) -> Reach {
    let address = match text_of(profile, "publicIdentifier") {
        "" => String::new(),
        name => format!("linkedin.com/in/{name}"),
    };
    Reach {
        address,
        ..Reach::default()
    }
}

/// The items of an answer, under whichever name the query has.
fn items(answer: &mut Value, name: &str) -> Vec<Value> {
    match answer[name]["elements"].take() {
        Value::Array(all) => all,
        _ => Vec::new(),
    }
}

/// The chat a message or a receipt belongs to.
fn chat_of(message: &Value) -> Option<&str> {
    [
        text_of(&message["conversation"], "entityUrn"),
        text_of(message, "conversationUrn"),
        text_of(message, "backendConversationUrn"),
    ]
    .into_iter()
    .find(|name| !name.is_empty())
    .map(urn::id)
}

fn member_key(id: &str) -> String {
    format!("member/{id}")
}

impl Online {
    fn mailbox(&self) -> String {
        urn::profile(self.hub.me())
    }

    /// The name of a kept message at LinkedIn.
    fn name_of(&self, message: &Message) -> String {
        urn::message(self.hub.me(), convert::whole(&message.id))
    }

    fn conversation(&self, chat: &str) -> String {
        urn::conversation(self.hub.me(), chat)
    }

    // The connection.

    /// Opens the messaging page when it is time, or in doubt of the login.
    async fn arrive(&self) -> Result<(), Failed> {
        let last = self.hub.kept(OPENED).and_then(|at| at.parse().ok());
        let fresh = last.is_some_and(|at: i64| (0..PAGE_AGE).contains(&(now() - at)));
        let version = self.hub.kept(VERSION);
        if let (Some(version), true, false) = (version, fresh, self.doubt.load(Ordering::Relaxed)) {
            self.web.be(version);
            return Ok(());
        }
        self.web.open().await?;
        self.doubt.store(false, Ordering::Relaxed);
        self.hub.keep(VERSION, &self.web.version())?;
        self.hub.keep(OPENED, &now().to_string())?;
        if self.hub.reach() == Reach::default() {
            // A login from before it was kept. Without it the account works
            // all the same.
            match self.web.get("/voyager/api/me").await {
                Ok(who) => self.hub.know_reach(reach_of(&who["miniProfile"]))?,
                Err(Failed::LoggedOut) => return Err(Failed::LoggedOut),
                Err(_) => tracing::info!("the page's address was not told"),
            }
        }
        Ok(())
    }

    async fn listen(&self) -> Failed {
        let mut session = Uuid::new_v4().to_string();
        loop {
            let opened = tokio::time::Instant::now();
            let answer = match self.web.listen(&session).await {
                Ok(answer) => answer,
                Err(failed) => return failed,
            };
            let failed = tokio::select! {
                failed = self.hear(Stream::new(answer)) => failed,
                failed = self.beat(&session) => Some(failed),
            };
            match failed {
                Some(failed) => return failed,
                // LinkedIn ends the answer now and then; one it ends at
                // once is a broken connection.
                None if opened.elapsed() < self.second * 30 => {
                    return Failed::Other("LinkedIn ended the connection".to_owned())
                }
                None => {
                    session = Uuid::new_v4().to_string();
                    tokio::time::sleep(self.second * 2).await;
                }
            }
        }
    }

    /// Passes the events on; `None` when LinkedIn ended the answer.
    async fn hear(&self, mut stream: Stream) -> Option<Failed> {
        loop {
            match stream.next().await {
                Ok(Some(heard)) => {
                    if let Err(failed) = self.happened(heard).await {
                        if matches!(failed, Failed::LoggedOut | Failed::Action(_)) {
                            return Some(failed);
                        }
                        tracing::warn!("an event was not kept: {}", Error::from(failed));
                    }
                }
                Ok(None) => return None,
                Err(failed) => return Some(failed),
            }
        }
    }

    /// The heartbeats show the account as active: an account that stays
    /// hidden sends none, and ends those it was sending.
    async fn beat(&self, session: &str) -> Failed {
        let mut hidden = self.hub.hidden();
        let mut beating = false;
        loop {
            let hide = *hidden.borrow_and_update();
            let beat = match (hide, beating) {
                (false, false) => Some(Beat::First),
                (false, true) => Some(Beat::Further),
                (true, true) => Some(Beat::Last),
                (true, false) => None,
            };
            if let Some(beat) = beat {
                match self.web.beat(session, &self.mailbox(), beat).await {
                    Err(failed @ (Failed::LoggedOut | Failed::Action(_))) => return failed,
                    Err(failed) => {
                        tracing::debug!("a heartbeat was not taken: {}", Error::from(failed));
                    }
                    Ok(()) => beating = beat != Beat::Last,
                }
            }
            tokio::select! {
                // One that was not taken is said again, the last one too.
                () = tokio::time::sleep(self.second * 60) => {}
                _ = hidden.changed() => {}
            }
        }
    }

    async fn upkeep(&self) -> Failed {
        loop {
            self.behind.notified().await;
            // Several changes come together.
            tokio::time::sleep(self.second).await;
            if let Err(failed) = self.sync().await {
                return failed;
            }
        }
    }

    // Chats.

    /// Keeps a conversation, with the people in it.
    fn list(&self, conversation: &Value) -> Result<()> {
        let chat = urn::id(text_of(conversation, "entityUrn")).to_owned();
        if chat.is_empty() {
            return Ok(());
        }
        let mut others = Vec::new();
        let mut photo = None;
        let people = list_of(conversation, "conversationParticipants");
        for one in people {
            let (id, name) = (convert::person(one), convert::name_of(one));
            if id.is_empty() {
                continue;
            }
            if !name.is_empty() {
                self.hub.person(&id, &name)?;
            }
            if let Some(url) = convert::picture(one) {
                let source = json!({ "url": url });
                let file = self
                    .hub
                    .file(&format!("person/{id}"), "photo.jpg", &source)?;
                if id != self.hub.me() {
                    photo = Some(file);
                }
            }
            if one["participantType"]["member"].is_object() {
                self.hub.keep(&member_key(&id), &one.to_string())?;
            }
            if id != self.hub.me() {
                others.push((id, name));
            }
        }
        self.hub.chat(&chat, |row| {
            convert::chat(row, conversation, &others);
            row.extra["people"] = people.iter().map(convert::person).collect();
            if !row.group {
                row.photo = photo.or(row.photo);
                if let [(with, _)] = &others[..] {
                    row.extra["with"] = json!(with);
                }
            }
        })
    }

    fn lose(&self, chat: &str) -> Result<()> {
        if self.hub.find_chat(chat)?.is_some() {
            self.hub.chat(chat, |row| row.left = true)?;
        }
        Ok(())
    }

    /// Everything after the login; afterwards only what changed.
    async fn sync(&self) -> Result<(), Failed> {
        let mailbox = quoted(&self.mailbox());
        let since = self.hub.kept(TOKEN).filter(|token| !token.is_empty());
        let mut answer = match &since {
            Some(token) => {
                let with = [
                    ("mailboxUrn", mailbox.clone()),
                    ("syncToken", quoted(token)),
                ];
                match self.web.query(CHATS_SINCE, &with).await {
                    // A token too old to go on from: begin again next time.
                    Err(Failed::Refused(400, _)) => {
                        self.hub.keep(TOKEN, "")?;
                        return Err(Failed::Other("LinkedIn begins anew".to_owned()));
                    }
                    answer => answer?,
                }
            }
            None => {
                self.web
                    .query(CHATS, &[("mailboxUrn", mailbox.clone())])
                    .await?
            }
        };
        const NAME: &str = "messengerConversationsBySyncToken";
        let changed = items(&mut answer, NAME);
        let about = &answer[NAME]["metadata"];
        self.take_chats(&changed, since.is_some()).await?;
        for gone in list_of(about, "deletedUrns") {
            let name = match gone.as_str() {
                Some(name) => name,
                None => text_of(&gone["conversation"], "entityUrn"),
            };
            self.lose(urn::id(name))?;
        }
        if since.is_none() {
            self.older_chats(&mailbox).await?;
        }
        // Only now: what broke halfway is asked for again.
        let token = text_of(about, "newSyncToken");
        if !token.is_empty() {
            self.hub.keep(TOKEN, token)?;
        }
        self.hub.ready();
        Ok(())
    }

    async fn older_chats(&self, mailbox: &str) -> Result<(), Failed> {
        const NAME: &str = "messengerConversationsByCategoryQuery";
        let inbox =
            "(predicateUnions:List((conversationCategoryPredicate:(category:PRIMARY_INBOX))))";
        let mut cursor = String::new();
        for _ in 0..OLDER_PAGES {
            let mut with = vec![
                ("query", inbox.to_owned()),
                ("count", PAGE.to_string()),
                ("mailboxUrn", mailbox.to_owned()),
            ];
            if !cursor.is_empty() {
                with.push(("nextCursor", quoted(&cursor)));
            }
            let mut answer = self.web.query(CHATS_PAGE, &with).await?;
            let found = items(&mut answer, NAME);
            self.take_chats(&found, false).await?;
            let next = text_of(&answer[NAME]["metadata"], "nextCursor");
            if next.is_empty() || next == cursor || found.is_empty() {
                break;
            }
            next.clone_into(&mut cursor);
            tokio::time::sleep(self.second).await;
        }
        Ok(())
    }

    /// Keeps conversations with the latest message of each; with `missed`,
    /// also what came in them since the newest message held.
    async fn take_chats(&self, found: &[Value], missed: bool) -> Result<(), Failed> {
        let mut fetched = 0;
        for conversation in found {
            let chat = urn::id(text_of(conversation, "entityUrn"));
            if chat.is_empty() {
                continue;
            }
            // Junk mail and what LinkedIn put away are not in its inbox.
            let away = list_of(conversation, "categories")
                .iter()
                .any(|one| one == "SPAM" || one == "ARCHIVED");
            let before = self.hub.find_chat(chat)?;
            if away && before.is_none() {
                continue;
            }
            self.list(conversation)?;
            let mut latest: Vec<Value> = match &conversation["messages"]["elements"] {
                Value::Array(all) => all.clone(),
                _ => Vec::new(),
            };
            let held = before.as_ref().map_or(0, |row| row.date);
            let newest = latest.iter().map(|one| time_of(one, "deliveredAt")).max();
            let newest = newest
                .unwrap_or(0)
                .max(time_of(conversation, "lastActivityAt"));
            if missed && before.is_some() && newest > held && fetched < MISSED_CHATS {
                if fetched > 0 {
                    tokio::time::sleep(self.second).await;
                }
                fetched += 1;
                latest.extend(self.since(chat, held).await?);
            }
            self.take_in(chat, &latest, missed)?;
        }
        Ok(())
    }

    // Messages.

    /// A page of messages that ends before `at`.
    async fn page(&self, chat: &str, at: i64) -> Result<Vec<Value>, Failed> {
        let with = [
            ("deliveredAt", at.to_string()),
            ("conversationUrn", quoted(&self.conversation(chat))),
            ("countBefore", PAGE.to_string()),
            ("countAfter", "0".to_owned()),
        ];
        let mut answer = self.web.query(MESSAGES, &with).await?;
        Ok(items(&mut answer, "messengerMessagesByAnchorTimestamp"))
    }

    /// The messages of a chat after `held`.
    async fn since(&self, chat: &str, held: i64) -> Result<Vec<Value>, Failed> {
        let mut all = Vec::new();
        let mut before = now() * 1000 + 60_000;
        for turn in 0..MISSED_PAGES {
            if turn > 0 {
                tokio::time::sleep(self.second).await;
            }
            let page = self.page(chat, before).await?;
            let oldest = page.iter().map(|one| time_of(one, "deliveredAt")).min();
            let full = page.len() >= PAGE;
            all.extend(page);
            match oldest {
                Some(oldest) if full && oldest > held && oldest < before => before = oldest,
                _ => break,
            }
        }
        Ok(all)
    }

    /// Keeps messages LinkedIn gave; with `news`, the unread ones that were
    /// not held are told as new.
    fn take_in(&self, chat: &str, messages: &[Value], news: bool) -> Result<()> {
        let mut messages: Vec<&Value> = messages.iter().collect();
        messages.sort_by_key(|message| time_of(message, "deliveredAt"));
        messages.dedup_by_key(|message| text_of(message, "entityUrn"));
        let read = self.hub.find_chat(chat)?.map_or(0, |row| row.read_in);
        let mut rows = Vec::new();
        for message in messages {
            self.meet(message)?;
            let id = urn::id(text_of(message, "entityUrn"));
            let new = news
                && time_of(message, "deliveredAt") > read
                && self.hub.find_message(chat, id)?.is_none();
            if text_of(message, "messageBodyRenderFormat") == "RECALLED" {
                self.gone(chat, id)?;
                continue;
            }
            let made = convert::message(&self.hub, chat, message)?;
            rows.extend(made.into_iter().map(|row| (row, new)));
        }
        self.hub.batch(|batch| {
            for (row, new) in rows {
                batch.message(row, None, new)?;
            }
            Ok(())
        })
    }

    /// The name of a message's writer, where the message has it.
    fn meet(&self, message: &Value) -> Result<()> {
        let sender = &message["sender"];
        let name = convert::name_of(sender);
        if !name.is_empty() {
            self.hub.person(&convert::person(sender), &name)?;
        }
        Ok(())
    }

    /// Takes a message away, with its further files.
    fn gone(&self, chat: &str, id: &str) -> Result<()> {
        let mut ids = vec![id.to_owned()];
        for part in 1.. {
            let part = convert::part_id(id, part);
            if self.hub.find_message(chat, &part)?.is_none() {
                break;
            }
            ids.push(part);
        }
        self.hub.deleted(chat, &ids)
    }

    // People.

    /// What a conversation said of someone, when one did.
    fn member(&self, id: &str) -> Option<Value> {
        let kept = self.hub.kept(&member_key(id))?;
        serde_json::from_str(&kept).ok()
    }

    /// Someone as a conversation describes them.
    fn someone(&self, id: &str, participant: &Value) -> Result<Person> {
        let member = &participant["participantType"]["member"];
        let relation = if id == self.hub.me() {
            Relation::Me
        } else if text_of(member, "distance") == "DISTANCE_1" {
            Relation::Friend
        } else {
            Relation::None
        };
        let chat = self
            .hub
            .chats()?
            .into_iter()
            .find(|row| !row.group && !row.left && row.extra["with"] == id);
        Ok(Person {
            user: id.to_owned(),
            name: convert::name_of(participant),
            bio: text_of(&member["headline"], "text").to_owned(),
            photo: self.hub.find_file(&format!("person/{id}"))?,
            link: text_of(member, "profileUrl").to_owned(),
            relation,
            chat_id: chat.map(|row| row.id),
            ..Person::default()
        })
    }

    // Events.

    async fn happened(&self, heard: Heard) -> Result<(), Failed> {
        let hub = &self.hub;
        match heard {
            Heard::Connected | Heard::Chat(None) => self.behind.notify_one(),
            Heard::Chat(Some(conversation)) => {
                let chat = urn::id(text_of(&conversation, "entityUrn"));
                // An event may leave the people out.
                if list_of(&conversation, "conversationParticipants").is_empty() {
                    self.behind.notify_one();
                } else {
                    let known = hub.find_chat(chat)?.is_some();
                    self.list(&conversation)?;
                    if !known {
                        self.behind.notify_one();
                    }
                }
            }
            Heard::ChatGone(conversation) => {
                self.lose(urn::id(text_of(&conversation, "entityUrn")))?;
            }
            Heard::Message(message) => self.spoken(&message).await?,
            Heard::Seen(receipt) => {
                let message = &receipt["message"];
                let who = convert::person(&receipt["seenByParticipant"]);
                let Some(chat) = chat_of(message).filter(|_| !who.is_empty()) else {
                    return Ok(());
                };
                if hub.find_chat(chat)?.is_none() {
                    return Ok(());
                }
                let at = time_of(message, "deliveredAt").max(time_of(&receipt, "seenAt"));
                hub.chat(chat, |row| {
                    if who == hub.me() {
                        row.read_in = row.read_in.max(at);
                        row.unread = 0;
                    } else {
                        row.read_out = row.read_out.max(at);
                    }
                })?;
            }
            Heard::Reaction(reaction) => {
                let message = &reaction["message"];
                let id = urn::id(text_of(message, "entityUrn"));
                let who = convert::person(&reaction["actor"]);
                let emoji = text_of(&reaction["reactionSummary"], "emoji");
                let add = reaction["reactionAdded"] == true;
                let chat = match chat_of(message) {
                    Some(chat) => chat.to_owned(),
                    None => hub
                        .message_anywhere(id)?
                        .map_or(String::new(), |row| row.chat),
                };
                if emoji.is_empty() || who.is_empty() {
                    return Ok(());
                }
                let name = convert::name_of(&reaction["actor"]);
                if !name.is_empty() {
                    hub.person(&who, &name)?;
                }
                hub.reactions(&chat, id, |list| {
                    crowd::react(list, &who, hub.me(), emoji, add);
                })?;
            }
            Heard::Typing(typing) => {
                let who = convert::person(&typing["typingParticipant"]);
                let chat = urn::id(text_of(&typing["conversation"], "entityUrn"));
                if !who.is_empty() && who != hub.me() {
                    hub.typing(chat, &who, Activity::Typing);
                }
            }
            Heard::Other => {}
        }
        Ok(())
    }

    async fn spoken(&self, message: &Value) -> Result<(), Failed> {
        let Some(chat) = chat_of(message) else {
            return Ok(());
        };
        let id = urn::id(text_of(message, "entityUrn"));
        if text_of(message, "messageBodyRenderFormat") == "RECALLED" {
            return Ok(self.gone(chat, id)?);
        }
        if !convert::said(message) {
            return Ok(());
        }
        // A new chat: its people come with the chat itself.
        if self.hub.find_chat(chat)?.is_none_or(|row| row.left) {
            self.behind.notify_one();
        }
        self.meet(message)?;
        let old = self.hub.find_message(chat, id)?;
        if old.is_some() && text_of(message, "messageBodyRenderFormat") == "EDITED" {
            let (text, entities) = convert::words(message);
            return Ok(self.hub.edited(chat, id, &text, entities)?);
        }
        let rows = convert::message(&self.hub, chat, message)?;
        let theirs = rows.first().is_some_and(|row| !row.outgoing);
        for row in rows {
            self.hub.message(row, None)?;
        }
        // Also when a page fetched meanwhile had it first.
        if theirs {
            self.received(text_of(message, "entityUrn")).await;
        }
        Ok(())
    }

    /// Tells LinkedIn that a message has reached this device, as its web
    /// client does. The other side sees it as delivered.
    async fn received(&self, message: &str) {
        let body = json!({
            "messageUrns": [message],
            "clientId": "voyager-web",
            "deliveryMechanism": "REALTIME",
            "clientConsumedAt": now() * 1000,
        });
        let query = "action=sendDeliveryAcknowledgement";
        if let Err(failed) = self.act(RECEIVED, query, &body).await {
            tracing::debug!("a delivery was not told: {}", Error::from(failed));
        }
    }

    // What the person does.

    /// [`Web::act`]. When LinkedIn wants the person first, or has ended the
    /// login, the connection stops too, and with it all further calls.
    async fn act(&self, path: &str, query: &str, body: &Value) -> Result<Value, Failed> {
        let done = self.web.act(path, query, body).await;
        if let Err(failed @ (Failed::LoggedOut | Failed::Action(_))) = &done {
            self.stopped.send_replace(Some(failed.clone()));
        }
        done
    }

    /// Waits until a call of the person's was stopped.
    async fn trouble(&self) -> Failed {
        let mut stopped = self.stopped.subscribe();
        let found = stopped.wait_for(Option::is_some).await;
        let failed = found.ok().and_then(|failed| failed.clone());
        self.stopped.send_replace(None);
        failed.unwrap_or(Failed::LoggedOut)
    }

    /// Changes one thing with the name `urn` under `path`.
    async fn patch(&self, path: &str, urn: &str, set: Value) -> Result<(), Failed> {
        let path = format!("{path}/{}", quoted(urn));
        let body = json!({ "patch": { "$set": set } });
        self.act(&path, "", &body).await.map(drop)
    }

    async fn uploaded(&self, file: &OutFile) -> Result<Value, Failed> {
        let kind = match file.kind {
            MediaKind::Photo | MediaKind::Animation => "MESSAGING_PHOTO_ATTACHMENT",
            _ => "MESSAGING_FILE_ATTACHMENT",
        };
        let size = file.bytes.len();
        let asset = self
            .web
            .upload(kind, &file.name, &file.mime, file.bytes.clone())
            .await?;
        Ok(json!({ "file": {
            "assetUrn": asset, "byteSize": size, "mediaType": file.mime, "name": file.name,
        }}))
    }

    fn answered(&self, original: &Message) -> Value {
        json!({ "repliedMessageContent": {
            "originalSenderUrn": urn::participant(&original.sender),
            "originalSendAt": original.at,
            "originalMessageUrn": self.name_of(original),
            "messageBody": { "text": original.text },
        }})
    }

    async fn post(&self, message: &Outgoing) -> Result<Sent, Failed> {
        let chat = self.hub.find_chat(&message.chat)?;
        let extra = chat.map(|row: Chat| row.extra).unwrap_or_default();
        if extra["closed"] == true {
            let why = "LinkedIn does not take replies in this conversation";
            return Err(Failed::Other(why.to_owned()));
        }
        let mut parts = Vec::new();
        if let Some(original) = &message.reply {
            parts.push(self.answered(original));
        }
        if let Some(file) = &message.file {
            parts.push(self.uploaded(file).await?);
        }
        let mut body = json!({
            "message": {
                "body": { "text": message.text, "attributes": [] },
                "renderContentUnions": parts,
                "conversationUrn": self.conversation(&message.chat),
                "originToken": Uuid::new_v4().to_string(),
            },
            "mailboxUrn": self.mailbox(),
            // Sixteen characters of any kind, one for each byte.
            "trackingId": files::random_hex(16),
            "dedupeByClientGeneratedToken": false,
        });
        // Answering someone's request is accepting it, on LinkedIn too.
        if text_of(&extra, "state") == "PENDING" {
            body["conversationState"] = json!("ACCEPTED");
        }
        let answer = self.act(SENT, "action=createMessage", &body).await?;
        if text_of(&extra, "state") == "PENDING" {
            self.hub.chat(&message.chat, |row| {
                row.request = false;
                row.extra["state"] = json!("ACCEPTED");
            })?;
        }
        let made = &answer["value"];
        let id = urn::id(text_of(made, "entityUrn"));
        if id.is_empty() {
            let why = "LinkedIn did not confirm the message";
            return Err(Failed::Other(why.to_owned()));
        }
        Ok(Sent {
            id: id.to_owned(),
            at: time_of(made, "deliveredAt"),
            pending: false,
            link: None,
            expires: None,
            extra: Value::Null,
        })
    }

    async fn reaction(&self, message: &Message, emoji: &str, add: bool) -> Result<()> {
        let query = if add {
            "action=reactWithEmoji"
        } else {
            "action=unreactWithEmoji"
        };
        let body = json!({ "messageUrn": self.name_of(message), "emoji": emoji });
        self.act(SENT, query, &body).await?;
        Ok(())
    }
}

#[async_trait]
impl Client for Online {
    async fn run(&self) -> End {
        self.hub.updating();
        if let Err(failed) = self.arrive().await {
            return end(failed);
        }
        let failed = tokio::select! {
            failed = self.listen() => failed,
            failed = self.upkeep() => failed,
            failed = self.trouble() => failed,
        };
        if matches!(failed, Failed::LoggedOut | Failed::Action(_)) {
            self.doubt.store(true, Ordering::Relaxed);
        }
        // One refused call is no proof: the page is asked first.
        if failed == Failed::LoggedOut {
            return End::Lost("LinkedIn asks for the login again".to_owned());
        }
        end(failed)
    }

    async fn send(&self, message: Outgoing) -> Result<Sent> {
        Ok(self.post(&message).await?)
    }

    async fn read(&self, chat: &str, _: &Message, _: &[Message]) -> Result<()> {
        let name = self.conversation(chat);
        let query = format!("ids=List({})", quoted(&name));
        let body = json!({ "entities": { name: { "patch": { "$set": { "read": true } } } } });
        self.act(CONVERSATIONS, &query, &body).await?;
        Ok(())
    }

    async fn react(&self, message: &Message, emoji: &str, add: bool) -> Result<()> {
        if add {
            // The page gives one reaction a person: the new one replaces it.
            for old in message.reactions.iter().filter(|row| row.mine) {
                if old.emoji != emoji {
                    self.reaction(message, &old.emoji, false).await?;
                }
            }
        }
        self.reaction(message, emoji, add).await
    }

    async fn edit(&self, message: &Message, text: &str, _entities: &[Entity]) -> Result<()> {
        let set = json!({ "body": { "text": text } });
        self.patch(SENT, &self.name_of(message), set).await?;
        Ok(())
    }

    async fn delete(&self, messages: &[Message], _: bool) -> Result<()> {
        let mut done = HashSet::new();
        for message in messages {
            if !done.insert(convert::whole(&message.id)) {
                continue;
            }
            let body = json!({ "messageUrn": self.name_of(message) });
            self.act(SENT, "action=recall", &body).await?;
            self.gone(&message.chat, convert::whole(&message.id))?;
        }
        Ok(())
    }

    async fn typing(&self, chat: &str, activity: Activity) -> Result<()> {
        // LinkedIn's client tells it again every few seconds, not per key.
        let at = now();
        if activity != Activity::Typing || at - self.typed.load(Ordering::Relaxed) < 5 {
            return Ok(());
        }
        self.typed.store(at, Ordering::Relaxed);
        let body = json!({ "conversationUrn": self.conversation(chat) });
        self.act(CONVERSATIONS, "action=typing", &body).await?;
        Ok(())
    }

    async fn set_muted(&self, chat: &str, muted: bool) -> Result<()> {
        let status = if muted { "MUTE" } else { "ACTIVE" };
        let set = json!({ "notificationStatus": status });
        self.patch(CONVERSATIONS, &self.conversation(chat), set)
            .await?;
        Ok(())
    }

    /// LinkedIn's "Mark as unread"; a read mark ends it.
    async fn set_marked_unread(&self, chat: &str, unread: bool) -> Result<()> {
        if !unread {
            return Ok(());
        }
        let name = self.conversation(chat);
        let query = format!("ids=List({})", quoted(&name));
        let body = json!({ "entities": { name: { "patch": { "$set": { "read": false } } } } });
        self.act(CONVERSATIONS, &query, &body).await?;
        Ok(())
    }

    /// Gone for this account; the others keep it.
    async fn delete_chat(&self, chat: &str, everyone: bool) -> Result<()> {
        if everyone {
            return Err(Error::new("LinkedIn deletes a conversation for you only"));
        }
        let path = format!("{CONVERSATIONS}/{}", quoted(&self.conversation(chat)));
        let done = self.web.remove(&path).await;
        if let Err(failed @ (Failed::LoggedOut | Failed::Action(_))) = &done {
            self.stopped.send_replace(Some(failed.clone()));
        }
        done?;
        Ok(())
    }

    /// Accepting as LinkedIn's "Accept" does; turning down deletes the
    /// conversation, which tells the sender nothing.
    async fn answer_request(&self, chat: &str, accept: bool) -> Result<()> {
        if !accept {
            return self.delete_chat(chat, false).await;
        }
        let set = json!({ "state": "ACCEPTED" });
        self.patch(CONVERSATIONS, &self.conversation(chat), set)
            .await?;
        self.hub
            .chat(chat, |row| row.extra["state"] = json!("ACCEPTED"))
    }

    async fn find_people(&self, _: &str) -> Result<Vec<Person>> {
        Err(Error::new(
            "Finding people on LinkedIn is not here yet: open a conversation with them",
        ))
    }

    async fn person(&self, user: &str) -> Result<Person> {
        let member = self
            .member(user)
            .ok_or_else(|| Error::new("LinkedIn has not shown this person here yet"))?;
        self.someone(user, &member)
    }

    /// As LinkedIn last listed the conversation. A group listed before the
    /// app kept who is in it is asked for again, with all the others.
    async fn group_members(&self, chat: &str, _from: Option<&str>) -> Result<MemberPage> {
        let people = || -> Result<Vec<String>> {
            let row = self.hub.find_chat(chat)?;
            let people = row.map(|mut row| row.extra["people"].take());
            Ok(people
                .and_then(|people| serde_json::from_value(people).ok())
                .unwrap_or_default())
        };
        let mut found = people()?;
        if found.is_empty() {
            self.hub.keep(TOKEN, "")?;
            self.sync().await?;
            found = people()?;
        }
        if found.is_empty() {
            return Err(Error::new("LinkedIn did not say who is in this group"));
        }
        let mut members = self.hub.members(&found)?;
        for member in &mut members {
            if let Some(known) = self.member(&member.person.user) {
                member.person = self.someone(&member.person.user, &known)?;
            }
        }
        Ok(MemberPage::whole(members))
    }

    async fn user_of_chat(&self, chat: &str) -> Result<Option<String>> {
        let row = self.hub.find_chat(chat)?;
        Ok(row.and_then(|row| row.extra["with"].as_str().map(str::to_owned)))
    }

    /// The conversation with someone there is one with.
    async fn person_chat(&self, user: &str) -> Result<String> {
        let row = self
            .hub
            .chats()?
            .into_iter()
            .find(|row| !row.group && !row.left && row.extra["with"] == user);
        row.map(|row| row.id).ok_or_else(|| {
            Error::new(
                "Write to them first on LinkedIn: this app starts no conversations there yet",
            )
        })
    }

    /// The picture someone has now, the largest LinkedIn gives.
    async fn profile_photos(&self, user: &str, from: Option<&str>) -> Result<PhotoPage> {
        let found = self
            .member(user)
            .and_then(|member| convert::picture(&member));
        let (Some(url), None) = (found, from) else {
            return Ok(PhotoPage::default());
        };
        let name = url.rsplit('/').next().unwrap_or_default();
        let key = format!(
            "photo/{user}/{}",
            name.split('?').next().unwrap_or_default()
        );
        let photo = self
            .hub
            .photo_of(user, &key, &json!({ "url": url }), (0, 0))?;
        Ok(PhotoPage {
            photos: vec![photo],
            next: None,
        })
    }

    async fn history(&self, chat: &str, before: Option<&Message>) -> Result<bool> {
        let at = before.map_or(now() * 1000 + 60_000, |message| message.at);
        let page = self.page(chat, at).await.map_err(Error::from)?;
        self.take_in(chat, &page, false)?;
        Ok(page.len() >= PAGE)
    }

    async fn download(&self, source: &Value) -> Result<Vec<u8>> {
        match self.web.fetch(text_of(source, "url")).await {
            // The address ran out: the message has a new one.
            Err(Failed::Refused(..)) if source["id"].is_string() => {}
            other => return Ok(other?),
        }
        let page = self
            .page(text_of(source, "chat"), time_of(source, "at") + 1)
            .await
            .map_err(Error::from)?;
        let message = page
            .iter()
            .find(|one| urn::id(text_of(one, "entityUrn")) == text_of(source, "id"))
            .ok_or_else(|| Error::new("LinkedIn no longer has this file"))?;
        let part = usize::try_from(source["part"].as_u64().unwrap_or(0)).unwrap_or(0);
        let url = convert::address(message, part, source["still"] == true)
            .ok_or_else(|| Error::new("LinkedIn no longer has this file"))?;
        Ok(self.web.fetch(&url).await?)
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
