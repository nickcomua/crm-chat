//! The page model: what every network's client hands the page, as the page
//! decodes it. Types only, but for `later.rs`: what the person put off on
//! this device (reminders, snoozed chats), with its rules and its file.
//! `crates/telegram` (and each network's crate) fills these from its own
//! protocol; the shells pass them to the page as JSON, so a change to a
//! field's name or shape is a change to the page.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

mod actions;
mod article;
mod bio;
mod carriage;
mod chat_view;
mod communities;
mod details;
mod extras;
mod groups;
mod inbox;
mod join;
mod later;
mod link_preview;
mod live;
mod media;
mod message;
mod notice_level;
mod one;
mod origin;
mod own_status;
mod people;
mod places;
mod polls;
mod preview;
mod profile;
mod push;
mod quick;
mod rich;
mod rooms;
mod schedule;
mod search;
mod sending;
mod service;
mod settings;
mod shown;
mod speech;
mod stickers;
mod threads;
mod typing;

pub use actions::{MessageActions, Translation};
pub use article::{Align, Article, ArticleLink, Block, Cell, ListItem, RichLine};
pub use bio::{BioRule, BioText};
pub use carriage::{Carriage, Closed, SimCard};
pub use chat_view::{
    GifItem, GifPage, Mentionable, Reactor, ReactorPage, UnseenKind, VideoQuality,
};
pub use communities::{Community, CommunityGroup, CommunityPlace, NamedCommunity};
pub use details::{DetailsFile, DetailsForward, DetailsPeer, MessageDetails};
pub use extras::{
    BotCommand, BotMenu, ButtonAnswer, ButtonDoes, Card, CardFact, CardKind, CardOpens,
    ChatKeyboard, Checklist, ChecklistTask, CommandOption, Dice, Extras, KeyDoes, KeyboardKey,
    MessageButton, MessageEffect,
};
pub use groups::{AdminRight, GroupRules, MemberRight, Role, WriteRule};
pub use inbox::{NewEvent, NewThread, NotedMessage, NotedPage, PlannedEvent};
pub use join::{InviteInfo, Joined, LinkTarget, Membership};
pub use later::{Later, LaterChange, LaterFile, LaterSend, Reminder, Snooze, LATER_FILE};
pub use link_preview::{LinkMedia, LinkPreview};
pub use live::{Connection, Folder, LiveEvent, Presence};
pub use media::{waveform_samples, Destruct, Media, MediaKind, Upload, UploadThumbnail};
pub use message::{only_links, Forward, Message, Reaction, Reply, Sender, Sending};
pub use notice_level::NoticeLevel;
pub use one::One;
pub use origin::{ForwardOrigin, ForwardTarget};
pub use own_status::{OwnStatus, StatusKind};
pub use people::{
    AudienceChoice, ContactMatch, GroupMember, MemberPage, MemberRole, NewStory, Person,
    PersonAction, PhotoPage, Post, PostPage, Relation, Story, StoryAudience, StoryAuthor,
};
pub use places::{
    map_link, Contact, Degrees, LiveLocation, LivePoint, LiveShare, Location, NewLocation,
};
pub use polls::{NewPoll, Poll, PollOption};
pub use preview::{ChatPreview, ReadMark, Receipt};
pub use profile::{ChatProfile, SavedTopic, SharedCount, SharedKind, SharedPage, Shop};
pub use push::{FcmToken, Notice, NoticeGroup, PushAddress, PushState, WebPushAddress};
pub use quick::QuickReply;
pub use rich::{BigEmoji, CustomEmoji, EmojiPack, Entity, EntityKind, PackEmoji};
pub use rooms::{
    AdminAction, AdminLog, Badge, ClearRule, EditRule, FolderRules, InviteLink, JoinAsk, LinkRules,
    Member, MemberFilter, NamedChat, NamedChats, Roster, TopicIcon,
};
pub use schedule::{Quote, Schedule, SendOptions};
pub use search::{FoundChat, FoundMessage};
pub use sending::{ForwardHow, FoundPage, LinkCard, PeoplePage, PersonAt, ReadBy, SearchQuery};
pub use service::ServiceEvent;
pub use settings::{
    Audience, Birthday, BlockedPage, ChatKey, ChatTheme, DetailChange, DetailKey, Device,
    DeviceList, EmailCode, KeyState, NameColour, Named, OwnDetails, Passkey, PasswordChange,
    PasswordState, PrivacyKey, PrivacyRule, PrivacySetting, Proxy, ProxyKind, ProxyList,
    StorageChat, StorageClear, StorageKind, StoragePart, StorageUse, ThemeColours,
};
pub use shown::{Place, Said, ShownRules, Talk, Talked};
pub use speech::{SpeechAllowance, SpokenWord, Transcript};
pub use stickers::{StickerFit, StickerFormat, StickerItem, StickerPack, StickerSpec};
pub use threads::{
    CommentThread, ForumRule, ForumTopic, NewTopic, TopicGroup, TopicInfo, TopicKind, TopicPage,
    TopicState,
};
pub use typing::{Activity, ChatActivity};

#[derive(Debug, Clone, PartialEq, Eq, TS)]
#[ts(type = "string")]
pub struct ChatId(pub String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum ChatKind {
    Dialog,
    Group,
    Channel,
    /// The chat with oneself: Telegram's Saved Messages.
    Saved,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct Chat {
    #[ts(type = "ChatId")]
    pub id: String,
    pub title: String,
    pub kind: ChatKind,
}

/// The messaging service an account belongs to. Its lowercase name is also
/// the prefix of the shell commands that serve its accounts
/// (`telegram_messages`, `whatsapp_messages`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(rename_all = "lowercase")]
pub enum Network {
    Telegram,
    WhatsApp,
    Instagram,
    Messenger,
    Discord,
    Signal,
    GoogleMessages,
    GoogleChat,
    Slack,
    LinkedIn,
    X,
    TikTok,
}

impl Network {
    /// Every network, in the order the page lists them.
    pub const ALL: [Network; 12] = [
        Network::Telegram,
        Network::WhatsApp,
        Network::Instagram,
        Network::Messenger,
        Network::Discord,
        Network::Signal,
        Network::GoogleMessages,
        Network::GoogleChat,
        Network::Slack,
        Network::LinkedIn,
        Network::X,
        Network::TikTok,
    ];

    /// The lowercase name: what the page receives, and the prefix of the
    /// network's shell commands.
    pub const fn as_str(self) -> &'static str {
        match self {
            Network::Telegram => "telegram",
            Network::WhatsApp => "whatsapp",
            Network::Instagram => "instagram",
            Network::Messenger => "messenger",
            Network::Discord => "discord",
            Network::Signal => "signal",
            Network::GoogleMessages => "googlemessages",
            Network::GoogleChat => "googlechat",
            Network::Slack => "slack",
            Network::LinkedIn => "linkedin",
            Network::X => "x",
            Network::TikTok => "tiktok",
        }
    }

    /// Its name for a person, as the page writes it (`networkName`).
    pub const fn title(self) -> &'static str {
        match self {
            Network::Telegram => "Telegram",
            Network::WhatsApp => "WhatsApp",
            Network::Instagram => "Instagram",
            Network::Messenger => "Messenger",
            Network::Discord => "Discord",
            Network::Signal => "Signal",
            Network::GoogleMessages => "Google Messages",
            Network::GoogleChat => "Google Chat",
            Network::Slack => "Slack",
            Network::LinkedIn => "LinkedIn",
            Network::X => "X",
            Network::TikTok => "TikTok",
        }
    }
}

/// Where others find an account: its person gives it to those who are to
/// write to them. Each is empty where the network has no such thing or does
/// not say it. Kept with the session, so it is known offline too; never in
/// a log.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct Reach {
    /// Without an `@`.
    pub username: String,
    /// Phone numbers, as they are dialled: a phone may have two cards.
    pub numbers: Vec<String>,
    /// An e-mail address, or that of the account's page.
    pub address: String,
}

impl std::fmt::Debug for Reach {
    /// What is there, not what it is: this may get into a log.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Reach")
            .field("username", &!self.username.is_empty())
            .field("numbers", &self.numbers.len())
            .field("address", &!self.address.is_empty())
            .finish()
    }
}

impl Reach {
    /// What tells the account from another with the same title: its
    /// `@username`, else its number, else its address; "" with none.
    pub fn handle(&self) -> String {
        if self.username.is_empty() {
            self.numbers.first().unwrap_or(&self.address).clone()
        } else {
            format!("@{}", self.username)
        }
    }

    pub fn by_username(username: &str) -> Self {
        Self {
            username: username.trim_start_matches('@').to_owned(),
            ..Self::default()
        }
    }

    pub fn with_number(mut self, number: &str) -> Self {
        if !number.is_empty() && !self.numbers.iter().any(|known| known == number) {
            self.numbers.push(number.to_owned());
        }
        self
    }
}

/// One person's login on one network, with its chats.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct Account {
    pub id: String,
    pub title: String,
    pub network: Network,
    pub chats: Vec<Chat>,
    /// The network's own id of the account's user, which stays whatever they
    /// rename: two accounts of one network with the same one are the same
    /// account, logged in twice. "" while it is not known. It is kept with
    /// the session, so it is known offline too.
    pub user: String,
    /// What tells the account from another with the same title: its
    /// `@username` or phone number. "" when there is nothing to add.
    /// The first of what `reach` has ([`Reach::handle`]).
    pub handle: String,
    /// Where others find the account: for the person's own card.
    pub reach: Reach,
    /// When the account was added here, unix seconds; 0 when unknown.
    #[ts(type = "number")]
    pub added: i64,
}

/// Where a login stands: the network wants a code, an e-mail address, a
/// password or a scanned QR code, its own login page is open, it wants an emoji picked on the
/// phone, or the account is in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "_tag")]
pub enum AuthStep {
    Code {
        id: String,
    },
    /// The network wants an e-mail address to send its codes to (Telegram,
    /// from an account that has none).
    Email {
        id: String,
    },
    /// The network sent a code to the account's e-mail address.
    EmailCode {
        id: String,
        /// The address as the network shows it, most of it hidden
        /// (`a***@example.com`).
        address: String,
    },
    Password {
        id: String,
        /// The hint the person left themselves for it, if any.
        #[serde(skip_serializing_if = "String::is_empty")]
        hint: String,
    },
    Qr {
        id: String,
        link: String,
    },
    /// The network's own login page is open in a window of its own.
    Window {
        id: String,
    },
    /// The network's app on the person's phone asks which emoji shows here
    /// (Google Messages). "" while the phone has not answered yet.
    Emoji {
        id: String,
        emoji: String,
    },
    /// A code to type in the network's app on the person's phone, in place
    /// of scanning one (WhatsApp).
    PairCode {
        id: String,
        code: String,
    },
    Authorized {
        account: Account,
    },
}

/// Whether a chat's earlier messages can come from the network's encrypted
/// backup, as far as this device knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BackupState {
    /// Not for this chat, or not in this version: nothing is offered.
    Off,
    /// The person can restore them.
    Missing,
    /// A restore was begun, and its last answer never came.
    Unfinished,
    /// They come as the person scrolls up.
    Ready,
}

/// What the network says of an account's backup before it is opened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BackupCheck {
    /// The backup has a PIN.
    pub pin: bool,
    /// How many times a PIN can still be tried, when the network says so.
    pub attempts: Option<u32>,
    /// Why a PIN would not be sent now, for the person.
    pub refusal: Option<String>,
}

/// How a person opens their backup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BackupMethod {
    Code,
    Pin,
    /// Finishes a restore that was begun, with nothing typed.
    Finish,
}

#[cfg(test)]
mod json_expected;

#[cfg(test)]
mod json_samples;

#[cfg(test)]
mod json_shape {
    use super::json_expected::EXPECTED;

    #[test]
    fn what_tells_an_account_apart_is_no_part_of_a_log() {
        let both = Reach::by_username("@ann").with_number("+15550100");
        assert_eq!(both.handle(), "@ann");
        let number = Reach::default().with_number("+15550100");
        assert_eq!(number.clone().with_number("+15550100").numbers.len(), 1);
        assert_eq!(number.handle(), "+15550100");
        let logged = format!("{both:?}");
        assert!(
            !logged.contains("ann") && !logged.contains("555"),
            "{logged}"
        );
    }
    use super::json_samples::samples;
    use super::Reach;

    #[test]
    fn json_is_what_the_page_decoded_before() {
        let expected: Vec<(&str, &str)> = EXPECTED
            .lines()
            .filter(|line| !line.is_empty())
            .map(|line| line.split_once('\t').expect("name, tab, json"))
            .collect();
        let actual = samples();
        assert_eq!(actual.len(), expected.len(), "one expected line per sample");
        for ((name, json), (expected_name, expected_json)) in actual.iter().zip(expected) {
            assert_eq!(*name, expected_name);
            assert_eq!(json, expected_json, "{name} changed shape");
        }
    }

    #[test]
    fn networks_serialise_lowercase() {
        for network in super::Network::ALL {
            assert_eq!(
                serde_json::to_string(&network).expect("serialises"),
                format!("\"{}\"", network.as_str())
            );
            assert_eq!(
                serde_json::from_str::<super::Network>(&format!("\"{}\"", network.as_str()))
                    .expect("decodes"),
                network
            );
        }
        assert_eq!(super::Network::WhatsApp.as_str(), "whatsapp");
        assert_eq!(super::Network::TikTok.as_str(), "tiktok");
    }
}

#[cfg(test)]
mod generated_types {
    use super::{Account, Chat, ChatId, ChatKind, Network, Reach};
    use std::path::PathBuf;
    use ts_rs::TS;

    fn committed_types_path() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../web/src/generated/core.ts")
    }

    fn generated_types() -> String {
        let cfg = ts_rs::Config::new();
        format!(
            "export {}\n\nexport {}\n\nexport {}\n\nexport {}\n\nexport {}\n\nexport {}\n",
            ChatId::decl(&cfg),
            ChatKind::decl(&cfg),
            Chat::decl(&cfg),
            Network::decl(&cfg),
            Reach::decl(&cfg),
            Account::decl(&cfg),
        )
    }

    #[test]
    fn committed_types_match_the_core() {
        let path = committed_types_path();
        let committed = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
        let generated = generated_types();
        assert_eq!(
            committed,
            generated,
            "generated types are stale; replace {} with the core export",
            path.display()
        );
    }

    #[test]
    fn core_has_no_socket_crates() {
        let manifest = include_str!("../Cargo.toml");
        let sources = [
            include_str!("lib.rs")
                .split("#[cfg(test)]")
                .next()
                .unwrap_or(""),
            include_str!("actions.rs"),
            include_str!("article.rs"),
            include_str!("details.rs"),
            include_str!("extras.rs"),
            include_str!("groups.rs"),
            include_str!("join.rs"),
            include_str!("later.rs"),
            include_str!("link_preview.rs"),
            include_str!("live.rs"),
            include_str!("media.rs"),
            include_str!("message.rs"),
            include_str!("origin.rs"),
            include_str!("places.rs"),
            include_str!("polls.rs"),
            include_str!("preview.rs"),
            include_str!("profile.rs"),
            include_str!("rich.rs"),
            include_str!("schedule.rs"),
            include_str!("search.rs"),
            include_str!("sending.rs"),
            include_str!("stickers.rs"),
            include_str!("threads.rs"),
            include_str!("typing.rs"),
        ];
        for banned in [
            "tokio",
            "tungstenite",
            "grammers",
            "websocket",
            "mio",
            "std::net",
            "TcpStream",
            "tdlib",
        ] {
            assert!(
                !manifest.contains(banned),
                "core must not depend on {banned}"
            );
            for source in sources {
                assert!(!source.contains(banned), "core must not contain {banned}");
            }
        }
    }
}
