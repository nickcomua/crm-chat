//! What is written while there is no connection: it stays marked as being
//! sent and goes out once, in the order it was written, when the account is
//! connected again. Nothing of it was tried before, so nothing can come twice.
//! The client is asked only then, so what it checks before it sends (whether a
//! chat still goes by RCS) holds for that moment. After [`TOO_OLD`] nothing
//! goes by itself any more: the person may not want it said now. What was read
//! meanwhile is told the same way, however late, unless ghost mode is on in
//! the chat by then.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use crm_chat_core as core;
use crm_chat_core::{Connection, Sending};
use crm_chat_network::{Error, Result};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::{JoinHandle, JoinSet};

use crate::hub::Hub;
use crate::model::{part_id, Message};
use crate::protocol::{Client, Outgoing};

/// How long sending waits for a connection being made before it answers with
/// what is still being sent (an answer from a notification ends with the
/// call).
const CONNECTING: Duration = Duration::from_secs(15);

/// How long a message may wait and still go out by itself.
const TOO_OLD: Duration = Duration::from_secs(60 * 60);
const EXPIRED: &str = "There was no connection for over an hour, so this was not sent";

/// The waits before a read that could not be told is told again.
const TELL_AGAIN: [Duration; 3] = [
    Duration::from_secs(30),
    Duration::from_secs(2 * 60),
    Duration::from_secs(10 * 60),
];

struct Held {
    /// By the wall clock, which goes on while the device sleeps.
    since: SystemTime,
    messages: Vec<Message>,
    outgoing: Outgoing,
    done: oneshot::Sender<Result<Vec<core::Message>>>,
}

/// A chat was read up to its newest, by these messages.
struct Read {
    chat: String,
    newest: Message,
    read: Vec<Message>,
    /// Only this account may know ([`Client::read_privately`]), so ghost
    /// mode does not hold it.
    private: bool,
    /// Told, or tried once.
    done: oneshot::Sender<()>,
}

pub(crate) struct Outbox {
    client: Arc<dyn Client>,
    hub: Hub,
    queue: mpsc::UnboundedSender<Held>,
    reads: mpsc::UnboundedSender<Read>,
    /// How many are held or going out from here.
    held: Arc<AtomicUsize>,
    tasks: [JoinHandle<()>; 2],
}

/// Nothing can be sent yet, and the account is still trying.
fn away(connection: Connection) -> bool {
    matches!(
        connection,
        Connection::WaitingForNetwork | Connection::ConnectingToProxy | Connection::Connecting
    )
}

/// Waits until something can be sent; `false`: the account is closed.
async fn connected(connection: &mut watch::Receiver<Connection>) -> bool {
    connection.wait_for(|now| !away(*now)).await.is_ok()
}

/// Until what waits may still come of a connection being made: for a moment,
/// unless there is none.
async fn moment(hub: &Hub) {
    let mut connection = hub.connection();
    let lost = connection.wait_for(|now| *now == Connection::WaitingForNetwork);
    let _ = tokio::time::timeout(CONNECTING, lost).await;
}

/// Sends what is held, one after another.
async fn send_held(
    client: Arc<dyn Client>,
    hub: Hub,
    held: Arc<AtomicUsize>,
    mut waiting: mpsc::UnboundedReceiver<Held>,
) {
    let mut connection = hub.connection();
    while let Some(one) = waiting.recv().await {
        // An ended login is asked too: it says why it cannot.
        let connected = connected(&mut connection);
        let connected = tokio::time::timeout(left(one.since), connected).await;
        if connected == Ok(false) {
            return;
        }
        // The timer stands still while the device sleeps.
        let expired = connected.is_err() || left(one.since).is_zero();
        let sent = match wanted(&hub, one.messages) {
            // Deleted before it could go out.
            Ok(messages) if messages.is_empty() => Ok(Vec::new()),
            Ok(messages) if expired => expire(&hub, messages),
            Ok(messages) => deliver(client.as_ref(), &hub, messages, one.outgoing).await,
            Err(error) => Err(error),
        };
        held.fetch_sub(1, Ordering::SeqCst);
        if let Err(Err(error)) = one.done.send(sent) {
            tracing::warn!("a held message was not sent: {error}");
        }
    }
}

/// Tells the network of what was read; none waits for another.
async fn tell_reads(client: Arc<dyn Client>, hub: Hub, mut waiting: mpsc::UnboundedReceiver<Read>) {
    let mut telling = JoinSet::new();
    loop {
        tokio::select! {
            one = waiting.recv() => match one {
                Some(one) => {
                    telling.spawn(tell(client.clone(), hub.clone(), one, TELL_AGAIN));
                }
                None => return,
            },
            Some(_) = telling.join_next() => {}
        }
    }
}

async fn tell(client: Arc<dyn Client>, hub: Hub, one: Read, waits: [Duration; 3]) {
    let mut connection = hub.connection();
    let mut done = Some(one.done);
    let mut waits = waits.iter();
    let mut late = away(*connection.borrow());
    loop {
        if !connected(&mut connection).await {
            return;
        }
        // Who asked went by ghost mode as it was then.
        if late && !one.private && hub.ghost_in(&one.chat) {
            return;
        }
        late = true;
        let told = if one.private {
            client
                .read_privately(&one.chat, &one.newest, &one.read)
                .await
        } else {
            let telling = client.read(&one.chat, &one.newest, &one.read);
            hub.telling(&one.chat, telling).await
        };
        if let Some(done) = done.take() {
            let _ = done.send(());
        }
        let Err(error) = told else { return };
        tracing::warn!("the network was not told of what was read: {error}");
        match waits.next() {
            Some(wait) => tokio::time::sleep(*wait).await,
            None => return,
        }
    }
}

impl Outbox {
    pub fn new(client: Arc<dyn Client>, hub: Hub) -> Self {
        let (queue, waiting) = mpsc::unbounded_channel();
        let (reads, read) = mpsc::unbounded_channel();
        let held = Arc::new(AtomicUsize::new(0));
        let tasks = [
            tokio::spawn(send_held(
                client.clone(),
                hub.clone(),
                held.clone(),
                waiting,
            )),
            tokio::spawn(tell_reads(client.clone(), hub.clone(), read)),
        ];
        Self {
            client,
            hub,
            queue,
            reads,
            held,
            tasks,
        }
    }

    pub fn stop(&self) {
        for task in &self.tasks {
            task.abort();
        }
    }

    /// Sends `outgoing`, whose rows (`messages`: one, or an album's, in
    /// order) are already kept as pending, now or once there is a connection.
    pub async fn send(
        &self,
        messages: Vec<Message>,
        outgoing: Outgoing,
    ) -> Result<Vec<core::Message>> {
        let now = *self.hub.connection().borrow();
        // Not before what was written earlier.
        if !away(now) && self.held.load(Ordering::SeqCst) == 0 {
            return deliver(self.client.as_ref(), &self.hub, messages, outgoing).await;
        }
        let pending = {
            let state = self.hub.state();
            let shown = messages.iter().map(|one| self.hub.shown(&state, one));
            shown.collect::<Result<Vec<_>>>()?
        };
        let (done, sent) = oneshot::channel();
        self.held.fetch_add(1, Ordering::SeqCst);
        let held = Held {
            since: SystemTime::now(),
            messages,
            outgoing,
            done,
        };
        self.queue.send(held).map_err(closed)?;
        tokio::select! {
            biased;
            Ok(sent) = sent => sent,
            () = moment(&self.hub) => Ok(pending),
        }
    }

    /// Tells the network that `read` was read, now or once it can be told. The
    /// chat is read here either way, so a failure is nothing to the person.
    /// With `private` only this account learns of it.
    pub async fn read(
        &self,
        chat: &str,
        newest: Message,
        read: Vec<Message>,
        private: bool,
    ) -> Result<()> {
        let (done, tried) = oneshot::channel();
        let read = Read {
            chat: chat.to_owned(),
            newest,
            read,
            private,
            done,
        };
        self.reads.send(read).map_err(closed)?;
        tokio::select! {
            _ = tried => {}
            () = moment(&self.hub) => {}
        }
        Ok(())
    }
}

fn closed<T>(_: T) -> Error {
    Error::new("The account is closed")
}

/// How long what waits since then may still wait.
fn left(since: SystemTime) -> Duration {
    TOO_OLD.saturating_sub(since.elapsed().unwrap_or_default())
}

/// Marks what waited too long as not sent; the person can send it again.
fn expire(hub: &Hub, messages: Vec<Message>) -> Result<Vec<core::Message>> {
    let mut shown = Vec::with_capacity(messages.len());
    for mut message in messages {
        hub.failed(&message.chat, &message.id, EXPIRED, true)?;
        message.sending = Some(Sending::Failed {
            error: EXPIRED.to_owned(),
            retry: true,
        });
        shown.push(hub.shown(&hub.state(), &message)?);
    }
    Ok(shown)
}

/// The rows of `messages`, unless the person deleted one meanwhile: it is
/// then not sent.
fn wanted(hub: &Hub, messages: Vec<Message>) -> Result<Vec<Message>> {
    for message in &messages {
        let now = hub.find_message(&message.chat, &message.id)?;
        if now.is_none_or(|now| now.sending != Some(Sending::Pending)) {
            return Ok(Vec::new());
        }
    }
    Ok(messages)
}

/// Sends `outgoing`, whose rows (`messages`: one, or an album's, in
/// order) are already kept as pending, now.
async fn deliver(
    client: &dyn Client,
    hub: &Hub,
    messages: Vec<Message>,
    outgoing: Outgoing,
) -> Result<Vec<core::Message>> {
    let sent = client.send(outgoing).await;
    let mut shown = Vec::with_capacity(messages.len());
    for (index, mut message) in messages.into_iter().enumerate() {
        let old = message.id.clone();
        let chat = message.chat.clone();
        match &sent {
            Ok(sent) => {
                message.id = part_id(&sent.id, index);
                // The network's own copy may have come in first.
                if let Some(arrived) = hub.find_message(&chat, &message.id)? {
                    shown.push(hub.replaced(&chat, &old, &arrived)?);
                    continue;
                }
                message.at = sent.at;
                message.extra = sent.extra.clone();
                message.expires = sent.expires;
                message.link = sent.link.clone().filter(|_| index == 0);
                message.album = message.album.map(|_| sent.id.clone());
                message.sending = sent.pending.then_some(Sending::Pending);
                hub.message(message.clone(), Some(&old))?;
            }
            Err(error) => {
                message.sending = Some(Sending::Failed {
                    error: error.to_string(),
                    retry: true,
                });
                hub.failed(&chat, &old, error.text(), true)?;
            }
        }
        shown.push(hub.shown(&hub.state(), &message)?);
    }
    Ok(shown)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::Server;
    use crm_chat_network::GhostRules;

    /// A message written `ago`, waiting for the connection.
    fn hold(outbox: &Outbox, id: &str, ago: u64) {
        let message = Message {
            id: format!("local-{id}"),
            chat: "b".to_owned(),
            at: 1,
            outgoing: true,
            sender: "a".to_owned(),
            text: id.to_owned(),
            sending: Some(Sending::Pending),
            ..Message::default()
        };
        outbox.hub.message(message.clone(), None).expect("kept");
        outbox.held.fetch_add(1, Ordering::SeqCst);
        let outgoing = crate::accounts::outgoing(&message, None, Vec::new());
        let held = Held {
            since: SystemTime::now() - Duration::from_secs(ago),
            messages: vec![message],
            outgoing,
            done: oneshot::channel().0,
        };
        assert!(outbox.queue.send(held).is_ok());
    }

    #[tokio::test]
    async fn what_waited_over_an_hour_does_not_go_by_itself() {
        let name = format!("crm-chat-outbox-{}", crate::files::random_hex(8));
        let root = std::env::temp_dir().join(name);
        Server::save(&root, "a");
        let accounts = Server::default().accounts(&root);
        accounts.restore().await.expect("restored");
        let live = accounts.live("a").expect("open");
        let mut connection = live.hub.connection();
        let ready = connection.wait_for(|now| *now == Connection::Ready);
        ready.await.expect("connected");
        accounts.lose_network("a", true).await.expect("lost");
        let lost = connection.wait_for(|now| *now == Connection::WaitingForNetwork);
        lost.await.expect("noticed");
        hold(&live.outbox, "old", 2 * 60 * 60);
        hold(&live.outbox, "recent", 50 * 60);
        // The old one is said at once, without a connection.
        for _ in 0..1000 {
            if live.outbox.held.load(Ordering::SeqCst) == 1 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        accounts.lose_network("a", false).await.expect("back");
        for _ in 0..1000 {
            if live.outbox.held.load(Ordering::SeqCst) == 0 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let old = live.hub.find_message("b", "local-old").expect("read");
        let failed = Sending::Failed {
            error: EXPIRED.to_owned(),
            retry: true,
        };
        assert_eq!(old.expect("kept").sending, Some(failed));
        let last = live.hub.state().store.page("b", None, 10).expect("page");
        let sent: Vec<_> = last.iter().filter(|one| one.sending.is_none()).collect();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].text, "recent");
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn a_read_is_told_again_unless_ghost_mode_came_on() {
        let name = format!("crm-chat-outbox-{}", crate::files::random_hex(8));
        let root = std::env::temp_dir().join(name);
        Server::save(&root, "a");
        let server = Server::default();
        let accounts = server.accounts(&root);
        accounts.restore().await.expect("restored");
        let live = accounts.live("a").expect("open");
        let mut connection = live.hub.connection();
        let ready = connection.wait_for(|now| *now == Connection::Ready);
        ready.await.expect("connected");
        // Ghost mode: off; on with another person; on with this one; on in
        // the whole account.
        let rules: [(GhostRules, usize); 4] = [
            (Arc::new(|_| false), 1),
            (Arc::new(|chat| chat == "a:c"), 1),
            (Arc::new(|chat| chat == "a:b"), 0),
            (Arc::new(|_| true), 0),
        ];
        for (rules, told) in rules {
            let before = server.read_marks();
            accounts.ghosts.set("a", Arc::new(|_| false));
            server.refuse(true);
            let (done, tried) = oneshot::channel();
            let one = Read {
                private: false,
                chat: "b".to_owned(),
                newest: Message::default(),
                read: Vec::new(),
                done,
            };
            let waits = [Duration::from_millis(300); 3];
            let telling = tell(live.client.clone(), live.hub.clone(), one, waits);
            let telling = tokio::spawn(telling);
            tried.await.expect("tried once");
            accounts.ghosts.set("a", rules);
            server.refuse(false);
            telling.await.expect("over");
            assert_eq!(server.read_marks() - before, told);
        }
        let _ = std::fs::remove_dir_all(root);
    }
}
