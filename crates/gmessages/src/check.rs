//! The result of Google's own check (BotGuard), which its page sends as it
//! registers a computer, and which the relay may insist on (code 49).
//!
//! The check is Google's code and runs where Google means it to: in a real
//! browser window of the shell's, on a page of messages.google.com, of the
//! browser the account logged in to Google in (`profile`). This app starts it there and passes on what it
//! answers (`check.js`). It holds none of Google's code, and makes no result
//! up: where the check cannot run, the request goes without one.
//!
//! What is asked for and where the result goes was read in
//! mautrix-gmessages (`docs/plans/new-networks.md`); no code was copied.

use std::path::PathBuf;
use std::sync::Arc;

use crm_chat_network::{async_trait, BrowserIdentity, WindowCookie};
use crm_chat_web_session::Browser;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::google::COOKIE_SITES;
use crate::pblite::{self, message};

const SCRIPT: &str = include_str!("check.js");
/// Where the window goes: pages of the site that begin no pairing of their
/// own. The first is data, which a browser may save instead of showing; the
/// next is plain text, for when it does.
pub const CHECK_PAGES: [&str; 2] = [
    "https://messages.google.com/web/config",
    "https://messages.google.com/robots.txt",
];

/// One check, for a browser window on [`CHECK_PAGES`].
#[derive(Clone)]
pub struct CheckPage {
    /// The account's, for the window to have before its first page.
    pub cookies: Vec<WindowCookie>,
    /// The browser profile the account logged in to Google in (`profile`),
    /// which the window is to be of. `None`: a clean one with those cookies.
    pub profile: Option<PathBuf>,
    /// The sites whose cookies are read once the check is through.
    pub cookie_sites: Vec<String>,
    /// Evaluated until its answer is over ([`CheckState::over`]).
    pub script: String,
}

/// What [`CheckPage::script`] evaluates to; `null` while the window is not on
/// the page.
#[derive(Clone, PartialEq, Eq, Deserialize)]
pub struct CheckState {
    state: String,
    #[serde(default)]
    step: String,
    #[serde(default)]
    why: String,
    #[serde(default)]
    token: String,
    #[serde(default)]
    salt: String,
}

impl CheckState {
    pub fn over(&self) -> bool {
        self.state != "busy"
    }
}

/// The result acts for the account: it shows in no log.
impl std::fmt::Debug for CheckState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "a check: {} at {}: {}", self.state, self.step, self.why)
    }
}

/// What the window held when the check was over.
#[derive(Debug, Clone)]
pub struct Checked {
    pub state: CheckState,
    pub cookies: Vec<WindowCookie>,
    /// The browser that ran it.
    pub identity: BrowserIdentity,
}

/// The shell's part: opens a browser window on the page, evaluates the script
/// until it is over, and closes the window. An error says, in words for the
/// person, why the check did not run.
#[async_trait]
pub trait CheckWindow: Send + Sync {
    async fn check(&self, page: CheckPage) -> Result<Checked, String>;
}

/// What a result is for.
#[derive(Debug, Clone, Copy)]
pub enum For<'a> {
    /// Registering a computer of the account the window is logged in to.
    SignIn,
    /// Renewing the login of this computer, by the name it registered with.
    Renewal(&'a str),
}

/// A result, as the relay takes it.
#[derive(Clone)]
pub struct Proof {
    token: String,
    salt: String,
    /// The relay asked for it, rather than getting it unasked.
    asked: bool,
}

impl Proof {
    pub fn pblite(&self) -> Value {
        message([
            (1, json!(self.token)),
            (2, pblite::bytes(self.salt.as_bytes())),
            (3, json!(1)),
            (4, if self.asked { json!(1) } else { Value::Null }),
        ])
    }
}

fn script(what: For<'_>) -> String {
    let ask = match what {
        For::SignIn => json!({ "bind": "selfId", "value": null }),
        For::Renewal(device) => json!({ "bind": "deviceId", "value": device }),
    };
    // Its last word, after the comment that explains it.
    let end = SCRIPT.rfind("ASK").unwrap_or(SCRIPT.len());
    format!("{}{ask})", &SCRIPT[..end])
}

/// Why there is no result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotRun {
    /// How far the check came, one of [`STEPS`].
    pub step: &'static str,
    /// In words, for the person.
    pub why: String,
}

/// `window`: before the script ran. The others are `check.js`'s; at `account`
/// the window was not logged in to Google.
const STEPS: [&str; 6] = ["window", "settings", "account", "challenge", "load", "run"];

impl NotRun {
    fn at(step: &str, why: impl Into<String>) -> Self {
        let known = STEPS.into_iter().find(|known| *known == step);
        Self {
            step: known.unwrap_or(STEPS[0]),
            why: why.into(),
        }
    }
}

/// The check, for a window of the login `google`.
pub fn page(google: &Browser, profile: Option<PathBuf>, what: For<'_>) -> CheckPage {
    CheckPage {
        cookies: google.session().cookies().to_vec(),
        profile,
        cookie_sites: COOKIE_SITES.map(str::to_owned).to_vec(),
        script: script(what),
    }
}

/// Runs Google's check in a window of `window`'s, of the browser `profile`
/// and with the cookies of `google`, which gets the newer ones of that window.
pub async fn prove(
    window: Option<&Arc<dyn CheckWindow>>,
    google: &Browser,
    profile: Option<PathBuf>,
    what: For<'_>,
) -> Result<Proof, NotRun> {
    let failed = |why: String| NotRun::at(STEPS[0], why);
    let window =
        window.ok_or_else(|| failed("this app has no browser window for it here".to_owned()))?;
    let checked = window
        .check(page(google, profile, what))
        .await
        .map_err(failed)?;
    let CheckState {
        state,
        step,
        why,
        token,
        salt,
    } = checked.state;
    // Also of a check that failed: the window's are the newest.
    google.session().add(checked.cookies, &COOKIE_SITES);
    if state != "done" || token.is_empty() || salt.is_empty() {
        return Err(if why.is_empty() {
            NotRun::at("run", "it gave no result")
        } else {
            NotRun::at(&step, why)
        });
    }
    // The result is this browser's, and so is the request that carries it.
    if !checked.identity.user_agent.is_empty() {
        google.session().browser = checked.identity;
    }
    Ok(Proof {
        token,
        salt,
        asked: matches!(what, For::Renewal(_)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_script_is_told_what_the_result_is_for() {
        let login = script(For::SignIn);
        assert!(
            login.ends_with(r#"})({"bind":"selfId","value":null})"#),
            "{login}"
        );
        let renewal = script(For::Renewal("messages-web-1"));
        assert!(renewal.ends_with(r#"})({"bind":"deviceId","value":"messages-web-1"})"#));
    }

    #[test]
    fn a_result_has_its_places_and_stays_out_of_logs() {
        let mut proof = Proof {
            token: "result".into(),
            salt: "SALT".into(),
            asked: false,
        };
        assert_eq!(proof.pblite(), json!(["result", "U0FMVA==", 1, null]));
        proof.asked = true;
        assert_eq!(proof.pblite(), json!(["result", "U0FMVA==", 1, 1]));
        let state: CheckState =
            serde_json::from_str(r#"{"state":"done","why":"","token":"result","salt":"SALT"}"#)
                .unwrap();
        assert!(state.over() && !format!("{state:?}").contains("result"));
    }
}
