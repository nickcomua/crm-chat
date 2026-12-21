//! Google Chat's messages, as far as this app uses them. The names are ours;
//! the field numbers were learned from maugclib, the protocol library of the
//! mautrix-googlechat bridge (docs/plans/new-networks.md).
//!
//! Each works in protobuf (the API) and in Google's JSON form (the event
//! channel, [`crate::pblite`]). Times are Unix microseconds.

use serde_json::Value;

use crate::pblite::{put, read_field, Item, Pblite};

/// Builds one message, field by field.
macro_rules! message {
    ([$($doc:tt)*] $name:ident [$($made:tt)*] [$($f:ident $tag:tt)*]) => {
        $($doc)*
        #[derive(Clone, PartialEq, ::prost::Message)]
        pub struct $name { $($made)* }

        impl Pblite for $name {
            #[allow(unused_variables)]
            fn read(&mut self, value: &Value) {
                $(read_field(value, $tag, &mut self.$f);)*
            }

            #[allow(unused_mut)]
            fn write(&self) -> Value {
                let mut list = Vec::new();
                $(put(&mut list, $tag, &self.$f);)*
                Value::Array(list)
            }
        }

        impl Item for $name {}
    };
    ($doc:tt $name:ident [$($made:tt)*] [$($read:tt)*] $f:ident text () $tag:tt; $($rest:tt)*) => {
        message!($doc $name [$($made)* #[prost(string, tag = $tag)] pub $f: String,]
            [$($read)* $f $tag] $($rest)*);
    };
    ($doc:tt $name:ident [$($made:tt)*] [$($read:tt)*] $f:ident int () $tag:tt; $($rest:tt)*) => {
        message!($doc $name [$($made)* #[prost(int64, tag = $tag)] pub $f: i64,]
            [$($read)* $f $tag] $($rest)*);
    };
    ($doc:tt $name:ident [$($made:tt)*] [$($read:tt)*] $f:ident place () $tag:tt; $($rest:tt)*) => {
        message!($doc $name [$($made)* #[prost(int64, optional, tag = $tag)] pub $f: Option<i64>,]
            [$($read)* $f $tag] $($rest)*);
    };
    ($doc:tt $name:ident [$($made:tt)*] [$($read:tt)*] $f:ident flag () $tag:tt; $($rest:tt)*) => {
        message!($doc $name [$($made)* #[prost(bool, tag = $tag)] pub $f: bool,]
            [$($read)* $f $tag] $($rest)*);
    };
    ($doc:tt $name:ident [$($made:tt)*] [$($read:tt)*] $f:ident numbers () $tag:tt; $($rest:tt)*) => {
        message!($doc $name [$($made)* #[prost(int64, repeated, tag = $tag)] pub $f: Vec<i64>,]
            [$($read)* $f $tag] $($rest)*);
    };
    ($doc:tt $name:ident [$($made:tt)*] [$($read:tt)*] $f:ident raw () $tag:tt; $($rest:tt)*) => {
        message!($doc $name [$($made)* #[prost(bytes = "vec", optional, tag = $tag)] pub $f: Option<Vec<u8>>,]
            [$($read)* $f $tag] $($rest)*);
    };
    ($doc:tt $name:ident [$($made:tt)*] [$($read:tt)*] $f:ident one ($of:ident) $tag:tt; $($rest:tt)*) => {
        message!($doc $name [$($made)* #[prost(message, optional, tag = $tag)] pub $f: Option<$of>,]
            [$($read)* $f $tag] $($rest)*);
    };
    ($doc:tt $name:ident [$($made:tt)*] [$($read:tt)*] $f:ident many ($of:ident) $tag:tt; $($rest:tt)*) => {
        message!($doc $name [$($made)* #[prost(message, repeated, tag = $tag)] pub $f: Vec<$of>,]
            [$($read)* $f $tag] $($rest)*);
    };
}

/// `name: kind(Message) = number`. Kinds: `text`, `int` (any number or
/// enumeration), `place` (a number whose 0 counts), `flag`, `numbers`,
/// `raw` (a message kept as it came), `one(M)` and `many(M)`.
macro_rules! messages {
    ($($(#[$doc:meta])* $name:ident {
        $($f:ident: $kind:ident $(($of:ident))? = $tag:tt),* $(,)?
    })*) => {
        $(message!([$(#[$doc])*] $name [] [] $($f $kind ($($of)?) $tag;)*);)*
    };
}

messages! {
    // Who and where.
    UserId { id: text = 1, kind: int = 2 }
    User { id: one(UserId) = 1, name: text = 2, avatar: text = 3, email: text = 4 }
    /// A space's or a direct chat's own id.
    Key { id: text = 1 }
    GroupId { space: one(Key) = 1, dm: one(Key) = 3 }
    TopicId { id: text = 2, group: one(GroupId) = 3 }
    Parent { topic: one(TopicId) = 4 }
    MessageId { parent: one(Parent) = 1, id: text = 2 }

    // Every request.
    Header { client: int = 2, version: int = 3, features: one(HeaderFeatures) = 5 }
    HeaderFeatures { spam_invites: int = 5 }

    // Messages.
    Message {
        id: one(MessageId) = 1,
        creator: one(User) = 2,
        at: int = 3,
        deleted: int = 8,
        text: text = 10,
        annotations: many(Annotation) = 11,
        local: text = 14,
        edited: int = 17,
        reactions: many(Reaction) = 21,
        kind: int = 28,
        quoted: one(Quoted) = 37,
    }
    /// The message a reply quotes.
    Quoted { id: one(MessageId) = 1, sender: one(UserId) = 4, text: text = 6 }
    Emoji { unicode: text = 1 }
    Reaction { emoji: one(Emoji) = 1, count: int = 2, mine: flag = 3 }
    /// A mark on a run of the text, or something attached.
    Annotation {
        kind: int = 1,
        start: place = 2,
        length: place = 3,
        drive: one(Drive) = 4,
        mention: one(Mention) = 5,
        link: one(LinkCard) = 7,
        format: one(Format) = 8,
        upload: one(Upload) = 10,
        show: int = 20,
    }
    Drive { id: text = 1, title: text = 2 }
    Mention { who: one(UserId) = 1, kind: int = 2, name: text = 4 }
    LinkCard { title: text = 1, link: one(Link) = 7 }
    Link { url: text = 3 }
    Format { kind: int = 1 }
    /// A file. What this app does not read of it is handed back as it came.
    Upload {
        token: text = 1,
        backend: raw = 2,
        name: text = 3,
        mime: text = 4,
        size: raw = 5,
        video: raw = 7,
        scan: raw = 8,
    }
    /// Assumed: only used when it reads as two numbers.
    Size { width: int = 1, height: int = 2 }
    Topic { id: one(TopicId) = 1, sorted: int = 2, messages: many(Message) = 7, reading: one(TopicReading) = 11 }
    /// Set for a topic that is a thread.
    TopicReading { thread_since: int = 2 }

    // The chat list.
    World { header: one(Header) = 1, sections: many(Section) = 2, options: numbers = 4, own: flag = 5 }
    Section { size: int = 1 }
    Worlds { items: many(WorldItem) = 4 }
    WorldItem {
        group: one(GroupId) = 1,
        revision: one(Revision) = 2,
        sorted: int = 3,
        reading: one(Reading) = 4,
        name: text = 5,
        dm: one(DmMembers) = 6,
        latest: one(Message) = 13,
        avatar: text = 16,
        shape: int = 19,
        names: one(NameUsers) = 20,
    }
    Revision { at: int = 1 }
    DmMembers { members: many(UserId) = 1 }
    NameUsers { users: many(UserId) = 1, name: text = 3 }
    Reading {
        read: int = 2,
        unread: int = 4,
        starred: flag = 5,
        hidden: int = 9,
        notify: one(Notify) = 12,
        blocked: flag = 15,
        membership: int = 16,
    }
    Notify { state: int = 1, room: int = 2 }

    // Requests and answers.
    MemberId { user: one(UserId) = 1 }
    GetMembers { ids: many(MemberId) = 1, header: one(Header) = 100 }
    Members { members: many(Member) = 1 }
    Member { user: one(User) = 1 }
    GetStatus { header: one(Header) = 100 }
    StatusAnswer { status: one(Status) = 1 }
    Status { user: one(UserId) = 1 }
    ListTopics { count: int = 2, group: one(GroupId) = 8, header: one(Header) = 100 }
    Topics { topics: many(Topic) = 1, first: flag = 4, receipts: one(Receipts) = 6 }
    ListMessages { parent: one(Parent) = 1, count: int = 2, header: one(Header) = 100 }
    Messages { messages: many(Message) = 1 }
    CreateTopic {
        text: text = 2,
        annotations: many(Annotation) = 3,
        local: text = 4,
        group: one(GroupId) = 5,
        history: flag = 8,
        info: one(MessageInfo) = 9,
        header: one(Header) = 100,
    }
    CreatedTopic { topic: one(Topic) = 1 }
    CreateMessage {
        parent: one(Parent) = 1,
        text: text = 2,
        annotations: many(Annotation) = 3,
        local: text = 4,
        info: one(MessageInfo) = 7,
        header: one(Header) = 100,
    }
    CreatedMessage { message: one(Message) = 1 }
    MessageInfo { formatted: flag = 1, reply: one(ReplyTarget) = 3 }
    ReplyTarget { id: one(MessageId) = 1, at: int = 2 }
    EditMessage {
        id: one(MessageId) = 1,
        text: text = 2,
        annotations: many(Annotation) = 3,
        info: one(MessageInfo) = 5,
        header: one(Header) = 100,
    }
    DeleteMessage { id: one(MessageId) = 1, header: one(Header) = 100 }
    React { id: one(MessageId) = 1, emoji: one(Emoji) = 2, kind: int = 3, header: one(Header) = 100 }
    MarkRead { group: one(GroupId) = 1, read: int = 2, header: one(Header) = 100 }
    SetTyping { state: int = 1, place: one(Place) = 2, header: one(Header) = 100 }
    /// An answer nothing is read of.
    Done {}

    // The event channel.
    Say { ping: one(Ping) = 2 }
    Ping { state: int = 1, focus: int = 3, interactive: int = 5, notifications: flag = 6 }
    Heard { event: one(Event) = 1 }
    Event {
        group: one(GroupId) = 1,
        body: one(Body) = 4,
        more: many(Body) = 8,
    }
    Body {
        viewed: one(Viewed) = 3,
        posted: one(Posted) = 6,
        membership: one(MembershipChanged) = 14,
        deleted: one(Deleted) = 18,
        reacted: one(Reacted) = 22,
        typing: one(Typing) = 26,
        receipts: one(ReceiptsChanged) = 33,
        kind: int = 12,
    }
    Viewed { group: one(GroupId) = 1, at: int = 2 }
    Posted { message: one(Message) = 1 }
    MembershipChanged { now: one(Membership) = 1 }
    Membership { id: one(MembershipId) = 1, state: int = 3 }
    MembershipId { member: one(MemberId) = 1, group: one(GroupId) = 3 }
    Deleted { id: one(MessageId) = 1 }
    Reacted { id: one(MessageId) = 1, emoji: one(Emoji) = 2, who: one(UserId) = 3, kind: int = 5 }
    Typing { state: int = 1, who: one(UserId) = 2, place: one(Place) = 3 }
    Place { group: one(GroupId) = 1, topic: one(TopicId) = 2 }
    ReceiptsChanged { group: one(GroupId) = 1, receipts: one(Receipts) = 2 }
    Receipts { list: many(Receipt) = 2 }
    Receipt { at: int = 2, who: one(User) = 3 }
}

/// `Reading::membership` of a chat this account is in.
pub const JOINED: i64 = 2;
/// `React::kind` and `Reacted::kind`.
pub const ADD: i64 = 1;
pub const REMOVE: i64 = 2;
/// `SetTyping::state` and `Typing::state`.
pub const TYPING: i64 = 1;
pub const STOPPED: i64 = 2;
/// `Annotation::kind` of a file.
pub const UPLOAD: i64 = 13;
/// `Message::kind` of a line such as "Ann joined".
pub const NOTICE: i64 = 2;

impl Header {
    /// What the web client says of itself.
    pub fn web() -> Option<Self> {
        Some(Self {
            client: 3,
            version: 2_440_378_181_258,
            features: Some(HeaderFeatures { spam_invites: 2 }),
        })
    }
}

impl UserId {
    pub fn person(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            kind: 0,
        }
    }
}

impl GroupId {
    /// The id chats go by here: which kind of group, then Google's id.
    pub fn name(&self) -> Option<String> {
        match (&self.dm, &self.space) {
            (Some(dm), _) if !dm.id.is_empty() => Some(format!("dm-{}", dm.id)),
            (_, Some(space)) if !space.id.is_empty() => Some(format!("space-{}", space.id)),
            _ => None,
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        let (kind, id) = name.split_once('-')?;
        let key = Some(Key { id: id.to_owned() });
        match kind {
            "dm" => Some(Self {
                dm: key,
                space: None,
            }),
            "space" => Some(Self {
                space: key,
                dm: None,
            }),
            _ => None,
        }
    }

    /// Google's id alone.
    pub fn bare(&self) -> &str {
        let key = self.dm.as_ref().or(self.space.as_ref());
        key.map_or("", |key| key.id.as_str())
    }
}

impl MessageId {
    pub fn new(group: &GroupId, topic: &str, id: &str) -> Self {
        Self {
            parent: Some(Parent::of(group, topic)),
            id: id.to_owned(),
        }
    }

    pub fn topic(&self) -> Option<&TopicId> {
        self.parent.as_ref()?.topic.as_ref()
    }
}

impl Parent {
    pub fn of(group: &GroupId, topic: &str) -> Self {
        Self {
            topic: Some(TopicId {
                id: topic.to_owned(),
                group: Some(group.clone()),
            }),
        }
    }
}
