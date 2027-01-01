//! Pairing through a Google account, as Messages for web does it now: the
//! person logs in on Google's own page in a window, the relay names the
//! account's phones, and the person picks on the phone the emoji shown
//! here. The keys come from a handshake with the phone (`ukey2`).
//!
//! Google's own page also sends the result of a check that runs in it
//! (BotGuard): `check` runs that in a browser window, once a login. With the
//! last message of the handshake it sends a fixed sentence (`STATEMENT`), and
//! so does this app: a phone refuses the pairing without it. Where a phone
//! does not take it, or Google does not take the check's result, the login
//! ends and says so (`docs/plans/new-networks.md`).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crm_chat_account_kit::{Identity, LoginDesk};
use crm_chat_core::Reach;
use crm_chat_network::{Error, LoginPage, Result, WindowLogin};
use crm_chat_web_session::{Ask, Browser, Session as Cookies};
use futures::StreamExt;
use prost::Message as _;
use tokio::sync::{mpsc, Notify};
use url::Url;

use crate::check::{self, CheckWindow, NotRun};
use crate::client::{Pace, FROM_PHONE, SILENCE};
use crate::convert::ME;
use crate::crypto::{self, Keys};
use crate::emoji;
use crate::pblite::{self, at, Items};
use crate::profile;
use crate::relay::{new_id, Failed, Hosts, Registration, Relay, SignedIn};
use crate::session::{now, Session, COOKIES};
use crate::ukey2::{self, Handshake};
use crate::wire::{self, Action};

/// Google's list of accounts to log in with, which goes on to a page of
/// Messages for web that does not pair by itself.
pub const LOGIN_PAGE: &str =
    "https://accounts.google.com/AccountChooser?continue=https%3A%2F%2Fmessages.google.com%2Fweb%2Fconfig";
/// The sites whose cookies the window hands over.
pub const COOKIE_SITES: [&str; 2] = ["messages.google.com", "accounts.google.com"];
/// The cookies of a Google login.
const COOKIES_WANTED: [&str; 5] = ["SID", "HSID", "SSID", "APISID", "SAPISID"];
/// Messages for web's own, given on the last step of the login.
const COOKIE_OF_SITE: &str = "OSID";
/// The same with its host: a browser that is kept has the last login's, and
/// begins the next one without it.
pub const ARRIVAL: (&str, &str) = ("messages.google.com", COOKIE_OF_SITE);

/// The kinds of registration that are phones.
const PHONES: [i64; 2] = [1, 4];
/// A phone the relay has not heard of for this long, in microseconds, is
/// the likely reason when none answers.
const LONG_AWAY: i64 = 2 * DAY;
const DAY: i64 = 24 * 60 * 60 * 1_000_000;
/// What Google's page says with the last message of the handshake, word for
/// word: the same for everyone, in the script it serves to anybody. A real
/// phone refused the pairing without it (code 32, 2026-12-22). It says that
/// Google does not allow this use; the owner of the app knows that and chose
/// to send it.
pub const STATEMENT: &str = "This is an undocumented API. Use or access of undocumented Google APIs without express authorization is prohibited per the Google API Terms of Service (https://developers.google.com/terms).";
/// How long Google may take to end a login that came to nothing.
const FORGET_WAIT: Duration = Duration::from_secs(10);

const ENDED: &str = "Google did not accept this login. Log in again";
const SEVERAL: &str = "The window was logged in to more than one Google account. Log in again with only the one that is on your phone";
const NO_PHONE: &str = "No phone uses Google Messages with this Google account. On the phone, open Google Messages, tap your picture, then Device pairing, and choose this account. Then log in again";
const PAIRING_OFF: &str = "Device pairing is off for this Google account. On the phone, open Google Messages, tap your picture, then Device pairing, and choose this account. Then log in again";
const SILENT: &str = "Your phone did not answer. Check that it is on and connected to the internet, open Google Messages on it, and log in again";
const NOT_PICKED: &str = "No emoji was tapped on the phone in time. Log in again";
const WRONG: &str =
    "Another emoji was tapped on the phone. Log in again, and tap the one shown here";
const CANCELLED: &str = "The pairing was cancelled on the phone";
const NOT_ME: &str = "On the phone, the pairing was turned down as somebody else's";
const REPLACED: &str = "Another pairing was begun meanwhile. Log in again";
const NO_STATEMENT: &str = "Your phone did not take this app for Google's own web page, and pairs only with that. Trying again will not help until the app is updated";
const NO_KEYS: &str = "Your phone and this app could not agree on their keys. Close Google Messages on the phone, open it again, and log in again";
const NO_QUESTION: &str = "Your phone could not show its question. Update Google Messages and Google Play services on it in the Play Store, then log in again";
const NOT_WAITING: &str =
    "Your phone does not wait for the emoji any more. Open Google Messages on it and log in again";
const STRANGE: &str = "Your phone wants to pair in a way this app does not know yet";

/// The end of a login Google refuses with code 49. `ran`: why its check did
/// not run, if it did not. `kept`: the login at Google waits for the next try.
fn unproven(ran: Option<&str>, kept: bool) -> Error {
    let what = match ran {
        None => "This time Google asked for the result of its own page's check (code 49). Its check ran here, but Google did not accept the result".to_owned(),
        Some(why) => format!("This time Google asked for the result of its own page's check (code 49), and the check did not run here: {why}"),
    };
    let left = if kept {
        "The phone was not paired. The login to Google itself stays on this device for a week, so that the next try needs no password"
    } else {
        "The login stopped, and nothing of it is kept"
    };
    Error::new(format!(
        "{what}. {left}. Google does not ask every time: one more try later, not right away, may go through"
    ))
}

pub fn login_page() -> LoginPage {
    LoginPage {
        url: LOGIN_PAGE.to_owned(),
        cookie_sites: COOKIE_SITES.map(str::to_owned).to_vec(),
        storage: Vec::new(),
    }
}

fn cookies(login: WindowLogin, site: &Url) -> Cookies {
    let host = site.host_str().unwrap_or_default();
    let hosts: Vec<&str> = COOKIE_SITES.into_iter().chain([host]).collect();
    Cookies::new(login, &hosts)
}

/// Whether the person is through Google's login: it gave its cookies, and
/// the window came to Messages for web. That shows by the cookie the site
/// gives on arrival, whatever page is on screen: the one it goes on to is
/// data rather than a page, which a browser may save instead of showing. A
/// login that comes to that page without the cookie is through as well.
pub fn is_logged_in(login: &WindowLogin, hosts: &Hosts) -> bool {
    let Ok(site) = Url::parse(&hosts.site) else {
        return false;
    };
    let cookies = cookies(login.clone(), &site);
    let there = Url::parse(&login.url)
        .is_ok_and(|at| at.host_str() == site.host_str() && at.path().starts_with("/web"));
    COOKIES_WANTED.iter().all(|name| cookies.has(&site, name))
        && (there || cookies.has(&site, COOKIE_OF_SITE))
}

/// The client of a saved login.
pub fn relay(hosts: &Hosts, dir: &Path) -> Result<Relay> {
    let cookies = Cookies::load_from(dir, COOKIES)?;
    let browser = Browser::kept_in(cookies, Some((dir.to_owned(), COOKIES)))?;
    Relay::new(hosts.clone(), Arc::new(browser))
}

/// Ends the window's login at Google, as "Sign out" there does.
pub async fn log_out(hosts: &Hosts, browser: &Browser) -> Result<()> {
    let url = format!("{}/Logout", hosts.accounts);
    let url = url.parse().map_err(|_| Error::new("Not an address"))?;
    let answer = browser.send(Ask::get(url)).await.map_err(Error::new)?;
    if answer.status().is_client_error() || answer.status().is_server_error() {
        return Err(Error::new("Google did not end the login"));
    }
    Ok(())
}

/// Ends a login that came to nothing at Google too, as far as Google hears
/// it: the window it was made in is gone.
async fn forget(hosts: &Hosts, browser: &Browser) {
    let ended = tokio::time::timeout(FORGET_WAIT, log_out(hosts, browser)).await;
    if !matches!(ended, Ok(Ok(()))) {
        tracing::debug!("a refused login was not ended at Google");
    }
}

fn is_phone(one: &Registration) -> bool {
    PHONES.contains(&one.kind)
}

/// The phones where device pairing is on.
fn ready(all: &[Registration]) -> impl Iterator<Item = &Registration> {
    all.iter()
        .filter(|one| is_phone(one) && one.pairing.on && one.pairing.since > 0)
}

/// The phone to pair with, as Google's page chooses: the one where device
/// pairing was turned on last, and of two alike the one heard of last.
fn choose(all: &[Registration]) -> Result<&Registration> {
    ready(all)
        .max_by_key(|phone| (phone.pairing.since, phone.seen))
        .ok_or_else(|| {
            Error::new(if all.iter().any(is_phone) {
                PAIRING_OFF
            } else {
                NO_PHONE
            })
        })
}

/// Why no phone answered: the likeliest reason there is a sign of.
fn silent(phone: &Registration, phones: usize) -> Error {
    let away = now() * 1000 - phone.seen;
    if phone.seen > 0 && away > LONG_AWAY {
        return Error::new(format!(
            "Your phone did not answer: Google has not heard from its Google Messages for {} days. Open Google Messages on it, check that it is connected to the internet, and log in again",
            away / DAY
        ));
    }
    if phones > 1 {
        return Error::new(format!(
            "Your phone did not answer. Google Messages is on {phones} phones with this Google account, and the one where Device pairing was turned on last is asked. On the phone you want, open Google Messages, tap your picture, then Device pairing, turn it off and on again, and log in again"
        ));
    }
    Error::new(SILENT)
}

/// Why the phone did not pair, in words.
fn refusal(why: i32) -> Error {
    let coded = |words: &str| Error::new(format!("{words} (code {why})"));
    Error::new(match why {
        2 | 3 | 6 | 17 | 18 => NOT_PICKED,
        4 => NO_PHONE,
        5 => WRONG,
        1 | 8 | 13 | 16 | 24 => return coded(NO_KEYS),
        9 | 11 | 12 => return coded(NO_QUESTION),
        14 | 15 => return coded(NOT_WAITING),
        7 | 26 => CANCELLED,
        10 | 23 => REPLACED,
        25 | 28 => STRANGE,
        27 => NOT_ME,
        32 | 33 | 35 => return coded(NO_STATEMENT),
        other => return Error::new(format!("Your phone did not pair (code {other}). Try again")),
    })
}

/// A pairing under way; the phone is told when it is given up.
struct Attempt {
    relay: Relay,
    session: Session,
    id: String,
    begun: i64,
    /// To be connected while Messages for web is.
    beside: bool,
    /// The phone knows of it, and has not ended it.
    open: AtomicBool,
}

impl Attempt {
    async fn say(&self, action: Action, plain: Vec<u8>) -> Result<String, Failed> {
        let request = wire::Request {
            id: new_id(),
            action: action as i32,
            plain,
            sealed: Vec::new(),
            session: self.id.clone(),
        };
        self.relay.pair(&self.session, &request).await?;
        Ok(request.id)
    }

    /// Sends a message of the handshake and waits for the phone's answer to
    /// it; `None` when it does not come in time. `grace` is waited after
    /// that: where Google Messages is on this same phone, the system may hold
    /// this app still while the person is there, and the answer is read once
    /// they are back, the time long up.
    async fn ask(
        &self,
        action: Action,
        handshake: &[u8],
        answers: &mut mpsc::UnboundedReceiver<wire::Response>,
        (wait, grace): (Duration, Duration),
    ) -> Result<Option<wire::PairAnswer>> {
        let first = action == Action::PairFirst;
        let ask = wire::PairAsk {
            attempt: self.id.clone(),
            browser: Some(self.relay.describe(self.beside)),
            begun: self.begun,
            handshake: handshake.to_vec(),
            emoji_revision: if first { emoji::REVISION } else { 0 },
            keys_revision: if first { ukey2::KEYS_REVISION } else { 0 },
            statement: if first { "" } else { STATEMENT }.to_owned(),
        };
        let asked = async {
            let id = self.say(action, ask.encode_to_vec()).await?;
            while let Some(response) = answers.recv().await {
                if response.request != id || response.plain.is_empty() {
                    continue;
                }
                return wire::PairAnswer::decode(&response.plain[..])
                    .map_err(|_| Error::new(STRANGE));
            }
            Err(Error::new(SILENT))
        };
        tokio::pin!(asked);
        for wait in [wait, grace] {
            if let Ok(answer) = tokio::time::timeout(wait, &mut asked).await {
                return answer.map(Some);
            }
        }
        Ok(None)
    }
}

impl Drop for Attempt {
    fn drop(&mut self) {
        if !self.open.load(Ordering::Relaxed) {
            return;
        }
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let attempt = Self {
            relay: self.relay.clone(),
            session: self.session.clone(),
            id: self.id.clone(),
            begun: self.begun,
            beside: self.beside,
            open: AtomicBool::new(false),
        };
        runtime.spawn(async move {
            let plain = wire::Attempt {
                attempt: attempt.id.clone(),
            };
            let told = attempt.say(Action::CancelPairing, plain.encode_to_vec());
            if let Err(error) = told.await {
                tracing::debug!("the phone was not told that the pairing is off: {error:?}");
            }
        });
    }
}

/// Hands on what the phone says, until the relay ends the login. `open`
/// hears once anything can arrive. From then on a connection that does not
/// come is tried again for as long as the person has: with Google Messages on
/// this same phone they leave this app to tap the emoji, and the system takes
/// its network away meanwhile.
async fn listen(
    relay: &Relay,
    session: &Session,
    heard: mpsc::UnboundedSender<wire::Response>,
    open: &Notify,
    pause: Duration,
) -> Error {
    let id = new_id();
    let (mut failures, mut opened) = (0, false);
    loop {
        match relay.listen(session, &id).await {
            Ok(answer) => {
                open.notify_one();
                opened = true;
                let mut pieces = answer.bytes_stream();
                let mut items = Items::default();
                while let Ok(Some(Ok(piece))) = tokio::time::timeout(SILENCE, pieces.next()).await {
                    for item in items.feed(&piece) {
                        let incoming = at(&item, &[2]);
                        if pblite::read_int(at(incoming, &[2])) != FROM_PHONE {
                            continue;
                        }
                        let data = pblite::read_bytes(at(incoming, &[12]));
                        if let Ok(response) = wire::Response::decode(&data[..]) {
                            let _ = heard.send(response);
                        }
                    }
                }
            }
            Err(Failed::Other(why)) if opened || failures < 5 => {
                tracing::debug!("waiting for the phone: {why}");
                failures += 1;
            }
            Err(failed) => return refused(failed),
        }
        tokio::time::sleep(pause).await;
    }
}

fn refused(failed: Failed) -> Error {
    match failed {
        Failed::Unknown(_) => Error::new(ENDED),
        other => other.into(),
    }
}

/// A computer of the Google account, known to the relay, and no phone yet.
pub(crate) struct Registered {
    here: SignedIn,
    device: String,
    /// All the account has.
    known: Vec<Registration>,
    /// Where the check ran whose result went with it.
    pub page: Option<&'static str>,
}

/// Why a computer was not registered.
#[derive(Debug)]
pub(crate) enum Unregistered {
    /// The window was logged in to more than one Google account.
    Several,
    /// The relay refused the first question, which registers nothing yet.
    Early(Failed),
    /// The account has no phone to pair with, or the like; in words.
    NotReady(Error),
    /// The check was not done, so that nothing was registered.
    NotDone(NotRun),
    /// The relay refused the registration, and why the check had no result to
    /// go with it, if it had none.
    Refused(Failed, Option<NotRun>),
    /// The relay answered without a login.
    NotTaken,
}

impl Unregistered {
    /// In words, for the person. `kept` as for [`unproven`].
    fn words(self, kept: bool) -> Error {
        match self {
            Self::Several => Error::new(SEVERAL),
            Self::Early(Failed::Proof(_)) => {
                unproven(Some("Google asked before the login was that far"), kept)
            }
            Self::NotReady(error) => error,
            Self::NotDone(ran) => Error::new(format!(
                "Google's check was not done: {}. Nothing was registered, and no phone was paired. Log in again",
                ran.why
            )),
            Self::Refused(Failed::Proof(_), ran) => {
                unproven(ran.as_ref().map(|ran| ran.why.as_str()), kept)
            }
            Self::Early(failed) | Self::Refused(failed, _) => refused(failed),
            Self::NotTaken => Error::new("Google did not take this computer in. Try again"),
        }
    }

    /// Whether another try with the same login at Google can go through.
    fn leaves_the_login(&self) -> bool {
        !matches!(
            self,
            Self::Several | Self::Early(Failed::Unknown(_)) | Self::Refused(Failed::Unknown(_), _)
        )
    }
}

/// Registers this computer with the relay, under the login of `session`:
/// all of a pairing before the phone has a part in it. One registration at
/// most, whatever the relay answers. `person`: somebody is there to click in
/// the check's window.
pub(crate) async fn register(
    relay: &mut Relay,
    session: &Session,
    window: Option<&Arc<dyn CheckWindow>>,
    profile: Option<PathBuf>,
    person: bool,
) -> Result<Registered, Unregistered> {
    if relay.learn_version().await.accounts.len() > 1 {
        return Err(Unregistered::Several);
    }
    let device = format!("messages-web-{}", new_id().replace('-', ""));
    // This first question registers nothing yet.
    let known = relay
        .sign_in(&device, None, None)
        .await
        .map_err(Unregistered::Early)?
        .registrations;
    choose(&known).map_err(Unregistered::NotReady)?;
    let key = session.renewal.public().map_err(Unregistered::NotReady)?;
    // Google's page sends its check's result with this one, asked or not. Not
    // every account needs it: where it cannot be had, the relay decides.
    let browser = Arc::clone(relay.google());
    let proof = match check::prove(window, &browser, profile, check::For::SignIn, person).await {
        Err(ran) if ran.stops() => return Err(Unregistered::NotDone(ran)),
        proof => proof,
    };
    if let Err(ran) = &proof {
        tracing::warn!("Google's check did not run ({}): {}", ran.step, ran.why);
    }
    // Once: another try is the person's to make.
    let here = match relay.sign_in(&device, Some(key), proof.as_ref().ok()).await {
        Ok(here) => here,
        Err(failed) => return Err(Unregistered::Refused(failed, proof.err())),
    };
    if here.token.is_empty() || here.browser.source.is_empty() {
        return Err(Unregistered::NotTaken);
    }
    Ok(Registered {
        here,
        device,
        known,
        page: proof.ok().map(|proof| proof.page),
    })
}

/// Takes the login over from the window, and pairs. The window's browser
/// profile, if the shell keeps one, becomes the account's; where the pairing
/// comes to nothing, it waits for the next try.
pub async fn pair(
    hosts: &Hosts,
    pace: Pace,
    window: Option<&Arc<dyn CheckWindow>>,
    login: WindowLogin,
    desk: LoginDesk,
) -> Result<Identity> {
    let site: Url = hosts
        .site
        .parse()
        .map_err(|_| Error::new("Not an address"))?;
    let web = profile::of_login(desk.dir());
    let place = web.clone().map(|profile| (profile, COOKIES));
    let browser = Arc::new(Browser::kept_in(cookies(login, &site), place)?);
    // At once: the person may give up, or the app end, at any time.
    browser.save()?;
    let mut relay = Relay::new(hosts.clone(), Arc::clone(&browser))?;
    let mut session = Session::new();
    let registered = register(&mut relay, &session, window, web.clone(), true).await;
    let Registered {
        here,
        device,
        known,
        ..
    } = match registered {
        Ok(registered) => registered,
        Err(why) => {
            match &web {
                Some(profile) if !why.leaves_the_login() => profile::no_good(profile),
                Some(_) => browser.save()?,
                None if matches!(
                    why,
                    Unregistered::Early(Failed::Proof(_))
                        | Unregistered::Refused(Failed::Proof(_), _)
                        | Unregistered::NotDone(_)
                ) =>
                {
                    forget(hosts, &browser).await;
                }
                None => {}
            }
            return Err(why.words(web.is_some()));
        }
    };
    let phone = choose(&known)?;
    let account = here.browser.source.to_lowercase();
    session.set_token(here.token, here.token_life);
    session.phone = crate::session::Device {
        source: account.clone(),
        ..here.browser.clone()
    };
    session.browser = here.browser;
    session.account.registration.clone_from(&phone.id);
    session.account.device = device;

    let (heard, answers) = mpsc::unbounded_channel();
    let open = Notify::new();
    let paired = tokio::select! {
        error = listen(&relay, &session, heard, &open, pace.settle / 4) => Err(error),
        paired = shake_hands(&relay, &session, (phone, ready(&known).count()), pace, &desk, answers, &open) => paired,
    };
    // The newest cookies, for the next try or for the account.
    browser.save()?;
    let (keys, done, attempt) = paired?;
    session.keys = keys;
    let phone = if done.phone.is_empty() {
        phone.pairing.since.to_string()
    } else {
        done.phone.to_lowercase()
    };
    session.account.attempt = attempt;
    session.account.user = format!("{account}/{phone}");
    browser.session().save_to(desk.dir(), COOKIES)?;
    session.save(desk.dir())?;
    if let Some(profile) = &web {
        profile::claim(profile, desk.dir())?;
    }
    // The phone notes the pairing first.
    tokio::time::sleep(pace.settle).await;
    let reach = Reach {
        address: account.clone(),
        ..Reach::default()
    };
    Ok(Identity {
        title: account,
        me: ME.to_owned(),
        reach,
    })
}

/// The conversation with the phone: the handshake, then the person's choice
/// of the emoji. Answers the keys, which phone it is, and the pairing's name.
async fn shake_hands(
    relay: &Relay,
    session: &Session,
    (phone, phones): (&Registration, usize),
    pace: Pace,
    desk: &LoginDesk,
    mut answers: mpsc::UnboundedReceiver<wire::Response>,
    open: &Notify,
) -> Result<(Keys, wire::PairDone, String)> {
    // An answer that comes before anyone listens would wait for the next
    // poll.
    open.notified().await;
    let handshake = Handshake::new();
    let attempt = Attempt {
        relay: relay.clone(),
        session: session.clone(),
        id: new_id(),
        begun: now(),
        beside: desk.beside(),
        open: AtomicBool::new(true),
    };
    let first = attempt
        .ask(
            Action::PairFirst,
            handshake.first(),
            &mut answers,
            (pace.phone, pace.settle),
        )
        .await?
        .ok_or_else(|| silent(phone, phones))?;
    if first.failed != 0 || first.why != 0 {
        attempt.open.store(false, Ordering::Relaxed);
        return Err(refusal(first.why));
    }
    let agreed = handshake.answered(&first.handshake)?;
    let strange = || Error::new(STRANGE);
    let picture = emoji::of(&agreed.proof, first.emoji_revision).ok_or_else(strange)?;
    let keys = agreed.keys(first.keys_revision).ok_or_else(strange)?;
    // The phone shows its choice once it has the last message.
    desk.emoji(&picture);
    let last = attempt
        .ask(
            Action::PairLast,
            handshake.last(),
            &mut answers,
            (pace.pick, pace.settle * 5),
        )
        .await?
        .ok_or_else(|| Error::new(NOT_PICKED))?;
    attempt.open.store(false, Ordering::Relaxed);
    if last.failed != 0 || last.why != 0 {
        return Err(refusal(last.why));
    }
    let done = crypto::open_consent(&last.sealed, &keys.aes)
        .and_then(|plain| wire::PairDone::decode(&plain[..]).ok())
        .unwrap_or_default();
    Ok((keys, done, attempt.id.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn phone(id: &str, kind: i64, on: bool, since: u64) -> Registration {
        Registration {
            id: id.to_owned(),
            kind,
            seen: 0,
            pairing: wire::PairingState { on, since },
        }
    }

    #[test]
    fn the_phone_turned_on_last_is_asked() {
        let all = [
            phone("computer", 3, true, 90),
            phone("old", 1, true, 10),
            phone("new", 4, true, 20),
            phone("off", 1, false, 30),
            phone("never", 1, true, 0),
        ];
        assert_eq!(choose(&all).unwrap().id, "new");
        assert_eq!(choose(&all[3..]).unwrap_err().text(), PAIRING_OFF);
        assert_eq!(choose(&all[..1]).unwrap_err().text(), NO_PHONE);
    }

    /// As a window gives them: a domain's cookie without its dot.
    #[test]
    fn the_windows_cookies_reach_the_relay() {
        let cookie = |name: &str, domain: &str| crm_chat_network::WindowCookie {
            name: name.to_owned(),
            value: "x".to_owned(),
            domain: domain.to_owned(),
            path: "/".to_owned(),
            expires: None,
            secure: true,
            http_only: true,
        };
        let mut login = WindowLogin {
            url: "https://gds.google.com/web/chip".to_owned(),
            cookies: COOKIES_WANTED
                .map(|name| cookie(name, "google.com"))
                .to_vec(),
            identity: crm_chat_network::BrowserIdentity {
                user_agent: String::new(),
                client_hints: Vec::new(),
                accept_language: String::new(),
                time_zone: String::new(),
            },
            stored: std::collections::BTreeMap::new(),
            late: false,
        };
        let hosts = Hosts::default();
        assert!(!is_logged_in(&login, &hosts));
        login
            .cookies
            .push(cookie(COOKIE_OF_SITE, "messages.google.com"));
        assert!(is_logged_in(&login, &hosts));
        let kept = cookies(login, &hosts.site.parse().unwrap());
        let relay = hosts.messaging.parse().unwrap();
        assert!(COOKIES_WANTED.iter().all(|name| kept.has(&relay, name)));
        assert!(!kept.has(&relay, COOKIE_OF_SITE));
    }

    #[test]
    fn a_phone_long_away_is_said_to_be() {
        let mut away = phone("a", 1, true, 1);
        assert_eq!(silent(&away, 1).text(), SILENT);
        away.seen = now() * 1000 - 9 * DAY;
        assert!(silent(&away, 1).text().contains("9 days"));
        away.seen = now() * 1000;
        assert_eq!(silent(&away, 1).text(), SILENT);
        assert!(silent(&away, 2).text().contains("on 2 phones"));
    }
}
