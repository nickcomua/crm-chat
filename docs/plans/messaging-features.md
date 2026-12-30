# Messaging features

What a person does with messages and chats besides reading and sending, in
every shell. Linear: KAM-45 (reply, edit, delete), KAM-46 (forward and
react), KAM-48 (search), KAM-49 (ghost mode), KAM-50 (a local copy of edits
and deletes), KAM-51 (translate), KAM-52 (streamer mode), and the Telegram
parts of KAM-71 (pinned messages), KAM-73 (Telegram folders) and KAM-114
(empty states).

Everything goes through the one client, `crates/telegram`, behind the same
commands in the three shells (Tauri commands in `desktop/src/lib.rs`, the
wasm module's `invoke` in `crates/telegram-web/src/main.rs`). TDLib calls
are typed (tdlib-rs); there is no raw JSON.

## Connection and loading

- TDLib's `updateConnectionState` is kept per client and sent to the page as
  a `Connection` live event. A page's first poll (`updates(id, first)`)
  answers at once with the current state, which TDLib may have reported
  before the page listened. The chat list shows "Waiting for network…",
  "Connecting…" or "Updating…" until it is `Ready`; the browser's own
  connectivity shows "Waiting for network…" too. A connection the network
  ended (`LoggedOut`, `Replaced`, `Banned`, `Outdated`, `Refused`) says why
  and what to do, without a spinner: nothing is tried again by itself.
- A chat's history has a state: `Loading` (placeholder bubbles and "Loading
  messages…"), `Failed` ("Could not load messages" with Retry) or `Loaded`
  ("No messages here yet" when empty). The chat list says "Loading chats…"
  while Telegram is still sending it, and "No chats" only once connected.

## Dead connections

A phone's connections to Telegram can die without a word: the network
changes, the carrier drops an idle one, Android freezes the app in the
background. TDLib notices a dead connection only when a read times out:
within a few seconds while the account is online, but after 135 s or more
while it is offline (TDLib's start, ghost mode, the page hidden). Uploads
have connections of their own, so a voice message could wait two minutes
while texts went at once.

The page therefore has every account's TDLib reopen its connections
(`network_changed`, TDLib's `setNetworkType`): when it is back on screen
after 10 s or more away, when the browser is back online, and when the
device's network changes (the Network Information API's `change`, which
Chromium and Android's WebView have). Reconnecting takes a moment. Over
silently dropped connections (`integration/stale-connections.sh`), the
second of two voice messages took 139 s offline, 4.9 s online, and 0.17 s
after reconnecting.

## The chat list

- Rows carry the chat's place as Telegram keeps it (`ChatPreview`): pinned,
  archived, Telegram's sort key (`order`, a decimal string: it does not fit a
  JavaScript number) and muted. The list sorts by Telegram's key, pinned
  first, as its apps do.
- Account chats include the Archive. The menu's "Archived chats" opens it
  (there is no Archive row on the list); Back leaves it.
- A right click or a long press on a row: Pin, Archive, Mute (Telegram's
  notification setting), Mark as read or unread. The change shows at once and
  the next preview from Telegram confirms it. "Mark as unread" is Telegram's
  own flag, apart from the unread count: the row shows Telegram's badge
  without a number, and opening the chat clears it (not in ghost mode).
- A preview also carries the chat's title and kind, so a chat new to the
  page (a first message, an unarchived chat) joins its list. A chat in no
  list (order "0": deleted or left) does not.

## The open chat's menu, Call and Log out

- Delete chat asks first, as Telegram does, and the chat leaves the list
  once Telegram has done it (a failure is a notice). `Client::delete_chat`
  decides by the chat's TDLib type: a private chat (Saved Messages too)
  loses its history and leaves the list (`deleteChatHistory` with
  `remove_from_chat_list`), for the other side too when "Also delete for
  <name>" is ticked and `can_be_deleted_for_all_users` allows it; a secret
  chat is closed (`closeSecretChat`) and then the same; a basic group is
  left (`leaveChat`, skipped when no longer a member) and then removed from
  the list; a supergroup or channel is left. The menu says "Leave group" or
  "Leave channel" for those.
- Auto-delete offers Telegram's Off, 1 day, 1 week and 1 month (31 days)
  and shows the chat's current timer, which the preview carries
  (`message_auto_delete_time` as `autoDelete`; `updateChatMessageAutoDeleteTime`
  refreshes it live). A choice shows at once and is set with
  `setChatMessageAutoDeleteTime`; a refusal puts the old timer back with a
  notice.
- Calls are not implemented on any network, so nothing in the page offers one.
- Log out, in the account's row under Accounts (Settings' account manager,
  `web/src/accountManager.ts`), asks first, then calls TDLib's `logOut`,
  which deletes the account's TDLib data. The account leaves the page, which
  shows the login card (with a QR code) when none is left.
  The account's directory stays with TDLib's data gone, so a restart opens
  it, finds no session and leaves it out.

## Telegram folders and pinned messages (KAM-73, KAM-71)

- The account's Telegram folders (`updateChatFolders`) are the list's tabs,
  after All, with the number of unmuted chats in them with unread messages.
  A preview says which folders a chat is in (its positions in TDLib's folder
  lists, which `chat_previews` loads first). A folder holds archived chats
  too. Ctrl+1 selects All and Ctrl+2 to Ctrl+8 the next tabs. An account
  without folders keeps tabs by kind (Personal, Groups, Channels). Creating
  and editing folders is left to Telegram's apps.
- A chat's pinned message (`getChatPinnedMessage`, with the newest page of
  its history) shows in a bar under the header; a tap goes to it. The
  message menu pins and unpins (`pinChatMessage`, without a notification).
  `updateMessageIsPinned` keeps the bar current.

## A message's menu

A right click, or a long press on a phone (Android's WebView sends
`contextmenu`), opens the menu. Telegram's own rules decide what it offers
(`getMessageProperties`), and the reactions the chat takes
(`getMessageAvailableReactions`); until they load the menu offers the usual
set.

- **Reply**: the composer shows who and what is answered; text, media, a
  voice message and a sticker go out as a reply. A swipe left on a message
  replies too (`web/src/gestures.ts`). Replies show the quoted message above
  their text; a tap on the quote jumps to it.
- **Edit**: the composer takes the text; Send saves it (`editMessageText`, or
  the caption). Edited messages say "edited".
- **Delete**: asks first, with "Also delete for <name>" when Telegram allows
  it for everyone.
- **React**: one reaction at a time, as for accounts without Premium; the
  chips under a message add or take back one's own. Reactions update live.
- **Forward** and **Select**: selection mode picks messages with a tap; the
  header offers Forward and Delete. The picker lists every account's chats, on
  every network (`docs/plans/forward-and-stickers.md`). Forwarded messages say
  who from.
- **Copy text**, **Translate** (Telegram's `translateMessageText`, into the
  browser's language, shown under the original), **Save to device**, **Open
  full screen** (round video messages), **View sticker pack**.
- **Messages from <name>** (groups only): the in-chat search for that
  member's messages (see Search). On one's own message it is this
  account's.
- **Details**, as AyuGram's "Message details" (`web/src/details.ts`,
  `crates/telegram/src/details.rs`): sent and edited to the second,
  Telegram's message id, the sender (name, username, id), the chat's id,
  a forward's origin and first date, views, forwards and replies, a
  self-destruct or auto-delete timer, and the file's name, size, MIME
  type, dimensions and length. Each id has Copy. Everything comes from
  TDLib's own copy (`getMessage`, `getUser`, `getChat`, `getSupergroup`,
  `getFile`); **Copy link** shows where Telegram gives one
  (`getMessageProperties`' `can_get_link`, then `getMessageLink`:
  supergroups and channels), **Copy ID** copies Telegram's number for the
  message (TDLib's id / 2^20). A kept copy of a deleted message is not in
  TDLib: the dialog shows what this client kept, marked "Deleted in
  Telegram · kept here".

Messages carry their author (named in groups), the replied message, the
forward's origin, the album, the edited mark and the reactions. The names and
quotes come from TDLib's local cache after a page is read (`enrich.rs`);
TDLib's update loop itself never waits on TDLib.

## "Forwarded from"

A forward's "Forwarded from" is a button ("Go to the original message from
<name>"), as in Telegram. A forward carries its origin (`User`, `Hidden`,
`Chat`, `Channel`), the original message (a channel post's chat and id; a
chat posting as itself gives only the chat), and TDLib's
`forward_info.source` (`savedChatId`, `savedMessageId`): for a copy in Saved
Messages or a discussion group, the message it was forwarded from last.
A tap asks the client (`forward_target`, `crates/telegram/src/origin.rs`),
which tries, in order: that last message, the original, then the sending
user's chat (`createPrivateChat` without `force`). A chat must be readable:
a private chat, a group the account is in, or a public supergroup or
channel it is not banned from (`getSupergroup`'s status and usernames). A
message must still exist (`getMessage`).

- The first message found opens its chat on the history around it,
  highlighted, as a search result does.
- Else the first readable chat opens at its newest (the message was
  deleted, or the origin is a user).
- Else a notice: "The account was hidden by the user" for a hidden
  account, "This channel is private" or "This group is private" for one
  the account cannot read, or "The original message is not available".

The chat comes back as a list row, so one the account has not joined (a
public channel) joins the page's list as a preview and opens with Join, as
a public chat found by search does (see "Joining chats and links to them").
Opening closes the profile and the viewer.

## Emoji and formatting

- **Apple's emoji, everywhere.** Telegram's apps draw every emoji as an image
  from Apple's set, so emoji look the same on every device (its web app
  copies them from emoji-data-ios). The page does the same: messages,
  quotes, the chat list, reactions, the menu and the emoji panel show each
  emoji (`\p{RGI_Emoji}`, and lone pictographs sent without U+FE0F) as its
  64 px image (`web/src/emoji.ts`). The images come from the
  `emoji-datasource-apple` package; `web/vite.config.ts` lists them for the
  page and writes them to `emoji/` as WebP (about 8 MB; `cwebp`, from
  libwebp, in the Nix build). Apple's artwork is not licensed for use in
  other apps: Telegram and these packages use it anyway, and this project
  accepts that risk too.
- **The composer** is an editable element (`contenteditable` as plain
  text), not a text input, so emoji show as Apple's images while they are
  typed (`web/src/emojiField.ts`): an emoji typed as a character becomes
  its image at once, the caret where it was. The field's text has each
  image as its emoji, and that is what is sent. Shift+Enter starts a new
  line; Enter sends. The field reports Enter itself, with its text at that
  moment and after the text it reported before (`SubmittedDraft`): a
  mount's reports reach the page a moment later than a view's own events,
  so a send from the view could go without the last keystroke.
- **The emoji panel** has all of Apple's emoji in Telegram's sections
  (Smileys & People, Animals & Nature, Food & Drink, Activity, Travel &
  Places, Objects, Symbols, Flags; from the package's `emoji.json`, through
  `virtual:apple-emoji`), a tab for each, and Recent: the 32 used last,
  kept in localStorage on the device.
- **Big emoji.** A message that is one emoji comes from TDLib as
  `messageAnimatedEmoji`, with Telegram's own animation of it (a TGS
  sticker): it shows big, playing, without a bubble. A message of up to
  three emoji and nothing else shows big too, as images.
- **Custom emoji** (Premium's) are `textEntityTypeCustomEmoji` runs over an
  ordinary emoji. The page asks for their stickers once
  (`getCustomEmojiStickers`, `custom_emoji`), and draws them inline: a
  still, a looping WebM, or a Lottie animation; the ordinary emoji until
  then. Custom emoji reactions show the same way; only Premium can add
  them, so their chips do nothing on a tap.
- **Formatting.** Messages keep Telegram's entities (`Entity`, offsets in
  UTF-16 units as JavaScript counts): bold, italic, underline,
  strikethrough, code and pre, quotes, spoilers (veiled until tapped),
  links, e-mail addresses, phone numbers and mentions. Spoilers stay
  veiled in previews too (the chat list, quotes, the pinned bar, search
  results), each character as ▒ (`veiled`). A link opens outside
  the app (`openLink`: the Android bridge's `openUrl`, the desktop's
  `open_link`, or a new tab), and only web, mail and phone links.
- **Sending formatted text.** As in Telegram's desktop app, the composer
  takes markdown: `**bold**`, `__italic__`, `~~strike~~`, `||spoiler||`,
  `` `code` ``, ```` ```pre``` ```` and `[text](url)`, which TDLib turns
  into entities (`parseMarkdown`) when a text is sent or edited. Editing a
  message puts its text in the composer with its formatting as markdown
  (`markdownOf`), so an edit keeps it; its custom emoji, which markdown has
  no mark for, are put back by the client in order (`keep_custom_emoji`).
  Underline has no markdown mark and is lost on an edit.

## Delivery marks and what was played

- A message this account sent shows, by its time, how far it got: a spinner
  while it is on its way, one check once Telegram has it, two once the
  other side has read it (TDLib's `last_read_outbox_message_id`, which the
  chat's preview carries as `readOutbox`).
- A voice or round video message nobody has played has Telegram's dot by
  its length (`listened`: TDLib's `is_listened` and `is_viewed`). Playing one
  someone sent tells Telegram (`openMessageContent`, `open_content`), so its
  sender sees it listened, as Telegram's apps do; in ghost mode the page
  tells Telegram nothing, as with read receipts. Telegram's
  `updateMessageContentOpened` clears the dot, for one this account sent
  when the other side plays it.

## The player

One thing plays at a time: a voice message, an audio file or a round video
message (`web/src/player.ts`). Starting one stops the other, and a video in
the viewer pauses it. While a track plays or is paused, a bar at the top of
the chat (over the list when no chat is open) shows it, as Telegram's
(telegram-tt's `AudioPlayer`): play and pause, the previous and next track
of its kind in the chat, the speed (1×, 1.5×, 2×, for every track), close,
and the title, which goes to the message. A voice message plays on into the
next one, and an audio file into the next audio file. The bar's place is
always in the page, so it coming and going does not remount the composer.

Each report from the player carries the message it is for: a track that
ends reports `timeupdate`, `pause` and `ended` at once, and only the first
moves on (otherwise one ending skipped several tracks and told Telegram they
were heard). A track played from the profile's Voice or Music tab has that
list's previous and next. Leaving the chat stops its round video (it plays in
the thread); switching account stops the player.

A file whose download failed is not tried again by itself (that could loop
on a file that never comes), but every tap that needs it tries again: a
track played, a round video tapped, the viewer opened, Save.

## The media viewer

- **Photos** zoom in the viewer's own stage, as in Telegram
  (`web/src/viewerZoom.ts`): a pinch, a double tap or double click, Ctrl
  and the wheel; one finger or the mouse pans while zoomed. The page itself
  never zooms (the viewport has `maximum-scale=1, user-scalable=no`, as
  Telegram Web's): a pinch in Android's WebView used to zoom the whole app,
  which stayed zoomed and broken after the viewer closed.
- **Videos** play in the viewer's own player (`web/src/viewerVideo.ts`):
  play and pause, the time, the speed, and a seek bar that moves the
  picture while it is dragged (the WebView's native controls showed the
  frame only once the handle was let go). One seek runs at a time and the
  latest position wins. A video starting pauses the player.
- **Round videos** open full screen in the page's one player, on from where
  the circle in the thread was (the circle there shows its still meanwhile,
  so one copy plays). The circle seeks on its ring and pauses on a tap, as in
  the thread; play or pause, the time and a seek bar sit under it, where its
  clip cannot cut them. Watching one full screen counts as playing it.

## A chat's profile

The open chat's avatar and name open its profile (`web/src/profileView.ts`,
`crates/telegram/src/profile.rs`), beside the chat on a wide screen and over
it on a phone; Back closes it. It shows who or what the chat is (bio or
description, username, phone, members) and what was shared in it, by tab,
as telegram-tt's: Media (photos and videos, a grid that opens the viewer on
them), Files, Links, Music, Voice (voice and round video messages) and
GIFs, each with Telegram's count (`getChatMessageCount`); tabs with nothing
in them are left out. Pages come from `searchChatMessages` with the tab's
filter, 60 at a time, with "Show more".

Saved Messages' profile starts with Chats: the chats its messages were
saved from (Telegram's Saved Messages topics, which TDLib sends as
`updateSavedMessagesTopic` after `loadSavedMessagesTopics`). Choosing one
filters every tab to it and adds Messages: what was saved from that chat
(`getSavedMessagesTopicHistory`), each opening at its place in Saved
Messages.

## Albums

Photos and videos sent together share a `media_album_id`; the thread shows
them as one bubble, laid out as Telegram does (one wide over two, rows of two
and three; `threadView.ts`). Two to ten photos and videos picked together go
out as one album (`sendMessageAlbum`).

## Search

The chat list's search keeps filtering titles at once, and after a pause asks
Telegram: the account's chats and Telegram's (`searchChats`,
`searchChatsOnServer`, `searchPublicChats`) and messages in every chat
(`searchMessages`). The header's search looks in the open chat
(`searchChatMessages`), with up and down through the results.

Search by sender, as Telegram's apps (`web/src/senderSearch.ts`): in a
group, a message's **Messages from <name>** opens the in-chat search with
a "from: <name>" chip and finds that member's messages with no words
(`searchChatMessages` with `sender_id`; `me` is this account), newest
first; words typed then narrow them, and the chip's × takes the member
off (the words alone search again). The bar's **Search by member** button
opens a member picker: the field then finds members (`searchChatMembers`,
50 at a time, by name as it is typed, members who left or were banned
left out; a channel lists only what Telegram shows its admins), and
choosing one searches their messages. Back closes the picker first. The
profile lists no members yet, so it has no "Messages from".

A found message opens its chat on the history around it (`messages_around`),
scrolled to it and highlighted. The thread is then detached from the newest
messages: new ones are not appended, scrolling to the end loads the next
newer page (`messages_after`) until one comes back empty, and a button goes
back to the newest.

## The whole history: the first message, and every chat in the background

`crates/telegram/src/backfill.rs`. TDLib keeps every page `getChatHistory`
fetches in its message database (`use_message_database` is on), so a
chat's history downloaded once is read from the device after that.

- **Go to first message** (the open chat's menu) pages the chat's history
  back to its start, 100 messages a request (getChatHistory's most: one
  `messages.getHistory` either way), and returns the first message's id
  (`first_message`). The thread then shows that message at the top, from
  the history after it (`messages_around`, with nothing older to page to),
  and pages forward from the device as it scrolls (`messages_after`), as
  after a search. The page never holds the whole history.
- **The popup** shows only once loading takes 400 ms (a history already
  here opens without one): "Loading messages… N of about M", a bar, and
  Cancel (Back too). N comes as `HistoryProgress` live events; M is
  Telegram's count of the chat's messages, from one `searchChatMessages`
  with no words and no filter (`messages.search`'s `count`), absent in a
  secret chat. `getChatMessageCount` cannot count every message (it needs
  a filter). Cancel stops the load (`cancel_first_message`); what it got is
  kept, and the next load goes on from there.
- **Download all chats in the background** (Settings, kept in
  localStorage) has each signed-in account's client walk every chat, main
  list and Archive, one at a time (`set_background_download`): first what
  arrived since a chat was last downloaded (and any gap TDLib left after a
  long time offline), then back to its first message. The page asks for it
  while the setting is on (a subscription per account; a reload asks
  again and it resumes); off, it stops. Settings shows "Downloaded 12 of
  340 chats · <chat>", a flood wait, or "All 340 chats downloaded"
  (`Backfill` live events). Once through every chat it looks again every
  30 minutes. A chat's own "Go to first message" pauses it.
- **Where it got to** is kept per chat in the account's `backfill/`
  directory (the newest and oldest message downloaded, whether the oldest
  is the first, and a count): a chat already complete answers at once,
  and a load or the background download resumes from there, also after a
  restart. A changed format only means downloading again.
- **Pace.** A page TDLib answers from its database (under 60 ms) is not
  paused after. After one Telegram served, the load waits 250 ms and the
  background download 2 s, and 3 s between chats that used the network.
  TDLib waits out short flood waits itself; past its limit it answers 429
  "retry after N": the walk waits N + 1 s (shown in the popup and in
  Settings), and then goes half as fast (up to 30 s a page), back to its
  pace after 20 calm pages. Other failures that may pass are tried again
  after 2, 4 … 64 s; a refusal (no access) ends that chat's load, and the
  background download goes on to the next chat.
- **Nothing is marked read**: `getChatHistory`, `getChat`, `getChats`,
  `loadChats` and `searchChatMessages` do not, and the walk never calls
  `openChat` or `viewMessages`.
- The browser runs the same code in the wasm client; the files are in the
  Origin Private File System.

## Stickers

- The composer's emoji button opens a panel: emoji, and the account's
  installed sticker packs with its recent stickers. A tap sends one. The other
  networks' stickers and the ones saved in the app are there too
  (`docs/plans/forward-and-stickers.md`).
- A sticker in a chat opens its pack, with "Add N stickers" or "Remove N
  stickers" (`changeStickerSet`).
- Animated (TGS) stickers play: a TGS file is gzipped Lottie JSON, which the
  page unzips (`DecompressionStream`) and plays with lottie-web's light SVG
  player (`web/src/lottie.ts`), loaded the first time one plays and paused
  off screen. The panel shows stills; messages and an opened pack play.
  Video (WebM) stickers loop as videos.

## A local copy of edits and deletes (KAM-50)

When someone edits or deletes a message in a cloud chat, TDLib replaces or
drops its copy. The client remembers the incoming messages it showed
(`history.rs`, the newest 5,000 per account) and on an edit or delete saves
what it had under the account's `history/` directory. Pages then show an
edited message's earlier texts ("Edited · show the original") and a deleted
message in its place, marked "deleted". Only messages from others, in
secret chats too; self-destructing media has its own copy (`kept.rs`).

- **It outlasts a restart.** The remembered messages are kept on the
  device too, a file per chat under `history/seen/` (written at most every
  10 s, as the page's live poll comes back, which it does at least every
  25 s), and read back when the account's client
  starts (its first history page or poll). A message seen before a restart
  and deleted after it is kept as well. A changed format only means
  starting afresh.
- **Media is kept.** TDLib deletes a message's downloaded files when
  Telegram deletes the message (`delete_message_files`), before the client
  hears of it, so the client links each remembered message's file as soon
  as it is on the device: TDLib's `updateFile` for a download, `getFile`
  for one already there (nothing is downloaded for this, but for messages
  with an auto-delete timer). The link is a
  hard link under `history/files/` (no extra space; in the browser's file
  system, which has none, a copy of files up to 20 MB). On a delete it
  moves into the account's `kept/` directory under a negative file id, as
  kept secret media (`kept.rs`), and the kept copy points at it: the
  page loads it as any kept file. A file that was never on the device
  is dropped from the copy (TDLib's ids last a session only), and the
  bubble keeps its blurred preview; a photo whose full size is gone
  shows its preview size. A forgotten message's links go with it, and at
  the next start any link left over.
- **Deleted messages**, the open chat's menu (as AyuGram's "View
  deleted"; `web/src/deletedView.ts`, `deleted.ts`): the chat's kept
  deleted messages, newest first, with their author, day and time, and
  their text or kind with the kept picture. A row goes to the message
  in the thread, highlighted (the history around it loads, the kept
  copies in their places). **Clear** asks first, then forgets them and
  their kept files (`clear_deleted`); earlier texts of edited messages
  stay. Nothing leaves the device.

## Disappearing messages stay, marked "expired"

The owner's rule for every network: a message whose timer ran out stays here
with its files. It is a kept copy like a deleted one (`deleted`: no reply,
reaction or edit) that also carries `expired`, and the bubble says a muted
"expired" in place of the red "deleted". Live, `Deleted` names it in `kept`
and `expired`. Only this device's copy stays: the network and the other side's
app delete theirs. Files with a timer are fetched without waiting for a tap,
up to 100 MB each.

- **Telegram** (`history.rs`): TDLib deletes the message when its
  auto-delete time comes; the remembered copy is kept, and told from one
  deleted by hand by `auto_delete_in`. The account's own messages are
  remembered too when they have a timer. As with deletes, only messages this
  client has shown (the newest 5,000), and in the browser files over 20 MB
  lose their file.
- **WhatsApp** (`timers.rs`): no server tells of it; each message says how
  long it lasts (`ContextInfo.expiration`), and this client's clock marks it.
  Not there: "Keep in chat" is not read, so a message kept by someone is
  marked expired all the same, and what this client sends in such a chat
  carries no timer, so it does not disappear at the other side.
- **Signal** (`crates/signal/src/timer.rs`): the timer starts when the
  message is read (sent, for the account's own).
- Messages a timer took before this rule was built are gone.
- View-once media has its own copy (`kept.rs`) and mark.

## Ghost mode and streamer mode (KAM-49, KAM-52)

Settings (the menu's Settings, kept in `localStorage` on the device):

- **Ghost mode**: no read receipts (`viewMessages` is not called), no typing
  status, and the account stays offline. It is on everywhere, or per chat from
  the chat's menu. Without it the account is online while the page is on
  screen and reports typing while text is being typed (and recording, and
  choosing a sticker), as Telegram's apps do; in ghost mode for a chat
  nothing is sent there, not even the cancel of a report made before it
  went on ("Typing status").
  Sending a message shows the account online for a moment: Telegram's
  servers do that by themselves, for five minutes, and the client says
  offline again as soon as the message is sent (`docs/plans/tdlib-online.md`).
- **With one person** (`web/src/ghost.ts`): the chat's menu and the profile
  have "Ghost mode": as in Settings, on or off with them, or only in this
  chat. On or off with them holds in every private chat with that person, on
  each network their contact is merged from, and goes before Settings. "Only
  in this chat", which a group or a topic has too, goes before both. Merging contacts keeps the choice (Always, when the
  two differ); splitting one leaves it with both.
  The page also gives the shell the rules (`ghost_rules`, kept in
  `.ghost.json` next to the accounts), so that Reply and Mark as read in a
  notification follow them while no page is open. They hold in the running
  app also when the file cannot be written (a full disk), Discord's
  "invisible" too; the page then says that ghost mode may be off when the
  app starts again (`ghostNotice`). Mark as read in a notification reads the chat for the
  person all the same: on a network that would tell the sender it waits in
  `.read-here.json` until the page takes it (`web/src/noticed.ts`).
  The other way round the page tells the shell what was read on this device
  only (`seen_here`, kept in `.seen-here.json`): the network counts it as
  unread still, and Telegram's client puts its notification up again each
  time the app starts. Those messages are in no notification, and one that
  is up comes down (`Notices.takeDownSeen`).
- **What waited for a connection** goes by ghost mode as it is when it could
  go, not as it was when the chat was read (`Network::ghosts`,
  `scenarios/ghost-late.feature`): a read or played mark, typing, on every
  network. On Telegram they are handed to TDLib only over a standing
  connection, for TDLib keeps them in its file and tells them later by
  itself. **Marks an older version left in TDLib's file** (chats read
  offline before the update) still go out once, at the first connect after
  the update, ghost mode or not.
- **Read here** (`web/src/readHere.ts`,
  `scenarios/ui-only/read-offline.feature`): a chat's number goes on this
  device as soon as it is read, on every network, with a connection or
  without, in ghost mode or not. The network's own count is kept beside it,
  so only what came since is counted when the number comes back: in the
  list, the folder tabs, the app's icon, "Mark all as read" and the "Unread
  messages" line. This tells nobody; the read mark goes by ghost mode as
  above. A chat marked unread while its read mark waited is marked again
  once that went, for the read mark undoes it on most networks. It is kept
  while the page runs only: after a restart without a connection a chat
  shows the number the network last gave.
- **Online with one person**: only Telegram lets it differ
  (`hideOnline`: `OnlineStatus::hide_online` edits its "Last seen &
  online" exceptions). Telegram then hides theirs as well. Only whom the app
  put on that list comes off it again. On other networks the online status
  is one for everybody, and the menu says so. WhatsApp has such a list too,
  for last seen only, sent as a whole; the app does not edit it.
- **What each network can hide.** "Hidden" is by all three switches (the
  chat's, the person's, Settings) unless said; the online status is by
  Settings only, for everybody at once, unless said. Nobody can hide that a
  message was sent. Read off the code; only Telegram's online status was
  measured live (`docs/plans/tdlib-online.md`).

  | Network | Hidden | Not hidden, or not told by this app at all |
  |---|---|---|
  | Telegram | read, played, opened (view-once, timers), typing and recording; online, also from one person (then theirs is hidden too) | sending shows the account online for a moment, to whom it is not hidden from |
  | WhatsApp | read, played, typing and recording; online | the delivery receipt goes out; last seen from one person: WhatsApp keeps such a list, the app does not edit it |
  | Messenger | read, typing | the delivery receipt of encrypted chats goes out; played and online are never told by the app |
  | Instagram | read, typing; online | played is never told by the app |
  | Discord | typing; online ("invisible") | what is read shows to nobody but this account's other devices, and is not marked there either |
  | TikTok | read | typing, played and online are never told by the app |
  | Signal | read, typing | the delivery receipt goes out; Signal has no online status |
  | Google Messages | read, typing (RCS) | the phone sends the delivery receipt by itself, and the phone's own app follows its own settings; no online status |
  | Google Chat | read, typing | the app never says it is active; Google may show that by itself (not measured) |
  | Slack | – | what is read shows to nobody but this account's other devices; typing is never told; the app never says it is active; Slack may show a connected account by itself (not measured) |
  | LinkedIn | read, typing; online (the "active" heartbeats stop) | the delivery acknowledgement goes out |
  | X | read, typing | no online status |

  Stories (Telegram, WhatsApp, Instagram) are seen unseen with ghost mode on
  or off; an answer or a reaction to one shows by itself. Reply and Mark as
  read in a notification follow the same switches.
- Ghost mode also covers what is played: a voice or round video message,
  in the thread or full screen, is not reported. The 🔥 Open pill of a
  self-destructing message (which tells Telegram and starts its timer) says
  ghost mode is on instead; the media shows here either way.
- **Streamer mode**: the Android app sets `FLAG_SECURE`, so screenshots and
  screen capture show nothing. The desktop app on Linux and the browser have
  no such switch; there the setting does nothing.

## Recording voice and round video messages

The record button works as Telegram's (`web/src/recordButton.ts`). Its hint
says so ("Hold to record audio. Click to switch to video."):

- **Switching.** A click switches it between a microphone (a voice message)
  and a camera (a round video message). A page that cannot record round
  videos stays on voice and says "Video messages cannot be recorded here".
- **Recording.** Holding it records.
- **Locking.** Dragged up while held, a recording locks and goes on
  hands-free. The button is then Send, and a press of any length on it
  sends. The bar has Cancel.
- **Sending and cancelling.** Let go while held, the recording is sent. Let
  go 120 px or more to the left, it is cancelled: the bar says "Slide to
  cancel", then "Release to cancel".
- **Keyboard.** Enter on the button starts a hands-free recording, then
  sends it.
- **Clicks.** The gestures alone judge a click: the click that ends a hold
  or a lock sends nothing. They follow only the finger that pressed, and the
  button has `data-no-swipe`, so a hold never swipes the chat.

A round video message records in a circle over the thread
(`web/src/videoRecorder.ts`):

- **The circle.** It shows the front camera, mirrored as in a mirror, with a
  ring that fills to Telegram's limit of a minute. At the minute the
  recording is sent by itself. The video is recorded mirrored too, as
  Telegram's apps send a front camera's.
- **The camera ends with the circle.** The camera and microphone stop
  however the circle goes: Send, Cancel, Escape, another chat, or the
  recorder failing. That includes the case where it goes while the camera
  is still opening: a stream that arrives after that is closed at once.
- **The video.** Each camera frame is cropped to its middle square on a
  384 × 384 canvas, and the canvas and the microphone are recorded with
  `MediaRecorder` as MPEG-4 with H.264. Telegram's apps play round videos
  only in that format.
- **The sound.** AAC where the browser has an AAC encoder (Android's
  WebView), else Opus: Chromium on Linux has no AAC encoder.
- **In the Linux app.** WebKitGTK's MediaRecorder writes an empty file for
  a microphone's own track as AAC, so the sound goes through Web Audio
  there (`recordableSound` in `videoRecorder.ts`).
- **Silent playback in the Linux app.** A muted video or camera preview
  never moves on in WebKitGTK 2.54.1: it says it plays and its time stays 0
  (files with a sound track, and every stream). At volume 0 it plays, so
  what plays without sound is turned down there and muted elsewhere
  (`web/src/webKitGtk.ts`).
- **Stopping and closing media in the Linux app.** WebKitGTK freezes the
  page when a camera's track stops while its preview still plays it
  (`stopTracks` in `webKitGtk.ts` detaches the preview first), and when a
  video is closed while its first data comes in (`letGo` in
  `mediaOpening.ts` waits for it). Stacks of both: the page's thread waits
  for GStreamer's, which waits for the page's.
- **Ending a round video or camera recording in the Linux app.** The sound
  is stopped before the recorder, and closed after it (`recordableSound` in
  `videoRecorder.ts`). The other way round WebKitGTK now and then froze the
  app for good: about once in 100 short recordings under load.
- **A muted video out of view in the Linux app.** WebKitGTK stops its player,
  and freezes the page the same way when the file is just opening: a video
  just sent, about every second time. So a video that only shows a frame is
  turned down there too (`silent`), never muted.
- **Switching voice messages in the Linux app.** The next one asked for while
  the last is still opening waits until it is open (`changesOf` in
  `mediaOpening.ts`). After 10 s it plays in a new player instead, and the
  old one is kept aside. Switched at once, up to 110 ms after a start, the page
  froze or its process crashed (PulseAudio's
  `pa_threaded_mainloop_lock` assertion) in most runs of 200 switches.
- **Big files in the Linux app.** WebKitGTK now and then does not open a
  `blob:` video past 2 MiB: its player reads it through a 2 MiB ring, whose
  start is written over while the player still counts on it. Files from the
  network do not come that way (see "Saving files"); one being sent does, so
  `mediaOpening.ts` tries more than once: for the preview, the bubble, the
  viewer and the still sent along. Each further try is another player beside
  the first, and the first of them to open is used. In the page a second try
  begins after 10 s, or at once when the first fails, and a third after 20 s.
  For the still there are up to five, 3 s apart. If none opens for two minutes, the file is sent without
  its still. The slow one is never opened again in its own player: that
  closes it, and can freeze the page.
- **A video that stops while it plays in the Linux app.** WebKit pauses its
  player to buffer whenever the queue is not full, and drops the order to
  play on when the data is back before that pause is done. `keepMoving`
  (`mediaOpening.ts`) nudges what stands still by a seek of 0.05 s, after
  1.5 s and then twice as long each time. A file from the network that has
  not moved since its start or a seek gets 6 s first: it may be decoding from
  its last whole picture on, which a nudge starts over.
- **The Linux app's microphone and camera.** WebKitGTK refuses both unless
  the app answers its request, so the shell allows them to its own page
  (`devices` in `desktop/src/lib.rs`). Under WebDriver they are always
  allowed, so no scenario shows a missing answer.
- **What is sent.** A still taken from the canvas, and the recorded length
  and side, go with it as an `inputMessageVideoNote`, so nothing needs to
  read the file back.
- **Permissions.** On Android, wry asks for the camera at run time
  (`CAMERA` in the manifest).
- **Tests.** The desktop test app has no camera: GStreamer's V4L2, PipeWire
  and libcamera device providers are off, so the host's webcam is never
  used. `integration/features.mjs`'s `roundrecord` step records and sends
  one in the browser with Chromium's fake camera, and checks that B gets a
  `VideoNote`.

## Voice messages

A recording's length and waveform are known when it stops: the recorder
counts the samples and keeps each block's loudness peak while it records,
and the waveform sent is the peak of each of 100 slices, scaled to 0–31. The
page does not read the file back through a media element or decode it for
them. Stopping waits at most a moment for the microphone's stream to end (a
phone's can be slow to); what was recorded by then is sent. Reading any
other file's size, length or still is bounded by a few seconds, so a media
element that never answers cannot hold a message back.

`integration/features.mjs`'s `voice` step times a recorded voice note
(where the shell has a test microphone), a text, a ten-second Ogg Opus file,
a photo and a document: when each shows, and when Telegram has it. On
Android it then leaves the app for 12 s, comes back, checks the client
reconnected, and times the voice file again. On the
web, the desktop and Waydroid each takes well under a second. On Android,
the page and the client log how long each step of a send took (the timing
log in `android.md`).

## Saving files

The browser saves through the page's download. The desktop app saves
natively (`telegram_save_file`, `desktop/src/files.rs`): TDLib downloads the
file whole, then it is copied into the Downloads folder (XDG's, or
`~/Downloads`) under a free name ("name (1).ext"), never replacing a file,
and the page says where; the document's button shows TDLib's progress
meanwhile. The page used to get a file's bytes over IPC, which stops at
64 MB; media bigger than that now plays from a `tdfile:` URL that serves
TDLib's copy in ranges of at most 1 MiB. WebKitGTK plays nothing from an
app's own scheme (WebKit bug 146351), so the Linux app serves files to its
page over HTTP on 127.0.0.1, at an address with a random secret made at each
start (`desktop/src/media_server.rs`): every video and sound over 1 MiB, of
every network, as its player fails with bigger `blob:` files. The wrapper sets
`WEBKIT_GST_USE_PLAYBIN3=1`: the older player WebKit uses for HTTP stopped
for good in 12 of 20 openings, playbin3 in none of 20. The responses are never a page:
`nosniff`, a `sandbox` CSP, and SVG served as bytes.

Not done yet: such a video plays only once TDLib has downloaded it whole
(the viewer shows the download's progress meanwhile), and a request with no
`Range` header (WebKitGTK sends none from the start of a video, as far as
known) reads the whole file into memory. Asking TDLib for just the range
asked (`downloadFile` with an offset and limit, then `readFilePart`) would
fix both.

The
Android WebView ignores a page's download links, so every Save there (the
message menu's, the viewer's, a file's "tap to save") asks `MainActivity.kt`'s
`CrmAndroid.saveLater`: it copies the file TDLib downloaded into Downloads
(MediaStore on Android 10 and later) on a thread of its own, and the page
says where once it answers. It only copies
files inside the app's own data. A document's download button in the
Android app saves it the same way at once: TDLib fetches it to disk, so its
bytes never pass through the page, and a document past the client's 64 MB
byte limit saves too.

## The composer on a phone

The Send button does not take the focus from the message field (its
`mousedown` is cancelled), so a phone's keyboard stays open from one message
to the next, as in Telegram. Every child of the open chat's column has a key
(`slot` in `shellView.ts`): Effect UI pairs unkeyed siblings by place, so a
reply bar, the in-chat search or the older-page pill coming or going rebuilt
the children after it, the message field with its focus (the keyboard
closed after sending a reply) and the thread with its scroll.

## Rows that scroll sideways

Chat folders, the profile's tabs, sticker packs, emoji sections and
reactions scroll sideways with no scrollbar, as Telegram's
(`web/src/sideScroll.ts`); a mouse wheel turns them. WebKitGTK (the desktop
app) gives a short row's hidden overlay scrollbar the clicks on its lower
half, so a tab there could not be clicked once the row could scroll;
`scrollbar-width: none` removes it.

What scrolls up and down keeps its scrollbar, but not GTK's: that one lies
over the right edge of the panel, seen or not, and takes the clicks on the
switches, boxes and buttons there. In WebKitGTK `<html>` has the class
`webkitgtk` (`web/src/webKitGtk.ts`), and `web/src/styles.css` gives every
scrollbar there 8px of its own beside the content, kept free while
everything fits, so nothing moves aside when it no longer does.

## Videos that leave the page

A video leaving the page (a GIF or video sticker scrolled out of the
thread, the viewer closed) is stopped at once and lets go of its file
(`web/src/videoTeardown.ts`), rather than when the garbage collector gets
to it.

A video that plays by itself (a GIF, a video sticker, a custom emoji) gets its
file only once it has been on the screen for 150 ms (`silentLoop` in
`web/src/onScreenVideo.ts`); until then its still shows. The message list draws
rows past both ends of the screen, and each used to open a player at once. On a
busy machine 14 of them held the Linux app's page up for 1 to 8 s. The list then
heard of each scroll that late (up to 17 s), and drew, one after another, places
it had long left, with 14 more players each: the chat stood blank at its end.
Measured on the mock, old and new app side by side at a load of up to 73
(2026-12-27, 6 runs each of "A chat full of GIFs scrolls while more arrive"):

| | before | now |
|---|---|---|
| runs that passed | 4 | 6 |
| players opened in the last step | 192 | 66 |
| looks at the chat's end that found it blank | 19 of 79 | 3 of 105 |

WebKitGTK 2.54.1 with GStreamer 1.28.7 can take the desktop app's page down
in a chat full of GIFs, in four ways. The stacks were read from stuck web
processes; each is a thread of the player and the page waiting for each
other.

- **A crash** pushing a frame that is a GL texture
  (`CoordinatedPlatformLayerBufferVideo::createBufferIfNeeded`). The wrapper
  sets `WEBKIT_GST_DISABLE_GL_SINK=1`, so frames come in plain memory.
- **A freeze without compositing.** With `WEBKIT_DISABLE_COMPOSITING_MODE=1`
  (what the wrapper set before) the player's thread waits in
  `triggerRepaint` until the page has painted the frame. The page waits for
  that thread when it pauses or seeks the video. A machine without GL
  composites nothing. Twelve GIFs played again and again froze such a page
  in 3 of 5 runs of 150 s, however the replay was done (a seek first, a
  later seek, the file loaded anew). So `watchLoops` does not replay where
  `(-webkit-transform-3d)` does not match, which is WebKit's own word for
  "no compositing": a GIF plays once and keeps its last picture.
- **A freeze from `loop`.** WebKit loops such a video with a seek that does
  not flush, from the start of its play on. The demuxer then waits for its
  own thread, which waits for room in a full queue. `looping` and
  `watchLoops` (`webKitGtk.ts`) play the video again from `ended` instead,
  with a stop of about 0.2 s between (measured on a busy machine).
- **A freeze closing a video** that has shown nothing yet, or that failed.
  The player's thread tells the page of the file's tracks
  (`handleStreamCollectionMessage`) and waits for it, holding a pad. The page
  closes the player at that moment (`tearDown`) and waits for the pad. Then
  both wait for ever. WebKit has no call that ends a player without this:
  `load()`, taking the `src` away and the garbage collector all lead there.
  WebKitGTK's own small browser freezes the same way without our app. The
  report is `docs/research/webkitgtk-video-close-freeze.md`.
  No moment before the first data is safe. Clocks of 10 s and 30 s closed it
  before, and two of nine forced runs with a 70 MB video froze (2026-12-23).
  Then a file that failed was closed about 10 ms after its `error`, and two of
  11 runs froze. So `letGo` (`mediaOpening.ts`) now does this:
  - A video with data, and no seek going on, is closed at once.
  - One that is still opening or seeking is put aside: without sound and out
    of the page. It is closed when its first data or the end of the seek
    comes.
  - One that failed, or that never shows anything, stays aside while the page
    lives. The page keeps hold of it, so the garbage collector does not close
    it.
  - Only when more than 8 are aside, the oldest is closed, and only if it has
    waited for more than 5 minutes. This could still freeze the page. For a
    short time there can be more than 8.

  A player kept aside costs about 13 MB of memory, 2 threads and 2 or 3 open
  files. This was measured with 42 of them and a video of 15.6 MB (2026-12-24).
  Eight cost about 105 MB.
  With this, 42 forced runs with a 70 MB video had no freeze (2026-12-24). 40 of
  them got to Send, the other two ended early in the test's own probe. In two of
  the 40 the file was still being prepared after 60 s, on a machine with much
  other work.
  Cameras are not part of this: they stop at once (`stopTracks`).
  Giving an element another `src` closes its old file the same way, where
  `letGo` never sees it. So a view that shows a video is keyed by its
  address: another file is another element. A file keeps the address it has
  while the page knows it (`hasAddress` in `outgoing.ts`), so a video just
  sent plays on when the network answers with its own copy.

Quitting closes every video at once and met the same freeze: the web process
stood for ten seconds after the app and ended with a core dump. On Linux the
window is now hidden first, the page lets go of its videos (`letGoOfAll`),
and the window closes once they are settled, after at most 2 s (`leaving` and
`quit` in `desktop/src/background.rs`). The networks are closed after that,
as before. A SIGTERM (the session ends) quits the same way; an app that stands
still ends 10 s after it.

Two other WebKit switches brought the crash within minutes when they were
tried with compositing and the GL sink, so the app does not set them:

- `WEBKIT_GST_ALLOW_PLAYBACK_OF_INVISIBLE_VIDEOS=1` (no suspending).
- `WEBKIT_GST_USE_PLAYBIN3=0` (the older playbin).

The UI half of the scenarios runs with Mesa's software GL
(`CRM_CHAT_MESA`, `integration/driver.mjs`), as WebKit composites nothing in
a plain Xvfb. "A chat full of GIFs scrolls while more arrive, and the page
never freezes" is the check; it needs luck to freeze, so one pass proves
little.

A round video message toggles on the `click` that ends a tap, not on the
pointer events (`tapTracker` in `web/src/roundVideo.ts`). Toggled on
`pointerdown` and `pointerup`, its taps stopped working in the desktop app
part way through a long session while every button still did. A press
while the page holds another button as pressed brings a `pointermove`, not
a `pointerdown` (the Pointer Events rule for a second button), and a
`click` still comes. A drag, a long press or a press on the ring still
does not toggle.

## Polls and quizzes

`crates/telegram/src/polls.rs`, `web/src/poll.ts` (the rules) and
`web/src/pollView.ts` (the views). A poll message (`messagePoll`) carries
its poll (`Message::poll`); its `text` stays the question, so quotes,
search and the chat list read as before.

- **The bubble**, as Telegram's: the question, "Anonymous poll", "Public
  poll", "Anonymous quiz" or "Quiz" ("Final results" once closed), the
  options in the order the poll gives (`option_order`; an option keeps
  TDLib's 0-based id, which `setPollAnswer` takes), and "N votes" ("N
  answers" for a quiz).
- **Voting.** Before the account votes, the options are radios: a tap votes
  at once (`setPollAnswer`). A multiple-answer poll has checkboxes and a
  Vote button. A vote on its way shows a spinner on its option until
  Telegram's counts come back; a refusal frees the options again.
- **Results.** Once voted, or closed, each option shows its share (TDLib's
  rounded `vote_percentage`), a bar against the most voted option, and a
  check on the account's choice. A quiz marks the right answer green and a
  wrong choice red, and shows its explanation under the options. A poll
  that hides its results until it closes shows only the choice.
- **Retract vote** (the message menu) takes the vote back (`setPollAnswer`
  with no options): a poll that allows it (`allows_revoting`), not a quiz,
  not closed. **Stop poll** (the account's own poll, where Telegram allows
  editing it) asks first, then `stopPoll`. A poll has no Edit.
- **Live.** Telegram's new counts, someone's vote and the closing come as
  `updateMessageContent` (`updatePoll` is for bots only), which carries the
  poll to the page (`Edited`'s `poll`) without marking the message edited.
  TDLib reloads the results of the open polls it holds now and then
  (more often while the account is online), so another's vote can take
  a minute to show.
- **Create poll** (the open chat's menu, in groups and Saved Messages:
  Telegram refuses polls in other private chats unless sent by a bot)
  asks for a question, two to ten options (a field for the next one
  appears as the last is typed in), anonymous voting, multiple answers
  and quiz mode (one right answer, which turns multiple answers off, and
  an optional explanation), and sends `inputMessagePoll`. The dialog goes
  at once and the poll shows on its way, as a sent message does; a
  refusal brings the dialog back with Telegram's reason.

Not done: who voted (`getPollVoters`, which the integration helper uses),
adding options to an open poll, media in a poll, closing times.

## Sending without sound and scheduled messages

`crates/telegram/src/schedule.rs`, `web/src/sendOptions.ts` (times and
words), `web/src/scheduled.ts` (state) and `web/src/schedule.ts` (views).

- **The Send button's menu**: a right click, or a long press on a phone
  (Android's WebView sends `contextmenu`), while there is text to send and
  no edit. "Send without sound" sends it with `disable_notification`; the
  message shows as any other. "Schedule message" opens a date and time
  picker, first at the next whole hour at least ten minutes away; its
  button says when ("Send today at 14:00"), and a time past, or more than
  a year on, is refused there. "Send when online" (a private chat whose
  user's last seen is shared, as Telegram requires) schedules
  `messageSchedulingStateSendWhenOnline`. Both are `messageSendOptions`'
  `scheduling_state`. A notice says when it goes.
- **Other sends.** The client takes the same options for media and albums
  (`Upload::options`); the page offers the menu on the text Send button
  only, as the record and attach buttons have no menu.
- **Scheduled messages never show in the thread**: a message with a
  scheduling state (`Message::scheduled`) is not `showable`, and the live
  `Message` and `Sent` events for one go to the list instead. A chat's row
  carries TDLib's `has_scheduled_messages` (`updateChatHasScheduledMessages`
  refreshes it), and while it is set the header has a Scheduled messages
  button.
- **The list** (`getChatScheduledMessages`), in the order they go out:
  each with its time ("Tomorrow at 09:00", "When online"), Send now
  (`editMessageSchedulingState` with no state), Reschedule (the picker;
  the new time shows at once) and Delete (`deleteMessages`). When
  Telegram sends one, at its time or now, it deletes the scheduled copy
  (`updateDeleteMessages`), which leaves the list, and the sent message
  arrives in the thread as a new one. A refused change reloads the list.

Not done: repeating scheduled messages (Premium), editing a scheduled
message's text, scheduling media from the page.

## Joining chats and links to them

`crates/telegram/src/join.rs`, `web/src/joinLink.ts` (the client's
answers) and `web/src/join.ts` (state, commands, views).

- **Join.** A group or channel opened without being in it (from search, a
  forward's "Forwarded from", a link) has Join in place of the composer,
  as in Telegram's apps: "Join channel", "Join group", or "Request to join"
  where the admins approve who joins (`join_by_request`). Whether the
  account is in a chat comes with a link's answer, and is asked
  (`membership`: `getSupergroup`'s status, `join_to_send_messages`,
  `join_by_request`; `getBasicGroup`'s) for a chat from search or a
  forward that is in no list of the account's (order "0"); chats in a
  list are the account's. A discussion group that lets anyone comment
  (`join_to_send_messages` off) keeps its composer. Join calls `joinChat`
  (`chatJoinResultSuccess`, `RequestSent`); joined, the composer (or a
  channel's "Replies are off") is back and the chat is in the list. A
  request says "Request sent"; a refusal says why (`join_error`: "This
  group is full.", "You are in too many groups and channels…"). Leaving is
  the chat menu's Leave group or Leave channel ("The open chat's menu").
- **Links open in the app**: a tap on a link (`ClickedLink`: a message's
  links and @mentions, the profile's Links tab) that is Telegram's
  (`t.me`, `telegram.me`, `telegram.dog`, `tg:`) goes to the client
  (`open_link`), which reads it (`parse_link`) and answers:
  - an invite link (`t.me/+HASH`, `t.me/joinchat/HASH`,
    `tg://join?invite=HASH`): `checkChatInviteLink`. A dialog shows the
    chat's photo (its small photo, the inline thumbnail until it loads),
    title, "Channel · 12 subscribers" or "Group · 3 members", description,
    whether the admins must approve, and Join channel, Join group,
    Request to join (`joinChatByInviteLink`), or Open when the account is
    in the chat already. Joined, the chat opens and is in the list;
  - a public username (`t.me/<name>`, `t.me/s/<name>`,
    `tg://resolve?domain=…`): `searchPublicChat`, the chat opens (a group
    or channel not joined as a preview, with Join; a user or bot their
    chat);
  - a post (`t.me/<name>/<post>`, in a forum topic `t.me/<name>/<topic>/<post>`,
    `t.me/c/<id>/<post>`, `tg://privatepost`): `getMessageLinkInfo`, the
    chat opens at the post, highlighted, as a found message does;
  - a link that leads nowhere says why: "This invite link is broken or has
    expired.", "Username @name not found.", "The message is not
    available.";
  - any other link (`t.me/addstickers/…`, a phone number's `t.me/+1555…`,
    a website) opens outside, as before (`External`), and so does any link
    when the client cannot answer.

The client also has `invite_link` (a chat's primary invite link, else a
new one) and `create_chat` (a private channel or supergroup), which the
integration helper uses for its test channel.

## Typing status

`crates/telegram/src/typing.rs`, `web/src/activity.ts` (state and words)
and `web/src/typing.ts` (sending and expiry).

- **Others'.** TDLib's `updateChatAction` becomes an `Activity` live event:
  the chat (a forum topic's or a post's comments' as their thread's id),
  who (`user:<id>`, as a message's author), their first name for a group
  (looked up when polled, never on TDLib's update loop), and what:
  typing, recording a voice or round video message, sending a photo,
  video, file or voice message, choosing a sticker, a location or a
  contact, playing a game, or `Cancel` (watching an emoji's animation
  counts as cancel). The page keeps who is doing what per chat, in the
  order they started; each goes on `Cancel` or 6 s without renewal.
- **Shown as in Telegram**: the open chat's header says it in place of
  "online" or the member count, in the accent colour ("typing…",
  "recording a voice message…"; in a group "Ann is typing…", "Ann and Bob
  are typing…", "Ann and 2 others are typing…"), and the chat's row says
  it in place of its last message (and its draft).
- **This account's**: `sendChatAction` (`chat_action`) while text is typed
  in the composer (not while editing a message), a voice message
  (`chatActionRecordingVoiceNote`) or a round video message
  (`chatActionRecordingVideoNote`) is recorded, or the sticker panel is
  open (`chatActionChoosingSticker`), in a forum topic as the topic's. A
  report stands 5 s; while it does nothing is sent again, and once it
  lapses it is renewed if that is still going on, so a steady typist sends
  one every 5 s. A pause in typing (the draft saved) stops the reports but
  cancels nothing: Telegram's "typing…" fades by itself. Once nothing is
  going on in that chat any more (the draft cleared or sent, the recording
  sent or cancelled, another chat opened) a report still standing is
  cancelled (`chatActionCancel`).
- **Ghost mode**: nothing is sent for a chat in ghost mode, not a report
  and not a cancel; a report made before ghost mode went on only lapses.

## Forum topics and comments

`crates/telegram/src/threads.rs`; `web/src/topics.ts` (state, live
updates, Back), `web/src/topicsView.ts` (the topic list, the comments bar,
a forum's row) and `web/src/topicSchema.ts`.

- **A thread is a chat.** A forum topic and a post's comments open as
  chats of their own, the chat's id with the thread after a `~`:
  `<forum>~t<topic>` (TDLib's `forum_topic_id`) and `<discussion
  group>~c<message>` (the group's copy of the post, which its comments
  answer). Every command takes such an id: the client reads the chat from
  it (`chat_tdlib_id`), and history, sending, drafts, typing, the in-chat
  search and read marks go to the thread: `getForumTopicHistory` and
  `getMessageThreadHistory` for its pages (older, around a message,
  newer), `topic_id` (`messageTopicForum`, `messageTopicThread`) for
  `sendMessage` (texts, media, albums, stickers), `setChatDraftMessage`,
  `sendChatAction` and `searchChatMessages`, and `viewMessages` with
  `messageSourceForumTopicHistory` or `messageSourceMessageThreadHistory`.
  The page's paging, jumps, composer, replies and read marks then work in
  a thread as in a chat. A thread has no pinned bar. "Go to first message"
  pages a topic back to its oldest message with something to show; in
  comments it is the post.
- **Messages carry their thread** (`thread`: `t5`, `c1048576`, from TDLib's
  `topic_id`): a live message also goes to its open topic or comments, and
  an edit, delete, reaction or send to a thread showing that message
  (`routeLive`). A reply to the thread's own first message (a topic's
  creation, the post's copy) quotes nothing, as in Telegram.
- **Forums.** A supergroup TDLib shows as topics (`view_as_topics`, the
  preview's `forum`; not one switched to "View as messages" in another
  app) opens to its topic list (`<forum>~topics`), not its merged
  messages: `getForumTopics`, 100 a page, the next as the list nears its
  end. A row has the topic's icon (its colour and initial; General's `#`),
  name, a lock when closed, its newest message with the author, the time,
  the unread count (grey when muted), `@` for unread mentions, a pin, or
  its draft. Pinned topics come first, then by newest message; a hidden
  General topic is left out. A topic opens its thread: the header names
  it with its forum under it ("· closed" when closed), and Back (on a wide
  screen too) goes to the topic list, whose Back leaves the forum. A jump
  into a forum (a search result, "Forwarded from", Show in chat) shows its
  merged messages, where the composer writes to General.
- **A forum's number.** Telegram keeps how far a forum is read apart from how
  far each topic is: reading the topics leaves TDLib's `unread_count` of the
  forum, and marking the forum read leaves the topics'
  (`integration/networks/examples/forum_read.rs` measures it). So
  `crates/telegram/src/forums.rs` counts a forum by its topics: asked of
  Telegram once for a forum with something unread (`getForumTopics`), then
  followed from TDLib's updates and kept in the account's folder. "Mark as
  read" on the forum reads every topic too, and the last topic read reads the
  forum. On the page `web/src/topicsHere.ts` keeps what was read on this
  device, also in ghost mode, and has the row say what its topics say once all
  of them are here. "Mark as read" of one topic is the button on its row. A
  topic with no sound of its own (`followsMute`) has its forum's grey badge.
- **Live topics.** A new message in a topic moves its row up with the
  message and counts it unread, unless the topic is open here and read (not
  in ghost mode); a topic the list lacks is asked for (`getForumTopic`).
  `updateForumTopicInfo` renames a topic or changes its icon or closed
  state (a `Topic` live event with `info`); `updateForumTopic` its pinned,
  muted and mention state (`state`): a topic read up to its newest message,
  here or elsewhere, has none unread (the update has no unread count: it is the
  one `forums.rs` keeps).
  Opening a topic outside ghost mode reads what it loads, as a chat does,
  and its count goes.
- **The chat list.** A forum's row names the topic of its newest message
  when the page knows the topic (its list was loaded, or TDLib sent its
  `updateForumTopicInfo`): "Plans · soon".
- **Comments.** A channel post carries its number of comments when the
  channel has a discussion group (`interaction_info.reply_info`, kept for
  channel posts only): a bar at the foot of the post says "N comments", or
  "Leave a comment". A tap asks Telegram for the thread (`getMessageThread`:
  the discussion group and its copy of the post) and opens it, titled
  "Comments" with their number under it; the group is opened in TDLib
  (`openChat`), which then gets its new messages also for an account not
  in it. The post shows on top (the
  thread's first messages, as the channel's post rather than "Forwarded
  from") once the history reaches it; the comments page as a chat's. The
  composer comments in the thread (`sendMessage` in the discussion group,
  `messageTopicThread`). Back returns to the channel at the post,
  highlighted. A post's count updates live (`updateMessageInteractionInfo`,
  the `Reactions` event's `comments`), and the open thread's header with
  it. In the discussion group itself, comments show as replies to the
  post's copy, as before.
- **Ghost mode** on a forum, a discussion group or a channel covers its
  topics and comments; "Only in this chat" in a topic covers that topic.
- Not done: custom emoji topic icons, creating, editing, closing or
  pinning topics, and a topic's own pinned messages. A poll (`polls.rs`)
  goes to the chat, not the open topic, and so does a media message the
  outbox sends again after a reload (it does not keep the thread).

## Checks

- Unit and scene tests: `crates/telegram` (reply, forward, album and
  reaction parsing; kept edits and deletes; search paging; stickers;
  paging back to the first message, flood waits and the pace, in
  `backfill.rs`) and `web/src/features.test.ts` (reply, edit, delete,
  reactions, forwarding, jumping and paging forward, the chat list's
  changes, ghost mode, live edits and deletes, albums, stickers, saving on
  Android, going to the first message and its popup, the background
  download's setting, and the views). Polls: `polls.rs` (a poll's
  counts, order, quiz and retracting; a new poll's checks) and
  `web/src/poll.test.ts` (voting, ticks and Vote, Retract vote, Stop poll,
  Create poll, live counts, the bubble). Sending options: `schedule.rs`
  (send options, scheduling states, the list's order) and
  `web/src/schedule.test.ts` (the Send menu, silent and scheduled sends,
  the picker, the list's Send now, Reschedule and Delete, live scheduled
  messages kept out of the thread). Search by sender, Details and
  Deleted messages: `history.rs` (the remembered messages outlast a
  restart, per-account limits, a downloaded file linked and moved into
  `kept/` on a delete, one never downloaded dropped, leftover links
  removed at start, the list's order), `details.rs` (Telegram's message
  numbers, the JSON the page reads), `search.rs` (the sender filter) and
  `web/src/messageTools.test.ts` ("Messages from" with and without
  words, the member picker, the menu's items, the Details dialog and its
  Copy link and Copy ID, a deleted message's details, the Deleted
  messages list, its row's jump, its kept pictures and Clear). Joining
  and typing status: `join.rs` (every form of an invite, username and
  post link, and links that are not the app's; membership; Telegram's
  errors; an invite's preview), `typing.rs` (TDLib's actions to the
  page's and back, a topic's activity, the event's JSON),
  `web/src/join.test.ts` (which links open in the app, Join and its
  results, a membership asked only for a chat in no list, the invite
  dialog's Join, Request to join and Open, a post link, Back) and
  `web/src/typing.test.ts` (activity shown, renewed, cancelled and
  expired, Telegram's words, the header and row, reports renewed after
  5 s and cancelled, recording, another chat opened, ghost mode). Forum
  topics and comments: `threads.rs` (thread ids and their TDLib topic and
  read source, a topic row from TDLib's, the topic cursor, a post's
  comments and a message's thread, no quote of the thread's first
  message, the post on top as the channel's, the `Topic` event's JSON) and
  `web/src/topics.test.ts` (a forum opens to its topics and pages them, a
  topic opens, reads, sends into the topic and goes Back to the topics;
  ghost mode reads nothing; live messages reach the open topic and their
  rows, renames, reads elsewhere and new topics; a post's comments open,
  comment, count live and go Back to the post; the topic list, a topic's
  header and the comments bar as shown).
- Dead connections: `integration/stale-connections.sh` (how to run it is
  in the script) times a voice message sent over connections dropped
  without a word, with the account offline, online, or after reconnecting.
- Live: `nix run .#integration-test-features` runs `integration/features.mjs`
  against real Telegram in each shell: account A in the page, account B
  played by the helper (`peer-do reply|edit|delete|react|album|pack-sticker|custom-emoji|forward-post|receipt`,
  and `a-chat`, which reads how A's chat with B stands in Telegram).
  `peer-do forward-post <channels>` forwards a public channel's post from
  a while back (about its 20th newest with text; a channel B has not
  joined, the next one when it refuses forwards) and prints
  `peer-do: forward-post message=… a-member=… title=…`. A's side:
  `peer-do a-save [marker]` saves B's newest message (with the marker) to
  Saved Messages and prints A's id for it; `peer-do a-forward <marker>`
  forwards it back into the chat with B and prints the copy's id and its
  origin (`Hidden` while B hides their account in forwards).
  `peer-send <kind> <file> [self-destruct seconds, or -] [duration]` prints
  B's id for the message (`peer-send: id …`), and `peer-do played <id>
  [wait seconds]` says whether A has played that voice or round video
  message (Telegram's `is_listened`, `is_viewed`). `peer-do auto-delete
  [seconds] [wait seconds]` prints B's auto-delete timer for the chat
  (`peer-do: auto-delete seconds=…`) once B's TDLib is up to date, waiting
  for it to be `seconds`; `peer-do a-restore` also turns off a timer a run
  left on A's chat with B. `peer-do first-id [max seconds]` pages A's chat
  with B back to its start with `messages` (getChatHistory, as the thread
  pages on scroll, not `backfill.rs`), a line every ten pages
  (`peer-do: first-id paged …`), and prints `peer-do: first-id id=…
  shown=… kind=… date=… messages=… pages=… seconds=… text=…`: A's id for
  the chat's first message and for the first one the page shows (with
  text or media), and that one's text as JSON. Polls and scheduled
  messages (`integration/desktop/src/polls_schedule.rs`): `peer-do poll
  <marker> [quiz]` (B sends a public poll, or a quiz with Green right, to
  its Saved Messages and forwards it to A), `poll-voters <marker>
  <option>[:absent]` (whether A voted for that option, `getPollVoters`,
  waiting up to 60 s), `poll-vote <marker> <option>` (B votes),
  `poll-clean <marker>` (deletes the run's polls: B's, the forwards, A's
  in Saved Messages), `scheduled <marker> [absent]` (A's scheduled
  message with the marker in the chat with B: `found=… date=… online=…`),
  `unschedule <marker>` (deletes them) and `has <marker> [absent]`
  (whether B has A's message with the marker). `peer-do delete-id <id>`
  deletes B's message `id` (as `peer-send` printed it) for both;
  `peer-do group-send <text>` (prints `peer-do: group-send id=…`) and
  `peer-do group-delete <marker>` are B's in the shared group "crm-chat
  test group". Joining and typing status
  (`integration/desktop/src/join_typing.rs`): `peer-do typing [seconds]
  [typing|voice|video|sticker]` (B reports it in the chat with A every 4 s,
  20 s by default, then cancels), `a-typing [seconds] [want]` (B watches
  what A reports: `peer-do: a-typing listening`, then `peer-do: a-typing
  seen=Typing,…` or `none`), `public-link <channels>` (B sends A links to
  the first public channel A is not in and to one of its posts: `chat=…
  a-member=… post=… link=… post-link=… title=…`), `invite-link` (B's own
  private channel "crm-chat join test", created once and kept, whose
  invite link B sends A: `chat=… a-member=… created=… title=…`, never the
  link), `a-member <link | invite>` (whether A is in that chat, or in B's
  test channel) and `a-leave <link | invite>` (A leaves it, the steps'
  cleanup). Forum topics and comments
  (`integration/desktop/src/threads.rs`; fixtures made once and kept):
  `peer-do forum-fixture` (B's forum "crm-chat test forum" with its topic
  "crm-chat topic", created the first time, and A in it, added by B or by
  its invite link: `forum=… topic=… created=… a-member=… title=…`),
  `forum-send <marker>` (B writes in that topic: `id=…`), `forum-has
  <marker>` (whether A's message is in the topic for B, and in General:
  `topic=… general=…`), `comments-fixture` (the channel "crm-chat test
  channel", B's or else A's, created by B when neither has one, its
  discussion group "crm-chat test discussion" created and linked by the
  channel's owner when it has none, and A subscribed: `channel=… group=…
  owner=a|b created=… linked=… a-member=… title=…`), `comments-post
  <marker>` (the owner posts: `id=…`) and `comments-has <post> <marker>`
  (whether that comment is under the post: `found=… count=…`).
  `CRM_CHAT_SHELLS` picks the
  shells (web and desktop by default; android on a device or Waydroid).
  `CRM_CHAT_ONLY=messages,composer,voice,player,emoji,chatlist,stickers,profile,profiletabs,ghost,roundghost,videoplayer,roundviewer,zoom,chatactions,playerseek,showinchat,forwardnav,buildline,firstmessage,backfill,polls,schedule,sender,details,deleted,join,typing,topics,comments`
  runs some steps only; each of these runs on its own:
  - `topics`: B's test forum (`forum-fixture`) is found by its name and
    opens to its topic list (the topic and General, no message field). B
    writes in the topic and its row shows the message; the topic opens as
    its own thread, named in the header, with B's message. A's message
    goes into the topic for B and not into General; B's next one shows in
    the open topic live. Back goes to the topic list, Back again leaves
    the forum. Each run leaves three messages in the topic;
  - `comments`: the channel's owner posts (`comments-post`); in A's
    channel the post says "Leave a comment", which opens "Comments" with
    the post on top. A comments, B's side finds the comment under the
    post (`comments-has`), Back returns to the channel at the post,
    highlighted, and its bar reads "1 comment" (live). Each run leaves a
    post and a comment;
  - `join`: B sends links to a public channel (the first of
    `CRM_CHAT_CHANNELS` A is not in) and one of its posts. The channel's
    link opens it in the app, with Join channel in place of "Replies are
    off" and no message field; Join channel joins (Join goes, "Replies are
    off" shows, the channel is in the list, A's own session says A is in
    it), and the menu's Leave channel leaves it. The post's link opens the
    channel at the post, highlighted. B's invite link to its test channel
    shows a dialog with its title and "Channel · N subscribers"; its Join
    channel joins and opens it, and Leave channel leaves it. A broken
    invite link says "This invite link is broken or has expired." and the
    chat with B stays open. A ends in no chat it joined (the helper leaves
    for it when the page could not); B's test channel stays;
  - `typing`: B types for 20 s: the header says "typing…" (and B's row,
    where the list shows), and it goes once B stops; B records a voice
    message: "recording a voice message…". A types for 12 s: B sees
    `Typing`. In ghost mode A types and B sees nothing at all. Where the
    shell has a test microphone (the web), A records a voice message,
    held and locked, and B sees `RecordingVoice`; it is cancelled, not
    sent. Each run adds no messages to the chat;
  - `sender`: in the test group B and A each send a message with one
    marker. B's message's menu has "Messages from <B>": the search shows
    "from:", counts B's messages without words, goes to the newest (the
    marker message), and up to five results are all B's; the marker then
    finds only B's message ("1 of 1"), and with "from:" taken off both
    ("1 of 2"). The search's "Search by member" finds B by the first three
    letters of their name, and choosing B finds B's messages. Each run
    leaves both messages in the group;
  - `details`: B's text's Details answer from Telegram with the time to
    the second ("12 Dec 2026, 14:03:27"), the message, sender and chat
    ids, and no Copy link (a private chat); Copy ID (the run says whether
    the shell let it copy). A photo B sends shows its size, `image/jpeg`
    and its dimensions. The test group's newest message says whether it
    has a link (a supergroup's has);
  - `deleted`: B sends a text and a photo, A's page downloads the photo,
    and B deletes both: both stay in the thread marked deleted, the photo
    still showing its picture. The chat menu's Deleted messages lists
    both, the photo's row loading its kept file; the text's row closes the
    list and shows the message highlighted. B sends another text, the run
    waits 40 s (the remembered messages are written within 35 s), restarts
    the shell, and B deletes it before A opens the chat: once opened, it is
    there, marked deleted. Clear asks first, empties the list, and the
    copies leave the thread;
  - `polls`: B forwards a public poll it sent to its Saved Messages;
    here it reads "Public poll" with three options to tap. A taps Green:
    the shares show (Green 100 %, the vote), "1 vote", and B reads A as
    Green's voter. B votes Blue: "2 votes" and 50 % each show here live.
    Retract vote (the menu, which has no Edit) brings the options back
    and B no longer reads A's vote. A quiz B forwards: Red, wrong, is
    marked wrong and Green right, the explanation shows, and the menu has
    no Retract vote. In Saved Messages, Create poll with two options
    (typing the second adds a third field) and multiple answers: the poll
    shows, two ticks and Vote count 100 % each, and Stop poll asks, then
    "Final results". The run's polls are deleted at the end;
  - `schedule`: a right click (a long press on Android) on Send offers
    Send without sound and Schedule message (and Send when online when
    B's last seen shows); sent without sound, the message shows, is
    delivered, and B has it (whether B was notified cannot be read
    back). Scheduled at the picker's first time ("Send today at …"),
    Telegram has it 10 to 70 minutes on, the thread and B do not, and
    the header shows Scheduled messages. Its list shows the time;
    Reschedule a day on shows at once and Telegram has it a day later;
    Send now takes it off the list, into the thread and to B. A second
    one, deleted from the list, is gone from Telegram and never reaches
    B. Send when online, where offered, is noted (it goes once B's
    session is online). Scheduled messages the run leaves are deleted;
  - `composer`: Enter sends and keeps the message field focused and empty,
    also once Telegram has the message (on Android after the Send button
    too);
  - `player`: B sends three 8 s voice messages and an 8 s round video; a
    second voice message stops the first, the round video stops a voice
    message and a voice message the round video, the bar's Next and
    Previous step between voice messages, and one plays on into the next
    when it ends, the newest having no next;
  - `profile`: the Media and Links tabs, Saved Messages' chats, choosing
    one and "Show all saved messages";
  - `profiletabs`: the Files tab lists a document B sent, the Voice tab
    lists voice messages and one plays from there; on Android the phone's
    Back closes the profile and leaves the chat open;
  - `ghost` and `roundghost`: a voice message and a round video message
    played here in ghost mode stay unplayed for B; outside it B sees them
    played and their dot goes. Settings are in the list's menu, so on a
    phone these go back to the list for it;
  - `videoplayer`: B sends a 20 s video; in the viewer it has Play or Pause
    and Seek, Pause holds it still and Play goes on, and the seek handle
    dragged to 40 % and then 75 % moves `currentTime` there while it is
    still held (sampled before the pointer is let go: the mouse, a finger
    on Android); let go, it plays on from there;
  - `roundviewer`: B sends a 12 s round video; played in the chat for 2.5 s
    and opened with its menu's Open full screen, it goes on from the
    circle's time (not 0) while the chat's circle shows its still; "Video
    message controls" lie below the circle's box, inside the screen, and
    their Pause is what a tap there hits and pauses it;
  - `zoom`: B sends a photo; in the viewer a two-finger pinch (web and
    Android, DevTools touch events) scales the stage past 1.5× while
    `visualViewport.scale` stays 1; a double tap (Android) or double click
    zooms to 2.5× and back; Ctrl and the wheel (web, desktop) zoom in and
    out. When the automation cannot send Ctrl+wheel (WebKitWebDriver
    without wheel input, or no Ctrl on it) the run says so and a page
    `WheelEvent` stands in; if plain wheels reach the page and Ctrl+wheel
    does not, that fails. Closed, the page is at scale 1 and the chat and
    composer have the same place and width as before (on a phone the chat
    fills the screen);
  - `chatactions`: Call shows "Calls are not supported in this app yet" and
    nothing else (no dialog, message or page error; on Android the app
    stays in front), and the notice goes by itself; Auto-delete set to 1
    day shows at once, B's side reads 86400 s, the menu marks only 1 day;
    Off again reads 0 for B. A failure still turns the timer off (through
    `a-restore`). Delete chat and Log out are not run on the shared
    accounts;
  - `playerseek`: B sends a 30 s voice message; playing, the player bar's
    Seek dragged to 40 % and then 75 % (the mouse, a finger on Android)
    moves it there while still held, and 1.5 s later it is still there
    (the player's own reports, not only the page's seek); the bar's
    "Voice message · 0:12 / 0:30" follows; let go, it plays on;
  - `showinchat`: B sends a document, a voice message, a link and a photo,
    then one 60-line message so they are out of view at the newest. The
    viewer opened in the chat, the Files, Voice and Links tabs' rows, and
    the viewer opened from the Media tab each have Show in chat: what
    covers the chat (the viewer, the profile, both) closes and the thread
    shows that message highlighted (`.tg-jumped`) and in view. The run
    says whether each was out of view before;
  - `forwardnav`: B forwards a public channel's post; its Forwarded from
    (a button, "Go to the original message from …") opens the channel at
    the post, highlighted, read-only ("Replies are off", no message field;
    the run says whether A is in the channel). A saves B's message, behind
    a 60-line one, to Saved Messages: there the copy's Forwarded from opens
    the chat with B at it, highlighted. A forwards B's message back to B:
    B hides their account in forwards, so its Forwarded from says "The
    account was hidden by the user" and the chat stays open (were B's
    forwards not hidden, the run says so and checks it opens B's chat
    instead). Ends on the chat with B at its newest. Each run adds a copy
    to A's Saved Messages and a forward to the chat;
  - `buildline`: the list's menu ends with a line labelled Build reading
    "crm-chat …" (the run notes whether it is version · commit · date),
    and nothing in it is called "More" or "About this build";
  - `firstmessage`: the helper's `first-id` says which message is the
    chat's first. In ghost mode B sends a message; the chat menu's Go to
    first message then shows that first message highlighted, in view, at
    the thread's top (nothing older loads), with the thread's Go to first
    message and Scroll to newest messages buttons. A page in the shell
    watches for the popup (a `MutationObserver`, so a short one is not
    missed): when it shows it must count "Loading messages… N of about
    M" and have its bar and Cancel; the run says when it showed, how long
    it stayed and how N went, or that none showed (the history was on the
    device already; a load of 8 s or more without one fails). B still
    sees its message unread. Where the shell's files can be read, the
    client's `backfill/` record of the chat is complete from that first
    message. Scrolled down, the thread pages forward (more than 45
    messages pass, past the first load's 41). Back at the newest, a second
    Go to first message shows no popup (its time is printed), nor does the
    thread's own button once scrolled up. Ends at the newest, ghost mode
    off; a load still running is cancelled. The shells start with an empty
    database, so the first load pages the whole chat from Telegram:
    minutes for a long one (`CRM_CHAT_FIRST_WAIT_S`, 900 by default, for
    the helper and the page each; progress is printed every 30 s);
  - `backfill`: Settings' "Download all chats in the background" on, its
    line counts "Downloaded N of M chats" (or "All M chats downloaded")
    within 60 s, and the count goes up within `CRM_CHAT_BACKFILL_WAIT_S`
    (180 by default), or, while one long chat is downloaded, the client's
    record of it grows (the run says which; chat names are left out of the
    log). Switched off, the line goes, and the client's records do not
    change for 20 s from 5 s after. It is switched off however the step
    ends (closing the shell stops it too, also when the run's time is up).
    Run after `firstmessage`, the chat with B is complete already, so the
    count moves sooner. Where the files cannot be read (run-as is refused
    on Waydroid) only Settings shows that it stopped.

  The run's limit (`CRM_CHAT_LIMIT_S`, 1500 s) grows by twice
  `CRM_CHAT_FIRST_WAIT_S` with `firstmessage` and by
  `CRM_CHAT_BACKFILL_WAIT_S` and 2 minutes with `backfill`.

  The driver's inputs for these (`integration/driver.mjs`): `pointer(kind)`
  (`mouse` or `touch`) presses, moves and lifts step by step so a scenario can look
  at the page while it is held (touch through DevTools, so web and Android;
  WebDriver actions on the desktop, mouse only), `pinch` (two touch points),
  `wheelAt` (with Ctrl: DevTools' keyboard, or WebDriver's key and wheel
  sources) and `dblclickAt`. `backfillRecords()` reads the client's
  `backfill/<chat>.json` records: from the Origin Private File System
  (web), the app's data directory (desktop), or with run-as (Android; null
  where it is refused).
- `nix run .#integration-test-media` (`integration/media.mjs`) checks in the
  desktop app that a document's Download, a big document's (with its
  Downloading ring) and the viewer's Save land whole in the XDG Downloads
  folder and the notice says "Saved to …".
