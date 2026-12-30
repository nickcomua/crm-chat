//! Logging in as somebody whose account is already here renews that account
//! (`crm_chat_network::renewal`) rather than adding a second one. The app
//! passes each step of a login through [`Client::renew_login`]; the network
//! half, which keeps several sessions of one test account on purpose, does
//! not.
//!
//! The new session takes the old one's place the way a clone does
//! (`clone.rs`), whose switch gives the account the session it had back when
//! the new one does not open. The old session is then logged out: it is an
//! authorization of its own, so that ends nothing but itself, and left
//! alone it would stay in Telegram's list of devices for good.
//!
//! - Secret chats belong to one session and cannot be moved. An account
//!   whose session works and has some keeps it, and the new session is
//!   logged out instead.
//! - In the browser, whose file system cannot rename a folder, a session
//!   that works is kept in the same way. One Telegram has ended goes, and
//!   the login becomes the account under its own id, with what this app
//!   kept of the old one; the page gives it the old one's place.

use std::path::Path;

use crm_chat_core::{Account, AuthStep, Reach};
use crm_chat_network::renewal;
use tdlib_rs::{enums, functions, types};

use crate::{clone, public_error, rt, valid_account_id, Client, Phase, CHAT_LIMIT, OPEN_TIMEOUT};

/// What the account list tells two accounts of one name apart by: the user
/// name, else the phone number.
pub(crate) fn reach(names: Option<&types::Usernames>, phone: &str) -> Reach {
    let name = names.and_then(|names| names.active_usernames.first());
    let reach = Reach::by_username(name.map_or("", String::as_str));
    match phone.trim_start_matches('+') {
        "" => reach,
        digits => reach.with_number(&format!("+{digits}")),
    }
}

/// When the account in `folder` was added.
pub(crate) async fn added(folder: &Path) -> i64 {
    let folder = folder.to_owned();
    rt::blocking(move || renewal::added(&folder)).await
}

impl Client {
    /// Where the login `id` stands, given its latest `step`: that step, or
    /// the account of the same user it renewed. Called at once from the
    /// page's poll and its answer to the password, it renews once and tells
    /// both.
    pub async fn renew_login(
        &self,
        id: &str,
        step: Result<AuthStep, String>,
    ) -> Result<AuthStep, String> {
        if matches!(&step, Ok(step) if !matches!(step, AuthStep::Authorized { .. })) {
            return step;
        }
        let mut renewed = self.shared.renewed.lock().await;
        if let Some(account) = renewed.get(id) {
            return self.authorized(account, self.client_id(account)?).await;
        }
        let Ok(AuthStep::Authorized { account }) = &step else {
            return step;
        };
        let Some(old) = self.renews(account).await else {
            return step;
        };
        let now = self.renew(&old, id).await?;
        let client_id = self.client_id(&now)?;
        if now != id {
            renewed.insert(id.to_owned(), now.clone());
        }
        self.authorized(&now, client_id).await
    }

    /// The open account of the same user that `login` renews.
    async fn renews(&self, login: &Account) -> Option<String> {
        let open: Vec<(String, i32)> = self
            .ids()
            .iter()
            .filter(|(id, _)| valid_account_id(id).is_ok())
            .map(|(id, client_id)| (id.clone(), *client_id))
            .collect();
        let mut kept = Vec::new();
        for (id, client_id) in open {
            let user = self.shared.me.lock().expect("me").get(&client_id).copied();
            let Some(user) = user else {
                continue;
            };
            kept.push(renewal::Kept {
                user: user.to_string(),
                works: self.phase(client_id) == Phase::Ready,
                added: added(&self.root.join(&id)).await,
                id,
            });
        }
        renewal::renews(kept, &login.id, &login.user)
    }

    /// Makes `id` and `login`, two sessions of one user, one account; its id.
    async fn renew(&self, id: &str, login: &str) -> Result<String, String> {
        let old = self.client_id(id)?;
        let works = self.phase(old) == Phase::Ready;
        let in_browser = cfg!(target_os = "emscripten");
        if works && (in_browser || self.has_secret_chats(old).await) {
            self.logout(login).await?;
            return Ok(id.to_owned());
        }
        if in_browser {
            let (from, to) = (self.root.join(id), self.root.join(login));
            let kept = rt::blocking(move || clone::carry_over(&from, &to)).await;
            if kept.is_ok() {
                self.close_account(id).await;
                let folder = self.root.join(id);
                let _ = rt::blocking(move || std::fs::remove_dir_all(folder)).await;
            }
            return kept.map(|()| login.to_owned());
        }
        let was = self.application(old)?;
        let aside = self.take_place(id, login).await?;
        if works {
            if let Err(error) = self.end_replaced(&aside, &was).await {
                crate::diag!("the replaced session was not logged out: {error}");
            }
        } else {
            // Telegram has ended that session itself.
            let folder = self.root.join(&aside);
            let _ = rt::blocking(move || std::fs::remove_dir_all(folder)).await;
        }
        Ok(id.to_owned())
    }

    async fn has_secret_chats(&self, client_id: i32) -> bool {
        for list in [enums::ChatList::Main, enums::ChatList::Archive] {
            let _ = functions::load_chats(Some(list.clone()), CHAT_LIMIT, client_id).await;
            let chats = functions::get_chats(Some(list), i32::MAX, client_id).await;
            let Ok(enums::Chats::Chats(chats)) = chats else {
                continue;
            };
            for chat_id in chats.chat_ids {
                let chat = functions::get_chat(chat_id, client_id).await;
                if matches!(chat, Ok(enums::Chat::Chat(chat))
                    if matches!(chat.r#type, enums::ChatType::Secret(_)))
                {
                    return true;
                }
            }
        }
        false
    }

    /// Logs the replaced session out, from its folder `aside` of the root,
    /// and removes it. On an error the folder stays, as a clone's does.
    async fn end_replaced(&self, aside: &str, was: &(i32, String)) -> Result<(), String> {
        let client_id = self.open_folder(aside, was.0, &was.1).await?;
        let phase = self
            .wait_until(client_id, OPEN_TIMEOUT, |_, phase| {
                !matches!(phase, Phase::Opening)
            })
            .await;
        let ended = match &phase {
            // TDLib destroys the database and closes by itself then.
            Ok(Phase::Ready) => functions::log_out(client_id).await.map_err(public_error),
            // Telegram has ended it meanwhile.
            Ok(Phase::WaitPhone) => Ok(()),
            Ok(_) => Err("it did not open".to_owned()),
            Err(error) => Err(error.clone()),
        };
        if ended.is_ok() && matches!(phase, Ok(Phase::Ready)) {
            self.wait_closed(client_id, OPEN_TIMEOUT).await;
        }
        let closed = self.shut(aside).await;
        ended?;
        if !closed {
            return Err("it did not close".into());
        }
        let folder = self.root.join(aside);
        let _ = rt::blocking(move || std::fs::remove_dir_all(folder)).await;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_accounts_of_one_name_are_told_apart() {
        let names = types::Usernames {
            active_usernames: vec!["ann".into()],
            ..Default::default()
        };
        let both = reach(Some(&names), "15550100");
        assert_eq!(both.handle(), "@ann");
        assert_eq!(both.numbers, ["+15550100"]);
        assert_eq!(reach(None, "15550100").handle(), "+15550100");
        assert_eq!(reach(None, "").handle(), "");
    }
}
