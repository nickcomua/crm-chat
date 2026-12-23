//! What a network's settings are made of: where the account is logged in,
//! what it says of itself, who may see and reach it, what this device keeps
//! of it, its password, its proxy, and the keys of its encrypted chats.
//!
//! The words are the page's: these say which setting and what it may be,
//! for any network. What a network does not have it leaves out, and the page
//! shows only what is here.

use serde::{Deserialize, Serialize};

// Devices.

/// A device or app the account is logged in on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    /// The network's id of it, for this network's calls alone.
    pub id: String,
    /// The device, as the network names it: "Pixel 9", "Firefox".
    pub name: String,
    /// The app and its version.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub app: String,
    /// The system it runs on.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub system: String,
    /// Where it was last seen, as the network guesses it from the address.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub place: String,
    /// Its internet address.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub address: String,
    /// When it logged in and when it was last used (Unix seconds); 0 where
    /// the network does not say.
    #[serde(default)]
    pub since: i64,
    #[serde(default)]
    pub active: i64,
    /// This very app.
    #[serde(default)]
    pub current: bool,
    /// The network is not sure yet that the person logged in there, or it
    /// still waits for the account's password.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub doubtful: bool,
    /// It can be logged out from here.
    #[serde(default)]
    pub can_end: bool,
}

/// Everywhere the account is logged in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceList {
    /// This one first, then the last used first.
    pub devices: Vec<Device>,
    /// All the others can be logged out in one go.
    #[serde(default)]
    pub ends_others: bool,
    /// After how many days unused a device is logged out by itself; none
    /// where the network has no such setting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idle_days: Option<u32>,
    /// What it can be set to; none when it cannot.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub idle_choices: Vec<u32>,
}

// The account's own details.

/// A day of birth; the year where the person gave one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Birthday {
    pub day: u32,
    pub month: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year: Option<i32>,
}

impl Birthday {
    /// A day there is; without a year, 29 February is one.
    pub fn check(&self) -> Result<(), String> {
        let leap = self
            .year
            .is_none_or(|year| (year % 4 == 0 && year % 100 != 0) || year % 400 == 0);
        let longest = match self.month {
            2 if leap => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            1..=12 => 31,
            _ => 0,
        };
        if (1..=longest).contains(&self.day) {
            Ok(())
        } else {
            Err("There is no such day".into())
        }
    }
}

/// A colour a network has for names, as the page draws it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NameColour {
    pub id: String,
    /// `#rrggbb`, one to three of them, by day and by night.
    pub day: Vec<String>,
    pub night: Vec<String>,
}

/// One of the details, for what can be changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DetailKey {
    Name,
    /// The network keeps a last name apart from the first.
    LastName,
    Username,
    Birthday,
    Colour,
}

/// What the account says of itself, but for its photo and bio.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnDetails {
    /// The first name, or the whole one where the network has only one.
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub last_name: String,
    /// Without an `@`; "" when it has none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub username: String,
    /// Where the username opens the account; "" where nothing does.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub link: String,
    /// The account's number or address, to be seen and not changed.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub number: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub birthday: Option<Birthday>,
    /// The [`NameColour::id`] it has.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub colour: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colours: Vec<NameColour>,
    /// What can be changed here.
    pub can: Vec<DetailKey>,
    /// The most characters of a name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_limit: Option<u32>,
    /// What the network allows only under a condition, in words for the
    /// person ("Telegram lets only Premium accounts change the colour").
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

/// One change of the account's own details.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "_tag", rename_all_fields = "camelCase")]
pub enum DetailChange {
    Name {
        name: String,
        #[serde(default)]
        last_name: String,
    },
    /// "" gives it up.
    Username {
        username: String,
    },
    /// `None` removes it.
    Birthday {
        birthday: Option<Birthday>,
    },
    Colour {
        colour: String,
    },
}

// Privacy.

/// What a privacy setting is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PrivacyKey {
    /// Who sees when the account was last here.
    LastSeen,
    /// Who sees that it is here now, where that is a setting of its own.
    Online,
    Photo,
    Bio,
    Birthday,
    /// Who sees its number.
    Number,
    /// Who finds it by its number.
    FoundByNumber,
    /// Whose forwards of its messages lead back to it.
    Forwards,
    /// Who may write to it first.
    Messages,
    Calls,
    /// Who may put it in groups.
    Groups,
    /// Who may send it voice and round video messages.
    Voice,
    /// Who is told that it read a message.
    ReadReceipts,
    /// Who sees its stories.
    Stories,
    /// Whether it shows when it is online and when it last was, all at once,
    /// where a network has one switch for both: on for
    /// [`Audience::Contacts`], off for [`Audience::Nobody`].
    ActivityStatus,
}

/// Whom a setting lets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Audience {
    Everyone,
    /// The account's contacts, friends or followers.
    Contacts,
    Nobody,
}

/// Someone a setting names.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Named {
    /// The network's id of them, as [`Person::user`](crate::Person::user).
    pub user: String,
    pub name: String,
}

/// One privacy setting as it is, and what it can be.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivacySetting {
    pub key: PrivacyKey,
    pub audience: Audience,
    /// What it can be set to; empty when it cannot be changed here, and then
    /// `note` says why.
    #[serde(default)]
    pub choices: Vec<Audience>,
    /// Let whatever the audience, and never let.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub always: Vec<Named>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub never: Vec<Named>,
    /// People can be named for `always`, and for `never`.
    #[serde(default)]
    pub names_always: bool,
    #[serde(default)]
    pub names_never: bool,
    /// What else the setting says, in words, that this app keeps as it is
    /// and does not change ("and the members of 2 groups").
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub also: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

/// A privacy setting as the person wants it. The people are by
/// [`Named::user`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivacyRule {
    pub audience: Audience,
    #[serde(default)]
    pub always: Vec<String>,
    #[serde(default)]
    pub never: Vec<String>,
}

/// Those the account blocked, the last blocked first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockedPage {
    pub blocked: Vec<Named>,
    /// Where the next page starts; none after the last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

// Storage.

/// What takes room on this device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StorageKind {
    Photos,
    Videos,
    /// Voice and round video messages.
    Voice,
    Music,
    Files,
    /// Stickers, GIFs, custom emoji and the small pictures of chats.
    Small,
    Other,
}

/// How much one kind takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoragePart {
    pub kind: StorageKind,
    pub size: u64,
    pub count: u64,
}

/// How much one chat's files take.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageChat {
    pub chat_id: String,
    /// "" where the chat is not known by name any more.
    pub title: String,
    pub size: u64,
    pub count: u64,
}

/// What an account keeps on this device.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageUse {
    /// The files that can be cleared: the network has each and gives it
    /// again when it is opened.
    pub parts: Vec<StoragePart>,
    /// The chats that take the most, the largest first.
    pub chats: Vec<StorageChat>,
    /// Messages and the account's own data, which stay.
    #[serde(default)]
    pub database: u64,
    /// What exists only here: kept deleted messages, saved self-destructing
    /// media, downloaded songs. Never cleared.
    #[serde(default)]
    pub only_here: u64,
}

impl StorageUse {
    /// What clearing everything frees.
    pub fn clearable(&self) -> u64 {
        self.parts.iter().map(|part| part.size).sum()
    }
}

/// Which files go. What exists only here never does, whatever this says.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageClear {
    /// None: every kind.
    #[serde(default)]
    pub kinds: Vec<StorageKind>,
    /// None: every chat.
    #[serde(default)]
    pub chats: Vec<String>,
    /// Only what was not opened for this many days; 0: any.
    #[serde(default)]
    pub unused_days: u32,
}

// Encrypted chats.

/// How far a chat with keys of its own is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum KeyState {
    /// The other side has to come online first.
    Waiting,
    Ready,
    /// Ended by either side: nothing more can be sent.
    Ended,
}

/// What both sides of an end-to-end encrypted chat compare: when it reads
/// the same on both devices, nobody is between them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatKey {
    pub state: KeyState,
    /// The key in groups, as the network's own apps write it: sixty digits
    /// in fives, or bytes in hexadecimal. Empty until it is known.
    pub groups: Vec<String>,
    /// The key as a square picture: one number per cell, by rows, each a
    /// shade from 0 to 3. Empty where the network's apps show none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub picture: Vec<u8>,
    /// The person said before that it is the same; none where the network
    /// keeps no such word.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified: Option<bool>,
}

// Proxies.

/// How a proxy is spoken to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProxyKind {
    Socks5,
    Http,
    /// The network's own kind, with a secret (Telegram's MTProto).
    Secret,
}

/// A proxy a network can go through.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Proxy {
    pub kind: ProxyKind,
    pub server: String,
    pub port: u16,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub user: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub password: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub secret: String,
}

/// Without its password and secret, which no log may have.
impl std::fmt::Debug for Proxy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Proxy({:?} {}:{})", self.kind, self.server, self.port)
    }
}

/// The proxies kept here and the one in use.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyList {
    pub proxies: Vec<Proxy>,
    /// The place in `proxies` of the one in use; none: straight to the
    /// network.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub using: Option<usize>,
}

impl ProxyList {
    /// The proxy in use.
    pub fn in_use(&self) -> Option<&Proxy> {
        self.using.and_then(|at| self.proxies.get(at))
    }
}

// The account's password.

/// A code the network sent by e-mail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmailCode {
    /// Where it went, as the network shows it: `a***@example.org`.
    pub to: String,
    /// How many characters it has; 0 where the network does not say.
    #[serde(default)]
    pub length: u32,
}

/// How the account is guarded besides its login code.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PasswordState {
    /// A password is asked at each new login.
    pub on: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub hint: String,
    /// A forgotten password can be replaced through an e-mail address.
    #[serde(default)]
    pub recovery: bool,
    /// The recovery address that still waits for its code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unconfirmed: Option<EmailCode>,
    /// The address login codes go to, as the network shows it; "" for none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub login_email: String,
    /// That address can be changed here.
    #[serde(default)]
    pub can_set_login_email: bool,
}

/// A new password. An empty `new` removes the one there is.
#[derive(Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PasswordChange {
    /// The one of now; "" when there is none.
    #[serde(default)]
    pub current: String,
    pub new: String,
    #[serde(default)]
    pub hint: String,
    /// A recovery address to set with it; `None` leaves the one there is.
    #[serde(default)]
    pub email: Option<String>,
}

/// Says nothing of what it holds, which no log may have.
impl std::fmt::Debug for PasswordChange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PasswordChange")
    }
}

/// A passkey the account can log in with.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Passkey {
    pub id: String,
    pub name: String,
    /// Unix seconds; 0 when never used.
    pub added: i64,
    #[serde(default)]
    pub used: i64,
}

// The look of a chat.

/// A look a network keeps with a chat, for both sides.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatTheme {
    pub id: String,
    /// What the network calls it: an emoji or a word.
    pub name: String,
    pub day: ThemeColours,
    pub night: ThemeColours,
}

/// A theme's colours, `#rrggbb`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeColours {
    pub accent: String,
    /// The bubbles of one's own messages, one colour or a gradient.
    pub mine: Vec<String>,
    /// What is behind the messages, one colour or a gradient.
    pub background: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_birthday_is_a_day_there_is() {
        let day = |day, month, year| Birthday { day, month, year }.check().is_ok();
        assert!(day(29, 2, None));
        assert!(day(29, 2, Some(2000)));
        assert!(!day(29, 2, Some(1900)));
        assert!(!day(31, 4, None));
        assert!(!day(0, 1, None));
        assert!(!day(1, 13, None));
        assert!(day(31, 12, Some(1990)));
    }

    #[test]
    fn nothing_secret_is_in_a_debug_line() {
        let proxy = Proxy {
            kind: ProxyKind::Secret,
            server: "192.0.2.1".into(),
            port: 443,
            user: "someone".into(),
            password: "hidden".into(),
            secret: "ddeeff".into(),
        };
        let line = format!("{proxy:?}");
        assert_eq!(line, "Proxy(Secret 192.0.2.1:443)");
        let change = PasswordChange {
            new: "hidden".into(),
            ..PasswordChange::default()
        };
        assert_eq!(format!("{change:?}"), "PasswordChange");
    }

    #[test]
    fn the_page_reads_changes_by_their_tag() {
        let change: DetailChange = serde_json::from_value(serde_json::json!({
            "_tag": "Name", "name": "Ann", "lastName": "Example"
        }))
        .unwrap();
        assert_eq!(
            change,
            DetailChange::Name {
                name: "Ann".into(),
                last_name: "Example".into()
            }
        );
        let list = ProxyList {
            proxies: vec![],
            using: Some(3),
        };
        assert_eq!(list.in_use(), None);
    }
}
