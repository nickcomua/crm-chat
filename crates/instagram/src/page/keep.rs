//! Keeping an account connected: one client for as long as it works, a new
//! live session from where the last one stopped whenever it drops.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Weak};
use std::time::Duration;

use crm_chat_core as core;
use crm_chat_network::pace::{action_text, Pace};
use tokio::sync::mpsc;
use tokio::time::Instant;

use super::list::read_older;
use super::{lock, Connected, Live, Opener, Start, LOGGED_OUT, RETRY_FIRST, RETRY_LAST, STABLE};
use crate::client::forget_page;
use crate::model::{self, Connection};
use crate::store::write_private;
use crate::{Client, Error};

/// How long a new live session may take to bring what came while there was
/// none, before the account counts as connected all the same.
const CATCH_UP: Duration = Duration::from_secs(5);
/// After this many refusals in a row the page's own tokens are doubted,
/// and Instagram's page is loaded again, if it may be.
const DOUBT_AFTER: u32 = 5;
/// The longest sleep before the device's clock is looked at again.
const NAP: Duration = Duration::from_secs(60);

/// How a connection attempt or session ended.
enum Ended {
    /// Instagram turned the session down.
    LoggedOut(Error),
    /// The network, or Instagram for now: try again.
    Failed(Error),
    /// Instagram wants the person to do something first, on this page.
    Asked(String),
    /// Nothing asked Instagram: its page would have to be loaded, and was
    /// not long ago.
    TooSoon,
    /// Instagram cannot continue from the position kept.
    Lost,
    /// The live session closed.
    Dropped,
    /// The device's network may have changed (`network_changed`): a new
    /// live session starts at once.
    Restarted,
}

fn ended(error: Error) -> Ended {
    match error {
        Error::LoggedOut(_) | Error::Session(_) => Ended::LoggedOut(error),
        Error::Checkpoint(page) => Ended::Asked(page),
        other => Ended::Failed(other),
    }
}

/// Connects the account (unless `connected` already did), passes its live
/// changes on, and connects again whenever that fails or drops, however
/// long the network is away. Ends when Instagram has turned the session
/// down, or with `live`.
///
/// A connection that drops costs one new socket: the client stays, and the
/// live session continues from the position kept with the chat list. A new
/// start of the app goes on from the page the last one kept, too.
/// Instagram's page is loaded again (a full reload) only when that stopped
/// working or is a day old, and by itself once an hour at most (`Pacer`).
pub(super) async fn keep_open(live: Weak<Live>, open: Opener, connected: Option<Connected>) {
    let mut wait = RETRY_FIRST;
    let mut client = connected.map(|(client, _)| client);
    let mut failures = 0;
    let mut lost = false;
    loop {
        // Nothing is asked of Instagram while it waits for the person.
        rest_while_asked(&live).await;
        let opened = Instant::now();
        let end = session(&live, &open, &mut client).await;
        let Some(account) = live.upgrade() else {
            return;
        };
        account.disconnected();
        // A client whose page is a day old makes no new connection.
        if client
            .as_ref()
            .is_some_and(|client| !client.fresh(account.pacer.now()))
            && account.pacer.look(Pace::reload_in).is_zero()
        {
            client = None;
        }
        // A connection that keeps dropping right away is tried ever more
        // rarely; a changed network is tried at once.
        if opened.elapsed() > STABLE {
            wait = RETRY_FIRST;
            failures = 0;
            lost = false;
        }
        let mut next = core::Connection::WaitingForNetwork;
        match end {
            // Maybe only the page's tokens: one more full reload makes sure.
            Ended::LoggedOut(error @ Error::LoggedOut(_))
                if account.pacer.change(Pace::doubt_logout) =>
            {
                diag!("the login was refused: making sure");
                client = None;
                forget_page(&account.dir);
                *lock(&account.problem) = Some(error.to_string());
                next = core::Connection::Connecting;
                wait = RETRY_FIRST;
            }
            Ended::LoggedOut(error) => {
                tracing::warn!("instagram: logged out: {error}");
                diag!("logged out: {}", error.kind());
                // Instagram turned the session down: later starts do not
                // try it again either. A session file gone is not that.
                if matches!(error, Error::LoggedOut(_)) {
                    if let Err(error) = write_private(&account.dir.join(LOGGED_OUT), b"") {
                        tracing::warn!("instagram: {error}");
                    }
                }
                *lock(&account.problem) = Some(error.to_string());
                account.trouble(String::new(), None);
                account.connection(core::Connection::LoggedOut);
                return;
            }
            Ended::Asked(page) => {
                diag!("Instagram wants the person first: the account is paused");
                account.pacer.change(|pace, now| pace.stop(now, &page));
                client = None;
                forget_page(&account.dir);
                continue;
            }
            Ended::Restarted => continue,
            Ended::TooSoon => {
                diag!("Instagram's page was loaded not long ago: waiting");
                account.trouble(
                    "Instagram stopped working with this connection. The app starts a new one \
                     within the hour, or when you try again."
                        .into(),
                    None,
                );
                account.connection(core::Connection::WaitingForNetwork);
                drop(account);
                rest(&live, Pace::reload_in).await;
                continue;
            }
            Ended::Lost => {
                diag!("Instagram cannot continue: the newest chats are read again");
                account.forget_position();
                if !std::mem::replace(&mut lost, true) {
                    continue;
                }
            }
            Ended::Failed(error) => {
                tracing::warn!("instagram: connection: {error}");
                diag!("the connection failed: {}", error.kind());
                // Out of reach says nothing about the page.
                let doubted = match error {
                    Error::Protocol(_) if account.position().is_some() => {
                        // Maybe the position is what Instagram does not take.
                        account.forget_position();
                        false
                    }
                    Error::Protocol(_) => true,
                    Error::Status { .. } => {
                        failures += 1;
                        failures >= DOUBT_AFTER
                    }
                    _ => false,
                };
                // While its page may not be loaded, the client goes on
                // trying as it is.
                if doubted && account.pacer.look(Pace::reload_in).is_zero() {
                    client = None;
                    forget_page(&account.dir);
                    failures = 0;
                }
                // It stays paused until Instagram itself says otherwise.
                let page = account
                    .pacer
                    .look(|pace, _| pace.action().map(|action| action.page.clone()));
                if let Some(page) = page {
                    account.pacer.change(|pace, now| match error {
                        Error::Http(_) => pace.look_failed(now),
                        _ => pace.stop(now, &page),
                    });
                    client = None;
                    continue;
                }
                let text = match &error {
                    Error::Http(_) => String::new(),
                    error => format!("{} The app keeps trying.", error.for_person()),
                };
                account.trouble(text, None);
                *lock(&account.problem) = Some(error.to_string());
            }
            Ended::Dropped => diag!("the live session dropped"),
        }
        account.connection(next);
        let restart = account.restart.clone();
        let pause = wait / account.haste;
        drop(account);
        tokio::select! {
            () = tokio::time::sleep(pause) => {}
            () = restart.notified() => {}
        }
        wait = (wait * 2).min(RETRY_LAST);
    }
}

/// Waits until `due` says it is time, by the device's clock (which goes on
/// while the device sleeps). The person's "try again" makes it time.
async fn rest(live: &Weak<Live>, due: impl Fn(&Pace, i64) -> Duration) {
    loop {
        let Some(account) = live.upgrade() else {
            return;
        };
        // Heard from here on: nobody asks between the look at the clock and
        // the wait.
        let restart = account.restart.clone();
        let restarted = restart.notified();
        let left = account.pacer.look(&due);
        if left.is_zero() {
            return;
        }
        let nap = left.min(NAP) / account.haste;
        drop(account);
        tokio::select! {
            () = tokio::time::sleep(nap) => {}
            () = restarted => {}
        }
    }
}

/// While Instagram wants the person to do something on its page, the
/// account says so and holds still until it is time to look again.
async fn rest_while_asked(live: &Weak<Live>) {
    let Some(account) = live.upgrade() else {
        return;
    };
    let page = account
        .pacer
        .look(|pace, _| pace.action().map(|action| action.page.clone()));
    let Some(page) = page else {
        return;
    };
    account.trouble(action_text("Instagram"), Some(page));
    account.connection(core::Connection::ActionRequired);
    drop(account);
    rest(live, |pace, now| pace.look_in(now).unwrap_or_default()).await;
    if let Some(account) = live.upgrade() {
        account.pacer.change(|pace, _| pace.look_begins());
    }
}

/// A client from the page kept, or from one loaded now if that may be.
async fn reach(live: &Weak<Live>, open: &Opener) -> Result<Arc<Client>, Ended> {
    let Some(account) = live.upgrade() else {
        return Err(Ended::Dropped);
    };
    let dir = account.dir.clone();
    // The next client starts from the login as saved now; one still in use by
    // a command must not write an older one over what it saves.
    account.retire_client();
    // Looking whether what Instagram asked for is done is a page load, and
    // has its own pauses.
    let looking = account.pacer.look(|pace, _| pace.action().is_some());
    if !looking {
        let kept = open(dir.clone(), Start::Kept(account.pacer.now())).await;
        if let Some((client, viewer)) = kept.map_err(ended)? {
            account.identify(&viewer);
            return Ok(client);
        }
        if !account.pacer.look(Pace::reload_in).is_zero() {
            return Err(Ended::TooSoon);
        }
        account.connection(core::Connection::Connecting);
    }
    let load = Start::Load(account.pacer.now());
    drop(account);
    let loaded = open(dir, load).await;
    let Some(account) = live.upgrade() else {
        return Err(Ended::Dropped);
    };
    match loaded {
        Ok(Some((client, viewer))) => {
            account.pacer.change(|pace, now| {
                pace.reloaded(now, true);
                pace.go_on(now);
            });
            account.identify(&viewer);
            Ok(client)
        }
        Ok(None) => Err(Ended::Dropped),
        Err(error) => {
            if error.answered() {
                account.pacer.change(|pace, now| {
                    pace.reloaded(now, false);
                    if matches!(error, Error::LoggedOut(_)) {
                        pace.go_on(now);
                    }
                });
            }
            Err(ended(error))
        }
    }
}

/// One connection, from connecting to its end. `kept` is the client of the
/// last one, or the one this makes.
async fn session(live: &Weak<Live>, open: &Opener, kept: &mut Option<Arc<Client>>) -> Ended {
    let client = match kept {
        Some(client) => client.clone(),
        None => match reach(live, open).await {
            Ok(client) => kept.insert(client).clone(),
            Err(end) => return end,
        },
    };
    let Some(account) = live.upgrade() else {
        return Ended::Dropped;
    };
    account.connection(core::Connection::Updating);
    account.teach(&client);
    // Without a position the newest chats are read. Each chat's date before
    // that: what the chats the page has open missed meanwhile comes once
    // the client serves commands. With one, the live session brings it.
    let before = match account.position() {
        Some(_) => None,
        None => match account.read_newest(&client).await {
            Ok(before) => Some(before),
            Err(error) => return ended(error),
        },
    };
    let Some(position) = account.position() else {
        return Ended::Failed(Error::Protocol(
            "the chat list names no place to continue from".into(),
        ));
    };
    drop(account);
    let mut stream = match client.live_from(position).await {
        Ok(stream) => stream,
        Err(error) => return ended(error),
    };
    let Some(account) = live.upgrade() else {
        return Ended::Dropped;
    };
    account.serve(client.clone());
    // The push address, when it changed since Instagram was last told.
    crate::push::on_connect(account.dir.clone(), client.clone());
    let (restart, cut) = (account.restart.clone(), account.cut.clone());
    drop(account);
    let restarted = restart.notified();
    tokio::pin!(restarted);
    restarted.as_mut().enable();
    let cut = cut.notified();
    tokio::pin!(cut);
    cut.as_mut().enable();
    if let (Some(before), Some(account)) = (before, live.upgrade()) {
        account.catch_up(&client, &before).await;
    }
    let (failed, mut failures) = mpsc::unbounded_channel();
    let _older = read_older(live.clone(), client.clone(), failed);
    let _typing = super::typing::listen(live.clone(), client.clone());
    let _presence = super::presence::follow(live.clone(), client.clone());
    let caught_up = tokio::time::sleep(CATCH_UP);
    tokio::pin!(caught_up);
    let mut ready = false;
    loop {
        let next = {
            // Never given up halfway: it may have taken changes off the
            // socket already.
            let next = client.updates(&mut stream);
            tokio::pin!(next);
            loop {
                tokio::select! {
                    next = &mut next => break Ok(next),
                    () = &mut restarted => break Err(Ended::Restarted),
                    () = &mut cut => break Err(Ended::Dropped),
                    page = client.asked() => break Err(Ended::Asked(page)),
                    Some(error) = failures.recv() => break Err(ended(error)),
                    () = &mut caught_up, if !ready => {
                        ready = true;
                        if let Some(account) = live.upgrade() {
                            account.connection(core::Connection::Ready);
                        }
                    }
                }
            }
        };
        let next = match next {
            Ok(next) => next,
            // Cut: gone without a goodbye, the socket dropped, not closed.
            Err(Ended::Dropped) => return Ended::Dropped,
            Err(end) => {
                stream.close().await;
                return end;
            }
        };
        let Some(account) = live.upgrade() else {
            stream.close().await;
            return Ended::Dropped;
        };
        match next {
            Ok(Some(events)) => {
                let (mut lost, mut caught) = (false, false);
                account.applying.store(true, Ordering::Release);
                for event in events {
                    if let model::LiveEvent::Connection { state } = &event {
                        lost |= *state == Connection::Waiting;
                        caught |= *state == Connection::Ready;
                    }
                    let page = account.apply(&client, event).await;
                    account.push(page);
                }
                // Only once they are in the list: what is not applied
                // comes again.
                account.reached(stream.seq_id());
                if lost {
                    stream.close().await;
                    return Ended::Lost;
                }
                if caught && !ready {
                    ready = true;
                    account.connection(core::Connection::Ready);
                }
            }
            Ok(None) => return Ended::Dropped,
            Err(error) => {
                stream.close().await;
                return ended(error);
            }
        }
    }
}
