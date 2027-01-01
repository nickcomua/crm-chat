//! Stories of the people and groups this account knows. Reading one here
//! tells nobody: presage says it was seen only when it is asked to
//! (`mark_story_viewed`), which this app never does.
//!
//! None can be posted: Signal's server wants a story marked as one on the
//! envelope (`?story=true`), which the library does not offer.

use std::collections::BTreeMap;

use crm_chat_account_kit::model::{Chat, Message};
use crm_chat_account_kit::Hub;
use crm_chat_core::{self as core, MediaKind, StoryAuthor};
use crm_chat_network::{Error, Result};
use presage::libsignal_service::prelude::Uuid;
use presage::libsignal_service::proto::story_message::Attachment;
use presage::libsignal_service::proto::{data_message, DataMessage, StoryMessage};
use presage::libsignal_service::protocol::Aci;
use presage::model::stories::Story;
use presage::store::Thread;

use crate::client::{say, Worker};
use crate::convert::{self, message_id, parse_id, styled};
use crate::phone;

/// How long a story is there, in seconds.
const LIFE: i64 = 24 * 60 * 60;

fn seconds(millis: i64) -> i32 {
    i32::try_from(millis / 1000).unwrap_or(i32::MAX)
}

/// When a story posted at `posted` goes.
fn goes(posted: i32) -> i32 {
    posted.saturating_add(i32::try_from(LIFE).unwrap_or(i32::MAX))
}

/// Which story an answer is to.
fn context(time: u64, author: Uuid) -> data_message::StoryContext {
    data_message::StoryContext {
        author_aci: Some(author.to_string()),
        sent_timestamp: Some(time),
        author_aci_binary: Some(author.as_bytes().to_vec()),
    }
}

/// The story an answer is to, and who posted it.
pub fn answered(data: &DataMessage) -> Option<(u64, Uuid)> {
    let context = data.story_context.as_ref()?;
    let author = Uuid::from_slice(context.author_aci_binary()).ok();
    let author = author.or_else(|| context.author_aci().parse().ok())?;
    Some((context.sent_timestamp?, author))
}

/// A story's words: a text story's, with its link, or a picture's caption.
fn words(story: &StoryMessage, name: &dyn Fn(Uuid) -> String) -> (String, Vec<core::Entity>) {
    match &story.attachment {
        Some(Attachment::TextAttachment(text)) => {
            let (mut words, entities) = styled(text.text(), &story.body_ranges, name);
            let link = text.preview.as_ref().map(|preview| preview.url());
            if let Some(link) = link.filter(|link| !link.is_empty() && !words.contains(link)) {
                if !words.is_empty() {
                    words.push('\n');
                }
                words.push_str(link);
            }
            (words, entities)
        }
        Some(Attachment::FileAttachment(file)) => styled(file.caption(), &story.body_ranges, name),
        None => (String::new(), Vec::new()),
    }
}

impl Worker {
    /// The stories of others that are still there, oldest first.
    async fn others_stories(&self) -> Result<Vec<Story>> {
        let mut manager = self.manager().await.map_err(|error| say(&error))?;
        let mut stories = Box::pin(manager.stories())
            .await
            .map_err(|error| say(&error))?;
        stories.retain(|story| {
            let who = Uuid::from(story.sender);
            let shared = phone::shared(&self.hub, &who.to_string());
            who != self.me && !shared.is_some_and(|shared| shared.blocked)
        });
        Ok(stories)
    }

    pub(crate) async fn story_authors(&self) -> Result<Vec<StoryAuthor>> {
        let mut found: BTreeMap<Uuid, (i32, u64)> = BTreeMap::new();
        for story in self.others_stories().await? {
            let (count, newest) = found.entry(story.sender.into()).or_default();
            *count += 1;
            *newest = story.timestamp.max(*newest);
        }
        let author = |(who, (count, newest)): (Uuid, (i32, u64))| {
            let who = who.to_string();
            let row = self.hub.find_chat(&who)?;
            let row = row.unwrap_or_else(|| Chat {
                title: self.hub.known_as(&who).unwrap_or_default(),
                ..Chat::new(&who)
            });
            let newest = seconds(i64::try_from(newest).unwrap_or(i64::MAX));
            Ok(StoryAuthor {
                person: self.person_of(&row),
                count,
                newest,
                until: goes(newest),
                seen: 0,
            })
        };
        found.into_iter().map(author).collect()
    }

    pub(crate) async fn stories_of(&self, user: &str) -> Result<Vec<core::Story>> {
        let name = |who: Uuid| self.hub.known_as(&who.to_string()).unwrap_or_default();
        let given = Given::of(&self.hub);
        let mut shown = Vec::new();
        for story in self.others_stories().await? {
            let author = Uuid::from(story.sender);
            if author.to_string() != user {
                continue;
            }
            let (text, entities) = words(&story.message, &name);
            let media = match &story.message.attachment {
                Some(Attachment::FileAttachment(file)) => {
                    let kind = match convert::kind(file) {
                        MediaKind::Sticker => MediaKind::Photo,
                        kind => kind,
                    };
                    let none = serde_json::Value::Null;
                    Some(convert::media(&self.hub, file, kind, &none)?)
                }
                _ => None,
            };
            let at = i64::try_from(story.timestamp).unwrap_or(i64::MAX);
            let message = Message {
                id: message_id(story.timestamp, author),
                at,
                sender: author.to_string(),
                text,
                entities,
                media,
                ..Message::default()
            };
            let answers = story.message.allows_replies();
            let id = message.id.clone();
            let mut message = self.hub.showing(&message)?;
            message.reactions.extend(given.on(&id));
            shown.push(core::Story {
                message,
                until: goes(seconds(at)),
                // What is said to a group's story is seen there, not in a chat.
                can_reply: answers && story.message.group.is_none(),
                can_react: answers,
                reactions: Vec::new(),
                can_delete: false,
                link: String::new(),
            });
        }
        Ok(shown)
    }

    /// A story by its id here.
    async fn story(&self, id: &str) -> Result<(Story, u64, Uuid)> {
        let gone = || Error::new("The story is not there any more");
        let (time, author) = parse_id(id).ok_or_else(gone)?;
        let mut manager = self.manager().await.map_err(|error| say(&error))?;
        let story = Box::pin(manager.story(&Aci::from(author), time)).await;
        let story = story.map_err(|error| say(&error))?.ok_or_else(gone)?;
        if !story.message.allows_replies() {
            return Err(Error::new("They take no answers to this story"));
        }
        Ok((story, time, author))
    }

    pub(crate) async fn answer_story(&self, story: &str, text: &str) -> Result<Message> {
        let (kept, posted, author) = self.story(story).await?;
        if kept.message.group.is_some() {
            return Err(Error::new(
                "Answers to a group's story are only seen in Signal's own app",
            ));
        }
        let thread = Thread::Contact(Aci::from(author).into());
        let time = self.now();
        let data = DataMessage {
            body: Some(text.to_owned()),
            story_context: Some(context(posted, author)),
            timestamp: Some(time),
            ..Default::default()
        };
        self.open_chat(&thread)?;
        self.post_at(&thread, data, time).await?;
        Ok(Message {
            id: message_id(time, self.me),
            chat: author.to_string(),
            at: i64::try_from(time).unwrap_or(i64::MAX),
            outgoing: true,
            sender: self.me.to_string(),
            text: text.to_owned(),
            reply: Some(convert::to_story(posted, author)),
            ..Message::default()
        })
    }

    pub(crate) async fn like_story(&self, story: &str, emoji: &str) -> Result<()> {
        if emoji.is_empty() {
            return Err(Error::new("An answer to a story cannot be taken back here"));
        }
        let (kept, posted, author) = self.story(story).await?;
        let thread = match kept.group_master_key() {
            Some(key) => Thread::Group(key),
            None => Thread::Contact(Aci::from(author).into()),
        };
        let time = self.now();
        let data = DataMessage {
            reaction: Some(data_message::Reaction {
                emoji: Some(emoji.to_owned()),
                remove: Some(false),
                target_author_aci: Some(author.to_string()),
                target_author_aci_binary: Some(author.as_bytes().to_vec()),
                target_sent_timestamp: Some(posted),
            }),
            story_context: Some(context(posted, author)),
            timestamp: Some(time),
            ..Default::default()
        };
        self.post_at(&thread, data, time).await?;
        // The person has it: a disk that is full is no failure of theirs.
        let _ = Given::of(&self.hub).keep(&self.hub, story, emoji, seconds_now(time));
        Ok(())
    }
}

fn seconds_now(millis: u64) -> i64 {
    i64::try_from(millis / 1000).unwrap_or(i64::MAX)
}

/// The emoji this account gave stories, by story, and when: the library
/// keeps none, so the account does.
#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
struct Given(BTreeMap<String, (String, i64)>);

impl Given {
    const KEY: &str = "story_reactions";

    fn of(hub: &Hub) -> Self {
        let kept = hub.kept(Self::KEY);
        kept.and_then(|kept| serde_json::from_str(&kept).ok())
            .unwrap_or_default()
    }

    fn on(&self, story: &str) -> Option<core::Reaction> {
        self.0.get(story).map(|(emoji, _)| core::Reaction {
            emoji: emoji.clone(),
            count: 1,
            chosen: true,
            custom: None,
        })
    }

    /// Notes one more, and forgets those whose stories are over.
    fn keep(mut self, hub: &Hub, story: &str, emoji: &str, now: i64) -> Result<()> {
        self.0.retain(|_, (_, at)| *at + LIFE > now);
        self.0.insert(story.to_owned(), (emoji.to_owned(), now));
        let kept = serde_json::to_string(&self).map_err(|error| Error::new(error.to_string()))?;
        hub.keep(Self::KEY, &kept)
    }
}

#[cfg(test)]
mod tests {
    use presage::libsignal_service::proto::{AttachmentPointer, Preview, TextAttachment};

    use super::*;

    #[test]
    fn a_story_says_its_text_and_link_or_its_caption() {
        let name = |_: Uuid| String::new();
        let text = |text: &str, url: &str| StoryMessage {
            attachment: Some(Attachment::TextAttachment(TextAttachment {
                text: Some(text.into()),
                preview: Some(Preview {
                    url: Some(url.into()),
                    ..Default::default()
                }),
                ..Default::default()
            })),
            ..Default::default()
        };
        let said = |story: &StoryMessage| words(story, &name).0;
        assert_eq!(said(&text("Look", "https://a.b")), "Look\nhttps://a.b");
        assert_eq!(said(&text("", "https://a.b")), "https://a.b");
        assert_eq!(
            said(&text("at https://a.b", "https://a.b")),
            "at https://a.b"
        );
        let picture = StoryMessage {
            attachment: Some(Attachment::FileAttachment(AttachmentPointer {
                caption: Some("Home".into()),
                ..Default::default()
            })),
            ..Default::default()
        };
        assert_eq!(said(&picture), "Home");
    }

    #[test]
    fn a_reaction_is_kept_until_its_story_is_over() {
        let dir =
            std::env::temp_dir().join(format!("crm-chat-signal-given-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a folder");
        let hub = Hub::for_test("signal", &dir, "me").expect("a hub");
        assert_eq!(Given::of(&hub).on("one"), None);
        Given::of(&hub).keep(&hub, "one", "🔥", 100).expect("kept");
        Given::of(&hub).keep(&hub, "two", "👍", 200).expect("kept");
        let one = Given::of(&hub).on("one").expect("still there");
        assert!(one.chosen && one.emoji == "🔥");
        Given::of(&hub)
            .keep(&hub, "three", "👍", 100 + LIFE)
            .expect("kept");
        assert_eq!(Given::of(&hub).on("one"), None);
        assert!(Given::of(&hub).on("two").is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_answer_names_its_story() {
        let author = Uuid::from_u128(5);
        let data = DataMessage {
            story_context: Some(context(7, author)),
            ..Default::default()
        };
        assert_eq!(answered(&data), Some((7, author)));
        assert_eq!(answered(&DataMessage::default()), None);
    }
}
