# One network contract, one scenario list, two test halves

Status: being designed (decisions below are settled; open questions are
listed at the end).

## Goal

1. One Rust trait every network implements: the ones we have (Telegram,
   WhatsApp, Messenger, Instagram, TikTok, Discord) and any added later.
2. The behaviour the app promises, written once as plain-text scenarios,
   including what no test covers today: unread counts, read on another
   device, read receipts, push and notifications (per chat, last messages,
   cleared when read), catch-up after offline, muted chats, groups.
3. One integration test in two halves that run the same scenarios:
   - **UI half:** the real shell and page, with a mock network behind the
     trait.
   - **Network half:** each real network through the trait, no UI.

## Where things stand (2026-12-19)

- No trait. WhatsApp, Messenger, Instagram and TikTok each have a
  `page::Accounts` with the same method names by convention; Telegram's
  `Client` differs (API credentials, many more methods); Discord has no
  crate-level layer (its page API is the Tauri commands in
  `desktop/src/discord.rs`). The contract is prose in
  `desktop/src/networks.rs`. Android push reaches three networks through a
  string-matching macro (`with_accounts!`, `desktop/src/push.rs`).
- Scenarios exist for Telegram only (`integration/qr-login.mjs`,
  `media.mjs`, `features.mjs`), driven through the UI against a real
  second account. The other networks have hand-run Rust examples with
  different coverage. Nothing checks unread counts (except Instagram's
  `instagram_read_check`), read on another device, notifications, catch-up
  after offline, muted chats or groups. Example of what slipped through:
  Messenger's encrypted chats always report 0 unread
  (`crates/messenger/src/kept.rs`, `chat_list`), so neither the chat list
  nor push notifications show them.

## Decisions

1. **The trait is the one seam.** The shells (desktop, Android) reach every
   network only through the trait (`dyn` network). The UI half runs the
   real shell with a scripted mock network that implements the same trait
   and plays the other person. The network half calls the trait directly
   with two real test accounts. So the page, the IPC, the shell's Rust glue
   (dispatch, Android push and notifications) are all under the UI half;
   the website's page runs on the same mock (see "The web shell").
2. **A core trait plus capability traits.** Every network implements the
   core (accounts, chat list, history, live updates, send, mark read,
   react, files, connection, push). Features only some networks have
   (edit, forward, polls, search, stickers, scheduling, …) are traits of
   their own that a network hands out through accessors such as
   `fn edits(&self) -> Option<&dyn Edits>`. What a network supports comes
   from the types; the page's feature list (`featuresOf` in
   `web/src/networks.ts`, kept by hand today) is generated from them. The
   mock implements every capability (as Telegram, "What a pose offers"), so the
   UI half covers every feature.
3. **Scenarios are Gherkin `.feature` files** in one folder: plain English
   Given/When/Then. The network half runs them in Rust (cucumber-rs)
   against the trait with two real accounts; the UI half runs them in Node
   on `integration/driver.mjs` against the shell with the mock. Each step
   is bound in both halves, and a check fails the build when a step lacks a
   binding in either, so the halves cannot drift.
4. **The shared list is behaviour seen through the network** (messages,
   unread, read receipts, notifications, reconnect, …) and runs in both
   halves. A scenario that needs a capability is tagged
   `@needs:<capability>` and is skipped, and reported as skipped, on a
   network without it. Pure presentation (photo zoom, player seek, the
   composer keeping focus, Android Back) is a separate UI-only suite, also
   run on the mock, outside the shared list.
5. **Login is one state machine in the core trait.** `begin_login(id,
   method)` and `submit(id, input)` answer an `AuthStep`: a QR link, a code
   wanted, a password wanted, a web page to open, an emoji to pick on the
   phone (Google Messages), or done. The shell's
   login window (Messenger, Instagram, TikTok) is only how it answers "open
   this page": `finish_window(id, cookies, identity)`. Telegram's API id
   and hash are given once when its network is built, so every login call
   has the same shape. The mock walks the same states, so the UI half
   covers every kind of login.
6. **Push and notifications are in the core trait**, three methods:
   - `set_push_address(id, address)`;
   - `pushed(id, payload) -> Vec<NoticeGroup>`: from the push alone,
     without connecting, possibly empty (Telegram through TDLib, Instagram
     from its payload, today);
   - `notices(id) -> Vec<NoticeGroup>`: the whole truth once caught up:
     which chats show a notification, with their last unread messages;
     any notification not in it comes down.

   `notices` has a default made from the unread chats and their history
   (`crates/network/src/notices.rs`), which Telegram overrides with TDLib's
   notification groups. Notification scenarios assert on `NoticeGroup`s in
   the network half and on Android's notifications in the UI half.
7. **Steps reach the other person (B) through one `Peer` interface**:
   send, reply, edit, delete, react, read, type, go offline, push to A, and
   what B saw (receipts, delivered text). In the network half B is the
   second real test account through the same trait. In the UI half B is the
   mock's other side: a `mock-network` crate built only into test builds
   (a cargo feature), keeping its state on disk so restart scenarios work,
   driven by the Node runner over a test-only localhost control port
   (forwarded over adb on Android).
8. **A third actor, "A elsewhere"**: account A on another device, for
   read elsewhere, sent elsewhere, notifications coming down. In the network
   half it is a second saved session of test account A (a second TDLib
   database, second cookies, a second linked WhatsApp device), kept with
   the other test secrets. Where a network cannot hold two sessions, those
   scenarios are tagged `@needs:second-session` and skipped (reported).
9. **Web Push is Rust only; the Kotlin code goes.** The receiver (Mozilla's
   push service, as Sunup uses it) and the decryption (`aesgcm` and
   `aes128gcm`) are Rust. The network-half harness registers A's push
   address with its own receiver, takes A offline, lets B send, then
   decrypts the push and asserts on `pushed(A, payload)`, `notices(A)` and
   the time it took. On Android the app's keys and decryption move to Rust
   too: the UnifiedPush `KeyManager` in Kotlin only hands the sealed push
   and the key calls to Rust over JNI, and `integration/push-probe`
   (Kotlin) is removed. One decryption, tested once. The aim is no Kotlin of
   our own beyond what Android requires. On the phone the distributor stays
   the patched Sunup (github.com/nickcomua/sunup) for now.
10. **When each half runs.** The UI half (mock: no accounts, no network)
    runs in `nix flake check`, on the web and desktop shells, headless, so
    every change and every PR goes through it. The network half (real
    accounts, secrets, rate limits) is a manual app,
    `nix run .#integration-test-networks` (`CRM_CHAT_NETWORKS=messenger,…`
    picks networks), run before merging a change to a network crate, with
    its result noted in the PR. The Android UI half runs when a device is
    attached (opt-in, as today).
11. **All of it, in parallel where the work allows.** First the contract
    (the trait with its capabilities, and the scenario list), since
    everything else builds on it. Then, side by side: the mock network and
    the UI half; each network moved onto the trait with its network half
    passing (Messenger, with its encrypted-chat unread fix, Instagram,
    WhatsApp, TikTok, Discord, Telegram); push in Rust. Last, one
    dispatcher over `dyn` network replaces the per-network Tauri commands,
    `with_accounts!` and the JNI push branches.

## Open questions

- How scenarios are written so both halves run them.
- Login in the trait (QR inside the crate vs a login window in the shell;
  Telegram's API credentials).
- Push and notifications in the trait.
- Where the mock lives and how a test scripts it.

## The trait (as built)

`crates/network` (package `crm-chat-network`, a workspace member). No
network, shell or page uses it yet; the migration (decision 11) is next.

### Layout

- `lib.rs`: `Network`, the core trait, and `MaybeSendSync`.
- `capabilities.rs`: one trait per optional feature.
- `vocabulary.rs`: `Capabilities` and the capability names.
- `login.rs`: `LoginMethod`, `LoginInput`, `LoginPage`, `WindowLogin`
  (with `WindowCookie` and `BrowserIdentity`).
- `notices.rs`: notifications made from the chat list, moved from
  `desktop/src/notices.rs` with its tests (`group_of`, `unread`, `group`,
  `incoming`, `from_chats`, `caught_up`, `after_catching_up`).
- `error.rs`: `Error` and `Result`.
- `peer.rs` (feature `testing`, also built in the crate's own tests):
  `Peer`, `Conversation`, `PeerView`, and `AccountPeer`, the network half's
  peer over a second `Network`.
- `testing.rs` (feature `testing`, also built in the crate's own tests):
  `Bare`, an in-memory core, and `Everything`, which has every capability.
  They show the traits work as `dyn`, and the shell dispatcher's tests use
  them. They are not the mock network.
- `testing.rs` (crate tests, and feature `testing`): `Bare`, an in-memory
  core, and `Everything`, which has every capability. They show the traits
  work as `dyn`, and the network half's runner checks itself on
  `Everything`. They are not the mock network.

### The network half

- `integration/networks` (`crm-chat-integration-networks`): a cucumber
  runner over `scenarios/*.feature` (not `ui-only/`). Every step goes to
  one dispatcher, which matches it against the bindings of
  `scenarios/STEPS.md` (`src/steps/`); a step that matches none, or more
  than one, fails. `tests/coverage.rs` checks that offline, in
  `nix flake check`. A scenario whose `@needs:` the run lacks is skipped and
  listed. The test accounts' layout and `network-half.json` are documented
  in `src/config.rs`; `src/registry.rs` lists the networks (`self-test`,
  `Everything`, and the network crates on the trait: `instagram`,
  `whatsapp`, `tiktok`, `discord`, `messenger`, `telegram`). A saved
  account directory (`a/`, `b/`) holds one account, so the registry builds
  a network crate whose `Accounts` keep one account per subdirectory on a
  private temporary root linking to it (`accounts_root`). Telegram is
  different: TDLib's receiver is one per process, so all its test accounts
  share one `Client` on such a root, each a `crm_chat_telegram::Telegram`
  built with `Telegram::accounts` that restores and closes its own account
  alone. Run it with `nix run .#integration-test-networks`.
- Groups the scenarios need (`A and B are in the group "Test group"`)
  that `network-half.json` does not alias, and that A has none of by that
  title, the run makes through `GroupAdmin` with A and B (and the stranger
  C when the network refuses a group of two), titled `Test group
  (crm-chat <nonce>)`, the first time a scenario asks
  (`src/groups.rs`). When the network's runs end, whatever they did, B
  leaves each made group and A deletes it (or leaves it, where the network
  cannot delete groups); a group left up is reported and fails the run.
  Before making one, groups an earlier run left behind (titled so) are
  taken down. Forums and channels are not made.
- `crates/webpush` (`crm-chat-webpush`): Web Push keys, `aesgcm` and
  `aes128gcm` decryption (and encryption, for tests), and, with feature
  `receiver`, a client of Mozilla's autopush that registers addresses and
  takes pushes. Its fixed vectors come from an independent Node sender
  (`tests/vectors.mjs`) checked against RFC 8291's example.

### Async and `dyn`

The crate uses `async-trait`, which was already in `Cargo.lock`. Every
method returns a boxed future, so `Arc<dyn Network>` and `&dyn Edits` work.
Native async functions in traits are not dyn-compatible, so they are not
used. On native targets the futures are `Send`, and `MaybeSendSync` (a
supertrait of every trait) means `Send + Sync`, which Tauri and tokio need.
On `target_os = "emscripten"` (the Telegram browser build, which has one
thread and non-`Send` futures, see `crates/telegram/src/rt.rs`) the traits
are `async_trait(?Send)` and `MaybeSendSync` asks nothing. Each trait and
each implementation carries both `cfg_attr` lines. The crate re-exports
`async_trait`. It has no runtime dependency: `notices::caught_up` takes the
caller's `sleep`. Checked: the crate builds natively and for
`wasm32-unknown-unknown`. The emscripten cfg has not been compiled, because
the dev shell has no emscripten std.

### Errors

`Error` wraps the text the page shows. It serialises as the bare string,
so the page sees what it saw before. `From<String>` and `From<&str>` let `?`
convert a network crate's `String` errors, so migrating is mechanical.
`From<Error> for String` lets the shells keep answering strings. It is a
type rather than `String` so that kinds the tests or a dispatcher need
(unknown account, logged out) can be added later without changing any
signature. `Error::unsupported(name)` is the only kind so far.

### The core trait

`Network`. Construction is outside the trait: Telegram's API id and hash
are given when it is built. Every account method takes `id` first.

- Identity: `network() -> crm_chat_core::Network`.
- Accounts: `restore`, `close`, `logout`, `load_account`.
- Login: `begin_login(id, LoginMethod {Qr | Phone{phone} | Window})`,
  `submit(id, LoginInput {Code | Password})`, `poll(id)`, all answering
  `AuthStep`. Then `login_page() -> Option<LoginPage>` (default `None`) and
  `finish_window(id, WindowLogin) -> Option<AuthStep>` (default error).
  A window login may go on without its window: `finish_window` then answers
  `AuthStep::Emoji { id, emoji }` (`""` until the phone has answered), the
  shell closes the window, and `poll` says the rest. `logs_in_again(id,
  account)` (default nothing), before `begin_login`, says which account the
  person logs in again for: a network that cannot tell the user of an old
  session takes their word.
- State: `connection`, `network_changed` (default `Ok`), and `try_again(id)`
  (default `Ok`): the person wants the account connected now, or did what
  the network asked on its own site.
  - `Connection::ActionRequired`: the network wants the person first (a
    checkpoint, a consent page, a verification). The account is paused, not
    logged out. `LiveEvent::Trouble {text, page}` says why and carries the
    network's own page to open; an empty text takes it back. A network that
    needs the state keeps its pauses with `crm_chat_network::pace`.
- Chats: `chat_previews`, `messages(id, chat_id, before)` (oldest first),
  `updates(id, first)`. A row also says what holds for that chat alone:
  `bot`, and `mute_for_good` where `Mute::mute_for` refuses it.
- Sending and reading: `send_message(id, chat_id, text, reply_to,
  &SendOptions)`, `mark_read`, `react`, `set_draft`, and `message_actions`.
  The default `message_actions` is derived from the capabilities.
- Files: `file`, `file_path`, `upload_part`, `upload_abort`, `send_media`,
  and `sendable() -> &[MediaKind]`. The default is photo, video, GIF,
  audio and document.
- Push: `set_push_address`, `pushed(id, payload)` (default empty), and
  `notices(id)`. The default `notices` is `notices::from_chats`: unread,
  not muted, not Saved, the last 5 incoming oldest first, the FNV group key,
  and the preview line as a fallback. Also `reply_from_notice(id, chat_id,
  text)` and `read_from_notice(id, chat_id)` (default: send, then mark the
  newest 20 incoming read, as `desktop/src/push.rs` does), and
  `catch_up_grace()` (default 800 ms; WhatsApp's is 2.5 s).
- Behaviours: `pushes()`, `sends_silently()`, `ghost()` (all default
  `false`).
- `capabilities() -> Capabilities` (default `Capabilities::of(self)`).
- Capability accessors, all default `None`.

### One user, one account

`Account::user` is the network's own id of its user, kept with the session,
so it is known offline; `handle` (a user name or number) tells two accounts
of one name apart, and `added` says when the account came. When a login ends
for a user already here, the network answers with the account it has, renewed,
rather than a new one (`crates/network/src/renewal.rs`):

- The new session takes the old one's place under the same account id. The
  old session's files come back when the new one does not open.
- Of several accounts of one user, the one that works is renewed, else the
  newest. The page shows that one too (`renewal::extras`,
  `web/src/duplicates.ts`) and marks the others "Added twice" in the account
  manager. They are neither listed, searched nor notified, and stay until the
  person removes them.
- Telegram, WhatsApp and Signal end the replaced session on the network,
  where it is a device of its own. The cookie networks do not: what their
  logout ends beside its own session is not known.
- The networks on the account kit share one renewal
  (`crates/account-kit/src/renewal.rs`); `Protocol::user` names the user.
  Slack's is the workspace and the person: an organisation's workspaces know
  a person by one id. Google Messages' is the Google account and the phone.
- Telegram's old login stays, and the new one is logged out, when the old one
  works and has secret chats (they live in that session only), or runs in the
  browser. `Client::renew_login` is called by the apps; the trait's Telegram
  never renews, so the live runs can keep several sessions of one user.

### Capabilities and vocabulary

Accessor, then trait, then name. The names in **bold** are the page's
`FEATURES`, with the page's own spelling.

| Accessor | Trait | Name |
|---|---|---|
| `edits` | `Edits` (`replace_media`) | `edit`; **`replaceMedia`** where `replaces_media` |
| `deletes` | `Deletes` | `delete`; `deleteForAll` where `Deletes::for_all` |
| `delete_chats` | `DeleteChats` | `deleteChat` |
| `forwards` | `Forwards` (`forward_how`) | `forward`; **`hideForwardSender`**, **`hideForwardCaption`** |
| `resending` | `Resend` | `resend` |
| `albums` | `Albums` | `albums` |
| `typing` | `Typing` | `typing` |
| `online_status` | `OnlineStatus` | `presence` |
| `message_pins` | `MessagePins` (`pinned_messages`, `unpin_all`, `pin_with_notice`) | `pinMessages`; **`manyPins`**, **`pinNotice`** |
| `pin_chats` | `PinChats` | **`pinChats`** |
| `archive` | `Archive` | **`archive`** |
| `mute` | `Mute` | **`mute`** |
| `mark_unread` | `MarkUnread` | **`markUnread`** |
| `private_reading` | `PrivateReading` (`read_privately`: read for this account alone, what ghost mode uses; nobody else is told; `syncs`: the account's other devices are) | **`privateReading`**; **`privateReadingSync`** |
| `auto_delete` | `AutoDelete` | **`autoDelete`** |
| `search` | `Search` (`find_messages` takes a `SearchQuery`: kind, sender, days, public posts; `whole` and `on_enter` say how it is asked: the names `wholeSearch`, `searchOnEnter`) | **`search`**; **`searchFilters`**, **`publicPosts`** |
| `jump` | `Jump` (`messages_around`, `messages_after`, `message_at`) | `jump`; **`jumpToDate`** where `by_date` |
| `polls` | `Polls` (`quizzes`, `explains` and `closes` say what they can: the names `quizzes`, `explainQuizzes`, `closePolls`; `add_poll_option`, `poll_voters_page`) | **`polls`**; **`openPolls`**, **`pollPhotos`** |
| `locations` | `Locations` (a point or a named place; without it the page's goes out as text with a map link) | **`locations`** |
| `live_locations` | `LiveLocations` (`live_shares` lists what this device shares; whatever moves or stops them asks it each time) | **`liveLocations`** |
| `contacts` | `Contacts` (the network's own list, `contact_chat`; without it a contact goes out as text) | **`contacts`** |
| `scheduling` | `Scheduling` | **`scheduled`** |
| `stickers` | `Stickers` | **`stickers`** |
| `stickers`, `public_packs` | `Stickers` | `stickerPacks` |
| `custom_emojis` | `CustomEmojis` | `customEmoji` |
| `forums` | `Forums` | `forums` |
| `comments` | `Comments` | `comments` |
| `joining` | `Joining` (`set_public_name` too: a public name, unsupported by default) | `invites`; `join` with `public_channels`, and with it `channelInvites`, `channelAdmins`, `channelMedia` unless the network says no |
| `group_admin` | `GroupAdmin` (`own_user_id`, `create_group`, `leave_group`, `delete_group`, `deletes_groups`) | `groupAdmin` |
| `profiles` | `Profiles` (`set_username` too, unsupported by default) | `profile` |
| `saved` | `SavedMessages` | **`savedMessages`** |
| `saved_topic_list` | `SavedTopics` | `savedTopics` |
| `link_downloads` | `LinkDownloads` (answers a `Box<dyn LinkSlot>`) | `linkMedia` |
| `backups` | `Backup` | `backup` |
| `backfill` | `Backfill` | **`firstMessage`** |
| `translation` | `Translate` | `translate` |
| `details` | `Details` | `details` |
| `kept_deletes` | `DeletedMessages` | `kept` |
| `secret_media` | `SecretMedia` (`open_secret`, `keep`) | `secretMedia` |
| `listened` | `Listened` (`open_content`) | `listened` |
| `approve_login` | `ApproveLogin` (`confirm_qr`; `this_session` and `end_session`, unsupported by default) | `approveLogin` |
| `bots` | `Bots` (buttons, the keyboard, the menu, Start) | **`bots`** |
| `readers` | `Readers` (who read a message, when) | **`readBy`** |
| `privacy_rules` | `Privacy` (`privacy`, `set_privacy`) | **`privacy`**; `privacyNames` where `names_people` |
| `blocked_list` | `BlockedList` (`blocked`, `unblock`) | **`blockedList`** |
| `spam_reports` | `SpamReports` (`report_spam`, `spam_chats`, `not_spam`) | **`reportSpam`** |
| `stars` | `Stars` (`set_starred`, `starred`) | **`starMessages`** |
| `link_cards` | `LinkCards` (the card before sending) | **`linkCard`**; **`linkCardLayout`** where `layouts` |
| `checklists` | `Checklists` (`mark_task`, `add_task`) | **`checklists`** |
| `effects` | `Effects` (`message_effects`, `reaction_animation`) | **`messageEffects`** |
| `articles` | `Articles` (a page behind a link, a long post whole) | **`articles`** |
| `clone_logins` | `CloneLogin` (`clone_wanted`, `clone_login`, `clone_password`, `clone_cancel`) | `cloneLogin` |
| `unseen_marks` | `Unseen` (`unseen`, `see_all`; `unseen_kinds` says which: `unseenMentions`, `unseenReactions`) | **`unseenMentions`**, **`unseenReactions`** |
| `name_people` | `NamePeople` (whom "@" may name in a chat, and what goes in the text) | **`suggestMentions`** |
| `known_hashtags` | `Hashtags` | **`hashtags`** |
| `reactors` | `WhoReacted` | **`whoReacted`** |
| `quick_react` | `QuickReaction` (the double tap's, kept with the account; the page keeps one where a network has none) | **`quickReaction`** |
| `streaming` | `Streaming` (`file_piece`, `stop_streaming`, `video_qualities`) | **`streaming`** |
| `gifs` | `Gifs` (saved ones, searching, sending) | **`gifs`** |
| `own_names` | `OwnNames` (one's own name in one group) | **`ownNames`** |

`name_people` to `gifs` are in `crates/network/src/chat_view.rs`. Every shell calls
them, and `quick_reaction` and the like, through
`crates/network/src/calls.rs`: one table from a command's name to the
trait's method, so a new one needs no arm in each shell.

Some names come from behaviours rather than traits:

- **`silent`** from `sends_silently`.
- `serviceLines` from `tells_service`: what happened in a chat is among its
  messages, as grey lines.
- `talk` from `proves_talk`: `talk(id, chat_id)` can find out whether a
  private chat was ever answered (`docs/plans/quiet-chats.md`).
- **`ghost`** from `ghost`.
- **`voice`** when `MediaKind::Voice` is in `sendable`.
- **`roundVideo`** when `MediaKind::VideoNote` is in `sendable`.
- `push` from `pushes`.
- **`anyReaction`** from `any_reaction`: any emoji, not only those a
  message's menu lists.
- **`quoteReplies`** from `quotes_parts`: a reply may name a part of the
  message (`SendOptions::quote`).
- **`replyElsewhere`** from `replies_elsewhere`: a reply may go to another
  chat (`SendOptions::reply_chat` is the answered message's).
- **`mediaCover`**, **`viewOnce`** and **`mediaTimer`** from `covers_media`,
  `view_once` and `media_timer`: what `Upload` may ask for.
- **`dice`** when `dice()` names an emoji that is thrown.

What a message carries beside text and media is `Message::extras`
(`crates/core/src/extras.rs`): buttons, a card, a checklist, a die, an
effect, a long post. A network fills what it has; the page draws it whatever
the network. A card says why it is locked and never pays.

A capability's commands are answered in `crates/network/src/commands.rs` for
every shell; `desktop/src/contract.rs` lists them too.

Where a network has no `scheduled`, the page offers **Send later** instead:
the app itself keeps the text and sends it at its time
(`crates/core/src/later.rs`, `desktop/src/later.rs`), and says that it must be
running then. One more than ten minutes late is not sent, and said so.

`Capabilities::page_features()` gives the network's row of `featuresOf`,
in the page's order. A test reads `web/src/networks.ts` and checks that
`FEATURES` matches the crate's `PAGE_FEATURES`. The scenario tag
`@needs:<name>` uses these names. `second-session` is not a capability: it
belongs to the test harness. Capability methods copy Telegram's signatures
with `String` errors changed to `Error`.

### Any emoji as a reaction: proven and assumed

Most scenarios react with 👍, ❤️ and 🔥 only. "A reacts with an emoji that is
not among the usual ones" (`scenarios/reactions.feature`, needs
`anyReaction`) does, with 🦔. It ran live on Signal, WhatsApp and Messenger on
2026-12-23 and on Discord and Instagram on 2026-12-24, once each, and B saw
the reaction. Where it has not run, a "yes" below is what the client can send, not what the network was seen to take.

| Network | `anyReaction` | Why | State |
|---|---|---|---|
| Telegram | no | TDLib says for each message which reactions it takes (`getMessageAvailableReactions`), and the menu lists them all | proven |
| Slack | yes | a reaction is a name from Slack's own list (`crates/slack/src/emoji.tsv`), which has all 1903 emoji of the page's panel (compared 2026-12-23) | from Slack's list, not tried live |
| WhatsApp | yes | the message carries the emoji as text; 🦔 went from A to B live in a chat on 2026-12-23, under a post of a channel A was told it went and B did not see it (2026-12-23), why is not known; not tried again since the mend | proven there |
| Discord | yes | the emoji is in the request's address, as Discord's API has it; 🦔 went from A to B live in a direct chat on 2026-12-24, not tried in a server | proven there |
| Messenger | yes | the encrypted message carries the emoji as text; 🦔 went from A to B live in an encrypted chat on 2026-12-23 | proven there |
| Signal | yes | the message carries the emoji as text; 🦔 went from A to B live on 2026-12-23 | proven |
| Instagram | yes | the call carries the emoji as text, and Instagram may answer that it does not accept it; 🦔 went from A to B live in a direct chat on 2026-12-24 | proven there |
| Google Messages | no | the client has a number for "any other emoji" (8) and sends it, so "no" may be too little | assumed |
| Google Chat, LinkedIn, X | no | the call carries the emoji as text, so "no" may be too little | assumed |
| TikTok | no | the reaction's name is the emoji itself, so "no" may be too little | assumed |

A wrong "no" hides emoji a person could send; a wrong "yes" ends in an error
as the reaction is given.

A message can take fewer than its network: then its `MessageActions` has
`only_listed_reactions`, and the menu offers its `reactions` and no others. A
missing value means the old rule. WhatsApp's channels use it. Their facts say
`all`, `basic` (the usual six), `none` or `blocklist`. We know these four from
public libraries, not from a live answer. For `blocklist` and for a value not
known the menu offers every emoji, and the server's answer decides.

A reaction under a channel's post is shown as given only after the server
took it. When no answer comes, the server's list of the account's own
reactions is read. This is here because on 2026-12-24 a 🦔 was sent live
without an error and the channel's maker did not see it. The change has not
run live.

### Late writes and a removed account

What ends after its account was removed, or after a new login moved in,
changes no file and does not bring the folder back: files are written through
`crates/network/src/whole.rs`, and folders in an account are made with its
`make_inside`. Telegram, WhatsApp, Instagram, Messenger, TikTok,
Google Chat, Google Messages, `account-kit` and `web-session` each have a
test that was seen to fail without this; Discord is not covered here. These
places have the same guard, no own test:

- Telegram: `backfill.rs`, `kept.rs`, the upload copy in `linked.rs`, and
  the shown messages and the record of edits and deletions in `history.rs`.
- Instagram: `keep_page` after `retire`, and the calls of `retire_client`.
- Uploads and link media in Instagram, uploads in Messenger, WhatsApp and
  `account-kit`.

### Peer

`Peer` covers what a scenario step can make the other side do and what it
observes:

- Actions: `send`, `reply(to_text)`, `edit(text, new_text)`, `delete(text,
  for_everyone)`, `react(text, emoji)`, `read`, `typing(Activity)`,
  `go_offline`, `go_online`, `push_to_a`.
- Observations: `view -> PeerView {preview, messages}`, plus the defaults
  `received` and `receipt`.

Every method takes a `Conversation` (`Direct`, or `Group(title)`), and
messages are found by their text, as the scenarios write them.
`AccountPeer` implements `Peer` over an `Arc<dyn Network>`:

- `go_offline` is `close`, and `go_online` is `restore`.
- `push_to_a` is a no-op, because real networks push when the peer sends.
- An action that needs a capability the network lacks fails with
  `Error::unsupported(name)`.

### Decided while building, open to review

- `Error` is a newtype over the page's string (see above), not `String`.
- Login: `finish_window` answers `Option<AuthStep>` (`None` means the
  window is not logged in yet), as Messenger and Instagram do today.
  `WindowLogin` is generic for all networks: the URL, cookies,
  `BrowserIdentity` with the time zone, the page-storage values the network
  asked for (TikTok's keys) and a `late` flag. `LoginPage` lets the network
  name its page, cookie sites and storage keys, so the shell's per-network
  login-window code can shrink. Telegram's `confirm_qr` is a capability
  (`ApproveLogin`), not a login step.
- `poll` always answers an `AuthStep`. The `Option` that Messenger,
  Instagram and TikTok return maps to `AuthStep::Window`.
- In the desktop shell, a registered network whose login kinds include
  `Window` keeps `begin_login`, `poll` and `logout` in its own module
  (`messenger_login.rs`, `instagram_login.rs`, `tiktok_login.rs` open, read
  and close the window); the trait's `begin_login` only answers "open a
  window". One rule, `Registry::route_from_page` in `desktop/src/dispatch.rs`;
  a network with no module of its own still gets the trait's answers.
  TODO: one generic login window driven by `login_page` and
  `finish_window`, after which these three commands go to the trait too
  and the per-network login modules go.
- Notification reply and read take a `chat_id` rather than Telegram's
  group number. Telegram's adapter maps the chat to its group.
  `notices(id)` is per account and complete. Telegram's current
  `notices()` is across accounts and answers what changed since the last
  call, so its adapter must reshape that.
- Waiting until the account has caught up is not inside `notices`. It is
  `notices::after_catching_up`, using the network's `catch_up_grace`,
  because the crate has no timer of its own.
- `message_actions` is in the core, with a default derived from the
  capabilities.
- Behaviours (`pushes`, `sends_silently`, `ghost`, `sendable`) are methods
  returning `bool` or a slice, not marker traits.
- Ghost mode is treated as a promise from the network (it never reads,
  types or shows online on its own), not as calls.
- Accessors whose names would clash with their trait's method are renamed:
  `resending`, `saved`, `saved_topic_list`, `backups`, `translation`,
  `kept_deletes`.
- `Joining::add_member` takes the user id as a string (Telegram takes an
  `i64`).
- `GroupAdmin` (`groupAdmin`) makes, leaves and deletes groups, so the
  network half needs no group configured. Members are the network's user
  ids as `own_user_id` answers them for the other account.
  `deletes_groups()` says whether `delete_group` takes a group down; where
  the network has no deleting a group, it is done as the network's own
  apps allow:
  - mock: made with B or C, left, deleted by its owner.
  - WhatsApp: made with members' JIDs; deleting removes every other
    member, then leaves (WhatsApp has no deleting a group). Checked live.
  - Discord: group DMs, made empty, each member (a friend) added, then
    named; deleting removes every other member and leaves, which ends it.
    Checked live.
  - Instagram: made with messaging (interop) ids through the web client's
    `useCreateOpenGroupThreadOffMsysMutation`, named, left with
    `useIGDLeaveChatMutation` (`doc_id`s from mautrix-meta). Instagram
    makes a group of three people or more (with one other person it
    answers the dialog), and deletes none (`deletes_groups` false). Not
    checked live past the create call: the test accounts are two.
  - TikTok: `CreateConversationV2`, `LeaveConversation`,
    `DissolveConversation`, bodies extracted from the web client's
    `im_proto` chunk. Not checked live (the accounts are blocked); a new
    group is listed once it has a message.
  - Messenger: none. Its crate sends only to end-to-end encrypted chats,
    and a plain group (LightSpeed tasks 130, 140, 146) could not be
    written to; an encrypted group needs WhatsApp's group protocol over
    Messenger's. It is not in the network half's registry either.
  - Telegram: not on the trait yet.
- What the configuration lacks and a run can make for itself, with
  `CRM_CHAT_PROVISION=1` (`integration/networks/src/provision.rs`): a
  public channel's links (`Joining::set_public_name` on B's channel, else
  a public channel of B's own) with a post and a discussion group, a forum
  with a topic that B joins (`Forums`), and a username for A's mentions
  (`Profiles::set_username`). What it made is written to the local
  `network-half.json`, after a backup next to it, and is kept for later
  runs.
- "A logs out" and "A elsewhere ends A's session here" lose a session:
  where `allow_logout` is not set, the run logs in a disposable one by a
  QR code that A's second session approves (`ApproveLogin`), and loses
  that. `this_session`/`end_session` name a session as the account's
  other sessions see it (Telegram: its login date and device, since a
  session's own id there is 0).
- `LinkDownloads` puts Telegram's `linked::Target` and Instagram's
  `LinkTarget` behind one `LinkSlot` trait. `kept(url)` answers the message.
- Left out of the trait, because they are shell-side or test-only:
  - `save_file` (shell: `file_path` plus a copy);
  - `link_media_sites`;
  - Telegram's `me`, `private_chat`, `prove_application_credentials`,
    `enable_push` and `open_for_push` (construction or Android plumbing).
- Not yet run in `nix flake check`. Adding `-p crm-chat-network` to the
  `cargoTests` derivation in `flake.nix` needs `crates/network` and
  `web/src/networks.ts` in its source.

## Reconciled with the scenarios

These decisions are settled. They bring `crates/network` in line with
`scenarios/STEPS.md` and close the open points listed there.

1. **`Peer` covers every step marked †.**
   - New sending actions:
     - `send_media(chat, PeerMedia {kind, name, bytes, caption, duration})`;
     - `send_album`;
     - `send_sticker(chat, pack)`, which sends the pack's first sticker;
     - `send_poll(chat, &NewPoll)`, which covers quizzes too (`quiz`,
       `correct`, `explanation`), so there is no separate `send_quiz`;
     - `send_mentioning_a(chat, text)`.
   - New actions on existing messages:
     - `vote(chat, question, option)`;
     - `forward(from, text, to)`;
     - `pin(chat, text, pinned)`;
     - `open_content(chat, text)`, which opens secret media through
       `SecretMedia` and plays other media through `Listened`.
   - `react` now takes an `add` flag. `false` takes the reaction back, so
     there is no separate `unreact`.
   - `Conversation` gains `Channel(title)` and `Notes` (B's own Saved
     Messages). Groups and channels are found by title and kind.
   - `PeerView` gains `activity: Option<Activity>` (A typing or recording)
     and `presence: Option<Presence>` (A's online status, as B sees them).
   - In the network half, `AccountPeer` gets presence from `OnlineStatus`
     in a dialog. The harness reads B's `updates` and passes them to
     `AccountPeer::observe(events)`, which records `Activity` and `Status`
     events.
   - Large media goes up in 1 MiB `upload_part`s.
   - A's mention text is configured with `with_mention("@handle")`.
2. **Receipts have a delivered state.** `crm_chat_core::Receipt` gains
   `Delivered`, between `Sent` and `Read`, serialised as `"delivered"`.
   **The page must accept and render it as two grey ticks before any
   network answers it.** The page's schema (`web/src/chatFace.ts`
   `receipt: Schema.Literals(['none', 'sent', 'read'])`, and
   `web/src/fixture.ts`) does not know it yet; `web/` was not edited.
   `Network::delivery_receipts()` says whether a network has delivered
   marks.
3. **New vocabulary names.** Each comes from an accessor or a behaviour
   flag:
   - `loginQr`, `loginCode`, `loginPairCode` (a code to type on the phone:
     WhatsApp), `loginPassword`, `loginWindow` and `loginKeys`
     (keys the network's site gave the person: Slack; or a session the person
     pasted, `paste-login.md`) come from
     `Network::login_kinds() -> &[LoginKind]`. It is required, so every
     network declares how it logs in.
   - `nativePush` comes from `fcm_sender()` answering `Some`.
   - `pushContent` comes from `push_content()`.
   - `readPush` comes from `read_push()`.
   - `readReceipts` comes from `read_receipts()`.
   - `deliveryReceipts` comes from `delivery_receipts()`.
   - `recordingStatus` needs `Typing` and `recording_status()`.
   - `groups` comes from `groups()`.
   - `mentions` comes from `mentions()`.
   - `requests` comes from a new capability `Requests`
     (`message_requests(id)`).
   - `formatting` comes from `formatting()`.
   - `spoilers` comes from `spoilers()`.
   - `draftSync` comes from `draft_sync()`.
   - `largeFiles` means `upload_limit()` is at least `LARGE_FILE` (70 MB).

   `secondSession`, `thirdAccount`, `peerOffline`, `customEmojiText`,
   `chatTimer`, `deleteForBoth`, `spareLogin`, `loginPhone`,
   `mediaCaptions`, `albumMessages` and `mixedFiles`
   (`vocabulary::TEST_ONLY`) are never read off a network. The test run
   adds them: `peer::NetworkRun {network, dialog_kinds, second_session,
   third_account, peer_offline, custom_emoji_text, also}.capabilities(network)`,
   through `Capabilities::with_test_run`. `customEmojiText` is there when
   the configuration has the alias `:test-custom-emoji:`: Telegram strips
   a custom emoji from what a non-Premium B sends. WhatsApp's
   run has no `peerOffline`: its B is a linked device, and the account's
   phone stays online and marks messages delivered. The scenarios'
   `@needs:second-session` is therefore spelled
   `@needs:secondSession`.
4. **Ghost mode can be switched.** `Network::set_ghost(id, on)` sits next to
   `ghost()`. By default it fails with `Error::unsupported("ghost")`. A
   network with `ghost()` sends no receipts, played marks, typing or online
   status of its own accord while ghost mode is on. The page, for its part,
   still does not ask for them.
   Every network has `ghost()` (default true). `stay_hidden(id, hidden)`
   is the online status alone: a client whose connection itself shows the
   account online (Discord, LinkedIn) stops that, and marks and typing are
   still sent when asked for, as a chat outside ghost mode needs. By default
   `set_ghost` calls it.
5. **Network loss in the network half.** With the `testing` feature,
   `Network::drop_connections(id)` (default: unsupported) cuts an account's
   connections silently, so the client must notice by itself. This is
   unlike `network_changed`, which tells the client. A network crate that
   overrides it does so under a feature of its own that enables
   `crm-chat-network/testing`. A going offline and coming back online is
   `close()` and `restore()`.
6. **Chat kinds are a run parameter.** The kinds a network has are a fact
   about the network: `Network::dialog_kinds() -> &[DialogKind {Plain,
   Encrypted}]`, by default `[Plain]`; Messenger answers both. Which kinds
   a run covers is test configuration: `NetworkRun::dialog_kinds` (all of
   them by default). The shared list runs once per kind, and the harness
   maps each kind to B's chat of that kind (`AccountPeer::with_direct`).
7. **Notifications in the UI half.** `notices::Shown` is the notifier's
   state: what notifications are up, one `NoticeGroup` per chat. It has
   four methods:
   - `apply_pushed(groups)` replaces or adds groups by account and chat.
   - `apply_notices(account, groups)` replaces that account's groups as the
     whole truth.
   - `dismiss(account, chat)` takes one down.
   - `for_chat(chat)` finds the group for a chat.

   It serialises, so the mock's control port can hand a test the snapshot.
   The shells apply every `pushed` and `notices` answer through one such
   notifier and draw from it. Android also checks the OS notifications
   when a device is attached.

## The mock network

`crates/mock-network` (package `crm-chat-mock-network`, a workspace
member). `MockNetwork::new(root)` implements `Network` with every
capability, every login kind and every behaviour flag; its other side is
`MockPeer` for B (`peer_b()`), "A elsewhere" (`elsewhere()`) and a third
account C (`third()`), all acting on one world. The crate documentation
(`src/lib.rs`) is the full reference; this is the summary.

### The world

- Users `a`, `b`, `c` ("A", "B", "C"). A's accounts on the shell's side
  are sessions of `a` (seeded as account `a`, or made by a login under
  the page's id). "A elsewhere" is `a` without a session: it shares A's
  network state (read marks, pins, archive, mute, marked unread, drafts)
  but not the device's own (ghost-mode reads, kept deleted messages,
  earlier texts).
- Seeded chats: the direct chat with B (`<account>:b`, and `b-e2e` when
  `reset` asks for `dialogs: ["plain", "encrypted"]`; the mock's
  `dialog_kinds` are both), "Test group", "Test channel" (B owns it, A
  follows it, one post), "Test forum" (topics "General" and "Test
  topic"), and each user's notes (listed once non-empty). C has no chat
  with A until it writes; that chat is then a message request until A
  sends in it or `join_chat`s it. Sticker packs "Test pack" (not
  installed) and "Other pack"; `:test-custom-emoji:` is a custom emoji of
  "Test pack".
- The world is `<root>/world.json` (written after every change, then
  renamed into place) and files under `<root>/files`. A new `MockNetwork`
  on the same root finds it as it was, every session closed until
  `restore`. Live events, pushes made and connections are per process.
- Unread counts, receipts (`Sent`, `Delivered` once the other side is
  online, `Read`), `read_outbox`, notifications (the default `notices`:
  unread, not muted, not notes, the last 5) and catch-up follow
  `scenarios/STEPS.md`. Edits keep earlier texts and others' deletes keep
  the message for A's device until `clear_deleted`.
- Connection: `Connecting` for `connectMs` after `restore`, a login or the
  network coming back, then `Ready`; `WaitingForNetwork` while lost
  (`drop_connections` or `/world/lose_network`); `LoggedOut` once ended
  elsewhere; `ActionRequired` from `/world/require_action` until the person
  did it (`/world/action_done`) and the app looks (`try_again`). Sends
  while lost or paused are `Pending`, seen by nobody else, and go
  out once (`LiveEvent::Sent`) when the network comes back
  (`network_changed`, `/world/network_back`).
- Sends (`src/manners.rs`): as the client of the network it poses as, so
  the page cannot lean on one network's habits. Telegram and TikTok answer
  `Pending` under a temporary id and `Sent` brings the network's, about
  60 ms later; WhatsApp the same with one id; Messenger answers sent and
  says nothing more; Discord and Instagram echo the message before the
  answer; the `account-kit` networks tell `Sent` (from a `local-` id)
  before the answer, and Google Messages then once more. Message ids have
  the posed network's look: only Telegram's are in order. Another device of
  A's, and B, see a message only once the network has it.
- Refusals: `/world/refuse_send` has the network say no to A's next
  sends: an error of the send with Messenger, Instagram and Discord, else a
  message marked failed (`SendFailed`), which `Resend` sends again.
  `/world/refuse` does so to an edit, a deletion, a pin, a reaction or A's own bio,
  which the page then puts back as it was.
- Push: while A's session is closed and has an address, a new message in
  an unmuted chat makes a `message` push carrying that chat's
  notification; a read, edit or delete elsewhere makes an `update` push
  (an empty group takes it down); `/world/push` makes any push, `wake`
  included. The payload is JSON (`{mock, kind, account, chatId,
  groups}`); `pushed` reads it back without connecting. Pushes are kept
  for `/world/pushes` and POSTed to an `http://127.0.0.1…` or
  `http://localhost…` endpoint.
- Login: QR (`tg://login?token=…`, renewed every `qrSeconds` until
  approved by A elsewhere or `ApproveLogin`), phone then code (`12345`)
  then a password when `reset` gave one (a wrong answer is an error and the
  step stays), and a window: `login_page()` is the control port's
  `/login`, whose link goes to `/logged-in` and sets `mock_session`.
- The core's `Network` enum has no mock: the mock answers `Telegram`
  unless built with `MockNetwork::posing_as(root, network)`.
- Profile photos, stories and posts (`src/stories.rs`): B has three
  profile photos, A and C one, "Test group" two; B has stories (a photo,
  a video, a text) and C one, each for a day; B has posts (a photo, an
  album of three, a video, a text). Nothing A calls tells an author it
  looked: a story's id handed to a message call fails loudly, and the
  peers' `story_views` says who was told (never A). `post_story`
  (`seconds` for one that runs out soon), `add_post` and `add_photo` make
  more on the peer's side, and `take_down_stories` ends the peer's.

### The control port

`MockNetwork::start_control()` listens on `127.0.0.1` at
`CRM_CHAT_MOCK_PORT` (default any free port) and prints
`mock-network: control on 127.0.0.1:PORT` to stderr. Every operation is
`POST /world/<op>` or `POST /peer/<b|elsewhere|c>/<op>` with a JSON body,
answering `{"ok": …}` or (status 400) `{"error": "…"}`; `GET /` lists them.
A chat is `"direct"` (default), `{"group": title}`, `{"channel": title}`,
`"notes"`, `{"topic": {"forum", "topic"}}` or `{"comments": {"channel",
"post"}}`; messages are named by text, as the steps name them.

- World: `reset`, `state`, `settings` (`pollMs`, `connectMs`, `qrSeconds`,
  `page`, `code`, `password`), `seed_history`, `clock` (`set`, `advance`),
  `offline` (B or C), `lose_network`, `network_back`,
  `refuse_send` (`times`, `error`, `atOnce`), `refuse` (`what`, `error`),
  `carriage` (`chat`, `carriage`, `noReplies`: which way a chat's messages
  go, RCS or the carrier), `rcs` (`on`: whether the phone has it at all),
  `carrier_texts`,
  `sims` (`cards`), `sim` (`chat`, `sim`: the phone's SIM cards, and the one a chat goes by),
  `phone_book` (`cards`: the contacts on the account's phone, all of them),
  `speech` (`text`, `left`,
  `longest`: what the network's own recogniser hears and how often),
  `require_action` (`text`, `page`), `action_done`, `push`, `pushes`
  (long-poll after a sequence number), `file` (path, size, SHA-256),
  `sample`, `link` (public, post, invite, broken), `membership`,
  `protect` (a chat whose messages may not be forwarded), `login`
  (QR links under way, the code), `approve_qr`, `end_session`, `notices`,
  `capabilities`, `save`, `shutdown`.
- Peers: every `Peer` operation (`send`, `send_mentioning_a`,
  `send_media` (a kind's sample, `size` generated bytes, or `data`),
  `send_album`, `send_sticker`, `send_poll`, `vote`, `forward`, `reply`,
  `edit`, `delete`, `react`, `pin`, `open_content`, `read`, `typing`,
  `go_offline`, `go_online`, `push_to_a`, `view`), plus `retract_vote`,
  `close_poll`, `chats`, `change_chat` (A elsewhere's pin, archive, mute,
  marked unread, draft), `set_bio`, `set_description`, `approve_qr` and
  `end_session`. `view` adds to
  `PeerView` the marks per message (read by, delivered to, played by,
  opened by, reactions and votes by user, silent, forwarded, reply,
  thread, kind, SHA-256), the count of A's activity reports, the pinned
  and the scheduled messages: what "the mock's record" means in the UI
  column of `STEPS.md`.
- The shell's notifier state is not here; the shell exposes it.

While the shell is closed the control port is gone with it. The binary
`crm-chat-mock-network --root <root>` serves the same port on the same
root meanwhile; `POST /world/shutdown` saves and ends it before the shell
starts again, so one process owns the world at a time.

### Media

Photos and stickers are PNGs made in code; video, round video and GIF are
small H.264 MP4s, voice an Opus OGG and music an MP3, made with ffmpeg
and kept in `crates/mock-network/samples/` (2 to 15 KB each); a document
is a text file. Placeholders: a voice message "of N seconds" says N but
carries the 3 s clip; "GIF" is an MP4, as Telegram sends GIFs; video
thumbnails, link previews and the encrypted backup (`Backup` answers
`Off`) are not modelled; the background download only counts chats.
Files of a given size (70 MB) are generated on disk in 1 MiB chunks and
report `Progress` (upload on `send_media`, download on `file_path`).

### Not yet

- Not built for wasm: the web shell's page reaches the native mock through
  the runner (see "The web shell" under "The UI half").
- In the desktop shell behind the `mock-network` feature
  (`.#desktop-mock`) and in `nix flake check` through the UI half; not
  yet in the Android shell.

## The UI half

`integration/ui/` runs the shared scenarios (`scenarios/*.feature`) and
the UI-only suite (`scenarios/ui-only/*.feature`) on a shell from
`integration/driver.mjs`, with the mock behind the trait. B, "A
elsewhere" and C are the mock's peers, driven over its control port; A is
the shell, driven through its page as a user would.

    nix run .#integration-test-ui                  # desktop
    CRM_CHAT_UI_ONLY='receipts.feature' nix run .#integration-test-ui
    CRM_CHAT_SHELL=web nix run .#integration-test-ui       # or web-phone, chrome-android
    CRM_CHAT_SHELL=android nix run .#integration-test-ui   # opt-in, a device on adb

`nix flake check` runs it as `integration-ui` (and the coverage check
alone as `integration-ui-coverage`).

How fast the desktop app is with a heavy account (three accounts, 1200
chats, chats of thousands of messages, media channels, a stream of news):
`nix run .#perf-ui` (`integration/ui/perf.mjs`, which names its settings)
measures it by hand; `scenarios/ui-only/heavy-account.feature` holds the
counts, which do not depend on the machine, to limits in every run.

### The runner

- **Gherkin.** `gherkin.mjs` is a small parser of its own (no Gherkin
  package is in the offline npm set): Feature, Background, Rule,
  Scenario, Scenario Outline with tagged and named Examples (expanded; an
  outline whose title has no `<name>` takes its row's values in brackets,
  so every scenario has its own name), tags, tables and doc strings.
- **Sentences.** `sentence.mjs` builds the same patterns from the
  `{placeholder}` sentences as the network half's `sentence.rs`
  (`{text}`, `{chat}`, `{msg}`, `{kind}`, `{n}`, … and `within N
  seconds`). `steps/shared.mjs` binds every shared sentence with its UI
  meaning (the UI column of `STEPS.md`); `steps/ui-only.mjs` binds the
  UI-only suite with regular expressions.
- **Coverage.** `coverage.mjs` fails when a step of any feature matches no
  binding or more than one, when the shared set differs from the
  sentences the network half binds (`bind!` in
  `integration/networks/src/steps/mod.rs`), when a UI-only binding matches
  no step, or when a shared binding is pending. A UI-only binding may be
  `pending(reason)`: its scenarios fail, saying what is not bound yet.
- **Isolation.** Each scenario is its own worker process with its own
  world: a fresh profile, a fresh mock root and a free control port. So
  the UI half needs no run nonce (the network half's, for its shared real
  accounts): nothing outlives a scenario. `CRM_CHAT_UI_JOBS` (default 3)
  run side by side.
- **The world across restarts.** While the shell runs, its mock owns the
  world and serves the control port (`desktop/src/mock.rs` starts it on
  `CRM_CHAT_MOCK_PORT`, the world in `CRM_CHAT_MOCK_ROOT`). While A is
  offline (the shell closed) the standalone `crm-chat-mock-network` host
  serves the same root and port, and `/world/shutdown` hands the world back
  before the shell starts again. So "B sends while A is offline" is the
  same world the shell finds on restart.
- **What the shell shows.** Notifications come from the shell's notifier
  through the test-only `test_shown_notices` command; receipts, marks and
  reads B sees come from the mock's record (`/peer/<who>/view`).
- **Skips.** A scenario is skipped, with the reason, when it needs what the
  run lacks: `@needs:push`, `pushContent` and `readPush` on desktop and
  web (no push service there; Android only), `loginWindow` while the mock
  poses as Telegram (Telegram's login has no web page), and `@shell:` tags.
- **Known gaps.** `integration/ui/known-gaps.json` lists, per shell, the
  scenarios that fail today, each with why. The run fails on a failure not
  listed and on a listed one that passes, so the list only shrinks; a
  reason starting `flaky:` accepts either outcome. Results (JSON) and a
  screenshot plus the page's HTML of each failure go under
  `CRM_CHAT_UI_WORK`.

### The mock's identity

The page has no "mock" network, and the core's `Network` enum has none.
Three ways were weighed:

1. A `Network::Mock` in the core, with the page's generic network path.
   Rejected: that path has no QR, code or password login and fewer
   features than Telegram's, so the UI half would test a page nobody uses,
   and the enum (and its ts-rs types) would carry a test-only member.
2. A mock that keeps its own name and a page that treats it as Telegram.
   Rejected: test knowledge in the page.
3. **The mock poses as a real network (chosen).** `desktop/src/mock.rs`
   builds `MockNetwork::posing_as(root, network)` with `CRM_CHAT_MOCK_AS`
   (a network's lowercase name; Telegram by default, whose page path has
   every feature, and whose page arguments the dispatcher already
   accepts). It exists only in a build with the `mock-network` feature
   (`.#desktop-mock`), never in a release. That build has no real network:
   the mock alone is registered (`dispatch.rs`), and every other network's
   commands are refused (`mock::answer`), Telegram's client and the login
   windows too, so nothing pressed in it reaches a real one.

**A second mock.** `CRM_CHAT_MOCK_ALSO` (a network's name) adds a second mock
beside the first, for what goes from one network to another. Its account is
`also`, its world is in `also/` in the first one's root, and its control port
is the next one after the first's. `scenarios/ui-only/sharing.feature` uses
it (`World.also` in `integration/ui/world.mjs`).

**What a pose offers.** Posing as a network, the mock offers what that
network's client does and no more: `crates/mock-network/poses.json` has each
one's capabilities and ways to log in, by their vocabulary names. The desktop's
test `the_mock_poses_as_the_networks_are` holds every row against the real
client, and writes the file anew with `CRM_CHAT_WRITE_POSES=1`. What a message
allows (editing, deleting for everyone or only here) follows the network too
(`poses.rs`). As Telegram the mock has everything, also what only another
network has. Run the scenarios as another network with `CRM_CHAT_MOCK_AS=<network>`:
those needing what it lacks are skipped, and a login is the posed network's, at
the mock.

Posing as Telegram made two facts of Telegram's page the mock's:

- Message ids are multiples of 2^20 (TDLib's shape; the page treats any
  other id as a send under way, with no menu). The mock numbers messages
  in steps of 2^20 (`ID_STEP`), an opaque id to every other network.
- A send stays "Sending" until `LiveEvent::Sent`. The mock sends it (the
  id unchanged) to the sending session once the network has the message.

It also marks links in a text as `Url` entities, as Telegram's server
does, and its sample photo is camera-sized (800×600).

### The web shell

The website's own networks run in the page (wasm, workers), and the mock is
native, so the website alone has nothing to put the mock behind. But the page
is the same in every shell, and in the apps it reaches its networks only
through `__TAURI_INTERNALS__.invoke`, JSON both ways. So
`integration/ui/bridge.mjs` gives the page in the browser that object, and the
mock's desktop app, running beside it with no page of its own, answers the
calls:

    page in Chromium --DevTools--> the runner --WebDriver--> the app --> the mock

Seen once, cause not found (2026-12-23, b3dd76ad, posing as WhatsApp, three at
a time, load average 40 to 64): 21 of 40 scenarios failed at their first step
with `webdriver POST /session: fetch failed (UND_ERR_HEADERS_TIMEOUT)`. The
mock's app gave WebKitWebDriver no session within 300 s, first now and then,
later every time. The same features as WhatsApp ran on the desktop shell that
evening (dddceeaa, 147 scenarios, a shorter work folder) without it. If it
comes back, look first at the processes under the waiting WebKitWebDriver.

It came back on 2026-12-23, and now it is explained. Only WebKitWebDriver was
left: the app had ended with code 0 one or two seconds after its start, and
the driver waits for it for ever. Apps of earlier runs in the same work folder
were still running. There is one app per data folder (`desktop/src/bus.rs`):
the second start shows the first one's window and ends. So a run that was
stopped halfway leaves an app behind, and the next run in that folder gets no
session. Look for such apps with `busctl --user list | grep crmchat`; the
folder is `XDG_DATA_HOME` in the process's environment. End your own, or use
another `CRM_CHAT_UI_WORK`.

It came back on 2026-12-27 within one run (load average 50 to 60), seen as it
happened: each worker used one folder for all its scenarios, and gave an app
20 s to end. The driver looks for the app's process as it ends it, and one such
look took 7 to 20 s then (`processTree`, integration/driver.mjs), so the worker
often left before the app was told or killed, and later scenarios in that folder
got no session. A look takes well under a second now.
Now every scenario has a folder of its own, a worker kills what is left of its
scenario, a run that is stopped kills what it started, and the driver says at
once that the app ended as it started.

No port is opened, and the page needs no test flag for it. What this tests is
the page in that browser's engine, size and input. What it does not test is
the website's own client, storage and downloads: scenarios tagged for the web
alone are skipped, and the live scenarios cover them.

- `CRM_CHAT_SHELL=web`: Chromium with a computer's window.
- `CRM_CHAT_SHELL=web-phone`: the same with a phone's screen and touch.
- `CRM_CHAT_SHELL=chrome-android`: Chrome on a phone, over adb.
  `CRM_CHAT_CHROME_DEVICE` must name it (a serial, or `host:port`);
  `CRM_CHAT_CHROME_APP`, `CRM_CHAT_CHROME_SOCKET` and `CRM_CHAT_ADB` have
  defaults. The site is served here and reached through `adb reverse`, so its
  address is localhost, a secure context. The driver opens one tab and touches
  only that one: it never lists the others and clears only the test address's
  own storage. The phone must be awake and unlocked; the driver says so and
  does not unlock it. The microphone and camera are made up in the page. The
  test address stays in Chrome's history.

### The inspector

The mock's app and the debuggable Android builds carry Effect UI's inspector
(`web/src/entry.inspect.ts`, built with `CRM_CHAT_INSPECTOR=1`); the website
and the normal apps do not (`checks.inspector`). The runner uses it to wait
until the Commands of the last action have ended in place of a fixed time
(`World.calm`), and to write the Model and the last 150 log entries, each with
what caused it, beside a failure's screenshot (`.app.json`). It never acts for
the user: `dispatch` skips the page, so it would pass with a button that is
hidden or covered. Clicks, typing and what is shown stay with the page.

### Results

First runs, desktop shell, the mock as Telegram (2026-12-19): 287
scenarios (197 shared, 90 UI-only); 41 skipped (push, the login window,
touch and Android-only steps). Coverage: 1425 steps, 521 bindings (296
shared, equal to the network half's; 225 UI-only, 48 of them pending).

| run | pass | fail | skip |
| --- | --- | --- | --- |
| local, `nix run .#integration-test-ui` (4 jobs) | 173 | 73 | 41 |
| of which shared scenarios | 143 | 25 | 29 |
| of which UI-only | 30 | 48 | 12 |
| `nix flake check` sandbox, before the restart on a page that did not load | 150 | 96 | 41 |
| `nix flake check` sandbox (`integration-ui` passes: every failure a known gap) | 168 | 78 | 41 |
| local, after the scenario fixes (2026-12-20, 3 jobs; every failure a known gap) | 236 | 9 | 42 |
| of which shared scenarios | 164 | 4 | 29 |
| of which UI-only | 72 | 5 | 13 |
| `nix flake check` sandbox, before the sandbox fixes (2026-12-20) | 221 | 24 | 42 |
| sandbox, after them (8 cores; `integration-ui` passes) | 239 | 6 | 42 |
| sandbox, last run (16 cores, loaded; fails on history paging only) | 238 | 7 | 42 |

Fixed while wiring it (they failed at first):

- Receipts: the page had no Delivered mark; it shows two grey checks now
  (`Delivered`), between Sent and Read (`threadView.ts`, `shellView.ts`).
- The mock: Telegram-shaped message ids, `LiveEvent::Sent`,
  `message_actions` (edit only one's own, Telegram's reactions), links as
  `Url` entities, a camera-sized sample photo.

What fails, by cause, after the scenario and sandbox fixes
(`integration/ui/known-gaps.json` has each, with the step and the error;
none since 2026-12-21). The
rest of the first run's 83 were fixed in the app, the mock or the steps
(message requests, the hidden forward, big-file progress, Go to first
message, ghost mode's read, the player, the viewer's video controls, the
round video's edge and full screen, and others), or the steps were bound.

- **WebKitGTK media (fixed in the page):** a video or voice message closed,
  switched or stopped while its file was just opening froze the web process.
  `web/src/mediaOpening.ts` and `silent` in `web/src/webKitGtk.ts` avoid it
  (`messaging-features.md`), and no scenario is a known gap any more.

The computer the desktop app is tested on has no camera: the steps give its
page a made-up one (`giveCamera` in `integration/driver.mjs`), except where
the scenario is about having none.

The build sandbox (`nix flake check`) differs from a local run, and the
check makes up for each difference rather than listing what it breaks:

- **No network:** `GIO_USE_NETWORK_MONITOR=base` keeps WebKit's
  `navigator.onLine` true.
- **No `/etc/fonts`:** fontconfig knew no generic families (sans-serif,
  serif, monospace), so WebKit took an empty last-resort face for the
  page's font list, of ascent and descent 0: text drew (each character
  falling back to DejaVu) but inline text was 0 px high, and a link in a
  message could not be clicked. The check sets `FONTCONFIG_FILE` to a
  fonts.conf with fontconfig's `conf.d` and DejaVu.
- **No MIME database:** WebKit types a picked file (`File.type`) by its
  name through shared-mime-info on `XDG_DATA_DIRS`; without one every file
  was untyped and the page sent a photo, video, GIF or music file as a
  plain file. The app's wrapper (`wrapDesktop` in `flake.nix`) now puts
  shared-mime-info on `XDG_DATA_DIRS`, for any system without one.
- **A loaded machine:** the page moves between a click's checks and the
  click (a message arriving, a chat going to the top, tabs closing up once
  counted), so the desktop driver stops a press that lands on another
  element and clicks again, as the browser shells' does; rows
  are clicked by their title; a double click that WebKit's automation
  delivered as two clicks (its 400 ms double-click time, counted in its UI
  process) is made again; a voice message is recorded until the page's
  timer reads its length; and coming online, the mock says Connecting for
  4 s rather than 300 ms, so the page is seen saying it. Beginning a QR
  login clicks its button for 3 s at most and looks again, since the page
  may start the login itself and the button go. In the app, the viewer's
  buttons are keyed: Save, shown once the full photo loads, comes in before
  Show in chat and took its node, so a click on Show in chat saved instead.
  The profile's parts are keyed too: its info, loaded after it opens,
  came in before the tabs and could take their node. Its tabs still close
  up once Telegram has counted them (the empty ones go), so a press on a
  tab as they do ends on another spot: the steps click a profile tab until
  it reads selected. And when Telegram's Sent (a
  message's temporary id swapped for the server's) came before the
  send's own reply, an empty open chat never showed the message.
- **A lost automation session:** about one start in ten, the app closes
  WebKit's automation connection as it starts and runs on (the cause is in
  WebKit's or wry's automation start, not found). The driver sees
  'invalid session id' at once, ends the app, and the runner starts it
  again, four times at most; a page that never loads waits 60 s
  (`CRM_CHAT_DESKTOP_LOAD_S`), twice at most. Before, the app left running
  kept the mock's control port and world, and B's messages and A
  elsewhere's QR approval went to it.

