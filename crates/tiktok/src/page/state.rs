//! What an account's chats hold on this device, and how they look on the page.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crm_chat_core as core;
use serde::{Deserialize, Serialize};

use crate::im::{Conversation, Message};
use crate::people::Person;
use crate::Error;

pub const FILE: &str = "chats.json";
/// How many of a chat's newest messages are kept between runs.
const KEPT: usize = 50;
/// From here up, message types are commands to the client, not messages.
const TYPE_COMMANDS: i32 = 50_000;
/// `MessageStatus` of a message its sender took back.
const RECALLED: i32 = 3;
const GROUP: i32 = 2;
/// TikTok's double-tap heart, as its page draws it.
const LOVE: &str = "love";
const HEART: &str = "❤️";
/// A message found on TikTok settles one of unknown fate when it has its text
/// and is at most this much older than the send (clocks differ).
const CLOCKS: i64 = 120_000;

/// One chat: what TikTok says of it, and its known messages by position.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Chat {
    pub info: Conversation,
    pub messages: BTreeMap<i64, Message>,
    /// The position the other person has read up to.
    #[serde(default)]
    pub other_read: i64,
}

/// Where a message written here stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Step {
    /// Waiting for its turn, or for TikTok's answer.
    Pending,
    Failed {
        error: String,
        /// Whether sending it again can work.
        retry: bool,
        /// TikTok never answered: it may have arrived after all.
        unknown: bool,
    },
    /// TikTok took it; the inbox has not shown it yet.
    Sent { server_id: i64, client_id: String },
}

/// A message written here that the inbox has not shown yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unsent {
    pub id: i64,
    pub chat: String,
    pub text: String,
    pub reply_to: Option<i64>,
    /// Unix milliseconds.
    pub created: i64,
    pub step: Step,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct State {
    pub chats: BTreeMap<String, Chat>,
    pub people: BTreeMap<i64, Person>,
    pub unsent: Vec<Unsent>,
}

/// Where messages came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum From {
    Inbox,
    Push,
    History,
}

/// A message's id on the page. Never all digits: the page takes such ids for
/// Telegram's, orders by them, and loses their last digits.
pub fn page_id(server_id: i64) -> String {
    format!("t{server_id}")
}

pub fn server_id(page_id: &str) -> Option<i64> {
    page_id.strip_prefix('t')?.parse().ok()
}

pub fn now_ms() -> i64 {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    i64::try_from(now.as_millis()).unwrap_or(i64::MAX)
}

/// The id of a message on its way, after `last`: digits only and never a
/// multiple of 2^20, which the page shows as not sent yet.
fn local_id(last: i64) -> i64 {
    let id = (now_ms() * 1000).max(last + 1);
    if id % (1 << 20) == 0 {
        id + 1
    } else {
        id
    }
}

fn seconds(ms: i64) -> i32 {
    i32::try_from((ms / 1000).clamp(0, i64::from(i32::MAX))).unwrap_or_default()
}

/// What a message this client cannot draw is called; "" for TikTok's own
/// notices, which are not shown.
fn label(kind: i32) -> &'static str {
    match kind {
        2 | 1801 | 1802 | 1806 | 3001 | 10_003 => "Photo (open TikTok to see it)",
        3 | 1813 | 10_006 | 10_011 => "Voice message (open TikTok to hear it)",
        4 | 1803 | 10_004 => "Video (open TikTok to see it)",
        5 | 15 | 1805 | 10_002 => "Sticker (open TikTok to see it)",
        6 | 101 | 10_005 => "File (open TikTok to see it)",
        21 | 1021 | 1034 => "Shared a LIVE (open TikTok to see it)",
        25 => "Shared a profile (open TikTok to see it)",
        11 | 22 | 71 | 1809 => "Shared a video (open TikTok to see it)",
        1025 => "Shared a story (open TikTok to see it)",
        1 | 9 | 1006 | 1007 | 1030 | 1031 | 1032 | 1037 => "",
        _ => "Message this app cannot show (open TikTok to see it)",
    }
}

/// A LIVE, a profile, a video or a story, and nothing else.
fn is_shared(message: &Message) -> bool {
    match &message.text {
        Some(text) => core::only_links(text),
        None => matches!(
            message.kind,
            11 | 21 | 22 | 25 | 71 | 1021 | 1025 | 1034 | 1809
        ),
    }
}

/// A message's text in its bubble: empty for a photo, which draws itself.
fn text_of(message: &Message) -> String {
    match &message.text {
        Some(text) => text.clone(),
        None if message.photo.is_some() => String::new(),
        None => label(message.kind).to_owned(),
    }
}

/// The same in a chat-list row or above a reply.
fn short_text(message: &Message) -> String {
    match &message.photo {
        Some(_) if message.text.is_none() => "Photo".into(),
        _ => text_of(message),
    }
}

/// A reaction's name as the page draws it, and back.
fn emoji_of(name: &str) -> &str {
    if name == LOVE {
        HEART
    } else {
        name
    }
}

/// The page writes the heart without its variation mark in places.
pub fn reaction_name(emoji: &str) -> &str {
    if emoji == "❤" {
        HEART
    } else {
        emoji
    }
}

fn reactions(me: i64, message: &Message) -> Vec<core::Reaction> {
    let mut rows: Vec<(&str, BTreeSet<i64>)> = Vec::new();
    for (name, users) in message
        .reactions
        .iter()
        .filter(|(_, users)| !users.is_empty())
    {
        let emoji = emoji_of(name);
        match rows.iter_mut().find(|(known, _)| *known == emoji) {
            Some((_, known)) => known.extend(users),
            None => rows.push((emoji, users.iter().copied().collect())),
        }
    }
    rows.into_iter()
        .map(|(emoji, users)| core::Reaction {
            emoji: emoji.to_owned(),
            count: i32::try_from(users.len()).unwrap_or(i32::MAX),
            chosen: users.contains(&me),
            custom: None,
        })
        .collect()
}

/// The most messages one search finds.
const FOUND: usize = 100;

/// Whose account this is, and how it names files for the page.
pub struct Viewer<'a> {
    pub account: &'a str,
    pub me: i64,
    /// The file id of a message's photo, or of its thumbnail.
    pub photo: &'a dyn Fn(&str, i64, bool) -> i32,
    pub avatar: &'a dyn Fn(i64, &str) -> i32,
}

impl Viewer<'_> {
    pub fn chat_id(&self, chat: &str) -> String {
        format!("{}:{chat}", self.account)
    }
}

impl Chat {
    /// The messages the page can show, oldest first.
    fn shown(&self) -> impl DoubleEndedIterator<Item = &Message> {
        self.messages
            .values()
            .filter(|m| m.photo.is_some() || !text_of(m).is_empty())
    }

    pub fn find(&self, server_id: i64) -> Option<&Message> {
        self.messages
            .values()
            .rev()
            .find(|m| m.server_id == server_id)
    }
}

impl State {
    /// What was kept in `dir`. A message that was on its way when the app
    /// ended has an unknown fate: it is not sent again by itself.
    pub fn load(dir: &Path) -> State {
        let mut state: State = std::fs::read(dir.join(FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        for unsent in state
            .unsent
            .iter_mut()
            .filter(|unsent| unsent.step == Step::Pending)
        {
            unsent.step = Step::Failed {
                error: "the app closed before TikTok answered, so it may have arrived".into(),
                retry: true,
                unknown: true,
            };
        }
        state
    }

    pub fn save(&self, dir: &Path) -> Result<(), Error> {
        let mut kept = self.clone();
        for chat in kept.chats.values_mut() {
            while chat.messages.len() > KEPT {
                chat.messages.pop_first();
            }
        }
        crate::session::write_private(dir, FILE, &serde_json::to_vec(&kept)?)
    }

    fn name(&self, user: i64) -> Option<String> {
        self.people.get(&user).and_then(Person::name)
    }

    fn name_or_number(&self, user: i64) -> String {
        self.name(user)
            .unwrap_or_else(|| format!("TikTok user {:04}", user.unsigned_abs() % 10_000))
    }

    fn title(&self, me: i64, info: &Conversation) -> String {
        if !info.name.is_empty() {
            return info.name.clone();
        }
        if info.kind != GROUP {
            return self.name_or_number(info.peer(me).unwrap_or(me));
        }
        let names: Vec<String> = info
            .participants
            .iter()
            .filter(|user| **user != me)
            .filter_map(|user| self.name(*user))
            .take(4)
            .collect();
        if names.is_empty() {
            "TikTok group".into()
        } else {
            names.join(", ")
        }
    }

    /// Everyone the chats name.
    pub fn people_in_chats(&self, me: i64) -> BTreeSet<i64> {
        let mut ids = BTreeSet::new();
        for chat in self.chats.values() {
            ids.extend(chat.info.peer(me).filter(|_| chat.info.kind != GROUP));
            ids.extend(&chat.info.participants);
            ids.extend(chat.messages.values().map(|m| m.sender));
        }
        ids.retain(|id| *id > 0 && *id != me);
        ids
    }

    /// The private chat with `user`, by TikTok's conversation id.
    pub fn chat_with(&self, me: i64, user: i64) -> Option<&str> {
        self.chats
            .values()
            .find(|chat| chat.info.kind != GROUP && chat.info.peer(me) == Some(user))
            .map(|chat| chat.info.id.as_str())
    }

    /// Who a private chat is with.
    pub fn peer_of(&self, me: i64, chat: &str) -> Option<i64> {
        let chat = self.chats.get(chat)?;
        chat.info.peer(me).filter(|_| chat.info.kind != GROUP)
    }

    /// Someone TikTok has named, as the page shows a person. The IM's
    /// answers say nothing of follows, so the relation is left out.
    pub fn person(&self, viewer: &Viewer, user: i64) -> Option<core::Person> {
        let known = self.people.get(&user)?;
        let listed = self
            .chat_with(viewer.me, user)
            .filter(|chat| self.preview(viewer, chat).is_some());
        let link = if known.unique_id.is_empty() {
            String::new()
        } else {
            format!("https://www.tiktok.com/@{}", known.unique_id)
        };
        Some(core::Person {
            user: user.to_string(),
            name: self.name_or_number(user),
            username: known.unique_id.clone(),
            photo: (!known.avatar.is_empty()).then(|| (viewer.avatar)(user, &known.avatar)),
            link,
            relation: if user == viewer.me {
                core::Relation::Me
            } else {
                core::Relation::None
            },
            chat_id: listed.map(|chat| viewer.chat_id(chat)),
            ..core::Person::default()
        })
    }

    /// Who is in a group, this account last; those TikTok has not named are
    /// numbers, as in the chat.
    pub fn members(&self, viewer: &Viewer, chat: &str) -> Option<core::MemberPage> {
        let info = &self
            .chats
            .get(chat)
            .filter(|chat| chat.info.kind == GROUP)?
            .info;
        let others = info
            .participants
            .iter()
            .copied()
            .filter(|user| *user != viewer.me);
        let member = |user: i64| core::GroupMember {
            person: self.person(viewer, user).unwrap_or_else(|| core::Person {
                user: user.to_string(),
                name: self.name_or_number(user),
                relation: if user == viewer.me {
                    core::Relation::Me
                } else {
                    core::Relation::None
                },
                ..core::Person::default()
            }),
            ..core::GroupMember::default()
        };
        Some(core::MemberPage::whole(
            others.chain([viewer.me]).map(member).collect(),
        ))
    }

    /// Someone's picture, as large as TikTok gave it, as a message of theirs
    /// with one photo.
    pub fn profile_photo(&self, viewer: &Viewer, user: i64) -> Option<core::Message> {
        let known = self.people.get(&user)?;
        let url = if known.large.is_empty() {
            &known.avatar
        } else {
            &known.large
        };
        if url.is_empty() {
            return None;
        }
        let file_id = (viewer.avatar)(user, url);
        Some(core::Message {
            id: format!("photo-{user}-{file_id}"),
            sender: Some(core::Sender {
                id: format!("user:{user}"),
                name: self.name_or_number(user),
            }),
            media: Some(core::Media {
                kind: core::MediaKind::Photo,
                file_id,
                thumb_file_id: None,
                mini: None,
                width: 0,
                height: 0,
                duration: 0,
                name: "photo.jpg".into(),
                mime: "image/jpeg".into(),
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
            ..core::Message::default()
        })
    }

    /// The chats that have something to show.
    pub fn chats(&self, viewer: &Viewer) -> Vec<core::Chat> {
        self.chats
            .values()
            .filter(|chat| chat.shown().next().is_some())
            .map(|chat| core::Chat {
                id: viewer.chat_id(&chat.info.id),
                title: self.title(viewer.me, &chat.info),
                kind: kind(&chat.info),
            })
            .collect()
    }

    pub fn previews(&self, viewer: &Viewer) -> Vec<core::ChatPreview> {
        self.chats
            .keys()
            .filter_map(|chat| self.preview(viewer, chat))
            .collect()
    }

    /// A chat's row in the list.
    pub fn preview(&self, viewer: &Viewer, chat: &str) -> Option<core::ChatPreview> {
        let chat = self.chats.get(chat)?;
        let last = chat.shown().next_back()?;
        let mine = last.sender == viewer.me;
        let person = chat
            .info
            .peer(viewer.me)
            .filter(|_| chat.info.kind != GROUP)
            .and_then(|id| {
                let person = self.people.get(&id)?;
                (!person.avatar.is_empty()).then(|| (viewer.avatar)(id, &person.avatar))
            });
        // The time of the newest of this account's messages they have read.
        let read = chat
            .messages
            .range(..=chat.other_read)
            .rev()
            .find(|(_, m)| m.sender == viewer.me)
            .map_or(0, |(_, m)| seconds(m.created));
        Some(core::ChatPreview {
            id: viewer.chat_id(&chat.info.id),
            text: short_text(last),
            label: last.text.is_none(),
            by: core::ChatPreview::by(&kind(&chat.info), mine, || {
                self.name(last.sender).unwrap_or_default()
            }),
            by_id: core::ChatPreview::by_id(&kind(&chat.info), mine, || {
                format!("user:{}", last.sender)
            }),
            date: seconds(last.created),
            unread: i32::try_from(chat.info.unread).unwrap_or(i32::MAX),
            mentions: 0,
            carriage: None,
            closed: None,
            sim: None,
            encrypted: false,
            bot: false,
            mute_for_good: false,
            service_line: false,
            shared: !mine && is_shared(last),
            thread_name: None,
            unread_at_least: false,
            receipt: match mine {
                false => core::Receipt::None,
                true if last.index <= chat.other_read => core::Receipt::Read,
                true => core::Receipt::Sent,
            },
            draft: String::new(),
            photo: person,
            mini: None,
            title: self.title(viewer.me, &chat.info),
            kind: kind(&chat.info),
            pinned: chat.info.pinned,
            archived: false,
            order: last.created.max(0).to_string(),
            muted: chat.info.muted,
            folders: Vec::new(),
            marked_unread: false,
            read_outbox: core::ReadMark::until(read.into()),
            auto_delete: 0,
            can_delete_for_all: false,
            forum: false,
            thread: None,
            scheduled: false,
            read_inbox: String::new(),
            reactions: 0,
            badge: None,
            one: match chat.info.kind {
                GROUP => core::One::group(&chat.info.id),
                _ => chat
                    .info
                    .peer(viewer.me)
                    .and_then(|user| core::One::with(user.to_string())),
            },
        })
    }

    fn reply(&self, viewer: &Viewer, chat: &str, server_id: i64) -> core::Reply {
        let quoted = self.chats.get(chat).and_then(|chat| chat.find(server_id));
        core::Reply {
            message_id: page_id(server_id),
            chat_id: String::new(),
            sender: quoted
                .map(|m| self.sender(viewer.me, m.sender))
                .unwrap_or_default(),
            sender_id: quoted
                .map(|m| format!("user:{}", m.sender))
                .unwrap_or_default(),
            text: quoted.map_or_else(|| "Earlier message".into(), short_text),
            label: quoted.is_none_or(|m| m.text.is_none()),
            quoted: false,
        }
    }

    fn sender(&self, me: i64, user: i64) -> String {
        if user == me {
            self.name(me).unwrap_or_else(|| "You".into())
        } else {
            self.name_or_number(user)
        }
    }

    pub fn message(&self, viewer: &Viewer, message: &Message) -> core::Message {
        let chat = &message.conversation_id;
        let media = message.photo.as_ref().map(|photo| core::Media {
            kind: core::MediaKind::Photo,
            file_id: (viewer.photo)(chat, message.server_id, false),
            thumb_file_id: (!photo.thumbnail_urls.is_empty())
                .then(|| (viewer.photo)(chat, message.server_id, true)),
            mini: None,
            width: photo.width.and_then(|w| i32::try_from(w).ok()).unwrap_or(0),
            height: photo
                .height
                .and_then(|h| i32::try_from(h).ok())
                .unwrap_or(0),
            duration: 0,
            name: "photo.jpg".into(),
            mime: "image/jpeg".into(),
            size: 0,
            caption: message.text.clone().unwrap_or_default(),
            secret: false,
            spoiler: false,
            destruct: None,
            kept: false,
            waveform: Vec::new(),
            destroyed: false,
            set_id: None,
            listened: false,
        });
        core::Message {
            id: page_id(message.server_id),
            text: text_of(message),
            label: message.text.is_none() && message.photo.is_none(),
            shared: is_shared(message),
            outgoing: message.sender == viewer.me,
            date: seconds(message.created),
            media,
            sender: Some(core::Sender {
                id: format!("user:{}", message.sender),
                name: self.sender(viewer.me, message.sender),
            }),
            reply: message
                .reply_to
                .as_ref()
                .map(|reply| self.reply(viewer, chat, reply.server_id)),
            reactions: reactions(viewer.me, message),
            deleted: message.status == RECALLED,
            ..core::Message::default()
        }
    }

    /// The messages this device has that hold `query`, newest first: in one
    /// chat, or from one person, when given.
    pub fn search(
        &self,
        viewer: &Viewer,
        chat: Option<&str>,
        query: &str,
        sender: Option<i64>,
    ) -> Vec<core::FoundMessage> {
        if query.trim().is_empty() && sender.is_none() {
            return Vec::new();
        }
        let mut found: Vec<&Message> = self
            .chats
            .iter()
            .filter(|(id, _)| chat.is_none_or(|chat| chat == id.as_str()))
            .flat_map(|(_, chat)| chat.messages.values())
            .filter(|message| message.status != RECALLED)
            .filter(|message| sender.is_none_or(|sender| sender == message.sender))
            .filter(|message| {
                crm_chat_network::holds(message.text.as_deref().unwrap_or_default(), query)
            })
            .collect();
        found.sort_by_key(|message| std::cmp::Reverse(message.created));
        found.truncate(FOUND);
        found
            .into_iter()
            .map(|message| core::FoundMessage {
                chat_id: viewer.chat_id(&message.conversation_id),
                message: self.message(viewer, message),
            })
            .collect()
    }

    /// Those who wrote in a chat and have `query` in their name.
    pub fn writers(&self, me: i64, chat: &str, query: &str) -> Vec<core::Sender> {
        let messages = self
            .chats
            .get(chat)
            .into_iter()
            .flat_map(|chat| chat.messages.values());
        let writers: BTreeSet<i64> = messages.map(|message| message.sender).collect();
        writers
            .into_iter()
            .map(|id| core::Sender {
                id: format!("user:{id}"),
                name: self.sender(me, id),
            })
            .filter(|writer| crm_chat_network::holds(&writer.name, query))
            .collect()
    }

    pub fn unsent_message(&self, viewer: &Viewer, unsent: &Unsent) -> core::Message {
        core::Message {
            id: match unsent.step {
                Step::Sent { server_id, .. } if server_id != 0 => page_id(server_id),
                _ => unsent.id.to_string(),
            },
            text: unsent.text.clone(),
            outgoing: true,
            date: seconds(unsent.created),
            sending: match &unsent.step {
                Step::Pending => Some(core::Sending::Pending),
                Step::Failed { error, retry, .. } => Some(core::Sending::Failed {
                    error: error.clone(),
                    retry: *retry,
                }),
                Step::Sent { .. } => None,
            },
            sender: Some(core::Sender {
                id: format!("user:{}", viewer.me),
                name: self.sender(viewer.me, viewer.me),
            }),
            reply: unsent
                .reply_to
                .map(|id| self.reply(viewer, &unsent.chat, id)),
            ..core::Message::default()
        }
    }

    /// The known messages of a chat at positions `from..before`, oldest
    /// first, with the ones written here that belong among them. The first is
    /// always TikTok's when there is one: the page asks for older ones by it.
    pub fn page(
        &self,
        viewer: &Viewer,
        chat: &str,
        from: i64,
        before: Option<i64>,
    ) -> Vec<core::Message> {
        let Some(known) = self.chats.get(chat) else {
            return Vec::new();
        };
        let before = before.unwrap_or(i64::MAX);
        let mut page: Vec<(i64, core::Message)> = known
            .messages
            .range(from..before)
            .map(|(_, message)| (message.created, self.message(viewer, message)))
            .collect();
        let start = page.first().map_or(i64::MIN, |(created, _)| *created);
        let end = known
            .messages
            .range(before..)
            .next()
            .map_or(i64::MAX, |(_, m)| m.created);
        page.extend(
            self.unsent
                .iter()
                .filter(|unsent| unsent.chat == chat && (start..end).contains(&unsent.created))
                .map(|unsent| (unsent.created, self.unsent_message(viewer, unsent))),
        );
        page.sort_by_key(|(created, _)| *created);
        page.into_iter().map(|(_, message)| message).collect()
    }

    /// The position of the oldest of a chat's `count` newest messages before
    /// `before`.
    pub fn back(&self, chat: &str, before: Option<i64>, count: usize) -> i64 {
        let before = before.unwrap_or(i64::MAX);
        self.chats
            .get(chat)
            .and_then(|chat| chat.messages.range(..before).rev().take(count).last())
            .map_or(0, |(at, _)| *at)
    }

    /// Takes in what the inbox says of chats. Returns the ones that changed.
    pub fn take_chats(&mut self, conversations: Vec<Conversation>) -> BTreeSet<String> {
        let mut changed = BTreeSet::new();
        for mut info in conversations.into_iter().filter(|info| !info.id.is_empty()) {
            match self.chats.get_mut(&info.id) {
                Some(chat) => {
                    // Read here, and TikTok's answer is from before that.
                    if chat.info.read_index > info.read_index {
                        info.read_index = chat.info.read_index;
                        info.unread = chat.info.unread;
                    }
                    if chat.info != info {
                        changed.insert(info.id.clone());
                        chat.info = info;
                    }
                }
                None => {
                    changed.insert(info.id.clone());
                    self.chats.insert(
                        info.id.clone(),
                        Chat {
                            info,
                            messages: BTreeMap::new(),
                            other_read: 0,
                        },
                    );
                }
            }
        }
        changed
    }

    /// Takes in messages. Returns what changed on the page, ending with the
    /// chats' rows.
    pub fn take(
        &mut self,
        viewer: &Viewer,
        mut messages: Vec<Message>,
        from: From,
    ) -> Vec<core::LiveEvent> {
        messages.retain(|m| m.kind < TYPE_COMMANDS && m.server_id != 0);
        messages.sort_by_key(|m| m.index);
        let mut events = Vec::new();
        let mut changed = BTreeSet::new();
        for message in messages {
            let id = message.conversation_id.clone();
            let chat_id = viewer.chat_id(&id);
            let Some(chat) = self.chats.get_mut(&id) else {
                continue;
            };
            let at = message.index;
            let old = chat.messages.get(&at).cloned();
            if message.status != 0 {
                let Some(mut old) = old.filter(|old| old.status != message.status) else {
                    continue;
                };
                let message_ids = vec![page_id(old.server_id)];
                // What its sender took back stays here, marked deleted.
                let kept = if message.status == RECALLED {
                    old.status = RECALLED;
                    chat.messages.insert(at, old);
                    message_ids.clone()
                } else {
                    chat.messages.remove(&at);
                    Vec::new()
                };
                events.push(core::LiveEvent::Deleted {
                    chat_id,
                    message_ids,
                    kept,
                    expired: Vec::new(),
                });
                changed.insert(id);
                continue;
            }
            let newest = chat
                .messages
                .last_key_value()
                .is_none_or(|(newest, _)| at > *newest);
            chat.messages.insert(at, message.clone());
            if let Some(old) = old {
                if old.reactions != message.reactions {
                    events.push(core::LiveEvent::Reactions {
                        chat_id,
                        message_id: page_id(message.server_id),
                        reactions: reactions(viewer.me, &message),
                        comments: None,
                    });
                }
                continue;
            }
            changed.insert(id);
            let mine = message.sender == viewer.me;
            if from == From::Push && !mine {
                chat.info.unread += 1;
            }
            match mine.then(|| self.settle(&message)).flatten() {
                // The page knows it by its real id already.
                Some(Unsent {
                    step: Step::Sent { server_id, .. },
                    ..
                }) if server_id != 0 => {}
                Some(unsent) => events.push(core::LiveEvent::Sent {
                    chat_id,
                    old_id: unsent.id.to_string(),
                    message: self.message(viewer, &message),
                }),
                None if newest && from != From::History => {
                    events.push(core::LiveEvent::Message {
                        chat_id,
                        message: self.message(viewer, &message),
                    });
                }
                None => {}
            }
        }
        events.extend(self.rows(viewer, &changed));
        events
    }

    pub fn rows(&self, viewer: &Viewer, chats: &BTreeSet<String>) -> Vec<core::LiveEvent> {
        chats
            .iter()
            .filter_map(|chat| self.preview(viewer, chat))
            .map(|preview| core::LiveEvent::Preview { preview })
            .collect()
    }

    /// Takes out the message written here that TikTok now shows as `message`.
    fn settle(&mut self, message: &Message) -> Option<Unsent> {
        let in_chat = |unsent: &&Unsent| unsent.chat == message.conversation_id;
        let exact = |unsent: &Unsent| match &unsent.step {
            Step::Sent {
                server_id,
                client_id,
            } => {
                *server_id == message.server_id
                    || (!client_id.is_empty() && *client_id == message.client_id)
            }
            _ => false,
        };
        let likely = |unsent: &Unsent| {
            matches!(
                unsent.step,
                Step::Pending | Step::Failed { unknown: true, .. }
            ) && message.text.as_deref() == Some(unsent.text.as_str())
                && message.created >= unsent.created - CLOCKS
        };
        let found = self
            .unsent
            .iter()
            .position(|unsent| in_chat(&unsent) && exact(unsent));
        let found = found.or_else(|| {
            self.unsent
                .iter()
                .position(|unsent| in_chat(&unsent) && likely(unsent))
        });
        found.map(|at| self.unsent.remove(at))
    }

    /// Adds a message written here, on its way.
    pub fn queue(&mut self, chat: &str, text: &str, reply_to: Option<i64>) -> Unsent {
        let last = self
            .unsent
            .iter()
            .map(|unsent| unsent.id)
            .max()
            .unwrap_or_default();
        let unsent = Unsent {
            id: local_id(last),
            chat: chat.to_owned(),
            text: text.to_owned(),
            reply_to,
            created: now_ms(),
            step: Step::Pending,
        };
        self.unsent.push(unsent.clone());
        unsent
    }
}

fn kind(info: &Conversation) -> core::ChatKind {
    if info.kind == GROUP {
        core::ChatKind::Group
    } else {
        core::ChatKind::Dialog
    }
}
