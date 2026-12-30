//! Instagram Direct's web API: the persisted queries and mutations
//! www.instagram.com calls, with typed variables and responses. Names and
//! `doc_id`s come from the web client's bundles and its traffic
//! (2026-12-15); the shapes from its requests and responses.

use serde::{Deserialize, Serialize};

use crate::meta::graphql::Operation;

pub mod chats;
pub mod groups;
pub mod notes;
pub mod stickers;
pub mod themes;

/// The chat list's first page (the main folder) and the sync cursor.
pub const INBOX: Operation = Operation {
    name: "PolarisDirectInboxQuery",
    doc_id: "30045970898424867",
};
/// Further pages of a folder of the chat list.
pub const INBOX_PAGE: Operation = Operation {
    name: "IGDThreadListOffMsysPaginationQuery",
    doc_id: "29321173247509160",
};
/// A thread with its newest messages (the web client's of 2026-12-21; the
/// variables are those of the older one).
pub const THREAD: Operation = Operation {
    name: "IGDThreadDetailQuery",
    doc_id: "29373939912287140",
};
/// A page of a thread's messages.
pub const MESSAGES: Operation = Operation {
    name: "IGDMessageListOffMsysQuery",
    doc_id: "40498074069838002",
};
pub const SEND_TEXT: Operation = Operation {
    name: "IGDirectTextSendMutation",
    doc_id: "28737274835943013",
};
pub const SEND_MEDIA: Operation = Operation {
    name: "IGDirectMediaSendMutation",
    doc_id: "28887524104237595",
};
pub const REACT: Operation = Operation {
    name: "IGDirectReactionSendMutation",
    doc_id: "28788023287533800",
};
pub const MARK_READ: Operation = Operation {
    name: "useIGDMarkThreadAsReadMutation",
    doc_id: "27399783383056109",
};
/// The query the gateway runs for each change it pushes (`sync_params`).
pub const DELTAS: Operation = Operation {
    name: "IGDSlideDeltaProcessorQuery",
    doc_id: "40989118524019642",
};

/// Makes a group of the account and others, by their messaging ids
/// (`doc_id` as mautrix-meta's `instameow` has it, 2026-12).
pub const CREATE_GROUP: Operation = Operation {
    name: "useCreateOpenGroupThreadOffMsysMutation",
    doc_id: "27529949946640544",
};
/// Names a group.
pub const RENAME_THREAD: Operation = Operation {
    name: "IGDEditThreadNameDialogOffMsysMutation",
    doc_id: "26508340268868683",
};
/// Leaves a group.
pub const LEAVE_THREAD: Operation = Operation {
    name: "useIGDLeaveChatMutation",
    doc_id: "27243106098639056",
};
/// Hides a thread from this account's lists ("Delete chat"): the others
/// keep it, and a new message brings it back. This and the operations
/// below are the web client's of 2026-12-21.
pub const HIDE_THREAD: Operation = Operation {
    name: "IGDInboxInfoDeleteThreadDialogOffMsysMutation",
    doc_id: "40587236357587872",
};
/// Mutes or unmutes a thread's notifications.
pub const MUTE_THREAD: Operation = Operation {
    name: "useIGDMuteThreadMutation",
    doc_id: "27113115288379422",
};
pub const PIN_THREAD: Operation = Operation {
    name: "useIGDPinThreadMutation",
    doc_id: "26491513390471063",
};
pub const UNPIN_THREAD: Operation = Operation {
    name: "useIGDUnpinThreadMutation",
    doc_id: "26719492947719993",
};
/// "Mark as unread" and back, in the thread list's menu.
pub const MARK_UNREAD: Operation = Operation {
    name: "IGDThreadListActionsMarkUnreadOptionOffMsysMutation",
    doc_id: "25709394752070378",
};
/// Edits a sent text; the web offers it for 15 minutes.
pub const EDIT_MESSAGE: Operation = Operation {
    name: "IGDirectEditMessageMutation",
    doc_id: "28951492551202915",
};
/// Unsends a message: it goes for everyone.
pub const UNSEND_MESSAGE: Operation = Operation {
    name: "IGDMessageUnsendDialogOffMsysMutation",
    doc_id: "26948700068153789",
};
/// Accepts a message request: the thread moves to the inbox.
pub const ACCEPT_REQUEST: Operation = Operation {
    name: "useIGDirectAcceptMessageRequestMutation",
    doc_id: "36571001125823973",
};
/// Deletes message requests; their senders are not told.
pub const DELETE_REQUESTS: Operation = Operation {
    name: "IGDBulkDeleteMessageRequestsDialogOffMsysMutation",
    doc_id: "26489207424084361",
};
/// How long the web client offers to edit a sent text.
pub const EDIT_WINDOW_SECONDS: i64 = 900;

// People, stories and posts: the queries www.instagram.com's search box,
// profile page, follow requests and stories viewer run (2026-12-21). The
// stories viewer also sends `PolarisAPIReelSeenMutation` and
// `PolarisAPIForceStorySeenMutation`; this client never does.

/// The search box's people (`/api/v1/fbsearch/topsearch/`).
pub const TOPSEARCH: Operation = Operation {
    name: "PolarisAPITopsearchQuery",
    doc_id: "40560838120170065",
};
/// The card shown over a username: who they are and what this account is
/// to them.
pub const HOVER_CARD: Operation = Operation {
    name: "PolarisUserHoverCardContentV2Query",
    doc_id: "28949219061332276",
};
/// The head of someone's profile page: their bio, among the rest. The name,
/// `doc_id` and variables are the web client's (its bundle, 2026-12);
/// *unverified*: the answer was not seen from a live account.
pub const PROFILE_PAGE: Operation = Operation {
    name: "PolarisProfilePageContentQuery",
    doc_id: "29442174885450179",
};
/// Those who asked to follow this account.
pub const FOLLOW_REQUESTS: Operation = Operation {
    name: "PolarisActivityFeedFollowRequestsViewQuery",
    doc_id: "28906542352288109",
};
pub const FOLLOW: Operation = Operation {
    name: "usePolarisFollowMutation",
    doc_id: "26508036048874888",
};
/// Unfollows, or takes a follow request back.
pub const UNFOLLOW: Operation = Operation {
    name: "usePolarisUnfollowMutation",
    doc_id: "27789106940691111",
};
pub const APPROVE_FOLLOW: Operation = Operation {
    name: "PolarisFollowRequestButtonsApproveMutation",
    doc_id: "29064527116474163",
};
pub const IGNORE_FOLLOW: Operation = Operation {
    name: "PolarisFollowRequestButtonsIgnoreMutation",
    doc_id: "29685127434406711",
};
/// Blocks someone, as a chat's details do. This and the next are those of
/// Instagram's own public page code (2026-12-23), *unverified* here.
pub const BLOCK: Operation = Operation {
    name: "IGDBlockUserDialogOffMsysMutation",
    doc_id: "29727246870229861",
};
pub const UNBLOCK: Operation = Operation {
    name: "IGDBlockUserDialogOffMsysUnblockMutation",
    doc_id: "41177910628474128",
};
/// The stories tray: whom this account sees stories of.
pub const STORY_TRAY: Operation = Operation {
    name: "PolarisStoriesV3TrayContainerQuery",
    doc_id: "38657722893875056",
};
/// One person's stories, as `/stories/<username>/` opens them.
pub const STORIES: Operation = Operation {
    name: "PolarisStoriesV3ReelPageStandaloneQuery",
    doc_id: "29794010376906065",
};
/// A profile's posts, newest first.
pub const PROFILE_POSTS: Operation = Operation {
    name: "PolarisProfilePostsQuery",
    doc_id: "29516884687930492",
};

/// Where the requests come from, as the page's router names it.
pub const CRN: &str = "comet.igweb.PolarisDirectInboxRoute";
/// A constant of the web client's bundle, sent with every API call.
pub const ASBD_ID: &str = "359341";
/// `X-IG-Max-Touch-Points`: `navigator.maxTouchPoints` of a desktop
/// browser without a touch screen, which both the page's Relay environment
/// and `PolarisInstajax` send.
pub const MAX_TOUCH_POINTS: &str = "0";
/// Where Direct's composer uploads files (`rupload` on the page's domain).
pub const UPLOAD_HOST: &str = "rupload.instagram.com";

// ---- Variables ----

#[derive(Serialize)]
pub struct CreateGroupVariables<'a> {
    pub recipient_eimu_fbids: &'a [String],
    pub offline_threading_id: &'a str,
    pub entry_point: Option<&'a str>,
}

#[derive(Serialize)]
pub struct RenameThreadVariables<'a> {
    pub thread_fbid: &'a str,
    pub new_title: &'a str,
}

#[derive(Serialize)]
pub struct LeaveThreadVariables<'a> {
    pub thread_fbid: &'a str,
}

#[derive(Serialize)]
pub struct HideThreadVariables<'a> {
    pub should_move_future_requests_to_spam: bool,
    pub thread_fbid: &'a str,
}

#[derive(Serialize)]
pub struct MuteThreadVariables<'a> {
    /// Seconds muted: -1 for good, 0 to unmute.
    pub mute_seconds: i64,
    pub offline_threading_id: &'a str,
    pub thread_fbid: &'a str,
}

#[derive(Serialize)]
pub struct PinThreadVariables<'a> {
    pub pin: bool,
    pub thread_fbid: &'a str,
}

#[derive(Serialize)]
pub struct MarkUnreadVariables<'a> {
    /// True marks the thread unread, false takes the mark away.
    pub marked: bool,
    pub thread_fbid: &'a str,
}

#[derive(Serialize)]
pub struct EditMessageVariables<'a> {
    pub body: SensitiveString<'a>,
    pub offline_threading_id: &'a str,
    pub target_message_id: &'a str,
    /// The thread's `thread_fbid`.
    pub thread_id: &'a str,
}

#[derive(Serialize)]
pub struct UnsendMessageVariables<'a> {
    pub message_id: &'a str,
    pub send_data: UnsendData<'a>,
}

#[derive(Serialize)]
pub struct UnsendData<'a> {
    /// The thread's long legacy id (`thread_id`).
    pub thread_id: &'a str,
}

#[derive(Serialize)]
pub struct AcceptRequestVariables<'a> {
    /// A professional account's inbox tab; `None` for everyone else.
    pub ig_inbox_folder: Option<&'a str>,
    pub offline_threading_id: &'a str,
    pub thread_fbid: &'a str,
}

#[derive(Serialize)]
pub struct DeleteRequestsVariables<'a> {
    pub should_move_future_requests_to_spam: bool,
    pub thread_fbids: &'a [&'a str],
}

#[derive(Debug, Deserialize)]
pub struct CreateGroupData {
    pub xig_ig_direct_create_thread: CreatedThread,
}

#[derive(Debug, Deserialize)]
pub struct CreatedThread {
    /// The new thread's `thread_fbid`.
    pub id: String,
}

#[derive(Serialize)]
pub struct InboxVariables<'a> {
    pub device_id_for_iris_subscription: &'a str,
    #[serde(rename = "__relay_internal__pv__IGDIsProfessionalAccountGKrelayprovider")]
    pub professional: bool,
    #[serde(rename = "__relay_internal__pv__IGDPinnedThreadsRenderEnabledGKrelayprovider")]
    pub pinned_threads: bool,
    #[serde(rename = "__relay_internal__pv__IGDMaxUnreadMessagesCountrelayprovider")]
    pub max_unread: u32,
    #[serde(rename = "__relay_internal__pv__IGDThreadListActionsEnabledGKrelayprovider")]
    pub thread_list_actions: bool,
}

impl<'a> InboxVariables<'a> {
    pub fn new(device_id: &'a str) -> Self {
        Self {
            device_id_for_iris_subscription: device_id,
            professional: false,
            pinned_threads: true,
            max_unread: 5,
            thread_list_actions: true,
        }
    }
}

#[derive(Serialize)]
pub struct InboxPageVariables<'a> {
    pub count: u32,
    /// `None` for a folder's first page.
    pub cursor: Option<&'a str>,
    /// `INBOX` (the main list), `PENDING` (message requests)…
    pub folder: &'a str,
    /// The mailbox's id: the account's interop id.
    pub id: &'a str,
    pub newer_than_timestamp_ms: Option<&'a str>,
    #[serde(rename = "__relay_internal__pv__IGDPinnedThreadsRenderEnabledGKrelayprovider")]
    pub pinned_threads: bool,
    #[serde(rename = "__relay_internal__pv__IGDMaxUnreadMessagesCountrelayprovider")]
    pub max_unread: u32,
    #[serde(rename = "__relay_internal__pv__IGDThreadListActionsEnabledGKrelayprovider")]
    pub thread_list_actions: bool,
}

#[derive(Serialize)]
pub struct ThreadVariables<'a> {
    pub min_uq_seq_id: Option<&'a str>,
    pub thread_fbid: &'a str,
    #[serde(rename = "__relay_internal__pv__IGDEnableOffMsysChatThemesQErelayprovider")]
    pub chat_themes: bool,
    #[serde(rename = "__relay_internal__pv__IGDInitialMessagePageCountrelayprovider")]
    pub page_count: u32,
    #[serde(rename = "__relay_internal__pv__IGDStoryReplyGroupingEnabledrelayprovider")]
    pub story_reply_grouping: bool,
    #[serde(rename = "__relay_internal__pv__IGDHideSeenWhenReadReceiptsOffGKrelayprovider")]
    pub hide_seen: bool,
    #[serde(rename = "__relay_internal__pv__IGDSafetyNoticesWebEnabledrelayprovider")]
    pub safety_notices: bool,
}

impl<'a> ThreadVariables<'a> {
    pub fn new(thread_fbid: &'a str, page_count: u32) -> Self {
        Self {
            min_uq_seq_id: None,
            thread_fbid,
            chat_themes: false,
            page_count,
            story_reply_grouping: false,
            hide_seen: false,
            safety_notices: true,
        }
    }
}

#[derive(Serialize)]
pub struct MessagesVariables<'a> {
    /// The thread's `thread_fbid`.
    pub id: &'a str,
    pub first: u32,
    pub after: Option<&'a str>,
    pub before: Option<&'a str>,
    pub last: Option<u32>,
    pub newer_than_message_id: Option<&'a str>,
    pub older_than_message_id: Option<&'a str>,
    #[serde(rename = "__relay_internal__pv__IGDInitialMessagePageCountrelayprovider")]
    pub page_count: u32,
    #[serde(rename = "__relay_internal__pv__IGDStoryReplyGroupingEnabledrelayprovider")]
    pub story_reply_grouping: bool,
}

/// Text the API keeps out of its logs.
#[derive(Serialize)]
pub struct SensitiveString<'a> {
    pub sensitive_string_value: &'a str,
}

/// A name in a text that is sent: its place in UTF-16 units, "@" and all.
#[derive(Debug, Clone, Serialize)]
pub struct MentionRange {
    pub offset: i32,
    pub length: i32,
    /// The person's interop id.
    pub fbid: String,
}

/// A name in a received text.
#[derive(Debug, Clone, Deserialize)]
pub struct MessageMention {
    pub offset: i32,
    pub length: i32,
    /// `PROFILE` for a person; `THREAD` for everybody in the chat.
    #[serde(default)]
    pub profile_range_type: Option<String>,
    #[serde(default)]
    pub user_fbid: Option<String>,
}

#[derive(Serialize)]
pub struct SendTextVariables<'a> {
    /// The thread's `thread_fbid`; `None` for a first message to
    /// `recipient_igids`.
    pub ig_thread_igid: Option<&'a str>,
    pub offline_threading_id: &'a str,
    /// Instagram user ids, for a thread that does not exist yet.
    pub recipient_igids: Option<Vec<&'a str>>,
    pub replied_to_client_context: Option<&'a str>,
    pub replied_to_item_id: Option<&'a str>,
    /// The answered message's `mid.$…` id.
    pub reply_to_message_id: Option<&'a str>,
    pub sampled: Option<bool>,
    pub text: SensitiveString<'a>,
    pub mentions: &'a [MentionRange],
    /// The same people's interop ids.
    pub mentioned_user_ids: Vec<&'a str>,
    pub commands: Option<Vec<String>>,
    pub forwarded_from_thread_id: Option<&'a str>,
    pub is_forwarded_from_own_message: Option<bool>,
    pub send_attribution: &'a str,
}

#[derive(Serialize)]
pub struct SendMediaVariables<'a> {
    /// The upload's `media_id`.
    pub attachment_fbid: &'a str,
    /// The thread's `thread_fbid`.
    pub thread_id: &'a str,
    pub offline_threading_id: &'a str,
    pub reply_to_message_id: Option<&'a str>,
    pub forwarded_from_thread_id: Option<&'a str>,
    pub is_forwarded_from_own_message: Option<bool>,
}

#[derive(Serialize)]
pub struct ReactVariables<'a> {
    pub input: ReactInput<'a>,
}

#[derive(Serialize)]
pub struct ReactInput<'a> {
    pub emoji: &'a str,
    pub item_id: &'a str,
    pub message_id: &'a str,
    /// `created` or `deleted`.
    pub reaction_status: &'a str,
    /// The thread's `thread_fbid`.
    pub thread_id: &'a str,
}

#[derive(Serialize)]
pub struct MarkReadVariables<'a> {
    pub metadata: MarkReadMetadata<'a>,
    pub data: MarkReadData<'a>,
}

#[derive(Serialize)]
pub struct MarkReadMetadata<'a> {
    /// The thread's long legacy id (`thread_id`), not its `thread_fbid`.
    pub ig_thread_igid: &'a str,
}

#[derive(Serialize)]
pub struct MarkReadData<'a> {
    pub item_id: &'a str,
    pub message_id: &'a str,
}

// ---- Responses ----

#[derive(Debug, Deserialize)]
pub struct InboxData {
    pub get_slide_mailbox_for_iris_subscription: Mailbox,
}

#[derive(Debug, Deserialize)]
pub struct Mailbox {
    /// The account's interop id.
    pub id: String,
    /// Where the gateway's sync continues from.
    pub iris_inactive_subscription_uq_seq_id: Option<String>,
    pub threads_by_folder: Connection<ThreadNode>,
}

#[derive(Debug, Deserialize)]
pub struct InboxPageData {
    #[serde(rename = "fetch__SlideMailbox")]
    pub mailbox: Option<MailboxPage>,
}

#[derive(Debug, Deserialize)]
pub struct MailboxPage {
    pub threads_by_folder: Option<Connection<ThreadNode>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Connection<T> {
    #[serde(default = "Vec::new")]
    pub edges: Vec<Edge<T>>,
    pub page_info: Option<PageInfo>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Edge<T> {
    pub node: T,
    #[serde(default)]
    pub cursor: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct PageInfo {
    pub end_cursor: Option<String>,
    #[serde(default)]
    pub has_next_page: bool,
}

#[derive(Debug, Deserialize)]
pub struct ThreadNode {
    pub as_ig_direct_thread: Option<Thread>,
}

#[derive(Debug, Deserialize)]
pub struct ThreadData {
    pub get_slide_thread_nullable: Option<ThreadNode>,
}

#[derive(Debug, Deserialize)]
pub struct MessagesData {
    #[serde(rename = "fetch__SlideThread")]
    pub thread: Option<MessagesThreadNode>,
}

#[derive(Debug, Deserialize)]
pub struct MessagesThreadNode {
    pub as_ig_direct_thread: Option<MessagesThread>,
}

/// The part of a thread the message-list query asks for.
#[derive(Debug, Deserialize)]
pub struct MessagesThread {
    pub slide_messages: Option<Connection<SlideMessage>>,
}

/// An Instagram Direct thread.
#[derive(Debug, Clone, Deserialize)]
pub struct Thread {
    /// The id sends, reactions and history use.
    pub thread_fbid: String,
    /// The long legacy id marking read uses.
    #[serde(default)]
    pub thread_id: Option<String>,
    #[serde(default)]
    pub thread_title: Option<String>,
    #[serde(default)]
    pub is_group: bool,
    /// A group's own picture, a signed address.
    #[serde(default)]
    pub thread_image_url: Option<String>,
    #[serde(default)]
    pub is_muted: Option<bool>,
    #[serde(default)]
    pub is_pin: Option<bool>,
    #[serde(default)]
    pub marked_as_unread: Option<bool>,
    #[serde(default)]
    pub last_activity_timestamp_ms: Option<String>,
    /// `INBOX`, `PENDING` (a message request), …
    #[serde(default)]
    pub system_folder: Option<String>,
    #[serde(default)]
    pub folder: Option<String>,
    #[serde(default = "Vec::new")]
    pub users: Vec<User>,
    #[serde(default)]
    pub viewer: Option<Viewer>,
    #[serde(default)]
    pub slide_messages: Option<Connection<SlideMessage>>,
    #[serde(default = "Vec::new")]
    pub slide_read_receipts: Vec<ReadReceipt>,
    /// A group's admins, by user id.
    #[serde(default, deserialize_with = "lenient")]
    pub admin_user_ids: Option<Vec<String>>,
    /// The messages pinned in it; absent from the chat list.
    #[serde(default, deserialize_with = "lenient")]
    pub pinned_messages: Option<Vec<chats::PinnedMessage>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct User {
    /// Instagram's user id.
    pub id: String,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub full_name: Option<String>,
    #[serde(default)]
    pub profile_pic_url: Option<String>,
    #[serde(default)]
    pub interop_messaging_user_fbid: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Viewer {
    pub id: String,
    #[serde(default)]
    pub interop_messaging_user_fbid: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReadReceipt {
    /// The reader's interop id.
    pub participant_fbid: String,
    pub watermark_timestamp_ms: String,
}

/// A message, in history and in live changes alike.
#[derive(Debug, Clone, Deserialize)]
pub struct SlideMessage {
    /// `mid.$…`. Thread history carries it as both `message_id` and `id`;
    /// the inbox's snippet messages carry only `id`. Read it with
    /// [`SlideMessage::mid`].
    #[serde(default)]
    pub message_id: Option<String>,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub thread_fbid: Option<String>,
    #[serde(default)]
    pub offline_threading_id: Option<String>,
    /// The author's interop id.
    pub sender_fbid: String,
    #[serde(default)]
    pub text_body: Option<String>,
    pub timestamp_ms: String,
    #[serde(default)]
    pub igd_snippet: Option<String>,
    #[serde(default)]
    pub content: Option<Content>,
    /// What kind of message it is: `TEXT`, `REACTION_LOG_XMAT`, … The
    /// chat list's messages carry this, but not the content's fields.
    #[serde(default)]
    pub content_type: Option<String>,
    #[serde(default = "Vec::new")]
    pub reactions: Vec<MessageReaction>,
    #[serde(default)]
    pub replied_to_message_id: Option<String>,
    #[serde(default)]
    pub replied_to_message: Option<Box<RepliedMessage>>,
    /// Earlier versions; only their number is used (edited or not).
    #[serde(default)]
    pub slide_edit_history: Option<Vec<serde::de::IgnoredAny>>,
    #[serde(default)]
    pub sender: Option<Sender>,
    #[serde(default)]
    pub is_pinned: Option<bool>,
    /// Sent on from another chat. Whose it was is not said.
    #[serde(default)]
    pub igd_is_forwarded: Option<bool>,
    /// Who is named in the text.
    #[serde(default, deserialize_with = "lenient")]
    pub mentions: Option<Vec<MessageMention>>,
}

impl SlideMessage {
    /// The message id, whichever field carried it.
    pub fn mid(&self) -> &str {
        self.message_id
            .as_deref()
            .or(self.id.as_deref())
            .unwrap_or_default()
    }

    /// Whether it tells what happened in the chat, and nobody wrote it.
    pub fn is_service(&self) -> bool {
        matches!(self.content, Some(Content::SlideMessageAdminText { .. }))
    }

    /// Whether it only passes something on, without a word of the sender's
    /// own: a card (a post, a reel, a story, a mention or a reaction in one),
    /// a link, a message of another chat.
    pub fn is_shared(&self) -> bool {
        let own = match &self.content {
            Some(Content::SlideMessageText { text_body }) => {
                self.text_body.as_deref().or(text_body.as_deref())
            }
            _ => self.text_body.as_deref(),
        };
        let own = own.map(str::trim).unwrap_or_default();
        let card = matches!(self.content, Some(Content::SlideMessageXMAContent { .. }));
        !self.is_service()
            && (self.igd_is_forwarded == Some(true)
                || (card && own.is_empty())
                || crm_chat_core::only_links(own))
    }

    /// The log line a reaction leaves. It duplicates the reaction already
    /// shown on its target, so chats skip it.
    pub fn is_reaction_log(&self) -> bool {
        self.content_type.as_deref() == Some("REACTION_LOG_XMAT")
            || matches!(
                self.content,
                Some(Content::SlideMessageAdminText {
                    is_reaction_action_log: true,
                    ..
                })
            )
    }
}

/// The author as a message carries it.
#[derive(Debug, Clone, Deserialize)]
pub struct Sender {
    /// The interop id.
    pub id: String,
    /// Instagram's user id.
    #[serde(default)]
    pub igid: Option<String>,
    #[serde(default)]
    pub user_dict: Option<User>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RepliedMessage {
    #[serde(default)]
    pub message_id: Option<String>,
    #[serde(default)]
    pub sender_fbid: Option<String>,
    #[serde(default)]
    pub text_body: Option<String>,
    #[serde(default)]
    pub igd_snippet: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MessageReaction {
    pub reaction: String,
    /// The reacting user's interop id.
    pub sender_fbid: String,
    #[serde(default)]
    pub reaction_timestamp_ms: Option<String>,
}

/// What a message holds besides its text.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "__typename")]
pub enum Content {
    SlideMessageText {
        #[serde(default)]
        text_body: Option<String>,
    },
    SlideMessageImageContent {
        #[serde(default = "Vec::new")]
        attachments: Vec<MediaAttachment>,
    },
    SlideMessageVideosContent {
        #[serde(default = "Vec::new", alias = "videos", alias = "attachments")]
        video_attachments: Vec<MediaAttachment>,
    },
    SlideMessageAudiosContent {
        #[serde(default = "Vec::new")]
        audio_attachments: Vec<MediaAttachment>,
    },
    SlideMessageFilesContent {
        #[serde(default = "Vec::new", alias = "attachments")]
        file_attachments: Vec<MediaAttachment>,
    },
    SlideMessageMultiMediaContent {
        #[serde(default = "Vec::new")]
        attachments: Vec<MediaAttachment>,
    },
    /// A card: a shared reel, post, story or profile, or a link in the text.
    SlideMessageXMAContent {
        #[serde(default, deserialize_with = "lenient")]
        xma: Option<Xma>,
    },
    /// A GIF from the picker, or a sticker that moves.
    SlideMessageAnimatedMediaContent {
        #[serde(default, deserialize_with = "lenient")]
        animated_media: Option<Vec<AnimatedMedia>>,
    },
    /// A sticker: of Instagram's store, an avatar, one cut out of a photo,
    /// or one an AI drew.
    #[serde(
        alias = "SlideMessageAvatarStickerXMAContent",
        alias = "SlideMessageCutoutStickerXMAContent",
        alias = "SlideMessageAIStickerXMAContent"
    )]
    SlideMessageStoreStickerContent {
        #[serde(flatten)]
        sticker: StickerPicture,
    },
    /// A service line ("Liked a message", a rename, a call log).
    SlideMessageAdminText {
        /// Set on the log a reaction leaves; the reaction itself is on the
        /// target message, so these lines carry nothing new.
        #[serde(default)]
        is_reaction_action_log: bool,
        #[serde(default = "Vec::new")]
        text_fragments: Vec<TextFragment>,
    },
    #[serde(other)]
    Other,
}

/// A moving picture; the files' addresses are signed and expire.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct AnimatedMedia {
    pub attachment_mp4_url: Option<String>,
    pub attachment_webp_url: Option<String>,
    pub preview_cdn_url: Option<String>,
    pub preview_width: Option<u32>,
    pub preview_height: Option<u32>,
    pub alt_text: Option<String>,
    pub is_sticker: Option<bool>,
}

/// A sticker's one picture.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct StickerPicture {
    pub preview_url: Option<String>,
    pub preview_width: Option<u32>,
    pub preview_height: Option<u32>,
    pub alt_text: Option<String>,
}

/// A card's contents. Instagram has several kinds (`SlideMessagePortraitXMA`
/// for a reel or story, `SlideMessageStandardXMA` for a post or link, and
/// placeholders for what is gone); each fills some of these.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Xma {
    /// What a tap opens.
    pub target_url: Option<String>,
    /// The author of what is shared.
    pub header_title_text: Option<String>,
    pub title_text: Option<String>,
    pub subtitle_text: Option<String>,
    pub caption_body_text: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub preview_image: Option<XmaImage>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct XmaImage {
    pub url: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// `REEL` on a reel's still.
    pub preview_image_decoration_type: Option<String>,
}

/// A part of a card this client can do without: one of an unexpected shape
/// is left out, rather than failing the page of history it is in.
fn lenient<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).ok())
}

#[derive(Debug, Clone, Deserialize)]
pub struct TextFragment {
    #[serde(default)]
    pub plaintext: String,
}

/// One attachment of a photo, video, voice or file message. Fields vary
/// by kind; the URL is a signed CDN link that expires.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct MediaAttachment {
    #[serde(default)]
    pub attachment_fbid: Option<String>,
    #[serde(default)]
    pub attachment_cdn_url: Option<String>,
    #[serde(default)]
    pub preview_cdn_url: Option<String>,
    #[serde(default)]
    pub preview_width: Option<u32>,
    #[serde(default)]
    pub preview_height: Option<u32>,
    #[serde(default)]
    pub original_width: Option<u32>,
    #[serde(default)]
    pub original_height: Option<u32>,
    #[serde(default)]
    pub playable_duration_ms: Option<u64>,
    #[serde(default)]
    pub waveform_data: Option<Vec<f32>>,
    #[serde(default)]
    pub filename: Option<String>,
    #[serde(default)]
    pub mimetype: Option<String>,
    #[serde(default, alias = "file_size_bytes")]
    pub filesize: Option<u64>,
}

#[derive(Debug, Deserialize)]
pub struct SendTextData {
    pub xig_direct_text_send_with_slide_messaging_response: SentMessage,
}

#[derive(Debug, Deserialize)]
pub struct SendMediaData {
    pub xig_direct_media_send_with_slide_messaging_response: SentMessage,
}

#[derive(Debug, Deserialize)]
pub struct SentMessage {
    pub message_id: String,
    pub timestamp_ms: String,
}

#[derive(Debug, Deserialize)]
pub struct ReactData {
    pub xig_direct_reaction_send_with_slide_messaging_response: Success,
}

#[derive(Debug, Deserialize)]
pub struct Success {
    #[serde(default)]
    pub success: bool,
}

/// `rupload.instagram.com`'s answer to an upload.
#[derive(Debug, Deserialize)]
pub struct Uploaded {
    pub media_id_str: Option<String>,
    pub media_id: Option<serde_json::Number>,
}

impl Uploaded {
    /// The upload's id. The web client prefers `media_id_str`, which keeps
    /// ids past 2^53 exact.
    pub fn media_id(&self) -> Option<String> {
        self.media_id_str
            .clone()
            .filter(|id| !id.is_empty())
            .or_else(|| self.media_id.as_ref().map(|id| id.to_string()))
    }
}

/// One change the live session pushes (`slide_delta_processor`), as
/// `IGDSlideDeltaProcessorQuery` returns it. Kinds this client does not
/// show are `Other`.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "__typename")]
pub enum Mutation {
    /// The other names are of a photo that disappears, an AI's message, and
    /// a line about the chat.
    #[serde(
        alias = "SlideUQPPNewRavenMessage",
        alias = "SlideUQPPNewGenieMessage",
        alias = "SlideUQPPAdminTextMessage"
    )]
    SlideUQPPNewMessage {
        thread_fbid: String,
        message: Box<SlideMessage>,
    },
    SlideUQPPEditMessage {
        #[serde(default)]
        thread_fbid: Option<String>,
        message_id: String,
        #[serde(default)]
        text_body: Option<String>,
    },
    SlideUQPPDeleteMessage {
        thread_fbid: String,
        message_id: String,
    },
    SlideUQPPCreateReaction {
        thread_fbid: String,
        message_id: String,
    },
    SlideUQPPDeleteReaction {
        thread_fbid: String,
        message_id: String,
    },
    SlideUQPPReadReceipt {
        thread_fbid: String,
        read_receipt: ReadReceipt,
    },
    /// This account read a chat on one of its devices, up to
    /// `read_timestamp_ms`: the read message's own time, not the moment of
    /// reading.
    SlideUQPPMarkRead {
        thread_fbid: String,
        read_timestamp_ms: String,
    },
    /// The chat list's "Mark as unread", set or taken away on one of the
    /// account's devices; every read sends it with `false` too.
    SlideUQPPIGMarkThreadUnread {
        thread_fbid: String,
        marked_as_unread: bool,
    },
    /// A chat's name, picture, people, and this account's own settings of
    /// it, changed by anyone or on another device. The first four bring the
    /// line that tells of it.
    SlideUQPPThreadName {
        thread_fbid: String,
        #[serde(default)]
        thread_name: Option<String>,
        #[serde(default, deserialize_with = "lenient")]
        message: Option<Box<SlideMessage>>,
    },
    SlideUQPPThreadImage {
        thread_fbid: String,
        #[serde(default, deserialize_with = "lenient")]
        thread_image: Option<ThreadImage>,
        #[serde(default, deserialize_with = "lenient")]
        message: Option<Box<SlideMessage>>,
    },
    SlideUQPPParticipantsAddedToGroupThread {
        thread_fbid: String,
        #[serde(default, deserialize_with = "lenient")]
        thread: Option<PeopleNode>,
        #[serde(default, deserialize_with = "lenient")]
        message: Option<Box<SlideMessage>>,
    },
    SlideUQPPParticipantLeftGroupThread {
        thread_fbid: String,
        /// Who is out, by interop id: they left, or somebody removed them.
        #[serde(default)]
        left_participant_fbid: Option<String>,
        #[serde(default, deserialize_with = "lenient")]
        message: Option<Box<SlideMessage>>,
    },
    SlideUQPPChangeMuteSettings {
        thread_fbid: String,
        is_muted_now: bool,
    },
    SlideUQPPPinnedThread {
        thread_fbid: String,
        is_pinned: bool,
    },
    /// A chat has another theme, for everyone in it.
    SlideUQPPUpdateThreadTheme {
        thread_fbid: String,
        #[serde(default, deserialize_with = "lenient")]
        theme_data: Option<themes::ThemeData>,
    },
    /// A group has other admins now. It names some, but not what became of
    /// them.
    SlideUQPPGenericMapAdminsKeyMutation {
        thread_fbid: String,
        #[serde(default, deserialize_with = "lenient")]
        message: Option<Box<SlideMessage>>,
    },
    /// Messages pinned in a chat, or their pins taken off, by anyone.
    SlideUQPPPinUnpinMessage {
        thread_fbid: String,
        #[serde(default, deserialize_with = "lenient")]
        pinned_messages: Option<Vec<String>>,
        #[serde(default, deserialize_with = "lenient")]
        unpinned_messages: Option<Vec<String>>,
    },
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ThreadImage {
    pub uri: Option<String>,
}

/// The people of a thread, as a change to them brings them.
#[derive(Debug, Clone, Deserialize)]
pub struct PeopleNode {
    pub as_ig_direct_thread: Option<PeopleOfThread>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PeopleOfThread {
    #[serde(default = "Vec::new")]
    pub users: Vec<User>,
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A new-message delta's message, as www.instagram.com received it
    /// (ids and names of the test accounts replaced).
    pub const PHOTO_MESSAGE: &str = r#"{"thread_fbid":"900000000000001","offline_threading_id":"7538679232622483861","message_id":"mid.$photo","sender_fbid":"18000000000000001","text_body":null,"timestamp_ms":"1797361191929","igd_snippet":"You sent a photo.","tombstone_reason":null,"content":{"__typename":"SlideMessageImageContent","attachments":[{"preview_cdn_url":"https://scontent.example/p.png","attachment_fbid":"1783166229412160","attachment_type":2,"__isSlideMessagingMediaAttachment":"XFBSlideAttachment","preview_cdn_fallback_url":null,"preview_height":240,"preview_width":320,"attachment_cdn_url":"https://scontent.example/a.png","attachment_cdn_fallback_url":null,"__typename":"XFBSlideAttachment"}],"__isSlideMessageContent":"SlideMessageImageContent"},"id":"mid.$photo","content_type":"IMAGES","reactions":[],"replied_to_message_id":null,"replied_to_message":null,"sender":{"name":"a","id":"18000000000000001","igid":"1001","user_dict":{"username":"alice","full_name":"Alice","interop_messaging_user_fbid":"18000000000000001","id":"1001"}},"slide_edit_history":[]}"#;

    #[test]
    fn reads_a_reaction_log_and_a_service_line() {
        let reaction: SlideMessage = serde_json::from_str(
            r#"{"message_id":"mid.$r","sender_fbid":"1","timestamp_ms":"1","content":{"__typename":"SlideMessageAdminText","is_reaction_action_log":true,"text_fragments":[{"plaintext":"Liked a message"}]}}"#,
        )
        .unwrap();
        assert!(reaction.is_reaction_log());
        // As the chat list carries it: the kind, not the content's fields.
        let listed: SlideMessage = serde_json::from_str(
            r#"{"message_id":"mid.$r","sender_fbid":"1","timestamp_ms":"1","content_type":"REACTION_LOG_XMAT","content":{"__typename":"SlideMessageAdminText"}}"#,
        )
        .unwrap();
        assert!(listed.is_reaction_log());
        let rename: SlideMessage = serde_json::from_str(
            r#"{"message_id":"mid.$n","sender_fbid":"1","timestamp_ms":"1","content":{"__typename":"SlideMessageAdminText","text_fragments":[{"plaintext":"named the group"}]}}"#,
        )
        .unwrap();
        assert!(!rename.is_reaction_log());
    }

    #[test]
    fn reads_a_photo_message() {
        let message: SlideMessage = serde_json::from_str(PHOTO_MESSAGE).unwrap();
        let Some(Content::SlideMessageImageContent { attachments }) = &message.content else {
            panic!("not a photo: {:?}", message.content);
        };
        assert_eq!(attachments[0].preview_width, Some(320));
        assert_eq!(
            attachments[0].attachment_cdn_url.as_deref(),
            Some("https://scontent.example/a.png")
        );
        assert_eq!(message.sender.unwrap().igid.as_deref(), Some("1001"));
    }

    /// The live mutations as the A/B accounts received them (ids replaced).
    #[test]
    fn reads_live_mutations() {
        let reaction: Mutation = serde_json::from_str(r#"{"__isSlideUQPPMutationWithThreadKey":"SlideUQPPCreateReaction","__typename":"SlideUQPPCreateReaction","message_id":"mid.$m","reacted_to_message_sender_fbid":"2","reaction":{"log_message_id":"mid.$l","reaction":"x","reaction_timestamp_ms":"1","sender_fbid":"1"},"thread_fbid":"9","uq_seq_id":"33"}"#).unwrap();
        assert!(
            matches!(reaction, Mutation::SlideUQPPCreateReaction { ref message_id, .. } if message_id == "mid.$m")
        );
        // As www.instagram.com sends them to the reader's other devices.
        let read: Mutation = serde_json::from_str(r#"{"__isSlideUQPPMutationWithThreadKey":"SlideUQPPMarkRead","__typename":"SlideUQPPMarkRead","read_timestamp_ms":"4001","thread_fbid":"9","uq_seq_id":"745"}"#).unwrap();
        assert!(
            matches!(read, Mutation::SlideUQPPMarkRead { ref read_timestamp_ms, .. } if read_timestamp_ms == "4001")
        );
        let mark: Mutation = serde_json::from_str(r#"{"__isSlideUQPPMutationWithThreadKey":"SlideUQPPIGMarkThreadUnread","__typename":"SlideUQPPIGMarkThreadUnread","marked_as_unread":false,"thread_fbid":"9","uq_seq_id":"746"}"#).unwrap();
        assert!(matches!(
            mark,
            Mutation::SlideUQPPIGMarkThreadUnread {
                marked_as_unread: false,
                ..
            }
        ));
        let read: Mutation = serde_json::from_str(r#"{"__typename":"SlideUQPPReadReceipt","read_receipt":{"participant_fbid":"1","read_action_timestamp_ms":"5","watermark_timestamp_ms":"4000"},"thread_fbid":"9","uq_seq_id":"34"}"#).unwrap();
        assert!(
            matches!(read, Mutation::SlideUQPPReadReceipt { ref read_receipt, .. } if read_receipt.watermark_timestamp_ms == "4000")
        );
        let message = format!(
            r#"{{"__typename":"SlideUQPPNewMessage","thread_fbid":"9","uq_seq_id":"32","message":{PHOTO_MESSAGE}}}"#
        );
        assert!(matches!(
            serde_json::from_str::<Mutation>(&message).unwrap(),
            Mutation::SlideUQPPNewMessage { .. }
        ));
        let other: Mutation =
            serde_json::from_str(r#"{"__typename":"SlideUQPPNoOpMutation","x":1}"#).unwrap();
        assert!(matches!(other, Mutation::Other));
    }

    /// Of an odd shape, a change is still the change it can be.
    #[test]
    fn a_changed_chat_is_read_without_its_line() {
        let name: Mutation = serde_json::from_str(
            r#"{"__typename":"SlideUQPPThreadName","thread_fbid":"9","thread_name":"Trip","message":{"odd":1}}"#,
        )
        .unwrap();
        assert!(matches!(
            name,
            Mutation::SlideUQPPThreadName { thread_name: Some(ref name), message: None, .. } if name == "Trip"
        ));
    }

    /// A reel's link sent between the A/B accounts (URLs shortened).
    pub const REEL_MESSAGE: &str = r#"{"thread_fbid":"900000000000001","message_id":"mid.$reel","sender_fbid":"17000000000000002","text_body":"https://www.instagram.com/reel/DhBEiNEouMO/","timestamp_ms":"1797530318479","igd_snippet":"","content_type":"MESSAGE_INLINE_SHARE","content":{"__typename":"SlideMessageXMAContent","__isSlideMessageContent":"SlideMessageXMAContent","xma_text_body":"https://www.instagram.com/reel/DhBEiNEouMO/","xma":{"__typename":"SlideMessagePortraitXMA","collapsible_id":null,"eyebrow_text":null,"favicon":null,"header_icon":{"url":"https://scontent.example/i.jpg"},"header_subtitle_text":null,"header_title_text":"isekaifinds","is_quoted":null,"preview_image":{"fallback_url":"https://i.example/f","height":1136,"preview_image_decoration_type":"REEL","url":"https://scontent.example/r.jpg","width":640},"target_id":"1","target_url":"https://www.instagram.com/reel/DhBEiNEouMO/?id=1_2&is_sponsored=false","verified_type":"NOT_VERIFIED"}},"reactions":[],"replied_to_message_id":null,"replied_to_message":null,"slide_edit_history":[]}"#;

    #[test]
    fn a_card_of_an_unexpected_shape_is_left_out() {
        let content: Content = serde_json::from_str(
            r#"{"__typename":"SlideMessageXMAContent","xma":{"target_url":"https://a.example/","preview_image":{"width":"wide"}}}"#,
        )
        .unwrap();
        let Content::SlideMessageXMAContent { xma: Some(xma) } = content else {
            panic!("no card");
        };
        assert_eq!(xma.target_url.as_deref(), Some("https://a.example/"));
        assert!(xma.preview_image.is_none());
        let content: Content = serde_json::from_str(
            r#"{"__typename":"SlideMessageXMAContent","xma":{"target_url":7}}"#,
        )
        .unwrap();
        assert!(matches!(
            content,
            Content::SlideMessageXMAContent { xma: None }
        ));
    }

    #[test]
    fn unknown_content_is_other() {
        let content: Content =
            serde_json::from_str(r#"{"__typename":"SlideMessageMusicStickerXMAContent","x":1}"#)
                .unwrap();
        assert!(matches!(content, Content::Other));
    }

    #[test]
    fn writes_the_send_variables_as_the_page_does() {
        let variables = SendTextVariables {
            ig_thread_igid: Some("969165749460935"),
            offline_threading_id: "7538678842823979700",
            recipient_igids: None,
            replied_to_client_context: None,
            replied_to_item_id: None,
            reply_to_message_id: None,
            sampled: None,
            text: SensitiveString {
                sensitive_string_value: "hi",
            },
            mentions: &[],
            mentioned_user_ids: vec![],
            commands: None,
            forwarded_from_thread_id: None,
            is_forwarded_from_own_message: None,
            send_attribution: "igd_web_chat_tab:in_thread",
        };
        assert_eq!(
            serde_json::to_string(&variables).unwrap(),
            r#"{"ig_thread_igid":"969165749460935","offline_threading_id":"7538678842823979700","recipient_igids":null,"replied_to_client_context":null,"replied_to_item_id":null,"reply_to_message_id":null,"sampled":null,"text":{"sensitive_string_value":"hi"},"mentions":[],"mentioned_user_ids":[],"commands":null,"forwarded_from_thread_id":null,"is_forwarded_from_own_message":null,"send_attribution":"igd_web_chat_tab:in_thread"}"#
        );
    }
}

// ---- People, stories and posts ----

#[derive(Serialize)]
pub struct TopsearchVariables<'a> {
    pub data: TopsearchData<'a>,
}

/// What the search box sends (`PolarisAPITopsearch`).
#[derive(Serialize)]
pub struct TopsearchData<'a> {
    pub context: &'a str,
    pub include_reel: &'a str,
    pub query: &'a str,
    pub rank_token: &'a str,
    pub search_session_id: &'a str,
    pub search_surface: &'a str,
}

#[derive(Serialize)]
pub struct HoverCardVariables<'a> {
    #[serde(rename = "userID")]
    pub user_id: &'a str,
}

/// The page's own switches go with it, all off.
#[derive(Default, Serialize)]
pub struct ProfilePageVariables<'a> {
    pub enable_integrity_filters: bool,
    pub id: &'a str,
    pub render_surface: &'a str,
    #[serde(rename = "__relay_internal__pv__PolarisCannesGuardianExperienceEnabledrelayprovider")]
    pub guardian: bool,
    #[serde(rename = "__relay_internal__pv__PolarisCASB976ProfileEnabledrelayprovider")]
    pub casb976: bool,
    #[serde(
        rename = "__relay_internal__pv__PolarisProfileInformTreatmentBannerEnabledrelayprovider"
    )]
    pub inform_banner: bool,
    #[serde(rename = "__relay_internal__pv__PolarisWebSchoolsEnabledrelayprovider")]
    pub schools: bool,
    #[serde(rename = "__relay_internal__pv__PolarisProfileRingsGradientEnabledrelayprovider")]
    pub rings: bool,
    #[serde(rename = "__relay_internal__pv__PolarisLegalReportEnabledrelayprovider")]
    pub legal_report: bool,
    #[serde(rename = "__relay_internal__pv__PolarisRepostsConsumptionEnabledrelayprovider")]
    pub reposts: bool,
    #[serde(rename = "__relay_internal__pv__PolarisShortDramaEnabledrelayprovider")]
    pub short_drama: bool,
}

#[derive(Serialize)]
pub struct FollowRequestsVariables {
    pub _request_data: serde_json::Map<String, serde_json::Value>,
    pub first: u32,
}

#[derive(Serialize)]
pub struct FollowVariables<'a> {
    pub container_module: &'a str,
    /// The page's navigation trail; "" when it has none, as the web
    /// client sends then.
    pub nav_chain: &'a str,
    pub target_user_id: &'a str,
}

#[derive(Serialize)]
pub struct TargetUserVariables<'a> {
    pub target_user_id: &'a str,
}

#[derive(Serialize)]
pub struct BlockVariables<'a> {
    pub target_user_id: &'a str,
    /// Named only where the page blocks from a safety notice; from a chat
    /// it sends `null`.
    pub surface: Option<&'a str>,
    /// Whether the accounts they make later are blocked too.
    pub is_auto_block_enabled: bool,
}

#[derive(Serialize)]
pub struct StoryTrayVariables {
    pub data: StoryTrayData,
}

#[derive(Serialize)]
pub struct StoryTrayData {
    pub is_following_feed: bool,
    pub reason: &'static str,
}

#[derive(Serialize)]
pub struct StoriesVariables<'a> {
    pub media_id: Option<&'a str>,
    pub reel_ids_arr: [&'a str; 1],
    #[serde(rename = "__relay_internal__pv__PolarisCommunityNoteStoriesLabelEnabledrelayprovider")]
    pub community_notes: bool,
    #[serde(rename = "__relay_internal__pv__PolarisLegalReportEnabledrelayprovider")]
    pub legal_report: bool,
}

#[derive(Serialize)]
pub struct ProfilePostsVariables<'a> {
    pub after: Option<&'a str>,
    pub before: Option<&'a str>,
    pub data: ProfilePostsData,
    pub first: u32,
    pub last: Option<u32>,
    pub username: &'a str,
    #[serde(rename = "__relay_internal__pv__PolarisProductTagIndicatorEnabledrelayprovider")]
    pub product_tags: bool,
    #[serde(rename = "__relay_internal__pv__PolarisLinksInMediaEnabledrelayprovider")]
    pub links_in_media: bool,
    #[serde(rename = "__relay_internal__pv__PolarisMultiCaptionCarouselEnabledrelayprovider")]
    pub multi_caption: bool,
    #[serde(rename = "__relay_internal__pv__PolarisShortDramaEnabledrelayprovider")]
    pub short_drama: bool,
    #[serde(rename = "__relay_internal__pv__PolarisFeaturesViewCountEnabledrelayprovider")]
    pub view_count: bool,
    #[serde(rename = "__relay_internal__pv__PolarisSEOIsCrawlerrelayprovider")]
    pub crawler: bool,
    #[serde(rename = "__relay_internal__pv__PolarisThreadsStyleCommentsEnabledrelayprovider")]
    pub threads_comments: bool,
    #[serde(rename = "__relay_internal__pv__PolarisReelsRecoDebugOverlayEnabledrelayprovider")]
    pub reco_debug: bool,
}

#[derive(Serialize)]
pub struct ProfilePostsData {
    pub count: u32,
    pub include_reel_media_seen_timestamp: bool,
    pub include_relationship_info: bool,
    pub latest_besties_reel_media: bool,
    pub latest_reel_media: bool,
}

/// Someone as the profile, search and stories queries name them.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct IgUser {
    pub pk: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub full_name: Option<String>,
    #[serde(default)]
    pub profile_pic_url: Option<String>,
    #[serde(default)]
    pub hd_profile_pic_url_info: Option<UrlInfo>,
    #[serde(default)]
    pub is_private: Option<bool>,
    #[serde(default)]
    pub friendship_status: Option<Friendship>,
    #[serde(default)]
    pub interop_messaging_user_fbid: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct UrlInfo {
    pub url: String,
}

/// What this account is to someone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Friendship {
    pub following: bool,
    pub followed_by: bool,
    pub outgoing_request: bool,
    pub incoming_request: bool,
    pub blocking: bool,
}

#[derive(Debug, Deserialize)]
pub struct TopsearchResponse {
    #[serde(rename = "xdt_api__v1__fbsearch__topsearch_connection")]
    pub found: Option<Topsearch>,
}

#[derive(Debug, Deserialize)]
pub struct Topsearch {
    #[serde(default)]
    pub users: Vec<RankedUser>,
}

#[derive(Debug, Deserialize)]
pub struct RankedUser {
    pub user: IgUser,
}

#[derive(Debug, Deserialize)]
pub struct HoverCardResponse {
    pub xig_user_by_igid_v2: Option<HoverCardUser>,
}

#[derive(Debug, Deserialize)]
pub struct HoverCardUser {
    pub user_dict: IgUser,
}

#[derive(Debug, Deserialize)]
pub struct ProfilePageResponse {
    pub user: Option<ProfilePageUser>,
}

#[derive(Debug, Deserialize)]
pub struct ProfilePageUser {
    #[serde(default)]
    pub biography: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct FollowRequestsResponse {
    pub xdt_friendships_pending_users: Option<PendingUsers>,
}

#[derive(Debug, Deserialize)]
pub struct PendingUsers {
    pub users: Connection<IgUser>,
}

#[derive(Debug, Deserialize)]
pub struct StoryTrayResponse {
    #[serde(rename = "xdt_api__v1__feed__reels_tray")]
    pub tray: Option<StoryTray>,
}

#[derive(Debug, Deserialize)]
pub struct StoryTray {
    #[serde(default)]
    pub tray: Vec<Reel>,
}

/// Someone's stories: the tray's row, or the viewer's reel with its items.
#[derive(Debug, Deserialize)]
pub struct Reel {
    #[serde(default)]
    pub reel_type: Option<String>,
    #[serde(default)]
    pub latest_reel_media: Option<i64>,
    /// When the newest this account saw was posted, on any of its devices.
    #[serde(default)]
    pub seen: Option<i64>,
    pub user: IgUser,
    #[serde(default)]
    pub items: Vec<MediaItem>,
}

#[derive(Debug, Deserialize)]
pub struct StoriesResponse {
    #[serde(rename = "xdt_api__v1__feed__reels_media")]
    pub reels: Option<ReelsMedia>,
}

#[derive(Debug, Deserialize)]
pub struct ReelsMedia {
    #[serde(default)]
    pub reels_media: Vec<Reel>,
}

#[derive(Debug, Deserialize)]
pub struct ProfilePostsResponse {
    #[serde(rename = "xdt_api__v1__feed__user_timeline_graphql_connection")]
    pub posts: Option<Connection<MediaItem>>,
}

/// A photo, video or album of a post or story (`XDTMediaDict`).
#[derive(Debug, Clone, Deserialize)]
pub struct MediaItem {
    pub pk: String,
    #[serde(default)]
    pub code: Option<String>,
    /// 1 a photo, 2 a video, 8 an album.
    #[serde(default)]
    pub media_type: i64,
    #[serde(default)]
    pub taken_at: i64,
    #[serde(default)]
    pub expiring_at: Option<i64>,
    #[serde(default)]
    pub image_versions2: Option<Candidates>,
    #[serde(default)]
    pub video_versions: Option<Vec<VideoVersion>>,
    #[serde(default)]
    pub video_duration: Option<f64>,
    #[serde(default)]
    pub original_width: Option<i64>,
    #[serde(default)]
    pub original_height: Option<i64>,
    #[serde(default)]
    pub caption: Option<Caption>,
    #[serde(default)]
    pub carousel_media: Option<Vec<MediaItem>>,
    #[serde(default)]
    pub can_reply: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Candidates {
    #[serde(default)]
    pub candidates: Vec<Candidate>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Candidate {
    pub url: String,
    #[serde(default)]
    pub width: i64,
    #[serde(default)]
    pub height: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VideoVersion {
    pub url: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Caption {
    #[serde(default)]
    pub text: String,
}

/// Answers a story in a DM, with words or an emoji, as the stories
/// viewer's reply box does (`IGDMAPISendStoryShareReply`). It sends no
/// "seen".
pub const STORY_REPLY: Operation = Operation {
    name: "IGDirectStoryShareReplyMutation",
    doc_id: "29327482173525974",
};

#[derive(Serialize)]
pub struct StoryReplyVariables<'a> {
    pub data: StoryReplyData<'a>,
    pub send_data: StoryReplySendData<'a>,
}

#[derive(Serialize)]
pub struct StoryReplyData<'a> {
    pub is_shh_mode: bool,
    /// The story's id, `<media pk>_<author's user id>`.
    pub media_id: &'a str,
    pub reaction_emoji: Option<&'a str>,
    /// The author's reel: their user id.
    pub reel_id: &'a str,
    pub sampled: bool,
    pub share_client_context: &'a str,
    pub text: Option<SensitiveString<'a>>,
}

#[derive(Serialize)]
pub struct StoryReplySendData<'a> {
    pub forwarded_from_thread_id: Option<&'a str>,
    pub is_forwarded_from_own_message: Option<bool>,
    pub offline_threading_id: &'a str,
    /// The author, as a JSON list of user ids.
    pub recipient_users: Option<String>,
    pub thread_id: Option<&'a str>,
}

#[derive(Debug, Deserialize)]
pub struct StoryReplyResponse {
    pub direct_story_share_reply_with_slide_message_response: Option<SentMessage>,
}
