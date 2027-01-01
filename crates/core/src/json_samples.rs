// Representative page-model values and their JSON, shared by the shape test.
// Written against crate-root names so the same code built these values in
// crates/telegram before the model moved here.

fn sample_message() -> crate::Message {
    crate::Message {
        id: "1048576".to_owned(),
        text: "Hi **there**".to_owned(),
        label: false,
        entities: vec![
            crate::Entity {
                offset: 0,
                length: 2,
                kind: crate::EntityKind::Bold,
            },
            crate::Entity {
                offset: 3,
                length: 5,
                kind: crate::EntityKind::TextUrl {
                    url: "https://example.org".to_owned(),
                },
            },
            crate::Entity {
                offset: 9,
                length: 2,
                kind: crate::EntityKind::CustomEmoji {
                    id: "5368324170671202286".to_owned(),
                },
            },
            crate::Entity {
                offset: 11,
                length: 1,
                kind: crate::EntityKind::MentionName {
                    user_id: "42".to_owned(),
                },
            },
        ],
        typed: None,
        big_emoji: Some(crate::BigEmoji {
            file_id: 7,
            mime: "application/x-tgsticker".to_owned(),
            width: 512,
            height: 512,
        }),
        outgoing: true,
        date: 1_700_000_000,
        media: Some(crate::Media {
            kind: crate::MediaKind::VideoNote,
            file_id: 11,
            thumb_file_id: Some(12),
            mini: Some("AAAA".to_owned()),
            width: 240,
            height: 240,
            duration: 9,
            name: "round.mp4".to_owned(),
            mime: "video/mp4".to_owned(),
            size: 123_456,
            caption: "a caption".to_owned(),
            secret: true,
            spoiler: false,
            destruct: Some(crate::Destruct { after: 0, left: 5 }),
            kept: true,
            waveform: vec![1, 2, 31],
            destroyed: false,
            set_id: Some("99".to_owned()),
            listened: true,
        }),
        sending: Some(crate::Sending::Failed {
            error: "FLOOD_WAIT".to_owned(),
            retry: true,
        }),
        sender: Some(crate::Sender {
            id: "user:42".to_owned(),
            name: "Ann".to_owned(),
        }),
        reply: Some(crate::Reply {
            message_id: "2097152".to_owned(),
            chat_id: "-1001".to_owned(),
            sender: "Bob".to_owned(),
            sender_id: "user:43".to_owned(),
            text: "earlier".to_owned(),
            label: false,
            quoted: false,
        }),
        forward: Some(crate::Forward {
            from: "News".to_owned(),
            source: "chat:-1002".to_owned(),
            origin: crate::ForwardOrigin::Channel,
            chat_id: "-1002".to_owned(),
            message_id: "3145728".to_owned(),
            saved_chat_id: String::new(),
            saved_message_id: "4194304".to_owned(),
        }),
        album: Some("777".to_owned()),
        silent: false,
        edited: true,
        reactions: vec![
            crate::Reaction {
                emoji: "👍".to_owned(),
                count: 3,
                chosen: true,
                custom: None,
            },
            crate::Reaction {
                emoji: String::new(),
                count: 1,
                chosen: false,
                custom: Some("5368".to_owned()),
            },
        ],
        earlier: vec!["Hi".to_owned()],
        deleted: true,
        expired: true,
        expires: Some(1_700_000_600),
        pinned: true,
        thread: Some("t5".to_owned()),
        comments: Some(4),
        poll: Some(sample_poll()),
        location: Some(sample_location()),
        contacts: vec![crate::Contact {
            name: "Ann".to_owned(),
            phones: vec!["+15550100".to_owned()],
            user: "user:42".to_owned(),
        }],
        scheduled: Some(crate::Schedule::At {
            date: 1_800_000_000,
        }),
        link_preview: Some(crate::LinkPreview {
            url: "https://example.com/a".to_owned(),
            display_url: "example.com/a".to_owned(),
            site: "Example".to_owned(),
            title: "A page".to_owned(),
            description: "About it".to_owned(),
            author: String::new(),
            media: Vec::new(),
            large: true,
            resizable: false,
            media_above: false,
            above_text: false,
            article: true,
        }),
        link_media: Some(crate::LinkMedia {
            url: "https://www.tiktok.com/@a/video/1".to_owned(),
            site: "tikTok".to_owned(),
            title: "Clip".to_owned(),
            author: String::new(),
            media: Vec::new(),
        }),
        carriage: Some(crate::Carriage::Mms),
        extras: None,
        service: None,
        unshown: None,
        shared: true,
        views: None,
        author: None,
    }
}

fn sample_location() -> crate::Location {
    crate::Location {
        latitude: crate::Degrees(0.5),
        longitude: crate::Degrees(-12.25),
        accuracy: 30,
        title: "Buoy".to_owned(),
        address: "The sea".to_owned(),
        live: Some(crate::LiveLocation {
            until: 1_700_003_600,
            updated: 1_700_000_060,
            heading: 90,
            stopped: true,
        }),
    }
}

fn sample_poll() -> crate::Poll {
    crate::Poll {
        id: "55".to_owned(),
        question: "Lunch?".to_owned(),
        question_entities: vec![],
        options: vec![
            crate::PollOption {
                id: 0,
                text: "Yes".to_owned(),
                entities: vec![],
                voters: 2,
                percent: 67,
                chosen: true,
                pending: false,
                media: None,
                by: None,
            },
            crate::PollOption {
                id: 1,
                text: "No".to_owned(),
                entities: vec![],
                voters: 1,
                percent: 33,
                chosen: false,
                pending: true,
                media: None,
                by: None,
            },
        ],
        total: 3,
        anonymous: false,
        multiple: false,
        quiz: true,
        correct: vec![0],
        explanation: "Always".to_owned(),
        explanation_entities: vec![],
        closed: false,
        revocable: true,
        hidden_results: false,
        restricted: String::new(),
        close_date: 1_900_000_000,
        about: String::new(),
        media: None,
        can_add: true,
    }
}

pub(crate) fn sample_preview() -> crate::ChatPreview {
    crate::ChatPreview {
        id: "-1001".to_owned(),
        text: "hello".to_owned(),
        label: false,
        by: Some("Ann".to_owned()),
        by_id: "user:42".to_owned(),
        date: 1_700_000_001,
        unread: 2,
        unread_at_least: false,
        receipt: crate::Receipt::Read,
        draft: String::new(),
        photo: Some(31),
        mini: None,
        title: "Team".to_owned(),
        kind: crate::ChatKind::Group,
        pinned: true,
        archived: false,
        order: "9223372036854775807".to_owned(),
        muted: false,
        folders: vec![2, 3],
        marked_unread: false,
        read_outbox: "1048576".to_owned(),
        auto_delete: 86_400,
        can_delete_for_all: true,
        forum: true,
        thread: Some("t1".to_owned()),
        thread_name: Some("Plans".to_owned()),
        scheduled: false,
        mentions: 0,
        carriage: Some(crate::Carriage::Sms),
        closed: Some(crate::Closed::CarrierOff),
        read_inbox: String::new(),
        reactions: 0,
        badge: None,
        sim: Some(crate::SimCard {
            id: "1".to_owned(),
            name: "Carrier".to_owned(),
            number: "+1 555 0100".to_owned(),
            rcs: Some(true),
        }),
        encrypted: false,
        bot: true,
        mute_for_good: true,
        service_line: true,
        shared: true,
        one: crate::One::group("-1001"),
    }
}

fn sample_topic_info() -> crate::TopicInfo {
    crate::TopicInfo {
        id: 5,
        name: "Plans".to_owned(),
        color: 0x6F_B9_F0,
        emoji: String::new(),
        general: false,
        closed: true,
        hidden: false,
        posts: false,
        voice: false,
        group: String::new(),
    }
}

fn sample_membership() -> crate::Membership {
    crate::Membership {
        can_join: true,
        member: false,
        ..crate::Membership::default()
    }
}

fn json<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_string(value).expect("serialises")
}

/// Every sample, by name, as JSON (or, for what the page sends, as what it
/// decodes to).
pub(crate) fn samples() -> Vec<(&'static str, String)> {
    let message = sample_message();
    let preview = sample_preview();
    let account = crate::Account {
        id: "a1".to_owned(),
        title: "Ann".to_owned(),
        network: crate::Network::Telegram,
        chats: vec![crate::Chat {
            id: "-1001".to_owned(),
            title: "Team".to_owned(),
            kind: crate::ChatKind::Group,
        }],
        user: "42".to_owned(),
        handle: "@ann".to_owned(),
        reach: crate::Reach::by_username("ann").with_number("+15550100"),
        added: 1_700_000_000,
    };
    let upload: crate::Upload = serde_json::from_str(
        r#"{"kind":"voice","name":"v.ogg","part":"p1","caption":"c","width":0,"height":0,"duration":3,"selfDestruct":5,"waveform":"AAA","thumbnail":{"data":"jpg","width":90,"height":90},"replyTo":"1048576","options":{"silent":true,"schedule":{"_tag":"WhenOnline"}}}"#,
    )
    .expect("upload decodes");
    let new_poll: crate::NewPoll = serde_json::from_str(
        r#"{"question":"Q","options":["a","b"],"quiz":true,"correct":1,"explanation":"e"}"#,
    )
    .expect("poll decodes");
    let options: crate::SendOptions =
        serde_json::from_str(r#"{"schedule":{"_tag":"At","date":5}}"#).expect("options decode");
    let activity: crate::Activity = serde_json::from_str(r#""RecordingVoice""#).expect("activity");
    let shared: crate::SharedKind = serde_json::from_str(r#""gifs""#).expect("shared kind");
    vec![
        ("message", json(&message)),
        ("message_default", json(&crate::Message::default())),
        ("sending_pending", json(&crate::Sending::Pending)),
        ("preview", json(&preview)),
        (
            "receipts",
            json(&[crate::Receipt::None, crate::Receipt::Sent]),
        ),
        ("account", json(&account)),
        (
            "write_rule",
            json(&crate::WriteRule {
                next_at: 1_790_000_000,
                slow: 30,
                ..crate::WriteRule::of(&[crate::MemberRight::Voice], &[])
            }),
        ),
        (
            "members",
            json(&crate::Roster {
                members: vec![crate::Member {
                    user: crate::Sender {
                        id: "user:43".to_owned(),
                        name: "Bob".to_owned(),
                    },
                    role: crate::Role::Admin {
                        rights: vec![crate::AdminRight::Ban],
                    },
                    tag: "cook".to_owned(),
                    online: true,
                    photo: None,
                    mini: None,
                    own: false,
                }],
                total: 1,
                next: None,
            }),
        ),
        (
            "folder_rules",
            json(&crate::FolderRules {
                title: "Work".to_owned(),
                chats: vec!["-1001".to_owned()],
                no_muted: true,
                ..crate::FolderRules::default()
            }),
        ),
        (
            "service",
            json(&crate::Message {
                id: "5".to_owned(),
                text: "Ann added Bob".to_owned(),
                label: true,
                service: Some(crate::ServiceEvent::Added {
                    who: vec![crate::Sender {
                        id: "user:43".to_owned(),
                        name: "Bob".to_owned(),
                    }],
                }),
                ..crate::Message::default()
            }),
        ),
        (
            "service_events",
            json(&[
                crate::ServiceEvent::Joined,
                crate::ServiceEvent::Pinned {
                    message_id: "7".to_owned(),
                },
                crate::ServiceEvent::Carriage {
                    carriage: crate::Carriage::Rcs,
                },
            ]),
        ),
        (
            "unshown",
            json(&crate::Message {
                text: "Checklist".to_owned(),
                unshown: Some("Checklist".to_owned()),
                ..crate::Message::default()
            }),
        ),
        (
            "auth_steps",
            json(&[
                crate::AuthStep::Code {
                    id: "a1".to_owned(),
                },
                crate::AuthStep::Email {
                    id: "a1".to_owned(),
                },
                crate::AuthStep::EmailCode {
                    id: "a1".to_owned(),
                    address: "a***@example.com".to_owned(),
                },
                crate::AuthStep::Password {
                    id: "a1".to_owned(),
                    hint: String::new(),
                },
                crate::AuthStep::Qr {
                    id: "a1".to_owned(),
                    link: "tg://login?token=x".to_owned(),
                },
                crate::AuthStep::Window {
                    id: "a1".to_owned(),
                },
                crate::AuthStep::Emoji {
                    id: "a1".to_owned(),
                    emoji: "🦊".to_owned(),
                },
                crate::AuthStep::PairCode {
                    id: "a1".to_owned(),
                    code: "ABCD2345".to_owned(),
                },
            ]),
        ),
        (
            "live",
            json(&vec![
                crate::LiveEvent::Message {
                    chat_id: "-1001".to_owned(),
                    message: message.clone(),
                },
                crate::LiveEvent::SendFailed {
                    chat_id: "1".to_owned(),
                    old_id: "2".to_owned(),
                    message: crate::Message::default(),
                },
                crate::LiveEvent::Sent {
                    chat_id: "1".to_owned(),
                    old_id: "2".to_owned(),
                    message: crate::Message::default(),
                },
                crate::LiveEvent::Edited {
                    chat_id: "1".to_owned(),
                    message_id: "2".to_owned(),
                    text: "new".to_owned(),
                    entities: vec![crate::Entity {
                        offset: 0,
                        length: 3,
                        kind: crate::EntityKind::Spoiler,
                    }],
                    media: None,
                    poll: Some(sample_poll()),
                    link_preview: None,
                },
                crate::LiveEvent::Location {
                    chat_id: "1".to_owned(),
                    message_id: "2".to_owned(),
                    location: sample_location(),
                },
                crate::LiveEvent::Deleted {
                    chat_id: "1".to_owned(),
                    message_ids: vec!["2".to_owned(), "3".to_owned()],
                    kept: vec!["3".to_owned()],
                    expired: vec!["3".to_owned()],
                },
                crate::LiveEvent::WasEdited {
                    chat_id: "1".to_owned(),
                    message_id: "2".to_owned(),
                },
                crate::LiveEvent::Reactions {
                    chat_id: "1".to_owned(),
                    message_id: "2".to_owned(),
                    reactions: vec![],
                    comments: Some(7),
                },
                crate::LiveEvent::Topic {
                    chat_id: "1".to_owned(),
                    topic_id: 5,
                    info: Some(sample_topic_info()),
                    state: Some(crate::TopicState {
                        pinned: true,
                        read_inbox: "5242880".to_owned(),
                        mentions: 1,
                        muted: false,
                        follows_mute: true,
                        uncounted: true,
                        unread: Some(100),
                        unread_at_least: true,
                    }),
                },
                crate::LiveEvent::TopicGone {
                    chat_id: "1".to_owned(),
                    topic_id: 5,
                },
                crate::LiveEvent::Connection {
                    state: crate::Connection::WaitingForNetwork,
                },
                crate::LiveEvent::Connection {
                    state: crate::Connection::LoggedOut,
                },
                crate::LiveEvent::Connection {
                    state: crate::Connection::Replaced,
                },
                crate::LiveEvent::Connection {
                    state: crate::Connection::Banned,
                },
                crate::LiveEvent::Connection {
                    state: crate::Connection::Outdated,
                },
                crate::LiveEvent::Connection {
                    state: crate::Connection::Refused,
                },
                crate::LiveEvent::Folders {
                    folders: vec![crate::Folder {
                        id: 2,
                        title: "Work".to_owned(),
                        icon: "Custom".to_owned(),
                    }],
                },
                crate::LiveEvent::Pinned {
                    chat_id: "1".to_owned(),
                    message_id: "2".to_owned(),
                    pinned: true,
                },
                crate::LiveEvent::Opened {
                    chat_id: "1".to_owned(),
                    message_id: "2".to_owned(),
                },
                crate::LiveEvent::Preview {
                    preview: preview.clone(),
                },
                crate::LiveEvent::Status {
                    chat_id: "1".to_owned(),
                    status: crate::Presence::Offline {
                        was_online: 1_700_000_002,
                    },
                },
                crate::LiveEvent::Status {
                    chat_id: "1".to_owned(),
                    status: crate::Presence::LastWeek,
                },
                crate::LiveEvent::Activity(crate::ChatActivity {
                    chat_id: "1".to_owned(),
                    sender_id: "user:42".to_owned(),
                    name: "Ann".to_owned(),
                    action: crate::Activity::ChoosingSticker,
                }),
                crate::LiveEvent::Progress {
                    file_id: 11,
                    done: 10,
                    total: 100,
                    upload: false,
                    complete: false,
                },
                crate::LiveEvent::HistoryProgress {
                    chat_id: "1".to_owned(),
                    loaded: 40,
                    total: 400,
                    wait: 0,
                },
                crate::LiveEvent::Backfill {
                    done: 1,
                    total: 9,
                    current: "1".to_owned(),
                    wait: 3,
                    finished: false,
                },
            ]),
        ),
        (
            "actions",
            json(&crate::MessageActions {
                can_edit: true,
                can_delete_for_all: false,
                can_delete_for_self: true,
                can_reply: true,
                can_translate: true,
                can_pin: false,
                goes_with: Vec::new(),
                can_replace: false,
                only_listed_reactions: false,
                can_see_readers: true,
                reactions: vec!["👍".to_owned()],
            }),
        ),
        (
            "translation",
            json(&crate::Translation {
                text: "Hallo".to_owned(),
            }),
        ),
        (
            "details",
            json(&crate::MessageDetails {
                id: "1048576".to_owned(),
                message_id: "1".to_owned(),
                chat_id: "-1001".to_owned(),
                date: 1,
                edit_date: 2,
                sender: Some(crate::DetailsPeer {
                    id: "user:42".to_owned(),
                    number: "42".to_owned(),
                    name: "Ann".to_owned(),
                    username: "ann".to_owned(),
                }),
                signature: String::new(),
                forward: Some(crate::DetailsForward {
                    from: None,
                    name: "Hidden".to_owned(),
                    date: 3,
                }),
                views: 4,
                forwards: 5,
                replies: 6,
                self_destruct: Some(0),
                auto_delete_in: 7,
                file: Some(crate::DetailsFile {
                    name: "f.pdf".to_owned(),
                    size: 8,
                    mime: "application/pdf".to_owned(),
                    width: 0,
                    height: 0,
                    duration: 0,
                    downloaded: true,
                }),
                link: "https://t.me/c/1/1".to_owned(),
                link_public: false,
            }),
        ),
        (
            "link_targets",
            json(&vec![
                crate::LinkTarget::Invite {
                    invite: crate::InviteInfo {
                        link: "https://t.me/+abc".to_owned(),
                        title: "Club".to_owned(),
                        kind: crate::ChatKind::Channel,
                        description: "d".to_owned(),
                        members: 10,
                        photo: None,
                        mini: Some("BBB".to_owned()),
                        request: true,
                        member: false,
                    },
                    chat: None,
                },
                crate::LinkTarget::Chat {
                    chat: preview.clone(),
                    membership: sample_membership(),
                },
                crate::LinkTarget::Message {
                    chat: preview.clone(),
                    membership: crate::Membership::default(),
                    message_id: "2".to_owned(),
                },
                crate::LinkTarget::External,
                crate::LinkTarget::Notice {
                    reason: "no".to_owned(),
                },
            ]),
        ),
        (
            "joined",
            json(&vec![
                crate::Joined::Joined {
                    chat: Box::new(preview.clone()),
                },
                crate::Joined::Requested,
            ]),
        ),
        (
            "forward_targets",
            json(&vec![
                crate::ForwardTarget::Message {
                    chat: preview.clone(),
                    message_id: "2".to_owned(),
                },
                crate::ForwardTarget::Chat {
                    chat: preview.clone(),
                },
                crate::ForwardTarget::Notice {
                    reason: "gone".to_owned(),
                },
            ]),
        ),
        (
            "found",
            json(&(
                crate::FoundChat {
                    row: preview.clone(),
                    global: true,
                },
                crate::FoundMessage {
                    chat_id: "1".to_owned(),
                    message: crate::Message::default(),
                },
            )),
        ),
        (
            "topics",
            json(&(
                crate::TopicPage {
                    topics: vec![crate::ForumTopic {
                        info: sample_topic_info(),
                        pinned: false,
                        unread: 3,
                        unread_at_least: true,
                        mentions: 0,
                        order: "5".to_owned(),
                        last: Some(crate::Message::default()),
                        read_inbox: "1048576".to_owned(),
                        read_outbox: "0".to_owned(),
                        draft: "d".to_owned(),
                        muted: true,
                        follows_mute: true,
                        uncounted: true,
                    }],
                    total: 1,
                    next: Some("1:2:3".to_owned()),
                },
                crate::CommentThread {
                    chat_id: "-1001c1048576".to_owned(),
                    title: "Talk".to_owned(),
                    count: 2,
                    unread: 1,
                },
            )),
        ),
        (
            "stickers",
            json(&crate::StickerPack {
                id: "99".to_owned(),
                title: "Cats".to_owned(),
                name: "cats".to_owned(),
                installed: true,
                archived: false,
                official: false,
                count: 1,
                cover: None,
                stickers: vec![crate::StickerItem {
                    file_id: 1,
                    thumb_file_id: Some(2),
                    emoji: "🐱".to_owned(),
                    name: String::new(),
                    mime: "image/webp".to_owned(),
                    width: 512,
                    height: 512,
                    set_id: "99".to_owned(),
                }],
            }),
        ),
        (
            "profile",
            json(&(
                crate::SharedPage {
                    messages: vec![crate::Message::default()],
                    next: None,
                },
                vec![crate::SharedCount {
                    kind: crate::SharedKind::Voice,
                    count: 2,
                }],
                crate::SavedTopic {
                    id: "1".to_owned(),
                    title: "Ann".to_owned(),
                    kind: "chat".to_owned(),
                    photo: Some(3),
                    text: "t".to_owned(),
                    date: 4,
                    pinned: false,
                    order: "5".to_owned(),
                },
                crate::ChatProfile {
                    username: "ann".to_owned(),
                    phone: String::new(),
                    bio: "b".to_owned(),
                    members: 0,
                    ..crate::ChatProfile::default()
                },
                crate::SharedKind::ALL,
            )),
        ),
        (
            "custom_emoji",
            json(&crate::CustomEmoji {
                id: "1".to_owned(),
                file_id: 2,
                mime: "video/webm".to_owned(),
                thumb_file_id: None,
                emoji: "😀".to_owned(),
            }),
        ),
        (
            "send_options",
            json(&crate::SendOptions {
                silent: true,
                schedule: Some(crate::Schedule::WhenOnline),
                link: Some(crate::LinkCard {
                    off: false,
                    url: "https://example.org".to_owned(),
                    large: Some(true),
                    above: false,
                }),
                effect: Some("7".to_owned()),
                ..Default::default()
            }),
        ),
        (
            "trouble",
            json(&crate::LiveEvent::Trouble {
                text: "Messenger could not be reached.".to_owned(),
                page: None,
            }),
        ),
        (
            "action",
            json(&[
                crate::LiveEvent::Connection {
                    state: crate::Connection::ActionRequired,
                },
                crate::LiveEvent::Trouble {
                    text: "Discord wants a phone number.".to_owned(),
                    page: Some("https://discord.com/channels/@me".to_owned()),
                },
                crate::LiveEvent::Reach {
                    reach: crate::Reach::by_username("ann"),
                },
                crate::LiveEvent::Contacts,
                crate::LiveEvent::Stories,
            ]),
        ),
        (
            "extras",
            json(&[
                crate::LiveEvent::Extras {
                    chat_id: "1".to_owned(),
                    message_id: "2".to_owned(),
                    extras: extras().found(),
                },
                crate::LiveEvent::Keyboard {
                    chat_id: "1".to_owned(),
                    keyboard: Some(crate::ChatKeyboard {
                        message_id: "2".to_owned(),
                        rows: vec![vec![crate::KeyboardKey {
                            text: "Yes".to_owned(),
                            does: crate::KeyDoes::Send,
                        }]],
                        placeholder: String::new(),
                        one_time: true,
                        reply: false,
                    }),
                },
            ]),
        ),
        ("decoded_upload", format!("{upload:?}")),
        ("decoded_new_poll", format!("{new_poll:?}")),
        ("decoded_options", format!("{options:?}")),
        ("decoded_activity", format!("{activity:?}")),
        ("decoded_shared", format!("{shared:?}")),
    ]
}

/// Samples of the kinds added on 2026-12-22 (`extras.rs`, `article.rs`,
/// `sending.rs`): the page's decoders are tested with the same lines
/// (`web/src/extras.test.ts`).
pub(crate) fn extras() -> crate::Extras {
    use crate::{
        Align, Article, BigEmoji, Block, ButtonDoes, Card, CardFact, CardKind, CardOpens, Cell,
        Checklist, ChecklistTask, Dice, Extras, ListItem, MessageButton, RichLine, Sender,
    };
    let line = |text: &str| RichLine {
        text: text.to_owned(),
        entities: Vec::new(),
    };
    let button = |id: &str, does: ButtonDoes| MessageButton {
        id: id.to_owned(),
        text: format!("Button {id}"),
        does,
    };
    Extras {
        buttons: vec![
            vec![
                button("0.0", ButtonDoes::Answer),
                button(
                    "0.1",
                    ButtonDoes::Link {
                        url: "https://example.org".to_owned(),
                    },
                ),
            ],
            vec![button("1.0", ButtonDoes::Pay)],
        ],
        card: Some(Card {
            kind: CardKind::Story,
            title: "Story".to_owned(),
            text: String::new(),
            facts: vec![CardFact::new("From", "Ann"), CardFact::date("Until", 5)],
            media: Vec::new(),
            locked: String::new(),
            opens: Some(CardOpens::Story {
                user: "42".to_owned(),
                story: "7".to_owned(),
            }),
        }),
        checklist: Some(Checklist {
            title: "Trip".to_owned(),
            tasks: vec![ChecklistTask {
                id: 1,
                text: "Tickets".to_owned(),
                done: true,
                by: Some(Sender {
                    id: "user:42".to_owned(),
                    name: "Ann".to_owned(),
                }),
            }],
            can_mark: true,
            can_add: false,
        }),
        dice: Some(Dice {
            emoji: "🎲".to_owned(),
            value: 4,
            rolling: Vec::new(),
            stops: vec![BigEmoji {
                file_id: 9,
                mime: "application/x-tgsticker".to_owned(),
                width: 512,
                height: 512,
            }],
        }),
        effect: Some("5".to_owned()),
        article: Some(Article {
            url: String::new(),
            blocks: vec![
                Block::Heading {
                    level: 1,
                    text: line("Title"),
                },
                Block::List {
                    items: vec![ListItem {
                        label: "1.".to_owned(),
                        ticked: Some(true),
                        blocks: vec![Block::Paragraph { text: line("One") }],
                    }],
                },
                Block::Table {
                    caption: RichLine::default(),
                    rows: vec![vec![Cell {
                        text: line("Cell"),
                        header: true,
                        across: 2,
                        down: 1,
                        align: Align::Center,
                    }]],
                    bordered: true,
                    striped: false,
                },
                Block::Divider,
            ],
            rtl: false,
            cut: true,
        }),
        starred: true,
    }
}
