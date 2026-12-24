//! "Active now" for the page: who of the private chats is, and whether this
//! account shows as it.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use crm_chat_core as core;
use tokio::sync::Notify;
use tokio::time::Instant;

use super::list::Reading;
use super::{local, lock, namespaced, shown, Accounts, ChatKind, Live};
use crate::presence::{Seen, Setting, Told};
use crate::{Client, Error};

/// The pause before the stream is opened, and before it is opened again,
/// twice as long each time it fails, up to the longest.
const SOON: Duration = Duration::from_secs(1);
const LONGEST: Duration = Duration::from_secs(15 * 60);
/// How often the page names the people it watches again.
const AGAIN: Duration = Duration::from_secs(150);
/// The least time between two askings because a chat was opened. The page
/// asks at every opening, a second after the last of them; here somebody who
/// goes through their chats asks no oftener than this.
const AT_LEAST: Duration = Duration::from_secs(30);
/// How long the gateway may take to hear that this account goes.
const GOODBYE: Duration = Duration::from_secs(1);

/// The number the log knows the accounts kept under `root` by, in the order
/// they were first opened here: a test run holds two sides at once, and no
/// id or name goes into the log.
pub(super) fn number(root: &Path) -> usize {
    static ROOTS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
    let mut roots = lock(&ROOTS);
    if let Some(at) = roots.iter().position(|known| known == root) {
        return at + 1;
    }
    roots.push(root.to_owned());
    roots.len()
}

#[derive(Default)]
pub(super) struct Activity {
    state: Mutex<State>,
    /// Something was asked for that the stream does not know yet.
    asked: Notify,
    /// The stream has said that this account goes, or cannot.
    left: Notify,
}

impl Activity {
    /// The app closes the account: Instagram is told that it is no longer
    /// active, when it was told that it is.
    pub(super) async fn leave(&self) {
        lock(&self.state).leaving = true;
        self.asked.notify_one();
        let gone = async {
            while lock(&self.state).shown {
                self.left.notified().await;
            }
        };
        // A little more than the stream itself waits.
        let _ = tokio::time::timeout(GOODBYE * 3 / 2, gone).await;
    }
}

/// Held as long as a stream is open, however it ends: with it goes what it
/// said of this account.
struct Open(Arc<Activity>);

impl Drop for Open {
    fn drop(&mut self) {
        lock(&self.0.state).shown = false;
        self.0.left.notify_one();
    }
}

#[derive(Default)]
struct State {
    /// The person has the app in front of them, and is no ghost.
    online: bool,
    /// Instagram was told that this account is active, over the stream that
    /// is open.
    shown: bool,
    /// The account is being closed: no stream is opened any more.
    leaving: bool,
    /// Whom the page asked for, by the ids messages know them by.
    watched: HashSet<String>,
    /// When Instagram was last asked for them; none when it is to be asked
    /// now.
    named: Option<Instant>,
    seen: HashMap<String, Seen>,
    /// The account's activity status, once Instagram said.
    setting: Option<Setting>,
    /// The chats the page asked about while nothing was told of anybody:
    /// whom to ask for in them was not found out.
    unsought: HashSet<String>,
}

impl State {
    /// Nothing is opened before the page asks for someone or the person is
    /// to be shown, nor while the account's activity status is off.
    fn wanted(&self) -> bool {
        !self.leaving && (self.online || !self.watched.is_empty()) && self.untold().is_none()
    }

    /// Why nothing is told of anybody.
    fn untold(&self) -> Option<core::Presence> {
        match self.setting? {
            Setting::On => None,
            Setting::Off => Some(core::Presence::Off),
            Setting::Unread => Some(core::Presence::Unread),
        }
    }

    fn of(&self, user: &str) -> core::Presence {
        match self.seen.get(user) {
            Some(Seen { active: true, .. }) => core::Presence::Online,
            Some(Seen {
                last: Some(last), ..
            }) => core::Presence::Offline {
                was_online: i32::try_from(*last).unwrap_or(i32::MAX),
            },
            _ => self.untold().unwrap_or(core::Presence::Hidden),
        }
    }

    /// A chat was opened with somebody asked for before: they are asked for
    /// again, unless that was only just done. True when it is to be done.
    fn ask_again(&mut self) -> bool {
        let due = self.named.is_some_and(|at| at.elapsed() >= AT_LEAST);
        if due {
            self.named = None;
        }
        due
    }

    /// How many of those asked for `told` names, and how many are active.
    fn asked_for(&self, told: &Told) -> (usize, usize) {
        let named = told
            .seen
            .iter()
            .filter(|seen| self.watched.contains(&seen.user));
        let active = named.clone().filter(|seen| seen.active).count();
        (named.count(), active)
    }
}

/// Keeps the stream for as long as the answer is held. A chat client works
/// without it: its failures end nothing else.
pub(super) fn follow(live: Weak<Live>, client: Arc<Client>) -> Reading {
    Reading(tokio::spawn(async move {
        let mut pause = SOON;
        loop {
            if !wanted(&live).await {
                return;
            }
            let Some(account) = live.upgrade() else {
                return;
            };
            let paced = account.pause(pause);
            drop(account);
            tokio::time::sleep(paced).await;
            match stream(&live, &client).await {
                Ok(()) => pause = SOON,
                // The session's own socket says it to the person.
                Err(Error::LoggedOut(_) | Error::Checkpoint(_)) => return,
                Err(error) => {
                    diag!("listening for who is active: {}", error.kind());
                    pause = (pause * 2).min(LONGEST);
                }
            }
            if let Some(account) = live.upgrade() {
                // Nobody would say that they went.
                account.nobody_active();
            }
        }
    }))
}

/// Waits until the stream is of use; false once the account is gone.
async fn wanted(live: &Weak<Live>) -> bool {
    loop {
        let Some(account) = live.upgrade() else {
            return false;
        };
        let activity = account.activity.clone();
        drop(account);
        let asked = activity.asked.notified();
        if lock(&activity.state).wanted() {
            return true;
        }
        asked.await;
    }
}

/// One stream, from its opening to its end: an error when it ended without
/// a word. None is opened while the account's activity status is off.
async fn stream(live: &Weak<Live>, client: &Client) -> Result<(), Error> {
    let Some(account) = live.upgrade() else {
        return Ok(());
    };
    let activity = account.activity.clone();
    let of = number(account.dir.parent().unwrap_or(&account.dir));
    drop(account);
    // Whether it is off is asked once; the settings say when it changes.
    let known = lock(&activity.state).setting;
    if known.is_none() {
        let read = client.activity_setting().await?;
        if let Some(account) = live.upgrade() {
            account.setting_read(read);
        }
    }
    let online = {
        let state = lock(&activity.state);
        if state.untold().is_some() {
            return Ok(());
        }
        state.online
    };
    let mut stream = client.presences(online).await?;
    let _open = Open(activity.clone());
    let mut watching = HashSet::new();

    let mut any = false;
    let mut opened = false;
    loop {
        // What is asked for is looked at before each wait: `asked` may have
        // been told of it while this was busy.
        let (online, said, leaving, watched, due) = {
            let state = lock(&activity.state);
            if state.untold().is_some() {
                // Turned off meanwhile.
                return Ok(());
            }
            let watched = state.watched.clone();
            let due = state.named.is_none_or(|at| at.elapsed() > AGAIN);
            (state.online, state.shown, state.leaving, watched, due)
        };
        if leaving {
            if said {
                let taken = stream.leave(GOODBYE).await?;
                diag!("side {of}: said to be gone, and the gateway took it: {taken}");
            }
            return Ok(());
        }
        if online && !stream.tells() {
            return Ok(());
        }
        // The gateway takes changes once it has started the stream.
        if stream.started() {
            if !opened {
                opened = true;
                diag!(
                    "side {of}: the activity stream opened, telling of this account: {}",
                    stream.tells()
                );
            }
            if online != said {
                stream.say_active(online).await?;
                diag!("side {of}: said to be active: {online}");
                lock(&activity.state).shown = online;
            }
            if !watched.is_empty() && (watched != watching || due) {
                stream.watch(&watched).await?;
                diag!("side {of}: {} people are asked for", watched.len());
                watching = watched;
                lock(&activity.state).named = Some(Instant::now());
            }
        }
        let came = tokio::select! {
            came = stream.receive() => came,
            () = activity.asked.notified() => continue,
        };
        let told = match came {
            Ok(came) => stream.take(came).await,
            Err(error) => Err(error),
        };
        match told {
            Ok(Some(told)) => {
                let Some(account) = live.upgrade() else {
                    return Ok(());
                };
                for told in told {
                    any = true;
                    let active = told.seen.iter().filter(|seen| seen.active).count();
                    let (named, there) = lock(&activity.state).asked_for(&told);
                    diag!(
                        "side {of}: told of {} people, {active} active, the whole list: {}; \
                         of those asked for {named}, {there} active",
                        told.seen.len(),
                        told.all
                    );
                    account.saw(told);
                }
            }
            Ok(None) | Err(_) if any => return Ok(()),
            Ok(None) => return Err(Error::Http("the stream closed".into())),
            Err(error) => return Err(error),
        }
    }
}

impl Live {
    /// The private chat's person: their user id, and the id messages know
    /// them by ("" when the list does not say).
    fn person_in(&self, chat: &str) -> Option<(String, String)> {
        let overview = lock(&self.overview);
        let mut chats = overview.chats.iter();
        let chat = chats.find(|row| row.id == chat && row.kind != ChatKind::Group)?;
        let person = chat.members.first()?;
        Some((person.id.clone(), person.interop.clone()))
    }

    /// The id messages know someone of a chat by, which a list kept by an
    /// earlier version lacks: from the chat then, and kept in the list.
    async fn messaging_id(&self, chat: &str, user: &str) -> String {
        let Ok(client) = self.client() else {
            return String::new();
        };
        let interop = client.interop_of(chat, user).await.unwrap_or_default();
        if interop.is_empty() {
            diag!("who is active: a chat does not say whom to ask for");
        } else {
            let mut overview = lock(&self.overview);
            let members = overview.chats.iter_mut().flat_map(|chat| &mut chat.members);
            for member in members.filter(|member| member.id == user) {
                member.interop.clone_from(&interop);
            }
        }
        interop
    }

    fn saw(&self, told: Told) {
        let mut changed = Vec::new();
        {
            let mut state = lock(&self.activity.state);
            if told.all {
                // Those the page asked for are told of besides the list.
                let State { seen, watched, .. } = &mut *state;
                let still: HashSet<&String> = told.seen.iter().map(|seen| &seen.user).collect();
                seen.retain(|user, _| {
                    let kept = watched.contains(user) || still.contains(user);
                    if !kept {
                        changed.push(user.clone());
                    }
                    kept
                });
            }
            for seen in told.seen {
                let before = state.of(&seen.user);
                let user = seen.user.clone();
                state.seen.insert(user.clone(), seen);
                if state.of(&user) != before {
                    changed.push(user);
                }
            }
        }
        self.tell_status(&changed);
    }

    /// What Instagram answered to the first asking, unless the setting was
    /// changed here meanwhile.
    fn setting_read(&self, read: Setting) {
        if lock(&self.activity.state).setting.is_none() {
            self.setting_is(read);
        }
    }

    /// The account's activity status is this from now on: whoever was asked
    /// for shows why nothing is told of them, or no longer does.
    fn setting_is(&self, setting: Setting) {
        let asked: Vec<String> = {
            let mut state = lock(&self.activity.state);
            if state.setting.replace(setting) == Some(setting) {
                return;
            }
            if state.untold().is_some() {
                state.seen.clear();
            }
            state.watched.iter().cloned().collect()
        };
        self.tell_status(&asked);
        self.activity.asked.notify_one();
    }

    /// As if everybody had been asked for this long ago.
    #[cfg(test)]
    pub(super) fn asked_ago(&self, ago: Duration) {
        lock(&self.activity.state).named = Instant::now().checked_sub(ago);
    }

    fn nobody_active(&self) {
        let mut changed = Vec::new();
        lock(&self.activity.state).seen.retain(|user, seen| {
            if seen.active {
                changed.push(user.clone());
            }
            !seen.active
        });
        self.tell_status(&changed);
    }

    fn tell_status(&self, people: &[String]) {
        let chats: Vec<(String, String)> = {
            let overview = lock(&self.overview);
            let private = overview
                .chats
                .iter()
                .filter(|chat| chat.kind != ChatKind::Group);
            let of = private.filter_map(|chat| {
                let person = &chat.members.first()?.interop;
                people
                    .contains(person)
                    .then(|| (chat.id.clone(), person.clone()))
            });
            of.collect()
        };
        for (chat, person) in chats {
            let status = lock(&self.activity.state).of(&person);
            self.push(Some(core::LiveEvent::Status {
                chat_id: namespaced(&self.id, &chat),
                status,
            }));
        }
    }
}

impl Accounts {
    /// Whether a private chat's person is active, as far as is known; what
    /// is found out comes as an event.
    pub async fn presence(&self, id: &str, chat_id: &str) -> Result<core::Presence, String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        let Some((user, mut person)) = live.person_in(chat) else {
            return Ok(core::Presence::Hidden);
        };
        // Nothing is told of anybody: no need to find out whom to ask for.
        if person.is_empty() {
            let mut state = lock(&live.activity.state);
            if let Some(why) = state.untold() {
                state.unsought.insert(chat.to_owned());
                return Ok(why);
            }
        }
        if person.is_empty() {
            person = live.messaging_id(chat, &user).await;
        }
        if person.is_empty() {
            return Ok(core::Presence::Hidden);
        }
        let mut state = lock(&live.activity.state);
        let known = state.of(&person);
        if state.watched.insert(person) || state.ask_again() {
            live.activity.asked.notify_one();
        }
        Ok(known)
    }

    /// Whether the account shows when it is active, to those Instagram lets
    /// see it, and sees it of others.
    pub(crate) async fn activity_shown(&self, id: &str) -> Result<bool, String> {
        let live = self.live(id).await?;
        let setting = live.client()?.activity_setting().await.map_err(shown)?;
        live.setting_is(setting);
        match setting {
            Setting::On => Ok(true),
            Setting::Off => Ok(false),
            Setting::Unread => Err("Whether your online status is on could not be read".into()),
        }
    }

    pub(crate) async fn show_activity(&self, id: &str, on: bool) -> Result<(), String> {
        let live = self.live(id).await?;
        let set = live.client()?.set_activity_setting(on).await;
        set.map_err(shown)?;
        live.setting_is(if on { Setting::On } else { Setting::Off });
        if !on {
            return Ok(());
        }
        let unsought = std::mem::take(&mut lock(&live.activity.state).unsought);
        for chat in unsought {
            let chat_id = namespaced(id, &chat);
            let status = self.presence(id, &chat_id).await?;
            live.push(Some(core::LiveEvent::Status { chat_id, status }));
        }
        Ok(())
    }

    /// Whether this account shows as active.
    pub async fn set_online(&self, id: &str, online: bool) -> Result<(), String> {
        let live = self.live(id).await?;
        let mut state = lock(&live.activity.state);
        if state.online != online {
            state.online = online;
            live.activity.asked.notify_one();
        }
        Ok(())
    }
}
