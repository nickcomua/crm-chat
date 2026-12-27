//! Discord's accounts as the page sees them: the page model of
//! `crm_chat_core` over [`Client`] (personal user-account Gateway v9, REST
//! v9, and QR Remote Auth v2), with no shell in it. The shells reach it
//! through the network contract ([`crate::network`]); each account lives in
//! `<root>/<account id>/` (its `session.json`, `drafts.json`, downloaded
//! copies under `files/`, uploads under way under `parts/`).
//!
//! - DMs are `ChatKind::Dialog`.
//! - Group DMs are `ChatKind::Group`.
//! - Discord servers are Forums (`ChatKind::Group` with `forum = true`), and
//!   their readable text channels and threads are `ForumTopic`s accessed via
//!   `<account>:<forum_id>~t<topic_num>`. Topic numbers are given out as
//!   topics are met, and start over at every start.
//! - File numbers too: a downloaded copy is named by what it is
//!   (`file_copy_path`), never by its number.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::future::Future;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use crm_chat_core::{
    Account, Activity, AuthStep, BioRule, BioText, Chat, ChatActivity, ChatKind, ChatPreview,
    Connection, Entity, Extras, ForumTopic, Forward, ForwardOrigin, FoundMessage, GroupMember,
    LinkPreview, LiveEvent, Media, MediaKind, MemberPage, MemberRole, Message, MessageActions,
    Network, NewPoll, Person, PersonAction, PhotoPage, Poll, Reaction, Receipt, Relation, Reply,
    Sender, ServiceEvent, TopicInfo, TopicPage, TopicState, Upload,
};
use crm_chat_network::outbox::{Attempt, Outbox};
use crm_chat_network::pace::{self, wall_clock, Clock, Pacer};
use crm_chat_network::{news::News, renewal, whole, Ghosts};
use sha2::{Digest, Sha256};
use tokio::sync::{Notify, RwLock};
use twilight_model::channel::message::Embed;

use crate::files::write_whole;
use crate::model::{self as dmodel, guess_mime};
use crate::refused::why_not_loaded;
use crate::server::right;
use crate::session::SESSION_FILE;
use crate::stickers::{self, ServerStickers};
use crate::text::{self, Names};
use crate::{embeds, polls, snowflake};
use crate::{Client, PendingQrLogin, QrPollState, SessionStore, UploadMedia};

/// "About Me": the web client's own form stops at 190 characters.
const ABOUT_ME: BioRule = BioRule::lines(190);
const UPDATES_TIMEOUT: Duration = Duration::from_secs(25);
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_PIECE_BYTES: usize = 8 * 1024 * 1024;
pub(crate) const MAX_UPLOAD_BYTES: u64 = 64 * 1024 * 1024;
const MAX_QUEUED_EVENTS: usize = 2048;
const MAX_MESSAGE_META: usize = 4096;
const HISTORY_LIMIT: u8 = 50;
const TOPICS_PAGE_SIZE: usize = 100;
const PARTS_DIR: &str = "parts";
/// Downloaded copies, named by what they are (`file_copy_path`).
const FILES_DIR: &str = "files";
/// The earlier cache, named by the file number of one run: removed at start,
/// never served.
const OLD_CACHE_DIR: &str = "cache";
const DRAFTS_FILE: &str = "drafts.json";
/// The chat list as Discord last gave it, shown at the next start until
/// Discord answers, and what the messages that came meanwhile are found by
/// (`AccountRuntime::catch_up`).
const CHATS_FILE: &str = "chats.json";
/// How many chats `AccountRuntime::catch_up` brings up to date.
const CATCH_UP_CHATS: usize = 20;
/// Unread counts kept across starts (`UnreadCount`).
const UNREAD_FILE: &str = "unread.json";
/// How many chats one run of an account counts from their history at
/// most; the others show that something is unread, without a number.
const MAX_COUNTS: usize = 10;
/// The messages of the one page a count is made from.
const COUNT_PAGE: u8 = 100;
/// The pause before each count, so the counts are no burst ([`paced`]).
const COUNT_SPACING: Duration = Duration::from_millis(300);
/// The pause between the chats `AccountRuntime::catch_up` reads at a
/// connect ([`paced`]). Discord's own client reads a channel's history
/// only when it is opened, so a catch-up is spread out as a person
/// opening a few chats would.
const CATCH_UP_SPACING: Duration = Duration::from_millis(700);

/// `base`, give or take: the pause between requests the person did not
/// ask for one by one, never the same twice, so they do not come at a
/// machine's even beat. Between 0.8 and 1.6 times `base`.
fn paced(base: Duration) -> Duration {
    use rand::Rng;
    base.mul_f64(rand::thread_rng().gen_range(0.8..1.6))
}

/// Telegram's six standard topic icon colors so Discord topics render cleanly in
/// the shared forum-topic list.
const TOPIC_COLORS: &[i32] = &[
    0x6F_B9_F0, 0xFF_D6_7E, 0xCB_86_DB, 0x8E_EE_98, 0xFF_93_B2, 0xFB_6F_5F,
];

struct FileEntry {
    url: String,
    filename: String,
    cached_path: Option<PathBuf>,
}

#[derive(Clone)]
struct CachedMessageMeta {
    outgoing: bool,
    reactions: Vec<Reaction>,
    poll: Option<Poll>,
    /// Discord's ids of its files, in their order.
    files: Vec<String>,
    /// Its text as Discord has it.
    text: String,
    /// The GIF it is, for keeping it.
    gif: Option<crate::gifs::Gif>,
    /// It tells what happened: there is nothing to edit.
    told: bool,
    /// Its files go only all together: it is someone else's or a forward,
    /// or has a sticker.
    whole: bool,
    /// A bot's buttons, and whose they are.
    extras: Option<Box<Extras>>,
    app: Option<crate::bots::App>,
}

/// The most files a Discord message holds.
const MAX_FILES: usize = 10;

/// The Discord message a page message is part of. One with several files is
/// a page message for each: the first has the message's id, and the text,
/// reply, reactions and poll with it; the others are `<message id>#<n>`.
pub(crate) fn base_id(message_id: &str) -> &str {
    message_id
        .split_once('#')
        .map_or(message_id, |(base, _)| base)
}

fn part_id(message_id: &str, at: usize) -> String {
    if at == 0 {
        message_id.to_owned()
    } else {
        format!("{message_id}#{at}")
    }
}

/// Which of a message's files a page message has.
fn part_of(message_id: &str) -> usize {
    let at = message_id.split_once('#').map(|(_, at)| at.parse());
    at.and_then(Result::ok).unwrap_or(0)
}

/// Where the files a message has `now` were `before`, when some were only
/// taken off and one or more are left.
fn stayed(before: &[String], now: &[&str]) -> Option<Vec<usize>> {
    if now.is_empty() || now.len() >= before.len() {
        return None;
    }
    let at: Option<Vec<usize>> = now
        .iter()
        .map(|file| before.iter().position(|was| was == file))
        .collect();
    at.filter(|at| at.windows(2).all(|two| two[0] < two[1]))
}

/// The Discord messages page messages belong to, each once.
pub(crate) fn whole(message_ids: &[String]) -> Vec<&str> {
    let mut whole: Vec<&str> = Vec::new();
    for id in message_ids.iter().map(|id| base_id(id)) {
        if !whole.contains(&id) {
            whole.push(id);
        }
    }
    whole
}

/// How many messages from others a DM or group DM has past its read marker:
/// Discord counts them only as mentions, and its read states say 0 for a
/// DM, so they are counted here from the history
/// (`AccountRuntime::count_unread`), kept up as messages come, and kept
/// across starts (`UNREAD_FILE`): asking Discord for many chats' history at
/// every start is what a scraper does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct UnreadCount {
    count: u32,
    /// The newest message counted (or read): one not newer is counted
    /// already.
    newest: u64,
    /// How many of them name this account.
    #[serde(default)]
    mentions: u32,
    /// There are more than the page of history they were counted from. None:
    /// kept by a version that did not say.
    #[serde(default)]
    more: Option<bool>,
}

impl UnreadCount {
    /// None unread up to a message.
    fn read(newest: u64) -> Self {
        Self {
            count: 0,
            newest,
            mentions: 0,
            more: Some(false),
        }
    }

    fn shown(&self) -> Unread {
        Unread {
            count: self.count,
            at_least: self.more.unwrap_or(self.count >= u32::from(COUNT_PAGE)),
        }
    }
}

/// An unread count as a row shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Unread {
    count: u32,
    /// There may be more: nobody counted to the end.
    at_least: bool,
}

impl Unread {
    const NONE: Self = Self {
        count: 0,
        at_least: false,
    };

    /// Some, and not counted: Discord says how many of them mention the
    /// account.
    fn uncounted(mentions: u32) -> Self {
        Self {
            count: mentions.max(1),
            at_least: true,
        }
    }

    fn number(self) -> i32 {
        i32::try_from(self.count).unwrap_or(i32::MAX)
    }
}

fn number_of(id: Option<&str>) -> u64 {
    id.and_then(|id| snowflake::parse_id(id).ok()).unwrap_or(0)
}

struct AccountInner {
    /// [`Accounts::news`], once the account is one of them.
    news: Arc<News>,
    /// This account's user id.
    me: String,
    connection: Connection,
    /// What the person has to know (`LiveEvent::Trouble`), and Discord's
    /// page for it; empty when there is nothing.
    trouble: (String, Option<String>),
    events: VecDeque<LiveEvent>,
    topic_to_num: HashMap<String, i32>,
    num_to_topic: HashMap<i32, String>,
    next_topic_num: i32,
    url_to_file_id: HashMap<String, i32>,
    files: HashMap<i32, FileEntry>,
    next_file_id: i32,
    drafts: BTreeMap<String, String>,
    last_messages: HashMap<String, Message>,
    message_meta: HashMap<String, CachedMessageMeta>,
    meta_order: VecDeque<String>,
    /// Unread counts of DMs and group DMs, and of the servers' channels that
    /// were read to the end since, by Discord channel id.
    unread: HashMap<String, UnreadCount>,
    /// The chats a recount is under way for.
    counting: std::collections::HashSet<String>,
    /// Chats to count, for `AccountRuntime::start_counts`.
    to_count: Vec<String>,
    /// How many more chats this run may count (`MAX_COUNTS`).
    counts_left: usize,
    /// Chats marked unread by hand, until they are read.
    marked: std::collections::HashSet<String>,
    /// The chat list as last seen (`CHATS_FILE`).
    kept_chats: Vec<dmodel::ChatPreview>,
    /// What the rows said, as last written.
    kept_lines: last_lines::LastLines,
    /// `unread` as last written to `UNREAD_FILE`.
    kept_unread: HashMap<String, UnreadCount>,
    /// What the ids in texts are called (`text`).
    names: Arc<std::sync::RwLock<Names>>,
    /// Who wrote in a chat or server, last first, by user id.
    spoke: HashMap<String, VecDeque<String>>,
    /// How many times a server's people were asked for: the answer to an
    /// older question is not waited for.
    asked_members: u64,
    /// When this account wrote last in a server's channel (slow mode).
    wrote: HashMap<String, i64>,
    closed: bool,
}

impl AccountInner {
    fn new(drafts: BTreeMap<String, String>) -> Self {
        Self {
            news: Arc::default(),
            me: String::new(),
            connection: Connection::Ready,
            trouble: Default::default(),
            events: VecDeque::new(),
            topic_to_num: HashMap::new(),
            num_to_topic: HashMap::new(),
            next_topic_num: 1,
            url_to_file_id: HashMap::new(),
            files: HashMap::new(),
            next_file_id: 1,
            drafts,
            last_messages: HashMap::new(),
            message_meta: HashMap::new(),
            meta_order: VecDeque::new(),
            unread: HashMap::new(),
            counting: std::collections::HashSet::new(),
            to_count: Vec::new(),
            counts_left: MAX_COUNTS,
            marked: std::collections::HashSet::new(),
            kept_chats: Vec::new(),
            kept_lines: HashMap::new(),
            kept_unread: HashMap::new(),
            names: Arc::default(),
            spoke: HashMap::new(),
            asked_members: 0,
            wrote: HashMap::new(),
            closed: false,
        }
    }

    fn topic_num(&mut self, topic_snowflake: &str) -> i32 {
        if let Some(&num) = self.topic_to_num.get(topic_snowflake) {
            return num;
        }
        let num = self.next_topic_num;
        self.next_topic_num = self.next_topic_num.saturating_add(1);
        self.topic_to_num.insert(topic_snowflake.to_owned(), num);
        self.num_to_topic.insert(num, topic_snowflake.to_owned());
        num
    }

    fn topic_snowflake(&self, num: i32) -> Option<String> {
        self.num_to_topic.get(&num).cloned()
    }

    fn register_file(&mut self, url: &str, filename: &str) -> i32 {
        if let Some(&existing) = self.url_to_file_id.get(url) {
            return existing;
        }
        let id = self.next_file_id;
        self.next_file_id = self.next_file_id.saturating_add(1);
        self.url_to_file_id.insert(url.to_owned(), id);
        self.files.insert(
            id,
            FileEntry {
                url: url.to_owned(),
                filename: filename.to_owned(),
                cached_path: None,
            },
        );
        id
    }

    /// A new message in a DM, group DM or channel: one more unread when it is
    /// from others and newer than what was counted; none once this account
    /// writes (Discord marks the chat read then). `after` is the newest
    /// message known before it: a count that does not reach it has missed
    /// some, and is given up.
    fn count_message(&mut self, chat_id: &str, message: &dmodel::Message, after: Option<&str>) {
        let id = snowflake::parse_id(&message.id).unwrap_or(0);
        if message.outgoing {
            self.unread
                .insert(chat_id.to_owned(), UnreadCount::read(id));
            return;
        }
        let known = self.unread.get(chat_id);
        if known.is_some_and(|known| known.newest < number_of(after)) {
            self.unread.remove(chat_id);
        }
        let names_me = message.names(&self.me);
        if let Some(known) = self.unread.get_mut(chat_id) {
            if id > known.newest {
                known.count = known.count.saturating_add(1);
                known.mentions = known.mentions.saturating_add(names_me.into());
                known.newest = id;
            }
        }
    }

    /// The unread messages of a group DM that name this account. Discord's
    /// own number has every message of it, and is a server's alone.
    fn mentions_of(&self, chat: &dmodel::ChatPreview) -> u32 {
        match chat.kind {
            dmodel::ChatKind::Forum => chat.mentions,
            dmodel::ChatKind::Group if chat.unread => {
                self.unread.get(&chat.id).map_or(0, |known| known.mentions)
            }
            _ => 0,
        }
    }

    /// The unread count a chat shows. A DM's or group DM's is counted
    /// (`UnreadCount`); one not counted yet shows that there are some, and is
    /// queued for `AccountRuntime::start_counts`. A server shows that there
    /// are some, as Discord's own client does.
    fn unread_of(&mut self, chat: &dmodel::ChatPreview) -> Unread {
        if chat.kind == dmodel::ChatKind::Forum {
            return if chat.unread {
                Unread::uncounted(chat.mentions)
            } else {
                Unread::NONE
            };
        }
        if let Some(known) = self.counted(&chat.id, chat.unread, chat.last_message_id.as_deref()) {
            return known;
        }
        if self.counts_left > 0 && self.counting.insert(chat.id.clone()) {
            self.counts_left -= 1;
            self.to_count.push(chat.id.clone());
        }
        // Discord's own number for a DM is all its unread messages, or 0.
        Unread::uncounted(chat.mentions)
    }

    /// The unread count of a server's channel. Nobody asks Discord for its
    /// history to count it: a server has many, and Discord's own client shows
    /// no number either. One read to the end is counted from there on.
    fn unread_in(&mut self, topic: &dmodel::Topic) -> Unread {
        self.counted(&topic.id, topic.unread, topic.last_message_id.as_deref())
            .unwrap_or_else(|| Unread::uncounted(topic.mentions))
    }

    /// The count kept of a chat or channel whose newest message is `last`,
    /// if it reaches that far.
    fn counted(&mut self, id: &str, unread: bool, last: Option<&str>) -> Option<Unread> {
        let last = number_of(last);
        if !unread {
            let newest = self.unread.get(id).map_or(0, |known| known.newest);
            self.unread
                .insert(id.to_owned(), UnreadCount::read(newest.max(last)));
            return Some(Unread::NONE);
        }
        self.unread
            .get(id)
            .filter(|known| known.count > 0 && known.newest >= last)
            .map(UnreadCount::shown)
    }

    /// Messages of a chat or channel are deleted: one of the unread may be
    /// among them.
    fn count_deleted(&mut self, id: &str) {
        if self.unread.get(id).is_some_and(|known| known.count > 0) {
            self.unread.remove(id);
        }
    }

    /// What changes of a channel by itself, as the page's topic list has it.
    fn topic_state(&mut self, topic: &dmodel::Topic) -> TopicState {
        let unread = self.unread_in(topic);
        TopicState {
            pinned: false,
            read_inbox: topic.last_read_message_id.clone().unwrap_or_default(),
            mentions: i32::try_from(topic.mentions).unwrap_or(i32::MAX),
            muted: topic.muted,
            unread: Some(unread.number()),
            unread_at_least: unread.at_least,
        }
    }

    fn push_event(&mut self, event: LiveEvent) {
        self.news.told([&event]);
        if self.events.len() >= MAX_QUEUED_EVENTS {
            self.events.pop_front();
        }
        self.events.push_back(event);
    }

    fn record_message_meta(
        &mut self,
        message_id: &str,
        outgoing: bool,
        reactions: Vec<Reaction>,
        files: Vec<String>,
    ) {
        if !self.message_meta.contains_key(message_id) {
            if self.meta_order.len() >= MAX_MESSAGE_META {
                if let Some(oldest) = self.meta_order.pop_front() {
                    self.message_meta.remove(&oldest);
                }
            }
            self.meta_order.push_back(message_id.to_owned());
        }
        self.message_meta.insert(
            message_id.to_owned(),
            CachedMessageMeta {
                outgoing,
                reactions,
                poll: None,
                files,
                text: String::new(),
                gif: None,
                told: false,
                whole: true,
                extras: None,
                app: None,
            },
        );
    }

    /// The files an own message is left with when the page messages of the
    /// `picked` ones are deleted; none when all of it goes.
    fn left_without(&self, message_id: &str, picked: &[usize]) -> Vec<String> {
        let Some(meta) = self.message_meta.get(message_id).filter(|meta| !meta.whole) else {
            return Vec::new();
        };
        let files = meta.files.iter().enumerate();
        files
            .filter(|(at, _)| !picked.contains(at))
            .map(|(_, file)| file.clone())
            .collect()
    }

    /// The other page messages that go with one that is deleted.
    fn goes_with(&self, message_id: &str) -> Vec<String> {
        let base = base_id(message_id);
        if !self.message_meta.get(base).is_some_and(|meta| meta.whole) {
            return Vec::new();
        }
        let mut parts = self.part_ids(base);
        parts.retain(|part| part != message_id);
        parts
    }

    /// The page messages a Discord message became; all it could be when this
    /// run has not seen it (the page keeps messages of earlier runs).
    fn part_ids(&self, message_id: &str) -> Vec<String> {
        let count = self
            .message_meta
            .get(message_id)
            .map_or(MAX_FILES, |meta| meta.files.len().max(1));
        (0..count).map(|at| part_id(message_id, at)).collect()
    }

    /// What an edit changed, for the page: the text, and the files that are
    /// others now, new or gone.
    fn edited(
        &mut self,
        chat_id: &str,
        message: &dmodel::Message,
        thread: Option<String>,
        poll: Option<Poll>,
    ) -> Vec<LiveEvent> {
        let known = self.message_meta.get(&message.id).cloned();
        let mut parts = convert_message(message, thread, self);
        if let Some(poll) = &poll {
            self.remember_poll(&message.id, poll);
        }
        // An update tells the reactions without which are this account's.
        if let (Some(known), Some(meta)) = (&known, self.message_meta.get_mut(&message.id)) {
            meta.reactions.clone_from(&known.reactions);
            parts[0].reactions.clone_from(&known.reactions);
        }
        let files = files_of(message);
        let now: Vec<&str> = files.iter().map(|file| file.id.as_str()).collect();
        let had_extras = known.as_ref().map(|known| known.extras.clone());
        let before = known.map(|known| known.files);
        let chat_id = chat_id.to_owned();
        let mut rest = parts.split_off(1);
        let mut first = parts.remove(0);
        let extras = first.extras.clone();
        if poll.is_some() {
            first.poll = poll;
        }
        let regrouped = before.as_ref().is_some_and(|before| {
            before.is_empty() != now.is_empty() || (before.len() > 1) != (now.len() > 1)
        });
        // Files taken off: what stays keeps its place on the page, whichever
        // line the page took away already.
        let stayed = before.as_ref().and_then(|before| stayed(before, &now));
        if let Some(stayed) = stayed {
            let had = before.map_or(0, |before| before.len());
            let gone = (0..had).filter(|at| !stayed.contains(at));
            let mut events = vec![LiveEvent::Deleted {
                chat_id: chat_id.clone(),
                message_ids: gone.map(|at| part_id(&message.id, at)).collect(),
                kept: Vec::new(),
                expired: Vec::new(),
            }];
            let parts = std::iter::once(first).chain(rest);
            for ((at, was), part) in stayed.into_iter().enumerate().zip(parts) {
                if at == 0 || at != was {
                    events.push(LiveEvent::Sent {
                        chat_id: chat_id.clone(),
                        old_id: part_id(&message.id, was),
                        message: part,
                    });
                }
            }
            return events;
        }
        let mut events = vec![if regrouped || first.typed.is_some() {
            // The page's edit cannot take a file away, nor join a group, nor
            // say what was typed.
            LiveEvent::Sent {
                chat_id: chat_id.clone(),
                old_id: message.id.clone(),
                message: first,
            }
        } else {
            LiveEvent::Edited {
                chat_id: chat_id.clone(),
                message_id: message.id.clone(),
                text: match (&first.poll, &first.media) {
                    (_, Some(media)) => media.caption.clone(),
                    _ => first.text,
                },
                entities: first.entities,
                media: first.media,
                poll: first.poll,
                link_preview: first.link_preview,
            }
        }];
        for (at, part) in (1..).zip(rest.drain(..)) {
            match before.as_ref().map(|before| before.get(at)) {
                Some(Some(file)) if file == now[at] => {}
                Some(None) => events.push(LiveEvent::Message {
                    chat_id: chat_id.clone(),
                    message: part,
                }),
                _ => events.push(LiveEvent::Edited {
                    chat_id: chat_id.clone(),
                    message_id: part.id,
                    text: String::new(),
                    entities: Vec::new(),
                    media: part.media,
                    poll: None,
                    link_preview: None,
                }),
            }
        }
        if !regrouped && had_extras.unwrap_or_default() != extras {
            events.push(LiveEvent::Extras {
                chat_id: chat_id.clone(),
                message_id: message.id.clone(),
                extras,
            });
        }
        let had = match &before {
            Some(before) => before.len(),
            None if message.edited => MAX_FILES,
            None => 0,
        };
        let gone: Vec<String> = (now.len().max(1)..had)
            .map(|at| part_id(&message.id, at))
            .collect();
        if !gone.is_empty() {
            events.push(LiveEvent::Deleted {
                chat_id,
                message_ids: gone,
                kept: Vec::new(),
                expired: Vec::new(),
            });
        }
        events
    }

    /// A card found behind a link of a message, which comes after it.
    fn carded(&mut self, chat_id: &str, message_id: &str, embeds: &[Embed]) -> Option<LiveEvent> {
        let raw = self.message_meta.get(message_id)?.text.clone();
        let link_preview = card_of(embeds, self)?;
        let (text, entities) = self.words(&raw);
        Some(LiveEvent::Edited {
            chat_id: chat_id.to_owned(),
            message_id: message_id.to_owned(),
            text,
            entities,
            media: None,
            poll: None,
            link_preview: Some(link_preview),
        })
    }

    /// A text of Discord's as the page shows it.
    fn words(&mut self, text: &str) -> (String, Vec<Entity>) {
        let mut names = self.names.write().expect("names lock");
        names.moving.extend(text::moving(text).map(str::to_owned));
        text::shown(text, &names)
    }

    /// Keeps a recorded message's poll, for the votes that follow.
    fn remember_poll(&mut self, message_id: &str, poll: &Poll) {
        if let Some(meta) = self.message_meta.get_mut(message_id) {
            meta.poll = Some(poll.clone());
        }
    }

    fn apply_reaction_delta(
        &mut self,
        message_id: &str,
        emoji: &str,
        custom_id: Option<&str>,
        is_self: bool,
        added: bool,
    ) -> Option<Vec<Reaction>> {
        let meta = self.message_meta.get_mut(message_id)?;
        let idx = meta.reactions.iter().position(|r| match custom_id {
            Some(cid) => r.custom.as_deref() == Some(cid),
            None => r.custom.is_none() && r.emoji == emoji,
        });
        if added {
            if let Some(i) = idx {
                meta.reactions[i].count = meta.reactions[i].count.saturating_add(1);
                if is_self {
                    meta.reactions[i].chosen = true;
                }
            } else {
                meta.reactions.push(Reaction {
                    emoji: if custom_id.is_some() {
                        String::new()
                    } else {
                        emoji.to_owned()
                    },
                    count: 1,
                    chosen: is_self,
                    custom: custom_id.map(ToOwned::to_owned),
                });
            }
        } else if let Some(i) = idx {
            meta.reactions[i].count = meta.reactions[i].count.saturating_sub(1);
            if is_self {
                meta.reactions[i].chosen = false;
            }
            if meta.reactions[i].count <= 0 {
                meta.reactions.remove(i);
            }
        }
        Some(meta.reactions.clone())
    }
}

/// Opens a saved account's client: connects and waits for Discord's `READY`.
/// A parameter so tests can stand in for Discord.
pub type Connector = Arc<
    dyn Fn(PathBuf) -> Pin<Box<dyn Future<Output = crate::Result<Client>> + Send>> + Send + Sync,
>;

fn discord_connector() -> Connector {
    Arc::new(|dir| Box::pin(async move { Client::open(dir).await }))
}

/// What an account Discord has logged out answers to anything but reading
/// what is here.
const LOGGED_OUT_ERROR: &str = "Discord logged this account out. Log in again under Accounts.";

/// The file in an account's folder that says Discord refused its login, so
/// later starts do not try it again.
const LOGGED_OUT_FILE: &str = "logged-out";

/// Where Discord's own client shows what it wants the person to do.
const ACTION_PAGE: &str = "https://discord.com/channels/@me";

/// How long a look whether that is done waits for Discord's answer.
const LOOK_WAIT: Duration = Duration::from_secs(60);

/// The longest single sleep of a long pause: tokio's clock stops while the
/// device sleeps, the device's own does not.
const NAP: Duration = Duration::from_secs(60);

/// Whether Discord refused the account's login (HTTP 401, or the gateway's
/// close code 4004), rather than not being reachable.
fn login_rejected(error: &crate::Error) -> bool {
    matches!(error, crate::Error::Unauthorized(_))
}

/// A saved account. It exists before Discord answers: at launch it is listed
/// without chats and connects behind that (`keep_connecting`); its chats
/// arrive as previews once it has. One whose login Discord refused stays, for
/// the person to remove.
struct AccountRuntime {
    id: String,
    dir: PathBuf,
    /// The account's name as saved at login, shown until Discord answers.
    title: String,
    /// Its `@username`, which tells two accounts of one name apart.
    handle: String,
    client: std::sync::OnceLock<Arc<Client>>,
    self_user_id: String,
    inner: Mutex<AccountInner>,
    notify: Arc<Notify>,
    forwarder: Mutex<Option<tokio::task::JoinHandle<()>>>,
    retry: Mutex<Option<tokio::task::JoinHandle<()>>>,
    logged_out: std::sync::atomic::AtomicBool,
    /// What Discord wants the person to do, and when to look again, over
    /// restarts of the app.
    pacer: Pacer,
    /// The person wants it now (`Accounts::try_again`).
    retry_now: Arc<Notify>,
    /// Texts written while Discord cannot be reached.
    outbox: Arc<Outbox>,
}

impl AccountRuntime {
    /// The account from its saved session, without contacting Discord.
    async fn open(
        id: String,
        dir: PathBuf,
        clock: Clock,
        news: Arc<News>,
    ) -> Result<Arc<Self>, String> {
        let _ = tokio::fs::remove_dir_all(dir.join(PARTS_DIR)).await;
        let _ = tokio::fs::remove_dir_all(dir.join(OLD_CACHE_DIR)).await;
        // The name every save of the login had before `whole`.
        let _ = tokio::fs::remove_file(dir.join(format!("{SESSION_FILE}.tmp"))).await;
        let folder = dir.clone();
        let cleared = tokio::task::spawn_blocking(move || whole::clear_leftovers(&folder)).await;
        if let Ok(Err(err)) = cleared {
            eprintln!("discord: what a killed save left could not be removed: {err}");
        }
        let session = SessionStore::new(&dir)
            .load()
            .await
            .map_err(|err| err.to_string())?
            .ok_or_else(|| "no saved login".to_owned())?;
        let logged_out = tokio::fs::metadata(dir.join(LOGGED_OUT_FILE)).await.is_ok();
        let drafts = load_drafts(&dir).await;
        let mut inner = AccountInner::new(drafts);
        inner.news = news;
        inner.me.clone_from(&session.user_id);
        inner.kept_chats = load_chats(&dir).await;
        inner.kept_lines = last_lines::load(&dir).await;
        inner.unread = load_unread(&dir).await;
        inner.kept_unread.clone_from(&inner.unread);
        inner.connection = if logged_out {
            Connection::LoggedOut
        } else {
            Connection::Connecting
        };
        let pacer = Pacer::open(&dir, clock);
        Ok(Arc::new(Self {
            id,
            dir,
            handle: format!("@{}", session.username),
            pacer,
            retry_now: Arc::new(Notify::new()),
            outbox: Arc::default(),
            title: session
                .display_name
                .filter(|name| !name.is_empty())
                .unwrap_or(session.username),
            client: std::sync::OnceLock::new(),
            self_user_id: session.user_id,
            inner: Mutex::new(inner),
            notify: Arc::new(Notify::new()),
            forwarder: Mutex::new(None),
            retry: Mutex::new(None),
            logged_out: std::sync::atomic::AtomicBool::new(logged_out),
        }))
    }

    /// Whether the account waits for the person to do something on Discord's
    /// own page.
    fn paused(&self) -> bool {
        self.pacer.look(|pace, _| pace.action().is_some())
    }

    /// The connected client, or the page's error while there is none, or
    /// while nothing may be asked of Discord.
    fn client(&self) -> Result<&Arc<Client>, String> {
        if self.paused() {
            return Err(pace::paused_text("Discord"));
        }
        self.opened()
    }

    /// Refuses the first try at a first message to a stranger, saying why.
    async fn ask_before_stranger(
        &self,
        client: &Client,
        target: &ResolvedTarget,
    ) -> Result<(), String> {
        match client.stranger(&target.discord_target).await {
            Some(stranger) => crate::strangers::ask_once(&self.dir, &stranger).await,
            None => Ok(()),
        }
    }

    /// The connected client for what it knows already, which asks Discord
    /// for nothing.
    fn opened(&self) -> Result<&Arc<Client>, String> {
        if self.logged_out.load(Ordering::Relaxed) {
            return Err(LOGGED_OUT_ERROR.to_owned());
        }
        self.client
            .get()
            .ok_or_else(|| "Discord is not connected yet.".to_owned())
    }

    /// The connected client, waiting up to [`CONNECT_WAIT`] for an account
    /// still connecting: what the page asks right after a start (the open
    /// chat's history, reading it, sending) is done once Discord answers
    /// rather than refused.
    async fn connected(&self) -> Result<Arc<Client>, String> {
        let deadline = tokio::time::Instant::now() + CONNECT_WAIT;
        loop {
            match self.client() {
                Ok(client) => return Ok(Arc::clone(client)),
                Err(error)
                    if self.logged_out.load(Ordering::Relaxed)
                        || self.paused()
                        || tokio::time::Instant::now() >= deadline
                        || self.inner.lock().expect("discord account lock").closed =>
                {
                    return Err(error)
                }
                Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
            }
        }
    }

    /// Tries to connect once. False when Discord could not be reached, so
    /// that trying again makes sense.
    async fn try_connect(self: &Arc<Self>, connect: &Connector) -> bool {
        if !self.paused() {
            self.set_connection(Connection::Connecting);
        }
        match connect(self.dir.clone()).await {
            Ok(client) => {
                self.attach(client).await;
                true
            }
            Err(error) if login_rejected(&error) => {
                self.login_refused().await;
                true
            }
            Err(_) if self.paused() => {
                self.pacer.change(|pace, now| pace.look_failed(now));
                false
            }
            Err(error) => {
                eprintln!("discord: could not connect: {error}");
                self.set_connection(Connection::WaitingForNetwork);
                false
            }
        }
    }

    /// Connects behind the list: at once, then waiting longer each time (from
    /// `first_wait` up to a minute), until Discord answers or refuses the
    /// login. An account already logged out is not tried.
    fn keep_connecting(self: &Arc<Self>, connect: Connector, first_wait: Duration) {
        if self.logged_out.load(Ordering::Relaxed) {
            return;
        }
        let weak = Arc::downgrade(self);
        let handle = tokio::spawn(async move {
            let mut wait = first_wait;
            loop {
                rest_while_asked(&weak).await;
                let Some(rt) = weak.upgrade() else {
                    return;
                };
                if rt.try_connect(&connect).await {
                    rt.come_back().await;
                    return;
                }
                let retry_now = Arc::clone(&rt.retry_now);
                drop(rt);
                tokio::select! {
                    () = tokio::time::sleep(wait) => {}
                    () = retry_now.notified() => {}
                }
                wait = (wait * 2).min(Duration::from_secs(60));
            }
        });
        *self.retry.lock().expect("retry lock") = Some(handle);
    }

    /// What came while the app was closed or the account paused, then the
    /// list.
    async fn come_back(self: &Arc<Self>) {
        self.catch_up().await;
        for preview in self.build_previews().await.unwrap_or_default() {
            self.push_event(LiveEvent::Preview { preview });
        }
    }

    /// The account waits for the person: it says so, with Discord's page.
    fn show_paused(&self) {
        self.set_trouble(pace::action_text("Discord"), Some(ACTION_PAGE.to_owned()));
        self.set_connection(Connection::ActionRequired);
    }

    fn set_trouble(&self, text: String, page: Option<String>) {
        let now = (text, page);
        {
            let mut inner = self.inner.lock().expect("discord account lock");
            if inner.trouble == now {
                return;
            }
            inner.trouble.clone_from(&now);
        }
        let (text, page) = now;
        self.push_event(LiveEvent::Trouble { text, page });
    }

    /// Discord refused the login: the account says so and is not tried again,
    /// also not at later starts.
    async fn login_refused(&self) {
        self.logged_out.store(true, Ordering::Relaxed);
        if let Err(err) = tokio::fs::write(self.dir.join(LOGGED_OUT_FILE), b"").await {
            eprintln!("discord: could not keep that an account is logged out: {err}");
        }
        self.pacer.change(|pace, now| pace.go_on(now));
        self.set_trouble(String::new(), None);
        self.set_connection(Connection::LoggedOut);
    }

    fn set_connection(&self, state: Connection) {
        self.inner.lock().expect("discord account lock").connection = state;
        self.push_event(LiveEvent::Connection { state });
    }

    /// The account as listed before Discord answers: its saved name, no chats.
    fn offline_account(&self) -> Account {
        Account {
            id: self.id.clone(),
            title: self.title.clone(),
            network: Network::Discord,
            chats: self
                .inner
                .lock()
                .expect("discord account lock")
                .kept_chats
                .iter()
                .map(|c| Chat {
                    id: format!("{}:{}", self.id, c.id),
                    title: c.title.clone(),
                    kind: map_chat_kind(c.kind),
                })
                .collect(),
            user: self.self_user_id.clone(),
            handle: self.handle.clone(),
            added: renewal::added(&self.dir),
        }
    }

    /// Takes a connected client: its forums' topics numbered, its events
    /// forwarded to the page.
    async fn attach(self: &Arc<Self>, client: Client) {
        let rx = client.events().ok();
        if self.client.set(Arc::new(client)).is_err() {
            return;
        }
        let Ok(client) = self.opened() else {
            return;
        };
        let names = client.names().await;
        self.inner.lock().expect("discord account lock").names = names;
        if let Ok(chats) = client.chats().await {
            let mut inner = self.inner.lock().expect("discord account lock");
            for chat in &chats {
                for topic in &chat.topics {
                    inner.topic_num(&topic.id);
                }
            }
        }
        // What its READY says of a required action decides first.
        let mut asks = client.asks();
        let asked = asks.borrow_and_update().is_some();
        self.heard_asks(asked, true);
        if !asked {
            self.set_connection(Connection::Ready);
        }

        if let Some(mut rx) = rx {
            let weak = Arc::downgrade(self);
            let handle = tokio::spawn(async move {
                let mut paused = std::pin::pin!(follow_asks(weak.clone(), asks, asked));
                loop {
                    let event = tokio::select! {
                        event = rx.recv() => event,
                        () = &mut paused => break,
                    };
                    match event {
                        Ok(event) => {
                            let Some(rt) = weak.upgrade() else {
                                break;
                            };
                            rt.handle_gateway_event(event).await;
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
            });
            *self.forwarder.lock().expect("forwarder lock") = Some(handle);
        }
    }

    /// Discord said whether it wants the person to do something, `looked`:
    /// as the app asked it. True when the account was paused and goes on.
    fn heard_asks(&self, asked: bool, looked: bool) -> bool {
        if asked {
            if looked || !self.paused() {
                self.pacer.change(|pace, now| pace.stop(now, ACTION_PAGE));
            }
            self.show_paused();
            return false;
        }
        if !self.paused() {
            return false;
        }
        self.pacer.change(|pace, now| pace.go_on(now));
        self.set_trouble(String::new(), None);
        true
    }

    fn shutdown(&self) {
        if let Some(handle) = self.forwarder.lock().expect("forwarder lock").take() {
            handle.abort();
        }
        if let Some(handle) = self.retry.lock().expect("retry lock").take() {
            handle.abort();
        }
        {
            let mut inner = self.inner.lock().expect("discord account lock");
            inner.closed = true;
        }
        self.notify.notify_waiters();
    }

    /// Ends the account's work, and waits a moment for what is under way:
    /// its client may still write the session file.
    async fn stopped(self: Arc<Self>) {
        self.shutdown();
        for _ in 0..100 {
            if Arc::strong_count(&self) == 1 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    fn push_event(&self, event: LiveEvent) {
        {
            let mut inner = self.inner.lock().expect("discord account lock");
            inner.push_event(event);
        }
        self.notify.notify_waiters();
    }

    /// Writes the unread counts when they changed since last written.
    async fn keep_unread(&self) {
        let unread = {
            let mut inner = self.inner.lock().expect("discord account lock");
            if inner.unread == inner.kept_unread {
                return;
            }
            let unread = inner.unread.clone();
            inner.kept_unread.clone_from(&unread);
            unread
        };
        if let Err(err) = save_unread(&self.dir, &unread).await {
            eprintln!("discord: could not keep the unread counts: {err}");
        }
    }

    /// Counts the unread messages of the chats `unread_of` queued, one
    /// after another behind the page, and sends each chat's preview again
    /// with its count.
    fn start_counts(self: &Arc<Self>) {
        // They stay queued.
        if self.paused() {
            return;
        }
        let queued = std::mem::take(&mut self.inner.lock().expect("discord account lock").to_count);
        if queued.is_empty() {
            return;
        }
        let weak = Arc::downgrade(self);
        tokio::spawn(async move {
            for chat_id in queued {
                tokio::time::sleep(paced(COUNT_SPACING)).await;
                let Some(rt) = weak.upgrade() else {
                    return;
                };
                let counted = rt.count_unread(&chat_id).await;
                let chat = {
                    let mut inner = rt.inner.lock().expect("discord account lock");
                    inner.counting.remove(&chat_id);
                    if let Some(counted) = counted {
                        inner.unread.insert(chat_id.clone(), counted);
                    }
                    rt.client
                        .get()
                        .map(Arc::clone)
                        .filter(|_| counted.is_some() && !inner.closed)
                };
                if let Some(client) = chat {
                    let chats = client.chats().await.unwrap_or_default();
                    if let Some(chat) = chats.iter().find(|c| c.id == chat_id) {
                        let preview = {
                            let mut inner = rt.inner.lock().expect("discord account lock");
                            convert_preview(&rt.id, chat, &mut inner)
                        };
                        rt.push_event(LiveEvent::Preview { preview });
                    }
                }
            }
            if let Some(rt) = weak.upgrade() {
                rt.keep_unread().await;
            }
        });
    }

    /// The messages from others past the chat's read marker, from its
    /// newest page of history (`COUNT_PAGE`); `None` when Discord could not
    /// be asked.
    async fn count_unread(&self, chat_id: &str) -> Option<UnreadCount> {
        let client = self.client().ok()?;
        let read = client
            .last_read_message_id(chat_id)
            .await
            .and_then(|id| snowflake::parse_id(&id).ok());
        // It may be deleted since: the count reaches it all the same.
        let last = client.last_message_id(chat_id).await;
        let page = match client.history(chat_id, None, COUNT_PAGE).await {
            Ok(page) => page,
            Err(error) => {
                // Nothing the person asked for: no more of it in this run.
                if matches!(error, crate::Error::CaptchaRequired(_)) {
                    self.inner.lock().expect("discord account lock").counts_left = 0;
                }
                return None;
            }
        };
        let me = self.inner.lock().expect("discord account lock").me.clone();
        let mut counted = UnreadCount::read(number_of(last.as_deref()));
        // Until the end of them is met; a page that is not full has it.
        let mut more = page.messages.len() >= usize::from(COUNT_PAGE);
        // Newest first: up to the read marker, or this account's own
        // message (Discord reads the chat as it is sent).
        for message in &page.messages {
            let id = snowflake::parse_id(&message.id).unwrap_or(0);
            counted.newest = counted.newest.max(id);
            if read.is_some_and(|read| id <= read) || message.outgoing {
                more = false;
                break;
            }
            counted.count = counted.count.saturating_add(1);
            counted.mentions = counted.mentions.saturating_add(message.names(&me).into());
        }
        counted.more = Some(more);
        Some(counted)
    }

    async fn handle_gateway_event(self: &Arc<Self>, event: dmodel::LiveEvent) {
        let mut emitted = Vec::new();
        let mut needs_preview_chat: Option<(String, Option<String>)> = None;
        // The channel's own row changed too, by more than a message.
        let mut topic_changed = false;

        match event {
            dmodel::LiveEvent::Connection {
                state: dmodel::ConnectionState::LoggedOut,
            } => self.login_refused().await,
            // It stays paused, whatever its connection does meanwhile.
            dmodel::LiveEvent::Connection { .. } if self.paused() => {}
            dmodel::LiveEvent::Connection { state } => {
                let mapped = map_connection(state);
                let mut inner = self.inner.lock().expect("discord account lock");
                inner.connection = mapped;
                emitted.push(LiveEvent::Connection { state: mapped });
            }
            dmodel::LiveEvent::Message {
                chat_id,
                topic_id,
                message,
                after,
            } => {
                let mut inner = self.inner.lock().expect("discord account lock");
                let thread = topic_id
                    .as_deref()
                    .map(|tid| format!("t{}", inner.topic_num(tid)));
                let parts = convert_message(&message, thread, &mut inner);
                let target_key = topic_id.as_deref().unwrap_or(&chat_id).to_owned();
                inner.count_message(&target_key, &message, after.as_deref());
                if let Some(channel) = topic_id.as_ref().filter(|_| message.outgoing) {
                    inner.wrote.insert(channel.clone(), message.date);
                }
                topic_changed = topic_id.is_some();
                inner.last_messages.insert(target_key, parts[0].clone());
                if topic_id.is_some() {
                    inner
                        .last_messages
                        .insert(chat_id.clone(), parts[0].clone());
                }
                emitted.extend(parts.into_iter().map(|message| LiveEvent::Message {
                    chat_id: format!("{}:{chat_id}", self.id),
                    message,
                }));
                needs_preview_chat = Some((chat_id, topic_id));
            }
            dmodel::LiveEvent::Edited {
                chat_id,
                message_id,
                text,
                media,
                poll,
                message,
                topic_id,
                embeds,
                ..
            } => {
                // Without its text or a poll, what came is a link's card.
                if text.is_none() && poll.is_none() {
                    let mut inner = self.inner.lock().expect("discord account lock");
                    let page_chat = format!("{}:{chat_id}", self.id);
                    let embeds = embeds.unwrap_or_default();
                    emitted.extend(inner.carded(&page_chat, &message_id, &embeds));
                } else {
                    let mut inner = self.inner.lock().expect("discord account lock");
                    let known = inner
                        .message_meta
                        .get(&message_id)
                        .and_then(|meta| meta.poll.as_ref());
                    let poll = poll.map(|wire| {
                        let now = crate::session::now_unix_secs() as i64;
                        polls::renewed(&wire, polls::poll_of(&message_id, &wire, now), known)
                    });
                    let page_chat = format!("{}:{chat_id}", self.id);
                    if let Some(message) = message {
                        let thread = topic_id
                            .as_deref()
                            .map(|tid| format!("t{}", inner.topic_num(tid)));
                        emitted.extend(inner.edited(&page_chat, &message, thread, poll));
                    } else {
                        if let Some(poll) = &poll {
                            inner.remember_poll(&message_id, poll);
                        }
                        let core_media = media.as_ref().and_then(|list| list.first()).map(|m| {
                            let (caption, _) = inner.words(text.as_deref().unwrap_or(""));
                            convert_media(m, &caption, &mut inner)
                        });
                        let (words, entities) = inner.words(&text.unwrap_or_default());
                        let new_text = match &poll {
                            Some(poll) if words.is_empty() => poll.question.clone(),
                            _ => words,
                        };
                        emitted.push(LiveEvent::Edited {
                            chat_id: page_chat,
                            message_id,
                            text: new_text,
                            entities,
                            media: core_media,
                            poll,
                            link_preview: None,
                        });
                    }
                }
            }
            dmodel::LiveEvent::There { chat_id } => {
                if let Ok(client) = self.client() {
                    let status = client.state().read().await.presence_in(&chat_id);
                    emitted.push(LiveEvent::Status {
                        chat_id: format!("{}:{chat_id}", self.id),
                        status,
                    });
                }
            }
            dmodel::LiveEvent::Note { user_id, text } => emitted.push(LiveEvent::PersonNote {
                // As `Person::user` has it, by which the page asked.
                user: user_id,
                text,
            }),
            dmodel::LiveEvent::Rules { chat_id } => emitted.push(LiveEvent::Rules {
                chat_id: format!("{}:{chat_id}", self.id),
            }),
            // For who waits for it (`Client::press`).
            dmodel::LiveEvent::Interaction { .. } => {}
            dmodel::LiveEvent::Row { chat_id } => needs_preview_chat = Some((chat_id, None)),
            dmodel::LiveEvent::Topic { chat_id, topic_id } => {
                let topic = match self.client() {
                    Ok(client) => {
                        let state = client.state().read().await;
                        state.topic(&chat_id, &topic_id).cloned()
                    }
                    Err(_) => None,
                };
                if let Some(topic) = topic {
                    let mut inner = self.inner.lock().expect("discord account lock");
                    let row = convert_topic(&topic, &mut inner);
                    emitted.push(LiveEvent::Topic {
                        chat_id: format!("{}:{chat_id}", self.id),
                        topic_id: row.info.id,
                        info: Some(row.info),
                        state: None,
                    });
                }
            }
            dmodel::LiveEvent::TopicGone { chat_id, topic_id } => {
                let mut inner = self.inner.lock().expect("discord account lock");
                inner.last_messages.remove(&topic_id);
                let number = inner.topic_num(&topic_id);
                emitted.push(LiveEvent::TopicGone {
                    chat_id: format!("{}:{chat_id}", self.id),
                    topic_id: number,
                });
                needs_preview_chat = Some((chat_id, None));
            }
            dmodel::LiveEvent::Deleted {
                chat_id,
                topic_id,
                message_ids,
            } => {
                let message_ids = {
                    let mut inner = self.inner.lock().expect("discord account lock");
                    inner.count_deleted(topic_id.as_deref().unwrap_or(&chat_id));
                    topic_changed = topic_id.is_some();
                    message_ids
                        .iter()
                        .flat_map(|message| inner.part_ids(message))
                        .collect()
                };
                let preview_of = (chat_id.clone(), topic_id);
                emitted.push(LiveEvent::Deleted {
                    chat_id: format!("{}:{chat_id}", self.id),
                    message_ids,
                    kept: Vec::new(),
                    expired: Vec::new(),
                });
                needs_preview_chat = Some(preview_of);
            }
            dmodel::LiveEvent::ReactionAdded {
                chat_id,
                message_id,
                user_id,
                emoji,
                custom_id,
                ..
            } => {
                let is_self = user_id == self.self_user_id;
                let updated = {
                    let mut inner = self.inner.lock().expect("discord account lock");
                    inner.apply_reaction_delta(
                        &message_id,
                        &emoji,
                        custom_id.as_deref(),
                        is_self,
                        true,
                    )
                };
                if let Some(reactions) = updated {
                    emitted.push(LiveEvent::Reactions {
                        chat_id: format!("{}:{chat_id}", self.id),
                        message_id,
                        reactions,
                        comments: None,
                    });
                }
            }
            dmodel::LiveEvent::ReactionRemoved {
                chat_id,
                message_id,
                user_id,
                emoji,
                custom_id,
                ..
            } => {
                let is_self = user_id == self.self_user_id;
                let updated = {
                    let mut inner = self.inner.lock().expect("discord account lock");
                    inner.apply_reaction_delta(
                        &message_id,
                        &emoji,
                        custom_id.as_deref(),
                        is_self,
                        false,
                    )
                };
                if let Some(reactions) = updated {
                    emitted.push(LiveEvent::Reactions {
                        chat_id: format!("{}:{chat_id}", self.id),
                        message_id,
                        reactions,
                        comments: None,
                    });
                }
            }
            dmodel::LiveEvent::PollVote {
                chat_id,
                message_id,
                user_id,
                answer_id,
                added,
                ..
            } => {
                let own = user_id == self.self_user_id;
                let mut inner = self.inner.lock().expect("discord account lock");
                let poll = inner
                    .message_meta
                    .get_mut(&message_id)
                    .and_then(|meta| meta.poll.as_mut());
                if let Some(poll) = poll {
                    if polls::voted(poll, answer_id, own, added) {
                        emitted.push(LiveEvent::Edited {
                            chat_id: format!("{}:{chat_id}", self.id),
                            message_id,
                            text: poll.question.clone(),
                            entities: Vec::new(),
                            media: None,
                            poll: Some(poll.clone()),
                            link_preview: None,
                        });
                    }
                }
            }
            dmodel::LiveEvent::Read {
                chat_id, topic_id, ..
            } => {
                // Read here or elsewhere, up to some message: a chat is counted
                // again unless all of it is read.
                self.inner
                    .lock()
                    .expect("discord account lock")
                    .unread
                    .remove(topic_id.as_ref().unwrap_or(&chat_id));
                topic_changed = topic_id.is_some();
                needs_preview_chat = Some((chat_id, topic_id));
            }
            dmodel::LiveEvent::Typing {
                chat_id,
                topic_id,
                user_id,
                user_name,
                ..
            } => {
                if user_id != self.self_user_id {
                    let target_chat_id = match topic_id {
                        Some(ref tid) => {
                            let mut inner = self.inner.lock().expect("discord account lock");
                            let num = inner.topic_num(tid);
                            format!("{}:{chat_id}~t{num}", self.id)
                        }
                        None => format!("{}:{chat_id}", self.id),
                    };
                    emitted.push(LiveEvent::Activity(ChatActivity {
                        chat_id: target_chat_id,
                        sender_id: format!("user:{user_id}"),
                        name: user_name,
                        action: Activity::Typing,
                    }));
                }
            }
        }

        if let Some((raw_chat_id, topic_id)) = needs_preview_chat {
            if let Ok(chats) = self.chats().await {
                if let Some(chat) = chats.iter().find(|c| c.id == raw_chat_id) {
                    let mut inner = self.inner.lock().expect("discord account lock");
                    let thread = topic_id
                        .as_deref()
                        .map(|tid| format!("t{}", inner.topic_num(tid)));
                    let mut preview = convert_preview(&self.id, chat, &mut inner);
                    preview.thread = thread;
                    emitted.push(LiveEvent::Preview { preview });
                    let topic = topic_id
                        .filter(|_| topic_changed)
                        .and_then(|tid| chat.topics.iter().find(|topic| topic.id == tid));
                    if let Some(topic) = topic {
                        emitted.push(LiveEvent::Topic {
                            chat_id: format!("{}:{}", self.id, chat.id),
                            topic_id: inner.topic_num(&topic.id),
                            info: None,
                            state: Some(inner.topic_state(topic)),
                        });
                    }
                } else {
                    // Left or closed, perhaps on another device: off the list.
                    let mut inner = self.inner.lock().expect("discord account lock");
                    let kept = inner.kept_chats.iter().position(|c| c.id == raw_chat_id);
                    if let Some(at) = kept {
                        let gone = inner.kept_chats.remove(at);
                        let mut preview = convert_preview(&self.id, &gone, &mut inner);
                        preview.order = "0".into();
                        emitted.push(LiveEvent::Preview { preview });
                    }
                }
                self.keep_lines(&chats).await;
            }
        }

        if !emitted.is_empty() {
            {
                let mut inner = self.inner.lock().expect("discord account lock");
                for ev in emitted {
                    inner.push_event(ev);
                }
            }
            self.notify.notify_waiters();
        }
        self.start_counts();
    }

    /// Keeps what the rows say for the next start.
    async fn keep_lines(&self, chats: &[dmodel::ChatPreview]) {
        let lines = {
            let mut inner = self.inner.lock().expect("discord account lock");
            inner.changed_lines(chats)
        };
        if let Some(lines) = lines {
            if let Err(err) = last_lines::save(&self.dir, &lines).await {
                eprintln!("discord: could not keep the chats' last lines: {err}");
            }
        }
    }

    /// The chat list, once connected.
    async fn chats(&self) -> Result<Vec<dmodel::ChatPreview>, String> {
        self.opened()?.chats().await.map_err(|err| err.to_string())
    }

    async fn build_account(&self) -> Result<Account, String> {
        let Some(client) = self.client.get() else {
            return Ok(self.offline_account());
        };
        let profile = client.account().await.map_err(|err| err.to_string())?;
        let chats = client.chats().await.map_err(|err| err.to_string())?;
        let core_chats = chats
            .iter()
            .map(|c| Chat {
                id: format!("{}:{}", self.id, c.id),
                title: c.title.clone(),
                kind: map_chat_kind(c.kind),
            })
            .collect();
        Ok(Account {
            id: self.id.clone(),
            title: profile.display_name,
            network: Network::Discord,
            chats: core_chats,
            user: self.self_user_id.clone(),
            handle: format!("@{}", profile.username),
            added: renewal::added(&self.dir),
        })
    }

    /// The chat list: Discord's once connected (kept for the next start),
    /// the one kept from the last run before.
    async fn build_previews(self: &Arc<Self>) -> Result<Vec<ChatPreview>, String> {
        let Some(client) = self.client.get() else {
            let mut inner = self.inner.lock().expect("discord account lock");
            let kept = inner.kept_chats.clone();
            return Ok(kept
                .iter()
                .map(|c| convert_preview(&self.id, c, &mut inner))
                .collect());
        };
        let chats = client.chats().await.map_err(|err| err.to_string())?;
        let (previews, changed) = {
            let mut inner = self.inner.lock().expect("discord account lock");
            let previews = chats
                .iter()
                .map(|c| {
                    for topic in &c.topics {
                        inner.topic_num(&topic.id);
                    }
                    convert_preview(&self.id, c, &mut inner)
                })
                .collect();
            let changed = inner.kept_chats != chats;
            if changed {
                inner.kept_chats.clone_from(&chats);
            }
            (previews, changed)
        };
        self.keep_lines(&chats).await;
        if changed {
            if let Err(err) = save_chats(&self.dir, &chats).await {
                eprintln!("discord: could not keep the chat list: {err}");
            }
        }
        self.keep_unread().await;
        self.start_counts();
        Ok(previews)
    }

    /// Brings the page the messages that came to DMs and group DMs while the
    /// app was closed (or the account offline): those past the newest
    /// message of the chat list kept from before, as live messages. A
    /// server's topics are left to their unread marks.
    async fn catch_up(&self) {
        let Ok(client) = self.client().map(Arc::clone) else {
            return;
        };
        let before: HashMap<String, u64> = {
            let inner = self.inner.lock().expect("discord account lock");
            inner
                .kept_chats
                .iter()
                .filter(|c| c.kind != dmodel::ChatKind::Forum)
                .filter_map(|c| {
                    let last = c.last_message_id.as_deref()?;
                    Some((c.id.clone(), snowflake::parse_id(last).ok()?))
                })
                .collect()
        };
        if before.is_empty() {
            return;
        }
        let Ok(chats) = client.chats().await else {
            return;
        };
        let newer = chats.iter().filter_map(|chat| {
            let since = *before.get(&chat.id)?;
            let now = snowflake::parse_id(chat.last_message_id.as_deref()?).ok()?;
            (now > since).then_some((chat.id.clone(), since))
        });
        let newer: Vec<_> = newer.take(CATCH_UP_CHATS).collect();
        for (at, (chat_id, since)) in newer.into_iter().enumerate() {
            if at > 0 {
                tokio::time::sleep(paced(CATCH_UP_SPACING)).await;
            }
            let page = match client.history(&chat_id, None, HISTORY_LIMIT).await {
                Ok(page) => page,
                Err(
                    crate::Error::CaptchaRequired(_)
                    | crate::Error::ActionRequired(_)
                    | crate::Error::EdgeRefused { .. },
                ) => break,
                Err(_) => continue,
            };
            let mut inner = self.inner.lock().expect("discord account lock");
            // Oldest first, as they came.
            for message in page.messages.iter().rev() {
                if snowflake::parse_id(&message.id).unwrap_or(0) <= since {
                    continue;
                }
                let parts = convert_message(message, None, &mut inner);
                inner
                    .last_messages
                    .insert(chat_id.clone(), parts[0].clone());
                for message in parts {
                    inner.push_event(LiveEvent::Message {
                        chat_id: format!("{}:{chat_id}", self.id),
                        message,
                    });
                }
            }
        }
        self.notify.notify_waiters();
    }

    /// Resolves a namespaced chat or topic ID (`<account>:<chat>` or
    /// `<account>:<forum>~t<num>`) into `(discord_target_id, base_chat_id,
    /// draft_key, optional_forum_and_topic_snowflakes, optional_thread_tag)`.
    fn resolve_target(&self, chat_id: &str) -> Result<ResolvedTarget, String> {
        let stripped = strip_account_prefix(&self.id, chat_id)?;
        if let Some((forum_id, suffix)) = stripped.split_once('~') {
            if let Some(num_str) = suffix.strip_prefix('t') {
                let topic_num: i32 = num_str
                    .parse()
                    .map_err(|_| "invalid Discord topic id".to_owned())?;
                let topic_snowflake = {
                    let inner = self.inner.lock().expect("discord account lock");
                    inner.topic_snowflake(topic_num)
                }
                .ok_or_else(|| "unknown Discord topic".to_owned())?;
                return Ok(ResolvedTarget {
                    discord_target: format!("{forum_id}~t{topic_snowflake}"),
                    raw_chat_id: forum_id.to_owned(),
                    base_chat_id: format!("{}:{forum_id}", self.id),
                    draft_key: format!("{forum_id}~t{topic_snowflake}"),
                    forum_topic: Some((forum_id.to_owned(), topic_snowflake)),
                    thread_tag: Some(format!("t{topic_num}")),
                });
            }
            return Err("unsupported Discord thread id".to_owned());
        }
        Ok(ResolvedTarget {
            discord_target: stripped.to_owned(),
            raw_chat_id: stripped.to_owned(),
            base_chat_id: format!("{}:{stripped}", self.id),
            draft_key: stripped.to_owned(),
            forum_topic: None,
            thread_tag: None,
        })
    }

    async fn ensure_file_cached(&self, file_id: i32) -> Result<PathBuf, String> {
        let (url, dest, existing) = {
            let inner = self.inner.lock().expect("discord account lock");
            let entry = inner
                .files
                .get(&file_id)
                .ok_or_else(|| "FILE_NOT_FOUND".to_owned())?;
            let dest = file_copy_path(&self.dir, &inner, file_id)
                .ok_or_else(|| "FILE_NOT_FOUND".to_owned())?;
            (entry.url.clone(), dest, entry.cached_path.clone())
        };

        if let Some(path) = existing {
            if tokio::fs::metadata(&path).await.is_ok() {
                return Ok(path);
            }
        }

        let cache_dir = self.dir.join(FILES_DIR);
        tokio::fs::create_dir_all(&cache_dir)
            .await
            .map_err(|err| format!("FILE_NOT_DOWNLOADED: {err}"))?;
        if tokio::fs::metadata(&dest).await.is_ok() {
            let mut inner = self.inner.lock().expect("discord account lock");
            if let Some(entry) = inner.files.get_mut(&file_id) {
                entry.cached_path = Some(dest.clone());
            }
            return Ok(dest);
        }

        let bytes = self
            .client()?
            .download_url(&url)
            .await
            .map_err(|err| format!("FILE_NOT_DOWNLOADED: {err}"))?;
        // A leading dot: no copy's name starts with one (`safe_filename`).
        let tmp = cache_dir.join(format!(".{}.tmp", fresh_part_name()));
        tokio::fs::write(&tmp, &bytes)
            .await
            .map_err(|err| format!("FILE_NOT_DOWNLOADED: {err}"))?;
        tokio::fs::rename(&tmp, &dest)
            .await
            .map_err(|err| format!("FILE_NOT_DOWNLOADED: {err}"))?;

        let mut inner = self.inner.lock().expect("discord account lock");
        if let Some(entry) = inner.files.get_mut(&file_id) {
            entry.cached_path = Some(dest.clone());
        }
        Ok(dest)
    }

    /// `parts`: the page messages of the one that was sent.
    fn schedule_sent_confirmation(self: &Arc<Self>, target: &ResolvedTarget, parts: Vec<Message>) {
        let rt = Arc::clone(self);
        let base_chat_id = target.base_chat_id.clone();
        let raw_chat_id = target.raw_chat_id.clone();
        let thread_tag = target.thread_tag.clone();
        tokio::spawn(async move {
            // Brief yield so the page applies the IPC response before the Sent
            // confirmation clears its optimistic `sending: true` state.
            tokio::time::sleep(Duration::from_millis(80)).await;
            for message in parts {
                rt.push_event(LiveEvent::Sent {
                    chat_id: base_chat_id.clone(),
                    old_id: message.id.clone(),
                    message,
                });
            }
            rt.show_preview(&raw_chat_id, thread_tag).await;
        });
    }

    /// The chat's row as it is now.
    async fn show_preview(self: &Arc<Self>, raw_chat_id: &str, thread_tag: Option<String>) {
        if let Ok(chats) = self.chats().await {
            if let Some(chat) = chats.iter().find(|c| c.id == raw_chat_id) {
                let mut preview = {
                    let mut inner = self.inner.lock().expect("discord account lock");
                    convert_preview(&self.id, chat, &mut inner)
                };
                preview.thread = thread_tag;
                self.push_event(LiveEvent::Preview { preview });
                self.start_counts();
            }
            self.keep_lines(&chats).await;
        }
    }

    /// Asks for a message this run has not seen: the page keeps those of
    /// earlier runs.
    async fn know_message(&self, target: &ResolvedTarget, message_id: &str) -> Result<(), String> {
        let known = |rt: &Self| {
            let inner = rt.inner.lock().expect("discord account lock");
            inner.message_meta.contains_key(message_id)
        };
        if known(self) {
            return Ok(());
        }
        let before = snowflake::parse_id(message_id).map_err(|err| err.to_string())?;
        let before = before.saturating_add(1).to_string();
        let page = self
            .client()?
            .history(&target.discord_target, Some(&before), 1)
            .await
            .map_err(|err| err.to_string())?;
        if let Some(message) = page.messages.iter().find(|one| one.id == message_id) {
            let mut inner = self.inner.lock().expect("discord account lock");
            convert_message(message, target.thread_tag.clone(), &mut inner);
        }
        Ok(())
    }

    fn connection(&self) -> Connection {
        self.inner.lock().expect("discord account lock").connection
    }

    /// Whether Discord ended the login, or the app closed the account.
    fn gone(&self) -> bool {
        self.logged_out.load(Ordering::Relaxed)
            || self.inner.lock().expect("discord account lock").closed
    }

    /// The newest message known of a chat or topic; without one, the id of
    /// a message a minute old.
    fn last_id(&self, target: &ResolvedTarget) -> u64 {
        let inner = self.inner.lock().expect("discord account lock");
        let known = inner
            .last_messages
            .get(target.key())
            .and_then(|message| snowflake::parse_id(base_id(&message.id)).ok());
        known.unwrap_or_else(|| {
            let now = snowflake::parse_id(&snowflake::generate_nonce()).unwrap_or(0);
            now.saturating_sub(60_000 << 22)
        })
    }

    /// Takes a message this account just sent into the chat list, and answers
    /// its page messages.
    fn sent(&self, target: &ResolvedTarget, sent: &dmodel::Message) -> Vec<Message> {
        let mut inner = self.inner.lock().expect("discord account lock");
        let parts = convert_message(sent, target.thread_tag.clone(), &mut inner);
        inner
            .last_messages
            .insert(target.key().to_owned(), parts[0].clone());
        if target.forum_topic.is_some() {
            inner
                .last_messages
                .insert(target.raw_chat_id.clone(), parts[0].clone());
        }
        parts
    }

    async fn clear_draft(&self, target: &ResolvedTarget) {
        let cleared = {
            let mut inner = self.inner.lock().expect("discord account lock");
            inner.drafts.remove(&target.draft_key).is_some()
        };
        if cleared {
            let _ = self.save_drafts().await;
        }
    }

    /// Writes the drafts as they are once the writers before are done.
    async fn save_drafts(&self) -> Result<(), String> {
        let failed = |err: std::io::Error| format!("save drafts: {err}");
        let drafts = async {
            let inner = self.inner.lock().expect("discord account lock");
            Some(serde_json::to_vec(&inner.drafts).expect("drafts serialize"))
        };
        write_whole(&self.dir.join(DRAFTS_FILE), drafts)
            .await
            .map_err(failed)
    }

    /// Keeps a text until Discord can be reached, and sends it then.
    fn queue(self: &Arc<Self>, text: Outgoing) -> Message {
        let chat_id = text.target.base_chat_id.clone();
        let words = {
            let mut inner = self.inner.lock().expect("discord account lock");
            inner.words(&text.text).0
        };
        let shown = self.outbox.put(
            &chat_id,
            text.target.thread_tag.as_deref(),
            &words,
            text.reply_to.as_deref(),
        );
        let (outbox, weak, id) = (
            Arc::clone(&self.outbox),
            Arc::downgrade(self),
            shown.id.clone(),
        );
        tokio::spawn(async move {
            let (raw_chat_id, thread) = (
                text.target.raw_chat_id.clone(),
                text.target.thread_tag.clone(),
            );
            let text = tokio::sync::Mutex::new(text);
            let attempt = || async {
                match weak.upgrade() {
                    Some(rt) => rt.attempt(&mut *text.lock().await).await,
                    None => Attempt::Ended,
                }
            };
            let told = outbox
                .deliver(&chat_id, &id, attempt, tokio::time::sleep)
                .await;
            if let (Some(event), Some(rt)) = (told, weak.upgrade()) {
                rt.push_event(event);
                rt.show_preview(&raw_chat_id, thread).await;
            }
        });
        shown
    }

    async fn attempt(&self, text: &mut Outgoing) -> Attempt {
        if self.inner.lock().expect("discord account lock").closed {
            return Attempt::Ended;
        }
        if self.paused() {
            return Attempt::Held;
        }
        let client = match self.opened() {
            Ok(client) => client,
            Err(error) if self.logged_out.load(Ordering::Relaxed) => {
                return Attempt::Refused(error)
            }
            Err(_) => return Attempt::Unreached,
        };
        if text.unsure {
            // The answer was lost, maybe not the text: Discord's history
            // says, once the connection stands again.
            if self.connection() != Connection::Ready {
                return Attempt::Unreached;
            }
            match text.arrived(client).await {
                Ok(Some(sent)) => {
                    return Attempt::Sent(Box::new(self.sent(&text.target, &sent).remove(0)))
                }
                Ok(None) => text.unsure = false,
                Err(crate::Error::Unreachable(_) | crate::Error::Http(_)) => {
                    return Attempt::Unreached
                }
                Err(error) => return Attempt::Refused(error.to_string()),
            }
        }
        if let Err(error) = self.ask_before_stranger(client, &text.target).await {
            return Attempt::Refused(error);
        }
        // What is newer from here on may be this one.
        text.after = self.last_id(&text.target);
        match text.send(client).await {
            Ok(sent) => Attempt::Sent(Box::new(self.sent(&text.target, &sent).remove(0))),
            Err(crate::Error::Unreachable(_)) => Attempt::Unreached,
            Err(crate::Error::Http(_)) => {
                text.unsure = true;
                Attempt::Unreached
            }
            Err(crate::Error::ActionRequired(_)) => Attempt::Held,
            Err(error) => Attempt::Refused(error.to_string()),
        }
    }
}

/// A text on its way to Discord.
struct Outgoing {
    target: ResolvedTarget,
    text: String,
    reply_to: Option<String>,
    nonce: String,
    /// The newest message of the chat when it was last tried.
    after: u64,
    /// It went out, and no answer came: it may have arrived.
    unsure: bool,
    silent: bool,
}

impl Outgoing {
    async fn send(&self, client: &Client) -> crate::Result<dmodel::Message> {
        client
            .send_text_as(
                &self.nonce,
                &self.target.discord_target,
                &self.text,
                self.reply_to.as_deref(),
                self.silent,
            )
            .await
    }

    /// The text in its chat's newest messages, if it did arrive.
    async fn arrived(&self, client: &Client) -> crate::Result<Option<dmodel::Message>> {
        let page = client
            .history(&self.target.discord_target, None, HISTORY_LIMIT)
            .await?;
        Ok(page.messages.into_iter().find(|message| {
            message.outgoing
                && message.text == self.text
                && snowflake::parse_id(&message.id).is_ok_and(|id| id > self.after)
        }))
    }
}

/// While Discord wants the person to do something on its page, the account
/// says so, and nothing goes out until it is time to look again.
async fn rest_while_asked(rt: &std::sync::Weak<AccountRuntime>) {
    loop {
        let Some(rt) = rt.upgrade() else {
            return;
        };
        let left = rt.pacer.look(|pace, now| pace.look_in(now));
        let Some(left) = left.filter(|_| !rt.logged_out.load(Ordering::Relaxed)) else {
            return;
        };
        rt.set_trouble(pace::action_text("Discord"), Some(ACTION_PAGE.to_owned()));
        let shown = rt.inner.lock().expect("discord account lock").connection;
        if shown != Connection::ActionRequired {
            rt.set_connection(Connection::ActionRequired);
        }
        if left.is_zero() {
            rt.pacer.change(|pace, _| pace.look_begins());
            return;
        }
        let retry_now = Arc::clone(&rt.retry_now);
        drop(rt);
        tokio::select! {
            () = tokio::time::sleep(left.min(NAP)) => {}
            () = retry_now.notified() => {}
        }
    }
}

/// Follows what Discord wants of the person on an open connection: pauses
/// the account, looks again when it is time (or the person says so), and
/// goes on once it is over. The connection stays open meanwhile, silent but
/// for its heartbeat, as Discord's own client keeps it: that is how the end
/// is heard at once. Ends with the account.
async fn follow_asks(
    rt: std::sync::Weak<AccountRuntime>,
    mut asks: tokio::sync::watch::Receiver<Option<String>>,
    mut asked: bool,
) {
    loop {
        let mut looked = false;
        if asked {
            let heard = tokio::select! {
                heard = asks.changed() => heard.map(|()| true),
                () = rest_while_asked(&rt) => Ok(false),
            };
            let Ok(heard) = heard else {
                return;
            };
            if !heard {
                let Some(account) = rt.upgrade() else {
                    return;
                };
                // Not there once the login is over.
                let Ok(client) = account.opened().map(Arc::clone) else {
                    return;
                };
                drop(account);
                looked = true;
                client.look();
                drop(client);
                match tokio::time::timeout(LOOK_WAIT, asks.changed()).await {
                    Ok(Ok(())) => {}
                    Ok(Err(_)) => return,
                    Err(_) => {
                        let Some(account) = rt.upgrade() else {
                            return;
                        };
                        account.pacer.change(|pace, now| pace.look_failed(now));
                        continue;
                    }
                }
            }
        } else if asks.changed().await.is_err() {
            return;
        }
        asked = asks.borrow_and_update().is_some();
        let Some(account) = rt.upgrade() else {
            return;
        };
        if account.heard_asks(asked, looked) {
            account.set_connection(Connection::Ready);
            // Behind this, which goes on listening.
            tokio::spawn(async move { account.come_back().await });
        }
    }
}

struct ResolvedTarget {
    discord_target: String,
    raw_chat_id: String,
    base_chat_id: String,
    draft_key: String,
    forum_topic: Option<(String, String)>,
    thread_tag: Option<String>,
}

impl ResolvedTarget {
    /// What `last_messages` calls it.
    fn key(&self) -> &str {
        match &self.forum_topic {
            Some((_, topic)) => topic,
            None => &self.raw_chat_id,
        }
    }
}

fn valid_account_id(id: &str) -> Result<(), String> {
    let ok = !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if ok {
        Ok(())
    } else {
        Err("invalid Discord account id".to_owned())
    }
}

/// What the account is to someone, and what it may do about them, from
/// Discord's relationship type.
fn relation_of(me: bool, kind: u8) -> (Relation, Vec<PersonAction>) {
    use PersonAction::{Accept, Add, Block, Cancel, Decline, Remove, Unblock};
    if me {
        return (Relation::Me, Vec::new());
    }
    match kind {
        1 => (Relation::Friend, vec![Remove, Block]),
        2 => (Relation::Blocked, vec![Unblock]),
        3 => (Relation::Asks, vec![Accept, Decline, Block]),
        4 => (Relation::Asked, vec![Cancel, Block]),
        _ => (Relation::None, vec![Add, Block]),
    }
}

fn strip_account_prefix<'a>(account_id: &str, chat_id: &'a str) -> Result<&'a str, String> {
    let prefix = format!("{account_id}:");
    chat_id
        .strip_prefix(&prefix)
        .filter(|rest| !rest.is_empty())
        .ok_or_else(|| "chat id does not belong to this Discord account".to_owned())
}

fn map_chat_kind(kind: dmodel::ChatKind) -> ChatKind {
    match kind {
        dmodel::ChatKind::Dialog => ChatKind::Dialog,
        dmodel::ChatKind::Group | dmodel::ChatKind::Forum => ChatKind::Group,
    }
}

fn map_connection(state: dmodel::ConnectionState) -> Connection {
    match state {
        dmodel::ConnectionState::Connecting => Connection::Connecting,
        dmodel::ConnectionState::Ready => Connection::Ready,
        dmodel::ConnectionState::Reconnecting => Connection::Updating,
        dmodel::ConnectionState::Disconnected => Connection::WaitingForNetwork,
        dmodel::ConnectionState::LoggedOut => Connection::LoggedOut,
    }
}

fn map_media_kind(kind: dmodel::MediaKind) -> MediaKind {
    match kind {
        dmodel::MediaKind::Photo => MediaKind::Photo,
        dmodel::MediaKind::Video => MediaKind::Video,
        dmodel::MediaKind::Animation => MediaKind::Animation,
        dmodel::MediaKind::Sticker => MediaKind::Sticker,
        dmodel::MediaKind::Voice => MediaKind::Voice,
        dmodel::MediaKind::Audio => MediaKind::Audio,
        dmodel::MediaKind::Document => MediaKind::Document,
    }
}

fn media_preview_label(media: &dmodel::Media) -> String {
    match media.kind {
        dmodel::MediaKind::Photo => "Photo".to_owned(),
        dmodel::MediaKind::Video => "Video".to_owned(),
        dmodel::MediaKind::Animation => "GIF".to_owned(),
        dmodel::MediaKind::Sticker => "Sticker".to_owned(),
        dmodel::MediaKind::Voice => "Voice message".to_owned(),
        dmodel::MediaKind::Audio => {
            if media.filename.is_empty() {
                "Audio".to_owned()
            } else {
                media.filename.clone()
            }
        }
        dmodel::MediaKind::Document => {
            if media.filename.is_empty() {
                "File".to_owned()
            } else {
                media.filename.clone()
            }
        }
    }
}

fn convert_media(media: &dmodel::Media, caption: &str, inner: &mut AccountInner) -> Media {
    let file_id = inner.register_file(&media.url, &media.filename);
    let mime = media
        .mime
        .split(';')
        .next()
        .unwrap_or(&media.mime)
        .trim()
        .to_owned();
    let waveform: Vec<u8> = media.waveform.iter().map(|&b| b >> 3).collect();
    Media {
        kind: map_media_kind(media.kind),
        file_id,
        thumb_file_id: None,
        mini: None,
        width: media.width.and_then(|v| i32::try_from(v).ok()).unwrap_or(0),
        height: media
            .height
            .and_then(|v| i32::try_from(v).ok())
            .unwrap_or(0),
        duration: media
            .duration_secs
            .map(|d| d.round().clamp(0.0, i32::MAX as f64) as i32)
            .unwrap_or(0),
        name: media.filename.clone(),
        mime,
        size: i64::try_from(media.size).unwrap_or(i64::MAX),
        caption: caption.to_owned(),
        secret: false,
        spoiler: media.spoiler,
        destruct: None,
        kept: false,
        waveform,
        destroyed: false,
        set_id: None,
        listened: false,
    }
}

/// The one picture somebody or a chat (`of`) has, large, if any.
fn photo_page(
    rt: &AccountRuntime,
    url: Option<String>,
    of: &str,
    sender: Option<String>,
) -> PhotoPage {
    let Some(url) = url else {
        return PhotoPage::default();
    };
    let url = match url.split_once("?size=") {
        Some((base, _)) => format!("{base}?size=1024"),
        None => url,
    };
    let mut inner = rt.inner.lock().expect("discord account lock");
    let file = inner.register_file(&url, &format!("photo_{of}.png"));
    PhotoPage {
        photos: vec![Message {
            id: format!("photo-{of}-{file}"),
            sender: sender.map(|id| Sender {
                id,
                name: String::new(),
            }),
            media: Some(Media {
                kind: MediaKind::Photo,
                file_id: file,
                thumb_file_id: None,
                mini: None,
                width: 1024,
                height: 1024,
                duration: 0,
                name: format!("photo_{of}.png"),
                mime: "image/png".to_owned(),
                size: 0,
                caption: String::new(),
                secret: false,
                spoiler: false,
                destruct: None,
                kept: false,
                waveform: Vec::new(),
                destroyed: false,
                set_id: None,
                listened: false,
            }),
            ..Message::default()
        }],
        next: None,
    }
}

/// A message's files: its own, or the GIF its text is the address of.
fn files_of(msg: &dmodel::Message) -> Vec<dmodel::Media> {
    let mut files = msg.media.clone();
    if files.is_empty() {
        files.extend(embeds::gif(&msg.text, &msg.embeds));
    }
    files
}

/// The card of a message's embeds, with its picture.
fn card_of(found: &[Embed], inner: &mut AccountInner) -> Option<LinkPreview> {
    let (mut card, media) = {
        let names = inner.names.read().expect("names lock");
        embeds::card(found, &names)?
    };
    card.media = media
        .iter()
        .map(|media| convert_media(media, "", inner))
        .collect();
    Some(card)
}

/// A message as the page draws it: a page message for each of its files,
/// sharing `album`, or one without a file. At least one, the first with
/// everything that is the message's own ([`base_id`]).
fn convert_message(
    msg: &dmodel::Message,
    thread: Option<String>,
    inner: &mut AccountInner,
) -> Vec<Message> {
    {
        let mut names = inner.names.write().expect("names lock");
        for (user, name) in &msg.named {
            names
                .people
                .entry(user.clone())
                .or_insert_with(|| name.clone());
        }
        let sender = &msg.sender;
        names.know(&sender.id, &sender.name, &sender.username);
    }
    inner.heard_from(&msg.chat_id, &msg.sender.id);
    let files = files_of(msg);
    let gif = files.len() > msg.media.len();
    let (words, entities) = if gif {
        // Its text is only where the GIF is.
        Default::default()
    } else {
        inner.words(&msg.text)
    };
    let typed = (msg.outgoing && words != msg.text)
        .then(|| text::typed(&msg.text, &inner.names.read().expect("names lock")));
    let first_media = files.first();
    let media = first_media.map(|m| convert_media(m, &words, inner));
    let link_preview = if gif {
        None
    } else {
        card_of(&msg.embeds, inner)
    };
    // Media's name, a kind of message by name, or an app still at work.
    let mut label =
        words.is_empty() && msg.poll.is_none() || !msg.outgoing && words == crate::bots::THINKING;
    let text = if !words.is_empty() {
        words
    } else if let Some(m) = first_media {
        media_preview_label(m)
    } else {
        String::new()
    };

    let text = match &msg.poll {
        Some(poll) if text.is_empty() => poll.question.clone(),
        _ => text,
    };

    let reactions: Vec<Reaction> = msg
        .reactions
        .iter()
        .map(|r| Reaction {
            emoji: if r.custom_id.is_some() {
                String::new()
            } else {
                r.emoji.clone()
            },
            count: i32::try_from(r.count).unwrap_or(i32::MAX),
            chosen: r.chosen,
            custom: r.custom_id.clone(),
        })
        .collect();

    let ids = files.iter().map(|file| file.id.clone()).collect();
    inner.record_message_meta(&msg.id, msg.outgoing, reactions.clone(), ids);
    if let Some(meta) = inner.message_meta.get_mut(&msg.id) {
        meta.text.clone_from(&msg.text);
        meta.told = msg.service.is_some();
        meta.extras.clone_from(&msg.extras);
        meta.app.clone_from(&msg.app);
        let sticker = |file: &dmodel::Media| file.kind == dmodel::MediaKind::Sticker;
        meta.whole = !msg.outgoing || msg.forwarded || gif || msg.media.iter().any(sticker);
        meta.gif = files.first().filter(|_| gif).map(|file| crate::gifs::Gif {
            id: String::new(),
            url: msg.text.trim().to_owned(),
            src: file.url.clone(),
            width: file.width.unwrap_or(0),
            height: file.height.unwrap_or(0),
        });
    }
    if let Some(poll) = &msg.poll {
        inner.remember_poll(&msg.id, poll);
    }

    let reply = msg.reply.as_ref().map(|r| Reply {
        message_id: r.message_id.clone(),
        chat_id: String::new(),
        sender: r.sender.clone(),
        sender_id: r.sender_id.clone(),
        text: inner.words(&r.text).0,
        label: false,
        quoted: false,
    });

    let mut service = msg.service.clone();
    if let Some(ServiceEvent::Added { who } | ServiceEvent::Removed { who }) = &mut service {
        let names = inner.names.read().expect("names lock");
        for person in who {
            let id = person.id.trim_start_matches("user:");
            if let Some(name) = names.people.get(id) {
                person.name.clone_from(name);
            }
        }
    }
    let text = match &msg.unshown {
        Some(kind) if text.is_empty() => kind.clone(),
        _ => text,
    };
    label &= !text.is_empty();

    let mut first = Message {
        id: msg.id.clone(),
        text,
        label,
        entities,
        typed,
        big_emoji: None,
        outgoing: msg.outgoing,
        date: i32::try_from(msg.date).unwrap_or(0),
        media,
        sending: None,
        sender: Some(Sender {
            id: format!("user:{}", msg.sender.id),
            name: msg.sender.name.clone(),
        }),
        reply,
        forward: msg.forwarded.then(|| Forward {
            from: String::new(),
            source: String::new(),
            origin: ForwardOrigin::default(),
            chat_id: String::new(),
            message_id: String::new(),
            saved_chat_id: String::new(),
            saved_message_id: String::new(),
        }),
        album: (files.len() > 1).then(|| msg.id.clone()),
        silent: msg.silent,
        edited: msg.edited,
        reactions,
        earlier: Vec::new(),
        deleted: false,
        expired: false,
        expires: None,
        pinned: msg.pinned,
        thread,
        comments: None,
        poll: msg.poll.clone(),
        location: None,
        contacts: Vec::new(),
        scheduled: None,
        link_preview,
        link_media: None,
        carriage: None,
        extras: msg.extras.clone(),
        service,
        unshown: msg.unshown.clone(),
        views: None,
        author: None,
    };
    first.tell(&format!("user:{}", inner.me));
    let mut parts = Vec::with_capacity(files.len().max(1));
    for (at, file) in files.iter().enumerate().skip(1) {
        parts.push(Message {
            id: part_id(&msg.id, at),
            text: media_preview_label(file),
            label: true,
            media: Some(convert_media(file, "", inner)),
            reply: None,
            entities: Vec::new(),
            typed: None,
            link_preview: None,
            reactions: Vec::new(),
            poll: None,
            ..first.clone()
        });
    }
    parts.insert(0, first);
    parts
}

fn convert_preview(
    account_id: &str,
    chat: &dmodel::ChatPreview,
    inner: &mut AccountInner,
) -> ChatPreview {
    let photo = chat
        .icon_url
        .as_deref()
        .map(|url| inner.register_file(url, &format!("avatar_{}.png", chat.id)));
    let last = inner.last_line(chat);
    let kind = map_chat_kind(chat.kind);
    let by = last
        .as_ref()
        .and_then(|last| Some((last.outgoing, last.sender.clone()?)))
        .and_then(|(outgoing, name)| ChatPreview::by(&kind, outgoing, || name));
    let label = last.as_ref().is_some_and(|last| last.label);
    let (text, receipt) = match last {
        Some(last) => (
            last.text,
            if last.outgoing {
                Receipt::Sent
            } else {
                Receipt::None
            },
        ),
        None => (String::new(), Receipt::None),
    };
    let draft = inner.drafts.get(&chat.id).cloned().unwrap_or_default();
    // The sort key is the last activity's time, as WhatsApp's: one chat list
    // holds every network's chats, so a key in snowflakes would rank
    // Discord's above the others. "0" would mean a chat in no list.
    let order = chat.date.max(1).to_string();
    let unread = inner.unread_of(chat);

    ChatPreview {
        id: format!("{account_id}:{}", chat.id),
        text,
        label,
        by,
        date: i32::try_from(chat.date).unwrap_or(0),
        unread: unread.number(),
        unread_at_least: unread.at_least,
        receipt,
        draft,
        photo,
        mini: None,
        title: chat.title.clone(),
        kind,
        pinned: false,
        archived: false,
        order,
        muted: chat.muted,
        folders: Vec::new(),
        marked_unread: inner.marked.contains(&chat.id),
        read_outbox: String::new(),
        read_inbox: chat.last_read_message_id.clone().unwrap_or_default(),
        reactions: 0,
        auto_delete: 0,
        can_delete_for_all: false,
        forum: chat.kind == dmodel::ChatKind::Forum,
        thread: None,
        scheduled: false,
        mentions: i32::try_from(inner.mentions_of(chat)).unwrap_or(i32::MAX),
        carriage: None,
        closed: None,
        badge: None,
        sim: None,
        encrypted: false,
    }
}

fn topic_color(name: &str) -> i32 {
    let hash = name.bytes().fold(0usize, |acc, b| {
        acc.wrapping_mul(31).wrapping_add(usize::from(b))
    });
    TOPIC_COLORS[hash % TOPIC_COLORS.len()]
}

fn convert_topic(topic: &dmodel::Topic, inner: &mut AccountInner) -> ForumTopic {
    let topic_num = inner.topic_num(&topic.id);
    let draft_key = format!("{}~t{}", topic.forum_id, topic.id);
    let draft = inner.drafts.get(&draft_key).cloned().unwrap_or_default();
    let last = inner.last_messages.get(&topic.id).cloned();
    let order = topic
        .last_message_id
        .clone()
        .filter(|s| !s.is_empty() && s != "0")
        .unwrap_or_else(|| {
            (1_000_000 - topic.position.clamp(0, 999_999))
                .max(1)
                .to_string()
        });
    let state = inner.topic_state(topic);

    ForumTopic {
        info: TopicInfo {
            id: topic_num,
            name: topic.name.clone(),
            color: topic_color(&topic.name),
            emoji: String::new(),
            general: topic.name.eq_ignore_ascii_case("general"),
            closed: false,
            hidden: false,
            posts: topic.kind == dmodel::TopicKind::Posts,
            voice: topic.kind == dmodel::TopicKind::VoiceText,
            // Of a thread it is its channel.
            group: topic
                .category
                .clone()
                .filter(|_| topic.kind != dmodel::TopicKind::Thread)
                .unwrap_or_default(),
        },
        pinned: state.pinned,
        unread: state.unread.unwrap_or_default(),
        unread_at_least: state.unread_at_least,
        mentions: state.mentions,
        order,
        last,
        read_inbox: state.read_inbox,
        read_outbox: String::new(),
        draft,
        muted: state.muted,
    }
}

fn safe_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    let cleaned = cleaned.trim_start_matches('.');
    if cleaned.is_empty() {
        "file".to_owned()
    } else {
        cleaned.chars().take(80).collect()
    }
}

/// Where a file's downloaded copy is kept. File numbers start over at every
/// start, so the name is the file's own: a hash of its URL's path (Discord's
/// signed query changes as the link is refreshed; the path does not) and its
/// name.
fn file_copy_path(account_dir: &Path, inner: &AccountInner, file_id: i32) -> Option<PathBuf> {
    let entry = inner.files.get(&file_id)?;
    let path = entry.url.split(['?', '#']).next().unwrap_or(&entry.url);
    let digest = Sha256::digest(path.as_bytes());
    let key: String = digest[..16].iter().map(|b| format!("{b:02x}")).collect();
    Some(
        account_dir
            .join(FILES_DIR)
            .join(format!("{key}_{}", safe_filename(&entry.filename))),
    )
}

fn fresh_part_name() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    format!("{nanos}-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

fn part_path(account_dir: &Path, name: &str) -> Option<PathBuf> {
    let valid = !name.is_empty()
        && name.len() <= 48
        && name.bytes().all(|b| b.is_ascii_digit() || b == b'-');
    valid.then(|| account_dir.join(PARTS_DIR).join(name))
}

async fn load_chats(dir: &Path) -> Vec<dmodel::ChatPreview> {
    let Ok(bytes) = tokio::fs::read(dir.join(CHATS_FILE)).await else {
        return Vec::new();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

async fn save_chats(dir: &Path, chats: &[dmodel::ChatPreview]) -> Result<(), String> {
    let data = serde_json::to_vec(chats).map_err(|err| format!("encode chats: {err}"))?;
    write_whole(&dir.join(CHATS_FILE), async { Some(data) })
        .await
        .map_err(|err| format!("write chats: {err}"))
}

async fn load_unread(dir: &Path) -> HashMap<String, UnreadCount> {
    let Ok(bytes) = tokio::fs::read(dir.join(UNREAD_FILE)).await else {
        return HashMap::new();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

async fn save_unread(dir: &Path, unread: &HashMap<String, UnreadCount>) -> Result<(), String> {
    let data = serde_json::to_vec(unread).map_err(|err| format!("encode unread counts: {err}"))?;
    write_whole(&dir.join(UNREAD_FILE), async { Some(data) })
        .await
        .map_err(|err| format!("write unread counts: {err}"))
}

async fn load_drafts(dir: &Path) -> BTreeMap<String, String> {
    let path = dir.join(DRAFTS_FILE);
    let Ok(bytes) = tokio::fs::read(&path).await else {
        return BTreeMap::new();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

/// Unpacks Telegram's 5-bit packed base64 voice waveform into Discord's
/// `0..=255` waveform amplitude samples.
fn unpack_telegram_waveform_to_discord(b64: &str) -> Option<Vec<u8>> {
    if b64.is_empty() {
        return None;
    }
    let packed = STANDARD.decode(b64).ok()?;
    let total_bits = packed.len() * 8;
    let count = (total_bits / 5).min(256);
    if count == 0 {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let bit = i * 5;
        let byte_idx = bit / 8;
        let shift = bit % 8;
        let low = u16::from(packed[byte_idx]);
        let high = packed
            .get(byte_idx + 1)
            .copied()
            .map(u16::from)
            .unwrap_or(0);
        let sample_5bit = (((low | (high << 8)) >> shift) & 0x1f) as u8;
        out.push((sample_5bit << 3) | (sample_5bit >> 2));
    }
    Some(out)
}

async fn read_upload_bytes(account_dir: &Path, upload: &Upload) -> Result<Vec<u8>, String> {
    if let Some(ref part_name) = upload.part {
        let path = part_path(account_dir, part_name).ok_or_else(|| "FILE_INVALID".to_owned())?;
        let bytes = tokio::fs::read(&path)
            .await
            .map_err(|_| "FILE_INVALID".to_owned())?;
        let _ = tokio::fs::remove_file(&path).await;
        if bytes.is_empty() {
            return Err("FILE_INVALID".to_owned());
        }
        return Ok(bytes);
    }
    if upload.data.is_empty() {
        return Err("FILE_INVALID".to_owned());
    }
    STANDARD
        .decode(&upload.data)
        .map_err(|_| "FILE_INVALID".to_owned())
}

/// Sends files in one message, with their captions as its text; a voice
/// message goes alone.
async fn send_uploads(
    rt: &Arc<AccountRuntime>,
    target: &ResolvedTarget,
    uploads: Vec<Upload>,
) -> Result<Vec<Message>, String> {
    rt.ask_before_stranger(rt.client()?, target).await?;
    let captions: Vec<&str> = uploads
        .iter()
        .map(|upload| upload.caption.as_str())
        .filter(|caption| !caption.trim().is_empty())
        .collect();
    let caption = rt.spelled(&captions.join("\n"));
    let silent = uploads.iter().any(|upload| upload.options.silent);
    let caption = (!caption.is_empty()).then_some(caption.as_str());
    let reply_to = uploads
        .iter()
        .find_map(|upload| upload.reply_to.as_deref())
        .map(base_id);
    let sent = if let [upload] = &uploads[..] {
        if upload.kind != MediaKind::Voice {
            send_files(rt, target, &uploads, caption, reply_to, silent).await?
        } else {
            let bytes = read_upload_bytes(&rt.dir, upload).await?;
            let duration = (upload.duration > 0).then_some(f64::from(upload.duration));
            let waveform = unpack_telegram_waveform_to_discord(&upload.waveform);
            rt.client()?
                .send_voice(
                    &target.discord_target,
                    &bytes,
                    duration,
                    waveform.as_deref(),
                    reply_to,
                )
                .await
                .map_err(|err| err.to_string())?
        }
    } else {
        send_files(rt, target, &uploads, caption, reply_to, silent).await?
    };

    Ok(sent_message(rt, target, &sent))
}

async fn send_files(
    rt: &Arc<AccountRuntime>,
    target: &ResolvedTarget,
    uploads: &[Upload],
    caption: Option<&str>,
    reply_to: Option<&str>,
    silent: bool,
) -> Result<dmodel::Message, String> {
    let mut files = Vec::with_capacity(uploads.len());
    for upload in uploads {
        let bytes = read_upload_bytes(&rt.dir, upload).await?;
        let filename = if upload.name.is_empty() {
            "attachment.bin".to_owned()
        } else {
            upload.name.clone()
        };
        let mime = guess_mime(&filename).to_owned();
        files.push(UploadMedia {
            filename,
            mime,
            bytes,
            description: None,
        });
    }
    rt.client()?
        .send_files(&target.discord_target, &files, caption, reply_to, silent)
        .await
        .map_err(|err| err.to_string())
}

/// Takes in a message just sent, tells the page, and answers its page
/// messages.
fn sent_message(
    rt: &Arc<AccountRuntime>,
    target: &ResolvedTarget,
    sent: &dmodel::Message,
) -> Vec<Message> {
    let parts = rt.sent(target, sent);
    rt.schedule_sent_confirmation(target, parts.clone());
    parts
}

/// The pause between messages sent one after another.
pub(crate) async fn paced_pause() {
    tokio::time::sleep(paced(Duration::from_millis(700))).await;
}

/// How long an account offline at launch waits before trying again (then
/// twice as long each time, up to a minute).
const RECONNECT_FIRST_WAIT: Duration = Duration::from_secs(5);

/// How long a call on an account still connecting waits for it
/// (`AccountRuntime::connected`).
const CONNECT_WAIT: Duration = Duration::from_secs(20);

/// How long a QR code nobody scans is shown before a fresh one.
const QR_RENEW: Duration = Duration::from_secs(45);

/// Discord's accounts on this device, and the QR logins under way: what the
/// page asks of Discord, one method per command of the network contract.
/// Every method takes the account id first; chat ids are `<account>:<chat>`
/// (and `<account>:<forum>~t<topic>` for a server's topic).
pub struct Accounts {
    /// The directory the accounts live in, one directory each.
    root: PathBuf,
    /// Only this account of `root` (the network half's test accounts, kept
    /// side by side): see [`Accounts::single`].
    only: Option<String>,
    connect: Connector,
    first_wait: Duration,
    clock: Clock,
    accounts: RwLock<HashMap<String, Arc<AccountRuntime>>>,
    logins: RwLock<HashMap<String, (PendingQrLogin, tokio::time::Instant)>>,
    /// Logins are taken in one at a time ([`Accounts::adopt`]).
    adopting: tokio::sync::Mutex<()>,
    /// Where ghost mode is on (`Network::ghosts`).
    pub(crate) ghosts: Ghosts,
    /// Counts what happened in any account (`Network::news`).
    pub(crate) news: Arc<News>,
}

/// Whether `id` can be an account id: it names the account's directory.
pub fn valid_id(id: &str) -> Result<(), String> {
    valid_account_id(id)
}

/// Whether a profile says what the "About Me" is, an empty one too.
fn names_a_bio(profile: &serde_json::Value) -> bool {
    ["user_profile", "user"]
        .iter()
        .any(|part| profile[part].get("bio").is_some())
}

/// The "About Me" in a profile as the popout loads it.
fn bio_of(profile: &serde_json::Value) -> String {
    profile["user_profile"]["bio"]
        .as_str()
        .or_else(|| profile["user"]["bio"].as_str())
        .unwrap_or_default()
        .to_owned()
}

impl Accounts {
    /// The accounts kept under `root` (the app data directory's `discord`).
    /// Nothing is opened until [`restore`](Self::restore) or a login.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self::with_connector(root.into(), None, discord_connector(), RECONNECT_FIRST_WAIT)
    }

    /// The one account whose directory is `account_dir` (its
    /// `session.json` in it): its id is the directory's name, and the other
    /// accounts next to it are left alone.
    pub fn single(account_dir: impl AsRef<Path>) -> Self {
        let dir = account_dir.as_ref();
        let root = dir.parent().map(Path::to_path_buf).unwrap_or_default();
        let only = dir
            .file_name()
            .map(|name| name.to_string_lossy().into_owned());
        Self::with_connector(root, only, discord_connector(), RECONNECT_FIRST_WAIT)
    }

    fn with_connector(
        root: PathBuf,
        only: Option<String>,
        connect: Connector,
        first_wait: Duration,
    ) -> Self {
        Self {
            root,
            only,
            connect,
            first_wait,
            clock: wall_clock(),
            accounts: RwLock::new(HashMap::new()),
            logins: RwLock::new(HashMap::new()),
            adopting: tokio::sync::Mutex::new(()),
            ghosts: Ghosts::default(),
            news: Arc::default(),
        }
    }

    /// Ends every connection, a login under way included. `restore` opens
    /// the accounts again.
    pub async fn close(&self) {
        self.logins.write().await.clear();
        let open: Vec<_> = self.accounts.write().await.drain().collect();
        let mut leaving = Vec::new();
        for (_, rt) in &open {
            rt.shutdown();
            leaving.extend(rt.client.get().map(|client| client.left()));
        }
        futures_util::future::join_all(leaving).await;
    }

    /// An open account.
    async fn active(&self, id: &str) -> Result<Arc<AccountRuntime>, String> {
        valid_account_id(id)?;
        self.accounts
            .read()
            .await
            .get(id)
            .cloned()
            .ok_or_else(|| "Discord account is not logged in".to_owned())
    }

    /// The saved accounts, listed at once and connecting behind that. One
    /// Discord has logged out is listed too, and not tried.
    pub async fn restore(&self) -> Result<Vec<Account>, String> {
        let Ok(mut entries) = tokio::fs::read_dir(&self.root).await else {
            return Ok(Vec::new());
        };
        let mut ids = Vec::new();
        while let Ok(Some(entry)) = entries.next_entry().await {
            // A link to an account's directory is one too (the network
            // half links saved accounts into a root of their own).
            let Ok(meta) = tokio::fs::metadata(entry.path()).await else {
                continue;
            };
            if !meta.is_dir() {
                continue;
            }
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if valid_account_id(&name).is_err()
                || self.only.as_ref().is_some_and(|only| *only != name)
            {
                continue;
            }
            if tokio::fs::metadata(entry.path().join("session.json"))
                .await
                .is_ok()
            {
                ids.push(name);
            }
        }
        ids.sort();

        let mut restored = Vec::new();
        // Held throughout, so two restores at once do not connect one twice.
        let mut accounts = self.accounts.write().await;
        for id in ids {
            if let Some(rt) = accounts.get(&id) {
                // Restored before (a page reload): as it is now.
                if let Ok(account) = rt.build_account().await {
                    restored.push(account);
                }
                continue;
            }
            self.hide_as_told(&id, &self.root.join(&id)).await;
            let rt = match AccountRuntime::open(
                id.clone(),
                self.root.join(&id),
                self.clock.clone(),
                self.news.clone(),
            )
            .await
            {
                Ok(rt) => rt,
                Err(err) => {
                    eprintln!("discord restore: skipping an account: {err}");
                    continue;
                }
            };
            rt.keep_connecting(Arc::clone(&self.connect), self.first_wait);
            if let Ok(account) = rt.build_account().await {
                restored.push(account);
            }
            accounts.insert(id, rt);
        }
        Ok(restored)
    }

    /// Starts a QR login for a new account `id`: the link to show as a QR
    /// code, for Discord's app to scan.
    pub async fn begin_login(&self, id: &str) -> Result<AuthStep, String> {
        valid_account_id(id)?;
        let pending = PendingQrLogin::start()
            .await
            .map_err(|err| err.to_string())?;
        let link = pending.qr_url().to_owned();
        let started = tokio::time::Instant::now();
        let under_way = (pending, started);
        if let Some((old, _)) = self.logins.write().await.insert(id.to_owned(), under_way) {
            old.cancel();
        }
        Ok(AuthStep::Qr {
            id: id.to_owned(),
            link,
        })
    }

    /// Where a login stands: the QR link still, or the account once Discord
    /// let it in (then saved and connected).
    pub async fn poll(&self, id: &str) -> Result<AuthStep, String> {
        valid_account_id(id)?;
        let known = { self.accounts.read().await.get(id).cloned() };
        if let Some(rt) = known.filter(|rt| !rt.logged_out.load(Ordering::Relaxed)) {
            let account = rt.build_account().await?;
            return Ok(AuthStep::Authorized { account });
        }

        let (poll_state, unscanned, stale) = {
            let logins = self.logins.read().await;
            let (pending, started) = logins
                .get(id)
                .ok_or_else(|| "Discord login session not found".to_owned())?;
            let unscanned = !pending.scanned();
            (
                pending.poll(),
                unscanned,
                unscanned && started.elapsed() >= QR_RENEW,
            )
        };

        match poll_state {
            // A code nobody scanned in a while, or one Discord ended before
            // anybody scanned it: a fresh one, as Discord's own page shows.
            QrPollState::Pending { .. } if stale => self.begin_login(id).await,
            QrPollState::Failed(_) if unscanned => self.begin_login(id).await,
            QrPollState::Pending { url } => Ok(AuthStep::Qr {
                id: id.to_owned(),
                link: url,
            }),
            QrPollState::Failed(msg) => {
                self.logins.write().await.remove(id);
                Err(msg)
            }
            QrPollState::Authorized(session) => {
                self.logins.write().await.remove(id);
                self.adopt(id, *session).await
            }
        }
    }

    /// Saves a logged-in session as account `id` and connects it.
    /// A login of a user already here renews that account instead
    /// (`crm_chat_network::renewal`).
    async fn adopt(&self, id: &str, session: crate::Session) -> Result<AuthStep, String> {
        let _one = self.adopting.lock().await;
        if let Some(kept) = self.account_of(id, &session.user_id).await {
            return self.renew(&kept, session).await;
        }
        let dir = self.root.join(id);
        SessionStore::new(&dir)
            .save(&session)
            .await
            .map_err(|err| err.to_string())?;
        // A login anew takes an earlier refusal back.
        let _ = tokio::fs::remove_file(dir.join(LOGGED_OUT_FILE)).await;
        self.hide_as_told(id, &dir).await;
        let rt =
            AccountRuntime::open(id.to_owned(), dir, self.clock.clone(), self.news.clone()).await?;
        rt.pacer.reset();
        if !rt.try_connect(&self.connect).await {
            rt.keep_connecting(Arc::clone(&self.connect), self.first_wait);
        }
        let account = rt.build_account().await?;
        self.accounts.write().await.insert(id.to_owned(), rt);
        Ok(AuthStep::Authorized { account })
    }

    /// The account of Discord's `user` that a login under `login` renews.
    async fn account_of(&self, login: &str, user: &str) -> Option<String> {
        let accounts = self.accounts.read().await;
        let kept = accounts.values().map(|rt| renewal::Kept {
            id: rt.id.clone(),
            user: rt.self_user_id.clone(),
            works: !rt.logged_out.load(Ordering::Relaxed),
            added: renewal::added(&rt.dir),
        });
        renewal::renews(kept, login, user)
    }

    /// Puts a new login in the place of account `id`'s, which keeps its id
    /// and everything in its folder. A login Discord refuses at once, or one
    /// that cannot be saved, leaves the account with the session it had.
    ///
    /// The replaced session is not ended at Discord, as removing an account
    /// here does not end it either: a login on Discord's page may share the
    /// browser's cookies with it, and ending it takes a request with the old
    /// token right after a new login, which looks like an account taken over.
    /// Discord lists both under Devices, where the person can end the old.
    async fn renew(&self, id: &str, session: crate::Session) -> Result<AuthStep, String> {
        let dir = self.root.join(id);
        if let Some(old) = self.accounts.write().await.remove(id) {
            old.stopped().await;
        }
        let taken = async {
            let before = renewal::Before::read(&dir, &[SESSION_FILE, LOGGED_OUT_FILE, pace::FILE])
                .map_err(|err| err.to_string())?;
            let opened = async {
                SessionStore::new(&dir)
                    .save(&session)
                    .await
                    .map_err(|err| err.to_string())?;
                let _ = tokio::fs::remove_file(dir.join(LOGGED_OUT_FILE)).await;
                self.hide_as_told(id, &dir).await;
                let rt = AccountRuntime::open(
                    id.to_owned(),
                    dir.clone(),
                    self.clock.clone(),
                    self.news.clone(),
                )
                .await?;
                // What Discord wanted of the old login is not this one's.
                rt.pacer.reset();
                if !rt.try_connect(&self.connect).await {
                    rt.keep_connecting(Arc::clone(&self.connect), self.first_wait);
                } else if rt.logged_out.load(Ordering::Relaxed) {
                    rt.stopped().await;
                    return Err("Discord refused this login.".to_owned());
                }
                Ok(rt)
            }
            .await;
            if opened.is_err() {
                before.put_back().map_err(|err| err.to_string())?;
            }
            opened
        }
        .await;
        let (rt, error) = match taken {
            Ok(rt) => (rt, None),
            Err(error) => {
                let rt =
                    AccountRuntime::open(id.to_owned(), dir, self.clock.clone(), self.news.clone())
                        .await?;
                rt.keep_connecting(Arc::clone(&self.connect), self.first_wait);
                (rt, Some(error))
            }
        };
        self.accounts
            .write()
            .await
            .insert(id.to_owned(), Arc::clone(&rt));
        match error {
            Some(error) => Err(error),
            None => Ok(AuthStep::Authorized {
                account: match rt.build_account().await {
                    Ok(account) => account,
                    Err(_) => rt.offline_account(),
                },
            }),
        }
    }

    /// A login on Discord's own page (`window_login.rs`): `None` while the
    /// window holds no token yet; then the account, saved and connected,
    /// as the browser that logged in.
    pub async fn finish_window(
        &self,
        id: &str,
        login: crm_chat_network::WindowLogin,
    ) -> Result<Option<AuthStep>, String> {
        valid_account_id(id)?;
        let known = { self.accounts.read().await.get(id).cloned() };
        if let Some(rt) = known.filter(|rt| !rt.logged_out.load(Ordering::Relaxed)) {
            let account = rt.build_account().await?;
            return Ok(Some(AuthStep::Authorized { account }));
        }
        let Some(provisional) = crate::window_login::session_from_window(
            &login,
            crate::properties::FALLBACK_CLIENT_BUILD_NUMBER,
        ) else {
            return Ok(None);
        };
        let session = crate::client::session_with_user(provisional)
            .await
            .map_err(|err| err.to_string())?;
        self.adopt(id, session).await.map(Some)
    }

    /// A login with a token the person copied from their own browser. It
    /// goes on as that browser where the paste says which (copied as cURL),
    /// and as after a QR code otherwise. Discord says whose it is before
    /// anything is kept.
    pub async fn paste_login(
        &self,
        id: &str,
        keys: &crm_chat_network::Keys,
    ) -> Result<AuthStep, String> {
        valid_account_id(id)?;
        let session = crate::window_login::pasted_session(keys)
            .ok_or("This is not a Discord token. Copy the value of the authorization header.")?;
        let session = crate::client::session_with_user(session)
            .await
            .map_err(|err| match err {
                crate::Error::Unauthorized(_) => {
                    crm_chat_network::paste::refused("Discord").to_string()
                }
                err => err.to_string(),
            })?;
        self.adopt(id, session).await
    }

    /// Forgets the account here: its connection, its login under way, its
    /// directory.
    pub async fn logout(&self, id: &str) -> Result<(), String> {
        valid_account_id(id)?;
        if let Some((pending, _)) = self.logins.write().await.remove(id) {
            pending.cancel();
        }
        if let Some(rt) = self.accounts.write().await.remove(id) {
            rt.shutdown();
        }
        let dir = self.root.join(id);
        SessionStore::new(&dir).forget_hidden();
        match tokio::fs::remove_dir_all(&dir).await {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(format!("could not remove Discord session: {err}")),
        }
    }

    pub async fn load_account(&self, id: &str) -> Result<Account, String> {
        self.active(id).await?.build_account().await
    }

    /// Drops the account's gateway connection without a word; it connects
    /// again by itself (the network half's lost network).
    #[cfg(feature = "testing")]
    pub async fn drop_connections(&self, id: &str) -> Result<(), String> {
        let rt = self.active(id).await?;
        rt.client()?
            .drop_connection()
            .map_err(|err| err.to_string())
    }

    /// Takes the network from the account, or gives it back
    /// (`Network::lose_network`).
    #[cfg(any(test, feature = "testing"))]
    pub(crate) async fn lose_network(&self, id: &str, lost: bool) -> Result<(), String> {
        let rt = self.active(id).await?;
        rt.opened()?
            .lose_network(lost)
            .map_err(|err| err.to_string())
    }

    /// An account about to be opened stays hidden where ghost mode is on
    /// everywhere, from its first connection: a new one too.
    async fn hide_as_told(&self, id: &str, dir: &Path) {
        if let Some(hidden) = self.ghosts.everywhere(id) {
            let store = SessionStore::new(dir);
            store.hide(hidden);
            if let Err(error) = store.keep_hidden().await {
                eprintln!("discord: ghost mode was not kept: {error}");
            }
        }
    }

    /// Whether the account shows as online (`Network::stay_hidden`), now and
    /// after a restart. Discord is told first: it holds in the running app
    /// also when it cannot be kept, which is then the error.
    pub async fn stay_hidden(&self, id: &str, hidden: bool) -> Result<(), String> {
        let rt = self.active(id).await?;
        let store = SessionStore::new(&rt.dir);
        if store.hide(hidden) {
            if let Some(client) = rt.client.get() {
                client.presence_changed();
            } else {
                // One that is connecting may have read it before it changed.
                tokio::spawn(async move {
                    if let Ok(client) = rt.connected().await {
                        client.presence_changed();
                    }
                });
            }
        }
        store.keep_hidden().await.map_err(|err| err.to_string())
    }

    /// The device's network may have changed (a VPN taken off, Wi-Fi to mobile
    /// data): a wait after a refusal ends. The Gateway finds a dead connection
    /// by itself.
    pub async fn network_changed(&self, id: &str) -> Result<(), String> {
        let Ok(account) = self.active(id).await else {
            // Not logged in: nothing waits.
            return Ok(());
        };
        if let Ok(client) = account.client() {
            client.network_changed();
        }
        Ok(())
    }

    /// The person wants the account connected now, or did what Discord asked
    /// on its page: the app looks at once.
    pub async fn try_again(&self, id: &str) -> Result<(), String> {
        let rt = self.active(id).await?;
        rt.pacer.change(|pace, _| pace.person_asks());
        rt.retry_now.notify_one();
        Ok(())
    }

    /// How the account's connection stands.
    pub async fn connection(&self, id: &str) -> Result<Connection, String> {
        let rt = self.active(id).await?;
        let state = rt.inner.lock().expect("discord account lock").connection;
        Ok(state)
    }

    pub async fn chat_previews(&self, id: &str) -> Result<Vec<ChatPreview>, String> {
        self.active(id).await?.build_previews().await
    }

    /// A page of a server's topics (its text channels and threads); `next`
    /// is where the page before ended.
    pub async fn forum_topics(
        &self,
        id: &str,
        chat_id: &str,
        next: Option<&str>,
    ) -> Result<TopicPage, String> {
        let rt = self.active(id).await?;
        let stripped = strip_account_prefix(id, chat_id)?;
        if stripped.contains('~') {
            return rt.posts(chat_id, next).await;
        }
        let forum_id = stripped;
        let all_topics = rt.client()?.topics(forum_id).await;
        let total = i32::try_from(all_topics.len()).unwrap_or(i32::MAX);
        let start = next.and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
        let slice = if start >= all_topics.len() {
            &[][..]
        } else {
            let end = (start + TOPICS_PAGE_SIZE).min(all_topics.len());
            &all_topics[start..end]
        };
        let next_cursor =
            (start + slice.len() < all_topics.len()).then(|| (start + slice.len()).to_string());

        let topics = {
            let mut inner = rt.inner.lock().expect("discord account lock");
            slice.iter().map(|t| convert_topic(t, &mut inner)).collect()
        };
        Ok(TopicPage {
            topics,
            next: next_cursor,
            total,
        })
    }

    pub async fn forum_topic(
        &self,
        id: &str,
        chat_id: &str,
        topic_id: i32,
    ) -> Result<ForumTopic, String> {
        let rt = self.active(id).await?;
        let stripped = strip_account_prefix(id, chat_id)?;
        let forum_id = stripped.split('~').next().unwrap_or(stripped);
        let topic_snowflake = {
            let inner = rt.inner.lock().expect("discord account lock");
            inner.topic_snowflake(topic_id)
        }
        .ok_or_else(|| "unknown Discord topic".to_owned())?;
        let topic = {
            let state = rt.client()?.state().read().await;
            state.topic(forum_id, &topic_snowflake).cloned()
        };
        let topic = topic.ok_or_else(|| "Discord topic not found".to_owned())?;
        let mut inner = rt.inner.lock().expect("discord account lock");
        Ok(convert_topic(&topic, &mut inner))
    }

    /// A page of a chat's history, oldest first: the newest, or the one
    /// before message `before`.
    pub async fn messages(
        &self,
        id: &str,
        chat_id: &str,
        before: Option<&str>,
    ) -> Result<Vec<Message>, String> {
        let rt = self.active(id).await?;
        let client = rt.connected().await?;
        let target = rt.resolve_target(chat_id)?;
        if let Some((ref forum_id, ref topic_snowflake)) = target.forum_topic {
            if client.holds_posts(forum_id, topic_snowflake).await {
                return Ok(Vec::new());
            }
            let _ = client.subscribe_topic(forum_id, Some(topic_snowflake));
        }

        let page = client
            .history(&target.discord_target, before.map(base_id), HISTORY_LIMIT)
            .await
            .map_err(|err| why_not_loaded(&err))?;

        // `Client::history` returns newest first; the page contract expects
        // oldest first.
        let mut messages = {
            let mut inner = rt.inner.lock().expect("discord account lock");
            page.messages
                .iter()
                .rev()
                .flat_map(|m| convert_message(m, target.thread_tag.clone(), &mut inner))
                .collect::<Vec<_>>()
        };

        if before.is_none() {
            // Of one with several files, the part with its text.
            let newest = messages.last().map(|last| base_id(&last.id));
            let newest = messages.iter().find(|m| Some(m.id.as_str()) == newest);
            if let Some(newest) = newest.cloned() {
                {
                    let mut inner = rt.inner.lock().expect("discord account lock");
                    let key = target
                        .forum_topic
                        .as_ref()
                        .map(|(_, tid)| tid.clone())
                        .unwrap_or_else(|| target.raw_chat_id.clone());
                    inner.last_messages.insert(key, newest.clone());
                    if target.forum_topic.is_some() {
                        inner
                            .last_messages
                            .insert(target.raw_chat_id.clone(), newest);
                    }
                }
                if let Ok(chats) = rt.chats().await {
                    if let Some(chat) = chats.iter().find(|c| c.id == target.raw_chat_id) {
                        let preview = {
                            let mut inner = rt.inner.lock().expect("discord account lock");
                            convert_preview(&rt.id, chat, &mut inner)
                        };
                        rt.push_event(LiveEvent::Preview { preview });
                        rt.start_counts();
                    }
                }
            }
        }

        // Keep chronological order explicit; a message's files stay in theirs.
        messages.sort_by_key(|m| snowflake::parse_id(base_id(&m.id)).unwrap_or(0));
        if before.is_none() {
            let waiting = rt.outbox.of(&target.base_chat_id);
            messages.extend(
                waiting
                    .into_iter()
                    .filter(|m| m.thread == target.thread_tag),
            );
        }
        Ok(messages)
    }

    /// Discord's messages (newest first) as the page shows them, oldest
    /// first.
    fn shown(
        rt: &AccountRuntime,
        target: &ResolvedTarget,
        messages: &[dmodel::Message],
    ) -> Vec<Message> {
        let mut inner = rt.inner.lock().expect("discord account lock");
        let mut shown: Vec<Message> = messages
            .iter()
            .flat_map(|message| convert_message(message, target.thread_tag.clone(), &mut inner))
            .collect();
        shown.sort_by_key(|message| snowflake::parse_id(base_id(&message.id)).unwrap_or(0));
        shown
    }

    pub async fn messages_around(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
    ) -> Result<Vec<Message>, String> {
        let rt = self.active(id).await?;
        let client = rt.connected().await?;
        let target = rt.resolve_target(chat_id)?;
        let found = client.around(&target.discord_target, message).await;
        let shown = Self::shown(&rt, &target, &found.map_err(|err| why_not_loaded(&err))?);
        // The place read up to may be no message, or one deleted since: what
        // is around it shows where the unread ones begin.
        let read = client.last_read_message_id(&target.discord_target).await;
        if shown.iter().any(|known| known.id == message)
            || (!shown.is_empty() && read.as_deref() == Some(message))
        {
            Ok(shown)
        } else {
            Err("This message is not in the chat any more.".to_owned())
        }
    }

    pub async fn messages_after(
        &self,
        id: &str,
        chat_id: &str,
        after: &str,
    ) -> Result<Vec<Message>, String> {
        let rt = self.active(id).await?;
        let client = rt.connected().await?;
        let target = rt.resolve_target(chat_id)?;
        let found = client.after(&target.discord_target, after).await;
        Ok(Self::shown(
            &rt,
            &target,
            &found.map_err(|err| why_not_loaded(&err))?,
        ))
    }

    /// The messages of every DM and group DM holding `query`. Discord
    /// searches the servers one by one only, from inside each.
    pub async fn search_messages(
        &self,
        id: &str,
        query: &str,
    ) -> Result<Vec<FoundMessage>, String> {
        if query.trim().is_empty() {
            return Ok(Vec::new());
        }
        let rt = self.active(id).await?;
        let client = rt.connected().await?;
        let found = client.search_everywhere(query).await;
        let found = found.map_err(|err| err.to_string())?;
        let mut inner = rt.inner.lock().expect("discord account lock");
        Ok(found
            .iter()
            .map(|message| FoundMessage {
                chat_id: format!("{id}:{}", message.chat_id),
                message: convert_message(message, None, &mut inner).remove(0),
            })
            .collect())
    }

    /// A chat's messages holding `query`, newest first; from `sender` when
    /// given.
    pub async fn search_chat_from(
        &self,
        id: &str,
        chat_id: &str,
        query: &str,
        sender: Option<&str>,
    ) -> Result<Vec<Message>, String> {
        if query.trim().is_empty() && sender.is_none() {
            return Ok(Vec::new());
        }
        let rt = self.active(id).await?;
        let client = rt.connected().await?;
        let target = rt.resolve_target(chat_id)?;
        let me = client.current_user_id().await;
        let sender = sender.map(|sender| match sender {
            "me" => me.as_str(),
            sender => sender.strip_prefix("user:").unwrap_or(sender),
        });
        let chats = rt.chats().await.map_err(|err| err.to_string())?;
        let server = target.forum_topic.is_none()
            && chats
                .iter()
                .any(|chat| chat.id == target.raw_chat_id && chat.kind == dmodel::ChatKind::Forum);
        let found = client
            .search(&target.discord_target, server, query, sender)
            .await
            .map_err(|err| err.to_string())?;
        let mut shown = Self::shown(&rt, &target, &found);
        shown.reverse();
        Ok(shown)
    }

    /// The members of a group DM whose name holds `query`.
    pub async fn search_members(
        &self,
        id: &str,
        chat_id: &str,
        query: &str,
    ) -> Result<Vec<Sender>, String> {
        let members = self.group_members(id, chat_id).await?.members;
        Ok(members
            .into_iter()
            .map(|member| Sender {
                id: format!("user:{}", member.person.user),
                name: member.person.name,
            })
            .filter(|member| crm_chat_network::holds(&member.name, query))
            .collect())
    }

    /// What happened since the last call (`first`: since the page opened):
    /// waits up to 25 s for something, then answers, maybe nothing.
    pub async fn updates(&self, id: &str, first: bool) -> Result<Vec<LiveEvent>, String> {
        let rt = self.active(id).await?;
        // Registered before the queue is read, so an event pushed in between
        // still wakes this wait (`notify_waiters` keeps no permit).
        let mut notified = std::pin::pin!(rt.notify.notified());
        notified.as_mut().enable();
        let immediate = {
            let mut inner = rt.inner.lock().expect("discord account lock");
            if inner.closed {
                return Err("Discord account is not logged in".to_owned());
            }
            let mut out = Vec::new();
            if first {
                out.push(LiveEvent::Connection {
                    state: inner.connection,
                });
                let (text, page) = inner.trouble.clone();
                if !text.is_empty() {
                    out.push(LiveEvent::Trouble { text, page });
                }
            }
            out.extend(inner.events.drain(..));
            out
        };
        if !immediate.is_empty() || first {
            return Ok(immediate);
        }

        let _ = tokio::time::timeout(UPDATES_TIMEOUT, notified).await;

        let mut inner = rt.inner.lock().expect("discord account lock");
        if inner.closed {
            return Err("Discord account is not logged in".to_owned());
        }
        Ok(inner.events.drain(..).collect())
    }

    /// Sends a text, as a reply to `reply_to` when given; the chat's draft
    /// goes. While Discord cannot be reached it waits, marked as being
    /// sent, and goes once it can.
    pub async fn send_message(
        &self,
        id: &str,
        chat_id: &str,
        text: &str,
        reply_to: Option<&str>,
        silent: bool,
    ) -> Result<Message, String> {
        let rt = self.active(id).await?;
        let target = rt.resolve_target(chat_id)?;
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err("message is empty".to_owned());
        }
        let mut text = Outgoing {
            text: rt.spelled(trimmed),
            reply_to: reply_to
                .filter(|reply| !reply.is_empty())
                .map(|reply| base_id(reply).to_owned()),
            nonce: snowflake::generate_nonce(),
            after: rt.last_id(&target),
            unsure: false,
            silent,
            target,
        };
        let waits = rt.outbox.waits(&text.target.base_chat_id)
            || rt.connection() == Connection::WaitingForNetwork;
        if !waits {
            match rt.connected().await {
                Ok(client) => {
                    rt.ask_before_stranger(&client, &text.target).await?;
                    match text.send(&client).await {
                        Ok(sent) => {
                            let sent = rt.sent(&text.target, &sent).remove(0);
                            rt.clear_draft(&text.target).await;
                            rt.schedule_sent_confirmation(&text.target, vec![sent.clone()]);
                            return Ok(sent);
                        }
                        Err(crate::Error::Unreachable(_)) => {}
                        Err(crate::Error::Http(_)) => text.unsure = true,
                        Err(error) => return Err(error.to_string()),
                    }
                }
                Err(error) if rt.gone() || rt.paused() => return Err(error),
                Err(_) => {}
            }
        } else if rt.paused() {
            return Err(pace::paused_text("Discord"));
        }
        rt.clear_draft(&text.target).await;
        Ok(rt.queue(text))
    }

    /// Replaces the text of one of this account's messages.
    pub async fn edit_message(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
        text: &str,
    ) -> Result<Message, String> {
        let rt = self.active(id).await?;
        let target = rt.resolve_target(chat_id)?;
        let edited = rt
            .client()?
            .edit_message(
                &target.discord_target,
                base_id(message_id),
                &rt.spelled(text),
            )
            .await
            .map_err(|err| err.to_string())?;
        let mut inner = rt.inner.lock().expect("discord account lock");
        Ok(convert_message(&edited, target.thread_tag, &mut inner).remove(0))
    }

    /// The account's own user id (its snowflake), as another account names
    /// it among a group DM's members.
    pub async fn own_user_id(&self, id: &str) -> Result<String, String> {
        let rt = self.active(id).await?;
        let user = rt.client()?.current_user_id().await;
        if user.is_empty() {
            return Err("Discord has not said who this account is yet.".into());
        }
        Ok(user)
    }

    /// Makes a group DM of the account and `members` (user ids, its
    /// friends), named `title`.
    pub async fn create_group(
        &self,
        id: &str,
        title: &str,
        members: &[String],
    ) -> Result<Chat, String> {
        let rt = self.active(id).await?;
        let made = rt
            .client()?
            .create_group(title, members)
            .await
            .map_err(|err| err.to_string())?;
        Ok(Chat {
            id: format!("{id}:{}", made.id),
            title: made.title,
            kind: ChatKind::Group,
        })
    }

    /// Leaves a group DM.
    pub async fn leave_group(&self, id: &str, chat_id: &str) -> Result<(), String> {
        let rt = self.active(id).await?;
        if let Ok((server, None)) = rt.known_server(chat_id).await {
            let left = rt.client()?.leave_server(&server).await;
            return left.map_err(|err| err.to_string());
        }
        let channel = self.group_channel(&rt, id, chat_id).await?;
        rt.client()?
            .leave_group(&channel)
            .await
            .map_err(|err| err.to_string())
    }

    /// Ends a group DM the account owns: every other member removed, then
    /// the account leaves (Discord has no deleting one). A server of its own
    /// is taken down.
    pub async fn delete_group(&self, id: &str, chat_id: &str) -> Result<(), String> {
        let rt = self.active(id).await?;
        if let Ok((server, None)) = rt.known_server(chat_id).await {
            let gone = rt.client()?.delete_server(&server).await;
            return gone.map_err(|err| err.to_string());
        }
        let channel = self.group_channel(&rt, id, chat_id).await?;
        rt.client()?
            .delete_group(&channel)
            .await
            .map_err(|err| err.to_string())
    }

    /// The channel of a group DM of the account's.
    async fn group_channel(
        &self,
        rt: &Arc<AccountRuntime>,
        id: &str,
        chat_id: &str,
    ) -> Result<String, String> {
        let channel = strip_account_prefix(id, chat_id)?.to_owned();
        let is_group = rt
            .client()?
            .chats()
            .await
            .map_err(|err| err.to_string())?
            .iter()
            .any(|chat| chat.id == channel && chat.kind == dmodel::ChatKind::Group);
        if !is_group {
            return Err(format!("{chat_id} is not a group DM"));
        }
        Ok(channel)
    }

    /// Deletes messages, for everyone: Discord has no deleting for oneself.
    /// One with several files goes with all of them.
    pub async fn delete_messages(
        &self,
        id: &str,
        chat_id: &str,
        message_ids: &[String],
    ) -> Result<(), String> {
        let rt = self.active(id).await?;
        let target = rt.resolve_target(chat_id)?;
        for (idx, mid) in whole(message_ids).into_iter().enumerate() {
            if idx > 0 {
                tokio::time::sleep(Duration::from_millis(400)).await;
            }
            rt.know_message(&target, mid).await?;
            let picked = message_ids.iter().filter(|id| base_id(id) == mid);
            let picked: Vec<usize> = picked.map(|id| part_of(id)).collect();
            let left = {
                let inner = rt.inner.lock().expect("discord account lock");
                inner.left_without(mid, &picked)
            };
            let client = rt.client()?;
            if left.is_empty() {
                client
                    .delete_message(&target.discord_target, mid)
                    .await
                    .map_err(|err| err.to_string())?;
                continue;
            }
            let now = client
                .keep_files(&target.discord_target, mid, &left)
                .await
                .map_err(|err| err.to_string())?;
            let page_chat = format!("{}:{}", rt.id, target.raw_chat_id);
            let events = {
                let mut inner = rt.inner.lock().expect("discord account lock");
                inner.edited(&page_chat, &now, target.thread_tag.clone(), None)
            };
            for event in events {
                rt.push_event(event);
            }
        }
        Ok(())
    }

    /// What the person can do with a message: edit and delete their own, pin
    /// in a DM or group DM; in a server pin, and delete others', by right.
    pub async fn message_actions(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
    ) -> Result<MessageActions, String> {
        let rt = self.active(id).await?;
        let target = rt.resolve_target(chat_id)?;
        // Without an answer it is as one of someone else's.
        let _ = rt.know_message(&target, base_id(message_id)).await;
        let (outgoing, told, goes_with) = {
            let inner = rt.inner.lock().expect("discord account lock");
            let meta = inner.message_meta.get(base_id(message_id));
            let (outgoing, told) = meta
                .map(|meta| (meta.outgoing, meta.told))
                .unwrap_or_default();
            (outgoing, told, inner.goes_with(message_id))
        };
        Ok(MessageActions {
            // The text is with the first file.
            can_edit: outgoing && !told && base_id(message_id) == message_id,
            can_delete_for_all: outgoing
                || (target.forum_topic.is_some() && rt.may(chat_id, right::MANAGE_MESSAGES).await),
            can_delete_for_self: false,
            can_reply: true,
            can_translate: false,
            goes_with,
            // The right to pin was part of the moderators' before.
            can_pin: rt
                .may(chat_id, right::PIN_MESSAGES | right::MANAGE_MESSAGES)
                .await,
            reactions: ["👍", "❤️", "😂", "😮", "😢", "🔥", "🎉"]
                .into_iter()
                .map(ToOwned::to_owned)
                .collect(),
            can_replace: false,
            only_listed_reactions: false,
            can_see_readers: false,
        })
    }

    pub async fn react(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
        emoji: &str,
        add: bool,
    ) -> Result<(), String> {
        let rt = self.active(id).await?;
        let target = rt.resolve_target(chat_id)?;
        let client = rt.client()?;
        let message_id = base_id(message_id);
        let done = if add {
            client
                .react(&target.discord_target, message_id, emoji)
                .await
        } else {
            client
                .unreact(&target.discord_target, message_id, emoji)
                .await
        };
        done.map_err(|err| err.to_string())
    }

    /// Sends a poll: Discord's never anonymous, and always ends.
    pub async fn send_poll(
        &self,
        id: &str,
        chat_id: &str,
        poll: &NewPoll,
    ) -> Result<Message, String> {
        let request = polls::request_of(poll)?;
        let rt = self.active(id).await?;
        let target = rt.resolve_target(chat_id)?;
        let client = rt.connected().await?;
        rt.ask_before_stranger(&client, &target).await?;
        let sent = client
            .send_poll(&target.discord_target, request)
            .await
            .map_err(|err| err.to_string())?;
        let mut inner = rt.inner.lock().expect("discord account lock");
        Ok(convert_message(&sent, target.thread_tag, &mut inner).remove(0))
    }

    pub async fn vote(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
        answers: &[i32],
    ) -> Result<(), String> {
        let rt = self.active(id).await?;
        let target = rt.resolve_target(chat_id)?;
        rt.client()?
            .vote(&target.discord_target, message_id, answers)
            .await
            .map_err(|err| err.to_string())
    }

    pub async fn poll_voters(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
        answer: i32,
    ) -> Result<Vec<String>, String> {
        let rt = self.active(id).await?;
        let target = rt.resolve_target(chat_id)?;
        rt.client()?
            .poll_voters(&target.discord_target, message_id, answer)
            .await
            .map_err(|err| err.to_string())
    }

    pub async fn stop_poll(&self, id: &str, chat_id: &str, message_id: &str) -> Result<(), String> {
        let rt = self.active(id).await?;
        let target = rt.resolve_target(chat_id)?;
        rt.client()?
            .end_poll(&target.discord_target, message_id)
            .await
            .map_err(|err| err.to_string())
    }

    /// Marks the chat read up to the newest of `message_ids`.
    pub async fn mark_read(
        &self,
        id: &str,
        chat_id: &str,
        message_ids: &[String],
    ) -> Result<(), String> {
        let telling = self.read_now(id, chat_id, message_ids);
        self.ghosts
            .during(id, chat_id, telling)
            .await
            .unwrap_or(Ok(()))
    }

    async fn read_now(
        &self,
        id: &str,
        chat_id: &str,
        message_ids: &[String],
    ) -> Result<(), String> {
        let rt = self.active(id).await?;
        let target = rt.resolve_target(chat_id)?;
        let newest = message_ids
            .iter()
            .map(|mid| base_id(mid))
            .filter_map(|mid| snowflake::parse_id(mid).ok().map(|n| (n, mid)))
            .max_by_key(|(n, _)| *n)
            .map(|(_, s)| s);
        if let Ok(channel) = strip_account_prefix(id, chat_id) {
            rt.inner
                .lock()
                .expect("discord account lock")
                .marked
                .remove(channel);
        }
        let client = rt.connected().await?;
        match newest {
            Some(newest) => client.ack(&target.discord_target, newest).await,
            None => client.ack_deleted(&target.discord_target).await,
        }
        .map_err(|err| err.to_string())
    }

    /// Keeps the composer's text with the chat, on this device
    /// (`drafts.json`); "" clears it.
    pub async fn set_draft(&self, id: &str, chat_id: &str, text: &str) -> Result<(), String> {
        let rt = self.active(id).await?;
        let target = rt.resolve_target(chat_id)?;
        {
            let mut inner = rt.inner.lock().expect("discord account lock");
            if text.trim().is_empty() {
                inner.drafts.remove(&target.draft_key);
            } else {
                inner.drafts.insert(target.draft_key, text.to_owned());
            }
        }
        rt.save_drafts().await
    }

    /// Typing (and what Discord shows as typing: recording, uploading);
    /// other activities say nothing.
    pub async fn chat_action(
        &self,
        id: &str,
        chat_id: &str,
        action: Activity,
    ) -> Result<(), String> {
        let telling = self.type_now(id, chat_id, action);
        self.ghosts
            .during(id, chat_id, telling)
            .await
            .unwrap_or(Ok(()))
    }

    async fn type_now(&self, id: &str, chat_id: &str, action: Activity) -> Result<(), String> {
        let rt = self.active(id).await?;
        let target = rt.resolve_target(chat_id)?;
        if matches!(
            action,
            Activity::Typing
                | Activity::RecordingVoice
                | Activity::UploadingPhoto
                | Activity::UploadingVideo
                | Activity::UploadingDocument
        ) {
            rt.client()?
                .send_typing(&target.discord_target)
                .await
                .map_err(|err| err.to_string())?;
        }
        Ok(())
    }

    /// The chat's pinned message: the one pinned last.
    pub async fn pinned_message(&self, id: &str, chat_id: &str) -> Result<Option<Message>, String> {
        let rt = self.active(id).await?;
        let target = rt.resolve_target(chat_id)?;
        let pins = rt
            .client()?
            .pinned_messages(&target.discord_target)
            .await
            .map_err(|err| err.to_string())?;
        let mut inner = rt.inner.lock().expect("discord account lock");
        Ok(pins
            .first()
            .map(|m| convert_message(m, target.thread_tag.clone(), &mut inner).remove(0)))
    }

    pub async fn set_message_pinned(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
        pinned: bool,
    ) -> Result<(), String> {
        let rt = self.active(id).await?;
        let target = rt.resolve_target(chat_id)?;
        rt.client()?
            .set_pinned(&target.discord_target, base_id(message_id), pinned)
            .await
            .map_err(|err| err.to_string())
    }

    // Chats and people.

    /// The DM or group DM a chat id names.
    async fn private_channel(
        &self,
        rt: &Arc<AccountRuntime>,
        id: &str,
        chat_id: &str,
    ) -> Result<(String, dmodel::ChatKind), String> {
        let channel = strip_account_prefix(id, chat_id)?.to_owned();
        let chats = rt.client()?.chats().await.map_err(|err| err.to_string())?;
        let kind = chats
            .iter()
            .find(|chat| chat.id == channel)
            .map(|chat| chat.kind)
            .filter(|kind| *kind != dmodel::ChatKind::Forum)
            .ok_or_else(|| "Only DMs and group DMs are closed or marked here".to_owned())?;
        Ok((channel, kind))
    }

    /// Closes a DM (Discord keeps its history, and a new message brings it
    /// back), or leaves a group DM. Nothing is deleted for the others.
    pub async fn delete_chat(&self, id: &str, chat_id: &str, revoke: bool) -> Result<(), String> {
        if revoke {
            return Err("Discord deletes no chat for the other side".to_owned());
        }
        let rt = self.active(id).await?;
        let chat = strip_account_prefix(id, chat_id)?.to_owned();
        let server = {
            let state = rt.client()?.state().read().await;
            state.forums.contains_key(&chat)
        };
        if server {
            let left = rt.client()?.leave_server(&chat).await;
            return left.map_err(|err| err.to_string());
        }
        let (channel, _) = self.private_channel(&rt, id, chat_id).await?;
        rt.client()?
            .close_chat(&channel)
            .await
            .map_err(|err| err.to_string())
    }

    /// "Mark Unread", or read up to the newest message.
    pub async fn set_chat_read(&self, id: &str, chat_id: &str, read: bool) -> Result<(), String> {
        let rt = self.active(id).await?;
        let (channel, _) = self.private_channel(&rt, id, chat_id).await?;
        let client = rt.client()?.clone();
        if read {
            let newest = client
                .chats()
                .await
                .map_err(|err| err.to_string())?
                .into_iter()
                .find(|chat| chat.id == channel)
                .and_then(|chat| chat.last_message_id);
            match newest {
                Some(newest) => self.mark_read(id, chat_id, &[newest]).await?,
                None => {
                    rt.inner
                        .lock()
                        .expect("discord account lock")
                        .marked
                        .remove(&channel);
                }
            }
            return Ok(());
        }
        client
            .mark_unread(&channel)
            .await
            .map_err(|err| err.to_string())?;
        rt.inner
            .lock()
            .expect("discord account lock")
            .marked
            .insert(channel);
        Ok(())
    }

    /// Someone as the page shows them, from what this account knows.
    async fn person_of(
        &self,
        rt: &Arc<AccountRuntime>,
        id: &str,
        user: &dmodel::Sender,
        bio: String,
    ) -> Result<Person, String> {
        let client = rt.client()?.clone();
        let me = client.current_user_id().await;
        let kind = client.relationship(&user.id).await;
        let dm = client.dm_with(&user.id).await;
        let (relation, actions) = relation_of(user.id == me, kind);
        let photo = user.avatar_url.as_deref().map(|url| {
            let mut inner = rt.inner.lock().expect("discord account lock");
            inner.register_file(url, &format!("avatar_{}.png", user.id))
        });
        Ok(Person {
            user: user.id.clone(),
            name: user.name.clone(),
            username: user.username.clone(),
            bio,
            photo,
            link: format!("https://discord.com/users/{}", user.id),
            relation,
            actions,
            chat_id: dm.map(|dm| format!("{id}:{dm}")),
            ..Person::default()
        })
    }

    /// Discord finds nobody by name for a client: these are the people of
    /// the account's DMs, friends and requests.
    pub async fn find_people(&self, id: &str, query: &str) -> Result<Vec<Person>, String> {
        let rt = self.active(id).await?;
        let found = rt.client()?.known_users(query).await;
        let mut people = Vec::new();
        for user in found.iter().take(50) {
            people.push(self.person_of(&rt, id, user, String::new()).await?);
        }
        Ok(people)
    }

    /// Someone's profile, as Discord's popout loads it.
    pub async fn person(&self, id: &str, user: &str) -> Result<Person, String> {
        let rt = self.active(id).await?;
        let client = rt.connected().await?;
        let profile = client
            .user_profile(user)
            .await
            .map_err(|err| err.to_string())?;
        let known = client
            .known_user(user)
            .await
            .ok_or_else(|| "Discord did not say who this is".to_owned())?;
        self.person_of(&rt, id, &known, bio_of(&profile)).await
    }

    /// This account's "About Me".
    pub async fn own_bio(&self, id: &str) -> Result<BioText, String> {
        let rt = self.active(id).await?;
        let client = rt.client()?.clone();
        let me = client.current_user_id().await;
        let profile = client.user_profile(&me).await;
        let profile = profile.map_err(|err| err.to_string())?;
        // What is not there is not known to be empty: an edit would be made
        // over a text nobody saw.
        if !names_a_bio(&profile) {
            return Err("Discord did not say what your bio is".to_owned());
        }
        Ok(ABOUT_ME.with(bio_of(&profile)))
    }

    pub async fn set_own_bio(&self, id: &str, text: &str) -> Result<BioText, String> {
        let text = ABOUT_ME.take(text)?;
        let rt = self.active(id).await?;
        let client = rt.client()?.clone();
        client.set_bio(&text).await.map_err(|err| err.to_string())?;
        Ok(ABOUT_ME.with(text))
    }

    pub async fn person_of_chat(&self, id: &str, chat_id: &str) -> Result<Option<Person>, String> {
        let rt = self.active(id).await?;
        let channel = strip_account_prefix(id, chat_id)?;
        let client = rt.connected().await?;
        let chats = client.chats().await.map_err(|err| err.to_string())?;
        let with = chats
            .iter()
            .find(|chat| chat.id == channel && chat.kind == dmodel::ChatKind::Dialog)
            .and_then(|chat| chat.recipient_ids.first().cloned());
        match with {
            Some(user) => self.person(id, &user).await.map(Some),
            None => Ok(None),
        }
    }

    /// Who is in a group DM, its owner first.
    pub async fn group_members(&self, id: &str, chat_id: &str) -> Result<MemberPage, String> {
        let rt = self.active(id).await?;
        let channel = strip_account_prefix(id, chat_id)?;
        let client = rt.connected().await?;
        let chats = client.chats().await.map_err(|err| err.to_string())?;
        let group = chats
            .into_iter()
            .find(|chat| chat.id == channel && chat.kind == dmodel::ChatKind::Group)
            .ok_or("Discord lists the members of group DMs only")?;
        let me = client.current_user_id().await;
        let mut members = Vec::new();
        for user in group.recipient_ids.iter().chain([&me]) {
            let known = client.known_user(user).await.unwrap_or(dmodel::Sender {
                id: user.clone(),
                name: "Someone on Discord".to_owned(),
                username: String::new(),
                avatar_url: None,
            });
            members.push(GroupMember {
                person: self.person_of(&rt, id, &known, String::new()).await?,
                role: if group.owner_id.as_ref() == Some(user) {
                    MemberRole::Owner
                } else {
                    MemberRole::Member
                },
            });
        }
        Ok(MemberPage::whole(members))
    }

    /// Friend requests, blocks and the rest, each as Discord's own button
    /// sends it, and only on the person's tap.
    pub async fn relate(
        &self,
        id: &str,
        user: &str,
        action: PersonAction,
    ) -> Result<Person, String> {
        let rt = self.active(id).await?;
        let client = rt.client()?.clone();
        let done = match action {
            PersonAction::Add | PersonAction::Accept => client.add_friend(user).await,
            PersonAction::Block => client.block(user).await,
            PersonAction::Cancel
            | PersonAction::Decline
            | PersonAction::Remove
            | PersonAction::Unblock => client.end_relationship(user).await,
            PersonAction::Follow | PersonAction::Unfollow => {
                return Err("Nobody is followed on Discord".to_owned())
            }
        };
        done.map_err(|err| err.to_string())?;
        let known = client.known_user(user).await.unwrap_or(dmodel::Sender {
            id: user.to_owned(),
            name: "Someone on Discord".to_owned(),
            username: String::new(),
            avatar_url: None,
        });
        // As the profile this was tapped on has it, asked for just before.
        let bio = client.user_profile(user).await;
        let bio = bio.map(|profile| bio_of(&profile)).unwrap_or_default();
        self.person_of(&rt, id, &known, bio).await
    }

    /// Friend requests both ways.
    pub async fn people_asking(&self, id: &str) -> Result<Vec<Person>, String> {
        let rt = self.active(id).await?;
        let client = rt.client()?.clone();
        let mut people = Vec::new();
        for (user, kind) in client.relationships().await {
            if !matches!(kind, 3 | 4) {
                continue;
            }
            if let Some(known) = client.known_user(&user).await {
                people.push(self.person_of(&rt, id, &known, String::new()).await?);
            }
        }
        Ok(people)
    }

    /// The DM with someone, opened as the "Message" button does.
    pub async fn person_chat(&self, id: &str, user: &str) -> Result<ChatPreview, String> {
        let rt = self.active(id).await?;
        let client = rt.client()?.clone();
        let chat = match client.dm_with(user).await {
            Some(dm) => client
                .chats()
                .await
                .map_err(|err| err.to_string())?
                .into_iter()
                .find(|chat| chat.id == dm)
                .ok_or_else(|| "The DM is not there any more".to_owned())?,
            None => client.open_dm(user).await.map_err(|err| err.to_string())?,
        };
        let mut inner = rt.inner.lock().expect("discord account lock");
        Ok(convert_preview(id, &chat, &mut inner))
    }

    /// The picture someone has now, large: Discord keeps no earlier ones.
    pub async fn profile_photos(&self, id: &str, user: &str) -> Result<PhotoPage, String> {
        let rt = self.active(id).await?;
        let known = rt.client()?.known_user(user).await;
        let url = known.and_then(|known| known.avatar_url);
        Ok(photo_page(&rt, url, user, Some(format!("user:{user}"))))
    }

    /// The picture a group DM or a server has now, large.
    pub async fn chat_photos(&self, id: &str, chat_id: &str) -> Result<PhotoPage, String> {
        let rt = self.active(id).await?;
        let chat = strip_account_prefix(id, chat_id)?;
        let chat = chat.split_once("~t").map_or(chat, |(server, _)| server);
        let chats = rt.client()?.chats().await.map_err(|err| err.to_string())?;
        let url = chats
            .into_iter()
            .find(|one| one.id == chat)
            .and_then(|one| one.icon_url);
        Ok(photo_page(&rt, url, chat, None))
    }

    /// A file's bytes, base64 (up to 64 MiB).
    pub async fn file(&self, id: &str, file_id: i32) -> Result<String, String> {
        let rt = self.active(id).await?;
        let path = rt.ensure_file_cached(file_id).await?;
        let meta = tokio::fs::metadata(&path)
            .await
            .map_err(|_| "FILE_NOT_DOWNLOADED".to_owned())?;
        if meta.len() > MAX_FILE_BYTES {
            return Err("FILE_TOO_LARGE".to_owned());
        }
        let bytes = tokio::fs::read(&path)
            .await
            .map_err(|_| "FILE_NOT_DOWNLOADED".to_owned())?;
        Ok(STANDARD.encode(bytes))
    }

    /// Where a file is on this device, downloading it first.
    pub async fn file_path(&self, id: &str, file_id: i32) -> Result<String, String> {
        let rt = self.active(id).await?;
        let path = rt.ensure_file_cached(file_id).await?;
        Ok(path.to_string_lossy().into_owned())
    }

    /// [`file_path`](Self::file_path) when `id` is an open account of these
    /// (the shell's `tdfile:` serving asks every network); `None` otherwise.
    pub async fn file_path_if_open(
        &self,
        id: &str,
        file_id: i32,
    ) -> Option<Result<String, String>> {
        let rt = { self.accounts.read().await.get(id).cloned() }?;
        Some(
            rt.ensure_file_cached(file_id)
                .await
                .map(|p| p.to_string_lossy().into_owned()),
        )
    }

    /// Appends base64 `data` at `offset` to an upload's part (a new part when
    /// `part` is `None`); answers the part's name.
    pub async fn upload_part(
        &self,
        id: &str,
        part: Option<&str>,
        offset: u64,
        data: &str,
    ) -> Result<String, String> {
        let rt = self.active(id).await?;
        let bytes = STANDARD
            .decode(data)
            .map_err(|_| "FILE_INVALID".to_owned())?;
        let (name, fresh) = match part {
            Some(name) => (name.to_owned(), false),
            None if offset == 0 => (fresh_part_name(), true),
            None => return Err("FILE_INVALID".to_owned()),
        };
        let path = part_path(&rt.dir, &name).ok_or_else(|| "FILE_INVALID".to_owned())?;
        let end = u64::try_from(bytes.len())
            .ok()
            .and_then(|len| offset.checked_add(len));
        if bytes.len() > MAX_PIECE_BYTES || end.is_none_or(|e| e > MAX_UPLOAD_BYTES) {
            let _ = tokio::fs::remove_file(&path).await;
            return Err("FILE_TOO_LARGE".to_owned());
        }
        let path_write = path.clone();
        let written = tokio::task::spawn_blocking(move || -> std::io::Result<bool> {
            let mut file = if fresh {
                if let Some(parent) = path_write.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&path_write)?
            } else {
                std::fs::OpenOptions::new().write(true).open(&path_write)?
            };
            if file.metadata()?.len() != offset {
                return Ok(false);
            }
            file.seek(SeekFrom::Start(offset))?;
            file.write_all(&bytes)?;
            Ok(true)
        })
        .await;
        if matches!(written, Ok(Ok(true))) {
            Ok(name)
        } else {
            let _ = tokio::fs::remove_file(&path).await;
            Err("FILE_INVALID".to_owned())
        }
    }

    /// Forgets an upload's part.
    pub async fn upload_abort(&self, id: &str, part: &str) -> Result<(), String> {
        valid_account_id(id)?;
        if let Some(path) = part_path(&self.root.join(id), part) {
            let _ = tokio::fs::remove_file(&path).await;
        }
        Ok(())
    }

    /// Sends a photo, video, file or voice message.
    pub async fn send_media(
        &self,
        id: &str,
        chat_id: &str,
        upload: Upload,
    ) -> Result<Message, String> {
        let rt = self.active(id).await?;
        let target = rt.resolve_target(chat_id)?;
        let sent = send_uploads(&rt, &target, vec![upload]).await?;
        Ok(sent.into_iter().next().expect("a message has a part"))
    }

    /// Sends several files in one message, as Discord's own app does; more
    /// than one message holds go in several.
    pub async fn send_album(
        &self,
        id: &str,
        chat_id: &str,
        uploads: Vec<Upload>,
    ) -> Result<Vec<Message>, String> {
        let rt = self.active(id).await?;
        let target = rt.resolve_target(chat_id)?;
        let mut sent = Vec::with_capacity(uploads.len());
        let mut left = uploads;
        while !left.is_empty() {
            if !sent.is_empty() {
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
            let rest = left.split_off(left.len().min(MAX_FILES));
            let files = std::mem::replace(&mut left, rest);
            sent.extend(send_uploads(&rt, &target, files).await?);
        }
        Ok(sent)
    }

    /// The servers' stickers, each with its file's number.
    pub(crate) async fn server_stickers(
        &self,
        id: &str,
    ) -> Result<Vec<(ServerStickers, Vec<i32>)>, String> {
        let rt = self.active(id).await?;
        let servers = rt.connected().await?.server_stickers().await;
        let mut inner = rt.inner.lock().expect("discord account lock");
        Ok(servers
            .into_iter()
            .map(|server| {
                let files = server
                    .stickers
                    .iter()
                    .map(|sticker| {
                        let (url, extension, _) =
                            stickers::source(&sticker.id, sticker.format_type);
                        inner.register_file(&url, &format!("{}.{extension}", sticker.name))
                    })
                    .collect();
                (server, files)
            })
            .collect())
    }

    pub(crate) async fn send_server_sticker(
        &self,
        id: &str,
        chat_id: &str,
        file_id: i32,
        reply_to: Option<&str>,
    ) -> Result<Message, String> {
        let rt = self.active(id).await?;
        let target = rt.resolve_target(chat_id)?;
        let sticker = {
            let inner = rt.inner.lock().expect("discord account lock");
            inner
                .files
                .get(&file_id)
                .and_then(|file| stickers::id_in(&file.url))
                .map(ToOwned::to_owned)
        }
        .ok_or_else(|| "This is not a Discord sticker.".to_owned())?;
        let sent = rt
            .connected()
            .await?
            .send_sticker(&target.discord_target, &sticker, reply_to.map(base_id))
            .await
            .map_err(|err| err.to_string())?;
        Ok(sent_message(&rt, &target, &sent).remove(0))
    }

    pub(crate) async fn forward_message(
        &self,
        id: &str,
        from: &str,
        message: &str,
        to: &str,
    ) -> Result<Vec<Message>, String> {
        let rt = self.active(id).await?;
        let from = rt.resolve_target(from)?;
        let to = rt.resolve_target(to)?;
        let sent = rt
            .connected()
            .await?
            .forward(&from.discord_target, message, &to.discord_target)
            .await
            .map_err(|err| err.to_string())?;
        Ok(sent_message(&rt, &to, &sent))
    }
}

mod account;
mod bots;
mod found;
mod joining;
mod last_lines;
mod making;
mod members;
mod rules;
mod servers;

#[cfg(test)]
mod against_server;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_without_a_bio_field_is_not_an_empty_bio() {
        let empty = serde_json::json!({ "user_profile": { "bio": "" } });
        assert!(names_a_bio(&empty));
        assert_eq!(bio_of(&empty), "");
        let none = serde_json::json!({ "user": { "bio": null } });
        assert!(names_a_bio(&none));
        assert!(!names_a_bio(&serde_json::json!({ "user": { "id": "1" } })));
    }

    #[test]
    fn pauses_are_uneven_and_near_their_base() {
        let base = Duration::from_millis(700);
        let pauses: Vec<Duration> = (0..50).map(|_| paced(base)).collect();
        for pause in &pauses {
            assert!(*pause >= base.mul_f64(0.8) && *pause < base.mul_f64(1.6));
        }
        assert!(pauses.iter().any(|pause| *pause != pauses[0]));
    }

    /// A folder with one saved account, `dc-1`, and the root it is in.
    pub(super) async fn saved_account(test: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("crm-chat-discord-{test}-{}", std::process::id()));
        let _ = tokio::fs::remove_dir_all(&root).await;
        let session = crate::Session::new(
            "not-a-token".into(),
            "1".into(),
            "tester".into(),
            Some("Test Person".into()),
            None,
            1,
        );
        SessionStore::new(root.join("dc-1"))
            .save(&session)
            .await
            .expect("session saved");
        root
    }

    /// Stands in for Discord: unreachable, or refusing the login once
    /// `refuse` is set. Counts the attempts.
    fn fake_discord(
        attempts: Arc<AtomicU64>,
        refuse: Arc<std::sync::atomic::AtomicBool>,
    ) -> Connector {
        Arc::new(move |_dir| {
            attempts.fetch_add(1, Ordering::SeqCst);
            let refused = refuse.load(Ordering::SeqCst);
            Box::pin(async move {
                Err(if refused {
                    crate::Error::Unauthorized("401: Unauthorized".into())
                } else {
                    crate::Error::Gateway("network unreachable".into())
                })
            })
        })
    }

    /// Waits for the account to say `state`.
    pub(super) async fn until(rt: &AccountRuntime, state: Connection) {
        for _ in 0..1000 {
            if rt.inner.lock().expect("lock").connection == state {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("never {state:?}");
    }

    pub(super) const SOON: Duration = Duration::from_millis(5);

    pub(super) fn block_on<F: Future>(work: F) -> F::Output {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime")
            .block_on(work)
    }

    #[test]
    fn offline_at_launch_the_account_is_listed_and_keeps_trying() {
        block_on(async {
            let root = saved_account("offline").await;
            let attempts = Arc::new(AtomicU64::new(0));
            let refuse = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let connect = fake_discord(Arc::clone(&attempts), Arc::clone(&refuse));

            let st = Accounts::with_connector(root.clone(), None, connect, SOON);
            let listed = st.restore().await.expect("listed");
            assert_eq!(listed.len(), 1);
            assert_eq!(listed[0].id, "dc-1");
            assert_eq!(listed[0].title, "Test Person");
            assert_eq!(listed[0].network, Network::Discord);
            assert!(listed[0].chats.is_empty());

            let rt = st.accounts.read().await.get("dc-1").cloned().expect("kept");
            assert_eq!(rt.build_previews().await.map(|p| p.len()), Ok(0));
            assert_eq!(
                rt.chats().await.err().as_deref(),
                Some("Discord is not connected yet.")
            );
            until(&rt, Connection::WaitingForNetwork).await;

            // It tries again by itself, and stays logged in.
            for _ in 0..1000 {
                if attempts.load(Ordering::SeqCst) >= 3 {
                    break;
                }
                tokio::time::sleep(SOON).await;
            }
            assert!(attempts.load(Ordering::SeqCst) >= 3);
            assert!(!root.join("dc-1").join(LOGGED_OUT_FILE).exists());

            // Until Discord refuses the login.
            refuse.store(true, Ordering::SeqCst);
            until(&rt, Connection::LoggedOut).await;
            let after = attempts.load(Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(100)).await;
            assert_eq!(attempts.load(Ordering::SeqCst), after, "not tried again");
            let _ = tokio::fs::remove_dir_all(&root).await;
        });
    }

    #[test]
    fn a_read_that_waits_for_the_connection_goes_by_ghost_mode() {
        block_on(async {
            let root = saved_account("ghost-read").await;
            let connect: Connector = Arc::new(|_dir| Box::pin(std::future::pending()));
            let st = Accounts::with_connector(root.clone(), None, connect, SOON);
            st.restore().await.expect("listed");
            let read = ["4194304000".to_owned()];
            let turned_on = async {
                tokio::time::sleep(Duration::from_millis(200)).await;
                st.ghosts.set("dc-1", Arc::new(|chat| chat == "dc-1:100"));
            };
            let both = async { tokio::join!(st.mark_read("dc-1", "dc-1:100", &read), turned_on) };
            // Not waiting any more, let alone sent once connected.
            let both = tokio::time::timeout(Duration::from_secs(5), both).await;
            assert_eq!(both.expect("over at once").0, Ok(()));
            let _ = tokio::fs::remove_dir_all(&root).await;
        });
    }

    #[test]
    fn a_new_login_is_hidden_before_it_connects_where_ghost_mode_is_on() {
        block_on(async {
            let root = saved_account("ghost-login").await;
            let seen = Arc::new(Mutex::new(Vec::new()));
            let connect: Connector = {
                let seen = Arc::clone(&seen);
                Arc::new(move |dir| {
                    let hidden = SessionStore::new(&dir).hidden();
                    seen.lock().expect("seen").push(hidden);
                    Box::pin(async { Err(crate::Error::Gateway("unreachable".into())) })
                })
            };
            let hour = Duration::from_secs(3600);
            let st = Accounts::with_connector(root.clone(), None, connect, hour);
            st.ghosts.keep(Arc::new(|_| true));
            let login = st.adopt("dc-2", session_of("2", "new"));
            login.await.expect("taken in");
            assert_eq!(seen.lock().expect("seen").first(), Some(&true));
            st.close().await;
            let _ = tokio::fs::remove_dir_all(&root).await;
        });
    }

    #[test]
    fn a_slow_connection_does_not_hold_up_the_list() {
        block_on(async {
            let root = saved_account("slow").await;
            let connect: Connector = Arc::new(|_dir| Box::pin(std::future::pending()));
            let st = Accounts::with_connector(root.clone(), None, connect, SOON);
            let listed = tokio::time::timeout(Duration::from_secs(5), st.restore())
                .await
                .expect("listed at once")
                .expect("listed");
            assert_eq!(listed.len(), 1);
            let rt = st.accounts.read().await.get("dc-1").cloned().expect("kept");
            assert_eq!(
                rt.inner.lock().expect("lock").connection,
                Connection::Connecting
            );
            // The app ends while it still connects.
            st.close().await;
            assert!(st.accounts.read().await.is_empty());
            assert!(rt.inner.lock().expect("lock").closed);
            assert!(rt.retry.lock().expect("lock").is_none());
            let _ = tokio::fs::remove_dir_all(&root).await;
        });
    }

    #[test]
    fn a_refused_login_shows_logged_out_and_is_not_tried_again() {
        block_on(async {
            let root = saved_account("refused").await;
            let attempts = Arc::new(AtomicU64::new(0));
            let refuse = Arc::new(std::sync::atomic::AtomicBool::new(true));
            let connect = fake_discord(Arc::clone(&attempts), refuse);

            let st = Accounts::with_connector(root.clone(), None, Arc::clone(&connect), SOON);
            let listed = st.restore().await.expect("listed");
            assert_eq!(listed.len(), 1);
            let rt = st.accounts.read().await.get("dc-1").cloned().expect("kept");
            until(&rt, Connection::LoggedOut).await;
            assert_eq!(rt.chats().await.err().as_deref(), Some(LOGGED_OUT_ERROR));
            // Still polled by the page, so it hears the state.
            assert!(!rt.inner.lock().expect("lock").closed);

            // The app starts again: still listed, and Discord is not asked.
            let st = Accounts::with_connector(root.clone(), None, connect, SOON);
            let listed = st.restore().await.expect("listed");
            assert_eq!(listed.len(), 1);
            assert_eq!(listed[0].title, "Test Person");
            let rt = st.accounts.read().await.get("dc-1").cloned().expect("kept");
            assert_eq!(
                rt.inner.lock().expect("lock").connection,
                Connection::LoggedOut
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
            assert_eq!(attempts.load(Ordering::SeqCst), 1);
            let _ = tokio::fs::remove_dir_all(&root).await;
        });
    }

    fn session_of(user: &str, token: &str) -> crate::Session {
        crate::Session::new(
            token.into(),
            user.into(),
            "tester".into(),
            Some("Test Person".into()),
            None,
            1,
        )
    }

    async fn token_in(root: &Path, id: &str) -> Option<String> {
        SessionStore::new(root.join(id))
            .load()
            .await
            .expect("readable")
            .map(|session| session.token)
    }

    #[test]
    fn a_login_of_the_same_user_renews_the_account_and_another_users_adds_one() {
        block_on(async {
            let root = saved_account("renews").await;
            tokio::fs::write(root.join("dc-1").join(LOGGED_OUT_FILE), b"")
                .await
                .expect("marked");
            let connect = fake_discord(
                Arc::new(AtomicU64::new(0)),
                Arc::new(std::sync::atomic::AtomicBool::new(false)),
            );
            let st = Accounts::with_connector(root.clone(), None, connect, SOON);
            let listed = st.restore().await.expect("listed");
            assert_eq!(
                (listed[0].user.as_str(), listed[0].handle.as_str()),
                ("1", "@tester")
            );
            let old = st.accounts.read().await.get("dc-1").cloned().expect("kept");

            let step = st.adopt("dc-2", session_of("1", "new")).await;
            let Ok(AuthStep::Authorized { account }) = step else {
                panic!("not let in: {step:?}");
            };
            assert_eq!(account.id, "dc-1");
            assert_eq!(token_in(&root, "dc-1").await.as_deref(), Some("new"));
            assert!(!root.join("dc-1").join(LOGGED_OUT_FILE).exists());
            assert!(!root.join("dc-2").exists());
            assert!(old.inner.lock().expect("lock").closed, "the old one ended");
            assert_eq!(st.restore().await.expect("listed").len(), 1);

            let step = st.adopt("dc-3", session_of("2", "other")).await;
            assert!(matches!(step, Ok(AuthStep::Authorized { account }) if account.id == "dc-3"));
            assert_eq!(st.restore().await.expect("listed").len(), 2);
            st.close().await;
            let _ = tokio::fs::remove_dir_all(&root).await;
        });
    }

    #[test]
    fn a_renewal_discord_refuses_leaves_the_account_its_session() {
        block_on(async {
            let root = saved_account("renewal-refused").await;
            // Refuses only the new session.
            let connect: Connector = Arc::new(|dir| {
                Box::pin(async move {
                    let session = SessionStore::new(&dir).load().await?.expect("saved");
                    Err(if session.token == "new" {
                        crate::Error::Unauthorized("401: Unauthorized".into())
                    } else {
                        crate::Error::Gateway("network unreachable".into())
                    })
                })
            });
            let st = Accounts::with_connector(root.clone(), None, connect, SOON);
            st.restore().await.expect("listed");
            assert!(st.adopt("dc-2", session_of("1", "new")).await.is_err());
            assert_eq!(
                token_in(&root, "dc-1").await.as_deref(),
                Some("not-a-token")
            );
            let rt = st.accounts.read().await.get("dc-1").cloned().expect("kept");
            until(&rt, Connection::WaitingForNetwork).await;
            assert!(!root.join("dc-1").join(LOGGED_OUT_FILE).exists());
            st.close().await;
            let _ = tokio::fs::remove_dir_all(&root).await;
        });
    }

    #[test]
    fn a_login_ended_while_connected_shows_logged_out() {
        block_on(async {
            let root = saved_account("ended").await;
            let rt = AccountRuntime::open(
                "dc-1".into(),
                root.join("dc-1"),
                wall_clock(),
                Arc::default(),
            )
            .await
            .expect("opens");
            rt.handle_gateway_event(dmodel::LiveEvent::Connection {
                state: dmodel::ConnectionState::Disconnected,
            })
            .await;
            assert!(!root.join("dc-1").join(LOGGED_OUT_FILE).exists());
            rt.handle_gateway_event(dmodel::LiveEvent::Connection {
                state: dmodel::ConnectionState::LoggedOut,
            })
            .await;
            let heard: Vec<_> = rt.inner.lock().expect("lock").events.drain(..).collect();
            assert_eq!(
                heard,
                [Connection::WaitingForNetwork, Connection::LoggedOut]
                    .map(|state| LiveEvent::Connection { state })
            );
            assert!(root.join("dc-1").join(LOGGED_OUT_FILE).exists());
            let _ = tokio::fs::remove_dir_all(&root).await;
        });
    }

    #[test]
    fn a_file_number_used_again_after_a_restart_names_another_copy() {
        let dir = Path::new("/accounts/dc-1");
        let photo = "https://cdn.discordapp.com/attachments/10/11/image.png";
        let other = "https://cdn.discordapp.com/attachments/10/12/image.png";

        let mut before = AccountInner::new(BTreeMap::new());
        let first = before.register_file(&format!("{photo}?ex=1&hm=a"), "image.png");
        let kept = file_copy_path(dir, &before, first).expect("registered");

        // A restart numbers files from 1 again.
        let mut after = AccountInner::new(BTreeMap::new());
        let again = after.register_file(&format!("{other}?ex=1&hm=b"), "image.png");
        assert_eq!(first, again);
        assert_ne!(file_copy_path(dir, &after, again), Some(kept.clone()));

        // The same attachment behind a refreshed signed link is the same copy.
        let refreshed = after.register_file(&format!("{photo}?ex=2&hm=c"), "image.png");
        assert_eq!(file_copy_path(dir, &after, refreshed), Some(kept.clone()));

        // Never the earlier cache's `{n}_{name}` copies.
        assert!(!kept.starts_with(dir.join(OLD_CACHE_DIR)));
        assert_ne!(kept.file_name(), Some(std::ffi::OsStr::new("1_image.png")));
    }

    fn dm(id: &str, last: &str, unread: bool) -> dmodel::ChatPreview {
        dmodel::ChatPreview {
            id: id.into(),
            title: "Alice".into(),
            kind: dmodel::ChatKind::Dialog,
            last_message_id: Some(last.into()),
            last_read_message_id: None,
            date: 1_776_000_000,
            unread,
            mentions: 0,
            muted: false,
            icon_url: None,
            recipient_ids: vec!["20".into()],
            owner_id: None,
            topics: Vec::new(),
        }
    }

    #[test]
    fn an_opened_account_has_no_login_a_killed_save_left() {
        block_on(async {
            let root = saved_account("leftovers").await;
            let dir = root.join("dc-1");
            for left in ["session.json.tmp", "session.json.12.tmp"] {
                std::fs::write(dir.join(left), b"old login").expect("written");
            }
            AccountRuntime::open(
                "dc-1".into(),
                dir.clone(),
                Arc::new(|| 1_000),
                Arc::default(),
            )
            .await
            .expect("opens");
            assert!(!dir.join("session.json.tmp").exists());
            assert!(!dir.join("session.json.12.tmp").exists());
            let kept = SessionStore::new(&dir).load().await.expect("reads");
            assert_eq!(kept.expect("the login").token, "not-a-token");
            let _ = tokio::fs::remove_dir_all(&root).await;
        });
    }

    #[test]
    fn the_chat_list_kept_from_the_last_run_shows_before_discord_answers() {
        block_on(async {
            let root = saved_account("kept").await;
            let mut newer = dm("200", "21", false);
            newer.title = "Bob".into();
            save_chats(&root.join("dc-1"), &[dm("100", "10", false), newer])
                .await
                .expect("kept");
            // What the rows said then; Bob wrote since.
            tokio::fs::write(
                root.join("dc-1").join("last-lines.json"),
                r#"{"100":{"id":"10","text":"See you","outgoing":true},
                    "200":{"id":"20","text":"Old words","outgoing":false}}"#,
            )
            .await
            .expect("kept");
            let connect: Connector = Arc::new(|_dir| Box::pin(std::future::pending()));
            let st = Accounts::with_connector(root.clone(), None, connect, SOON);
            let listed = st.restore().await.expect("listed");
            assert_eq!(listed[0].chats.len(), 2);
            assert_eq!(listed[0].chats[0].id, "dc-1:100");
            let previews = st.chat_previews("dc-1").await.expect("previews");
            assert_eq!(previews.len(), 2);
            assert_eq!(previews[0].title, "Alice");
            assert_eq!(previews[0].unread, 0);
            assert_eq!(previews[0].text, "See you");
            assert_eq!(previews[0].receipt, Receipt::Sent);
            assert_eq!(previews[1].text, "", "not what is no longer the newest");
            st.close().await;
            let _ = tokio::fs::remove_dir_all(&root).await;
        });
    }

    fn numbered(id: &str, outgoing: bool) -> dmodel::Message {
        dmodel::Message {
            id: id.into(),
            outgoing,
            ..with_files("hi", Vec::new())
        }
    }

    #[test]
    fn a_dms_unread_count_follows_its_messages() {
        let mut inner = AccountInner::new(BTreeMap::new());
        // Read: nothing unread, and counting starts from here.
        assert_eq!(inner.unread_of(&dm("100", "10", false)), Unread::NONE);
        inner.count_message("100", &numbered("11", false), Some("10"));
        inner.count_message("100", &numbered("12", false), Some("11"));
        // The same message heard twice counts once.
        inner.count_message("100", &numbered("12", false), Some("12"));
        assert_eq!(inner.unread_of(&dm("100", "12", true)), exactly(2));
        assert!(inner.to_count.is_empty());
        // This account writes: the chat is read.
        inner.count_message("100", &numbered("13", true), Some("12"));
        assert_eq!(inner.unread_of(&dm("100", "13", false)), Unread::NONE);
        inner.count_message("100", &numbered("14", false), Some("13"));
        assert_eq!(inner.unread_of(&dm("100", "14", true)), exactly(1));

        // What names this account is marked in a group DM, until it is read.
        inner.me = "1".into();
        let group = |last: &str, unread: bool| dmodel::ChatPreview {
            kind: dmodel::ChatKind::Group,
            mentions: 2,
            ..dm("300", last, unread)
        };
        inner.unread_of(&group("20", false));
        let mut named = numbered("21", false);
        named.named = vec![("1".into(), "Me".into())];
        inner.count_message("300", &named, Some("20"));
        inner.count_message("300", &numbered("22", false), Some("21"));
        assert_eq!(inner.unread_of(&group("22", true)), exactly(2));
        assert_eq!(inner.mentions_of(&group("22", true)), 1);
        inner.unread_of(&group("22", false));
        assert_eq!(inner.mentions_of(&group("22", false)), 0);

        // Not counted yet: no number that could be wrong until it is, and
        // queued to be counted once.
        assert_eq!(
            inner.unread_of(&dm("200", "20", true)),
            Unread::uncounted(0)
        );
        inner.unread_of(&dm("200", "20", true));
        assert_eq!(inner.to_count, ["200"]);
        // A server says how many mention the account, of an unknown number.
        let mut forum = dm("300", "30", true);
        forum.kind = dmodel::ChatKind::Forum;
        forum.mentions = 3;
        assert_eq!(inner.unread_of(&forum), Unread::uncounted(3));
        assert_eq!(inner.to_count, ["200"]);
    }

    fn exactly(count: u32) -> Unread {
        Unread {
            count,
            at_least: false,
        }
    }

    /// Where messages were missed, a count is given up rather than kept too
    /// low, and one that stopped at the end of a page says so.
    #[test]
    fn an_unread_count_is_never_too_low() {
        let mut inner = AccountInner::new(BTreeMap::new());
        inner.unread_of(&dm("100", "10", false));
        // 11 to 20 came while there was no connection.
        inner.count_message("100", &numbered("21", false), Some("20"));
        assert_eq!(
            inner.unread_of(&dm("100", "21", true)),
            Unread::uncounted(0)
        );
        assert_eq!(inner.to_count, ["100"]);

        let full = UnreadCount {
            count: 100,
            newest: 21,
            mentions: 0,
            more: Some(true),
        };
        inner.unread.insert("100".into(), full);
        inner.count_message("100", &numbered("22", false), Some("21"));
        let more = Unread {
            count: 101,
            at_least: true,
        };
        assert_eq!(inner.unread_of(&dm("100", "22", true)), more);
        // A version before did not say which 100 it meant.
        let old: UnreadCount = serde_json::from_str(r#"{"count":100,"newest":1}"#).unwrap();
        assert!(old.shown().at_least);
        let old: UnreadCount = serde_json::from_str(r#"{"count":99,"newest":1}"#).unwrap();
        assert_eq!(old.shown(), exactly(99));

        // One of the unread may be deleted; none of a chat that is read.
        inner.count_deleted("100");
        assert_eq!(
            inner.unread_of(&dm("100", "22", true)),
            Unread::uncounted(0)
        );
        inner.unread_of(&dm("100", "22", false));
        inner.count_deleted("100");
        inner.count_message("100", &numbered("23", false), Some("22"));
        assert_eq!(inner.unread_of(&dm("100", "23", true)), exactly(1));
    }

    #[test]
    fn maps_discord_forum_dialog_group_previews() {
        let mut inner = AccountInner::new(BTreeMap::from([("100".into(), "hello draft".into())]));
        let dialog = dmodel::ChatPreview {
            id: "100".into(),
            title: "Alice".into(),
            kind: dmodel::ChatKind::Dialog,
            last_message_id: Some("1500000000000000004".into()),
            last_read_message_id: None,
            date: 1_776_000_000,
            unread: true,
            mentions: 0,
            muted: false,
            icon_url: Some("https://cdn.discordapp.com/avatars/20/abc.png?size=128".into()),
            recipient_ids: vec!["20".into()],
            owner_id: None,
            topics: Vec::new(),
        };
        let p_dialog = convert_preview("dc-1", &dialog, &mut inner);
        assert_eq!(p_dialog.id, "dc-1:100");
        assert_eq!(p_dialog.kind, ChatKind::Dialog);
        assert!(!p_dialog.forum);
        assert_eq!((p_dialog.unread, p_dialog.unread_at_least), (1, true));
        assert_eq!(p_dialog.draft, "hello draft");
        assert_eq!(p_dialog.order, "1776000000");
        assert!(p_dialog.photo.is_some());

        let forum = dmodel::ChatPreview {
            id: "200".into(),
            title: "Dev Server".into(),
            kind: dmodel::ChatKind::Forum,
            last_message_id: Some("1500000000000000005".into()),
            last_read_message_id: None,
            date: 1_776_000_001,
            unread: false,
            mentions: 0,
            muted: true,
            icon_url: None,
            recipient_ids: Vec::new(),
            owner_id: None,
            topics: vec![dmodel::Topic {
                id: "201".into(),
                forum_id: "200".into(),
                name: "general".into(),
                description: String::new(),
                category: None,
                position: 0,
                listed: true,
                kind: dmodel::TopicKind::Text,
                last_message_id: Some("1500000000000000005".into()),
                last_read_message_id: Some("1500000000000000005".into()),
                unread: false,
                mentions: 0,
                muted: false,
            }],
        };
        let p_forum = convert_preview("dc-1", &forum, &mut inner);
        assert_eq!(p_forum.id, "dc-1:200");
        assert_eq!(p_forum.kind, ChatKind::Group);
        assert!(p_forum.forum);
        assert!(p_forum.muted);

        let topic = convert_topic(&forum.topics[0], &mut inner);
        assert_eq!(topic.info.id, 1);
        assert_eq!(topic.info.name, "general");
        assert!(topic.info.general);
        assert_eq!(topic.read_inbox, "1500000000000000005");
        assert_eq!((topic.unread, topic.unread_at_least), (0, false));
        assert_eq!(inner.topic_snowflake(1).as_deref(), Some("201"));

        // Read to its end, it is counted from there on.
        let last = "1500000000000000005";
        inner.count_message("201", &numbered("1500000000000000006", false), Some(last));
        let mut unread = forum.topics[0].clone();
        unread.last_message_id = Some("1500000000000000006".into());
        unread.unread = true;
        let row = convert_topic(&unread, &mut inner);
        assert_eq!((row.unread, row.unread_at_least), (1, false));
        // One that was unread already is not asked for.
        unread.id = "202".into();
        unread.mentions = 2;
        let row = convert_topic(&unread, &mut inner);
        assert_eq!(
            (row.unread, row.unread_at_least, row.mentions),
            (2, true, 2)
        );
        assert_eq!(inner.to_count, ["100"]);
    }

    #[test]
    fn converts_message_with_voice_waveform_and_caption() {
        let mut inner = AccountInner::new(BTreeMap::new());
        let msg = dmodel::Message {
            id: "9001".into(),
            chat_id: "100".into(),
            topic_id: None,
            text: "check this".into(),
            outgoing: true,
            date: 1_776_000_000,
            edited: true,
            edited_date: Some(1_776_000_010),
            pinned: false,
            sender: dmodel::Sender {
                id: "10".into(),
                name: "Me".into(),
                username: "me".into(),
                avatar_url: None,
            },
            reply: Some(dmodel::Reply {
                message_id: "9000".into(),
                target_id: Some("100".into()),
                sender: "Alice".into(),
                sender_id: "user:7".into(),
                text: "ping".into(),
            }),
            media: vec![dmodel::Media {
                id: "att1".into(),
                kind: dmodel::MediaKind::Voice,
                url: "https://cdn.discordapp.com/attachments/100/att1/voice.ogg".into(),
                proxy_url: None,
                filename: "voice.ogg".into(),
                mime: "audio/ogg; codecs=opus".into(),
                size: 1234,
                width: None,
                height: None,
                duration_secs: Some(3.6),
                waveform: vec![0, 128, 255],
                spoiler: false,
            }],
            reactions: vec![dmodel::Reaction {
                emoji: "🔥".into(),
                count: 1,
                chosen: true,
                custom_id: None,
            }],
            forwarded: false,
            silent: false,
            poll: None,
            embeds: Vec::new(),
            named: Vec::new(),
            service: None,
            unshown: None,
            extras: None,
            app: None,
        };

        let core = convert_message(&msg, None, &mut inner).remove(0);
        assert_eq!(core.id, "9001");
        assert!(core.outgoing);
        assert!(core.edited);
        assert_eq!(core.reply.as_ref().expect("reply").message_id, "9000");
        let media = core.media.expect("media");
        assert_eq!(media.kind, MediaKind::Voice);
        assert_eq!(media.mime, "audio/ogg");
        assert_eq!(media.duration, 4);
        assert_eq!(media.caption, "check this");
        assert_eq!(media.waveform, vec![0, 16, 31]);

        let updated = inner
            .apply_reaction_delta("9001", "🔥", None, false, true)
            .expect("delta");
        assert_eq!(updated.len(), 1);
        assert_eq!(updated[0].count, 2);
        assert!(updated[0].chosen);

        let removed = inner
            .apply_reaction_delta("9001", "🔥", None, true, false)
            .expect("delta");
        assert_eq!(removed.len(), 1);
        assert_eq!(removed[0].count, 1);
        assert!(!removed[0].chosen);
    }

    fn file(id: &str, kind: dmodel::MediaKind, name: &str) -> dmodel::Media {
        dmodel::Media {
            id: id.into(),
            kind,
            url: format!("https://cdn.discordapp.com/attachments/100/{id}/{name}"),
            proxy_url: None,
            filename: name.into(),
            mime: "image/png".into(),
            size: 5,
            width: None,
            height: None,
            duration_secs: None,
            waveform: Vec::new(),
            spoiler: false,
        }
    }

    /// A message from Alice with these files.
    fn with_files(text: &str, files: Vec<dmodel::Media>) -> dmodel::Message {
        dmodel::Message {
            id: "9001".into(),
            chat_id: "100".into(),
            topic_id: None,
            text: text.into(),
            outgoing: false,
            date: 1_776_000_000,
            edited: false,
            edited_date: None,
            pinned: false,
            sender: dmodel::Sender {
                id: "20".into(),
                name: "Alice".into(),
                username: "alice".into(),
                avatar_url: None,
            },
            reply: Some(dmodel::Reply {
                message_id: "9000".into(),
                target_id: Some("100".into()),
                sender: "Me".into(),
                sender_id: "user:10".into(),
                text: "ping".into(),
            }),
            media: files,
            reactions: vec![dmodel::Reaction {
                emoji: "🔥".into(),
                count: 1,
                chosen: true,
                custom_id: None,
            }],
            forwarded: false,
            silent: false,
            poll: None,
            embeds: Vec::new(),
            named: Vec::new(),
            service: None,
            unshown: None,
            extras: None,
            app: None,
        }
    }

    fn three_files() -> Vec<dmodel::Media> {
        vec![
            file("1", dmodel::MediaKind::Photo, "a.png"),
            file("2", dmodel::MediaKind::Document, "b.pdf"),
            file("3", dmodel::MediaKind::Photo, "c.png"),
        ]
    }

    #[test]
    fn a_message_with_several_files_shows_all_of_them() {
        let mut inner = AccountInner::new(BTreeMap::new());
        let parts = convert_message(&with_files("the lot", three_files()), None, &mut inner);
        let ids: Vec<&str> = parts.iter().map(|part| part.id.as_str()).collect();
        assert_eq!(ids, ["9001", "9001#1", "9001#2"]);
        assert!(parts
            .iter()
            .all(|part| part.album.as_deref() == Some("9001")));
        let names: Vec<&str> = parts
            .iter()
            .map(|part| part.media.as_ref().expect("a file").name.as_str())
            .collect();
        assert_eq!(names, ["a.png", "b.pdf", "c.png"]);
        let files: std::collections::HashSet<i32> = parts
            .iter()
            .map(|part| part.media.as_ref().expect("a file").file_id)
            .collect();
        assert_eq!(files.len(), 3, "each its own file");
        // The text, the reply and the reactions are once there.
        assert_eq!(parts[0].text, "the lot");
        assert_eq!(parts[0].media.as_ref().expect("a file").caption, "the lot");
        assert_eq!(parts[1].media.as_ref().expect("a file").caption, "");
        assert!(parts[0].reply.is_some() && parts[1].reply.is_none());
        assert_eq!((parts[0].reactions.len(), parts[2].reactions.len()), (1, 0));
        assert_eq!(inner.part_ids("9001"), ids);
        assert_eq!(inner.part_ids("unseen").len(), MAX_FILES);

        // One file, or none, is no album.
        let one = convert_message(
            &with_files("", vec![three_files().remove(0)]),
            None,
            &mut inner,
        );
        assert_eq!((one.len(), &one[0].album), (1, &None));
        let none = convert_message(&with_files("hi", Vec::new()), None, &mut inner);
        assert_eq!((none.len(), none[0].text.as_str()), (1, "hi"));

        assert_eq!(base_id("9001#2"), "9001");
        let ids = ["9001", "9001#1", "9002"].map(ToOwned::to_owned);
        assert_eq!(whole(&ids), ["9001", "9002"]);
    }

    #[test]
    fn an_edit_keeps_changes_adds_and_takes_away_files() {
        let mut inner = AccountInner::new(BTreeMap::new());
        convert_message(&with_files("old", three_files()), None, &mut inner);
        let edit = |inner: &mut AccountInner, text: &str, files| {
            let mut message = with_files(text, files);
            message.edited = true;
            // An update does not say that the reaction is this account's.
            message.reactions.clear();
            inner.edited("dc:100", &message, None, None)
        };
        // The text alone: the files stay as they are.
        let events = edit(&mut inner, "new", three_files());
        assert_eq!(events.len(), 1);
        assert!(matches!(
            &events[0],
            LiveEvent::Edited { message_id, text, media: Some(media), .. }
                if message_id == "9001" && text == "new" && media.name == "a.png"
        ));
        assert_eq!(inner.message_meta["9001"].reactions.len(), 1);

        // The second file goes: the third's line stays, and takes its id.
        let mut two = three_files();
        two.remove(1);
        let events = edit(&mut inner, "new", two);
        assert_eq!(events.len(), 3);
        assert!(matches!(
            &events[0],
            LiveEvent::Deleted { message_ids, .. } if message_ids[..] == ["9001#1"]
        ));
        assert!(matches!(
            &events[2],
            LiveEvent::Sent { old_id, message, .. }
                if old_id == "9001#2"
                    && message.id == "9001#1"
                    && message.media.as_ref().is_some_and(|media| media.name == "c.png")
        ));

        // The first goes: the text is with the one after it.
        let events = edit(&mut inner, "new", vec![three_files().remove(2)]);
        assert_eq!(events.len(), 2);
        assert!(matches!(
            &events[1],
            LiveEvent::Sent { old_id, message, .. }
                if old_id == "9001#1"
                    && message.id == "9001"
                    && message.text == "new"
                    && message.album.is_none()
        ));
        edit(&mut inner, "new", three_files()[..2].to_vec());

        // One comes again.
        let events = edit(&mut inner, "new", three_files());
        assert!(events.iter().any(|event| matches!(
            event,
            LiveEvent::Message { message, .. } if message.id == "9001#2"
        )));

        // All go, and the text stays: the page takes the message anew.
        let events = edit(&mut inner, "only words", Vec::new());
        assert!(matches!(
            &events[0],
            LiveEvent::Sent { old_id, message, .. }
                if old_id == "9001"
                    && message.media.is_none()
                    && message.text == "only words"
                    && message.reactions.len() == 1
        ));
        assert!(matches!(
            &events[1],
            LiveEvent::Deleted { message_ids, .. } if message_ids[..] == ["9001#1", "9001#2"]
        ));
    }

    #[test]
    fn unpacks_telegram_5bit_waveform_to_discord_8bit() {
        // 4 samples: 0, 15, 31, 8 packed LSB-first at 5 bits each:
        // bits: 00000 | 01111 | 11111 | 01000 = 20 bits -> 3 bytes (0xE0, 0x7D, 0x04)
        let samples = [0u8, 15, 31, 8];
        let mut packed = [0u8; 3];
        for (i, &s) in samples.iter().enumerate() {
            let bit = i * 5;
            let val = u16::from(s) << (bit % 8);
            packed[bit / 8] |= (val & 0xff) as u8;
            if bit / 8 + 1 < packed.len() {
                packed[bit / 8 + 1] |= (val >> 8) as u8;
            }
        }
        let b64 = STANDARD.encode(packed);
        let decoded = unpack_telegram_waveform_to_discord(&b64).expect("waveform");
        assert_eq!(&decoded[..4], &[0, 123, 255, 66]);
    }

    #[test]
    fn validates_account_ids_and_part_names() {
        assert!(valid_account_id("account2").is_ok());
        assert!(valid_account_id("a1b2-c3_d4").is_ok());
        assert!(valid_account_id("../etc").is_err());
        assert!(valid_account_id("").is_err());

        let dir = Path::new("/tmp/dc");
        assert!(part_path(dir, "12345-0").is_some());
        assert!(part_path(dir, "../session.json").is_none());
        assert!(part_path(dir, "abc").is_none());
    }
}

#[cfg(test)]
mod relation_tests {
    use super::*;

    #[test]
    fn each_relationship_offers_what_discords_buttons_do() {
        use PersonAction::{Accept, Add, Block, Cancel, Decline, Remove, Unblock};
        assert_eq!(relation_of(true, 1), (Relation::Me, vec![]));
        assert_eq!(relation_of(false, 0), (Relation::None, vec![Add, Block]));
        assert_eq!(
            relation_of(false, 1),
            (Relation::Friend, vec![Remove, Block])
        );
        assert_eq!(relation_of(false, 2), (Relation::Blocked, vec![Unblock]));
        assert_eq!(
            relation_of(false, 3),
            (Relation::Asks, vec![Accept, Decline, Block])
        );
        assert_eq!(
            relation_of(false, 4),
            (Relation::Asked, vec![Cancel, Block])
        );
    }
}
