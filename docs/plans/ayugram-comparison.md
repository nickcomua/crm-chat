# AyuGram Desktop compared with this client

Compared on 2026-12-12 against a shallow clone of
`github.com/AyuGram/AyuGramDesktop` (a Telegram Desktop fork). AyuGram's own
code is under `Telegram/SourceFiles/ayu/` (`ayu/` below); most of its options
are in `ayu/ayu_settings.h`. `SF/` is `Telegram/SourceFiles/`.

Two notes on AyuGram itself:

- AyuGram keeps a deleted message in memory, but its database stores only the
  text: `mediaPath = "/"` is marked "todo" in `ayu/data/messages_storage.cpp`.
- Its streamer mode does nothing on Linux: `streamer_mode_linux.cpp` is an
  empty stub.

Some of AyuGram's language strings belong to AyuGram Android only and are left
out: Peek Online, read and typing exclusions, saving the read date and last
seen, saving attachments, and exporting the database.

## Ghost mode and privacy

| Feature | AyuGram | Ours | Notes |
|---|---|---|---|
| No read receipts | `_sendReadMessages` | Yes | Ours also works per chat (`ghostChats`). |
| No online, typing or upload status | `_sendOnlinePackets`, `_sendUploadProgress` | Partial | Ours is one switch. AyuGram has one toggle per item, options that can be locked, and global or per-account settings. |
| Go offline right after sending | `_sendOfflinePacketAfterOnline` | No | |
| Mark read after sending, reacting or voting | `_markReadAfterAction` (`ayu/utils/telegram_helpers.cpp`) | No | |
| "Read up to here" while in ghost mode | `AddReadUntilAction` (`ayu/ui/context_menu/context_menu.cpp`) | No | In ghost mode our "Mark as read" does nothing. |
| Ghost scheduling (send scheduled about 12 s ahead) | `_useScheduledMessages` (`SF/api/api_sending.cpp`) | No | We have no scheduled messages. |
| Send without sound | `_sendWithoutSound` | No | |
| Stories: don't mark read, warn before viewing | `_sendReadStories` | n/a | We have no stories. |
| Keep self-destructing media | `SF/chat_helpers/ttl_media_layer_widget.cpp` | Yes | `kept.rs` |
| Streamer mode | `ayu/features/streamer_mode/` | Partial | Android only (`FLAG_SECURE`). |
| Ghost toggle in the menu or tray | `_showGhostToggleInDrawer/Tray` | Partial | Settings and the chat menu only. |

## Deleted and edited messages

| Feature | AyuGram | Ours | Notes |
|---|---|---|---|
| Deleted messages stay in place, marked | `processMessageDelete`, `_deletedMark` | Yes | The newest 5000 seen per account, kept on the device across restarts (`history.rs`), with their media if it was downloaded. |
| Edit history | `ayu/data/messages_storage.cpp` | Yes | Ours: "Edited · show the original". |
| View or clear a chat's deleted messages | ViewDeleted / ClearDeleted | Yes | The chat menu's Deleted messages (`deletedView.ts`). |
| Hide a message locally | `ayu/ayu_state.cpp` | No | |
| Regex filters, per-chat filters, shadow-ban | `ayu/features/filters/` | No | |
| Jump to the first message | `AddJumpToBeginningAction` | Yes | Ours can also download every chat's history in the background. |

## Interface and tools

| Feature | AyuGram | Ours | Notes |
|---|---|---|---|
| Choice of translation provider | `ayu/features/translator/` | Partial | Telegram's translation only. |
| Message details (dates, file, MIME type, data center) | `AddMessageDetailsAction` | Partial | `details.ts`: dates to the second, ids, sender, forward, counts, file; Copy link and Copy ID. No data center. |
| Chat ID, data center and registration date in the profile | `_showPeerId` | No | |
| All messages from one user in a chat | `AddUserMessagesAction` | Yes | "Messages from", and the search's member picker (`senderSearch.ts`). |
| Repeat a message; delete your own messages in a group | `AddRepeatMessageAction` | No | |
| Save messages as an image | `ayu/features/message_shot/` | No | |
| Forward from protected chats | `ayu/features/forward/` | Yes | `crates/share/src/forward.rs` |
| Local Premium | `_localPremium` | No | |
| No sponsored messages | `_disableAds` | Yes | We never ask for them. |
| Fonts, bubble shapes, app icon | `ayu/ui/settings/settings_appearance.cpp` | No | Day and Night themes only. |
| Hiding counters, badges, menu items | `_hide*`, `_show*` | No | |
| Confirm before sending a sticker, GIF or voice message | `_stickerConfirmation` | Partial | |
| Seconds on message times, zalgo filter | `_showMessageSeconds`, `filterZalgo` | No | |

## Telegram features (inherited from Telegram Desktop)

| Feature | Ours | Notes |
|---|---|---|
| Accounts, pin, archive, mute, unread, drafts, pinned messages, auto-delete | Yes | |
| Folders | Partial | Shown as tabs; can't be created or edited. |
| Search | Partial | By sender in a chat; no filtering by date or type. |
| Reply, edit, delete, forward | Partial | No quoting part of a message; no copying a message link. |
| Reactions | Partial | One at a time; no list of who reacted. |
| Sending media, albums, the viewer | Partial | No paste or drag-and-drop, no "send as file", 64 MB IPC limit. |
| Voice recording, the player bar, round video playback | Yes | |
| Round video recording | In progress | |
| Stickers and custom emoji | Partial | No GIF panel, no sticker search; custom emoji can't be sent. |
| Link previews, bot keyboards, mini apps | No | |
| Polls, locations, contacts, dice | No | Shown as a text label. |
| Others typing | No | `updateChatAction` is ignored. |
| Scheduled messages, forum topics, channel comments | No | |
| Joining by link; creating groups, channels and secret chats; contacts | No | |
| Editing your own profile, privacy and sessions | No | |
| System notifications | No | |
| Stories, calls | No | |

## The ten most valuable gaps

1. **Notifications.**
   - Use `updateNewMessage`, filtered by each chat's notification settings.
   - Show them with Tauri's notification plugin, or the Notifications API in the browser.
2. **Ghost read controls.**
   - A "Read up to here" action: `viewMessages` with `force_read`.
   - Mark read after sending or reacting.
   - Go offline after sending.
   - Separate toggles for each part of ghost mode.
3. **Joining chats.** Use `joinChat` and `joinChatByInviteLink`. Read-only channels get a Join button.
4. **Typing and recording status.** Handle `updateChatAction` in `live.rs`.
5. **Link previews and bot buttons.**
   - Previews: `MessageText.link_preview`.
   - Bot buttons: `reply_markup`, with `getCallbackQueryAnswer` for inline buttons.
6. **Polls.** `MessagePoll`, and `setPollAnswer` to vote.
7. **Forum topics and channel comments.** `getForumTopics` and `getMessageThreadHistory`.
8. **Scheduled and silent sending.** In `MessageSendOptions`, set `scheduling_state` and `disable_notification`.
9. **Search by sender, and message details.** `searchChatMessages` with a `sender_id`, and `getMessageLink`. Done.
10. **A per-chat "Deleted" view that keeps deleted media.** Done.
    - Copy files already downloaded into `kept/`.
    - Save the buffer of seen messages so it survives a restart.
