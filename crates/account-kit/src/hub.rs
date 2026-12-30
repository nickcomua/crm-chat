//! Where a client tells what happened: kept in the account's store, and
//! handed to the page as live events.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use crm_chat_core as core;
use crm_chat_core::{
    Activity, ChatActivity, Connection, GroupMember, LinkPreview, LiveEvent, MediaKind, Person,
    Reach, ReadMark, Receipt, Relation, Sending,
};
use crm_chat_network::pace::Pacer;
use crm_chat_network::{news::News, sound, Asked, Error, Ghosts, Result};
use tokio::sync::{watch, Notify};

use crate::files::{private_dir, safe_name};
use crate::folders::{self, Folder};
use crate::model::{Chat, Media, Message, Reaction, Reply};
use crate::protocol::Identity;
use crate::store::Store;

/// How often at most the page hears how far a download is.
const FAR: Duration = Duration::from_millis(200);
/// Events held for a page that does not ask; past this it reloads anyway.
const QUEUE: usize = 5_000;

pub(crate) struct State {
    pub store: Store,
    pub events: VecDeque<LiveEvent>,
    pub connection: Connection,
    pub closed: bool,
    pub folders: Vec<Folder>,
}

/// What a chat is for every member ([`Hub::knows_same`]).
type Same = Box<dyn Fn(&Chat) -> Option<core::One> + Send + Sync>;

struct Inner {
    account: String,
    dir: PathBuf,
    identity: Identity,
    state: Mutex<State>,
    notify: Notify,
    /// Whether the network wants the person first; [`Hub::ready`] ends that.
    pacer: OnceLock<Arc<Pacer>>,
    /// The account stays hidden ([`Hub::hidden`]).
    hidden: watch::Sender<bool>,
    /// The connection, for who waits for it ([`Hub::connection`]).
    connection: watch::Sender<Connection>,
    ghosts: Mutex<Arc<Ghosts>>,
    /// See [`Hub::knows_same`].
    same: OnceLock<Same>,
    /// Counts what happened in any account ([`Hub::tells`]).
    news: OnceLock<Arc<News>>,
    /// [`Features::drops_lines`](crate::Features::drops_lines).
    drops_lines: OnceLock<()>,
    /// The network is taken away (`Network::lose_network`, for tests).
    cut: watch::Sender<bool>,
}

/// What the store keeps [`Hub::folders`] under.
const FOLDERS: &str = "folders";
/// What the store keeps [`Hub::hidden`] under.
const HIDDEN: &str = "stays hidden";
/// Where others find the account ([`Hub::know_reach`]).
const REACH: &str = "reach";

/// One account's chats, as its client fills them in. Cheap to clone.
#[derive(Clone)]
pub struct Hub(Arc<Inner>);

impl Hub {
    pub(crate) fn open(account: &str, dir: &Path, identity: Identity) -> Result<Self> {
        private_dir(dir)?;
        let store = Store::open(&dir.join("chats.db"))?;
        for mut message in store.unfinished()? {
            message.sending = Some(Sending::Failed {
                error: "The app closed before it was sent".to_owned(),
                retry: true,
            });
            store.put_message(&message)?;
        }
        let folders = store.kept(FOLDERS)?;
        let folders = folders.and_then(|kept| serde_json::from_str(&kept).ok());
        let folders = folders.unwrap_or_default();
        let hidden = store.kept(HIDDEN)?.is_some_and(|kept| kept == "1");
        Ok(Self(Arc::new(Inner {
            account: account.to_owned(),
            dir: dir.to_owned(),
            identity,
            state: Mutex::new(State {
                store,
                events: VecDeque::new(),
                connection: Connection::Connecting,
                closed: false,
                folders,
            }),
            notify: Notify::new(),
            pacer: OnceLock::new(),
            hidden: watch::Sender::new(hidden),
            connection: watch::Sender::new(Connection::Connecting),
            ghosts: Mutex::default(),
            news: OnceLock::new(),
            same: OnceLock::new(),
            drops_lines: OnceLock::new(),
            cut: watch::Sender::new(false),
        })))
    }

    /// A hub of its own for a client's tests, with no network behind it.
    #[cfg(feature = "testing")]
    pub fn for_test(account: &str, dir: &Path, me: &str) -> Result<Self> {
        let (title, me, reach) = (String::new(), me.to_owned(), Reach::default());
        Self::open(account, dir, Identity { title, me, reach })
    }

    /// Where ghost mode is on, for a test to change.
    #[cfg(feature = "testing")]
    pub fn ghosts_for_test(&self) -> Arc<Ghosts> {
        self.ghosts()
    }

    /// How many messages of a chat are kept.
    #[cfg(feature = "testing")]
    pub fn count_for_test(&self, chat: &str) -> usize {
        let page = self.state().store.page(chat, None, 100);
        page.expect("read").len()
    }

    pub(crate) fn watch_action(&self, pacer: Arc<Pacer>) {
        let _ = self.0.pacer.set(pacer);
    }

    pub(crate) fn state(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn dir(&self) -> &Path {
        &self.0.dir
    }

    /// This account's own id on the network.
    pub fn me(&self) -> &str {
        &self.0.identity.me
    }

    pub(crate) fn identity(&self) -> &Identity {
        &self.0.identity
    }

    pub fn title(&self) -> &str {
        &self.0.identity.title
    }

    /// Where others find this account, as last told.
    pub fn reach(&self) -> Reach {
        self.kept(REACH)
            .and_then(|kept| serde_json::from_str(&kept).ok())
            .unwrap_or_else(|| self.0.identity.reach.clone())
    }

    /// The network said where others find this account. Kept for when it is
    /// offline, and told where it is news.
    pub fn know_reach(&self, reach: Reach) -> Result<()> {
        if self.reach() == reach {
            return Ok(());
        }
        let kept = serde_json::to_string(&reach).map_err(|error| Error::new(error.to_string()))?;
        self.keep(REACH, &kept)?;
        self.emit(&mut self.state(), LiveEvent::Reach { reach });
        Ok(())
    }

    fn emit(&self, state: &mut State, event: LiveEvent) {
        if let Some(news) = self.0.news.get() {
            news.told([&event]);
        }
        if state.events.len() >= QUEUE {
            state.events.pop_front();
        }
        state.events.push_back(event);
        self.0.notify.notify_waiters();
    }

    pub(crate) fn page_id(&self, chat: &str) -> String {
        format!("{}:{chat}", self.0.account)
    }

    fn emit_preview(&self, state: &mut State, chat: &Chat) -> Result<()> {
        if !chat.listed() {
            return Ok(());
        }
        let preview = self.preview(state, chat)?;
        self.emit(state, LiveEvent::Preview { preview });
        Ok(())
    }

    // What the client reports.

    /// Up to date: every chat and message the network had for us is in.
    pub fn ready(&self) {
        let over = self.0.pacer.get().is_some_and(|pacer| {
            pacer.change(|pace, now| {
                let was = pace.action().is_some();
                pace.go_on(now);
                was
            })
        });
        if over {
            self.trouble("");
        }
        self.set_connection(Connection::Ready);
    }

    /// Connected, fetching what was missed.
    pub fn updating(&self) {
        self.set_connection(Connection::Updating);
    }

    pub(crate) fn set_connection(&self, connection: Connection) {
        let mut state = self.state();
        if state.connection != connection {
            state.connection = connection;
            self.0.connection.send_replace(connection);
            self.emit(&mut state, LiveEvent::Connection { state: connection });
        }
    }

    /// Takes the network's ghost mode, before the client runs: an account
    /// that is to stay hidden does from its first moment, a new one too.
    pub(crate) fn go_by(&self, ghosts: &Arc<Ghosts>) -> Result<()> {
        *self.0.ghosts.lock().unwrap_or_else(|e| e.into_inner()) = Arc::clone(ghosts);
        ghosts
            .everywhere(&self.0.account)
            .map_or(Ok(()), |hidden| self.hide(hidden))
    }

    /// The client keeps none of the network's own lines.
    pub(crate) fn drops_lines(&self) {
        let _ = self.0.drops_lines.set(());
    }

    /// What happens here counts in `news` from now on.
    pub(crate) fn tells(&self, news: &Arc<News>) {
        let _ = self.0.news.set(Arc::clone(news));
    }

    /// How the network tells what a chat is for every member
    /// ([`crate::Protocol::one`]).
    pub(crate) fn knows_same(
        &self,
        same: impl Fn(&Chat) -> Option<core::One> + Send + Sync + 'static,
    ) {
        let _ = self.0.same.set(Box::new(same));
    }

    fn ghosts(&self) -> Arc<Ghosts> {
        let ghosts = self.0.ghosts.lock().unwrap_or_else(|e| e.into_inner());
        Arc::clone(&ghosts)
    }

    /// Whether ghost mode is on in the chat now.
    pub(crate) fn ghost_in(&self, chat: &str) -> bool {
        self.ghosts().on(&self.0.account, &self.page_id(chat))
    }

    /// The other side is to be told something now ([`Hub::untold`]).
    pub fn asked(&self) -> Asked {
        self.ghosts().asked(&self.0.account)
    }

    /// Whether something the other side was to be told then is late by now
    /// and ghost mode is on in the chat. A client that tells it from a task
    /// of its own asks before it does.
    pub fn untold(&self, asked: Asked, chat: &str) -> bool {
        self.ghosts()
            .holds(asked, &self.0.account, &self.page_id(chat))
    }

    /// Tells the other side something in a chat, or nothing once ghost mode
    /// comes on there.
    pub(crate) async fn telling(
        &self,
        chat: &str,
        telling: impl std::future::Future<Output = Result<()>>,
    ) -> Result<()> {
        let (ghosts, chat) = (self.ghosts(), self.page_id(chat));
        let told = ghosts.during(&self.0.account, &chat, telling);
        told.await.unwrap_or(Ok(()))
    }

    pub(crate) fn cut(&self) -> &watch::Sender<bool> {
        &self.0.cut
    }

    pub(crate) fn connection(&self) -> watch::Receiver<Connection> {
        self.0.connection.subscribe()
    }

    /// Something the person should know, as a sentence; "" once it is over.
    pub fn trouble(&self, text: &str) {
        self.trouble_at(text, None);
    }

    /// The phone's contacts are others now ([`crate::Features::phone_book`]).
    pub fn contacts_changed(&self) {
        self.emit(&mut self.state(), LiveEvent::Contacts);
    }

    /// Who has stories changed ([`crm_chat_network::Stories`]).
    pub fn stories_changed(&self) {
        self.emit(&mut self.state(), LiveEvent::Stories);
    }

    /// The account's note on a person is another one now
    /// ([`crate::Features::person_notes`]); "" for none.
    pub fn note_changed(&self, user: &str, text: &str) {
        let (user, text) = (user.to_owned(), text.to_owned());
        self.emit(&mut self.state(), LiveEvent::PersonNote { user, text });
    }

    /// [`Hub::trouble`] with the network's own page to go to for it.
    pub(crate) fn trouble_at(&self, text: &str, page: Option<String>) {
        let mut state = self.state();
        self.emit(
            &mut state,
            LiveEvent::Trouble {
                text: text.to_owned(),
                page,
            },
        );
    }

    /// Many reports as one write to disk. Use only the [`Batch`] inside: the
    /// hub itself is held.
    pub fn batch(&self, work: impl FnOnce(&Batch<'_>) -> Result<()>) -> Result<()> {
        let mut state = self.state();
        // Events come after the write: a page asking on the first event must
        // find it.
        let mut events = VecDeque::new();
        std::mem::swap(&mut events, &mut state.events);
        let cell = std::cell::RefCell::new(&mut *state);
        cell.borrow().store.begin()?;
        let done = work(&Batch {
            hub: self,
            cell: &cell,
        });
        cell.borrow().store.end(done.is_ok())?;
        let made = std::mem::replace(&mut state.events, events);
        if done.is_ok() {
            for event in made {
                self.emit(&mut state, event);
            }
        }
        done
    }

    /// Changes a chat, making it if it is new. `change` sees what is kept.
    pub fn chat(&self, id: &str, change: impl FnOnce(&mut Chat)) -> Result<()> {
        self.batch(|batch| batch.chat(id, change))
    }

    pub fn find_chat(&self, id: &str) -> Result<Option<Chat>> {
        self.state().store.chat(id)
    }

    pub fn chats(&self) -> Result<Vec<Chat>> {
        self.state().store.chats()
    }

    /// The account's folders, in its order.
    pub fn folders(&self) -> Vec<Folder> {
        self.state().folders.clone()
    }

    /// All the account's folders, in its order: as the network has them now.
    pub fn set_folders(&self, folders: Vec<Folder>) -> Result<()> {
        let mut state = self.state();
        if state.folders == folders {
            return Ok(());
        }
        let kept = serde_json::to_string(&folders);
        let kept = kept.map_err(|error| Error::new(error.to_string()))?;
        state.store.keep(FOLDERS, &kept)?;
        self.emit(&mut state, shown_folders(&folders));
        let old = std::mem::replace(&mut state.folders, folders);
        for chat in state.store.chats()?.iter().filter(|chat| chat.listed()) {
            let preview = self.preview(&state, chat)?;
            let waits = preview.unread > 0 || chat.marked_unread;
            if folders::of_chat(&old, chat, waits) != preview.folders {
                self.emit(&mut state, LiveEvent::Preview { preview });
            }
        }
        Ok(())
    }

    /// People of a group as this device knows them: their names and
    /// pictures, and the private chat with each (one that says who it is
    /// with in `extra["with"]`). A client with more to say of them puts it
    /// over this.
    pub fn members(&self, users: &[String]) -> Result<Vec<GroupMember>> {
        let mut direct = std::collections::HashMap::new();
        for row in self.chats()? {
            let with = &row.extra["with"];
            if let Some(with) = with.as_str().or_else(|| with["id"].as_str()) {
                if !row.group && !row.left {
                    direct.insert(with.to_owned(), (row.id.clone(), row.photo));
                }
            }
        }
        let mut members = Vec::new();
        for user in users {
            let chat = direct.get(user);
            let photo = self.find_file(&format!("person/{user}"))?;
            let person = Person {
                user: user.clone(),
                name: self.known_as(user).unwrap_or_else(|| "Someone".to_owned()),
                photo: photo.or_else(|| chat.and_then(|(_, photo)| *photo)),
                relation: if user == self.me() {
                    Relation::Me
                } else {
                    Relation::None
                },
                chat_id: chat.map(|(id, _)| id.clone()),
                ..Person::default()
            };
            members.push(GroupMember {
                person,
                ..GroupMember::default()
            });
        }
        Ok(members)
    }

    /// The name of a person, for messages and typing.
    pub fn person(&self, id: &str, name: &str) -> Result<()> {
        self.batch(|batch| batch.person(id, name))
    }

    /// The name the network gave for a person.
    pub fn name_of(&self, person: &str) -> Option<String> {
        self.state().store.name(person).ok().flatten()
    }

    /// [`Hub::name_of`], and the account's title for its own user where the
    /// network gave none.
    pub fn known_as(&self, person: &str) -> Option<String> {
        self.name_of(person)
            .or_else(|| (person == self.me()).then(|| self.title().to_owned()))
    }

    /// A message that has just come or been sent from another device.
    /// `replaces` is the id [`crate::Sent`] gave it when this device sent it.
    pub fn message(&self, message: Message, replaces: Option<&str>) -> Result<()> {
        self.batch(|batch| batch.message(message, replaces, true))
    }

    /// A message from history: kept without telling the page it is new.
    pub fn old_message(&self, message: Message) -> Result<()> {
        self.batch(|batch| batch.message(message, None, false))
    }

    pub fn find_message(&self, chat: &str, id: &str) -> Result<Option<Message>> {
        self.state().store.message(chat, id)
    }

    /// The newest message this device holds of a chat.
    pub fn last_message(&self, chat: &str) -> Result<Option<Message>> {
        self.state().store.last(chat)
    }

    pub fn message_anywhere(&self, id: &str) -> Result<Option<Message>> {
        self.state().store.anywhere(id)
    }

    /// The temporary row `old` is `arrived`, which came on its own first.
    pub(crate) fn replaced(
        &self,
        chat: &str,
        old: &str,
        arrived: &Message,
    ) -> Result<core::Message> {
        let mut state = self.state();
        state.store.forget_message(chat, old)?;
        let shown = self.shown(&state, arrived)?;
        self.emit(
            &mut state,
            LiveEvent::Sent {
                chat_id: self.page_id(chat),
                old_id: old.to_owned(),
                message: shown.clone(),
            },
        );
        self.refresh(&mut state, chat)?;
        Ok(shown)
    }

    /// A message this device sent was refused after all.
    pub fn failed(&self, chat: &str, id: &str, error: &str, retry: bool) -> Result<()> {
        let mut state = self.state();
        let Some(mut message) = state.store.message(chat, id)? else {
            return Ok(());
        };
        message.sending = Some(Sending::Failed {
            error: error.to_owned(),
            retry,
        });
        state.store.put_message(&message)?;
        let shown = self.shown(&state, &message)?;
        self.emit(
            &mut state,
            LiveEvent::SendFailed {
                chat_id: self.page_id(chat),
                old_id: id.to_owned(),
                message: shown,
            },
        );
        self.refresh(&mut state, chat)
    }

    pub fn edited(
        &self,
        chat: &str,
        id: &str,
        text: &str,
        entities: Vec<core::Entity>,
    ) -> Result<()> {
        let mut state = self.state();
        let Some(mut message) = state.store.message(chat, id)? else {
            return Ok(());
        };
        if message.text == text && message.entities == entities {
            return Ok(());
        }
        message.text = text.to_owned();
        message.entities = entities;
        // The card of a link that is no longer there goes with it.
        message.link = message.link.filter(|link| text.contains(&link.url));
        message.edited = true;
        state.store.put_message(&message)?;
        let shown = self.shown(&state, &message)?;
        let chat_id = self.page_id(chat);
        self.emit(
            &mut state,
            LiveEvent::Edited {
                chat_id: chat_id.clone(),
                message_id: id.to_owned(),
                text: shown.text,
                entities: shown.entities,
                media: shown.media,
                poll: None,
                link_preview: shown.link_preview,
            },
        );
        self.emit(
            &mut state,
            LiveEvent::WasEdited {
                chat_id,
                message_id: id.to_owned(),
            },
        );
        self.refresh(&mut state, chat)
    }

    /// A message's link got a card after the message came.
    pub fn linked(&self, chat: &str, id: &str, link: LinkPreview) -> Result<()> {
        let mut state = self.state();
        let Some(mut message) = state.store.message(chat, id)? else {
            return Ok(());
        };
        message.link = Some(link);
        state.store.put_message(&message)?;
        let shown = self.shown(&state, &message)?;
        self.emit(
            &mut state,
            LiveEvent::Edited {
                chat_id: self.page_id(chat),
                message_id: id.to_owned(),
                text: shown.text,
                entities: shown.entities,
                media: shown.media,
                poll: None,
                link_preview: shown.link_preview,
            },
        );
        Ok(())
    }

    pub fn deleted(&self, chat: &str, ids: &[String]) -> Result<()> {
        let mut state = self.state();
        let message_ids = state.store.delete_messages(chat, ids)?;
        if message_ids.is_empty() {
            return Ok(());
        }
        self.emit(
            &mut state,
            LiveEvent::Deleted {
                chat_id: self.page_id(chat),
                message_ids,
                kept: Vec::new(),
                expired: Vec::new(),
            },
        );
        self.refresh(&mut state, chat)
    }

    /// The messages' disappearing timer runs, and ends at `at`. One that runs
    /// already is left as it is.
    pub fn expires(&self, chat: &str, ids: &[String], at: i64) -> Result<()> {
        let mut state = self.state();
        for id in ids {
            let Some(mut message) = state.store.message(chat, id)? else {
                continue;
            };
            if message.expires.is_some() || message.expired || message.service.is_some() {
                continue;
            }
            message.expires = Some(at);
            self.changed(&mut state, &message)?;
        }
        Ok(())
    }

    /// Keeps a message that is here already with what changed in it.
    fn changed(&self, state: &mut State, message: &Message) -> Result<()> {
        state.store.put_message(message)?;
        let shown = self.shown(state, message)?;
        // Under its own id: the same message.
        self.emit(
            state,
            LiveEvent::Sent {
                chat_id: self.page_id(&message.chat),
                old_id: message.id.clone(),
                message: shown,
            },
        );
        Ok(())
    }

    /// What tells the page how far the download of `file` is, at most every
    /// [`FAR`]; ends the bar when it is dropped.
    pub(crate) fn download_bar(&self, file: i32) -> Bar {
        Bar {
            hub: self.clone(),
            file,
            told: Mutex::default(),
        }
    }

    /// A file is here: where the network did not say how long a voice message
    /// is, the file does.
    pub(crate) fn measured(&self, file: i32, bytes: &[u8]) -> Result<()> {
        let mut state = self.state();
        let key = unmeasured(file);
        let of = state.store.kept(&key)?.unwrap_or_default();
        let Ok((chat, id)) = serde_json::from_str::<(String, String)>(&of) else {
            return Ok(());
        };
        state.store.keep(&key, "")?;
        let (Some(seconds), Some(mut message)) =
            (sound::seconds(bytes), state.store.message(&chat, &id)?)
        else {
            return Ok(());
        };
        match &mut message.media {
            Some(media) if media.file == file && media.duration == 0 => media.duration = seconds,
            _ => return Ok(()),
        }
        self.changed(&mut state, &message)
    }

    /// The messages' disappearing timers ran out: they are gone from the
    /// network, and stay here with their files, marked expired. What was
    /// sent to the person is theirs.
    pub fn expired(&self, chat: &str, ids: &[String]) -> Result<()> {
        let mut state = self.state();
        let mut over = Vec::new();
        for id in ids {
            let Some(mut message) = state.store.message(chat, id)? else {
                continue;
            };
            // A grey line stays as it was.
            if message.expired || message.service.is_some() {
                continue;
            }
            message.expired = true;
            state.store.put_message(&message)?;
            over.push(id.clone());
        }
        if over.is_empty() {
            return Ok(());
        }
        self.emit(
            &mut state,
            LiveEvent::Deleted {
                chat_id: self.page_id(chat),
                message_ids: over.clone(),
                kept: over.clone(),
                expired: over,
            },
        );
        self.refresh(&mut state, chat)
    }

    /// The chat was deleted, here or on another device: its messages go, and
    /// its row until something new is said there.
    pub fn forget_chat(&self, chat: &str) -> Result<()> {
        self.state().store.clear_chat(chat)?;
        self.chat(chat, |row| {
            row.quiet = true;
            row.request = false;
            row.marked_unread = false;
            row.pinned = false;
            row.unread = 0;
            row.date = 0;
            row.draft.clear();
            row.pins.clear();
        })
    }

    /// The chat was deleted on another device when its newest message was of
    /// `until`: what came later stays.
    pub fn forget_chat_until(&self, chat: &str, until: i64) -> Result<()> {
        let rows = self.state().store.newest_first(chat)?;
        let (old, new): (Vec<_>, Vec<_>) = rows.into_iter().partition(|row| row.at <= until);
        if new.is_empty() {
            return self.forget_chat(chat);
        }
        let old: Vec<String> = old.into_iter().map(|row| row.id).collect();
        self.deleted(chat, &old)
    }

    /// The newest messages of a chat, at most `most`, the newest first.
    pub fn newest(&self, chat: &str, most: usize) -> Result<Vec<Message>> {
        let mut rows = self.state().store.newest_first(chat)?;
        rows.truncate(most);
        Ok(rows)
    }

    /// A chat's messages from `from` until `to`, and at most `more` on
    /// either side, the oldest first.
    pub fn around(&self, chat: &str, from: i64, to: i64, more: usize) -> Result<Vec<Message>> {
        let state = self.state();
        let mut rows = state.store.page(chat, Some((from, "")), more)?;
        let since = state
            .store
            .page_after(chat, (from - 1, "\u{10ffff}"), 1000)?;
        let until = since.partition_point(|row| row.at <= to) + more;
        rows.extend(since.into_iter().take(until));
        Ok(rows)
    }

    /// A message as the page shows it, without keeping it: for profile
    /// photos, stories and posts, which are in no chat. Its files come from
    /// [`Hub::file`] as any message's.
    pub fn showing(&self, message: &Message) -> Result<core::Message> {
        self.shown(&self.state(), message)
    }

    /// Someone's profile photo as a message of `user`'s with one photo,
    /// fetched from `source` (as [`Hub::file`] has it) when it is opened.
    /// `key` tells this photo's file from the others'.
    pub fn photo_of(
        &self,
        user: &str,
        key: &str,
        source: &serde_json::Value,
        size: (i32, i32),
    ) -> Result<core::Message> {
        let file = self.file(key, "photo.jpg", source)?;
        self.showing(&Message {
            id: key.to_owned(),
            sender: user.to_owned(),
            media: Some(crate::model::Media {
                kind: MediaKind::Photo,
                file,
                thumb: None,
                mini: None,
                width: size.0,
                height: size.1,
                duration: 0,
                name: "photo.jpg".to_owned(),
                mime: "image/jpeg".to_owned(),
                size: 0,
                waveform: Vec::new(),
            }),
            ..Message::default()
        })
    }

    /// Pins a message in its chat, or takes the pin off.
    pub fn set_pinned(&self, chat: &str, id: &str, pinned: bool) -> Result<()> {
        let mut state = self.state();
        let (Some(mut row), Some(mut message)) =
            (state.store.chat(chat)?, state.store.message(chat, id)?)
        else {
            return Ok(());
        };
        row.pins.retain(|known| known != id);
        if pinned {
            row.pins.push(id.to_owned());
        }
        state.store.put_chat(&row)?;
        if message.pinned == pinned {
            return Ok(());
        }
        message.pinned = pinned;
        state.store.put_message(&message)?;
        self.emit(
            &mut state,
            LiveEvent::Pinned {
                chat_id: self.page_id(chat),
                message_id: id.to_owned(),
                pinned,
            },
        );
        Ok(())
    }

    /// Changes a poll: a vote came, or it was closed.
    pub fn poll(
        &self,
        chat: &str,
        id: &str,
        change: impl FnOnce(&mut crate::polls::Ballot),
    ) -> Result<()> {
        let mut state = self.state();
        let Some(mut message) = state.store.message(chat, id)? else {
            return Ok(());
        };
        let before = message.poll.clone();
        let Some(poll) = &mut message.poll else {
            return Ok(());
        };
        change(poll);
        if message.poll == before {
            return Ok(());
        }
        state.store.put_message(&message)?;
        let shown = message.poll.as_ref();
        let shown = shown.map(|poll| poll.shown(&message.id, &message.text, self.me()));
        self.emit(
            &mut state,
            LiveEvent::Edited {
                chat_id: self.page_id(chat),
                message_id: id.to_owned(),
                text: message.text,
                entities: message.entities,
                media: None,
                poll: shown,
                link_preview: None,
            },
        );
        Ok(())
    }

    /// Changes a message's reactions.
    pub fn reactions(
        &self,
        chat: &str,
        id: &str,
        change: impl FnOnce(&mut Vec<Reaction>),
    ) -> Result<()> {
        let mut state = self.state();
        let Some(mut message) = state.store.message(chat, id)? else {
            return Ok(());
        };
        let before = message.reactions.clone();
        change(&mut message.reactions);
        if message.reactions == before {
            return Ok(());
        }
        state.store.put_message(&message)?;
        self.emit(
            &mut state,
            LiveEvent::Reactions {
                chat_id: self.page_id(chat),
                message_id: id.to_owned(),
                reactions: shown_reactions(&message.reactions),
                comments: None,
            },
        );
        Ok(())
    }

    /// One person's only reaction to a message: `None` takes it back.
    pub fn reaction(&self, chat: &str, id: &str, who: &str, emoji: Option<&str>) -> Result<()> {
        let mine = who == self.me();
        self.reactions(chat, id, |list| {
            list.retain(|reaction| reaction.who != who);
            if let Some(emoji) = emoji {
                list.push(Reaction {
                    who: who.to_owned(),
                    emoji: emoji.to_owned(),
                    mine,
                });
            }
        })
    }

    /// Someone began or stopped writing.
    pub fn typing(&self, chat: &str, who: &str, action: Activity) {
        let mut state = self.state();
        let Ok(Some(row)) = state.store.chat(chat) else {
            return;
        };
        let name = if row.group {
            state.store.name(who).ok().flatten().unwrap_or_default()
        } else {
            String::new()
        };
        self.emit(
            &mut state,
            LiveEvent::Activity(ChatActivity {
                chat_id: self.page_id(chat),
                sender_id: format!("user:{who}"),
                name,
                action,
            }),
        );
    }

    /// The number of a file a message or chat names. `key` tells files
    /// apart; `source` is what [`crate::Client::download`] gets back.
    pub fn file(&self, key: &str, name: &str, source: &serde_json::Value) -> Result<i32> {
        self.state().store.file(key, &safe_name(name), source)
    }

    /// The number a file with this key has, if one was named.
    pub fn find_file(&self, key: &str) -> Result<Option<i32>> {
        self.state().store.find_file(key)
    }

    /// What a file was given as its `source`.
    pub fn file_source(&self, id: i32) -> Result<Option<serde_json::Value>> {
        Ok(self.state().store.file_row(id)?.map(|row| row.source))
    }

    /// Whether a file's bytes are on this device.
    pub fn has_file(&self, id: i32) -> Result<bool> {
        let row = self.state().store.file_row(id)?;
        Ok(row.is_some_and(|row| self.file_path(id, &row.name).is_file()))
    }

    /// Keeps the bytes of a file the client fetched before anyone asked.
    pub fn put_file(&self, id: i32, bytes: &[u8]) -> Result<()> {
        let row = self.state().store.file_row(id)?;
        let row = row.ok_or_else(|| Error::new("No such file"))?;
        crate::accounts::write_file(self.dir(), &self.file_path(id, &row.name), bytes)?;
        self.measured(id, bytes)
    }

    /// Something small the client keeps with the account (a cursor).
    pub fn kept(&self, key: &str) -> Option<String> {
        self.state().store.kept(key).ok().flatten()
    }

    pub fn keep(&self, key: &str, value: &str) -> Result<()> {
        self.state().store.keep(key, value)
    }

    /// Whether the account stays hidden (`Network::stay_hidden`): while it
    /// does, its client tells the network nothing that shows it as online
    /// or in use. Kept over restarts; a client that says such a thing by
    /// itself waits for the changes here.
    pub fn hidden(&self) -> watch::Receiver<bool> {
        self.0.hidden.subscribe()
    }

    pub(crate) fn hide(&self, hidden: bool) -> Result<()> {
        // Kept or not: a full disk is no reason to show the account.
        self.0.hidden.send_replace(hidden);
        self.keep(HIDDEN, if hidden { "1" } else { "" })
    }

    // What the account asks.

    pub(crate) fn file_path(&self, id: i32, name: &str) -> PathBuf {
        self.0.dir.join("files").join(format!("{id}_{name}"))
    }

    pub(crate) fn refresh(&self, state: &mut State, chat: &str) -> Result<()> {
        match state.store.chat(chat)? {
            Some(chat) => self.emit_preview(state, &chat),
            None => Ok(()),
        }
    }

    /// The next changes, waiting for one at most `wait`.
    pub(crate) async fn next(&self, first: bool, wait: Duration) -> Result<Vec<LiveEvent>> {
        // Registered before the queue is read, so nothing falls in between.
        let mut notified = std::pin::pin!(self.0.notify.notified());
        notified.as_mut().enable();
        let now = self.take(first)?;
        if first || !now.is_empty() {
            return Ok(now);
        }
        let _ = tokio::time::timeout(wait, notified).await;
        self.take(false)
    }

    fn take(&self, first: bool) -> Result<Vec<LiveEvent>> {
        let mut state = self.state();
        if state.closed {
            return Err(Error::new("The account is not logged in"));
        }
        let mut events = Vec::new();
        if first {
            events.push(LiveEvent::Connection {
                state: state.connection,
            });
            if !state.folders.is_empty() {
                events.push(shown_folders(&state.folders));
            }
        }
        events.extend(state.events.drain(..));
        Ok(events)
    }

    pub(crate) fn close(&self) {
        self.state().closed = true;
        self.0.notify.notify_waiters();
    }

    // The page's model.

    pub(crate) fn preview(&self, state: &State, chat: &Chat) -> Result<core::ChatPreview> {
        let last = state.store.last(&chat.id)?;
        let at = last.as_ref().map_or(chat.date, |m| m.at.max(chat.date));
        let receipt = match &last {
            Some(last) if last.outgoing && last.sending.is_none() => {
                if last.at <= chat.read_out {
                    Receipt::Read
                } else if last.at <= chat.delivered {
                    Receipt::Delivered
                } else {
                    Receipt::Sent
                }
            }
            _ => Receipt::None,
        };
        let held = state.store.unread(&chat.id, chat.read_in)?;
        let unread = if chat.read_here == 0 {
            held.max(chat.unread)
        } else if held > 0 || chat.date <= chat.read_here {
            held
        } else {
            chat.unread
        };
        Ok(core::ChatPreview {
            id: self.page_id(&chat.id),
            text: match last.as_ref() {
                // With the names of those it tells of.
                Some(last) if last.service.is_some() => self.shown(state, last)?.text,
                last => last.map(Message::summary).unwrap_or_default(),
            },
            label: last
                .as_ref()
                .is_some_and(|last| last.service.is_some() || last.is_label()),
            by: match last.as_ref() {
                Some(last) if last.service.is_none() => {
                    let name = state.store.name(&last.sender)?.unwrap_or_default();
                    core::ChatPreview::by(&chat.kind(), last.outgoing, || name)
                }
                _ => None,
            },
            by_id: match last.as_ref() {
                Some(last) if last.service.is_none() => {
                    core::ChatPreview::by_id(&chat.kind(), last.outgoing, || {
                        format!("user:{}", last.sender)
                    })
                }
                _ => String::new(),
            },
            date: i32::try_from(at / 1000).unwrap_or(0),
            unread,
            unread_at_least: false,
            receipt,
            draft: chat.draft.clone(),
            photo: chat.photo,
            mini: None,
            title: chat.title.clone(),
            kind: chat.kind(),
            pinned: chat.pinned,
            archived: chat.archived,
            // Seconds, as the other networks' rows, which share the list.
            order: (at / 1000).max(1).to_string(),
            muted: chat.muted,
            folders: folders::of_chat(&state.folders, chat, unread > 0 || chat.marked_unread),
            marked_unread: chat.marked_unread,
            read_outbox: ReadMark::until(chat.read_out / 1000),
            auto_delete: chat.timer,
            can_delete_for_all: chat.delete_both,
            forum: false,
            thread: None,
            scheduled: false,
            // In a private chat every message is for the account.
            mentions: if chat.group {
                state.store.mentions(&chat.id, chat.read_in, self.me())?
            } else {
                0
            },
            carriage: chat.carriage,
            closed: chat.closed,
            read_inbox: String::new(),
            reactions: 0,
            badge: None,
            sim: chat.sim.clone(),
            encrypted: chat.encrypted && chat.carriage.is_none_or(|way| !way.by_carrier()),
            bot: false,
            mute_for_good: false,
            // Nobody did anything: not a call, which is a service message too.
            // LinkedIn's lines are not kept: its chat with one is empty here.
            service_line: match &last {
                Some(last) => !matches!(last.service, None | Some(core::ServiceEvent::Call { .. })),
                None => self.0.drops_lines.get().is_some(),
            },
            shared: last.as_ref().is_some_and(|last| {
                !last.outgoing
                    && last.service.is_none()
                    && (last.forwarded
                        || (last.link.is_some() && last.text.trim().is_empty())
                        || core::only_links(&last.text))
            }),
            thread_name: None,
            one: self.0.same.get().and_then(|same| same(chat)),
        })
    }

    pub(crate) fn shown(&self, state: &State, message: &Message) -> Result<core::Message> {
        let name = |who: &str| -> Result<String> { Ok(state.store.name(who)?.unwrap_or_default()) };
        let reply = match &message.reply {
            None => None,
            Some(reply) => Some(self.shown_reply(state, &message.chat, reply)?),
        };
        let sender = if message.sender.is_empty() {
            None
        } else {
            Some(core::Sender {
                id: format!("user:{}", message.sender),
                name: name(&message.sender)?,
            })
        };
        let mut service = message.service.clone();
        if let Some(core::ServiceEvent::Added { who } | core::ServiceEvent::Removed { who }) =
            service.as_mut()
        {
            for person in who {
                if person.name.is_empty() {
                    person.name = name(&person.id)?;
                }
                person.id = format!("user:{}", person.id);
            }
        }
        let mut shown = core::Message {
            id: message.id.clone(),
            text: message.text.clone(),
            entities: message.entities.clone(),
            album: message.album.clone(),
            outgoing: message.outgoing,
            date: i32::try_from(message.at / 1000).unwrap_or(0),
            media: message
                .media
                .as_ref()
                .map(|media| shown_media(media, &message.text, message.once)),
            sending: message.sending.clone(),
            sender,
            reply,
            edited: message.edited,
            pinned: message.pinned,
            forward: message.forwarded.then(core::Forward::default),
            deleted: message.expired,
            expired: message.expired,
            expires: message.expires.and_then(|at| i32::try_from(at / 1000).ok()),
            reactions: shown_reactions(&message.reactions),
            carriage: message.carriage,
            link_preview: message.link.clone(),
            location: message.location.clone(),
            contacts: message.contacts.clone(),
            poll: message
                .poll
                .as_ref()
                .map(|poll| poll.shown(&message.id, &message.text, self.me())),
            extras: core::Extras {
                buttons: message.buttons.clone(),
                card: message.card.clone(),
                ..core::Extras::default()
            }
            .found(),
            service,
            unshown: message.unshown.clone(),
            ..core::Message::default()
        };
        if let Some(media) = &mut shown.media {
            if media.kind == MediaKind::Sticker {
                let file = state.store.file_row(media.file_id)?;
                media.set_id = file.and_then(|file| crate::stickers::set_of(&file.source));
            }
        }
        if let (true, Some(kind)) = (shown.text.is_empty(), &shown.unshown) {
            shown.text = kind.clone();
        }
        shown.label = shown.unshown.as_ref() == Some(&shown.text);
        // Its line, for lists and notifications.
        if shown.text.is_empty() {
            let contact = shown.contacts.first().map(core::Contact::line);
            let place = || shown.location.as_ref().map(core::Location::line);
            shown.text = contact.or_else(place).unwrap_or_default();
            shown.label = !shown.text.is_empty();
        }
        shown.tell(&format!("user:{}", self.me()));
        Ok(shown)
    }

    fn shown_reply(&self, state: &State, chat: &str, reply: &Reply) -> Result<core::Reply> {
        let original = state.store.message(chat, &reply.id)?;
        let (sender, text) = match &original {
            Some(original) => (original.sender.as_str(), original.summary()),
            None => (reply.sender.as_str(), reply.text.clone()),
        };
        Ok(core::Reply {
            message_id: reply.id.clone(),
            chat_id: String::new(),
            sender: if sender == self.me() {
                "You".to_owned()
            } else {
                state.store.name(sender)?.unwrap_or_default()
            },
            sender_id: if sender.is_empty() {
                String::new()
            } else {
                format!("user:{sender}")
            },
            text,
            label: original.as_ref().is_some_and(Message::is_label),
            quoted: false,
        })
    }
}

/// A download the page shows a bar for, once there is something to show.
pub(crate) struct Bar {
    hub: Hub,
    file: i32,
    /// When it was told last, and what.
    told: Mutex<Option<(Instant, i64, i64)>>,
}

impl Bar {
    pub fn tell(&self, done: i64, total: i64) {
        let mut told = self.told.lock().unwrap_or_else(PoisonError::into_inner);
        if told.is_none_or(|(at, _, _)| at.elapsed() >= FAR) {
            *told = Some((Instant::now(), done, total));
            self.emit(done, total, false);
        }
    }

    fn emit(&self, done: i64, total: i64, complete: bool) {
        let event = LiveEvent::Progress {
            file_id: self.file,
            done,
            total,
            upload: false,
            complete,
        };
        self.hub.emit(&mut self.hub.state(), event);
    }
}

impl Drop for Bar {
    /// Here or failed: the page takes the bar away.
    fn drop(&mut self) {
        let told = self.told.get_mut().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, _, total)) = *told {
            self.emit(total, total, true);
        }
    }
}

/// What the message of a voice file without a length is kept under.
fn unmeasured(file: i32) -> String {
    format!("unmeasured/{file}")
}

fn shown_folders(folders: &[Folder]) -> LiveEvent {
    LiveEvent::Folders {
        folders: folders.iter().map(Folder::shown).collect(),
    }
}

pub(crate) fn shown_media(media: &Media, caption: &str, once: bool) -> core::Media {
    core::Media {
        kind: media.kind,
        file_id: media.file,
        thumb_file_id: media.thumb,
        mini: media.mini.clone(),
        width: media.width,
        height: media.height,
        duration: media.duration,
        name: media.name.clone(),
        mime: media.mime.clone(),
        size: media.size,
        caption: caption.to_owned(),
        secret: once,
        spoiler: false,
        destruct: None,
        kept: false,
        waveform: media.waveform.clone(),
        destroyed: false,
        set_id: None,
        listened: false,
    }
}

/// One row per emoji, in the order they were first given.
fn shown_reactions(reactions: &[Reaction]) -> Vec<core::Reaction> {
    let mut rows: Vec<core::Reaction> = Vec::new();
    for reaction in reactions {
        match rows.iter_mut().find(|row| row.emoji == reaction.emoji) {
            Some(row) => {
                row.count += 1;
                row.chosen |= reaction.mine;
            }
            None => rows.push(core::Reaction {
                emoji: reaction.emoji.clone(),
                count: 1,
                chosen: reaction.mine,
                custom: None,
            }),
        }
    }
    rows
}

/// Reports made as one write ([`Hub::batch`]).
pub struct Batch<'a> {
    hub: &'a Hub,
    cell: &'a std::cell::RefCell<&'a mut State>,
}

impl Batch<'_> {
    pub fn chat(&self, id: &str, change: impl FnOnce(&mut Chat)) -> Result<()> {
        let mut state = self.cell.borrow_mut();
        let before = state.store.chat(id)?;
        let mut chat = before.clone().unwrap_or_else(|| Chat::new(id));
        change(&mut chat);
        if before.as_ref() == Some(&chat) {
            return Ok(());
        }
        state.store.put_chat(&chat)?;
        // One that is no longer in the list: a row with no place in it.
        if before.is_some_and(|before| before.listed()) && !chat.listed() {
            let mut preview = self.hub.preview(&state, &chat)?;
            "0".clone_into(&mut preview.order);
            self.hub.emit(&mut state, LiveEvent::Preview { preview });
            return Ok(());
        }
        self.hub.emit_preview(&mut state, &chat)
    }

    pub fn person(&self, id: &str, name: &str) -> Result<()> {
        if name.is_empty() {
            return Ok(());
        }
        self.cell.borrow().store.put_name(id, name)
    }

    pub fn file(&self, key: &str, name: &str, source: &serde_json::Value) -> Result<i32> {
        self.cell.borrow().store.file(key, &safe_name(name), source)
    }

    /// See [`Hub::message`] and [`Hub::old_message`].
    pub fn message(&self, message: Message, replaces: Option<&str>, live: bool) -> Result<()> {
        let hub = self.hub;
        let mut state = self.cell.borrow_mut();
        let state = &mut **state;
        let (chat, id) = (message.chat.clone(), message.id.clone());
        if state.store.gone(&chat, &id)? {
            return Ok(());
        }
        let known = state.store.message(&chat, &id)?;
        let temporary = match replaces {
            Some(old) if old != id => state.store.message(&chat, old)?,
            _ => None,
        };
        let mut message = message;
        // The sent file is already on this device: its copy stays in use.
        if let (Some(sent), Some(media)) = (
            temporary
                .as_ref()
                .or(known.as_ref())
                .and_then(|m| m.media.as_ref()),
            message.media.as_mut(),
        ) {
            *media = sent.clone();
        }
        message.expired |= known.as_ref().is_some_and(|known| known.expired);
        message.expires = known.as_ref().and_then(|m| m.expires).or(message.expires);
        message.pinned |= known.as_ref().is_some_and(|known| known.pinned);
        if temporary.is_none() && known.as_ref() == Some(&message) {
            return Ok(());
        }
        state.store.put_message(&message)?;
        if let Some(media) = &message.media {
            if media.kind == MediaKind::Voice && media.duration == 0 {
                let of = serde_json::json!([chat, id]).to_string();
                state.store.keep(&unmeasured(media.file), &of)?;
            }
        }
        if let Some(old) = &temporary {
            state.store.forget_message(&chat, &old.id)?;
        }
        let mut row = state.store.chat(&chat)?.unwrap_or_else(|| Chat::new(&chat));
        row.quiet = false;
        if live && message.at > row.date {
            row.date = message.at;
        }
        if live && message.outgoing && message.at > row.read_in {
            // Who writes has read.
            row.read_in = message.at;
            row.unread = 0;
        }
        state.store.put_chat(&row)?;
        let shown = hub.shown(state, &message)?;
        let chat_id = hub.page_id(&chat);
        if let Some(old) = temporary {
            hub.emit(
                state,
                LiveEvent::Sent {
                    chat_id,
                    old_id: old.id,
                    message: shown,
                },
            );
        } else if known.is_some() {
            // It came again, changed: under its own id, as sent anew.
            hub.emit(
                state,
                LiveEvent::Sent {
                    chat_id,
                    old_id: id,
                    message: shown,
                },
            );
        } else if live {
            hub.emit(
                state,
                LiveEvent::Message {
                    chat_id,
                    message: shown,
                },
            );
        } else {
            return Ok(());
        }
        hub.emit_preview(state, &row)
    }
}

#[cfg(all(test, feature = "testing"))]
mod tests {
    use super::*;

    #[test]
    fn where_others_find_the_account_is_told_once_and_kept() {
        let dir = std::env::temp_dir().join(format!("crm-kit-reach-{}", std::process::id()));
        let hub = Hub::for_test("a", &dir, "me").expect("a hub");
        assert_eq!(hub.reach(), Reach::default());
        let told = |hub: &Hub| {
            std::mem::take(&mut hub.state().events)
                .into_iter()
                .filter(|event| matches!(event, LiveEvent::Reach { .. }))
                .count()
        };
        told(&hub);
        let reach = Reach::by_username("@ann").with_number("+15550100");
        hub.know_reach(reach.clone()).expect("kept");
        hub.know_reach(reach.clone()).expect("kept");
        assert_eq!(told(&hub), 1);
        assert_eq!(hub.reach(), reach);
        drop(hub);
        let again = Hub::for_test("a", &dir, "me").expect("a hub");
        assert_eq!(again.reach(), reach, "known offline too");
        std::fs::remove_dir_all(&dir).expect("removed");
    }

    #[test]
    fn a_download_is_told_now_and_then_and_ends_once() {
        let dir = std::env::temp_dir().join(format!("crm-kit-bar-{}", std::process::id()));
        let hub = Hub::for_test("a", &dir, "me").expect("a hub");
        hub.state().events.clear();
        drop(hub.download_bar(1));
        assert!(hub.state().events.is_empty(), "nothing to show");
        let bar = hub.download_bar(1);
        bar.tell(10, 100);
        bar.tell(11, 100);
        drop(bar);
        let told: Vec<_> = std::mem::take(&mut hub.state().events)
            .into_iter()
            .filter_map(|event| match event {
                LiveEvent::Progress { done, complete, .. } => Some((done, complete)),
                _ => None,
            })
            .collect();
        assert_eq!(told, [(10, false), (100, true)]);
        std::fs::remove_dir_all(&dir).expect("removed");
    }

    #[test]
    fn a_voice_message_gets_its_length_from_its_file() {
        let dir = std::env::temp_dir().join(format!("crm-kit-length-{}", std::process::id()));
        let hub = Hub::for_test("a", &dir, "me").expect("a hub");
        let file = hub.file("voice", "voice.aac", &serde_json::json!("v"));
        let file = file.expect("a file");
        let message = Message {
            id: "1".into(),
            chat: "b".into(),
            at: 1,
            sender: "b".into(),
            media: Some(Media {
                kind: MediaKind::Voice,
                file,
                thumb: None,
                mini: None,
                width: 0,
                height: 0,
                duration: 0,
                name: String::new(),
                mime: "audio/aac".into(),
                size: 0,
                waveform: Vec::new(),
            }),
            ..Message::default()
        };
        hub.message(message, None).expect("kept");
        hub.state().events.clear();

        // Ten seconds of bare AAC: 431 frames of 20 bytes.
        let mut frame = vec![0xff, 0xf1, 4 << 2, 0, 20 >> 3, (20 & 7) << 5, 0];
        frame.resize(20, 0);
        let sound = frame.repeat(431);
        hub.put_file(file, &sound).expect("written");
        let length = || {
            let message = hub.find_message("b", "1").expect("read").expect("there");
            message.media.expect("a file").duration
        };
        assert_eq!(length(), 10);
        let told = std::mem::take(&mut hub.state().events);
        assert!(matches!(
            told.iter().collect::<Vec<_>>()[..],
            [LiveEvent::Sent { old_id, message, .. }]
                if old_id == "1" && message.media.as_ref().is_some_and(|m| m.duration == 10)
        ));
        // Once is enough.
        hub.put_file(file, &frame).expect("written");
        assert_eq!(length(), 10);
        assert!(hub.state().events.is_empty());
        std::fs::remove_dir_all(&dir).expect("removed");
    }
}
