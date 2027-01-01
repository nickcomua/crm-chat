//! The mock driven through the trait and `Peer`, as the scenarios do.

use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crm_chat_core::{
    AuthStep, ChatKind, ChatPreview, Connection, Contact, Degrees, LinkTarget, LiveEvent,
    LivePoint, MediaKind, Message, NewLocation, PushAddress, Receipt, SendOptions, Sending,
};
use crm_chat_network::peer::{Conversation, Peer};
use crm_chat_network::{
    vocabulary, BrowserIdentity, Contacts, Joining, Keys, LiveLocations, Locations, LoginInput,
    LoginKind, LoginMethod, Network, WindowLogin,
};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::{MockNetwork, Place, Setup, B_PHONE, C_PHONE};

const A: &str = "a";
const DIRECT: &str = "a:b";
const GROUP: &str = "a:g";

fn root(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    let dir = std::env::temp_dir().join(format!(
        "crm-chat-mock-{name}-{}-{nanos}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// A fresh world, quick to connect and to answer a long poll.
fn mock(name: &str) -> MockNetwork {
    let network = MockNetwork::new(root(name));
    fast(&network);
    network
}

fn fast(network: &MockNetwork) {
    network
        .write(|state| {
            state.world.settings.connect_ms = 0;
            state.world.settings.poll_ms = 300;
            Ok(())
        })
        .expect("set");
}

async fn online(name: &str) -> MockNetwork {
    let network = mock(name);
    network.restore().await.expect("restored");
    network
}

async fn row(network: &MockNetwork, chat_id: &str) -> ChatPreview {
    network
        .chat_previews(A)
        .await
        .expect("list")
        .into_iter()
        .find(|p| p.id == chat_id)
        .unwrap_or_else(|| panic!("{chat_id} is listed"))
}

/// Waits until nothing A sent there is on its way, as a network takes a
/// moment, and answers A's history.
pub(crate) async fn settled(network: &MockNetwork, chat_id: &str) -> Vec<Message> {
    for _ in 0..100 {
        let messages = network.messages(A, chat_id, None).await.expect("history");
        if messages.iter().all(|m| m.sending != Some(Sending::Pending)) {
            return messages;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("a message is on its way for ever");
}

async fn read_chat(network: &MockNetwork, chat_id: &str) {
    let messages = network.messages(A, chat_id, None).await.expect("history");
    let ids: Vec<String> = messages.iter().map(|m| m.id.clone()).collect();
    network.mark_read(A, chat_id, &ids).await.expect("read");
}

fn address() -> PushAddress {
    crm_chat_core::WebPushAddress {
        endpoint: "https://push.example/mock".into(),
        p256dh: "key".into(),
        auth: "auth".into(),
    }
    .into()
}

fn texts(group: &crm_chat_core::NoticeGroup) -> Vec<String> {
    group.notices.iter().map(|n| n.text.clone()).collect()
}

#[tokio::test]
async fn unread_rises_with_each_message_and_clears_when_read_here() {
    let network = online("unread").await;
    let b = network.peer_b();
    b.send(&Conversation::Direct, "unread 1")
        .await
        .expect("sent");
    assert_eq!(row(&network, DIRECT).await.unread, 1);
    b.send(&Conversation::Direct, "unread 2")
        .await
        .expect("sent");
    let preview = row(&network, DIRECT).await;
    assert_eq!((preview.unread, preview.text.as_str()), (2, "unread 2"));
    assert_eq!(
        b.receipt(&Conversation::Direct).await.expect("seen"),
        Receipt::Delivered,
        "A's device has it"
    );
    read_chat(&network, DIRECT).await;
    assert_eq!(row(&network, DIRECT).await.unread, 0);
    assert_eq!(
        b.receipt(&Conversation::Direct).await.expect("seen"),
        Receipt::Read
    );
    // A's own messages are never unread; a reaction is not a message.
    network
        .send_message(A, DIRECT, "mine", None, &SendOptions::default())
        .await
        .expect("sent");
    settled(&network, DIRECT).await;
    b.react(&Conversation::Direct, "mine", "👍", true)
        .await
        .expect("reacted");
    let preview = row(&network, DIRECT).await;
    assert_eq!((preview.unread, preview.marked_unread), (0, false));
    // A deleted unread message is no longer counted.
    b.send(&Conversation::Direct, "gone 1").await.expect("sent");
    b.send(&Conversation::Direct, "gone 2").await.expect("sent");
    b.delete(&Conversation::Direct, "gone 2", true)
        .await
        .expect("deleted");
    assert_eq!(row(&network, DIRECT).await.unread, 1);
}

#[tokio::test]
async fn reading_elsewhere_clears_here_and_reading_here_shows_elsewhere() {
    let network = online("elsewhere").await;
    let b = network.peer_b();
    let elsewhere = network.elsewhere();
    let _ = network.updates(A, true).await.expect("first");
    b.send(&Conversation::Direct, "elsewhere 1")
        .await
        .expect("sent");
    b.send(&Conversation::Direct, "elsewhere 2")
        .await
        .expect("sent");
    assert_eq!(row(&network, DIRECT).await.unread, 2);
    elsewhere.read(&Conversation::Direct).await.expect("read");
    assert_eq!(row(&network, DIRECT).await.unread, 0);
    let events = network.updates(A, false).await.expect("events");
    let last_row = events
        .iter()
        .rev()
        .find_map(|e| match e {
            LiveEvent::Preview { preview } if preview.id == DIRECT => Some(preview.unread),
            _ => None,
        })
        .expect("a row update");
    assert_eq!(last_row, 0);
    b.send(&Conversation::Direct, "read here")
        .await
        .expect("sent");
    let view = elsewhere.view(&Conversation::Direct).await.expect("view");
    assert_eq!(view.preview.unread, 1);
    read_chat(&network, DIRECT).await;
    let view = elsewhere.view(&Conversation::Direct).await.expect("view");
    assert_eq!(view.preview.unread, 0);
    // A message A sends elsewhere shows here as A's own and leaves it read.
    elsewhere
        .send(&Conversation::Direct, "mine elsewhere")
        .await
        .expect("sent");
    let events = network.updates(A, false).await.expect("events");
    assert!(events.iter().any(|e| matches!(
        e,
        LiveEvent::Message { message, .. } if message.outgoing && message.text == "mine elsewhere"
    )));
    assert_eq!(row(&network, DIRECT).await.unread, 0);
}

#[tokio::test]
async fn receipts_go_sent_then_delivered_then_read() {
    let network = online("receipts").await;
    let b = network.peer_b();
    b.go_offline().await.expect("offline");
    let sent = network
        .send_message(A, DIRECT, "tick 3", None, &SendOptions::default())
        .await
        .expect("sent");
    assert_eq!(sent.sending, Some(Sending::Pending), "not with it yet");
    let taken = settled(&network, DIRECT).await;
    let sent = taken.last().expect("one");
    assert!(sent.sending.is_none(), "the network took it");
    assert_eq!(row(&network, DIRECT).await.receipt, Receipt::Sent);
    b.go_online().await.expect("online");
    let preview = row(&network, DIRECT).await;
    assert_eq!(preview.receipt, Receipt::Delivered);
    assert_eq!(preview.read_outbox, "");
    network
        .send_message(A, DIRECT, "batch", None, &SendOptions::default())
        .await
        .expect("sent");
    settled(&network, DIRECT).await;
    b.read(&Conversation::Direct).await.expect("read");
    let preview = row(&network, DIRECT).await;
    assert_eq!(preview.receipt, Receipt::Read);
    let newest: u64 = preview.read_outbox.parse().expect("an id");
    let tick: u64 = sent.id.parse().expect("an id");
    assert!(newest > tick, "every earlier message is read too");
}

#[tokio::test]
async fn notices_are_one_per_chat_with_the_last_five() {
    let network = online("notices").await;
    network
        .set_push_address(A, Some(address()))
        .await
        .expect("address");
    network.close().await;
    let b = network.peer_b();
    for n in 1..=7 {
        b.send(&Conversation::Direct, &format!("five {n}"))
            .await
            .expect("sent");
    }
    b.send(&Conversation::Group("Test group".into()), "group note")
        .await
        .expect("sent");
    let pushes = network.pushes(0);
    assert_eq!(pushes.len(), 8, "a push per message while A is closed");
    let last_direct = &pushes[6];
    let groups = network
        .pushed(A, &last_direct.payload)
        .await
        .expect("pushed");
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].chat_id, DIRECT);
    assert_eq!(groups[0].title, "B");
    assert_eq!(
        texts(&groups[0]),
        ["five 3", "five 4", "five 5", "five 6", "five 7"]
    );
    assert!(network
        .pushed("someone else", &last_direct.payload)
        .await
        .expect("pushed")
        .is_empty());
    let all = network.notices(A).await.expect("notices");
    assert_eq!(all.len(), 2);
    let group = all
        .iter()
        .find(|g| g.chat_id == GROUP)
        .expect("the group's");
    assert!(group.is_group);
    assert_eq!(group.title, "Test group");
    assert_eq!(group.notices[0].sender, "B");
    // Read elsewhere: an update push takes it down; notices agree.
    network
        .elsewhere()
        .read(&Conversation::Direct)
        .await
        .expect("read");
    let update = network.pushes(8).pop().expect("an update push");
    let groups = network.pushed(A, &update.payload).await.expect("pushed");
    assert!(groups[0].notices.is_empty(), "taken down");
    let all = network.notices(A).await.expect("notices");
    assert_eq!(all.len(), 1);
    // Logged out: nothing.
    network.logout(A).await.expect("logged out");
    assert!(network.notices(A).await.expect("notices").is_empty());
}

#[tokio::test]
async fn a_muted_chat_counts_but_never_notifies() {
    let network = online("muted").await;
    network
        .set_push_address(A, Some(address()))
        .await
        .expect("address");
    network
        .mute()
        .expect("mute")
        .set_muted(A, DIRECT, true)
        .await
        .expect("muted");
    assert!(row(&network, DIRECT).await.muted);
    assert!(
        network
            .elsewhere()
            .view(&Conversation::Direct)
            .await
            .expect("view")
            .preview
            .muted
    );
    network.close().await;
    let b = network.peer_b();
    b.send(&Conversation::Direct, "muted 1")
        .await
        .expect("sent");
    b.send(&Conversation::Direct, "muted 2")
        .await
        .expect("sent");
    assert!(network.pushes(0).is_empty(), "no push for a muted chat");
    assert!(network.notices(A).await.expect("notices").is_empty());
    network.restore().await.expect("restored");
    assert_eq!(row(&network, DIRECT).await.unread, 2);
}

#[tokio::test]
async fn what_came_while_closed_is_there_after_a_restart() {
    let dir = root("restart");
    let network = MockNetwork::new(dir.clone());
    fast(&network);
    network.restore().await.expect("restored");
    read_chat(&network, DIRECT).await;
    network.close().await;
    let b = network.peer_b();
    for n in 1..=3 {
        b.send(&Conversation::Direct, &format!("away {n}"))
            .await
            .expect("sent");
    }
    b.react(&Conversation::Direct, "away 1", "👍", true)
        .await
        .expect("reacted");
    network
        .set_draft(A, DIRECT, "half written")
        .await
        .expect("draft");
    drop(network);
    // A new process on the same root: the shell started again.
    let again = MockNetwork::new(dir);
    fast(&again);
    let accounts = again.restore().await.expect("restored");
    assert_eq!(accounts.len(), 1);
    assert!(
        again.chat_previews(A).await.is_ok(),
        "the list shows before the connection is ready"
    );
    let preview = row(&again, DIRECT).await;
    assert_eq!(preview.unread, 3);
    assert_eq!(preview.text, "away 3");
    assert_eq!(preview.draft, "half written");
    let messages = again.messages(A, DIRECT, None).await.expect("history");
    let last: Vec<&str> = messages
        .iter()
        .rev()
        .take(3)
        .rev()
        .map(|m| m.text.as_str())
        .collect();
    assert_eq!(last, ["away 1", "away 2", "away 3"]);
    assert_eq!(messages[messages.len() - 3].reactions[0].emoji, "👍");
    assert_eq!(
        again.connection(A).await.expect("connection"),
        Connection::Ready
    );
}

#[tokio::test]
async fn edits_and_deletes_keep_their_copies_until_forgotten() {
    let network = online("kept").await;
    let b = network.peer_b();
    b.send(&Conversation::Direct, "before edit")
        .await
        .expect("sent");
    b.edit(&Conversation::Direct, "before edit", "after edit")
        .await
        .expect("edited");
    b.send(&Conversation::Direct, "B deletes this")
        .await
        .expect("sent");
    b.delete(&Conversation::Direct, "B deletes this", true)
        .await
        .expect("deleted");
    let messages = network.messages(A, DIRECT, None).await.expect("history");
    let edited = messages
        .iter()
        .find(|m| m.text == "after edit")
        .expect("edited");
    assert!(edited.edited);
    assert_eq!(edited.earlier, ["before edit"]);
    let gone = messages
        .iter()
        .find(|m| m.text == "B deletes this")
        .expect("kept");
    assert!(gone.deleted);
    assert!(b
        .received(&Conversation::Direct)
        .await
        .expect("seen")
        .iter()
        .all(|m| m.text != "B deletes this"));
    let kept = network.kept_deletes().expect("kept");
    assert_eq!(kept.clear_deleted(A, DIRECT).await.expect("cleared"), 1);
    let messages = network.messages(A, DIRECT, None).await.expect("history");
    assert!(messages.iter().all(|m| m.text != "B deletes this"));
}

/// The owner's rule for every network: a chat's timer takes nothing from this
/// client. What B sent and what A sent both stay, marked expired.
#[tokio::test]
async fn a_message_whose_timer_ran_out_stays_marked_expired() {
    let network = online("expired").await;
    network
        .auto_delete()
        .expect("auto-delete")
        .set_auto_delete(A, DIRECT, 86_400)
        .await
        .expect("set");
    let b = network.peer_b();
    b.send(&Conversation::Direct, "gone in a day")
        .await
        .expect("sent");
    network
        .send_message(A, DIRECT, "mine too", None, &SendOptions::default())
        .await
        .expect("sent");
    settled(&network, DIRECT).await;
    let _ = network.updates(A, true).await;
    network
        .write(|state| {
            state.world.clock_offset += 86_400 + 60;
            state.tick();
            Ok(())
        })
        .expect("a day on");
    let messages = network.messages(A, DIRECT, None).await.expect("history");
    for text in ["gone in a day", "mine too"] {
        let kept = messages.iter().find(|m| m.text == text).expect("stays");
        assert!(kept.deleted && kept.expired, "{text}");
    }
    let events = network.updates(A, false).await.expect("events");
    let expired: Vec<&String> = events
        .iter()
        .filter_map(|event| match event {
            LiveEvent::Deleted { kept, expired, .. } => {
                assert_eq!(kept, expired);
                Some(expired)
            }
            _ => None,
        })
        .flatten()
        .collect();
    assert_eq!(expired.len(), 2);
    // B's own app has neither.
    assert!(b
        .received(&Conversation::Direct)
        .await
        .expect("seen")
        .iter()
        .all(|m| m.text != "mine too"));
}

#[tokio::test]
async fn online_for_all_but_one_person() {
    let network = online("hide-online").await;
    let b = network.peer_b();
    let status = network.online_status().expect("online");
    status.set_online(A, true).await.expect("online");
    let seen = || async {
        let view = b.view(&Conversation::Direct).await.expect("view");
        view.presence
    };
    assert_eq!(seen().await, Some(crm_chat_core::Presence::Online));
    assert!(status.hides_online());
    assert!(status.hide_online(A, DIRECT, true).await.expect("hidden"));
    assert!(!status.hide_online(A, DIRECT, true).await.expect("already"));
    assert_eq!(seen().await, Some(crm_chat_core::Presence::Hidden));
    assert_eq!(
        status.presence(A, DIRECT).await.expect("presence"),
        crm_chat_core::Presence::Hidden
    );
    assert!(status.hide_online(A, DIRECT, false).await.expect("shown"));
    assert_eq!(seen().await, Some(crm_chat_core::Presence::Online));
}

#[tokio::test]
async fn ghost_mode_reads_here_only() {
    let network = online("ghost").await;
    network.set_ghost(A, true).await.expect("ghost");
    let b = network.peer_b();
    b.send(&Conversation::Direct, "ghost read")
        .await
        .expect("sent");
    read_chat(&network, DIRECT).await;
    assert_eq!(row(&network, DIRECT).await.unread, 0);
    assert_ne!(
        b.receipt(&Conversation::Direct).await.expect("seen"),
        Receipt::Read
    );
    network
        .typing()
        .expect("typing")
        .chat_action(A, DIRECT, crm_chat_core::Activity::Typing)
        .await
        .expect("typed");
    let view = b.view(&Conversation::Direct).await.expect("view");
    assert_eq!(view.activity, None);
    assert!(!matches!(
        view.presence,
        Some(crm_chat_core::Presence::Online)
    ));
    network.set_ghost(A, false).await.expect("ghost off");
    read_chat(&network, DIRECT).await;
    assert_eq!(
        b.receipt(&Conversation::Direct).await.expect("seen"),
        Receipt::Read
    );
}

#[tokio::test]
async fn a_read_mark_that_waits_for_the_network_goes_by_ghost_mode() {
    let network = online("ghost-late").await;
    let b = network.peer_b();
    for (on, told) in [(true, false), (false, true)] {
        network.ghost_rules(A, std::sync::Arc::new(|_| false));
        b.send(&Conversation::Direct, "read while lost")
            .await
            .expect("sent");
        network.lose_network(Some(A));
        let turned = async {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            assert_ne!(
                b.receipt(&Conversation::Direct).await.expect("seen"),
                Receipt::Read
            );
            network.ghost_rules(A, std::sync::Arc::new(move |chat| on && chat == DIRECT));
            tokio::task::yield_now().await;
            network.network_back(Some(A));
        };
        tokio::join!(read_chat(&network, DIRECT), turned);
        let receipt = b.receipt(&Conversation::Direct).await.expect("seen");
        assert_eq!(receipt == Receipt::Read, told, "ghost mode {on}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_read_mark_fails_when_the_network_stays_away() {
    let network = online("read-fails").await;
    let b = network.peer_b();
    b.send(&Conversation::Direct, "hi").await.expect("sent");
    let rows = network.messages(A, DIRECT, None).await.expect("history");
    let id = rows.last().expect("a message").id.clone();
    network.lose_network(Some(A));
    assert!(network.mark_read(A, DIRECT, &[id]).await.is_err());
}

#[tokio::test]
async fn updates_bring_connection_and_messages_live() {
    let network = online("live").await;
    let first = network.updates(A, true).await.expect("first");
    assert!(matches!(
        first.first(),
        Some(LiveEvent::Connection {
            state: Connection::Ready
        })
    ));
    let waiter = {
        let network = network.clone();
        tokio::spawn(async move { network.updates(A, false).await })
    };
    tokio::task::yield_now().await;
    network
        .peer_b()
        .send(&Conversation::Direct, "hello from B")
        .await
        .expect("sent");
    let events = waiter.await.expect("joined").expect("events");
    assert!(events.iter().any(|e| matches!(
        e,
        LiveEvent::Message { chat_id, message } if chat_id == DIRECT && message.text == "hello from B" && !message.outgoing
    )));
    // A lost network: sends wait, then go out once.
    network.drop_connections(A).await.expect("dropped");
    assert_eq!(
        network.connection(A).await.expect("state"),
        Connection::WaitingForNetwork
    );
    let queued = network
        .send_message(A, DIRECT, "queued", None, &SendOptions::default())
        .await
        .expect("queued");
    assert!(queued.sending.is_some());
    let b = network.peer_b();
    assert!(b
        .received(&Conversation::Direct)
        .await
        .expect("seen")
        .iter()
        .all(|m| m.text != "queued"));
    network.network_changed(A).await.expect("back");
    let at_b: Vec<_> = b
        .received(&Conversation::Direct)
        .await
        .expect("seen")
        .into_iter()
        .filter(|m| m.text == "queued")
        .collect();
    assert_eq!(at_b.len(), 1);
}

#[tokio::test]
async fn a_required_action_pauses_the_account_until_it_is_done() {
    let network = online("action").await;
    network.updates(A, true).await.expect("events");
    let page = "https://example.org/check";
    network.require_action(Some(A), "Confirm it.", page);
    let events = network.updates(A, false).await.expect("events");
    assert_eq!(
        events,
        [
            LiveEvent::Trouble {
                text: "Confirm it.".into(),
                page: Some(page.into()),
            },
            LiveEvent::Connection {
                state: Connection::ActionRequired,
            },
        ]
    );
    let queued = network
        .send_message(A, DIRECT, "waits", None, &SendOptions::default())
        .await
        .expect("queued");
    assert!(queued.sending.is_some());
    // Neither the network nor a look too early ends it.
    network.network_changed(A).await.expect("told");
    network.try_again(A).await.expect("looks");
    let state = network.connection(A).await.expect("state");
    assert_eq!(state, Connection::ActionRequired);
    network.action_done(Some(A));
    network.try_again(A).await.expect("looks");
    let events = network.updates(A, false).await.expect("events");
    assert_eq!(
        events[0],
        LiveEvent::Trouble {
            text: String::new(),
            page: None,
        }
    );
    let received = network.peer_b().received(&Conversation::Direct).await;
    let waited = received
        .expect("seen")
        .iter()
        .filter(|m| m.text == "waits")
        .count();
    assert_eq!(waited, 1);
}

#[tokio::test]
async fn a_login_by_email_asks_for_the_address_then_its_code() {
    let network = mock("login-email");
    network.reset(&Setup {
        logged_out: true,
        email: true,
        ..Setup::default()
    });
    let phone = LoginMethod::Phone {
        phone: "+999".into(),
    };
    let step = network.begin_login("p", phone).await.expect("phone");
    assert_eq!(step, AuthStep::Email { id: "p".into() });
    let email = |address: &str| LoginInput::Email {
        address: address.into(),
    };
    let wrong = network.submit("p", email("nobody")).await;
    assert!(wrong.expect_err("no address").text().contains("EMAIL"));
    let asked = AuthStep::EmailCode {
        id: "p".into(),
        address: "a***@example.com".into(),
    };
    let step = network.submit("p", email("ann@example.com")).await;
    assert_eq!(step.expect("address"), asked);
    assert_eq!(network.poll("p").await.expect("poll"), asked);
    let code = |code: &str| LoginInput::Code { code: code.into() };
    assert!(network.submit("p", code("0")).await.is_err());
    let step = network.submit("p", code("12345")).await.expect("code");
    assert!(matches!(step, AuthStep::Authorized { .. }));
}

#[tokio::test]
async fn every_login_kind_walks_its_steps() {
    let network = mock("login");
    network.reset(&Setup {
        logged_out: true,
        password: Some("hunter2".into()),
        ..Setup::default()
    });
    fast(&network);
    assert!(network.restore().await.expect("restored").is_empty());
    // QR: a fresh code when nobody scans, then approved elsewhere, then
    // the account's password, as Telegram asks for it.
    network
        .write(|state| {
            state.world.settings.qr_seconds = 0;
            Ok(())
        })
        .expect("set");
    let AuthStep::Qr { link, .. } = network.begin_login("q", LoginMethod::Qr).await.expect("qr")
    else {
        panic!("a QR code");
    };
    let AuthStep::Qr { link: next, .. } = network.poll("q").await.expect("poll") else {
        panic!("still a QR code");
    };
    assert_ne!(link, next);
    network
        .approve_login()
        .expect("approve")
        .confirm_qr("other", &next)
        .await
        .expect("approved");
    assert!(matches!(
        network.poll("q").await.expect("poll"),
        AuthStep::Password { .. }
    ));
    let step = network
        .submit(
            "q",
            LoginInput::Password {
                password: "hunter2".into(),
            },
        )
        .await
        .expect("password");
    assert!(matches!(step, AuthStep::Authorized { .. }));
    // Phone: a wrong code, the code, a wrong password, the password.
    let step = network
        .begin_login(
            "p",
            LoginMethod::Phone {
                phone: "+999".into(),
            },
        )
        .await
        .expect("phone");
    assert!(matches!(step, AuthStep::Code { .. }));
    let wrong = network
        .submit("p", LoginInput::Code { code: "0".into() })
        .await
        .expect_err("wrong code");
    assert!(wrong.text().contains("wrong"));
    assert!(matches!(
        network.poll("p").await.expect("poll"),
        AuthStep::Code { .. }
    ));
    let step = network
        .submit(
            "p",
            LoginInput::Code {
                code: "12345".into(),
            },
        )
        .await
        .expect("code");
    assert!(matches!(step, AuthStep::Password { .. }));
    assert!(network
        .submit(
            "p",
            LoginInput::Password {
                password: "x".into()
            }
        )
        .await
        .is_err());
    let step = network
        .submit(
            "p",
            LoginInput::Password {
                password: "hunter2".into(),
            },
        )
        .await
        .expect("password");
    let AuthStep::Authorized { account } = step else {
        panic!("logged in");
    };
    // A is here already, as `q`: that account is renewed, not doubled.
    assert_eq!((account.id.as_str(), account.user.as_str()), ("q", "a"));
    assert!(account.chats.iter().any(|c| c.id == "q:b"));
    assert_eq!(network.restore().await.expect("listed").len(), 1);
    // The login window, once A's session has ended elsewhere: it works again.
    network.elsewhere().end_session(Some("q")).expect("ended");
    assert_eq!(
        network.connection("q").await.expect("state"),
        Connection::LoggedOut
    );
    let step = network
        .begin_login("w", LoginMethod::Window)
        .await
        .expect("window");
    assert!(matches!(step, AuthStep::Window { .. }));
    let page = network.login_page().expect("a page");
    let mut login = WindowLogin {
        url: page.url.clone(),
        cookies: Vec::new(),
        identity: BrowserIdentity {
            user_agent: "test".into(),
            client_hints: Vec::new(),
            accept_language: "en".into(),
            time_zone: String::new(),
        },
        stored: Default::default(),
        late: false,
    };
    assert_eq!(
        network
            .finish_window("w", login.clone())
            .await
            .expect("asked"),
        None
    );
    login.url = page.url.replace("/login", "/logged-in");
    assert!(matches!(
        network.finish_window("w", login).await.expect("finished"),
        Some(AuthStep::Authorized { account }) if account.id == "q"
    ));
    assert_ne!(
        network.connection("q").await.expect("state"),
        Connection::LoggedOut
    );
    // Ended elsewhere: logged out here.
    network.elsewhere().end_session(Some("q")).expect("ended");
    assert_eq!(
        network.connection("q").await.expect("state"),
        Connection::LoggedOut
    );
    assert!(network.notices("q").await.expect("notices").is_empty());
}

/// The page leaves a poll behind when a login is renewed; that one must not
/// take the new session's news, or the account says "Connecting" for good.
#[tokio::test]
async fn a_poll_from_before_a_renewal_takes_nothing_of_the_new_session() {
    let network = online("renewal-poll").await;
    network
        .write(|state| {
            state.world.settings.poll_ms = 5_000;
            Ok(())
        })
        .expect("set");
    let state = |events: Vec<LiveEvent>| {
        events.into_iter().find_map(|event| match event {
            LiveEvent::Connection { state } => Some(state),
            _ => None,
        })
    };
    let first = network.updates(A, true).await.expect("asked");
    assert_eq!(state(first), Some(Connection::Ready));
    let old = network.clone();
    let old = tokio::spawn(async move { old.updates(A, false).await });
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    network
        .write(|state| {
            state.world.settings.connect_ms = 200;
            state.open_session(A);
            Ok(())
        })
        .expect("renewed");
    let first = network.updates(A, true).await.expect("asked");
    assert_eq!(state(first), Some(Connection::Connecting));
    let next = network.updates(A, false).await.expect("asked");
    assert_eq!(state(next), Some(Connection::Ready));
    assert_eq!(old.await.expect("ran").expect("asked"), Vec::new());
}

/// After the login page, an emoji to pick on the phone, as Google Messages.
#[tokio::test]
async fn a_window_login_can_go_on_with_an_emoji() {
    let network = online("emoji").await;
    let through = |emoji: &str| network.write(|state| state.login_page_done(Some(emoji)));
    let tap = |right: bool| network.write(|state| state.tap_emoji(right));
    let shown = |step: AuthStep| match step {
        AuthStep::Emoji { emoji, .. } => emoji,
        other => panic!("{other:?}"),
    };
    assert!(tap(true).is_err(), "no login");
    network
        .begin_login("w", LoginMethod::Window)
        .await
        .expect("window");
    for emoji in ["", "🦊"] {
        through(emoji).expect("through the page");
        assert_eq!(shown(network.poll("w").await.expect("a step")), emoji);
    }
    tap(false).expect("tapped");
    assert!(network.poll("w").await.is_err());
    network
        .begin_login("w", LoginMethod::Window)
        .await
        .expect("again");
    through("🦊").expect("through the page");
    tap(true).expect("tapped");
    assert!(matches!(
        network.poll("w").await.expect("in"),
        AuthStep::Authorized { .. }
    ));
}

#[tokio::test]
async fn a_world_can_start_with_a_logged_in_twice() {
    let network = mock("twice");
    network.reset(&Setup {
        twice: true,
        ..Setup::default()
    });
    let accounts = network.restore().await.expect("restored");
    let extra = crm_chat_network::renewal::extras(&accounts, |_| true);
    assert_eq!(accounts.len(), 2);
    assert_eq!(extra.into_iter().collect::<Vec<_>>(), ["a-twice"]);
}

#[tokio::test]
async fn the_mock_has_every_capability() {
    let network = mock("capabilities");
    let names = network.capabilities();
    for name in vocabulary::ALL.iter().copied() {
        // Pasted keys are Slack's alone, tested against its own fake server;
        // Telegram, which it poses as here, is searched as one types.
        // Its stars are Saved Messages; its own stories are not built yet.
        if [
            vocabulary::LOGIN_KEYS,
            vocabulary::LOGIN_PAIR_CODE,
            vocabulary::SEARCH_ON_ENTER,
            vocabulary::STAR_MESSAGES,
            vocabulary::POST_STORIES,
        ]
        .contains(&name)
        {
            continue;
        }
        // A topic's rules are Discord's, and so are commands that are run:
        // Telegram's are messages. Reading there always tells the sender.
        if [
            vocabulary::PRIVATE_READING,
            vocabulary::PRIVATE_READING_SYNC,
            vocabulary::TOPIC_RULES,
            vocabulary::RUN_FORUMS,
            vocabulary::RUN_COMMANDS,
        ]
        .contains(&name)
        {
            assert!(!names.has(name));
            assert!(crate::poses::has(crm_chat_core::Network::Discord, name));
            continue;
        }
        // A phone's own texts have these, and Telegram does not.
        let phone = [
            vocabulary::CARRIER_TEXTS,
            vocabulary::SIM_CARDS,
            vocabulary::PHONE_BOOK,
        ];
        if phone.contains(&name) {
            assert!(!names.has(name));
            assert!(crate::poses::has(
                crm_chat_core::Network::GoogleMessages,
                name
            ));
            continue;
        }
        assert!(names.has(name), "the mock lacks {name}");
    }
}

#[tokio::test]
async fn media_downloads_whole_and_large_files_stream() {
    let network = online("media").await;
    let b = network.peer_b();
    let (id, sha) = b
        .send_spec(
            &crate::Place::Direct,
            &crate::MediaSpec {
                kind: Some(MediaKind::Voice),
                duration: 10,
                ..Default::default()
            },
        )
        .expect("sent");
    let messages = network.messages(A, DIRECT, None).await.expect("history");
    let voice = messages.iter().find(|m| m.id == id).expect("there");
    let media = voice.media.as_ref().expect("media");
    assert_eq!((media.kind, media.duration), (MediaKind::Voice, 10));
    let bytes = base64::Engine::decode(
        &base64::engine::general_purpose::STANDARD,
        network.file(A, media.file_id).await.expect("file"),
    )
    .expect("base64");
    assert_eq!(crate::samples::sha256(&bytes), sha);
    let (_, big) = b
        .send_spec(
            &crate::Place::Direct,
            &crate::MediaSpec {
                kind: Some(MediaKind::Document),
                size: Some(3 * 1024 * 1024),
                ..Default::default()
            },
        )
        .expect("sent");
    let messages = network.messages(A, DIRECT, None).await.expect("history");
    let file_id = messages
        .last()
        .and_then(|m| m.media.as_ref())
        .expect("media")
        .file_id;
    let path = network.file_path(A, file_id).await.expect("path");
    assert_eq!(
        crate::samples::sha256_file(path.as_ref()).expect("hash"),
        big
    );
    let events = network.updates(A, false).await.expect("events");
    assert!(events.iter().any(|e| matches!(
        e,
        LiveEvent::Progress {
            complete: true,
            upload: false,
            ..
        }
    )));
}

/// One request to the control port.
async fn call(port: u16, path: &str, body: Value) -> (u16, Value) {
    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("connected");
    let body = body.to_string();
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).await.expect("written");
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).await.expect("read");
    let text = String::from_utf8(answer).expect("utf-8");
    let status = text[9..12].parse().expect("a status");
    let json = text
        .split_once("\r\n\r\n")
        .map(|(_, body)| serde_json::from_str(body).unwrap_or(Value::Null))
        .unwrap_or(Value::Null);
    (status, json)
}

#[tokio::test]
async fn the_control_port_drives_the_other_side() {
    let network = online("control").await;
    let address = network.start_control_on(0).await.expect("listening");
    let port = address.port();
    assert_eq!(network.control_port(), Some(port));
    let (status, sent) = call(port, "/peer/b/send", json!({ "text": "over the port" })).await;
    assert_eq!(status, 200, "{sent}");
    assert!(sent["ok"]["id"].is_string());
    assert_eq!(row(&network, DIRECT).await.text, "over the port");
    network
        .send_message(A, DIRECT, "**strong** words", None, &SendOptions::default())
        .await
        .expect("sent");
    settled(&network, DIRECT).await;
    let (_, view) = call(port, "/peer/b/view", json!({ "chat": "direct" })).await;
    let messages = view["ok"]["messages"].as_array().expect("messages");
    let last = messages.last().expect("one");
    assert_eq!(last["text"], "strong words");
    assert_eq!(last["entities"][0]["type"], "bold");
    let (_, _) = call(port, "/peer/b/read", json!({})).await;
    assert_eq!(row(&network, DIRECT).await.receipt, Receipt::Read);
    let (_, _) = call(
        port,
        "/peer/elsewhere/change_chat",
        json!({ "chat": { "group": "Test group" }, "pinned": true }),
    )
    .await;
    assert!(row(&network, GROUP).await.pinned);
    let (_, pushes) = call(port, "/world/push", json!({ "kind": "wake" })).await;
    assert!(pushes["ok"]["seq"].is_number());
    let (_, sample) = call(port, "/world/sample", json!({ "kind": "photo" })).await;
    assert_eq!(sample["ok"]["mime"], "image/png");
    let (status, error) = call(
        port,
        "/peer/b/edit",
        json!({ "text": "nothing like it", "newText": "x" }),
    )
    .await;
    assert_eq!(status, 400);
    assert!(error["error"]
        .as_str()
        .expect("text")
        .contains("no message"));
    let (status, _) = call(port, "/nowhere", json!({})).await;
    assert_eq!(status, 404);
    let (status, capabilities) = call(port, "/world/capabilities", json!({})).await;
    assert_eq!(status, 200);
    assert!(capabilities["ok"]
        .as_array()
        .expect("names")
        .iter()
        .any(|n| n == "readPush"));
}

#[tokio::test]
async fn a_group_is_made_left_and_deleted() {
    let network = online("group-admin").await;
    let admin = network.group_admin().expect("groupAdmin");
    assert_eq!(admin.own_user_id(A).await.expect("own id"), "user:a");
    assert!(admin
        .create_group(A, "Bad", &["user:nobody".into()])
        .await
        .is_err());

    // Made with B: both list it, and B's message reaches A.
    let made = admin
        .create_group(A, "Made group", &["user:b".into()])
        .await
        .expect("made");
    assert_eq!(made.title, "Made group");
    assert_eq!(made.kind, ChatKind::Group);
    assert_eq!(row(&network, &made.id).await.title, "Made group");
    let b = network.peer_b();
    let group = Conversation::Group("Made group".into());
    b.send(&group, "in the made group").await.expect("sent");
    let history = network.messages(A, &made.id, None).await.expect("history");
    assert!(history.iter().any(|m| m.text == "in the made group"));

    // A leaves: gone from A's list, still B's.
    admin.leave_group(A, &made.id).await.expect("left");
    assert!(!listed(&network, &made.id).await);
    b.send(&group, "after A left").await.expect("B still in it");
    assert!(
        admin.leave_group(A, &made.id).await.is_err(),
        "left already"
    );

    // Deleted by its owner: gone for B too.
    let other = admin
        .create_group(A, "Doomed group", &["b".into()])
        .await
        .expect("made");
    assert!(admin.deletes_groups());
    admin.delete_group(A, &other.id).await.expect("deleted");
    assert!(!listed(&network, &other.id).await);
    assert!(b
        .send(&Conversation::Group("Doomed group".into()), "x")
        .await
        .is_err());

    // Only a group is left or deleted, and only its owner deletes it.
    assert!(admin.leave_group(A, DIRECT).await.is_err());
    assert!(admin.delete_group(A, DIRECT).await.is_err());
    assert!(admin.delete_group(A, GROUP).await.is_err(), "B owns it");
}

async fn listed(network: &MockNetwork, chat_id: &str) -> bool {
    network
        .chat_previews(A)
        .await
        .expect("list")
        .iter()
        .any(|p| p.id == chat_id)
}

#[tokio::test]
async fn a_push_to_an_fcm_token_is_recorded_for_it() {
    let network = online("fcm").await;
    let fcm = crm_chat_core::FcmToken {
        token: "tok".into(),
        sender: crate::network::MOCK_FCM_SENDER.into(),
    };
    network
        .set_push_address(A, Some(fcm.into()))
        .await
        .expect("kept");
    network.close().await;
    network
        .peer_b()
        .send(&Conversation::Direct, "to the token")
        .await
        .expect("sent");
    let pushes = network.pushes(0);
    assert_eq!(
        pushes.last().and_then(|push| push.endpoint.as_deref()),
        Some("fcm:tok")
    );
}

#[tokio::test]
async fn a_pasted_session_logs_in_or_says_what_is_wrong() {
    let network = mock("paste");
    network.reset(&Setup {
        logged_out: true,
        ..Setup::default()
    });
    fast(&network);
    let paste = async |id: &str, text: &str| {
        let keys = Keys(vec![text.to_owned(), "Europe/Kyiv".into()]);
        network.begin_login(id, LoginMethod::Keys { keys }).await
    };
    let missing = paste("p", r#"{"mock_session":"live"}"#).await;
    let missing = missing.expect_err("no user").to_string();
    assert!(
        missing.starts_with("Missing or expired: mock_user."),
        "{missing}"
    );
    let ended = paste("p", "mock_session=ended; mock_user=a").await;
    let ended = ended.expect_err("refused").to_string();
    assert!(ended.contains("did not accept this session"), "{ended}");
    assert!(network.restore().await.expect("listed").is_empty());
    for id in ["p", "again"] {
        let step = paste(id, "mock_session=live; mock_user=a; other=1").await;
        let Ok(AuthStep::Authorized { account }) = step else {
            panic!("logged in");
        };
        // The second time the same account is renewed.
        assert_eq!(account.id, "p");
    }
    assert_eq!(network.restore().await.expect("listed").len(), 1);
}

#[tokio::test]
async fn a_clone_login_takes_the_place_of_the_accounts_session() {
    let network = mock("clone");
    fast(&network);
    let before = network.restore().await.expect("restored");
    let clone = network.clone_logins().expect("cloneLogin");
    assert!(clone.clone_wanted("a").await.expect("wanted"));
    let step = clone.clone_login("a").await.expect("cloned");
    let AuthStep::Authorized { account } = step else {
        panic!("no password is set");
    };
    // The same account: its id, and its chats.
    assert_eq!(account.id, "a");
    let ids = |account: &crm_chat_core::Account| {
        let chats = account.chats.iter();
        chats.map(|chat| chat.id.clone()).collect::<Vec<_>>()
    };
    let was = before.iter().find(|account| account.id == "a").expect("a");
    assert_eq!(ids(&account), ids(was));
    assert!(!clone.clone_wanted("a").await.expect("wanted"));
    assert_eq!(
        network.restore().await.expect("restored").len(),
        before.len()
    );
}

#[tokio::test]
async fn a_clone_login_asks_for_the_accounts_password() {
    let network = mock("clone-password");
    network.reset(&Setup {
        password: Some("hunter2".into()),
        ..Setup::default()
    });
    fast(&network);
    let clone = network.clone_logins().expect("cloneLogin");
    // Not before a login waits for it.
    assert!(clone.clone_password("a", "hunter2").await.is_err());
    let step = clone.clone_login("a").await.expect("begun");
    assert!(matches!(step, AuthStep::Password { id, .. } if id == "a"));
    // The account goes on with its session: after a wrong password too.
    assert!(clone.clone_password("a", "x").await.is_err());
    assert!(clone.clone_wanted("a").await.expect("wanted"));
    network.load_account("a").await.expect("still logged in");
    clone.clone_cancel("a").await.expect("given up");
    assert!(clone.clone_password("a", "hunter2").await.is_err());
    clone.clone_login("a").await.expect("begun again");
    let step = clone.clone_password("a", "hunter2").await.expect("cloned");
    assert!(matches!(step, AuthStep::Authorized { .. }));
    assert!(!clone.clone_wanted("a").await.expect("wanted"));
}

fn at(latitude: f64, longitude: f64) -> LivePoint {
    LivePoint {
        latitude: Degrees(latitude),
        longitude: Degrees(longitude),
        ..LivePoint::default()
    }
}

#[tokio::test]
async fn a_place_goes_both_ways_and_nowhere_is_refused() {
    let network = online("places").await;
    let well = NewLocation {
        latitude: Degrees(10.25),
        longitude: Degrees(20.5),
        title: "Old well".into(),
        ..NewLocation::default()
    };
    network
        .peer_b()
        .send_location(&Place::Direct, &well)
        .expect("sent");
    let got = network.messages(A, DIRECT, None).await.expect("history");
    let place = got.last().and_then(|m| m.location.clone()).expect("place");
    assert_eq!(place, well.sent());
    assert_eq!(row(&network, DIRECT).await.text, "📍 Old well");
    network
        .send_location(A, DIRECT, &well, &SendOptions::default())
        .await
        .expect("sent");
    settled(&network, DIRECT).await;
    let at_b = network
        .peer_b()
        .received(&Conversation::Direct)
        .await
        .expect("seen");
    let last = at_b.last().expect("one");
    assert!(!last.outgoing && last.location == Some(well.sent()));
    let nowhere = NewLocation {
        latitude: Degrees(91.0),
        ..NewLocation::default()
    };
    assert!(network
        .send_location(A, DIRECT, &nowhere, &SendOptions::default())
        .await
        .is_err());
}

#[tokio::test]
async fn a_live_location_moves_until_it_is_stopped_or_over() {
    let network = online("live").await;
    let _ = network.updates(A, true).await.expect("first");
    let b = network.peer_b();
    b.start_live(&Place::Direct, &at(10.0, 20.0), 900)
        .expect("started");
    b.change_live(&Place::Direct, Some(&at(11.0, 21.0)))
        .expect("moved");
    let events = network.updates(A, false).await.expect("events");
    let moved = events.iter().any(|event| {
        matches!(event, LiveEvent::Location { chat_id, location, .. }
            if chat_id == DIRECT && location.latitude == Degrees(11.0))
    });
    assert!(moved, "A is told: {events:?}");
    b.change_live(&Place::Direct, None).expect("stopped");
    let got = network.messages(A, DIRECT, None).await.expect("history");
    let live = got
        .last()
        .and_then(|m| m.location.as_ref()?.live.clone())
        .expect("live");
    assert!(live.stopped);
    assert!(b.change_live(&Place::Direct, Some(&at(1.0, 1.0))).is_err());

    // A's own: listed while it runs, and only then.
    assert!(network.live_shares(A).await.expect("listed").is_empty());
    network
        .start_live_location(A, DIRECT, &at(1.0, 2.0), 900)
        .await
        .expect("started");
    settled(&network, DIRECT).await;
    let shares = network.live_shares(A).await.expect("listed");
    assert_eq!(shares.len(), 1);
    let share = &shares[0];
    assert_eq!(share.chat_id, DIRECT);
    network
        .move_live_location(A, DIRECT, &share.message_id, &at(1.5, 2.5))
        .await
        .expect("moved");
    let seen = b.received(&Conversation::Direct).await.expect("seen");
    let place = seen.last().and_then(|m| m.location.clone()).expect("place");
    assert_eq!(place.latitude, Degrees(1.5));
    network
        .stop_live_location(A, DIRECT, &share.message_id)
        .await
        .expect("stopped");
    assert!(network.live_shares(A).await.expect("listed").is_empty());
    assert!(network
        .start_live_location(A, DIRECT, &at(1.0, 2.0), 0)
        .await
        .is_err());
}

#[tokio::test]
async fn contacts_are_listed_sent_and_lead_to_their_chat() {
    let network = online("contacts").await;
    let contacts = Contacts::contacts(&network, A).await.expect("listed");
    let phones: Vec<&str> = contacts.iter().map(|c| c.phones[0].as_str()).collect();
    assert_eq!(phones, [B_PHONE, C_PHONE]);
    network
        .send_contact(A, DIRECT, &contacts[1], &SendOptions::default())
        .await
        .expect("sent");
    settled(&network, DIRECT).await;
    let seen = network
        .peer_b()
        .received(&Conversation::Direct)
        .await
        .expect("seen");
    assert_eq!(seen.last().expect("one").contacts, contacts[1..]);
    // However the number is written.
    let b = Contact {
        phones: vec!["15550102".into()],
        ..Contact::default()
    };
    let chat = network.contact_chat(A, &b).await.expect("asked");
    assert_eq!(chat.expect("a chat").id, DIRECT);
    let unknown = Contact {
        phones: vec!["+1 555 0199".into()],
        ..Contact::default()
    };
    assert!(network
        .contact_chat(A, &unknown)
        .await
        .expect("asked")
        .is_none());
}

/// WhatsApp's other way in: a code of its own to type on the phone.
#[tokio::test]
async fn a_phone_number_gets_a_code_to_type_on_the_phone() {
    let network = posed("pair-code", crm_chat_core::Network::WhatsApp).await;
    let phone = LoginMethod::Phone {
        phone: "+15550100".into(),
    };
    let step = network.begin_login("n", phone).await.expect("begins");
    let AuthStep::PairCode { code, .. } = step else {
        panic!("{step:?}");
    };
    assert_eq!(code.len(), 8);
    let waits = network.poll("n").await.expect("waits");
    assert!(matches!(waits, AuthStep::PairCode { code: same, .. } if same == code));
    let elsewhere = network.elsewhere();
    assert!(elsewhere.approve_qr(Some("ABCD0000")).is_err());
    elsewhere.approve_qr(Some(&code)).expect("typed");
    let through = network.poll("n").await.expect("in");
    assert!(matches!(through, AuthStep::Authorized { .. }));
}

/// A page that names no way to log in gets the first: Google's window for
/// Google Messages, a QR code for the others.
#[test]
fn the_first_way_to_log_in_is_the_posed_networks() {
    use crm_chat_core::Network as Named;
    for (network, first) in [
        (Named::GoogleMessages, LoginKind::Window),
        (Named::Telegram, LoginKind::Qr),
    ] {
        let root = std::env::temp_dir().join(format!(
            "crm-chat-mock-first-login-{}-{network:?}",
            std::process::id()
        ));
        let mock = MockNetwork::posing_as(root.clone(), network);
        assert_eq!(mock.login_kinds().first(), Some(&first), "{network:?}");
        let _ = std::fs::remove_dir_all(root);
    }
}

/// What a posed network's client does with a send: the answer, then what the
/// page heard before it and after.
struct Sent {
    answer: crm_chat_network::Result<Message>,
    before: Vec<LiveEvent>,
    after: Vec<LiveEvent>,
}

/// The events of A's own messages; the chat list's are not looked at.
async fn told(network: &MockNetwork) -> Vec<LiveEvent> {
    network
        .updates(A, false)
        .await
        .expect("events")
        .into_iter()
        .filter(|event| {
            matches!(
                event,
                LiveEvent::Message { .. } | LiveEvent::Sent { .. } | LiveEvent::SendFailed { .. }
            )
        })
        .collect()
}

async fn sent_as(network: &MockNetwork, text: &str) -> Sent {
    let options = SendOptions::default();
    let answer = network.send_message(A, DIRECT, text, None, &options).await;
    let before = told(network).await;
    settled(network, DIRECT).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    let after = told(network).await;
    Sent {
        answer,
        before,
        after,
    }
}

pub(crate) async fn posed(name: &str, pose: crm_chat_core::Network) -> MockNetwork {
    let network = MockNetwork::posing_as(root(name), pose);
    fast(&network);
    network.restore().await.expect("restored");
    let _ = network.updates(A, true).await.expect("first");
    network
}

#[tokio::test]
async fn the_links_are_those_of_the_posed_network() {
    use crm_chat_core::Network as N;
    for pose in [N::Telegram, N::WhatsApp, N::Discord, N::Signal] {
        let network = posed("links", pose).await;
        let link = network.invite_link(A, "a:g").await.expect("a link");
        let hosts = network.link_hosts();
        let at = link.strip_prefix("https://").expect("a web link");
        assert!(hosts.iter().any(|host| at.starts_with(host)), "{link}");
        let opened = network.open_link(A, &link).await.expect("opened");
        assert!(matches!(opened, LinkTarget::Invite { .. }), "{pose:?}");
        let broken = network.invite_to("broken-link");
        let opened = network.open_link(A, &broken).await.expect("opened");
        assert!(matches!(opened, LinkTarget::Notice { .. }), "{pose:?}");
        let other = network.open_link(A, "https://example.com/+x").await;
        assert!(matches!(other, Ok(LinkTarget::External)), "{pose:?}");
    }
}

/// Old id and message of the one event, a `Sent` or a `SendFailed`.
fn settles(events: &[LiveEvent]) -> (&str, &Message) {
    match events {
        [LiveEvent::Sent {
            old_id, message, ..
        }
        | LiveEvent::SendFailed {
            old_id, message, ..
        }] => (old_id, message),
        other => panic!("one event that settles it: {other:?}"),
    }
}

#[tokio::test]
async fn a_forward_names_its_origin_only_where_the_posed_network_does() {
    use crm_chat_core::Network as N;
    for (pose, named) in [
        (N::Telegram, true),
        (N::WhatsApp, false),
        (N::Discord, false),
        (N::Instagram, false),
        (N::Signal, false),
    ] {
        let network = posed("forwards", pose).await;
        let sent = sent_as(&network, "pass it on").await;
        let id = settled(&network, DIRECT).await.pop().expect("one").id;
        assert!(sent.answer.is_ok());
        let forwards = network.forwards().expect("forwards");
        forwards
            .forward_messages(A, DIRECT, &[id], DIRECT)
            .await
            .expect("forwarded");
        let copy = settled(&network, DIRECT).await.pop().expect("the copy");
        let forward = copy.forward.expect("marked forwarded");
        assert_eq!(forwards.names_origin(), named, "{pose:?}");
        assert_eq!(!forward.from.is_empty(), named, "{pose:?}");
        assert_eq!(!forward.message_id.is_empty(), named, "{pose:?}");
    }
}

#[tokio::test]
async fn a_send_goes_as_the_posed_networks_client_has_it() {
    use crm_chat_core::Network as N;
    for pose in [
        N::Telegram,
        N::TikTok,
        N::WhatsApp,
        N::Messenger,
        N::Instagram,
        N::Discord,
        N::GoogleMessages,
        N::Slack,
    ] {
        let network = posed("sends", pose).await;
        let sent = sent_as(&network, "hello").await;
        let answer = sent.answer.expect("sent");
        let last = settled(&network, DIRECT).await.pop().expect("one");
        assert_eq!((last.text.as_str(), &last.sending), ("hello", &None));
        let waits = answer.sending == Some(Sending::Pending);
        match pose {
            N::Telegram | N::TikTok => {
                assert!(waits && sent.before.is_empty(), "{pose:?}");
                let (old, message) = settles(&sent.after);
                assert_eq!((old, &message.id), (answer.id.as_str(), &last.id));
                assert_ne!(answer.id, last.id, "{pose:?}: it gets another id");
            }
            N::WhatsApp => {
                assert!(waits && sent.before.is_empty());
                assert_eq!(settles(&sent.after).0, last.id);
                assert_eq!(answer.id, last.id);
            }
            N::GoogleMessages => {
                assert!(waits);
                assert_ne!(settles(&sent.before).0, last.id);
                assert_eq!(settles(&sent.after).0, last.id);
                assert_eq!(answer.id, last.id);
            }
            _ => {
                assert!(!waits && sent.after.is_empty(), "{pose:?}");
                assert_eq!(answer.id, last.id, "{pose:?}");
                match (pose, sent.before.as_slice()) {
                    (N::Messenger, []) => {}
                    (N::Discord, [LiveEvent::Message { message, .. }]) => {
                        assert_eq!(message.id, last.id);
                    }
                    (N::Instagram, before) => assert_eq!(settles(before).0, last.id),
                    (N::Slack, before) => assert!(settles(before).0.starts_with("local-")),
                    (_, before) => panic!("{pose:?}: {before:?}"),
                }
            }
        }
    }
}

#[tokio::test]
async fn a_refused_send_fails_once_and_can_be_sent_again() {
    use crm_chat_core::Network as N;
    for pose in [N::Telegram, N::TikTok, N::Slack] {
        let network = posed("refused", pose).await;
        network
            .write(|state| {
                state.rt.refusals = ["Too long".to_owned()].into();
                Ok(())
            })
            .expect("set");
        let sent = sent_as(&network, "no").await;
        let answer = sent.answer.expect("answered");
        let events = [sent.before, sent.after].concat();
        let (old, message) = settles(&events);
        assert_eq!(old, answer.id, "{pose:?}: the one answered");
        assert_eq!(
            message.sending,
            Some(Sending::Failed {
                error: "Too long".into(),
                retry: true
            })
        );
        let failed = settled(&network, DIRECT).await.pop().expect("one");
        assert_eq!(failed.id, message.id, "{pose:?}: history has it too");
        let at_b = network.peer_b().received(&Conversation::Direct).await;
        assert!(at_b.expect("seen").iter().all(|m| m.text != "no"));

        network
            .resending()
            .expect("resends")
            .resend(A, DIRECT, std::slice::from_ref(&failed.id))
            .await
            .expect("sent again");
        let all = settled(&network, DIRECT).await;
        let same: Vec<&Message> = all.iter().filter(|m| m.text == "no").collect();
        assert_eq!(same.len(), 1, "{pose:?}: once");
        assert!(same[0].sending.is_none() && same[0].id != failed.id);
        let at_b = network.peer_b().received(&Conversation::Direct).await;
        let got = at_b
            .expect("seen")
            .iter()
            .filter(|m| m.text == "no")
            .count();
        assert_eq!(got, 1);
    }
}

#[tokio::test]
async fn where_a_refusal_is_the_sends_error_there_is_no_message() {
    use crm_chat_core::Network as N;
    // Telegram too can say no at once.
    for pose in [N::Messenger, N::Instagram, N::Discord, N::Telegram] {
        let network = posed("said-no", pose).await;
        network
            .write(|state| {
                state.rt.refusals = ["Not allowed".to_owned()].into();
                state.rt.refuses_at_once = pose == N::Telegram;
                Ok(())
            })
            .expect("set");
        let sent = sent_as(&network, "no").await;
        assert_eq!(sent.answer.expect_err("refused").to_string(), "Not allowed");
        assert!(sent.before.is_empty() && sent.after.is_empty(), "{pose:?}");
        let all = settled(&network, DIRECT).await;
        assert!(all.iter().all(|m| m.text != "no"));
        // Nor of a file big enough to go up over time.
        network
            .write(|state| {
                state.rt.refusals = ["Too big".to_owned()].into();
                Ok(())
            })
            .expect("set");
        let big: crm_chat_core::Upload = serde_json::from_value(serde_json::json!({
            "kind": "document",
            "name": "big.bin",
            "data": "AAAA".repeat(512 * 1024),
        }))
        .expect("an upload");
        let answer = network.send_media(A, DIRECT, big).await;
        assert_eq!(answer.expect_err("refused").to_string(), "Too big");
        let all = settled(&network, DIRECT).await;
        assert!(all.iter().all(|m| m.media.is_none()), "{pose:?}");
        // The next one goes.
        sent_as(&network, "yes").await.answer.expect("sent");
    }
}

#[tokio::test]
async fn a_refused_message_can_be_deleted() {
    let network = posed("refused-gone", crm_chat_core::Network::Telegram).await;
    network
        .write(|state| {
            state.rt.refusals = ["Too long".to_owned()].into();
            Ok(())
        })
        .expect("set");
    let _ = sent_as(&network, "no").await;
    let failed = settled(&network, DIRECT).await.pop().expect("one");
    network
        .deletes()
        .expect("deletes")
        .delete_messages(A, DIRECT, std::slice::from_ref(&failed.id), true)
        .await
        .expect("deleted");
    let all = settled(&network, DIRECT).await;
    assert!(all.iter().all(|m| m.text != "no"));
}

#[tokio::test]
async fn a_refused_change_changes_nothing() {
    let network = online("refused-changes").await;
    let options = SendOptions::default();
    network
        .send_message(A, DIRECT, "as it was", None, &options)
        .await
        .expect("sent");
    let before = settled(&network, DIRECT).await;
    let id = before.last().expect("one").id.clone();
    network
        .write(|state| {
            for what in ["edit", "delete", "pin", "react"] {
                state
                    .rt
                    .refused
                    .push_back((what.into(), format!("no {what}")));
            }
            Ok(())
        })
        .expect("set");
    let edits = network.edits().expect("edits");
    let refused = edits.edit_message(A, DIRECT, &id, "changed").await;
    assert_eq!(refused.expect_err("refused").to_string(), "no edit");
    let ids = std::slice::from_ref(&id);
    let deletes = network.deletes().expect("deletes");
    assert!(deletes.delete_messages(A, DIRECT, ids, true).await.is_err());
    let pins = network.message_pins().expect("pins");
    assert!(pins.set_message_pinned(A, DIRECT, &id, true).await.is_err());
    assert!(network.react(A, DIRECT, &id, "👍", true).await.is_err());
    assert_eq!(settled(&network, DIRECT).await, before);
    // Each once.
    network.react(A, DIRECT, &id, "👍", true).await.expect("ok");
    edits
        .edit_message(A, DIRECT, &id, "changed")
        .await
        .expect("ok");
}

#[tokio::test]
async fn a_files_first_requests_can_go_wrong() {
    let network = online("file-fault").await;
    let spec = crate::peer::MediaSpec {
        kind: Some(MediaKind::Photo),
        ..Default::default()
    };
    let peer = network.peer_b();
    peer.send_spec(&Place::Direct, &spec).expect("sent");
    let history = network.messages(A, DIRECT, None).await.expect("history");
    let photo = history.iter().find_map(|m| m.media.as_ref());
    let photo = photo.expect("a photo").file_id;
    let good = network.file(A, photo).await.expect("the photo");
    let fault = |error: Option<&str>| {
        let error = error.map(str::to_owned);
        let set = network.write(|state| {
            state.rt.file_fault = Some(crate::world::FileFault {
                times: 1,
                error,
                asked: std::collections::HashMap::new(),
            });
            Ok(())
        });
        set.expect("set");
    };
    fault(Some("media answered 403"));
    let refused = network.file(A, photo).await.expect_err("refused");
    assert_eq!(refused.to_string(), "media answered 403");
    assert_eq!(network.file(A, photo).await.expect("again"), good);
    fault(None);
    assert_ne!(network.file(A, photo).await.expect("broken"), good);
    assert_eq!(network.file(A, photo).await.expect("again"), good);
}
