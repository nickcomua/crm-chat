//! A login to Google that is kept on this device (`profile`), tried by hand
//! up to where the phone would have its part: whether the kept browser is
//! still logged in, whether Google's check gives a result there, and what
//! the relay says to one registration with it. The same code as a login's
//! (`google::register`). Nobody logs in, no phone is asked, and what the
//! relay hands out is thrown away.
//!
//! It is no stand-in for a person. A login has somebody click in Google's
//! page, which the check looks at; without one ([`Try::person`]) the result
//! says so, and a refusal of it says nothing about a login.
//!
//! What it answers holds nothing of the account ([`Outcome`]).

use std::path::Path;
use std::sync::Arc;

use crm_chat_web_session::{Browser, Session as Cookies};

use crate::check::{self, CheckWindow, NotRun};
use crate::google::{self, Unregistered};
use crate::profile;
use crate::relay::{Failed, Hosts, Relay};
use crate::session::{Session, COOKIES};

/// How far a try goes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Try {
    /// Somebody is at the screen, and clicks in Google's page as at a login.
    pub person: bool,
    /// Only runs the check, and asks the relay nothing.
    pub mint_only: bool,
}

/// How a try went. `code`: Google's. `stage`: where it ended, `check`: where
/// Google's check stopped if it gave no result (`check.js`; `account` is a
/// window that is not logged in), `page`: the path of the page it ran on.
/// All but the code are words of this crate's own, never anything Google said.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outcome {
    pub passed: bool,
    pub code: Option<u16>,
    pub stage: Option<&'static str>,
    pub check: Option<&'static str>,
    pub page: Option<&'static str>,
}

impl Outcome {
    fn pass(page: Option<&'static str>) -> Self {
        Self {
            passed: true,
            page,
            ..Self::default()
        }
    }

    fn fail(stage: &'static str) -> Self {
        Self {
            stage: Some(stage),
            ..Self::default()
        }
    }

    fn refused(stage: &'static str, failed: &Failed, ran: Option<&NotRun>) -> Self {
        Self {
            code: failed.code(),
            check: ran.map(|ran| ran.step),
            ..Self::fail(stage)
        }
    }

    fn not_run(ran: &NotRun) -> Self {
        Self {
            check: Some(ran.step),
            ..Self::fail("check")
        }
    }
}

impl std::fmt::Display for Outcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.passed {
            f.write_str("PASS")?;
        } else {
            let code = self.code.map_or("none".to_owned(), |code| code.to_string());
            write!(f, "FAIL code={code}")?;
        }
        let page = self.page.and_then(|page| page.split_once(".com"));
        for (name, word) in [
            ("stage", self.stage),
            ("check", self.check),
            ("page", page.map(|(_, path)| path)),
        ] {
            if let Some(word) = word {
                write!(f, " {name}={word}")?;
            }
        }
        Ok(())
    }
}

fn ended(why: &Unregistered) -> Outcome {
    match why {
        Unregistered::Several => Outcome::fail("several-accounts"),
        Unregistered::Early(failed) => Outcome::refused("first-question", failed, None),
        Unregistered::NotReady(_) => Outcome::fail("no-phone"),
        Unregistered::NotDone(ran) => Outcome::not_run(ran),
        Unregistered::Refused(failed, ran) => {
            Outcome::refused("registration", failed, ran.as_ref())
        }
        Unregistered::NotTaken => Outcome::fail("registration"),
    }
}

/// Tries the newest login kept in `root`, the network's directory in the
/// app's data (`googlemessages`). Without [`Try::mint_only`], a pass registers
/// this computer once more at Google. No other program may use `root`
/// meanwhile.
pub async fn self_test(root: &Path, window: Arc<dyn CheckWindow>, how: Try) -> Outcome {
    self_test_at(&Hosts::default(), root, window, how).await
}

pub(crate) async fn self_test_at(
    hosts: &Hosts,
    root: &Path,
    window: Arc<dyn CheckWindow>,
    how: Try,
) -> Outcome {
    let Some((web, place)) = profile::all(root).into_iter().next() else {
        return Outcome::fail("no-kept-login");
    };
    let kept = Cookies::load_from(&place, COOKIES)
        .and_then(|cookies| Browser::kept_in(cookies, Some((place, COOKIES))));
    let Ok(browser) = kept.map(Arc::new) else {
        return Outcome::fail("unreadable-login");
    };
    let (window, web) = (Some(&window), Some(web));
    let outcome = if how.mint_only {
        match check::prove(window, &browser, web, check::For::SignIn, how.person).await {
            Ok(proof) => Outcome::pass(Some(proof.page)),
            Err(ran) => Outcome::not_run(&ran),
        }
    } else {
        let Ok(mut relay) = Relay::new(hosts.clone(), Arc::clone(&browser)) else {
            return Outcome::fail("no-connection");
        };
        let session = Session::new();
        match google::register(&mut relay, &session, window, web, how.person).await {
            Ok(registered) => Outcome::pass(registered.page),
            Err(why) => ended(&why),
        }
    };
    // Google renews cookies as it goes: the old ones may be no good again.
    if browser.save().is_err() {
        tracing::warn!("the kept login's cookies were not saved");
    }
    outcome
}
