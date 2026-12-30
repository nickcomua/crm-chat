//! An account of Slack: one person in one workspace.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use crm_chat_account_kit::model::{Chat, Message};
use crm_chat_account_kit::{
    async_trait, crowd, files, Accounts, Client, DeleteScope, End, Features, Hub, Identity,
    LoginDesk, OutFile, Outgoing, Protocol, Sent,
};
use crm_chat_core::{
    BioRule, ChatProfile, Entity, MediaKind, MemberPage, One, Person, PhotoPage, Reach, Relation,
};
use crm_chat_network::{Error, LoginKind, LoginMethod, Recent, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::{mpsc, Notify};
use tokio::time::Instant;

use crate::api::{Api, Failed};
use crate::convert::{self, text_of};
use crate::emoji;
use crate::socket::{Heard, Socket};
use crate::text::{self, Text};

const API: &str = "https://slack.com/api/";
const SESSION: &str = "session.json";

/// People a search finds at most.
const FOUND: usize = 50;
/// Slack takes files up to 1 GB.
const UPLOAD_LIMIT: u64 = 1_000_000_000;
/// Conversations a page of the list holds, and the most pages.
const LISTED: &str = "200";
const LIST_PAGES: usize = 20;
/// Members of a channel a page holds.
const MEMBERS: &str = "100";
/// Chats caught up with before the account counts as up to date; the others
/// follow, slowly.
const FIRST: usize = 30;
/// Messages a page of history holds, and the most pages missed messages are
/// fetched in.
const HISTORY: &str = "100";
const MISSED_PAGES: usize = 10;
/// Threads whose replies are fetched: with a chat in the background, and
/// with one the person looks at.
const THREADS: usize = 5;
const THREADS_OPEN: usize = 20;
/// With more people than this unknown, the workspace's list is asked for.
const STRANGERS: usize = 20;
const PEOPLE_PAGES: usize = 10;
/// Unread chats asked whether they were read elsewhere.
const LOOKED_AT: usize = 10;
/// How long a profile is good for without asking Slack again.
const ASKED: Duration = Duration::from_secs(60);
/// Rich text takes about this much; a longer message goes as plain text.
const RICH: usize = 10_000;
const SHARED: &str = "Another device uses the same Slack app, so each of them gets only a part of \
                      the messages. Make one Slack app for each device, and log in again here with \
                      the new app's keys";

static FEATURES: Features = Features {
    login: &[LoginKind::Keys],
    sendable: &[
        MediaKind::Photo,
        MediaKind::Video,
        MediaKind::Animation,
        MediaKind::Voice,
        MediaKind::Audio,
        MediaKind::Document,
    ],
    upload_limit: Some(UPLOAD_LIMIT),
    edit: true,
    delete: Some(DeleteScope::Own),
    // Slack tells apps nothing of what is typed, muted or read by others.
    // Muting is this device's own.
    typing: false,
    mute: true,
    archive: false,
    read_receipts: false,
    delivery_receipts: false,
    // The read mark goes back to before the newest message.
    mark_unread: true,
    private_sync: true,
    // A private channel of chosen people; left with `conversations.leave`.
    groups: true,
    // The workspace's members; nobody is befriended or followed in Slack.
    people: true,
    // The picture a person has now: Slack keeps no earlier ones.
    photos: true,
    group_members: true,
    // Slack's own list names every emoji the page has (`emoji.rs`).
    any_reaction: true,
    // The "Title" of a person's profile. Slack documents no limit.
    own_bio: Some(BioRule {
        limit: None,
        one_line: true,
    }),
    ..Features::NONE
};

/// The accounts, each in a directory of `root`.
pub fn accounts(root: impl Into<PathBuf>) -> Accounts<Slack> {
    Accounts::new(root, Slack::default())
}

pub struct Slack {
    pub(crate) base: String,
    /// What the waits are counted in.
    pub(crate) second: Duration,
}

impl Default for Slack {
    fn default() -> Self {
        Self {
            base: API.to_owned(),
            second: Duration::from_secs(1),
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// What an account keeps of its login.
#[derive(Serialize, Deserialize)]
struct Session {
    person: String,
    app: String,
    /// This person's handle, which group messages are named with.
    handle: String,
    /// The workspace's id; "" in a login from before it was kept.
    #[serde(default)]
    team: String,
}

/// The two keys among what was pasted: the person's and the app's.
fn sort(keys: &[String]) -> Result<(String, String)> {
    let key = |start: &str| {
        let mut keys = keys.iter().flat_map(|key| key.split_whitespace());
        keys.find(|key| key.starts_with(start)).map(str::to_owned)
    };
    match (key("xoxp-"), key("xapp-")) {
        (Some(person), Some(app)) => Ok((person, app)),
        (None, _) if key("xoxb-").is_some() => Err(Error::new(
            "This is the bot's token. Take the User OAuth Token, which begins with xoxp-",
        )),
        (None, _) => Err(Error::new(
            "The User OAuth Token is missing. It begins with xoxp-",
        )),
        (_, None) => Err(Error::new(
            "The App-Level Token is missing. It begins with xapp-",
        )),
    }
}

#[async_trait]
impl Protocol for Slack {
    /// An organisation's workspaces know a person by the same id, and are
    /// accounts of their own: the workspace belongs to the user.
    fn user(&self, dir: &Path, identity: &Identity) -> String {
        match files::read_json::<Session>(dir, SESSION) {
            Ok(Some(session)) if !session.team.is_empty() => {
                format!("{}/{}", session.team, identity.me)
            }
            _ => String::new(),
        }
    }

    fn network(&self) -> crm_chat_core::Network {
        crm_chat_core::Network::Slack
    }

    /// Ids are a workspace's own.
    fn one(&self, user: &str, chat: &Chat) -> Option<One> {
        let (team, _) = user.split_once('/')?;
        if chat.group {
            One::group(format!("{team}/{}", chat.id))
        } else {
            One::with(format!("{team}/{}", chat.extra["with"].as_str()?))
        }
    }

    fn blocks(&self) -> bool {
        false
    }

    fn features(&self) -> &'static Features {
        &FEATURES
    }

    async fn login(&self, method: LoginMethod, desk: LoginDesk) -> Result<Identity> {
        let LoginMethod::Keys { keys } = method else {
            return Err(Error::new("Slack logs in with the keys of a Slack app"));
        };
        let (person, app) = sort(&keys.0)?;
        let api = Api::new(&self.base, &person, &app)?;
        let who = api
            .call("auth.test", &[])
            .await
            .map_err(|failed| match failed {
                Failed::LoggedOut => {
                    Error::new("Slack does not take this User OAuth Token (xoxp-)")
                }
                failed => failed.into(),
            })?;
        api.socket().await.map_err(|failed| match failed {
            Failed::LoggedOut => Error::new("Slack does not take this App-Level Token (xapp-)"),
            Failed::Slack(code) if code == "missing_scope" => {
                Error::new("The App-Level Token needs the scope connections:write")
            }
            failed => failed.into(),
        })?;
        let me = text_of(&who, "user_id").to_owned();
        if me.is_empty() {
            return Err(Error::new("Slack did not say whose token this is"));
        }
        let user = api.call("users.info", &[("user", &me)]).await?;
        let handle = text_of(&who, "user").to_owned();
        let name = match name_of(&user["user"]) {
            "" => &handle,
            name => name,
        };
        let title = match text_of(&who, "team") {
            "" => name.to_owned(),
            team => format!("{name} ({team})"),
        };
        let session = Session {
            person,
            app,
            handle,
            team: text_of(&who, "team_id").to_owned(),
        };
        files::write_json(desk.dir(), SESSION, &session)?;
        let reach = Reach::by_username(&session.handle);
        Ok(Identity { title, me, reach })
    }

    async fn open(&self, dir: &Path, hub: Hub) -> Result<Arc<dyn Client>> {
        let session: Session = files::read_json(dir, SESSION)?
            .ok_or_else(|| Error::new("The login of this account is not on this device"))?;
        hub.know_reach(Reach::by_username(&session.handle))?;
        Ok(Arc::new(Online {
            api: Api::new(&self.base, &session.person, &session.app)?,
            hub,
            handle: session.handle,
            second: self.second,
            behind: Notify::new(),
            caught: Mutex::default(),
            marks: Mutex::default(),
            marked: Notify::new(),
            uploads: Mutex::default(),
            people: Recent::new(ASKED),
            channels: Recent::new(ASKED),
        }))
    }
}

/// What Slack shows a person as.
fn name_of(user: &Value) -> &str {
    let profile = &user["profile"];
    [
        text_of(profile, "display_name"),
        text_of(profile, "real_name"),
        text_of(user, "real_name"),
        text_of(user, "name"),
    ]
    .into_iter()
    .find(|name| !name.is_empty())
    .unwrap_or_default()
}

struct Online {
    api: Api,
    hub: Hub,
    handle: String,
    second: Duration,
    /// Conversations came or went: the list is fetched again.
    behind: Notify,
    /// Chats with nothing missed any more, since the connection stands.
    caught: Mutex<HashSet<String>>,
    /// Read marks still to be sent, by chat: Slack wants few of them. Nobody
    /// else ever sees one, so ghost mode holds none back.
    marks: Mutex<HashMap<String, String>>,
    marked: Notify,
    /// Files on their way, and the message each came in once Slack says it.
    uploads: Mutex<HashMap<String, Option<String>>>,
    /// Who people are and what channels are for, as asked for lately: a
    /// profile is often opened twice in a row.
    people: Recent<Value>,
    channels: Recent<ChatProfile>,
}

fn end(failed: Failed) -> End {
    match failed {
        Failed::LoggedOut => End::LoggedOut,
        Failed::Slack(code)
            if matches!(
                code.as_str(),
                "not_allowed_token_type"
                    | "missing_scope"
                    | "access_denied"
                    | "accesslimited"
                    | "enterprise_is_restricted"
                    | "team_access_not_granted"
            ) =>
        {
            End::Refused(Error::from(Failed::Slack(code)).to_string())
        }
        failed => End::Lost(Error::from(failed).to_string()),
    }
}

fn seen_key(chat: &str) -> String {
    format!("seen/{chat}")
}

/// Whether one `ts` is after another.
fn after(one: &str, other: &str) -> bool {
    let key = |ts: &str| {
        let (seconds, rest) = ts.split_once('.').unwrap_or((ts, "0"));
        (
            seconds.parse().unwrap_or(0_u64),
            rest.parse().unwrap_or(0_u64),
        )
    };
    key(one) > key(other)
}

/// Where in the history a kept message is, as Slack counts.
fn place_of(message: &Message) -> String {
    let id = convert::whole(&message.id);
    if id.contains('.') && convert::millis(id) > 0 {
        return id.to_owned();
    }
    format!("{}.{:03}000", message.at / 1000, message.at % 1000)
}

fn messages_of(answer: &mut Value) -> Vec<Value> {
    match answer["messages"].take() {
        Value::Array(all) => all,
        _ => Vec::new(),
    }
}

fn next_page(answer: &Value) -> Option<String> {
    let next = text_of(&answer["response_metadata"], "next_cursor");
    (!next.is_empty()).then(|| next.to_owned())
}

/// Where a file was shared to, if Slack has done it.
fn shared_in(file: &Value, chat: &str) -> Option<String> {
    ["private", "public"].iter().find_map(|kind| {
        let share = &file["shares"][kind][chat][0];
        Some(share["ts"].as_str()?.to_owned())
    })
}

impl Online {
    // The connection.

    /// Keeps a connection, and passes its events on.
    async fn listen(&self, events: mpsc::UnboundedSender<Value>) -> Failed {
        let mut socket = match self.connect().await {
            Ok(socket) => socket,
            Err(failed) => return failed,
        };
        let mut greeted = false;
        // When to look again whether another device shares the app.
        let mut look: Option<Instant> = None;
        let mut looking = false;
        loop {
            let heard = tokio::select! {
                heard = socket.next() => heard,
                () = async {
                    match look {
                        Some(at) => tokio::time::sleep_until(at).await,
                        None => std::future::pending().await,
                    }
                } => {
                    // Only a new connection says how many there are; the
                    // last run's may have counted, so this one ends first.
                    look = None;
                    looking = true;
                    drop(socket);
                    tokio::time::sleep(self.second * 5).await;
                    socket = match self.connect().await {
                        Ok(socket) => socket,
                        Err(failed) => return failed,
                    };
                    continue;
                }
            };
            match heard {
                Ok(Heard::Hello { shared }) => {
                    if !greeted && shared > 1 {
                        look = Some(Instant::now() + self.second * 60);
                    }
                    if looking && shared > 1 {
                        self.hub.trouble(SHARED);
                    }
                    if !greeted || looking {
                        self.behind.notify_one();
                    }
                    greeted = true;
                    looking = false;
                }
                Ok(Heard::Event { envelope, event }) => {
                    if let Err(failed) = socket.acknowledge(&envelope).await {
                        return failed;
                    }
                    let _ = events.send(event);
                }
                Ok(Heard::Renew) if !greeted => {
                    return Failed::Other("Slack ended the connection".to_owned());
                }
                // The old one stays until the new one is there; what comes
                // on it unacknowledged comes again on the new one.
                Ok(Heard::Renew) => match self.connect().await {
                    Ok(new) => socket = new,
                    Err(failed) => return failed,
                },
                Ok(Heard::Off) => return Failed::Slack("socket_mode_off".to_owned()),
                Ok(Heard::Other) => {}
                Err(failed) => return failed,
            }
        }
    }

    async fn connect(&self) -> Result<Socket, Failed> {
        Socket::open(&self.api.socket().await?).await
    }

    async fn work(&self, mut events: mpsc::UnboundedReceiver<Value>) -> Failed {
        while let Some(event) = events.recv().await {
            match self.happened(&event).await {
                Ok(()) => {}
                Err(Failed::LoggedOut) => return Failed::LoggedOut,
                Err(failed) => tracing::warn!("an event was not kept: {}", Error::from(failed)),
            }
        }
        Failed::Other("Slack's events ended".to_owned())
    }

    async fn upkeep(&self) -> Failed {
        lock(&self.caught).clear();
        loop {
            self.behind.notified().await;
            while let Err(failed) = self.sync().await {
                if !matches!(end(failed.clone()), End::Lost(_)) {
                    return failed;
                }
                tracing::debug!("the chats were not fetched: {}", Error::from(failed));
                tokio::time::sleep(self.second * 10).await;
            }
        }
    }

    // People.

    fn learn(&self, user: &Value) -> Result<()> {
        let id = text_of(user, "id");
        if id.is_empty() {
            return Ok(());
        }
        self.hub.person(id, name_of(user))?;
        let picture = text_of(&user["profile"], "image_192");
        if !picture.is_empty() {
            let source = json!({ "url": picture });
            self.hub
                .file(&format!("person/{id}"), "photo.jpg", &source)?;
        }
        Ok(())
    }

    /// Learns the names (and pictures) of people not known yet.
    async fn meet(&self, ids: impl IntoIterator<Item = String>) -> Result<(), Failed> {
        let mut unknown: Vec<String> = ids
            .into_iter()
            .filter(|id| !id.is_empty() && self.hub.name_of(id).is_none())
            .collect();
        unknown.sort();
        unknown.dedup();
        if unknown.len() > STRANGERS {
            let mut cursor = String::new();
            for _ in 0..PEOPLE_PAGES {
                let with = [("limit", LISTED), ("cursor", &cursor)];
                let answer = self.api.call("users.list", &with).await?;
                for user in answer["members"].as_array().into_iter().flatten() {
                    self.learn(user)?;
                }
                match next_page(&answer) {
                    Some(next) => cursor = next,
                    None => break,
                }
            }
            unknown.retain(|id| self.hub.name_of(id).is_none());
        }
        for id in unknown {
            match self.api.call("users.info", &[("user", &id)]).await {
                Ok(answer) => self.learn(&answer["user"])?,
                // Someone of another workspace; not asked again.
                Err(Failed::Slack(code)) => {
                    tracing::debug!("a person has no name: {code}");
                    self.hub.person(&id, "Someone")?;
                }
                Err(failed) => return Err(failed),
            }
        }
        Ok(())
    }

    /// The names a few messages need.
    async fn meet_all_in(&self, messages: &[Value]) -> Result<(), Failed> {
        for message in messages {
            let app = convert::author_name(message);
            if !app.is_empty() {
                self.hub.person(convert::author(message), app)?;
            }
        }
        self.meet(messages.iter().flat_map(convert::people)).await
    }

    // Chats.

    fn list(&self, conversation: &Value) -> Result<()> {
        let id = text_of(conversation, "id");
        let with = text_of(conversation, "user");
        let name = self.hub.name_of(with);
        let photo = match with {
            "" => None,
            with => self.hub.find_file(&format!("person/{with}"))?,
        };
        let new = self.hub.find_chat(id)?.is_none();
        self.hub.chat(id, |row| {
            convert::chat(row, conversation, &self.handle, name, new);
            row.photo = photo.or(row.photo);
            // Slack lists everyone's empty direct chats too.
            if new && conversation["is_im"] == true {
                row.quiet = true;
            }
        })
    }

    /// The conversations, then the messages missed in each.
    async fn sync(&self) -> Result<(), Failed> {
        let mut found = Vec::new();
        let mut cursor = String::new();
        let mut whole = false;
        for _ in 0..LIST_PAGES {
            let with = [
                ("types", "public_channel,private_channel,mpim,im"),
                ("exclude_archived", "true"),
                ("limit", LISTED),
                ("cursor", &cursor),
            ];
            let mut answer = self.api.call("users.conversations", &with).await?;
            if let Value::Array(all) = answer["channels"].take() {
                found.extend(all);
            }
            match next_page(&answer) {
                Some(next) => cursor = next,
                None => {
                    whole = true;
                    break;
                }
            }
        }
        self.meet(found.iter().map(|one| text_of(one, "user").to_owned()))
            .await?;
        for conversation in &found {
            self.list(conversation)?;
        }
        let rows = self.hub.chats()?;
        let here: HashMap<&str, &Value> =
            found.iter().map(|one| (text_of(one, "id"), one)).collect();
        for row in rows.iter().filter(|row| whole && !row.left) {
            if !here.contains_key(row.id.as_str()) {
                self.hub.chat(&row.id, |row| row.left = true)?;
            }
        }
        let mut order: Vec<&Chat> = rows
            .iter()
            .filter(|row| here.contains_key(row.id.as_str()))
            .filter(|row| !lock(&self.caught).contains(&row.id))
            .collect();
        order.sort_by_key(|row| {
            let updated = here[row.id.as_str()]["updated"].as_i64().unwrap_or(0);
            // The latest first; where nothing is known yet, people first.
            std::cmp::Reverse((row.date, row.extra["with"].is_string(), updated))
        });
        for (index, row) in order.iter().enumerate() {
            if index == FIRST {
                self.hub.ready();
            }
            if index >= FIRST {
                // Slack allows about 50 calls a minute.
                tokio::time::sleep(self.second * 13 / 10).await;
            }
            match self.catch_up(&row.id).await {
                Err(Failed::Slack(code)) => tracing::debug!("a chat was not fetched: {code}"),
                other => other?,
            }
            lock(&self.caught).insert(row.id.clone());
        }
        self.hub.ready();
        Ok(())
    }

    /// Learns of a chat an event names first.
    async fn acquaint(&self, chat: &str) -> Result<(), Failed> {
        if self.hub.find_chat(chat)?.is_some_and(|row| !row.left) {
            return Ok(());
        }
        let answer = self
            .api
            .call("conversations.info", &[("channel", chat)])
            .await?;
        let conversation = &answer["channel"];
        self.meet([text_of(conversation, "user").to_owned()])
            .await?;
        self.list(conversation)?;
        Ok(())
    }

    // Messages.

    /// Up to when the person has read a chat, on any device.
    async fn look_read(&self, chat: &str) -> Result<(), Failed> {
        let answer = self
            .api
            .call("conversations.info", &[("channel", chat)])
            .await?;
        self.hub
            .chat(chat, |row| convert::read(row, &answer["channel"]))?;
        Ok(())
    }

    /// Fetches what came since the last time, or the latest messages.
    async fn catch_up(&self, chat: &str) -> Result<(), Failed> {
        self.look_read(chat).await?;
        let seen = self.hub.kept(&seen_key(chat));
        let mut cursor = String::new();
        let mut latest = seen.clone();
        for _ in 0..MISSED_PAGES {
            let oldest = seen.as_deref().unwrap_or("0");
            let with = [
                ("channel", chat),
                ("oldest", oldest),
                ("limit", HISTORY),
                ("cursor", &cursor),
            ];
            let mut answer = self.api.call("conversations.history", &with).await?;
            let next = next_page(&answer);
            let messages = messages_of(&mut answer);
            for message in &messages {
                let ts = text_of(message, "ts");
                if latest.as_deref().is_none_or(|latest| after(ts, latest)) {
                    latest = Some(ts.to_owned());
                }
            }
            self.take_in(chat, messages, seen.as_deref(), THREADS)
                .await?;
            match next {
                // Only what was missed: older messages come when asked for.
                Some(next) if seen.is_some() => cursor = next,
                _ => break,
            }
        }
        if let Some(latest) = latest {
            self.hub.keep(&seen_key(chat), &latest)?;
            let date = convert::millis(&latest);
            self.hub.chat(chat, |row| row.date = row.date.max(date))?;
        }
        Ok(())
    }

    /// Keeps messages Slack gave, with new replies of up to `threads` of
    /// their threads. Those after `since` are news.
    async fn take_in(
        &self,
        chat: &str,
        mut messages: Vec<Value>,
        since: Option<&str>,
        threads: usize,
    ) -> Result<(), Failed> {
        let parents: Vec<(String, String)> = messages
            .iter()
            .filter(|message| message["reply_count"].as_u64().unwrap_or(0) > 0)
            .map(|message| {
                let latest = text_of(message, "latest_reply").to_owned();
                (text_of(message, "ts").to_owned(), latest)
            })
            .collect();
        let mut fetched = 0;
        for (parent, latest) in parents {
            let key = format!("thread/{chat}/{parent}");
            let known = self.hub.kept(&key).unwrap_or_else(|| "0".to_owned());
            if fetched == threads || !after(&latest, &known) {
                continue;
            }
            fetched += 1;
            let with = [
                ("channel", chat),
                ("ts", &parent),
                ("oldest", &known),
                ("limit", LISTED),
            ];
            let mut answer = self.api.call("conversations.replies", &with).await?;
            messages.extend(messages_of(&mut answer));
            self.hub.keep(&key, &latest)?;
        }
        self.meet_all_in(&messages).await?;
        messages.sort_by_key(|message| convert::millis(text_of(message, "ts")));
        let read = self.hub.find_chat(chat)?.map_or(0, |row| row.read_in);
        let mut rows = Vec::new();
        for message in &messages {
            let ts = text_of(message, "ts");
            let news = since.is_some_and(|since| after(ts, since))
                && convert::millis(ts) > read
                && self.hub.find_message(chat, ts)?.is_none();
            let made = convert::message(&self.hub, chat, message)?;
            rows.extend(made.into_iter().map(|row| (row, news)));
        }
        self.hub.batch(|batch| {
            for (row, news) in rows {
                batch.message(row, None, news)?;
            }
            Ok(())
        })?;
        Ok(())
    }

    /// The message a reply answers, for its quote, where it is not held. It
    /// is not kept: older messages between would never be asked for.
    async fn quote(&self, chat: &str, row: &mut Message) -> Result<(), Failed> {
        let Some(reply) = &mut row.reply else {
            return Ok(());
        };
        if self.hub.find_message(chat, &reply.id)?.is_some() {
            return Ok(());
        }
        let with = [
            ("channel", chat),
            ("ts", &reply.id),
            ("limit", "1"),
            ("inclusive", "true"),
        ];
        let mut answer = self.api.call("conversations.replies", &with).await?;
        let messages = messages_of(&mut answer);
        self.meet_all_in(&messages).await?;
        if let Some(parent) = messages.iter().find(|one| text_of(one, "ts") == reply.id) {
            reply.sender = convert::author(parent).to_owned();
            reply.text = convert::words(parent, &self.hub).0;
        }
        Ok(())
    }

    /// The ids a message goes by here: one for each of its files.
    fn parts(&self, chat: &str, ts: &str) -> Result<Vec<String>> {
        let mut ids = vec![ts.to_owned()];
        for part in 1.. {
            let id = convert::part_id(ts, part);
            if self.hub.find_message(chat, &id)?.is_none() {
                break;
            }
            ids.push(id);
        }
        Ok(ids)
    }

    fn gone(&self, chat: &str, ts: &str) -> Result<()> {
        self.hub.deleted(chat, &self.parts(chat, ts)?)
    }

    // Events.

    async fn happened(&self, event: &Value) -> Result<(), Failed> {
        let hub = &self.hub;
        let channel = match &event["channel"] {
            Value::String(id) => id.as_str(),
            channel => text_of(channel, "id"),
        };
        match text_of(event, "type") {
            "message" => self.spoken(channel, event).await?,
            kind @ ("reaction_added" | "reaction_removed") => {
                let (chat, ts) = (
                    text_of(&event["item"], "channel"),
                    text_of(&event["item"], "ts"),
                );
                let who = text_of(event, "user");
                self.meet([who.to_owned()]).await?;
                let emoji = emoji::shown(text_of(event, "reaction"));
                let add = kind == "reaction_added";
                hub.reactions(chat, ts, |list| {
                    crowd::react(list, who, hub.me(), &emoji, add);
                })?;
            }
            "member_joined_channel" if text_of(event, "user") == hub.me() => {
                self.behind.notify_one();
            }
            "im_created" => self.behind.notify_one(),
            "channel_left" | "group_left" | "channel_archive"
                if hub.find_chat(channel)?.is_some() =>
            {
                hub.chat(channel, |row| row.left = true)?;
            }
            "channel_rename" | "group_rename" if hub.find_chat(channel)?.is_some() => {
                let name = text_of(&event["channel"], "name");
                if !name.is_empty() {
                    hub.chat(channel, |row| row.title = format!("#{name}"))?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    async fn spoken(&self, chat: &str, event: &Value) -> Result<(), Failed> {
        match text_of(event, "subtype") {
            "message_deleted" => return Ok(self.gone(chat, text_of(event, "deleted_ts"))?),
            "message_changed" => {
                let message = &event["message"];
                let ts = text_of(message, "ts");
                if text_of(message, "subtype") == "tombstone" {
                    return Ok(self.gone(chat, ts)?);
                }
                if !convert::said(message) || self.hub.find_message(chat, ts)?.is_none() {
                    return Ok(());
                }
                self.meet_all_in(std::slice::from_ref(message)).await?;
                let (text, entities) = convert::words(message, &self.hub);
                return Ok(self.hub.edited(chat, ts, &text, entities)?);
            }
            _ => {}
        }
        if !convert::said(event) {
            return Ok(());
        }
        self.acquaint(chat).await?;
        self.meet_all_in(std::slice::from_ref(event)).await?;
        let ts = text_of(event, "ts");
        // A file this device sent, whose message it still waits for.
        let late = event["files"]
            .as_array()
            .into_iter()
            .flatten()
            .find_map(|file| {
                let id = text_of(file, "id");
                lock(&self.uploads)
                    .get_mut(id)
                    .map(|place| *place = Some(ts.to_owned()))?;
                Some(pending_id(id))
            });
        for (index, mut row) in convert::message(&self.hub, chat, event)?
            .into_iter()
            .enumerate()
        {
            if let Err(failed) = self.quote(chat, &mut row).await {
                tracing::debug!("a quote was not fetched: {}", Error::from(failed));
            }
            let replaces = late.as_deref().filter(|_| index == 0);
            self.hub.message(row, replaces)?;
        }
        if lock(&self.caught).contains(chat) {
            let key = seen_key(chat);
            if self.hub.kept(&key).is_none_or(|seen| after(ts, &seen)) {
                self.hub.keep(&key, ts)?;
            }
        }
        Ok(())
    }

    // Reading.

    /// Sends the marks waiting. One that fails is dropped: the next message
    /// read brings another.
    async fn send_marks(&self) {
        let marks = std::mem::take(&mut *lock(&self.marks));
        for (chat, ts) in marks {
            let with = [("channel", chat.as_str()), ("ts", &ts)];
            if let Err(failed) = self.api.call("conversations.mark", &with).await {
                tracing::debug!("a read mark was not sent: {}", Error::from(failed));
            }
        }
    }

    async fn mark(&self) -> Failed {
        loop {
            self.marked.notified().await;
            tokio::time::sleep(self.second * 3).await;
            self.send_marks().await;
        }
    }

    /// Slack does not tell apps what was read on another device: the few
    /// unread chats at the top are asked about now and then.
    async fn look(&self) -> Failed {
        loop {
            tokio::time::sleep(self.second * 300).await;
            let Ok(mut rows) = self.hub.chats() else {
                continue;
            };
            rows.retain(|row| !row.left && !row.muted && row.date > row.read_in);
            rows.sort_by_key(|row| std::cmp::Reverse(row.date));
            for row in rows.iter().take(LOOKED_AT) {
                match self.look_read(&row.id).await {
                    Err(Failed::LoggedOut) => return Failed::LoggedOut,
                    Err(failed) => tracing::debug!("not looked: {}", Error::from(failed)),
                    Ok(()) => {}
                }
            }
        }
    }

    // What the person does.

    /// A text's fields: rich text, and the words alone for notifications.
    fn worded(message: &str) -> Vec<(&'static str, String)> {
        let mut with = vec![("text", text::escaped(message))];
        if message.len() <= RICH {
            with.push(("blocks", text::typed(message).to_string()));
        }
        with
    }

    async fn post(&self, message: &Outgoing) -> Result<Sent, Failed> {
        let thread = message.reply.as_ref().map(convert::thread_of);
        let words = Self::worded(&message.text);
        let mut with = vec![("channel", message.chat.as_str())];
        with.extend(words.iter().map(|(key, value)| (*key, value.as_str())));
        with.extend(thread.map(|thread| ("thread_ts", thread)));
        let answer = self.api.call("chat.postMessage", &with).await?;
        let ts = text_of(&answer, "ts");
        if ts.is_empty() {
            return Err(Failed::Other(
                "Slack did not confirm the message".to_owned(),
            ));
        }
        Ok(sent(ts, thread))
    }

    async fn post_file(&self, message: &Outgoing, file: &OutFile) -> Result<Sent, Failed> {
        let length = file.bytes.len().to_string();
        let with = [("filename", file.name.as_str()), ("length", &length)];
        let place = self.api.call("files.getUploadURLExternal", &with).await?;
        let id = text_of(&place, "file_id").to_owned();
        self.api
            .put(text_of(&place, "upload_url"), file.bytes.clone())
            .await?;
        let thread = message.reply.as_ref().map(convert::thread_of);
        let files = json!([{ "id": id, "title": file.name }]).to_string();
        let words = text::typed(&message.text).to_string();
        let mut with = vec![("files", files.as_str()), ("channel_id", &message.chat)];
        with.extend(thread.map(|thread| ("thread_ts", thread)));
        if !message.text.is_empty() {
            with.push(("blocks", &words));
        }
        lock(&self.uploads).insert(id.clone(), None);
        if let Err(failed) = self.api.call("files.completeUploadExternal", &with).await {
            lock(&self.uploads).remove(&id);
            return Err(failed);
        }
        // Slack shares the file in its own time: the event says in which
        // message, or the file itself does.
        for turn in 0..40 {
            let mut ts = lock(&self.uploads).get(&id).cloned().flatten();
            if ts.is_none() && turn % 8 == 7 {
                let answer = self.api.call("files.info", &[("file", &id)]).await;
                ts = answer
                    .ok()
                    .and_then(|answer| shared_in(&answer["file"], &message.chat));
            }
            if let Some(ts) = ts {
                lock(&self.uploads).remove(&id);
                return Ok(sent(&ts, thread));
            }
            tokio::time::sleep(self.second / 4).await;
        }
        // It is there; its message comes with an event yet.
        Ok(Sent {
            id: pending_id(&id),
            at: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |now| i64::try_from(now.as_millis()).unwrap_or(0)),
            pending: true,
            link: None,
            expires: None,
            extra: Value::Null,
        })
    }

    // People.

    /// Someone as the page shows them.
    fn someone(&self, user: &Value) -> Result<Person> {
        self.learn(user)?;
        let id = text_of(user, "id");
        let profile = &user["profile"];
        let one = |key: &str| {
            let value = text_of(profile, key);
            if value.is_empty() {
                Vec::new()
            } else {
                vec![value.to_owned()]
            }
        };
        Ok(Person {
            user: id.to_owned(),
            name: name_of(user).to_owned(),
            username: text_of(user, "name").to_owned(),
            phones: one("phone"),
            emails: one("email"),
            bio: self.plain(text_of(profile, "title")),
            photo: self.hub.find_file(&format!("person/{id}"))?,
            relation: if id == self.hub.me() {
                Relation::Me
            } else {
                Relation::None
            },
            chat_id: self.direct_with(id)?,
            ..Person::default()
        })
    }

    /// Slack's text as words.
    fn plain(&self, text: &str) -> String {
        let mut out = Text::default();
        text::mrkdwn(&mut out, text, &self.hub);
        out.done().0
    }

    /// Someone, from Slack or as it answered a moment ago.
    async fn asked(&self, user: &str) -> Result<Value, Failed> {
        if let Some(known) = self.people.get(user) {
            return Ok(known);
        }
        let mut answer = self.api.call("users.info", &[("user", user)]).await?;
        let found = answer["user"].take();
        self.people.keep(user, found.clone());
        Ok(found)
    }

    /// What a channel is for: its purpose ("Description" in Slack), and its
    /// topic on a line of its own.
    fn about_channel(&self, channel: &Value) -> ChatProfile {
        let line = |key: &str| self.plain(text_of(&channel[key], "value"));
        let (purpose, topic) = (line("purpose"), line("topic"));
        let lines: Vec<String> = [purpose.clone(), topic]
            .into_iter()
            .enumerate()
            .filter(|(at, line)| !line.is_empty() && (*at == 0 || *line != purpose))
            .map(|(_, line)| line)
            .collect();
        ChatProfile {
            bio: lines.join("\n"),
            members: channel["num_members"]
                .as_i64()
                .and_then(|many| i32::try_from(many).ok())
                .unwrap_or(0),
            ..ChatProfile::default()
        }
    }

    /// The direct chat with someone, when there is one here.
    fn direct_with(&self, user: &str) -> Result<Option<String>> {
        Ok(self
            .hub
            .chats()?
            .into_iter()
            .find(|row| !row.group && !row.left && row.extra["with"] == user)
            .map(|row| row.id))
    }

    /// The workspace's members whose name has `query` in it: Slack gives
    /// apps no search of people, only the list.
    async fn search(&self, query: &str) -> Result<Vec<Person>, Failed> {
        let words = query.trim_start_matches('@').to_lowercase();
        let mut found = Vec::new();
        let mut cursor = String::new();
        for _ in 0..PEOPLE_PAGES {
            let with = [("limit", LISTED), ("cursor", cursor.as_str())];
            let answer = self.api.call("users.list", &with).await?;
            for user in answer["members"].as_array().into_iter().flatten() {
                let profile = &user["profile"];
                let names = [
                    name_of(user),
                    text_of(user, "name"),
                    text_of(user, "real_name"),
                    text_of(profile, "real_name"),
                ];
                let named = names
                    .iter()
                    .any(|name| name.to_lowercase().contains(&words));
                if named && user["deleted"] != true && found.len() < FOUND {
                    found.push(self.someone(user)?);
                }
            }
            match next_page(&answer) {
                Some(next) if found.len() < FOUND => cursor = next,
                _ => break,
            }
        }
        Ok(found)
    }

    async fn reaction(&self, message: &Message, emoji: &str, add: bool) -> Result<()> {
        let name = emoji::name_of(emoji).ok_or_else(|| Error::new("Slack has no such reaction"))?;
        let (method, done) = if add {
            ("reactions.add", "already_reacted")
        } else {
            ("reactions.remove", "no_reaction")
        };
        let with = [
            ("channel", message.chat.as_str()),
            ("timestamp", convert::whole(&message.id)),
            ("name", &name),
        ];
        match self.api.call(method, &with).await {
            Err(failed) if !failed.is(done) => Err(failed.into()),
            _ => Ok(()),
        }
    }
}

/// The place in a chat just before `ts`: a read mark there leaves the
/// message at `ts` unread.
fn just_before(ts: &str) -> String {
    let (seconds, rest) = ts.split_once('.').unwrap_or((ts, "0"));
    let rest: String = rest.chars().chain(std::iter::repeat('0')).take(6).collect();
    let micros = seconds.parse::<u64>().unwrap_or(0) * 1_000_000 + rest.parse::<u64>().unwrap_or(0);
    let micros = micros.saturating_sub(1);
    format!("{}.{:06}", micros / 1_000_000, micros % 1_000_000)
}

/// A channel's name as Slack takes it: lower case letters, digits, `-` and
/// `_`, at most 80.
fn channel_name(title: &str) -> String {
    let mut name = String::new();
    for c in title.trim().chars().flat_map(char::to_lowercase) {
        let c = if c.is_alphanumeric() || c == '_' {
            c
        } else {
            '-'
        };
        if c != '-' || !name.is_empty() && !name.ends_with('-') {
            name.push(c);
        }
        if name.chars().count() >= 80 {
            break;
        }
    }
    let name = name.trim_end_matches('-');
    if name.is_empty() {
        "group".to_owned()
    } else {
        name.to_owned()
    }
}

fn pending_id(file: &str) -> String {
    format!("file:{file}")
}

fn sent(ts: &str, thread: Option<&str>) -> Sent {
    Sent {
        id: ts.to_owned(),
        at: convert::millis(ts),
        pending: false,
        link: None,
        expires: None,
        extra: convert::extra(thread.unwrap_or_default(), ts),
    }
}

#[async_trait]
impl Client for Online {
    async fn run(&self) -> End {
        self.hub.updating();
        let (tell, events) = mpsc::unbounded_channel();
        let failed = tokio::select! {
            failed = self.listen(tell) => failed,
            failed = self.work(events) => failed,
            failed = self.upkeep() => failed,
            failed = self.mark() => failed,
            failed = self.look() => failed,
        };
        if failed.is("socket_mode_off") {
            return End::Refused(
                "Socket Mode is switched off in your Slack app's settings".to_owned(),
            );
        }
        end(failed)
    }

    async fn send(&self, message: Outgoing) -> Result<Sent> {
        Ok(match &message.file {
            Some(file) => self.post_file(&message, file).await?,
            None => self.post(&message).await?,
        })
    }

    async fn read(&self, chat: &str, newest: &Message, _: &[Message]) -> Result<()> {
        let ts = place_of(newest);
        let mut marks = lock(&self.marks);
        if marks.get(chat).is_none_or(|old| after(&ts, old)) {
            marks.insert(chat.to_owned(), ts);
        }
        self.marked.notify_one();
        Ok(())
    }

    async fn read_privately(&self, chat: &str, newest: &Message, read: &[Message]) -> Result<()> {
        self.read(chat, newest, read).await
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
        let words = Self::worded(text);
        let mut with = vec![
            ("channel", message.chat.as_str()),
            ("ts", convert::whole(&message.id)),
        ];
        with.extend(words.iter().map(|(key, value)| (*key, value.as_str())));
        self.api.call("chat.update", &with).await?;
        Ok(())
    }

    async fn set_muted(&self, _: &str, _: bool) -> Result<()> {
        Ok(())
    }

    /// Slack's "Mark unread": the read mark goes back to just before the
    /// newest message. A read mark ends it.
    async fn set_marked_unread(&self, chat: &str, unread: bool) -> Result<()> {
        if !unread {
            return Ok(());
        }
        let newest = self
            .hub
            .last_message(chat)?
            .ok_or_else(|| Error::new("There is no message to mark unread"))?;
        lock(&self.marks).remove(chat);
        let ts = just_before(&place_of(&newest));
        let with = [("channel", chat), ("ts", ts.as_str())];
        self.api.call("conversations.mark", &with).await?;
        Ok(())
    }

    /// A private channel of these people.
    async fn create_group(&self, title: &str, members: &[String]) -> Result<String> {
        let name = channel_name(title);
        let with = [("name", name.as_str()), ("is_private", "true")];
        let answer = self.api.call("conversations.create", &with).await?;
        let channel = &answer["channel"];
        let id = text_of(channel, "id").to_owned();
        if id.is_empty() {
            return Err(Error::new("Slack did not make the channel"));
        }
        let users = members.join(",");
        if !users.is_empty() {
            let with = [("channel", id.as_str()), ("users", users.as_str())];
            self.api.call("conversations.invite", &with).await?;
        }
        self.list(channel)?;
        // The person's own channel is not muted as others' are at first.
        self.hub.chat(&id, |row| row.muted = false)?;
        lock(&self.caught).insert(id.clone());
        Ok(id)
    }

    /// Leaves a channel; a group message, which nobody leaves, is closed.
    async fn leave_group(&self, chat: &str) -> Result<()> {
        let with = [("channel", chat)];
        match self.api.call("conversations.leave", &with).await {
            Err(failed) if failed.is("method_not_supported_for_channel_type") => {
                self.api.call("conversations.close", &with).await?;
            }
            Err(failed) if failed.is("not_in_channel") => {}
            other => {
                other?;
            }
        }
        Ok(())
    }

    async fn find_people(&self, query: &str) -> Result<Vec<Person>> {
        Ok(self.search(query).await?)
    }

    async fn person(&self, user: &str) -> Result<Person> {
        self.someone(&self.asked(user).await?)
    }

    async fn own_bio(&self) -> Result<String> {
        let me = self.asked(self.hub.me()).await?;
        Ok(self.plain(text_of(&me["profile"], "title")))
    }

    async fn set_own_bio(&self, text: &str) -> Result<()> {
        // Only the field that is named changes.
        let profile = json!({ "title": text }).to_string();
        self.api
            .call("users.profile.set", &[("profile", &profile)])
            .await?;
        self.people.forget(self.hub.me());
        Ok(())
    }

    /// A channel's description; people say theirs with [`person`](Client::person).
    async fn profile(&self, chat: &str) -> Result<ChatProfile> {
        if self.hub.find_chat(chat)?.is_none_or(|row| !row.group) {
            return Ok(ChatProfile::default());
        }
        if let Some(known) = self.channels.get(chat) {
            return Ok(known);
        }
        let with = [("channel", chat), ("include_num_members", "true")];
        let answer = self.api.call("conversations.info", &with).await?;
        let profile = self.about_channel(&answer["channel"]);
        self.channels.keep(chat, profile.clone());
        Ok(profile)
    }

    async fn group_members(&self, chat: &str, from: Option<&str>) -> Result<MemberPage> {
        let with = [
            ("channel", chat),
            ("limit", MEMBERS),
            ("cursor", from.unwrap_or_default()),
        ];
        let answer = self.api.call("conversations.members", &with).await?;
        let ids: Vec<String> = answer["members"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|id| id.as_str().map(str::to_owned))
            .collect();
        self.meet(ids.iter().cloned()).await?;
        Ok(MemberPage {
            members: self.hub.members(&ids)?,
            next: next_page(&answer),
        })
    }

    async fn user_of_chat(&self, chat: &str) -> Result<Option<String>> {
        let row = self.hub.find_chat(chat)?;
        Ok(row.and_then(|row| row.extra["with"].as_str().map(str::to_owned)))
    }

    /// Opens the direct chat as Slack's "New message" does; it shows in
    /// the person's sidebar, and says nothing to the other side.
    async fn person_chat(&self, user: &str) -> Result<String> {
        let with = [("users", user), ("return_im", "true")];
        let answer = self.api.call("conversations.open", &with).await?;
        let channel = &answer["channel"];
        let id = text_of(channel, "id").to_owned();
        if id.is_empty() {
            return Err(Error::new("Slack did not open the chat"));
        }
        self.meet([user.to_owned()]).await?;
        self.list(channel)?;
        let name = self.hub.name_of(user);
        let photo = self.hub.find_file(&format!("person/{user}"))?;
        self.hub.chat(&id, |row| {
            row.quiet = false;
            row.group = false;
            row.extra = json!({ "with": user });
            if let Some(name) = name {
                row.title = name;
            }
            row.photo = photo.or(row.photo);
        })?;
        Ok(id)
    }

    /// The picture someone has now, the largest Slack gives.
    async fn profile_photos(&self, user: &str, from: Option<&str>) -> Result<PhotoPage> {
        if from.is_some() {
            return Ok(PhotoPage::default());
        }
        let answer = self.api.call("users.info", &[("user", user)]).await?;
        let profile = &answer["user"]["profile"];
        let sizes = [
            ("image_original", 0),
            ("image_1024", 1024),
            ("image_512", 512),
            ("image_192", 192),
        ];
        let found = sizes.into_iter().find_map(|(key, size)| {
            let url = text_of(profile, key);
            (!url.is_empty()).then(|| (url.to_owned(), size))
        });
        // Slack's drawn letter in place of a photo is none.
        let Some((url, size)) = found.filter(|_| profile["is_custom_image"] != false) else {
            return Ok(PhotoPage::default());
        };
        let name = url.rsplit('/').next().unwrap_or_default();
        let key = format!("photo/{user}/{name}");
        let photo = self
            .hub
            .photo_of(user, &key, &json!({ "url": url }), (size, size))?;
        Ok(PhotoPage {
            photos: vec![photo],
            next: None,
        })
    }

    async fn delete(&self, messages: &[Message], _: bool) -> Result<()> {
        let mut done = HashSet::new();
        for message in messages {
            let ts = convert::whole(&message.id);
            if !done.insert(ts) {
                continue;
            }
            let with = [("channel", message.chat.as_str()), ("ts", ts)];
            match self.api.call("chat.delete", &with).await {
                Err(failed) if !failed.is("message_not_found") => return Err(failed.into()),
                _ => self.gone(&message.chat, ts)?,
            }
        }
        Ok(())
    }

    async fn history(&self, chat: &str, before: Option<&Message>) -> Result<bool> {
        let latest = before.map(place_of).unwrap_or_default();
        let mut with = vec![("channel", chat), ("limit", HISTORY)];
        if before.is_some() {
            with.push(("latest", &latest));
        }
        let mut answer = self
            .api
            .call("conversations.history", &with)
            .await
            .map_err(Error::from)?;
        let more = answer["has_more"] == true;
        let messages = messages_of(&mut answer);
        self.take_in(chat, messages, None, THREADS_OPEN).await?;
        Ok(more)
    }

    async fn download(&self, source: &Value) -> Result<Vec<u8>> {
        Ok(self.api.fetch(text_of(source, "url")).await?)
    }

    /// The tokens stay valid at Slack: they are the person's, and may be in
    /// use elsewhere. They can take them back in the app's settings.
    async fn logout(&self) -> Result<()> {
        Ok(())
    }

    async fn close(&self) {
        self.send_marks().await;
    }
}
