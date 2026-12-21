//! Keeping an account connected: one client for as long as it works, a new
//! live session from where the last one stopped whenever it drops.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Weak};
use std::time::Duration;

use crm_chat_core as core;
use tokio::sync::mpsc;
use tokio::time::Instant;

use super::list::read_older;
use super::{lock, Connected, Live, Opener, LOGGED_OUT, RETRY_FIRST, RETRY_LAST, STABLE};
use crate::model::{self, Connection};
use crate::store::write_private;
use crate::{Client, Error};

/// How long a new live session may take to bring what came while there was
/// none, before the account counts as connected all the same.
const CATCH_UP: Duration = Duration::from_secs(5);
/// After this many failures in a row the page's own tokens are doubted,
/// and Instagram's page is loaded again.
const DOUBT_AFTER: u32 = 5;

/// How a connection attempt or session ended.
enum Ended {
    /// Instagram turned the session down.
    LoggedOut(Error),
    /// The network, or Instagram for now: try again.
    Failed(Error),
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
        other => Ended::Failed(other),
    }
}

/// Connects the account (unless `connected` already did), passes its live
/// changes on, and connects again whenever that fails or drops, however
/// long the network is away. Ends when Instagram has turned the session
/// down, or with `live`.
///
/// A connection that drops costs one new socket: the client stays, and the
/// live session continues from the position kept with the chat list.
/// Instagram's page is loaded again only when the client stopped working.
pub(super) async fn keep_open(live: Weak<Live>, open: Opener, connected: Option<Connected>) {
    let mut wait = RETRY_FIRST;
    let mut client = connected.map(|(client, _)| client);
    let mut failures = 0;
    let mut lost = false;
    loop {
        let opened = Instant::now();
        let end = session(&live, &open, &mut client).await;
        let Some(account) = live.upgrade() else {
            return;
        };
        account.set_client(None);
        // A connection that keeps dropping right away is tried ever more
        // rarely; a changed network is tried at once.
        if opened.elapsed() > STABLE {
            wait = RETRY_FIRST;
            failures = 0;
            lost = false;
        }
        match end {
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
                account.connection(core::Connection::LoggedOut);
                return;
            }
            Ended::Restarted => continue,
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
                failures += 1;
                if matches!(error, Error::Protocol(_)) && account.position().is_some() {
                    // Maybe the position is what Instagram does not take.
                    account.forget_position();
                } else if matches!(error, Error::Protocol(_)) || failures >= DOUBT_AFTER {
                    client = None;
                    failures = 0;
                }
                *lock(&account.problem) = Some(error.to_string());
            }
            Ended::Dropped => diag!("the live session dropped"),
        }
        account.connection(core::Connection::WaitingForNetwork);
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

/// One connection, from connecting to its end. `kept` is the client of the
/// last one, or the one this makes.
async fn session(live: &Weak<Live>, open: &Opener, kept: &mut Option<Arc<Client>>) -> Ended {
    let client = match kept {
        Some(client) => client.clone(),
        None => {
            let Some(account) = live.upgrade() else {
                return Ended::Dropped;
            };
            account.connection(core::Connection::Connecting);
            let dir = account.dir.clone();
            drop(account);
            let (client, viewer) = match open(dir).await {
                Ok(connected) => connected,
                Err(error) => return ended(error),
            };
            let Some(account) = live.upgrade() else {
                return Ended::Dropped;
            };
            account.identify(&viewer);
            kept.insert(client).clone()
        }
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
