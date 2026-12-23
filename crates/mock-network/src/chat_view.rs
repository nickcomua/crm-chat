//! What the open chat asks the mock for (`crm_chat_network::chat_view`):
//! unseen mentions and reactions, whom to name, who reacted, the double
//! tap's reaction, files read while they come, and GIFs.
//!
//! - A mention is unseen while its message is unread (as the row's "@"
//!   counts it); a reaction by another to A's message until `mark_read`
//!   names that message, or `see_all`.
//! - In a group everyone but A can be named, as `@<user>`; in a private chat
//!   and a channel nobody.
//! - Hashtags are those of A's own messages, newest first.
//! - A search finds two GIFs a page, two pages, whatever is asked; "nothing"
//!   finds none.
//! - [`Streaming`] answers at once, whatever the whole file's download takes.
//!   A video sent with `qualities` (`send_media` on the control port) has
//!   its own size and one half as large.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek, SeekFrom};

use async_trait::async_trait;
use crm_chat_core::{
    ChatKind, GifItem, GifPage, MediaKind, Mentionable, Message, Quote, Reactor, ReactorPage,
    SendOptions, UnseenKind, VideoQuality,
};
use crm_chat_network::{
    Error, FilePiece, Gifs, Hashtags, NamePeople, QuickReaction, Result, Streaming, Unseen,
    WhoReacted,
};
use serde::{Deserialize, Serialize};

use crate::samples;
use crate::world::{mid, name_of, ChatData, Content, Msg, State, Who, A};
use crate::{format, manners, MockNetwork};

/// The reaction a double tap gives until the account chooses another.
const FIRST_QUICK: &str = "❤";

/// How many people a page of `who_reacted` has.
const REACTORS: usize = 2;

/// What a message has for this module.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Extra {
    /// The part of the answered message it answers.
    pub quote: Option<Quote>,
    /// The answered message, when it is in another chat: its chat's key and
    /// its id.
    pub reply_from: Option<(String, u64)>,
    /// A has not seen the newest reaction to it.
    pub unseen_reaction: bool,
    /// When each user reacted last.
    pub reacted: BTreeMap<String, i32>,
    pub qualities: Vec<VideoQuality>,
}

/// What the account has for it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub gifs: Vec<GifItem>,
    /// The GIFs a search finds; made when first asked.
    pub found: Vec<GifItem>,
    pub quick: String,
}

fn bad(text: impl Into<String>) -> Error {
    Error::new(text)
}

fn gif_of(media: &crm_chat_core::Media) -> GifItem {
    GifItem {
        id: format!("file:{}", media.file_id),
        file_id: media.file_id,
        thumb_file_id: media.thumb_file_id,
        mini: None,
        mime: media.mime.clone(),
        width: media.width,
        height: media.height,
        duration: media.duration,
        size: media.size,
    }
}

impl State {
    /// How many of A's messages in the chat have reactions A has not seen.
    pub(crate) fn unseen_reactions(&self, chat: &ChatData, who: Who) -> i32 {
        if who.user != A || !crate::poses::has(self.pose, "unseenReactions") {
            return 0;
        }
        let unseen = chat.messages.iter();
        unseen
            .filter(|m| m.extra.unseen_reaction && !m.deleted)
            .count() as i32
    }

    /// Someone else reacted to A's message, or took all of it back.
    pub(crate) fn reaction_seen(&mut self, key: &str, id: u64, by: &str, add: bool) -> Result<()> {
        let now = self.now();
        let m = self.chat_mut(key)?.messages.iter_mut().find(|m| m.id == id);
        let Some(m) = m else { return Ok(()) };
        if add {
            m.extra.reacted.insert(by.to_owned(), now);
        } else if !m.reactions.contains_key(by) {
            m.extra.reacted.remove(by);
        }
        if by != A && m.from == A {
            let left = m.reactions.keys().any(|user| user != A);
            m.extra.unseen_reaction = add || (m.extra.unseen_reaction && left);
            self.refresh(key);
        }
        Ok(())
    }

    /// A has seen these messages: their reactions too.
    pub(crate) fn see_reactions(&mut self, key: &str, ids: Option<&[u64]>) -> Result<()> {
        let mut changed = false;
        for m in &mut self.chat_mut(key)?.messages {
            if m.extra.unseen_reaction && ids.is_none_or(|ids| ids.contains(&m.id)) {
                m.extra.unseen_reaction = false;
                changed = true;
            }
        }
        if changed {
            self.refresh(key);
        }
        Ok(())
    }

    /// The answered message as a reply shows it, from another chat too.
    pub(crate) fn answered<'a>(
        &'a self,
        chat: &'a ChatData,
        m: &Msg,
    ) -> Option<(&'a Msg, Option<&'a str>)> {
        match &m.extra.reply_from {
            Some((key, id)) => {
                let chat = self.world.chats.get(key)?;
                Some((chat.msg(*id)?, Some(chat.key.as_str())))
            }
            None => Some((chat.msg(m.reply_to?)?, None)),
        }
    }

    fn found_gifs(&mut self) -> Vec<GifItem> {
        if self.world.kept.found.is_empty() {
            let sample = samples::sample(MediaKind::Animation);
            for n in 1..=4 {
                let name = format!("found-{n}.mp4");
                let file = self.store_bytes(&name, &sample.mime, &sample.bytes);
                self.world.kept.found.push(GifItem {
                    id: format!("found:{file}"),
                    file_id: file,
                    thumb_file_id: None,
                    mini: None,
                    mime: sample.mime.clone(),
                    width: sample.width,
                    height: sample.height,
                    duration: sample.duration,
                    size: sample.bytes.len() as i64,
                });
            }
        }
        self.world.kept.found.clone()
    }

    /// The sizes a video of this content is kept in.
    pub(crate) fn make_qualities(&mut self, content: &mut Content) {
        let Some(media) = &content.media else { return };
        let bytes = self
            .file_path(media.file_id)
            .ok()
            .and_then(|path| std::fs::read(path).ok())
            .unwrap_or_default();
        let half = self.store_bytes("half.mp4", &media.mime, &bytes);
        let size = |file_id, by| VideoQuality {
            file_id,
            width: media.width / by,
            height: media.height / by,
            size: media.size / i64::from(by),
            mime: media.mime.clone(),
        };
        content.extra.qualities = vec![size(media.file_id, 1), size(half, 2)];
    }
}

impl MockNetwork {
    /// Puts a reply's options in a message's content: the quote, and the
    /// chat of a message answered elsewhere.
    pub(crate) fn answer_in(
        &self,
        id: &str,
        content: &mut Content,
        options: &SendOptions,
    ) -> Result<()> {
        if let Some(quote) = &options.quote {
            if self.has(crm_chat_network::vocabulary::QUOTE_REPLIES) {
                content.extra.quote = Some(quote.clone());
            }
        }
        if let Some(chat_id) = &options.reply_chat {
            let (key, _) = self.chat(id, chat_id)?;
            if let Some(answered) = content.reply_to.take() {
                content.extra.reply_from = Some((key, answered));
            }
        }
        Ok(())
    }
}

#[async_trait]
impl Unseen for MockNetwork {
    fn unseen_kinds(&self) -> &'static [UnseenKind] {
        use crm_chat_network::vocabulary as v;
        match (self.has(v::UNSEEN_MENTIONS), self.has(v::UNSEEN_REACTIONS)) {
            (true, true) => &UnseenKind::ALL,
            (true, false) => &[UnseenKind::Mention],
            (false, true) => &[UnseenKind::Reaction],
            (false, false) => &[],
        }
    }

    async fn unseen(&self, id: &str, chat_id: &str, kind: UnseenKind) -> Result<Vec<String>> {
        let (key, thread) = self.chat(id, chat_id)?;
        self.read(|state| {
            let chat = state.chat(&key)?;
            let shown = |m: &Msg| manners::shown_id(state.pose, m.id);
            Ok(match kind {
                UnseenKind::Mention => state
                    .unread_messages(chat, Who::device(id), thread.as_deref())
                    .filter(|m| format::mentions_a(&m.entities))
                    .map(shown)
                    .collect(),
                UnseenKind::Reaction => {
                    let all = chat.messages.iter();
                    all.filter(|m| m.extra.unseen_reaction && !m.deleted)
                        .map(shown)
                        .collect()
                }
            })
        })
    }

    async fn see_all(&self, id: &str, chat_id: &str, kind: UnseenKind) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| match kind {
            UnseenKind::Mention => state.read_all(Who::device(id), &key),
            UnseenKind::Reaction => state.see_reactions(&key, None),
        })
    }
}

#[async_trait]
impl NamePeople for MockNetwork {
    async fn mentionable(&self, id: &str, chat_id: &str, query: &str) -> Result<Vec<Mentionable>> {
        let (key, _) = self.chat(id, chat_id)?;
        let query = query.to_lowercase();
        self.read(|state| {
            let chat = state.chat(&key)?;
            if chat.kind != ChatKind::Group {
                return Ok(Vec::new());
            }
            let people = chat.members.iter().filter(|user| user.as_str() != A);
            Ok(people
                .filter(|user| {
                    user.starts_with(&query) || name_of(user).to_lowercase().starts_with(&query)
                })
                .map(|user| Mentionable {
                    user: format!("user:{user}"),
                    name: name_of(user).into(),
                    username: user.clone(),
                    photo: None,
                    insert: format!("@{user}"),
                })
                .collect())
        })
    }
}

#[async_trait]
impl Hashtags for MockNetwork {
    async fn hashtags(&self, id: &str, prefix: &str) -> Result<Vec<String>> {
        let prefix = prefix.to_lowercase();
        self.read(|state| {
            Self::signed_in(state, id)?;
            let mut own: Vec<&Msg> = state
                .world
                .chats
                .values()
                .flat_map(|chat| &chat.messages)
                .filter(|m| m.from == A)
                .collect();
            own.sort_by_key(|m| std::cmp::Reverse((m.date, m.id)));
            let mut seen = BTreeSet::new();
            Ok(own
                .iter()
                .flat_map(|m| m.text.split_whitespace())
                .filter_map(|word| word.strip_prefix('#'))
                .map(|tag| tag.trim_end_matches(|c: char| !c.is_alphanumeric()))
                .filter(|tag| !tag.is_empty() && tag.to_lowercase().starts_with(&prefix))
                .filter(|tag| seen.insert((*tag).to_owned()))
                .map(str::to_owned)
                .take(20)
                .collect())
        })
    }
}

#[async_trait]
impl WhoReacted for MockNetwork {
    async fn who_reacted(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
        emoji: Option<&str>,
        from: Option<&str>,
    ) -> Result<ReactorPage> {
        let (key, _) = self.chat(id, chat_id)?;
        let message = mid(message_id)?;
        let from: usize = from.map_or(Ok(0), str::parse).map_err(|_| bad("No page"))?;
        self.read(|state| {
            let chat = state.chat(&key)?;
            if chat.kind == ChatKind::Channel {
                return Err(bad("A channel does not say who reacted"));
            }
            let m = chat.msg(message).ok_or_else(|| bad("No such message"))?;
            let mut people: Vec<Reactor> = m
                .reactions
                .iter()
                .flat_map(|(user, emojis)| emojis.iter().map(move |e| (user, e)))
                .filter(|(_, e)| emoji.is_none_or(|emoji| emoji == e.as_str()))
                .map(|(user, e)| Reactor {
                    id: format!("user:{user}"),
                    name: name_of(user).into(),
                    photo: None,
                    emoji: e.clone(),
                    custom: None,
                    date: m.extra.reacted.get(user).copied().unwrap_or(0),
                })
                .collect();
            people.sort_by_key(|person| std::cmp::Reverse(person.date));
            let total = people.len();
            let next = from + REACTORS;
            Ok(ReactorPage {
                total: total as i32,
                people: people.into_iter().skip(from).take(REACTORS).collect(),
                next: (next < total).then(|| next.to_string()),
            })
        })
    }
}

#[async_trait]
impl QuickReaction for MockNetwork {
    async fn quick_reaction(&self, id: &str) -> Result<String> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            let quick = &state.world.kept.quick;
            Ok(if quick.is_empty() { FIRST_QUICK } else { quick }.to_owned())
        })
    }

    async fn set_quick_reaction(&self, id: &str, emoji: &str) -> Result<()> {
        self.write(|state| {
            Self::signed_in(state, id)?;
            state.world.kept.quick = emoji.to_owned();
            Ok(())
        })
    }
}

#[async_trait]
impl Streaming for MockNetwork {
    async fn file_piece(
        &self,
        id: &str,
        file_id: i32,
        offset: u64,
        length: u64,
    ) -> Result<FilePiece> {
        let (path, wait) = self.read(|state| -> Result<(std::path::PathBuf, u64)> {
            Self::signed_in(state, id)?;
            Ok((state.file_path(file_id)?, state.world.settings.piece_ms))
        })?;
        if wait > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(wait)).await;
        }
        let mut file = std::fs::File::open(path).map_err(|e| bad(e.to_string()))?;
        let total = file.metadata().map_err(|e| bad(e.to_string()))?.len();
        let mut bytes = Vec::new();
        file.seek(SeekFrom::Start(offset.min(total)))
            .and_then(|_| file.take(length).read_to_end(&mut bytes))
            .map_err(|e| bad(e.to_string()))?;
        Ok(FilePiece { bytes, total })
    }

    async fn video_qualities(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
    ) -> Result<Vec<VideoQuality>> {
        let (key, _) = self.chat(id, chat_id)?;
        let message = mid(message_id)?;
        self.read(|state| {
            let m = state.chat(&key)?.msg(message);
            Ok(m.map(|m| m.extra.qualities.clone()).unwrap_or_default())
        })
    }
}

#[async_trait]
impl Gifs for MockNetwork {
    fn saves(&self) -> bool {
        self.has(crm_chat_network::vocabulary::SAVE_GIFS)
    }

    async fn saved_gifs(&self, id: &str) -> Result<Vec<GifItem>> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            Ok(state.world.kept.gifs.clone())
        })
    }

    async fn save_gif(&self, id: &str, chat_id: &str, message_id: &str) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        let message = mid(message_id)?;
        self.write(|state| {
            let media = state.chat(&key)?.msg(message).and_then(|m| m.media.clone());
            let gif = media
                .filter(|media| media.kind == MediaKind::Animation)
                .map(|media| gif_of(&media))
                .ok_or_else(|| bad("This message has no GIF"))?;
            let saved = &mut state.world.kept.gifs;
            saved.retain(|known| known.file_id != gif.file_id);
            saved.insert(0, gif);
            Ok(())
        })
    }

    async fn unsave_gif(&self, id: &str, gif: &GifItem) -> Result<()> {
        self.write(|state| {
            Self::signed_in(state, id)?;
            let saved = &mut state.world.kept.gifs;
            saved.retain(|known| known.file_id != gif.file_id);
            Ok(())
        })
    }

    async fn search_gifs(&self, id: &str, query: &str, from: Option<&str>) -> Result<GifPage> {
        let from: usize = from.map_or(Ok(0), str::parse).map_err(|_| bad("No page"))?;
        self.write(|state| {
            Self::signed_in(state, id)?;
            if query == "nothing" {
                return Ok(GifPage::default());
            }
            let gifs = state.found_gifs();
            let next = from + 2;
            Ok(GifPage {
                next: (next < gifs.len()).then(|| next.to_string()),
                gifs: gifs.into_iter().skip(from).take(2).collect(),
            })
        })
    }

    async fn send_gif(
        &self,
        id: &str,
        chat_id: &str,
        gif: &GifItem,
        reply_to: Option<&str>,
        options: &SendOptions,
    ) -> Result<Message> {
        let (key, thread) = self.chat(id, chat_id)?;
        let mut content = Content {
            reply_to: reply_to.map(mid).transpose()?,
            silent: options.silent,
            schedule: options.schedule,
            ..Content::default()
        };
        self.answer_in(id, &mut content, options)?;
        self.send(|state| {
            let mut media = state.media_for(MediaKind::Animation, gif.file_id);
            media.width = gif.width;
            media.height = gif.height;
            media.duration = gif.duration;
            media.thumb_file_id = gif.thumb_file_id;
            content.media = Some(media);
            let message = state.post(Who::device(id), &key, thread, content)?;
            // Telegram saves what is sent.
            let saved = &mut state.world.kept.gifs;
            saved.retain(|known| known.file_id != gif.file_id);
            saved.insert(0, gif.clone());
            Self::message_in(state, id, &key, message)
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::settled;
    use crate::{MediaSpec, Place};
    use crm_chat_network::peer::{Conversation, Peer};
    use crm_chat_network::Network;

    async fn online(name: &str) -> (MockNetwork, std::path::PathBuf) {
        let root =
            std::env::temp_dir().join(format!("crm-chat-mock-view-{name}-{}", std::process::id()));
        let network = MockNetwork::new(root.clone());
        network.restore().await.expect("restored");
        (network, root)
    }

    fn group() -> Conversation {
        Conversation::Group("Test group".into())
    }

    async fn row(network: &MockNetwork, chat: &str) -> crm_chat_core::ChatPreview {
        let rows = network.chat_previews(A).await.expect("rows");
        rows.into_iter().find(|row| row.id == chat).expect("a row")
    }

    #[tokio::test]
    async fn mentions_and_reactions_wait_until_seen() {
        let (network, root) = online("unseen").await;
        let b = network.peer_b();
        let marks = network.unseen_marks().expect("unseen");
        b.send_mentioning_a(&group(), "one").await.expect("sent");
        b.send(&group(), "plain").await.expect("sent");
        b.send_mentioning_a(&group(), "two").await.expect("sent");
        let mentions = marks.unseen(A, "a:g", UnseenKind::Mention).await;
        let mentions = mentions.expect("mentions");
        assert_eq!(mentions.len(), 2);
        assert_eq!(row(&network, "a:g").await.mentions, 2);
        network
            .mark_read(A, "a:g", &mentions[..1])
            .await
            .expect("read");
        let left = marks.unseen(A, "a:g", UnseenKind::Mention).await;
        assert_eq!(left.expect("mentions"), mentions[1..]);
        marks
            .see_all(A, "a:g", UnseenKind::Mention)
            .await
            .expect("seen");
        assert_eq!(row(&network, "a:g").await.mentions, 0);

        network
            .send_message(A, "a:g", "mine", None, &SendOptions::default())
            .await
            .expect("sent");
        let sent = settled(&network, "a:g").await.pop().expect("sent");
        b.react(&group(), "mine", "🔥", true).await.expect("on");
        assert_eq!(row(&network, "a:g").await.reactions, 1);
        let reactions = marks.unseen(A, "a:g", UnseenKind::Reaction).await;
        assert_eq!(reactions.expect("one"), std::slice::from_ref(&sent.id));
        network
            .mark_read(A, "a:g", std::slice::from_ref(&sent.id))
            .await
            .expect("seen");
        assert_eq!(row(&network, "a:g").await.reactions, 0);
        // Taken back before it was seen: nothing to see.
        b.react(&group(), "mine", "👍", true).await.expect("on");
        b.react(&group(), "mine", "👍", false).await.expect("off");
        b.react(&group(), "mine", "🔥", false).await.expect("off");
        assert_eq!(row(&network, "a:g").await.reactions, 0);
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn people_and_hashtags_are_suggested() {
        let (network, root) = online("names").await;
        let found = network.mentionable(A, "a:g", "").await.expect("people");
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].name.as_str(), found[0].insert.as_str()),
            ("B", "@b")
        );
        assert!(network
            .mentionable(A, "a:g", "x")
            .await
            .expect("none")
            .is_empty());
        assert!(network
            .mentionable(A, "a:b", "")
            .await
            .expect("none")
            .is_empty());
        network
            .send_message(
                A,
                "a:b",
                "#tea and #Trip, #tea",
                None,
                &SendOptions::default(),
            )
            .await
            .expect("sent");
        assert_eq!(
            network.hashtags(A, "t").await.expect("tags"),
            ["tea", "Trip"]
        );
        assert_eq!(network.hashtags(A, "tr").await.expect("tags"), ["Trip"]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn it_says_who_reacted_and_keeps_the_quick_one() {
        let (network, root) = online("who").await;
        let b = network.peer_b();
        let id = b.send(&group(), "hello").await.expect("sent");
        b.react(&group(), "hello", "👍", true).await.expect("on");
        b.react(&group(), "hello", "🔥", true).await.expect("on");
        network
            .react(A, "a:g", &id, "👍", true)
            .await
            .expect("reacted");
        let page = network.who_reacted(A, "a:g", &id, None, None).await;
        let page = page.expect("a page");
        assert_eq!((page.total, page.people.len()), (3, 2));
        let rest = network
            .who_reacted(A, "a:g", &id, None, page.next.as_deref())
            .await
            .expect("a page");
        assert_eq!((rest.people.len(), rest.next), (1, None));
        let thumbs = network.who_reacted(A, "a:g", &id, Some("👍"), None).await;
        assert_eq!(thumbs.expect("a page").total, 2);
        assert_eq!(network.quick_reaction(A).await.expect("one"), "❤");
        network.set_quick_reaction(A, "🔥").await.expect("set");
        assert_eq!(network.quick_reaction(A).await.expect("one"), "🔥");
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn a_reply_quotes_and_goes_elsewhere() {
        let (network, root) = online("quote").await;
        let b = network.peer_b();
        let id = b.send(&group(), "tea or coffee").await.expect("sent");
        let mut options = SendOptions {
            quote: Some(Quote {
                text: "coffee".into(),
                position: 7,
            }),
            ..SendOptions::default()
        };
        let here = network
            .send_message(A, "a:g", "this", Some(&id), &options)
            .await
            .expect("sent");
        let reply = here.reply.expect("a reply");
        assert_eq!((reply.text.as_str(), reply.quoted), ("coffee", true));
        assert_eq!(reply.chat_id, "");
        options.reply_chat = Some("a:g".into());
        let there = network
            .send_message(A, "a:b", "and here", Some(&id), &options)
            .await
            .expect("sent");
        let reply = there.reply.expect("a reply");
        assert_eq!((reply.chat_id.as_str(), reply.message_id), ("a:g", id));
        settled(&network, "a:b").await;
        let seen = b.view(&Conversation::Direct).await.expect("a view");
        let got = seen.messages.last().and_then(|m| m.reply.clone());
        assert_eq!(got.expect("a reply").text, "coffee");
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn a_video_is_read_in_pieces() {
        let (network, root) = online("pieces").await;
        let b = network.peer_b();
        let spec = MediaSpec {
            kind: Some(MediaKind::Video),
            size: Some(3_000_000),
            qualities: true,
            ..MediaSpec::default()
        };
        let (id, _) = b.send_spec(&Place::Direct, &spec).expect("sent");
        let sizes = network.video_qualities(A, "a:b", &id).await.expect("sizes");
        assert_eq!(sizes.len(), 2);
        assert_eq!(sizes[0].height / 2, sizes[1].height);
        let file = sizes[0].file_id;
        let piece = network.file_piece(A, file, 2_999_990, 100).await;
        let piece = piece.expect("the end");
        assert_eq!((piece.bytes.len(), piece.total), (10, 3_000_000));
        let past = network.file_piece(A, file, 4_000_000, 100).await;
        assert!(past.expect("nothing").bytes.is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn gifs_are_saved_found_and_sent() {
        let (network, root) = online("gifs").await;
        let b = network.peer_b();
        let spec = MediaSpec {
            kind: Some(MediaKind::Animation),
            ..MediaSpec::default()
        };
        let (id, _) = b.send_spec(&Place::Direct, &spec).expect("sent");
        assert!(network.saved_gifs(A).await.expect("none").is_empty());
        network.save_gif(A, "a:b", &id).await.expect("saved");
        let saved = network.saved_gifs(A).await.expect("one");
        assert_eq!(saved.len(), 1);
        network.unsave_gif(A, &saved[0]).await.expect("gone");
        assert!(network.saved_gifs(A).await.expect("none").is_empty());
        let first = network.search_gifs(A, "cat", None).await.expect("a page");
        let second = network
            .search_gifs(A, "cat", first.next.as_deref())
            .await
            .expect("a page");
        assert_eq!((first.gifs.len(), second.gifs.len()), (2, 2));
        assert_eq!(second.next, None);
        let sent = network
            .send_gif(A, "a:b", &second.gifs[0], None, &SendOptions::default())
            .await
            .expect("sent");
        let media = sent.media.expect("a GIF");
        assert_eq!(media.kind, MediaKind::Animation);
        assert_eq!(network.saved_gifs(A).await.expect("one").len(), 1);
        let _ = std::fs::remove_dir_all(root);
    }
}
