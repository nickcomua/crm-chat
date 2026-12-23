//! Messages sent to a chat of any account on any network: the network's own
//! forward where both chats are one account's and it allows it, else the
//! messages again. Nothing is held back: what was sent to the person is theirs.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crm_chat_core::{ForwardHow, MediaKind, Message, Upload};
use crm_chat_network::{Error, Network, Result};
use serde::{Deserialize, Serialize};

use crate::carry::{self, Parcel};
use crate::{At, Hub};

/// Networks forward this many at once (Telegram's `forwardMessages`).
const AT_ONCE: usize = 100;

/// Networks take albums of this many.
const ALBUM: usize = 10;

/// Messages of one chat, as the page shows them, to one other chat. The page
/// asks once for each chat they go to, so each has its own answer.
#[derive(Debug, Deserialize)]
pub struct Request {
    /// Names this request for [`stage`].
    #[serde(default)]
    pub job: String,
    pub from: At,
    pub to: At,
    /// In the order they were written.
    pub messages: Vec<Message>,
    /// Without the sender, without captions, without sound.
    #[serde(default)]
    pub how: ForwardHow,
    /// Words of this account's own ahead of them, "" for none. Where they
    /// do not go, nothing does.
    #[serde(default)]
    pub comment: String,
}

/// What became of them: a message that failed does not stop the rest.
#[derive(Debug, Default, Serialize)]
pub struct Outcome {
    /// As sent; some may still be on their way.
    pub sent: Vec<Message>,
    pub failed: Vec<Failure>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Failure {
    /// The original's id.
    pub message: String,
    pub error: Error,
}

/// How far a request is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Stage {
    /// Messages dealt with, of how many.
    pub done: usize,
    pub of: usize,
    /// `fetch`: the file `file` comes from the chat it is in; `send`: it
    /// goes to the other.
    pub step: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<i32>,
}

static STAGES: Mutex<Option<HashMap<String, Stage>>> = Mutex::new(None);

fn stages() -> MutexGuard<'static, Option<HashMap<String, Stage>>> {
    STAGES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How far the request named `job` is; `None` before and after it.
pub fn stage(job: &str) -> Option<Stage> {
    stages().as_ref()?.get(job).cloned()
}

/// Writes a request's stage down, and forgets it when it ends.
struct Progress {
    job: String,
    of: usize,
}

impl Progress {
    fn at(&self, done: usize, step: &'static str, file: Option<i32>) {
        if self.job.is_empty() {
            return;
        }
        let stage = Stage {
            done,
            of: self.of,
            step,
            file,
        };
        stages()
            .get_or_insert_default()
            .insert(self.job.clone(), stage);
    }
}

impl Drop for Progress {
    fn drop(&mut self) {
        if let Some(stages) = stages().as_mut() {
            stages.remove(&self.job);
        }
    }
}

pub async fn across(hub: &dyn Hub, request: Request) -> Result<Outcome> {
    let source = hub.network(&request.from.network)?;
    let target = hub.network(&request.to.network)?;
    let (source, target) = (&*source, &*target);
    let Request {
        job,
        from,
        to,
        mut messages,
        mut how,
        comment,
    } = request;
    let progress = Progress {
        job,
        of: messages.len(),
    };
    progress.at(0, "send", None);
    let mut outcome = Outcome::default();
    if !comment.trim().is_empty() {
        match carry::send_text(target, &to.account, &to.chat, comment.trim()).await {
            Ok(sent) => outcome.sent.extend(sent),
            Err(error) => {
                outcome.fail(&messages, &error);
                return Ok(outcome);
            }
        }
    }
    if how.hide_caption {
        // No network leaves out the words alone.
        how.hide_sender = true;
        for message in &mut messages {
            if let Some(media) = message.media.as_mut() {
                media.caption.clear();
                message.text.clear();
                message.entities.clear();
            }
        }
    }
    // The network forwards within one account, but not what it protects.
    let own = from.network == to.network && from.account == to.account;
    let forwards = source.forwards().filter(|forwards| {
        own && (!how.hide_sender || forwards.hides_sender())
            && (!how.hide_caption || forwards.hides_caption())
    });
    let mut free = Vec::new();
    for message in messages {
        if let Some(why) = carry::not_yet(&message) {
            outcome.fail(std::slice::from_ref(&message), &Error::new(why));
            continue;
        }
        // One the network no longer has (deleted, kept here) goes again too.
        let itself = match forwards {
            Some(forwards) if !message.deleted => forwards
                .forwards_itself(&from.account, &from.chat, &message.id)
                .await
                .unwrap_or(false),
            _ => false,
        };
        free.push((message, itself));
    }
    let mut done = outcome.failed.len();
    for run in free.chunk_by(|(_, one), (_, next)| one == next) {
        let itself = run[0].1;
        let run: Vec<Message> = run.iter().map(|(message, _)| message.clone()).collect();
        let Some(forwards) = forwards.filter(|_| itself) else {
            for some in together(&run) {
                again(
                    source,
                    &from,
                    target,
                    &to,
                    some,
                    &progress,
                    done,
                    &mut outcome,
                )
                .await;
                done += some.len();
            }
            continue;
        };
        // A network may not let a message go without its sender (Telegram's
        // own answer names none): each is asked by itself then, an album
        // as one, and goes again where it is refused.
        let parts: Vec<&[Message]> = if how.hide_sender {
            together(&run).collect()
        } else {
            run.chunks(AT_ONCE).collect()
        };
        for some in parts {
            let ids: Vec<String> = some.iter().map(|message| message.id.clone()).collect();
            match forwards
                .forward_how(&from.account, &from.chat, &ids, &to.chat, &how)
                .await
            {
                Ok(sent) => outcome.sent.extend(sent),
                Err(_) if how.hide_sender => {
                    again(
                        source,
                        &from,
                        target,
                        &to,
                        some,
                        &progress,
                        done,
                        &mut outcome,
                    )
                    .await;
                }
                Err(error) => outcome.fail(some, &error),
            }
            done += some.len();
        }
    }
    Ok(outcome)
}

/// The messages, those of one album together.
fn together(messages: &[Message]) -> impl Iterator<Item = &[Message]> {
    messages
        .chunk_by(|one, next| one.album.is_some() && one.album == next.album)
        .flat_map(|album| album.chunks(ALBUM))
}

impl Outcome {
    fn fail(&mut self, messages: &[Message], error: &Error) {
        self.failed.extend(messages.iter().map(|message| Failure {
            message: message.id.clone(),
            error: error.clone(),
        }));
    }
}

#[allow(clippy::too_many_arguments)]
async fn again(
    source: &dyn Network,
    from: &At,
    target: &dyn Network,
    to: &At,
    messages: &[Message],
    progress: &Progress,
    done: usize,
    outcome: &mut Outcome,
) {
    let mut album: Vec<(&Message, Upload)> = Vec::new();
    let mut after = Vec::new();
    for (at, message) in messages.iter().enumerate() {
        let made = make(source, from, target, to, message, || {
            let file = message.media.as_ref().map(|media| media.file_id);
            progress.at(
                done + at,
                if file.is_some() { "fetch" } else { "send" },
                file,
            );
        })
        .await;
        match made {
            Ok(Made::Sent(sent)) => outcome.sent.extend(sent),
            Ok(Made::Ready(upload, text)) => {
                album.push((message, *upload));
                after.push(text);
            }
            Err(error) => outcome.fail(std::slice::from_ref(message), &error),
        }
    }
    progress.at(done, "send", None);
    // An album holds photos and videos, or files, or music.
    let sort = |upload: &Upload| match upload.kind {
        MediaKind::Photo | MediaKind::Video => 0,
        MediaKind::Document => 1,
        MediaKind::Audio => 2,
        _ => 3,
    };
    let one_sort = album
        .first()
        .map(|(_, upload)| sort(upload))
        .is_some_and(|first| first < 3 && album.iter().all(|(_, upload)| sort(upload) == first));
    match target.albums().filter(|_| album.len() > 1 && one_sort) {
        Some(albums) => {
            let (originals, uploads): (Vec<&Message>, Vec<Upload>) = album.into_iter().unzip();
            match albums.send_album(&to.account, &to.chat, uploads).await {
                Ok(sent) => outcome.sent.extend(sent),
                Err(error) => {
                    for message in originals {
                        outcome.fail(std::slice::from_ref(message), &error);
                    }
                    return;
                }
            }
        }
        None => {
            for (message, upload) in album {
                match target.send_media(&to.account, &to.chat, upload).await {
                    Ok(sent) => outcome.sent.push(sent),
                    Err(error) => outcome.fail(std::slice::from_ref(message), &error),
                }
            }
        }
    }
    for text in after {
        // The media went: a caption lost here is no failure.
        if let Ok(sent) = carry::send_text(target, &to.account, &to.chat, &text).await {
            outcome.sent.extend(sent);
        }
    }
}

/// What was sent as the network's own kind, or else its words.
async fn or_words(
    sent: Result<Message>,
    target: &dyn Network,
    to: &At,
    words: &str,
) -> Result<Vec<Message>> {
    match sent {
        Ok(sent) => Ok(vec![sent]),
        Err(_) => carry::send_text(target, &to.account, &to.chat, words).await,
    }
}

enum Made {
    Sent(Vec<Message>),
    /// Its file is with the target; the caption still to follow it.
    Ready(Box<Upload>, String),
}

async fn make(
    source: &dyn Network,
    from: &At,
    target: &dyn Network,
    to: &At,
    message: &Message,
    started: impl FnOnce(),
) -> Result<Made> {
    let parcel = carry::pack(message, source, target)?;
    started();
    Ok(match parcel {
        Parcel::Text(text) => {
            Made::Sent(carry::send_text(target, &to.account, &to.chat, &text).await?)
        }
        // What the network refuses (a poll in a private chat of Telegram's, a
        // contact without a number) goes in words.
        Parcel::Poll(poll, words) => {
            let polls = target.polls().ok_or_else(|| Error::unsupported("polls"))?;
            let sent = polls
                .send_poll(&to.account, &to.chat, &poll, &Default::default())
                .await;
            Made::Sent(or_words(sent, target, to, &words).await?)
        }
        Parcel::Location(place, words) => {
            let locations = target
                .locations()
                .ok_or_else(|| Error::unsupported("locations"))?;
            let sent = locations
                .send_location(&to.account, &to.chat, &place, &Default::default())
                .await;
            Made::Sent(or_words(sent, target, to, &words).await?)
        }
        Parcel::Contacts(contacts) => {
            let mut all = Vec::new();
            for contact in contacts {
                let sent = match target.contacts() {
                    Some(own) => {
                        own.send_contact(&to.account, &to.chat, &contact, &Default::default())
                            .await
                    }
                    None => Err(Error::unsupported("contacts")),
                };
                all.extend(or_words(sent, target, to, &contact.as_text()).await?);
            }
            Made::Sent(all)
        }
        Parcel::Media {
            media,
            kind,
            caption,
        } => {
            let (upload, after) = carry::upload(
                source,
                &from.account,
                target,
                &to.account,
                &media,
                kind,
                caption,
            )
            .await?;
            Made::Ready(Box::new(upload), after)
        }
    })
}
