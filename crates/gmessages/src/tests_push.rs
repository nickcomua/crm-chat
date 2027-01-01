//! Where the account's pushes go, as the relay is told it.

use crm_chat_core::{Connection, PushAddress, WebPushAddress};

use crate::fake::{with_ann, Fake};
use crate::tests::{network, until, Setup};

fn address(endpoint: &str) -> Option<PushAddress> {
    Some(PushAddress::WebPush(WebPushAddress {
        endpoint: endpoint.into(),
        p256dh: "key".into(),
        auth: "secret".into(),
    }))
}

fn said(endpoint: &str) -> Option<Vec<String>> {
    let said = ["messages_web", endpoint, "key", "secret"];
    Some(said.map(str::to_owned).to_vec())
}

async fn paired() -> Setup {
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    Setup::paired(fake).await
}

async fn goes(setup: &Setup, to: Option<Vec<String>>) {
    until("the push address", || async {
        (setup.fake.pushes() == to).then_some(())
    })
    .await;
}

#[tokio::test]
async fn the_relay_is_told_where_pushes_go() {
    let setup = paired().await;
    assert!(setup.network.pushes());
    let key = setup.network.push_key().expect("a key");
    // As the connector on Android wants it: an uncompressed P-256 point.
    assert_eq!(key.len(), 87);
    let to = |address| setup.network.set_push_address("a", address);
    to(address("https://push.example.org/1")).await.unwrap();
    goes(&setup, said("https://push.example.org/1")).await;
    to(address("https://push.example.org/2")).await.unwrap();
    goes(&setup, said("https://push.example.org/2")).await;
    // The same again is no news.
    let tokens = setup.fake.tokens_given();
    to(address("https://push.example.org/2")).await.unwrap();
    // The renewed login works.
    setup.say("7", "with the token of that", None).await;
    assert_eq!(setup.fake.tokens_given(), tokens);
    to(None).await.unwrap();
    goes(&setup, None).await;
    assert!(setup.network.set_push_address("b", None).await.is_err());
}

#[tokio::test]
async fn an_address_that_came_while_the_app_was_closed_is_given_at_the_start() {
    let setup = paired().await;
    setup.network.close().await;
    let again = network(&setup.fake, &setup.root);
    let to = address("https://push.example.org/1");
    again.set_push_address("a", to).await.unwrap();
    assert_eq!(setup.fake.pushes(), None);
    again.restore().await.unwrap();
    goes(&setup, said("https://push.example.org/1")).await;
    again.close().await;
}

/// However Google refuses the address: the login goes on, is renewed without
/// it, and Google is not asked again and again.
#[tokio::test]
async fn an_address_the_relay_refuses_does_not_end_the_login() {
    for (status, body, code) in [
        (400, "[3]", 400),
        (401, "[16]", 16),
        (404, "[5]", 5),
        (403, "[7]", 7),
    ] {
        let fake = Fake::start().await;
        fake.have(with_ann("7"));
        fake.takes_no_pushes(status, body);
        let setup = Setup::paired(fake).await;
        let to = address("https://push.example.org/1");
        setup.network.set_push_address("a", to).await.unwrap();
        let state = until("the refusal", || async {
            let state = setup.network.push_state("a").await.unwrap().unwrap();
            state.refused.is_some().then_some(state)
        })
        .await;
        let why = format!("Google did not take the address (code {code})");
        assert_eq!(state.refused, Some(why));
        assert!(state.address && state.given.is_none() && state.last.is_none());
        setup.say("7", "still here", None).await;
        setup.network.close().await;
        // The next start's renewal is due.
        setup.fake.expire_tokens(&setup.root.join("a"));
        let before = setup.fake.tokens_given();
        let again = network(&setup.fake, &setup.root);
        again.restore().await.unwrap();
        until("the connection", || async {
            (again.connection("a").await.ok()? == Connection::Ready).then_some(())
        })
        .await;
        assert_eq!(setup.fake.tokens_given(), before + 1);
        assert_eq!(setup.fake.pushes(), None);
        assert_eq!(setup.fake.pushes_given(), 1);
        again.close().await;
    }
}

/// Google took the address once and refuses it with a later renewal.
#[tokio::test]
async fn a_renewal_does_not_fail_over_an_address_that_was_taken() {
    let setup = paired().await;
    let to = address("https://push.example.org/1");
    setup.network.set_push_address("a", to).await.unwrap();
    goes(&setup, said("https://push.example.org/1")).await;
    setup.network.close().await;
    setup.fake.takes_no_pushes(404, "[5]");
    setup.fake.expire_tokens(&setup.root.join("a"));
    let again = network(&setup.fake, &setup.root);
    again.restore().await.unwrap();
    until("the connection", || async {
        (again.connection("a").await.ok()? == Connection::Ready).then_some(())
    })
    .await;
    assert_eq!(setup.fake.pushes_given(), 2);
    again.close().await;
}

#[tokio::test]
async fn it_is_told_whether_google_has_the_address_and_when_a_push_came() {
    let setup = paired().await;
    let state = || async { setup.network.push_state("a").await.unwrap().unwrap() };
    assert_eq!(state().await, crm_chat_core::PushState::default());
    let to = address("https://push.example.org/1");
    setup.network.set_push_address("a", to).await.unwrap();
    until("the time it was given", || async {
        state().await.given.map(|_| ())
    })
    .await;
    assert_eq!(state().await.last, None);
    setup.network.push_came("a");
    assert!(state().await.last.is_some() && state().await.refused.is_none());
}

#[tokio::test]
async fn logging_out_makes_google_forget_the_address() {
    let setup = paired().await;
    let to = address("https://push.example.org/1");
    setup.network.set_push_address("a", to).await.unwrap();
    goes(&setup, said("https://push.example.org/1")).await;
    setup.network.logout("a").await.unwrap();
    assert_eq!(setup.fake.pushes(), None);
    assert_eq!(setup.fake.pushes_given(), 2);
}

#[tokio::test]
async fn a_new_login_of_the_account_keeps_its_address() {
    let setup = paired().await;
    let to = address("https://push.example.org/1");
    setup.network.set_push_address("a", to).await.unwrap();
    goes(&setup, said("https://push.example.org/1")).await;
    setup.fake.unpair();
    until("the end", || async {
        (setup.network.connection("a").await.ok()? == Connection::LoggedOut).then_some(())
    })
    .await;
    setup.fake.forgets_pushes();
    assert_eq!(setup.log_in("b").await.id, "a");
    goes(&setup, said("https://push.example.org/1")).await;
}

/// A renewal for a command is answered only once the account is closed and
/// `then` has happened to its folder.
async fn answered_late(then: impl FnOnce(&std::path::Path)) -> (Setup, std::path::PathBuf) {
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    fake.brief_tokens();
    let setup = Setup::paired(fake).await;
    let dir = setup.root.join("a");
    setup.fake.hold_renewals(true);
    let held = setup.fake.renewals_held();
    let upload = crate::tests::document(&setup, "on its way").await;
    let network = std::sync::Arc::clone(&setup.network);
    let command = tokio::spawn(async move { network.send_media("a", "a:7", upload).await });
    until("a renewal under way", || async {
        (setup.fake.renewals_held() > held).then_some(())
    })
    .await;
    setup.network.close().await;
    // The account's own task is over; the command has its turn now.
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    then(&dir);
    setup.fake.hold_renewals(false);
    let ended = tokio::time::timeout(std::time::Duration::from_secs(20), command).await;
    let _ = ended.expect("the command ends").expect("no panic");
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    (setup, dir)
}

#[tokio::test]
async fn a_late_renewal_does_not_write_over_a_new_login() {
    let new = b"a new login";
    let (_setup, dir) = answered_late(|dir| {
        std::fs::write(dir.join("session.json"), new).unwrap();
    })
    .await;
    assert_eq!(std::fs::read(dir.join("session.json")).unwrap(), new);
}

#[tokio::test]
async fn a_late_renewal_does_not_bring_a_removed_account_back() {
    let (_setup, dir) = answered_late(|dir| std::fs::remove_dir_all(dir).unwrap()).await;
    assert!(!dir.join("session.json").exists());
}
