//! An account of Google Chat: its login, chats, messages and events.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use crm_chat_account_kit::model::{Chat, Message};
use crm_chat_account_kit::{
    async_trait, Accounts, Client, DeleteScope, End, Features, Hub, Identity, Outgoing, Protocol,
    Sent,
};
use crm_chat_core::{Activity, Entity, MediaKind, One, Person, PhotoPage, Reach, Relation};
use crm_chat_network::paste::Wanted;
use crm_chat_network::{Error, LoginKind, LoginPage, Result, WindowLogin};
use serde_json::{json, Value};
use tokio::sync::Notify;
use url::Url;

use crate::channel::{AsyncHeard, Channel};
use crate::convert;
use crate::session::Session;
use crate::web::{Failed, Hosts, Web};
use crate::wire::{self, GroupId, Header};

/// Where the login window opens.
pub const LOGIN_PAGE: &str =
    "https://accounts.google.com/ServiceLogin?continue=https%3A%2F%2Fchat.google.com%2Fu%2F0%2F";
/// The sites whose cookies the window hands over.
pub const COOKIE_SITES: [&str; 2] = ["chat.google.com", "accounts.google.com"];

const UPLOAD_LIMIT: u64 = 200_000_000;
/// Chats asked for.
const CHATS: i64 = 200;
/// Chats whose latest messages are fetched as the app connects; the others'
/// are when they are opened.
const FILLED: usize = 25;
/// Topics asked for: at first, then while messages missed are still not all
/// in.
const DEPTHS: [i64; 3] = [30, 100, 200];
/// Google's list has no known way to begin further back: each page of
/// history asks for this many more topics, up to the most.
const DEEPER: i64 = 40;
const DEEPEST: i64 = 1000;
/// Threads whose answers are fetched at once, and answers of each.
const THREADS: usize = 10;
const ANSWERS: i64 = 50;
/// People asked about in one request.
const PEOPLE: usize = 50;

static FEATURES: Features = Features {
    login: &[LoginKind::Window, LoginKind::Keys],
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
    mute: false,
    archive: false,
    read_receipts: true,
    delivery_receipts: false,
    // The read mark goes back to just before the newest message, as Google
    // Chat's "Mark as unread" does.
    mark_unread: true,
    // Who people are, from Google's members list. Finding others and
    // starting chats is not here yet (docs/plans/networks-features.md).
    people: true,
    // The picture someone has now: Google keeps no earlier ones here.
    photos: true,
    ..Features::NONE
};

/// The accounts, each in a directory of `root`.
pub fn accounts(root: impl Into<PathBuf>) -> Accounts<GoogleChat> {
    Accounts::new(root, GoogleChat::default())
}

pub struct GoogleChat {
    pub(crate) hosts: Hosts,
    /// Between one long answer and the next, and before a failed fetch is
    /// tried again.
    pub(crate) pause: Duration,
}

impl Default for GoogleChat {
    fn default() -> Self {
        Self {
            hosts: Hosts::default(),
            pause: Duration::from_secs(1),
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl From<Error> for Failed {
    fn from(error: Error) -> Self {
        Self::Other(error.to_string())
    }
}

fn reach_of(user: &wire::User) -> Reach {
    Reach {
        address: user.email.clone(),
        ..Reach::default()
    }
}

async fn people(web: &Web, ids: &[String]) -> Result<Vec<wire::User>, Failed> {
    let mut found = Vec::new();
    for ids in ids.chunks(PEOPLE) {
        let asked = wire::GetMembers {
            ids: ids
                .iter()
                .map(|id| wire::MemberId {
                    user: Some(wire::UserId::person(id)),
                })
                .collect(),
            header: Header::web(),
        };
        let answer: wire::Members = web.api("get_members", &asked).await?;
        found.extend(answer.members.into_iter().filter_map(|member| member.user));
    }
    Ok(found)
}

/// A Google picture's address at a larger size: its `=s64` asks for 64
/// pixels.
pub(crate) fn larger(url: &str, size: u32) -> String {
    let url = if url.starts_with("//") {
        format!("https:{url}")
    } else {
        url.to_owned()
    };
    match url.rsplit_once('=') {
        Some((base, sizing)) if sizing.starts_with('s') && !base.contains('?') => {
            format!("{base}=s{size}")
        }
        _ => url,
    }
}

fn name_of(user: &wire::User) -> &str {
    if user.name.is_empty() {
        &user.email
    } else {
        &user.name
    }
}

#[async_trait]
impl Protocol for GoogleChat {
    fn network(&self) -> crm_chat_core::Network {
        crm_chat_core::Network::GoogleChat
    }

    fn one(&self, _: &str, chat: &Chat) -> Option<One> {
        match chat.extra["with"].as_array().map(Vec::as_slice) {
            _ if chat.group => One::group(&chat.id),
            Some([with]) => One::with(with.as_str().unwrap_or_default()),
            _ => None,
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
            cookie_sites: COOKIE_SITES.map(str::to_owned).to_vec(),
            storage: Vec::new(),
        })
    }

    fn pasted(&self) -> Option<Wanted> {
        let page = format!("{}/", self.hosts.chat.trim_end_matches('/'));
        let site = match Url::parse(&page).ok()?.host_str()? {
            "chat.google.com" => "google.com".to_owned(),
            other => other.to_owned(),
        };
        Some(Wanted {
            name: "Google Chat",
            page,
            site,
            needed: &["SID"],
            also: &[
                "HSID",
                "SSID",
                "APISID",
                "SAPISID",
                "SIDCC",
                "NID",
                "AEC",
                "__Secure-1PSID",
                "__Secure-3PSID",
                "__Secure-1PAPISID",
                "__Secure-3PAPISID",
                "__Secure-1PSIDTS",
                "__Secure-3PSIDTS",
                "__Secure-1PSIDCC",
                "__Secure-3PSIDCC",
                "OSID",
                "__Secure-OSID",
                "COMPASS",
            ],
            host_only: &["OSID", "__Secure-OSID", "COMPASS"],
        })
    }

    async fn finish_window(&self, dir: &Path, login: WindowLogin) -> Result<Option<Identity>> {
        let site =
            |url: &str| -> Option<String> { Some(Url::parse(url).ok()?.host_str()?.to_owned()) };
        // Still on Google's login, or on the way.
        let (Some(at), Some(chat)) = (site(&login.url), site(&self.hosts.chat)) else {
            return Ok(None);
        };
        if at != chat {
            return Ok(None);
        }
        let hosts: Vec<&str> = COOKIE_SITES.into_iter().chain([chat.as_str()]).collect();
        let session = Session::new(login, &hosts);
        let web = Web::new(self.hosts.clone(), session, Some(dir.to_owned()))?;
        if !web.session().has(&web.page("/", &[])?, "SID") {
            return Ok(None);
        }
        match web.refresh().await {
            Ok(_) => {}
            // Google Chat's own page, not logged in to it yet.
            Err(Failed::LoggedOut) => return Ok(None),
            Err(failed) => return Err(failed.into()),
        }
        let header = Header::web();
        let answer: wire::StatusAnswer = web
            .api("get_self_user_status", &wire::GetStatus { header })
            .await?;
        let me = answer
            .status
            .and_then(|status| status.user)
            .map(|user| user.id)
            .filter(|id| !id.is_empty())
            .ok_or_else(|| Error::new("Google Chat did not say whose account this is"))?;
        let found = people(&web, std::slice::from_ref(&me)).await?;
        let title = found.first().map(name_of).unwrap_or_default();
        web.save()?;
        Ok(Some(Identity {
            title: if title.is_empty() {
                "Google Chat".to_owned()
            } else {
                title.to_owned()
            },
            me,
            reach: found.first().map(reach_of).unwrap_or_default(),
        }))
    }

    async fn open(&self, dir: &Path, hub: Hub) -> Result<Arc<dyn Client>> {
        let session = Session::load(dir)?;
        Ok(Arc::new(Online {
            web: Web::new(self.hosts.clone(), session, Some(dir.to_owned()))?,
            hub,
            pause: self.pause,
            behind: Notify::new(),
            sending: Mutex::default(),
            asked: Mutex::default(),
        }))
    }
}

struct Online {
    web: Web,
    hub: Hub,
    pause: Duration,
    /// Something may have been missed: the chats are fetched again.
    behind: Notify,
    /// Messages on their way, by the id Google hands back, and the kit's.
    sending: Mutex<HashMap<String, String>>,
    /// People asked about already.
    asked: Mutex<HashSet<String>>,
}

fn end(failed: Failed) -> End {
    match failed {
        Failed::LoggedOut => End::LoggedOut,
        failed => End::Lost(Error::from(failed).to_string()),
    }
}

fn group_of(chat: &str) -> Result<GroupId> {
    GroupId::named(chat).ok_or_else(|| Error::new("Not a chat of this account"))
}

/// Google's id for a kept message.
fn id_of(message: &Message) -> Result<wire::MessageId> {
    let group = group_of(&message.chat)?;
    let (topic, id) = (convert::topic_of(message), convert::whole(&message.id));
    Ok(wire::MessageId::new(&group, topic, id))
}

fn formatted(reply: Option<wire::ReplyTarget>) -> Option<wire::MessageInfo> {
    Some(wire::MessageInfo {
        formatted: true,
        reply,
    })
}

fn upload_key(message: &str) -> String {
    format!("upload/{message}")
}

impl Online {
    async fn listen(&self) -> End {
        let mut failures = 0;
        loop {
            let mut channel = match Channel::register(&self.web).await {
                Ok(channel) => channel,
                Err(failed) => return end(failed),
            };
            loop {
                let mut open = || self.behind.notify_one();
                match channel.listen(&self.web, &mut open, self).await {
                    Ok(()) => failures = 0,
                    // Google wants the channel opened anew.
                    Err(Failed::Channel) if failures < 3 => {
                        failures += 1;
                        tokio::time::sleep(self.pause * failures).await;
                        break;
                    }
                    Err(failed) => return end(failed),
                }
                tokio::time::sleep(self.pause).await;
            }
        }
    }

    async fn upkeep(&self) -> End {
        loop {
            self.behind.notified().await;
            loop {
                match self.sync().await {
                    Ok(()) => break,
                    Err(Failed::LoggedOut) => return End::LoggedOut,
                    Err(failed) => {
                        tracing::debug!("the chats were not fetched: {}", Error::from(failed));
                        tokio::time::sleep(self.pause * 10).await;
                    }
                }
            }
        }
    }

    // People.

    /// Learns the names (and pictures) of people not known yet.
    async fn meet(&self, ids: impl IntoIterator<Item = String>) -> Result<(), Failed> {
        let unknown: Vec<String> = {
            let mut asked = lock(&self.asked);
            ids.into_iter()
                .filter(|id| !id.is_empty() && !id.starts_with('?'))
                .filter(|id| asked.insert(id.clone()))
                .collect()
        };
        if unknown.is_empty() {
            return Ok(());
        }
        let found = match people(&self.web, &unknown).await {
            Ok(found) => found,
            Err(failed) => {
                let mut asked = lock(&self.asked);
                for id in &unknown {
                    asked.remove(id);
                }
                return Err(failed);
            }
        };
        self.hub.batch(|batch| {
            for user in &found {
                let id = user.id.clone().unwrap_or_default().id;
                batch.person(&id, name_of(user))?;
                if !user.avatar.is_empty() {
                    let source = json!({ "url": user.avatar });
                    batch.file(&format!("person/{id}"), "photo.jpg", &source)?;
                }
            }
            Ok(())
        })?;
        Ok(())
    }

    // Chats.

    /// The chats, then the latest messages of those that changed.
    async fn sync(&self) -> Result<(), Failed> {
        let known: HashMap<String, i64> = self
            .hub
            .chats()?
            .into_iter()
            .map(|chat| (chat.id, chat.date))
            .collect();
        let world: wire::Worlds = self
            .web
            .api(
                "paginated_world",
                &wire::World {
                    header: Header::web(),
                    sections: vec![wire::Section { size: CHATS }],
                    options: vec![1],
                    own: true,
                },
            )
            .await?;
        let mut items: Vec<(String, wire::WorldItem)> = world
            .items
            .into_iter()
            .filter(convert::listed)
            .filter_map(|item| Some((item.group.as_ref()?.name()?, item)))
            .collect();
        items.sort_by_key(|(_, item)| std::cmp::Reverse(item.sorted));
        let me = self.hub.me().to_owned();
        let met: Vec<String> = items
            .iter()
            .flat_map(|(_, item)| convert::others(item, &me))
            .map(str::to_owned)
            .collect();
        self.meet(met).await?;
        for (id, item) in &items {
            self.list(id, item)?;
        }
        self.hub.ready();
        let changed = items.iter().filter(|(id, item)| {
            let revision = item.revision.as_ref().map_or(item.sorted, |now| now.at);
            self.hub.kept(&revision_key(id)) != Some(revision.to_string())
        });
        for (id, item) in changed.take(FILLED) {
            self.catch_up(id, known.get(id).copied()).await?;
            let revision = item.revision.as_ref().map_or(item.sorted, |now| now.at);
            self.hub.keep(&revision_key(id), &revision.to_string())?;
        }
        Ok(())
    }

    fn list(&self, id: &str, item: &wire::WorldItem) -> Result<()> {
        let others = convert::others(item, self.hub.me());
        let names: Vec<String> = others
            .iter()
            .filter_map(|other| self.hub.name_of(other))
            .collect();
        let photo = match (item.avatar.as_str(), others.as_slice()) {
            ("", [other]) => self.photo_of(other)?,
            ("", _) => None,
            (url, _) => {
                let source = json!({ "url": url });
                Some(self.hub.file(&format!("chat/{id}"), "photo.jpg", &source)?)
            }
        };
        self.hub.chat(id, |row| {
            convert::chat(row, item, &others, &names);
            row.photo = photo.or(row.photo);
        })?;
        if let Some(latest) = &item.latest {
            for message in convert::message(&self.hub, latest)? {
                self.hub.old_message(message)?;
            }
        }
        Ok(())
    }

    /// The direct message with someone, when there is one here.
    fn direct_with(&self, user: &str) -> Result<Option<String>> {
        let found = self.hub.chats()?.into_iter().find(|row| {
            !row.group
                && !row.left
                && row.extra["with"]
                    .as_array()
                    .is_some_and(|with| with.len() == 1 && with[0] == user)
        });
        Ok(found.map(|row| row.id))
    }

    /// The picture Google named for a person, if it did.
    fn photo_of(&self, person: &str) -> Result<Option<i32>> {
        self.hub.find_file(&format!("person/{person}"))
    }

    // Messages.

    /// Fetches what came since `since`, or the latest messages.
    async fn catch_up(&self, chat: &str, since: Option<i64>) -> Result<(), Failed> {
        for depth in DEPTHS {
            let (oldest, more) = self.fetch(chat, depth, since).await?;
            if !more || since.is_none_or(|since| oldest <= since) {
                break;
            }
        }
        Ok(())
    }

    /// Fetches the latest `count` topics. Answers how far back they go, and
    /// whether there are more. Messages after `since` are news.
    async fn fetch(
        &self,
        chat: &str,
        count: i64,
        since: Option<i64>,
    ) -> Result<(i64, bool), Failed> {
        let group = group_of(chat)?;
        let answer: wire::Topics = self
            .web
            .api(
                "list_topics",
                &wire::ListTopics {
                    count,
                    group: Some(group.clone()),
                    header: Header::web(),
                },
            )
            .await?;
        let got = i64::try_from(answer.topics.len()).unwrap_or(0);
        let more = !answer.first && got >= count;
        let mut oldest = i64::MAX;
        let mut threads = 0;
        let mut messages = Vec::new();
        let mut topics = answer.topics;
        topics.sort_by_key(|topic| std::cmp::Reverse(topic.sorted));
        for topic in topics {
            oldest = oldest.min(topic.sorted / 1000);
            let is_thread = topic
                .reading
                .is_some_and(|reading| reading.thread_since > 0)
                || topic.messages.len() > 1;
            messages.extend(topic.messages);
            let id = topic.id.unwrap_or_default().id;
            let key = format!("thread/{chat}/{id}");
            let as_of = topic.sorted.to_string();
            if is_thread && threads < THREADS && self.hub.kept(&key).as_ref() != Some(&as_of) {
                threads += 1;
                let answers: wire::Messages = self
                    .web
                    .api(
                        "list_messages",
                        &wire::ListMessages {
                            parent: Some(wire::Parent::of(&group, &id)),
                            count: ANSWERS,
                            header: Header::web(),
                        },
                    )
                    .await?;
                messages.extend(answers.messages);
                self.hub.keep(&key, &as_of)?;
            }
        }
        messages.sort_by_key(|message| message.at);
        self.meet(messages.iter().filter_map(|message| {
            let creator = message.creator.as_ref()?;
            Some(creator.id.as_ref()?.id.clone())
        }))
        .await?;
        let mut rows = Vec::new();
        for message in &messages {
            rows.extend(convert::message(&self.hub, message)?);
        }
        let read = self.read_by_others(answer.receipts.as_ref());
        self.hub.batch(|batch| {
            for row in rows {
                let live = since.is_some_and(|since| since > 0 && row.at > since);
                batch.message(row, None, live)?;
            }
            batch.chat(chat, |row| row.read_out = row.read_out.max(read))
        })?;
        Ok((oldest, more))
    }

    /// Up to when anyone else has read, in milliseconds.
    fn read_by_others(&self, receipts: Option<&wire::Receipts>) -> i64 {
        let list = receipts.iter().flat_map(|receipts| &receipts.list);
        list.filter(|receipt| {
            let who = receipt.who.as_ref().and_then(|user| user.id.as_ref());
            who.is_some_and(|who| who.id != self.hub.me())
        })
        .map(|receipt| receipt.at / 1000)
        .max()
        .unwrap_or(0)
    }

    // Events.

    async fn posted(&self, message: &wire::Message) -> Result<(), Failed> {
        let Some((chat, _, id)) = message.id.as_ref().and_then(convert::place) else {
            return Ok(());
        };
        if message.deleted > 0 {
            return Ok(self.gone(&chat, &id)?);
        }
        let creator = message.creator.clone().unwrap_or_default();
        if let Err(failed) = self.meet(creator.id.map(|who| who.id)).await {
            tracing::debug!("no name came: {}", Error::from(failed));
        }
        if self.hub.find_chat(&chat)?.is_none_or(|row| row.left) {
            self.hub.chat(&chat, |row| {
                row.left = false;
                row.group = !chat.starts_with("dm-");
                if row.title.is_empty() {
                    row.title = if row.group { "Space" } else { "Direct message" }.to_owned();
                }
            })?;
            // Its name and people come with the list.
            self.behind.notify_one();
        }
        if self.hub.find_message(&chat, &id)?.is_some() {
            if message.edited > 0 {
                let text = convert::text_of(message);
                self.hub
                    .edited(&chat, &id, &text, convert::entities(message))?;
            }
            return Ok(());
        }
        let replaces = lock(&self.sending).get(&message.local).cloned();
        for (index, row) in convert::message(&self.hub, message)?
            .into_iter()
            .enumerate()
        {
            let replaces = replaces.as_deref().filter(|_| index == 0);
            self.hub.message(row, replaces)?;
        }
        Ok(())
    }

    /// A message is deleted, with the rows of its further files.
    fn gone(&self, chat: &str, id: &str) -> Result<()> {
        self.hub.deleted(chat, &self.parts(chat, id)?)
    }

    /// The ids a message goes by here: one for each of its files.
    fn parts(&self, chat: &str, id: &str) -> Result<Vec<String>> {
        let mut ids = vec![id.to_owned()];
        for part in 1.. {
            let id = convert::part_id(id, part);
            if self.hub.find_message(chat, &id)?.is_none() {
                break;
            }
            ids.push(id);
        }
        Ok(ids)
    }

    async fn happened(&self, group: Option<&GroupId>, body: wire::Body) -> Result<(), Failed> {
        let hub = &self.hub;
        if let Some(message) = body.posted.and_then(|posted| posted.message) {
            self.posted(&message).await?;
        }
        if let Some((chat, _, id)) = body.deleted.and_then(|gone| convert::place(&gone.id?)) {
            self.gone(&chat, &id)?;
        }
        if let Some(reacted) = body.reacted {
            let who = reacted.who.unwrap_or_default().id;
            let emoji = reacted.emoji.unwrap_or_default().unicode;
            if let Some((chat, _, id)) = reacted.id.as_ref().and_then(convert::place) {
                if !emoji.is_empty() {
                    let add = reacted.kind != wire::REMOVE;
                    hub.reactions(&chat, &id, |list| {
                        convert::react(list, &who, hub.me(), &emoji, add);
                    })?;
                }
            }
        }
        if let Some(typing) = body.typing {
            let who = typing.who.unwrap_or_default().id;
            let place = typing.place.unwrap_or_default();
            let chat = place
                .group
                .or_else(|| place.topic?.group)
                .and_then(|group| group.name());
            if let Some(chat) = chat.filter(|_| who != hub.me()) {
                self.meet([who.clone()]).await?;
                let action = if typing.state == wire::TYPING {
                    Activity::Typing
                } else {
                    Activity::Cancel
                };
                hub.typing(&chat, &who, action);
            }
        }
        if let Some(viewed) = body.viewed {
            // Read on another device.
            let chat = viewed.group.as_ref().or(group).and_then(GroupId::name);
            if let Some(chat) = self.held(chat)? {
                hub.chat(&chat, |row| {
                    row.read_in = row.read_in.max(viewed.at / 1000);
                    row.unread = 0;
                })?;
            }
        }
        if let Some(changed) = body.receipts {
            let read = self.read_by_others(changed.receipts.as_ref());
            let chat = changed.group.as_ref().or(group).and_then(GroupId::name);
            if let Some(chat) = self.held(chat)? {
                hub.chat(&chat, |row| row.read_out = row.read_out.max(read))?;
            }
        }
        if let Some(membership) = body.membership.and_then(|changed| changed.now) {
            let id = membership.id.unwrap_or_default();
            let who = id.member.and_then(|member| member.user);
            if who.is_some_and(|who| who.id == hub.me()) {
                let chat = id.group.as_ref().or(group).and_then(GroupId::name);
                if membership.state == wire::JOINED {
                    self.behind.notify_one();
                } else if let Some(chat) = self.held(chat)? {
                    hub.chat(&chat, |row| row.left = true)?;
                }
            }
        }
        Ok(())
    }

    /// The chat, if it is one held here.
    fn held(&self, chat: Option<String>) -> Result<Option<String>> {
        match chat {
            Some(chat) if self.hub.find_chat(&chat)?.is_some() => Ok(Some(chat)),
            _ => Ok(None),
        }
    }

    // What the person does.

    async fn post(
        &self,
        message: &Outgoing,
        annotations: Vec<wire::Annotation>,
        local: String,
    ) -> Result<Sent, Failed> {
        let group = group_of(&message.chat)?;
        let threaded = self
            .hub
            .find_chat(&message.chat)?
            .is_some_and(|chat| convert::threaded(&chat));
        let header = Header::web();
        let text = message.text.clone();
        // An answer in a thread stays there; elsewhere it quotes.
        let thread = message
            .reply
            .as_ref()
            .filter(|to| threaded || convert::topic_of(to) != convert::whole(&to.id));
        let made = if let Some(to) = thread {
            let answer: wire::CreatedMessage = self
                .web
                .api(
                    "create_message",
                    &wire::CreateMessage {
                        parent: Some(wire::Parent::of(&group, convert::topic_of(to))),
                        text,
                        annotations,
                        local,
                        info: formatted(None),
                        header,
                    },
                )
                .await?;
            answer.message
        } else {
            let reply = message.reply.as_ref().map(|to| -> Result<_> {
                Ok(wire::ReplyTarget {
                    id: Some(id_of(to)?),
                    at: convert::micros_of(to),
                })
            });
            let answer: wire::CreatedTopic = self
                .web
                .api(
                    "create_topic",
                    &wire::CreateTopic {
                        text,
                        annotations,
                        local,
                        group: Some(group),
                        history: true,
                        info: formatted(reply.transpose()?),
                        header,
                    },
                )
                .await?;
            answer
                .topic
                .and_then(|topic| topic.messages.into_iter().next())
        };
        let made = made.unwrap_or_default();
        let (_, topic, id) =
            made.id.as_ref().and_then(convert::place).ok_or_else(|| {
                Failed::Other("Google Chat did not confirm the message".to_owned())
            })?;
        Ok(Sent {
            id,
            at: made.at / 1000,
            pending: false,
            link: None,
            expires: None,
            extra: convert::extra(&topic, made.at),
        })
    }

    async fn reaction(&self, message: &Message, emoji: &str, add: bool) -> Result<()> {
        let request = wire::React {
            id: Some(id_of(message)?),
            emoji: Some(wire::Emoji {
                unicode: emoji.to_owned(),
            }),
            kind: if add { wire::ADD } else { wire::REMOVE },
            header: Header::web(),
        };
        let _: wire::Done = self.web.api("update_reaction", &request).await?;
        Ok(())
    }

    /// A message's files, as it has to name them again when it changes.
    fn attached(&self, message: &Message) -> Result<Vec<wire::Annotation>> {
        let mut found = Vec::new();
        for id in self.parts(&message.chat, convert::whole(&message.id))? {
            let Some(media) = self
                .hub
                .find_message(&message.chat, &id)?
                .and_then(|part| part.media)
            else {
                continue;
            };
            let source = match self.hub.kept(&upload_key(&id)) {
                Some(kept) => serde_json::from_str(&kept).ok(),
                None => self.hub.file_source(media.file)?,
            };
            let again = source.as_ref().and_then(convert::attached);
            found
                .push(again.ok_or_else(|| {
                    Error::new("A message with this file cannot be changed here")
                })?);
        }
        Ok(found)
    }
}

fn revision_key(chat: &str) -> String {
    format!("revision/{chat}")
}

#[async_trait]
impl AsyncHeard for Online {
    async fn heard(&self, event: wire::Event) {
        for body in event.body.into_iter().chain(event.more) {
            if let Err(failed) = self.happened(event.group.as_ref(), body).await {
                tracing::warn!("an event was not kept: {}", Error::from(failed));
            }
        }
    }
}

#[async_trait]
impl Client for Online {
    async fn run(&self) -> End {
        self.hub.updating();
        if let Err(failed) = self.web.refresh().await {
            return end(failed);
        }
        // A login from before the address was kept. The account works
        // without it.
        if self.hub.reach() == Reach::default() {
            if let Ok(found) = people(&self.web, &[self.hub.me().to_owned()]).await {
                let reach = found.first().map(reach_of).unwrap_or_default();
                if let Err(error) = self.hub.know_reach(reach) {
                    tracing::warn!("the account's address was not kept: {error}");
                }
            }
        }
        tokio::select! {
            end = self.listen() => end,
            end = self.upkeep() => end,
        }
    }

    async fn send(&self, message: Outgoing) -> Result<Sent> {
        let mut annotations = Vec::new();
        let mut kept = None;
        if let Some(file) = &message.file {
            let group = group_of(&message.chat)?;
            let upload = self
                .web
                .upload(&group, &file.name, &file.mime, file.bytes.clone())
                .await?;
            kept = Some(json!({
                "token": upload.token,
                "name": upload.name,
                "mime": upload.mime,
                "size": upload.size,
                "video": upload.video,
            }));
            annotations.push(convert::annotation(upload));
        }
        // Google hands it back with the message's copy.
        let local = message.local.trim_start_matches("local-").to_owned();
        lock(&self.sending).insert(local.clone(), message.local.clone());
        let sent = self.post(&message, annotations, local.clone()).await;
        lock(&self.sending).remove(&local);
        let sent = sent?;
        if let Some(kept) = kept {
            self.hub.keep(&upload_key(&sent.id), &kept.to_string())?;
        }
        Ok(sent)
    }

    async fn read(&self, chat: &str, newest: &Message, _: &[Message]) -> Result<()> {
        let request = wire::MarkRead {
            group: Some(group_of(chat)?),
            read: convert::micros_of(newest),
            header: Header::web(),
        };
        let _: wire::Done = self.web.api("mark_group_readstate", &request).await?;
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
        let request = wire::EditMessage {
            id: Some(id_of(message)?),
            text: text.to_owned(),
            annotations: self.attached(message)?,
            info: formatted(None),
            header: Header::web(),
        };
        let _: wire::Done = self.web.api("edit_message", &request).await?;
        Ok(())
    }

    async fn delete(&self, messages: &[Message], _: bool) -> Result<()> {
        let mut done = HashSet::new();
        for message in messages {
            let id = convert::whole(&message.id);
            if !done.insert(id) {
                continue;
            }
            let request = wire::DeleteMessage {
                id: Some(id_of(message)?),
                header: Header::web(),
            };
            let _: wire::Done = self.web.api("delete_message", &request).await?;
            self.gone(&message.chat, id)?;
        }
        Ok(())
    }

    async fn typing(&self, chat: &str, activity: Activity) -> Result<()> {
        let request = wire::SetTyping {
            state: if activity == Activity::Cancel {
                wire::STOPPED
            } else {
                wire::TYPING
            },
            place: Some(wire::Place {
                group: Some(group_of(chat)?),
                topic: None,
            }),
            header: Header::web(),
        };
        let _: wire::Done = self.web.api("set_typing_state", &request).await?;
        Ok(())
    }

    /// Google Chat's "Mark as unread": the read mark goes to just before
    /// the newest message. A read mark ends it.
    async fn set_marked_unread(&self, chat: &str, unread: bool) -> Result<()> {
        if !unread {
            return Ok(());
        }
        let newest = self
            .hub
            .last_message(chat)?
            .ok_or_else(|| Error::new("There is no message to mark unread"))?;
        let request = wire::MarkRead {
            group: Some(group_of(chat)?),
            read: convert::micros_of(&newest) - 1,
            header: Header::web(),
        };
        let _: wire::Done = self.web.api("mark_group_readstate", &request).await?;
        Ok(())
    }

    async fn find_people(&self, _: &str) -> Result<Vec<Person>> {
        Err(Error::new(
            "Finding people on Google Chat is not here yet: open a chat with them in Google Chat",
        ))
    }

    async fn person(&self, user: &str) -> Result<Person> {
        let found = people(&self.web, &[user.to_owned()]).await?;
        let found = found
            .into_iter()
            .find(|one| one.id.as_ref().is_some_and(|id| id.id == user))
            .ok_or_else(|| Error::new("Google does not say who this is"))?;
        if !found.avatar.is_empty() {
            let source = json!({ "url": found.avatar });
            self.hub
                .file(&format!("person/{user}"), "photo.jpg", &source)?;
        }
        Ok(Person {
            user: user.to_owned(),
            name: name_of(&found).to_owned(),
            emails: if found.email.is_empty() {
                Vec::new()
            } else {
                vec![found.email.clone()]
            },
            photo: self.photo_of(user)?,
            relation: if user == self.hub.me() {
                Relation::Me
            } else {
                Relation::None
            },
            chat_id: self.direct_with(user)?,
            ..Person::default()
        })
    }

    async fn user_of_chat(&self, chat: &str) -> Result<Option<String>> {
        let row = self.hub.find_chat(chat)?.filter(|row| !row.group);
        Ok(row.and_then(
            |row| match row.extra["with"].as_array().map(Vec::as_slice) {
                Some([with]) => with.as_str().map(str::to_owned),
                _ => None,
            },
        ))
    }

    /// The direct message with someone there is one with.
    async fn person_chat(&self, user: &str) -> Result<String> {
        self.direct_with(user)?.ok_or_else(|| {
            Error::new("Write to them first in Google Chat: this app starts no chats there yet")
        })
    }

    /// The picture someone has now, large.
    async fn profile_photos(&self, user: &str, from: Option<&str>) -> Result<PhotoPage> {
        if from.is_some() {
            return Ok(PhotoPage::default());
        }
        let found = people(&self.web, &[user.to_owned()]).await?;
        let Some(avatar) = found
            .into_iter()
            .map(|one| one.avatar)
            .find(|avatar| !avatar.is_empty())
        else {
            return Ok(PhotoPage::default());
        };
        let url = larger(&avatar, 1024);
        let key = format!(
            "photo/{user}/{}",
            url.rsplit('/').next().unwrap_or_default()
        );
        let photo = self
            .hub
            .photo_of(user, &key, &json!({ "url": url }), (1024, 1024))?;
        Ok(PhotoPage {
            photos: vec![photo],
            next: None,
        })
    }

    async fn history(&self, chat: &str, _: Option<&Message>) -> Result<bool> {
        let key = format!("depth/{chat}");
        let before = self.hub.kept(&key).and_then(|depth| depth.parse().ok());
        let depth = DEEPEST.min(before.unwrap_or(0) + DEEPER);
        let (_, more) = self.fetch(chat, depth, None).await?;
        self.hub.keep(&key, &depth.to_string())?;
        Ok(more && depth < DEEPEST)
    }

    async fn download(&self, source: &Value) -> Result<Vec<u8>> {
        let url = if let Some(url) = source["url"].as_str() {
            let url = url
                .strip_prefix("//")
                .map_or_else(|| url.to_owned(), |rest| format!("https://{rest}"));
            Url::parse(&url).map_err(|_| Error::new("The picture has no address"))?
        } else {
            self.web
                .file_url(source["token"].as_str().unwrap_or_default())?
        };
        Ok(self.web.fetch(url).await?)
    }

    async fn logout(&self) -> Result<()> {
        Ok(self.web.logout().await?)
    }

    async fn close(&self) {
        if let Err(error) = self.web.close() {
            tracing::warn!("Google's cookies were not saved: {error}");
        }
    }
}
