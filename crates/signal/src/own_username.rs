//! The account's own username: set, changed and given up, as Signal's own
//! app for computers does on a linked device.
//!
//! Signal's server knows a username only by its hash, and keeps it locked
//! for the link, whose key only the account's devices and those with the link
//! have. What it is in words they tell each other in the account's shared
//! record (`phone`). A phone whose record does not fit what the server has
//! calls the username broken, so a change is noted here before it is asked
//! for, and what did not get into the record is written at the next look.

use base64::Engine;
use crm_chat_account_kit::Hub;
use crm_chat_core::Reach;
use crm_chat_network::{Error, Result};
use presage::libsignal_service::configuration::{ServiceConfiguration, SignalServers};
use presage::libsignal_service::grpc::proto::chat::account as asks;
use presage::libsignal_service::grpc::{ChatChannel, GrpcChannels};
use presage::libsignal_service::prelude::ServiceError;
use presage::libsignal_service::proto::{sync_message, SyncMessage};
use presage::libsignal_service::USER_AGENT as AGENT;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::json;
use usernames::{NicknameLimits, Username, UsernameError};

use crate::client::Worker;
use crate::phone;
use crate::vault;
use crate::wire;
use base64::prelude::BASE64_URL_SAFE_NO_PAD as BASE64URL;

/// Where a change that is not in the shared record yet is kept.
const WAITS: &str = "own-username";
/// The account's number.
const NUMBER: &str = "own-number";
/// The account's record, and in it: the username, that the phone need not
/// explain usernames any more, and the link with its key and its place.
const ACCOUNT: u32 = 4;
const USERNAME: u32 = 33;
const EXPLAINED: u32 = 34;
const LINK: u32 = 35;
const LINK_KEY: u32 = 1;
const LINK_PLACE: u32 = 2;
const KEY: usize = 32;

/// A username as the devices share it; an empty name is none.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Own {
    name: String,
    key: Vec<u8>,
    /// Empty until the server answered with it.
    place: Vec<u8>,
    /// Asked for, and no answer yet: the server may have it or not.
    #[serde(default)]
    asked: bool,
}

impl Own {
    fn new(name: String, link: &str) -> Self {
        let rest = link.rsplit('/').next().unwrap_or_default();
        let mut key = BASE64URL.decode(rest).unwrap_or_default();
        let place = key.split_off(key.len().min(KEY));
        Self {
            name,
            key,
            place,
            asked: false,
        }
    }

    fn hash(&self) -> Result<Option<Vec<u8>>> {
        hash(&self.name)
    }

    /// The username locked with the link's key, a new one where there is
    /// none.
    fn lock(&mut self) -> Result<Vec<u8>> {
        let key = <&[u8; KEY]>::try_from(self.key.as_slice()).ok();
        let locked = usernames::create_for_username(&mut rand::rng(), self.name.clone(), key);
        let (key, locked) =
            locked.map_err(|_| Error::new("The username is too long for Signal"))?;
        self.key = key.to_vec();
        Ok(locked)
    }

    /// The account's shared record with this username.
    fn put(&self, record: &[u8]) -> Option<Vec<u8>> {
        let account = *wire::values(record, ACCOUNT)?.first()?;
        let mut link = Vec::new();
        if !self.name.is_empty() {
            // The colour chosen for its code stays.
            if let Some(old) = wire::values(account, LINK)?.last() {
                link = old.to_vec();
            }
            link = wire::set_value(&link, LINK_KEY, &self.key)?;
            link = wire::set_value(&link, LINK_PLACE, &self.place)?;
        }
        let mut new = wire::set_value(account, USERNAME, self.name.as_bytes())?;
        if !self.name.is_empty() {
            new = wire::set_number(&new, EXPLAINED, 1)?;
        }
        let new = wire::set_value(&new, LINK, &link)?;
        wire::set_value(record, ACCOUNT, &new)
    }
}

/// The username in the account's shared record.
fn shared(record: &[u8]) -> Option<&[u8]> {
    let account = *wire::values(record, ACCOUNT)?.first()?;
    Some(
        wire::values(account, USERNAME)?
            .last()
            .copied()
            .unwrap_or_default(),
    )
}

/// The record with `own` in the place of the username `was`. Another one
/// there is a change of another device, made after the server was asked:
/// written over, the record would not fit the server.
fn over(record: &[u8], was: &str, own: &Own) -> Result<Vec<u8>> {
    let unreadable = || Error::new("What your phone shares cannot be read");
    let now = shared(record).ok_or_else(unreadable)?;
    if now != was.as_bytes() && now != own.name.as_bytes() {
        return Err(Error::new(
            "Another device was changing the same. Try again",
        ));
    }
    own.put(record).ok_or_else(unreadable)
}

fn hash(name: &str) -> Result<Option<Vec<u8>>> {
    if name.is_empty() {
        return Ok(None);
    }
    let name = Username::new(name).map_err(refused_name)?;
    Ok(Some(name.hash().to_vec()))
}

/// The change that is not in the shared record yet.
fn waiting(hub: &Hub) -> Option<Own> {
    serde_json::from_str(&hub.kept(WAITS)?).ok()?
}

fn wait(hub: &Hub, own: Option<&Own>) -> Result<()> {
    hub.keep(WAITS, &json!(own).to_string())
}

/// The account's username and the link to it, as the server has them for all
/// this device knows: the old ones while a change is asked for and not answered.
pub fn username(hub: &Hub) -> (String, String) {
    match waiting(hub).filter(|own| !own.asked) {
        Some(own) if own.name.is_empty() => Default::default(),
        Some(own) => {
            let link = phone::link_to(&own.key, &own.place);
            (own.name, link)
        }
        None => phone::username(hub),
    }
}

/// The account's own number, for [`know_reach`].
pub fn note_number(hub: &Hub, number: &str) -> Result<()> {
    hub.keep(NUMBER, number)?;
    know_reach(hub)
}

/// Where others find the account: its number, and the username the devices
/// share.
pub fn know_reach(hub: &Hub) -> Result<()> {
    let number = hub.kept(NUMBER).unwrap_or_default();
    if number.is_empty() {
        // Not opened yet: the login's word stands.
        return Ok(());
    }
    hub.know_reach(Reach::by_username(&username(hub).0).with_number(&number))
}

fn refused_name(error: UsernameError) -> Error {
    use UsernameError as E;
    Error::new(match error {
        E::NicknameCannotBeEmpty | E::NicknameTooShort => {
            "A Signal username has at least 3 characters before the dot"
        }
        E::NicknameTooLong => "A Signal username has at most 32 characters before the dot",
        E::NicknameCannotStartWithDigit => "A Signal username cannot start with a digit",
        E::BadNicknameCharacter => {
            "A Signal username has only Latin letters, digits and underscores before the dot"
        }
        E::MissingSeparator
        | E::DiscriminatorCannotBeEmpty
        | E::DiscriminatorCannotBeZero
        | E::DiscriminatorCannotBeSingleDigit
        | E::DiscriminatorCannotHaveLeadingZeros
        | E::BadDiscriminatorCharacter
        | E::DiscriminatorTooLarge => {
            "After the dot a Signal username has 01 to 99, or a longer number that starts with no 0"
        }
    })
}

fn refused(error: impl Into<ServiceError>) -> Error {
    match error.into() {
        ServiceError::RateLimitExceeded { .. } => {
            Error::new("Signal changes no more usernames for now. Wait a while")
        }
        error => Error::new(format!("Signal did not answer: {error}")),
    }
}

fn odd() -> Error {
    Error::new("Signal's answer about the username cannot be read")
}

/// What is asked of Signal's server about the account's username.
trait Server {
    /// The hash of the username it has; `None`: none.
    async fn now(&mut self) -> Result<Option<Vec<u8>>>;
    /// Holds the first free one for the account; `None`: all are taken.
    async fn hold(&mut self, hashes: Vec<Vec<u8>>) -> Result<Option<Vec<u8>>>;
    /// Takes the one held; answers the link's place, `None` when somebody
    /// else has it by now.
    async fn take(
        &mut self,
        hash: Vec<u8>,
        proof: Vec<u8>,
        locked: Vec<u8>,
    ) -> Result<Option<Vec<u8>>>;
    /// Locks the link's username anew, and leaves the link where it is.
    async fn relink(&mut self, locked: Vec<u8>) -> Result<Vec<u8>>;
    async fn give_up(&mut self) -> Result<()>;
}

/// Signal's.
struct Signals(asks::accounts_client::AccountsClient<ChatChannel>);

impl Server for Signals {
    async fn now(&mut self) -> Result<Option<Vec<u8>>> {
        let asked = self
            .0
            .get_account_identity(asks::GetAccountIdentityRequest {});
        let account = asked.await.map_err(refused)?.into_inner();
        let hash = account.account_identifiers.ok_or_else(odd)?.username_hash;
        Ok(Some(hash).filter(|hash| !hash.is_empty()))
    }

    async fn hold(&mut self, username_hashes: Vec<Vec<u8>>) -> Result<Option<Vec<u8>>> {
        use asks::reserve_username_hash_response::Response;
        let request = asks::ReserveUsernameHashRequest { username_hashes };
        let answer = self.0.reserve_username_hash(request).await;
        match answer.map_err(refused)?.into_inner().response {
            Some(Response::UsernameHash(hash)) => Ok(Some(hash)),
            Some(Response::UsernameNotAvailable(_)) => Ok(None),
            None => Err(odd()),
        }
    }

    async fn take(
        &mut self,
        username_hash: Vec<u8>,
        zk_proof: Vec<u8>,
        username_ciphertext: Vec<u8>,
    ) -> Result<Option<Vec<u8>>> {
        use asks::confirm_username_hash_response::Response;
        let request = asks::ConfirmUsernameHashRequest {
            username_hash,
            zk_proof,
            username_ciphertext,
        };
        let answer = self.0.confirm_username_hash(request).await;
        match answer.map_err(refused)?.into_inner().response {
            Some(Response::ConfirmedUsernameHash(taken)) => Ok(Some(taken.username_link_handle)),
            Some(Response::ReservationNotFound(_) | Response::UsernameNotAvailable(_)) => Ok(None),
            None => Err(odd()),
        }
    }

    async fn relink(&mut self, username_ciphertext: Vec<u8>) -> Result<Vec<u8>> {
        use asks::set_username_link_response::Response;
        let request = asks::SetUsernameLinkRequest {
            username_ciphertext,
            keep_link_handle: true,
        };
        let answer = self.0.set_username_link(request).await;
        match answer.map_err(refused)?.into_inner().response {
            Some(Response::UsernameLinkHandle(place)) => Ok(place),
            Some(Response::NoUsernameSet(_)) | None => Err(odd()),
        }
    }

    async fn give_up(&mut self) -> Result<()> {
        let asked = self
            .0
            .delete_username_hash(asks::DeleteUsernameHashRequest {});
        asked.await.map(drop).map_err(refused)
    }
}

/// The usernames to ask for: the one written, or for a name without digits
/// some with digits that Signal's own list makes.
fn wished(wish: &str) -> Result<Vec<Username>> {
    let limits = NicknameLimits::default();
    if let Some((name, digits)) = wish.rsplit_once('.') {
        let one = Username::from_parts(name, digits, limits).map_err(refused_name)?;
        return Ok(vec![one]);
    }
    let some = Username::candidates_from(&mut rand::rng(), wish, limits).map_err(refused_name)?;
    let some = some.iter().map(|name| Username::new(name));
    some.collect::<Result<_, _>>().map_err(refused_name)
}

/// The username had, written the way it is wished now: the same one to
/// Signal, which tells no capitals from small letters.
fn respelled(had: &str, wish: &str) -> Option<String> {
    let (name, digits) = had.rsplit_once('.')?;
    let (new, same) = match wish.rsplit_once('.') {
        Some((new, wanted)) => (new, wanted == digits),
        None => (wish, true),
    };
    (same && new.eq_ignore_ascii_case(name)).then(|| format!("{new}.{digits}"))
}

/// Has the server change `had` to what is wished; `None` when it is that
/// already. What is under way is noted, for an answer that never comes.
async fn change(server: &mut impl Server, hub: &Hub, had: &Own, wish: &str) -> Result<Option<Own>> {
    let wish = wish.trim();
    let wish = wish.strip_prefix('@').unwrap_or(wish);
    if wish == had.name {
        return Ok(None);
    }
    if server.now().await? != had.hash()? {
        return Err(Error::new(
            "Signal has another username than your phone shares. Open Signal on your phone, then try again",
        ));
    }
    if wish.is_empty() {
        let mut none = Own {
            asked: true,
            ..Own::default()
        };
        wait(hub, Some(&none))?;
        server.give_up().await?;
        none.asked = false;
        wait(hub, Some(&none))?;
        return Ok(Some(none));
    }
    if let Some(name) = respelled(&had.name, wish) {
        if name == had.name {
            return Ok(None);
        }
        // With the same key, so that the link leads there still. Not noted
        // before it is asked for: the hash, the key and the place stay, so
        // the record fits the server also where the answer is lost, and it
        // can be asked for again.
        let mut own = Own {
            name,
            ..had.clone()
        };
        let locked = own.lock()?;
        own.place = server.relink(locked).await?;
        wait(hub, Some(&own))?;
        return Ok(Some(own));
    }
    let some = wished(wish)?;
    let hashes = some.iter().map(|one| one.hash().to_vec()).collect();
    let held = server.hold(hashes).await?.ok_or_else(|| {
        Error::new(match wish.contains('.') {
            true => "Someone has this username already",
            false => "Signal found no free digits for this name. Try again, or another name",
        })
    })?;
    let one = some.iter().find(|one| one.hash()[..] == held[..]);
    let one = one.ok_or_else(odd)?;
    let mut random = [0; 32];
    rand::rng().fill_bytes(&mut random);
    let proof = one.proof(&random).map_err(refused_name)?;
    // Another username has another link, as with Signal's own apps.
    let mut own = Own {
        name: one.to_string(),
        asked: true,
        ..Own::default()
    };
    let locked = own.lock()?;
    wait(hub, Some(&own))?;
    let Some(place) = server.take(held, proof, locked).await? else {
        wait(hub, None)?;
        return Err(Error::new("Someone has this username already"));
    };
    own.place = place;
    own.asked = false;
    wait(hub, Some(&own))?;
    Ok(Some(own))
}

/// What of the change noted here the server has: a change of another device
/// since then counts, and not this one.
async fn unfinished(server: &mut impl Server, hub: &Hub) -> Result<Option<Own>> {
    let Some(mut own) = waiting(hub) else {
        return Ok(None);
    };
    if server.now().await? != own.hash()? {
        wait(hub, None)?;
        return Ok(None);
    }
    if own.asked {
        if !own.name.is_empty() {
            let locked = own.lock()?;
            own.place = server.relink(locked).await?;
        }
        own.asked = false;
        wait(hub, Some(&own))?;
    }
    Ok(Some(own))
}

impl Worker {
    async fn usernames(&self) -> Result<Signals> {
        let login = self.credentials().await?.authorization();
        let servers = ServiceConfiguration::from(SignalServers::Production);
        let channels = GrpcChannels::new(&servers, login.as_ref(), AGENT).map_err(refused)?;
        let channel = channels.authenticated().map_err(refused)?;
        Ok(Signals(asks::accounts_client::AccountsClient::new(channel)))
    }

    /// `wish` with digits, `ada.42`, or without them; "" gives it up.
    pub(crate) async fn change_username(&self, wish: &str) -> Result<()> {
        vault::may_write()?;
        let _one = self.naming.lock().await;
        // What the phone shares now, and whether it can be written at all.
        self.look().await?;
        if !phone::shares_account(&self.hub) {
            return Err(Error::new("Your phone has not shared its settings yet"));
        }
        let mut server = self.usernames().await?;
        let (was, _) = phone::username(&self.hub);
        if let Some(own) = unfinished(&mut server, &self.hub).await? {
            self.share_username(&was, &own).await?;
        }
        let (name, link) = phone::username(&self.hub);
        let had = Own::new(name, &link);
        let changed = match change(&mut server, &self.hub, &had, wish).await {
            Ok(Some(own)) => self.share_username(&had.name, &own).await,
            Ok(None) => return Ok(()),
            Err(error) => {
                // Signal may have done it, and its answer be lost.
                self.look_again();
                return Err(error);
            }
        };
        if let Err(error) = changed {
            // It is the account's now. The devices are told at the next look.
            tracing::warn!("the new username was not shared yet: {error}");
            self.look_again();
        }
        Ok(())
    }

    /// Finishes a change that was cut short.
    pub(crate) async fn finish_username(&self) -> Result<()> {
        let _one = self.naming.lock().await;
        if waiting(&self.hub).is_none() || !phone::shares_account(&self.hub) {
            return Ok(());
        }
        vault::may_write()?;
        let mut server = self.usernames().await?;
        let (was, _) = phone::username(&self.hub);
        match unfinished(&mut server, &self.hub).await? {
            Some(own) => self.share_username(&was, &own).await,
            None => Ok(()),
        }
    }

    /// Writes the username where the account's devices read it, in the place
    /// of `was`, and tells them.
    async fn share_username(&self, was: &str, own: &Own) -> Result<()> {
        self.rewrite(phone::ACCOUNT, &|record| over(record, was, own))
            .await?;
        let link = match own.name.is_empty() {
            true => String::new(),
            false => phone::link_to(&own.key, &own.place),
        };
        phone::note_username(&self.hub, &own.name, &link)?;
        wait(&self.hub, None)?;
        // A device that misses these has it from the record all the same.
        if let Err(error) = self.tell_username().await {
            tracing::info!("the devices were not told of the username: {error}");
        }
        Ok(())
    }

    async fn tell_username(&self) -> Result<()> {
        let latest = sync_message::fetch_latest::Type::LocalProfile;
        let look = sync_message::FetchLatest {
            r#type: Some(latest.into()),
        };
        let mut news = vec![sync_message::Content::FetchLatest(look)];
        if self.all_hear_usernames().await? {
            let change = sync_message::UsernameChange {};
            news.push(sync_message::Content::UsernameChange(change));
        }
        for content in news {
            self.sync(SyncMessage {
                content: Some(content),
                ..SyncMessage::with_padding(&mut rand::rng())
            })
            .await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use presage::libsignal_service::prelude::{ProtobufMessage, Uuid};
    use presage::libsignal_service::proto::account_record::username_link::Color;
    use presage::libsignal_service::proto::account_record::UsernameLink;
    use presage::libsignal_service::proto::{storage_record::Record, AccountRecord, StorageRecord};

    /// A server with one account.
    #[derive(Default)]
    struct Fake {
        has: Option<Vec<u8>>,
        held: Option<Vec<u8>>,
        locked: Vec<u8>,
        taken: Vec<Vec<u8>>,
        places: u8,
        /// The answer to the next change is lost on its way.
        loses: bool,
        /// The next question is: it never comes to the server.
        unheard: bool,
        gone_meanwhile: bool,
    }

    impl Fake {
        fn answer<T>(&mut self, answer: T) -> Result<T> {
            match std::mem::take(&mut self.loses) {
                true => Err(Error::new("lost")),
                false => Ok(answer),
            }
        }

        /// What someone with the link reads there.
        fn read(&self, own: &Own) -> String {
            let key = own.key.as_slice().try_into().expect("a key");
            assert_eq!(own.place, [self.places; 16]);
            usernames::decrypt_username(key, &self.locked).expect("unlocked")
        }
    }

    impl Server for Fake {
        async fn now(&mut self) -> Result<Option<Vec<u8>>> {
            Ok(self.has.clone())
        }

        async fn hold(&mut self, hashes: Vec<Vec<u8>>) -> Result<Option<Vec<u8>>> {
            assert!((1..=20).contains(&hashes.len()), "as many as Signal takes");
            self.held = hashes.into_iter().find(|hash| !self.taken.contains(hash));
            Ok(self.held.clone())
        }

        async fn take(
            &mut self,
            hash: Vec<u8>,
            proof: Vec<u8>,
            locked: Vec<u8>,
        ) -> Result<Option<Vec<u8>>> {
            assert_eq!(self.held.take().as_ref(), Some(&hash));
            let known = hash.as_slice().try_into().expect("a hash");
            Username::verify_proof(&proof, known).expect("proven");
            assert!(locked.len() <= 128, "as long as Signal takes");
            if self.gone_meanwhile {
                return Ok(None);
            }
            self.has = Some(hash);
            self.locked = locked;
            self.places += 1;
            let place = vec![self.places; 16];
            self.answer(Some(place))
        }

        async fn relink(&mut self, locked: Vec<u8>) -> Result<Vec<u8>> {
            assert!(self.has.is_some());
            self.locked = locked;
            Ok(vec![self.places; 16])
        }

        async fn give_up(&mut self) -> Result<()> {
            if std::mem::take(&mut self.unheard) {
                return Err(Error::new("lost"));
            }
            self.has = None;
            self.answer(())
        }
    }

    fn hub(of: &str) -> (Hub, std::path::PathBuf) {
        let name = format!("crm-signal-username-{of}-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        let me = Uuid::from_u128(1).to_string();
        (Hub::for_test("signal", &dir, &me).expect("a hub"), dir)
    }

    #[tokio::test]
    async fn a_username_is_set_respelled_changed_and_given_up() {
        let (hub, dir) = hub("changes");
        let mut server = Fake::default();
        let none = Own::default();
        let set = change(&mut server, &hub, &none, " @ada_example ").await;
        let first = set.expect("set").expect("another");
        assert!(first.name.starts_with("ada_example."), "{}", first.name);
        assert_eq!(server.read(&first), first.name);
        assert_eq!(server.has, first.hash().expect("a hash"));
        // It shows before the phone's record has it.
        let (name, link) = username(&hub);
        assert_eq!(Own::new(name, &link), first);

        // The same is asked for: nothing happens, whether with digits or not.
        for same in [first.name.as_str(), "ada_example"] {
            let same = change(&mut server, &hub, &first, same).await;
            assert_eq!(same.expect("asked"), None);
        }
        // Other capitals leave the digits, and the link where it is.
        let spelled = change(&mut server, &hub, &first, "Ada_Example").await;
        let spelled = spelled.expect("set").expect("another");
        assert_eq!(spelled.name, first.name.replace("ada_e", "Ada_E"));
        assert_eq!((&spelled.key, &spelled.place), (&first.key, &first.place));
        assert_eq!(server.read(&spelled), spelled.name);

        let other = change(&mut server, &hub, &spelled, "ada.42").await;
        let other = other.expect("set").expect("another");
        assert_eq!(other.name, "ada.42");
        assert!(other.key != first.key && other.place != first.place);
        assert_eq!(server.read(&other), "ada.42");

        let gone = change(&mut server, &hub, &other, "").await;
        assert_eq!(gone.expect("given up"), Some(Own::default()));
        assert_eq!(server.has, None);
        assert_eq!(username(&hub), Default::default());
        std::fs::remove_dir_all(&dir).expect("removed");
    }

    #[tokio::test]
    async fn what_signal_refuses_changes_nothing() {
        let (hub, dir) = hub("refused");
        let hash = |name: &str| hash(name).expect("a username").expect("one");
        let mut server = Fake {
            taken: vec![hash("ada.42")],
            ..Fake::default()
        };
        let none = Own::default();
        for (wish, why) in [
            ("ada.42", "Someone has"),
            ("ad", "at least 3"),
            ("1ada", "start with a digit"),
            ("ada example", "only Latin"),
            ("ада", "only Latin"),
            ("ada.5", "After the dot"),
            ("ada.", "After the dot"),
            ("ada.x1", "After the dot"),
        ] {
            let refused = change(&mut server, &hub, &none, wish).await;
            let error = refused.expect_err(wish).to_string();
            assert!(error.contains(why), "{wish}: {error}");
        }
        let long = "a".repeat(33);
        assert!(change(&mut server, &hub, &none, &long).await.is_err());
        // Gone between the two questions.
        server.gone_meanwhile = true;
        assert!(change(&mut server, &hub, &none, "ada.43").await.is_err());
        assert_eq!((waiting(&hub), &server.has), (None, &None));
        // Another device changed it, and the record does not say so yet.
        server.has = Some(hash("bob.42"));
        let error = change(&mut server, &hub, &none, "ada.44").await;
        assert!(error.expect_err("refused").to_string().contains("phone"));
        std::fs::remove_dir_all(&dir).expect("removed");
    }

    #[tokio::test]
    async fn a_change_whose_answer_is_lost_is_finished_later() {
        let (hub, dir) = hub("lost");
        let mut server = Fake {
            loses: true,
            ..Fake::default()
        };
        let none = Own::default();
        assert!(change(&mut server, &hub, &none, "ada.42").await.is_err());
        // Nobody knows yet whether it is the account's.
        assert_eq!(username(&hub).0, "");
        let own = unfinished(&mut server, &hub).await.expect("asked");
        let own = own.expect("the server has it");
        assert_eq!((&*own.name, server.read(&own)), ("ada.42", "ada.42".into()));
        assert_eq!(username(&hub).0, "ada.42");

        // The phone changed it before the record was written: that counts.
        server.has = hash("bob.42").expect("a username");
        assert_eq!(unfinished(&mut server, &hub).await.expect("asked"), None);
        assert_eq!(waiting(&hub), None);
        std::fs::remove_dir_all(&dir).expect("removed");
    }

    #[tokio::test]
    async fn giving_up_is_finished_or_forgotten_when_its_answer_is_lost() {
        let (hub, dir) = hub("given-up");
        let had = Own {
            name: "ada.42".into(),
            key: vec![3; 32],
            place: vec![4; 16],
            asked: false,
        };
        let link = phone::link_to(&had.key, &had.place);
        phone::note_username(&hub, &had.name, &link).expect("kept");
        for unheard in [true, false] {
            let mut server = Fake {
                has: had.hash().expect("a hash"),
                loses: !unheard,
                unheard,
                ..Fake::default()
            };
            assert!(change(&mut server, &hub, &had, "").await.is_err());
            // Signal may have it still: the old one shows.
            assert_eq!(username(&hub), (had.name.clone(), link.clone()));
            let own = unfinished(&mut server, &hub).await.expect("asked");
            if unheard {
                assert_eq!((own, waiting(&hub)), (None, None));
                assert_eq!(username(&hub).0, had.name);
            } else {
                assert_eq!(own, Some(Own::default()), "to be written");
                assert_eq!(username(&hub), Default::default());
            }
        }
        std::fs::remove_dir_all(&dir).expect("removed");
    }

    #[test]
    fn the_shared_record_gets_the_username_and_keeps_the_rest() {
        let shared = |account: AccountRecord| {
            let record = Some(Record::Account(account));
            StorageRecord { record }.encode_to_vec()
        };
        let read = |bytes: &[u8]| match StorageRecord::decode(bytes).expect("a record").record {
            Some(Record::Account(account)) => account,
            other => panic!("not the account: {other:?}"),
        };
        let old = AccountRecord {
            given_name: "Ada".into(),
            username: "old.42".into(),
            username_link: Some(UsernameLink {
                entropy: vec![1; 32],
                server_id: vec![2; 16],
                color: Color::Green.into(),
            }),
            ..Default::default()
        };
        let own = Own {
            name: "ada.42".into(),
            key: vec![3; 32],
            place: vec![4; 16],
            asked: false,
        };
        let written = own.put(&shared(old.clone())).expect("written");
        let expected = AccountRecord {
            username: "ada.42".into(),
            has_completed_username_onboarding: true,
            username_link: Some(UsernameLink {
                entropy: vec![3; 32],
                server_id: vec![4; 16],
                color: Color::Green.into(),
            }),
            ..old.clone()
        };
        assert_eq!(read(&written), expected);
        assert_eq!(own.put(&written).as_ref(), Some(&written), "once is enough");
        // Only in the place of the one it was, or where it is already.
        let bytes = shared(old.clone());
        assert_eq!(over(&bytes, "old.42", &own).as_ref().ok(), Some(&written));
        assert_eq!(over(&written, "old.42", &own).as_ref().ok(), Some(&written));
        assert!(over(&bytes, "", &own).is_err(), "another device's");
        let empty = shared(AccountRecord::default());
        assert!(over(&empty, "", &own).is_ok());
        assert!(over(&empty, "old.42", &own).is_err(), "given up elsewhere");
        // A field no one here knows is left as it is, in all three.
        let unknown = |bytes: &[u8]| wire::set_value(bytes, 999, b"new").expect("a field");
        let link =
            unknown(wire::values(wire::values(&bytes, ACCOUNT).unwrap()[0], LINK).unwrap()[0]);
        let account = unknown(wire::values(&bytes, ACCOUNT).unwrap()[0]);
        let account = wire::set_value(&account, LINK, &link).expect("a link");
        let newer = unknown(&wire::set_value(&bytes, ACCOUNT, &account).expect("a record"));
        let newer = over(&newer, "old.42", &own).expect("written");
        let account = wire::values(&newer, ACCOUNT).unwrap()[0];
        for level in [&newer[..], account, wire::values(account, LINK).unwrap()[0]] {
            assert_eq!(wire::values(level, 999).unwrap(), [b"new"]);
        }
        assert_eq!(read(&newer), read(&written));

        let none = Own::default().put(&written).expect("written");
        let expected = AccountRecord {
            username: String::new(),
            username_link: None,
            ..expected
        };
        assert_eq!(read(&none), expected);
        // The first one of an account.
        let first = own.put(&shared(AccountRecord::default())).expect("written");
        let link = read(&first).username_link.expect("a link");
        assert_eq!((link.entropy, link.server_id), (own.key, own.place));
    }
}
