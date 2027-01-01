//! A paired phone: pairing, the long poll, requests and updates.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use crm_chat_account_kit::model::{Chat, Message};
use crm_chat_account_kit::{
    async_trait, has_push_address, taken_push_address, Accounts, Client, DeleteScope, End,
    Features, Hub, Identity, LoginDesk, OutFile, Outgoing, Protocol, Sent,
};
use crm_chat_core::{
    Activity, ButtonAnswer, Carriage, Closed, Contact, ContactMatch, EditRule, MediaKind,
    MemberFilter, MemberPage, Named, One, Person, PersonAction, PhotoPage, ReadBy, Role,
    Sending as Fate, SimCard, WebPushAddress,
};
use crm_chat_network::{Error, LoginKind, LoginPage, Result, WindowLogin};
use crm_chat_web_session::Browser;
use futures::StreamExt;
use prost::Message as _;
use serde_json::{json, Value};
use tokio::sync::oneshot;

use crate::check::{self, CheckWindow};
use crate::convert::{self, State};
use crate::crypto;
use crate::google;
use crate::pblite::{self, at, Items};
use crate::people::Book;
use crate::profile;
use crate::relay::{new_id, uuid_of, Failed, Hosts, Pushes, Relay};
use crate::rich;
use crate::session::{now, Session};
use crate::sims::{self, Rules};
use crate::ways;
use crate::wire::{self, Action};

/// MMS and most carriers' RCS stop at 100 MB.
const UPLOAD_LIMIT: u64 = 100_000_000;
/// The relay says something at least every few seconds.
pub(crate) const SILENCE: Duration = Duration::from_secs(60);
/// Messages asked for at a time.
pub(crate) const PAGE: i64 = 30;
/// Conversations asked for at a time, and at most.
pub(crate) const CHATS: i64 = 50;
const CHATS_MOST: usize = 200;
/// Chats whose latest messages are fetched as the app connects; the others'
/// are when they are opened.
const FILLED: usize = 25;
/// So many updates in a row that these keys do not open mean the phone has
/// others.
const UNREADABLE: usize = 10;

/// A login renewed because of a refusal is not renewed for another one until
/// so many milliseconds later: that would not help either.
const RENEWED_FOR: u64 = 10 * 60 * 1000;
/// The device slept when the clock on the wall went on so much longer than
/// the app did: the long poll is dead then, and nobody says so.
const SLEPT: Duration = Duration::from_secs(60);

const NO_ANSWER: &str =
    "Your phone does not answer. Check that it is on and connected to the internet";
const ELSEWHERE: &str =
    "Google Messages is open in another browser. Chats go on here once you send something";

/// A larger contact stays a file.
const CARD_LIMIT: i64 = 2_000_000;

const CARRIER_OFF: &str = "This would go as SMS or MMS, which your carrier may charge for. Allow SMS and MMS for this account first";
const RCS_OFF: &str = "RCS is off on your phone or not connected yet, so this would go as SMS or MMS, which your carrier may charge for. Turn RCS on in Google Messages on the phone, or allow SMS and MMS for this account";
const NO_REPLIES: &str = "This sender takes no answers";
const NOT_ASKED: &str = "Your phone does not answer, so nothing was sent: while SMS and MMS are not allowed, the app first asks it whether the chat goes by RCS";

/// How long Google may take to forget the push address as the account logs out:
/// the rest of that has to have its time too.
const PUSH_OFF_WAIT: Duration = Duration::from_secs(5);
/// What Google's page subscribes to pushes with; public, as every such key.
const PUSH_KEY: &str =
    "BKXiqRFb-3xiLFDOB8MjGiShfSfD2mf5TEeOtL9FLiI3gGxxm5LDb4pOmrsv4cY_6n4TD_GQ67uCtblfErqu9d0";

static FEATURES: Features = Features {
    login: &[LoginKind::Window],
    sendable: &[
        MediaKind::Photo,
        MediaKind::Video,
        MediaKind::Animation,
        MediaKind::Voice,
        MediaKind::Audio,
        MediaKind::Document,
    ],
    upload_limit: Some(UPLOAD_LIMIT),
    edit: false,
    // From the phone too, but not from the other side's.
    delete: Some(DeleteScope::Me),
    typing: true,
    mute: true,
    archive: true,
    read_receipts: true,
    delivery_receipts: true,
    // "Mark as unread", which the phone's own app shows too.
    mark_unread: true,
    // As the phone's own "Delete" does; an RCS group is left first.
    delete_chat: true,
    // Of RCS or MMS, as the phone finds. Only RCS groups can be left.
    groups: true,
    group_members: true,
    // Of RCS groups: their name, and who is in them.
    group_care: true,
    group_removal: true,
    readers: true,
    // The phone's contacts and typed numbers; blocking them on the phone.
    people: true,
    // The pictures the phone's contacts have.
    photos: true,
    // SMS and MMS, which the phone's carrier may charge for.
    carrier_texts: true,
    sim_cards: true,
    phone_book: true,
    top_people: true,
    who_reacted: true,
    // "Ann joined", as the phone writes it.
    service_lines: true,
    // The phone has it.
    whole_history: true,
    // The phone's; one is sent as a vCard file.
    contacts: true,
    buttons: true,
    // "Spam & blocked" of the phone.
    blocked_list: true,
    report_spam: true,
    push_key: Some(PUSH_KEY),
    ..Features::NONE
};

/// The accounts (paired phones), each in a directory of `root`.
pub fn accounts(root: impl Into<PathBuf>) -> Accounts<GoogleMessages> {
    Accounts::new(root, GoogleMessages::default())
}

/// The same, where the shell can run Google's check in a browser window.
pub fn accounts_with(
    root: impl Into<PathBuf>,
    window: Arc<dyn CheckWindow>,
) -> Accounts<GoogleMessages> {
    let network = GoogleMessages {
        window: Some(window),
        ..GoogleMessages::default()
    };
    let root = root.into();
    profile::sweep(&root);
    Accounts::new(root, network)
}

// What is done about a conversation, by the phone's numbers.
const DELETE: i32 = 1;
pub(crate) const UNBLOCK: i32 = 2;
const UNARCHIVE: i32 = 3;
const ARCHIVE: i32 = 4;
const MUTE: i32 = 5;
const UNMUTE: i32 = 6;
const BLOCK: i32 = 7;
pub(crate) const BLOCK_AND_REPORT: i32 = 8;
pub(crate) const REPORT: i32 = 9;
const MARK_UNREAD: i32 = 14;

/// The number a private conversation is with.
pub(crate) fn number_of(chat: &Chat) -> Option<String> {
    let number = chat.extra["with"]["number"].as_str()?;
    (!number.is_empty()).then(|| number.to_owned())
}

/// A chat something may be sent in now. Only [`Phone::way_out`] makes one, and
/// nothing is sent without one.
struct WayOut {
    chat: Chat,
    /// The person has not allowed SMS and MMS: by RCS or not at all.
    only_rcs: bool,
}

fn message_of(
    way: &WayOut,
    id: &str,
    parts: Vec<wire::Part>,
    reply: Option<String>,
) -> wire::SendMessage {
    let chat = &way.chat;
    wire::SendMessage {
        force_rcs: way.only_rcs,
        conversation: chat.id.clone(),
        payload: Some(wire::Payload {
            temporary: id.to_owned(),
            conversation: chat.id.clone(),
            sender: convert::sender_in(chat),
            parts,
            temporary_again: id.to_owned(),
        }),
        sim: convert::sim_of(chat),
        temporary: id.to_owned(),
        reply: reply.map(|message| wire::ReplyTo { message }),
    }
}

/// How long things are waited for; the tests wait less.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Pace {
    /// After pairing or connecting, until the phone and the relay are ready.
    pub settle: Duration,
    pub acknowledge: Duration,
    pub ping: Duration,
    /// How long the phone may take to answer.
    pub answer: Duration,
    /// The same as a pairing begins.
    pub phone: Duration,
    /// How long the person has to pick the emoji.
    pub pick: Duration,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            settle: Duration::from_secs(2),
            acknowledge: Duration::from_secs(5),
            ping: Duration::from_secs(60),
            answer: Duration::from_secs(45),
            phone: Duration::from_secs(30),
            // As long as the phone may find the question.
            pick: Duration::from_secs(300),
        }
    }
}

pub struct GoogleMessages {
    pub(crate) hosts: Hosts,
    pub(crate) pace: Pace,
    /// The clock on the wall, in Unix milliseconds: it goes on while the
    /// device sleeps. The tests have their own.
    pub(crate) wall: fn() -> i64,
    /// Where Google's check runs; without it, requests go without its result.
    pub(crate) window: Option<Arc<dyn CheckWindow>>,
}

impl Default for GoogleMessages {
    fn default() -> Self {
        Self {
            hosts: Hosts::default(),
            pace: Pace::default(),
            wall: now,
            window: None,
        }
    }
}

#[async_trait]
impl Protocol for GoogleMessages {
    /// The Google account and its phone.
    fn user(&self, dir: &Path, _identity: &Identity) -> String {
        Session::load(dir)
            .ok()
            .map(|session| session.account.user)
            .unwrap_or_default()
    }

    fn network(&self) -> crm_chat_core::Network {
        crm_chat_core::Network::GoogleMessages
    }

    /// Conversations have the phone's own ids.
    fn one(&self, _: &str, _: &Chat) -> Option<One> {
        None
    }

    fn features(&self) -> &'static Features {
        &FEATURES
    }

    fn login_page(&self) -> Option<LoginPage> {
        Some(google::login_page())
    }

    fn window_is_done(&self, login: &WindowLogin) -> bool {
        google::is_logged_in(login, &self.hosts)
    }

    async fn finish_window(&self, _dir: &Path, _login: WindowLogin) -> Result<Option<Identity>> {
        // Still on Google's login; what follows it is `after_window`.
        Ok(None)
    }

    async fn after_window(&self, login: WindowLogin, desk: LoginDesk) -> Result<Identity> {
        google::pair(&self.hosts, self.pace, self.window.as_ref(), login, desk).await
    }

    async fn open(&self, dir: &Path, hub: Hub) -> Result<Arc<dyn Client>> {
        let session = Session::load(dir)?;
        let relay = google::relay(&self.hosts, dir)?;
        sims::settle_chats(&hub)?;
        ways::settle(&hub)?;
        sims::know_numbers(&hub)?;
        Ok(Arc::new(Phone {
            google: Arc::clone(relay.google()),
            hosts: self.hosts.clone(),
            relay: tokio::sync::Mutex::new(relay),
            learned: AtomicBool::new(false),
            session: Mutex::new(session),
            dir: dir.to_owned(),
            hub,
            pace: self.pace,
            wall: self.wall,
            window: self.window.clone(),
            unproven: Mutex::default(),
            renewing: tokio::sync::Mutex::default(),
            renewed_for: AtomicI64::new(0),
            over: tokio::sync::Notify::new(),
            closed: AtomicBool::new(false),
            waiting: Mutex::default(),
            taken: Mutex::default(),
            updates: Mutex::default(),
            sent: Mutex::default(),
            skip: AtomicUsize::new(0),
            unreadable: AtomicUsize::new(0),
            listed: AtomicBool::new(false),
            elsewhere: AtomicBool::new(false),
            silent: AtomicBool::new(false),
            book: tokio::sync::Mutex::default(),
            book_changed: tokio::sync::Notify::new(),
            cards: Mutex::default(),
            cards_came: tokio::sync::Notify::new(),
            held_faces: Mutex::default(),
        }))
    }
}

/// An incoming item the phone sent.
pub(crate) const FROM_PHONE: i64 = 19;

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// How far a message sent from here is.
enum Sending {
    /// Being handed to the phone; its own id once its copy has come.
    Handing(Option<String>),
    /// Handed over without its copy: its row has the temporary id, or gets it
    /// this moment.
    Handed,
}

pub(crate) struct Phone {
    relay: tokio::sync::Mutex<Relay>,
    /// Where a login by Google account has its cookies.
    google: Arc<Browser>,
    hosts: Hosts,
    learned: AtomicBool,
    session: Mutex<Session>,
    dir: PathBuf,
    pub(crate) hub: Hub,
    pace: Pace,
    wall: fn() -> i64,
    window: Option<Arc<dyn CheckWindow>>,
    /// Why Google did not renew the login for want of its check's result: not
    /// asked again until the person connects the account anew.
    unproven: Mutex<Option<String>>,
    renewing: tokio::sync::Mutex<()>,
    /// When the login was last renewed because a request was refused, in Unix
    /// milliseconds.
    renewed_for: AtomicI64,
    /// Google does not renew this login any more: it is over.
    over: tokio::sync::Notify,
    /// The account's folder may hold another login by now, or be removed: a
    /// renewal that ends later is not saved. Set under `session`'s lock.
    closed: AtomicBool,
    /// Requests the phone has not answered yet.
    waiting: Mutex<HashMap<String, oneshot::Sender<wire::Response>>>,
    /// What arrived and is not acknowledged yet.
    taken: Mutex<Vec<String>>,
    /// The id updates are asked for and sent under.
    updates: Mutex<String>,
    /// Messages sent from here, by their temporary id, until the phone's copy
    /// has taken their place.
    sent: Mutex<HashMap<String, Sending>>,
    /// Updates at the start of a connection that came before, too.
    skip: AtomicUsize,
    unreadable: AtomicUsize,
    listed: AtomicBool,
    /// Another browser gets the updates now.
    elsewhere: AtomicBool,
    /// The page was told that the phone does not answer.
    silent: AtomicBool,
    pub(crate) book: tokio::sync::Mutex<Option<Book>>,
    /// The phone said that its contacts changed.
    pub(crate) book_changed: tokio::sync::Notify,
    /// Contacts that came as messages, not read yet: chat and message.
    cards: Mutex<Vec<(String, String)>>,
    cards_came: tokio::sync::Notify,
    /// Pictures of people that came and are not written to a file yet.
    pub(crate) held_faces: Mutex<HashMap<String, Vec<u8>>>,
}

/// How a connection ends whose login the relay was asked about.
fn end(failed: Failed) -> End {
    match failed {
        Failed::Unknown(_) => End::LoggedOut,
        Failed::Proof(_) | Failed::NotAllowed => End::Refused(Error::from(failed).to_string()),
        Failed::Refused(_) => End::Lost(Error::from(failed).to_string()),
        Failed::Other(why) => End::Lost(why),
    }
}

/// Whether the device slept between two looks at both clocks: by the wall, and
/// by the one that stands still meanwhile.
fn slept(wall: i64, awake: Duration) -> bool {
    u64::try_from(wall).is_ok_and(|wall| Duration::from_millis(wall) > awake + SLEPT)
}

/// A request refused once more, right after the login was renewed.
fn still(failed: Failed) -> Failed {
    match failed {
        Failed::Unknown(code) => Failed::Refused(code),
        failed => failed,
    }
}

impl Phone {
    fn session(&self) -> Session {
        lock(&self.session).clone()
    }

    async fn relay(&self) -> Relay {
        let mut relay = self.relay.lock().await;
        if !self.learned.swap(true, Ordering::Relaxed) {
            relay.learn_version().await;
        }
        relay.clone()
    }

    async fn renewed(&self) -> Result<Session, Failed> {
        let _one = self.renewing.lock().await;
        let session = self.session();
        if !session.wants_renewal() {
            return Ok(session);
        }
        if let Some(why) = lock(&self.unproven).clone() {
            return Err(Failed::Proof(why));
        }
        // Google's page tells the relay of its subscription each time it
        // loads, so a renewal here says it again: one that Google has taken.
        let pushes = taken_push_address(&self.dir).map_or(Pushes::Same, Pushes::To);
        let mut answer = self.renew(&session, &pushes).await;
        let over_address = pushes != Pushes::Same && !matches!(answer, Err(Failed::Proof(_)));
        if let (Err(failed), true) = (&answer, over_address) {
            // The login must not end over the address.
            tracing::warn!(
                "not renewed with the push address (code {:?}): trying without",
                failed.code()
            );
            answer = self.renew(&session, &Pushes::Same).await;
        }
        if let Err(Failed::Proof(why)) = &answer {
            *lock(&self.unproven) = Some(why.clone());
        }
        match answer {
            Ok(session) => Ok(session),
            // It still has some time: tried again later.
            Err(Failed::Other(_)) if session.token_until > now() => Ok(session),
            Err(failed) => {
                if matches!(failed, Failed::Unknown(_)) {
                    self.over.notify_one();
                }
                Err(failed)
            }
        }
    }

    /// The relay does not know a request's login, by the token it had when
    /// `used` was taken: renews it, before its time, and answers what to ask
    /// with once more. Where Google does not renew it either, the login is
    /// over, and the account says so.
    async fn again(&self, used: &Session, code: u16) -> Result<Session, Failed> {
        let _one = self.renewing.lock().await;
        let session = self.session();
        if session.token != used.token {
            // Somebody else did meanwhile.
            return Ok(session);
        }
        let since = now().abs_diff(self.renewed_for.load(Ordering::Relaxed));
        if since < RENEWED_FOR || lock(&self.unproven).is_some() {
            return Err(Failed::Refused(code));
        }
        let answer = self.renew(&session, &Pushes::Same).await;
        match &answer {
            Ok(_) => {
                tracing::warn!("the login was renewed after a refusal (code {code})");
                self.renewed_for.store(now(), Ordering::Relaxed);
            }
            Err(Failed::Unknown(why)) => {
                tracing::warn!("the login is over (code {code}, then {why} for its renewal)");
                self.over.notify_one();
            }
            // The token may have its time yet: only the request is refused.
            Err(Failed::Proof(why)) => {
                *lock(&self.unproven) = Some(why.clone());
                return Err(Failed::Refused(code));
            }
            Err(_) => {}
        }
        answer
    }

    /// Renews the login, which is also how the relay is told where the
    /// account's pushes go. The caller holds `renewing`.
    async fn renew(&self, session: &Session, pushes: &Pushes) -> Result<Session, Failed> {
        // Whether it ran out (while the device slept) before it was renewed.
        tracing::info!(
            "renewing the login; its token has {} minutes left of {}",
            (session.token_until - now()) / 60_000,
            session.token_life / 60_000_000
        );
        let relay = self.relay().await;
        let mut answer = relay.renew(session, None, pushes).await;
        if matches!(answer, Err(Failed::Proof(_))) {
            // Asked for once, with the result of a check run for this.
            answer = self.renew_with_proof(&relay, session, pushes).await;
        }
        let (token, life) = answer?;
        let mut kept = lock(&self.session);
        kept.set_token(token, life);
        // The command that waited for it still ends well.
        if self.closed.load(Ordering::SeqCst) {
            return Ok(kept.clone());
        }
        if let Err(error) = kept.save(&self.dir) {
            tracing::warn!("the renewed login was not saved: {error}");
        }
        Ok(kept.clone())
    }

    async fn renew_with_proof(
        &self,
        relay: &Relay,
        session: &Session,
        pushes: &Pushes,
    ) -> Result<(Vec<u8>, i64), Failed> {
        let what = check::For::Renewal(&session.account.device);
        let web = profile::of_account(&self.dir);
        // It comes by itself, with the person perhaps elsewhere: the weaker
        // way, with nobody asked to click.
        let window = self.window.as_ref();
        let why = match check::prove(window, &self.google, web, what, false).await {
            Ok(proof) => match relay.renew(session, Some(&proof), pushes).await {
                Err(Failed::Proof(_)) => {
                    "its check ran here, but Google did not accept the result".to_owned()
                }
                answer => return answer,
            },
            Err(ran) => format!("the check did not run here: {}", ran.why),
        };
        Err(Failed::Proof(format!(
            "Google renews this login only with the result of its own page's check (code 49), and {why}. The app does not ask again by itself. Try again later, or log in again"
        )))
    }

    // Requests.

    async fn tell_as(&self, id: &str, action: Action, body: &[u8]) -> Result<(), Failed> {
        let session = self.renewed().await?;
        let request = wire::Request {
            id: id.to_owned(),
            action: action as i32,
            plain: Vec::new(),
            sealed: if body.is_empty() {
                Vec::new()
            } else {
                session.keys.seal(body)
            },
            session: lock(&self.updates).clone(),
        };
        let first_list =
            action == Action::ListConversations && !self.listed.swap(true, Ordering::Relaxed);
        let relay = self.relay().await;
        match relay.request(&session, &request, first_list).await {
            // Refused is not taken. It is the same request, by the same ids,
            // so that also a relay that did take it hands it over once.
            Err(Failed::Unknown(code)) => {
                let session = self.again(&session, code).await?;
                let answer = relay.request(&session, &request, first_list).await;
                answer.map_err(still)
            }
            answer => answer,
        }
    }

    /// Asks the phone something its answer does not matter for.
    async fn tell(&self, action: Action, body: &impl prost::Message) -> Result<()> {
        self.awake().await?;
        self.tell_as(&new_id(), action, &body.encode_to_vec())
            .await
            .map_err(Error::from)
    }

    pub(crate) async fn ask<A: prost::Message + Default>(
        &self,
        action: Action,
        body: &impl prost::Message,
    ) -> Result<A> {
        let id = new_id();
        let (answer, answered) = oneshot::channel();
        lock(&self.waiting).insert(id.clone(), answer);
        let asked = async {
            self.tell_as(&id, action, &body.encode_to_vec()).await?;
            tokio::time::timeout(self.pace.answer, answered)
                .await
                .ok()
                .and_then(|answer| answer.ok())
                .ok_or_else(|| Failed::Other(NO_ANSWER.to_owned()))
        }
        .await;
        lock(&self.waiting).remove(&id);
        let response = match asked {
            Ok(response) => response,
            Err(failed) => {
                if failed == Failed::Other(NO_ANSWER.to_owned()) {
                    self.quiet();
                }
                return Err(failed.into());
            }
        };
        let unreadable = || Error::new("Your phone gave an answer this app cannot read");
        if response.sealed.is_empty() {
            return if response.account.is_empty() {
                A::decode(&[][..]).map_err(|_| unreadable())
            } else {
                Err(Error::new(
                    "Your phone uses another Google account for messages now. Try again",
                ))
            };
        }
        let plain = self.session().keys.open(&response.sealed);
        A::decode(&plain.ok_or_else(unreadable)?[..]).map_err(|_| unreadable())
    }

    /// The phone answers nothing.
    fn quiet(&self) {
        if !self.silent.swap(true, Ordering::Relaxed) {
            self.hub.trouble(NO_ANSWER);
        }
    }

    /// The phone said something.
    fn heard(&self) {
        if self.silent.swap(false, Ordering::Relaxed) {
            self.hub.trouble("");
        }
    }

    /// Makes this app the browser that gets the updates.
    async fn activate(&self) -> Result<(), Failed> {
        let id = new_id();
        lock(&self.updates).clone_from(&id);
        self.tell_as(&id, Action::Updates, &[]).await
    }

    /// Takes the updates back from another browser: the person acts here.
    pub(crate) async fn awake(&self) -> Result<()> {
        if self.elsewhere.swap(false, Ordering::Relaxed) {
            self.hub.trouble("");
            self.activate().await?;
        }
        Ok(())
    }

    // The connection.

    async fn listen(&self) -> End {
        let id = new_id();
        let mut refused = false;
        loop {
            let session = match self.renewed().await {
                Ok(session) => session,
                Err(failed) => return end(failed),
            };
            let answer = match self.relay().await.listen(&session, &id).await {
                Ok(answer) => answer,
                // Only a login that is not renewed either is over.
                Err(Failed::Unknown(code)) => match self.again(&session, code).await {
                    Ok(_) if !refused => {
                        refused = true;
                        continue;
                    }
                    Ok(_) => return self.refused(Failed::Refused(code)),
                    Err(failed) => return self.refused(failed),
                },
                Err(failed) => return end(failed),
            };
            refused = false;
            let mut pieces = answer.bytes_stream();
            let mut items = Items::default();
            loop {
                let piece = match tokio::time::timeout(SILENCE, pieces.next()).await {
                    Err(_) => return End::Lost("the relay went silent".to_owned()),
                    Ok(Some(Err(error))) => return End::Lost(error.to_string()),
                    // Its polls end now and then; the next one goes on.
                    Ok(None) => break,
                    Ok(Some(Ok(piece))) => piece,
                };
                for item in items.feed(&piece) {
                    if let Some(end) = self.take(&item).await {
                        return end;
                    }
                }
            }
            tokio::time::sleep(self.pace.settle / 4).await;
        }
    }

    /// As [`end`]; what Google refuses though the login is good, the person
    /// reads at the account: it is tried again, but may not help.
    fn refused(&self, failed: Failed) -> End {
        if matches!(failed, Failed::Refused(_)) {
            self.hub.trouble(&Error::from(failed.clone()).to_string());
            self.silent.store(true, Ordering::Relaxed);
        }
        end(failed)
    }

    /// How a connection ends one of whose first requests failed. Only a
    /// renewal ends a login ([`Phone::again`]). Asked for Google's proof,
    /// though, nothing here tries again by itself.
    fn lost(&self, failed: Failed) -> End {
        match failed {
            Failed::Proof(_) => end(failed),
            Failed::Refused(_) => self.refused(failed),
            failed => End::Lost(Error::from(failed).to_string()),
        }
    }

    async fn take(&self, item: &Value) -> Option<End> {
        let count = at(item, &[4]);
        if !count.is_null() {
            let count = usize::try_from(pblite::read_int(at(count, &[1]))).unwrap_or(0);
            self.skip.store(count, Ordering::Relaxed);
        }
        let incoming = at(item, &[2]);
        if incoming.is_null() {
            return None;
        }
        lock(&self.taken).push(pblite::read_text(at(incoming, &[1])));
        // Whatever its kind: one replayed item too many taken as new changes
        // nothing, a new one taken as old would be lost.
        let old = self
            .skip
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1))
            .is_ok();
        let data = pblite::read_bytes(at(incoming, &[12]));
        if pblite::read_int(at(incoming, &[2])) != FROM_PHONE {
            return None;
        }
        let response = wire::Response::decode(&data[..]).ok()?;
        self.answered(response, old).await
    }

    async fn answered(&self, response: wire::Response, old: bool) -> Option<End> {
        if !response.plain.is_empty() && response.sealed.is_empty() {
            // Not the answer to a request: those are sealed. A pairing's,
            // come again, or the word that this pairing is over.
            let notice = wire::Notice::decode(&response.plain[..]);
            let over = response.action == Action::Updates as i32
                && notice.is_ok_and(|notice| notice.unpaired.is_some());
            return over.then_some(End::LoggedOut);
        }
        if let Some(waiting) = lock(&self.waiting).remove(&response.request) {
            self.heard();
            let _ = waiting.send(response);
            return None;
        }
        if response.action != Action::Updates as i32 || response.sealed.is_empty() {
            return None;
        }
        let Some(plain) = self.session().keys.open(&response.sealed) else {
            let failed = !old && self.unreadable.fetch_add(1, Ordering::Relaxed) + 1 >= UNREADABLE;
            return failed.then(|| {
                End::Refused("Your phone uses other keys now. Log out and pair again".to_owned())
            });
        };
        self.unreadable.store(0, Ordering::Relaxed);
        if !old {
            self.heard();
        }
        match wire::Update::decode(&plain[..]) {
            Ok(update) => {
                if let Err(error) = self.update(update, old).await {
                    tracing::warn!("an update was not kept: {error}");
                }
            }
            Err(error) => tracing::warn!("an update could not be read: {error}"),
        }
        None
    }

    async fn update(&self, update: wire::Update, old: bool) -> Result<()> {
        if let Some(messages) = update.messages {
            for message in messages.messages {
                self.arrived(message, old).await?;
            }
        }
        if let Some(settings) = &update.settings {
            sims::learn(&self.hub, settings, old)?;
        }
        if old {
            // What was so then; the list just fetched is newer.
            return Ok(());
        }
        if let Some(changed) = update.conversations {
            for conversation in changed.conversations {
                self.keep_chat(conversation)?;
            }
        }
        if let Some(typing) = update.typing.and_then(|update| update.typing) {
            let who = typing.person.unwrap_or_default().number;
            let action = if typing.typing == 1 {
                Activity::Typing
            } else {
                Activity::Cancel
            };
            self.hub.typing(&typing.conversation, &who, action);
        }
        match update.alert.map(|alert| alert.kind) {
            // Another browser is the active one now.
            Some(1 | 7 | 8) if !self.elsewhere.swap(true, Ordering::Relaxed) => {
                self.hub.trouble(ELSEWHERE);
            }
            Some(2) if self.elsewhere.swap(false, Ordering::Relaxed) => self.hub.trouble(""),
            Some(17) => self.contacts_changed().await,
            _ => {}
        }
        Ok(())
    }

    // What the phone has.

    /// Answers when the chat's messages held here are behind the phone's.
    pub(crate) fn keep_chat(&self, mut conversation: wire::Conversation) -> Result<bool> {
        convert::complete_conversation(&mut conversation);
        if conversation.id.is_empty() {
            return Ok(false);
        }
        let rules = Rules::of(&self.hub);
        self.hub.batch(|batch| {
            for person in &conversation.people {
                let Some(id) = person.id.as_ref().filter(|_| !person.is_me) else {
                    continue;
                };
                let name = convert::name(person);
                batch.person(&id.id, &name)?;
                // Typing names them by number.
                if !id.number.is_empty() {
                    batch.person(&id.number, &name)?;
                }
            }
            batch.chat(&conversation.id, |chat| {
                convert::chat(chat, &conversation, &rules);
            })
        })?;
        let latest = &conversation.latest;
        let held = latest.is_empty() || self.hub.find_message(&conversation.id, latest)?.is_some();
        Ok(!held && !matches!(conversation.folder, 3 | 5..=8))
    }

    /// The chats, then the latest messages of those that are behind.
    async fn sync(&self) -> Result<()> {
        let known: HashMap<String, i64> = self
            .hub
            .chats()?
            .into_iter()
            .map(|chat| (chat.id, chat.date))
            .collect();
        let mut behind = Vec::new();
        for folder in [1, 2] {
            let mut cursor = None;
            let mut listed = 0;
            loop {
                let page: wire::Conversations = self
                    .ask(
                        Action::ListConversations,
                        &wire::ListConversations {
                            count: CHATS,
                            folder,
                            cursor: cursor.clone(),
                        },
                    )
                    .await?;
                listed += page.conversations.len();
                let empty = page.conversations.is_empty();
                for mut conversation in page.conversations {
                    convert::complete_conversation(&mut conversation);
                    let id = conversation.id.clone();
                    if self.keep_chat(conversation)? {
                        behind.push(id);
                    }
                }
                // Of the archive, the first page.
                if empty || page.cursor.is_none() || page.cursor == cursor || folder == 2 {
                    break;
                }
                if listed >= CHATS_MOST {
                    break;
                }
                cursor = page.cursor;
            }
        }
        self.hub.ready();
        for id in behind.into_iter().take(FILLED) {
            let since = known.get(&id).copied();
            self.fetch(&id, None, since).await?;
        }
        Ok(())
    }

    /// Fetches a page of messages. Those after `since` are news.
    pub(crate) async fn fetch(
        &self,
        chat: &str,
        before: Option<&Message>,
        since: Option<i64>,
    ) -> Result<bool> {
        let answer: wire::Messages = self
            .ask(
                Action::ListMessages,
                &wire::ListMessages {
                    conversation: chat.to_owned(),
                    count: PAGE,
                    cursor: before.map(|message| wire::Cursor {
                        id: convert::whole(&message.id).to_owned(),
                        at: message.at,
                    }),
                },
            )
            .await?;
        let more = i64::try_from(answer.messages.len()).unwrap_or(0) >= PAGE;
        let row = self.hub.find_chat(chat)?;
        let mut messages = answer.messages;
        messages.sort_by_key(|message| message.at);
        let mut rows = Vec::new();
        for mut message in messages {
            convert::complete(&mut message);
            if message.conversation.is_empty() {
                message.conversation = chat.to_owned();
            }
            let state = message.status.as_ref().map_or(0, |status| status.status);
            match convert::state(state) {
                State::Deleted => {}
                state => {
                    let kept = convert::message(&self.hub, row.as_ref(), &message)?;
                    let mut replaces = self.copy_of(&message).await?.map(str::to_owned);
                    for mut row in kept {
                        self.with_card(&mut row)?;
                        rows.push((row, state, replaces.take()));
                    }
                }
            }
        }
        let new: Vec<&Message> = rows.iter().map(|(row, ..)| row).collect();
        let needless = ways::needless(&self.hub, chat, &new, !more)?;
        rows.retain(|(row, ..)| !needless.contains(&row.id));
        self.hub.batch(|batch| {
            let (mut delivered, mut read) = (0, 0);
            for (row, state, replaces) in rows {
                match state {
                    State::Delivered => delivered = delivered.max(row.at),
                    State::Read => read = read.max(row.at),
                    _ => {}
                }
                let live = since.is_some_and(|since| since > 0 && row.at > since);
                batch.message(row, replaces.as_deref(), live)?;
            }
            batch.chat(chat, |row| {
                row.delivered = row.delivered.max(delivered).max(read);
                row.read_out = row.read_out.max(read);
            })
        })?;
        self.hub.deleted(chat, &needless)?;
        Ok(more)
    }

    /// A message came, or one held here changed.
    async fn arrived(&self, mut text: wire::Text, old: bool) -> Result<()> {
        convert::complete(&mut text);
        let (id, chat) = (text.id.clone(), text.conversation.clone());
        if id.is_empty() || chat.is_empty() {
            return Ok(());
        }
        let hub = &self.hub;
        let known = hub.find_message(&chat, &id)?;
        if old && known.is_some() {
            // How it was then; what is held is newer.
            return Ok(());
        }
        let status = text.status.as_ref().map_or(0, |status| status.status);
        let state = convert::state(status);
        match state {
            State::Notice if crate::service::line(None, &text).is_none() => return Ok(()),
            State::Deleted => return self.forget(&chat, &id),
            _ => {}
        }
        if let Some(person) = &text.person {
            if !person.is_me {
                hub.person(&text.sender, &convert::name(person))?;
            }
        }
        let row = hub.find_chat(&chat)?;
        if row.is_none() {
            // Its conversation follows on its own.
            let title = text.person.as_ref().map(convert::name);
            hub.chat(&chat, |chat| chat.title = title.unwrap_or_default())?;
        }
        let mut messages = convert::message(hub, row.as_ref(), &text)?;
        if state == State::Notice {
            let new: Vec<&Message> = messages.iter().collect();
            let first = hub.newest(&chat, 1)?.is_empty();
            let needless = ways::needless(hub, &chat, &new, first)?;
            messages.retain(|line| !needless.contains(&line.id));
            hub.deleted(&chat, &needless)?;
        }
        let mut replaces = self.copy_of(&text).await?;
        let at = text.at / 1000;
        for mut message in messages {
            self.with_card(&mut message)?;
            if message.edited {
                // Its words before stay with it.
                hub.edited(&chat, &message.id, &message.text, Vec::new())?;
            }
            hub.message(message, replaces.take())?;
        }
        if matches!(state, State::Delivered | State::Read) {
            hub.chat(&chat, |row| {
                row.delivered = row.delivered.max(at);
                if state == State::Read {
                    row.read_out = row.read_out.max(at);
                }
            })?;
        }
        Ok(())
    }

    /// The row of ours that the phone's copy of a message takes the place of.
    /// The copy comes on its own, or with a page of history before that.
    async fn copy_of<'a>(&self, text: &'a wire::Text) -> Result<Option<&'a str>> {
        let temporary = text.temporary.as_str();
        if temporary.is_empty() {
            return Ok(None);
        }
        let handed = {
            let mut sent = lock(&self.sent);
            match sent.get_mut(temporary) {
                // `send` answers with the phone's id.
                Some(Sending::Handing(own)) => {
                    *own = Some(text.id.clone());
                    return Ok(None);
                }
                Some(Sending::Handed) => sent.remove(temporary).is_some(),
                None => false,
            }
        };
        // `send` has just answered: the kit may not have named the row yet.
        for _ in 0..100 {
            let named = self.hub.find_message(&text.conversation, temporary)?;
            if !handed || named.is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        Ok(Some(temporary))
    }

    /// Takes a message away, with its further files.
    fn forget(&self, chat: &str, id: &str) -> Result<()> {
        let mut ids = vec![id.to_owned()];
        for part in 1.. {
            let part = convert::part_id(id, part);
            if self.hub.find_message(chat, &part)?.is_none() {
                break;
            }
            ids.push(part);
        }
        self.hub.deleted(chat, &ids)
    }

    // What goes on besides listening.

    async fn acknowledging(&self) -> End {
        let mut looked = ((self.wall)(), Instant::now());
        loop {
            tokio::time::sleep(self.pace.acknowledge).await;
            let before = std::mem::replace(&mut looked, ((self.wall)(), Instant::now()));
            if slept(looked.0 - before.0, looked.1 - before.1) {
                // The login is looked at as it connects, not at the next send.
                tracing::warn!(
                    "the device slept for {} minutes: connecting again",
                    (looked.0 - before.0) / 60_000
                );
                return End::Lost("the device slept".to_owned());
            }
            let session = match self.renewed().await {
                Ok(session) => session,
                Err(failed) => return end(failed),
            };
            let taken = std::mem::take(&mut *lock(&self.taken));
            if taken.is_empty() {
                continue;
            }
            match self.relay().await.acknowledge(&session, &taken).await {
                Ok(()) => {}
                // Tried again with the next ones. Whether the login still
                // counts, the long poll says.
                Err(_) => lock(&self.taken).extend(taken),
            }
        }
    }

    async fn upkeep(&self) -> End {
        tokio::time::sleep(self.pace.settle).await;
        if let Err(failed) = self.activate().await {
            return self.lost(failed);
        }
        while let Err(error) = self.sync().await {
            tracing::debug!("the chats were not fetched: {error}");
            tokio::time::sleep(self.pace.ping).await;
        }
        self.contacts_and_faces(false).await;
        loop {
            tokio::select! {
                () = tokio::time::sleep(self.pace.ping) => {}
                () = self.book_changed.notified() => {
                    // Several changes come as several words.
                    tokio::time::sleep(self.pace.settle).await;
                    self.contacts_and_faces(true).await;
                    continue;
                }
                () = self.cards_came.notified() => {
                    self.read_cards().await;
                    continue;
                }
            }
            let was_silent = self.silent.load(Ordering::Relaxed);
            let answer: Result<wire::Empty> =
                self.ask(Action::Ping, &wire::Ping { active: true }).await;
            if was_silent && answer.is_ok() {
                // Back after a while: what it had meanwhile.
                if let Err(failed) = self.activate().await {
                    return self.lost(failed);
                }
                if let Err(error) = self.sync().await {
                    tracing::debug!("the chats were not fetched: {error}");
                }
            }
        }
    }

    /// `changed`: the phone says that something about them did.
    async fn contacts_and_faces(&self, changed: bool) {
        if let Err(error) = self.refresh_contacts().await {
            tracing::debug!("the contacts were not fetched: {error}");
        }
        if let Err(error) = self.chat_faces(changed).await {
            tracing::debug!("the contacts' pictures were not fetched: {error}");
        }
    }

    /// A contact that came is read before it is shown as one; what was read
    /// of it stays when its message comes again.
    fn with_card(&self, row: &mut Message) -> Result<()> {
        if !row.media.as_ref().is_some_and(convert::is_card) {
            return Ok(());
        }
        let known = self.hub.find_message(&row.chat, &row.id)?;
        match known.filter(|known| !known.contacts.is_empty()) {
            Some(known) => {
                row.contacts = known.contacts;
                row.media = None;
            }
            None => {
                lock(&self.cards).push((row.chat.clone(), row.id.clone()));
                self.cards_came.notify_one();
            }
        }
        Ok(())
    }

    async fn read_cards(&self) {
        let cards = std::mem::take(&mut *lock(&self.cards));
        for (chat, id) in cards {
            if let Err(error) = self.read_card(&chat, &id).await {
                // It stays a file, which can be saved.
                tracing::debug!("a contact was not read: {error}");
            }
        }
    }

    async fn read_card(&self, chat: &str, id: &str) -> Result<()> {
        let Some(mut row) = self.hub.find_message(chat, id)? else {
            return Ok(());
        };
        let Some(media) = row.media.take().filter(convert::is_card) else {
            return Ok(());
        };
        if media.size > CARD_LIMIT {
            return Ok(());
        }
        let Some(source) = self.hub.file_source(media.file)? else {
            return Ok(());
        };
        let bytes = self.download(&source).await?;
        let text = String::from_utf8_lossy(&bytes);
        let name = media.name.trim_end_matches(".vcf");
        row.contacts = text
            .split("BEGIN:VCARD")
            .skip(1)
            .map(|card| Contact::from_vcard(name, card))
            .filter(|contact| !contact.shown().is_empty())
            .collect();
        if row.contacts.is_empty() {
            return Ok(());
        }
        self.hub.old_message(row)
    }

    async fn upload(&self, file: OutFile) -> Result<wire::Part> {
        let session = self.renewed().await?;
        let length = i64::try_from(file.bytes.len()).unwrap_or_default();
        let (sealed, key) = crypto::seal_file(&file.bytes)?;
        let relay = self.relay().await;
        let id = match relay.put_file(&session, sealed.clone(), &file.mime).await {
            // Only a file so far: nothing is sent by it.
            Err(Failed::Unknown(code)) => {
                let session = self.again(&session, code).await?;
                let id = relay.put_file(&session, sealed, &file.mime).await;
                id.map_err(still)?
            }
            id => id?,
        };
        let size = (file.width > 0 && file.height > 0).then(|| wire::Size {
            width: file.width.into(),
            height: file.height.into(),
        });
        Ok(wire::Part {
            file: Some(wire::File {
                format: convert::format(&file.mime),
                id,
                name: file.name,
                length,
                size,
                key: key.to_vec(),
                mime: file.mime,
                ..Default::default()
            }),
            ..Default::default()
        })
    }
}

/// Whether an id is one of ours, in that form, and none of the phone's.
fn uuid_like(id: &str) -> bool {
    id.len() == 36 && id.bytes().filter(|b| *b == b'-').count() == 4
}

/// The temporary id of a message, in the web client's form. The same message
/// sent again has the same one.
fn temporary(local: &str) -> String {
    let hex = local.rsplit('-').next().unwrap_or_default();
    let bytes: Option<Vec<u8>> = (0..16)
        .map(|at| u8::from_str_radix(hex.get(at * 2..at * 2 + 2)?, 16).ok())
        .collect();
    match bytes.and_then(|bytes| bytes.try_into().ok()) {
        Some(bytes) => uuid_of(bytes),
        None => new_id(),
    }
}

#[async_trait]
impl Client for Phone {
    async fn run(&self) -> End {
        self.hub.updating();
        self.unreadable.store(0, Ordering::Relaxed);
        self.elsewhere.store(false, Ordering::Relaxed);
        *lock(&self.unproven) = None;
        let end = tokio::select! {
            end = self.listen() => end,
            end = self.acknowledging() => end,
            end = self.upkeep() => end,
            () = self.over.notified() => End::LoggedOut,
        };
        tracing::info!("the connection ended: {end:?}");
        // No answer can come any more.
        lock(&self.waiting).clear();
        end
    }

    async fn send(&self, message: Outgoing) -> Result<Sent> {
        self.awake().await?;
        let mut way = self.way_out(&message.chat).await?;
        let words = |text: String| wire::Part {
            words: Some(wire::Words { text }),
            ..Default::default()
        };
        let (mut parts, mut after) = (Vec::new(), None);
        let card = convert::card_file(&message.contacts);
        if let Some(file) = message.file.or(card) {
            parts.push(self.upload(file).await?);
            // That took a while: the chat may go another way by now.
            way = self.way_out(&message.chat).await?;
        }
        if !message.text.is_empty() {
            // RCS has no words under a file: they are a message of their own.
            if !parts.is_empty() && way.chat.carriage == Some(Carriage::Rcs) {
                after = Some(message.text);
            } else {
                parts.push(words(message.text));
            }
        }
        let id = temporary(&message.local);
        // SMS has no replies: it goes as a plain message there.
        let reply = message
            .reply
            .filter(|to| convert::way_of(to) == Some(Carriage::Rcs))
            .map(|to| convert::phone_id(&to));
        let at = now();
        lock(&self.sent).insert(id.clone(), Sending::Handing(None));
        let answer = self.hand_over(&way, &id, parts, reply).await;
        // The phone's own copy says more than its answer.
        let copied = matches!(lock(&self.sent).get(&id), Some(Sending::Handing(Some(_))));
        let taken = match answer {
            _ if copied => true,
            Ok(taken) => taken,
            Err(error) => {
                lock(&self.sent).remove(&id);
                return Err(error);
            }
        };
        let words = match after {
            Some(text) => self.words_after(&way.chat.id, text, at + 1, taken).await,
            None => Ok(()),
        };
        let own = {
            let mut sent = lock(&self.sent);
            match sent.remove(&id) {
                Some(Sending::Handing(Some(own))) => Some(own),
                _ if words.is_err() => None,
                _ => {
                    sent.insert(id.clone(), Sending::Handed);
                    None
                }
            }
        };
        words?;
        Ok(Sent {
            link: None,
            expires: None,
            pending: own.is_none(),
            id: own.unwrap_or(id),
            at,
            extra: Value::Null,
        })
    }

    async fn resend(&self, message: &Message) -> Result<bool> {
        if message.id.starts_with("local-") || uuid_like(&message.id) {
            // The phone never had it.
            return Ok(false);
        }
        self.awake().await?;
        let way = self.way_out(&message.chat).await?;
        let rcs = convert::way_of(message) == Some(Carriage::Rcs);
        if way.only_rcs && !rcs {
            return Err(Error::new(CARRIER_OFF));
        }
        self.tell(
            Action::Resend,
            &wire::Resend {
                message: convert::phone_id(message),
                as_rcs: way.only_rcs,
            },
        )
        .await?;
        Ok(true)
    }

    async fn read(&self, chat: &str, newest: &Message, _read: &[Message]) -> Result<()> {
        self.tell(
            Action::MarkRead,
            &wire::MarkRead {
                conversation: chat.to_owned(),
                message: convert::phone_id(newest),
            },
        )
        .await
    }

    async fn react(&self, message: &Message, emoji: &str, add: bool) -> Result<()> {
        self.awake().await?;
        // By SMS a reaction is a text of its own.
        let way = self.way_out(&message.chat).await?;
        if way.only_rcs && convert::way_of(message) != Some(Carriage::Rcs) {
            return Err(Error::new(CARRIER_OFF));
        }
        let other = message.reactions.iter().any(|r| r.mine && r.emoji != emoji);
        let request = wire::React {
            message: convert::phone_id(message),
            emoji: Some(convert::emoji(emoji)),
            action: match (add, other) {
                (false, _) => 2,
                (true, false) => 1,
                (true, true) => 3,
            },
            sim: convert::sim_of(&way.chat),
        };
        let answer: wire::Success1 = self.ask(Action::React, &request).await?;
        if answer.success {
            Ok(())
        } else {
            Err(Error::new("Your phone did not take the reaction"))
        }
    }

    async fn delete(&self, messages: &[Message], _everyone: bool) -> Result<()> {
        self.awake().await?;
        let mut done: Vec<&str> = Vec::new();
        for message in messages {
            let id = convert::whole(&message.id);
            if done.contains(&id) {
                continue;
            }
            let request = wire::DeleteMessage {
                message: convert::phone_id(message),
            };
            let answer: wire::Success2 = self.ask(Action::DeleteMessage, &request).await?;
            if !answer.success {
                return Err(Error::new("Your phone did not delete the message"));
            }
            self.forget(&message.chat, id)?;
            done.push(id);
        }
        Ok(())
    }

    async fn typing(&self, chat: &str, activity: Activity) -> Result<()> {
        if self.elsewhere.load(Ordering::Relaxed) {
            return Ok(());
        }
        let row = self.hub.find_chat(chat)?;
        // SMS has no typing.
        if !row
            .as_ref()
            .is_some_and(|row| row.carriage == Some(Carriage::Rcs))
        {
            return Ok(());
        }
        self.tell(
            Action::Typing,
            &wire::Typing {
                typing: Some(wire::TypingIn {
                    conversation: chat.to_owned(),
                    typing: activity != Activity::Cancel,
                }),
                sim: row.as_ref().and_then(convert::sim_of),
            },
        )
        .await
    }

    async fn set_muted(&self, chat: &str, muted: bool) -> Result<()> {
        self.act(chat, if muted { MUTE } else { UNMUTE }, None)
            .await
    }

    async fn set_marked_unread(&self, chat: &str, unread: bool) -> Result<()> {
        if unread {
            return self.act(chat, MARK_UNREAD, None).await;
        }
        match self.hub.last_message(chat)? {
            Some(last) => self.read(chat, &last, &[]).await,
            None => Ok(()),
        }
    }

    async fn set_archived(&self, chat: &str, archived: bool) -> Result<()> {
        self.act(chat, if archived { ARCHIVE } else { UNARCHIVE }, None)
            .await
    }

    /// The phone's "Delete", for this phone only. A group of RCS is left
    /// first: it would come back with its next message.
    async fn delete_chat(&self, chat: &str, everyone: bool) -> Result<()> {
        if everyone {
            return Err(Error::new(
                "A text conversation is deleted on your phone only",
            ));
        }
        let row = self
            .hub
            .find_chat(chat)?
            .ok_or_else(|| Error::new("The chat is not here any more"))?;
        let leaves = row.group && row.extra["rcs"] == true && !row.left;
        if leaves {
            self.leave(&row).await?;
            self.hub.chat(chat, |row| row.left = true)?;
        }
        let deleted = self.act(chat, DELETE, number_of(&row)).await;
        deleted.map_err(|error| {
            if leaves {
                Error::new(format!(
                    "You left the group, but it is not deleted: {error}"
                ))
            } else {
                error
            }
        })
    }

    async fn create_group(&self, title: &str, members: &[String]) -> Result<String> {
        self.group_of(title, members).await
    }

    async fn leave_group(&self, chat: &str) -> Result<()> {
        let row = self
            .hub
            .find_chat(chat)?
            .ok_or_else(|| Error::new("The chat is not here any more"))?;
        self.leave(&row).await
    }

    async fn group_members(&self, chat: &str, _: Option<&str>) -> Result<MemberPage> {
        self.people_of(chat)
    }

    async fn own_role(&self, chat: &str) -> Result<Role> {
        self.role(chat)
    }

    async fn edit_rule(&self, chat: &str) -> Result<EditRule> {
        self.may_edit(chat)
    }

    async fn roster(&self, chat: &str, _: MemberFilter) -> Result<Vec<(String, Role)>> {
        self.everyone(chat)
    }

    async fn set_title(&self, chat: &str, title: &str) -> Result<()> {
        self.rename_chat(chat, title).await
    }

    async fn add_member(&self, chat: &str, user: &str) -> Result<()> {
        self.add(chat, user).await
    }

    /// Only taking someone out: there are no admins.
    async fn set_role(&self, chat: &str, user: &str, role: Role) -> Result<()> {
        if role != Role::Left {
            return Err(Error::new("People can only be added here and taken out"));
        }
        self.remove(chat, user).await
    }

    async fn read_by(&self, message: &Message) -> Result<ReadBy> {
        self.readers(message)
    }

    async fn find_chats(&self, query: &str) -> Result<Vec<String>> {
        self.find(query).await
    }

    async fn contacts(&self) -> Result<Vec<Contact>> {
        self.contact_cards().await
    }

    async fn contact_chat(&self, contact: &Contact) -> Result<Option<String>> {
        self.chat_of(contact).await.map(Some)
    }

    /// As Google's page tells the relay of its browser's subscription: with a
    /// renewal of the login.
    async fn set_push(&self, address: Option<&WebPushAddress>) -> Result<()> {
        let _one = self.renewing.lock().await;
        if let Some(why) = lock(&self.unproven).clone() {
            return Err(Failed::Proof(why).into());
        }
        let pushes = address.map_or(Pushes::Off, |address| Pushes::To(address.clone()));
        let on = address.is_some();
        match self.renew(&self.session(), &pushes).await {
            Ok(_) => {
                tracing::info!("Google took the push address (one: {on})");
                Ok(())
            }
            // Nothing else follows from it: the login has its token still, and
            // its own renewal says whether it is over.
            Err(failed) => {
                tracing::warn!(
                    "Google did not take the push address (one: {on}, code {:?})",
                    failed.code()
                );
                Err(Error::new(match failed.code() {
                    Some(code) => format!("Google did not take the address (code {code})"),
                    None => "Google did not take the address: it could not be reached, or gave no reason".to_owned(),
                }))
            }
        }
    }

    async fn top_people(&self) -> Result<Vec<Person>> {
        self.top().await
    }

    async fn blocked(&self) -> Result<Vec<Named>> {
        self.blocked_numbers().await
    }

    async fn report_spam(&self, chat: &str) -> Result<()> {
        self.report(chat).await
    }

    async fn spam_chats(&self) -> Result<Vec<String>> {
        self.spam().await
    }

    async fn not_spam(&self, chat: &str) -> Result<()> {
        self.no_spam(chat).await
    }

    async fn find_people(&self, query: &str) -> Result<Vec<Person>> {
        self.search(query).await
    }

    async fn person(&self, user: &str) -> Result<Person> {
        self.who(user).await
    }

    async fn user_of_chat(&self, chat: &str) -> Result<Option<String>> {
        let row = self.hub.find_chat(chat)?.filter(|row| !row.group);
        Ok(row.and_then(|row| row.extra["with"]["id"].as_str().map(str::to_owned)))
    }

    /// Blocks the number on the phone, from its conversation, as the
    /// conversation's own "Block" does; unblocking undoes it.
    async fn relate(&self, user: &str, action: PersonAction, _: &str) -> Result<Person> {
        let code = match action {
            PersonAction::Block => BLOCK,
            PersonAction::Unblock => UNBLOCK,
            _ => return Err(Error::new("Only blocking is done about a number")),
        };
        let row = self
            .with(user)?
            .ok_or_else(|| Error::new("There is no conversation with them. Do it on the phone"))?;
        self.act(&row.id, code, number_of(&row)).await?;
        let blocked = action == PersonAction::Block;
        self.hub.chat(&row.id, |row| {
            row.extra["blocked"] = json!(blocked);
            // One request on the phone is for both.
            if !blocked {
                row.extra["spam"] = json!(false);
            }
            row.left = blocked;
        })?;
        self.person(user).await
    }

    async fn person_chat(&self, user: &str) -> Result<String> {
        self.chat_with(user).await
    }

    async fn profile_photos(&self, user: &str, from: Option<&str>) -> Result<PhotoPage> {
        match from {
            // A contact has one.
            Some(_) => Ok(PhotoPage::default()),
            None => self.photos(user).await,
        }
    }

    async fn carrier_texts(&self) -> Result<bool> {
        Ok(sims::carrier_allowed(&self.hub))
    }

    async fn set_carrier_texts(&self, on: bool) -> Result<()> {
        sims::allow_carrier(&self.hub, on)
    }

    async fn press(&self, message: &Message, button: &str) -> Result<ButtonAnswer> {
        self.awake().await?;
        if button == rich::FETCH {
            let fetch = wire::FetchMessage {
                message: convert::phone_id(message),
            };
            // How it went comes with the message.
            self.tell(Action::FetchMessage, &fetch).await?;
            return Ok(ButtonAnswer::default());
        }
        let taken =
            rich::taking(button).ok_or_else(|| Error::new("This button does nothing here"))?;
        let mut way = self.way_out(&message.chat).await?;
        if way.chat.carriage != Some(Carriage::Rcs) {
            return Err(Error::new(
                "This chat does not go by RCS now, and the answer cannot go another way",
            ));
        }
        // It means nothing as an SMS, whatever the person allows.
        way.only_rcs = true;
        // It shows once the phone hands over its own copy.
        let there = self.hand_over(&way, &new_id(), vec![taken], None).await?;
        let mut answer = ButtonAnswer::default();
        if !there {
            "Your phone does not answer. This goes once it is back".clone_into(&mut answer.text);
        }
        Ok(answer)
    }

    async fn phone_book(&self) -> Result<Vec<ContactMatch>> {
        self.phone_contacts().await
    }

    async fn sim_cards(&self, chat: &str) -> Result<Vec<SimCard>> {
        Ok(Rules::of(&self.hub).choices(&self.kept(chat)?))
    }

    /// Nothing is said to the phone: each message says which card it goes by.
    async fn set_sim_card(&self, chat: &str, sim: &str) -> Result<()> {
        let rules = Rules::of(&self.hub);
        rules.choose(&mut self.kept(chat)?, sim)?;
        self.hub.chat(chat, |row| {
            if let Err(error) = rules.choose(row, sim) {
                tracing::warn!("a SIM card was not taken: {error}");
            }
        })
    }

    async fn history(&self, chat: &str, before: Option<&Message>) -> Result<bool> {
        let since = match before {
            Some(_) => None,
            None => self.hub.find_chat(chat)?.map(|row| row.date),
        };
        self.fetch(chat, before, since).await
    }

    async fn download(&self, source: &Value) -> Result<Vec<u8>> {
        if source.get("face").is_some() {
            return self.face(source).await;
        }
        let text = |name: &str| pblite::read_text(&source[name]);
        let key = |name: &str| BASE64.decode(text(name)).unwrap_or_default();
        let (mut id, mut secret) = (text("id"), key("key"));
        if id.is_empty() && !text("message").is_empty() {
            // The phone kept only a small one with the relay: asked for whole.
            let answer: Result<wire::FullSizeImageAnswer> = self
                .ask(
                    Action::FullSizeImage,
                    &wire::FullSizeImage {
                        message: text("message"),
                        part: text("part"),
                    },
                )
                .await;
            let parts = answer
                .ok()
                .and_then(|a| a.message)
                .unwrap_or_default()
                .parts;
            let whole = parts
                .into_iter()
                .filter(|part| part.id.as_deref().unwrap_or_default() == text("part"))
                .find_map(|part| part.file.filter(|file| !file.id.is_empty()));
            (id, secret) = match whole {
                Some(file) => (file.id, file.key),
                None => (text("thumb"), key("thumb_key")),
            };
        }
        if id.is_empty() {
            return Err(Error::new("Your phone does not have this file any more"));
        }
        let session = self.renewed().await?;
        let relay = self.relay().await;
        let mut answer = relay.get_file(&session, &id).await;
        if let Err(Failed::Unknown(code @ 401)) = answer {
            // Not the file: the login.
            let session = self.again(&session, code).await?;
            answer = relay.get_file(&session, &id).await.map_err(still);
        }
        let sealed = match answer {
            Ok(sealed) => sealed,
            Err(Failed::Unknown(_)) => return Err(Error::new("Google no longer has this file")),
            Err(failed) => return Err(failed.into()),
        };
        crypto::open_file(&sealed, &secret)
    }

    async fn logout(&self) -> Result<()> {
        if let Some(profile) = profile::of_account(&self.dir) {
            profile::discard(&profile);
        }
        if has_push_address(&self.dir) {
            // While Google still knows the login.
            let _one = self.renewing.lock().await;
            let session = self.session();
            let off = self.renew(&session, &Pushes::Off);
            if !matches!(tokio::time::timeout(PUSH_OFF_WAIT, off).await, Ok(Ok(_))) {
                tracing::warn!("Google was not told to forget the push address");
            }
        }
        let attempt = self.session().account.attempt;
        let unpair = wire::Attempt { attempt };
        let told = self
            .tell_as(&new_id(), Action::Unpair, &unpair.encode_to_vec())
            .await;
        // Its cookies are ended even if the phone could not be told.
        google::log_out(&self.hosts, &self.google).await?;
        match told {
            Ok(()) | Err(Failed::Unknown(_)) => Ok(()),
            Err(failed) => Err(failed.into()),
        }
    }

    async fn close(&self) {
        {
            // A save going on is through first.
            let _session = lock(&self.session);
            self.closed.store(true, Ordering::SeqCst);
        }
        if let Err(error) = self.google.close() {
            tracing::warn!("Google's cookies were not saved: {error}");
        }
    }
}

impl Phone {
    pub(crate) fn kept(&self, chat: &str) -> Result<Chat> {
        let row = self.hub.find_chat(chat)?;
        row.ok_or_else(|| Error::new("Not a chat of this account"))
    }

    /// Whether something may be sent in a chat now, and how. While the person
    /// has not allowed SMS and MMS, the phone is asked which way the chat goes
    /// at this moment: what is kept here may be old, and one that does not
    /// answer is left nothing, for it could go as SMS once it is back.
    async fn way_out(&self, chat: &str) -> Result<WayOut> {
        let mut row = self.kept(chat)?;
        let only_rcs = !sims::carrier_allowed(&self.hub);
        if only_rcs {
            let conversation = self.conversation(chat).await.map_err(|error| {
                if error.text() == NO_ANSWER {
                    Error::new(NOT_ASKED)
                } else {
                    error
                }
            })?;
            self.keep_chat(conversation)?;
            row = self.kept(chat)?;
            if row.carriage != Some(Carriage::Rcs) && row.closed != Some(Closed::NoReplies) {
                return Err(Error::new(match row.closed {
                    Some(Closed::RcsOff) => RCS_OFF,
                    _ => CARRIER_OFF,
                }));
            }
        }
        if row.closed == Some(Closed::NoReplies) {
            return Err(Error::new(NO_REPLIES));
        }
        Ok(WayOut {
            chat: row,
            only_rcs,
        })
    }

    /// Hands the phone a message. Answers whether the phone took it; if not,
    /// the relay has it, and hands it over once the phone is back.
    async fn hand_over(
        &self,
        way: &WayOut,
        id: &str,
        parts: Vec<wire::Part>,
        reply: Option<String>,
    ) -> Result<bool> {
        let request = message_of(way, id, parts, reply);
        let answer: Result<wire::SendAnswer> = self.ask(Action::SendMessage, &request).await;
        match answer {
            Ok(answer) if answer.status == 1 => Ok(true),
            Ok(answer) if answer.status == 4 => Err(Error::new(
                "Google Messages is not your phone's texting app",
            )),
            Ok(_) => Err(Error::new("Your phone did not take the message")),
            Err(error) if error.text() == NO_ANSWER => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// Sends the words that belong to a file sent just now. The file is on
    /// its way: what goes wrong with them is said at their own row.
    async fn words_after(&self, chat: &str, text: String, at: i64, awake: bool) -> Result<()> {
        let id = new_id();
        self.hub.message(
            Message {
                id: id.clone(),
                chat: chat.to_owned(),
                at,
                outgoing: true,
                sender: convert::ME.to_owned(),
                text: text.clone(),
                sending: Some(Fate::Pending),
                ..Message::default()
            },
            None,
        )?;
        let parts = vec![wire::Part {
            words: Some(wire::Words { text }),
            ..Default::default()
        }];
        let sent = async {
            // It did not answer for the file: no second wait.
            if !awake && !sims::carrier_allowed(&self.hub) {
                return Err(Error::new(NOT_ASKED));
            }
            let way = self.way_out(chat).await?;
            if awake {
                return self.hand_over(&way, &id, parts, None).await.map(drop);
            }
            let request = message_of(&way, &id, parts, None);
            self.tell(Action::SendMessage, &request).await
        };
        match sent.await {
            Ok(()) => Ok(()),
            Err(error) => self.hub.failed(chat, &id, error.text(), true),
        }
    }

    /// Does one of the numbered actions about a conversation; `number` is
    /// whom it is with, where the action is about them too.
    pub(crate) async fn act(&self, chat: &str, action: i32, number: Option<String>) -> Result<()> {
        self.change(wire::UpdateConversation {
            action,
            conversation: chat.to_owned(),
            block: matches!(action, BLOCK | BLOCK_AND_REPORT | REPORT)
                .then_some(wire::Block { place: 1 }),
            about: Some(wire::About {
                conversation: chat.to_owned(),
                number,
            }),
            name: None,
        })
        .await
    }

    pub(crate) async fn change(&self, change: wire::UpdateConversation) -> Result<()> {
        self.awake().await?;
        let answer: wire::Success1 = self.ask(Action::UpdateConversation, &change).await?;
        if answer.success {
            Ok(())
        } else {
            Err(Error::new("Your phone did not change the chat"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sleep_shows_between_the_two_clocks() {
        let tick = Duration::from_secs(5);
        assert!(!slept(5_000, tick));
        assert!(!slept(64_000, tick));
        assert!(slept(3 * 60 * 60 * 1000, tick));
        // The clock was set back.
        assert!(!slept(-60_000, tick));
    }
}
