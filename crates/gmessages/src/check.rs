//! The result of Google's own check (BotGuard), which its page sends as it
//! registers a computer, and which the relay may insist on (code 49).
//!
//! The check is Google's code and runs where Google means it to: in a real
//! browser window of the shell's, on a page of messages.google.com, of the
//! browser the account logged in to Google in (`profile`), with the person
//! there at a login. This app starts it and passes on what it answers
//! (`check.js`). It holds none of Google's code, changes nothing the check
//! reads, and makes no result up: where the check cannot run, the request goes
//! without one.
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
/// Messages for web itself, where Google's own page runs its check. A browser
/// that is not paired is asked there to pair, which the person leaves be.
const REAL_PAGE: &str = "https://messages.google.com/web/";
/// A page of the site that is data, and begins no pairing of its own. A
/// browser may save it instead of showing it.
const DATA_PAGE: &str = "https://messages.google.com/web/config";
/// The same of plain text, for when it does.
const TEXT_PAGE: &str = "https://messages.google.com/robots.txt";

/// The name the script tells a window by how it stands, where the window
/// listens to scripts (WebKit's message handlers): `check.js`.
pub const CHECK_LISTENER: &str = "crmChatCheck";

/// One check, for a browser window on [`CheckPage::pages`].
#[derive(Clone)]
pub struct CheckPage {
    /// The account's, for the window to have before its first page.
    pub cookies: Vec<WindowCookie>,
    /// The browser profile the account logged in to Google in (`profile`),
    /// which the window is to be of. `None`: a clean one with those cookies.
    pub profile: Option<PathBuf>,
    /// The sites whose cookies are read once the check is through.
    pub cookie_sites: Vec<String>,
    /// Run in each page until its answer is over ([`CheckState::over`]).
    /// Best not by evaluating it where that passes for a gesture of the
    /// person's, as in WebKit: the check reads whether there was one.
    pub script: String,
    /// Whether a person is there, who is asked to click in the page: the
    /// result is made after that. Without one, it says that nobody was.
    pub person: bool,
}

impl CheckPage {
    /// Where the window goes: the next one where a page does not come, or
    /// its check does not run. With nobody there to see to it, not where
    /// Google's page might begin a pairing.
    pub fn pages(&self) -> [&'static str; 2] {
        if self.person {
            [REAL_PAGE, DATA_PAGE]
        } else {
            [DATA_PAGE, TEXT_PAGE]
        }
    }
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
        !matches!(self.state.as_str(), "busy" | "waiting")
    }

    /// Whether it only waits for the person's click.
    pub fn waits(&self) -> bool {
        self.state == "waiting"
    }

    /// Whether it failed in a way that another page may not have.
    pub fn may_run_elsewhere(&self) -> bool {
        self.state == "failed" && self.step != "account"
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
    /// Which of [`CheckPage::pages`] it ran on.
    pub page: &'static str,
}

/// Why a window has no answer; in words, for the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoCheck {
    /// The person closed the window, or did not click.
    Person(String),
    /// Anything else.
    Window(String),
}

impl From<String> for NoCheck {
    fn from(why: String) -> Self {
        Self::Window(why)
    }
}

impl From<&str> for NoCheck {
    fn from(why: &str) -> Self {
        Self::Window(why.to_owned())
    }
}

/// The shell's part: shows a browser window on the page, runs the script
/// until it is over, and closes the window. Where the page wants a person, the
/// window says what for, and only a click of theirs counts.
#[async_trait]
pub trait CheckWindow: Send + Sync {
    async fn check(&self, page: CheckPage) -> Result<Checked, NoCheck>;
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
    /// Which of [`CheckPage::pages`] it is from.
    pub page: &'static str,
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

fn script(what: For<'_>, person: bool) -> String {
    let ask = match what {
        For::SignIn => json!({ "bind": "selfId", "value": null, "person": person }),
        For::Renewal(device) => json!({ "bind": "deviceId", "value": device, "person": person }),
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

/// `window`: before the script ran; `person`: the person did not go on with it.
/// The others are `check.js`'s; at `account` the window was not logged in to
/// Google.
const STEPS: [&str; 7] = [
    "window",
    "person",
    "settings",
    "account",
    "challenge",
    "load",
    "run",
];

impl NotRun {
    fn at(step: &str, why: impl Into<String>) -> Self {
        let known = STEPS.into_iter().find(|known| *known == step);
        Self {
            step: known.unwrap_or(STEPS[0]),
            why: why.into(),
        }
    }

    /// Whether asking Google without a result would waste a try: the person
    /// can do better, or this app has to.
    pub fn stops(&self) -> bool {
        matches!(self.step, "person" | "account")
    }
}

/// The check, for a window of the login `google`.
pub fn page(google: &Browser, profile: Option<PathBuf>, what: For<'_>, person: bool) -> CheckPage {
    CheckPage {
        cookies: google.session().cookies().to_vec(),
        profile,
        cookie_sites: COOKIE_SITES.map(str::to_owned).to_vec(),
        script: script(what, person),
        person,
    }
}

/// Runs Google's check in a window of `window`'s, of the browser `profile`
/// and with the cookies of `google`, which gets the newer ones of that window.
/// `person`: somebody is there to click in it.
pub async fn prove(
    window: Option<&Arc<dyn CheckWindow>>,
    google: &Browser,
    profile: Option<PathBuf>,
    what: For<'_>,
    person: bool,
) -> Result<Proof, NotRun> {
    let failed = |no: NoCheck| match no {
        NoCheck::Person(why) => NotRun::at("person", why),
        NoCheck::Window(why) => NotRun::at("window", why),
    };
    let window =
        window.ok_or_else(|| failed("this app has no browser window for it here".into()))?;
    let checked = window
        .check(page(google, profile, what, person))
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
        page: checked.page,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_script_is_told_what_the_result_is_for() {
        let login = script(For::SignIn, true);
        assert!(
            login.ends_with(r#"})({"bind":"selfId","person":true,"value":null})"#),
            "{login}"
        );
        let renewal = script(For::Renewal("messages-web-1"), false);
        assert!(
            renewal.ends_with(r#"})({"bind":"deviceId","person":false,"value":"messages-web-1"})"#)
        );
        assert!(login.contains(&format!("\"{CHECK_LISTENER}\"")));
    }

    #[test]
    fn a_result_has_its_places_and_stays_out_of_logs() {
        let mut proof = Proof {
            token: "result".into(),
            salt: "SALT".into(),
            asked: false,
            page: REAL_PAGE,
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
