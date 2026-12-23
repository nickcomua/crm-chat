//! What a network's crate supplies: how to log in, and a connected client.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crm_chat_core::{
    Activity, BioRule, ButtonAnswer, ChatProfile, Contact, ContactMatch, MediaKind, MemberPage,
    Named, Network, Person, PersonAction, PhotoPage, PostPage, ReadBy, Role, SimCard, Story,
    StoryAuthor,
};
pub use crm_chat_network::async_trait;
use crm_chat_network::paste::Wanted;
use crm_chat_network::{
    vocabulary as v, Error, LoginKind, LoginMethod, LoginPage, Result, WindowLogin,
};
use serde::{Deserialize, Serialize};
use tokio::sync::watch;

use crate::hub::Hub;
use crate::model::Message;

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
    pub edit: bool,
    pub delete: Option<DeleteScope>,
    pub typing: bool,
    pub mute: bool,
    pub archive: bool,
    pub read_receipts: bool,
    pub delivery_receipts: bool,
    /// Any emoji is a reaction, not only the ones offered.
    pub any_reaction: bool,
    /// Chats can be pinned to the top of the list.
    pub pin: bool,
    /// A chat can be marked unread.
    pub mark_unread: bool,
    /// A whole chat can be deleted ([`Chat::delete_both`](crate::model::Chat)
    /// says where for both sides).
    pub delete_chat: bool,
    /// Strangers' chats wait to be accepted ([`Chat::request`](crate::model::Chat)).
    pub requests: bool,
    /// Groups can be made and left.
    pub groups: bool,
    /// People can be found, befriended and written to.
    pub people: bool,
    /// The network finds the person's contacts by number or address.
    pub match_contacts: bool,
    /// Profile photos can be seen large.
    pub photos: bool,
    /// The account's own photos, and a group's, can be set and deleted.
    pub own_photos: bool,
    /// The account's own bio can be changed, to one this rule takes.
    pub own_bio: Option<BioRule>,
    /// The network says who is in a group.
    pub group_members: bool,
    /// A group's name and people can be changed from here, where
    /// [`Client::group_role`] says so.
    pub group_changes: bool,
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
    /// The network has a contact list, and shows a vCard as a contact.
    pub contacts: bool,
    /// Messages may have buttons the network is told of.
    pub buttons: bool,
    /// The network lists whom the account blocked; [`Client::relate`] lets
    /// them go.
    pub blocked_list: bool,
    /// Chats can be reported as spam, and are held apart then.
    pub report_spam: bool,
}

impl Features {
    /// Text both ways, and nothing else: what a network starts from.
    pub const NONE: Self = Self {
        login: &[],
        sendable: &[],
        upload_limit: None,
        edit: false,
        delete: None,
        typing: false,
        mute: false,
        archive: false,
        read_receipts: false,
        delivery_receipts: false,
        any_reaction: false,
        pin: false,
        mark_unread: false,
        delete_chat: false,
        requests: false,
        groups: false,
        people: false,
        match_contacts: false,
        photos: false,
        own_photos: false,
        own_bio: None,
        group_members: false,
        group_changes: false,
        readers: false,
        stories: false,
        posts: false,
        carrier_texts: false,
        sim_cards: false,
        phone_book: false,
        top_people: false,
        contacts: false,
        buttons: false,
        blocked_list: false,
        report_spam: false,
    };
}

/// Who logged in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    /// The account's name in the page.
    pub title: String,
    /// The network's id of this person: their own messages and reactions.
    pub me: String,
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
}

impl LoginDesk {
    /// The account's directory. The login leaves its session here before it
    /// answers.
    pub fn dir(&self) -> &Path {
        &self.dir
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
    pub reply: Option<Message>,
    pub file: Option<OutFile>,
}

/// What the network said to a sent message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sent {
    pub id: String,
    pub at: i64,
    /// The network has only taken it in; [`Hub::message`] with
    /// `replaces: Some(id)`, or [`Hub::failed`], ends it.
    pub pending: bool,
    pub extra: serde_json::Value,
}

/// How a connection ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End {
    /// It broke: tried again, later each time.
    Lost(String),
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

    async fn react(&self, message: &Message, emoji: &str, add: bool) -> Result<()>;

    async fn edit(&self, message: &Message, text: &str) -> Result<()> {
        let _ = (message, text);
        Err(Error::new("Messages cannot be edited here"))
    }

    /// Deletes `messages`; for everyone when `everyone` (own ones only).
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

    /// What this account may do in a group ([`Features::group_changes`]).
    async fn group_role(&self, chat: &str) -> Result<Role> {
        let _ = chat;
        Err(Error::unsupported(v::MEMBERS))
    }

    async fn rename_group(&self, chat: &str, title: &str) -> Result<()> {
        let _ = (chat, title);
        Err(Error::unsupported(v::EDIT_CHAT))
    }

    async fn add_to_group(&self, chat: &str, user: &str) -> Result<()> {
        let _ = (chat, user);
        Err(Error::unsupported(v::MODERATION))
    }

    async fn remove_from_group(&self, chat: &str, user: &str) -> Result<()> {
        let _ = (chat, user);
        Err(Error::unsupported(v::MODERATION))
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

    /// Whom the account writes to most ([`Features::top_people`]).
    async fn top_people(&self) -> Result<Vec<Person>> {
        Err(Error::unsupported(v::TOP_PEOPLE))
    }

    /// The network's contact list, by name ([`Features::contacts`]).
    async fn contact_list(&self) -> Result<Vec<Contact>> {
        Err(Error::unsupported(v::CONTACTS))
    }

    /// The chat with a contact, by its `user` or its number; nothing is
    /// sent to them. `None` when they are not on the network.
    async fn contact_chat(&self, contact: &Contact) -> Result<Option<String>> {
        let _ = contact;
        Err(Error::unsupported(v::CONTACTS))
    }

    /// Whom the account blocked ([`Features::blocked_list`]).
    async fn blocked(&self) -> Result<Vec<Named>> {
        Err(Error::unsupported(v::BLOCKED_LIST))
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

    /// Ends the login at the network, as far as this client may.
    async fn logout(&self) -> Result<()>;

    /// The app ends: write what is still held.
    async fn close(&self) {}
}
