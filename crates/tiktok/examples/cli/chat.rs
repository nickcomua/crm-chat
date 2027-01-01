//! The chat commands. They work only in the direct chat between two accounts
//! stored on this machine: the peer is named by its account directory, so a
//! test run cannot write to anyone else. Nothing printed identifies a person:
//! senders are "me" and "peer", and messages by a short tag of their position.

use crm_chat_tiktok::im::{Conversation, Im, Message};
use crm_chat_tiktok::push::{Event, Push};
use crm_chat_tiktok::{login, web::Web, Error, Session};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A short name for a message: the last digits of its position, which counts
/// microseconds.
fn tag(index: i64) -> i64 {
    index % 1_000_000
}

pub struct Chat {
    pub im: Im,
    pub conversation: Conversation,
    peer: i64,
    dir: PathBuf,
}

impl Chat {
    /// Opens the stored account in `dir` and its direct chat with the account
    /// stored in `peer_dir`.
    pub async fn open(dir: &Path, peer_dir: &Path) -> Result<Chat, Error> {
        let session = Session::load(dir)?;
        let peer: i64 = Session::load(peer_dir)?
            .me
            .user_id
            .parse()
            .map_err(|_| Error::Protocol("the peer's user id is not a number".into()))?;
        let web = Arc::new(Web::new(session.browser.clone(), session.cookies.clone())?);
        // Also refreshes the cookies the IM requests need (msToken, ttwid).
        let (me, domains) = login::whoami(&web).await?;
        let im = Im::new(web, me, domains).with_guard(session.guard);
        let inbox = im.inbox(0).await;
        save(&im, dir)?;
        let inbox = inbox?;
        println!(
            "inbox: {} chats, {} messages, more: {}",
            inbox.conversations.len(),
            inbox.messages.len(),
            inbox.has_more
        );
        let conversation = inbox
            .conversations
            .into_iter()
            .find(|c| c.kind == 1 && c.peer(im.my_id()) == Some(peer))
            .ok_or_else(|| {
                Error::NotFound("a direct chat with that account in the inbox".into())
            })?;
        Ok(Chat {
            im,
            conversation,
            peer,
            dir: dir.to_owned(),
        })
    }

    pub fn save(&self) -> Result<(), Error> {
        save(&self.im, &self.dir)
    }

    fn who(&self, id: i64) -> &'static str {
        match id {
            id if id == self.im.my_id() => "me",
            id if id == self.peer => "peer",
            _ => "other",
        }
    }

    pub fn print(&self, m: &Message) {
        print!(
            "#{:06} {} type {}",
            tag(m.index),
            self.who(m.sender),
            m.kind
        );
        match (&m.text, &m.photo) {
            (Some(text), _) => print!(" {text:?}"),
            (None, Some(p)) => print!(
                " photo {}x{} ({} urls, {})",
                p.width.unwrap_or_default(),
                p.height.unwrap_or_default(),
                p.urls.len(),
                if p.decrypt_key.is_empty() {
                    "plain"
                } else {
                    "encrypted"
                }
            ),
            // Other types' JSON can hold ids and signed URLs: print its keys.
            _ => print!(" keys {:?}", keys(&m.content)),
        }
        if m.reply_to.is_some() {
            print!(" [reply]");
        }
        for (name, users) in &m.reactions {
            print!(
                " [{name}: {:?}]",
                users.iter().map(|u| self.who(*u)).collect::<Vec<_>>()
            );
        }
        if m.status != 0 {
            print!(" (status {})", m.status);
        }
        println!();
    }
}

fn keys(content: &str) -> Vec<String> {
    match serde_json::from_str::<serde_json::Value>(content) {
        Ok(serde_json::Value::Object(map)) => map.keys().cloned().collect(),
        _ => Vec::new(),
    }
}

/// Keeps the cookies TikTok rotated during the run.
fn save(im: &Im, dir: &Path) -> Result<(), Error> {
    let mut session = Session::load(dir)?;
    session.cookies = im.web().jar();
    session.me = im.me().clone();
    session.domains = im.domains().clone();
    session.save(dir)
}

/// Pages through the chat's history, newest first, up to `limit` messages.
pub async fn history(dir: &Path, peer_dir: &Path, limit: usize) -> Result<(), Error> {
    let chat = Chat::open(dir, peer_dir).await?;
    let mut anchor = 0;
    let mut shown = 0;
    while shown < limit {
        let page = chat.im.history(&chat.conversation, anchor, 20).await?;
        println!(
            "page: {} messages, more: {}",
            page.messages.len(),
            page.has_more
        );
        for message in page.messages.iter().take(limit - shown) {
            chat.print(message);
        }
        shown += page.messages.len();
        if !page.has_more || page.messages.is_empty() || page.next_cursor == anchor {
            break;
        }
        anchor = page.next_cursor;
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    chat.save()
}

impl Chat {
    /// The message tagged `index`, looked for in the newest pages.
    async fn find(&self, index: i64) -> Result<Message, Error> {
        let mut anchor = 0;
        for _ in 0..5 {
            let page = self.im.history(&self.conversation, anchor, 20).await?;
            if let Some(message) = page.messages.into_iter().find(|m| tag(m.index) == index) {
                return Ok(message);
            }
            if !page.has_more {
                break;
            }
            anchor = page.next_cursor;
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
        Err(Error::NotFound(format!("message #{index:06}")))
    }
}

/// Prints what the push socket reports for `seconds`.
pub async fn listen(dir: &Path, peer_dir: &Path, seconds: u64) -> Result<(), Error> {
    let chat = Chat::open(dir, peer_dir).await?;
    let mut push = Push::connect(&chat.im).await?;
    println!("socket open, listening for {seconds} s");
    let start = Instant::now();
    let end = start + Duration::from_secs(seconds);
    loop {
        let event = match tokio::time::timeout_at(end.into(), push.next()).await {
            Err(_) => break,
            Ok(event) => event?,
        };
        print!("[{:5.1}s] ", start.elapsed().as_secs_f32());
        let here = |id: &str| id == chat.conversation.id;
        match event {
            None => {
                println!("TikTok closed the socket");
                break;
            }
            Some(Event::Message(m)) if here(&m.conversation_id) => {
                print!("message ");
                chat.print(&m);
            }
            Some(Event::Reactions {
                conversation_id,
                reactions,
                client_id,
                ..
            }) if here(&conversation_id) => {
                let names: Vec<_> = reactions
                    .iter()
                    .map(|(name, users)| {
                        (name, users.iter().map(|u| chat.who(*u)).collect::<Vec<_>>())
                    })
                    .collect();
                println!(
                    "reactions now {names:?} (names its message: {})",
                    !client_id.is_empty()
                );
            }
            Some(Event::Read {
                conversation_id,
                user_id,
                index,
            }) if here(&conversation_id) => {
                println!("{} read up to #{:06}", chat.who(user_id), tag(index));
            }
            Some(Event::Typing { conversation_id }) if here(&conversation_id) => println!("typing"),
            Some(Event::Other { cmd, message_type }) => {
                println!("other push: cmd {cmd}, type {message_type:?}")
            }
            Some(_) => println!("event in another chat"),
        }
    }
    chat.save()
}

pub async fn send(dir: &Path, peer_dir: &Path, text: &str) -> Result<(), Error> {
    let chat = Chat::open(dir, peer_dir).await?;
    let sent = chat.im.send_text(&chat.conversation, text, None).await?;
    println!("sent (server id given: {})", sent.server_id != 0);
    chat.save()
}

pub async fn reply(dir: &Path, peer_dir: &Path, index: i64, text: &str) -> Result<(), Error> {
    let chat = Chat::open(dir, peer_dir).await?;
    let quoted = chat.find(index).await?;
    let sent = chat
        .im
        .send_text(&chat.conversation, text, Some(&quoted))
        .await?;
    println!(
        "replied to #{index:06} (server id given: {})",
        sent.server_id != 0
    );
    chat.save()
}

pub async fn react(dir: &Path, peer_dir: &Path, index: i64, name: &str) -> Result<(), Error> {
    let chat = Chat::open(dir, peer_dir).await?;
    let message = chat.find(index).await?;
    chat.im
        .react(
            &chat.conversation,
            &message,
            (name != "none").then_some(name),
        )
        .await?;
    tokio::time::sleep(Duration::from_secs(2)).await;
    chat.print(&chat.find(index).await?);
    chat.save()
}

/// Marks the chat read up to its newest message, when `mark`, and prints how
/// far each side has read.
pub async fn read(dir: &Path, peer_dir: &Path, mark: bool) -> Result<(), Error> {
    let chat = Chat::open(dir, peer_dir).await?;
    if mark {
        let page = chat.im.history(&chat.conversation, 0, 20).await?;
        let newest = page
            .messages
            .iter()
            .map(|m| m.index)
            .max()
            .unwrap_or_default();
        chat.im.mark_read(&chat.conversation, newest).await?;
        println!("marked read up to #{:06}", tag(newest));
    }
    for (user, index) in chat.im.read_positions(&chat.conversation).await? {
        println!("{} has read up to #{:06}", chat.who(user), tag(index));
    }
    chat.save()
}

/// Saves a message's photo and its thumbnail next to the session.
pub async fn photo(dir: &Path, peer_dir: &Path, index: i64) -> Result<(), Error> {
    let chat = Chat::open(dir, peer_dir).await?;
    let message = chat.find(index).await?;
    let photo = message
        .photo
        .as_ref()
        .ok_or_else(|| Error::NotFound(format!("a photo in message #{index:06}")))?;
    for (name, thumbnail) in [("photo", false), ("thumbnail", true)] {
        let bytes = chat.im.download(photo, thumbnail).await?;
        let path = dir.join(format!("{name}-{index:06}"));
        std::fs::write(&path, &bytes)?;
        println!(
            "{name}: {} bytes, starts {:02x?}: {}",
            bytes.len(),
            &bytes[..bytes.len().min(12)],
            path.display()
        );
    }
    chat.save()
}
