//! What a network's crate supplies: how to log in, and a connected client.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crm_chat_core::{
    Activity, BioRule, ButtonAnswer, ChatProfile, Contact, ContactMatch, DetailChange, DeviceList,
    EditRule, Entity, FolderRules, GroupRules, InviteLink, LinkPreview, MediaKind, MemberFilter,
    MemberPage, MemberRight, Named, Network, One, OwnDetails, Person, PersonAction, PhotoPage,
    PostPage, Reach, ReadBy, Role, Sender, SimCard, StickerPack, StickerSpec, Story, StoryAuthor,
    WebPushAddress, WriteRule,
};
pub use crm_chat_network::async_trait;
use crm_chat_network::paste::Wanted;
use crm_chat_network::{
    vocabulary as v, Error, LoginKind, LoginMethod, LoginPage, Markup, Result, WindowLogin,
};
use serde::{Deserialize, Serialize};
use tokio::sync::watch;

use crate::hub::Hub;
use crate::model::{Chat, Message};

/// Told how far a transfer is: so many bytes, of so many.
pub type Far = Arc<dyn Fn(i64, i64) + Send + Sync>;

/// Whom a message can be deleted for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteScope {
    /// This account's devices only (or this device only).
    Me,
    /// Own messages for everyone; any message for this account.
    Everyone,
    /// Own messages, always for everyone; no others.
    Own,
}

impl DeleteScope {
    /// Whether one's own messages can go for everyone.
    pub fn for_all(self) -> bool {
        matches!(self, Self::Everyone | Self::Own)
    }
}

/// What the network can do; the page hides the rest.
#[derive(Debug, Clone, Copy)]
pub struct Features {
    pub login: &'static [LoginKind],
    pub sendable: &'static [MediaKind],
    pub upload_limit: Option<u64>,
    /// How the texts given to [`Client::send`] and [`Client::edit`] are
    /// formatted. With [`Markup::Signal`] the marks are out of the text and
    /// in the entities.
    pub markup: Markup,
    /// People can be named in a group's message, and it is marked as
    /// mentioning them.
    pub mentions: bool,
    /// How many files go as one message; 0 where each is its own.
    pub album: usize,
    /// A photo or video can be sent to be seen once.
    pub view_once: bool,
    /// A contact can be sent, and the account has a list of them.
    pub contacts: bool,
    /// Polls can be sent, voted in and closed ([`crate::polls`]).
    pub polls: bool,
    /// Stickers can be sent, and the account has packs of them; what a
    /// sticker of another network is made into.
    pub stickers: Option<StickerSpec>,
    /// Messages can be sent on to other chats.
    pub forward: bool,
    /// The account has a chat with itself ([`Client::saved_chat`]).
    pub saved: bool,
    pub edit: bool,
    pub delete: Option<DeleteScope>,
    pub typing: bool,
    pub mute: bool,
    /// A mute can end by itself ([`Client::mute_for`]).
    pub mute_for: bool,
    /// It is known who gave each reaction.
    pub who_reacted: bool,
    /// The times offered for [`Client::set_timer`], in seconds.
    pub timers: &'static [i32],
    pub archive: bool,
    pub read_receipts: bool,
    pub delivery_receipts: bool,
    /// Messages can be pinned in their chat ([`Client::pin_message`]).
    pub pin_messages: bool,
    /// What happened in a chat comes as [`Message::service`].
    pub service_lines: bool,
    /// [`Client::history`] goes back to a chat's first message and says so,
    /// whoever's device it was written on.
    pub whole_history: bool,
    /// The network's own lines are not kept: a chat with nothing else is
    /// empty here.
    pub drops_lines: bool,
    /// A chat's new messages can be set to go after a while
    /// ([`Client::set_timer`]).
    pub auto_delete: bool,
    /// Any emoji is a reaction, not only the ones offered.
    pub any_reaction: bool,
    /// A reaction to a story can be taken back
    /// ([`Client::react_to_story`] with "").
    pub undo_story_reactions: bool,
    /// Chats can be pinned to the top of the list.
    pub pin: bool,
    /// A chat can be marked unread.
    pub mark_unread: bool,
    /// [`Client::read_privately`] tells the account's other devices.
    pub private_sync: bool,
    /// A whole chat can be deleted ([`Chat::delete_both`](crate::model::Chat)
    /// says where for both sides).
    pub delete_chat: bool,
    /// Strangers' chats wait to be accepted ([`Chat::request`](crate::model::Chat)).
    pub requests: bool,
    /// Groups can be made and left.
    pub groups: bool,
    /// Groups have invite links, and people are added to them.
    pub invites: bool,
    /// Where those links lead, as
    /// [`Joining::link_hosts`](crm_chat_network::Joining::link_hosts).
    pub link_hosts: &'static [&'static str],
    /// Groups have admins, who say what the rest may do.
    pub moderation: bool,
    /// What a group's people are, its name, its link and those who ask to
    /// come in can be looked after ([`crate::care`]).
    pub group_care: bool,
    /// Not everyone may write in every group ([`Client::write_rule`]).
    pub write_rules: bool,
    /// People can be found, befriended and written to.
    pub people: bool,
    /// The network finds the person's contacts by number or address.
    pub match_contacts: bool,
    /// Profile photos can be seen large.
    pub photos: bool,
    /// The account's own photos, and a group's, can be set and deleted.
    pub own_photos: bool,
    /// Chats are sorted into folders ([`crate::folders`]).
    pub folders: bool,
    /// The groups shared with a person are known.
    pub related: bool,
    /// The account can keep a note on a person, for itself.
    pub person_notes: bool,
    /// The account's own bio can be changed, to one this rule takes.
    pub own_bio: Option<BioRule>,
    /// Where the account is logged in can be seen.
    pub devices: bool,
    /// The account's own name can be changed.
    pub own_details: bool,
    /// So can its username.
    pub own_username: bool,
    /// Whom the account blocked can be seen, and let go with
    /// [`Client::relate`].
    pub blocked_list: bool,
    /// The network says who is in a group.
    pub group_members: bool,
    /// People can be taken out of groups, on a network without the rest of
    /// [`Self::moderation`].
    pub group_removal: bool,
    /// The network says who has read a message of this account's.
    pub readers: bool,
    pub stories: bool,
    pub posts: bool,
    /// Some messages go through the carrier, once the person allows it.
    pub carrier_texts: bool,
    /// The phone may have several SIM cards, one for each chat.
    pub sim_cards: bool,
    /// The phone the account is on hands over its contacts.
    pub phone_book: bool,
    /// The network counts whom the account writes to most.
    pub top_people: bool,
    /// Messages may have buttons the network is told of.
    pub buttons: bool,
    /// Chats can be reported as spam, and are held apart then.
    pub report_spam: bool,
    /// The network sends pushes to a Web Push address made for this key,
    /// its server's public one ([`Client::set_push`]).
    pub push_key: Option<&'static str>,
}

impl Features {
    /// Text both ways, and nothing else: what a network starts from.
    pub const NONE: Self = Self {
        login: &[],
        sendable: &[],
        upload_limit: None,
        markup: Markup::Plain,
        mentions: false,
        album: 0,
        view_once: false,
        contacts: false,
        polls: false,
        stickers: None,
        forward: false,
        saved: false,
        edit: false,
        delete: None,
        typing: false,
        mute: false,
        mute_for: false,
        who_reacted: false,
        timers: &[86_400, 604_800, 2_678_400],
        archive: false,
        read_receipts: false,
        delivery_receipts: false,
        pin_messages: false,
        service_lines: false,
        whole_history: false,
        drops_lines: false,
        auto_delete: false,
        any_reaction: false,
        undo_story_reactions: false,
        pin: false,
        mark_unread: false,
        private_sync: false,
        delete_chat: false,
        requests: false,
        groups: false,
        invites: false,
        link_hosts: &[],
        moderation: false,
        group_care: false,
        write_rules: false,
        people: false,
        match_contacts: false,
        photos: false,
        own_photos: false,
        folders: false,
        related: false,
        person_notes: false,
        own_bio: None,
        devices: false,
        own_details: false,
        own_username: false,
        blocked_list: false,
        group_members: false,
        group_removal: false,
        readers: false,
        stories: false,
        posts: false,
        carrier_texts: false,
        sim_cards: false,
        phone_book: false,
        top_people: false,
        buttons: false,
        report_spam: false,
        push_key: None,
    };
}

/// Who logged in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    /// The account's name in the page.
    pub title: String,
    /// The network's id of this person: their own messages and reactions.
    pub me: String,
    /// Where others find them, as far as the login told; what the client
    /// learns later counts more ([`crate::Hub::know_reach`]).
    #[serde(default)]
    pub reach: Reach,
}

/// What the person needs for a login now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Shown {
    /// A QR code to scan.
    Qr(String),
    /// The emoji to pick on the phone; "" until the phone has answered.
    Emoji(String),
}

/// Where a login leaves its session, and how it shows the person what to
/// scan or to pick.
#[derive(Clone)]
pub struct LoginDesk {
    pub(crate) dir: PathBuf,
    pub(crate) shown: watch::Sender<Option<Shown>>,
    pub(crate) beside: bool,
}

impl LoginDesk {
    /// The account's directory. The login leaves its session here before it
    /// answers.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The login is to work while the network's own website is open too
    /// ([`crm_chat_network::Network::logs_in_beside`]).
    pub fn beside(&self) -> bool {
        self.beside
    }

    /// The QR code to scan now; a later one replaces it.
    pub fn qr(&self, link: &str) {
        self.shown.send_replace(Some(Shown::Qr(link.to_owned())));
    }

    /// The emoji the person has to pick on their phone.
    pub fn emoji(&self, emoji: &str) {
        self.shown
            .send_replace(Some(Shown::Emoji(emoji.to_owned())));
    }
}

/// A network's protocol. One value serves all its accounts.
#[async_trait]
pub trait Protocol: Send + Sync + 'static {
    fn network(&self) -> Network;

    fn features(&self) -> &'static Features;

    /// Whether [`Client::relate`] can block someone and unblock them.
    fn blocks(&self) -> bool {
        true
    }

    /// Logs in by QR code: shows it through `desk`, renews it while it runs
    /// out, and answers once the phone has approved and the session is in
    /// [`LoginDesk::dir`]. Dropped when the person gives up.
    async fn login(&self, method: LoginMethod, desk: LoginDesk) -> Result<Identity> {
        let _ = (method, desk);
        Err(Error::new("This network logs in on its own page"))
    }

    fn login_page(&self) -> Option<LoginPage> {
        None
    }

    /// What a pasted session has to hold (`LoginMethod::Keys`); `None` where
    /// keys are something else (Slack) or nothing. [`Protocol::finish_window`]
    /// takes it over, as it does a login window's.
    fn pasted(&self) -> Option<Wanted> {
        None
    }

    /// The network's id of the account's user, over all of the network: a
    /// login of a user already here renews that account. "" where the
    /// network does not say who it is; no login is a renewal then.
    fn user(&self, dir: &Path, identity: &Identity) -> String {
        let _ = dir;
        identity.me.clone()
    }

    /// What a chat is for every member, seen by the account of `user`
    /// ([`Self::user`]): the same chat of another own account is known by
    /// it. By default a group goes by its id, and nothing is said of a
    /// private chat. A network whose ids are the account's own says `None`.
    fn one(&self, user: &str, chat: &Chat) -> Option<One> {
        let _ = user;
        chat.group.then(|| One::group(&chat.id)).flatten()
    }

    /// Whether a login that was replaced is ended at the network
    /// ([`Client::logout`]). Only where each login is a device of its own,
    /// so that ending the old one cannot touch the new one: logins on a web
    /// page may share the browser's session, and stay for the person to end.
    fn ends_replaced(&self) -> bool {
        false
    }

    /// Takes over a window login: `None` while the person is not in yet.
    async fn finish_window(&self, dir: &Path, login: WindowLogin) -> Result<Option<Identity>> {
        let _ = (dir, login);
        Err(Error::new("This network has no login window"))
    }

    /// Whether the window has done its part of a login that goes on without
    /// it, in [`Self::after_window`]. While not,
    /// [`Self::finish_window`] is asked, which such a network answers with
    /// `None`.
    fn window_is_done(&self, login: &WindowLogin) -> bool {
        let _ = login;
        false
    }

    /// Goes on with a login whose window is closed: shows the emoji to pick
    /// on the phone through `desk`, and answers once the session is in
    /// [`LoginDesk::dir`]. Dropped when the person gives up.
    async fn after_window(&self, login: WindowLogin, desk: LoginDesk) -> Result<Identity> {
        let _ = (login, desk);
        Err(Error::new("This network has no login window"))
    }

    /// The client of a saved session. Makes no connection yet.
    async fn open(&self, dir: &Path, hub: Hub) -> Result<Arc<dyn Client>>;
}

/// A file going out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutFile {
    pub kind: MediaKind,
    pub name: String,
    pub mime: String,
    pub bytes: Vec<u8>,
    pub width: i32,
    pub height: i32,
    pub duration: i32,
    /// Loudness, 0–31 a sample.
    pub waveform: Vec<u8>,
    /// A JPEG still, and its size.
    pub thumb: Option<(Vec<u8>, i32, i32)>,
    /// What the client named the file with ([`Hub::file`]) when it is a
    /// sticker of the network's own; null for any other file.
    pub source: serde_json::Value,
}

/// A message going out.
#[derive(Debug, Clone)]
pub struct Outgoing {
    pub chat: String,
    /// This device's id for it until the network gives one; unique, so a
    /// network that takes a client's id (against sending twice) can have it.
    pub local: String,
    /// The text, or the file's caption.
    pub text: String,
    /// The text's formatting and mentions, where [`Features::markup`] takes
    /// them out of it.
    pub entities: Vec<Entity>,
    /// It was somebody's message before.
    pub forwarded: bool,
    /// The file is to be seen once ([`Features::view_once`]).
    pub once: bool,
    /// Someone's name and numbers, instead of a text ([`Features::contacts`]).
    pub contacts: Vec<Contact>,
    /// A poll, whose question is the text ([`Features::polls`]).
    pub poll: Option<crate::polls::Ballot>,
    pub reply: Option<Message>,
    pub file: Option<OutFile>,
    /// An album's other files ([`Features::album`]).
    pub more: Vec<OutFile>,
}

/// What the network said to a sent message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sent {
    pub id: String,
    pub at: i64,
    /// The network has only taken it in; [`Hub::message`] with
    /// `replaces: Some(id)`, or [`Hub::failed`], ends it.
    pub pending: bool,
    /// The card the message got for a link in it.
    pub link: Option<LinkPreview>,
    /// When its disappearing timer ends ([`Message::expires`]).
    pub expires: Option<i64>,
    pub extra: serde_json::Value,
}

/// How a connection ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End {
    /// It broke, or the network answered with an error: tried again, later
    /// each time.
    Lost(String),
    /// Nothing answered at all, as where there is no network: tried again
    /// too, but never much later, for nobody is asked too often. Not for a
    /// refusal or a rate limit.
    Unreached(String),
    /// The network ended this login.
    LoggedOut,
    /// The network will not have this client; not tried again.
    Refused(String),
    /// The network wants the person to do something on its own site first
    /// (a check, a consent, a verification). The account sends nothing until
    /// it has looked again (`crm_chat_network::pace`), or the person says it
    /// is done. `page` is the network's page for it.
    ActionRequired { page: String },
}

/// One account's client. Calls may come at any time, also while not
/// connected: they then fail with a reason. Futures may be dropped halfway.
#[async_trait]
pub trait Client: Send + Sync {
    /// Connects and stays connected, telling the hub what happens
    /// ([`Hub::ready`] once up to date), until the connection ends.
    async fn run(&self) -> End;

    async fn send(&self, message: Outgoing) -> Result<Sent>;

    /// Has the network itself send a failed message again. `false`: it cannot,
    /// and the kit sends what it kept of it as a new one.
    async fn resend(&self, message: &Message) -> Result<bool> {
        let _ = message;
        Ok(false)
    }

    /// Marks the chat read up to `newest`; `ids` are the messages newly
    /// read, oldest first.
    async fn read(&self, chat: &str, newest: &Message, read: &[Message]) -> Result<()>;

    /// Messages were read, and only this account may know: tells its other
    /// devices, where that tells nobody else. By default nothing is told.
    async fn read_privately(&self, chat: &str, newest: &Message, read: &[Message]) -> Result<()> {
        let _ = (chat, newest, read);
        Ok(())
    }

    async fn react(&self, message: &Message, emoji: &str, add: bool) -> Result<()>;

    /// `entities` as [`Outgoing::entities`].
    async fn edit(&self, message: &Message, text: &str, entities: &[Entity]) -> Result<()> {
        let _ = (message, text, entities);
        Err(Error::new("Messages cannot be edited here"))
    }

    /// Whether this account may delete what others wrote in the chat, for
    /// everyone in it.
    async fn may_delete_others(&self, chat: &str) -> Result<bool> {
        let _ = chat;
        Ok(false)
    }

    /// Deletes `messages`; for everyone when `everyone` (own ones, and those
    /// of others where [`Self::may_delete_others`]).
    async fn delete(&self, messages: &[Message], everyone: bool) -> Result<()> {
        let _ = (messages, everyone);
        Err(Error::new("Messages cannot be deleted here"))
    }

    async fn typing(&self, chat: &str, activity: Activity) -> Result<()> {
        let _ = (chat, activity);
        Ok(())
    }

    async fn set_muted(&self, chat: &str, muted: bool) -> Result<()> {
        let _ = (chat, muted);
        Err(Error::new("Chats cannot be muted here"))
    }

    /// Mutes the chat for so many seconds from now; the client ends it here.
    async fn mute_for(&self, chat: &str, seconds: u32) -> Result<()> {
        let _ = (chat, seconds);
        Err(Error::unsupported(v::MUTE_FOR))
    }

    async fn set_archived(&self, chat: &str, archived: bool) -> Result<()> {
        let _ = (chat, archived);
        Err(Error::new("Chats cannot be archived here"))
    }

    async fn set_pinned(&self, chat: &str, pinned: bool) -> Result<()> {
        let _ = (chat, pinned);
        Err(Error::unsupported(v::PIN_CHATS))
    }

    async fn set_marked_unread(&self, chat: &str, unread: bool) -> Result<()> {
        let _ = (chat, unread);
        Err(Error::unsupported(v::MARK_UNREAD))
    }

    /// Deletes the chat here, or for `everyone` in it. What this device
    /// keeps of it goes afterwards ([`Hub::forget_chat`]).
    async fn delete_chat(&self, chat: &str, everyone: bool) -> Result<()> {
        let _ = (chat, everyone);
        Err(Error::unsupported(v::DELETE_CHAT))
    }

    /// Pins a message in its chat for everyone, or takes the pin off; the
    /// hub is told ([`Hub::set_pinned`]).
    async fn pin_message(&self, message: &Message, pinned: bool) -> Result<()> {
        let _ = (message, pinned);
        Err(Error::unsupported(v::PIN_MESSAGES))
    }

    /// Whether this account may pin messages in the chat, where the network
    /// has pins.
    async fn may_pin(&self, chat: &str) -> Result<bool> {
        let _ = chat;
        Ok(true)
    }

    /// Votes in a poll; the hub is told afterwards.
    async fn vote(&self, message: &Message, vote: &crate::polls::Vote) -> Result<()> {
        let _ = (message, vote);
        Err(Error::unsupported(v::POLLS))
    }

    /// Closes the account's own poll; the hub is told afterwards.
    async fn close_poll(&self, message: &Message) -> Result<()> {
        let _ = message;
        Err(Error::unsupported(v::POLLS))
    }

    /// The account's packs, without their stickers. A sticker's file is
    /// named ([`Hub::file`]) with the pack's id as `set` in its source.
    async fn sticker_packs(&self) -> Result<Vec<StickerPack>> {
        Err(Error::unsupported(v::STICKERS))
    }

    /// A pack with its stickers, whether the account has it or not.
    async fn sticker_pack(&self, set: &str) -> Result<StickerPack> {
        let _ = set;
        Err(Error::unsupported(v::STICKERS))
    }

    /// The same by the pack's public name.
    async fn sticker_pack_named(&self, name: &str) -> Result<StickerPack> {
        let _ = name;
        Err(Error::unsupported(v::STICKERS))
    }

    async fn set_sticker_pack_installed(&self, set: &str, installed: bool) -> Result<()> {
        let _ = (set, installed);
        Err(Error::unsupported(v::STICKERS))
    }

    /// Sets after how many seconds the chat's new messages go, 0 for never;
    /// the hub is told ([`Chat::timer`](crate::model::Chat)).
    async fn set_timer(&self, chat: &str, after: u32) -> Result<()> {
        let _ = (chat, after);
        Err(Error::unsupported(v::AUTO_DELETE))
    }

    /// Changes the folder with this key, or makes one for `None`; answers
    /// its key. The chats in the rules are the client's own ids. The hub is
    /// told ([`Hub::set_folders`]), here and in the two below.
    async fn save_folder(&self, key: Option<&str>, rules: &FolderRules) -> Result<String> {
        let _ = (key, rules);
        Err(Error::unsupported(v::EDIT_FOLDERS))
    }

    /// The chats in it stay.
    async fn delete_folder(&self, key: &str) -> Result<()> {
        let _ = key;
        Err(Error::unsupported(v::EDIT_FOLDERS))
    }

    /// All the folders, in their new order.
    async fn order_folders(&self, keys: &[String]) -> Result<()> {
        let _ = keys;
        Err(Error::unsupported(v::EDIT_FOLDERS))
    }

    /// The groups the other side of a private chat is in too, as chats.
    async fn common_groups(&self, chat: &str) -> Result<Vec<String>> {
        let _ = chat;
        Err(Error::unsupported(v::RELATED))
    }

    /// The account's own note on a person, "" for none. When another device
    /// writes another one, the hub is told ([`Hub::note_changed`]).
    async fn person_note(&self, user: &str) -> Result<String> {
        let _ = user;
        Err(Error::unsupported(v::PERSON_NOTES))
    }

    /// "" removes it.
    async fn set_person_note(&self, user: &str, text: &str) -> Result<()> {
        let _ = (user, text);
        Err(Error::unsupported(v::PERSON_NOTES))
    }

    /// The account's contacts on this network.
    async fn contacts(&self) -> Result<Vec<Contact>> {
        Err(Error::unsupported(v::CONTACTS))
    }

    /// The chat with a contact, by its `user` or its number, which the hub
    /// has when this answers; `None` when they are not on this network.
    async fn contact_chat(&self, contact: &Contact) -> Result<Option<String>> {
        let _ = contact;
        Err(Error::unsupported(v::CONTACTS))
    }

    /// The chat with oneself, which the hub has when this answers.
    async fn saved_chat(&self) -> Result<String> {
        Err(Error::unsupported(v::SAVED_MESSAGES))
    }

    /// Lets a stranger's chat in, or turns it down.
    async fn answer_request(&self, chat: &str, accept: bool) -> Result<()> {
        let _ = (chat, accept);
        Err(Error::unsupported(v::REQUESTS))
    }

    /// Answers the new group's chat.
    async fn create_group(&self, title: &str, members: &[String]) -> Result<String> {
        let _ = (title, members);
        Err(Error::unsupported(v::GROUP_ADMIN))
    }

    /// A page of who is in a group. Only with [`Features::group_members`].
    async fn group_members(&self, chat: &str, from: Option<&str>) -> Result<MemberPage> {
        let _ = (chat, from);
        Err(Error::unsupported(v::GROUP_MEMBERS))
    }

    async fn leave_group(&self, chat: &str) -> Result<()> {
        let _ = chat;
        Err(Error::unsupported(v::GROUP_ADMIN))
    }

    /// "" removes the description.
    async fn describe_group(&self, chat: &str, text: &str) -> Result<()> {
        let _ = (chat, text);
        Err(Error::unsupported("setDescription"))
    }

    /// Adds someone to a group, or invites them where they have to agree.
    async fn add_member(&self, chat: &str, user: &str) -> Result<()> {
        let _ = (chat, user);
        Err(Error::unsupported(v::JOIN))
    }

    /// The link that lets people into a group; made where there is none.
    async fn invite_link(&self, chat: &str) -> Result<String> {
        let _ = chat;
        Err(Error::unsupported(v::JOIN))
    }

    /// What an invite link leads to; `None` for any other link.
    async fn open_invite(&self, url: &str) -> Result<Option<crate::rooms::Invite>> {
        let _ = url;
        Err(Error::unsupported(v::JOIN))
    }

    /// Comes into a group, whose chat the hub has when this answers;
    /// `None` when an admin has to agree first.
    async fn join_by_invite(&self, url: &str) -> Result<Option<String>> {
        let _ = url;
        Err(Error::unsupported(v::JOIN))
    }

    /// Makes someone an admin or a member; `Role::Left` and
    /// `Role::Banned` put them out.
    async fn set_role(&self, chat: &str, user: &str, role: Role) -> Result<()> {
        let _ = (chat, user, role);
        Err(Error::unsupported(v::MODERATION))
    }

    /// What plain members may not do now.
    async fn group_rules(&self, chat: &str) -> Result<GroupRules> {
        let _ = chat;
        Err(Error::unsupported(v::MODERATION))
    }

    /// All that plain members may not do.
    async fn set_refused(&self, chat: &str, refused: &[MemberRight]) -> Result<()> {
        let _ = (chat, refused);
        Err(Error::unsupported(v::MODERATION))
    }

    /// A group's people and what each is, those of `filter` at least; the
    /// banned ones only where they are asked for.
    async fn roster(&self, chat: &str, filter: MemberFilter) -> Result<Vec<(String, Role)>> {
        let _ = (chat, filter);
        Err(Error::unsupported(v::MEMBERS))
    }

    /// What this account is in the group.
    async fn own_role(&self, chat: &str) -> Result<Role> {
        let _ = chat;
        Err(Error::unsupported(v::MEMBERS))
    }

    /// What this account may change of the group.
    async fn edit_rule(&self, chat: &str) -> Result<EditRule> {
        let _ = chat;
        Err(Error::unsupported(v::EDIT_CHAT))
    }

    async fn set_title(&self, chat: &str, title: &str) -> Result<()> {
        let _ = (chat, title);
        Err(Error::unsupported(v::EDIT_CHAT))
    }

    /// The group's link, where it lets people in now.
    async fn group_link(&self, chat: &str) -> Result<Option<InviteLink>> {
        let _ = chat;
        Err(Error::unsupported(v::INVITE_LINKS))
    }

    /// Has the group's link let people in, making one where there is none;
    /// `asks`: an admin lets each one in.
    async fn rule_link(&self, chat: &str, asks: bool) -> Result<InviteLink> {
        let _ = (chat, asks);
        Err(Error::unsupported(v::INVITE_LINKS))
    }

    /// Another link in the place of the group's, which ends.
    async fn renew_link(&self, chat: &str) -> Result<()> {
        let _ = chat;
        Err(Error::unsupported(v::INVITE_LINKS))
    }

    /// Who asks to come in, and since when (Unix seconds).
    async fn join_asks(&self, chat: &str) -> Result<Vec<(String, i64)>> {
        let _ = chat;
        Err(Error::unsupported(v::INVITE_LINKS))
    }

    async fn answer_ask(&self, chat: &str, user: &str, accept: bool) -> Result<()> {
        let _ = (chat, user, accept);
        Err(Error::unsupported(v::INVITE_LINKS))
    }

    /// What this account may write in the chat.
    async fn write_rule(&self, chat: &str) -> Result<WriteRule> {
        let _ = chat;
        Ok(WriteRule::default())
    }

    /// The people in a group, as `user:<id>`, but for this account. `None`:
    /// only those who wrote something this device holds are known.
    async fn members(&self, chat: &str) -> Result<Option<Vec<Sender>>> {
        let _ = chat;
        Ok(None)
    }

    /// Only with [`Features::readers`].
    async fn read_by(&self, message: &Message) -> Result<ReadBy> {
        let _ = message;
        Err(Error::unsupported(v::READ_BY))
    }

    /// Brings chats into the hub that the network finds and this device may
    /// not have; answers their ids. By default none: only what is here is
    /// searched.
    async fn find_chats(&self, query: &str) -> Result<Vec<String>> {
        let _ = query;
        Ok(Vec::new())
    }

    /// The account's pushes go to `address` from now on; `None`: nowhere
    /// ([`Features::push_key`]).
    async fn set_push(&self, address: Option<&WebPushAddress>) -> Result<()> {
        let _ = address;
        Err(Error::unsupported(v::PUSH))
    }

    /// Whom the account writes to most ([`Features::top_people`]).
    async fn top_people(&self) -> Result<Vec<Person>> {
        Err(Error::unsupported(v::TOP_PEOPLE))
    }

    /// Reports the chat, blocks who wrote it and puts it apart
    /// ([`Features::report_spam`]).
    async fn report_spam(&self, chat: &str) -> Result<()> {
        let _ = chat;
        Err(Error::unsupported(v::REPORT_SPAM))
    }

    /// The ids of the chats held as spam, brought into the hub.
    async fn spam_chats(&self) -> Result<Vec<String>> {
        Err(Error::unsupported(v::REPORT_SPAM))
    }

    async fn not_spam(&self, chat: &str) -> Result<()> {
        let _ = chat;
        Err(Error::unsupported(v::REPORT_SPAM))
    }

    async fn profile(&self, chat: &str) -> Result<ChatProfile> {
        let _ = chat;
        Ok(ChatProfile::default())
    }

    // People (`crm_chat_network::people` says what each is for). Chats are
    // the client's own ids, also in `Person::chat_id`; photos, stories and
    // posts carry messages made with [`Hub::showing`].

    async fn find_people(&self, query: &str) -> Result<Vec<Person>> {
        let _ = query;
        Err(Error::unsupported(v::PEOPLE))
    }

    async fn person(&self, user: &str) -> Result<Person> {
        let _ = user;
        Err(Error::unsupported(v::PEOPLE))
    }

    /// Who a private chat is with.
    async fn user_of_chat(&self, chat: &str) -> Result<Option<String>> {
        let _ = chat;
        Ok(None)
    }

    async fn relate(&self, user: &str, action: PersonAction, note: &str) -> Result<Person> {
        let _ = (user, action, note);
        Err(Error::unsupported(v::PEOPLE))
    }

    async fn people_asking(&self) -> Result<Vec<Person>> {
        Ok(Vec::new())
    }

    /// The chat with someone, which the hub has when this answers.
    async fn person_chat(&self, user: &str) -> Result<String> {
        let _ = user;
        Err(Error::unsupported(v::PEOPLE))
    }

    async fn match_contacts(&self, contacts: &[Contact]) -> Result<Vec<ContactMatch>> {
        let _ = contacts;
        Err(Error::unsupported(v::MATCH_CONTACTS))
    }

    async fn profile_photos(&self, user: &str, from: Option<&str>) -> Result<PhotoPage> {
        let _ = (user, from);
        Err(Error::unsupported(v::PROFILE_PHOTOS))
    }

    async fn chat_photos(&self, chat: &str, from: Option<&str>) -> Result<PhotoPage> {
        let _ = (chat, from);
        Ok(PhotoPage::default())
    }

    /// Adds a photo to the account's profile as its current one; answers
    /// the profile's photos. Only with [`Features::own_photos`].
    async fn add_own_photo(&self, photo: OutFile) -> Result<PhotoPage> {
        let _ = photo;
        Err(Error::unsupported(v::OWN_PHOTOS))
    }

    /// Makes an older photo of the profile current again.
    async fn set_own_photo(&self, photo: &str) -> Result<PhotoPage> {
        let _ = photo;
        Err(Error::unsupported(v::OWN_PHOTOS))
    }

    async fn delete_own_photo(&self, photo: &str) -> Result<PhotoPage> {
        let _ = photo;
        Err(Error::unsupported(v::OWN_PHOTOS))
    }

    /// A group's photo; an error says when the account may not change it.
    async fn add_chat_photo(&self, chat: &str, photo: OutFile) -> Result<PhotoPage> {
        let _ = (chat, photo);
        Err(Error::unsupported(v::OWN_PHOTOS))
    }

    async fn delete_chat_photo(&self, chat: &str, photo: &str) -> Result<PhotoPage> {
        let _ = (chat, photo);
        Err(Error::unsupported(v::OWN_PHOTOS))
    }

    /// The account's own bio. Only with [`Features::own_bio`].
    async fn own_bio(&self) -> Result<String> {
        Err(Error::unsupported(v::OWN_BIO))
    }

    /// Replaces it with one the rule took, or removes it with "".
    async fn set_own_bio(&self, text: &str) -> Result<()> {
        let _ = text;
        Err(Error::unsupported(v::OWN_BIO))
    }

    /// Where the account is logged in, this device too.
    async fn devices(&self) -> Result<DeviceList> {
        Err(Error::unsupported(v::DEVICES))
    }

    /// Logs another device out.
    async fn end_device(&self, device: &str) -> Result<()> {
        let _ = device;
        Err(Error::new("Other devices are logged out on your phone"))
    }

    async fn own_details(&self) -> Result<OwnDetails> {
        Err(Error::unsupported(v::OWN_DETAILS))
    }

    async fn change_details(&self, change: DetailChange) -> Result<OwnDetails> {
        let _ = change;
        Err(Error::unsupported(v::OWN_DETAILS))
    }

    async fn blocked(&self) -> Result<Vec<Named>> {
        Err(Error::unsupported(v::BLOCKED_LIST))
    }

    async fn story_authors(&self) -> Result<Vec<StoryAuthor>> {
        Err(Error::unsupported(v::STORIES))
    }

    async fn stories(&self, user: &str) -> Result<Vec<Story>> {
        let _ = user;
        Err(Error::unsupported(v::STORIES))
    }

    /// Answers the message as sent.
    async fn reply_to_story(&self, user: &str, story: &str, text: &str) -> Result<Message> {
        let _ = (user, story, text);
        Err(Error::unsupported(v::STORIES))
    }

    async fn react_to_story(&self, user: &str, story: &str, emoji: &str) -> Result<()> {
        let _ = (user, story, emoji);
        Err(Error::unsupported(v::STORIES))
    }

    async fn posts(&self, user: &str, from: Option<&str>) -> Result<PostPage> {
        let _ = (user, from);
        Err(Error::unsupported(v::POSTS))
    }

    /// Whether messages may go through the carrier
    /// ([`Features::carrier_texts`]).
    async fn carrier_texts(&self) -> Result<bool> {
        Err(Error::unsupported(v::CARRIER_TEXTS))
    }

    async fn set_carrier_texts(&self, on: bool) -> Result<()> {
        let _ = on;
        Err(Error::unsupported(v::CARRIER_TEXTS))
    }

    /// A button of the message was pressed ([`Features::buttons`]).
    async fn press(&self, message: &Message, button: &str) -> Result<ButtonAnswer> {
        let _ = (message, button);
        Err(Error::unsupported(v::BOTS))
    }

    /// The phone's contacts ([`crm_chat_network::PhoneBook`]).
    async fn phone_book(&self) -> Result<Vec<ContactMatch>> {
        Err(Error::unsupported(v::PHONE_BOOK))
    }

    /// The SIM cards the chat could go by; none or one: nothing to choose
    /// ([`Features::sim_cards`]).
    async fn sim_cards(&self, chat: &str) -> Result<Vec<SimCard>> {
        let _ = chat;
        Err(Error::unsupported(v::SIM_CARDS))
    }

    async fn set_sim_card(&self, chat: &str, sim: &str) -> Result<()> {
        let _ = (chat, sim);
        Err(Error::unsupported(v::SIM_CARDS))
    }

    /// Fetches messages older than `before` (the newest when `None`) into
    /// the hub. Answers whether there may be older ones still.
    async fn history(&self, chat: &str, before: Option<&Message>) -> Result<bool> {
        let _ = (chat, before);
        Ok(false)
    }

    /// Fetches the file a [`Hub::file`] was given `source` for.
    async fn download(&self, source: &serde_json::Value) -> Result<Vec<u8>>;

    /// The same, telling how far it is where the client can.
    async fn download_told(&self, source: &serde_json::Value, far: Far) -> Result<Vec<u8>> {
        let _ = far;
        self.download(source).await
    }

    /// Ends the login at the network, as far as this client may.
    async fn logout(&self) -> Result<()>;

    /// The app ends: write what is still held.
    async fn close(&self) {}
}
