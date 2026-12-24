//! Pushes, for a network that sends them to a Web Push address
//! ([`Features::push_key`](crate::Features::push_key)): the address is kept
//! in the account's folder (`push.json`) and given to the network when a
//! connection is being made, or at once while there is one. What a push says
//! is not read here: it wakes the account, which catches up.

use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crm_chat_core::{PushAddress, WebPushAddress};
use crm_chat_network::Result;
use serde::{Deserialize, Serialize};
use tokio::sync::Notify;

use crate::accounts::Accounts;
use crate::files;
use crate::protocol::{Client, Protocol};

const ADDRESS_FILE: &str = "push.json";

#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Saved {
    /// Where the account's pushes are to go.
    address: Option<WebPushAddress>,
    /// The address the network was last given.
    registered: Option<WebPushAddress>,
}

/// `push.json` is read and written by one at a time: a new address may come
/// while the network answers for the one before.
fn alone() -> MutexGuard<'static, ()> {
    static FILE: Mutex<()> = Mutex::new(());
    FILE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn load(dir: &Path) -> Saved {
    // A file that cannot be read is an address not given yet.
    files::read_json(dir, ADDRESS_FILE)
        .ok()
        .flatten()
        .unwrap_or_default()
}

/// Where the pushes of the account kept in `dir` go.
pub fn push_address(dir: &Path) -> Option<WebPushAddress> {
    load(dir).address
}

/// The folder is not made: an answer of the network that comes late does not
/// bring a removed account back.
fn save(dir: &Path, saved: &Saved) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(saved)
        .map_err(|error| files::failed("Could not save the account", error))?;
    crm_chat_network::whole::write(&dir.join(ADDRESS_FILE), &bytes)
        .map_err(|error| files::failed("Could not save the account", error))
}

/// Keeps `address` for the account in `dir`; whether that is news to the
/// network.
fn keep(dir: &Path, address: Option<WebPushAddress>) -> Result<bool> {
    let _alone = alone();
    let mut saved = load(dir);
    if saved.address != address {
        saved.address = address;
        save(dir, &saved)?;
    }
    Ok(saved.address != saved.registered)
}

/// The address goes over to a new login of the account, whose network has
/// not been given it.
pub(crate) fn carry(dir: &Path, address: Option<WebPushAddress>) {
    if address.is_some() {
        if let Err(error) = keep(dir, address) {
            tracing::warn!("the push address was not kept: {error}");
        }
    }
}

/// Keeps that the network was given `address`; whether another came since.
fn given(dir: &Path, address: Option<WebPushAddress>) -> Result<bool> {
    let _alone = alone();
    let mut saved = load(dir);
    saved.registered = address;
    save(dir, &saved)?;
    Ok(saved.address != saved.registered)
}

/// Gives the network the address it does not have yet, now and whenever it
/// changes. One that is refused is given again with the next connection
/// only: a network may ask something of the person for it.
pub(crate) async fn register(client: &dyn Client, dir: &Path, changed: &Notify) {
    loop {
        let saved = load(dir);
        if saved.address != saved.registered {
            match client.set_push(saved.address.as_ref()).await {
                Ok(()) => match given(dir, saved.address) {
                    Ok(true) => continue,
                    Ok(false) => {}
                    Err(error) => tracing::warn!("the push address was not kept: {error}"),
                },
                Err(error) => tracing::warn!("push registration: {error}"),
            }
        }
        changed.notified().await;
    }
}

impl<P: Protocol> Accounts<P> {
    /// Where account `id`'s pushes go; `None` forgets it.
    pub async fn set_push_address(&self, id: &str, address: Option<PushAddress>) -> Result<()> {
        let dir = self.dir(id)?;
        if self.protocol.features().push_key.is_none() {
            return Ok(());
        }
        let network = self.protocol.network().title();
        let address = PushAddress::web_push_only(address, network)?;
        if !dir.join(crate::ACCOUNT_FILE).is_file() {
            return Err(crm_chat_network::Error::new("The account is not logged in"));
        }
        if keep(&dir, address)? {
            if let Ok(live) = self.live(id) {
                live.push_changed.notify_one();
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(endpoint: &str) -> Option<WebPushAddress> {
        Some(WebPushAddress {
            endpoint: endpoint.into(),
            p256dh: "key".into(),
            auth: "secret".into(),
        })
    }

    #[test]
    fn an_address_is_news_until_the_network_has_it() {
        let name = format!("crm-chat-kit-push-{}", files::random_hex(8));
        let dir = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!keep(&dir, None).unwrap());
        assert!(keep(&dir, address("one")).unwrap());
        assert_eq!(push_address(&dir), address("one"));
        assert!(!given(&dir, address("one")).unwrap());
        assert!(!keep(&dir, address("one")).unwrap());
        assert!(keep(&dir, address("two")).unwrap());
        // Given back: the network still has the first.
        assert!(keep(&dir, None).unwrap());
        assert!(!given(&dir, None).unwrap());
        // Another came while the network answered.
        assert!(keep(&dir, address("three")).unwrap());
        assert!(given(&dir, address("two")).unwrap());
        // A save that fails leaves the old file.
        let taken = dir.join(format!("{ADDRESS_FILE}.{}.tmp", std::process::id()));
        std::fs::create_dir(taken).unwrap();
        assert!(keep(&dir, address("four")).is_err());
        assert_eq!(push_address(&dir), address("three"));
        // The network answers when the account is gone.
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(given(&dir, address("three")).is_err());
        assert!(!dir.exists());
    }
}
