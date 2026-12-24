//! WhatsApp Channels: found by name or by a link, looked into before they
//! are followed, followed and left, made, written in and reacted to.
//!
//! A channel is not encrypted, and its server counts for everyone: a post
//! comes with how many reacted with what, how many chose each answer of a
//! poll and, for its admins, how many saw it. The store keeps those counts
//! (`tally`), and of the reactions and votes only this account's own.
//!
//! A post has two ids: the server's number, by which it is reacted to and
//! read, and the id it was sent under, by which it is changed and taken
//! down. A post read from the server is stored by its number; one sent from
//! here by the id it was sent under, its number learnt after.
//!
//! A channel only looked into is stored too, so that it shows as any chat
//! does, but in no list ([`Place::Out`]).

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crm_chat_core as core;
use crm_chat_core::{FoundChat, Joined, LinkTarget, MemberRight, Membership, WriteRule};
use serde_json::Value;
use whatsapp_rust::prelude::{Client, Jid};
use whatsapp_rust::wacore::iq::mex_operations::fetch_newsletter as facts;
use whatsapp_rust::wacore::iq::mex_operations::fetch_newsletter_directory_search_results as directory;
use whatsapp_rust::wacore::types::events::NewsletterLiveUpdate;
use whatsapp_rust::wacore::types::message::EditAttribute;
use whatsapp_rust::waproto::whatsapp as wa;
use whatsapp_rust::{
    NewsletterError, NewsletterMessage, NewsletterMetadata, NewsletterRole, NewsletterState,
};

use crate::live::{self, chat_update};
use crate::model::Receipt;
use crate::page::{local, preview, Accounts, Live};
use crate::rooms::{self, Place};
use crate::session::{store_error, Inner};
use crate::store::{ChatRow, Db};
use crate::view::ME;
use crate::{codec, content, ids, mentions, polls, view, wa_error};
use crate::{ChatKind, Error, Message, Update, WhatsApp};

/// Where a channel's link leads.
const SITE: &str = "whatsapp.com/channel/";

/// Posts asked for at once, and how many times to get back to a post or to
/// what is here already.
const PAGE: u32 = 50;
const PAGES: usize = 6;

/// How long an open channel is not asked about again.
const FRESH: Duration = Duration::from_secs(30);

/// How many times the counts of an open channel are asked to be told again;
/// the server tells them for a minute and a half each time.
const WATCHES: usize = 20;

/// How long opening a channel waits for its first posts.
const FIRST_WAIT: Duration = Duration::from_secs(8);

/// How long a post can be changed (seconds), as WhatsApp's apps have it.
pub(crate) const EDIT_WINDOW: i64 = 30 * 24 * 60 * 60;

/// The letters from which on WhatsApp is asked for channels, and for how
/// long the search waits for it.
const SEARCH_FROM: usize = 3;
const SEARCH_WAIT: Duration = Duration::from_secs(5);
const FOUND: i64 = 20;

/// What the counts of a post are kept under.
const REACTION: &str = "r:";
const VOTE: &str = "v:";
const SEEN: &str = "seen";

/// The reactions a channel takes, as its admins chose.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Takes {
    /// Any emoji, or not known: then the server's answer to a reaction tells.
    #[default]
    Any,
    /// Only the usual six.
    Usual,
    Nothing,
}

impl Takes {
    pub(crate) fn allows(self, emoji: &str) -> bool {
        // The heart comes with and without the mark that makes it red.
        let bare = |emoji: &str| emoji.replace('\u{fe0f}', "");
        match self {
            Takes::Any => true,
            Takes::Usual => crm_chat_network::usual_reactions()
                .iter()
                .any(|usual| bare(usual) == bare(emoji)),
            Takes::Nothing => false,
        }
    }

    /// Why a reaction is not even sent, for the person to read.
    fn refusal(self, emoji: &str) -> Option<Error> {
        // Taking one's own back is always possible.
        if emoji.is_empty() || self.allows(emoji) {
            return None;
        }
        Some(Error::Unsupported(match self {
            Takes::Nothing => "This channel takes no reactions.".to_owned(),
            _ => format!(
                "This channel takes only these reactions: {}",
                crm_chat_network::usual_reactions().join(" ")
            ),
        }))
    }
}

/// What a channel's facts say of its reactions. The values are those public
/// libraries know: `all`, `basic`, `none` and `blocklist` (all but some,
/// which are not named to a follower).
fn takes_in(answer: &Value) -> Option<Takes> {
    let codes = &answer["xwa2_newsletter"]["thread_metadata"]["settings"]["reaction_codes"];
    let value = codes["value"].as_str()?;
    match value.to_ascii_lowercase().as_str() {
        "all" | "blocklist" => Some(Takes::Any),
        "basic" => Some(Takes::Usual),
        "none" => Some(Takes::Nothing),
        other => {
            log::info!("whatsapp: a channel's reactions are in an unknown form: {other}");
            None
        }
    }
}

/// [`Takes`] of the channels opened since the start, by chat id.
#[derive(Debug, Default)]
pub(crate) struct Rules(Mutex<std::collections::HashMap<String, Takes>>);

impl Rules {
    pub(crate) fn of(&self, chat_id: &str) -> Takes {
        let rules = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        rules.get(chat_id).copied().unwrap_or_default()
    }

    fn set(&self, chat_id: &str, takes: Takes) {
        let mut rules = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        rules.insert(chat_id.to_owned(), takes);
    }
}

pub(crate) fn is(chat_id: &str) -> bool {
    chat_id.ends_with("@newsletter")
}

/// A channel this account only looked into: in no list.
pub(crate) fn is_hidden(db: &Db<'_>, chat: &ChatRow) -> rusqlite::Result<bool> {
    Ok(chat.kind == ChatKind::Channel && db.room(&chat.id)?.1 == Place::Out)
}

/// The channel open on the page, and when it was last asked about.
#[derive(Default)]
pub(crate) struct Open(Mutex<Option<(String, Instant)>>);

impl Open {
    fn lock(&self) -> std::sync::MutexGuard<'_, Option<(String, Instant)>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// When the channel was opened, if it is to be asked about now.
    fn begin(&self, chat: &str) -> Option<Instant> {
        let mut open = self.lock();
        if matches!(&*open, Some((known, at)) if known == chat && at.elapsed() < FRESH) {
            return None;
        }
        let now = Instant::now();
        *open = Some((chat.to_owned(), now));
        Some(now)
    }

    /// Whether the opening of `at` is still the last one.
    fn is(&self, chat: &str, at: Instant) -> bool {
        matches!(&*self.lock(), Some((known, last)) if known == chat && *last == at)
    }

    /// It could not be read: the next opening asks again.
    fn failed(&self, chat: &str, at: Instant) {
        if self.is(chat, at) {
            *self.lock() = None;
        }
    }
}

/// The code of a channel's link, and the post it leads to.
fn link_of(url: &str) -> Option<(String, Option<u64>)> {
    let url = url.trim();
    let rest = match url.split_once("://") {
        Some(("http" | "https", rest)) => rest,
        Some(_) => return None,
        None => url,
    };
    let rest = rest.strip_prefix("www.").unwrap_or(rest);
    let rest = rest.strip_prefix(SITE)?.split(['?', '#']).next()?;
    let mut parts = rest.split('/');
    let code = parts.next()?;
    let known = code.len() >= 8 && code.bytes().all(|byte| byte.is_ascii_alphanumeric());
    known.then(|| {
        let post = parts.next().and_then(|post| post.parse().ok());
        (code.to_owned(), post)
    })
}

fn place_of(role: Option<&NewsletterRole>) -> Place {
    match role {
        Some(NewsletterRole::Owner | NewsletterRole::Admin) => Place::Admin,
        Some(NewsletterRole::Subscriber) => Place::Member,
        _ => Place::Out,
    }
}

/// Keeps what WhatsApp says of a channel; answers what the page hears.
pub(crate) fn keep(
    db: &Db<'_>,
    channel: &NewsletterMetadata,
    place: Place,
) -> rusqlite::Result<Vec<Update>> {
    let id = ids::bare(&channel.jid).to_string();
    let (mut chat, new) = db.ensure_chat(&id, ChatKind::Channel)?;
    let before = chat.clone();
    let was = db.room(&id)?.1;
    // The answer to joining names no channel.
    if !channel.name.is_empty() {
        chat.title.clone_from(&channel.name);
    }
    if let Some(muted) = channel.muted {
        chat.muted_until = if muted { -1 } else { 0 };
    }
    if new || chat != before {
        db.put_chat(&chat)?;
    }
    let mut updates = rooms::keep(db, &id, true, place)?;
    // What the rules changed tells of the row already.
    if updates.is_empty() && (new || chat != before || was != place) {
        updates.extend(chat_update(db, &id)?);
    }
    Ok(updates)
}

/// The channels this account followed, now that `followed` are all of them:
/// one left on the phone is in no list here either, nor is one its
/// owner deleted, which WhatsApp may go on naming.
pub(crate) fn keep_followed(
    db: &Db<'_>,
    followed: &[NewsletterMetadata],
) -> rusqlite::Result<Vec<Update>> {
    let mut updates = Vec::new();
    let mut listed = Vec::new();
    for channel in followed.iter().filter(|channel| !deleted(&channel.state)) {
        let place = match place_of(channel.role.as_ref()) {
            // It is in the list of those followed.
            Place::Out => Place::Member,
            place => place,
        };
        updates.extend(keep(db, channel, place)?);
        listed.push(ids::bare(&channel.jid).to_string());
    }
    for chat in db.chats()? {
        if chat.kind == ChatKind::Channel && !listed.contains(&chat.id) {
            // One looked into the last time goes for good.
            db.delete_chat(&chat.id)?;
            updates.push(Update::ChatRemoved { chat_id: chat.id });
        }
    }
    Ok(updates)
}

/// The words of a post that was changed: it comes as it is now, or wrapped
/// as an edit is in other chats.
fn words_of(message: &wa::Message) -> String {
    match content::classify(message) {
        content::Content::Edit { message, .. } => content::text_of(message),
        _ => content::text_of(message),
    }
}

/// Keeps a post as the server has it: new here, changed, or taken down, and
/// its counts. Answers what the page hears of it.
fn keep_post(
    db: &Db<'_>,
    chat: &str,
    post: &NewsletterMessage,
) -> rusqlite::Result<(bool, Vec<Update>)> {
    let number = post.server_id.to_string();
    let sent_as = post.message_id.as_ref().map(|id| id.as_str());
    // One sent from here is known by the id it was sent under.
    let id = match sent_as {
        Some(sent_as) if db.message(chat, sent_as)?.is_some() => sent_as.to_owned(),
        _ => number.clone(),
    };
    let mut updates = Vec::new();
    let known = db.message(chat, &id)?;
    if post.edit == EditAttribute::AdminRevoke {
        updates.extend(taken_down(db, chat, known)?);
        return Ok((false, updates));
    }
    let Some(message) = &post.message else {
        return Ok((false, updates));
    };
    let mut new = false;
    if let Some(row) = &known {
        db.set_server_id(chat, &id, i64::try_from(post.server_id).unwrap_or(i64::MAX))?;
        if post.edit == EditAttribute::AdminEdit {
            updates.extend(changed(db, row, message)?);
        }
    } else {
        let incoming = live::Incoming {
            id: &id,
            sender: "",
            from_me: post.is_sender,
            ts: i64::try_from(post.original_timestamp.unwrap_or(post.timestamp)).unwrap_or(0),
            receipt: Receipt::None,
            server_id: i64::try_from(post.server_id).ok(),
        };
        let stored = live::apply_content(db, chat, ChatKind::Channel, &incoming, message)?;
        new = matches!(stored, live::Effect::Inserted(_));
    }
    if let Some(sent_as) = sent_as.filter(|sent_as| *sent_as != id) {
        db.set_sent_as(chat, &id, sent_as)?;
    }
    let mut counts: Vec<(String, u64)> = post
        .reactions
        .iter()
        .map(|one| (format!("{REACTION}{}", one.code), one.count))
        .chain(
            post.votes
                .iter()
                .map(|one| (vote_key(&one.option_hash), one.count)),
        )
        .collect();
    counts.extend(post.views_count.map(|seen| (SEEN.to_owned(), seen)));
    let told = count(db, chat, &id, &counts, true)?;
    if !new {
        updates.extend(told);
    }
    Ok((new, updates))
}

fn vote_key(hash: &[u8]) -> String {
    format!("{VOTE}{}", polls::hex(hash))
}

/// Keeps a post's new words, if they are new.
fn changed(
    db: &Db<'_>,
    row: &crate::store::MessageRow,
    message: &wa::Message,
) -> rusqlite::Result<Option<Update>> {
    let text = words_of(message);
    let was = match &row.edited_text {
        Some(text) => text.clone(),
        None => content::text_of(&codec::message_decode(&row.body).unwrap_or_default()),
    };
    if text == was || text.is_empty() {
        return Ok(None);
    }
    db.edit_message(&row.chat, &row.id, &text)?;
    let (text, entities) = mentions::shown(db, &text, None)?;
    Ok(Some(Update::Edited {
        chat_id: row.chat.clone(),
        message_id: row.id.clone(),
        text,
        entities,
    }))
}

/// Why a channel WhatsApp still names has nothing to open: a deleted one
/// keeps its name and its link.
fn why_closed(state: &NewsletterState) -> Option<&'static str> {
    match state {
        NewsletterState::Suspended => Some("WhatsApp has suspended this channel."),
        state if deleted(state) => Some("This channel was deleted."),
        _ => None,
    }
}

fn deleted(state: &NewsletterState) -> bool {
    matches!(state, NewsletterState::Other(state) if state.eq_ignore_ascii_case("deleted"))
}

/// A post was taken down: one's own goes, another's stays marked deleted.
fn taken_down(
    db: &Db<'_>,
    chat: &str,
    known: Option<crate::store::MessageRow>,
) -> rusqlite::Result<Option<Update>> {
    let Some(row) = known.filter(|row| !row.deleted) else {
        return Ok(None);
    };
    let kept = !row.from_me;
    let message_ids = if kept {
        db.mark_deleted(chat, &[row.id])?
    } else {
        db.remove_messages(chat, &[row.id])?
    };
    Ok(Some(Update::Deleted {
        chat_id: chat.to_owned(),
        message_ids,
        kept,
    }))
}

/// Keeps a post's counts as the server tells them. `whole`: with how many
/// saw it, which the live counts leave out.
fn count(
    db: &Db<'_>,
    chat: &str,
    id: &str,
    counts: &[(String, u64)],
    whole: bool,
) -> rusqlite::Result<Vec<Update>> {
    let before = db.tallies(chat, id)?;
    let mut now: Vec<(String, u64)> = counts.to_vec();
    if !whole {
        now.extend(before.iter().filter(|(what, _)| what == SEEN).cloned());
    }
    now.sort();
    if now == before {
        return Ok(Vec::new());
    }
    db.set_tallies(chat, id, &now)?;
    told(db, chat, id)
}

/// What the page hears of a post whose counts are others now.
fn told(db: &Db<'_>, chat: &str, id: &str) -> rusqlite::Result<Vec<Update>> {
    let Some(row) = db.message(chat, id)? else {
        return Ok(Vec::new());
    };
    let shown = view::message(db, &row, ChatKind::Channel)?;
    let mut updates = vec![Update::Reactions {
        chat_id: chat.to_owned(),
        message_id: id.to_owned(),
        reactions: shown.reactions,
    }];
    updates.extend(shown.poll.map(|poll| Update::Poll {
        chat_id: chat.to_owned(),
        message_id: id.to_owned(),
        poll: Box::new(poll),
    }));
    updates.extend(shown.views.map(|views| Update::Views {
        chat_id: chat.to_owned(),
        message_id: id.to_owned(),
        views,
    }));
    Ok(updates)
}

/// The reactions under a post: the server's counts, and which is one's own.
pub(crate) fn reactions(
    db: &Db<'_>,
    chat: &str,
    id: &str,
) -> rusqlite::Result<Vec<crate::model::Reaction>> {
    let mine = own_reaction(db, chat, id)?;
    let mut counted: Vec<crate::model::Reaction> = db
        .tallies(chat, id)?
        .into_iter()
        .filter_map(|(what, count)| {
            let emoji = what.strip_prefix(REACTION)?.to_owned();
            Some(crate::model::Reaction {
                chosen: mine.as_ref() == Some(&emoji),
                emoji,
                count: u32::try_from(count).unwrap_or(u32::MAX),
            })
        })
        .filter(|reaction| reaction.count > 0)
        .collect();
    if let Some(emoji) = mine.filter(|_| !counted.iter().any(|reaction| reaction.chosen)) {
        counted.push(crate::model::Reaction {
            emoji,
            count: 1,
            chosen: true,
        });
    }
    counted.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.emoji.cmp(&b.emoji)));
    Ok(counted)
}

fn own_reaction(db: &Db<'_>, chat: &str, id: &str) -> rusqlite::Result<Option<String>> {
    let all = db.reactions(chat, id)?;
    Ok(all
        .into_iter()
        .find(|(who, _)| who == ME)
        .map(|(_, emoji)| emoji))
}

/// How many saw a post; the server tells its admins.
pub(crate) fn views(db: &Db<'_>, chat: &str, id: &str) -> rusqlite::Result<Option<u32>> {
    let tallies = db.tallies(chat, id)?;
    Ok(tallies
        .into_iter()
        .find(|(what, _)| what == SEEN)
        .map(|(_, count)| u32::try_from(count).unwrap_or(u32::MAX)))
}

/// How many chose each answer of a channel's poll, by the answer's hash.
pub(crate) fn votes(
    db: &Db<'_>,
    chat: &str,
    id: &str,
) -> rusqlite::Result<std::collections::HashMap<String, u64>> {
    let tallies = db.tallies(chat, id)?;
    Ok(tallies
        .into_iter()
        .filter_map(|(what, count)| Some((what.strip_prefix(VOTE)?.to_owned(), count)))
        .collect())
}

/// This account took back `old` and chose `new` of what is counted together:
/// the counts follow at once, until the server's come.
fn move_own(
    db: &Db<'_>,
    chat: &str,
    id: &str,
    old: &[String],
    new: &[String],
) -> rusqlite::Result<()> {
    let mut counts = db.tallies(chat, id)?;
    for what in old.iter().filter(|what| !new.contains(what)) {
        if let Some((_, count)) = counts.iter_mut().find(|(known, _)| known == what) {
            *count = count.saturating_sub(1);
        }
    }
    for what in new.iter().filter(|what| !old.contains(what)) {
        match counts.iter_mut().find(|(known, _)| known == what) {
            Some((_, count)) => *count += 1,
            None => counts.push((what.clone(), 1)),
        }
    }
    counts.retain(|(_, count)| *count > 0);
    counts.sort();
    db.set_tallies(chat, id, &counts)
}

/// The counts of posts changed, while the channel is open.
pub(crate) fn on_counts(inner: &Inner, update: &NewsletterLiveUpdate) -> Result<(), Error> {
    let chat = ids::bare(&update.newsletter_jid).to_string();
    let updates = inner
        .store
        .write(|db| {
            let mut updates = Vec::new();
            for post in &update.messages {
                let number = i64::try_from(post.server_id).unwrap_or(i64::MAX);
                let Some(id) = db.numbered(&chat, number)? else {
                    continue;
                };
                let counts: Vec<(String, u64)> = post
                    .reactions
                    .iter()
                    .map(|one| (format!("{REACTION}{}", one.code), one.count))
                    .chain(
                        post.votes
                            .iter()
                            .map(|one| (vote_key(&one.option_hash), one.count)),
                    )
                    .collect();
                updates.extend(count(db, &chat, &id, &counts, false)?);
            }
            Ok(updates)
        })
        .map_err(store_error)?;
    for update in updates {
        inner.emit(update);
    }
    Ok(())
}

/// A post that came as it was sent, by either id: `None` for a new one. A
/// change to one here is kept, and what the page hears of it answered.
pub(crate) fn again(
    db: &Db<'_>,
    chat: &str,
    number: Option<i64>,
    sent_as: &str,
    edit: &EditAttribute,
    message: &wa::Message,
) -> rusqlite::Result<Option<Vec<Update>>> {
    let row = match db.message(chat, sent_as)? {
        Some(row) => Some(row),
        None => {
            let known = match number {
                Some(number) => db.numbered(chat, number)?,
                None => None,
            };
            let known = match known {
                Some(known) => Some(known),
                None => db.sent_under(chat, sent_as)?,
            };
            match known {
                Some(id) => db.message(chat, &id)?,
                None => None,
            }
        }
    };
    let Some(row) = row else {
        // A change to a post that is not here is no new post.
        let change = matches!(edit, EditAttribute::AdminEdit | EditAttribute::AdminRevoke);
        return Ok(change.then(Vec::new));
    };
    if let Some(number) = number {
        db.set_server_id(chat, &row.id, number)?;
    }
    let told = match edit {
        EditAttribute::AdminRevoke => taken_down(db, chat, Some(row))?,
        EditAttribute::AdminEdit => changed(db, &row, message)?,
        _ => None,
    };
    let row = chat_update(db, chat)?.filter(|_| told.is_some());
    Ok(Some(told.into_iter().chain(row).collect()))
}

/// Whether a channel takes this from here: words and polls. A file for a
/// channel goes to WhatsApp's servers unencrypted, by a way of its own.
pub(crate) fn may_post(message: &wa::Message) -> Result<(), Error> {
    let words = content::media_of(message).is_none() && !content::text_of(message).is_empty();
    if words || polls::creation(message).is_some() {
        Ok(())
    } else {
        Err(only_words())
    }
}

pub(crate) fn only_words() -> Error {
    Error::Unsupported("Only words and polls can be posted in a WhatsApp channel from here".into())
}

/// What an admin may post, as the page asks it.
pub(crate) fn admin_rule() -> WriteRule {
    let refused: Vec<MemberRight> = MemberRight::SENDING
        .into_iter()
        .filter(|right| !matches!(right, MemberRight::Text | MemberRight::Polls))
        .collect();
    WriteRule::of(&refused, &[])
}

/// The channels in the answer to a search.
fn found_in(answer: &Value) -> Vec<(String, String)> {
    let found = answer["xwa2_newsletters_directory_search"]["result"].as_array();
    found
        .into_iter()
        .flatten()
        .filter_map(|one| {
            let id = one["id"].as_str().filter(|id| is(id))?;
            let name = one["thread_metadata"]["name"]["text"].as_str()?;
            (!name.trim().is_empty()).then(|| (id.to_owned(), name.to_owned()))
        })
        .collect()
}

impl WhatsApp {
    fn channel_jid(chat_id: &str) -> Result<Jid, Error> {
        ids::parse(chat_id)
            .filter(|_| is(chat_id))
            .ok_or_else(|| Error::NoChat(chat_id.to_owned()))
    }

    fn keep_channel(&self, channel: &NewsletterMetadata, place: Place) -> Result<String, Error> {
        let updates = self.inner.store.write(|db| keep(db, channel, place));
        for update in updates.map_err(store_error)? {
            self.inner.emit(update);
        }
        Ok(ids::bare(&channel.jid).to_string())
    }

    /// What this account is in a channel; one not known yet is asked about
    /// and kept, in no list.
    pub(crate) async fn look_into(&self, chat_id: &str) -> Result<Place, Error> {
        let (known, place) = self
            .inner
            .store
            .read(|db| Ok((db.chat(chat_id)?.is_some(), db.room(chat_id)?.1)))
            .map_err(store_error)?;
        if known && place != Place::Unknown {
            return Ok(place);
        }
        let client = self.ready_client().await?;
        let jid = Self::channel_jid(chat_id)?;
        let channel = client.newsletter().get_metadata(&jid).await;
        let channel = channel.map_err(wa_error)?;
        let place = place_of(channel.role.as_ref());
        self.keep_channel(&channel, place)?;
        Ok(place)
    }

    /// Reads a channel's newest posts, back to what is here already, or to
    /// the post `until`. Whether that one is here now.
    async fn read_posts(&self, chat_id: &str, until: Option<u64>) -> Result<bool, Error> {
        let client = self.ready_client().await?;
        let jid = Self::channel_jid(chat_id)?;
        let newest = self.inner.store.read(|db| db.newest_number(chat_id));
        let newest = newest
            .map_err(store_error)?
            .and_then(|number| u64::try_from(number).ok());
        let mut before = None;
        let mut whole = false;
        for _ in 0..PAGES {
            let posts = client.newsletter().get_messages(&jid, PAGE, before).await;
            let posts = posts.map_err(wa_error)?;
            let Some(oldest) = posts.iter().map(|post| post.server_id).min() else {
                whole = true;
                break;
            };
            let updates = self
                .inner
                .store
                .write(|db| {
                    let mut updates = Vec::new();
                    // The oldest first, as they were posted.
                    let mut posts: Vec<&NewsletterMessage> = posts.iter().collect();
                    posts.sort_by_key(|post| post.server_id);
                    for post in posts {
                        let (new, told) = keep_post(db, chat_id, post)?;
                        updates.extend(told);
                        let missed = newest.is_some_and(|newest| post.server_id > newest);
                        if new && missed {
                            let id = post.server_id.to_string();
                            if let Some(row) = db.message(chat_id, &id)? {
                                updates.push(Update::Message {
                                    message: Box::new(view::message(db, &row, ChatKind::Channel)?),
                                });
                            }
                        }
                    }
                    updates.extend(chat_update(db, chat_id)?.filter(|_| before.is_none()));
                    Ok(updates)
                })
                .map_err(store_error)?;
            for update in updates {
                self.inner.emit(update);
            }
            let enough = match (until, newest) {
                (Some(until), _) => oldest <= until,
                (None, Some(newest)) => oldest <= newest,
                (None, None) => true,
            };
            before = Some(oldest);
            if enough {
                whole = true;
                break;
            }
        }
        let missed = |oldest: &u64| !whole && newest.is_some_and(|newest| newest < *oldest);
        if let Some(oldest) = before.filter(missed) {
            self.drop_below(chat_id, oldest)?;
        }
        let Some(until) = until else {
            return Ok(true);
        };
        let here = self
            .inner
            .store
            .read(|db| db.numbered(chat_id, i64::try_from(until).unwrap_or(i64::MAX)));
        Ok(here.map_err(store_error)?.is_some())
    }

    /// Too many posts were missed to get back to those here: the older ones
    /// go, for no post to be missing in between. Reading on brings them back.
    fn drop_below(&self, chat_id: &str, oldest: u64) -> Result<(), Error> {
        let oldest = i64::try_from(oldest).unwrap_or(i64::MAX);
        let gone = self.inner.store.write(|db| {
            let ids = db.numbered_below(chat_id, oldest)?;
            db.remove_messages(chat_id, &ids)
        });
        let message_ids = gone.map_err(store_error)?;
        if !message_ids.is_empty() {
            self.inner.emit(Update::Deleted {
                chat_id: chat_id.to_owned(),
                message_ids,
                kept: false,
            });
        }
        Ok(())
    }

    /// This account's own reactions and votes, wherever it made them.
    async fn read_own(&self, chat_id: &str) -> Result<(), Error> {
        let client = self.ready_client().await?;
        let jid = Self::channel_jid(chat_id)?;
        let mine = client.newsletter().get_my_addons(&jid, PAGE).await;
        let mine = mine.map_err(wa_error)?;
        let seconds = |time: u64| i64::try_from(time).unwrap_or(0);
        let updates = self
            .inner
            .store
            .write(|db| {
                let mut updates = Vec::new();
                for one in &mine {
                    let number = i64::try_from(one.server_id).unwrap_or(i64::MAX);
                    let Some(id) = db.numbered(chat_id, number)? else {
                        continue;
                    };
                    if let Some(reaction) = &one.reaction {
                        let at = seconds(reaction.timestamp);
                        db.set_reaction(chat_id, &id, ME, &reaction.code, at)?;
                    }
                    if let Some(vote) = &one.poll_vote {
                        let chosen: Vec<String> = vote
                            .option_hashes
                            .iter()
                            .map(|hash| polls::hex(hash))
                            .collect();
                        let at = seconds(vote.timestamp).saturating_mul(1000);
                        db.set_vote(chat_id, &id, ME, &chosen, at)?;
                    }
                    updates.extend(told(db, chat_id, &id)?);
                }
                Ok(updates)
            })
            .map_err(store_error)?;
        for update in updates {
            self.inner.emit(update);
        }
        Ok(())
    }

    /// Asks which reactions a channel takes; the library's own question
    /// about a channel leaves that out of its answer.
    async fn learn_reactions(&self, chat_id: &str) -> Result<(), Error> {
        let client = self.ready_client().await?;
        let mut input = facts::Input::default();
        input.key = Some(Self::channel_jid(chat_id)?.to_string());
        input.r#type = Some("JID".to_owned());
        input.view_role = Some("GUEST".to_owned());
        let mut asked = facts::Variables::default();
        asked.input = Some(input);
        asked.fetch_viewer_metadata = Some(true);
        asked.fetch_full_image = Some(true);
        asked.fetch_creation_time = Some(true);
        asked.fetch_pinned_messages = Some(false);
        asked.fetch_status_metadata = Some(false);
        asked.fetch_wamo_sub = Some(false);
        let operation = whatsapp_rust::mex_operation!(facts);
        let answer = client.mex().execute(operation.request(asked)).await;
        let answer = answer.map_err(wa_error)?.data.unwrap_or_default();
        let takes = takes_in(&answer).unwrap_or_default();
        self.inner.channel_takes.set(chat_id, takes);
        Ok(())
    }

    /// The page opened a channel: its newest posts are read, waited for
    /// when none is here, and its counts told while it stays open.
    pub(crate) async fn open_channel(&self, chat_id: &str) {
        let Some(at) = self.inner.open_channel.begin(chat_id) else {
            return;
        };
        let any = self.inner.store.read(|db| db.last_message(chat_id));
        let any = any.is_ok_and(|row| row.is_some());
        let (read, first) = tokio::sync::oneshot::channel();
        let (whatsapp, chat_id) = (self.clone(), chat_id.to_owned());
        tokio::spawn(async move {
            let posts = async {
                whatsapp.look_into(&chat_id).await?;
                whatsapp.read_posts(&chat_id, None).await
            };
            let posts = posts.await;
            // Nobody waits any more when there were posts here.
            let _ = read.send(());
            if let Err(error) = posts {
                log::warn!("whatsapp: a channel was not read: {error}");
                whatsapp.inner.open_channel.failed(&chat_id, at);
                return;
            }
            if let Err(error) = whatsapp.read_own(&chat_id).await {
                log::info!("whatsapp: one's own reactions in a channel: {error}");
            }
            if let Err(error) = whatsapp.learn_reactions(&chat_id).await {
                log::info!("whatsapp: which reactions a channel takes: {error}");
            }
            whatsapp.watch_channel(&chat_id, at).await;
        });
        if !any {
            let _ = tokio::time::timeout(FIRST_WAIT, first).await;
        }
    }

    /// Has the counts told for as long as the channel is the open one.
    async fn watch_channel(&self, chat_id: &str, at: Instant) {
        let Ok(jid) = Self::channel_jid(chat_id) else {
            return;
        };
        for _ in 0..WATCHES {
            let Ok(client) = self.inner.client() else {
                return;
            };
            if !self.inner.open_channel.is(chat_id, at) || !client.is_logged_in() {
                return;
            }
            let seconds = match client.newsletter().subscribe_live_updates(&jid).await {
                Ok(seconds) => seconds.clamp(30, 600),
                Err(error) => {
                    log::info!("whatsapp: a channel's counts: {error}");
                    return;
                }
            };
            drop(client);
            // What was counted before the server began to tell.
            if let Err(error) = self.read_posts(chat_id, None).await {
                log::info!("whatsapp: a channel's newest posts: {error}");
            }
            tokio::time::sleep(Duration::from_secs(seconds)).await;
        }
    }

    /// After a post of one's own: its number, which only the channel's
    /// history tells.
    pub(crate) fn learn_number(&self, chat_id: &str) {
        let (whatsapp, chat_id) = (self.clone(), chat_id.to_owned());
        tokio::spawn(async move {
            if let Err(error) = whatsapp.read_posts(&chat_id, None).await {
                log::info!("whatsapp: a post's number was not learnt: {error}");
            }
        });
    }

    /// Older posts than those here. False when there is none.
    pub(crate) async fn older_posts(
        &self,
        client: &Client,
        chat: &ChatRow,
        jid: Jid,
    ) -> Result<(u32, bool), Error> {
        let oldest = self.inner.store.read(|db| db.oldest_number(&chat.id));
        let before = oldest
            .map_err(store_error)?
            .and_then(|number| u64::try_from(number).ok());
        let posts = client
            .newsletter()
            .get_messages(jid, PAGE, before)
            .await
            .map_err(wa_error)?;
        self.inner
            .store
            .write(|db| {
                let mut stored = 0;
                for post in &posts {
                    if keep_post(db, &chat.id, post)?.0 {
                        stored += 1;
                    }
                }
                if posts.is_empty() {
                    let mut chat = chat.clone();
                    chat.history_complete = true;
                    db.put_chat(&chat)?;
                }
                Ok((stored, !posts.is_empty()))
            })
            .map_err(store_error)
    }

    pub(crate) async fn follow(&self, chat_id: &str) -> Result<crate::Chat, Error> {
        let client = self.ready_client().await?;
        let jid = Self::channel_jid(chat_id)?;
        let joined = client.newsletter().join(&jid).await;
        let joined = joined.map_err(wa_error)?;
        let place = match place_of(joined.role.as_ref()) {
            Place::Out => Place::Member,
            place => place,
        };
        let id = self.keep_channel(&joined, place)?;
        // Joining tells no name: one not looked into before is asked about.
        if self.chat(&id)?.title.is_empty() {
            match client.newsletter().get_metadata(&jid).await {
                Ok(channel) => drop(self.keep_channel(&channel, place)?),
                Err(error) => log::warn!("whatsapp: a joined channel's name: {error}"),
            }
        }
        self.chat(&id)
    }

    pub(crate) async fn unfollow(&self, chat_id: &str) -> Result<(), Error> {
        let client = self.ready_client().await?;
        let jid = Self::channel_jid(chat_id)?;
        if self.look_into(chat_id).await? == Place::Admin {
            let channel = client.newsletter().get_metadata(&jid).await;
            if channel.is_ok_and(|channel| channel.role == Some(NewsletterRole::Owner)) {
                return Err(Error::Unsupported(
                    "This channel is yours. Delete it on your phone.".into(),
                ));
            }
        }
        client.newsletter().leave(&jid).await.map_err(wa_error)?;
        self.forget_chat(chat_id)
    }

    /// Takes down a channel of this account's own, for everyone.
    pub(crate) async fn delete_channel(&self, chat_id: &str) -> Result<(), Error> {
        let client = self.ready_client().await?;
        let jid = Self::channel_jid(chat_id)?;
        client.newsletter().delete(&jid).await.map_err(wa_error)?;
        self.forget_chat(chat_id)
    }

    pub(crate) async fn make_channel(
        &self,
        title: &str,
        description: &str,
    ) -> Result<crate::Chat, Error> {
        let title = title.trim();
        if title.is_empty() {
            return Err(Error::Unsupported("A channel needs a name".into()));
        }
        let about = Some(description.trim()).filter(|about| !about.is_empty());
        let client = self.ready_client().await?;
        let made = client.newsletter().create(title, about).await;
        let made = made.map_err(wa_error)?;
        let id = self.keep_channel(&made, Place::Admin)?;
        // On top of the list, as a chat just begun.
        self.change_chat(&id, |row| row.last_ts = row.last_ts.max(view::now()))?;
        self.chat(&id)
    }

    pub(crate) async fn change_channel(
        &self,
        chat_id: &str,
        name: Option<&str>,
        about: Option<&str>,
    ) -> Result<(), Error> {
        let name = name.map(str::trim);
        if name == Some("") {
            return Err(Error::Unsupported("A channel needs a name".into()));
        }
        let client = self.ready_client().await?;
        let jid = Self::channel_jid(chat_id)?;
        client
            .newsletter()
            .update(&jid, name, about)
            .await
            .map_err(wa_error)?;
        match name {
            Some(name) => self.change_chat(chat_id, |row| name.clone_into(&mut row.title)),
            None => Ok(()),
        }
    }

    /// Mutes a channel, or not: a setting of the channel's, no time in it.
    pub(crate) async fn mute_channel(&self, chat_id: &str, muted: bool) -> Result<(), Error> {
        let client = self.ready_client().await?;
        let jid = Self::channel_jid(chat_id)?;
        client
            .newsletter()
            .set_admin_mute(&jid, muted)
            .await
            .map_err(wa_error)?;
        self.change_chat(chat_id, |row| row.muted_until = if muted { -1 } else { 0 })
    }

    pub(crate) async fn channel_facts(&self, chat_id: &str) -> Result<NewsletterMetadata, Error> {
        let client = self.ready_client().await?;
        let jid = Self::channel_jid(chat_id)?;
        client
            .newsletter()
            .get_metadata(&jid)
            .await
            .map_err(wa_error)
    }

    /// A post's number, by which it is reacted to and voted in.
    fn number_of(&self, chat_id: &str, message_id: &str) -> Result<u64, Error> {
        let row = self.message_row(chat_id, message_id)?;
        row.server_id
            .and_then(|number| u64::try_from(number).ok())
            .ok_or_else(|| {
                Error::Unsupported("WhatsApp has not taken this post yet; try again".into())
            })
    }

    /// The id a post was sent under, by which it is changed.
    pub(crate) fn sent_as(&self, chat_id: &str, message_id: &str) -> Result<String, Error> {
        let row = self.message_row(chat_id, message_id)?;
        let known = self.inner.store.read(|db| db.sent_as(chat_id, message_id));
        match known.map_err(store_error)? {
            Some(sent_as) => Ok(sent_as),
            // Stored by its number, and the id it was sent under not told.
            None if row
                .server_id
                .is_some_and(|number| number.to_string() == row.id) =>
            {
                Err(Error::Unsupported(
                    "This post cannot be changed here".into(),
                ))
            }
            None => Ok(row.id),
        }
    }

    /// Reacts to a post. The reaction is shown as given only once the
    /// server took it: nobody else sees one it did not.
    pub(crate) async fn react_to_post(
        &self,
        chat_id: &str,
        message_id: &str,
        emoji: &str,
    ) -> Result<(), Error> {
        if let Some(refusal) = self.inner.channel_takes.of(chat_id).refusal(emoji) {
            return Err(refusal);
        }
        let client = self.ready_client().await?;
        let jid = Self::channel_jid(chat_id)?;
        let number = self.number_of(chat_id, message_id)?;
        let sent = client
            .newsletter()
            .send_reaction_raw(&jid, number, emoji)
            .await
            .map_err(wa_error)?;
        match self.inner.acks.wait(sent.as_str(), crate::ACK_WAIT).await {
            Some(ack) => {
                if let Some(code) = ack.refused {
                    // The channel's rule may have changed since it was read.
                    if let Err(error) = self.learn_reactions(chat_id).await {
                        log::info!("whatsapp: which reactions a channel takes: {error}");
                    }
                    let refusal = self.inner.channel_takes.of(chat_id).refusal(emoji);
                    return Err(refusal.unwrap_or_else(|| {
                        wa_error(format!(
                            "The channel did not take the reaction (error {code})"
                        ))
                    }));
                }
            }
            // No answer: the server's list of one's own reactions tells. One
            // taken back is in no list, so that is believed.
            None if !emoji.is_empty() => {
                self.read_own(chat_id).await?;
                let own = self
                    .inner
                    .store
                    .read(|db| own_reaction(db, chat_id, message_id))
                    .map_err(store_error)?;
                if own.as_deref() != Some(emoji) {
                    return Err(wa_error("WhatsApp did not confirm the reaction"));
                }
                return Ok(());
            }
            None => {}
        }
        let reactions = self
            .inner
            .store
            .write(|db| {
                let key = |emoji: String| format!("{REACTION}{emoji}");
                let old: Vec<String> = own_reaction(db, chat_id, message_id)?
                    .into_iter()
                    .map(key)
                    .collect();
                let new: Vec<String> = Some(emoji.to_owned())
                    .filter(|emoji| !emoji.is_empty())
                    .into_iter()
                    .map(key)
                    .collect();
                move_own(db, chat_id, message_id, &old, &new)?;
                db.set_reaction(chat_id, message_id, ME, emoji, view::now())?;
                reactions(db, chat_id, message_id)
            })
            .map_err(store_error)?;
        self.inner.emit(Update::Reactions {
            chat_id: chat_id.to_owned(),
            message_id: message_id.to_owned(),
            reactions,
        });
        Ok(())
    }

    /// Votes in a channel's poll for the options with these hashes.
    pub(crate) async fn vote_in_post(
        &self,
        chat_id: &str,
        message_id: &str,
        chosen: &[[u8; 32]],
    ) -> Result<(), Error> {
        let client = self.ready_client().await?;
        let jid = Self::channel_jid(chat_id)?;
        let number = self.number_of(chat_id, message_id)?;
        let sent = client
            .newsletter()
            .send_poll_vote_raw(&jid, number, chosen)
            .await
            .map_err(wa_error)?;
        let ack = self.inner.acks.wait(sent.as_str(), crate::ACK_WAIT).await;
        if let Some(code) = ack.and_then(|ack| ack.refused) {
            return Err(wa_error(format!(
                "The channel did not take the vote (error {code})"
            )));
        }
        let updates = self
            .inner
            .store
            .write(|db| {
                let hashes: Vec<String> = chosen.iter().map(|hash| polls::hex(hash)).collect();
                let old: Vec<String> = db
                    .votes(chat_id, message_id)?
                    .into_iter()
                    .filter(|(who, _)| who == ME)
                    .flat_map(|(_, chosen)| chosen)
                    .map(|hash| format!("{VOTE}{hash}"))
                    .collect();
                let new: Vec<String> = hashes.iter().map(|hash| format!("{VOTE}{hash}")).collect();
                move_own(db, chat_id, message_id, &old, &new)?;
                let at = view::now().saturating_mul(1000);
                db.set_vote(chat_id, message_id, ME, &hashes, at)?;
                told(db, chat_id, message_id)
            })
            .map_err(store_error)?;
        for update in updates {
            self.inner.emit(update);
        }
        Ok(())
    }

    pub(crate) async fn edit_post(
        &self,
        chat_id: &str,
        message_id: &str,
        text: &str,
        edited: wa::Message,
    ) -> Result<Message, Error> {
        let client = self.ready_client().await?;
        let jid = Self::channel_jid(chat_id)?;
        let sent_as = self.sent_as(chat_id, message_id)?;
        client
            .newsletter()
            .edit_message_raw(&jid, sent_as, edited)
            .await
            .map_err(wa_error)?;
        let row = self.message_row(chat_id, message_id)?;
        let message = self
            .inner
            .store
            .write(|db| {
                db.edit_message(chat_id, message_id, text)?;
                let row = db.message(chat_id, message_id)?.unwrap_or(row);
                view::message(db, &row, ChatKind::Channel)
            })
            .map_err(store_error)?;
        self.inner.emit(Update::Edited {
            chat_id: chat_id.to_owned(),
            message_id: message_id.to_owned(),
            text: message.text.clone(),
            entities: message.entities.clone(),
        });
        Ok(message)
    }

    pub(crate) async fn take_down_post(
        &self,
        chat_id: &str,
        message_id: &str,
    ) -> Result<(), Error> {
        let client = self.ready_client().await?;
        let jid = Self::channel_jid(chat_id)?;
        let sent_as = self.sent_as(chat_id, message_id)?;
        client
            .newsletter()
            .revoke_message_raw(&jid, sent_as)
            .await
            .map_err(wa_error)
    }

    /// WhatsApp's channels with these words in their name.
    async fn find_channels(&self, words: &str) -> Result<Vec<crate::Chat>, Error> {
        let client = self.ready_client().await?;
        let mut input = directory::Input::default();
        input.search_text = Some(words.to_owned());
        input.limit = Some(FOUND);
        let mut asked = directory::Variables::default();
        asked.input = Some(input);
        asked.fetch_status_metadata = Some(false);
        let operation = whatsapp_rust::mex_operation!(directory);
        let answer = client.mex().execute(operation.request(asked)).await;
        let found = found_in(&answer.map_err(wa_error)?.data.unwrap_or_default());
        self.inner
            .store
            .read(|db| {
                let mut chats = Vec::new();
                for (id, name) in found {
                    // One followed is among the account's own.
                    match db.chat(&id)? {
                        Some(known) if !is_hidden(db, &known)? => {}
                        _ => {
                            let mut row = ChatRow::new(&id, ChatKind::Channel);
                            row.title = name;
                            chats.push(view::chat(db, &row)?);
                        }
                    }
                }
                Ok(chats)
            })
            .map_err(store_error)
    }
}

impl Accounts {
    /// Channels anyone may follow, for the chat search.
    pub(crate) async fn found_channels(&self, id: &str, words: &str) -> Vec<FoundChat> {
        let words = words.trim();
        if words.chars().count() < SEARCH_FROM || words.starts_with(['@', '+']) {
            return Vec::new();
        }
        let Ok(live) = self.live(id).await else {
            return Vec::new();
        };
        let found = tokio::time::timeout(SEARCH_WAIT, live.whatsapp.find_channels(words));
        match found.await {
            Ok(Ok(chats)) => chats
                .iter()
                .map(|chat| FoundChat {
                    row: preview(id, chat),
                    global: true,
                })
                .collect(),
            Ok(Err(error)) => {
                log::info!("whatsapp: no channels searched: {error}");
                Vec::new()
            }
            Err(_) => Vec::new(),
        }
    }

    /// Whether this account follows a channel.
    pub(crate) async fn in_channel(
        &self,
        live: &Arc<Live>,
        chat: &str,
    ) -> Result<Membership, String> {
        let place = live.whatsapp.look_into(chat).await;
        let place = place.map_err(|error| error.to_string())?;
        Ok(Membership {
            member: place != Place::Out,
            can_join: place == Place::Out,
            ..Membership::default()
        })
    }

    /// What a channel's link opens: the channel, or a post in it. `None`
    /// for another link.
    pub(crate) async fn open_channel_link(
        &self,
        id: &str,
        live: &Arc<Live>,
        url: &str,
    ) -> Result<Option<LinkTarget>, String> {
        let Some((code, post)) = link_of(url) else {
            return Ok(None);
        };
        let whatsapp = &live.whatsapp;
        let client = whatsapp.ready_client().await;
        let client = client.map_err(|error| error.to_string())?;
        let channel = match client.newsletter().get_metadata_by_invite(&code).await {
            Ok(channel) => channel,
            Err(NewsletterError::NotFound(_) | NewsletterError::InvalidRequest(_)) => {
                return Ok(Some(LinkTarget::Notice {
                    reason: "This link leads to no channel.".into(),
                }))
            }
            Err(error) => return Err(error.to_string()),
        };
        if let Some(reason) = why_closed(&channel.state) {
            return Ok(Some(LinkTarget::Notice {
                reason: reason.into(),
            }));
        }
        let place = place_of(channel.role.as_ref());
        let opened = async {
            let chat_id = whatsapp.keep_channel(&channel, place)?;
            let here = whatsapp.read_posts(&chat_id, post).await?;
            Ok::<_, Error>((whatsapp.chat(&chat_id)?, here))
        };
        let (chat, here) = opened.await.map_err(|error| error.to_string())?;
        let membership = self.in_channel(live, &chat.id).await?;
        let number = post.and_then(|post| i64::try_from(post).ok());
        let message = match number.filter(|_| here) {
            Some(number) => whatsapp
                .inner
                .store
                .read(|db| db.numbered(&chat.id, number))
                .map_err(|error| store_error(error).to_string())?,
            None => None,
        };
        let chat = preview(id, &chat);
        Ok(Some(match message {
            Some(message_id) => LinkTarget::Message {
                chat,
                membership,
                message_id,
            },
            None => LinkTarget::Chat { chat, membership },
        }))
    }

    /// Follows a channel. A group is joined by its invite link alone.
    pub async fn join_chat(&self, id: &str, chat_id: &str) -> Result<Joined, String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        if !is(chat) {
            return Err("A WhatsApp group is joined by its invite link".into());
        }
        let followed = live.whatsapp.follow(chat).await;
        Ok(Joined::Joined {
            chat: Box::new(preview(id, &followed.map_err(|error| error.to_string())?)),
        })
    }

    pub async fn create_channel(
        &self,
        id: &str,
        title: &str,
        description: &str,
    ) -> Result<core::ChatPreview, String> {
        let live = self.live(id).await?;
        let made = live.whatsapp.make_channel(title, description).await;
        Ok(preview(id, &made.map_err(|error| error.to_string())?))
    }

    /// The link anyone follows a channel by.
    pub(crate) async fn channel_link(
        &self,
        live: &Arc<Live>,
        chat: &str,
    ) -> Result<String, String> {
        let channel = live.whatsapp.channel_facts(chat).await;
        let code = channel.map_err(|error| error.to_string())?.invite_code;
        code.map(|code| format!("https://{SITE}{code}"))
            .ok_or_else(|| "WhatsApp gave no link to this channel".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;
    use serde_json::json;
    use whatsapp_rust::proto_helpers::MessageBuilderExt;
    use whatsapp_rust::{NewsletterMessageType, NewsletterReactionCount};

    const CHAT: &str = "120363000000000001@newsletter";

    fn post(number: u64, sent_as: &str, text: &str) -> NewsletterMessage {
        let mut post = NewsletterMessage::builder()
            .server_id(number)
            .timestamp(number)
            .message_type(NewsletterMessageType::Text)
            .edit(EditAttribute::Empty)
            .is_sender(true)
            .is_wamo_sub(false)
            .build();
        post.message_id = Some(whatsapp_rust::MessageId::new(sent_as).unwrap());
        post.message = Some(wa::Message::text(text));
        post
    }

    #[test]
    fn a_channel_takes_the_reactions_its_facts_name() {
        let facts = |value: &str| {
            json!({ "xwa2_newsletter": { "thread_metadata": { "settings": {
                "reaction_codes": { "value": value }
            } } } })
        };
        for (value, takes) in [
            ("ALL", Some(Takes::Any)),
            ("blocklist", Some(Takes::Any)),
            ("BASIC", Some(Takes::Usual)),
            ("none", Some(Takes::Nothing)),
            ("something new", None),
        ] {
            assert_eq!(takes_in(&facts(value)), takes, "{value}");
        }
        assert_eq!(takes_in(&json!({})), None);

        assert!(Takes::Any.allows("🦔"));
        assert!(Takes::Usual.allows("❤") && Takes::Usual.allows("❤️"));
        assert!(!Takes::Usual.allows("🦔"));
        assert!(!Takes::Nothing.allows("👍"));
        // Taking one's own back is never refused.
        assert!(Takes::Nothing.refusal("").is_none());
        assert!(Takes::Usual.refusal("🦔").is_some());

        let rules = Rules::default();
        assert_eq!(rules.of(CHAT), Takes::Any);
        rules.set(CHAT, Takes::Nothing);
        assert_eq!(rules.of(CHAT), Takes::Nothing);
    }

    #[test]
    fn a_channels_link_names_it_and_a_post() {
        let code = "0029VaAbCdEfGhIjKlMnOp";
        for (url, post) in [
            (format!("https://whatsapp.com/channel/{code}"), None),
            (
                format!("https://www.whatsapp.com/channel/{code}/123?x=1"),
                Some(123),
            ),
            (format!("whatsapp.com/channel/{code}/"), None),
        ] {
            assert_eq!(link_of(&url), Some((code.to_owned(), post)), "{url}");
        }
        for url in [
            "https://whatsapp.com/channel/",
            "https://whatsapp.com/about/AbCdEfGhIjKl",
            "https://example.com/whatsapp.com/channel/AbCdEfGhIjKl",
            "whatsapp://channel/AbCdEfGhIjKl",
        ] {
            assert_eq!(link_of(url), None, "{url}");
        }
    }

    #[test]
    fn a_post_sent_from_here_is_one_with_the_servers() {
        Store::memory()
            .write(|db| {
                db.ensure_chat(CHAT, ChatKind::Channel)?;
                db.insert_message(&crate::store::MessageRow {
                    chat: CHAT.into(),
                    id: "3EB0A".into(),
                    sender: String::new(),
                    from_me: true,
                    ts: 5,
                    receipt: Receipt::Sent,
                    edited_text: None,
                    deleted: false,
                    server_id: None,
                    body: codec::message_to_vec(&wa::Message::text("first")),
                })?;
                assert!(!keep_post(db, CHAT, &post(100, "3EB0A", "first"))?.0);
                assert_eq!(db.count_messages(CHAT)?, 1);
                assert_eq!(db.numbered(CHAT, 100)?.as_deref(), Some("3EB0A"));

                // From another device: by its number, and changed by the id
                // it was sent under.
                assert!(keep_post(db, CHAT, &post(101, "3EB0B", "second"))?.0);
                assert_eq!(db.sent_as(CHAT, "101")?.as_deref(), Some("3EB0B"));
                assert_eq!(db.oldest_number(CHAT)?, Some(100));
                assert_eq!(db.newest_number(CHAT)?, Some(101));
                let mut edited = post(101, "3EB0B", "second, better");
                edited.edit = EditAttribute::AdminEdit;
                let (new, told) = keep_post(db, CHAT, &edited)?;
                assert!(!new);
                assert!(matches!(&told[..], [Update::Edited { text, .. }]
                    if text == "second, better"));
                assert!(keep_post(db, CHAT, &edited)?.1.is_empty(), "told once");

                let edit = EditAttribute::AdminRevoke;
                let empty = wa::Message::default();
                let told = again(db, CHAT, None, "3EB0B", &edit, &empty)?;
                assert!(told.is_some_and(|told| told
                    .iter()
                    .any(|update| matches!(update, Update::Deleted { kept: false, .. }))));
                assert_eq!(db.count_messages(CHAT)?, 1);
                let told = again(db, CHAT, None, "3EB0B", &edit, &empty)?;
                assert!(told.is_some_and(|told| told.is_empty()));
                let told = again(db, CHAT, Some(102), "3EB0C", &EditAttribute::Empty, &empty)?;
                assert!(told.is_none(), "a new post");
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn the_servers_counts_show_and_follow_ones_own() {
        Store::memory()
            .write(|db| {
                db.ensure_chat(CHAT, ChatKind::Channel)?;
                let mut post = post(7, "3EB0A", "hi");
                post.reactions = vec![NewsletterReactionCount::builder()
                    .code("👍".to_owned())
                    .count(4)
                    .build()];
                post.views_count = Some(90);
                keep_post(db, CHAT, &post)?;
                let shown = |db: &Db<'_>| -> rusqlite::Result<Vec<(String, u32, bool)>> {
                    Ok(view::reactions(db, CHAT, "7")?
                        .into_iter()
                        .map(|one| (one.emoji, one.count, one.chosen))
                        .collect())
                };
                assert_eq!(shown(db)?, [("👍".to_owned(), 4, false)]);
                assert_eq!(views(db, CHAT, "7")?, Some(90));

                move_own(db, CHAT, "7", &[], &["r:👍".into()])?;
                db.set_reaction(CHAT, "7", ME, "👍", 1)?;
                assert_eq!(shown(db)?, [("👍".to_owned(), 5, true)]);
                move_own(db, CHAT, "7", &["r:👍".into()], &["r:🎉".into()])?;
                db.set_reaction(CHAT, "7", ME, "🎉", 2)?;
                assert_eq!(
                    shown(db)?,
                    [("👍".to_owned(), 4, false), ("🎉".to_owned(), 1, true)]
                );
                // The live counts say nothing of who saw it.
                count(db, CHAT, "7", &[("r:👍".into(), 6)], false)?;
                assert_eq!(views(db, CHAT, "7")?, Some(90));
                assert_eq!(shown(db)?.len(), 2);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn a_deleted_channel_opens_nothing() {
        let deleted = NewsletterState::Other("DELETED".to_owned());
        assert_eq!(why_closed(&deleted), Some("This channel was deleted."));
        assert!(why_closed(&NewsletterState::Suspended).is_some());
        assert_eq!(why_closed(&NewsletterState::Active), None);
        let new = NewsletterState::Other("QUIET".to_owned());
        assert_eq!(why_closed(&new), None);
    }

    #[test]
    fn a_channel_looked_into_is_in_no_list() {
        let channel = NewsletterMetadata::builder()
            .jid(ids::parse(CHAT).unwrap())
            .name("News".to_owned())
            .subscriber_count(9)
            .verification(whatsapp_rust::NewsletterVerification::Unverified)
            .state(NewsletterState::Active)
            .build();
        Store::memory()
            .write(|db| {
                keep(db, &channel, Place::Out)?;
                let row = db.chat(CHAT)?.unwrap();
                assert!(!view::chat(db, &row)?.listed());
                assert!(!keep(db, &channel, Place::Member)?.is_empty());
                let shown = view::chat(db, &row)?;
                assert!(shown.listed());
                assert_eq!(shown.closed, Some(core::Closed::AdminsOnly));
                keep(db, &channel, Place::Admin)?;
                assert_eq!(view::chat(db, &row)?.closed, None);
                // As joining answers: with no name.
                let mut joined = channel.clone();
                joined.name = String::new();
                keep(db, &joined, Place::Member)?;
                assert_eq!(db.chat(CHAT)?.unwrap().title, "News");
                // Deleted by its owner, and named by WhatsApp all the same.
                joined.state = NewsletterState::Other("DELETED".to_owned());
                let told = keep_followed(db, &[joined])?;
                assert!(matches!(&told[..], [Update::ChatRemoved { .. }]));
                keep_followed(db, std::slice::from_ref(&channel))?;
                assert!(db.chat(CHAT)?.is_some());
                // Left on the phone.
                let told = keep_followed(db, &[])?;
                assert!(matches!(&told[..], [Update::ChatRemoved { .. }]));
                assert!(db.chat(CHAT)?.is_none());
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn a_channel_takes_words_and_polls() {
        assert!(may_post(&wa::Message::text("hi")).is_ok());
        let mut photo = wa::Message::default();
        photo.image_message = whatsapp_rust::waproto::protobuf::MessageField::some(
            wa::message::ImageMessage::default(),
        );
        assert!(may_post(&photo).is_err());
        let rule = admin_rule();
        assert_eq!(rule.closed, None);
        assert!(!rule.refused.contains(&MemberRight::Text));
        assert!(rule.refused.contains(&MemberRight::Photos));
    }

    #[test]
    fn the_directorys_answer_names_channels() {
        let answer = json!({"xwa2_newsletters_directory_search": {"result": [
            {"id": CHAT, "thread_metadata": {"name": {"text": "News"}}},
            {"id": "15550001111@s.whatsapp.net", "thread_metadata": {"name": {"text": "No"}}},
            {"id": "120363000000000002@newsletter", "thread_metadata": {}},
        ]}});
        assert_eq!(found_in(&answer), [(CHAT.to_owned(), "News".to_owned())]);
        assert!(found_in(&Value::Null).is_empty());
    }
}
