//! The account's second password with its recovery address, the login's
//! e-mail (`accountPassword`), and its passkeys (`passkeys`).
//!
//! TDLib facts (td_api.tl): `setPassword` with an empty new password
//! removes it; a recovery address counts once its code was entered, and
//! waits until then. The login e-mail can be changed only where one is set,
//! which Telegram asks for by itself.
//!
//! A passkey is only listed and removed: making one wants a page at
//! telegram.org.
//!
//! A mistake here locks the account. Nothing but reading the state runs on
//! a real account in any test; the changes are tested on the mock.

use crm_chat_core::{EmailCode, Passkey, PasswordChange, PasswordState};
use tdlib_rs::{enums, functions, types};

use crate::refusals::refusal;
use crate::{public_error, Client};

fn email_code(info: types::EmailAddressAuthenticationCodeInfo) -> EmailCode {
    EmailCode {
        to: info.email_address_pattern,
        length: u32::try_from(info.length).unwrap_or_default(),
    }
}

fn state(state: types::PasswordState) -> PasswordState {
    PasswordState {
        on: state.has_password,
        hint: state.password_hint,
        recovery: state.has_recovery_email_address,
        unconfirmed: state.recovery_email_address_code_info.map(email_code),
        can_set_login_email: !state.login_email_address_pattern.is_empty(),
        login_email: state.login_email_address_pattern,
    }
}

/// An answer that is the password's state, or a refusal in words.
fn answered(answer: Result<enums::PasswordState, types::Error>) -> Result<PasswordState, String> {
    let enums::PasswordState::PasswordState(now) = answer.map_err(refusal)?;
    Ok(state(now))
}

fn sent(
    answer: Result<enums::EmailAddressAuthenticationCodeInfo, types::Error>,
) -> Result<EmailCode, String> {
    let enums::EmailAddressAuthenticationCodeInfo::EmailAddressAuthenticationCodeInfo(info) =
        answer.map_err(refusal)?;
    Ok(email_code(info))
}

fn listed(passkeys: types::Passkeys) -> Vec<Passkey> {
    passkeys
        .passkeys
        .into_iter()
        .map(|passkey| Passkey {
            id: passkey.id,
            name: if passkey.name.is_empty() {
                "Passkey".into()
            } else {
                passkey.name
            },
            added: i64::from(passkey.addition_date),
            used: i64::from(passkey.last_usage_date),
        })
        .collect()
}

impl Client {
    pub async fn password_state(&self, id: &str) -> Result<PasswordState, String> {
        let client_id = self.ready_client(id)?;
        let enums::PasswordState::PasswordState(now) = functions::get_password_state(client_id)
            .await
            .map_err(public_error)?;
        Ok(state(now))
    }

    pub async fn set_password(
        &self,
        id: &str,
        change: &PasswordChange,
    ) -> Result<PasswordState, String> {
        let email = change.email.as_deref().unwrap_or_default().trim();
        answered(
            functions::set_password(
                change.current.clone(),
                change.new.clone(),
                change.hint.clone(),
                !email.is_empty(),
                email.into(),
                self.ready_client(id)?,
            )
            .await,
        )
    }

    pub async fn set_recovery_email(
        &self,
        id: &str,
        password: &str,
        email: &str,
    ) -> Result<PasswordState, String> {
        answered(
            functions::set_recovery_email_address(
                password.into(),
                email.trim().into(),
                self.ready_client(id)?,
            )
            .await,
        )
    }

    pub async fn confirm_recovery_email(
        &self,
        id: &str,
        code: Option<&str>,
    ) -> Result<PasswordState, String> {
        let client_id = self.ready_client(id)?;
        answered(match code {
            Some(code) => {
                functions::check_recovery_email_address_code(code.trim().into(), client_id).await
            }
            None => functions::cancel_recovery_email_address_verification(client_id).await,
        })
    }

    pub async fn forgot_password(&self, id: &str) -> Result<EmailCode, String> {
        sent(functions::request_password_recovery(self.ready_client(id)?).await)
    }

    pub async fn recover_password(
        &self,
        id: &str,
        code: &str,
        change: &PasswordChange,
    ) -> Result<PasswordState, String> {
        answered(
            functions::recover_password(
                code.trim().into(),
                change.new.clone(),
                change.hint.clone(),
                self.ready_client(id)?,
            )
            .await,
        )
    }

    pub async fn set_login_email(&self, id: &str, email: &str) -> Result<EmailCode, String> {
        sent(functions::set_login_email_address(email.trim().into(), self.ready_client(id)?).await)
    }

    pub async fn confirm_login_email(&self, id: &str, code: &str) -> Result<PasswordState, String> {
        functions::check_login_email_address_code(
            enums::EmailAddressAuthentication::Code(types::EmailAddressAuthenticationCode {
                code: code.trim().into(),
            }),
            self.ready_client(id)?,
        )
        .await
        .map_err(refusal)?;
        self.password_state(id).await
    }

    pub async fn passkeys(&self, id: &str) -> Result<Vec<Passkey>, String> {
        let enums::Passkeys::Passkeys(found) =
            functions::get_login_passkeys(self.ready_client(id)?)
                .await
                .map_err(public_error)?;
        Ok(listed(found))
    }

    pub async fn remove_passkey(&self, id: &str, passkey: &str) -> Result<Vec<Passkey>, String> {
        functions::remove_login_passkey(passkey.into(), self.ready_client(id)?)
            .await
            .map_err(refusal)?;
        self.passkeys(id).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unconfirmed_address_is_no_recovery_yet() {
        let now = state(types::PasswordState {
            has_password: true,
            password_hint: "a hint".into(),
            has_recovery_email_address: false,
            has_passport_data: false,
            recovery_email_address_code_info: Some(types::EmailAddressAuthenticationCodeInfo {
                email_address_pattern: "a***@example.org".into(),
                length: 6,
            }),
            login_email_address_pattern: String::new(),
            pending_reset_date: 0,
        });
        assert!(now.on && !now.recovery && !now.can_set_login_email);
        let waits = now.unconfirmed.expect("waits for its code");
        assert_eq!((waits.to.as_str(), waits.length), ("a***@example.org", 6));
    }
}
