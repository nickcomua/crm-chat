//! What reading and typing tell, a part at a time. Each part may wait for a
//! connection, and what waits goes on when nobody waits for it any more
//! (`SignalClient::on`): ghost mode is asked again before every one.

use std::collections::BTreeMap;
use std::future::Future;

use crm_chat_account_kit::Hub;
use crm_chat_network::{Asked, Result};
use presage::libsignal_service::prelude::Uuid;

/// The messages read, by who wrote them.
pub type Senders = BTreeMap<Uuid, Vec<u64>>;

/// A part of what reading a chat tells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    /// This account's other devices: what was read here.
    Devices(Senders),
    /// One person: these messages of theirs were read.
    Person(Uuid, Vec<u64>),
}

/// Tells this account's other devices what was read in ghost mode, and nobody
/// else.
pub async fn read_privately(
    senders: Senders,
    connected: impl Future<Output = Result<bool>>,
    tell: impl AsyncFnOnce(Part) -> Result<()>,
) -> Result<()> {
    connected.await?;
    tell(Part::Devices(senders)).await
}

/// Tells of messages read. `connected` answers, once there is a connection,
/// whether the person lets others see what they read.
pub async fn read(
    hub: &Hub,
    chat: &str,
    asked: Asked,
    senders: Senders,
    connected: impl Future<Output = Result<bool>>,
    tell: impl AsyncFn(Part) -> Result<()>,
) -> Result<()> {
    let receipts = connected.await?;
    let mut parts = vec![Part::Devices(senders.clone())];
    // The person's own choice, made on their phone.
    if receipts {
        let people = senders.into_iter();
        parts.extend(people.map(|(who, times)| Part::Person(who, times)));
    }
    for part in parts {
        if hub.untold(asked, chat) {
            return Ok(());
        }
        tell(part).await?;
    }
    Ok(())
}

/// Tells that this account types, or has stopped. `connected` answers, once
/// there is a connection, whether the person lets others see it.
pub async fn typing(
    hub: &Hub,
    chat: &str,
    asked: Asked,
    connected: impl Future<Output = Result<bool>>,
    tell: impl AsyncFnOnce() -> Result<()>,
) -> Result<()> {
    if connected.await? && !hub.untold(asked, chat) {
        tell().await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::sync::Arc;

    use super::*;

    const ANN: Uuid = Uuid::from_u128(1);
    const BOB: Uuid = Uuid::from_u128(2);

    struct Account {
        hub: Hub,
        dir: PathBuf,
    }

    impl Account {
        fn new(name: &str) -> Self {
            let name = format!("crm-chat-signal-told-{name}-{}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            let _ = std::fs::remove_dir_all(&dir);
            let hub = Hub::for_test("s", &dir, "me").expect("a hub");
            Self { hub, dir }
        }

        /// Ghost mode with one person: the chats it is on in, as the page
        /// names them.
        fn ghost(&self, on: &'static [&'static str]) {
            let rules = Arc::new(move |chat: &str| on.contains(&chat));
            self.hub.ghosts_for_test().set("s", rules);
        }
    }

    impl Drop for Account {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn senders() -> Senders {
        Senders::from([(ANN, vec![10, 11]), (BOB, vec![12])])
    }

    fn all() -> Vec<Part> {
        vec![
            Part::Devices(senders()),
            Part::Person(ANN, vec![10, 11]),
            Part::Person(BOB, vec![12]),
        ]
    }

    /// What reading "team" tells when ghost mode changes to `then` while it
    /// waits for the connection, and to `after` once the first part is told.
    async fn told(
        account: &Account,
        receipts: bool,
        then: &'static [&'static str],
        after: &'static [&'static str],
    ) -> Vec<Part> {
        account.ghost(&[]);
        let asked = account.hub.asked();
        let told = RefCell::new(Vec::new());
        let connected = async {
            tokio::task::yield_now().await;
            account.ghost(then);
            Ok(receipts)
        };
        let tell = async |part| {
            told.borrow_mut().push(part);
            tokio::task::yield_now().await;
            account.ghost(after);
            Ok(())
        };
        read(&account.hub, "team", asked, senders(), connected, tell)
            .await
            .expect("reads");
        told.into_inner()
    }

    #[tokio::test]
    async fn a_read_that_waits_goes_by_ghost_mode() {
        let account = Account::new("read");
        let on: &[&str] = &["s:team"];
        assert_eq!(told(&account, true, on, on).await, []);
        // Ghost mode with somebody else holds nothing back here.
        let other: &[&str] = &["s:ann"];
        assert_eq!(told(&account, true, other, other).await, all());
        // On between two parts: the people hear nothing more.
        assert_eq!(told(&account, true, &[], on).await, all()[..1]);
    }

    #[tokio::test]
    async fn read_receipts_turned_off_on_the_phone_tell_only_the_own_devices() {
        let account = Account::new("receipts");
        assert_eq!(told(&account, false, &[], &[]).await, all()[..1]);
    }

    #[tokio::test]
    async fn a_private_read_tells_only_the_own_devices() {
        let told = RefCell::new(Vec::new());
        let tell = async |part| {
            told.borrow_mut().push(part);
            Ok(())
        };
        // Receipts are on.
        read_privately(senders(), async { Ok(true) }, tell)
            .await
            .expect("reads");
        assert_eq!(told.into_inner(), all()[..1]);
    }

    #[tokio::test]
    async fn typing_that_waits_goes_by_ghost_mode() {
        let account = Account::new("typing");
        for (on, allowed, expected) in [
            (&["s:ann"][..], true, false),
            (&["s:team"][..], true, true),
            (&[][..], false, false),
        ] {
            account.ghost(&[]);
            let asked = account.hub.asked();
            let connected = async {
                tokio::task::yield_now().await;
                account.ghost(on);
                Ok(allowed)
            };
            let mut told = false;
            let tell = async || {
                told = true;
                Ok(())
            };
            typing(&account.hub, "ann", asked, connected, tell)
                .await
                .expect("types");
            assert_eq!(told, expected, "{on:?} {allowed}");
        }
    }
}
