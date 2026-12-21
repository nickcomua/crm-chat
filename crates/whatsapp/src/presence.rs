//! Whether this account shows online (`docs/plans/client-identity.md`,
//! "WhatsApp presence").
//!
//! WhatsApp takes an account announced as `available` for one its person is
//! reading here: its contacts see it online, and the phone stops notifying.
//! So whatsapp-rust announces nothing by itself (`PresencePolicy::Manual`,
//! `session.rs`), and this client says `available` only while the page wants
//! it (on screen, ghost mode off) and the app is not in the background. It
//! says `unavailable` otherwise, also right after connecting: an account a
//! push woke has no page to say so.
//!
//! WhatsApp forgets the status with the connection, so what is wanted is kept
//! here and said again on every connect.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use whatsapp_rust::features::PresencePolicy;
use whatsapp_rust::prelude::Client;
use whatsapp_rust::types::presence::PresenceStatus;

use crate::session::Inner;
use crate::Error;

/// Who announces the account's presence: this client, never the library.
pub(crate) const POLICY: PresencePolicy = PresencePolicy::Manual;

/// What the account's presence should be.
#[derive(Debug, Default)]
pub(crate) struct Presence {
    /// The page wants the account online.
    wanted: AtomicBool,
    /// The app is in the background, whatever the page last said.
    hidden: AtomicBool,
    /// Held while one is sent, so the last one sent is what is wanted now.
    sending: tokio::sync::Mutex<()>,
}

impl Presence {
    pub(crate) fn want(&self, online: bool) {
        self.wanted.store(online, Ordering::SeqCst);
    }

    pub(crate) fn hide(&self, hidden: bool) {
        self.hidden.store(hidden, Ordering::SeqCst);
    }

    /// What WhatsApp should be told now.
    fn status(&self) -> PresenceStatus {
        if self.wanted.load(Ordering::SeqCst) && !self.hidden.load(Ordering::SeqCst) {
            PresenceStatus::Available
        } else {
            PresenceStatus::Unavailable
        }
    }

    /// Sends what is wanted by the time its turn comes: of two changes in a
    /// row, the later one stays.
    async fn tell<F>(&self, send: impl FnOnce(PresenceStatus) -> F) -> Result<(), Error>
    where
        F: std::future::Future<Output = Result<(), Error>>,
    {
        let _one = self.sending.lock().await;
        send(self.status()).await
    }
}

impl Inner {
    /// Tells WhatsApp whether the account is online. Without a session there
    /// is nothing to tell yet: connecting does. The same before the account's
    /// name is known (just linked), which the stanza carries: the name coming
    /// does.
    pub(crate) async fn tell_presence(&self, client: &Client) -> Result<(), Error> {
        if !client.is_logged_in() || client.push_name().is_empty() {
            return Ok(());
        }
        self.presence
            .tell(|status| async move {
                client
                    .presence()
                    .set(status)
                    .await
                    .map_err(|error| Error::WhatsApp(error.to_string()))
            })
            .await
    }

    /// [`tell_presence`](Self::tell_presence) in the background, for a
    /// connection that has just come up or a name that has just come.
    pub(crate) fn tell_presence_later(self: &Arc<Self>, client: &Arc<Client>) {
        let (inner, client) = (self.clone(), client.clone());
        tokio::spawn(async move {
            if let Err(error) = inner.tell_presence(&client).await {
                log::warn!("whatsapp: presence: {error}");
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::Duration;

    use super::*;

    #[test]
    fn online_only_while_the_page_wants_it_and_the_app_shows() {
        let presence = Presence::default();
        assert_eq!(
            presence.status(),
            PresenceStatus::Unavailable,
            "connected in the background, before any page"
        );
        presence.want(true);
        assert_eq!(presence.status(), PresenceStatus::Available);
        presence.hide(true);
        assert_eq!(
            presence.status(),
            PresenceStatus::Unavailable,
            "the page may not have heard the app went away"
        );
        presence.hide(false);
        assert_eq!(presence.status(), PresenceStatus::Available);
        presence.want(false);
        assert_eq!(presence.status(), PresenceStatus::Unavailable, "ghost mode");
    }

    /// The app opens and is put away while the first status is still being
    /// sent: the last thing WhatsApp hears is that it is away.
    #[tokio::test]
    async fn the_last_status_sent_is_the_one_wanted_last() {
        let presence = Arc::new(Presence::default());
        let sent = Arc::new(Mutex::new(Vec::new()));
        presence.want(true);
        let first = tokio::spawn({
            let (presence, sent) = (presence.clone(), sent.clone());
            async move {
                presence
                    .tell(|status| async move {
                        tokio::time::sleep(Duration::from_millis(50)).await;
                        sent.lock().unwrap().push(status);
                        Ok(())
                    })
                    .await
            }
        });
        tokio::time::sleep(Duration::from_millis(10)).await;
        presence.want(false);
        let second = sent.clone();
        presence
            .tell(|status| async move {
                second.lock().unwrap().push(status);
                Ok(())
            })
            .await
            .unwrap();
        first.await.unwrap().unwrap();
        assert_eq!(
            *sent.lock().unwrap(),
            [PresenceStatus::Available, PresenceStatus::Unavailable]
        );
    }
}
