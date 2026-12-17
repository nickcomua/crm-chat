//! The restore from end to end: what stands between the person's press and
//! old messages in the chat. The rules at the top of `backup/mod.rs` are
//! kept here.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use wacore_libsignal::protocol::PrivateKey;

use super::archive::{Archive, Unread};
use super::epochs;
use super::opaque::{Login, OpaqueError};
use super::requests::{code, Found, Page, Service, VaultInit};
use super::secret::RecoveryCode;
use super::state::Saved;
use super::vault::{self, Vault};
use super::{enrol, BackupError, Secret, KEEP_ATTEMPTS, LIVE};
use crate::diag::diag;
use crate::e2ee::history::{History, Reach};
use crate::e2ee::store::StoredKeyPair;
use crate::types::{ChatId, HistoryCursor};

/// Messages asked for at a time.
const PAGE: usize = 40;
/// How many pages in a row may bring nothing to show (unsent messages,
/// events) before the person has to ask again.
const EMPTY_PAGES: usize = 20;
const PAUSE: Duration = Duration::from_secs(30);

/// Where this device stands with the backup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// The switch is off: restoring is not offered.
    Off,
    /// Not restored.
    None,
    /// Adding this device was begun, and its answer never came.
    Unfinished,
    /// Older messages come as they are asked for.
    Ready,
}

/// What can be known of the backup without opening it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    /// It can be opened with a PIN.
    pub pin: bool,
    /// How many PIN attempts are left, when Messenger says so.
    pub attempts: Option<u32>,
}

impl Status {
    /// Why a PIN would not be sent, if it would not.
    pub fn pin_refusal(&self) -> Option<BackupError> {
        match self.attempts {
            _ if !self.pin => Some(BackupError::NoPin),
            None => Some(BackupError::AttemptsUnknown),
            Some(left) if left <= KEEP_ATTEMPTS => Some(BackupError::FewAttempts(left)),
            Some(_) => None,
        }
    }
}

/// How the person opens the backup.
#[derive(Debug)]
pub enum Method {
    Code(Secret),
    /// Uses a PIN attempt, also when the PIN is right.
    Pin(Secret),
    /// Sends the request of an unfinished restore once more.
    Finish,
}

/// This account's backup, as this device keeps it in the account's
/// directory.
pub(crate) struct Backup {
    dir: PathBuf,
    roots: &'static [&'static str],
    /// One page is fetched at a time. After a failed one: when, and why.
    paging: tokio::sync::Mutex<Option<(Instant, BackupError)>>,
    /// How long a failed page is not asked for again, however often the
    /// person scrolls up.
    pub(super) pause: Duration,
}

/// The directories a restore is running for. Not in [`Backup`]: a new
/// connection makes a new one, while a restore may still run in the old.
static RUNNING: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

fn running() -> MutexGuard<'static, Option<HashSet<PathBuf>>> {
    RUNNING.lock().unwrap_or_else(|poison| poison.into_inner())
}

struct Running(PathBuf);

impl Running {
    fn start(dir: &Path) -> Result<Self, BackupError> {
        if !running().get_or_insert_default().insert(dir.to_owned()) {
            return Err(BackupError::Busy);
        }
        Ok(Self(dir.to_owned()))
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        running().get_or_insert_default().remove(&self.0);
    }
}

/// The device whose messages `dir` can be filled with, when there is one.
pub(crate) fn ready_device(dir: &Path) -> Option<String> {
    ready(dir).map(|saved| saved.device.id)
}

fn ready(dir: &Path) -> Option<Saved> {
    if !(LIVE || cfg!(test)) {
        return None;
    }
    Saved::load(dir).filter(|saved| saved.pending.is_none() && !saved.device.id.is_empty())
}

impl Backup {
    pub fn new(dir: &Path) -> Self {
        Self {
            dir: dir.to_owned(),
            roots: vault::ROOTS,
            paging: tokio::sync::Mutex::new(None),
            pause: PAUSE,
        }
    }

    #[cfg(test)]
    pub fn with_roots(dir: &Path, roots: &'static [&'static str]) -> Self {
        Self {
            roots,
            pause: Duration::ZERO,
            ..Self::new(dir)
        }
    }

    /// Asks nobody.
    pub fn standing(&self) -> Standing {
        if !(LIVE || cfg!(test)) {
            return Standing::Off;
        }
        match Saved::load(&self.dir) {
            None => Standing::None,
            Some(saved) if saved.pending.is_some() => Standing::Unfinished,
            Some(_) => Standing::Ready,
        }
    }

    /// Asks Messenger whether there is a backup and a PIN, and how many
    /// attempts it has left. Changes nothing and uses no attempt.
    pub async fn check(&self, service: &Service<'_>) -> Result<Status, BackupError> {
        let found = find(service).await?;
        let Some(pin_id) = found.pin_id() else {
            return Ok(Status {
                pin: false,
                attempts: None,
            });
        };
        let init = service.vault_init(pin_id).await?.unwrap_or_default();
        Ok(status(&init))
    }

    /// Opens the backup and adds this device to it. One call is one
    /// attempt: nothing is sent twice.
    pub async fn restore(
        &self,
        service: &Service<'_>,
        identity: &StoredKeyPair,
        method: Method,
    ) -> Result<(), BackupError> {
        let _running = Running::start(&self.dir)?;
        let done = self.restore_once(service, identity, method).await;
        match &done {
            Ok(()) => diag!("backup: this device was added"),
            Err(error) => diag!("backup: not restored: {}", kind(error)),
        }
        done
    }

    async fn restore_once(
        &self,
        service: &Service<'_>,
        identity: &StoredKeyPair,
        method: Method,
    ) -> Result<(), BackupError> {
        // Whatever can be refused is refused before anything is sent.
        let saved = Saved::load(&self.dir);
        if saved.as_ref().is_some_and(|saved| saved.pending.is_none()) {
            return Ok(());
        }
        if service.registration_id.is_none() {
            diag!("backup: the messages page has no session id");
            return Err(BackupError::Answer);
        }
        match method {
            Method::Finish => {
                let saved = saved.ok_or(BackupError::NothingToFinish)?;
                self.add(service, saved).await
            }
            Method::Code(secret) => {
                let code = secret.code()?;
                let found = find(service).await?;
                self.open(service, identity, &found, &code).await
            }
            Method::Pin(secret) => {
                let pin = secret.pin()?;
                drop(secret);
                let found = find(service).await?;
                let code = self.log_in(service, &found, &pin).await?;
                drop(pin);
                self.open(service, identity, &found, &code).await
            }
        }
    }

    /// The PIN's login, for the recovery code.
    async fn log_in(
        &self,
        service: &Service<'_>,
        found: &Found,
        pin: &[u8],
    ) -> Result<RecoveryCode, BackupError> {
        let pin_id = found.pin_id().ok_or(BackupError::NoPin)?;
        let init = service.vault_init(pin_id).await?.unwrap_or_default();
        let status = status(&init);
        if let Some(refusal) = status.pin_refusal() {
            return Err(refusal);
        }
        let vault =
            Vault::check(self.roots, &init).map_err(|_| BackupError::VaultUnverified)?;

        // From here on an attempt may be gone, whatever happens.
        let login = Login::begin(pin);
        let answer = service
            .vault_begin(pin_id, login.message())
            .await
            .map_err(|_| BackupError::PinInterrupted)?
            .ok_or(BackupError::PinInterrupted)?;
        let message = &answer.base64url_encoded_opaque_l2;
        vault
            .signed(message, &answer.base64url_encoded_opaque_l2_sig)
            .map_err(|_| BackupError::AnswerUnverified)?;
        let finished = login.finish(message).map_err(|error| match error {
            OpaqueError::WrongPin => {
                BackupError::WrongPin(status.attempts.map(|left| left.saturating_sub(1)))
            }
            OpaqueError::Answer => BackupError::AnswerUnverified,
        })?;
        let answer = service
            .vault_finish(pin_id, &finished.message)
            .await
            .map_err(|_| BackupError::PinInterrupted)?
            .unwrap_or_default();
        if !answer.login_success {
            let left = answer.attempts();
            let attempts = left.map_or("unknown".to_owned(), |left| left.to_string());
            let code = code(&answer.vesta_error_code);
            diag!("backup: the vault ended the login: {code}, attempts left: {attempts}");
            return Err(BackupError::PinInterrupted);
        }
        vault::recovery_code(&finished, &answer.base64url_encoded_login_payload)
            .map_err(|_| BackupError::AnswerUnverified)
    }

    /// Opens the backup with the code, and adds this device to it.
    async fn open(
        &self,
        service: &Service<'_>,
        identity: &StoredKeyPair,
        found: &Found,
        code: &RecoveryCode,
    ) -> Result<(), BackupError> {
        let owner = found.owner(&service.graphql.tokens().user_id);
        let virtual_device = code.virtual_device(owner);
        let info = service
            .virtual_device(owner, &virtual_device.id)
            .await?
            .ok_or(BackupError::CodeRefused)?;
        let registration_id = service.registration_id.unwrap_or_default();
        let saved = enrol::prepare(&virtual_device, &info, &found.id, registration_id, identity)
            .map_err(|_| BackupError::CodeDoesNotOpen)?;
        // The keys first: once the server knows the device, they must not
        // be lost.
        saved.save(&self.dir)?;
        self.add(service, saved).await
    }

    async fn add(&self, service: &Service<'_>, mut saved: Saved) -> Result<(), BackupError> {
        let Some(pending) = &saved.pending else {
            return Ok(());
        };
        match service.add_device(pending).await {
            Ok(id) => {
                saved.device.id = id;
                saved.pending = None;
                saved.save(&self.dir)
            }
            Err(BackupError::DeviceRefused) => {
                Saved::forget(&self.dir);
                Err(BackupError::DeviceRefused)
            }
            // The server may have added it: `Finish` asks again with the
            // same request.
            Err(BackupError::Off) => Err(BackupError::Off),
            Err(_) => Err(BackupError::Unfinished),
        }
    }

    /// Brings messages of a chat older than `before` from the backup into
    /// `history`, until there is at least one or the backup has no more.
    /// Does nothing when the backup was not restored.
    pub async fn older(
        &self,
        service: &Service<'_>,
        history: &Mutex<History>,
        chat: &ChatId,
        before: Option<&HistoryCursor>,
    ) -> Result<(), BackupError> {
        let Some(peer) = chat.encrypted_user() else {
            return Ok(());
        };
        let mut failed = self.paging.lock().await;
        if let Some((at, error)) = &*failed {
            if at.elapsed() < self.pause {
                return Err(error.clone());
            }
        }
        let done = self.fetch(service, history, chat, peer, before).await;
        *failed = match &done {
            Ok(()) | Err(BackupError::Gone) => None,
            Err(error) => Some((Instant::now(), error.clone())),
        };
        done
    }

    async fn fetch(
        &self,
        service: &Service<'_>,
        history: &Mutex<History>,
        chat: &ChatId,
        peer: &str,
        before: Option<&HistoryCursor>,
    ) -> Result<(), BackupError> {
        let history = || history.lock().unwrap_or_else(|poison| poison.into_inner());
        for _ in 0..EMPTY_PAGES {
            let Some(saved) = ready(&self.dir) else {
                return Ok(());
            };
            let device = &saved.device;
            let (reach, oldest) = {
                let history = history();
                let here = !history.page(chat, before, 1).messages.is_empty();
                let reach = history.reach(chat, &device.id);
                if here || reach.done {
                    return Ok(());
                }
                (reach, history.oldest_ms(chat))
            };
            // Messages that came live have whole seconds: the first page
            // starts behind the second of the oldest.
            let second = oldest.filter(|at| reach.before_ms.is_none() && at % 1000 == 0);
            let asked = reach
                .before_ms
                .or(second.map(|at| at + 999))
                .or(oldest)
                .unwrap_or_else(|| (crate::meta::cookies::unix_now() + 60) * 1000);
            let page = service.page(device, peer, asked, PAGE).await?;
            let next = self.next_reach(&saved, &page, asked)?;
            let saved = self.extend(saved, &page)?;
            let archive = Archive {
                epochs: &saved.device.epochs,
                me: &service.graphql.tokens().user_id,
                chat,
                peer,
            };
            let (mut messages, unread) = archive.read(&page, asked);
            if unread != Unread::default() {
                let (messages, additions) = (unread.messages, unread.additions);
                diag!("backup: not read: {messages} messages, {additions} changes to messages");
            }
            // One sent in that second before the oldest goes before it.
            if let Some(second) = second {
                for message in &mut messages {
                    if message.timestamp_ms > second {
                        message.timestamp_ms = second;
                    }
                }
            }
            history().restore(chat, &saved.device.id, messages, next);
        }
        let reach = ready(&self.dir).map(|saved| history().reach(chat, &saved.device.id));
        let here = !history().page(chat, before, 1).messages.is_empty();
        if here || reach.is_none_or(|reach| reach.done) {
            return Ok(());
        }
        diag!("backup: many pages had nothing to show");
        Err(BackupError::Answer)
    }

    /// Where the page after `page` starts; an error when `page` is not one
    /// to read.
    fn next_reach(&self, saved: &Saved, page: &Page, asked: i64) -> Result<Reach, BackupError> {
        let another = !page.backup_id.is_empty() && page.backup_id != saved.device.backup_id;
        if page.should_delete_mailbox || another {
            diag!("backup: it is gone, or another one");
            Saved::forget(&self.dir);
            return Err(BackupError::Gone);
        }
        if page.thread_not_found {
            return Ok(Reach {
                before_ms: Some(asked),
                done: true,
            });
        }
        if page.exception_string.is_some() {
            diag!("backup: older messages: the server failed at it");
            return Err(BackupError::Refused);
        }
        let range = page.message_range_info.as_ref();
        let more = range.and_then(|range| range.has_more_before);
        let next = range.and_then(|range| range.next_message_timestamp_ms_before);
        match (more, next) {
            (Some(false), next) => Ok(Reach {
                before_ms: next.or(Some(asked)),
                done: true,
            }),
            (Some(true), Some(next)) if next < asked => Ok(Reach {
                before_ms: Some(next),
                done: false,
            }),
            _ => {
                diag!("backup: older messages: no way on from this page");
                Err(BackupError::Answer)
            }
        }
    }

    /// Keeps the epochs that came with the page.
    fn extend(&self, mut saved: Saved, page: &Page) -> Result<Saved, BackupError> {
        let set = &page.epoch_derivation_set;
        if set.epoch_edges.is_empty() {
            return Ok(saved);
        }
        let key = PrivateKey::deserialize(&saved.device.storage_key.private);
        let key = key.map_err(|_| BackupError::Storage)?;
        epochs::extend(&mut saved.device.epochs, set, &key).map_err(|_| {
            diag!("backup: older messages: an epoch does not open");
            BackupError::Answer
        })?;
        saved.save(&self.dir)?;
        Ok(saved)
    }
}

async fn find(service: &Service<'_>) -> Result<Found, BackupError> {
    service.find().await?.ok_or(BackupError::NoBackup)
}

fn status(init: &VaultInit) -> Status {
    Status {
        pin: init.is_registered,
        attempts: init.attempts(),
    }
}

/// An error's kind, for the log.
fn kind(error: &BackupError) -> &'static str {
    match error {
        BackupError::Off => "switched off",
        BackupError::Busy => "already running",
        BackupError::NoBackup => "no backup",
        BackupError::NoPin => "no PIN",
        BackupError::PinShape => "not a PIN",
        BackupError::CodeShape => "not a recovery code",
        BackupError::AttemptsUnknown => "attempts not known",
        BackupError::FewAttempts(_) => "few attempts left",
        BackupError::WrongPin(_) => "wrong PIN",
        BackupError::VaultUnverified => "the vault is not vouched for",
        BackupError::AnswerUnverified => "the vault's answer does not verify",
        BackupError::PinInterrupted => "the login was interrupted",
        BackupError::CodeRefused => "the code has no device",
        BackupError::CodeDoesNotOpen => "the code does not open the backup",
        BackupError::DeviceRefused => "the device was refused",
        BackupError::Unfinished => "unfinished",
        BackupError::NothingToFinish => "nothing to finish",
        BackupError::Gone => "the backup is gone",
        BackupError::LoggedOut => "logged out",
        BackupError::Network => "network",
        BackupError::Answer => "unexpected answer",
        BackupError::Refused => "refused",
        BackupError::Storage => "storage",
    }
}
