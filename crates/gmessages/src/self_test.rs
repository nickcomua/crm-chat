//! A login to Google that is kept on this device (`profile`), tried by hand
//! up to where the phone would have its part: Google's check runs in the
//! kept browser, and its result goes with one registration at the relay. The
//! same code as a login's (`google::register`). Nobody logs in, no phone is
//! asked, and what the relay hands out is thrown away.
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

/// How a try went. `code`: Google's, as far as it is known here. `stage`:
/// where it ended, a word of this crate's own; never anything Google said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Pass,
    Fail {
        stage: &'static str,
        code: Option<u16>,
        /// Where Google's check stopped, if it gave no result (`check.js`):
        /// `account` is a window that is not logged in to Google.
        check: Option<&'static str>,
    },
}

impl Outcome {
    fn fail(stage: &'static str) -> Self {
        Self::Fail {
            stage,
            code: None,
            check: None,
        }
    }
}

impl std::fmt::Display for Outcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Pass => f.write_str("PASS"),
            Self::Fail { stage, code, check } => {
                let code = code.map_or("none".to_owned(), |code| code.to_string());
                write!(f, "FAIL code={code} stage={stage}")?;
                if let Some(check) = check {
                    write!(f, " check={check}")?;
                }
                Ok(())
            }
        }
    }
}

/// Google's code for a refusal: gRPC's, or 49 for the check's result.
fn code(failed: &Failed) -> Option<u16> {
    match failed {
        Failed::Proof(_) => Some(49),
        Failed::NotAllowed => Some(7),
        Failed::Unknown => Some(16),
        Failed::Other(_) => None,
    }
}

fn ended(why: Unregistered) -> Outcome {
    let refused = |stage, failed: &Failed, ran: Option<NotRun>| Outcome::Fail {
        stage,
        code: code(failed),
        check: ran.map(|ran| ran.step),
    };
    match why {
        Unregistered::Several => Outcome::fail("several-accounts"),
        Unregistered::Early(failed) => refused("first-question", &failed, None),
        Unregistered::NotReady(_) => Outcome::fail("no-phone"),
        Unregistered::Refused(failed, ran) => refused("registration", &failed, ran),
        Unregistered::NotTaken => Outcome::fail("registration"),
    }
}

/// Tries the newest login kept in `root`, the network's directory in the
/// app's data (`googlemessages`). `mint_only`: only runs the check, and asks
/// the relay nothing. A pass registers this computer once more at Google.
/// No other program may use `root` meanwhile.
pub async fn self_test(root: &Path, window: Arc<dyn CheckWindow>, mint_only: bool) -> Outcome {
    self_test_at(&Hosts::default(), root, window, mint_only).await
}

pub(crate) async fn self_test_at(
    hosts: &Hosts,
    root: &Path,
    window: Arc<dyn CheckWindow>,
    mint_only: bool,
) -> Outcome {
    let Some((web, place)) = profile::all(root).into_iter().next() else {
        return Outcome::fail("no-kept-login");
    };
    let kept = Cookies::load_from(&place, COOKIES)
        .and_then(|cookies| Browser::kept_in(cookies, Some((place, COOKIES))));
    let Ok(browser) = kept.map(Arc::new) else {
        return Outcome::fail("unreadable-login");
    };
    let outcome = if mint_only {
        match check::prove(Some(&window), &browser, Some(web), check::For::SignIn).await {
            Ok(_) => Outcome::Pass,
            Err(ran) => Outcome::Fail {
                stage: "check",
                code: None,
                check: Some(ran.step),
            },
        }
    } else {
        let Ok(mut relay) = Relay::new(hosts.clone(), Arc::clone(&browser)) else {
            return Outcome::fail("no-connection");
        };
        let session = Session::new();
        match google::register(&mut relay, &session, Some(&window), Some(web)).await {
            Ok(_) => Outcome::Pass,
            Err(why) => ended(why),
        }
    };
    // Google renews cookies as it goes: the old ones may be no good again.
    if browser.save().is_err() {
        tracing::warn!("the kept login's cookies were not saved");
    }
    outcome
}
