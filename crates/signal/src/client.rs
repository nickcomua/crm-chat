//! An account's connection: presage, on a thread of its own.
//!
//! presage's futures stay on one thread, and unoptimised builds of Signal's
//! post-quantum code need a deep stack, so each account has a thread with
//! both. Calls hand it a job and wait for the answer.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;
use std::task::Poll;
use std::time::Duration;

use crm_chat_account_kit::model::{Chat, Message};
use crm_chat_account_kit::polls::Vote;
use crm_chat_account_kit::rooms::Invite;
use crm_chat_account_kit::{
    async_trait, Accounts, Client, DeleteScope, End, Far, Features, Hub, Identity, LoginDesk,
    OutFile, Outgoing, Protocol, Sent,
};
use crm_chat_core::{
    Activity, BioRule, ChatProfile, Contact, ContactMatch, DetailChange, DeviceList, EditRule,
    Entity, FolderRules, GroupRules, InviteLink, MediaKind, MemberFilter, MemberPage, MemberRight,
    MemberRole, Named, One, OwnDetails, Person, PersonAction, PhotoPage, Reach, Role, Sender,
    ServiceEvent, StickerPack, StickerSpec, Story, StoryAuthor, WriteRule,
};
use crm_chat_network::{Asked, Error, LoginKind, LoginMethod, Markup, Result};
use futures::future::{ready, Either, LocalBoxFuture};
use futures::stream::FuturesUnordered;
use futures::{Stream, StreamExt};
use presage::libsignal_service::configuration::SignalServers;
use presage::libsignal_service::content::{AttachmentPointerFlags, Content, ContentBody};
use presage::libsignal_service::groups_v2::Role as GroupRole;
use presage::libsignal_service::prelude::{
    AttachmentPointer, GroupMasterKey, GroupSecretParams, MessageSenderError, ProtobufMessage,
    ServiceError, Uuid,
};
use presage::libsignal_service::proto::group_change::Actions;
use presage::libsignal_service::proto::{
    data_message, receipt_message, sync_message, typing_message, BodyRange, DataMessage,
    EditMessage, GroupContextV2, ReceiptMessage, SyncMessage, TypingMessage,
};
use presage::libsignal_service::protocol::{Aci, ServiceId};
use presage::libsignal_service::provisioning::ProvisioningError;
use presage::libsignal_service::sender::AttachmentSpec;
use presage::manager::Registered;
use presage::model::messages::Received;
use presage::store::{ContentsStore, Thread};
use presage::Manager;
use serde_json::json;
use tokio::sync::{mpsc, oneshot};
use tokio::time::Instant;

use crate::calls::{self, Call, Ring};
use crate::contacts;
use crate::convert::{
    self, chat_extra, chat_id, message_id, parse_id, pointer, quote, ranges, read, thread_of,
    whole, with_files, Fact, Place, BASE64,
};
use crate::erase;
use crate::fresh::Fresh;
use crate::groups::Groups;
use crate::history;
use crate::lines;
use crate::numbers;
use crate::own_username;
use crate::people;
use crate::phone::{self, Change};
use crate::pins;
use crate::polls;
use crate::profile::Change as ProfileChange;
use crate::sending;
use crate::stickers;
use crate::store::{Error as StoreError, SignalStore};
use crate::timer;
use crate::told;
use crate::usernames;

/// What presage keeps, in the account's directory.
const STORE: &str = "signal.db";
/// The name in the phone's list of linked devices.
const DEVICE: &str = "CRM Chat";
/// Unoptimised ML-KEM overflows a thread's usual 2 MB.
const STACK: usize = 32 * 1024 * 1024;
/// How long a QR code shows before the next, as in Signal's own app for
/// computers.
const CODE: Duration = Duration::from_secs(45);
/// How many are shown.
const CODES: usize = 10;
/// Signal's own limit for a file.
const UPLOAD_LIMIT: u64 = 100_000_000;
/// How often disappearing messages are looked at.
const SWEEP: Duration = Duration::from_secs(2);
/// How long presage may take to fetch a new person's profile.
pub(crate) const PROFILE_WAIT: Duration = Duration::from_secs(4);
/// How long until what the devices share is asked for again after a failure.
const LOOK_AGAIN: Duration = Duration::from_secs(300);
/// The longest that a connection is kept to finish a message, for a new key
/// and where nobody asks for it any more. What is dropped unseen, as from
/// somebody blocked, looks unfinished until then.
const OPENING: Duration = Duration::from_secs(60);
const STOPPING: Duration = Duration::from_secs(10);
/// How long a receipt may be on its way: a dead connection is noticed at the
/// second keep-alive without an answer.
const RECEIPT: Duration = Duration::from_secs(120);
/// How long between looks for files to fetch ahead (`timer.rs`).
const FETCH: Duration = Duration::from_secs(5);
/// The side of a Signal profile picture, as its apps crop it.
const AVATAR: i32 = 640;

static FEATURES: Features = Features {
    login: &[LoginKind::Qr],
    sendable: &[
        MediaKind::Photo,
        MediaKind::Video,
        MediaKind::Animation,
        MediaKind::Voice,
        MediaKind::Audio,
        MediaKind::Document,
        MediaKind::Sticker,
    ],
    upload_limit: Some(UPLOAD_LIMIT),
    markup: Markup::Signal,
    mentions: true,
    pin_messages: true,
    service_lines: true,
    album: timer::PARTS,
    forward: true,
    saved: true,
    edit: true,
    auto_delete: true,
    delete_chat: true,
    contacts: true,
    polls: true,
    groups: true,
    invites: true,
    link_hosts: &["signal.group", "sgnl:"],
    folders: true,
    related: true,
    person_notes: true,
    moderation: true,
    group_care: true,
    mute_for: true,
    who_reacted: true,
    // As Signal's own apps offer.
    timers: &[30, 300, 3_600, 28_800, 86_400, 604_800, 2_419_200],
    write_rules: true,
    stories: true,
    stickers: Some(StickerSpec::SIGNAL),
    view_once: true,
    delete: Some(DeleteScope::Everyone),
    typing: true,
    mute: true,
    archive: true,
    pin: true,
    mark_unread: true,
    private_sync: true,
    requests: true,
    read_receipts: true,
    delivery_receipts: true,
    people: true,
    match_contacts: true,
    photos: true,
    own_photos: true,
    devices: true,
    own_details: true,
    own_username: true,
    blocked_list: true,
    group_members: true,
    // "About"; the limit as Signal's apps have it (from memory).
    own_bio: Some(BioRule::line(140)),
    any_reaction: true,
    ..Features::NONE
};

/// The waits before what could not be sent, for nothing answered, is tried
/// again.
const AGAIN: [Duration; 3] = [
    Duration::from_secs(1),
    Duration::from_secs(3),
    Duration::from_secs(9),
];

pub(crate) type SignalError = presage::Error<StoreError>;
type SignalManager = Manager<SignalStore, Registered>;

/// Signal's accounts, each in a directory of `root`.
pub fn accounts(root: impl Into<PathBuf>) -> Accounts<Signal> {
    Accounts::new(root, Signal)
}

pub struct Signal;

/// An error as the page shows it.
pub(crate) fn say(error: &SignalError) -> Error {
    let service =
        match error {
            SignalError::ServiceError(error) => Some(error),
            SignalError::MessageSenderError(error) => match error.as_ref() {
                MessageSenderError::ServiceError(error) => Some(error),
                MessageSenderError::ProofRequired { .. } => return Error::new(
                    "Signal wants to know you are a person. Send a message from your phone first",
                ),
                MessageSenderError::NotFound { .. } => {
                    return Error::new("This person is not on Signal any more")
                }
                _ => None,
            },
            SignalError::UnknownGroup => {
                return Error::new("You are not in this group any more");
            }
            _ => None,
        };
    match service {
        Some(ServiceError::Unauthorized) => Error::new("This device is not linked any more"),
        Some(ServiceError::RateLimitExceeded { .. }) => {
            Error::new("Too many messages for now. Wait a while")
        }
        Some(ServiceError::ProofRequiredError(_)) => Error::new(
            "Signal wants to know you are a person. Send a message from your phone first",
        ),
        _ => Error::new(format!("Signal: {error}")),
    }
}

/// Whether a code only ran out: Signal closed the connection it waits on,
/// and nobody had scanned it.
fn ran_out(error: &SignalError) -> bool {
    matches!(
        error,
        SignalError::NoProvisioningMessageReceived
            | SignalError::ProvisioningError(
                ProvisioningError::MissingMessage | ProvisioningError::WsClosing
            )
    )
}

/// Why linking failed, as the login shows it.
fn not_linked(error: &SignalError) -> Error {
    let service = match error {
        SignalError::ServiceError(error)
        | SignalError::ProvisioningError(ProvisioningError::ServiceError(error)) => error,
        _ => return say(error),
    };
    match service {
        ServiceError::DeviceLimitReached { .. } => Error::new(
            "This account has as many linked devices as Signal allows. Unlink one on your phone first",
        ),
        ServiceError::RateLimitExceeded { .. } => {
            Error::new("Signal allows no more linking for now. Wait a while before the next try")
        }
        ServiceError::SendError { .. }
        | ServiceError::IO(_)
        | ServiceError::Timeout { .. }
        | ServiceError::WsError(_)
        | ServiceError::WsClosing { .. } => {
            Error::new("Signal cannot be reached. Check the connection, then try again")
        }
        _ => Error::new(format!("Signal did not link this device: {service}")),
    }
}

fn unlinked(error: &SignalError) -> bool {
    matches!(
        error,
        SignalError::ServiceError(ServiceError::Unauthorized) | SignalError::NotYetRegisteredError
    )
}

/// Whether nothing answered, as where there is no network; an answer that
/// refuses, or asks to wait, is something else.
fn unreached(error: &SignalError) -> bool {
    /// A system's error (no route, no such name, refused) below it all.
    fn below(error: &(dyn std::error::Error + 'static)) -> bool {
        std::iter::successors(Some(error), |error| error.source())
            .any(|error| error.is::<std::io::Error>())
    }
    let error = match error {
        SignalError::ServiceError(error) => error,
        SignalError::MessageSenderError(error) => match error.as_ref() {
            MessageSenderError::ServiceError(error) => error,
            _ => return false,
        },
        _ => return false,
    };
    match error {
        ServiceError::IO(_) | ServiceError::Timeout { .. } => true,
        ServiceError::WsError(error) => below(&**error),
        ServiceError::Http(error) => below(error),
        ServiceError::Grpc(error) => below(&**error),
        _ => false,
    }
}

/// The type a file goes out with. Signal has no mark for "as a file": its
/// apps show by the type alone, so a picture or video sent as a file has to
/// be of none they know.
fn sent_type(kind: MediaKind, mime: String) -> String {
    let shown = mime.starts_with("image/") || mime.starts_with("video/");
    if kind == MediaKind::Document && shown {
        return "application/octet-stream".to_owned();
    }
    mime
}

/// Runs `attempt` until something answers, after each of `waits` once more.
// The size of the library's own error.
#[allow(clippy::result_large_err)]
async fn again<T>(
    waits: &[Duration],
    mut attempt: impl AsyncFnMut() -> Result<T, SignalError>,
) -> Result<T, SignalError> {
    for wait in waits {
        match attempt().await {
            Err(error) if unreached(&error) => tokio::time::sleep(*wait).await,
            over => return over,
        }
    }
    attempt().await
}

/// Starts a thread presage can run on, and `main` on it.
fn thread<F>(main: impl FnOnce() -> F + Send + 'static) -> Result<()>
where
    F: Future<Output = ()> + 'static,
{
    std::thread::Builder::new()
        .name("signal".to_owned())
        .stack_size(STACK)
        .spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            match runtime {
                Ok(runtime) => {
                    tokio::task::LocalSet::new().block_on(&runtime, main());
                }
                Err(error) => tracing::error!("Signal's runtime did not start: {error}"),
            }
        })
        .map(drop)
        .map_err(|error| Error::new(format!("Signal could not start: {error}")))
}

fn gone<T>(_: T) -> Error {
    Error::new("Signal has stopped. Open the app again")
}

async fn link(dir: PathBuf, desk: LoginDesk) -> Result<Identity> {
    let store = SignalStore::open(&dir.join(STORE)).map_err(|e| Error::new(e.to_string()))?;
    // Each code has a connection of its own. One that was shown before still
    // counts until Signal closes it: a phone may have scanned it just now.
    let mut codes = FuturesUnordered::new();
    let mut left = CODES;
    loop {
        if left > 0 {
            left -= 1;
            let mut code = Box::pin(code(store.clone(), desk.clone()));
            // It empties the store at once, so nothing gets between that and
            // the look at `linking`. Then it waits for Signal.
            match futures::poll!(code.as_mut()) {
                Poll::Ready(done) => codes.push(Either::Left(ready(done))),
                Poll::Pending => codes.push(Either::Right(code)),
            }
        }
        let mut next = std::pin::pin!(tokio::time::sleep(CODE));
        while !codes.is_empty() {
            tokio::select! {
                Some((linked, shown)) = codes.next() => match linked {
                    Ok(manager) => return linked_as(&dir, manager).await,
                    // Any other failure is said: a phone that did scan must
                    // not be shown a new code without a word.
                    Err(error) if shown && ran_out(&error) => {}
                    Err(error) => return Err(not_linked(&error)),
                },
                () = &mut next, if left > 0 => {
                    if !store.linking() {
                        break;
                    }
                    // A phone has scanned one: no other code any more.
                    left = 0;
                }
            }
        }
        if left == 0 && codes.is_empty() {
            return Err(Error::new("The code was not scanned. Try again"));
        }
    }
}

/// Shows one code and waits for a phone to scan it. Also answers whether it
/// was shown.
async fn code(
    store: SignalStore,
    desk: LoginDesk,
) -> (std::result::Result<SignalManager, SignalError>, bool) {
    let (sender, link) = futures::channel::oneshot::channel();
    let linking = Box::pin(Manager::link_secondary_device(
        store,
        SignalServers::Production,
        DEVICE.to_owned(),
        sender,
    ));
    let show = async move {
        if let Ok(link) = link.await {
            desk.qr(history::asking(link).as_str());
            return true;
        }
        false
    };
    futures::future::join(linking, show).await
}

async fn linked_as(dir: &Path, mut manager: SignalManager) -> Result<Identity> {
    let data = manager.registration_data();
    let me = data.service_ids.aci;
    let number = data.phone_number.to_string();
    // Without it the account only begins empty.
    if let Some(key) = data.ephemeral_backup_key() {
        if let Err(error) = history::expect(dir, &key) {
            tracing::warn!("no older messages: {error}");
        }
    }
    let reach = Reach::default().with_number(&number);
    let profile = tokio::time::timeout(Duration::from_secs(15), manager.retrieve_profile()).await;
    let title = match profile {
        Ok(Ok(profile)) => profile.name.map(|name| name.to_string()),
        _ => None,
    };
    Ok(Identity {
        title: title.filter(|name| !name.is_empty()).unwrap_or(number),
        me: me.to_string(),
        reach,
    })
}

#[async_trait]
impl Protocol for Signal {
    /// Each login is a linked device of its own; the phone allows only a
    /// few.
    fn ends_replaced(&self) -> bool {
        true
    }

    fn network(&self) -> crm_chat_core::Network {
        crm_chat_core::Network::Signal
    }

    /// A group by its key's hash, a person by their ACI. One known by their
    /// number's id alone stays apart.
    fn one(&self, _: &str, chat: &Chat) -> Option<One> {
        if chat.group {
            One::group(&chat.id)
        } else {
            One::with(&chat.id)
        }
    }

    fn features(&self) -> &'static Features {
        &FEATURES
    }

    async fn login(&self, method: LoginMethod, desk: LoginDesk) -> Result<Identity> {
        if method != LoginMethod::Qr {
            return Err(Error::new("Signal links by QR code"));
        }
        let dir = desk.dir().to_owned();
        let (mut done, answer) = oneshot::channel();
        thread(move || async move {
            // Given up: the waiting side is gone.
            let linked = tokio::select! {
                linked = link(dir, desk) => Some(linked),
                () = done.closed() => None,
            };
            if let Some(linked) = linked {
                let _ = done.send(linked);
            }
        })?;
        answer.await.map_err(gone)?
    }

    async fn open(&self, dir: &Path, hub: Hub) -> Result<Arc<dyn Client>> {
        let store = SignalStore::open(&dir.join(STORE)).map_err(|e| Error::new(e.to_string()))?;
        let me: Uuid = hub
            .me()
            .parse()
            .map_err(|_| Error::new("The saved account cannot be read"))?;
        let (jobs, mut waiting) = mpsc::unbounded_channel::<Job>();
        let (dir, asked) = (dir.to_owned(), hub.clone());
        thread(move || async move {
            let worker = Rc::new(Worker::new(&dir, store, hub, me));
            while let Some(job) = waiting.recv().await {
                tokio::task::spawn_local(job(worker.clone()));
            }
        })?;
        Ok(Arc::new(SignalClient { hub: asked, jobs }))
    }
}

type Job = Box<dyn FnOnce(Rc<Worker>) -> LocalBoxFuture<'static, ()> + Send>;

struct SignalClient {
    hub: Hub,
    jobs: mpsc::UnboundedSender<Job>,
}

impl SignalClient {
    async fn share(&self, chat: &str, change: Change) -> Result<()> {
        let chat = chat.to_owned();
        self.on(move |worker| async move { worker.share(&chat, change).await })
            .await
    }

    /// Runs `work` on the account's thread, to its end even when nobody
    /// waits any more: half a send would be worse.
    async fn on<T, F>(&self, work: impl FnOnce(Rc<Worker>) -> F + Send + 'static) -> Result<T>
    where
        T: Send + 'static,
        F: Future<Output = Result<T>> + 'static,
    {
        let (done, answer) = oneshot::channel();
        let job: Job = Box::new(move |worker| {
            Box::pin(async move {
                let _ = done.send(work(worker).await);
            })
        });
        self.jobs.send(job).map_err(gone)?;
        answer.await.map_err(gone)?
    }
}

#[async_trait]
impl Client for SignalClient {
    async fn run(&self) -> End {
        let (mut done, answer) = oneshot::channel();
        let job: Job = Box::new(move |worker| {
            Box::pin(async move {
                if let Some(end) = worker.receive(done.closed()).await {
                    let _ = done.send(end);
                }
            })
        });
        if self.jobs.send(job).is_err() {
            return End::Refused("Signal has stopped. Open the app again".to_owned());
        }
        answer
            .await
            .unwrap_or_else(|_| End::Lost("Signal's thread stopped".to_owned()))
    }

    async fn send(&self, message: Outgoing) -> Result<Sent> {
        self.on(move |worker| async move { worker.send(message).await })
            .await
    }

    async fn read(&self, chat: &str, _newest: &Message, read: &[Message]) -> Result<()> {
        let (chat, read, asked) = (chat.to_owned(), read.to_vec(), self.hub.asked());
        self.on(move |worker| async move { worker.mark_read(&chat, &read, Some(asked)).await })
            .await
    }

    async fn read_privately(&self, chat: &str, _: &Message, read: &[Message]) -> Result<()> {
        let (chat, read) = (chat.to_owned(), read.to_vec());
        self.on(move |worker| async move { worker.mark_read(&chat, &read, None).await })
            .await
    }

    async fn react(&self, message: &Message, emoji: &str, add: bool) -> Result<()> {
        let (message, emoji) = (message.clone(), emoji.to_owned());
        self.on(move |worker| async move {
            let (time, author) = named(&message)?;
            let reaction = data_message::Reaction {
                emoji: Some(emoji),
                remove: Some(!add),
                target_author_aci: Some(author.to_string()),
                target_author_aci_binary: Some(author.as_bytes().to_vec()),
                target_sent_timestamp: Some(time),
            };
            let data = DataMessage {
                reaction: Some(reaction),
                ..Default::default()
            };
            worker.post(&message.chat, data).await.map(drop)
        })
        .await
    }

    async fn edit(&self, message: &Message, text: &str, entities: &[Entity]) -> Result<()> {
        let message = message.clone();
        let (text, ranges) = ranges(text, entities);
        self.on(move |worker| async move { worker.edit(&message, text, ranges).await })
            .await
    }

    /// A group's admin may.
    async fn may_delete_others(&self, chat: &str) -> Result<bool> {
        let chat = chat.to_owned();
        self.on(move |worker| async move {
            // Not in a group that this account has left.
            let rights = worker.rights(&worker.thread(&chat)?).await;
            Ok(rights.ok().flatten().is_some_and(|rights| rights.admin))
        })
        .await
    }

    async fn delete(&self, messages: &[Message], everyone: bool) -> Result<()> {
        let messages = messages.to_vec();
        self.on(move |worker| async move { worker.delete(&messages, everyone).await })
            .await
    }

    async fn set_muted(&self, chat: &str, muted: bool) -> Result<()> {
        self.share(chat, Change::Muted(if muted { i64::MAX } else { 0 }))
            .await
    }

    async fn mute_for(&self, chat: &str, seconds: u32) -> Result<()> {
        let until = chrono::Utc::now().timestamp_millis() + i64::from(seconds) * 1000;
        self.share(chat, Change::Muted(until)).await
    }

    async fn set_archived(&self, chat: &str, archived: bool) -> Result<()> {
        self.share(chat, Change::Archived(archived)).await
    }

    async fn set_pinned(&self, chat: &str, pinned: bool) -> Result<()> {
        self.share(chat, Change::Pinned(pinned)).await
    }

    async fn set_marked_unread(&self, chat: &str, unread: bool) -> Result<()> {
        self.share(chat, Change::Unread(unread)).await
    }

    async fn contacts(&self) -> Result<Vec<Contact>> {
        self.on(|worker| async move { worker.contacts() }).await
    }

    async fn contact_chat(&self, contact: &Contact) -> Result<Option<String>> {
        let contact = contact.clone();
        self.on(move |worker| async move { worker.contact_chat(&contact) })
            .await
    }

    /// Signal has no deleting of a chat for the others in it.
    async fn delete_chat(&self, chat: &str, _everyone: bool) -> Result<()> {
        let chat = chat.to_owned();
        self.on(move |worker| async move { worker.erase(&chat).await })
            .await
    }

    async fn saved_chat(&self) -> Result<String> {
        self.on(|worker| async move {
            let own = worker.own_chat()?;
            worker.hub.chat(&own.id, |chat| chat.quiet = false)?;
            Ok(own.id)
        })
        .await
    }

    async fn pin_message(&self, message: &Message, pinned: bool) -> Result<()> {
        let message = message.clone();
        self.on(move |worker| async move { worker.pin(&message, pinned).await })
            .await
    }

    async fn vote(&self, message: &Message, vote: &Vote) -> Result<()> {
        let (message, vote) = (message.clone(), vote.clone());
        self.on(move |worker| async move { worker.vote(&message, &vote).await })
            .await
    }

    async fn close_poll(&self, message: &Message) -> Result<()> {
        let message = message.clone();
        self.on(move |worker| async move { worker.end_poll(&message).await })
            .await
    }

    async fn set_timer(&self, chat: &str, after: u32) -> Result<()> {
        let chat = chat.to_owned();
        self.on(move |worker| async move { worker.set_timer(&chat, after).await })
            .await
    }

    async fn may_pin(&self, chat: &str) -> Result<bool> {
        let chat = chat.to_owned();
        self.on(move |worker| async move { worker.may_pin(&worker.thread(&chat)?).await })
            .await
    }

    async fn typing(&self, chat: &str, activity: Activity) -> Result<()> {
        let (chat, asked) = (chat.to_owned(), self.hub.asked());
        self.on(move |worker| async move { worker.typing(&chat, activity, asked).await })
            .await
    }

    async fn download(&self, source: &serde_json::Value) -> Result<Vec<u8>> {
        let source = source.clone();
        self.on(move |worker| async move { worker.download(&source, None).await })
            .await
    }

    async fn download_told(&self, source: &serde_json::Value, far: Far) -> Result<Vec<u8>> {
        let source = source.clone();
        self.on(move |worker| async move { worker.download(&source, Some(&far)).await })
            .await
    }

    async fn sticker_packs(&self) -> Result<Vec<StickerPack>> {
        self.on(move |worker| async move { worker.sticker_packs().await })
            .await
    }

    async fn sticker_pack(&self, set: &str) -> Result<StickerPack> {
        let set = set.to_owned();
        self.on(move |worker| async move { worker.sticker_pack(&set).await })
            .await
    }

    /// Packs have no names of their own to be found by: it is their link.
    async fn sticker_pack_named(&self, name: &str) -> Result<StickerPack> {
        self.sticker_pack(name).await
    }

    async fn set_sticker_pack_installed(&self, set: &str, installed: bool) -> Result<()> {
        let set = set.to_owned();
        self.on(move |worker| async move { worker.keep_pack(&set, installed).await })
            .await
    }

    async fn create_group(&self, title: &str, members: &[String]) -> Result<String> {
        let (title, members) = (title.to_owned(), members.to_vec());
        self.on(move |worker| async move { worker.new_group(&title, &members).await })
            .await
    }

    async fn leave_group(&self, chat: &str) -> Result<()> {
        let chat = chat.to_owned();
        self.on(move |worker| async move { worker.leave(worker.group_key(&chat)?).await })
            .await
    }

    async fn describe_group(&self, chat: &str, text: &str) -> Result<()> {
        let (chat, text) = (chat.to_owned(), text.to_owned());
        self.on(move |worker| async move { worker.describe_group(&chat, &text).await })
            .await
    }

    async fn add_member(&self, chat: &str, user: &str) -> Result<()> {
        let (chat, user) = (chat.to_owned(), user.to_owned());
        self.on(move |worker| async move { worker.add_member(&chat, &user).await })
            .await
    }

    async fn invite_link(&self, chat: &str) -> Result<String> {
        let chat = chat.to_owned();
        self.on(move |worker| async move { worker.invite_link(&chat).await })
            .await
    }

    async fn open_invite(&self, url: &str) -> Result<Option<Invite>> {
        let url = url.to_owned();
        self.on(move |worker| async move { worker.open_invite(&url).await })
            .await
    }

    async fn join_by_invite(&self, url: &str) -> Result<Option<String>> {
        let url = url.to_owned();
        self.on(move |worker| async move { worker.join_by_invite(&url).await })
            .await
    }

    async fn set_role(&self, chat: &str, user: &str, role: Role) -> Result<()> {
        let (chat, user) = (chat.to_owned(), user.to_owned());
        self.on(move |worker| async move { worker.set_role(&chat, &user, &role).await })
            .await
    }

    async fn group_rules(&self, chat: &str) -> Result<GroupRules> {
        let chat = chat.to_owned();
        self.on(move |worker| async move { worker.group_rules(&chat).await })
            .await
    }

    async fn set_refused(&self, chat: &str, refused: &[MemberRight]) -> Result<()> {
        let (chat, refused) = (chat.to_owned(), refused.to_vec());
        self.on(move |worker| async move { worker.set_refused(&chat, &refused).await })
            .await
    }

    async fn save_folder(&self, key: Option<&str>, rules: &FolderRules) -> Result<String> {
        let (key, rules) = (key.map(str::to_owned), rules.clone());
        self.on(move |worker| async move { worker.save_folder(key, rules).await })
            .await
    }

    async fn delete_folder(&self, key: &str) -> Result<()> {
        let key = key.to_owned();
        self.on(move |worker| async move { worker.delete_folder(&key).await })
            .await
    }

    async fn order_folders(&self, keys: &[String]) -> Result<()> {
        let keys = keys.to_vec();
        self.on(move |worker| async move { worker.order_folders(&keys).await })
            .await
    }

    async fn common_groups(&self, chat: &str) -> Result<Vec<String>> {
        let chat = chat.to_owned();
        self.on(move |worker| async move { worker.common_groups(&chat).await })
            .await
    }

    async fn person_note(&self, user: &str) -> Result<String> {
        let user = user.to_owned();
        self.on(move |worker| async move {
            let row = worker.contact(&user)?;
            Ok(phone::note(&worker.hub, &row.id))
        })
        .await
    }

    async fn set_person_note(&self, user: &str, text: &str) -> Result<()> {
        let (user, text) = (user.to_owned(), text.to_owned());
        self.on(move |worker| async move {
            let row = worker.contact(&user)?;
            worker.set_note(&row.id, &text).await
        })
        .await
    }

    async fn roster(&self, chat: &str, filter: MemberFilter) -> Result<Vec<(String, Role)>> {
        let chat = chat.to_owned();
        self.on(move |worker| async move { worker.roster(&chat, filter).await })
            .await
    }

    async fn own_role(&self, chat: &str) -> Result<Role> {
        let chat = chat.to_owned();
        self.on(move |worker| async move { worker.own_role(&chat).await })
            .await
    }

    async fn edit_rule(&self, chat: &str) -> Result<EditRule> {
        let chat = chat.to_owned();
        self.on(move |worker| async move { worker.edit_rule(&chat).await })
            .await
    }

    async fn set_title(&self, chat: &str, title: &str) -> Result<()> {
        let (chat, title) = (chat.to_owned(), title.to_owned());
        self.on(move |worker| async move { worker.set_title(&chat, &title).await })
            .await
    }

    async fn group_link(&self, chat: &str) -> Result<Option<InviteLink>> {
        let chat = chat.to_owned();
        self.on(move |worker| async move { worker.group_link(&chat).await })
            .await
    }

    async fn rule_link(&self, chat: &str, asks: bool) -> Result<InviteLink> {
        let chat = chat.to_owned();
        self.on(move |worker| async move { worker.rule_link(&chat, asks).await })
            .await
    }

    async fn renew_link(&self, chat: &str) -> Result<()> {
        let chat = chat.to_owned();
        self.on(move |worker| async move { worker.renew_link(&chat).await })
            .await
    }

    async fn join_asks(&self, chat: &str) -> Result<Vec<(String, i64)>> {
        let chat = chat.to_owned();
        self.on(move |worker| async move { worker.join_asks(&chat).await })
            .await
    }

    async fn answer_ask(&self, chat: &str, user: &str, accept: bool) -> Result<()> {
        let (chat, user) = (chat.to_owned(), user.to_owned());
        self.on(move |worker| async move { worker.answer_ask(&chat, &user, accept).await })
            .await
    }

    async fn write_rule(&self, chat: &str) -> Result<WriteRule> {
        let chat = chat.to_owned();
        self.on(move |worker| async move { worker.write_rule(&chat).await })
            .await
    }

    async fn story_authors(&self) -> Result<Vec<StoryAuthor>> {
        self.on(move |worker| async move { worker.story_authors().await })
            .await
    }

    async fn stories(&self, user: &str) -> Result<Vec<Story>> {
        let user = user.to_owned();
        self.on(move |worker| async move { worker.stories_of(&user).await })
            .await
    }

    async fn reply_to_story(&self, _user: &str, story: &str, text: &str) -> Result<Message> {
        let (story, text) = (story.to_owned(), text.trim().to_owned());
        if text.is_empty() {
            return Err(Error::new("There is nothing to send"));
        }
        self.on(move |worker| async move { worker.answer_story(&story, &text).await })
            .await
    }

    async fn react_to_story(&self, _user: &str, story: &str, emoji: &str) -> Result<()> {
        let (story, emoji) = (story.to_owned(), emoji.to_owned());
        self.on(move |worker| async move { worker.like_story(&story, &emoji).await })
            .await
    }

    async fn find_people(&self, query: &str) -> Result<Vec<Person>> {
        let query = query.to_owned();
        self.on(move |worker| async move {
            let mut found = worker.find_people(&query)?;
            if let Some(asked) = usernames::asked(&query) {
                if let Some(person) = worker.by_username(asked).await? {
                    found.retain(|known| known.user != person.user);
                    found.insert(0, person);
                }
            } else if found.is_empty() {
                match numbers::asked(&query) {
                    Some(numbers::Asked::Whole(number)) => {
                        found.push(worker.by_number(number).await?);
                    }
                    Some(numbers::Asked::NoCountry) => {
                        return Err(Error::new(
                            "Write the number with its country code, such as +380",
                        ));
                    }
                    None => {}
                }
            }
            Ok(found)
        })
        .await
    }

    async fn match_contacts(&self, contacts: &[Contact]) -> Result<Vec<ContactMatch>> {
        let contacts = contacts.to_vec();
        self.on(move |worker| async move { worker.match_contacts(&contacts) })
            .await
    }

    async fn person(&self, user: &str) -> Result<Person> {
        let user = user.to_owned();
        self.on(move |worker| async move {
            if let Ok(who) = worker.contact(&user)?.id.parse() {
                worker.look_at(who, PROFILE_WAIT).await;
            }
            let row = worker.contact(&user)?;
            let mut person = worker.person_of(&row);
            person.bio = worker.about(&user).await;
            Ok(person)
        })
        .await
    }

    async fn relate(&self, user: &str, action: PersonAction, _note: &str) -> Result<Person> {
        let user = user.to_owned();
        self.on(move |worker| async move {
            let row = worker.contact(&user)?;
            worker.relate(&row.id, action).await?;
            Ok(worker.person_of(&worker.contact(&user)?))
        })
        .await
    }

    async fn answer_request(&self, chat: &str, accept: bool) -> Result<()> {
        let chat = chat.to_owned();
        self.on(move |worker| async move { worker.answer(&chat, accept).await })
            .await
    }

    async fn members(&self, chat: &str) -> Result<Option<Vec<Sender>>> {
        let chat = chat.to_owned();
        self.on(move |worker| async move {
            let Thread::Group(key) = worker.thread(&chat)? else {
                return Ok(None);
            };
            let group = worker.store.group(key).await;
            let group = group.map_err(|error| Error::new(error.to_string()))?;
            let people = group.map(|group| {
                let ids = group.members.iter().map(|member| Uuid::from(member.aci));
                ids.filter(|id| *id != worker.me)
                    .map(|id| Sender {
                        id: format!("user:{id}"),
                        name: worker.hub.known_as(&id.to_string()).unwrap_or_default(),
                    })
                    .collect()
            });
            Ok(people)
        })
        .await
    }

    /// A group's description, from what this device keeps of the group.
    async fn profile(&self, chat: &str) -> Result<ChatProfile> {
        let chat = chat.to_owned();
        self.on(move |worker| async move {
            let Thread::Group(key) = worker.thread(&chat)? else {
                let common = worker.common_groups(&chat).await?.len();
                return Ok(ChatProfile {
                    common: i32::try_from(common).unwrap_or(i32::MAX),
                    ..ChatProfile::default()
                });
            };
            let group = worker.store.group(key).await;
            let group = group.map_err(|error| Error::new(error.to_string()))?;
            Ok(
                group.map_or_else(ChatProfile::default, |group| ChatProfile {
                    bio: group.description.unwrap_or_default(),
                    members: i32::try_from(group.members.len()).unwrap_or(i32::MAX),
                    ..ChatProfile::default()
                }),
            )
        })
        .await
    }

    /// Who is in a group, from what this device keeps of it.
    async fn group_members(&self, chat: &str, _from: Option<&str>) -> Result<MemberPage> {
        let chat = chat.to_owned();
        self.on(move |worker| async move {
            let Thread::Group(key) = worker.thread(&chat)? else {
                return Err(Error::new("This is not a group"));
            };
            let group = worker.store.group(key).await;
            let group = group.map_err(|error| Error::new(error.to_string()))?;
            let group =
                group.ok_or_else(|| Error::new("This device does not have the group yet"))?;
            let ids: Vec<String> = group
                .members
                .iter()
                .map(|member| member.aci.service_id_string())
                .collect();
            let mut members = worker.hub.members(&ids)?;
            for (member, of) in members.iter_mut().zip(&group.members) {
                if of.role == GroupRole::Administrator {
                    member.role = MemberRole::Admin;
                }
                // Those in this device's contacts can be opened and blocked
                // as anywhere else.
                if let Ok(row) = worker.contact(&member.person.user) {
                    member.person = worker.person_of(&row);
                }
            }
            Ok(MemberPage::whole(members))
        })
        .await
    }

    async fn own_bio(&self) -> Result<String> {
        self.on(|worker| async move {
            worker.look_at(worker.me, PROFILE_WAIT).await;
            let mut manager = worker.manager().await.map_err(|e| say(&e))?;
            let own = Box::pin(manager.retrieve_profile()).await;
            let own = own.map_err(|error| say(&error))?;
            Ok(people::about(own.about, own.about_emoji))
        })
        .await
    }

    async fn set_own_bio(&self, text: &str) -> Result<()> {
        let text = text.to_owned();
        self.on(move |worker| async move {
            worker.look_at(worker.me, PROFILE_WAIT).await;
            let mut manager = worker.manager().await.map_err(|e| say(&e))?;
            let own = Box::pin(manager.retrieve_profile()).await;
            let own = own.map_err(|error| say(&error))?;
            let (about, emoji) = people::apart(&text, own.about_emoji.as_deref());
            let change = ProfileChange::About(about, emoji);
            worker.change_profile(change).await
        })
        .await
    }

    async fn user_of_chat(&self, chat: &str) -> Result<Option<String>> {
        let chat = chat.to_owned();
        self.on(move |worker| async move {
            let row = worker.hub.find_chat(&chat)?;
            Ok(row
                .filter(|row| people::is_contact(row) && row.id != worker.hub.me())
                .map(|row| row.id))
        })
        .await
    }

    /// Also of someone this device only knows by their id, as one is met in a
    /// group: Signal needs no more to write to them.
    async fn person_chat(&self, user: &str) -> Result<String> {
        let user = user.to_owned();
        self.on(move |worker| async move {
            if let Ok(who) = user.parse::<Uuid>() {
                worker.open_chat(&Thread::Contact(Aci::from(who).into()))?;
            }
            let row = worker.contact(&user)?;
            worker.hub.chat(&row.id, |chat| chat.quiet = false)?;
            Ok(row.id)
        })
        .await
    }

    async fn profile_photos(&self, user: &str, from: Option<&str>) -> Result<PhotoPage> {
        if from.is_some() {
            return Ok(PhotoPage::default());
        }
        let user = user.to_owned();
        self.on(move |worker| async move {
            let id = worker.contact(&user)?.id;
            worker.pictures_now(&id).await
        })
        .await
    }

    async fn chat_photos(&self, chat: &str, from: Option<&str>) -> Result<PhotoPage> {
        if from.is_some() {
            return Ok(PhotoPage::default());
        }
        let chat = chat.to_owned();
        self.on(move |worker| async move { worker.pictures_now(&chat).await })
            .await
    }

    async fn add_own_photo(&self, photo: OutFile) -> Result<PhotoPage> {
        self.on(move |worker| async move { worker.change_picture(Some(photo.bytes)).await })
            .await
    }

    /// There is only the one.
    async fn delete_own_photo(&self, _photo: &str) -> Result<PhotoPage> {
        self.on(|worker| async move { worker.change_picture(None).await })
            .await
    }

    async fn add_chat_photo(&self, chat: &str, photo: OutFile) -> Result<PhotoPage> {
        let chat = chat.to_owned();
        self.on(move |worker| async move {
            let picture = Some(photo.bytes);
            worker.change_group_picture(&chat, picture).await?;
            worker.pictures(&chat)
        })
        .await
    }

    async fn delete_chat_photo(&self, chat: &str, _photo: &str) -> Result<PhotoPage> {
        let chat = chat.to_owned();
        self.on(move |worker| async move {
            worker.change_group_picture(&chat, None).await?;
            worker.pictures(&chat)
        })
        .await
    }

    async fn devices(&self) -> Result<DeviceList> {
        self.on(|worker| async move { worker.devices().await })
            .await
    }

    async fn own_details(&self) -> Result<OwnDetails> {
        self.on(|worker| async move { worker.own_details().await })
            .await
    }

    async fn change_details(&self, change: DetailChange) -> Result<OwnDetails> {
        self.on(move |worker| async move { worker.change_details(change).await })
            .await
    }

    async fn blocked(&self) -> Result<Vec<Named>> {
        self.on(|worker| async move { worker.blocked() }).await
    }

    async fn logout(&self) -> Result<()> {
        self.on(|worker| async move {
            let manager = worker.manager().await.map_err(|e| say(&e))?;
            manager.unlink_self().await.map_err(|e| say(&e))
        })
        .await
    }
}

/// When and by whom `message` was sent.
pub(crate) fn named(message: &Message) -> Result<(u64, Uuid)> {
    parse_id(whole(&message.id)).ok_or_else(|| Error::new("Signal does not know this message"))
}

/// The version of Signal's apps that a message with mentions asks for, as
/// theirs do: an older one says it cannot show it.
fn needs(ranges: &[BodyRange]) -> Option<u32> {
    use presage::libsignal_service::proto::body_range::AssociatedValue;
    ranges
        .iter()
        .any(|range| {
            matches!(
                range.associated_value,
                Some(AssociatedValue::MentionAci(_) | AssociatedValue::MentionAciBinary(_))
            )
        })
        .then_some(data_message::ProtocolVersion::Mentions as u32)
}

/// Where a message sent from here keeps what Signal calls its files.
fn sent_files(id: &str) -> String {
    format!("files/{id}")
}

/// As the page counts them.
fn seconds(after: u32) -> i32 {
    i32::try_from(after).unwrap_or(i32::MAX)
}

pub(crate) fn group_id(key: &[u8; 32]) -> Vec<u8> {
    GroupSecretParams::derive_from_master_key(GroupMasterKey::new(*key))
        .get_group_identifier()
        .to_vec()
}

/// An account's side of the thread.
pub(crate) struct Worker {
    /// The account's directory.
    pub(crate) dir: PathBuf,
    pub(crate) store: SignalStore,
    pub(crate) hub: Hub,
    pub(crate) me: Uuid,
    manager: RefCell<Option<SignalManager>>,
    /// One look at, or change to, what the devices share at a time.
    pub(crate) sharing: tokio::sync::Mutex<()>,
    /// One change of the account's username at a time.
    pub(crate) naming: tokio::sync::Mutex<()>,
    /// Another device changed something of it.
    look: tokio::sync::Notify,
    /// The account has a new profile key, and `manager` still the old one:
    /// presage reads it only when it is made.
    new_key: Cell<bool>,
    /// Time for a connection with the new key.
    renew: tokio::sync::Notify,
    /// Held by who has the connection.
    receiving: tokio::sync::Mutex<()>,
    again: RefCell<Again>,
    /// Groups may have a new version: who writes in them is looked at.
    pub(crate) regrouped: tokio::sync::Notify,
    /// For changes to groups; opened with the first.
    pub(crate) groups: tokio::sync::Mutex<Option<Groups>>,
    /// The last time given to a message: they are named by it, so no two
    /// may share one.
    clock: Cell<u64>,
    pub(crate) fresh: Fresh,
}

/// Why a connection is left.
#[derive(Debug, PartialEq)]
enum Leave {
    /// The account has a new profile key, and needs one made with it.
    Rekeyed,
    /// Nobody asks for it any more.
    Stopped,
    Ended(End),
}

/// What Signal may send once more. It does so with whatever it has no receipt
/// for, and the receipt of what was kept last can be lost with the connection.
/// It cannot be opened a second time, and nothing is missing then.
#[derive(Default)]
struct Again {
    /// Who wrote what was kept on this connection, lately.
    kept: Vec<(Instant, Uuid)>,
    /// The same from the connections before, until Signal has sent all it had.
    before: Vec<Uuid>,
    caught_up: bool,
}

impl Again {
    fn connected(&mut self) {
        self.caught_up = false;
    }

    fn kept(&mut self, who: Uuid, now: Instant) {
        self.kept.retain(|(at, _)| now - *at < RECEIPT);
        self.kept.push((now, who));
    }

    fn ended(&mut self, now: Instant) {
        let kept = std::mem::take(&mut self.kept);
        let lately = kept.into_iter().filter(|(at, _)| now - *at < RECEIPT);
        self.before.extend(lately.map(|(_, who)| who));
    }

    fn caught_up(&mut self) {
        self.caught_up = true;
        self.before.clear();
    }

    /// Whether what cannot be opened from them is such a one: each that was
    /// kept excuses one.
    fn is_again(&mut self, who: Uuid) -> bool {
        let at = self.before.iter().position(|one| *one == who);
        !self.caught_up && at.map(|at| self.before.swap_remove(at)).is_some()
    }
}

impl Worker {
    pub(crate) fn new(dir: &Path, store: SignalStore, hub: Hub, me: Uuid) -> Self {
        Self {
            dir: dir.to_owned(),
            store,
            hub,
            me,
            manager: RefCell::new(None),
            sharing: tokio::sync::Mutex::new(()),
            naming: tokio::sync::Mutex::new(()),
            look: tokio::sync::Notify::new(),
            new_key: Cell::new(false),
            renew: tokio::sync::Notify::new(),
            receiving: tokio::sync::Mutex::new(()),
            again: RefCell::default(),
            regrouped: tokio::sync::Notify::new(),
            groups: tokio::sync::Mutex::new(None),
            clock: Cell::new(0),
            fresh: Fresh::default(),
        }
    }

    // The size of the library's own error.
    #[allow(clippy::result_large_err)]
    pub(crate) async fn manager(&self) -> Result<SignalManager, SignalError> {
        if let Some(manager) = self.manager.borrow().as_ref() {
            return Ok(manager.clone());
        }
        let manager = Manager::load_registered(self.store.clone()).await?;
        let number = manager.registration_data().phone_number.to_string();
        if let Err(error) = own_username::note_number(&self.hub, &number) {
            tracing::warn!("the account's number was not kept: {error}");
        }
        Ok(self.manager.borrow_mut().get_or_insert(manager).clone())
    }

    /// What the devices share, and the profile's key, are looked at soon.
    pub(crate) fn look_again(&self) {
        self.look.notify_one();
    }

    /// Notes that the account has a new profile key.
    pub(crate) fn rekeyed(&self) {
        self.new_key.set(true);
        self.look.notify_one();
    }

    pub(crate) fn new_key(&self) -> bool {
        self.new_key.get()
    }

    /// The next [`Self::manager`] is one with the new profile key.
    pub(crate) fn take_up_key(&self) {
        if self.new_key.take() {
            self.manager.take();
        }
    }

    pub(crate) fn now(&self) -> u64 {
        let now = u64::try_from(chrono::Utc::now().timestamp_millis()).unwrap_or(0);
        let time = now.max(self.clock.get() + 1);
        self.clock.set(time);
        time
    }

    pub(crate) fn thread(&self, chat: &str) -> Result<Thread> {
        self.hub
            .find_chat(chat)?
            .and_then(|row| thread_of(&row.id, &row.extra))
            .ok_or_else(|| Error::new("Not a chat of this account"))
    }

    // Receiving.

    /// Until the connection ends, or `stop` does: then there is no end to
    /// tell of.
    async fn receive(&self, stop: impl Future<Output = ()>) -> Option<End> {
        let mut stop = std::pin::pin!(stop);
        // One before may still be finishing what it was opening.
        let _one = tokio::select! {
            one = self.receiving.lock() => one,
            () = &mut stop => return None,
        };
        loop {
            self.take_up_key();
            match self.connect(stop.as_mut()).await {
                Leave::Rekeyed => {}
                Leave::Stopped => return None,
                Leave::Ended(end) => return Some(end),
            }
        }
    }

    async fn connect(&self, mut stop: Pin<&mut impl Future<Output = ()>>) -> Leave {
        let failed = |error: SignalError| {
            if unlinked(&error) {
                End::LoggedOut
            } else if unreached(&error) {
                End::Unreached(error.to_string())
            } else {
                End::Lost(error.to_string())
            }
        };
        let mut manager = match self.manager().await {
            Ok(manager) => manager,
            Err(error) => return Leave::Ended(failed(error)),
        };
        // Nothing is opened before there is a connection.
        let connected = async {
            // What the store has shows before Signal answers.
            let shown = self.people().await;
            shown.map_err(|error| End::Lost(error.to_string()))?;
            let messages = Box::pin(manager.receive_messages()).await;
            messages.map_err(failed)
        };
        let messages = tokio::select! {
            messages = connected => match messages {
                Ok(messages) => messages,
                Err(end) => return Leave::Ended(end),
            },
            () = &mut stop => return Leave::Stopped,
        };
        self.hub.updating();
        self.again.borrow_mut().connected();
        let leave = self.listen(messages, stop).await;
        self.again.borrow_mut().ended(Instant::now());
        leave
    }

    /// Takes what comes until there is a reason to leave, and leaves only
    /// where nothing is being opened: that would be lost.
    async fn listen(
        &self,
        messages: impl Stream<Item = Received>,
        mut stop: Pin<&mut impl Future<Output = ()>>,
    ) -> Leave {
        let mut messages = std::pin::pin!(messages);
        // Of a connection before.
        self.store.opened();
        let mut leaving: Option<(Leave, Instant)> = None;
        let mut sweep = tokio::time::interval(SWEEP);
        let mut fetching = std::pin::pin!(self.fetch_ahead());
        let mut looking = std::pin::pin!(self.keep_looking());
        let mut older = std::pin::pin!(self.older());
        let mut fresh = std::pin::pin!(self.keep_fresh());
        let mut closing = std::pin::pin!(self.keep_closed());
        let mut telling = std::pin::pin!(self.tell_abilities());
        self.look.notify_one();
        loop {
            if let Some((leave, until)) = leaving.take() {
                if !self.store.opening() || Instant::now() >= until {
                    return leave;
                }
                leaving = Some((leave, until));
            }
            let until = leaving.as_ref().map(|(_, until)| *until);
            let stopping = matches!(leaving, Some((Leave::Stopped, _)));
            let done = tokio::select! {
                next = messages.next() => {
                    self.store.opened();
                    match next {
                        None => {
                            let end = End::Lost("the connection closed".to_owned());
                            return Leave::Ended(end);
                        }
                        Some(Received::Content(content)) => {
                            let who = content.metadata.sender.raw_uuid();
                            self.again.borrow_mut().kept(who, Instant::now());
                            self.take(&content).await
                        }
                        Some(Received::QueueEmpty) => {
                            self.again.borrow_mut().caught_up();
                            let done = self.people().await;
                            self.hub.ready();
                            done
                        }
                        Some(Received::DecryptionError(who)) => {
                            if self.again.borrow_mut().is_again(who.raw_uuid()) {
                                tracing::info!("a message that is kept already came once more");
                                Ok(())
                            } else {
                                self.unreadable(who)
                            }
                        }
                    }
                }
                _ = sweep.tick() => self.sweep(),
                () = self.renew.notified() => {
                    if self.new_key() && leaving.is_none() {
                        leaving = Some((Leave::Rekeyed, Instant::now() + OPENING));
                    }
                    Ok(())
                }
                () = &mut stop, if !stopping => {
                    leaving = Some((Leave::Stopped, Instant::now() + STOPPING));
                    Ok(())
                }
                () = async { tokio::time::sleep_until(until.unwrap_or_else(Instant::now)).await },
                    if until.is_some() => Ok(()),
                never = &mut fetching => match never {},
                never = &mut looking => match never {},
                never = &mut older => match never {},
                never = &mut fresh => match never {},
                never = &mut closing => match never {},
                never = &mut telling => match never {},
            };
            if let Err(error) = done {
                tracing::warn!("a Signal message was not kept: {error}");
            }
        }
    }

    /// Reads what the account's devices share whenever it may have changed.
    async fn keep_looking(&self) -> std::convert::Infallible {
        #[cfg(feature = "testing")]
        if let Err(error) = self.read_all_again() {
            tracing::warn!("the shared list is not read whole: {error}");
        }
        loop {
            self.look.notified().await;
            let mut done = self.look().await;
            if done.is_ok() {
                done = self.write_waiting().await;
            }
            if done.is_ok() {
                done = self.finish_username().await;
            }
            // Also where the list could not be read.
            done = done.and(self.try_offered().await);
            if self.new_key() {
                self.renew.notify_one();
            }
            if let Err(error) = done {
                tracing::warn!("what the phone shares was not read or written: {error}");
                // Asked again, unless it is asked for sooner.
                let _ = tokio::time::timeout(LOOK_AGAIN, self.look.notified()).await;
                self.look.notify_one();
            }
        }
    }

    /// Signal says so in the chat too, and the phone still has the message.
    fn unreadable(&self, who: ServiceId) -> Result<()> {
        let time = self.now();
        self.open_chat(&Thread::Contact(who))?;
        self.hub.message(
            Message {
                id: message_id(time, who.raw_uuid()),
                chat: chat_id(&Thread::Contact(who)),
                at: i64::try_from(time).unwrap_or(i64::MAX),
                sender: who.raw_uuid().to_string(),
                text: "A message could not be decrypted here. Your phone may have it".to_owned(),
                ..Message::default()
            },
            None,
        )
    }

    /// Makes sure a thread has its chat.
    pub(crate) fn open_chat(&self, thread: &Thread) -> Result<()> {
        let id = chat_id(thread);
        if self.hub.find_chat(&id)?.is_some() {
            return Ok(());
        }
        let shared = phone::shared(&self.hub, &id);
        let now = chrono::Utc::now().timestamp_millis();
        self.hub.chat(&id, |chat| {
            chat.extra = chat_extra(thread);
            chat.group = matches!(thread, Thread::Group(_));
            if let Some(shared) = &shared {
                shared.put(chat, now);
            }
            chat.title = if chat.group { "Group" } else { "Signal user" }.to_owned();
        })
    }

    /// Someone's name, for words about them.
    pub(crate) fn name(&self, who: Uuid) -> String {
        self.hub
            .known_as(&who.to_string())
            .unwrap_or_else(|| "someone".to_owned())
    }

    async fn take(&self, content: &Content) -> Result<()> {
        // First, so what they say comes under what was written to them.
        if let Some(number) = content.metadata.pni_verified {
            self.joined(number, content.metadata.sender)?;
        }
        if let ContentBody::ReceiptMessage(receipt) = &content.body {
            let received = self
                .store
                .received(&content.metadata.sender, &receipt.timestamp);
            received.map_err(|error| Error::new(error.to_string()))?;
        }
        self.heard(content);
        self.put_out(content).await?;
        if let Err(error) = self.hear_key(content).await {
            tracing::warn!("the profile key in a message was not looked at: {error}");
        }
        if matches!(content.body, ContentBody::StoryMessage(_)) {
            self.hub.stories_changed();
        }
        for fact in read(self.me, content, &|who| self.name(who)) {
            self.apply(fact).await?;
        }
        // Any message may bring the chat's new timer; presage keeps the newest.
        if let Ok(thread @ Thread::Contact(_)) = Thread::try_from(content) {
            self.note_timer(&thread).await?;
        }
        let sender = content.metadata.sender.raw_uuid().to_string();
        if self.hub.known_as(&sender).is_none() || self.nameless_group(content) {
            // presage fetches a new person's or group's details by itself.
            tokio::time::timeout(PROFILE_WAIT, self.named_soon(&sender))
                .await
                .unwrap_or(Ok(()))?;
        }
        Ok(())
    }

    /// Marks a group as left when the message takes this account out of it:
    /// presage may not read the group any more, and keeps it as it was.
    async fn put_out(&self, content: &Content) -> Result<()> {
        let data = match &content.body {
            ContentBody::DataMessage(data) => Some(data),
            ContentBody::SynchronizeMessage(sync) => match &sync.content {
                Some(sync_message::Content::Sent(sent)) => sent.message.as_ref(),
                _ => None,
            },
            _ => None,
        };
        let Some((key, version)) = data.and_then(|data| lines::put_out(data, self.me)) else {
            return Ok(());
        };
        let failed = |error: StoreError| Error::new(error.to_string());
        let group = self.store.group(key).await.map_err(failed)?;
        // One that is here as it was later: this account came back.
        if group.is_none_or(|group| group.revision < version) {
            self.store.mark_group_left(key).await.map_err(failed)?;
            self.people().await?;
        }
        Ok(())
    }

    fn nameless_group(&self, content: &Content) -> bool {
        match Thread::try_from(content) {
            Ok(thread @ Thread::Group(_)) => self
                .hub
                .find_chat(&chat_id(&thread))
                .ok()
                .flatten()
                .is_some_and(|chat| chat.title == "Group"),
            _ => false,
        }
    }

    async fn named_soon(&self, who: &str) -> Result<()> {
        loop {
            self.people().await?;
            if self.hub.known_as(who).is_some() {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }

    /// The kept message Signal means: by its time, or by a later edit's.
    pub(crate) fn target(&self, time: u64, author: Uuid) -> Result<Option<Message>> {
        let id = message_id(time, author);
        if let Some(message) = self.hub.message_anywhere(&id)? {
            return Ok(Some(message));
        }
        match self.hub.kept(&format!("edit/{id}")) {
            Some(first) => self.hub.message_anywhere(&first),
            None => Ok(None),
        }
    }

    async fn apply(&self, fact: Fact) -> Result<()> {
        let hub = &self.hub;
        match fact {
            Fact::Message {
                thread,
                mut message,
                files,
                card,
            } => {
                self.open_chat(&thread)?;
                if let Some(preview) = card {
                    message.link = convert::card(hub, &preview, &message.text)?;
                }
                let outgoing = message.outgoing;
                for message in with_files(hub, *message, &files)? {
                    timer::want_file(hub, &message, true)?;
                    let mine = message.outgoing.then(|| message.clone());
                    hub.message(message, None)?;
                    if let Some(message) = mine {
                        timer::start(hub, &message, message.at)?;
                    }
                }
                self.said(&chat_id(&thread), outgoing)
            }
            Fact::Edited {
                author,
                target,
                time,
                text,
                entities,
                card,
            } => {
                let Some(message) = self.target(target, author)? else {
                    return Ok(());
                };
                self.note_edit(&message, time, author)?;
                hub.edited(&message.chat, &message.id, &text, entities)?;
                let card = card.map(|preview| convert::card(hub, &preview, &text));
                match card.transpose()?.flatten() {
                    Some(link) => hub.linked(&message.chat, &message.id, link),
                    None => Ok(()),
                }
            }
            Fact::Deleted { author, target } => match self.target(target, author)? {
                Some(message) => self.forget(&message),
                None => Ok(()),
            },
            Fact::TakenOut {
                thread,
                admin,
                author,
                target,
            } => {
                let rights = self.rights_of(&thread, admin).await?;
                if !rights.is_some_and(|rights| rights.admin) {
                    return Ok(());
                }
                match self.target(target, author)? {
                    Some(message) if message.chat == chat_id(&thread) => self.forget(&message),
                    _ => Ok(()),
                }
            }
            Fact::Reacted {
                who,
                author,
                target,
                emoji,
            } => match self.target(target, author)? {
                Some(message) => hub.reaction(
                    &message.chat,
                    &message.id,
                    &who.to_string(),
                    emoji.as_deref(),
                ),
                None => Ok(()),
            },
            Fact::Polled(polling) => self.polled(polling),
            Fact::Answered(answered) => self.answered(answered).await,
            Fact::ChatErased(erased) => self.erased(erased).await,
            Fact::Pinned(pinning) => {
                self.open_chat(&pinning.thread)?;
                self.pinned(&pinning)
            }
            Fact::Told {
                thread,
                who,
                time,
                events,
            } => {
                self.open_chat(&thread)?;
                lines::tell_all(hub, &chat_id(&thread), time, who, events)?;
                match thread {
                    // presage has the changed group by now.
                    Thread::Group(_) => self.people().await,
                    Thread::Contact(_) => Ok(()),
                }
            }
            Fact::Regrouped {
                thread,
                who,
                time,
                version,
            } => {
                self.open_chat(&thread)?;
                let chat = chat_id(&thread);
                if let Thread::Group(key) = &thread {
                    let group = self.store.group(*key).await;
                    let group = group.map_err(|error| Error::new(error.to_string()))?;
                    // presage has the new version by now.
                    if let Some(group) = &group {
                        let events = match lines::let_in(group, version, who, self.me) {
                            // What the group was before is not this account's to know.
                            Some(event) => vec![event],
                            None => self.new_in(*key, &chat, group, who).await,
                        };
                        lines::tell_all(hub, &chat, time, who, events)?;
                    }
                }
                self.people().await
            }
            Fact::Made { thread, who, time } => {
                self.open_chat(&thread)?;
                let chat = chat_id(&thread);
                if hub.last_message(&chat)?.is_none() {
                    let title = String::new();
                    lines::tell(hub, &chat, time, who, ServiceEvent::Created { title })?;
                }
                self.people().await
            }
            Fact::Call(call) => {
                if let Call::Rings(Ring { who, .. })
                | Call::Known {
                    ring: Ring { who, .. },
                    ..
                } = &call
                {
                    self.open_chat(&Thread::Contact(Aci::from(*who).into()))?;
                }
                calls::follow(hub, call)
            }
            Fact::GroupCall {
                thread,
                who,
                time,
                era,
            } => {
                self.open_chat(&thread)?;
                calls::group(hub, &chat_id(&thread), who, time, &era)
            }
            Fact::Received { times, read } => {
                let mut newest: BTreeMap<String, i64> = BTreeMap::new();
                for time in times {
                    if let Some(message) = self.target(time, self.me)? {
                        let at = newest.entry(message.chat).or_default();
                        *at = message.at.max(*at);
                    }
                }
                for (chat, at) in newest {
                    hub.chat(&chat, |row| {
                        row.delivered = row.delivered.max(at);
                        if read {
                            row.read_out = row.read_out.max(at);
                        }
                    })?;
                }
                Ok(())
            }
            Fact::ReadHere(read) => {
                let now = chrono::Utc::now().timestamp_millis();
                for (author, time) in read {
                    if let Some(message) = self.target(time, author)? {
                        hub.chat(&message.chat, |row| {
                            row.read_in = row.read_in.max(message.at);
                            row.unread = 0;
                        })?;
                        // It names the message, not the rows of its files:
                        // `sweep` takes those along.
                        timer::start(hub, &message, now)?;
                    }
                }
                Ok(())
            }
            Fact::Typing { place, who, on } => {
                let thread = match place {
                    Place::Chat(thread) => thread,
                    Place::Group(id) => match self.group_named(&id).await {
                        Some(thread) => thread,
                        None => return Ok(()),
                    },
                };
                let action = if on {
                    Activity::Typing
                } else {
                    Activity::Cancel
                };
                hub.typing(&chat_id(&thread), &who.to_string(), action);
                Ok(())
            }
            Fact::Shared => {
                self.look.notify_one();
                self.people().await
            }
            Fact::People => self.people().await,
        }
    }

    pub(crate) async fn group_named(&self, id: &[u8]) -> Option<Thread> {
        let groups = self.store.groups().await.ok()?;
        groups
            .flatten()
            .find(|(key, _)| group_id(key) == id)
            .map(|(key, _)| Thread::Group(key))
    }

    /// Takes a message away, with the files that came with it.
    fn forget(&self, message: &Message) -> Result<()> {
        let ids = timer::parts(&self.hub, &message.chat, &message.id)?;
        self.hub.deleted(&message.chat, &ids)
    }

    // People.

    /// Someone's private chat, which `people` made from the phone's
    /// contacts.
    fn contact(&self, user: &str) -> Result<Chat> {
        self.hub
            .find_chat(user)?
            .filter(people::is_contact)
            .ok_or_else(|| Error::new("Signal on this device does not know them"))
    }

    /// The same, with a person's profile read again first.
    async fn pictures_now(&self, chat: &str) -> Result<PhotoPage> {
        if let Thread::Contact(who @ ServiceId::Aci(_)) = self.thread(chat)? {
            self.look_at(who.raw_uuid(), PROFILE_WAIT).await;
        }
        self.pictures(chat)
    }

    /// The picture of a person or a group: Signal keeps one, which the chat
    /// already shows.
    pub(crate) fn pictures(&self, chat: &str) -> Result<PhotoPage> {
        let row = self.hub.find_chat(chat)?;
        let row = row.ok_or_else(|| Error::new("Not a chat of this account"))?;
        let Some(small) = row.photo else {
            return Ok(PhotoPage::default());
        };
        let source = match self.thread(chat)? {
            Thread::Contact(_) => json!({ "avatar": row.id }),
            Thread::Group(key) => json!({ "group_avatar": encode(&key) }),
        };
        // A new picture is another file.
        let key = format!("photo/{}/{small}", row.id);
        let size = (AVATAR, AVATAR);
        Ok(PhotoPage {
            photos: vec![self.hub.photo_of(&row.id, &key, &source, size)?],
            next: None,
        })
    }

    /// Someone's "about", from the copy `look_at` keeps new. ""
    /// where this account was not given their profile's key.
    async fn about(&self, user: &str) -> String {
        let Ok(uuid) = user.parse::<Uuid>() else {
            return String::new();
        };
        let who = ServiceId::from(Aci::from(uuid));
        let Ok(Some(key)) = self.store.profile_key(&who).await else {
            return String::new();
        };
        let Ok(mut manager) = self.manager().await else {
            return String::new();
        };
        let asked = Box::pin(manager.retrieve_profile_by_uuid(uuid, key));
        match tokio::time::timeout(PROFILE_WAIT, asked).await {
            Ok(Ok(profile)) => people::about(profile.about, profile.about_emoji),
            Ok(Err(error)) => {
                tracing::info!("Signal did not give a profile: {error}");
                String::new()
            }
            Err(_) => String::new(),
        }
    }

    /// The chat with oneself. It is not put in the list for that.
    pub(crate) fn own_chat(&self) -> Result<Chat> {
        let thread = Thread::Contact(Aci::from(self.me).into());
        let id = chat_id(&thread);
        let new = self.hub.find_chat(&id)?.is_none();
        self.open_chat(&thread)?;
        self.hub.chat(&id, |chat| {
            chat.quiet |= new;
            "Note to Self".clone_into(&mut chat.title);
        })?;
        let row = self.hub.find_chat(&id)?;
        row.ok_or_else(|| Error::new("The chat did not open"))
    }

    /// The account itself, for whoever looks for it: a message to it goes
    /// into the chat with oneself.
    pub(crate) fn myself(&self) -> Result<Person> {
        let mut person = self.person_of(&self.own_chat()?);
        person.username = own_username::username(&self.hub).0;
        Ok(person)
    }

    pub(crate) fn person_of(&self, row: &Chat) -> Person {
        let phone = self.hub.kept(&people::phone_key(&row.id));
        let blocked = phone::shared(&self.hub, &row.id).is_some_and(|shared| shared.blocked);
        let username = self.hub.kept(&usernames::username_key(&row.id));
        people::person(row, self.hub.me(), phone, username, blocked)
    }

    fn find_people(&self, query: &str) -> Result<Vec<Person>> {
        let mut found = Vec::new();
        for row in self.hub.chats()? {
            if !people::is_contact(&row) || row.left || row.id == self.hub.me() {
                continue;
            }
            let phone = self.hub.kept(&people::phone_key(&row.id));
            if people::matches(&row, phone.as_deref(), query) {
                found.push(self.person_of(&row));
            }
            if found.len() == people::FOUND {
                break;
            }
        }
        Ok(found)
    }

    /// Names and groups as the store has them now.
    pub(crate) async fn people(&self) -> Result<()> {
        let failed = |error: StoreError| Error::new(error.to_string());
        let mut contacts = Vec::new();
        let names = phone::names(&self.hub);
        for contact in self.store.contacts().await.map_err(failed)?.flatten() {
            let id = ServiceId::from(Aci::from(contact.uuid));
            let key = self.store.profile_key(&id).await.map_err(failed)?;
            let profile = match key {
                Some(key) => self
                    .store
                    .profile(contact.uuid, key)
                    .await
                    .map_err(failed)?,
                None => None,
            };
            if let Some(phone) = &contact.phone_number {
                self.hub.keep(
                    &people::phone_key(&contact.uuid.to_string()),
                    &phone.to_string(),
                )?;
                if let Ok(number) = phone.to_string().parse() {
                    self.note_phone(&id, number)?;
                }
            }
            let named = profile.as_ref().and_then(|p| p.name.as_ref());
            let row = chat_id(&Thread::Contact(id));
            let title = [
                names.get(&row).cloned().unwrap_or_default(),
                // Before the contact's: for someone first met here that is
                // the name their profile had then.
                named.map(ToString::to_string).unwrap_or_default(),
                contact.name.clone(),
                contact
                    .phone_number
                    .as_ref()
                    .map(ToString::to_string)
                    .unwrap_or_default(),
            ]
            .into_iter()
            .find(|name| !name.trim().is_empty());
            contacts.push((
                contact.uuid,
                title,
                profile.map(|p| p.avatar),
                seconds(contact.expire_timer),
            ));
        }
        let mut groups = Vec::new();
        for (key, group) in self.store.groups().await.map_err(failed)?.flatten() {
            let left = self.store.is_group_left(key).await.map_err(failed)?;
            let chat = chat_id(&Thread::Group(key));
            let seen = lines::Seen::from(&group);
            if lines::seen(&self.hub, &chat).as_ref() != Some(&seen) {
                self.hub
                    .keep(&lines::seen_key(&chat), &json!(seen).to_string())?;
            }
            let member = group.is_member(&Aci::from(self.me));
            let invited = !left && !member && self.invited(key).await?;
            let timer = group.disappearing_messages_timer;
            let timer = seconds(timer.map_or(0, |timer| timer.duration));
            let out = left || !(member || invited);
            groups.push((key, group.title, group.avatar, out, invited, timer));
        }
        self.regrouped.notify_one();
        self.hub.batch(|batch| {
            for (uuid, title, avatar, timer) in contacts {
                let id = uuid.to_string();
                let title = match title {
                    _ if uuid == self.me => Some("Note to Self".to_owned()),
                    title => title,
                };
                // Without a profile what shows stays; with one that has no
                // picture, none shows.
                let unknown = avatar.is_none();
                let photo = match avatar.flatten().filter(|path| !path.is_empty()) {
                    Some(path) => Some(batch.file(
                        &format!("avatar/{path}"),
                        "avatar.jpg",
                        &json!({ "avatar": id }),
                    )?),
                    None => None,
                };
                if let Some(title) = &title {
                    if uuid != self.me {
                        batch.person(&id, title)?;
                    }
                }
                batch.chat(&chat_id(&Thread::Contact(Aci::from(uuid).into())), |chat| {
                    // New here: nothing was said yet. Search finds them.
                    chat.quiet |= chat.title.is_empty();
                    chat.title = title.unwrap_or_else(|| "Signal user".to_owned());
                    chat.photo = photo.or(chat.photo.filter(|_| unknown));
                    chat.timer = timer;
                })?;
            }
            for (key, title, avatar, left, invited, timer) in groups {
                let thread = Thread::Group(key);
                let photo = if avatar.is_empty() {
                    None
                } else {
                    Some(batch.file(
                        &format!("avatar/{avatar}"),
                        "avatar.jpg",
                        &json!({ "group_avatar": encode(&key) }),
                    )?)
                };
                batch.chat(&chat_id(&thread), |chat| {
                    let was = phone::invited(chat);
                    chat.extra = chat_extra(&thread);
                    if invited {
                        chat.extra["invited"] = json!(true);
                    }
                    if was || invited {
                        chat.request = invited;
                    }
                    chat.group = true;
                    chat.title = title;
                    chat.photo = photo;
                    chat.left = left;
                    chat.timer = timer;
                })?;
            }
            Ok(())
        })
    }

    // Disappearing messages (`timer.rs`).

    /// After how long new messages of the chat go, as presage has it.
    async fn note_timer(&self, thread: &Thread) -> Result<()> {
        let chat = chat_id(thread);
        if self.hub.find_chat(&chat)?.is_none() {
            return Ok(());
        }
        let timer = self.store.expire_timer(thread).await;
        let timer = timer.map_err(|error| Error::new(error.to_string()))?;
        self.hub.chat(&chat, |chat| {
            chat.timer = seconds(timer.map_or(0, |(seconds, _)| seconds));
        })
    }

    async fn set_timer(&self, chat: &str, after: u32) -> Result<()> {
        let thread = self.thread(chat)?;
        if let Thread::Group(key) = thread {
            return self
                .change_group(key, |_, operations| {
                    let action = operations
                        .build_modify_disappearing_messages_timer_action(after, &mut rand::rng());
                    Ok(Actions {
                        modify_disappearing_message_timer: Some(action),
                        ..Default::default()
                    })
                })
                .await
                .map(drop);
        }
        let time = self.now();
        let data = DataMessage {
            flags: Some(data_message::Flags::ExpirationTimerUpdate as u32),
            expire_timer: Some(after),
            timestamp: Some(time),
            ..Default::default()
        };
        self.post_at(&thread, data, time).await?;
        let event = ServiceEvent::Timer {
            seconds: seconds(after),
        };
        lines::tell(&self.hub, chat, time, self.me, event)?;
        self.note_timer(&thread).await
    }

    /// Fetches the files `timer::want_file` noted, one after another, for as
    /// long as the account is connected.
    async fn fetch_ahead(&self) -> std::convert::Infallible {
        let hub = &self.hub;
        loop {
            for file in timer::wanted(hub) {
                let done = match self.source(file) {
                    Some(source) if !hub.has_file(file).unwrap_or(false) => self
                        .download(&source, None)
                        .await
                        .and_then(|bytes| hub.put_file(file, &bytes)),
                    _ => Ok(()),
                };
                if let Err(error) = &done {
                    tracing::warn!("a file was not fetched ahead: {error}");
                }
                if let Err(error) = timer::tried(hub, file, done.is_ok()) {
                    tracing::warn!("{error}");
                }
            }
            tokio::time::sleep(FETCH).await;
        }
    }

    fn sweep(&self) -> Result<()> {
        for who in self.store.changed() {
            let name = self
                .hub
                .known_as(&who)
                .unwrap_or_else(|| "someone".to_owned());
            let text = format!("Your safety number with {name} changed: they may have a new phone");
            self.hub.trouble(&text);
            if let (Ok(who), Some(_)) = (who.parse::<Uuid>(), self.hub.find_chat(&who)?) {
                let event = ServiceEvent::Note { text };
                lines::tell(&self.hub, &who.to_string(), self.now(), who, event)?;
            }
        }
        let now = chrono::Utc::now().timestamp_millis();
        calls::sweep(&self.hub, now)?;
        phone::sweep(&self.hub, now)?;
        pins::sweep(&self.hub, now)?;
        timer::sweep(&self.hub, now)
    }

    // Sending.

    pub(crate) async fn post_at(
        &self,
        thread: &Thread,
        body: impl Into<ContentBody>,
        time: u64,
    ) -> Result<Content> {
        let body: ContentBody = body.into();
        sending::allowed_for(&body)?;
        let mut manager = self.manager().await.map_err(|e| say(&e))?;
        // Typing told late would be untrue, and for a read mark the kit asks
        // first whether it may still go.
        let waits: &[Duration] = match &body {
            ContentBody::DataMessage(_) | ContentBody::EditMessage(_) => &AGAIN,
            ContentBody::SynchronizeMessage(sync) if sync.read.is_empty() => &AGAIN,
            _ => &[],
        };
        // Sending has a connection of its own, which breaks now and then
        // while the other stands. The time names the message: one that did
        // arrive is not shown twice.
        let sent = again(waits, async || match thread {
            Thread::Contact(id) => Box::pin(manager.send_message(*id, body.clone(), time)).await,
            Thread::Group(key) => {
                Box::pin(manager.send_message_to_group(key, body.clone(), time)).await
            }
        });
        sent.await.map_err(|error| say(&error))
    }

    pub(crate) async fn post(&self, chat: &str, body: impl Into<ContentBody>) -> Result<Content> {
        self.post_at(&self.thread(chat)?, body, self.now()).await
    }

    /// Tells the account's other devices.
    pub(crate) async fn sync(&self, message: SyncMessage) -> Result<()> {
        let me = Thread::Contact(Aci::from(self.me).into());
        self.post_at(&me, message, self.now()).await.map(drop)
    }

    async fn upload(&self, file: OutFile) -> Result<AttachmentPointer> {
        let size = |value: i32| u32::try_from(value).ok().filter(|value| *value > 0);
        let spec = AttachmentSpec {
            content_type: sent_type(file.kind, file.mime),
            length: file.bytes.len(),
            file_name: (file.kind != MediaKind::Voice).then_some(file.name),
            preview: None,
            voice_note: Some(file.kind == MediaKind::Voice),
            borderless: (file.kind == MediaKind::Sticker).then_some(true),
            width: size(file.width),
            height: size(file.height),
            caption: None,
            blur_hash: None,
        };
        let gif = file.kind == MediaKind::Animation;
        let manager = self.manager().await.map_err(|e| say(&e))?;
        let mut pointer = Box::pin(manager.upload_attachment(spec, file.bytes))
            .await
            .map_err(|error| say(&error))?
            .map_err(|error| Error::new(format!("The file could not be sent: {error}")))?;
        // The library has no word for it; else it is a plain video to others.
        if gif {
            let flags = pointer.flags.unwrap_or(0);
            pointer.flags = Some(flags | AttachmentPointerFlags::Gif as u32);
        }
        Ok(pointer)
    }

    async fn send(&self, message: Outgoing) -> Result<Sent> {
        let kind = message.file.as_ref().map(|file| file.kind);
        if message.once && !matches!(kind, Some(MediaKind::Photo | MediaKind::Video)) {
            return Err(Error::new("Only a photo or a video can be seen once"));
        }
        if message.once && !message.text.is_empty() {
            return Err(Error::new("What is seen once has no caption on Signal"));
        }
        // Before its files go up.
        sending::allowed()?;
        let source = message.file.as_ref().map(|file| file.source.clone());
        self.may_write(&self.thread(&message.chat)?).await?;
        let mut attachments = Vec::new();
        for file in message.file.into_iter().chain(message.more) {
            attachments.push(self.upload(file).await?);
        }
        let pointers: Vec<String> = attachments
            .iter()
            .map(|pointer| encode(&pointer.encode_to_vec()))
            .collect();
        let sticker = source.as_ref().zip(attachments.first());
        let sticker = sticker.and_then(|(source, file)| stickers::made(source, file));
        if sticker.is_some() {
            attachments.clear();
        }
        // Tried before, it may have arrived all the same: the same time then,
        // so that nobody sees it twice.
        let tried = format!("tried/{}", message.local);
        let before = self.hub.kept(&tried).and_then(|time| time.parse().ok());
        let time = before.unwrap_or_else(|| self.now());
        let (mut text, ranges) = ranges(&message.text, &message.entities);
        let poll = message.poll.as_ref();
        let poll = poll.map(|poll| polls::made(&message.text, poll));
        let poll = poll.transpose()?;
        if poll.is_some() {
            text.clear();
        }
        let data = DataMessage {
            body: (!text.is_empty()).then_some(text),
            required_protocol_version: if message.once {
                Some(data_message::ProtocolVersion::ViewOnceVideo as u32)
            } else if poll.is_some() {
                Some(data_message::ProtocolVersion::Polls as u32)
            } else {
                needs(&ranges)
            },
            poll_create: poll,
            sticker,
            is_view_once: message.once.then_some(true),
            contact: message.contacts.iter().map(contacts::made).collect(),
            body_ranges: ranges,
            flags: message
                .forwarded
                .then_some(data_message::Flags::Forward as u32),
            attachments,
            quote: message.reply.as_ref().and_then(quote),
            timestamp: Some(time),
            ..Default::default()
        };
        let thread = self.thread(&message.chat)?;
        let sent = match self.post_at(&thread, data, time).await {
            Ok(sent) => sent,
            Err(error) => {
                self.hub.keep(&tried, &time.to_string())?;
                return Err(error);
            }
        };
        // presage added the chat's timer, and the card of the first link where
        // the person's phone has link previews on.
        let (timer, link) = match &sent.body {
            ContentBody::DataMessage(data) => {
                let preview = data.preview.first();
                let link = preview.map(|preview| convert::card(&self.hub, preview, data.body()));
                (
                    data.expire_timer.filter(|seconds| *seconds > 0),
                    link.transpose()?.flatten(),
                )
            }
            _ => (None, None),
        };
        let id = message_id(time, self.me);
        if !pointers.is_empty() {
            self.hub
                .keep(&sent_files(&id), &json!(pointers).to_string())?;
        }
        let at = i64::try_from(time).unwrap_or(i64::MAX);
        let extra = timer.map_or(serde_json::Value::Null, |timer| json!({ "timer": timer }));
        timer::start(
            &self.hub,
            &Message {
                id: id.clone(),
                chat: message.chat,
                extra: extra.clone(),
                ..Message::default()
            },
            at,
        )?;
        Ok(Sent {
            id,
            at,
            pending: false,
            link,
            // One's own runs from when it was sent.
            expires: timer.map(|seconds| at + i64::from(seconds) * 1000),
            extra,
        })
    }

    /// An edit's own time names the message from then on, too.
    fn note_edit(&self, message: &Message, time: u64, author: Uuid) -> Result<()> {
        convert::note_edit(&self.hub, message, time, author)
    }

    async fn edit(&self, message: &Message, text: String, ranges: Vec<BodyRange>) -> Result<()> {
        let (first, _) = named(message)?;
        // An edit replaces the version before it.
        let target = self
            .hub
            .kept(&format!("edited/{}", message.id))
            .and_then(|time| time.parse().ok())
            .unwrap_or(first);
        let time = self.now();
        let mut data = DataMessage {
            body: Some(text),
            required_protocol_version: needs(&ranges),
            body_ranges: ranges,
            timestamp: Some(time),
            ..Default::default()
        };
        // The files stay as they were.
        if message.media.is_some() {
            data.attachments = self.attachments(message)?;
        }
        let edit = EditMessage {
            target_sent_timestamp: Some(target),
            data_message: Some(data),
        };
        self.post_at(&self.thread(&message.chat)?, edit, time)
            .await?;
        self.note_edit(message, time, self.me)
    }

    /// The files of one of this account's messages, as Signal has them.
    fn attachments(&self, message: &Message) -> Result<Vec<AttachmentPointer>> {
        let lost = || Error::new("A sent file's caption cannot be edited here");
        let id = whole(&message.id);
        // Sent from this device.
        if let Some(kept) = self.hub.kept(&sent_files(id)) {
            let kept: Vec<String> = serde_json::from_str(&kept).unwrap_or_default();
            return kept
                .iter()
                .map(|kept| pointer(&json!({ "pointer": kept })).ok_or_else(lost))
                .collect();
        }
        let mut files = Vec::new();
        for part in timer::parts(&self.hub, &message.chat, id)? {
            let row = self.hub.find_message(&message.chat, &part)?;
            let source = row
                .and_then(|row| row.media)
                .and_then(|media| self.source(media.file));
            files.push(source.as_ref().and_then(pointer).ok_or_else(lost)?);
        }
        Ok(files)
    }

    fn source(&self, file: i32) -> Option<serde_json::Value> {
        self.hub.file_source(file).ok().flatten()
    }

    async fn delete(&self, messages: &[Message], everyone: bool) -> Result<()> {
        let mut targets = Vec::new();
        // A grey line is only here.
        let (lines, messages): (Vec<_>, Vec<_>) = messages
            .iter()
            .cloned()
            .partition(|message| message.service.is_some());
        for line in lines {
            self.hub.deleted(&line.chat, &[line.id])?;
        }
        for message in &messages {
            let target = named(message)?;
            if !targets.contains(&target) {
                targets.push(target);
            }
        }
        let Some(first) = messages.first() else {
            return Ok(());
        };
        if everyone {
            for (time, author) in targets {
                let own = author == self.me;
                let data = DataMessage {
                    delete: own.then_some(data_message::Delete {
                        target_sent_timestamp: Some(time),
                    }),
                    admin_delete: (!own).then(|| data_message::AdminDelete {
                        target_author_aci_binary: Some(author.as_bytes().to_vec()),
                        target_sent_timestamp: Some(time),
                    }),
                    ..Default::default()
                };
                self.post(&first.chat, data).await?;
            }
        } else {
            let deletes = sync_message::delete_for_me::MessageDeletes {
                conversation: Some(erase::conversation(&self.thread(&first.chat)?)),
                messages: targets.into_iter().map(erase::address).collect(),
            };
            self.sync_deletes(sync_message::DeleteForMe {
                message_deletes: vec![deletes],
                ..Default::default()
            })
            .await?;
        }
        // A message's other files go with it.
        messages.iter().try_for_each(|message| self.forget(message))
    }

    /// Tells of messages read: as `asked`, or only the own devices.
    async fn mark_read(&self, chat: &str, read: &[Message], asked: Option<Asked>) -> Result<()> {
        let now = chrono::Utc::now().timestamp_millis();
        let mut senders = told::Senders::new();
        // A grey line is no message: nobody waits for its receipt.
        for message in read.iter().filter(|message| message.service.is_none()) {
            timer::start(&self.hub, message, now)?;
            let (time, author) = named(message)?;
            let times = senders.entry(author).or_default();
            if !times.contains(&time) {
                times.push(time);
            }
        }
        if senders.is_empty() {
            return Ok(());
        }
        let connected = async {
            let manager = self.manager().await.map_err(|e| say(&e))?;
            Ok(manager.settings().read_receipts)
        };
        let tell = async |part| self.tell_read(part).await;
        match asked {
            Some(asked) => told::read(&self.hub, chat, asked, senders, connected, tell).await,
            None => told::read_privately(senders, connected, tell).await,
        }
    }

    async fn tell_read(&self, part: told::Part) -> Result<()> {
        match part {
            told::Part::Devices(senders) => {
                let read = senders
                    .iter()
                    .flat_map(|(author, times)| {
                        times.iter().map(|time| sync_message::Read {
                            sender_aci: Some(author.to_string()),
                            sender_aci_binary: Some(author.as_bytes().to_vec()),
                            timestamp: Some(*time),
                        })
                    })
                    .collect();
                self.sync(SyncMessage {
                    read,
                    ..SyncMessage::with_padding(&mut rand::rng())
                })
                .await
                .map(drop)
            }
            told::Part::Person(author, times) => {
                let receipt = ReceiptMessage {
                    r#type: Some(receipt_message::Type::Read.into()),
                    timestamp: times,
                };
                let to = Thread::Contact(Aci::from(author).into());
                self.post_at(&to, receipt, self.now()).await.map(drop)
            }
        }
    }

    async fn typing(&self, chat: &str, activity: Activity, asked: Asked) -> Result<()> {
        let thread = self.thread(chat)?;
        let connected = async {
            let manager = self.manager().await.map_err(|e| say(&e))?;
            Ok(manager.settings().typing_indicators && chat != self.me.to_string())
        };
        let tell = async || {
            let action = if activity == Activity::Cancel {
                typing_message::Action::Stopped
            } else {
                typing_message::Action::Started
            };
            let time = self.now();
            let typing = TypingMessage {
                timestamp: Some(time),
                action: Some(action.into()),
                group_id: match &thread {
                    Thread::Contact(_) => None,
                    Thread::Group(key) => Some(group_id(key)),
                },
            };
            self.post_at(&thread, typing, time).await.map(drop)
        };
        told::typing(&self.hub, chat, asked, connected, tell).await
    }

    async fn download(&self, source: &serde_json::Value, far: Option<&Far>) -> Result<Vec<u8>> {
        let missing = || Error::new("Signal has no picture for them any more");
        let mut manager = self.manager().await.map_err(|e| say(&e))?;
        if let Some(pointer) = pointer(source) {
            if let Some(hash) = source.get("open").and_then(|hash| hash.as_str()) {
                return match self.older_file(&pointer, hash, far).await {
                    Ok(bytes) => Ok(bytes),
                    Err(error) => self.sticker(source).await?.ok_or(error),
                };
            }
            return match self.new_file(&pointer, far).await {
                Ok(bytes) => Ok(bytes),
                // A sticker is in its pack when the message's copy is gone.
                Err(error) => self.sticker(source).await?.ok_or(error),
            };
        }
        if let Some(bytes) = self.sticker(source).await? {
            return Ok(bytes);
        }
        let text = |name: &str| source.get(name).and_then(|value| value.as_str());
        let avatar = if let Some(uuid) = text("avatar").and_then(|id| id.parse::<Uuid>().ok()) {
            let id = ServiceId::from(Aci::from(uuid));
            let key = self
                .store
                .profile_key(&id)
                .await
                .map_err(|error| Error::new(error.to_string()))?
                .ok_or_else(missing)?;
            Box::pin(manager.retrieve_profile_avatar_by_uuid(uuid, key)).await
        } else if let Some(key) = text("group_avatar").and_then(decode) {
            let context = GroupContextV2 {
                master_key: Some(key),
                revision: Some(0),
                group_change: None,
            };
            Box::pin(manager.retrieve_group_avatar(context)).await
        } else {
            return Err(Error::new("The file is not on this device any more"));
        };
        avatar.map_err(|error| say(&error))?.ok_or_else(missing)
    }
}

fn decode(text: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    BASE64.decode(text).ok()
}

fn encode(bytes: &[u8]) -> String {
    use base64::Engine;
    BASE64.encode(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_where_nothing_answered_it_is_tried_soon_again() {
        let dns = std::io::Error::other("no such name");
        assert!(unreached(&ServiceError::IO(dns).into()));
        let limit = ServiceError::RateLimitExceeded { retry_after: None };
        for answered in [limit, ServiceError::ServerRejected] {
            assert!(!unreached(&answered.into()));
        }
    }

    fn posed(name: &str) -> (Worker, PathBuf) {
        let random = crm_chat_account_kit::files::random_hex(8);
        let dir = std::env::temp_dir().join(format!("crm-chat-signal-{name}-{random}"));
        let me = Uuid::from_u128(1);
        let hub = Hub::for_test("signal", &dir, &me.to_string()).expect("a hub");
        (Worker::new(&dir, SignalStore::in_memory(), hub, me), dir)
    }

    fn says(who: Uuid, text: &str) -> Received {
        let message = presage::libsignal_service::proto::DataMessage {
            body: Some(text.to_owned()),
            timestamp: Some(1_700_000_000_123),
            ..Default::default()
        };
        Received::Content(Box::new(crate::convert::tests::content(who, message)))
    }

    /// Opens one message, which takes a while, and then has nothing more.
    fn slow(worker: &Worker, who: Uuid) -> impl Stream<Item = Received> + '_ {
        futures::stream::once(async move {
            worker.store.open_something();
            tokio::time::sleep(Duration::from_millis(300)).await;
            says(who, "hello")
        })
        .chain(futures::stream::pending())
    }

    #[tokio::test]
    async fn a_message_being_opened_is_kept_before_the_connection_is_left() {
        let ann = Uuid::from_u128(2);
        let limit = Duration::from_secs(5);
        for rekeyed in [true, false] {
            let (worker, dir) = posed("leaving");
            // Both come in the middle of it.
            let stop = std::pin::pin!(async {
                tokio::time::sleep(Duration::from_millis(50)).await;
                if rekeyed {
                    worker.rekeyed();
                    std::future::pending::<()>().await;
                }
            });
            let left = worker.listen(slow(&worker, ann), stop);
            let left = tokio::time::timeout(limit, left).await.expect("left");
            let why = [Leave::Stopped, Leave::Rekeyed];
            assert_eq!(left, why[usize::from(rekeyed)]);
            let last = worker.hub.last_message(&ann.to_string()).expect("read");
            assert_eq!(last.expect("kept").text, "hello");
            let _ = std::fs::remove_dir_all(dir);
        }
        // With nothing being opened it is left at once.
        let (worker, dir) = posed("idle");
        let stop = std::pin::pin!(std::future::ready(()));
        let left = worker.listen(futures::stream::pending(), stop);
        let left = tokio::time::timeout(limit, left).await.expect("left");
        assert_eq!(left, Leave::Stopped);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn what_is_kept_and_comes_again_is_not_called_unreadable() {
        let (worker, dir) = posed("again");
        let [ann, bob] = [2, 3].map(Uuid::from_u128);
        let unread = |who: Uuid| Received::DecryptionError(Aci::from(who).into());
        let connection = async |came: Vec<Received>| {
            worker.again.borrow_mut().connected();
            let never = std::pin::pin!(std::future::pending());
            let left = worker.listen(futures::stream::iter(came), never).await;
            assert!(matches!(left, Leave::Ended(End::Lost(_))));
            worker.again.borrow_mut().ended(Instant::now());
        };
        let lines = |who: Uuid| worker.hub.count_for_test(&who.to_string());
        connection(vec![Received::QueueEmpty, says(ann, "hello")]).await;
        assert_eq!(lines(ann), 1);
        // The receipt was lost: it comes again, once. Bob's is another matter.
        connection(vec![unread(ann), unread(bob), Received::QueueEmpty]).await;
        assert_eq!((lines(ann), lines(bob)), (1, 1));
        // Whatever comes after that is new.
        connection(vec![unread(ann)]).await;
        assert_eq!(lines(ann), 2);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn each_message_kept_lately_excuses_one_that_comes_again() {
        let ann = Uuid::from_u128(2);
        let start = Instant::now();
        let mut again = Again::default();
        again.kept(ann, start);
        again.kept(ann, start + RECEIPT);
        assert!(!again.is_again(ann), "not on the same connection");
        again.ended(start + RECEIPT);
        again.connected();
        assert!(again.is_again(ann));
        assert!(!again.is_again(ann), "the first had its receipt long ago");
    }

    #[tokio::test]
    async fn what_arrived_though_no_answer_came_is_one_message_there() {
        let dir = std::env::temp_dir().join(format!(
            "crm-chat-signal-again-{}",
            crm_chat_account_kit::files::random_hex(8)
        ));
        let theirs = Hub::for_test("s", &dir, "me").expect("a hub");
        let (time, me) = (5, Uuid::from_u128(7));
        let arrive = || {
            let message = Message {
                id: message_id(time, me),
                chat: me.to_string(),
                at: 5,
                sender: me.to_string(),
                text: "once".to_owned(),
                ..Message::default()
            };
            theirs.message(message, None).expect("kept");
        };
        let mut tries = 0;
        let waits = [Duration::from_millis(1); 3];
        let sent = again(&waits, async || {
            tries += 1;
            arrive();
            if tries < 3 {
                return Err(ServiceError::IO(std::io::Error::other("reset")).into());
            }
            Ok(())
        });
        sent.await.expect("answered in the end");
        assert_eq!(tries, 3);
        assert_eq!(theirs.chats().expect("chats").len(), 1);
        let last = theirs.last_message(&me.to_string()).expect("read");
        assert_eq!(last.expect("there").text, "once");
        assert_eq!(theirs.count_for_test(&me.to_string()), 1);
        // An answer that refuses is not asked again.
        let mut tries = 0;
        let refused = again(&AGAIN, async || {
            tries += 1;
            Err::<(), _>(ServiceError::RateLimitExceeded { retry_after: None }.into())
        });
        assert!(refused.await.is_err());
        assert_eq!(tries, 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_picture_sent_as_a_file_comes_as_one() {
        for (kind, mime, wanted) in [
            (MediaKind::Document, "image/jpeg", MediaKind::Document),
            (MediaKind::Document, "video/mp4", MediaKind::Document),
            (MediaKind::Photo, "image/jpeg", MediaKind::Photo),
            (MediaKind::Video, "video/mp4", MediaKind::Video),
        ] {
            let sent = AttachmentPointer {
                content_type: Some(sent_type(kind, mime.to_owned())),
                ..Default::default()
            };
            assert_eq!(convert::kind(&sent), wanted);
        }
        let pdf = sent_type(MediaKind::Document, "application/pdf".to_owned());
        assert_eq!(pdf, "application/pdf");
    }

    #[test]
    fn only_a_code_that_ran_out_is_followed_by_another() {
        assert!(ran_out(&SignalError::NoProvisioningMessageReceived));
        assert!(ran_out(&ProvisioningError::MissingMessage.into()));
        let limit = || ServiceError::DeviceLimitReached { current: 6, max: 6 };
        for error in [
            SignalError::from(limit()),
            ProvisioningError::ServiceError(limit()).into(),
        ] {
            assert!(!ran_out(&error));
            assert_eq!(
                not_linked(&error).to_string(),
                "This account has as many linked devices as Signal allows. Unlink one on your phone first"
            );
        }
        let offline = ProvisioningError::ServiceError(ServiceError::SendError {
            reason: "dns".to_owned(),
        });
        assert_eq!(
            not_linked(&offline.into()).to_string(),
            "Signal cannot be reached. Check the connection, then try again"
        );
    }
}
