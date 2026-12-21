//! A pasted session (`crm_chat_network::paste`) for the networks whose login
//! window has a module of its own (Instagram, Messenger, TikTok); the others
//! take it through `trait_login.rs`. What was pasted goes to the network's
//! crate and nowhere else: not to a log, an error or a file but the
//! account's own session.

use crm_chat_core::AuthStep;
use crm_chat_network::paste::Wanted;
use crm_chat_network::{Keys, LoginMethod, Network};

use crate::login_window::{LoginPage, LoginWindow};

/// Whom a login is for: the cookie that says who logged in, and the user of
/// the account to log in again.
pub(crate) struct Again {
    pub cookie: &'static str,
    pub user: Option<String>,
}

impl Again {
    /// Refuses a paste of somebody else.
    fn is_for(&self, wanted: &Wanted, keys: &Keys) -> Result<(), String> {
        let Some(user) = &self.user else {
            return Ok(());
        };
        let login = wanted.login(keys).map_err(|error| error.to_string())?;
        let same = login
            .cookies
            .iter()
            .any(|cookie| cookie.name == self.cookie && cookie.value == *user);
        if same {
            Ok(())
        } else {
            Err(crate::login_window::ANOTHER_ACCOUNT.to_owned())
        }
    }
}

/// Logs in with a pasted session, in place of a login window still open.
pub(crate) async fn begin(
    app: &tauri::AppHandle,
    network: &dyn Network,
    page: &LoginPage,
    id: &str,
    keys: Keys,
    again: Option<(Wanted, Again)>,
) -> Result<AuthStep, String> {
    if let Some(window) = LoginWindow::get(app, page, id)? {
        window.close();
    }
    if let Some((wanted, again)) = again {
        again.is_for(&wanted, &keys)?;
    }
    network
        .begin_login(id, LoginMethod::Keys { keys })
        .await
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_account_logs_in_again_with_its_own_session_only() {
        let keys = Keys(vec!["sessionid=s; csrftoken=c; ds_user_id=1001".into()]);
        let wanted = crm_chat_instagram::network::pasted();
        let again = |user: Option<&str>| Again {
            cookie: "ds_user_id",
            user: user.map(str::to_owned),
        };
        assert_eq!(again(Some("1001")).is_for(&wanted, &keys), Ok(()));
        assert_eq!(again(None).is_for(&wanted, &keys), Ok(()));
        assert!(again(Some("2002")).is_for(&wanted, &keys).is_err());
    }
}
