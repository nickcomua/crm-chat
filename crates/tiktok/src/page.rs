//! TikTok accounts as the app's page sees them: the commands of
//! `desktop/src/tiktok.rs`, answering with `crm_chat_core`'s page model (the
//! contract is in `desktop/src/networks.rs`).
//!
//! Each account lives in `<root>/<account id>/`: `session.json` (the login),
//! `chats.json` (`state::State`, shown before TikTok is reached) and the
//! photos that were opened. One task per account asks TikTok for the inbox
//! now and then and listens to the push socket meanwhile, so new messages
//! show even when the socket delivers nothing.
//!
//! A sent message shows at once as on its way, and its outcome follows as a
//! live event. One that TikTok refuses stays in the chat as failed, with the
//! reason; only the person sends it again.

mod live;
mod state;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use crm_chat_core as core;
use crm_chat_network::renewal;
use crm_chat_network::{news::News, Ghosts};
use tokio::sync::Mutex;

use crate::web::{Browser, Jar};
use crate::{login, Error, Guard, Session};
use live::{Live, Site};
use state::server_id;

const POLL_WAIT: Duration = Duration::from_secs(25);
const MAX_FILE_BYTES: usize = 64 * 1024 * 1024;
/// Beside a session TikTok has ended: it is not tried again.
const LOGGED_OUT: &str = "logged-out";
const FILES: &str = "files";
/// The reactions a message's menu offers. Whether TikTok takes others is not
/// checked (docs/plans/network-contract.md).
const REACTIONS: [&str; 8] = ["❤️", "😂", "👍", "😮", "😢", "😡", "🔥", "👏"];
const NO_FILES: &str =
    "Photos and files cannot be sent to TikTok from here yet. Send them in TikTok itself";
/// Why a chat with someone new is not started here.
const NO_NEW_CHAT: &str =
    "Write to them in TikTok itself first: a new chat cannot be started from here yet";

/// What the shell's login window gives once the person is in.
pub struct WindowLogin {
    /// The window's own browser, so later requests present the same one.
    pub browser: Browser,
    pub cookies: Jar,
    /// What the page stored under [`Guard::KEYS`] and [`Guard::TICKET`].
    pub stored: Option<(String, String)>,
}

/// Every TikTok account of this device.
pub struct Accounts {
    root: PathBuf,
    site: Arc<Site>,
    open: Mutex<HashMap<String, Arc<Live>>>,
    /// Logins are taken in one at a time (`finish_login`).
    adopting: Mutex<()>,
    /// Where ghost mode is on (`Network::ghosts`).
    pub(crate) ghosts: Ghosts,
    /// Counts what happened in any account (`Network::news`).
    pub(crate) news: Arc<News>,
}

/// An account id as the page makes them (a UUID): letters, digits, `-` and
/// `_`, so it names one directory and nothing else.
pub fn valid_id(id: &str) -> Result<(), String> {
    let ok = !id.is_empty()
        && id.len() <= 80
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if ok {
        Ok(())
    } else {
        Err("account id is not a local identifier".into())
    }
}

/// A page chat id's TikTok part, when it is this account's.
fn local<'a>(account: &str, chat_id: &'a str) -> Result<&'a str, String> {
    chat_id
        .strip_prefix(account)
        .and_then(|rest| rest.strip_prefix(':'))
        .filter(|rest| !rest.is_empty())
        .ok_or_else(|| "chat is not this account's".to_owned())
}

/// An error as the page shows it: no addresses, ids or raw answers.
fn plain(error: &Error) -> String {
    match error {
        Error::Http(_) | Error::WebSocket(_) => "TikTok could not be reached. Try again".into(),
        Error::LoggedOut | Error::NoSession => {
            "TikTok logged this account out. Log in again under Accounts".into()
        }
        Error::Verification(_) => {
            "TikTok wants you to verify this account. Open TikTok and confirm it is you, then try again".into()
        }
        Error::Refused { code, .. } => format!("TikTok refused this (code {code})"),
        Error::NotFound(what) => format!("Not found: {what}"),
        _ => "TikTok answered something this app does not understand".into(),
    }
}

impl Accounts {
    /// The accounts under `root`; none is opened until `restore` or a login.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self::on(root, Site::tiktok())
    }

    fn on(root: impl Into<PathBuf>, site: Site) -> Self {
        Accounts {
            root: root.into(),
            site: Arc::new(site),
            open: Mutex::new(HashMap::new()),
            adopting: Mutex::new(()),
            ghosts: Ghosts::default(),
            news: Arc::default(),
        }
    }

    async fn live(&self, id: &str) -> Result<Arc<Live>, String> {
        valid_id(id)?;
        self.open
            .lock()
            .await
            .get(id)
            .cloned()
            .ok_or_else(|| "TikTok account is not open".to_owned())
    }

    /// Shows an account as this device keeps it, and connects it behind that.
    /// One TikTok has logged out is shown only.
    async fn show(&self, id: &str) -> Result<Arc<Live>, String> {
        valid_id(id)?;
        let mut open = self.open.lock().await;
        if let Some(live) = open.get(id) {
            return Ok(live.clone());
        }
        let dir = self.root.join(id);
        // What a save that was cut short left may hold a login; the fixed
        // names are those of earlier versions.
        for name in ["session.json.tmp", "session.back"] {
            let _ = std::fs::remove_file(dir.join(name));
        }
        if let Err(error) = crm_chat_network::whole::clear_leftovers(&dir) {
            tracing::warn!("tiktok: what a save left could not be removed: {error}");
        }
        let live =
            Live::open(id, dir, self.site.clone(), self.news.clone()).map_err(|e| plain(&e))?;
        open.insert(id.to_owned(), live.clone());
        Ok(live)
    }

    /// The accounts this device keeps, at once, as they last stood. They
    /// connect behind that (`updates` says when), however long the network is
    /// away.
    pub async fn restore(&self) -> Result<Vec<core::Account>, String> {
        let entries = match std::fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.to_string()),
        };
        let mut ids: Vec<String> = entries
            .flatten()
            .filter(|entry| crate::session::path(&entry.path()).is_file())
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|id| valid_id(id).is_ok())
            .collect();
        ids.sort();
        let mut accounts = Vec::new();
        for id in ids {
            match self.show(&id).await {
                Ok(live) => accounts.push(live.account()),
                Err(error) => tracing::warn!("tiktok: restore: {error}"),
            }
        }
        Ok(accounts)
    }

    /// Makes the login window's session account `id`, once TikTok confirms
    /// who it is, and opens it. A login of a user already here renews that
    /// account ([`Accounts::renew`]).
    pub async fn finish_login(
        &self,
        id: &str,
        login: WindowLogin,
    ) -> Result<core::AuthStep, String> {
        valid_id(id)?;
        let _one = self.adopting.lock().await;
        let dir = self.root.join(id);
        let saved = async {
            login::import_browser(&dir, login.browser, login.cookies).await?;
            let mut session = Session::load(&dir)?;
            session.guard = login.stored.and_then(|(keys, ticket)| {
                Guard::from_storage(&keys, &ticket)
                    .map_err(|e| tracing::warn!("tiktok: {e}"))
                    .ok()
            });
            if session.guard.is_none() {
                tracing::warn!("tiktok: the login gave no signing key; messages go out unsigned");
            }
            session.save(&dir)
        };
        if let Err(error) = saved.await {
            tracing::warn!("tiktok: login: {error}");
            self.logout(id).await?;
            return Err(plain(&error));
        }
        let account = match self.renew(id).await {
            Ok(Some(renewed)) => renewed,
            Ok(None) => self.show(id).await?.account(),
            Err(error) => {
                self.logout(id).await?;
                return Err(error);
            }
        };
        Ok(core::AuthStep::Authorized { account })
    }

    /// Puts the login just saved as `login` in the place of the account of
    /// the same user, when there is one (`crm_chat_network::renewal`). TikTok
    /// has confirmed the login by now, so nothing is left to fail but this
    /// device's own files; if they do, the account keeps the session it had.
    ///
    /// The replaced session is not ended at TikTok, as `logout` does not end
    /// one either: both logins can come from the same browser window, whose
    /// device cookies they share, and TikTok answers what it finds odd with a
    /// check. It is listed at TikTok under "Manage devices".
    async fn renew(&self, login: &str) -> Result<Option<core::Account>, String> {
        let from = self.root.join(login);
        let mut session = Session::load(&from).map_err(|e| plain(&e))?;
        let mut open = self.open.lock().await;
        let kept = open.values().map(|live| live.kept());
        let Some(id) = renewal::renews(kept, login, &session.me.user_id) else {
            return Ok(None);
        };
        if let Some(live) = open.remove(&id) {
            live.stop().await;
            live.save();
        }
        drop(open);
        let dir = self.root.join(&id);
        let taken =
            renewal::Before::read(&dir, &[crate::session::FILE, LOGGED_OUT]).and_then(|before| {
                // The inbox is read on from where this device was.
                if let Ok(old) = Session::load(&dir) {
                    session.cursors = old.cursors;
                }
                match session.save(&dir) {
                    Ok(()) => {
                        let _ = std::fs::remove_file(dir.join(LOGGED_OUT));
                        Ok(())
                    }
                    Err(error) => {
                        tracing::warn!("tiktok: login: {error}");
                        before.put_back()?;
                        Err(std::io::Error::other("the new login could not be saved"))
                    }
                }
            });
        let live = self.show(&id).await?;
        taken.map_err(|e| e.to_string())?;
        let _ = tokio::fs::remove_dir_all(&from).await;
        Ok(Some(live.account()))
    }

    /// Where a login stands: the account once it is open.
    pub async fn poll(&self, id: &str) -> Result<Option<core::AuthStep>, String> {
        valid_id(id)?;
        let live = self.open.lock().await.get(id).cloned();
        Ok(live.map(|live| core::AuthStep::Authorized {
            account: live.account(),
        }))
    }

    /// Forgets everything this device kept of the account. The TikTok session
    /// itself stays valid until it ends there.
    pub async fn logout(&self, id: &str) -> Result<(), String> {
        valid_id(id)?;
        let live = self.open.lock().await.remove(id);
        if let Some(live) = live {
            live.stop().await;
        }
        match tokio::fs::remove_dir_all(self.root.join(id)).await {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }

    /// Disconnects every open account, writing what each still holds.
    pub async fn close(&self) {
        let open: Vec<Arc<Live>> = self
            .open
            .lock()
            .await
            .drain()
            .map(|(_, live)| live)
            .collect();
        for live in open {
            live.stop().await;
            live.save();
        }
    }

    pub async fn load_account(&self, id: &str) -> Result<core::Account, String> {
        Ok(self.live(id).await?.account())
    }

    /// How the account's connection stands now.
    pub async fn connection(&self, id: &str) -> Result<core::Connection, String> {
        Ok(self.live(id).await?.state())
    }

    /// The device's network may have changed: looks at TikTok now rather
    /// than at the next turn.
    pub async fn network_changed(&self, id: &str) -> Result<(), String> {
        self.live(id).await?.look_now();
        Ok(())
    }

    pub async fn chat_previews(&self, id: &str) -> Result<Vec<core::ChatPreview>, String> {
        Ok(self.live(id).await?.previews())
    }

    /// A chat's newest messages, or a page older than `before`, oldest first.
    /// Without TikTok, what this device kept.
    pub async fn messages(
        &self,
        id: &str,
        chat_id: &str,
        before: Option<&str>,
    ) -> Result<Vec<core::Message>, String> {
        let live = self.live(id).await?;
        live.messages(local(id, chat_id)?, before).await
    }

    /// The messages this device has that hold `query`, newest first; in one
    /// chat, from one person, when given. TikTok is not asked.
    pub async fn search_messages(
        &self,
        id: &str,
        chat_id: Option<&str>,
        query: &str,
        sender: Option<&str>,
    ) -> Result<Vec<core::FoundMessage>, String> {
        let chat = chat_id.map(|chat_id| local(id, chat_id)).transpose()?;
        Ok(self.live(id).await?.search(chat, query, sender))
    }

    /// Those who wrote in a chat and have `query` in their name.
    pub async fn search_members(
        &self,
        id: &str,
        chat_id: &str,
        query: &str,
    ) -> Result<Vec<core::Sender>, String> {
        Ok(self.live(id).await?.writers(local(id, chat_id)?, query))
    }

    /// The account's live events: waits up to 25 s for one, then returns
    /// everything queued. The page's first poll gets the connection state at
    /// once.
    pub async fn updates(&self, id: &str, first: bool) -> Result<Vec<core::LiveEvent>, String> {
        let live = self.live(id).await?;
        if first {
            let mut events = vec![core::LiveEvent::Connection {
                state: live.state(),
            }];
            events.append(&mut live.events());
            return Ok(events);
        }
        let notified = live.notify.notified();
        let events = live.events();
        if !events.is_empty() {
            return Ok(events);
        }
        let _ = tokio::time::timeout(POLL_WAIT, notified).await;
        Ok(live.events())
    }

    /// Queues a text. The answer shows it on its way; `Sent` or `SendFailed`
    /// follows with the same id as `old_id`.
    pub async fn send_message(
        &self,
        id: &str,
        chat_id: &str,
        text: &str,
        reply_to: Option<&str>,
    ) -> Result<core::Message, String> {
        let live = self.live(id).await?;
        let reply_to = match reply_to {
            Some(reply) => {
                Some(server_id(reply).ok_or("TikTok has not got the message you reply to yet")?)
            }
            None => None,
        };
        live.queue(local(id, chat_id)?, text, reply_to)
    }

    /// The account's TikTok user id, as another account names it among a
    /// group's members.
    pub async fn own_user_id(&self, id: &str) -> Result<String, String> {
        let live = self.live(id).await?;
        Ok(live.me().to_string())
    }

    /// Makes a group of the account and `members` (user ids), named
    /// `title`.
    pub async fn create_group(
        &self,
        id: &str,
        title: &str,
        members: &[String],
    ) -> Result<core::Chat, String> {
        let live = self.live(id).await?;
        let members = members
            .iter()
            .map(|member| {
                member
                    .parse::<i64>()
                    .map_err(|_| format!("{member:?} is not a TikTok user id"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let chat = live.create_group(title, &members).await?;
        Ok(core::Chat {
            id: format!("{id}:{chat}"),
            title: title.to_owned(),
            kind: core::ChatKind::Group,
        })
    }

    /// Leaves a group.
    pub async fn leave_group(&self, id: &str, chat_id: &str) -> Result<(), String> {
        let live = self.live(id).await?;
        live.leave_group(local(id, chat_id)?, false).await
    }

    /// Dissolves a group the account owns: it ends for everyone.
    pub async fn delete_group(&self, id: &str, chat_id: &str) -> Result<(), String> {
        let live = self.live(id).await?;
        live.leave_group(local(id, chat_id)?, true).await
    }

    /// Sends failed messages again, when the person asks.
    pub async fn resend(
        &self,
        id: &str,
        chat_id: &str,
        message_ids: &[String],
    ) -> Result<(), String> {
        let live = self.live(id).await?;
        local(id, chat_id)?;
        for message in message_ids {
            live.resend(message)?;
        }
        Ok(())
    }

    /// Drops messages that were never sent, and deletes the others from this
    /// account's side of the chat. TikTok has no deleting for everyone.
    pub async fn delete_messages(
        &self,
        id: &str,
        chat_id: &str,
        message_ids: &[String],
        for_all: bool,
    ) -> Result<(), String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        let sent: Vec<i64> = message_ids.iter().filter_map(|id| server_id(id)).collect();
        if for_all && !sent.is_empty() {
            return Err("TikTok deletes messages only for you, not for the other person".into());
        }
        for message in message_ids.iter().filter(|id| server_id(id).is_none()) {
            live.drop_unsent(message);
        }
        live.delete(chat, &sent).await
    }

    /// What TikTok allows for a message.
    pub async fn message_actions(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
    ) -> Result<core::MessageActions, String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        let known = server_id(message_id).is_some_and(|message| live.knows(chat, message));
        Ok(core::MessageActions {
            can_edit: false,
            can_delete_for_all: false,
            can_delete_for_self: known,
            can_reply: known,
            can_translate: false,
            can_pin: false,
            goes_with: Vec::new(),
            reactions: if known {
                REACTIONS.map(str::to_owned).to_vec()
            } else {
                Vec::new()
            },
            can_replace: false,
            only_listed_reactions: false,
            can_see_readers: false,
        })
    }

    /// Tells TikTok the chat is read up to the newest of these messages.
    pub async fn mark_read(
        &self,
        id: &str,
        chat_id: &str,
        message_ids: &[String],
    ) -> Result<(), String> {
        let telling = self.read_now(id, chat_id, message_ids);
        self.ghosts
            .during(id, chat_id, telling)
            .await
            .unwrap_or(Ok(()))
    }

    async fn read_now(
        &self,
        id: &str,
        chat_id: &str,
        message_ids: &[String],
    ) -> Result<(), String> {
        let live = self.live(id).await?;
        let ids: Vec<i64> = message_ids.iter().filter_map(|id| server_id(id)).collect();
        live.mark_read(local(id, chat_id)?, &ids).await
    }

    /// Puts (`add`) or takes back this account's reaction. One emoji per
    /// person and message: a new one replaces the old.
    pub async fn react(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
        emoji: &str,
        add: bool,
    ) -> Result<(), String> {
        let live = self.live(id).await?;
        let message = server_id(message_id).ok_or("This message is not on TikTok yet")?;
        live.react(local(id, chat_id)?, message, emoji, add).await
    }

    /// Someone from this account's chats. Finding anyone else, and following,
    /// are not here: TikTok's search and follow calls are signed ones that
    /// were never tried from this app.
    pub async fn person(&self, id: &str, user: &str) -> Result<core::Person, String> {
        let live = self.live(id).await?;
        let user = user.parse::<i64>().map_err(|_| "Not a TikTok user")?;
        live.person(user)
            .ok_or_else(|| "TikTok has not said who this is".into())
    }

    pub async fn person_of_chat(
        &self,
        id: &str,
        chat_id: &str,
    ) -> Result<Option<core::Person>, String> {
        let live = self.live(id).await?;
        Ok(live.person_of_chat(local(id, chat_id)?))
    }

    /// Who is in a group.
    pub async fn group_members(&self, id: &str, chat_id: &str) -> Result<core::MemberPage, String> {
        let live = self.live(id).await?;
        live.members(local(id, chat_id)?)
            .ok_or_else(|| "This is not a group".into())
    }

    /// The chat with someone this account has written with; a new one is
    /// started in TikTok itself.
    pub async fn person_chat(&self, id: &str, user: &str) -> Result<core::ChatPreview, String> {
        let live = self.live(id).await?;
        let user = user.parse::<i64>().map_err(|_| "Not a TikTok user")?;
        live.person_chat(user).ok_or_else(|| NO_NEW_CHAT.into())
    }

    /// Someone's picture, the largest TikTok gave.
    pub async fn profile_photos(&self, id: &str, user: &str) -> Result<core::PhotoPage, String> {
        let live = self.live(id).await?;
        let user = user.parse::<i64>().map_err(|_| "Not a TikTok user")?;
        Ok(core::PhotoPage {
            photos: live.profile_photo(user).into_iter().collect(),
            next: None,
        })
    }

    /// TikTok's web client keeps no drafts: nothing to do.
    pub async fn set_draft(&self, id: &str, chat_id: &str, _text: &str) -> Result<(), String> {
        self.live(id).await?;
        local(id, chat_id).map(drop)
    }

    /// Where a photo is on this device, downloading it first.
    pub async fn file_path(&self, id: &str, file_id: i32) -> Result<String, String> {
        self.live(id).await?.file_path(file_id).await
    }

    /// A photo as base64, up to 64 MB.
    pub async fn file(&self, id: &str, file_id: i32) -> Result<String, String> {
        let path = self.file_path(id, file_id).await?;
        let bytes = tokio::fs::read(&path).await.map_err(|e| e.to_string())?;
        if bytes.len() > MAX_FILE_BYTES {
            return Err("FILE_TOO_LARGE".into());
        }
        Ok(base64::engine::general_purpose::STANDARD.encode(&bytes))
    }

    /// Photos and files cannot be sent yet (`docs/plans/tiktok-dm.md`): says
    /// so instead of taking the file.
    pub async fn send_media(&self, id: &str) -> Result<core::Message, String> {
        self.live(id).await?;
        Err(NO_FILES.into())
    }
}
