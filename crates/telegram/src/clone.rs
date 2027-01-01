//! Another session of an account that is already logged in here: the
//! account's session approves the new one's QR code itself, so there is no
//! phone number, no code and no camera. The new session then takes the old
//! one's place in the app, under the same account id.
//!
//! What it is for: Telegram ties a session to the application (api_id) it
//! logged in as, for good. Sending an account's pushes through FCM needs a
//! session of an application Telegram has an FCM key for
//! (`docs/plans/android-native-push.md`).
//!
//! - The new session's TDLib database is `<id>.clone` beside the account's
//!   folder until it is logged in. A name with a dot is no account id, so
//!   neither `restore` nor the Android app takes it for an account.
//! - Nothing changes for the account until the new session is logged in. An
//!   account with two-step verification answers `AuthStep::Password` first;
//!   the password goes to TDLib and nowhere else.
//! - The switch: both databases close, what this app alone keeps
//!   ([`KEPT`]) is copied, and the folders are renamed: the old one to
//!   `<id>.before-<time>`, the new one to `<id>`. If the new session does
//!   not open there, the folders go back.
//! - The old session is not logged out and its folder stays, with its login
//!   key. Only its push address is taken back, or every message would push
//!   twice.
//! - A process that dies between the two renames leaves no `<id>`:
//!   [`recover`] puts the old folder back at the next start.
//!
//! Messages still being sent and downloaded files stay with the old
//! database. File ids are a database's own, so the page loads itself anew
//! after a switch.
//!
//! Not in the browser, whose file system cannot rename a folder.

use std::path::{Path, PathBuf};
use std::time::Duration;

use tdlib_rs::{enums, functions};

use crate::{public_error, rt, valid_account_id, AuthStep, Client, Phase, OPEN_TIMEOUT};

/// The whole approval. Telegram's codes live about half a minute and TDLib
/// asks for a fresh one when one runs out.
const APPROVE_TIMEOUT: Duration = Duration::from_secs(100);
/// Codes tried before giving up.
const MOST_CODES: usize = 3;

const CLONE: &str = ".clone";
const BEFORE: &str = ".before-";

/// What the app keeps in an account's folder besides TDLib's database: the
/// history of edits and deletes, kept secret media, downloaded links, and
/// the push address. All of it names chats and messages by Telegram's own
/// ids, which every session of the account shares.
const KEPT: [&str; 4] = ["history", "kept", "linked", crate::push::ADDRESS_FILE];

fn clone_key(id: &str) -> String {
    format!("{id}{CLONE}")
}

/// What to do about the new session's login.
#[derive(Debug, PartialEq, Eq)]
enum Next {
    Request,
    Approve(String),
    Wait,
    Done,
    Password(String),
    Fail(String),
}

/// `approved`: the codes the old session has answered for.
fn next(phase: &Phase, approved: &[String]) -> Next {
    match phase {
        Phase::WaitPhone => Next::Request,
        Phase::WaitQr(link) if approved.contains(link) => Next::Wait,
        Phase::WaitQr(_) if approved.len() >= MOST_CODES => {
            Next::Fail("Telegram did not accept the approval. Try again later.".into())
        }
        Phase::WaitQr(link) => Next::Approve(link.clone()),
        Phase::WaitPassword(hint) => Next::Password(hint.clone()),
        Phase::Ready => Next::Done,
        Phase::Opening => Next::Wait,
        Phase::WaitCode | Phase::WaitEmail | Phase::WaitEmailCode(_) => {
            Next::Fail("Telegram asked for a code instead.".into())
        }
        Phase::Closed => Next::Fail("The new session closed.".into()),
        Phase::Failed(error) => Next::Fail(error.clone()),
    }
}

/// An approval that came too late for its code: the next code may work.
fn code_ran_out(error: &str) -> bool {
    matches!(error, "AUTH_TOKEN_EXPIRED" | "AUTH_TOKEN_INVALID")
}

/// Where a clone's login stopped.
#[derive(Debug, PartialEq, Eq)]
enum Reached {
    LoggedIn,
    /// The new session waits for the two-step password, with its hint.
    Password(String),
}

/// The two sessions of a clone, as its login needs them. There is no way to
/// give a phone number or a code: the QR login is the only one. Telegram
/// asks for a passkey only where one starts a login by it, so an account
/// with one goes the same way as any other.
trait Sessions {
    /// Where the new session's login stands.
    fn phase(&self) -> Phase;
    /// Waits until that is no longer `seen`.
    async fn changed(&self, seen: &Phase, within: Duration) -> Result<(), String>;
    /// The new session asks for a QR code.
    async fn request(&self) -> Result<(), String>;
    /// The account's session approves the code.
    async fn confirm(&self, link: &str) -> Result<(), String>;
    /// The new session gives the two-step password.
    async fn check(&self, password: &str) -> Result<(), String>;
}

struct Live<'a> {
    client: &'a Client,
    old: i32,
    new: i32,
}

impl Sessions for Live<'_> {
    fn phase(&self) -> Phase {
        self.client.phase(self.new)
    }

    async fn changed(&self, seen: &Phase, within: Duration) -> Result<(), String> {
        self.client
            .wait_until(self.new, within, |_, phase| phase != seen)
            .await
            .map(|_| ())
    }

    async fn request(&self) -> Result<(), String> {
        functions::request_qr_code_authentication(Vec::new(), self.new)
            .await
            .map(|_| ())
            .map_err(public_error)
    }

    async fn confirm(&self, link: &str) -> Result<(), String> {
        functions::confirm_qr_code_authentication(link.to_owned(), self.old)
            .await
            .map(|_| ())
            .map_err(public_error)
    }

    async fn check(&self, password: &str) -> Result<(), String> {
        functions::check_authentication_password(password.to_owned(), self.new)
            .await
            .map(|_| ())
            .map_err(public_error)
    }
}

/// The QR login, approved by the account's own session.
async fn approve(sessions: &impl Sessions) -> Result<Reached, String> {
    let deadline = std::time::Instant::now() + APPROVE_TIMEOUT;
    let mut approved: Vec<String> = Vec::new();
    loop {
        let seen = sessions.phase();
        match next(&seen, &approved) {
            Next::Request => sessions.request().await?,
            Next::Approve(link) => {
                let answer = sessions.confirm(&link).await;
                approved.push(link);
                match answer {
                    Err(error) if !code_ran_out(&error) => return Err(error),
                    _ => {}
                }
            }
            Next::Wait => {}
            Next::Done => return Ok(Reached::LoggedIn),
            Next::Password(hint) => return Ok(Reached::Password(hint)),
            Next::Fail(error) => return Err(error),
        }
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            return Err("Telegram did not answer in time".into());
        }
        sessions.changed(&seen, left).await?;
    }
}

/// Gives the password. The outer error is Telegram's refusal of it, which
/// leaves the login waiting for another; the inner one ends the login.
async fn answer(
    sessions: &impl Sessions,
    password: &str,
) -> Result<Result<Reached, String>, String> {
    let seen = sessions.phase();
    if matches!(seen, Phase::WaitPassword(_)) {
        sessions.check(password).await?;
        sessions.changed(&seen, crate::STEP_TIMEOUT).await?;
    }
    Ok(match sessions.phase() {
        Phase::Ready => Ok(Reached::LoggedIn),
        Phase::Failed(error) => Err(error),
        _ => Err("Telegram did not finish the login".into()),
    })
}

impl Client {
    /// The application the account's session logged in as. Telegram keeps
    /// it with the session, whatever application the client names later.
    pub async fn session_application(&self, id: &str) -> Result<i32, String> {
        let client_id = self.ready_client(id)?;
        let enums::Sessions::Sessions(sessions) = functions::get_active_sessions(client_id)
            .await
            .map_err(public_error)?;
        sessions
            .sessions
            .iter()
            .find(|session| session.is_current)
            .map(|session| session.api_id)
            .ok_or_else(|| "Telegram lists no current session".to_owned())
    }

    /// Logs the account in once more, as the application given, approved by
    /// its own session, and puts the new session in the old one's place.
    /// `Authorized` once it is there, or `Password` for an account with
    /// two-step verification ([`clone_password`](Self::clone_password)).
    /// On an error the account goes on with the session it had. Called
    /// again, it goes on with a login that was begun.
    pub async fn clone_login(
        &self,
        id: &str,
        api_id: i32,
        api_hash: &str,
    ) -> Result<AuthStep, String> {
        valid_account_id(id)?;
        let _busy = self.start_cloning(id)?;
        let old = self.ready_client(id)?;
        let key = clone_key(id);
        let new = self.open_folder(&key, api_id, api_hash).await?;
        let outcome = approve(&Live {
            client: self,
            old,
            new,
        })
        .await;
        self.after_step(id, outcome).await
    }

    /// The two-step password a clone asked for. It is not kept.
    pub async fn clone_password(&self, id: &str, password: &str) -> Result<AuthStep, String> {
        valid_account_id(id)?;
        let _busy = self.start_cloning(id)?;
        let new = self
            .ids()
            .get(&clone_key(id))
            .copied()
            .ok_or("Start again: the new session is not waiting for a password.")?;
        let sessions = Live {
            client: self,
            old: self.ready_client(id)?,
            new,
        };
        let outcome = answer(&sessions, password).await?;
        self.after_step(id, outcome).await
    }

    /// Gives a clone up. A session that was not logged in yet is deleted.
    pub async fn clone_cancel(&self, id: &str) -> Result<(), String> {
        valid_account_id(id)?;
        let _busy = self.start_cloning(id)?;
        self.drop_clone(id).await;
        Ok(())
    }

    /// One clone step per account at a time, until the guard goes.
    fn start_cloning(&self, id: &str) -> Result<Cloning<'_>, String> {
        let mut cloning = self.shared.cloning.lock().expect("cloning");
        if !cloning.insert(id.to_owned()) {
            return Err("The account is already logging in again.".into());
        }
        Ok(Cloning {
            client: self,
            id: id.to_owned(),
        })
    }

    async fn after_step(
        &self,
        id: &str,
        outcome: Result<Reached, String>,
    ) -> Result<AuthStep, String> {
        match outcome {
            Ok(Reached::Password(hint)) => Ok(AuthStep::Password {
                id: id.to_owned(),
                hint,
            }),
            Ok(Reached::LoggedIn) => match self.switch(id).await {
                Ok((client_id, _)) => self.authorized(id, client_id).await,
                Err(error) => {
                    self.drop_clone(id).await;
                    Err(error)
                }
            },
            Err(error) => {
                self.drop_clone(id).await;
                Err(error)
            }
        }
    }

    /// Closes the new session. Its folder goes too, unless it is logged in:
    /// Telegram lists that session, and the next try uses it rather than
    /// adding one more.
    async fn drop_clone(&self, id: &str) {
        let key = clone_key(id);
        let Some(client_id) = self.ids().get(&key).copied() else {
            return;
        };
        let logged_in = self.phase(client_id) == Phase::Ready;
        if self.shut(&key).await && !logged_in {
            let folder = self.root.join(&key);
            let _ = rt::blocking(move || std::fs::remove_dir_all(folder)).await;
        }
    }

    /// Closes a client until TDLib is done with its folder.
    pub(crate) async fn shut(&self, key: &str) -> bool {
        let Some(client_id) = self.ids().get(key).copied() else {
            return true;
        };
        self.close_account(key).await;
        self.wait_closed(client_id, OPEN_TIMEOUT).await
    }

    async fn user_id(&self, client_id: i32) -> Result<i64, String> {
        let enums::User::User(me) = functions::get_me(client_id).await.map_err(public_error)?;
        Ok(me.id)
    }

    /// The application a client opened its folder as.
    pub(crate) fn application(&self, client_id: i32) -> Result<(i32, String), String> {
        let slots = self.shared.slots.lock().expect("slots");
        slots
            .get(&client_id)
            .map(|slot| (slot.api_id, slot.api_hash.clone()))
            .ok_or_else(|| "account is not open".to_owned())
    }

    /// Puts `login`, another session of the account's user that is logged in
    /// here (`renewal.rs`), in the account's place, as a clone. Answers the
    /// name of the folder the old session is in now. On an error the account
    /// goes on with the session it had, and the new one waits as a clone
    /// does.
    pub(crate) async fn take_place(&self, id: &str, login: &str) -> Result<String, String> {
        let _busy = self.start_cloning(id)?;
        let now = self.application(self.ready_client(login)?)?;
        let key = clone_key(id);
        if !self.shut(&key).await || !self.shut(login).await {
            return Err("The new session did not close.".into());
        }
        let (from, to) = (self.root.join(login), self.root.join(&key));
        rt::blocking(move || {
            // A clone given up earlier: this login is the one to use.
            if to.exists() {
                std::fs::remove_dir_all(&to)?;
            }
            std::fs::rename(from, to)
        })
        .await
        .map_err(|_| "could not move the new session's folder".to_owned())?;
        let taken = async {
            let new = self.open_folder(&key, now.0, &now.1).await?;
            self.wait_until(new, OPEN_TIMEOUT, |_, phase| *phase != Phase::Opening)
                .await?;
            self.switch(id).await
        }
        .await;
        match taken {
            Ok((_, aside)) => Ok(aside),
            Err(error) => {
                self.drop_clone(id).await;
                Err(error)
            }
        }
    }

    /// Puts the logged-in clone in the account's place; its client, and the
    /// name of the old session's folder now.
    async fn switch(&self, id: &str) -> Result<(i32, String), String> {
        let key = clone_key(id);
        // Telegram may have ended the old session: who it was is known then.
        let old = self.client_id(id)?;
        let new = self.ready_client(&key)?;
        if self.me_id(old).await != self.user_id(new).await? {
            return Err("The new session is another account's.".into());
        }
        let (was, now) = (self.application(old)?, self.application(new)?);
        // From here the account's commands and pushes wait or are refused
        // (`ensure`, `client_id`) until one of the sessions is open again.
        let _switching = Switching::start(self, id);
        // The new one first: if TDLib keeps it, nothing has changed yet.
        if !self.shut(&key).await {
            return Err("The new session did not close.".into());
        }
        crate::backfill::stop_client(&self.shared, old);
        self.forget_address(id, old).await;
        let closed = self.shut(id).await;
        self.forget_registered(id);
        let mut result = Err("The account's session did not close.".to_owned());
        if closed {
            let root = self.root.clone();
            let name = id.to_owned();
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |time| time.as_secs());
            let swapped = rt::blocking(move || {
                carry_over(&root.join(&name), &root.join(clone_key(&name)))?;
                swap(&root, &name, stamp)
            })
            .await;
            result = match swapped {
                Err(error) => Err(error),
                Ok(aside) => match self.open_ready(id, &now).await {
                    Ok(client_id) => {
                        let aside = aside.file_name().unwrap_or_default();
                        return Ok((client_id, aside.to_string_lossy().into_owned()));
                    }
                    Err(error) => {
                        self.shut(id).await;
                        self.forget_registered(id);
                        let root = self.root.clone();
                        let name = id.to_owned();
                        rt::blocking(move || swap_back(&root, &name, &aside)).await?;
                        Err(error)
                    }
                },
            };
        }
        // The account goes on with the session it had.
        self.open_ready(id, &was).await?;
        result
    }

    /// Opens the account's folder and waits until its session is logged in.
    async fn open_ready(
        &self,
        id: &str,
        (api_id, api_hash): &(i32, String),
    ) -> Result<i32, String> {
        let client_id = self.open_folder(id, *api_id, api_hash).await?;
        let phase = self
            .wait_until(client_id, OPEN_TIMEOUT, |_, phase| {
                matches!(
                    phase,
                    Phase::Ready | Phase::WaitPhone | Phase::Closed | Phase::Failed(_)
                )
            })
            .await?;
        if phase != Phase::Ready {
            return Err("The session is not logged in.".into());
        }
        self.push_ready(id, client_id).await;
        Ok(client_id)
    }
}

/// Holds an account's place in `Shared::cloning`.
struct Cloning<'a> {
    client: &'a Client,
    id: String,
}

impl Drop for Cloning<'_> {
    fn drop(&mut self) {
        let mut cloning = self.client.shared.cloning.lock().expect("cloning");
        cloning.remove(&self.id);
    }
}

/// Holds an account's place in `Shared::switching`.
struct Switching<'a> {
    client: &'a Client,
    id: String,
}

impl<'a> Switching<'a> {
    fn start(client: &'a Client, id: &str) -> Self {
        let mut switching = client.shared.switching.lock().expect("switching");
        switching.insert(id.to_owned());
        Self {
            client,
            id: id.to_owned(),
        }
    }
}

impl Drop for Switching<'_> {
    fn drop(&mut self) {
        let mut switching = self.client.shared.switching.lock().expect("switching");
        switching.remove(&self.id);
    }
}

// What follows runs under `rt::blocking`.

/// Copies [`KEPT`] from the old session's folder to the new one's.
pub(crate) fn carry_over(from: &Path, to: &Path) -> Result<(), String> {
    let copy = || -> std::io::Result<()> {
        for name in KEPT {
            let (source, target) = (from.join(name), to.join(name));
            if target.is_dir() {
                std::fs::remove_dir_all(&target)?;
            }
            if source.exists() {
                copy_all(&source, &target)?;
            }
        }
        Ok(())
    };
    copy().map_err(|_| "could not copy what the app keeps for the account".to_owned())
}

fn copy_all(from: &Path, to: &Path) -> std::io::Result<()> {
    if !from.is_dir() {
        return std::fs::copy(from, to).map(|_| ());
    }
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        copy_all(&entry.path(), &to.join(entry.file_name()))?;
    }
    Ok(())
}

/// The account's folder aside, the clone's in its place. Answers where the
/// old one is.
fn swap(root: &Path, id: &str, stamp: u64) -> Result<PathBuf, String> {
    let failed = |_| "could not move the account's folder".to_owned();
    let folder = root.join(id);
    let mut stamp = stamp;
    let mut aside = root.join(format!("{id}{BEFORE}{stamp}"));
    while aside.exists() {
        stamp += 1;
        aside = root.join(format!("{id}{BEFORE}{stamp}"));
    }
    std::fs::rename(&folder, &aside).map_err(failed)?;
    if let Err(error) = std::fs::rename(root.join(clone_key(id)), &folder) {
        std::fs::rename(&aside, &folder).map_err(failed)?;
        return Err(failed(error));
    }
    Ok(aside)
}

fn swap_back(root: &Path, id: &str, aside: &Path) -> Result<(), String> {
    let folder = root.join(id);
    std::fs::rename(&folder, root.join(clone_key(id)))
        .and_then(|()| std::fs::rename(aside, &folder))
        .map_err(|_| "could not put the account's folder back".to_owned())
}

/// Puts back the folder of every account a switch left without one.
pub(crate) fn recover(root: &Path) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    // The newest of an account's old folders: the switch that was cut off.
    let mut newest = std::collections::BTreeMap::<String, (u64, PathBuf)>::new();
    for entry in entries.flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let Some((id, stamp)) = name.split_once(BEFORE) else {
            continue;
        };
        let Ok(stamp) = stamp.parse::<u64>() else {
            continue;
        };
        if valid_account_id(id).is_err() || root.join(id).exists() {
            continue;
        }
        let kept = newest.entry(id.to_owned()).or_default();
        if stamp >= kept.0 {
            *kept = (stamp, entry.path());
        }
    }
    for (id, (_, aside)) in newest {
        // Without the clone the account was logged out after a finished
        // switch, and stays so.
        if root.join(clone_key(&id)).is_dir() {
            let _ = std::fs::rename(aside, root.join(id));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    fn root(name: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("crm-chat-clone-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    fn put(path: PathBuf, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn text(path: PathBuf) -> String {
        std::fs::read_to_string(path).unwrap_or_default()
    }

    #[test]
    fn each_code_is_approved_once_and_a_fresh_one_again() {
        let qr = |link: &str| Phase::WaitQr(link.into());
        assert_eq!(next(&Phase::WaitPhone, &[]), Next::Request);
        assert_eq!(next(&qr("1"), &[]), Next::Approve("1".into()));
        let mut approved = vec!["1".to_owned()];
        assert_eq!(next(&qr("1"), &approved), Next::Wait);
        assert_eq!(next(&qr("2"), &approved), Next::Approve("2".into()));
        approved.extend(["2".to_owned(), "3".to_owned()]);
        assert!(matches!(next(&qr("4"), &approved), Next::Fail(_)));
        assert_eq!(
            next(&Phase::WaitPassword("pet".into()), &approved),
            Next::Password("pet".into())
        );
        assert_eq!(next(&Phase::Ready, &approved), Next::Done);
        assert!(matches!(next(&Phase::Closed, &[]), Next::Fail(_)));
        assert!(code_ran_out("AUTH_TOKEN_EXPIRED"));
        assert!(!code_ran_out("FLOOD_WAIT_30"));
    }

    /// Telegram as far as a clone's login sees it.
    struct Fake {
        phase: Mutex<Phase>,
        asked: Mutex<Vec<String>>,
        /// Codes whose approval comes too late.
        expired: usize,
        password: Option<&'static str>,
    }

    impl Fake {
        fn new(expired: usize, password: Option<&'static str>) -> Self {
            Self {
                phase: Mutex::new(Phase::WaitPhone),
                asked: Mutex::default(),
                expired,
                password,
            }
        }

        fn asked(&self) -> Vec<String> {
            self.asked.lock().unwrap().clone()
        }

        fn go(&self, phase: Phase) {
            *self.phase.lock().unwrap() = phase;
        }
    }

    impl Sessions for Fake {
        fn phase(&self) -> Phase {
            self.phase.lock().unwrap().clone()
        }

        async fn changed(&self, seen: &Phase, _: Duration) -> Result<(), String> {
            if self.phase() == *seen {
                return Err("nothing more comes".into());
            }
            Ok(())
        }

        async fn request(&self) -> Result<(), String> {
            self.asked.lock().unwrap().push("request".into());
            self.go(Phase::WaitQr("code-1".into()));
            Ok(())
        }

        async fn confirm(&self, link: &str) -> Result<(), String> {
            self.asked.lock().unwrap().push(link.into());
            let number: usize = link["code-".len()..].parse().unwrap();
            if number <= self.expired {
                self.go(Phase::WaitQr(format!("code-{}", number + 1)));
                return Err("AUTH_TOKEN_EXPIRED".into());
            }
            self.go(match self.password {
                Some(_) => Phase::WaitPassword("first pet".into()),
                None => Phase::Ready,
            });
            Ok(())
        }

        async fn check(&self, password: &str) -> Result<(), String> {
            if Some(password) != self.password {
                return Err("PASSWORD_HASH_INVALID".into());
            }
            self.go(Phase::Ready);
            Ok(())
        }
    }

    #[tokio::test]
    async fn a_plain_account_needs_only_the_approval() {
        let telegram = Fake::new(0, None);
        assert_eq!(approve(&telegram).await, Ok(Reached::LoggedIn));
        assert_eq!(telegram.asked(), ["request", "code-1"]);
    }

    #[tokio::test]
    async fn an_expired_code_is_followed_by_the_fresh_one() {
        let telegram = Fake::new(1, None);
        assert_eq!(approve(&telegram).await, Ok(Reached::LoggedIn));
        assert_eq!(telegram.asked(), ["request", "code-1", "code-2"]);
        // Not for ever.
        let telegram = Fake::new(9, None);
        assert!(approve(&telegram).await.is_err());
        assert_eq!(telegram.asked().len(), 1 + MOST_CODES);
    }

    #[tokio::test]
    async fn a_wrong_password_leaves_the_login_waiting_for_the_right_one() {
        let telegram = Fake::new(0, Some("right"));
        let waits = Ok(Reached::Password("first pet".into()));
        assert_eq!(approve(&telegram).await, waits);
        for _ in 0..2 {
            assert_eq!(
                answer(&telegram, "wrong").await,
                Err("PASSWORD_HASH_INVALID".into())
            );
            assert_eq!(telegram.phase(), Phase::WaitPassword("first pet".into()));
        }
        // Begun again meanwhile (the page was reloaded): it still waits, and
        // no second code is asked for.
        assert_eq!(approve(&telegram).await, waits);
        assert_eq!(telegram.asked(), ["request", "code-1"]);
        assert_eq!(answer(&telegram, "right").await, Ok(Ok(Reached::LoggedIn)));
    }

    #[tokio::test]
    async fn a_code_by_phone_is_never_asked_for() {
        let telegram = Fake::new(0, None);
        telegram.go(Phase::WaitCode);
        assert!(approve(&telegram).await.is_err());
        assert!(telegram.asked().is_empty());
    }

    #[test]
    fn the_new_session_takes_the_folder_and_what_the_app_keeps() {
        let root = root("swap");
        put(root.join("a/td.binlog"), "old");
        put(root.join("a/history/files/1.bin"), "deleted photo");
        put(root.join("a/push.json"), "{}");
        put(root.join("a/push_receiver"), "7");
        put(root.join("a.clone/td.binlog"), "new");
        // Left by an earlier try.
        put(root.join("a.clone/history/stale.json"), "stale");
        carry_over(&root.join("a"), &root.join("a.clone")).unwrap();
        let aside = swap(&root, "a", 5).unwrap();
        assert_eq!(text(root.join("a/td.binlog")), "new");
        assert_eq!(text(root.join("a/history/files/1.bin")), "deleted photo");
        assert!(!root.join("a/history/stale.json").exists());
        assert_eq!(text(root.join("a/push.json")), "{}");
        // The receiver id is the old session's own.
        assert!(!root.join("a/push_receiver").exists());
        // The old session is whole.
        assert_eq!(aside, root.join("a.before-5"));
        assert_eq!(text(aside.join("td.binlog")), "old");
        assert_eq!(text(aside.join("history/files/1.bin")), "deleted photo");
        // The new one did not open: back as it was.
        swap_back(&root, "a", &aside).unwrap();
        assert_eq!(text(root.join("a/td.binlog")), "old");
        assert_eq!(text(root.join("a.clone/td.binlog")), "new");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_failed_swap_leaves_the_account_its_folder() {
        let root = root("failed");
        put(root.join("a/td.binlog"), "old");
        assert!(swap(&root, "a", 5).is_err());
        assert_eq!(text(root.join("a/td.binlog")), "old");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_switch_cut_off_between_the_renames_is_undone_at_start() {
        let root = root("recover");
        put(root.join("a.before-3/td.binlog"), "older");
        put(root.join("a.before-10/td.binlog"), "old");
        put(root.join("a.clone/td.binlog"), "new");
        // Switched, then logged out: it does not come back.
        put(root.join("b.before-3/td.binlog"), "gone");
        // Switched, and in use.
        put(root.join("c.before-3/td.binlog"), "old");
        put(root.join("c/td.binlog"), "new");
        recover(&root);
        assert_eq!(text(root.join("a/td.binlog")), "old");
        assert!(!root.join("b").exists());
        assert_eq!(text(root.join("c/td.binlog")), "new");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_folders_of_a_switch_are_no_accounts() {
        assert!(valid_account_id(&clone_key("a")).is_err());
        assert!(valid_account_id("a.before-5").is_err());
    }
}
