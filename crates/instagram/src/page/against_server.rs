//! Whole accounts against the stand-in for Instagram (`crate::fake`): what
//! a connect and a reconnect ask for, and that nothing is lost by asking
//! less. The pauses run `HASTE` times faster than real time.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use crm_chat_core as core;
use crm_chat_network::pace::Pace;

use super::{lock, Accounts, Clock, OVERVIEW};
use crate::fake::{Instagram, Instead};
use crate::meta::http::BrowserIdentity;
use crate::Session;

const HASTE: u32 = 400;

pub(super) fn root() -> PathBuf {
    std::env::temp_dir().join(format!("crm-chat-ig-server-{}", uuid::Uuid::new_v4()))
}

pub(super) fn accounts(root: &Path, server: &Instagram) -> Accounts {
    let server = server.clone();
    Accounts {
        root: root.to_owned(),
        open: tokio::sync::Mutex::new(std::collections::HashMap::new()),
        opener: Arc::new(move |dir, start| {
            let client = server.client(&dir);
            Box::pin(async move { super::begin(client?, start).await })
        }),
        adopting: tokio::sync::Mutex::new(()),
        haste: HASTE,
        clock: clock(),
        ghosts: crm_chat_network::Ghosts::default(),
        news: Arc::default(),
    }
}

/// A clock as fast as the pauses, the same for every start of the app.
fn clock() -> Clock {
    static STARTED: std::sync::LazyLock<std::time::Instant> =
        std::sync::LazyLock::new(std::time::Instant::now);
    Arc::new(|| 1_797_000_000 + (STARTED.elapsed() * HASTE).as_secs() as i64)
}

/// The account as a login leaves it, not connected yet.
pub(super) fn logged_in(root: &Path) {
    Session::from_cookies(Instagram::cookies(), BrowserIdentity::default())
        .and_then(|session| session.save(&root.join("acc")))
        .expect("a session");
}

/// Waits until `check` holds.
pub(super) async fn until(what: &str, mut check: impl AsyncFnMut() -> bool) {
    for _ in 0..1_000 {
        if check().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("never: {what}");
}

async fn is(accounts: &Accounts, state: core::Connection) -> bool {
    accounts.connection("acc").await.unwrap() == state
}

pub(super) async fn ready(accounts: &Accounts) {
    until("ready", async || {
        is(accounts, core::Connection::Ready).await
    })
    .await;
}

async fn read_through(accounts: &Accounts) {
    let live = accounts.live("acc").await.unwrap();
    until("the older chats", async || {
        !lock(&live.overview).older.due()
    })
    .await;
}

async fn listed(accounts: &Accounts) -> usize {
    accounts.chat_previews("acc").await.unwrap().len()
}

async fn unread(accounts: &Accounts, chat: &str) -> i32 {
    accounts
        .chat_previews("acc")
        .await
        .unwrap()
        .iter()
        .find(|row| row.id == format!("acc:{chat}"))
        .map_or(-1, |row| row.unread)
}

fn asked(counts: &[(&str, usize)]) -> BTreeMap<String, usize> {
    counts
        .iter()
        .map(|(what, times)| ((*what).to_owned(), *times))
        .collect()
}

const FIRST: &str = crate::api::INBOX.name;
const FURTHER: &str = crate::api::INBOX_PAGE.name;
const THREAD: &str = crate::api::THREAD.name;

#[tokio::test(flavor = "multi_thread")]
async fn a_connect_reads_one_page_and_the_rest_once_and_slowly() {
    let (root, server) = (root(), Instagram::with_chats(480).await);
    logged_in(&root);
    let first = accounts(&root, &server);
    first.restore().await.unwrap();
    ready(&first).await;
    // Connected with the newest page alone.
    assert_eq!(
        server.counts(),
        asked(&[("page", 1), (FIRST, 1), ("socket", 1)])
    );
    // The rest comes behind it, and stays across a restart in the middle.
    until("a further page", async || listed(&first).await >= 150).await;
    first.close().await;
    let before = listed_on_disk(&root);
    assert!((150..480).contains(&before), "{before}");
    let read = server.counts().get(FURTHER).copied().unwrap_or(0);

    let second = accounts(&root, &server);
    second.restore().await.unwrap();
    ready(&second).await;
    assert_eq!(listed(&second).await, before, "none is gone meanwhile");
    read_through(&second).await;
    assert_eq!(listed(&second).await, 480);
    let counts = server.counts();
    assert_eq!(counts.get(FIRST), None, "the list is not started again");
    // 480 chats are ten pages, the first of them another query: no page is
    // read twice (one may have been cut off by the restart).
    let read = read + counts[FURTHER];
    assert!((9..=10).contains(&read), "{read}");

    // Read once: neither a drop nor another start reads any of it again.
    server.hang_up();
    until("a new socket", async || {
        server.counts() == asked(&[("socket", 1)])
    })
    .await;
    ready(&second).await;
    second.close().await;
    std::fs::remove_dir_all(root).unwrap();
}

fn listed_on_disk(root: &Path) -> usize {
    let bytes = std::fs::read(root.join("acc").join(OVERVIEW)).unwrap();
    let overview: super::Overview = serde_json::from_slice(&bytes).unwrap();
    overview.chats.len()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_reconnect_brings_what_came_meanwhile_over_one_socket() {
    let (root, server) = (root(), Instagram::with_chats(60).await);
    logged_in(&root);
    let accounts = accounts(&root, &server);
    accounts.restore().await.unwrap();
    ready(&accounts).await;
    read_through(&accounts).await;
    server.asked();

    // The app is closed; the person writes in two chats, one of them is
    // read elsewhere, and a new person writes.
    accounts.close().await;
    server.say("1000", "one", false);
    server.say("1000", "two", false);
    server.say("1001", "seen elsewhere", false);
    server.read("1001");
    server.say("1001", "after that", false);
    server.say("1002", "read all", false);
    server.read("1002");
    server.react("1003", 5);
    server.say("9000", "hello, stranger", false);
    server.say("9000", "anyone?", false);
    accounts.restore().await.unwrap();
    ready(&accounts).await;
    until("all of it", async || unread(&accounts, "9000").await == 2).await;
    assert_eq!(unread(&accounts, "1000").await, 2);
    assert_eq!(unread(&accounts, "1001").await, 1);
    assert_eq!(unread(&accounts, "1002").await, 0);
    assert_eq!(listed(&accounts).await, 61);
    // The page is the one the last run loaded; the list is read once, for
    // the chat that was not on it; no chat is read for reactions nobody
    // sees.
    assert_eq!(server.counts(), asked(&[(FIRST, 1), ("socket", 1)]));

    // The same after a drop, while the page shows one of the chats.
    accounts.messages("acc", "acc:1000", None).await.unwrap();
    accounts.updates("acc", false).await.unwrap();
    server.asked();
    server.hang_up();
    // Told in the events: the connection may stand again before a look at it.
    until("the drop", async || {
        let events = accounts.updates("acc", false).await.unwrap();
        events.iter().any(|event| {
            matches!(event, core::LiveEvent::Connection { state } if *state != core::Connection::Ready)
        })
    })
    .await;
    server.say("1000", "three", false);
    ready(&accounts).await;
    until("the message", async || unread(&accounts, "1000").await == 3).await;
    assert_eq!(server.counts(), asked(&[("socket", 1)]));
    let events = accounts.updates("acc", false).await.unwrap();
    let texts: Vec<&str> = events
        .iter()
        .filter_map(|event| match event {
            core::LiveEvent::Message { message, .. } => Some(message.text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(texts, ["three"]);
    accounts.close().await;
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn reading_and_marking_on_another_device_shows_here_at_once() {
    let (root, server) = (root(), Instagram::with_chats(3).await);
    logged_in(&root);
    let accounts = accounts(&root, &server);
    accounts.restore().await.unwrap();
    ready(&accounts).await;
    server.asked();
    server.say("1000", "one", false);
    server.say("1000", "two", false);
    until("the messages", async || {
        unread(&accounts, "1000").await == 2
    })
    .await;
    server.read("1000");
    until("the read", async || unread(&accounts, "1000").await == 0).await;
    server.mark_unread("1000", true);
    until("the mark", async || unread(&accounts, "1000").await == 1).await;
    server.read("1000");
    until("the mark gone", async || {
        unread(&accounts, "1000").await == 0
    })
    .await;
    assert_eq!(server.counts(), asked(&[]), "told live, not read again");
    accounts.close().await;
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_position_instagram_forgot_reads_back_to_the_known_chats_only() {
    let (root, server) = (root(), Instagram::with_chats(400).await);
    logged_in(&root);
    let accounts = accounts(&root, &server);
    accounts.restore().await.unwrap();
    ready(&accounts).await;
    read_through(&accounts).await;
    accounts.messages("acc", "acc:1001", None).await.unwrap();
    accounts.close().await;
    server.asked();

    // Away for so long that Instagram no longer has the changes: 70 chats
    // moved, two of them unread here with three messages each.
    for chat in 10..80 {
        server.say(&(1000 + chat).to_string(), "mine", true);
    }
    for text in ["one", "two", "three"] {
        server.say("1000", text, false);
        server.say("1001", text, false);
    }
    server.forget_changes();
    accounts.restore().await.unwrap();
    ready(&accounts).await;
    until("the counts", async || unread(&accounts, "1000").await == 3).await;
    assert_eq!(unread(&accounts, "1001").await, 3);
    assert_eq!(listed(&accounts).await, 400, "older chats stay");
    // Two pages reach the chats that did not move; each unread chat that
    // moved is counted; the first socket found the position gone.
    assert_eq!(
        server.counts(),
        asked(&[(FIRST, 1), (FURTHER, 1), (THREAD, 2), ("socket", 2)])
    );
    // And what comes next is counted on from there.
    server.say("1000", "four", false);
    until("the next", async || unread(&accounts, "1000").await == 4).await;
    accounts.close().await;
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_person_does_not_wait_for_the_slow_reading() {
    let (root, server) = (root(), Instagram::with_chats(300).await);
    logged_in(&root);
    let mut accounts = accounts(&root, &server);
    // The slow pace is eight seconds and more here, the person's under half
    // a second: a busy machine does not take one for the other.
    accounts.haste = 4;
    accounts.restore().await.unwrap();
    ready(&accounts).await;
    accounts.more_chats("acc", false).await.unwrap();
    until("the next page", async || listed(&accounts).await == 100).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(listed(&accounts).await, 100, "one page for one scroll");
    accounts.more_chats("acc", true).await.unwrap();
    until("the whole list", async || listed(&accounts).await == 300).await;
    accounts.close().await;
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_crash_neither_loses_nor_counts_a_message_twice() {
    let (root, server) = (root(), Instagram::with_chats(10).await);
    logged_in(&root);
    let first = accounts(&root, &server);
    first.restore().await.unwrap();
    ready(&first).await;
    server.say("1000", "one", false);
    server.say("1000", "two", false);
    until("both", async || unread(&first, "1000").await == 2).await;
    // Killed: what is on the disk is from before the messages.
    let kept = std::fs::read(root.join("acc").join(OVERVIEW)).unwrap();
    first.close().await;
    std::fs::write(root.join("acc").join(OVERVIEW), kept).unwrap();
    let second = accounts(&root, &server);
    second.restore().await.unwrap();
    ready(&second).await;
    until("both again", async || unread(&second, "1000").await == 2).await;
    second.close().await;
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_login_is_made_sure_of_with_one_full_reload() {
    let (root, server) = (root(), Instagram::with_chats(10).await);
    logged_in(&root);
    let accounts = accounts(&root, &server);
    accounts.restore().await.unwrap();
    ready(&accounts).await;
    server.asked();

    // Only the gateway's: with a fresh page Instagram takes the login.
    server.refuse_gateway_until_page();
    server.hang_up();
    until("a full reload", async || {
        server.asked().iter().any(|what| what == "page")
    })
    .await;
    ready(&accounts).await;
    accounts.messages("acc", "acc:1000", None).await.unwrap();
    server.asked();

    // Refused again within the hour: the login is over.
    server.refuse_gateway(true);
    server.hang_up();
    until("logged out", async || {
        is(&accounts, core::Connection::LoggedOut).await
    })
    .await;
    assert_eq!(server.counts(), asked(&[("socket", 1)]));
    accounts.close().await;
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_check_stops_every_request_until_it_is_done() {
    let (root, server) = (root(), Instagram::with_chats(10).await);
    logged_in(&root);
    let accounts = accounts(&root, &server);
    accounts.restore().await.unwrap();
    ready(&accounts).await;
    read_through(&accounts).await;
    server.asked();

    // One of the person's own requests hears of it.
    let refused = r#"{"message":"checkpoint_required","checkpoint_url":"/challenge/x/"}"#;
    server.answer_queries(Some(Instead::Status(400, refused)));
    server.answer_page(Some(Instead::Redirect("/challenge/x/")));
    let open = accounts.messages("acc", "acc:1000", None).await;
    assert!(open.unwrap_err().contains("checkpoint"));
    let paused = core::Connection::ActionRequired;
    until("paused", async || is(&accounts, paused).await).await;
    assert_eq!(server.counts(), asked(&[(THREAD, 1)]));

    // Whatever happens now, nothing goes out: 200 seconds at this haste.
    server.say("1000", "missed", false);
    accounts.network_changed("acc").await.unwrap();
    accounts.more_chats("acc", true).await.unwrap();
    for _ in 0..3 {
        accounts
            .messages("acc", "acc:1000", None)
            .await
            .unwrap_err();
        let sent = accounts.send_message("acc", "acc:1000", "x", None).await;
        sent.unwrap_err();
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(server.counts(), asked(&[]));

    // It is not done yet; then it is, and what came meanwhile arrives.
    accounts.try_again("acc").await.unwrap();
    until("a look", async || server.counts() == asked(&[("page", 1)])).await;
    assert!(is(&accounts, paused).await);
    server.answer_queries(None);
    server.answer_page(None);
    until("on again by itself", async || {
        unread(&accounts, "1000").await == 1
    })
    .await;
    ready(&accounts).await;
    accounts.messages("acc", "acc:1000", None).await.unwrap();
    assert_eq!(
        server.counts(),
        asked(&[("page", 1), ("socket", 1), (THREAD, 1)])
    );
    accounts.close().await;
    std::fs::remove_dir_all(root).unwrap();
}

/// The person is done while the app is looking, and Instagram's answer is
/// from before: it loads the page once more, instead of leaving them paused
/// until the next look. Once, however often they say so and however long
/// Instagram goes on asking.
#[tokio::test(flavor = "multi_thread")]
async fn who_is_done_during_a_look_is_not_left_waiting() {
    let (root, server) = (root(), Instagram::with_chats(10).await);
    logged_in(&root);
    server.answer_page(Some(Instead::Redirect("/challenge/x/")));
    // A clock that stands: no look comes by itself.
    let accounts = Accounts {
        clock: Arc::new(|| 1_797_000_000),
        ..accounts(&root, &server)
    };
    accounts.restore().await.unwrap();
    let live = accounts.live("acc").await.unwrap();
    let looks_in = async |seconds: u64| {
        until(&format!("a look in {seconds} s"), async || {
            live.pacer.look(Pace::look_in) == Some(Duration::from_secs(seconds))
        })
        .await;
    };
    let one = asked(&[("page", 1)]);
    looks_in(300).await;
    assert_eq!(server.counts(), one);

    // Still not done.
    server.slow.send_replace(true);
    accounts.try_again("acc").await.unwrap();
    until("a look", async || server.counts() == one).await;
    for _ in 0..3 {
        accounts.try_again("acc").await.unwrap();
    }
    server.slow.send_replace(false);
    looks_in(1_200).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(server.counts(), one);

    // Done by then.
    server.slow.send_replace(true);
    accounts.try_again("acc").await.unwrap();
    until("a look", async || server.counts() == one).await;
    server.answer_page(None);
    accounts.try_again("acc").await.unwrap();
    server.slow.send_replace(false);
    ready(&accounts).await;
    assert_eq!(server.counts().get("page"), Some(&1));
    drop(live);
    accounts.close().await;
    std::fs::remove_dir_all(root).unwrap();
}

/// The calls past the chat list and threads, by name, with their
/// variables but the client-made ids.
pub(super) fn calls(server: &Instagram) -> Vec<(String, serde_json::Value)> {
    server
        .calls()
        .into_iter()
        .map(|(name, mut variables)| {
            if let Some(map) = variables.as_object_mut() {
                map.remove("offline_threading_id");
            }
            (name, variables)
        })
        .collect()
}

pub(super) fn call(
    operation: crate::meta::graphql::Operation,
    variables: serde_json::Value,
) -> (String, serde_json::Value) {
    (operation.name.to_owned(), variables)
}

pub(super) async fn row(accounts: &Accounts, chat: &str) -> Option<core::ChatPreview> {
    accounts
        .chat_previews("acc")
        .await
        .unwrap()
        .into_iter()
        .find(|row| row.id == format!("acc:{chat}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn chat_actions_are_the_web_inboxs_mutations() {
    use crate::api::*;
    use serde_json::json;
    let (root, server) = (root(), Instagram::with_chats(3).await);
    logged_in(&root);
    let accounts = accounts(&root, &server);
    accounts.restore().await.unwrap();
    ready(&accounts).await;
    calls(&server);

    // Mute, pin and unpin: the row says so at once.
    accounts.set_muted("acc", "acc:1000", true).await.unwrap();
    accounts.set_pinned("acc", "acc:1001", true).await.unwrap();
    assert!(row(&accounts, "1000").await.unwrap().muted);
    assert!(row(&accounts, "1001").await.unwrap().pinned);
    accounts.set_pinned("acc", "acc:1001", false).await.unwrap();
    accounts.set_muted("acc", "acc:1000", false).await.unwrap();
    assert_eq!(
        calls(&server),
        [
            call(
                MUTE_THREAD,
                json!({"mute_seconds": -1, "thread_fbid": "1000"})
            ),
            call(PIN_THREAD, json!({"pin": true, "thread_fbid": "1001"})),
            call(UNPIN_THREAD, json!({"pin": false, "thread_fbid": "1001"})),
            call(
                MUTE_THREAD,
                json!({"mute_seconds": 0, "thread_fbid": "1000"})
            ),
        ]
    );

    // Mark unread, then read: the mark goes and the newest is seen.
    accounts
        .set_chat_read("acc", "acc:1002", false)
        .await
        .unwrap();
    assert_eq!(unread(&accounts, "1002").await, 1);
    accounts
        .set_chat_read("acc", "acc:1002", true)
        .await
        .unwrap();
    assert_eq!(unread(&accounts, "1002").await, 0);
    let made = calls(&server);
    assert_eq!(
        made[..2],
        [
            call(MARK_UNREAD, json!({"marked": true, "thread_fbid": "1002"})),
            call(MARK_UNREAD, json!({"marked": false, "thread_fbid": "1002"})),
        ]
    );
    assert_eq!(made[2].0, MARK_READ.name);
    assert_eq!(made[2].1["data"]["message_id"], "mid.2");

    // Delete chat hides it here only.
    let error = accounts.delete_chat("acc", "acc:1000", true).await;
    assert!(error.unwrap_err().contains("for you alone"));
    accounts
        .delete_chat("acc", "acc:1000", false)
        .await
        .unwrap();
    assert_eq!(
        calls(&server),
        [call(
            HIDE_THREAD,
            json!({"should_move_future_requests_to_spam": false, "thread_fbid": "1000"})
        )]
    );
    assert!(row(&accounts, "1000").await.is_none());

    // Edit: an old message is past the web's 15 minutes; a new one of
    // this account's is edited.
    server.now();
    server.say("1001", "typo", true);
    let shown = accounts.messages("acc", "acc:1001", None).await.unwrap();
    let old = shown.iter().find(|m| !m.outgoing).unwrap().id.clone();
    let mine = shown.iter().rfind(|m| m.outgoing).unwrap().id.clone();
    let late = accounts.edit_message("acc", "acc:1001", &old, "x").await;
    assert!(late.unwrap_err().contains("15 minutes"));
    let edited = accounts
        .edit_message("acc", "acc:1001", &mine, "fixed")
        .await
        .unwrap();
    assert_eq!(
        (edited.id.as_str(), edited.text.as_str()),
        (mine.as_str(), "fixed")
    );
    assert!(edited.edited);
    assert_eq!(server.texts("1001"), ["hello", "fixed"]);

    // Unsend: for everyone, by the thread's legacy id.
    let alone = accounts
        .delete_messages("acc", "acc:1001", std::slice::from_ref(&mine), false)
        .await;
    assert!(alone.is_err());
    accounts
        .delete_messages("acc", "acc:1001", std::slice::from_ref(&mine), true)
        .await
        .unwrap();
    assert_eq!(server.texts("1001"), ["hello"]);
    let made = calls(&server);
    assert_eq!(
        made,
        [
            call(
                EDIT_MESSAGE,
                json!({"body": {"sensitive_string_value": "fixed"},
                    "target_message_id": mine, "thread_id": "1001"})
            ),
            call(
                UNSEND_MESSAGE,
                json!({"message_id": mine, "send_data": {"thread_id": "legacy-1001"}})
            ),
        ]
    );

    // Requests: one accepted joins the list, one turned down goes.
    server.request("2000", "hi there");
    server.request("2001", "buy this");
    let requests = accounts.message_requests("acc").await.unwrap();
    let ids: Vec<&str> = requests.iter().map(|row| row.id.as_str()).collect();
    assert_eq!(ids, ["acc:2000", "acc:2001"]);
    assert!(row(&accounts, "2000").await.is_none());
    accounts
        .answer_request("acc", "acc:2000", true)
        .await
        .unwrap();
    accounts
        .answer_request("acc", "acc:2001", false)
        .await
        .unwrap();
    assert!(row(&accounts, "2000").await.is_some());
    assert!(accounts.message_requests("acc").await.unwrap().is_empty());
    assert_eq!(
        calls(&server),
        [
            call(
                ACCEPT_REQUEST,
                json!({"ig_inbox_folder": null, "thread_fbid": "2000"})
            ),
            call(
                DELETE_REQUESTS,
                json!({"should_move_future_requests_to_spam": false, "thread_fbids": ["2001"]})
            ),
        ]
    );
    accounts.close().await;
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn people_stories_and_posts_are_the_web_clients_queries() {
    use crate::api::*;
    use core::{PersonAction as Do, Relation};
    use serde_json::json;
    let (root, server) = (root(), Instagram::with_chats(2).await);
    logged_in(&root);
    let accounts = accounts(&root, &server);
    accounts.restore().await.unwrap();
    ready(&accounts).await;
    calls(&server);

    // Found, followed and unfollowed; each change read back from the card.
    let found = accounts.find_people("acc", "carol").await.unwrap();
    assert_eq!(found.len(), 1);
    let carol = &found[0];
    assert_eq!(
        (
            carol.user.as_str(),
            carol.name.as_str(),
            carol.username.as_str()
        ),
        ("5000", "Carol", "carol_test")
    );
    assert_eq!(carol.link, "https://www.instagram.com/carol_test/");
    assert_eq!(
        (carol.relation, carol.actions.as_slice()),
        (Relation::None, &[Do::Follow, Do::Block][..])
    );
    assert!(carol.photo.is_some() && carol.chat_id.is_none());
    let followed = accounts.relate("acc", "5000", Do::Follow).await.unwrap();
    assert_eq!(followed.relation, Relation::Following);
    assert_eq!(followed.actions, [Do::Unfollow, Do::Block]);
    let unfollowed = accounts.relate("acc", "5000", Do::Unfollow).await.unwrap();
    assert_eq!(unfollowed.relation, Relation::None);
    let made = calls(&server);
    let names: Vec<&str> = made.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names,
        [
            TOPSEARCH.name,
            FOLLOW.name,
            HOVER_CARD.name,
            // The bio is not on the card; asked for once.
            PROFILE_PAGE.name,
            UNFOLLOW.name,
            HOVER_CARD.name
        ]
    );
    assert_eq!(made[3].1["id"], "5000");
    assert_eq!(followed.bio, "Grows tomatoes\nand basil");
    assert_eq!(unfollowed.bio, followed.bio);
    assert_eq!(made[0].1["data"]["query"], "carol");
    assert_eq!(made[0].1["data"]["search_surface"], "web_top_search");
    assert_eq!(
        made[1].1,
        json!({"container_module": "profile", "nav_chain": "", "target_user_id": "5000"})
    );

    // Who asked to follow, and the answer.
    let asking = accounts.people_asking("acc").await.unwrap();
    assert_eq!(asking.len(), 1);
    assert_eq!(asking[0].relation, Relation::Asks);
    assert_eq!(
        asking[0].actions,
        [Do::Accept, Do::Decline, Do::Follow, Do::Block]
    );
    accounts.relate("acc", "5001", Do::Accept).await.unwrap();
    let made = calls(&server);
    assert_eq!(made[0].0, FOLLOW_REQUESTS.name);
    assert_eq!(
        made[1],
        call(APPROVE_FOLLOW, json!({"target_user_id": "5001"}))
    );

    // The current profile photo, large.
    let photos = accounts.profile_photos("acc", "5000", None).await.unwrap();
    assert_eq!(photos.photos.len(), 1);
    assert_eq!(
        photos.photos[0].media.as_ref().unwrap().kind,
        core::MediaKind::Photo
    );
    assert!(accounts
        .profile_photos("acc", "5000", Some("more"))
        .await
        .unwrap()
        .photos
        .is_empty());

    // Stories: the tray, then Carol's, oldest first, a video with its
    // picture; and no call that marks one seen.
    let authors = accounts.story_authors("acc").await.unwrap();
    assert_eq!(authors.len(), 1);
    assert_eq!(
        (authors[0].person.user.as_str(), authors[0].newest),
        ("5000", 1_797_000_600)
    );
    let stories = accounts.stories("acc", "5000").await.unwrap();
    let ids: Vec<&str> = stories.iter().map(|s| s.message.id.as_str()).collect();
    assert_eq!(ids, ["800", "801"]);
    assert_eq!(stories[0].until, 1_797_086_400);
    assert_eq!(
        stories[0].link,
        "https://www.instagram.com/stories/carol_test/800/"
    );
    let video = stories[1].message.media.as_ref().unwrap();
    assert_eq!((video.kind, video.duration), (core::MediaKind::Video, 5));
    assert!(video.thumb_file_id.is_some());
    assert!(accounts.stories("acc", "5001").await.unwrap().is_empty());
    assert!(stories[0].can_reply && stories[0].can_react);

    // Answered in a DM, with words or an emoji; still nothing marks it seen.
    let answer = accounts
        .answer_story("acc", "5000", "800", Some("Nice"), None)
        .await
        .unwrap();
    assert_eq!(
        (answer.id.as_str(), answer.text.as_str()),
        ("mid.$story-reply", "Nice")
    );
    assert!(answer.outgoing);
    assert_eq!(answer.date, 1_797_000_900);
    accounts
        .answer_story("acc", "5000", "801", None, Some("\u{1f525}"))
        .await
        .unwrap();
    assert!(accounts
        .answer_story("acc", "5000", "../x", Some("x"), None)
        .await
        .is_err());
    let answers: Vec<_> = calls(&server)
        .into_iter()
        .filter(|(name, _)| name == STORY_REPLY.name)
        .map(|(_, variables)| variables)
        .collect();
    assert_eq!(answers.len(), 2);
    let words = &answers[0];
    assert_eq!(words["data"]["media_id"], "800_5000");
    assert_eq!(words["data"]["reel_id"], "5000");
    assert_eq!(words["data"]["text"]["sensitive_string_value"], "Nice");
    assert!(words["data"]["reaction_emoji"].is_null());
    assert_eq!(words["send_data"]["recipient_users"], r#"["5000"]"#);
    assert!(words["send_data"]["thread_id"].is_null());
    assert_eq!(
        words["data"]["share_client_context"],
        words["send_data"]["offline_threading_id"]
    );
    assert_eq!(answers[1]["data"]["reaction_emoji"], "\u{1f525}");
    assert!(answers[1]["data"]["text"].is_null());

    // Instagram's answer does not say which one was given: it is kept here,
    // over a restart too.
    let given = |stories: &[core::Story]| -> Vec<Vec<(String, bool)>> {
        let all = stories.iter().map(|story| &story.message.reactions);
        all.map(|given| given.iter().map(|r| (r.emoji.clone(), r.chosen)).collect())
            .collect()
    };
    let fire = vec![vec![], vec![("\u{1f525}".to_owned(), true)]];
    assert_eq!(given(&accounts.stories("acc", "5000").await.unwrap()), fire);
    accounts.close().await;
    let accounts = self::accounts(&root, &server);
    accounts.restore().await.unwrap();
    ready(&accounts).await;
    assert_eq!(given(&accounts.stories("acc", "5000").await.unwrap()), fire);

    // Posts: an album as one message per part, the words with the first.
    let page = accounts.posts("acc", "5000", None).await.unwrap();
    assert_eq!(page.posts.len(), 2);
    assert_eq!(page.next.as_deref(), Some("c1"));
    let album = &page.posts[0];
    assert_eq!(album.link, "https://www.instagram.com/p/C900/");
    assert_eq!(album.messages.len(), 2);
    assert_eq!(album.messages[0].text, "A day out");
    assert_eq!(album.messages[0].album.as_deref(), Some("900"));
    assert_eq!(
        album.messages[1].media.as_ref().unwrap().kind,
        core::MediaKind::Video
    );
    let rest = accounts.posts("acc", "5000", Some("c1")).await.unwrap();
    assert!(rest.posts.is_empty() && rest.next.is_none());
    let made = calls(&server);
    assert!(
        made.iter().all(|(name, _)| !name.contains("Seen")),
        "{made:?}"
    );
    assert_eq!(made.last().unwrap().1["after"], "c1");
    assert_eq!(made.last().unwrap().1["username"], "carol_test");

    // A chat with someone: the dialog there is; none is made.
    let chat = accounts.person_chat("acc", "51000").await.unwrap();
    assert_eq!(chat.id, "acc:1000");
    assert!(accounts.person_chat("acc", "5000").await.is_err());
    let of_chat = accounts.person_of_chat("acc", "acc:1000").await;
    assert_eq!(
        of_chat.unwrap().unwrap().chat_id.as_deref(),
        Some("acc:1000")
    );
    accounts.close().await;
    std::fs::remove_dir_all(root).unwrap();
}

/// Without a network a text shows as being sent; the network back, each
/// goes out once, in the order written.
#[tokio::test(flavor = "multi_thread")]
async fn texts_written_without_a_network_go_out_once_it_is_back() {
    let (root, server) = (root(), Instagram::with_chats(3).await);
    logged_in(&root);
    let accounts = accounts(&root, &server);
    accounts.restore().await.unwrap();
    ready(&accounts).await;
    accounts.lose_network("acc", true).await.unwrap();
    let send = async |chat: &str, text: &str| {
        accounts
            .send_message("acc", chat, text, None)
            .await
            .unwrap()
    };
    let one = send("acc:1000", "one").await;
    assert_eq!(one.sending, Some(core::Sending::Pending));
    until("the loss", async || {
        is(&accounts, core::Connection::WaitingForNetwork).await
    })
    .await;
    let two = send("acc:1000", "two").await;
    assert_eq!(two.sending, Some(core::Sending::Pending));
    accounts
        .messages("acc", "acc:1000", None)
        .await
        .unwrap_err();
    assert_eq!(server.texts("1000"), ["hello"]);

    // The client is gone before the account says it waits: another chat's waits too.
    let live = accounts.live("acc").await.unwrap();
    live.connection(core::Connection::Ready);
    let three = send("acc:1001", "three").await;
    assert_eq!(three.sending, Some(core::Sending::Pending));

    accounts.lose_network("acc", false).await.unwrap();
    let mut told = Vec::new();
    until("all sent", async || {
        for event in accounts.updates("acc", true).await.unwrap() {
            match event {
                core::LiveEvent::Sent {
                    old_id, message, ..
                } => {
                    assert_eq!(message.sending, None);
                    told.push(old_id);
                }
                core::LiveEvent::SendFailed { message, .. } => panic!("{:?}", message.sending),
                _ => {}
            }
        }
        told.len() == 3
    })
    .await;
    told.retain(|id| *id != three.id);
    // The page may be told of the second first; the order they went in is
    // the server's, below.
    told.sort_unstable();
    let mut both = [one.id, two.id];
    both.sort_unstable();
    assert_eq!(told, both);
    assert_eq!(server.texts("1001"), ["hello", "three"]);
    assert_eq!(server.texts("1000"), ["hello", "one", "two"]);
    let page = accounts.messages("acc", "acc:1000", None).await.unwrap();
    assert!(page.iter().all(|message| message.sending.is_none()));
    ready(&accounts).await;
    accounts.close().await;
    std::fs::remove_dir_all(root).unwrap();
}

/// Ghost mode asks for no read mark and no typing; what the client does by
/// itself (it connects, hears, reads histories and sends) tells neither.
#[tokio::test(flavor = "multi_thread")]
async fn in_ghost_mode_nothing_is_told() {
    let (root, server) = (root(), Instagram::with_chats(3).await);
    logged_in(&root);
    let accounts = accounts(&root, &server);
    accounts.restore().await.unwrap();
    ready(&accounts).await;
    crm_chat_network::Network::set_ghost(&accounts, "acc", true)
        .await
        .unwrap();
    server.say("1000", "seen?", false);
    until("the message", async || {
        let page = accounts.messages("acc", "acc:1000", None).await.unwrap();
        page.iter().any(|message| message.text == "seen?")
    })
    .await;
    accounts
        .send_message("acc", "acc:1000", "a word", None)
        .await
        .unwrap();
    until("the answer", async || {
        server.texts("1000").contains(&"a word".to_owned())
    })
    .await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let told = server.calls();
    assert!(
        told.iter()
            .all(|(name, _)| name != crate::api::MARK_READ.name),
        "{told:?}"
    );
    assert!(server.typed().is_empty());
    accounts.close().await;
    std::fs::remove_dir_all(root).unwrap();
}

/// A file whose answer stays on its way: its address, when it is asked for,
/// and what lets the answer go.
fn slow_file() -> (
    String,
    tokio::sync::oneshot::Receiver<()>,
    std::sync::mpsc::Sender<()>,
) {
    use std::io::{Read as _, Write as _};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    let address = listener.local_addr().expect("an address");
    let (asked, wait_asked) = tokio::sync::oneshot::channel();
    let (go, wait_go) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("a request");
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            let mut byte = [0];
            stream.read_exact(&mut byte).expect("a request");
            head.push(byte[0]);
        }
        let _ = asked.send(());
        let _ = wait_go.recv();
        let answer = b"HTTP/1.1 200 OK\r\ncontent-length: 5\r\nconnection: close\r\n\r\nphoto";
        let _ = stream.write_all(answer);
    });
    (format!("http://{address}/photo.jpg"), wait_asked, go)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_comes_late_does_not_bring_a_removed_account_back() {
    let (root, server) = (root(), Instagram::with_chats(1).await);
    logged_in(&root);
    let accounts = accounts(&root, &server);
    accounts.restore().await.unwrap();
    ready(&accounts).await;
    let live = accounts.live("acc").await.unwrap();
    let file = |url: String| {
        let key = url.clone();
        let from = None;
        lock(&live.files)
            .id(super::File { key, url, from })
            .unwrap()
    };
    // While the account is there, the file is kept.
    let (url, _, go) = slow_file();
    go.send(()).unwrap();
    let path = accounts.file_path("acc", file(url)).await.unwrap();
    assert_eq!(std::fs::read(path).unwrap(), b"photo");

    let (url, asked, go) = slow_file();
    let (read, ()) = tokio::join!(accounts.file_path("acc", file(url)), async {
        asked.await.unwrap();
        accounts.logout("acc").await.unwrap();
        assert!(!root.join("acc").exists());
        go.send(()).unwrap();
    });
    assert!(read.is_err());
    assert!(!root.join("acc").exists(), "the account came back");
    std::fs::remove_dir_all(root).unwrap();
}

/// A server of files: an address with `old` in it has expired.
fn signed_files() -> String {
    use std::io::{Read as _, Write as _};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    let address = listener.local_addr().expect("an address");
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.expect("a request");
            let mut head = Vec::new();
            while !head.ends_with(b"\r\n\r\n") {
                let mut byte = [0];
                stream.read_exact(&mut byte).expect("a request");
                head.push(byte[0]);
            }
            let old = String::from_utf8_lossy(&head).contains("sig=old");
            let answer: &[u8] = if old {
                b"HTTP/1.1 403 Forbidden\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
            } else {
                b"HTTP/1.1 200 OK\r\ncontent-length: 5\r\nconnection: close\r\n\r\nphoto"
            };
            let _ = stream.write_all(answer);
        }
    });
    format!("http://{address}")
}

/// Instagram signs its files' addresses for a while. One that expired is
/// read again from the chat, however far back the message is, and brings
/// new ones for the other files on the way.
#[tokio::test(flavor = "multi_thread")]
async fn a_photo_whose_address_expired_comes_from_a_new_one() {
    let (root, server) = (root(), Instagram::with_chats(1).await);
    logged_in(&root);
    let cdn = signed_files();
    let photo = |name: &str| {
        let mut photo = crate::fake::chats::photo(name);
        photo["content"]["attachments"][0]["attachment_cdn_url"] =
            serde_json::json!(format!("{cdn}/{name}.jpg?sig=new"));
        photo
    };
    let id = |made: serde_json::Value| made["message_id"].as_str().expect("an id").to_owned();
    let first = id(server.message("1000", "51000", photo("first")));
    for _ in 0..60 {
        server.say("1000", "more", false);
    }
    let last = id(server.message("1000", "51000", photo("last")));
    let accounts = accounts(&root, &server);
    accounts.restore().await.unwrap();
    ready(&accounts).await;
    let live = accounts.live("acc").await.unwrap();
    let file = |name: &str, message_id: &str| {
        let file = super::File {
            key: format!("{message_id}#0"),
            url: format!("{cdn}/{name}.jpg?sig=old"),
            from: Some(super::MediaAt {
                chat_id: "1000".into(),
                message_id: message_id.into(),
                index: 0,
                preview: false,
                share: false,
            }),
        };
        lock(&live.files).id(file).unwrap()
    };
    let (first, last) = (file("first", &first), file("last", &last));
    // One of no message there: the chat is read for it once, not each time.
    let gone = file("gone", "mid.none");
    for _ in 0..2 {
        assert!(accounts.file_path("acc", gone).await.is_err());
    }
    let asked = server.asked();
    let read = asked
        .iter()
        .filter(|name| **name == crate::api::MESSAGES.name);
    assert_eq!(read.count(), 1, "{asked:?}");
    // Reading it renewed the others.
    let path = accounts.file_path("acc", first).await.unwrap();
    assert_eq!(std::fs::read(path).unwrap(), b"photo");
    assert_eq!(
        lock(&live.files).get(last).unwrap().url,
        format!("{cdn}/last.jpg?sig=new")
    );
    accounts.close().await;
    std::fs::remove_dir_all(root).unwrap();
}
