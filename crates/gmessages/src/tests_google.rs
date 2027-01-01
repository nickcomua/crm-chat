//! Logging in with the Google account, against the relay and phone in
//! `fake`. They take a pairing without the statement Google's own page
//! sends, which a real phone may not (`docs/plans/new-networks.md`).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crm_chat_core::{Account, AuthStep, Connection};
use crm_chat_network::{
    async_trait, BrowserIdentity, LoginKind, LoginMethod, WindowCookie, WindowLogin,
};

use crate::check::{CheckPage, CheckWindow, Checked, NoCheck};
use crate::fake::{text, with_ann, Fake, OLD_PHONE, PHONE};
use crate::profile::login_profile;
use crate::self_test::{self_test_at, Try};
use crate::session::{now, COOKIES, FILE};
use crate::tests::{network, until, Setup};

const ALL: [&str; 6] = ["SID", "HSID", "SSID", "OSID", "APISID", "SAPISID"];

fn window(url: &str, names: &[&str]) -> WindowLogin {
    WindowLogin {
        url: url.to_owned(),
        cookies: names
            .iter()
            .map(|name| WindowCookie {
                name: (*name).to_owned(),
                value: name.to_lowercase(),
                domain: "127.0.0.1".into(),
                path: "/".into(),
                expires: None,
                secure: false,
                http_only: true,
            })
            .collect(),
        identity: BrowserIdentity {
            user_agent: "Mozilla/5.0 (the login window)".into(),
            client_hints: Vec::new(),
            accept_language: "en-US".into(),
            time_zone: String::new(),
        },
        stored: BTreeMap::new(),
        late: false,
    }
}

impl Setup {
    /// The window is through: the login goes on without it.
    pub(crate) async fn window_done(&self, id: &str) {
        let step = self.network.begin_login(id, LoginMethod::Window).await;
        assert!(matches!(step, Ok(AuthStep::Window { .. })));
        let mut login = window(&format!("{}/web/config", self.fake.address), &ALL);
        // Each window has cookies of its own.
        login.cookies[1].value = crm_chat_account_kit::files::random_hex(8);
        let step = self.network.finish_window(id, login).await.unwrap();
        assert_eq!(
            step,
            Some(AuthStep::Emoji {
                id: id.to_owned(),
                emoji: String::new()
            })
        );
    }

    /// The emoji the app shows, once the phone asks for it too.
    async fn emoji(&self, id: &str) -> String {
        until("the emoji", || async {
            self.fake.emoji()?;
            match self.network.poll(id).await {
                Ok(AuthStep::Emoji { emoji, .. }) if !emoji.is_empty() => Some(emoji),
                other => panic!("{other:?}"),
            }
        })
        .await
    }

    async fn authorized(&self, id: &str) -> Account {
        until("the pairing", || async {
            match self.network.poll(id).await.expect("no error") {
                AuthStep::Authorized { account } => Some(account),
                _ => None,
            }
        })
        .await
    }

    pub async fn log_in(&self, id: &str) -> Account {
        self.window_done(id).await;
        let emoji = self.emoji(id).await;
        self.fake.tap(&emoji);
        self.authorized(id).await
    }

    /// Why the login ends; it leaves nothing, and goes on saying so.
    async fn fails(&self, id: &str) -> String {
        let why = until("the end of the login", || async {
            self.network.poll(id).await.err()
        })
        .await;
        assert_eq!(self.network.poll(id).await.unwrap_err(), why);
        assert!(!self.root.join(id).exists(), "no cookies stay");
        assert!(self.network.restore().await.unwrap().is_empty());
        why.text().to_owned()
    }
}

#[tokio::test]
async fn the_emoji_tapped_on_the_phone_pairs_and_the_chats_come() {
    // Each table and way to the keys a phone may settle for.
    for (emoji, keys) in [(0, 0), (1, 1), (2, 1)] {
        let fake = Fake::start().await;
        fake.settles_for(emoji, keys);
        fake.have(with_ann("7"));
        fake.had(text("m1", "7", "2", 1000, "hi you"));
        let setup = Setup::new(fake).await;
        let account = setup.log_in("a").await;
        assert_eq!(account.title, "ann@example.org");
        assert_eq!(account.user, "ann@example.org/phone-1");
        setup.ready().await;
        setup.held("7", |all| all.len() == 1).await;
        let sent = setup.say("7", "hello", None).await;
        assert!(sent.outgoing);
        assert_eq!(setup.fake.texts().last().unwrap().parts.len(), 1);
        // The phone was not told to forget it.
        assert!(setup.fake.cancelled().is_empty());

        // The next start needs neither window nor phone.
        setup.network.close().await;
        let kept = std::fs::read_to_string(setup.root.join("a").join(COOKIES)).unwrap();
        assert!(kept.contains("SIDCC"), "renewed cookies are kept");
        let again = network(&setup.fake, &setup.root);
        assert_eq!(again.restore().await.unwrap()[0].user, account.user);
        setup.fake.text(text("m3", "7", "2", 3000, "still there?"));
        until("the new message", || async {
            let all = again.messages("a", "a:7", None).await.ok()?;
            all.iter()
                .any(|one| one.text == "still there?")
                .then_some(())
        })
        .await;
        again.close().await;
    }
}

/// On the phone Google Messages is on, the person leaves this app for the
/// emoji, and Android takes its network away.
#[tokio::test]
async fn the_login_outlives_the_network_while_the_emoji_is_tapped() {
    let setup = Setup::new(Fake::start().await).await;
    setup.window_done("a").await;
    let emoji = setup.emoji("a").await;
    setup.fake.cut_off(7);
    setup.fake.tap(&emoji);
    until("the network", || async {
        let step = setup.network.poll("a").await;
        assert!(step.is_ok(), "{step:?}");
        (!setup.fake.still_cut_off()).then_some(())
    })
    .await;
    setup.authorized("a").await;
    assert!(setup.fake.cancelled().is_empty());
}

#[tokio::test]
async fn beside_messages_for_web_it_is_listed_as_a_tablet() {
    let setup = Setup::new(Fake::start().await).await;
    setup.network.logs_in_beside("a", true);
    setup.log_in("a").await;
    assert_eq!(setup.fake.listed(), Some((true, 2)));
    // Only where it was asked for.
    setup.log_in("b").await;
    assert_eq!(setup.fake.listed(), Some((false, 1)));
}

#[tokio::test]
async fn the_window_stays_until_googles_login_is_through() {
    let setup = Setup::new(Fake::start().await).await;
    assert_eq!(setup.network.login_kinds()[0], LoginKind::Window);
    let page = setup.network.login_page().unwrap();
    assert!(page.url.starts_with("https://accounts.google.com/"));
    setup
        .network
        .begin_login("a", LoginMethod::Window)
        .await
        .unwrap();
    let there = format!("{}/web/config", setup.fake.address);
    let arriving = format!("{}/accounts/SetOSID", setup.fake.address);
    // The account's own cookies come before Google's offers and questions;
    // the site's (OSID) with the last step.
    let account = ["SID", "HSID", "SSID", "APISID", "SAPISID"];
    for (url, cookies) in [
        ("https://accounts.google.com/v3/signin", &account[..]),
        ("https://gds.google.com/web/chip", &account),
        (arriving.as_str(), &account),
        ("about:blank", &[]),
        (there.as_str(), &ALL[..5]),
        (there.as_str(), &[]),
    ] {
        let login = window(url, cookies);
        let step = setup.network.finish_window("a", login).await.unwrap();
        assert_eq!(step, None, "{url} with {} cookies", cookies.len());
    }
    assert!(!setup.root.join("a").join(COOKIES).exists());
}

#[tokio::test]
async fn the_login_goes_on_whatever_the_last_page_shows() {
    let account = ["SID", "HSID", "SSID", "APISID", "SAPISID"];
    // The last page saved as a file, so the window stays where it was; or
    // shown, without the site's cookie.
    for (page, cookies) in [
        (
            "https://accounts.google.com/CheckCookie".to_owned(),
            &ALL[..],
        ),
        ("about:blank".to_owned(), &ALL),
        ("HERE/web/config".to_owned(), &account),
    ] {
        let setup = Setup::new(Fake::start().await).await;
        let begun = setup.network.begin_login("a", LoginMethod::Window).await;
        assert!(begun.is_ok());
        let url = page.replace("HERE", &setup.fake.address);
        let login = window(&url, cookies);
        let step = setup.network.finish_window("a", login).await.unwrap();
        assert!(matches!(step, Some(AuthStep::Emoji { .. })), "{page}");
        let emoji = setup.emoji("a").await;
        setup.fake.tap(&emoji);
        setup.authorized("a").await;
    }
}

#[tokio::test]
async fn a_phone_known_by_its_number_only_is_paired_with() {
    // Its time is missing, or all of it but the number.
    for phones in [&[(PHONE, true, 0)][..], &[]] {
        let fake = Fake::start().await;
        fake.phones(phones);
        fake.numbers(&[(PHONE, 7)]);
        let setup = Setup::new(fake).await;
        setup.log_in("a").await;
    }
    // Turned off is off.
    let fake = Fake::start().await;
    fake.phones(&[(PHONE, false, 0)]);
    fake.numbers(&[(PHONE, 7)]);
    let setup = Setup::new(fake).await;
    setup.window_done("a").await;
    let why = setup.fails("a").await;
    assert!(why.contains("Device pairing is off"), "{why}");
}

#[cfg(unix)]
#[tokio::test]
async fn the_cookies_are_for_this_user_only() {
    use std::os::unix::fs::PermissionsExt as _;
    let setup = Setup::new(Fake::start().await).await;
    setup.log_in("a").await;
    for file in [COOKIES, FILE] {
        let path = setup.root.join("a").join(file);
        let mode = std::fs::metadata(path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "{file}");
    }
}

#[tokio::test]
async fn another_emoji_tapped_ends_the_login_and_a_new_one_works() {
    let setup = Setup::new(Fake::start().await).await;
    setup.window_done("a").await;
    setup.emoji("a").await;
    setup.fake.tap("not this one");
    let why = setup.fails("a").await;
    assert!(why.contains("Another emoji was tapped"), "{why}");
    let account = setup.log_in("a").await;
    assert_eq!(account.id, "a");
}

#[tokio::test]
async fn what_the_phone_says_no_to_is_said() {
    // At once, or in place of the question; its code; a word of the answer.
    for (at_once, code, word) in [
        (true, 10, "Another pairing"),
        (true, 4, "No phone"),
        (true, 25, "does not know yet"),
        (true, 24, "agree on their keys"),
        (true, 11, "Google Play services"),
        (false, 15, "does not wait for the emoji"),
        (false, 32, "did not take this app for Google's"),
        (false, 33, "did not take this app for Google's"),
        (false, 99, "code 99"),
    ] {
        let fake = Fake::start().await;
        fake.phone_turns_down(at_once, code);
        let setup = Setup::new(fake).await;
        setup.window_done("a").await;
        let why = setup.fails("a").await;
        assert!(why.contains(word), "{code}: {why}");
        assert!(setup.fake.cancelled().is_empty(), "it knows");
    }
    for (code, word) in [
        (7, "cancelled on the phone"),
        (27, "somebody else's"),
        (6, "in time"),
    ] {
        let setup = Setup::new(Fake::start().await).await;
        setup.window_done("a").await;
        setup.emoji("a").await;
        setup.fake.no_tap(code);
        let why = setup.fails("a").await;
        assert!(why.contains(word), "{code}: {why}");
    }
}

#[tokio::test]
async fn an_account_without_a_phone_to_pair_says_what_to_do() {
    for (phones, word) in [
        (&[][..], "No phone uses Google Messages"),
        (&[(PHONE, false, 5)][..], "Device pairing is off"),
        (&[(PHONE, true, 0)][..], "Device pairing is off"),
    ] {
        let fake = Fake::start().await;
        fake.phones(phones);
        let setup = Setup::new(fake).await;
        setup.window_done("a").await;
        let why = setup.fails("a").await;
        assert!(why.contains(word), "{why}");
    }
}

#[tokio::test]
async fn a_phone_that_does_not_answer_is_said_and_told_later() {
    for (seen, word) in [
        (now() * 1000, "is on 2 phones"),
        ((now() - 5 * 86_400_000) * 1000, "for 5 days"),
    ] {
        let fake = Fake::start().await;
        fake.sleep(true);
        fake.seen(seen);
        // The one turned on last is asked, though another is there.
        fake.phones(&[(OLD_PHONE, true, 1), (PHONE, true, 2)]);
        let setup = Setup::new(fake).await;
        setup.window_done("a").await;
        let why = setup.fails("a").await;
        assert!(why.contains(word), "{why}");
    }
}

#[tokio::test]
async fn an_emoji_nobody_taps_runs_out_and_the_phone_is_told() {
    let setup = Setup::new(Fake::start().await).await;
    setup.window_done("a").await;
    setup.emoji("a").await;
    let why = setup.fails("a").await;
    assert!(why.contains("No emoji was tapped"), "{why}");
    until("the word to the phone", || async {
        (setup.fake.cancelled().len() == 1).then_some(())
    })
    .await;
    assert_eq!(setup.fake.emoji(), None);
}

#[tokio::test]
async fn a_login_given_up_tells_the_phone_and_leaves_nothing() {
    let setup = Setup::new(Fake::start().await).await;
    setup.window_done("a").await;
    setup.emoji("a").await;
    setup.network.logout("a").await.unwrap();
    until("the word to the phone", || async {
        (setup.fake.cancelled().len() == 1).then_some(())
    })
    .await;
    assert!(!setup.root.join("a").exists());
    assert!(setup.network.restore().await.unwrap().is_empty());
    assert!(matches!(
        setup.network.poll("a").await,
        Ok(AuthStep::Window { .. })
    ));
}

#[tokio::test]
async fn a_window_with_several_accounts_is_refused() {
    let fake = Fake::start().await;
    fake.accounts(&["ann@example.org", "bob@example.org"]);
    let setup = Setup::new(fake).await;
    setup.window_done("a").await;
    let why = setup.fails("a").await;
    assert!(why.contains("more than one Google account"), "{why}");
}

#[tokio::test]
async fn googles_own_refusals_are_said_as_they_are() {
    for (code, detail, word) in [
        (7, 49, "code 49"),
        (7, 3, "does not let this Google account"),
        (16, 0, "did not accept this login"),
    ] {
        let fake = Fake::start().await;
        fake.google_refuses(code, detail);
        let setup = Setup::new(fake).await;
        setup.window_done("a").await;
        let why = setup.fails("a").await;
        assert!(why.contains(word), "{why}");
    }
}

#[tokio::test]
async fn a_login_is_renewed_with_its_cookies() {
    let fake = Fake::start().await;
    fake.short_tokens();
    let setup = Setup::new(fake).await;
    setup.log_in("a").await;
    setup.ready().await;
    // The first of the pairing, and the renewed one.
    until("the renewal", || async {
        (setup.fake.tokens_given() == 2).then_some(())
    })
    .await;
}

#[tokio::test]
async fn a_renewal_that_wants_googles_proof_stops_and_says_so() {
    let setup = Setup::new(Fake::start().await).await;
    setup.log_in("a").await;
    setup.ready().await;
    setup.fake.google_refuses(7, 49);
    setup.fake.drop_poll();
    until("the refusal", || async {
        (setup.network.connection("a").await.ok()? == Connection::Refused).then_some(())
    })
    .await;
}

#[tokio::test]
async fn a_computer_removed_on_the_phone_is_logged_out() {
    let setup = Setup::new(Fake::start().await).await;
    setup.log_in("a").await;
    setup.ready().await;
    setup.fake.unpair();
    until("the end", || async {
        (setup.network.connection("a").await.ok()? == Connection::LoggedOut).then_some(())
    })
    .await;
}

#[tokio::test]
async fn logging_out_unpairs_and_ends_the_login_at_google() {
    let setup = Setup::new(Fake::start().await).await;
    setup.log_in("a").await;
    setup.ready().await;
    setup.network.logout("a").await.unwrap();
    assert!(!setup.fake.paired());
    assert_eq!(setup.fake.logged_out(), 1);
    assert!(!setup.root.join("a").exists());
}

#[tokio::test]
async fn logging_in_again_renews_the_account_and_keeps_its_chats() {
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    let setup = Setup::new(fake).await;
    setup.log_in("a").await;
    setup.ready().await;
    setup.fake.unpair();
    until("the end", || async {
        (setup.network.connection("a").await.ok()? == Connection::LoggedOut).then_some(())
    })
    .await;
    let account = setup.log_in("b").await;
    assert_eq!(account.id, "a");
    assert_eq!(account.chats.len(), 1);
    setup.ready().await;
    assert_eq!(setup.network.restore().await.unwrap().len(), 1);
}

/// A browser window whose check answers `says`.
pub(crate) struct Window {
    says: Result<serde_json::Value, NoCheck>,
    asked: Mutex<Vec<CheckPage>>,
}

impl Window {
    fn new(says: Result<serde_json::Value, NoCheck>) -> Arc<Self> {
        Arc::new(Self {
            says,
            asked: Mutex::default(),
        })
    }

    pub(crate) fn proves() -> Arc<Self> {
        Self::new(Ok(
            serde_json::json!({ "state": "done", "token": "result", "salt": "SALT" }),
        ))
    }

    pub(crate) fn asked(&self) -> Vec<CheckPage> {
        self.asked.lock().unwrap().clone()
    }
}

#[async_trait]
impl CheckWindow for Window {
    async fn check(&self, page: CheckPage) -> Result<Checked, NoCheck> {
        let on = page.pages()[0];
        self.asked.lock().unwrap().push(page);
        let state = serde_json::from_value(self.says.clone()?).unwrap();
        let window = window("", &[]);
        Ok(Checked {
            state,
            cookies: window.cookies,
            identity: window.identity,
            page: on,
        })
    }
}

#[tokio::test]
async fn the_checks_result_goes_with_the_registration_once() {
    let fake = Fake::start().await;
    fake.wants_proof(true);
    let window = Window::proves();
    let setup = Setup::with(fake, window.clone());
    setup.log_in("a").await;
    setup.ready().await;
    let sent = serde_json::json!(["result", "U0FMVA==", 1, null]);
    assert_eq!(setup.fake.proofs(), [sent]);
    let asked = window.asked();
    assert_eq!(asked.len(), 1);
    let page = &asked[0];
    assert!(page.script.contains("selfId"));
    assert!(page.person, "a login has somebody at the screen");
    assert!(page.pages()[0].ends_with("/web/"));
    assert!(page.cookies.iter().any(|cookie| cookie.name == "SAPISID"));
}

#[tokio::test]
async fn code_49_ends_a_login_once_and_for_all_and_leaves_nothing() {
    let failing = || Window::new(Err("the page did not open".into()));
    let odd = || {
        Window::new(Ok(
            serde_json::json!({ "state": "failed", "why": "the check did not load" }),
        ))
    };
    for (window, word) in [
        (Some(Window::proves()), "did not accept"),
        (Some(failing()), "the page did not open"),
        (Some(odd()), "the check did not load"),
        (None, "no browser window"),
    ] {
        let fake = Fake::start().await;
        fake.wants_proof(false);
        let setup = match window.clone() {
            Some(window) => Setup::with(fake, window),
            None => Setup::new(fake).await,
        };
        setup.window_done("a").await;
        let why = setup.fails("a").await;
        assert!(why.contains("code 49") && why.contains(word), "{why}");
        assert!(why.contains("one more try later"), "{why}");
        // Not by itself, whoever looks at the window again meanwhile.
        let login = window_login(&setup);
        let again = setup.network.finish_window("a", login).await;
        assert_eq!(again.unwrap_err().text(), why);
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(setup.fake.proofs().len(), 1);
        assert!(window.is_none_or(|window| window.asked().len() == 1));
        assert!(!setup.fake.paired());
        assert_eq!(setup.fake.logged_out(), 1, "ended at Google too");
        // The person's own next try is a login like any other.
        setup.fake.wants_proof(true);
        let step = setup.network.begin_login("a", LoginMethod::Window).await;
        assert!(matches!(step, Ok(AuthStep::Window { .. })));
    }
}

fn window_login(setup: &Setup) -> WindowLogin {
    window(&format!("{}/web/config", setup.fake.address), &ALL)
}

#[tokio::test]
async fn a_check_that_does_not_run_stops_no_login_google_lets_through() {
    let window = Window::new(Err("no window".into()));
    let setup = Setup::with(Fake::start().await, window);
    setup.log_in("a").await;
    assert_eq!(setup.fake.proofs(), [serde_json::Value::Null]);
}

#[tokio::test]
async fn a_renewal_carries_the_checks_result_once_it_is_asked_for() {
    for takes in [true, false] {
        let fake = Fake::start().await;
        fake.short_tokens();
        let window = Window::proves();
        let setup = Setup::with(fake, window.clone());
        setup.window_done("a").await;
        let emoji = setup.emoji("a").await;
        setup.fake.wants_proof(takes);
        setup.fake.tap(&emoji);
        setup.authorized("a").await;
        let wanted = if takes {
            Connection::Ready
        } else {
            Connection::Refused
        };
        until("the end of the renewal", || async {
            (setup.network.connection("a").await.ok()? == wanted).then_some(())
        })
        .await;
        tokio::time::sleep(Duration::from_millis(200)).await;
        // At the registration, the renewal without, and the one with it.
        let result = |asked: serde_json::Value| serde_json::json!(["result", "U0FMVA==", 1, asked]);
        let [first, without, with] = setup.fake.proofs().try_into().expect("three calls");
        assert_eq!(first, result(serde_json::Value::Null));
        assert!(without.is_null());
        assert_eq!(with, result(1.into()));
        let asked = window.asked();
        assert_eq!(asked.len(), 2);
        assert!(asked[1].script.contains("messages-web-"));
        // Nobody is asked to click for it, nor led to where Google's page
        // might begin a pairing.
        assert!(!asked[1].person);
        assert!(!asked[1].pages().contains(&asked[0].pages()[0]));
    }
}

#[tokio::test]
async fn without_the_persons_click_or_a_login_there_nothing_is_registered() {
    let closed = || Err(NoCheck::Person("its window was closed".to_owned()));
    let nobody = || {
        Ok(serde_json::json!({
            "state": "failed", "step": "account", "why": "nobody is logged in there",
        }))
    };
    for (says, word) in [(closed(), "was closed"), (nobody(), "nobody is logged in")] {
        for keeps in [true, false] {
            let setup = Setup::with(Fake::start().await, Window::new(says.clone()));
            let profile = keeps.then(|| kept_window(&setup, "a"));
            setup.window_done("a").await;
            let why = setup.fails("a").await;
            assert!(
                why.contains(word) && why.contains("Nothing was registered"),
                "{why}"
            );
            assert!(setup.fake.proofs().is_empty(), "the relay was not asked");
            assert_eq!(setup.fake.logged_out(), usize::from(!keeps));
            assert!(profile.is_none_or(|profile| profile.join(COOKIES).exists()));
        }
    }
}

/// The login window of a shell that keeps its browser profile.
fn kept_window(setup: &Setup, id: &str) -> std::path::PathBuf {
    login_profile(&setup.root, id, None).expect("a profile")
}

#[tokio::test]
async fn a_login_google_wants_more_from_waits_for_the_next_try() {
    let window = Window::proves();
    let setup = Setup::with(Fake::start().await, window.clone());
    setup.fake.wants_proof(false);
    let profile = kept_window(&setup, "a");
    setup.window_done("a").await;
    let why = setup.fails("a").await;
    assert!(
        why.contains("code 49") && why.contains("no password"),
        "{why}"
    );
    assert_eq!(setup.fake.logged_out(), 0, "still logged in at Google");
    assert!(profile.join(COOKIES).exists());
    assert_eq!(setup.fake.proofs().len(), 1, "not again by itself");
    // The next try is in the same browser, which is the account's then.
    assert_eq!(kept_window(&setup, "b"), profile);
    setup.fake.wants_proof(true);
    setup.log_in("b").await;
    let used: Vec<_> = window
        .asked()
        .into_iter()
        .map(|page| page.profile)
        .collect();
    assert_eq!(used, [Some(profile.clone()), Some(profile.clone())]);
    assert!(!profile.join(COOKIES).exists());
    assert!(setup.root.join("b").join(COOKIES).exists());
    // Another account's login does not find this one's.
    assert_ne!(kept_window(&setup, "c"), profile);
    setup.network.logout("b").await.unwrap();
    assert!(!profile.exists(), "gone with its account");
}

#[tokio::test]
async fn a_login_that_is_no_good_is_not_kept() {
    for several in [true, false] {
        let setup = Setup::with(Fake::start().await, Window::proves());
        if several {
            setup.fake.accounts(&["me@example.org", "you@example.org"]);
        } else {
            setup.fake.google_refuses(16, 0);
        }
        let profile = kept_window(&setup, "a");
        setup.window_done("a").await;
        setup.fails("a").await;
        assert!(!profile.exists());
        assert_ne!(kept_window(&setup, "b"), profile);
    }
}

#[tokio::test]
async fn a_renewal_runs_the_check_in_the_accounts_browser() {
    let fake = Fake::start().await;
    fake.short_tokens();
    let window = Window::proves();
    let setup = Setup::with(fake, window.clone());
    let profile = kept_window(&setup, "a");
    setup.window_done("a").await;
    let emoji = setup.emoji("a").await;
    setup.fake.wants_proof(true);
    setup.fake.tap(&emoji);
    setup.authorized("a").await;
    setup.ready().await;
    let asked = window.asked();
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[1].profile, Some(profile));
}

#[tokio::test]
async fn a_kept_login_is_tried_by_hand() {
    let failing = |step: &str| {
        Window::new(Ok(serde_json::json!({
            "state": "failed", "step": step, "why": "somebody@example.org said no",
        })))
    };
    let setup = Setup::with(Fake::start().await, Window::proves());
    let hosts = setup.fake.hosts();
    let nothing = self_test_at(&hosts, &setup.root, Window::proves(), Try::default()).await;
    assert_eq!(nothing.to_string(), "FAIL code=none stage=no-kept-login");

    setup.fake.wants_proof(false);
    kept_window(&setup, "a");
    setup.window_done("a").await;
    setup.fails("a").await;
    let asked = setup.fake.proofs().len();
    for (window, takes, mint_only, person, said) in [
        (
            Window::proves(),
            false,
            false,
            false,
            "FAIL code=49 stage=registration",
        ),
        (
            failing("load"),
            true,
            false,
            false,
            "FAIL code=49 stage=registration check=load",
        ),
        // The relay is not asked without a login there.
        (
            failing("account"),
            true,
            false,
            false,
            "FAIL code=none stage=check check=account",
        ),
        // Only a word this crate knows is passed on.
        (
            failing("somebody@example.org"),
            true,
            true,
            false,
            "FAIL code=none stage=check check=window",
        ),
        (Window::proves(), true, true, false, "PASS page=/web/config"),
        (Window::proves(), true, false, true, "PASS page=/web/"),
    ] {
        setup.fake.wants_proof(takes);
        let how = Try { person, mint_only };
        let outcome = self_test_at(&hosts, &setup.root, window.clone(), how).await;
        assert_eq!(outcome.to_string(), said);
        assert_eq!(window.asked()[0].person, person);
    }
    assert_eq!(
        setup.fake.proofs().len(),
        asked + 3,
        "one registration each"
    );
    assert!(setup.fake.emoji().is_none(), "the phone was not asked");
    assert_eq!(setup.fake.logged_out(), 0);
}
