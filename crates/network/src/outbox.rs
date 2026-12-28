//! Texts written while the network cannot be reached: shown at once, marked
//! as being sent, and sent in their order once it can be. For networks whose
//! client library keeps no such queue itself. Kept in memory only.

use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crm_chat_core::{LiveEvent, Message, Reply, Sending};

/// How long a text waits for the network before it is marked as failed.
pub const WAITS: Duration = Duration::from_secs(600);
/// How long after a failed try the next comes: twice as long each time, up
/// to the last.
const STEP: Duration = Duration::from_millis(500);
const LAST_STEP: Duration = Duration::from_secs(5);

/// One account's waiting texts, oldest first, with the chat each is for.
#[derive(Debug, Default)]
pub struct Outbox(Mutex<Vec<(String, Message)>>);

/// What came of trying to send one.
#[derive(Debug)]
pub enum Attempt {
    Sent(Box<Message>),
    /// The network cannot be reached now: try again.
    Unreached,
    /// The network wants the person to do something first: that takes as
    /// long as it takes.
    Held,
    /// The network's no; it is not tried again.
    Refused(String),
    /// The account is gone: nobody is told.
    Ended,
}

impl Outbox {
    fn lock(&self) -> MutexGuard<'_, Vec<(String, Message)>> {
        self.0.lock().unwrap_or_else(|poison| poison.into_inner())
    }

    /// Keeps a text for `chat_id` (and the thread of it, if it is for one),
    /// and answers the message to show for it. [`deliver`](Self::deliver)
    /// sends it.
    pub fn put(
        &self,
        chat_id: &str,
        thread: Option<&str>,
        text: &str,
        reply_to: Option<&str>,
    ) -> Message {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let message = Message {
            id: format!("outbox-{}", NEXT.fetch_add(1, Ordering::Relaxed)),
            text: text.to_owned(),
            outgoing: true,
            date: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |now| i32::try_from(now.as_secs()).unwrap_or(i32::MAX)),
            sending: Some(Sending::Pending),
            thread: thread.map(str::to_owned),
            reply: reply_to.map(|reply| Reply {
                message_id: reply.to_owned(),
                chat_id: String::new(),
                sender: String::new(),
                sender_id: String::new(),
                text: String::new(),
                label: false,
                quoted: false,
            }),
            ..Message::default()
        };
        self.lock().push((chat_id.to_owned(), message.clone()));
        message
    }

    /// The texts waiting in a chat, oldest first.
    pub fn of(&self, chat_id: &str) -> Vec<Message> {
        self.lock()
            .iter()
            .filter(|(chat, _)| chat == chat_id)
            .map(|(_, message)| message.clone())
            .collect()
    }

    /// Whether a new text for the chat has to wait behind another.
    pub fn waits(&self, chat_id: &str) -> bool {
        self.lock().iter().any(|(chat, _)| chat == chat_id)
    }

    fn is_next(&self, chat_id: &str, id: &str) -> bool {
        self.lock()
            .iter()
            .find(|(chat, _)| chat == chat_id)
            .is_some_and(|(_, message)| message.id == id)
    }

    fn take(&self, id: &str) -> Option<Message> {
        let mut waiting = self.lock();
        let at = waiting.iter().position(|(_, message)| message.id == id)?;
        Some(waiting.remove(at).1)
    }

    /// Tries `attempt` until it is an answer, each chat's texts one after
    /// the other, and says what the page is to be told. `sleep` is the
    /// runtime's.
    pub async fn deliver<A, S>(
        &self,
        chat_id: &str,
        id: &str,
        mut attempt: impl FnMut() -> A,
        sleep: impl Fn(Duration) -> S,
    ) -> Option<LiveEvent>
    where
        A: Future<Output = Attempt>,
        S: Future<Output = ()>,
    {
        let (mut waited, mut step) = (Duration::ZERO, STEP);
        let outcome = loop {
            // Behind another one its own time does not run yet.
            let mut pause = STEP;
            if self.is_next(chat_id, id) {
                match attempt().await {
                    Attempt::Sent(message) => break Ok(*message),
                    Attempt::Refused(error) => break Err(error),
                    Attempt::Ended => {
                        self.take(id);
                        return None;
                    }
                    Attempt::Held => waited = Duration::ZERO,
                    Attempt::Unreached if waited >= WAITS => {
                        break Err("the connection did not come back".to_owned())
                    }
                    Attempt::Unreached => {
                        pause = step;
                        waited += step;
                        step = (step * 2).min(LAST_STEP);
                    }
                }
            }
            sleep(pause).await;
        };
        let waiting = self.take(id).unwrap_or_default();
        let (chat_id, old_id) = (chat_id.to_owned(), id.to_owned());
        Some(match outcome {
            Ok(message) => LiveEvent::Sent {
                chat_id,
                old_id,
                message,
            },
            Err(error) => LiveEvent::SendFailed {
                chat_id,
                old_id,
                message: Message {
                    sending: Some(Sending::Failed {
                        error,
                        retry: false,
                    }),
                    ..waiting
                },
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn sent(id: &str) -> Attempt {
        Attempt::Sent(Box::new(Message {
            id: id.to_owned(),
            ..Message::default()
        }))
    }

    #[tokio::test]
    async fn a_text_waits_for_the_network_and_goes_once() {
        let outbox = Outbox::default();
        let shown = outbox.put("a:1", None, "queued", Some("7"));
        assert_eq!(shown.sending, Some(Sending::Pending));
        assert_eq!(shown.reply.as_ref().expect("a reply").message_id, "7");
        assert_eq!(outbox.of("a:1"), std::slice::from_ref(&shown));
        assert!(outbox.of("a:2").is_empty());
        let answers = RefCell::new(vec![
            Attempt::Unreached,
            Attempt::Unreached,
            sent("server-1"),
        ]);
        let told = outbox
            .deliver(
                "a:1",
                &shown.id,
                || async { answers.borrow_mut().remove(0) },
                |_| async {},
            )
            .await;
        assert!(matches!(
            told,
            Some(LiveEvent::Sent { chat_id, old_id, message })
                if chat_id == "a:1" && old_id == shown.id && message.id == "server-1"
        ));
        assert!(!outbox.waits("a:1"));
    }

    #[tokio::test]
    async fn a_chats_texts_keep_their_order() {
        let outbox = Outbox::default();
        let first = outbox.put("a:1", None, "first", None);
        let second = outbox.put("a:1", None, "second", None);
        let order = RefCell::new(Vec::new());
        let tries = RefCell::new(0);
        let go = |text: &'static str, after: u32| {
            let (order, tries) = (&order, &tries);
            move || async move {
                *tries.borrow_mut() += 1;
                if *tries.borrow() <= after {
                    return Attempt::Unreached;
                }
                order.borrow_mut().push(text);
                sent(text)
            }
        };
        let nap = |_| tokio::task::yield_now();
        // The second is asked first, and still goes second.
        let (_, _) = tokio::join!(
            outbox.deliver("a:1", &second.id, go("second", 0), nap),
            outbox.deliver("a:1", &first.id, go("first", 3), nap),
        );
        assert_eq!(*order.borrow(), ["first", "second"]);
    }

    #[tokio::test]
    async fn it_gives_up_in_the_end_and_keeps_the_text() {
        let outbox = Outbox::default();
        let shown = outbox.put("a:1", None, "never", None);
        let slept = RefCell::new(Duration::ZERO);
        let told = outbox
            .deliver(
                "a:1",
                &shown.id,
                || async { Attempt::Unreached },
                |time| {
                    *slept.borrow_mut() += time;
                    async {}
                },
            )
            .await;
        assert!((WAITS..WAITS + LAST_STEP).contains(&*slept.borrow()));
        assert!(matches!(
            told,
            Some(LiveEvent::SendFailed { message, .. })
                if message.text == "never" && matches!(message.sending, Some(Sending::Failed { .. }))
        ));
    }

    #[tokio::test]
    async fn an_ended_account_tells_nobody() {
        let outbox = Outbox::default();
        let shown = outbox.put("a:1", None, "gone", None);
        let told = outbox
            .deliver("a:1", &shown.id, || async { Attempt::Ended }, |_| async {})
            .await;
        assert!(told.is_none());
        assert!(!outbox.waits("a:1"));
    }
}
