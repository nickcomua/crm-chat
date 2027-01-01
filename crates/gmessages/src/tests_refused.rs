//! Google's relay refuses a request: the login may need a renewal, be over,
//! or be good all the same.

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crm_chat_account_kit::Accounts;
use crm_chat_core::{Connection, LiveEvent, SendOptions, Sending};
use crm_chat_network::Network;

use crate::client::{GoogleMessages, Pace};
use crate::fake::{text, with_ann, Fake};
use crate::profile::login_profile;
use crate::session::now;
use crate::tests::{until, Setup};
use crate::tests_google::Window;
use crate::wire::{self, Action};

const NOT_PAIRED: &str = "This device is not paired with the phone any more";

async fn with_a_chat() -> Setup {
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    Setup::paired(fake).await
}

/// Sends, and answers why that failed, if it did.
async fn say(setup: &Setup, words: &str) -> Option<String> {
    let options = SendOptions::default();
    let sent = setup
        .network
        .send_message("a", "a:7", words, None, &options);
    match sent.await {
        Ok(message) => match message.sending {
            Some(Sending::Failed { error, .. }) => Some(error),
            _ => None,
        },
        Err(error) => Some(error.to_string()),
    }
}

fn handed(setup: &Setup) -> usize {
    let sent: Vec<wire::SendMessage> = setup.fake.asked(Action::SendMessage);
    sent.len()
}

async fn connection(setup: &Setup) -> Connection {
    setup.network.connection("a").await.unwrap()
}

#[tokio::test]
async fn a_token_google_lost_is_renewed_and_the_message_goes_once() {
    // Asked first whether the chat goes by RCS, or not: whichever request is
    // the refused one.
    for carrier in [false, true] {
        let mut setup = with_a_chat().await;
        if carrier {
            setup = setup.carrier().await;
        }
        let tokens = setup.fake.tokens_given();
        setup.fake.loses_token();
        assert_eq!(say(&setup, "hello").await, None);
        assert_eq!(handed(&setup), 1);
        assert_eq!(setup.fake.tokens_given(), tokens + 1, "one renewal");
        assert_eq!(connection(&setup).await, Connection::Ready);
        assert!(!setup.fake.refused().is_empty());
    }
}

#[tokio::test]
async fn a_request_refused_with_a_good_login_is_said_as_it_is() {
    let setup = with_a_chat().await.carrier().await;
    let tokens = setup.fake.tokens_given();
    setup.fake.refuses_requests(Some(5));
    for _ in 0..2 {
        let why = say(&setup, "hello").await.unwrap();
        assert!(
            why.contains("code 5") && why.contains("still paired"),
            "{why}"
        );
        assert!(!why.contains(NOT_PAIRED));
    }
    // Not anew for each: it did not help.
    assert_eq!(setup.fake.tokens_given(), tokens + 1);
    assert_eq!(handed(&setup), 0);
    assert_eq!(connection(&setup).await, Connection::Ready);
    setup.fake.refuses_requests(None);
    assert_eq!(say(&setup, "hello").await, None);
    assert_eq!(handed(&setup), 1);
}

#[tokio::test]
async fn a_login_google_does_not_renew_is_over_and_says_so() {
    let setup = with_a_chat().await;
    // The long poll stays open, and says nothing of it.
    setup.fake.forgets_login();
    assert_eq!(say(&setup, "hello").await.unwrap(), NOT_PAIRED);
    until("the end", || async {
        (connection(&setup).await == Connection::LoggedOut).then_some(())
    })
    .await;
    assert_eq!(handed(&setup), 0);
}

#[tokio::test]
async fn a_poll_with_a_lost_token_does_not_end_the_login() {
    let setup = with_a_chat().await;
    setup.fake.loses_token();
    setup.fake.drop_poll();
    setup.fake.text(text("m1", "7", "2", 1000, "after it"));
    setup
        .held("7", |all| all.iter().any(|m| m.id == "m1"))
        .await;
    let events = setup.network.updates("a", false).await.unwrap();
    assert!(!events.iter().any(|event| matches!(
        event,
        LiveEvent::Connection { state } if *state == Connection::LoggedOut
    )));
}

#[tokio::test]
async fn a_message_that_may_have_gone_is_not_sent_again() {
    let setup = with_a_chat().await.carrier().await;
    let tokens = setup.fake.tokens_given();
    setup.fake.answers_unclearly();
    let why = say(&setup, "hello").await;
    // Its copy may say in time that it went.
    assert!(why.is_none_or(|why| why.contains("503")));
    assert_eq!(handed(&setup), 1);
    assert_eq!(setup.fake.tokens_given(), tokens);
}

/// Once a login is over, the person's new one takes its place: in the browser
/// that is logged in to Google already, with one click and one emoji.
#[tokio::test]
async fn logging_in_again_keeps_the_chats_and_asks_once() {
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    fake.had(text("m1", "7", "2", 1000, "before"));
    fake.wants_proof(true);
    let window = Window::proves();
    let setup = Setup::with(fake, window.clone());
    let profile = login_profile(&setup.root, "a", None).unwrap();
    setup.log_in("a").await;
    setup.ready().await;
    setup.held("7", |all| all.len() == 1).await;
    setup.fake.forgets_login();
    assert_eq!(say(&setup, "hello").await.unwrap(), NOT_PAIRED);
    until("the end", || async {
        (connection(&setup).await == Connection::LoggedOut).then_some(())
    })
    .await;
    // What was not sent is there still, to be sent again.
    assert_eq!(setup.messages("7").await.len(), 2);

    let checks = window.asked().len();
    setup.network.logs_in_again("b", "a");
    let again = login_profile(&setup.root, "b", Some("a")).unwrap();
    assert_eq!(again, profile, "the browser that is logged in");
    let account = setup.log_in("b").await;
    assert_eq!(account.id, "a");
    setup.ready().await;
    let asked = window.asked();
    assert_eq!(asked.len(), checks + 1, "one click");
    let last = asked.last().unwrap();
    assert!(last.person);
    assert_eq!(last.profile.as_ref(), Some(&profile));
    assert_eq!(setup.fake.logged_out(), 0, "Google's login goes on");
    assert!(profile.exists());

    let accounts = setup.network.restore().await.unwrap();
    assert_eq!(accounts.len(), 1);
    let words: Vec<String> = setup
        .messages("7")
        .await
        .into_iter()
        .map(|m| m.text)
        .collect();
    assert_eq!(words, ["before", "hello"]);
    assert_eq!(say(&setup, "after").await, None);
    assert_eq!(handed(&setup), 1);
}

/// A new login that comes to nothing takes nothing from the account.
#[tokio::test]
async fn a_new_login_that_fails_leaves_the_account_and_its_browser() {
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    let setup = Setup::with(fake, Window::proves());
    let profile = login_profile(&setup.root, "a", None).unwrap();
    setup.log_in("a").await;
    setup.ready().await;
    setup.network.logs_in_again("b", "a");
    login_profile(&setup.root, "b", Some("a")).unwrap();
    setup.fake.google_refuses(16, 0);
    setup.window_done("b").await;
    until("the end of the login", || async {
        setup.network.poll("b").await.err()
    })
    .await;
    assert!(!setup.root.join("b").exists());
    assert_eq!(setup.network.restore().await.unwrap().len(), 1);
    assert_eq!(login_profile(&setup.root, "c", Some("a")).unwrap(), profile);
}

/// While the device sleeps the long poll dies unheard. Awake again, the
/// account looks at once, and says that its login is over before anybody
/// writes something.
#[tokio::test]
async fn after_a_sleep_an_ended_login_shows_without_a_message() {
    static ASLEEP: AtomicI64 = AtomicI64::new(0);
    let setup = with_a_chat().await;
    let short = Duration::from_millis(20);
    let network: Arc<dyn Network> = Arc::new(Accounts::new(
        &setup.root,
        GoogleMessages {
            hosts: setup.fake.hosts(),
            pace: Pace {
                settle: short,
                acknowledge: short,
                // Nothing else asks the relay meanwhile.
                ping: Duration::from_secs(3600),
                ..Pace::default()
            },
            wall: || now() + ASLEEP.load(Ordering::Relaxed),
            window: None,
        },
    ));
    let state = async || network.connection("a").await.unwrap();
    setup.network.close().await;
    network.restore().await.unwrap();
    until("the connection", || async {
        (state().await == Connection::Ready).then_some(())
    })
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    setup.fake.forgets_login();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        state().await,
        Connection::Ready,
        "the dead poll says nothing"
    );
    ASLEEP.store(8 * 60 * 60 * 1000, Ordering::Relaxed);
    until("the end", || async {
        (state().await == Connection::LoggedOut).then_some(())
    })
    .await;
    assert_eq!(handed(&setup), 0);
    network.close().await;
}
