//! The messages Google Messages exchanges, as far as this client reads or
//! writes them: our own names, with the field numbers seen on the wire
//! (`docs/plans/new-networks.md` lists the sources). Unknown fields are
//! skipped.

use prost::Message;

// Pairing, spoken with Google's relay.

#[derive(Clone, PartialEq, Message)]
pub struct Version {
    #[prost(int32, tag = "3")]
    pub year: i32,
    #[prost(int32, tag = "4")]
    pub month: i32,
    #[prost(int32, tag = "5")]
    pub day: i32,
    #[prost(int32, tag = "7")]
    pub major: i32,
    #[prost(int32, tag = "9")]
    pub minor: i32,
}

#[derive(Clone, PartialEq, Message)]
pub struct Auth {
    #[prost(string, tag = "1")]
    pub request: String,
    #[prost(string, tag = "3")]
    pub network: String,
    #[prost(bytes = "vec", tag = "6")]
    pub token: Vec<u8>,
    #[prost(message, optional, tag = "7")]
    pub version: Option<Version>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Browser {
    #[prost(string, tag = "1")]
    pub user_agent: String,
    /// 2: Chrome.
    #[prost(int32, tag = "2")]
    pub browser: i32,
    #[prost(string, tag = "3")]
    pub system: String,
    /// In Google's app for tablets, which is the same page.
    #[prost(bool, tag = "5")]
    pub tablet: bool,
    /// 1: a web page, 2: a tablet. A phone keeps one web page connected at a
    /// time, and two tablets beside it.
    #[prost(int32, tag = "6")]
    pub device: i32,
}

#[derive(Clone, PartialEq, Message)]
pub struct Device {
    #[prost(int64, tag = "1")]
    pub user: i64,
    #[prost(string, tag = "2")]
    pub source: String,
    #[prost(string, tag = "3")]
    pub network: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct Empty {}

/// `messages.google.com/web/config`, for the web client's current version.
#[derive(Clone, PartialEq, Message)]
pub struct Config {
    #[prost(string, tag = "1")]
    pub client: String,
}

// Pairing through a Google account, spoken with the phone (`google`).

/// The pairing's key for renewals, as the relay takes it.
#[derive(Clone, PartialEq, Message)]
pub struct RenewalKey {
    #[prost(bytes = "vec", tag = "3")]
    pub key: Vec<u8>,
}

/// What the relay notes of device pairing on a phone.
#[derive(Clone, PartialEq, Eq, Message)]
pub struct PairingState {
    #[prost(bool, tag = "1")]
    pub on: bool,
    /// When it was turned on; the phone turned on last is the one to ask.
    #[prost(uint64, tag = "2")]
    pub since: u64,
}

#[derive(Clone, PartialEq, Message)]
pub struct PairAsk {
    #[prost(string, tag = "1")]
    pub attempt: String,
    #[prost(message, optional, tag = "2")]
    pub browser: Option<Browser>,
    /// Milliseconds.
    #[prost(int64, tag = "3")]
    pub begun: i64,
    /// A message of the handshake (`ukey2`).
    #[prost(bytes = "vec", tag = "4")]
    pub handshake: Vec<u8>,
    #[prost(int32, tag = "5")]
    pub emoji_revision: i32,
    #[prost(int32, tag = "6")]
    pub keys_revision: i32,
    /// With the last message only (`google::STATEMENT`).
    #[prost(string, tag = "8")]
    pub statement: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct PairAnswer {
    #[prost(int32, tag = "1")]
    pub failed: i32,
    #[prost(int32, tag = "2")]
    pub why: i32,
    #[prost(string, tag = "4")]
    pub attempt: String,
    #[prost(bytes = "vec", tag = "5")]
    pub handshake: Vec<u8>,
    #[prost(int32, tag = "6")]
    pub emoji_revision: i32,
    #[prost(int32, tag = "7")]
    pub keys_revision: i32,
    /// AES-256-GCM under the pairing's first key, the nonce first:
    /// [`PairDone`].
    #[prost(bytes = "vec", tag = "8")]
    pub sealed: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct PairDone {
    /// Which phone it is, the same each time.
    #[prost(string, tag = "3")]
    pub phone: String,
}

/// Ends an attempt, or the pairing it became.
#[derive(Clone, PartialEq, Message)]
pub struct Attempt {
    #[prost(string, tag = "1")]
    pub attempt: String,
}

/// What the phone says unsealed among its updates.
#[derive(Clone, PartialEq, Message)]
pub struct Notice {
    /// The person removed this computer on the phone.
    #[prost(message, optional, tag = "14")]
    pub unpaired: Option<Empty>,
}

// Files.

#[derive(Clone, PartialEq, Message)]
pub struct StartUpload {
    /// 1, always.
    #[prost(int64, tag = "1")]
    pub kind: i64,
    #[prost(message, optional, tag = "2")]
    pub auth: Option<Auth>,
    #[prost(message, optional, tag = "3")]
    pub phone: Option<Device>,
}

#[derive(Clone, PartialEq, Message)]
pub struct UploadedFile {
    #[prost(string, tag = "1")]
    pub id: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct Uploaded {
    #[prost(message, optional, tag = "1")]
    pub file: Option<UploadedFile>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WantedFile {
    #[prost(string, tag = "1")]
    pub id: String,
    #[prost(bool, tag = "2")]
    pub encrypted: bool,
}

#[derive(Clone, PartialEq, Message)]
pub struct Download {
    #[prost(message, optional, tag = "1")]
    pub file: Option<WantedFile>,
    #[prost(message, optional, tag = "2")]
    pub auth: Option<Auth>,
}

// Requests to the phone and its answers.

/// What a request asks of the phone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum Action {
    ListConversations = 1,
    ListMessages = 2,
    SendMessage = 3,
    ListContacts = 6,
    /// The conversation with these numbers, begun when there is none.
    Converse = 9,
    MarkRead = 10,
    Typing = 12,
    UpdateConversation = 15,
    /// Makes this browser the one that gets updates; they come under it.
    Updates = 16,
    LeaveGroup = 19,
    AddPerson = 20,
    Ping = 22,
    DeleteMessage = 23,
    /// Sends a message that failed again.
    Resend = 25,
    /// Whether a number has RCS.
    AskRcs = 26,
    /// Fetches an MMS that waits at the carrier.
    FetchMessage = 27,
    ListTopContacts = 28,
    /// Pictures of contacts, by the contact's id.
    ContactFaces = 29,
    FullSizeImage = 36,
    /// Pictures of people in conversations, by the person's id there.
    Faces = 37,
    React = 38,
    GetConversation = 43,
    PairFirst = 44,
    PairLast = 45,
    Unpair = 46,
    CancelPairing = 47,
    FindConversations = 49,
    ListBlocked = 53,
    RemovePerson = 54,
}

#[derive(Clone, PartialEq, Message)]
pub struct Request {
    #[prost(string, tag = "1")]
    pub id: String,
    #[prost(int32, tag = "2")]
    pub action: i32,
    /// Only while there are no keys yet: the messages of a pairing.
    #[prost(bytes = "vec", tag = "3")]
    pub plain: Vec<u8>,
    #[prost(bytes = "vec", tag = "5")]
    pub sealed: Vec<u8>,
    #[prost(string, tag = "6")]
    pub session: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct Response {
    /// The request it answers; an update names the session's.
    #[prost(string, tag = "1")]
    pub request: String,
    #[prost(int32, tag = "4")]
    pub action: i32,
    #[prost(bytes = "vec", tag = "5")]
    pub plain: Vec<u8>,
    #[prost(bytes = "vec", tag = "8")]
    pub sealed: Vec<u8>,
    /// Sealed too: which Google account the phone has now.
    #[prost(bytes = "vec", tag = "11")]
    pub account: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Ping {
    #[prost(bool, tag = "2")]
    pub active: bool,
}

#[derive(Clone, PartialEq, Message)]
pub struct Success1 {
    #[prost(bool, tag = "1")]
    pub success: bool,
}

#[derive(Clone, PartialEq, Message)]
pub struct Success2 {
    #[prost(bool, tag = "2")]
    pub success: bool,
}

#[derive(Clone, PartialEq, Message)]
pub struct Cursor {
    #[prost(string, tag = "1")]
    pub id: String,
    /// Milliseconds.
    #[prost(int64, tag = "2")]
    pub at: i64,
}

#[derive(Clone, PartialEq, Message)]
pub struct ListConversations {
    #[prost(int64, tag = "2")]
    pub count: i64,
    /// 1 the inbox, 2 the archive.
    #[prost(int32, tag = "4")]
    pub folder: i32,
    #[prost(message, optional, tag = "5")]
    pub cursor: Option<Cursor>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Conversations {
    #[prost(message, repeated, tag = "2")]
    pub conversations: Vec<Conversation>,
    #[prost(message, optional, tag = "5")]
    pub cursor: Option<Cursor>,
}

#[derive(Clone, PartialEq, Message)]
pub struct GetConversation {
    #[prost(string, tag = "1")]
    pub conversation: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct GotConversation {
    #[prost(message, optional, tag = "1")]
    pub conversation: Option<Conversation>,
}

#[derive(Clone, PartialEq, Message)]
pub struct ListMessages {
    #[prost(string, tag = "2")]
    pub conversation: String,
    #[prost(int64, tag = "3")]
    pub count: i64,
    #[prost(message, optional, tag = "5")]
    pub cursor: Option<Cursor>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Messages {
    #[prost(message, repeated, tag = "2")]
    pub messages: Vec<Text>,
}

#[derive(Clone, PartialEq, Message)]
pub struct MarkRead {
    #[prost(string, tag = "2")]
    pub conversation: String,
    #[prost(string, tag = "3")]
    pub message: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct TypingIn {
    #[prost(string, tag = "1")]
    pub conversation: String,
    #[prost(bool, tag = "3")]
    pub typing: bool,
}

#[derive(Clone, PartialEq, Message)]
pub struct Typing {
    #[prost(message, optional, tag = "2")]
    pub typing: Option<TypingIn>,
    #[prost(message, optional, tag = "3")]
    pub sim: Option<Sim>,
}

#[derive(Clone, PartialEq, Message)]
pub struct UpdateConversation {
    /// 1 delete, 2 unblock, 3 take from the archive, 4 archive, 5 mute,
    /// 6 unmute, 7 block, 8 block and report, 9 report, 14 mark unread,
    /// 17 rename.
    #[prost(int32, tag = "2")]
    pub action: i32,
    #[prost(string, tag = "3")]
    pub conversation: String,
    #[prost(message, optional, tag = "5")]
    pub block: Option<Block>,
    /// Which one again, with every action.
    #[prost(message, optional, tag = "6")]
    pub about: Option<About>,
    #[prost(message, optional, tag = "7")]
    pub name: Option<NewName>,
}

#[derive(Clone, PartialEq, Message)]
pub struct NewName {
    #[prost(string, tag = "1")]
    pub name: String,
}

/// Goes with a block or a report: where in the app it was pressed, 1 being
/// the conversation's own menu.
#[derive(Clone, PartialEq, Message)]
pub struct Block {
    #[prost(int32, tag = "2")]
    pub place: i32,
}

#[derive(Clone, PartialEq, Message)]
pub struct ListTopContacts {
    #[prost(int32, tag = "1")]
    pub count: i32,
}

#[derive(Clone, PartialEq, Message)]
pub struct TopContacts {
    #[prost(message, repeated, tag = "1")]
    pub contacts: Vec<Contact>,
}

/// Asks whom the phone blocked; a count of 0 is not sent and means all.
#[derive(Clone, PartialEq, Message)]
pub struct ListBlocked {
    #[prost(int32, tag = "2")]
    pub count: i32,
}

#[derive(Clone, PartialEq, Message)]
pub struct Blocked {
    #[prost(message, repeated, tag = "2")]
    pub contacts: Vec<Contact>,
}

#[derive(Clone, PartialEq, Message)]
pub struct About {
    #[prost(string, tag = "1")]
    pub conversation: String,
    /// Whom it is with, where it is with one person.
    #[prost(string, optional, tag = "3")]
    pub number: Option<String>,
}

// Contacts, and conversations begun.

#[derive(Clone, PartialEq, Message)]
pub struct Number {
    /// 2 for every number sent.
    #[prost(int32, tag = "1")]
    pub kind: i32,
    #[prost(string, tag = "2")]
    pub number: String,
    #[prost(string, tag = "3")]
    pub again: String,
    /// As the phone shows it.
    #[prost(string, optional, tag = "4")]
    pub shown: Option<String>,
}

/// A contact of the phone's: one for each of their numbers.
#[derive(Clone, PartialEq, Message)]
pub struct Contact {
    /// The id the person has in conversations.
    #[prost(string, tag = "1")]
    pub person: String,
    #[prost(string, tag = "2")]
    pub name: String,
    #[prost(message, optional, tag = "3")]
    pub number: Option<Number>,
    #[prost(string, tag = "8")]
    pub other_name: String,
    #[prost(string, tag = "11")]
    pub id: String,
}

/// The last three are what Messages for web sends: 1, 350 and 50.
#[derive(Clone, PartialEq, Message)]
pub struct ListContacts {
    #[prost(string, tag = "3")]
    pub page: String,
    #[prost(int32, tag = "5")]
    pub one: i32,
    #[prost(int32, tag = "6")]
    pub most: i32,
    #[prost(int32, tag = "7")]
    pub count: i32,
}

#[derive(Clone, PartialEq, Message)]
pub struct Contacts {
    #[prost(message, repeated, tag = "2")]
    pub contacts: Vec<Contact>,
    #[prost(string, tag = "3")]
    pub next: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct Converse {
    #[prost(message, repeated, tag = "2")]
    pub numbers: Vec<Number>,
    /// An RCS group's name.
    #[prost(string, optional, tag = "3")]
    pub name: Option<String>,
    /// Make an RCS group: only once the phone has answered 3.
    #[prost(bool, optional, tag = "4")]
    pub rcs_group: Option<bool>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Conversed {
    #[prost(message, optional, tag = "2")]
    pub conversation: Option<Conversation>,
    /// 1 done, 3 this would be an RCS group: to be asked for as one.
    #[prost(int32, tag = "3")]
    pub status: i32,
}

#[derive(Clone, PartialEq, Message)]
pub struct LeaveGroup {
    #[prost(string, tag = "2")]
    pub conversation: String,
    #[prost(message, optional, tag = "3")]
    pub sim: Option<Sim>,
}

#[derive(Clone, PartialEq, Message)]
pub struct AskRcs {
    #[prost(message, optional, tag = "1")]
    pub number: Option<Number>,
    #[prost(message, optional, tag = "2")]
    pub sim: Option<Sim>,
}

#[derive(Clone, PartialEq, Message)]
pub struct HasRcs {
    #[prost(bool, tag = "1")]
    pub rcs: bool,
    #[prost(bool, tag = "2")]
    pub encrypts: bool,
}

/// Its field 6, not sent here, lets the group lose its encryption by it.
#[derive(Clone, PartialEq, Message)]
pub struct AddPerson {
    #[prost(string, tag = "2")]
    pub conversation: String,
    #[prost(message, optional, tag = "4")]
    pub number: Option<Number>,
    #[prost(message, optional, tag = "5")]
    pub sim: Option<Sim>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Added {
    /// 1 done.
    #[prost(int32, tag = "2")]
    pub status: i32,
}

#[derive(Clone, PartialEq, Message)]
pub struct RemovePerson {
    #[prost(message, optional, tag = "1")]
    pub about: Option<About>,
    #[prost(message, optional, tag = "2")]
    pub person: Option<PersonId>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Removed {
    /// 1 done.
    #[prost(int32, tag = "1")]
    pub status: i32,
}

#[derive(Clone, PartialEq, Message)]
pub struct FindConversations {
    #[prost(int64, tag = "1")]
    pub count: i64,
    #[prost(string, tag = "2")]
    pub query: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct FoundConversations {
    #[prost(message, repeated, tag = "1")]
    pub conversations: Vec<Conversation>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WantedFaces {
    #[prost(string, repeated, tag = "1")]
    pub ids: Vec<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct FaceData {
    #[prost(bytes = "vec", tag = "3")]
    pub image: Vec<u8>,
    #[prost(message, optional, tag = "5")]
    pub size: Option<Size>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Face {
    /// As it was asked for.
    #[prost(string, tag = "1")]
    pub id: String,
    #[prost(message, optional, tag = "2")]
    pub data: Option<FaceData>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Faces {
    #[prost(message, repeated, tag = "1")]
    pub faces: Vec<Face>,
}

#[derive(Clone, PartialEq, Message)]
pub struct DeleteMessage {
    #[prost(string, tag = "2")]
    pub message: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct Resend {
    #[prost(string, tag = "2")]
    pub message: String,
    /// "Try again as RCS".
    #[prost(bool, tag = "3")]
    pub as_rcs: bool,
}

#[derive(Clone, PartialEq, Message)]
pub struct FetchMessage {
    #[prost(string, tag = "2")]
    pub message: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct FullSizeImage {
    #[prost(string, tag = "1")]
    pub message: String,
    #[prost(string, tag = "2")]
    pub part: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct FullSizeImageAnswer {
    #[prost(message, optional, tag = "1")]
    pub message: Option<Text>,
}

#[derive(Clone, PartialEq, Message)]
pub struct ReplyTo {
    #[prost(string, tag = "1")]
    pub message: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct Payload {
    #[prost(string, tag = "1")]
    pub temporary: String,
    #[prost(string, tag = "7")]
    pub conversation: String,
    #[prost(string, tag = "9")]
    pub sender: String,
    #[prost(message, repeated, tag = "10")]
    pub parts: Vec<Part>,
    #[prost(string, tag = "12")]
    pub temporary_again: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct SendMessage {
    #[prost(string, tag = "2")]
    pub conversation: String,
    #[prost(message, optional, tag = "3")]
    pub payload: Option<Payload>,
    #[prost(message, optional, tag = "4")]
    pub sim: Option<Sim>,
    #[prost(string, tag = "5")]
    pub temporary: String,
    /// By RCS or not at all. Seen to make the phone fail a message it has no
    /// RCS for; Google says nowhere what it does.
    #[prost(bool, tag = "6")]
    pub force_rcs: bool,
    #[prost(message, optional, tag = "8")]
    pub reply: Option<ReplyTo>,
}

#[derive(Clone, PartialEq, Message)]
pub struct SendAnswer {
    /// 1 taken, 2 not and never, 3 not now, 4 Messages is not the phone's texting app.
    #[prost(int32, tag = "3")]
    pub status: i32,
}

#[derive(Clone, PartialEq, Message)]
pub struct React {
    #[prost(string, tag = "1")]
    pub message: String,
    #[prost(message, optional, tag = "2")]
    pub emoji: Option<Emoji>,
    /// 1 add, 2 remove, 3 instead of the one there.
    #[prost(int32, tag = "3")]
    pub action: i32,
    #[prost(message, optional, tag = "4")]
    pub sim: Option<Sim>,
}

// What the phone keeps.

#[derive(Clone, PartialEq, Message)]
pub struct Sim {
    #[prost(int32, tag = "1")]
    pub kind: i32,
    #[prost(int32, tag = "2")]
    pub number: i32,
}

#[derive(Clone, PartialEq, Message)]
pub struct SimData {
    #[prost(message, optional, tag = "1")]
    pub sim: Option<Sim>,
    #[prost(string, tag = "3")]
    pub carrier: String,
    /// The phone's number for the card; -1 for a place without one.
    #[prost(int64, tag = "5")]
    pub subscription: i64,
    #[prost(string, tag = "6")]
    pub shown_number: String,
    #[prost(string, tag = "7")]
    pub number: String,
}

/// Whether RCS is on: a card's, and the whole phone's.
#[derive(Clone, PartialEq, Message)]
pub struct SimRcs {
    #[prost(bool, tag = "1")]
    pub enabled: bool,
}

/// A card, in the phone's settings; a conversation has only its data.
#[derive(Clone, PartialEq, Message)]
pub struct SimCard {
    #[prost(message, optional, tag = "3")]
    pub rcs: Option<SimRcs>,
    #[prost(message, optional, tag = "5")]
    pub data: Option<SimData>,
    /// The person this account is with it.
    #[prost(message, optional, tag = "7")]
    pub person: Option<OtherId>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Settings {
    #[prost(message, repeated, tag = "2")]
    pub sims: Vec<SimCard>,
    #[prost(message, optional, tag = "4")]
    pub rcs: Option<SimRcs>,
}

/// A number and what the phone takes it for.
#[derive(Clone, PartialEq, Message)]
pub struct PersonId {
    /// 1 a number, 2 an address, 3 a bot, 4 an unknown sender, 5 and 6 a
    /// short number, 13 and 14 a name in place of a number.
    #[prost(int32, tag = "1")]
    pub kind: i32,
    #[prost(string, tag = "2")]
    pub number: String,
    #[prost(string, tag = "3")]
    pub id: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct Person {
    #[prost(message, optional, tag = "1")]
    pub id: Option<PersonId>,
    #[prost(string, tag = "2")]
    pub first_name: String,
    #[prost(string, tag = "3")]
    pub full_name: String,
    #[prost(bool, tag = "6")]
    pub is_me: bool,
    #[prost(message, optional, tag = "7")]
    pub sim: Option<Sim>,
    /// Not so for a second entry of someone, which is no member.
    #[prost(bool, tag = "8")]
    pub visible: bool,
    /// Their contact on the phone.
    #[prost(string, tag = "10")]
    pub contact: String,
    #[prost(string, tag = "15")]
    pub shown_number: String,
}

/// A second place some answers put an id in.
#[derive(Clone, PartialEq, Message)]
pub struct OtherId {
    #[prost(string, tag = "1")]
    pub id: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct Conversation {
    #[prost(string, tag = "1")]
    pub id: String,
    #[prost(string, tag = "2")]
    pub name: String,
    /// Microseconds.
    #[prost(int64, tag = "5")]
    pub at: i64,
    #[prost(bool, tag = "6")]
    pub unread: bool,
    #[prost(bool, tag = "10")]
    pub group: bool,
    /// The person id this account writes under here.
    #[prost(string, tag = "11")]
    pub me: String,
    /// 1 inbox, 2 and 4 archived, 3 and 8 deleted, 5 spam, 6 blocked.
    #[prost(int32, tag = "12")]
    pub folder: i32,
    /// A group this account left, or for a moment a new one; one person's:
    /// a sender that takes no answers.
    #[prost(bool, tag = "13")]
    pub read_only: bool,
    #[prost(string, tag = "17")]
    pub latest: String,
    /// 0 as the kind says, 1 and 2 by SMS and MMS all the same.
    #[prost(int32, tag = "18")]
    pub send_mode: i32,
    #[prost(message, repeated, tag = "20")]
    pub people: Vec<Person>,
    /// 1 SMS and MMS, 2 RCS.
    #[prost(int32, tag = "22")]
    pub kind: i32,
    /// What is written here now goes end-to-end encrypted.
    #[prost(bool, tag = "24")]
    pub encrypted: bool,
    #[prost(bool, tag = "26")]
    pub pinned: bool,
    /// When it was marked unread, in microseconds.
    #[prost(int64, tag = "28")]
    pub marked: i64,
    #[prost(message, optional, tag = "31")]
    pub other_id: Option<OtherId>,
    #[prost(message, optional, tag = "32")]
    pub sim: Option<SimCard>,
    #[prost(message, optional, tag = "35")]
    pub other_latest: Option<OtherId>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Status {
    #[prost(int32, tag = "2")]
    pub status: i32,
    #[prost(string, tag = "4")]
    pub error: String,
    /// In words, such as who has read it in a group.
    #[prost(string, tag = "5")]
    pub words: String,
    /// It went, or came, end-to-end encrypted.
    #[prost(bool, tag = "6")]
    pub encrypted: bool,
}

/// The card of a link in the text.
#[derive(Clone, PartialEq, Message)]
pub struct Link {
    #[prost(string, tag = "1")]
    pub address: String,
    #[prost(string, tag = "3")]
    pub title: String,
    #[prost(string, tag = "4")]
    pub about: String,
    #[prost(string, tag = "6")]
    pub site: String,
}

/// A message whose words were changed: it comes as a new one that says
/// which it stands for.
#[derive(Clone, PartialEq, Message)]
pub struct Edited {
    #[prost(bool, tag = "1")]
    pub edited: bool,
    /// Which one it was at first; the newest version's id once
    /// `convert::complete` has seen it.
    #[prost(message, optional, tag = "3")]
    pub which: Option<OtherId>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Words {
    #[prost(string, tag = "1")]
    pub text: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct Size {
    #[prost(int64, tag = "1")]
    pub width: i64,
    #[prost(int64, tag = "2")]
    pub height: i64,
}

#[derive(Clone, PartialEq, Message)]
pub struct File {
    #[prost(int32, tag = "1")]
    pub format: i32,
    #[prost(string, tag = "2")]
    pub id: String,
    #[prost(string, tag = "4")]
    pub name: String,
    #[prost(int64, tag = "5")]
    pub length: i64,
    #[prost(message, optional, tag = "6")]
    pub size: Option<Size>,
    /// A small picture, whole.
    #[prost(bytes = "vec", tag = "7")]
    pub inline: Vec<u8>,
    #[prost(string, tag = "9")]
    pub thumb: String,
    #[prost(bytes = "vec", tag = "11")]
    pub key: Vec<u8>,
    #[prost(bytes = "vec", tag = "12")]
    pub thumb_key: Vec<u8>,
    #[prost(string, tag = "14")]
    pub mime: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct Place {
    #[prost(message, optional, tag = "2")]
    pub words: Option<Words>,
}

/// One part of a message; one of all but the first is set.
#[derive(Clone, PartialEq, Message)]
pub struct Part {
    #[prost(string, optional, tag = "1")]
    pub id: Option<String>,
    #[prost(message, optional, tag = "2")]
    pub words: Option<Words>,
    #[prost(message, optional, tag = "3")]
    pub file: Option<File>,
    #[prost(message, optional, tag = "5")]
    pub place: Option<Place>,
    #[prost(message, optional, tag = "6")]
    pub rich: Option<Rich>,
}

/// What businesses send ([`crate::rich`]).
#[derive(Clone, PartialEq, Message)]
pub struct Rich {
    #[prost(string, tag = "1")]
    pub json: String,
    /// 2 an answer taken, 3 answers offered, else a card.
    #[prost(int32, tag = "2")]
    pub kind: i32,
}

#[derive(Clone, PartialEq, Message)]
pub struct Emoji {
    #[prost(string, tag = "1")]
    pub emoji: String,
    #[prost(int32, tag = "2")]
    pub kind: i32,
}

#[derive(Clone, PartialEq, Message)]
pub struct Reacted {
    #[prost(message, optional, tag = "1")]
    pub emoji: Option<Emoji>,
    #[prost(string, repeated, tag = "2")]
    pub people: Vec<String>,
}

/// Whom a line such as "Ann added Bob" is about: ids of the conversation's
/// people.
#[derive(Clone, PartialEq, Message)]
pub struct Concerns {
    #[prost(string, repeated, tag = "1")]
    pub who: Vec<String>,
    #[prost(string, tag = "2")]
    pub by: String,
}

/// A message, SMS, MMS or RCS.
#[derive(Clone, PartialEq, Message)]
pub struct Text {
    #[prost(string, tag = "1")]
    pub id: String,
    #[prost(message, optional, tag = "4")]
    pub status: Option<Status>,
    /// Microseconds.
    #[prost(int64, tag = "5")]
    pub at: i64,
    #[prost(string, tag = "7")]
    pub conversation: String,
    #[prost(string, tag = "9")]
    pub sender: String,
    #[prost(message, repeated, tag = "10")]
    pub parts: Vec<Part>,
    /// 1 SMS, 2 and 3 MMS, 4 RCS.
    #[prost(int64, tag = "11")]
    pub kind: i64,
    #[prost(string, tag = "12")]
    pub temporary: String,
    #[prost(message, optional, tag = "13")]
    pub link: Option<Link>,
    #[prost(string, optional, tag = "14")]
    pub subject: Option<String>,
    #[prost(message, repeated, tag = "19")]
    pub reactions: Vec<Reacted>,
    #[prost(message, optional, tag = "21")]
    pub reply: Option<ReplyTo>,
    #[prost(message, optional, tag = "22")]
    pub about: Option<Concerns>,
    #[prost(message, optional, tag = "23")]
    pub other_conversation: Option<OtherId>,
    #[prost(message, optional, tag = "24")]
    pub other_id: Option<OtherId>,
    #[prost(message, optional, tag = "25")]
    pub person: Option<Person>,
    #[prost(message, optional, tag = "28")]
    pub edited: Option<Edited>,
}

// Updates.

#[derive(Clone, PartialEq, Message)]
pub struct ChangedConversations {
    #[prost(message, repeated, tag = "2")]
    pub conversations: Vec<Conversation>,
}

#[derive(Clone, PartialEq, Message)]
pub struct TypingPerson {
    #[prost(string, tag = "2")]
    pub number: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct SomeoneTypes {
    #[prost(string, tag = "1")]
    pub conversation: String,
    #[prost(message, optional, tag = "2")]
    pub person: Option<TypingPerson>,
    #[prost(int32, tag = "3")]
    pub typing: i32,
}

#[derive(Clone, PartialEq, Message)]
pub struct TypingUpdate {
    #[prost(message, optional, tag = "2")]
    pub typing: Option<SomeoneTypes>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Alert {
    #[prost(int32, tag = "2")]
    pub kind: i32,
}

#[derive(Clone, PartialEq, Message)]
pub struct Update {
    #[prost(message, optional, tag = "2")]
    pub conversations: Option<ChangedConversations>,
    #[prost(message, optional, tag = "3")]
    pub messages: Option<Messages>,
    #[prost(message, optional, tag = "4")]
    pub typing: Option<TypingUpdate>,
    #[prost(message, optional, tag = "5")]
    pub settings: Option<Settings>,
    #[prost(message, optional, tag = "6")]
    pub alert: Option<Alert>,
}
