//! When Discord's edge refuses the connection itself: HTTP 403 with code
//! 40333 ("internal network error"), or a 403 that is no answer of
//! Discord's API at all. It answers every request so, whatever is asked and
//! whoever asks, while the Gateway may stay connected. Asking on at every
//! tap changes nothing, so the client waits: a minute, then twice as long
//! each time, up to a quarter of an hour. Another network of the device, or a
//! new Gateway connection (which may be over one), lets it ask again at once.
//!
//! Seen on 2026-12-23 on a phone behind a VPN, for two accounts: it was the
//! VPN, without it both loaded. Discord does not document the code.

use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::error::Error;

const EDGE_REFUSED: u64 = 40_333;
const FIRST_WAIT: Duration = Duration::from_secs(60);
const LONGEST_WAIT: Duration = Duration::from_secs(15 * 60);

/// Whether an answer is the edge's refusal, not one of Discord's API.
pub(crate) fn is_refusal(status: u16, content_type: &str, body: &str) -> bool {
    #[derive(Deserialize)]
    struct Said {
        code: Option<u64>,
    }
    status == 403
        && (!content_type.contains("application/json")
            || serde_json::from_str::<Said>(body).is_ok_and(|said| said.code == Some(EDGE_REFUSED)))
}

/// How long nothing is asked.
#[derive(Debug, Default)]
pub(crate) struct Refusals {
    until: Option<Instant>,
    /// The wait after the next refusal; none before the first.
    next: Option<Duration>,
}

impl Refusals {
    /// What is left of the wait.
    pub(crate) fn left(&self, now: Instant) -> Option<Duration> {
        self.until?
            .checked_duration_since(now)
            .filter(|left| !left.is_zero())
    }

    /// The edge refused: how long to wait now. Requests that went out
    /// together are refused together, and count once.
    pub(crate) fn refused(&mut self, now: Instant) -> Duration {
        if let Some(left) = self.left(now) {
            return left;
        }
        let wait = self.next.unwrap_or(FIRST_WAIT);
        self.next = Some((wait * 2).min(LONGEST_WAIT));
        self.until = Some(now + wait);
        wait
    }

    /// Discord itself answered.
    pub(crate) fn passed(&mut self) {
        *self = Self::default();
    }

    /// The connection is a new one: it may be asked again, but a refusal
    /// is still not the first.
    pub(crate) fn connected_anew(&mut self) {
        self.until = None;
    }
}

/// A wait, for a person.
pub(crate) fn minutes(wait: Duration) -> String {
    match wait.as_secs().div_ceil(60) {
        0 | 1 => "a minute".to_owned(),
        minutes => format!("{minutes} minutes"),
    }
}

/// Why messages did not load, for a person. What Discord answered goes to
/// the log.
pub(crate) fn why_not_loaded(error: &Error) -> String {
    eprintln!("discord: messages not loaded: {error:?}");
    match error {
        Error::Api {
            status: 403 | 404, ..
        } => "Discord does not let this account read these messages.".to_owned(),
        Error::Api { status: 429, .. } => {
            "Discord asks to wait before more is loaded. Try again later.".to_owned()
        }
        Error::Api { status: 500.., .. } | Error::TlsOrCloudflareRejected { .. } => {
            "Discord has trouble at the moment. Try again later.".to_owned()
        }
        Error::Api { .. } => "Discord did not give these messages.".to_owned(),
        Error::Unreachable(_) | Error::Http(_) => {
            "Discord cannot be reached. Check the connection.".to_owned()
        }
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const JSON: &str = "application/json";

    #[test]
    fn a_refusal_is_told_from_discords_own_answers() {
        let edge = r#"{"message": "internal network error", "code": 40333}"#;
        assert!(is_refusal(403, JSON, edge));
        assert!(is_refusal(403, "text/html; charset=UTF-8", "<html>"));
        assert!(!is_refusal(
            403,
            JSON,
            r#"{"message": "Missing Access", "code": 50001}"#
        ));
        assert!(!is_refusal(503, "text/html", "<html>"));
        assert!(!is_refusal(200, JSON, "[]"));
    }

    #[test]
    fn each_refusal_waits_longer_until_discord_answers() {
        let mut refusals = Refusals::default();
        let start = Instant::now();
        assert_eq!(refusals.left(start), None);
        assert_eq!(refusals.refused(start), FIRST_WAIT);
        // Sent together with the first: the same wait.
        let soon = start + Duration::from_secs(1);
        assert_eq!(refusals.refused(soon), FIRST_WAIT - Duration::from_secs(1));
        let after = start + FIRST_WAIT;
        assert_eq!(refusals.left(after), None);
        assert_eq!(refusals.refused(after), FIRST_WAIT * 2);

        // Another connection may ask at once, and is not the first refused.
        refusals.connected_anew();
        assert_eq!(refusals.left(after), None);
        assert_eq!(refusals.refused(after), FIRST_WAIT * 4);
        for _ in 0..5 {
            refusals.connected_anew();
            refusals.refused(after);
        }
        assert_eq!(refusals.left(after), Some(LONGEST_WAIT));

        refusals.passed();
        assert_eq!(refusals.left(after), None);
        assert_eq!(refusals.refused(after), FIRST_WAIT);
    }

    #[test]
    fn a_wait_is_said_in_minutes() {
        assert_eq!(minutes(Duration::from_secs(12)), "a minute");
        assert_eq!(minutes(Duration::from_secs(61)), "2 minutes");
    }
}
