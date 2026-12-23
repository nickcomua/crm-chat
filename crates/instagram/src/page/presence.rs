//! "Active now" for the page: who of the private chats is, and whether this
//! account shows as it.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use crm_chat_core as core;
use tokio::sync::Notify;
use tokio::time::Instant;

use super::list::Reading;
use super::{local, lock, namespaced, Accounts, ChatKind, Live};
use crate::presence::{Seen, Setting, Told};
use crate::{Client, Error};

/// The pause before the stream is opened, and before it is opened again,
/// twice as long each time it fails, up to the longest.
const SOON: Duration = Duration::from_secs(1);
const LONGEST: Duration = Duration::from_secs(15 * 60);
/// How often the page names the people it watches again.
const AGAIN: Duration = Duration::from_secs(150);

#[derive(Default)]
pub(super) struct Activity {
    state: Mutex<State>,
    /// Something was asked for that the stream does not know yet.
    asked: Notify,
}

#[derive(Default)]
struct State {
    /// The person has the app in front of them, and is no ghost.
    online: bool,
    /// Whom the page asked for, by the ids messages know them by.
    watched: HashSet<String>,
    seen: HashMap<String, Seen>,
    /// Why nothing is told of anybody.
    untold: Option<core::Presence>,
}

impl State {
    /// Nothing is opened before the page asks for someone or the person is
    /// to be shown.
    fn wanted(&self) -> bool {
        self.online || !self.watched.is_empty()
    }

    fn of(&self, user: &str) -> core::Presence {
        match self.seen.get(user) {
            Some(Seen { active: true, .. }) => core::Presence::Online,
            Some(Seen {
                last: Some(last), ..
            }) => core::Presence::Offline {
                was_online: i32::try_from(*last).unwrap_or(i32::MAX),
            },
            _ => self.untold.clone().unwrap_or(core::Presence::Hidden),
        }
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
        // Whether the account's activity status is off is asked once.
        let mut on = false;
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
            match stream(&live, &client, &mut on).await {
                Ok(End::Off) => return,
                Ok(End::Again) => pause = SOON,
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

enum End {
    /// The account's activity status is off: nothing is told or shown.
    Off,
    /// To be opened again.
    Again,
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
/// a word.
async fn stream(live: &Weak<Live>, client: &Client, on: &mut bool) -> Result<End, Error> {
    if !*on {
        let untold = match client.activity_setting().await? {
            Setting::On => None,
            Setting::Off => Some(core::Presence::Off),
            Setting::Unread => Some(core::Presence::Unread),
        };
        if let Some(untold) = untold {
            if let Some(account) = live.upgrade() {
                account.nobody_told(untold);
            }
            return Ok(End::Off);
        }
    }
    *on = true;
    let Some(activity) = live.upgrade().map(|account| account.activity.clone()) else {
        return Ok(End::Again);
    };
    let online = lock(&activity.state).online;
    let mut stream = client.presences(online).await?;
    let mut said = false;
    let mut watching = HashSet::new();
    let mut named = Instant::now();
    let mut any = false;
    let mut opened = false;
    loop {
        // What is asked for is looked at before each wait: `asked` may have
        // been told of it while this was busy.
        let (online, watched) = {
            let state = lock(&activity.state);
            (state.online, state.watched.clone())
        };
        if online && !stream.tells() {
            return Ok(End::Again);
        }
        // The gateway takes changes once it has started the stream.
        if stream.started() {
            if !opened {
                opened = true;
                diag!(
                    "the activity stream opened, telling of this account: {}",
                    stream.tells()
                );
            }
            if online != said {
                stream.say_active(online).await?;
                diag!("said to be active: {online}");
                said = online;
            }
            if !watched.is_empty() && (watched != watching || named.elapsed() > AGAIN) {
                stream.watch(&watched).await?;
                diag!("{} people are asked for", watched.len());
                watching = watched;
                named = Instant::now();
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
                    return Ok(End::Again);
                };
                for told in told {
                    any = true;
                    let active = told.seen.iter().filter(|seen| seen.active).count();
                    let (named, there) = lock(&activity.state).asked_for(&told);
                    diag!(
                        "told of {} people, {active} active, the whole list: {}; \
                         of those asked for {named}, {there} active",
                        told.seen.len(),
                        told.all
                    );
                    account.saw(told);
                }
            }
            Ok(None) | Err(_) if any => return Ok(End::Again),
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

    /// Nothing will be told of anybody: whoever was asked for shows why.
    fn nobody_told(&self, why: core::Presence) {
        let asked: Vec<String> = {
            let mut state = lock(&self.activity.state);
            state.untold = Some(why);
            state.watched.iter().cloned().collect()
        };
        self.tell_status(&asked);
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
        if let Some(why) = lock(&live.activity.state).untold.clone() {
            return Ok(why);
        }
        if person.is_empty() {
            person = live.messaging_id(chat, &user).await;
        }
        if person.is_empty() {
            return Ok(core::Presence::Hidden);
        }
        let mut state = lock(&live.activity.state);
        let known = state.of(&person);
        if state.watched.insert(person) {
            live.activity.asked.notify_one();
        }
        Ok(known)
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
