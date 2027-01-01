//! Where each network's commands live in the desktop and Android shells.
//!
//! The page routes every account's command by the account's network
//! (`web/src/telegram.ts`): it calls `<network>_<command>`, the network's
//! lowercase name (`crm_chat_core::Network::as_str`) and the command.
//! Telegram's commands are in `lib.rs` (`telegram_messages`); a WhatsApp
//! account's are `whatsapp_messages`, and so on for Instagram, Messenger,
//! Discord and TikTok.
//!
//! # The contract
//!
//! A network's command takes the same arguments as Telegram's command of
//! the same name (camelCase in the page, snake_case here, as Tauri maps
//! them) and answers with the same JSON, the page model in `crates/core`.
//! The account is always `id`. So `whatsapp_messages(id, chat_id, before)`
//! answers `Vec<crm_chat_core::Message>` as `telegram_messages` does, and
//! `whatsapp_updates(id, first)` answers `Vec<crm_chat_core::LiveEvent>`.
//! Chat ids are namespaced by their account (`<account id>:<chat>`), as
//! Telegram's are, so chats of every account share the one chat list. An
//! error is a string, which the page shows.
//!
//! Message ids are the network's own strings. Telegram's are numbers in
//! sending order; where a network's are not (WhatsApp's `3EB0…`,
//! Messenger's random numbers), the page orders and pages a thread by the
//! messages' times, and a chat's `readOutbox` is `@` and the time, in Unix
//! seconds, up to which the other side has read this account's messages
//! (`ReadMark`; `isRead` in `web/src/threadView.ts`). A message sent from here
//! is answered by the send command and then reported as `LiveEvent::Sent`
//! (its `old_id` its own id when it keeps it), which clears the page's
//! "sending" mark.
//!
//! A network does not need every command: the page asks only for what the
//! network has (`web/src/networks.ts`, its row in `featuresOf`). These it
//! always calls:
//!
//! - `<network>_restore()` → `Vec<Account>`: the accounts this device keeps
//!   on the network, at start. It takes no account id.
//! - `<network>_begin_login(id)` → `AuthStep`, `<network>_poll(id)` →
//!   `AuthStep` while a QR code shows or the network's login window is open
//!   (`AuthStep::Window`), and `<network>_logout(id)`.
//! - `<network>_load_account(id)` → `Account`, `<network>_chat_previews(id)`
//!   → `Vec<ChatPreview>`, `<network>_messages(id, chat_id, before)` →
//!   `Vec<Message>`, `<network>_updates(id, first)` → `Vec<LiveEvent>`
//!   (waits up to 25 s for one), `<network>_send_message(id, chat_id, text,
//!   reply_to, options)` → `Message`, `<network>_mark_read(id, chat_id,
//!   message_ids)`, `<network>_set_draft(id, chat_id, text)`.
//! - `<network>_network_changed(id)`: the device's network may have changed,
//!   or the page was hidden long enough for a phone to drop connections:
//!   reconnect now. Optional: a network without it waits for its own
//!   connection to fail.
//! - `<network>_try_again(id)`: the person wants the account connected now,
//!   or did what the network asked on its own site
//!   (`Connection::ActionRequired`). Optional: a network without it keeps
//!   trying anyway.
//! - `<network>_more_chats(id, all)`: the person reached the end of the chat
//!   list, or searches it (`all`): older chats not read yet come now.
//!   Optional: a network without it has the whole list.
//! - Files: `<network>_file(id, file_id)` → base64,
//!   `<network>_file_path(id, file_id)`, `<network>_upload_part(id, part,
//!   offset, data)` → part name, `<network>_upload_abort(id, part)`,
//!   `<network>_send_media(id, chat_id, upload)` → `Message`.
//!
//! Messenger alone has commands of its own besides, for the encrypted
//! backup of old messages (`crates/messenger/src/backup`):
//! `messenger_backup(id, chat_id)` → `BackupState` (asks nobody; `"off"`
//! while the crate's `backup::LIVE` is), `messenger_backup_check(id)` →
//! `BackupCheck`, and `messenger_backup_restore(id, method, secret)`, one
//! attempt per call. Older messages then come with `messenger_messages`.
//!
//! The rest (reactions, edits, deletes, replies' targets, profiles, search)
//! follow Telegram's commands in `lib.rs` one for one, as the network gains
//! them.
//!
//! # A network on the trait
//!
//! A network whose crate implements `crm_chat_network::Network` needs none
//! of the steps below: its line in `registrations` (`dispatch.rs`) makes the
//! shell answer every `<network>_<command>` of the contract through the
//! trait, allow them in the window, list the network in `networks`, report
//! its features (`network_capabilities`), and route its Android pushes
//! through the one notifier (`notifier.rs`). Its own module, if it still has
//! one, keeps the commands the contract does not have (`link_media`).
//!
//! # Adding a network without the trait
//!
//! 1. Its commands go in `desktop/src/<network>.rs`, each a
//!    `#[tauri::command]` named `<network>_<command>`, calling the
//!    network's crate (`crates/<network>`). The module ends with
//!    `pub(crate) fn commands() -> Handler { Box::new(tauri::generate_handler![...]) }`.
//! 2. `mod <network>;` in `lib.rs`, and its line in `clients` below.
//! 3. Each command in `build.rs`'s app manifest and as
//!    `allow-<network>-<command>` in `capabilities/default.json`; the
//!    `every_command_is_allowed` test lists what is missing once the module
//!    is in `COMMAND_SOURCES`.
//!
//! Its login view and what it can do are in the page: `web/src/networkLogin.ts`
//! and `web/src/networks.ts`.

use std::sync::Arc;

use crm_chat_core::Network;
use tauri::ipc::Invoke;
use tauri::{Manager, Wry};

/// One network's commands: a `tauri::generate_handler!`.
pub(crate) type Handler = Box<dyn Fn(Invoke<Wry>) -> bool + Send + Sync>;

/// The networks besides Telegram whose client this shell has, with their
/// commands. A network on the trait needs no line here (`dispatch.rs`), but
/// for commands of its own: its login window, an encrypted backup.
fn clients() -> Vec<(Network, Handler)> {
    vec![
        (Network::Messenger, crate::messenger::commands()),
        (Network::Instagram, crate::instagram::commands()),
        (Network::TikTok, crate::tiktok::commands()),
    ]
}

/// Telegram's contract commands with no command of their own in `lib.rs`:
/// the shell answers them through Telegram's trait
/// (`crm_chat_telegram::Telegram`), beside the newer ones
/// (`crm_chat_network::commands::COMMANDS`), as the dispatcher does a registered
/// network's. Telegram is not registered (its login and files are the
/// shell's own), so these are listed here. All are in `telegram-contract`.
pub(crate) const TELEGRAM_ON_TRAIT: &[&str] = &[
    "find_people",
    "person",
    "person_of_chat",
    "relate",
    "people_asking",
    "person_chat",
    "match_contacts",
    "profile_photos",
    "chat_photos",
    "add_own_photo",
    "set_own_photo",
    "delete_own_photo",
    "add_chat_photo",
    "delete_chat_photo",
    "group_members",
    "transcribe",
    "speech_allowance",
    "own_bio",
    "own_bio_now",
    "set_own_bio",
    "story_authors",
    "stories",
    "reply_to_story",
    "react_to_story",
    "posts",
    "own_user_id",
    "unseen",
    "see_all",
    "read_privately",
    "mentionable",
    "hashtags",
    "who_reacted",
    "quick_reaction",
    "set_quick_reaction",
    "file_piece",
    "stop_streaming",
    "video_qualities",
    "saved_gifs",
    "save_gif",
    "unsave_gif",
    "search_gifs",
    "send_gif",
    "mute_for",
    "notice_level",
    "set_notice_level",
    "emoji_packs",
    "status_text",
    "own_status",
    "set_own_status",
    "mentions_of_me",
    "drop_mention",
    "kept_messages",
    "keep_message",
    "person_named",
    "person_note",
    "set_person_note",
    "own_name_in",
    "set_own_name_in",
    "group_events",
    "join_event",
    "make_event",
    "community_of",
    "make_community",
    "put_in_community",
    "take_out_of_community",
    "make_community_group",
    "join_community_group",
    "end_community",
    "quick_replies",
    "save_quick_reply",
    "delete_quick_reply",
    "start_thread",
    "create_group",
    "leave_group",
    "delete_group",
    "hide_online",
    "confirm_qr",
    "write_rule",
    "set_role",
    "set_refused",
    "set_slow_mode",
    "members",
    "group_rules",
    "own_role",
    "create_chat",
    "add_member",
    "invite_member",
    "create_topic",
    "set_title",
    "edit_rule",
    "set_description",
    "set_public_name",
    "invite_links",
    "make_link",
    "change_link",
    "end_link",
    "join_asks",
    "answer_ask",
    "set_tag",
    "admin_log",
    "clear_rule",
    "clear_history",
    "folder_rules",
    "save_folder",
    "delete_folder",
    "order_folders",
    "folder_link",
    "common_groups",
    "similar_channels",
    "order_pinned",
    "topic_icons",
    "edit_topic",
    "set_topic_closed",
    "set_topic_pinned",
    "set_topic_muted",
    "count_online",
];

/// The contract command a `telegram_<command>` of [`TELEGRAM_ON_TRAIT`] or
/// `crm_chat_network::commands` is.
fn telegram_on_trait(command: &str) -> Option<&'static str> {
    let rest = command.strip_prefix("telegram_")?;
    TELEGRAM_ON_TRAIT
        .iter()
        .chain(crm_chat_network::commands::COMMANDS)
        .find(|known| **known == rest)
        .copied()
}

/// The network a command is for, by its prefix.
fn network_of(command: &str) -> Option<Network> {
    Network::ALL.into_iter().find(|network| {
        command
            .strip_prefix(network.as_str())
            .is_some_and(|rest| rest.starts_with('_'))
    })
}

/// A network's `link_media` in a test build, which the mock keeps.
#[cfg(feature = "mock-network")]
fn pretended_link(
    app: tauri::AppHandle,
    network: Arc<dyn crm_chat_network::Network>,
    invoke: Invoke<Wry>,
) {
    let args = match invoke.message.payload() {
        tauri::ipc::InvokeBody::Json(args) => serde_json::from_value(args.clone()),
        tauri::ipc::InvokeBody::Raw(bytes) => serde_json::from_slice(bytes),
    };
    invoke.resolver.respond_async(crate::on_heap(async move {
        let args = args.map_err(|error| tauri::ipc::InvokeError::from(error.to_string()))?;
        crate::linkmedia::pretended(&app, &*network, args)
            .await
            .map_err(tauri::ipc::InvokeError::from)
    }));
}

/// The shell's one invoke handler: a registered network's contract
/// commands go to the dispatcher (`dispatch.rs`), which calls the trait;
/// another network's commands to that network's handler; everything else to
/// `telegram` (Telegram's commands and the shell's own, such as `open_link`
/// and `networks`).
pub(crate) fn handler(telegram: Handler) -> impl Fn(Invoke<Wry>) -> bool + Send + Sync + 'static {
    let clients = clients();
    #[cfg(feature = "mock-network")]
    let tests = crate::mock::commands();
    move |invoke| {
        let command = invoke.message.command();
        #[cfg(feature = "mock-network")]
        if crate::mock::TEST_COMMANDS.contains(&command) {
            return tests(invoke);
        }
        let app = invoke.message.webview().app_handle().clone();
        // A window-login network's login stays with its own module
        // (`Registry::route_from_page`), but in a test build: the module
        // would open the real network's.
        #[cfg(not(feature = "mock-network"))]
        let own_module = |network: Network| clients.iter().any(|(known, _)| *known == network);
        #[cfg(feature = "mock-network")]
        let own_module = |_: Network| false;
        if let Some((network, command)) = crate::dispatch::registry(&app)
            .and_then(|registry| registry.route_from_page(command, own_module))
        {
            crate::dispatch::invoke(Arc::clone(network), command, invoke);
            return true;
        }
        // Everything below asks a real network's client.
        #[cfg(feature = "mock-network")]
        if network_of(command).is_some() {
            if let Some(posed) = command.strip_suffix("_link_media").and_then(|name| {
                let registry = crate::dispatch::registry(&app)?;
                registry
                    .all()
                    .find(|network| network.network().as_str() == name)
            }) {
                pretended_link(app.clone(), Arc::clone(posed), invoke);
                return true;
            }
            match crate::mock::answer(command) {
                Ok(answer) => invoke.resolver.resolve(answer),
                Err(why) => invoke.resolver.reject(why),
            }
            return true;
        }
        // Telegram's own command for it takes JSON alone.
        let raw = command == "telegram_upload_part"
            && !matches!(
                invoke.message.payload(),
                tauri::ipc::InvokeBody::Json(serde_json::Value::Object(_))
            );
        let on_trait = if raw {
            Some(crate::dispatch::UPLOAD_PART)
        } else {
            telegram_on_trait(command)
        };
        if let Some(command) = on_trait {
            match crate::client(&app) {
                Ok(client) => crate::dispatch::invoke(
                    Arc::new(crm_chat_telegram::Telegram::new(client, 0, "")),
                    command,
                    invoke,
                ),
                Err(error) => invoke.resolver.reject(error),
            }
            return true;
        }
        let network = network_of(command);
        match clients.iter().find(|(known, _)| Some(*known) == network) {
            Some((_, commands)) => commands(invoke),
            None => telegram(invoke),
        }
    }
}

/// The networks this shell has a client for: Telegram, then the others in
/// `clients`, then those on the trait (`dispatch.rs`) not among them. The
/// page offers a network's login and restores its accounts only when it is
/// here.
#[tauri::command]
pub(crate) async fn networks(app: tauri::AppHandle) -> Vec<Network> {
    let registered = crate::dispatch::registry(&app)
        .into_iter()
        .flat_map(crate::dispatch::Registry::all)
        .map(|network| network.network());
    // A test build registers the mock alone, and lists what the app has.
    #[cfg(feature = "mock-network")]
    let registered = registered.chain(Network::ALL);
    listed(registered)
}

fn listed(registered: impl Iterator<Item = Network>) -> Vec<Network> {
    let mut networks = vec![Network::Telegram];
    for network in clients()
        .into_iter()
        .map(|(network, _)| network)
        .chain(registered)
    {
        if !networks.contains(&network) {
            networks.push(network);
        }
    }
    networks
}

/// The sources whose `#[tauri::command]`s the shell defines, for the
/// `every_command_is_allowed` test in `lib.rs`. A network's module joins
/// this list.
#[cfg(test)]
pub(crate) const COMMAND_SOURCES: &[&str] = &[
    include_str!("lib.rs"),
    include_str!("networks.rs"),
    include_str!("discord.rs"),
    include_str!("messenger.rs"),
    include_str!("instagram.rs"),
    include_str!("tiktok.rs"),
    include_str!("linkmedia.rs"),
    include_str!("dispatch.rs"),
    include_str!("later.rs"),
    include_str!("background.rs"),
    include_str!("crash.rs"),
    include_str!("share.rs"),
    include_str!("export.rs"),
];

#[cfg(test)]
mod tests {
    use super::{network_of, Network};

    #[test]
    fn a_command_goes_to_its_network() {
        assert_eq!(network_of("telegram_messages"), Some(Network::Telegram));
        assert_eq!(network_of("whatsapp_messages"), Some(Network::WhatsApp));
        assert_eq!(network_of("tiktok_send_message"), Some(Network::TikTok));
        assert_eq!(network_of("open_link"), None);
        assert_eq!(network_of("networks"), None);
        assert_eq!(network_of("discordant_thing"), None);
    }

    #[test]
    fn telegram_people_go_through_its_trait() {
        for command in super::TELEGRAM_ON_TRAIT
            .iter()
            .chain(crm_chat_network::commands::COMMANDS)
        {
            assert!(
                crate::contract::COMMANDS.contains(command),
                "{command} is no contract command"
            );
            // Not one of lib.rs's own Telegram commands.
            assert!(
                !include_str!("lib.rs").contains(&format!("async fn telegram_{command}(")),
                "telegram_{command} has a command of its own"
            );
        }
        assert_eq!(
            super::telegram_on_trait("telegram_find_people"),
            Some("find_people")
        );
        assert_eq!(super::telegram_on_trait("telegram_messages"), None);
        assert_eq!(super::telegram_on_trait("whatsapp_find_people"), None);
        let capability = include_str!("../capabilities/default.json");
        assert!(capability.contains("\"telegram-contract\""));
    }

    #[test]
    fn telegram_is_always_here() {
        let listed = super::listed(std::iter::once(Network::WhatsApp));
        assert_eq!(listed.first(), Some(&Network::Telegram));
        // A registered network already among the clients is listed once.
        assert_eq!(
            listed.iter().filter(|n| **n == Network::WhatsApp).count(),
            1
        );
    }
}
