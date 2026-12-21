// The commands of the network contract, shared by the dispatcher
// (`dispatch.rs`) and `build.rs`, which puts `<network>_<command>` for each
// of `NETWORKS` in the app manifest. Plain `//` comments only: `build.rs`
// takes this file with `include!`.
//
// A network on the trait (registered in `dispatch.rs`) answers each of these
// as `<network>_<command>`, with the arguments of Telegram's command of the
// same name (`desktop/src/networks.rs`, "The contract").

/// The networks whose `<network>_<command>`s the app manifest has, so any of
/// them can be registered: every network of `crm_chat_core::Network`, and
/// the mock in a test build.
#[allow(dead_code)]
pub const NETWORKS: &[&str] = &[
    "telegram",
    "whatsapp",
    "instagram",
    "messenger",
    "discord",
    "tiktok",
    #[cfg(feature = "mock-network")]
    "mock",
];

/// Every command the dispatcher answers for a registered network, without
/// the network's prefix.
#[allow(dead_code)]
pub const COMMANDS: &[&str] = &[
    // The core: accounts and login.
    "restore",
    "logout",
    "load_account",
    "begin_login",
    "submit",
    "submit_code",
    "submit_password",
    "poll",
    // The account's state.
    "connection",
    "network_changed",
    // Chats and history.
    "chat_previews",
    "messages",
    "updates",
    // Sending and reading.
    "send_message",
    "mark_read",
    "react",
    "set_draft",
    "message_actions",
    // Files.
    "file",
    "file_path",
    "save_file",
    "upload_part",
    "upload_abort",
    "send_media",
    // Push.
    "set_push_address",
    "set_ghost",
    // Capabilities.
    "edit_message",
    "delete_messages",
    "delete_chat",
    "forward_messages",
    "forward_target",
    "resend",
    "send_album",
    "chat_action",
    "presence",
    "set_online",
    "pinned_message",
    "set_message_pinned",
    "set_pinned",
    "set_archived",
    "set_muted",
    "set_chat_read",
    "set_auto_delete",
    "search_chats",
    "search_messages",
    "search_chat_messages",
    "chat_members",
    "messages_around",
    "messages_after",
    "send_poll",
    "vote",
    "poll_voters",
    "stop_poll",
    "send_location",
    "start_live_location",
    "move_live_location",
    "stop_live_location",
    "live_shares",
    "send_contact",
    "contacts",
    "contact_chat",
    "scheduled_messages",
    "reschedule",
    "sticker_packs",
    "sticker_pack",
    "sticker_pack_named",
    "recent_stickers",
    "set_sticker_pack_installed",
    "send_sticker",
    "custom_emoji",
    "forum_topics",
    "forum_topic",
    "create_forum",
    "make_forum",
    "create_topic",
    "comment_thread",
    "discussion_group",
    "set_discussion_group",
    "membership",
    "open_link",
    "join_chat",
    "join_by_invite",
    "invite_link",
    "create_chat",
    "add_member",
    "chat_profile",
    "shared_media",
    "shared_counts",
    "saved_messages",
    "saved_topics",
    "saved_topic_messages",
    "backup",
    "backup_check",
    "backup_restore",
    "first_message",
    "cancel_first_message",
    "background_download",
    "translate",
    "message_details",
    "deleted_messages",
    "clear_deleted",
    "open_secret",
    "keep",
    "open_content",
    "confirm_qr",
    "clone_wanted",
    "clone_login",
    "clone_password",
    "clone_cancel",
    "message_requests",
];
