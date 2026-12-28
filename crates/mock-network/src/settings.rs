//! A's settings on the mock: devices, own details, privacy, blocked people,
//! storage, password, passkeys, proxies, secret chats and their keys, and
//! chat themes (`crates/network/src/settings.rs`).
//!
//! What a real network makes hard to try is easy here: a device can be
//! ended, a password set and forgotten, a proxy die. The codes sent by
//! e-mail are always [`EMAIL_CODE`].
//!
//! | op (`/world/…`) | body | answers |
//! |---|---|---|
//! | `account_settings` | | what is set: privacy, password, devices, proxies, themes |
//! | `add_device` | `{name, app?}` | `{id}`: A logs in on another device |
//! | `proxy_dead` | `{server, dead?: true}` | `{}`: a proxy that does not answer, or does again |
//!
//! `/world/refuse` with `device`, `details`, `privacy`, `password`, `email`,
//! `proxy` or `storage` has the network say no to the next one of these.

use std::collections::{BTreeMap, BTreeSet};

use async_trait::async_trait;
use crm_chat_core::{
    Audience, Birthday, BlockedPage, ChatKey, ChatKind, ChatPreview, ChatTheme, DetailChange,
    DetailKey, Device, DeviceList, EmailCode, KeyState, MediaKind, NameColour, Named, OwnDetails,
    Passkey, PasswordChange, PasswordState, Person, PersonAction, PrivacyKey, PrivacyRule,
    PrivacySetting, Proxy, ProxyKind, ProxyList, Relation, StorageChat, StorageClear, StorageKind,
    StoragePart, StorageUse, ThemeColours,
};
use crm_chat_network::{
    AccountPassword, BlockedList, ChatKeys, ChatThemes, Devices, Error, OwnProfile, Passkeys,
    Privacy, Proxies, Result, SecretChats, Storage,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::control::arg_or;
use crate::people::is_user;
use crate::world::{name_of, ChatData, State, Who, A};
use crate::MockNetwork;

/// The code of every e-mail the mock "sends".
pub const EMAIL_CODE: &str = "246810";

/// This app among the devices.
const THIS_DEVICE: &str = "here";

const IDLE_CHOICES: [u32; 4] = [7, 30, 90, 180];
const NAME_LIMIT: u32 = 64;
/// How many blocked people a page has.
const BLOCKED_PAGE: usize = 50;

/// What A set, kept in the world.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AccountSettings {
    devices: Vec<Device>,
    next_device: u32,
    idle_days: u32,
    name: String,
    last_name: String,
    pub(crate) username: String,
    birthday: Option<Birthday>,
    colour: String,
    privacy: BTreeMap<PrivacyKey, PrivacyRule>,
    hint: String,
    recovery_email: String,
    /// The recovery address that waits for its code.
    unconfirmed: String,
    login_email: String,
    next_login_email: String,
    passkeys: Vec<Passkey>,
    proxies: ProxyList,
    /// The servers that do not answer.
    dead: BTreeSet<String>,
    themes: BTreeMap<String, String>,
    /// Files each account cleared from its device and did not open again.
    cleared: BTreeMap<String, BTreeSet<i32>>,
    /// The secret chats that ended.
    ended: BTreeSet<String>,
    /// After how many seconds new chats delete messages; 0: never.
    pub(crate) new_chat_timer: i32,
}

impl Default for AccountSettings {
    fn default() -> Self {
        let device = |id: &str, name: &str, app: &str, system: &str, active: i64| Device {
            id: id.into(),
            name: name.into(),
            app: app.into(),
            system: system.into(),
            place: "Example City".into(),
            address: "192.0.2.10".into(),
            since: 1_700_000_000,
            active,
            current: false,
            doubtful: false,
            can_end: true,
        };
        Self {
            devices: vec![
                device(
                    "phone",
                    "Example Phone",
                    "Mock 11.2",
                    "Android 16",
                    1_760_000_200,
                ),
                device(
                    "tablet",
                    "Example Tablet",
                    "Mock 10.0",
                    "iOS 26",
                    1_750_000_000,
                ),
            ],
            next_device: 1,
            idle_days: 180,
            name: "A".into(),
            last_name: String::new(),
            username: "a_mock".into(),
            birthday: None,
            colour: "blue".into(),
            privacy: BTreeMap::new(),
            hint: String::new(),
            recovery_email: String::new(),
            unconfirmed: String::new(),
            login_email: "a@example.org".into(),
            next_login_email: String::new(),
            passkeys: vec![Passkey {
                id: "key-1".into(),
                name: "Example Phone".into(),
                added: 1_740_000_000,
                used: 0,
            }],
            proxies: ProxyList::default(),
            dead: BTreeSet::new(),
            themes: BTreeMap::new(),
            cleared: BTreeMap::new(),
            new_chat_timer: 0,
            ended: BTreeSet::new(),
        }
    }
}

/// An address as networks show it back: `a***@example.org`.
fn masked(email: &str) -> String {
    match email.split_once('@') {
        Some((name, host)) => {
            let first: String = name.chars().take(1).collect();
            format!("{first}***@{host}")
        }
        None => String::new(),
    }
}

fn email_code(email: &str) -> EmailCode {
    EmailCode {
        to: masked(email),
        length: EMAIL_CODE.len() as u32,
    }
}

fn real_email(email: &str) -> Result<()> {
    if email
        .split_once('@')
        .is_some_and(|(name, host)| !name.is_empty() && host.contains('.'))
    {
        Ok(())
    } else {
        Err(Error::new("This is not an e-mail address"))
    }
}

fn right_code(code: &str) -> Result<()> {
    if code == EMAIL_CODE {
        Ok(())
    } else {
        Err(Error::new("The code is wrong"))
    }
}

/// What each setting starts as.
const PRIVACY: [(PrivacyKey, Audience); 9] = [
    (PrivacyKey::Number, Audience::Contacts),
    (PrivacyKey::FoundByNumber, Audience::Everyone),
    (PrivacyKey::LastSeen, Audience::Everyone),
    (PrivacyKey::Photo, Audience::Everyone),
    (PrivacyKey::Bio, Audience::Everyone),
    (PrivacyKey::Forwards, Audience::Everyone),
    (PrivacyKey::Calls, Audience::Everyone),
    (PrivacyKey::Groups, Audience::Everyone),
    (PrivacyKey::Voice, Audience::Everyone),
];

fn colours() -> Vec<NameColour> {
    [
        ("red", "#c03d33", "#ff845e"),
        ("blue", "#168acd", "#5caffa"),
        ("green", "#4fad2d", "#9ad164"),
    ]
    .map(|(id, day, night)| NameColour {
        id: id.into(),
        day: vec![day.into()],
        night: vec![night.into()],
    })
    .to_vec()
}

fn kind_of(media: MediaKind) -> StorageKind {
    match media {
        MediaKind::Photo => StorageKind::Photos,
        MediaKind::Video => StorageKind::Videos,
        MediaKind::Voice | MediaKind::VideoNote => StorageKind::Voice,
        MediaKind::Audio => StorageKind::Music,
        MediaKind::Document => StorageKind::Files,
        MediaKind::Animation | MediaKind::Sticker => StorageKind::Small,
    }
}

/// One file of a chat on A's device.
struct Held {
    chat: String,
    file: i32,
    kind: StorageKind,
    size: u64,
    /// Everyone else deleted it: it is nowhere but here.
    only_here: bool,
    date: i32,
}

/// WhatsApp's settings on its page: a new account's audiences.
const WHATSAPP_PRIVACY: [(PrivacyKey, Audience); 7] = [
    (PrivacyKey::LastSeen, Audience::Everyone),
    (PrivacyKey::Online, Audience::Everyone),
    (PrivacyKey::Photo, Audience::Everyone),
    (PrivacyKey::Bio, Audience::Everyone),
    (PrivacyKey::ReadReceipts, Audience::Everyone),
    (PrivacyKey::Groups, Audience::Everyone),
    (PrivacyKey::Calls, Audience::Everyone),
];

/// Instagram's: one switch for being seen online and seeing it of others.
const INSTAGRAM_PRIVACY: [(PrivacyKey, Audience); 1] =
    [(PrivacyKey::ActivityStatus, Audience::Contacts)];

fn names_people(pose: crm_chat_core::Network) -> bool {
    crate::poses::has(pose, crm_chat_network::vocabulary::PRIVACY_NAMES)
}

fn more_details(pose: crm_chat_core::Network) -> bool {
    crate::poses::has(pose, crm_chat_network::vocabulary::MORE_DETAILS)
}

fn own_username(pose: crm_chat_core::Network) -> bool {
    crate::poses::has(pose, crm_chat_network::vocabulary::OWN_USERNAME)
}

/// The settings of the network the mock poses as.
fn privacy_of(pose: crm_chat_core::Network) -> &'static [(PrivacyKey, Audience)] {
    match pose {
        crm_chat_core::Network::WhatsApp => &WHATSAPP_PRIVACY,
        crm_chat_core::Network::Instagram => &INSTAGRAM_PRIVACY,
        _ => &PRIVACY,
    }
}

impl State {
    fn own(&mut self) -> &mut AccountSettings {
        &mut self.world.account_settings
    }

    /// The proxy in use does not answer, so nothing goes out.
    pub(crate) fn behind_dead_proxy(&self) -> bool {
        let own = &self.world.account_settings;
        own.proxies
            .in_use()
            .is_some_and(|proxy| own.dead.contains(&proxy.server))
    }

    /// The account opened a file: it is on the device again. Whether it had
    /// been cleared.
    pub(crate) fn comes_back(&mut self, account: &str, file: i32) -> bool {
        self.own()
            .cleared
            .get_mut(account)
            .is_some_and(|cleared| cleared.remove(&file))
    }

    pub(crate) fn is_cleared(&self, account: &str, file: i32) -> bool {
        let cleared = &self.world.account_settings.cleared;
        cleared
            .get(account)
            .is_some_and(|files| files.contains(&file))
    }

    fn held(&self, account: &str) -> Vec<Held> {
        let mut held = Vec::new();
        for (key, chat) in &self.world.chats {
            if !chat.members.iter().any(|m| m == A) || !chat.is_of(Who::device(account)) {
                continue;
            }
            for m in &chat.messages {
                let Some(media) = &m.media else { continue };
                if m.hidden_for.contains(A) || self.is_cleared(account, media.file_id) {
                    continue;
                }
                held.push(Held {
                    chat: key.clone(),
                    file: media.file_id,
                    kind: kind_of(media.kind),
                    size: self
                        .world
                        .files
                        .get(&media.file_id)
                        .map_or(0, |file| file.size),
                    only_here: m.deleted || m.opened.contains(A),
                    date: m.date,
                });
            }
        }
        held
    }

    fn storage_of(&self, account: &str) -> StorageUse {
        let mut parts: BTreeMap<StorageKind, (u64, u64)> = BTreeMap::new();
        let mut chats: BTreeMap<String, (u64, u64)> = BTreeMap::new();
        let mut only_here = 0;
        for file in self.held(account) {
            if file.only_here {
                only_here += file.size;
                continue;
            }
            for (size, count) in [
                parts.entry(file.kind).or_default(),
                chats.entry(file.chat).or_default(),
            ] {
                *size += file.size;
                *count += 1;
            }
        }
        let mut chats: Vec<StorageChat> = chats
            .into_iter()
            .map(|(key, (size, count))| StorageChat {
                title: self
                    .chat(&key)
                    .map(|chat| chat.title_for(A))
                    .unwrap_or_default(),
                chat_id: format!("{account}:{key}"),
                size,
                count,
            })
            .collect();
        chats.sort_by_key(|chat| std::cmp::Reverse(chat.size));
        StorageUse {
            parts: parts
                .into_iter()
                .map(|(kind, (size, count))| StoragePart { kind, size, count })
                .collect(),
            chats,
            database: 40_960,
            only_here,
        }
    }

    fn device_list(&self) -> DeviceList {
        let own = &self.world.account_settings;
        let mut devices = own.devices.clone();
        devices.sort_by_key(|device| std::cmp::Reverse(device.active));
        devices.insert(
            0,
            Device {
                id: THIS_DEVICE.into(),
                name: "This device".into(),
                app: "crm-chat".into(),
                active: i64::from(self.now()),
                since: 1_700_000_000,
                current: true,
                ..Device::default()
            },
        );
        DeviceList {
            ends_others: devices.len() > 1,
            devices,
            idle_days: Some(own.idle_days),
            idle_choices: IDLE_CHOICES.to_vec(),
        }
    }

    fn details_of_a(&self) -> OwnDetails {
        let own = &self.world.account_settings;
        OwnDetails {
            name: own.name.clone(),
            last_name: own.last_name.clone(),
            username: own.username.clone(),
            link: if own.username.is_empty() {
                String::new()
            } else {
                format!("https://mock.example/{}", own.username)
            },
            number: "+1 555 0101".into(),
            birthday: own.birthday,
            colour: own.colour.clone(),
            colours: colours(),
            can: {
                let mut can = vec![DetailKey::Name];
                if more_details(self.pose) {
                    can.extend([DetailKey::LastName, DetailKey::Birthday, DetailKey::Colour]);
                }
                if own_username(self.pose) {
                    can.push(DetailKey::Username);
                }
                can
            },
            name_limit: Some(NAME_LIMIT),
            note: String::new(),
        }
    }

    fn privacy_setting(&self, key: PrivacyKey, first: Audience) -> PrivacySetting {
        let rule = self.world.account_settings.privacy.get(&key);
        let who = |users: &[String]| users.iter().map(|user| named(user)).collect();
        let by_number = key == PrivacyKey::FoundByNumber;
        let whatsapp = self.pose == crm_chat_core::Network::WhatsApp;
        let calls = whatsapp && key == PrivacyKey::Calls;
        let names = names_people(self.pose) && !by_number;
        PrivacySetting {
            key,
            audience: rule.map_or(first, |rule| rule.audience),
            choices: if by_number || calls {
                vec![Audience::Everyone, Audience::Contacts]
            } else if key == PrivacyKey::ReadReceipts {
                vec![Audience::Everyone, Audience::Nobody]
            } else if key == PrivacyKey::ActivityStatus {
                vec![Audience::Contacts, Audience::Nobody]
            } else {
                vec![Audience::Everyone, Audience::Contacts, Audience::Nobody]
            },
            always: rule.map(|rule| who(&rule.always)).unwrap_or_default(),
            never: rule.map(|rule| who(&rule.never)).unwrap_or_default(),
            names_always: names,
            names_never: names,
            also: String::new(),
            note: String::new(),
        }
    }

    /// Whether A's online status is on: off, it is shown to nobody, and
    /// nobody's to A.
    pub(crate) fn a_shows_activity(&self) -> bool {
        let rule = self
            .world
            .account_settings
            .privacy
            .get(&PrivacyKey::ActivityStatus);
        rule.is_none_or(|rule| rule.audience != Audience::Nobody)
    }

    /// Whether A's setting lets `user` see or do it.
    fn lets(&self, key: PrivacyKey, user: &str) -> bool {
        let Some((_, first)) = PRIVACY.iter().find(|(known, _)| *known == key) else {
            return true;
        };
        let friend = self.world.relations.relation(A, user) == Relation::Friend;
        let rule = self.world.account_settings.privacy.get(&key);
        let is = |users: &[String]| users.iter().any(|named| named == user);
        if rule.is_some_and(|rule| is(&rule.always)) {
            return true;
        }
        if rule.is_some_and(|rule| is(&rule.never)) {
            return false;
        }
        match rule.map_or(*first, |rule| rule.audience) {
            Audience::Everyone => true,
            Audience::Contacts => friend,
            Audience::Nobody => false,
        }
    }

    /// A as `user` sees them: by the name A has now, without what A's
    /// privacy keeps from them.
    pub(crate) fn as_others_see(&self, user: &str, person: &mut Person) {
        let own = &self.world.account_settings;
        person.name = format!("{} {}", own.name, own.last_name).trim().to_owned();
        person.username.clone_from(&own.username);
        if !self.lets(PrivacyKey::Bio, user) {
            person.bio.clear();
        }
        if !self.lets(PrivacyKey::Number, user) {
            person.phones.clear();
        }
    }

    fn password_of_a(&self) -> PasswordState {
        let own = &self.world.account_settings;
        PasswordState {
            on: self.world.settings.password.is_some(),
            hint: own.hint.clone(),
            recovery: !own.recovery_email.is_empty(),
            unconfirmed: (!own.unconfirmed.is_empty()).then(|| email_code(&own.unconfirmed)),
            login_email: masked(&own.login_email),
            can_set_login_email: true,
        }
    }

    /// Takes the new password; the current one was checked, or a code
    /// stood for it.
    fn take_password(&mut self, change: &PasswordChange) -> Result<()> {
        if let Some(email) = change.email.as_deref().filter(|email| !email.is_empty()) {
            real_email(email)?;
        }
        let own = self.own();
        if change.new.is_empty() {
            own.hint.clear();
            own.recovery_email.clear();
            own.unconfirmed.clear();
        } else {
            own.hint = change.hint.clone();
            if let Some(email) = &change.email {
                own.unconfirmed = email.clone();
            }
        }
        // A login asks for the same one.
        self.world.settings.password = (!change.new.is_empty()).then(|| change.new.clone());
        Ok(())
    }

    fn check_password(&self, given: &str) -> Result<()> {
        match &self.world.settings.password {
            Some(password) if password != given => Err(Error::new("The password is wrong")),
            _ => Ok(()),
        }
    }

    /// A secret chat that takes no more messages.
    pub(crate) fn secret_ended(&self, key: &str) -> bool {
        self.world.account_settings.ended.contains(key)
    }
}

#[async_trait]
impl Devices for MockNetwork {
    async fn devices(&self, id: &str) -> Result<DeviceList> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            Ok(state.device_list())
        })
    }

    async fn end_device(&self, id: &str, device: &str) -> Result<()> {
        self.write(|state| {
            Self::signed_in(state, id)?;
            state.refuse("device")?;
            let devices = &mut state.own().devices;
            let before = devices.len();
            devices.retain(|known| known.id != device);
            if devices.len() == before {
                return Err(Error::new("This device is not logged in any more"));
            }
            Ok(())
        })
    }

    async fn end_other_devices(&self, id: &str) -> Result<()> {
        self.write(|state| {
            Self::signed_in(state, id)?;
            state.refuse("device")?;
            state.own().devices.clear();
            Ok(())
        })
    }

    async fn set_idle_days(&self, id: &str, days: u32) -> Result<()> {
        self.write(|state| {
            Self::signed_in(state, id)?;
            if !IDLE_CHOICES.contains(&days) {
                return Err(Error::new("Not one of the choices"));
            }
            state.own().idle_days = days;
            Ok(())
        })
    }
}

#[async_trait]
impl OwnProfile for MockNetwork {
    fn more_details(&self) -> bool {
        more_details(self.inner.pose)
    }

    fn own_username(&self) -> bool {
        own_username(self.inner.pose)
    }

    async fn own_details(&self, id: &str) -> Result<OwnDetails> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            Ok(state.details_of_a())
        })
    }

    async fn change_details(&self, id: &str, change: DetailChange) -> Result<OwnDetails> {
        self.write(|state| {
            Self::signed_in(state, id)?;
            state.refuse("details")?;
            let may = match change {
                DetailChange::Name { .. } => true,
                DetailChange::Username { .. } => own_username(state.pose),
                _ => more_details(state.pose),
            };
            if !may {
                return Err(Error::new("This is not changed here"));
            }
            match change {
                DetailChange::Name { name, last_name } => {
                    let name = name.trim();
                    if name.is_empty() {
                        return Err(Error::new("A name is needed"));
                    }
                    if name.chars().count() > NAME_LIMIT as usize {
                        return Err(Error::new("The name is too long"));
                    }
                    let own = state.own();
                    own.name = name.to_owned();
                    own.last_name = last_name.trim().to_owned();
                }
                DetailChange::Username { username } => {
                    let username = username.trim_start_matches('@').to_owned();
                    if username.is_empty() {
                        state.own().username.clear();
                    } else if username == "b_mock" || username == "c_mock" {
                        return Err(Error::new("Someone has this username already"));
                    } else if username.len() < 5
                        || !username
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '_')
                    {
                        return Err(Error::new(
                            "A username has at least 5 letters, digits or underscores",
                        ));
                    } else {
                        state.own().username = username;
                    }
                }
                DetailChange::Birthday { birthday } => {
                    if let Some(birthday) = birthday {
                        birthday.check().map_err(Error::new)?;
                    }
                    state.own().birthday = birthday;
                }
                DetailChange::Colour { colour } => {
                    if !colours().iter().any(|known| known.id == colour) {
                        return Err(Error::new("No such colour"));
                    }
                    state.own().colour = colour;
                }
            }
            Ok(state.details_of_a())
        })
    }
}

#[async_trait]
impl Privacy for MockNetwork {
    fn names_people(&self) -> bool {
        names_people(self.inner.pose)
    }

    async fn privacy(&self, id: &str) -> Result<Vec<PrivacySetting>> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            Ok(privacy_of(state.pose)
                .iter()
                .map(|(key, first)| state.privacy_setting(*key, *first))
                .collect())
        })
    }

    async fn set_privacy(
        &self,
        id: &str,
        key: PrivacyKey,
        mut rule: PrivacyRule,
    ) -> Result<PrivacySetting> {
        // The world's people have no prefix.
        for named in rule.always.iter_mut().chain(&mut rule.never) {
            if let Some(bare) = named.strip_prefix("user:") {
                *named = bare.to_owned();
            }
        }
        self.write(|state| {
            Self::signed_in(state, id)?;
            state.refuse("privacy")?;
            if !names_people(state.pose) && (!rule.always.is_empty() || !rule.never.is_empty()) {
                return Err(Error::new("People are named for this on the phone only"));
            }
            let (_, first) = privacy_of(state.pose)
                .iter()
                .find(|(known, _)| *known == key)
                .ok_or_else(|| Error::new("No such setting here"))?;
            if !state
                .privacy_setting(key, *first)
                .choices
                .contains(&rule.audience)
            {
                return Err(Error::new("Not one of the choices"));
            }
            state.own().privacy.insert(key, rule);
            if key == PrivacyKey::ActivityStatus {
                state.tell_statuses(None);
            }
            Ok(state.privacy_setting(key, *first))
        })
    }
}

#[async_trait]
impl BlockedList for MockNetwork {
    async fn blocked(&self, id: &str, from: Option<&str>) -> Result<BlockedPage> {
        let start: usize = from.and_then(|from| from.parse().ok()).unwrap_or(0);
        self.read(|state| {
            Self::signed_in(state, id)?;
            let all = state.world.relations.blocked_by(A);
            let end = start + BLOCKED_PAGE;
            Ok(BlockedPage {
                blocked: all
                    .iter()
                    .skip(start)
                    .take(BLOCKED_PAGE)
                    .map(|user| named(user))
                    .collect(),
                next: (all.len() > end).then(|| end.to_string()),
            })
        })
    }

    async fn unblock(&self, id: &str, user: &str) -> Result<()> {
        let user = user.strip_prefix("user:").unwrap_or(user);
        self.write(|state| {
            Self::signed_in(state, id)?;
            state.world.relations.relate(A, user, PersonAction::Unblock)
        })
    }
}

#[async_trait]
impl Storage for MockNetwork {
    async fn storage(&self, id: &str) -> Result<StorageUse> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            Ok(state.storage_of(id))
        })
    }

    async fn clear_storage(&self, id: &str, clear: &StorageClear) -> Result<StorageUse> {
        self.write(|state| {
            Self::signed_in(state, id)?;
            state.refuse("storage")?;
            let newest = state.now() - clear.unused_days as i32 * 86_400;
            let prefix = format!("{id}:");
            let gone: Vec<i32> = state
                .held(id)
                .into_iter()
                .filter(|file| {
                    !file.only_here
                        && (clear.kinds.is_empty() || clear.kinds.contains(&file.kind))
                        && (clear.chats.is_empty()
                            || clear
                                .chats
                                .iter()
                                .any(|chat| chat.strip_prefix(&prefix) == Some(&file.chat)))
                        && (clear.unused_days == 0 || file.date < newest)
                })
                .map(|file| file.file)
                .collect();
            if let Some(session) = state.world.sessions.get_mut(id) {
                session.downloaded.retain(|file| !gone.contains(file));
            }
            state
                .own()
                .cleared
                .entry(id.to_owned())
                .or_default()
                .extend(gone);
            Ok(state.storage_of(id))
        })
    }
}

/// A key both sides see alike, made from the chat's name.
fn key_bytes(key: &str) -> Vec<u8> {
    let mut state = 0x811c_9dc5_u32;
    let mut bytes = Vec::with_capacity(36);
    while bytes.len() < 36 {
        for byte in key.bytes() {
            state = (state ^ u32::from(byte)).wrapping_mul(0x0100_0193);
        }
        bytes.extend_from_slice(&state.to_be_bytes());
    }
    bytes
}

#[async_trait]
impl SecretChats for MockNetwork {
    async fn start_secret_chat(&self, id: &str, user: &str) -> Result<ChatPreview> {
        let user = user.strip_prefix("user:").unwrap_or(user);
        if user == A || !is_user(user) {
            return Err(Error::new("There is no secret chat with this account"));
        }
        self.write(|state| {
            Self::signed_in(state, id)?;
            state.world.next_chat += 1;
            let key = format!("secret-{user}-{}", state.world.next_chat);
            let mut chat = ChatData::new(&key, ChatKind::Dialog, "", &[A, user], A);
            chat.dialog = Some("encrypted".into());
            state.world.seq += 1;
            chat.last_seq = state.world.seq;
            state.world.chats.insert(key.clone(), chat);
            state.refresh(&key);
            Ok(state.preview(state.chat(&key)?, Who::device(id)))
        })
    }

    async fn end_secret_chat(&self, id: &str, chat_id: &str) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| {
            if state.chat(&key)?.dialog.as_deref() != Some("encrypted") {
                return Err(Error::new("This is no secret chat"));
            }
            state.own().ended.insert(key.clone());
            state.refresh(&key);
            Ok(())
        })
    }
}

#[async_trait]
impl ChatKeys for MockNetwork {
    async fn chat_key(&self, id: &str, chat_id: &str) -> Result<Option<ChatKey>> {
        let (key, _) = self.chat(id, chat_id)?;
        self.read(|state| {
            let chat = state.chat(&key)?;
            if chat.dialog.as_deref() != Some("encrypted") {
                return Ok(None);
            }
            let there = chat
                .members
                .iter()
                .filter(|member| member.as_str() != A)
                .all(|member| state.world.online.get(member).copied().unwrap_or(true));
            let used = !chat.messages.is_empty();
            let state = if state.secret_ended(&key) {
                KeyState::Ended
            } else if there || used {
                KeyState::Ready
            } else {
                KeyState::Waiting
            };
            let bytes = if state == KeyState::Waiting {
                Vec::new()
            } else {
                key_bytes(&key)
            };
            Ok(Some(ChatKey {
                state,
                groups: bytes
                    .iter()
                    .take(32)
                    .map(|byte| format!("{byte:02X}"))
                    .collect(),
                picture: bytes
                    .iter()
                    .flat_map(|byte| [byte & 3, byte >> 2 & 3, byte >> 4 & 3, byte >> 6])
                    .take(144)
                    .collect(),
                verified: None,
            }))
        })
    }
}

#[async_trait]
impl Proxies for MockNetwork {
    fn proxy_kinds(&self) -> &'static [ProxyKind] {
        &[ProxyKind::Socks5, ProxyKind::Http, ProxyKind::Secret]
    }

    async fn proxies(&self) -> Result<ProxyList> {
        self.read(|state| Ok(state.world.account_settings.proxies.clone()))
    }

    async fn set_proxies(&self, list: ProxyList) -> Result<ProxyList> {
        let dead = self.write(|state| {
            state.refuse("proxy")?;
            if list.using.is_some_and(|at| at >= list.proxies.len()) {
                return Err(Error::new("No such proxy"));
            }
            state.own().proxies = list.clone();
            Ok(state.behind_dead_proxy())
        })?;
        self.reach(dead);
        Ok(list)
    }

    async fn test_proxy(&self, proxy: &Proxy) -> Result<u32> {
        self.read(|state| {
            if state.world.account_settings.dead.contains(&proxy.server) {
                Err(Error::new("The proxy does not answer"))
            } else {
                Ok(42)
            }
        })
    }

    async fn look_up_proxy(&self, server: &str) -> Result<Vec<String>> {
        if server.ends_with(".example.org") {
            Ok(vec!["192.0.2.7".into()])
        } else {
            Err(Error::new("No address was found for this name"))
        }
    }

    fn proxy_link(&self, url: &str) -> Option<Proxy> {
        let query = url.strip_prefix("https://mock.example/proxy?")?;
        let mut proxy = Proxy {
            kind: ProxyKind::Secret,
            server: String::new(),
            port: 0,
            user: String::new(),
            password: String::new(),
            secret: String::new(),
        };
        for part in query.split('&') {
            match part.split_once('=')? {
                ("server", value) => proxy.server = value.into(),
                ("port", value) => proxy.port = value.parse().ok()?,
                ("secret", value) => proxy.secret = value.into(),
                _ => {}
            }
        }
        (!proxy.server.is_empty() && proxy.port > 0).then_some(proxy)
    }
}

impl MockNetwork {
    /// Every account is cut off, or connects again.
    fn reach(&self, dead: bool) {
        if dead {
            self.lose_network(None);
        } else {
            self.network_back(None);
        }
    }
}

#[async_trait]
impl AccountPassword for MockNetwork {
    async fn password_state(&self, id: &str) -> Result<PasswordState> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            Ok(state.password_of_a())
        })
    }

    async fn set_password(&self, id: &str, change: &PasswordChange) -> Result<PasswordState> {
        self.write(|state| {
            Self::signed_in(state, id)?;
            state.refuse("password")?;
            state.check_password(&change.current)?;
            state.take_password(change)?;
            Ok(state.password_of_a())
        })
    }

    async fn set_recovery_email(
        &self,
        id: &str,
        password: &str,
        email: &str,
    ) -> Result<PasswordState> {
        self.write(|state| {
            Self::signed_in(state, id)?;
            state.refuse("email")?;
            state.check_password(password)?;
            real_email(email)?;
            state.own().unconfirmed = email.to_owned();
            Ok(state.password_of_a())
        })
    }

    async fn confirm_recovery_email(&self, id: &str, code: Option<&str>) -> Result<PasswordState> {
        self.write(|state| {
            Self::signed_in(state, id)?;
            if let Some(code) = code {
                right_code(code)?;
            }
            let own = state.own();
            let email = std::mem::take(&mut own.unconfirmed);
            if code.is_some() {
                own.recovery_email = email;
            }
            Ok(state.password_of_a())
        })
    }

    async fn forgot_password(&self, id: &str) -> Result<EmailCode> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            let email = &state.world.account_settings.recovery_email;
            if email.is_empty() {
                Err(Error::new("The password has no recovery address"))
            } else {
                Ok(email_code(email))
            }
        })
    }

    async fn recover_password(
        &self,
        id: &str,
        code: &str,
        change: &PasswordChange,
    ) -> Result<PasswordState> {
        self.write(|state| {
            Self::signed_in(state, id)?;
            right_code(code)?;
            state.take_password(change)?;
            Ok(state.password_of_a())
        })
    }

    async fn set_login_email(&self, id: &str, email: &str) -> Result<EmailCode> {
        self.write(|state| {
            Self::signed_in(state, id)?;
            state.refuse("email")?;
            real_email(email)?;
            state.own().next_login_email = email.to_owned();
            Ok(email_code(email))
        })
    }

    async fn confirm_login_email(&self, id: &str, code: &str) -> Result<PasswordState> {
        self.write(|state| {
            Self::signed_in(state, id)?;
            right_code(code)?;
            let own = state.own();
            if own.next_login_email.is_empty() {
                return Err(Error::new("No address waits for a code"));
            }
            own.login_email = std::mem::take(&mut own.next_login_email);
            Ok(state.password_of_a())
        })
    }
}

#[async_trait]
impl Passkeys for MockNetwork {
    async fn passkeys(&self, id: &str) -> Result<Vec<Passkey>> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            Ok(state.world.account_settings.passkeys.clone())
        })
    }

    async fn remove_passkey(&self, id: &str, passkey: &str) -> Result<Vec<Passkey>> {
        self.write(|state| {
            Self::signed_in(state, id)?;
            let passkeys = &mut state.own().passkeys;
            passkeys.retain(|known| known.id != passkey);
            Ok(passkeys.clone())
        })
    }
}

fn themes() -> Vec<ChatTheme> {
    let colours = |accent: &str, mine: &str, background: &[&str]| ThemeColours {
        accent: accent.into(),
        mine: vec![mine.into()],
        background: background.iter().map(|c| (*c).to_owned()).collect(),
    };
    vec![
        ChatTheme {
            id: "🌊".into(),
            name: "🌊".into(),
            day: colours("#1f7ea8", "#d5f0fb", &["#bfe3f2", "#8fc9e0"]),
            night: colours("#5cb8dc", "#1d4a5e", &["#0d1f28", "#12303d"]),
        },
        ChatTheme {
            id: "🌿".into(),
            name: "🌿".into(),
            day: colours("#3f8f3a", "#def5d5", &["#d3eac6", "#a9d199"]),
            night: colours("#86cf7c", "#234a1f", &["#101d0e", "#1a3016"]),
        },
    ]
}

#[async_trait]
impl ChatThemes for MockNetwork {
    async fn chat_themes(&self, id: &str) -> Result<Vec<ChatTheme>> {
        self.read(|state| Self::signed_in(state, id))?;
        Ok(themes())
    }

    async fn chat_theme(&self, id: &str, chat_id: &str) -> Result<Option<String>> {
        let (key, _) = self.chat(id, chat_id)?;
        self.read(|state| Ok(state.world.account_settings.themes.get(&key).cloned()))
    }

    async fn set_chat_theme(&self, id: &str, chat_id: &str, theme: Option<&str>) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        if theme.is_some_and(|theme| !themes().iter().any(|known| known.id == theme)) {
            return Err(Error::new("No such theme"));
        }
        self.write(|state| {
            match theme {
                Some(theme) => state.own().themes.insert(key, theme.to_owned()),
                None => state.own().themes.remove(&key),
            };
            Ok(())
        })
    }
}

/// The world's operations of the module's table; `None` for any other.
pub(crate) fn world_op(network: &MockNetwork, op: &str, body: &Value) -> Option<Result<Value>> {
    match op {
        "account_settings" => Some(network.read(|state| Ok(json!(state.world.account_settings)))),
        "add_device" => Some(add_device(network, body)),
        "proxy_dead" => Some(proxy_dead(network, body)),
        _ => None,
    }
}

fn add_device(network: &MockNetwork, body: &Value) -> Result<Value> {
    let name: String = arg_or(body, "name", "Another device".to_owned())?;
    let app: String = arg_or(body, "app", String::new())?;
    network.write(|state| {
        let now = i64::from(state.now());
        let own = state.own();
        own.next_device += 1;
        let id = format!("device-{}", own.next_device);
        own.devices.push(Device {
            id: id.clone(),
            name,
            app,
            since: now,
            active: now,
            can_end: true,
            ..Device::default()
        });
        Ok(json!({ "id": id }))
    })
}

fn proxy_dead(network: &MockNetwork, body: &Value) -> Result<Value> {
    let server: String = arg_or(body, "server", String::new())?;
    let dead: bool = arg_or(body, "dead", true)?;
    let cut = network.write(|state| {
        if dead {
            state.own().dead.insert(server);
        } else {
            state.own().dead.remove(&server);
        }
        Ok(state.behind_dead_proxy())
    })?;
    network.reach(cut);
    Ok(json!({}))
}

/// Someone by name, for a list.
pub(crate) fn named(user: &str) -> Named {
    Named {
        user: format!("user:{user}"),
        name: name_of(user).to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crm_chat_core::{Connection, SendOptions};
    use crm_chat_network::peer::Peer;
    use crm_chat_network::{AutoDelete, GroupAdmin, Network, People};

    async fn online(name: &str) -> (MockNetwork, std::path::PathBuf) {
        let root = std::env::temp_dir().join(format!(
            "crm-chat-mock-settings-{name}-{}",
            std::process::id()
        ));
        let network = MockNetwork::new(root.clone());
        network.restore().await.expect("restored");
        (network, root)
    }

    #[tokio::test]
    async fn a_device_is_ended_and_this_one_never() {
        let (network, root) = online("devices").await;
        let list = network.devices(A).await.unwrap();
        assert!(list.devices[0].current && !list.devices[0].can_end);
        assert_eq!(list.devices[1].id, "phone");
        network.end_device(A, "phone").await.unwrap();
        assert!(network.end_device(A, "phone").await.is_err());
        assert!(network.end_device(A, THIS_DEVICE).await.is_err());
        network.end_other_devices(A).await.unwrap();
        let list = network.devices(A).await.unwrap();
        assert_eq!(list.devices.len(), 1);
        assert!(!list.ends_others);
        assert!(network.set_idle_days(A, 5).await.is_err());
        network.set_idle_days(A, 30).await.unwrap();
        assert_eq!(network.devices(A).await.unwrap().idle_days, Some(30));
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn a_refused_username_changes_nothing() {
        let (network, root) = online("details").await;
        let taken = DetailChange::Username {
            username: "b_mock".into(),
        };
        assert!(network.change_details(A, taken).await.is_err());
        let now = network.own_details(A).await.unwrap();
        assert_eq!(now.username, "a_mock");
        let named = network
            .change_details(
                A,
                DetailChange::Name {
                    name: " Ann ".into(),
                    last_name: "Example".into(),
                },
            )
            .await
            .unwrap();
        assert_eq!(
            (named.name.as_str(), named.last_name.as_str()),
            ("Ann", "Example")
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn privacy_names_people_and_the_blocked_are_listed() {
        let (network, root) = online("privacy").await;
        let rule = PrivacyRule {
            audience: Audience::Nobody,
            always: vec!["user:b".into()],
            never: vec![],
        };
        let set = network
            .set_privacy(A, PrivacyKey::Photo, rule)
            .await
            .unwrap();
        assert_eq!(set.always, [named("b")]);
        let sees = |key, user: &str| network.read(|state| state.lets(key, user));
        assert!(sees(PrivacyKey::Photo, "b") && !sees(PrivacyKey::Photo, "c"));
        // Contacts alone see the number until A says otherwise.
        assert!(sees(PrivacyKey::Number, "b") && !sees(PrivacyKey::Number, "c"));
        let nobody = PrivacyRule {
            audience: Audience::Nobody,
            always: vec![],
            never: vec![],
        };
        let refused = network.set_privacy(A, PrivacyKey::FoundByNumber, nobody);
        assert!(refused.await.is_err());
        network
            .relate(A, "c", PersonAction::Block, "")
            .await
            .unwrap();
        assert_eq!(
            network.blocked(A, None).await.unwrap().blocked,
            [named("c")]
        );
        network.unblock(A, "user:c").await.unwrap();
        assert!(network.blocked(A, None).await.unwrap().blocked.is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn whatsapp_names_nobody_and_new_groups_take_the_timer() {
        let root =
            std::env::temp_dir().join(format!("crm-chat-mock-new-chats-{}", std::process::id()));
        let network = MockNetwork::posing_as(root.clone(), crm_chat_core::Network::WhatsApp);
        network.restore().await.unwrap();
        for setting in network.privacy(A).await.unwrap() {
            assert!(!setting.names_always && !setting.names_never);
        }
        let named = PrivacyRule {
            audience: Audience::Nobody,
            always: vec!["user:b".into()],
            never: vec![],
        };
        let set = network.set_privacy(A, PrivacyKey::Photo, named);
        assert!(set.await.is_err());
        let timer = network.set_new_chat_timer(A, 86_400).await.unwrap();
        assert_eq!(network.new_chat_timer(A).await.unwrap(), timer);
        let group = network
            .create_group(A, "Short", &["user:b".to_owned()])
            .await
            .unwrap();
        let chats = network.chat_previews(A).await.unwrap();
        let made = chats.iter().find(|chat| chat.id == group.id).unwrap();
        assert_eq!(made.auto_delete, timer);
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn with_online_status_off_neither_side_sees_the_other() {
        use crm_chat_core::Presence;
        use crm_chat_network::peer::{Conversation, Peer as _};
        let root =
            std::env::temp_dir().join(format!("crm-chat-mock-activity-{}", std::process::id()));
        let network = MockNetwork::posing_as(root.clone(), crm_chat_core::Network::Instagram);
        network.restore().await.unwrap();
        let status = network.online_status().unwrap();
        status.set_online(A, true).await.unwrap();
        let b = network.peer_b();
        b.go_online().await.unwrap();
        let chats = network.chat_previews(A).await.unwrap();
        let chat = &chats
            .iter()
            .find(|chat| chat.kind == ChatKind::Dialog)
            .unwrap()
            .id;
        let b_sees = || async { b.view(&Conversation::Direct).await.unwrap().presence };
        assert_eq!(status.presence(A, chat).await.unwrap(), Presence::Online);
        assert_eq!(b_sees().await, Some(Presence::Online));
        let to = |audience| PrivacyRule {
            audience,
            always: vec![],
            never: vec![],
        };
        let key = PrivacyKey::ActivityStatus;
        let set = network.set_privacy(A, key, to(Audience::Nobody)).await;
        assert_eq!(set.unwrap().audience, Audience::Nobody);
        assert_eq!(status.presence(A, chat).await.unwrap(), Presence::Off);
        assert_eq!(b_sees().await, Some(Presence::Hidden));
        let all = network.set_privacy(A, key, to(Audience::Everyone));
        assert!(all.await.is_err());
        network
            .set_privacy(A, key, to(Audience::Contacts))
            .await
            .unwrap();
        assert_eq!(status.presence(A, chat).await.unwrap(), Presence::Online);
        assert_eq!(b_sees().await, Some(Presence::Online));
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn clearing_keeps_what_is_only_here() {
        let (network, root) = online("storage").await;
        let b = network.peer_b();
        for caption in ["stays", "goes"] {
            b.send_spec(
                &crate::Place::Direct,
                &crate::MediaSpec {
                    kind: Some(MediaKind::Photo),
                    caption: caption.into(),
                    ..crate::MediaSpec::default()
                },
            )
            .expect("sent");
        }
        b.delete(&crm_chat_network::peer::Conversation::Direct, "stays", true)
            .await
            .expect("deleted");
        let before = network.storage(A).await.unwrap();
        assert!(before.only_here > 0, "{before:?}");
        assert!(before.clearable() > 0, "{before:?}");
        let after = network
            .clear_storage(A, &StorageClear::default())
            .await
            .unwrap();
        assert_eq!(after.clearable(), 0);
        assert_eq!(after.only_here, before.only_here);
        // Opened again, it is here again.
        let messages = network.messages(A, "a:b", None).await.unwrap();
        let file = messages
            .iter()
            .find(|m| m.text == "goes")
            .and_then(|m| m.media.as_ref())
            .expect("the photo")
            .file_id;
        network.file_path(A, file).await.unwrap();
        assert!(network.storage(A).await.unwrap().clearable() > 0);
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn nothing_goes_past_a_dead_proxy() {
        let (network, root) = online("proxy").await;
        let proxy = network
            .proxy_link("https://mock.example/proxy?server=192.0.2.7&port=443&secret=dd00")
            .expect("a proxy");
        proxy_dead(&network, &json!({"server": "192.0.2.7"})).unwrap();
        assert!(network.test_proxy(&proxy).await.is_err());
        let list = ProxyList {
            proxies: vec![proxy],
            using: Some(0),
        };
        network.set_proxies(list.clone()).await.unwrap();
        let stuck = Connection::ConnectingToProxy;
        assert_eq!(network.connection(A).await.unwrap(), stuck);
        // Neither a new network nor a new start goes round it.
        network.network_changed(A).await.unwrap();
        assert_eq!(network.connection(A).await.unwrap(), stuck);
        network.close().await;
        network.restore().await.unwrap();
        assert_eq!(network.connection(A).await.unwrap(), stuck);
        let sent = network
            .send_message(A, "a:b", "Waits", None, &SendOptions::default())
            .await
            .unwrap();
        assert!(sent.sending.is_some());
        let straight = ProxyList {
            using: None,
            ..list
        };
        network.set_proxies(straight).await.unwrap();
        assert_ne!(network.connection(A).await.unwrap(), stuck);
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn a_forgotten_password_is_replaced_by_a_code() {
        let (network, root) = online("password").await;
        let set = network
            .set_password(
                A,
                &PasswordChange {
                    new: "one".into(),
                    hint: "a number".into(),
                    email: Some("ann@example.org".into()),
                    ..PasswordChange::default()
                },
            )
            .await
            .unwrap();
        assert!(set.on && !set.recovery);
        assert_eq!(set.unconfirmed.expect("waits").to, "a***@example.org");
        assert!(network.forgot_password(A).await.is_err());
        assert!(network.confirm_recovery_email(A, Some("1")).await.is_err());
        network
            .confirm_recovery_email(A, Some(EMAIL_CODE))
            .await
            .unwrap();
        let wrong = PasswordChange {
            current: "two".into(),
            ..PasswordChange::default()
        };
        assert!(network.set_password(A, &wrong).await.is_err());
        network.forgot_password(A).await.unwrap();
        let change = PasswordChange {
            new: "three".into(),
            ..PasswordChange::default()
        };
        network
            .recover_password(A, EMAIL_CODE, &change)
            .await
            .unwrap();
        let off = PasswordChange {
            current: "three".into(),
            ..PasswordChange::default()
        };
        assert!(!network.set_password(A, &off).await.unwrap().on);
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn a_secret_chat_has_a_key_and_ends() {
        let (network, root) = online("secret").await;
        assert_eq!(network.chat_key(A, "a:b").await.unwrap(), None);
        let chat = network.start_secret_chat(A, "user:b").await.unwrap();
        let key = network.chat_key(A, &chat.id).await.unwrap().expect("a key");
        assert_eq!(key.state, KeyState::Ready);
        assert_eq!((key.groups.len(), key.picture.len()), (32, 144));
        network.end_secret_chat(A, &chat.id).await.unwrap();
        let key = network.chat_key(A, &chat.id).await.unwrap().expect("a key");
        assert_eq!(key.state, KeyState::Ended);
        let plain = SendOptions::default();
        let sent = network.send_message(A, &chat.id, "x", None, &plain);
        assert!(sent.await.is_err());
        assert!(network.end_secret_chat(A, "a:b").await.is_err());
        let _ = std::fs::remove_dir_all(root);
    }
}
