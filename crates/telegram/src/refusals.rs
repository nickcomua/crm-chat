//! Telegram's refusals of a change in the settings, in words for the
//! person. A code not known here is passed on as it is (`public_error`).

use tdlib_rs::types;

use crate::public_error;

/// "2 days", "3 hours" or "1 minute" of a wait in seconds, rounded up.
fn wait(seconds: u64) -> String {
    let (count, unit) = match seconds {
        86_401.. => (seconds.div_ceil(86_400), "day"),
        3_601.. => (seconds.div_ceil(3_600), "hour"),
        _ => (seconds.div_ceil(60).max(1), "minute"),
    };
    format!("{count} {unit}{}", if count == 1 { "" } else { "s" })
}

/// The words for a code, if it is one of the settings'.
fn known(code: &str) -> Option<String> {
    // `{}`: how long. Each sentence whole, as the page finds its words by it.
    for (prefix, why) in [
        ("FLOOD_WAIT_", "Telegram wants a pause. Try again in {}."),
        (
            "PASSWORD_TOO_FRESH_",
            "The password was set only lately. Telegram allows this in {}.",
        ),
        (
            "SESSION_TOO_FRESH_",
            "This app logged in only lately. Telegram allows this in {}.",
        ),
    ] {
        if let Some(seconds) = code.strip_prefix(prefix).and_then(|n| n.parse().ok()) {
            return Some(why.replace("{}", &wait(seconds)));
        }
    }
    let words = match code {
        "FRESH_RESET_AUTHORISATION_FORBIDDEN" => {
            "This app logged in less than a day ago. Telegram lets it log out other devices \
             only after 24 hours."
        }
        "HASH_INVALID" | "SESSION_ID_INVALID" => "That device is not logged in any more.",
        "AUTH_TOKEN_EXPIRED" => "The code has expired. Take the new one the device shows.",
        "AUTH_TOKEN_INVALID" | "AUTH_TOKEN_INVALIDX" | "AUTH_TOKEN_EXCEPTION" => {
            "Telegram does not know this login link."
        }
        "USERNAME_OCCUPIED" => "Someone has this username already.",
        "USERNAME_PURCHASE_AVAILABLE" => {
            "This username is taken: it is for sale on Telegram's own market."
        }
        "USERNAME_INVALID" => {
            "A username has 5 to 32 letters, digits or underscores and starts with a letter."
        }
        "USERNAMES_ACTIVE_TOO_MUCH" => "This account has too many active usernames.",
        "FIRSTNAME_INVALID" => "Telegram does not take this name.",
        "LASTNAME_INVALID" => "Telegram does not take this last name.",
        "BIRTHDAY_INVALID" => "Telegram does not take this birthday.",
        "PREMIUM_ACCOUNT_REQUIRED" => "Telegram allows this only to Premium accounts.",
        "PRIVACY_TOO_LONG" => "This setting names too many people.",
        "EMAIL_INVALID" => "This is not an e-mail address Telegram takes.",
        "EMAIL_NOT_ALLOWED" => "Telegram does not allow this e-mail address.",
        "EMAIL_HASH_EXPIRED" | "EMAIL_VERIFY_EXPIRED" => "The code has expired. Ask for a new one.",
        "CODE_INVALID" | "EMAIL_CODE_INVALID" | "PASSWORD_RECOVERY_EXPIRED" => {
            "The code is wrong or has expired."
        }
        "PASSWORD_HASH_INVALID" => "The password is wrong.",
        "PASSWORD_RECOVERY_NA" => "The password has no recovery address.",
        "NEW_SETTINGS_INVALID" | "NEW_PASSWORD_BAD" => "Telegram does not take this password.",
        _ => return None,
    };
    Some(words.into())
}

/// Why Telegram did not make a change.
pub(crate) fn refusal(error: types::Error) -> String {
    let code = public_error(error);
    known(&code).unwrap_or(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn says(message: &str) -> String {
        refusal(types::Error {
            code: 400,
            message: message.into(),
        })
    }

    #[test]
    fn a_refusal_is_in_words_and_an_unknown_one_stays_a_code() {
        assert!(says("FRESH_RESET_AUTHORISATION_FORBIDDEN").contains("24 hours"));
        assert!(says("USERNAME_OCCUPIED").contains("already"));
        assert!(says("PASSWORD_TOO_FRESH_90000").ends_with("in 2 days."));
        assert!(says("SESSION_TOO_FRESH_60").ends_with("in 1 minute."));
        assert_eq!(says("SOMETHING_ELSE"), "SOMETHING_ELSE");
        // What may repeat the request stays out.
        assert_eq!(says("Wrong value someone@example.org"), "REQUEST_FAILED");
    }
}
