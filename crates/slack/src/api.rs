//! Slack's Web API with the person's tokens, at the pace Slack asks for.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crm_chat_chrome_net::wreq::{redirect, Client, Response, StatusCode};
use crm_chat_network::{Error, Result};
use serde_json::Value;
use url::Url;

/// An app says what it is: this is Slack's way in for apps, not a browser's.
const USER_AGENT: &str = concat!("crm-chat/", env!("CARGO_PKG_VERSION"));
const ANSWER_WAIT: Duration = Duration::from_secs(45);
const FILE_WAIT: Duration = Duration::from_secs(600);
/// Slack may ask to be left alone for this long before a call fails.
const LONGEST_REST: Duration = Duration::from_secs(90);
const TRIES: usize = 3;
const REDIRECTS: usize = 5;

/// How a call failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failed {
    /// Slack does not know this token any more.
    LoggedOut,
    /// Slack's own word for what is wrong.
    Slack(String),
    /// Anything else, in words.
    Other(String),
}

impl Failed {
    pub fn is(&self, code: &str) -> bool {
        matches!(self, Self::Slack(own) if own == code)
    }
}

/// Slack's errors a person may meet, in words.
fn words(code: &str) -> String {
    let known = match code {
        "missing_scope" => {
            "Your Slack app lacks a permission. Make it again from the link at login"
        }
        "not_allowed_token_type" => "This is not the token Slack wants here. Check which is which",
        "restricted_action" | "restricted_action_read_only_channel" => {
            "The workspace does not let you write here"
        }
        "restricted_action_thread_locked" => "This thread is closed",
        "is_archived" => "This channel is archived",
        "not_in_channel" | "channel_not_found" => "You are not in this channel any more",
        "msg_too_long" => "The message is too long for Slack",
        "message_not_found" | "thread_not_found" => "The message is not there any more",
        "cant_update_message" | "edit_window_closed" => "Slack does not let you edit this message",
        "cant_delete_message" => "Slack does not let you delete this message",
        "file_uploads_disabled" | "file_uploads_except_images_disabled" | "blocked_file_type" => {
            "The workspace does not take such files"
        }
        "too_many_reactions" | "too_many_emoji" => {
            "The message has as many reactions as Slack allows"
        }
        "invalid_name" => "Slack has no such reaction",
        "name_taken" => "A channel of this name is there already",
        "last_member" => "You are the last one in this channel, and Slack keeps it with you",
        "cant_invite_self" | "user_not_found" => "Slack does not know someone you chose",
        "accesslimited"
        | "access_denied"
        | "enterprise_is_restricted"
        | "team_access_not_granted" => "The workspace's administrator does not allow this",
        _ => return format!("Slack answered with an error ({code})"),
    };
    known.to_owned()
}

impl From<Failed> for Error {
    fn from(failed: Failed) -> Self {
        match failed {
            Failed::LoggedOut => Error::new("Slack does not take this app's token any more"),
            Failed::Slack(code) => Error::new(words(&code)),
            Failed::Other(why) => Error::new(why),
        }
    }
}

impl From<Error> for Failed {
    fn from(error: Error) -> Self {
        Self::Other(error.to_string())
    }
}

pub fn unreachable(error: impl std::fmt::Display) -> Failed {
    Failed::Other(format!("Slack could not be reached: {error}"))
}

/// The errors that mean the token is over.
fn over(code: &str) -> bool {
    matches!(
        code,
        "invalid_auth" | "not_authed" | "token_revoked" | "token_expired" | "account_inactive"
    )
}

/// Which of the two tokens a call goes with.
#[derive(Clone, Copy, PartialEq, Eq)]
enum As {
    Person,
    App,
}

pub struct Api {
    http: Client,
    /// `https://slack.com/api/`; the tests have their own.
    base: String,
    person: String,
    app: String,
    /// Slack asked for no calls of a method until then: it counts each
    /// method alone.
    rest: Mutex<HashMap<String, Instant>>,
}

impl Api {
    pub fn new(base: &str, person: &str, app: &str) -> Result<Self> {
        let http = crm_chat_chrome_net::client_builder(USER_AGENT)
            .redirect(redirect::Policy::none())
            .connect_timeout(Duration::from_secs(20))
            .build()
            .map_err(|error| Error::new(format!("No connection can be made: {error}")))?;
        Ok(Self {
            http,
            base: base.to_owned(),
            person: person.to_owned(),
            app: app.to_owned(),
            rest: Mutex::default(),
        })
    }

    /// Calls `method` as the person.
    pub async fn call(&self, method: &str, with: &[(&str, &str)]) -> Result<Value, Failed> {
        self.ask(As::Person, method, with).await
    }

    /// The address of a new Socket Mode connection.
    pub async fn socket(&self) -> Result<String, Failed> {
        let answer = self.ask(As::App, "apps.connections.open", &[]).await?;
        answer["url"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| Failed::Other("Slack gave no connection".to_owned()))
    }

    async fn rested(&self, method: &str) {
        let until = {
            let rest = self.rest.lock().unwrap_or_else(|e| e.into_inner());
            rest.get(method).copied()
        };
        if let Some(until) = until {
            tokio::time::sleep_until(until.into()).await;
        }
    }

    async fn ask(&self, who: As, method: &str, with: &[(&str, &str)]) -> Result<Value, Failed> {
        let token = match who {
            As::Person => &self.person,
            As::App => &self.app,
        };
        for _ in 0..TRIES {
            self.rested(method).await;
            let answer = self
                .http
                .post(format!("{}{method}", self.base))
                .header("user-agent", USER_AGENT)
                .header("authorization", format!("Bearer {token}"))
                .timeout(ANSWER_WAIT)
                .form(with)
                .send()
                .await
                .map_err(unreachable)?;
            if answer.status() == StatusCode::TOO_MANY_REQUESTS {
                let seconds = answer
                    .headers()
                    .get("retry-after")
                    .and_then(|value| value.to_str().ok()?.parse().ok())
                    .unwrap_or(30);
                let rest = Duration::from_secs(seconds);
                tracing::debug!("{method}: Slack asks for {seconds} s of rest");
                self.rest
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(method.to_owned(), Instant::now() + rest);
                if rest > LONGEST_REST {
                    break;
                }
                continue;
            }
            let answer = good(answer)?;
            let bytes = answer.bytes().await.map_err(unreachable)?;
            let answer: Value = serde_json::from_slice(&bytes).map_err(|_| {
                Failed::Other("Slack gave an answer this app cannot read".to_owned())
            })?;
            if answer["ok"] == true {
                return Ok(answer);
            }
            let code = answer["error"].as_str().unwrap_or("unknown");
            return Err(if over(code) {
                Failed::LoggedOut
            } else {
                Failed::Slack(code.to_owned())
            });
        }
        Err(Failed::Other(
            "Slack asks for fewer requests. Try again in a minute".to_owned(),
        ))
    }

    /// Sends a file's bytes where Slack said.
    pub async fn put(&self, to: &str, bytes: Vec<u8>) -> Result<(), Failed> {
        let answer = self
            .http
            .post(to)
            .header("user-agent", USER_AGENT)
            .header("content-type", "application/octet-stream")
            .timeout(FILE_WAIT)
            .body(bytes)
            .send()
            .await
            .map_err(unreachable)?;
        good(answer).map(drop)
    }

    /// Whether the token may go to `url`: Slack's file hosts only. A file's
    /// address may be anyone's.
    fn trusts(&self, url: &Url) -> bool {
        let base = Url::parse(&self.base).ok();
        let ours = base.is_some_and(|base| base.origin() == url.origin());
        let host = url.host_str().unwrap_or_default();
        ours || url.scheme() == "https"
            && matches!(host, "files.slack.com" | "files-origin.slack.com")
    }

    /// Fetches a file or picture.
    pub async fn fetch(&self, url: &str) -> Result<Vec<u8>, Failed> {
        let gone = || Failed::Other("Slack did not give the file".to_owned());
        let mut url = Url::parse(url).map_err(|_| gone())?;
        for _ in 0..REDIRECTS {
            let mut ask = self
                .http
                .get(url.as_str())
                .header("user-agent", USER_AGENT)
                .timeout(FILE_WAIT);
            let ours = self.trusts(&url);
            if ours {
                ask = ask.header("authorization", format!("Bearer {}", self.person));
            }
            let answer = ask.send().await.map_err(unreachable)?;
            if answer.status().is_redirection() {
                url = answer
                    .headers()
                    .get("location")
                    .and_then(|to| url.join(to.to_str().ok()?).ok())
                    .ok_or_else(gone)?;
                // Slack's login page, in place of a file it does not give.
                if ours && !self.trusts(&url) && url.path().contains("signin") {
                    return Err(gone());
                }
                continue;
            }
            let bytes = good(answer)?.bytes().await.map_err(unreachable)?;
            return Ok(bytes.to_vec());
        }
        Err(gone())
    }
}

fn good(answer: Response) -> Result<Response, Failed> {
    if answer.status().is_success() {
        return Ok(answer);
    }
    Err(Failed::Other(format!(
        "Slack answered with an error ({})",
        answer.status().as_u16()
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_token_goes_to_slack_only() {
        let api = Api::new("https://slack.com/api/", "xoxp-1", "xapp-1").unwrap();
        for (url, trusted) in [
            ("https://files.slack.com/files-pri/T1-F1/a.png", true),
            ("http://files.slack.com/files-pri/T1-F1/a.png", false),
            ("https://files.slack.com.example.org/a", false),
            ("https://drive.google.com/file", false),
            ("https://avatars.slack-edge.com/a.png", false),
        ] {
            assert_eq!(api.trusts(&Url::parse(url).unwrap()), trusted, "{url}");
        }
    }

    #[test]
    fn errors_are_said_in_words() {
        let said = Error::from(Failed::Slack("restricted_action".into())).to_string();
        assert!(said.contains("does not let you write"));
        let said = Error::from(Failed::Slack("something_new".into())).to_string();
        assert!(said.contains("something_new"));
    }
}
