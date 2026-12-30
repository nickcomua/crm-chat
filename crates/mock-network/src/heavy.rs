//! A heavy account, for the performance scenarios (`integration/ui/perf.mjs`):
//! several accounts, a thousand chats and more, chats of thousands of
//! messages, channels full of photos, GIFs and stickers, and a stream of
//! news for all of them (`/world/seed_heavy` and `/world/traffic`).
//!
//! Everything is made from counters, so two runs see the same world. The
//! pictures are real JPEG, WebP and MP4 files of the sizes the networks
//! send, made once with ImageMagick and ffmpeg and kept in `samples/heavy`.
//! A heavy world is written to disk only when asked (`/world/save`,
//! `/world/shutdown`): writing it after every change would be what is
//! measured.

use crm_chat_core::{ChatKind, LiveEvent, Media, MediaKind, Presence};
use crm_chat_network::Result;
use serde::{Deserialize, Serialize};

use crate::world::{keys, ChatData, Content, Msg, SessionData, State, Who, A, B, ID_STEP};

const PHOTO: &[u8] = include_bytes!("../samples/heavy/photo.jpg");
const AVATAR: &[u8] = include_bytes!("../samples/heavy/avatar.jpg");
const MINI: &[u8] = include_bytes!("../samples/heavy/mini.jpg");
const STICKER: &[u8] = include_bytes!("../samples/heavy/sticker.webp");
const GIF: &[u8] = include_bytes!("../samples/heavy/gif.mp4");

/// How heavy (`/world/seed_heavy`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Heavy {
    /// A's accounts: `a`, `a2`, …, each its own user with its own chats.
    pub accounts: usize,
    /// Chats, spread over the accounts: the first has half of them.
    pub chats: usize,
    /// Messages in each of the long chats ("Long 1", …).
    pub long: usize,
    /// Messages in each of the media channels ("Media 1", …).
    pub media: usize,
    /// How many long chats, and as many media channels.
    pub each: usize,
    /// Messages in every other chat.
    pub short: usize,
    /// More topics in "Test forum" ("Topic 1", …, the newest first), each
    /// with one message of B's, which A has read.
    pub topics: usize,
}

impl Default for Heavy {
    fn default() -> Self {
        Self {
            accounts: 3,
            chats: 1200,
            long: 3000,
            media: 600,
            each: 3,
            short: 40,
            topics: 0,
        }
    }
}

/// What the page is told next (`/world/traffic`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Traffic {
    /// New messages, each in the next of the short chats.
    pub messages: usize,
    /// People coming and going, as Telegram says of everyone it knows.
    pub statuses: usize,
}

const WORDS: &[&str] = &[
    "the",
    "meeting",
    "moved",
    "to",
    "Thursday",
    "please",
    "bring",
    "your",
    "notes",
    "and",
    "we",
    "will",
    "look",
    "at",
    "numbers",
    "again",
    "before",
    "lunch",
    "maybe",
    "train",
    "is",
    "late",
    "I",
    "sent",
    "photos",
    "from",
    "weekend",
    "check",
    "them",
    "when",
    "you",
    "can",
    "thanks",
    "👍",
    "😀",
    "ok",
    "see",
    "there",
    "https://example.org/page",
    "tomorrow",
    "house",
    "keys",
];

/// Made-up text of `words` words, the same for the same `seed`.
fn text(seed: usize, words: usize) -> String {
    // It wraps: a checked build would stop on the product otherwise.
    let mut state = (seed as u64)
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    (0..words)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            WORDS[(state % WORDS.len() as u64) as usize]
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// An animated sticker as heavy as Telegram's: `layers` shapes that each
/// move and turn, 60 frames a second.
fn animated(layers: usize) -> Vec<u8> {
    let shapes: Vec<String> = (0..layers)
        .map(|n| {
            let (x, y) = (56 + (n * 97) % 400, 56 + (n * 61) % 400);
            let (r, g) = ((n % 5) as f32 / 5.0, (n % 7) as f32 / 7.0);
            format!(
                r#"{{"ddd":0,"ind":{},"ty":4,"nm":"s","sr":1,"ks":{{"o":{{"a":0,"k":90}},"r":{{"a":1,"k":[{{"t":0,"s":[0],"i":{{"x":[0.5],"y":[1]}},"o":{{"x":[0.5],"y":[0]}}}},{{"t":120,"s":[360]}}]}},"p":{{"a":1,"k":[{{"t":0,"s":[{x},{y},0],"i":{{"x":0.5,"y":1}},"o":{{"x":0.5,"y":0}}}},{{"t":60,"s":[{y},{x},0],"i":{{"x":0.5,"y":1}},"o":{{"x":0.5,"y":0}}}},{{"t":120,"s":[{x},{y},0]}}]}},"a":{{"a":0,"k":[0,0,0]}},"s":{{"a":0,"k":[100,100,100]}}}},"ao":0,"shapes":[{{"ty":"rc","p":{{"a":0,"k":[0,0]}},"s":{{"a":0,"k":[90,60]}},"r":{{"a":0,"k":18}},"nm":"r"}},{{"ty":"fl","c":{{"a":0,"k":[{r},{g},0.6,1]}},"o":{{"a":0,"k":100}},"r":1,"nm":"f"}}],"ip":0,"op":120,"st":0,"bm":0}}"#,
                n + 1
            )
        })
        .collect();
    let lottie = format!(
        r#"{{"v":"5.5.2","fr":60,"ip":0,"op":120,"w":512,"h":512,"nm":"heavy","ddd":0,"assets":[],"layers":[{}]}}"#,
        shapes.join(",")
    );
    crate::samples::gzip_stored(lottie.as_bytes())
}

impl State {
    /// Makes the world heavy. Before the shell starts: nothing is told.
    pub fn seed_heavy(&mut self, heavy: &Heavy) -> Result<()> {
        self.world.heavy = true;
        let accounts: Vec<String> = (1..=heavy.accounts.max(1))
            .map(|n| if n == 1 { A.into() } else { format!("{A}{n}") })
            .collect();
        // The world's first chats are the first account's alone.
        for chat in self.world.chats.values_mut() {
            chat.account = Some(A.into());
        }
        for (index, account) in accounts.iter().enumerate() {
            let session = self
                .world
                .sessions
                .entry(account.clone())
                .or_insert_with(|| SessionData {
                    account: account.clone(),
                    ..SessionData::default()
                });
            session.user = format!("heavy-user-{index}");
            session.title = format!("Account {}", index + 1);
            session.folders = vec!["Work".into(), "Family".into(), "News".into()];
        }
        let mini = {
            use base64::Engine;
            base64::engine::general_purpose::STANDARD.encode(MINI)
        };
        let still = self.store_bytes("still.webp", "image/webp", STICKER);
        let tgs = self.store_bytes("heavy.tgs", "application/x-tgsticker", &animated(24));
        let now = self.now();
        let special = heavy.each * 2;
        for index in 0..heavy.chats.max(special) {
            // Every other chat is the first account's, the rest the others'.
            let account = if index < special || index % 2 == 0 || accounts.len() == 1 {
                &accounts[0]
            } else {
                &accounts[1 + (index / 2) % (accounts.len() - 1)]
            };
            let long = index < heavy.each;
            let media = !long && index < special;
            let (kind, title) = if long {
                (ChatKind::Group, format!("Long {}", index + 1))
            } else if media {
                (
                    ChatKind::Channel,
                    format!("Media {}", index + 1 - heavy.each),
                )
            } else {
                let kind = match index % 10 {
                    0..=4 => ChatKind::Dialog,
                    5..=7 => ChatKind::Group,
                    _ => ChatKind::Channel,
                };
                let name = text(index * 31, 2);
                (kind, format!("{name} {index}"))
            };
            let key = format!("h{index}");
            let mut chat = ChatData::new(&key, kind, &title, &[A, B], B);
            chat.account = Some(account.clone());
            chat.photo = Some(self.store_bytes("avatar.jpg", "image/jpeg", AVATAR));
            chat.mini = Some(mini.clone());
            chat.folders = (1..=3)
                .filter(|n| index % (n + 3) == 0)
                .map(|n| n as i32)
                .collect();
            let count = if long {
                heavy.long
            } else if media {
                heavy.media
            } else {
                heavy.short
            };
            for n in 0..count {
                let id = chat.next_id;
                chat.next_id += ID_STEP;
                let seed = index * 10_007 + n;
                let mut message = Msg {
                    id,
                    // Three in a row from one person, then another.
                    from: if kind == ChatKind::Group && (n / 3) % 5 != 0 {
                        format!("m{}", (n / 3) % 40)
                    } else if kind != ChatKind::Channel && (n / 3) % 4 == 1 {
                        A.into()
                    } else {
                        B.into()
                    },
                    text: format!("{} #{n}", text(seed, 2 + seed % 23)),
                    date: now - ((count - n) * 60 + index * 30) as i32,
                    ..Msg::default()
                };
                if long && n % 9 == 4 {
                    message.reply_to = Some(id - 3 * ID_STEP);
                }
                if n % 7 == 3 {
                    for (who, emoji) in [("m1", "👍"), ("m2", "👍"), ("m3", "🎉")] {
                        message
                            .reactions
                            .entry(who.into())
                            .or_default()
                            .insert(emoji.into());
                    }
                }
                let shown = if media {
                    Some(n % 5)
                } else {
                    (long && n % 12 == 6).then_some(n / 12 % 4)
                };
                if let Some(shown) = shown {
                    message.media = Some(self.heavy_media(shown, &mini, still, tgs));
                    if shown >= 2 {
                        message.text.clear();
                    }
                }
                chat.messages.push(message);
            }
            let last = chat.next_id - ID_STEP;
            // One chat in six has unread messages.
            let unread = if index >= special && index % 6 == 0 {
                (index % 5 + 1) as u64 * ID_STEP
            } else {
                0
            };
            for user in [A, B] {
                let member = chat.users.entry(user.into()).or_default();
                member.read = last - if user == A { unread } else { 0 };
                member.delivered = last;
            }
            if let Some(member) = chat.users.get_mut(A) {
                member.muted = index % 11 == 7;
                member.archived = index >= special && index % 13 == 12;
            }
            self.world.seq += 1;
            chat.last_seq = 10_000_000 - index as u64;
            self.world.chats.insert(key, chat);
        }
        self.world.seq += 10_000_000;
        let forum = self.world.chats.get_mut(keys::FORUM);
        if let Some(forum) = forum.filter(|_| heavy.topics > 0) {
            for n in (1..=heavy.topics).rev() {
                let topic = forum.topics.keys().max().copied().unwrap_or(0) + 1;
                forum.topics.insert(topic, format!("Topic {n}"));
                let id = forum.next_id;
                forum.next_id += ID_STEP;
                forum.messages.push(Msg {
                    id,
                    from: B.into(),
                    text: text(n, 5),
                    date: now - (n * 60) as i32,
                    thread: Some(format!("t{topic}")),
                    ..Msg::default()
                });
                let member = forum.users.entry(A.into()).or_default();
                member.read = id;
                member.topic_reads.insert(format!("t{topic}"), id);
            }
        }
        Ok(())
    }

    /// Photos and GIFs first, then stickers: the files a page loads by itself.
    fn heavy_media(&mut self, shown: usize, mini: &str, still: i32, tgs: i32) -> Media {
        let (kind, name, mime, bytes, width, height) = match shown {
            0 | 1 => (
                MediaKind::Photo,
                "photo.jpg",
                "image/jpeg",
                PHOTO,
                1280,
                960,
            ),
            2 => (MediaKind::Animation, "gif.mp4", "video/mp4", GIF, 480, 270),
            _ => (
                MediaKind::Sticker,
                "sticker.webp",
                "image/webp",
                STICKER,
                512,
                512,
            ),
        };
        if shown == 4 {
            let mut media = self.media_for(MediaKind::Sticker, tgs);
            (media.width, media.height) = (512, 512);
            media.thumb_file_id = Some(still);
            return media;
        }
        let file = self.store_bytes(name, mime, bytes);
        let mut media = self.media_for(kind, file);
        (media.width, media.height) = (width, height);
        if kind != MediaKind::Sticker {
            media.mini = Some(mini.to_owned());
        }
        media
    }

    /// News for A: messages in the next chats, people coming and going.
    pub fn traffic(&mut self, wanted: &Traffic) -> Result<()> {
        let keys: Vec<String> = {
            let short = |chat: &&ChatData| {
                chat.photo.is_some()
                    && !chat.title.starts_with("Long ")
                    && !chat.title.starts_with("Media ")
            };
            let chats = self.world.chats.values().filter(short);
            chats.map(|chat| chat.key.clone()).collect()
        };
        if keys.is_empty() {
            return Ok(());
        }
        for _ in 0..wanted.messages {
            let n = self.rt.traffic;
            self.rt.traffic += 1;
            let key = &keys[(n * 37) % keys.len()];
            let line = format!("{} news {n}", text(n, 3 + n % 9));
            self.post(Who::user(B), key, None, Content::text(&line))?;
        }
        for _ in 0..wanted.statuses {
            let n = self.rt.traffic;
            self.rt.traffic += 1;
            // Mostly people A has no chat with: members of its groups.
            let was_online = self.now();
            self.tell_a(|_, account| {
                Some(LiveEvent::Status {
                    chat_id: format!("{account}:u{}", (n * 7) % 3000),
                    status: if n.is_multiple_of(2) {
                        Presence::Online
                    } else {
                        Presence::Offline { was_online }
                    },
                })
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MockNetwork;
    use crm_chat_core::Network;

    /// A checked build seeds what a release build does.
    #[test]
    fn a_heavy_world_is_seeded() {
        let root = std::env::temp_dir().join(format!("crm-chat-mock-heavy-{}", std::process::id()));
        let network = MockNetwork::posing_as(root, Network::Telegram);
        network.reset(&crate::Setup::default());
        let heavy = Heavy {
            accounts: 2,
            chats: 12,
            long: 20,
            media: 5,
            each: 2,
            short: 3,
            topics: 40,
        };
        network
            .write(|state| {
                let topics = |state: &State| state.world.chats[keys::FORUM].topics.len();
                let before = topics(state);
                state.seed_heavy(&heavy).expect("seeded");
                assert_eq!(topics(state), before + 40);
                assert_eq!(state.world.chats["h0"].messages.len(), 20);
                Ok(())
            })
            .expect("seeded");
    }
}
