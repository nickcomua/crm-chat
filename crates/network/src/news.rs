//! That something happened in a network's accounts
//! ([`Network::news`](crate::Network::news)): a count that goes up where
//! events enter the page's queue, and takes nothing from it.

use crm_chat_core::LiveEvent;
use tokio::sync::watch;

/// Counts what happened in any account of a network. From 1: 0 is what
/// somebody passes who has not asked yet.
#[derive(Debug)]
pub struct News(watch::Sender<u64>);

impl Default for News {
    fn default() -> Self {
        Self(watch::Sender::new(1))
    }
}

impl News {
    /// `events` happened: counted if any [`is_news`].
    pub fn told<'a>(&self, events: impl IntoIterator<Item = &'a LiveEvent>) {
        if events.into_iter().any(is_news) {
            self.raise();
        }
    }

    /// Something happened.
    pub fn raise(&self) {
        self.0.send_modify(|count| *count += 1);
    }

    /// The count now.
    pub fn count(&self) -> u64 {
        *self.0.borrow()
    }

    /// Waits until the count is not `seen`. Dropped, it loses nothing: the
    /// caller asks [`count`](Self::count) then.
    pub async fn past(&self, seen: u64) {
        let mut news = self.0.subscribe();
        let _ = news.wait_for(|count| *count != seen).await;
    }
}

/// Whether an event may change what the notifications show: not who types or
/// is online, reactions or downloads, which come often.
pub fn is_news(event: &LiveEvent) -> bool {
    use LiveEvent as E;
    !matches!(
        event,
        E::Activity(_)
            | E::Status { .. }
            | E::Reactions { .. }
            | E::Location { .. }
            | E::Progress { .. }
            | E::HistoryProgress { .. }
            | E::Backfill { .. }
            | E::Opened { .. }
            | E::Folders { .. }
    )
}

#[cfg(test)]
mod tests {
    use super::News;
    use crm_chat_core::{Connection, LiveEvent};
    use std::time::Duration;

    #[tokio::test]
    async fn what_happened_wakes_a_waiter_and_a_download_does_not() {
        let news = News::default();
        let seen = news.count();
        assert_eq!(seen, 1);
        news.past(0).await;
        news.told(&[LiveEvent::Folders {
            folders: Vec::new(),
        }]);
        assert_eq!(news.count(), seen);
        let state = Connection::Ready;
        tokio::join!(news.past(seen), async {
            tokio::time::sleep(Duration::from_millis(10)).await;
            news.told(&[LiveEvent::Connection { state }]);
        });
        assert_eq!(news.count(), seen + 1);
    }
}
