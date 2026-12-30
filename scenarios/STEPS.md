# Scenario steps

The shared scenarios (`scenarios/*.feature`) run in both halves
(`docs/plans/network-contract.md`, decisions 3 and 4): the **network half**
calls the trait with real accounts and no UI, and the **UI half** drives the
real shell and page with the mock network behind the trait. Each sentence
below is bound once in each half. The UI-only suite (`scenarios/ui-only/`)
runs only on the mock, and its steps are listed at the end with only a UI
meaning. `scenarios/live-only/` runs only in the network half: what the mock
can only pretend. Its sentences are bound with `live!`, and the UI half does
not know them.

## Conventions

**Actors.**

- **A**: the account under test, the app's user. In the network half it is
  the trait with test account A; in the UI half it is the shell and page.
- **B**: the other person, always reached through `Peer`. In the network
  half `Peer` is test account B through the same trait; in the UI half it
  is the mock's other side, driven over the mock's control port.
- **A elsewhere**: account A on another device. In the network half it is a
  second saved session of A through the trait (a second TDLib database,
  second cookies, a second linked device). In the UI half it is the mock's
  "other device" of A: the mock changes A's state as the network would and
  sends the shell the updates. Any scenario that uses it is tagged
  `@needs:secondSession`.

**The network is a run parameter.** It never appears in a scenario. So
are the kinds of private chat: the network half's configuration lists each
network's dialog kinds (Messenger: its end-to-end encrypted chats and its
plain ones), and the shared list runs once per kind, "the chat with B"
being B's chat of that kind. A network with one kind runs it once. The UI
half's mock has one dialog per kind the run asks for.

**Keywords do not matter.** A sentence means the same after Given, When,
Then, And or But, and is bound once (cucumber-rs: `#[given]` and `#[when]`
on one function; cucumber-js ignores keywords). Actions are listed under
"actions" and checks under "checks"; a check may also open a scenario as a
Given, where it waits for that state.

**Parameters.**

| Placeholder | Means | Written as |
|---|---|---|
| `{text}` | a message text, a name or a value | `"..."` |
| `{n}` | a whole number | `3` |
| `{s}` | a number of seconds | `10` |
| `{emoji}` | one emoji | `"👍"` |
| `{chat}` | a chat of A's | `the chat with B`, `the group "<name>"`, `the channel "<name>"`, `the topic "<topic>" of the forum "<forum>"`, `A's own notes` |
| `{msg}` | one message | `"<its text>"`, `B's last {kind}`, `A's last {kind}`; either may be followed by `in {chat}` to pick the copy in that chat |
| `{kind}` | a kind of message | `photo`, `video`, `voice message`, `round video message`, `document`, `music file`, `GIF`, `sticker`, `view-once photo` |
| `{state}` | a chat's place or mark | `pinned`, `not pinned`, `archived`, `in the main list`, `marked unread`, `not marked unread`, `muted`, `not muted`, `read` |
| `{conn}` | a connection state | `connecting`, `ready`, `waiting for the network`, `logged out` |

- **Texts are unique per run.** The runner adds a short run nonce to every
  message text it sends and strips it again when it compares, so a text
  in a scenario names one message in that run, also against a real account
  with years of history. A message is named by its plain text: markdown
  markers (`**bold**`, `||spoiler||`) are parsed when sent and not part of
  the name.
- **Names are aliases.** `"Test group"`, `"Test channel"`, `"Test forum"`,
  `"Test topic"`, `"Test pack"` and `:test-custom-emoji:` are names the run
  maps to real chats and packs (the network half's test configuration, next
  to the test secrets), and that the mock creates. A group the
  configuration does not name, and A has no group of that title, the
  network half makes with A and B (`GroupAdmin`, `groupAdmin`) and takes
  down after the run. `B` in a table's `from`
  column or in a title is B's display name as A's account sees it.
- **Numbered messages.** `{n} numbered messages "<prefix>"` are `"<prefix>
  1"` to `"<prefix> {n}"`, sent in that order, one at a time, each after the
  network took the one before.
- **Singular and plural.** `1 vote` and `2 votes`, `1 notification` and `2
  notifications`, `1 message` and `0 messages`: the noun follows the number,
  one binding.

**Time.**

- A check waits up to its bound and passes as soon as it holds. The bound
  is **15 s** unless the sentence ends with `within {s} seconds`, which sets
  it (any check may take that ending; it is not listed again below).
- A negative check (`no`, `not`, `never`, `no longer`, `does not`) must
  become true within its bound and then **stay true for a quiet period of
  10 s**. "B sees "x" unread" therefore means: still unread 10 s later.
- A notification check after a push (`A has a notification for {chat}` and
  the notification's contents) is bound by the push: within **2 s of the
  push** on a network with `push-content` (the push alone is enough), else
  within **12 s of the push** (the shell connects the account and waits until
  it has caught up: `caught_up` allows 8 s, WhatsApp 2.5 s more). With no
  push in the scenario, the default bound applies.
- "A gets a push within {s} seconds" counts from the moment the action
  before it (B's send) returned.

**Offline, online, restart.**

- *A is online*: A's client is running and its connection is ready.
  Network: `restore()`, then `connection(A)` until `Ready`. UI: the shell is
  open with A logged in, on the chat list.
- *A goes offline*: A's client is stopped, as the app is when closed or
  killed by the phone: no sockets, no live updates; only a push reaches A.
  Network: `close()`, the client dropped, its saved data kept. UI: the shell
  is closed (Android: the app is swiped away and its process ends).
- *A comes online*: Network: `restore()` on the same data, then wait for
  `Ready`. UI: the shell is started again.
- *A restarts the app*: goes offline and comes online at once.
- *A loses its network*: the client keeps running but its connections are
  dropped silently, as a dead network looks: no close and no error reach
  it. Network: the trait's testing hook drops A's connections and keeps
  them from connecting until "A's network comes back"; "A's network
  changes" also calls `network_changed(A)`. UI: the mock stops answering.

## A: setup and actions

| Step | Network half | UI half |
|---|---|---|
| `A has a chat with B` | `chat_previews(A)` has the private chat with B (test configuration names it); Peer has the chat with A. Leftovers of earlier scenarios are cleared: unread is marked read (`mark_read`), "marked unread", mute and a pinned message are turned off where the network has them | the mock's chat list has the chat with B |
| `A and B are in the group {text}` | both accounts are members of the aliased group (made by the run when not configured); it starts as `A has a chat with B` starts the chat with B (read, unmuted, not marked unread, nothing pinned) | the mock has the group with A and B in it |
| `A and B are in the forum {text}` | as for a group, a forum with the aliased topic | the mock has the forum |
| `B is a stranger to A` | B is played by the test configuration's third account, which has never written to A (`@needs:thirdAccount`) | the mock has no chat between A and B |
| `A is not in the channel {text}` | A leaves the channel first if it is in it | the mock has A outside the channel |
| `A is in the channel {text}` | A joins by the channel's public link first if it is not in it | the mock has A in the channel |
| `A is logged out` | no saved session for A in the run's data directory | the shell opens on the login page |
| `A's account logs in by e-mail, with no address yet` | the account of `login.email` is used | the mock asks for an e-mail address after the number, and sends the code there |
| `A's account has a password` | the test account with a two-step password is used | the mock asks for a password after the code |
| `A is online` | `restore()`, then `connection(A)` until `Ready` | the shell open with A logged in; the Connection status gone |
| `A goes offline` | `close()`; the client dropped, its data kept | close the shell |
| `A comes online` | `restore()` on the same data, then `connection(A)` until `Ready` | start the shell again |
| `A restarts the app` | `close()`, then `restore()` on the same data | close and start the shell (web: a new browser on the same profile) |
| `A restarts the app while A's last {kind} is uploading` | the restart while `updates` reports the upload's progress below 100% | restart while the bubble shows upload progress |
| `A loses its network` | the testing hook drops A's connections silently (no close, no error: as a dead network looks) | the mock stops answering A's connection |
| `A's network comes back` | the testing hook lets A connect again | the mock answers again |
| `A's network changes` | the testing hook drops A's connections, then `network_changed(A)` at once | the shell's online/offline events, then the mock answers again |
| `{n} seconds pass` | wait | wait |
| `A has {chat} open` | the harness follows A's `updates` and, for each incoming message in {chat}, calls `mark_read(A, chat, ids)` with the ids the page would send (as `markOpenRead`) | open {chat}; it stays open |
| `A reads {chat}` | `messages(A, chat, None)` (the newest page), then `mark_read(A, chat, ids)` with every incoming id of it; a chat marked unread by hand is first marked read (`set_chat_read`), as opening it does, unless in ghost mode. While A's network is lost the mark waits on its own, and one that failed is told again once "A's network comes back", unless ghost mode is on by then | open {chat} (scrolled to the newest message), then go back to the list |
| `A reads {chat} before its history loads` | `mark_read(A, chat, ids)` with the ids of the messages the client kept from before the restart, before any `messages` call | open {chat} at once after the restart, before the mock answers its history |
| `A sends {text} to {chat}` | `send_message(A, chat, text)` | type in the message field and send |
| `A sends {n} numbered messages {text} to {chat}` | `send_message` per message, in order | the same, typed |
| `A sends {text} to {chat} without sound` | B's chat is unmuted if it is muted, then `send_message` with `SendOptions` silent (`sends_silently`) | Send's menu, Send without sound |
| `A sends {text} to {chat} when B comes online` | `Scheduling`, when online | Send's menu, Send when online |
| `A sends a {kind} to {chat}` | `upload_part` then `send_media(A, chat, upload)` with the run's sample file of that kind | the paper clip's menu, File, with the sample file (a voice message: the recorded file) |
| `A sends a {kind} of {n} MB to {chat}` | as above with a generated file of that size | as above |
| `A sends a voice message of {n} seconds to {chat}` | as above with a voice sample of that length | as above |
| `A sends a photo as a file to {chat}` | `send_media` with the sample photo as a document | the paper clip's menu, File, then "Send as a file, nothing made smaller" |
| `A sends a covered photo to {chat}` | `send_media` with `spoiler` | then "Covered until a tap" |
| `A sends a photo to {chat} that goes {n} seconds after opening` | `send_media` with `self_destruct` | then that timer under "Once it is opened" |
| `A sends a sticker from the pack {text} to {chat}` | `Stickers`: the pack's first sticker | the composer's Stickers tab, the pack's first sticker |
| `A replies to {msg} with {text}` | `send_message(A, chat, text, reply_to: msg)` | the message's Reply, then send |
| `A edits {msg} to {text}` | `Edits` | the message's Edit, then send |
| `A deletes {msg} for everyone` | `Deletes` (for everyone) | the message's Delete, "for everyone" |
| `A forgets the deleted messages of {chat}` | `DeletedMessages` clear | the chat menu's Deleted messages, Clear, confirm |
| `A reacts {emoji} to {msg}` | `react(A, chat, msg, emoji, add: true)` | the message's menu, React {emoji} |
| `A's double tap reaction is {emoji}` | `QuickReaction::set_quick_reaction` | Settings, that emoji under Double tap reaction |
| `A starts naming B in {chat}` | nothing: no draft is told | "@" and B's handle typed in the field |
| `A writes {text} to {chat}, with {text} made bold` | sent with the network's marks around it (`markup::write`) | typed, the word chosen, Bold in the bar over the field, Send |
| `A answers only {text} of {msg} with {text}` | sent with `SendOptions::quote`, that part and its place | the message's Quote and reply, the part chosen in the dialog, Quote, send |
| `A answers {text} in {chat} with {text}` | sent to {chat} with `SendOptions::reply_chat`, B's chat | the message's Reply, Reply options, Reply in another chat, {chat}, send |
| `A plays {msg} from its middle, with the bytes B sent` | `Streaming::file_piece` at half its size, the same as that part of the whole file | opened, plays from the app's streaming address (the desktop app), its position past the middle after a seek there |
| `A saves the GIF from B` | `Gifs::save_gif` of B's newest GIF | the message's Save GIF, "GIF saved" |
| `A sends the newest saved GIF to {chat}` | `saved_gifs`, the first to `send_gif` | the panel's GIFs tab, the first saved one |
| `A searches GIFs for {text} and sends the first to {chat}` | `search_gifs`, the first to `send_gif` | the GIFs tab, the search box, the first found |
| `A double taps {msg}` | `quick_reaction`, then `react` with it | a double click beside the bubble |
| `A takes back the reaction {emoji} on {msg}` | `react(A, chat, msg, emoji, add: false)` | tap A's reaction on the message |
| `A forwards {msg} to {chat}` | `Forwards` | the message's Forward, pick {chat} |
| `A forwards {msg} to {chat} without its sender` / `without its caption` | `Forwards::forward_how` with `hide_sender` (and `hide_caption`) | the picker's "Hide the sender" / "Leave out captions" first |
| `A forwards {msg} to {chat} with the comment {text}` | the comment as a message, then the forward | the picker's Comment first |
| `A sends {text} to {chat} without a link card` | `send_text` with `link.off` | type it, then the card's "Send without link preview" |
| `A sends {text} to {chat} with the link card above` | `send_text` with `link.above` | type it, then the card's "Above the text" |
| `A sends {text} to {chat} with a big link card` / `with a small link card` | `send_text` with `link.large` true / false, for a link whose card is of the other size by itself | type it, then the card's "Larger" / "Smaller" |
| `A sends {text} to {chat} with an effect` | `send_text` with the first effect of `Effects::message_effects` | the first effect of Send's menu |
| `A throws a die in {chat}` | `send_text` of 🎲 alone | send 🎲 |
| `A puts another picture in place of {msg}` | `Edits::replace_media` with other bytes | the message's "Replace the file" |
| `A sees that B read {msg}` | B is in `Readers::read_by` of it | the message's "Who read it" lists B |
| `A pins {msg}` / `A unpins {msg}` | `MessagePins` | the message's Pin / Unpin |
| `A stars {msg}` / `A takes the star off {msg}` | `Stars::set_starred`, and the message says so (`Extras::starred`) | the message's Star / Remove star |
| `A's starred messages have {text}` / `A's starred messages do not have {text}` | `Stars::starred` | the menu's Starred messages |
| `A pins {msg} and tells everyone` | `MessagePins::pin_with_notice` | the message's Pin, "Notify" ticked |
| `A unpins all messages in {chat}` | `MessagePins::unpin_all` | the pinned list's "Unpin all", confirmed |
| `A pins {chat}` / `A unpins {chat}` | `PinChats` | the chat's menu, Pin / Unpin |
| `A archives {chat}` / `A unarchives {chat}` | `Archive` | the chat's menu, Archive / Unarchive |
| `A marks {chat} unread` | `MarkUnread` | the chat's menu, Mark as unread |
| `A mutes {chat}` / `A unmutes {chat}` | `Mute` | the row's menu, Mute / Unmute; where Mute opens a menu, Until unmuted / Unmute in it |
| `A sets the draft {text} in {chat}` | `set_draft(A, chat, text)` (core) | type {text} in the field without sending, go back to the list |
| `A starts typing in {chat}` / `A stops typing in {chat}` | `Typing` with `Activity::Typing` / `Activity::Cancel` | type into the field / clear it and wait |
| `A starts recording a voice message in {chat}` | `Typing` with `Activity::RecordingVoice` | hold the record button |
| `A plays {msg}` | `Listened::open_content(A, chat, msg)` (what playing reports; nothing in ghost mode), then the file is downloaded | play it in the thread |
| `A opens {msg}` | as `A plays`, for a view-once photo: `SecretMedia` | open it (its Open pill) |
| `A translates {msg} into English` | `Translate` (to English) | the message's Translate |
| `A searches {chat} for {text}` | `Search` in the chat; again for a few seconds until it finds what the scenario sent that matches (a real network indexes a message a moment after it came) | the chat's Search, type {text} |
| `A searches all chats for {text}` | `Search` across chats (again until it finds what the scenario sent, as above) | the chat list's search, messages section |
| `A searches {chat} for messages from B` | `Search` in the chat, from B (its member search finds B; again until it finds what the scenario sent, as above) | a B message's "Messages from" |
| `A searches {chat} for {text} from B` | `Search` in the chat, text and from B (again until it finds what the scenario sent, as above) | "Messages from", then type {text} |
| `A searches the chat list for B's name` | `Search` for chats by name | type B's name in the chat list's search |
| `A pages {chat} back {n} pages` | `messages(A, chat, before)` {n} times, each before the oldest so far | scroll up until {n} older pages loaded |
| `A pages {chat} back to its first message` | `Backfill` (the first message) | the chat menu's Go to first message |
| `A votes {text} in the poll {text}` | `Polls` vote | tap the option |
| `A votes {text} and {text} in the poll {text}` | `Polls` vote with both options | tick both, Vote |
| `A takes back its vote in the poll {text}` | `Polls` retract | the poll's menu, Retract vote |
| `A creates a quiz {text} with the options {text}, the right one {text}, in {chat}` | `Polls` create (a quiz) | the chat menu's Create poll, with Quiz mode |
| `A creates a multiple-answer poll {text} with the options {text} in {chat}` | `Polls` create (multiple answers) (options are the comma-separated list) | the chat menu's Create poll |
| `A creates a poll {text} with a picture, and one for each of the options {text}, in {chat}` | `Polls` create with `photo` and `option_photos` | the chat menu's Create poll, a picture picked for the poll and for each option |
| `A closes the poll {text}` | `Polls` stop | the poll's menu, Stop poll |
| `A adds the option {text} to the poll {text}` | `Polls::add_poll_option` | the poll's "+ Add an option" |
| `A looks for {text} with {text} in {chat}` | `Search::find_messages` with that kind | the search's "More search options", the kind's tab |
| `A looks for {text} of before today in {chat}` | `Search::find_messages` with `before` the start of today | the same, with yesterday as the last day |
| `A looks for public posts with {text}` | `Search::find_messages` with `public`, one page only: a network counts these searches, and one it refuses fails the step | the search's "More search options", Public posts |
| `A goes to today in the calendar of {chat}` | `Jump::message_at` with the start of today | the chat search's calendar |
| `A sends the location {text} to {chat}` / `A sends the place {text} at {text} to {chat}` | `Locations` ("latitude, longitude") | the attach menu's Location, My location (the test's position), the name, Send |
| `A shares its live location {text} in {chat} for {n} minutes` | `LiveLocations` start | the attach menu's Location, Share live location, the time (not on Android: its service reads the phone's own position) |
| `A's live location moves to {text}` / `A stops sharing its live location` | `LiveLocations` move / stop, for each of `live_shares` | the device's position changes / Stop in the bar over the chat |
| `A sends the contact {text} with the number {text} to {chat}` | `Contacts` send | the attach menu's Contact, found by its number, Send |
| `A has the contacts {text} with B's number and {text} with the number {text}` | the contacts kept for `MatchContacts` (B's number is `phones.b` in the configuration) | Settings, Contacts, Import contacts from a file with those two cards |
| `A lets the network look for its contacts` | `MatchContacts` with A's contacts | Settings, Contacts, "Find contacts on …" on |
| `A schedules {text} in {chat} for {n} minutes from now` | `Scheduling` schedule | Send's menu, Schedule message, the time |
| `A moves the scheduled {text} one day later` | `Scheduling` reschedule (+1 day) | Scheduled messages, Reschedule |
| `A sends the scheduled {text} now` | `Scheduling` send now | Scheduled messages, Send now |
| `A deletes the scheduled {text}` | `Scheduling` delete | Scheduled messages, Delete |
| `A adds the sticker pack {text}` / `A removes the sticker pack {text}` | `Stickers` add / remove | open the pack from a sticker, Add / Remove |
| `A turns ghost mode on` / `off` | `set_ghost(A, true / false)`; on, up to 30 s until B no longer sees A online (A was online a moment before) | Settings, Ghost mode |
| `A always uses ghost mode with B` / `A never uses ghost mode with B` | kept by the run as the app keeps it: the steps after ask for no read, played or typing mark (always) or for all of them (never); with ghost mode on, the network only stays hidden (`stay_hidden`). Where the network has `hideOnline`, B goes on its list or off it (`hide_online`), and off it again after the scenario | the menu of the chat with B, Ghost mode, On with B / Off with B; a chat not open before is closed again, or it would read what B sends next |
| `A turns ghost mode on in {chat}` / `off in {chat}` | kept by the run in the same way, for that chat: it goes before B's switch and Settings | the chat's menu, Ghost mode, Only in this chat / As in Settings |
| `A turns the background download on` / `off` | `Backfill` for every chat, on / off | Settings, "Download all chats in the background" |
| `A sets auto-delete in {chat} to 1 day` / `A turns auto-delete off in {chat}` | `AutoDelete` 86400 / 0 | the chat menu's Auto-delete, 1 day / Off |
| `A opens the link to the channel {text}` / `... to the newest post of the channel {text}` / `A opens the invite link to the channel {text}` / `A opens a broken invite link` | `Joining` resolve | open the link from a message |
| `A joins the channel {text}` / `A leaves the channel {text}` | `Joining` join / leave | Join channel / the chat menu's Leave channel |
| `A comments {text} on {msg}` | `Comments` | Leave a comment, type, send |
| `A accepts the request from B` / `A declines the request from B` | `Requests::answer_request(chat, true / false)` | the requests list, Accept / Delete |
| `A deletes {chat}` / `A deletes {chat} for both sides` | `DeleteChats::delete_chat(chat, revoke false / true)`; for both sides only where the row's `can_delete_for_all` says so | the chat menu's Delete chat, its dialog's "Also delete for …" box left / ticked, Delete chat |
| `A makes a group {text} with B` | `GroupAdmin::create_group` with B's `own_user_id`, titled `<text> (crm-chat <nonce>)`, taken down at the run's end unless left | New group in the menu, B ticked, the title, Create |
| `A leaves the group {text}` | `GroupAdmin::leave_group`; a group the scenario made B leaves too; on Signal A makes B an admin first, as its only admin may not leave | the chat menu's Leave group, confirmed |
| `A looks for B on the network` | `People::find_people` with B's name (`names.third` for the stranger) | the search: B's name typed, then "Search on networks" |
| `A looks for B's number on the network` | `People::find_people` with B's number (the configuration's `phones.b`, else what B's own account says; never printed) | the same search with B's number |
| `A writes {text} to B from the people found` | `person_chat` with B from the people found, then `send_message`; B's chat with A is the one B then has the text in | the found person's Message, then the text sent in the chat that opens |
| `A asks B to be friends` / `A takes back the request to B` / `A accepts B's request` / `A declines B's request` / `A removes B from friends` / `A blocks B` / `A unblocks B` | `People::relate` with `Add` / `Cancel` / `Accept` / `Decline` / `Remove` / `Block` / `Unblock`, which B's `Person::actions` must offer | the button of that action on B's card (the people found, or the people asking A under Requests) |
| `A logs out` | `logout(A)` | Log out under Accounts in the menu |

## A: login

| Step | Network half | UI half |
|---|---|---|
| `A begins logging in by QR code` | `begin_login(id, Qr)` | the login page, the network the mock poses as in the list, QR |
| `A begins logging in with its phone number` | `begin_login(id, Phone(number))` | the login page, Telegram in the networks' list, phone, the number |
| `A begins logging in with a code for its phone` | `begin_login(id, Phone(number))` | the network's login page, "Link with a phone number instead", the number |
| `A is shown a code to type on its phone within {s} seconds` | the answer is `AuthStep::PairCode(code)`; the code is not logged | the code on the login page |
| `A begins logging in through the network's web page` | `begin_login(id, Web)` | the network's Log in |
| `A is shown a QR code within {s} seconds` | the answer is `AuthStep::Qr(link)` | a QR that decodes to a login link |
| `A is shown a different QR code within {s} seconds` | a later `AuthStep::Qr` with another link | the QR changes |
| `A elsewhere approves the QR code` | `ApproveLogin::confirm_qr(link)` on the second session | the mock approves |
| `A is asked for a code` | `AuthStep::Code` | a code field |
| `A enters a wrong code` / `A enters the code it was sent` | `submit(id, Code(..))`; the real code is read from A elsewhere (Telegram's service chat) | type it |
| `A is asked for a code again, told it was wrong` | `AuthStep::Code` with an error | the code field again, with the error |
| `A is asked for its e-mail address` / `... again, told it was wrong` | `AuthStep::Email` (with an error) | the e-mail field (with the error) |
| `A enters a wrong e-mail address` / `A enters its e-mail address` | `submit(id, Email(..))`: `nobody`, or `login.email.address` | type it |
| `A is asked for the code sent to its e-mail address` / `... again, told it was wrong` | `AuthStep::EmailCode` (with an error) | the e-mail code field, and the address with most of it hidden (with the error) |
| `A enters a wrong code from its e-mail` / `A enters the code sent to its e-mail address` | `submit(id, Code(..))`; the real code is read from the file `login.email.code_file` | type it |
| `A is asked for its password` / `... again, told it was wrong` | `AuthStep::Password` (with an error) | the password field (with the error) |
| `A enters a wrong password` / `A enters its password` | `submit(id, Password(..))` | type it |
| `A is asked to open the network's login page` | `AuthStep::Window` (`login_page()`) | the shell's login window opens |
| `the login page hands back A's session` | `finish_window(id, WindowLogin)` with the test account's saved cookies | the mock's login window finishes |
| `A is logged in` | `AuthStep::Done`; `accounts()` lists A | the chat list shows |
| `A is logged out` (check) | `accounts()` does not list A | the login page shows (in the apps, the networks' list) |
| `A elsewhere ends A's session here` | A elsewhere terminates the session (Telegram `terminateSession`, Meta's device list) | the mock ends it |

## A elsewhere: actions

In the network half "A elsewhere" is a `Peer` too (an `AccountPeer` on A's
second session), with `Conversation::Direct` meaning A's chat with B. Its
reads, sends, edits, deletes and reactions are `Peer` operations; pinning,
archiving, muting and drafts call the second session's `Network` directly.

| Step | Network half | UI half |
|---|---|---|
| `A elsewhere reads {chat}` | `mark_read` through the second session | the mock marks it read and sends the read update |
| `A elsewhere sends {text} to {chat}` | `send_message` through the second session | the mock adds an outgoing message and sends the update |
| `A elsewhere edits {msg} to {text}` / `A elsewhere deletes {msg} for everyone` | `Edits` / `Deletes` through the second session | the mock's edit / delete update |
| `A elsewhere reacts {emoji} to {msg}` | `react` through the second session | the mock's reaction update |
| `A elsewhere pins / unpins / archives / unarchives / mutes / unmutes {chat}` | the capability through the second session | the mock's chat update |
| `A elsewhere sets the draft {text} in {chat}` | `set_draft` through the second session | the mock's draft update |

## B: actions (Peer)

`Peer` is the trait in `crates/network/src/peer.rs`, with chats named by
`Conversation` (`Direct`, `Group(title)`, `Channel`, `Notes`). Besides
sending, replying, editing, deleting, reacting (adding or taking back) and
reading, it sends media, albums, stickers, polls and quizzes, votes,
forwards, pins, mentions, plays (`open_content`), goes offline and online,
pushes to A, and shows what B sees: its chats and messages, the receipts,
and A's typing and online status.

| Step | Network half (`Peer` = account B) | UI half (`Peer` = the mock's other side) |
|---|---|---|
| `B sends {text}` | `Peer::send(text)` in B's chat with A | the mock delivers it |
| `B sends {text} in {chat}` | `Peer::send` in that group, channel or topic | the same |
| `B sends {n} numbered messages {text}` [`in {chat}`] | `Peer::send` per message, in order | the same |
| `B sends a {kind}` | `Peer::send_media(sample of that kind)` | the mock delivers that kind with the sample's bytes |
| `B sends a {kind} of {n} MB` / `B sends a voice message of {n} seconds` | as above, with a generated file / voice sample | the same |
| `B sends a {kind} with the caption {text}` | `Peer::send_media(kind, caption)` | the same |
| `B sends a {kind} and a {kind} with the caption {text}` | `Peer::send_album` of the two, the words with the first: one message on Discord | the same |
| `B sends an album of {n} photos` | `Peer::send_album` | the same |
| `B sends a sticker from the pack {text}` | `Peer::send_sticker` | the same |
| `B sends a poll {text} with the options {text} in {chat}` | `Peer::send_poll` (public, single answer) | the same |
| `B sends a quiz {text} with the options {text}, the right one {text}, in {chat}` | `Peer::send_poll` as a quiz | the same |
| `B sends a poll {text} with the options {text} that others may add to in {chat}` | `Peer::send_poll` with `open` | the same |
| `B sends a quiz {text} with the options {text}, the right one {text}, explained {text}, in {chat}` | `Peer::send_quiz` | the same |
| `B sends the location {text}` / `B sends the place {text} at {text}` | B's `Locations` | the mock delivers it |
| `B shares its live location {text} for {n} minutes` / `B's live location moves to {text}` / `B stops sharing its live location` | B's `LiveLocations` | the same |
| `B sends the contact {text} with the number {text}` | B's `Contacts` | the same |
| `B posts {text} in the channel {text}` | `Peer::send` in the channel B owns (`Conversation::Channel`) | the same |
| `B posts a {kind} in the channel {text}` | `Peer::send_media(sample of that kind)` there | the same |
| `B has {text} in its own notes` | `Peer::send` to B's own notes (`Conversation::Notes`) | the mock has it |
| `B forwards {msg} to the chat with A` | `Peer::forward` | the same |
| `B replies to {msg} with {text}` | `Peer::reply` | the same |
| `B edits {msg} to {text}` | `Peer::edit` | the same |
| `B deletes {msg}` | `Peer::delete` (for everyone) | the same |
| `B reacts {emoji} to {msg}` / `B takes back the reaction {emoji} on {msg}` | `Peer::react` adding / taking back | the same |
| `B pins {msg}` | `Peer::pin` | the same |
| `B votes {text} in the poll {text}` | `Peer::vote` | the same |
| `B reads the chat with A` / `B reads the group {text}` | `Peer::read` | the mock sends A the read receipt |
| `B plays {msg}` | `Peer::open_content` | the mock sends A the played receipt |
| `B starts typing` [`in {chat}`] / `B stops typing` | `Peer::typing(Typing / Cancel)` | the mock sends the activity |
| `B starts recording a voice message` | `Peer::typing(RecordingVoice)` | the same |
| `B goes offline` / `B comes online` | `Peer::go_offline` / `Peer::go_online` (B's client stopped / started) | the mock's presence and delivery for B |
| `B mentions A in the group {text} with {text}` | `Peer::send` with a mention of A | the same |
| `A goes through the unseen mentions of {chat}, {text} the last` / `the unseen reactions of ...` | `Unseen::unseen` ends with that message; each one is named to `mark_read` | the chat opened, its "@" (or heart) button pressed until it goes; that message is on the screen |
| `B asks A to be friends` / `B accepts A's request` | B's own `People::relate` with `Add` / `Accept` about A, found by `names.a` (among those asking B, else `find_people`) | the mock's `/peer/<b>/relate` |
| `B sets the chat with A to delete new messages after 1 day` / `B sets the chat with A to keep new messages` | B's own test hands (`hands.rs`) set the chat's timer to 86400 / 0; done once A's row has it | the mock's `/peer/b/set_timer` |

## Checks: the chat list, unread, history

| Step | Network half | UI half |
|---|---|---|
| `{chat} shows {n} unread` | `chat_previews(A)` row `unread == n` | the row's badge reads n; no badge at 0 |
| `{chat} is {state}` | the row's `pinned`, `archived`, `marked_unread`, `muted`; `read` is `unread == 0 && !marked_unread` | the row's mark, its list (main or Archive), its badge |
| `A elsewhere sees {chat} {state}` | the same on the second session's `chat_previews` | the mock's record of the network's state for A |
| `{chat} is first in the chat list` | no chat of the main list in `chat_previews(A)` above it (pinned first, then by date; chats written within the same second tie, as times are seconds) | the first row |
| `{chat} has a photo in the chat list` | the row's `photo` in `chat_previews(A)`, and its file downloads | the row's avatar shows a photo, not a letter |
| `{chat} is in the chat list` / `is not in the chat list` | present / absent in `chat_previews(A)` (main list) | the row shows / does not |
| `A's chat list lists {chat}` | present in `chat_previews(A)` | the row shows |
| `A's chat list lists {chat} before A is connected` | in `chat_previews(A)` read the moment `restore()` returns, when the connection read then was not yet Ready | the row shows while the Connection status still shows |
| `the preview of {chat} reads {text}` | the row's `text` | the row's last-message line |
| `the preview of {chat} is its newest message` | the row's text equals the newest message of `messages(A, chat)` | the row's line equals the newest bubble once opened |
| `the preview of {chat} names A` / `names B` | the row's `by` is `ChatPreview::ME` / a name that is not | the row's line starts with "You: " / "B: " |
| `the preview of {chat} is marked read` | the row's `receipt == Read` | the row's double check |
| `{chat} has the draft {text}` / `{chat} has no draft` | the row's `draft` | the row's "Draft:" line, and the field when opened |
| `A elsewhere sees the draft {text} in {chat}` | the second session's row `draft` | the mock's record |
| `{chat} is among A's message requests` / `is not ...` | the requests list of the `requests` capability | the requests list |
| `the search lists {chat}` | the chat among `Search`'s chats by name | the row in the search's chats |
| `the last {n} messages of {chat} are, oldest first:` (table `from`, `text`) | the newest {n} of `messages(A, chat)`, oldest first, sender and text | the last {n} bubbles, with their side and text |
| `the chat with B has at least {n} pages of history` | B writes the rest, some 1.5 s apart, when the real chat is shorter (the last scenarios of a run delete it) | the mock seeds that much |
| `each older page of {chat} ends just before the page after it` | consecutive pages neither overlap nor leave a gap (ids and dates) | the thread has no repeated or missing message across pages |
| `A has the same last {n} pages of {chat} as B` | the ids of A's pages match `Peer`'s own paging | the mock's history matches what the page shows |
| `A has the same first message of {chat} as B` | `Backfill` equals `Peer`'s first message | the highlighted first bubble is the mock's first |
| `A sees the newest messages of {chat}` | `messages(A, chat)` answers with at least one message | the opened chat shows a bubble with text |
| `the background download counts more downloaded chats` / `makes no progress for {s} seconds` | `Backfill` events: the count rises / no event and no change in the client's records | Settings' line moves / is gone |
| `{chat} shows an unread mention` / `no unread mention` | the row's unread mention count | the row's @ mark |
| `{chat} has no unseen mention` / `no unseen reaction` | `Unseen::unseen` is empty and the row counts none | no such button in the open chat |

## Checks: messages

| Step | Network half | UI half |
|---|---|---|
| `A sees {text} from B in {chat}` | the message is in `messages(A, chat)`, incoming, sender B; with `within`, it also came on A's `updates` in time | {chat} open: the bubble shows (no reload); otherwise the row's line reads it |
| `A sees {text} from A in {chat}` | as above, `outgoing` | as above, on A's side |
| `{msg} is from B` | `sender` is B, by name | the bubble's sender name |
| `{msg} quotes only {text}` | `reply` is a part (`quoted`), of exactly that text | the quote above the text ends so, without what stands before it |
| `{msg} quotes {text}` / `quotes a deleted message` | `reply` names that message / a deleted one | the quote above the text |
| `{msg} now reads {text}, marked edited` | `text` and `edited` | the bubble's text and "edited" |
| `{msg} keeps its earlier text {text}` | `earlier` contains it | "show the original" shows it |
| `{msg} is gone from {chat}` | not in `messages(A, chat)` | no bubble |
| `{msg} stays in {chat}, marked deleted` | in history with `deleted` (secret media: `media.destroyed`) | the bubble, marked deleted |
| `{msg} shows the reaction {emoji} from A` / `from B` | `reactions` has it, chosen by that side | the reaction under the bubble (A's highlighted) |
| `A is offered B's name in {chat}` | `NamePeople::mentionable` for the start of B's name has B | B is in the list over the field; Enter puts the name in |
| `B is among those who reacted to {msg}, with {emoji}` | `WhoReacted::who_reacted` lists B with it | the message's menu, Reactions: B's row |
| `{msg} shows no reactions` | `reactions` empty | none shown |
| `{msg} shows it was forwarded from B` | `forward` names B; where the network does not say whose it was (WhatsApp, Discord), only that it was forwarded | the "Forwarded from" line |
| `{msg} shows {text} as bold` / `as a spoiler` | an `Entity` of that kind over that text | bold / veiled text |
| `{msg} shows a translation containing {text}` | the translation's text contains it | the translation under the message |
| `{msg} shows a custom emoji from the pack {text}` | an entity with a custom emoji of that pack | the emoji from its sticker |
| `A has {text} exactly once in {chat}` | one message of `messages(A, chat)` reads it, and it stays one | one bubble, and it stays one |
| `{msg} is not in {chat}` | not in `messages(A, chat)` | no bubble |
| `{msg} counts {n} comment(s)` | `comments == n` | "N comments" under the post |
| `A's own notes list the chat with B as a source` / `the notes saved from the chat with B include {text}` | `SavedTopics` list / its messages | the profile's Chats tab / its messages |

## Checks: marks on A's messages

| Step | Network half | UI half |
|---|---|---|
| `{msg} is marked sending` | `sending == Pending` | the spinner |
| `{msg} is marked sent` | `sending` absent, the network's id set | one check |
| `{msg} is marked delivered` / `is not marked delivered` | `Receipt::Delivered` (or later) for it | two grey checks |
| `{msg} is marked read` / `is not marked read` | the chat's `read_outbox` covers it (`ReadMark`: an id at or above its id, or `@` a time at or after its date) (or `Receipt::Read` for the newest) | two checks, the image named "Read" |
| `{msg} is marked sent or marked failed` | `sending` absent or `Failed`, never `Pending` past the bound; or, where the network has no message of a file before it is up (Messenger), none is there: the page keeps such a file | one check or the retry mark |
| `{msg} is marked played` / `is not marked played` | `listened` | the dot by its length goes / stays |

## Checks: media

| Step | Network half | UI half |
|---|---|---|
| `A receives a {kind} from B in {chat}` | an incoming message whose `media.kind` is that kind (or the kind the network makes of it, `arrives_as`) | the bubble shows that kind (img, Play video, the waveform, the circle, the file name) |
| `A receives a voice message of {n} seconds from B in {chat}` | that kind, `duration` within ±1 s | the length by the waveform |
| `A receives an album of {n} photos from B in {chat}` | {n} messages sharing one `album` id | one grouped bubble with {n} photos |
| `{msg} downloads whole, with the bytes B sent` | `file(A, file_id)` gives a file whose hash equals the sample's (where the network makes a file of its own of that kind, `keeps_bytes` false: a picture of the same size, a video of the same size and length, a voice message with the same sound) | the page's file loads; the saved copy's hash matches |
| `{msg} has the caption {text}` | the message's `text` | the text under the media |
| `{msg} belongs to the pack {text}` | the sticker's set | the pack it opens |
| `A sees download progress for {msg}` / `A sees upload progress for {msg}` | `Progress` events between 0 and 100% | the ring or bar on the bubble |
| `the shared media / files / voice messages of {chat} include {msg}`, `the shared links of {chat} include {text}` | `Profiles` shared media of that kind | the profile's Media / Files / Voice / Links tab |

## Checks: what B sees (Peer)

| Step | Network half | UI half |
|---|---|---|
| `B receives {text}` [`in {chat}`] | `Peer::received` has it, incoming | the mock got A's send |
| `B has {text} exactly once` | exactly one such message at B | one send reached the mock |
| `B has no more than one document from A` | at most one document from this run | at most one upload reached the mock |
| `B does not have {text}` | none at B for the quiet period; while B is offline and its side cannot be read, nothing reaches it (checked when it comes back) | the mock got none |
| `B receives {text} as a reply to {text}` / `as a comment on {text}` | its reply target / comment thread | the mock's record of the send |
| `B receives {text} not marked forwarded` / `B receives a photo without a caption` | no forward origin (and no caption) | the same |
| `B receives {text} marked forwarded` / `sent without sound` | the forward origin / `Message::silent` (Telegram: from the notification, waited for up to 45 s) | the same |
| `B receives A's photo as a file, with the bytes A sent` | the newest file from A is a document with that hash | the mock's upload |
| `B sees A's photo covered` | `media.spoiler` | the same |
| `B sees that A's photo can be seen once` / `goes {n} seconds after opening` | `media.secret`, `destruct.after` 0 (or none) / {n} | the same |
| `B receives {text} with a link card` / `without a link card` / `with the link card above` | a `link_preview` with a title / none / its `above_text` | the same |
| `B receives {text} with a big link card` / `with a small link card` | a `link_preview` that is `large` / is not | the same |
| `A reads the page of {msg} in the app` | its card says `article`, and `Articles::article` of it has text | "Read here" under the card; the article has text; closed again |
| `the animation of the reaction {emoji} plays for A` | `Effects::reaction_animation` has one, and its file loads | the animation over the chat |
| `B receives {text} with an effect` | `extras.effect` | the same |
| `A and B see the same number on the die` | `extras.dice.value`, above 0 and the same for both | B's record and the die in the page |
| `B sees another picture in place of A's photo` | the message's file has other bytes, and it is still one message | the mock's record |
| `B sees the option {text} in the poll {text}` | the poll at B | the mock's record |
| `B sees a picture for the poll {text} and for each of its options` | the poll's `media` and each option's | the same |
| `B receives a {kind}` (`of {n} seconds`, `from the pack {text}`) / `with the bytes A sent` | the kind (length, pack) / the hash (a re-encoded photo: its size, as above) | the mock's upload |
| `B receives the poll {text} with the options {text}` | the poll's question and options | the same |
| `B sees A's location at {text}` / `place {text} at {text}` / `live location at {text}` / `B sees that A's live location ended` | the location in a message since the scenario began, to about 10 m | the mock's record |
| `B sees A's contact {text} with the number {text}` | the contact in such a message | the mock's record |
| `B sees {msg} edited to {text}` / `B no longer has {msg}` | `Peer::received` | the mock's record |
| `B sees {text} as bold in {msg}` | the entity at B | the mock's record of the entities sent |
| `B sees the reaction {emoji} from A on {msg}` / `B sees no reaction from A on {msg}` | the reactions at B | the mock's record |
| `B sees {msg} read` / `B sees {msg} unread` | `Peer::view`: B's own message at or below the read mark B sees (`Peer::receipt` for the newest) | the mock received / did not receive A's read for it |
| `B sees {msg} played` / `not played` / `opened` / `B does not see {msg} opened` | `Peer::view`: the message's listened / viewed mark at B | the mock received / did not receive `open_content` |
| `B sees {msg} pinned` / `not pinned` | the chat's pinned message at B | the mock's record |
| `B sees A's vote for {text} in the poll {text}` / `B sees the poll {text} closed` | the poll at B (voters, closed) | the mock's record |
| `B sees A typing` / `B sees A recording a voice message` / `B no longer sees A typing` | `Peer::activity_of(A)` | the mock's record of A's reports |
| `B sees no activity from A` | no report at all, not even `Cancel`, for the quiet period | the mock got none |
| `B sees A online` / `B sees A offline` / `B does not see A online` | `Peer::presence_of(A)` | the mock's record of A's presence |
| `B's copy of {msg} goes after {n} seconds` / `B's copy of {msg} stays` | the message's `expires` at B: its date and {n} seconds / none (on Signal B reads first: the time runs from then) | the same of the mock's record |
| `B sees the chat with A delete new messages after {n} seconds` / `keep new messages` | the chat's auto-delete time at B | the mock's record |

## Checks: typing, presence, connection

| Step | Network half | UI half |
|---|---|---|
| `A sees B typing in {chat}` / `A sees B recording a voice message in {chat}` | an `Activity` event from B with that action | the header ("typing…") and the row |
| `A no longer sees B typing in {chat}` | a `Cancel`, or the activity's time ran out | the header and row are back |
| `A sees B online` / `A sees B offline` | `Status` events: `Online` / anything else | the header's status line |
| `A's connection reports {conn}` | a `Connection` event with that state (or the current state is it) | the Connection status line says so; `ready`: it is gone |
| `A is logged in` | `Connection` not `LoggedOut`; `accounts()` lists A | the chat list, no login page |

## Push and notifications

| Step | Network half | UI half |
|---|---|---|
| `A's push address is registered` | the harness's own Web Push receiver makes an address (the run's first one, again in each later scenario: Telegram limits `registerDevice`); `set_push_address(A, address)`; wait until the client says it registered it | the mock's push service gives the shell an address (Android: the distributor) |
| `A is given a new push address` | `set_push_address` with a second address while A's client is not connected | the shell is given a new address while closed |
| `A gets a push within {s} seconds` | the receiver gets a push for A's address in time and decrypts it (`aesgcm` or `aes128gcm`) | the mock's push reaches the shell |
| `A gets a push at the new address within {s} seconds` | as above, at the second address; none at the first | the same |
| `A is woken by a push` | `notices(A)` (it connects and catches up) | the mock sends a push without content; the shell wakes the account |
| `the push alone shows a notification for {chat}` | `pushed(A, payload)` without connecting returns a group for {chat} | the notification is up before the mock answers A's connection |
| `A has a notification for {chat}` / `A has no notification for {chat}` | after the push: `pushed(A, payload)` merged with `notices(A)`; otherwise `notices(A)`; a group with that `chat_id` / none | the notifier has one for that account and chat / none (Android: a notification tagged with them) |
| `A has {n} notification(s)` / `A has no notifications` | the number of groups in `notices(A)` | the notifier's count (Android: the posted notifications) |
| `the notification for {chat} is titled {text}` | the group's `title` ("B": B's name as A's account shows it, `names.b`) | the notification's conversation title |
| `the notification for {chat} shows {n} messages` | `notices.len()` | the number of lines |
| `the notification for {chat} shows, oldest first:` (table `from`, `text`) | exactly those `Notice`s in order, sender and text | exactly those lines, each with its sender |
| `A replies {text} from the notification for {chat}` | `reply_from_notice(A, chat, text)` (the shell's Reply calls it) | the notification's Reply, type, send |
| `A marks {chat} read from its notification` | `read_from_notice(A, chat)` (the shell's Mark read calls it) | the notification's Mark read |

The closed app that stays connected (`news`, `closed-app.feature`) is
Android's service; no other shell has one, and the UI half skips these:

| Step | Network half |
|---|---|
| `A closes the app, which stays connected` | `set_online(A, false)`; the time and `news`' count are kept |
| `A comes back to the app` | both are forgotten |
| `the closed app shows {text} in {chat} within {s} seconds` | `news` answers, and 0.3 s later `notices::unread_since` has {text} in {chat}'s group; counted from the end of the action before it. Nothing is looked for without news |
| `the closed app shows nothing of {chat}` | `notices::unread_since` has no group for {chat} |
| `the closed app sleeps for {n} seconds` | the whole process is stopped (SIGSTOP) for that long, as in a phone's deep sleep; B's client sleeps with it |

In the UI half every notification check reads the shell's notifier state:
the notifications the shell has decided to show, per account and chat, with
their title and lines, which the test reads on every shell (web, desktop,
Android). When an Android device is attached the same checks are made again
on Android's own notifications (tag, conversation title, lines), and the
actions (Reply, Mark read) are taken from them. The UI column above names
what both show.

"Comes down after a read or delete elsewhere" is split: every network
must take the notification down at the next wake (`A is woken by a push`),
and a `readPush` network without one, by its own push.

Mentions in a muted chat are left unasserted: Telegram notifies them by
default (`disable_mention_notifications` is off), the other networks
differ, and the app has not decided whether a mention breaks the mute. The
muted scenarios use messages without mentions.

## Feature checks

| Step | Network half | UI half |
|---|---|---|
| `{chat} shows the pinned message {text}` / `{chat} has no pinned message` | the chat's pinned message (`Pinned` events, the message's `pinned`) | the bar under the header |
| `the pinned messages of {chat} are {text}` | `MessagePins::pinned_messages`, newest first | the list behind "All pinned messages" |
| `A finds {text} and not {text}` / `A finds nothing` | what `find_messages` answered | the rows of the search |
| `A finds a public post with {text}` | a post `find_messages` answered has it, in any case of letters | a row of the search |
| `A is at the first message of today` | what `message_at` answered is the first of today in `messages(A, chat)` | the message jumped to |
| `A sees that B voted {text} in the poll {text}` | B is in `Polls::poll_voters_page` of that option | the option's "Who voted for" lists B |
| `the search finds {n} message(s)` | the result count | "1 of N" / no result |
| `the search finds {text} in {chat}` | a `FoundMessage` with that text in that chat | the result row / the highlighted bubble |
| `the newest message the search finds is {text}` | the first result | the message the search jumps to |
| `A sees B's location at {text}` / `place {text} at {text}` / `live location at {text}` / `A sees that B's live location ended` | as for B | the point under the map its card opens / "Sharing ended" on the card |
| `A sees B's contact {text} with the number {text}` | as for B | the contact's card |
| `the contact {text} is found on the network as B` / `is not found on the network` | the `MatchContacts` answer has that contact as B / does not have it | the contact's row in Contacts names the network and its page lists B's account / the row names none |
| `A shares no live location` | `live_shares` is empty | no bar over the chat or the list |
| `the poll {text} shows {n} vote(s)` | the poll's total | "N votes" |
| `the poll {text} shows {text} at {n}%` | the option's share | the option's percentage |
| `the poll {text} has no vote from A` | no option chosen by A | the options to tap again |
| `the poll {text} is closed` | the poll is closed | "Final results" |
| `the quiz {text} marks {text} wrong and {text} right` | the chosen option and the right one | the wrong and right marks |
| `the quiz {text} shows the explanation {text}` | the explanation | the Explanation note |
| `A cannot take back its vote in the poll {text}` | `Polls` retract is refused for a quiz | no Retract vote in the menu |
| `{text} is scheduled in {chat} for {n} to {n} minutes from now` / `for when B comes online` | `Scheduling` list has it, its time in that range / "when online" | the Scheduled messages list shows it with that time |
| `{chat} has {n} scheduled message(s)` | `Scheduling` list, its length | the list's rows; the header's Scheduled messages button at 0 is gone |
| `A's sticker packs include {text}` / `do not include {text}` | `Stickers` packs | the Stickers tab's packs |
| `{chat} deletes new messages after {n} seconds` / `{chat} keeps new messages` | the row's `auto_delete` | the chat menu's Auto-delete line |
| `A sees the channel {text} with its posts, not joined` | `Joining` resolve gives the channel, not a member, with posts | the channel opens with Join channel |
| `A sees the newest post of the channel {text}` | the resolved link names that post | the post shows highlighted |
| `A is shown the title {text} and its member count` | the invite's title and count | "Channel · N subscribers" |
| `A is told the invite link is broken or has expired` | `resolve` answers "invalid" | "This invite link is broken or has expired." |
| `A cannot write in the channel {text}` | the chat's permissions: no send | "Only admins can write here", no message field |
| `the channel {text} is in the chat list` / `is not in the chat list` | the row in `chat_previews(A)` | the row |
| `the topic {text} of the forum {text} shows {n} unread`, `the preview of the topic ...` | `Forums` topic row | the topic's row |
| `B is among the people A found` | a person of B's name among `find_people`'s answer | B's card among the network's results |
| `A has asked B to be friends` / `has not ...`, `B is A's friend` / `B is not A's friend`, `B is blocked` / `B is not blocked` | `People::person(B)`'s `relation`: `Asked`, `Friend`, `Blocked` | B's card (the people found, or B's profile) says "Request sent", "Friends", "Blocked" |
| `B is among the people asking A` / `is not ...` | B in `People::people_asking` with `Asks` | B among the people asking under Requests |
| `{chat} can be deleted for B too` | the row's `can_delete_for_all`; a network that deletes a chat for this account only fails here | the Delete chat dialog has "Also delete for …" |

## Stories, profile photos and posts

`scenarios/stories.feature` and `scenarios/profile-photos.feature`. Stories
are watched unseen: no call tells their author that A looked
(`docs/plans/people.md`). The trait has no call to put a story up, so on a
real network the harness does it on B's account through that crate's
`testing` hooks (`integration/networks/src/hands.rs`): one for the run, which
only A may see, taken down at its end (Telegram's stays up its day for the
next run: an account may post only a few a week). A network without such hooks needs one
put up by hand; the mock seeds them (crates/mock-network's `stories.rs`).

| Step | Network half | UI half |
|---|---|---|
| `B has a story` | puts one up unless the run did; B is among A's `Stories::story_authors` within a minute | the mock's `story_views` has one (seeded), else `post_story` |
| `B has a profile photo` | when A sees none, B's account gets the sample picture (`samples/profile.jpg`), deleted at the run's end | the mock seeds B's |
| `B has posts` | `Posts::posts` of B's has one; else B's story goes up, which is kept on the profile | the mock seeds B's (a photo, an album of 3, a video, a text) |
| `A watches B's stories` | `Stories::stories` of B's, and each one's file through `file` | the row's "Stories of B", Next story through each, Close stories |
| `A replies {text} to B's story` | `Stories::reply_to_story` on B's first story that takes one | the viewer's "Reply to story" box, Send reply, "Reply sent" |
| `A reacts to B's story` | `Stories::react_to_story` on the story of B's this run put up, else B's newest one A may react to: a heart where the network takes one, else its first emoji. One left from before is taken back first | the viewer's heart, or the first reaction there is, on B's first story; it is lit once the network answered |
| `A takes the reaction to B's story back` | the same with "" | the lit reaction again; none is lit |
| `B's story shows A's reaction` / `B's story shows no reaction of A's` | the emoji given is chosen / none is chosen among the reactions of the story's message, asked anew | the reaction is lit / none is, in the viewer opened anew |
| `B sees A's reaction to B's story` / `B does not see A's reaction to B's story` | B's account, through its test hooks: Telegram's list of who saw the story, WhatsApp's reactions on the status; without hooks, the emoji in A's message in B's chat | the mock's `story_views` has A's emoji / none of A's on the story |
| `A opens the profile photos of {chat}` | `ProfilePhotos::profile_photos` of the person (`People::person_of_chat`, else the stories row by name), `chat_photos` of a group; each one's file | the profile's photo, which opens the media viewer |
| `A opens B's posts` | `Posts::posts` of B's, the first one's files | the profile's Posts tab |
| `A sends B's newest post to {chat}` | sends the newest post's link as a text there; a B with no public name, whose posts have no link, is given one first | the first post's "Send to chat" in the viewer, then the forward picker's row |
| `B is among the people with stories` | among `story_authors`, by name or by the chat with B | the row's "Stories of B" button |
| `B is not told that A saw B's stories` | negative: 15 s later B's account counts no more viewers of the story than before (through the hooks above), and nothing from A reached B's chat with A | negative: the mock's `story_views` names no viewer of B's stories |
| `A puts up the story {text} for B` / `A puts up a photo with {text} as a story for B` | `OwnStories::post_story` with the choice that takes picked people, B alone | Menu → Add a story: the words, the sample photo, "Only the people I pick", B, Put up |
| `A takes A's story {text} down` | `OwnStories::delete_story` of the one with those words; it is gone from A's own | the row's "Your stories", Delete |
| `B sees A's story {text}` / `B does not see A's story {text}` | B's `Stories::stories` of A | the mock's `stories_of` for B |
| `A sees B's profile photos` | at least one, each a photo with a file | the viewer shows "1 of N" and the photo large |
| `A sees B's posts` | at least one, each with media or words | the grid has the photo, the album of 3, the video and the text; the album opens "1 of 3" in the viewer |
| `B receives the link of B's newest post in {chat}` | B has a message from A with the link there | the mock's record: A's message there with B's post's link |
| `A adds a profile photo` | notes the ids of A's photos B sees, then `OwnPhotos::add_own_photo` with the sample JPEG (`samples/profile.jpg`) | the same note (the mock's `photos`), then Settings → the account → "Photos of …" → Add photo with the sample |
| `A adds a photo to {chat}` | as above, of the group's photos, `add_chat_photo` | as above, the group's profile → Change photo → Add photo |
| `A deletes A's new profile photo` / `A deletes the new photo of {chat}` | `delete_own_photo` / `delete_chat_photo` of the one the add answered with; it is gone from the answer | the dialog's "Delete current photo"; the dialog no longer has it |
| `B sees A's new profile photo` / `B sees the new photo of {chat}` | B's `profile_photos` of A (`People::person_of_chat` of B's chat with A) / `chat_photos` has an id B did not see before the add | the mock's `photos` for B has one not there before |
| `B no longer sees A's new profile photo` / `B no longer sees the new photo of {chat}` | B sees no id it did not see before the add | the same, through the mock |

## Bios

`scenarios/bio.feature`. Each scenario notes what was there and its last step
puts it back; when a step before that fails, a live test account keeps the
test's text. On WhatsApp the two accounts must see each other's "about"
(contacts, or its privacy set to everyone), and on Telegram B must be allowed
to see A's bio.

| Step | Network half | UI half |
|---|---|---|
| `B's bio is {text}` / `B's old bio is put back` | `OwnBio::set_own_bio` on B's account | the mock's `set_bio` as B |
| `A changes A's bio to {text}` / `A removes A's bio` / `A's old bio is put back` | `OwnBio::set_own_bio` on A's; the answer is the new text | Settings → the account → "Bio of …", the field, Save; the panel closes |
| `A tries a bio one character too long` / `A is told the bio is too long` | one more character than `BioText`'s limit is an error that says so | the panel reads "Too long by 1" and Save is off |
| `A's bio is still {text}` | `OwnBio::own_bio` | the panel, opened again |
| `B sees the bio {text} of A` / `B sees no bio of A` | B's `People::person_of_chat` of the chat with A | the mock's `person` as B |
| `the profile of {chat} says {text}` | `Profiles::chat_profile`, else `People::person_of_chat` | the chat's profile shows it, once, its emoji as pictures |
| `the description of {chat} is {text}` / `the old description of {chat} is put back` | `Profiles::set_description` by A, who needs the right to | the mock's `set_description` as B |

## Voice messages read by the network

`scenarios/speech.feature`. The network's own recogniser is the second
choice (docs/plans/voice-to-text.md); each run asks for one text, which costs
a live account one of its tries, and a refusal in words is an answer. The
device's own is `scenarios/ui-only/speech.feature`, with a pretended
recogniser (`crates/speech/src/posed.rs`).

| Step | Network half | UI half |
|---|---|---|
| `the network says what it still reads for A` | `SpeechToText::speech_allowance` | the mock's `speech` sets 2; Settings → Transcription says "2 left" |
| `A has the network read {msg}` | `SpeechToText::transcribe` | Settings → Transcription → the network's servers, then the message's button |
| `A has the network's text, or its reason` | the text, not made on the device, or an error that says why | the mock's text under the message |

## Grey lines

`scenarios/service-lines.feature` (`serviceLines`), and `ui-only/` for a kind
of message the client cannot show.

| Step | Network half | UI half |
|---|---|---|
| `{chat} tells that A {text}` / `{chat} tells that B {text}` | a message with `Message::service` whose words are "You …" or B's name and the text | a grey line in the thread |
| `B leaves the group {text}` | B's client leaves a group the run made | the mock tells that B left |

## The account's settings

`scenarios/settings.feature`. Each scenario puts back what it changed; when a
step before that fails, the network half does so at the run's end. Ending a
login and changing a password or an e-mail are not in this list: no real
account does them, and they are UI-only steps on the mock.

| Step | Network half | UI half |
|---|---|---|
| `A's devices list this app, and it cannot be ended` | `Devices::devices`: the first is `current` and not `can_end` | Settings → the account → Devices: the first row says "This app" and has no Log out |
| `A adds {text} to A's name` / `A's old name is put back` | `OwnProfile::change_details`: the last name, or after the one name where there is no last one | "Name and username", the field, Save |
| `B sees A by a name with {text}` / `… without {text}` | B's `People::person_of_chat` of the chat with A | the mock's `person` as B |
| `A changes A's birthday to 29 February` / `A's birthday is 29 February` / `A's old birthday is put back` | `OwnProfile::change_details`, without a year / `own_details` | the same page's fields |
| `A lets nobody see A's bio` / `A always lets B see A's bio` / `A's old privacy is put back` | `Privacy::set_privacy` of the bio, B by A's `person_of_chat` | "Privacy" → Bio: the list, and "Name someone" |
| `A sets auto-delete in new chats to 1 day` / `A's old timer for new chats is put back` | `AutoDelete::set_new_chat_timer`, and read again | "Disappearing messages in new chats" |
| `A's blocked people name B` / `… do not name B` / `A unblocks B from the list` | `BlockedList::blocked`, every page / `unblock` | "Blocked people" |
| `A clears the files of the chat with B` / `A clears all files` | `Storage::clear_storage` | "Storage" → Clear, and yes |
| `the chat with B takes no space on A's device` | `Storage::storage` does not list the chat | the page's list does not |
| `A is told whether A's account has a password` | `AccountPassword::password_state` answers | the page says it is on, or that there is none |

## What may be written where

`scenarios/rights.feature`. A's own rights are what is checked, so B owns the
channel and the group: the network half makes `Quiet group` with B's account
and B deletes it at the end; the mock has one made by `own_group`. Where the
network has `writeRules`, `A cannot write in the channel {text}` reads them
too.

| Step | Network half | UI half |
|---|---|---|
| `B makes A an admin of the channel {text} who may post` / `B makes A a plain member of the channel {text}` | B's `Moderation::set_role`; then A's `WriteRules::write_rule` follows | the mock's `role` |
| `A is a plain member of B's group {text}` | B's `GroupAdmin::create_group` with A | the mock's `own_group` |
| `B lets only admins write in the group {text}` / `B lets everyone write …` / `B lets nobody send photos …` | B's `Moderation::set_refused` | the mock's `refused` |
| `B sets slow mode of {n} seconds in the group {text}` | B's `Moderation::set_slow_mode`; on Telegram a small group becomes another chat | the mock's `slow_mode` |
| `A cannot write in the group {text}` | the rule and the chat's row are closed, and a message is refused | "Only admins can write here" in the composer's place |
| `A cannot send a {kind} to {chat}` | the rule refuses that kind and no other thing | a dropped photo: "Photos are not allowed here" |
| `A has to wait before the next message in the group {text}` / `A may write again in the group {text}` | `WriteRule::next_at` | the countdown in the Send button's place, and it gone |

## What A finds again, and sets for itself

`scenarios/found.feature`. The page's half works in the panels a person opens
(`web/src/asideView.ts`). Each scenario puts back what it set.

| Step | Network half | UI half |
|---|---|---|
| `{msg} is among the mentions of A` / `is not among the mentions of A` | `MentionsInbox::mentions_of_me`, four pages at most | the panel "Mentions and kept messages", its tab Mentions |
| `A takes {msg} off the mentions` | `MentionsInbox::drop_mention` | the row's "Take off this list" |
| `A keeps the message {msg}` / `A keeps {msg} no longer` | `KeptMessages::keep_message` | the message menu's Keep / the row's "Take off this list" |
| `{msg} is among what A kept` / `is not among what A kept` | `KeptMessages::kept_messages` | the panel's tab Kept |
| `A wants to hear of {chat} only when mentioned` / `A wants to hear of everything in {chat}` | `Mute::set_notice_level` | the row's menu, Mute, Sounds |
| `{chat} tells A only of mentions` / `{chat} tells A of everything` | `Mute::notice_level` | the same panel's choice |
| `A mutes {chat} for an hour` | `Mute::mute_for`, 3600 seconds | the row's menu, Mute, For an hour |
| `A plans the event {text} at {text} in the group {text}` | `GroupEvents::make_event`, an hour from now, for an hour | the group's profile → Events → New event, tomorrow from 18:00 to 20:00 |
| `the group {text} plans {text} at {text}` / `B finds {text} among the plans of the group {text}` | `GroupEvents::group_events` of A / of B | the profile's Events / the mock's plans |
| `A comes to {text} in the group {text}` / `A does not come to {text} in the group {text}` | `GroupEvents::join_event` | the event's Interested |
| `A is among those who come to {text} in the group {text}` / `A is not among those who come to {text} in the group {text}` | `mine` of the event, and that someone is counted | the same button's state, and the count |
| `A is to be shown as {text} with the words {text}` / `A's own status is {text} with the words {text}` | `OnlineStatus::set_own_status` / `own_status`; the words are online, away, busy, hidden | Settings → the account → Status |
| `A gives itself the note {text}` / `A's own note is {text}` | the same two, by their words only; "" takes it away | Settings → the account → Status |
| `A notes {text} on B` / `A's note on B reads {text}` | `PersonNotes`; a note already there is never written over: the step fails | B's profile → Note |
| `A goes by {text} in the group {text}` / `A's name in the group {text} is {text}` | `OwnNames`, in a server | the group's profile → Your name here |
| `A starts the thread {text} in {chat} with {text}` / `the forum {text} has the thread {text}` | `Forums::start_thread`, its name marked for the run / `forum_topics` | the topic's menu → New thread / the topic's row opens |
| `A opens B's invite to the forum {text}` / `the invite leads to the forum {text}` | B's `Joining::invite_link`, A's `open_link`: nobody joins | the link pressed in a message / the dialog names the forum |

## Communities

`scenarios/communities.feature`. The page's half works in the panel
"Community", opened from the group's profile. A second run finds nothing left:
each scenario ends its community, and the run takes down the groups.

| Step | Network half | Page half |
|---|---|---|
| `A makes the community {text} of the group {text}` | `Communities::make_community` | New community with this group |
| `the group {text} is in the community {text}` / `the group {text} is in no community` | `Communities::community_of`, with a group for announcements / with none | the panel's title and its announcements / "This group is in no community" |
| `A makes the group {text} in the community of the group {text}` | `Communities::make_community_group` | New group; the new chat opens |
| `the community of the group {text} has the group {text}` | the group is listed, and A is in it | the row opens it |
| `A takes the group {text} out of its community` / `A puts the group {text} into the community {text}` | `take_out_of_community` / `put_in_community`, one of `own` | Take this group out / Put into … |
| `A ends the community of the group {text}` / `B ends the community of the group {text}` | `Communities::end_community` of A / of B | End the community, asked once more / the mock's `end_community` |
| `B has the community {text} with A in the group {text} and not in the group {text}` | B makes both groups and the community | the mock's `community` |
| `A joins the group {text} from the community of the group {text}` | `Communities::join_community_group` | the row's Join; the chat opens |

## Quick replies

`scenarios/quick-replies.feature`. One is changed by keeping it again.

| Step | Network half | Page half |
|---|---|---|
| `A keeps the quick reply {text} with {text}` | `QuickReplies::save_quick_reply`, with the id of one that has the shortcut | Quick replies in the menu: New quick reply, or Change |
| `A has the quick reply {text} with {text}` / `A has no quick reply {text}` | `QuickReplies::quick_replies` | the list, and the mock's `quick_replies` |
| `A sends the quick reply {text} to {chat}` | its text is sent | "/" and the shortcut, Enter puts the text in, Send sends it |
| `A deletes the quick reply {text}` | `QuickReplies::delete_quick_reply` | Delete quick reply |

## Looking after groups, channels and folders

`scenarios/rooms.feature`, and `ui-only/rooms.feature` for what only the mock
brings about (badges, more people online). A owns all of it: the network half
makes `Own group`, `Own forum` and `Own channel` with A's account, titled for
the run, and takes them down at its end; the mock has the first two made by
`own_group`, and A makes the channel in the page. B removed by an earlier
scenario is added again. On Telegram the group is a supergroup, as a small
one has no tags, log or links that ask.

| Step | Network half | UI half |
|---|---|---|
| `A has the group {text} of its own with B in it` / `A has the forum {text} of its own` | `Joining::create_chat` and `add_member` (else `GroupAdmin::create_group`) / `Forums::create_forum` | the mock's `own_group` with `owner: "a"` |
| `A has the channel {text} of its own` | `Joining::create_chat` | Menu → New channel |
| `the group {text} has {n} members` | `Members::members` | the Members panel, and the header's words where the network has `profile` |
| `B is a member of the group {text}` / `B is an admin of the group {text}` / `B is an admin of the group {text} called {text}` / `B is not in the group {text}` | B's `Member::role` and `tag` there | B's row in the Members panel |
| `B lets nobody add them to the group {text}` | B's `Privacy::set_privacy` of `Groups`, nobody; it is put back once B came by the invite, or at the run's end | the mock's `shy` |
| `A cannot add B to the group {text}` | `Joining::add_member` is refused, and B stays out | Add people, B ticked: the panel says why |
| `A sends B an invite to the group {text}` | `Joining::invite_member` | the same panel's "Send an invite" |
| `B takes the invite to the group {text}` | the button under the invite in B's chat with A (`Bots::press_button`) | B has the invite; the mock's `take_invite` |
| `A makes B an admin of the group {text}` / `A makes B an admin of the group {text} called {text}` / `A makes B a plain member of the group {text}` / `A removes B from the group {text}` | `Moderation::set_role`, `set_tag` | "Change B" in the Members panel |
| `the recent actions in the group {text} name B` | `Moderation::admin_log` | the Recent actions panel |
| `A puts {text} before the name of the group {text}` / `A takes {text} off the name of the group {text}` | `EditChat::set_title` | Edit group |
| `B sees {text} before the name of the group {text}` / `B sees the group {text} by its old name` | the title in B's chat list | the open chat's title, and the mock's |
| `A makes an invite link to the group {text} that asks` / `A ends that invite link of the group {text}` | `InviteLinks::make_link`, `end_link` | the Invite links panel |
| `A opens the invite link to the group {text}` | `Joining::invite_link`, then `open_link` | open the group's link from a message |
| `B asks to join the group {text} by that link` | B's `Joining::join_by_invite` answers `Requested` | the mock's `ask_to_join` |
| `B is among those who ask to join the group {text}` / `A lets B into the group {text}` | `InviteLinks::join_asks`, `answer_ask` | the Requests to join panel |
| `that invite link of the group {text} has ended` | `InviteLinks::invite_links` | the mock's `room` |
| `A clears the history of the group {text}` | `ClearHistory::clear_history` for A alone | Clear history, for everyone not ticked |
| `A clears the history of the group {text} for everyone` / `neither A nor B has {text} in the group {text}` | `ClearHistory::clear_history`; both accounts' messages | Clear history; the page and B's view |
| `A makes the topic {text} in the forum {text}` / `A renames the topic {text} in the forum {text} to {text}` / `the forum {text} has the topic {text}` | `Forums::create_topic`, `edit_topic`, `forum_topics` | New topic, "Change topic …" |
| `A pins the topic {text} in the forum {text}` / `A closes the topic {text} in the forum {text}` / `the topic {text} in the forum {text} is pinned` / `… is closed` | `Forums::set_topic_pinned`, `set_topic_closed` | the topic's panel; the mock's `room` |
| `A has the forum {text} made in the app` | `RunForums::new_forum`: the run's one forum, `crate::servers` | Menu → New server |
| `A makes the topic {text} for messages in the forum {text}` / `… for posts …` | `RunForums::new_topic`, after deleting one of that name | New topic, "What it is for" |
| `A deletes the topic {text} in the forum {text}` / `the forum {text} has no topic {text}` | `RunForums::delete_topic`; `forum_topics` | the topic's panel, then its question |
| `A makes the group of topics {text} in the forum {text}` / `A deletes the group of topics {text} of the forum {text}` / `the forum {text} has the group of topics {text}` / `… has no group of topics {text}` | `RunForums::new_topic_group`, `delete_topic_group`, `topic_groups` | New topic → Groups of topics |
| `A renames the group of topics {text} of the forum {text} to {text}` (UI only) | `RunForums::rename_topic_group` | New topic → Groups of topics → Save |
| `A renames the forum {text} to {text}` / `the forum {text} is in A's list, and {text} is not` (UI only) | `EditChat::set_title` | the forum's profile → Edit |
| `A makes an invite link to the forum {text}` | the run's one invite (`InviteLinks::make_link`: a day, one person) | Invite links → New link |
| `B comes into the forum {text} by that link` / `B is in the forum {text}` | `Joining::join_by_invite`, unless B is in it; B's list | the mock's `come_in`; its `room` |
| `A ends that invite link of the forum {text}` / `that invite link of the forum {text} has ended` | `InviteLinks::end_link`; `invite_links` | Invite links → End; the mock's `room` |
| `A makes the folder {text} with {chat} in it` / `A deletes the folder {text}` | `EditFolders::save_folder`, `delete_folder` | Menu → Folders |
| `{chat} is in the folder {text}` / `A has no folder {text}` | the row's `folders`, `EditFolders::folder_rules` | the folder's tab |
| `the group {text} is among the groups A shares with B` | `Related::common_groups` | the Groups in common panel |
| `the post {text} in the channel {text} says how many saw it` | `Message::views` is above 0 | the mock's `views`, then the count under the post |
| `A moves {chat} above {chat}` / `{chat} is above {chat}` | `PinChats::order_pinned`; the rows' `order` | "Move up" in the row's menu; the list |

### Only on the network itself

`scenarios/live-only/rooms.feature` and `told.feature` (`steps/live_rooms.rs`). It uses the steps
above too. `Strict group` and `Second group` are made as `Own group` is; the
folders and links a failed scenario leaves are deleted at the run's end.
`@only:<network>` marks what only that network can do, what needs its test hooks
(`hands.rs`) or a channel of its own. In the UI half it is what only that network
has on its page: such a scenario runs only while the mock poses as it.

| Step | Network half |
|---|---|
| `A has the posts in the channel {text} signed` | the test hook `sign_posts` (the app does not offer it) |
| `the post {text} in the channel {text} says that A wrote it` | `Message::author` is the name in A's `own_details` |
| `the folder {text} is before the folder {text}` / `A puts the folder {text} before the folder {text}` | the newest `LiveEvent::Folders`; `EditFolders::order_folders`, in which A's other folders keep their order |
| `A's folders are as they were` | the newest `LiveEvent::Folders` is the one from before the scenario's first folder |
| `A makes a link to the folder {text}` / `A ends the link to the folder {text}` | `EditFolders::folder_link`, the same one when asked again; the test hook `end_folder_link` |
| `B sees the folder {text} with {n} chat behind that link` / `that link leads B to no folder` | the test hook `read_folder_link` on B's account, which joins nothing |
| `B is not in the channel {text}` | B's chat list |
| `A looks at the public channel {text}` / `that channel has the badge {text}` / `channels like that channel are named` | `Joining::open_link`; `ChatProfile::badge`; `Related::similar_channels`. A does not join |
| `A gives the newest post of the channel {text} the reaction {text}` | `react` to the newest post in the channel A joined |
| `the newest post of the channel {text} has the reaction {text} for A and B` | the newest post's `reactions` in A's and B's account, with a count |
| `A has the group {text} of its own that B was never in` | `Joining::create_chat` with nobody else in it; taken down at the run's end |
| `the group {text} tells A that A {text}` / `the group {text} tells A and B that A {text}` | a grey line in A's chat that begins with "You", and one in B's that does not; "…" stands for a name |
| `the group {text} says how many are online, B among them` | `Profiles::count_online` for the time of the check; `ChatProfile::online` is the number of members who are online, and a `LiveEvent::Headcount` said the same |
| `B reads {text} in the profile of the group {text}` | B's `chat_profile` |
| `A lets B write nothing in the group {text}` / `A bans B from the group {text}` / `A lifts B's ban from the group {text}` | `Moderation::set_role`: `Restricted`, `Banned`, and `Member` as the page sends it |
| `A adds B to the group {text}` | `Joining::add_member` |
| `the group {text} lists B as restricted` / `the group {text} lists B as banned` | `Members::members` with that filter |
| `B cannot write in the group {text}` / `B can write in the group {text}` | B's `write_rule`; a message of B's is refused |
| `B cannot come back into the group {text} by its link` | B's `join_by_invite` fails |
| `A clears the time of {text} from the group {text}` | `ClearHistory::clear_history` for A alone, from and to the second it was sent in (the page sends whole days) |
| `the group {text} has {text} and not {text} for A` / `B has both {text} and {text} in the group {text}` | the newest page of each |
| `A marks the groups {text} and {text} read` / `A mutes the groups {text} and {text}` | `set_chat_read` and `set_muted` for each, as the page does for chosen chats; A's other chats are left alone |
| `the groups {text} and {text} have something unread` / `the groups {text} and {text} have nothing unread` | the rows' `unread` |
| `A mutes the topic {text} in the forum {text}` / `the topic {text} in the forum {text} is muted, and the forum is not` | `Forums::set_topic_muted`; `ForumTopic::muted` and the forum's row |
| `A marks the topic {text} of the forum {text} read in the list` (UI only) | `Network::mark_read` of the topic | the button "Mark topic … as read" on its row |
| `the unread mark of the group {text} is grey` / `the unread mark of the topic {text} in the forum {text} is grey` (UI only) | `ChatPreview::muted`, `ForumTopic::follows_mute` | the badge's colour |
| `A gives the topic {text} in the forum {text} an icon` / `the topic {text} in the forum {text} has that icon` | `Forums::topic_icons`, `edit_topic`; `TopicInfo::emoji` |

`scenarios/live-only/run-forums.feature` (`steps/run_forums.rs`), with the
steps above. Where the network has `runForums`, `A and B are in the forum
{text}` means the one forum the run makes (`src/servers.rs`), whatever it is
called, with B in it by the run's one invite. A run with a failure leaves it up
and the next one takes it over; a run that passes deletes it, but only if its
title has the runs' mark and A owns it. `CRM_CHAT_SERVER=keep` or `=drop`
decides otherwise.

| Sentence | Means |
|---|---|
| `B has the forum {text} with the topic {text}` | `Forums::forum_topics` of B |
| `B answers {text} in the post {text} of the topic {text} of the forum {text}` / `A reads {text} in the post …` | the post is a topic listed in its topic |
| `the topic {text} of the forum {text} opens at {text}` | the first message past `ForumTopic::read_inbox` |
| `A lets nobody write in the topic {text} of the forum {text}` / `A lets everyone write in …` / `B may write in …` / `B may not write in …` | `Moderation::set_refused`; B's `write_rule` |
| `A lets one message in {n} seconds into the topic {text} of the forum {text}` | `Moderation::set_slow_mode`, 0: off; B's `write_rule` |

`scenarios/live-only/looks.feature` (`steps/live_looks.rs`):

| Step | Network half |
|---|---|
| `A gives {chat} the network's first theme` / `A gives {chat} its usual look` | `ChatThemes::set_chat_theme` with the first of `chat_themes`, or with none |
| `{chat} has the network's first theme` / `{chat} has its usual look` | `ChatThemes::chat_theme` |
| `B reads A's note {text}` | `OnlineStatus::status_text` of the chat with A, in B's app |
| `A translates B's words {text} into English` | B sends them without the run's mark; `Translate` (to English) |

`scenarios/live-only/online.feature` (`steps/live_online.rs`), for a network
with one switch for being seen online (`PrivacyKey::ActivityStatus`):

| Step | Network half |
|---|---|
| `A and B show when they are online` | `Privacy::privacy` of each account, noted before the first change; `set_privacy` where it is off |
| `A and B show when they are online as before` | what was noted is set again and read back; the run does it at its end where a scenario failed before |

`scenarios/live-only/mute.feature`:

| Step | Network half |
|---|---|
| `A mutes {chat} for {n} seconds` | `Mute::mute_for` (`steps/found.rs`) |
| `A's open app shows {chat} {state}` | the chat's newest `LiveEvent::Preview`, with nothing asked for again (`steps/checks.rs`) |

`scenarios/live-only/files.feature` (`steps/live_files.rs`):

| Step | Network half |
|---|---|
| `A sends a {kind}, a {kind} and a {kind} with the caption {text} to {chat}` | `Albums::send_album` of the three, the words with the first |
| `A and B have the {kind}, the {kind} and the {kind} of {text}` / `A and B have the {kind} and the {kind} of {text}` / `A and B have only the {kind} of {text}` | on both sides the message with those words, and those with its `album` id, are of exactly these kinds in this order |

## Capability tags

The network half runs a scenario or feature tagged `@late` after the others,
as it needs what they leave (`history.feature`: a long chat), and one tagged
`@last` after those, as it takes that away (`delete-chat.feature` empties the
chat with B).

A scenario tagged `@needs:<capability>` is skipped, and reported as
skipped, on a network without it. The names are the trait crate's
vocabulary (`crates/network/src/vocabulary.rs`: camelCase, never renamed),
read off a network by `Capabilities::of`; the mock has every one, so the UI
half runs everything. What only the core trait needs (chat list, history,
text, replies, reactions, files, read, push address) has no tag.

From the vocabulary:

| Tag | The network can | From |
|---|---|---|
| `edit` | edit sent messages, and report edits | `Edits` |
| `delete` | delete a message, and report deletes | `Deletes` |
| `deleteForAll` | delete A's own message for everyone, and not only for A (Google Messages, X and TikTok cannot) | `Deletes::for_all` |
| `kept` | keep a copy of what others edit and delete (earlier texts, deleted messages and their files), and forget it | `DeletedMessages` |
| `forward` | forward a message, keeping its origin | `Forwards` |
| `albums` | several photos as one album | `Albums` |
| `typing` | typing status, both ways | `Typing` |
| `presence` | online status, both ways | `OnlineStatus` |
| `pinMessages` | pin a message in a chat | `MessagePins` |
| `pinChats` | pin a chat in the list | `PinChats` |
| `archive` | archive a chat | `Archive` |
| `mute` | mute a chat | `Mute` |
| `markUnread` | mark a chat unread by hand | `MarkUnread` |
| `privateReading` | reading that nobody else is told of, in ghost mode too, kept by the network's client | `PrivateReading` |
| `privateReadingSync` | the account's other devices show it read as well | `PrivateReading::syncs` |
| `autoDelete` | a chat timer that deletes new messages | `AutoDelete` |
| `search` | search messages in a chat, across chats, by sender | `Search` |
| `wholeSearch` | the search asks the network itself, not this device's messages alone | `Search::whole` |
| `searchOnEnter` | the network is searched on Enter only, not while typing | `Search::on_enter` |
| `polls` | polls: send, vote, retract | `Polls` |
| `quizzes` | quizzes: send, answer | `Polls::quizzes` |
| `explainQuizzes` | a quiz carries a word on its answer | `Polls::explains` |
| `closePolls` | the author closes a poll before its time | `Polls::closes` |
| `locations` | send a location or a named place | `Locations` |
| `liveLocations` | share a location that moves, and stop it | `LiveLocations` |
| `contacts` | send a contact | `Contacts` |
| `matchContacts` | say which of A's address book contacts are on it, by their numbers | `MatchContacts` |
| `scheduled` | schedule, reschedule, send now, delete, send when online | `Scheduling` |
| `stickers` | sticker packs: send, add, remove | `Stickers` |
| `stickerPacks` | packs anyone can find by name, add and remove (Telegram's, WhatsApp's; not a server's or an account's own stickers) | `Stickers::public_packs` |
| `customEmoji` | custom emoji from sticker packs in text | `CustomEmojis` |
| `forums` | forums with topics as their own threads | `Forums` |
| `comments` | comments under channel posts | `Comments` |
| `join` | resolve public and invite links; join and leave channels | `Joining::public_channels` |
| `invites` | say what an invite link leads to, and join by it | `Joining` |
| `profile` | a chat's shared media, files, voice messages and links | `Profiles` |
| `profilePhotos` | someone's profile photos (a group's too), large | `ProfilePhotos` |
| `ownBio` | see and change A's own bio | `OwnBio` |
| `groupMembers` | who is in a group | `GroupMembers` |
| `devices` | see where A is logged in, and log a device out | `Devices` |
| `ownDetails` | see and change A's own name, and what else the network lets | `OwnProfile` |
| `moreDetails` | a last name and a birthday among them | `OwnProfile::more_details` |
| `ownUsername` | set, change and give up A's own username, and copy the link to it | `OwnProfile::own_username` |
| `privacy` | who may see and reach A | `Privacy` |
| `blockedList` | list the people A blocked | `BlockedList` |
| `reportSpam` | report a chat as spam, list those held as spam, let one go | `SpamReports` |
| `storage` | what A's files take on the device, and clear them | `Storage` |
| `secretChats` | start and end an end-to-end encrypted chat beside the usual one | `SecretChats` |
| `chatKeys` | an encrypted chat's key, to compare | `ChatKeys` |
| `proxy` | connect through a proxy | `Proxies` |
| `accountPassword` | the password beside the login code, its recovery address, the login's e-mail | `AccountPassword` |
| `passkeys` | list and remove A's passkeys | `Passkeys` |
| `chatThemes` | a look both people of a chat see | `ChatThemes` |
| `carrierTexts` | messages that go through the phone's carrier (SMS, MMS), only once A allows it | `CarrierTexts` |
| `unseenMentions`, `unseenReactions` | say which messages mention A, or have reactions to A, that A has not seen | `Unseen` |
| `suggestMentions` | whom "@" may name in a chat | `NamePeople` |
| `hashtags` | the hashtags A used | `Hashtags` |
| `whoReacted` | who reacted to a message, and with what | `WhoReacted` |
| `quickReaction` | the double tap's reaction, kept with the account | `QuickReaction` |
| `anyReaction` | any emoji as a reaction | `any_reaction` |
| `streaming` | give a file in pieces, for playing while it comes | `Streaming` |
| `gifs` | searching for GIFs | `Gifs` |
| `saveGifs` | GIFs kept with the account | `Gifs::saves` |
| `bots` | buttons and menus under a bot's messages | `Bots` |
| `startBots` | a bot started with Start, with its commands in a menu | `Bots::starts` |
| `runCommands` | a bot's command filled in and run, as one call | `Bots::runs_commands` |
| `quoteReplies` | answer a part of a message | `quotes_parts` |
| `replyElsewhere` | answer in another chat | `replies_elsewhere` |
| `muteFor` | mute a chat for a time | `Mute::for_a_time` |
| `noticeLevels` | choose which messages a chat tells of | `Mute::levels` |
| `ownStatus` | be shown as away, busy or not there, with a few words | `OnlineStatus::statuses` |
| `ownNote` | say a line of one's own for a while, and nothing else | `OnlineStatus::notes` |
| `emojiPacks` | custom emoji to write with, by where they are from | `CustomEmojis::has_packs` |
| `startThreads` | start a thread in a forum's topic, from a message or on its own | `Forums::starts_threads` |
| `mentionsInbox` | the messages that mention A, from all its chats | `MentionsInbox` |
| `keepMessages` | messages kept for later, with the account | `KeptMessages` |
| `personNotes` | A's own notes on people | `PersonNotes` |
| `ownNames` | another name for A in one group | `OwnNames` |
| `groupEvents` | what a group plans, and saying one comes | `GroupEvents` |
| `makeEvents` | planning something with a group | `GroupEvents::makes_events` |
| `communities` | groups kept together under one name | `Communities` |
| `quickReplies` | words kept to be sent again | `QuickReplies` |
| `inviteMembers` | an invite for someone who may not be added to a group | `Joining::invites_members` |
| `simCards` | which of the phone's SIM cards a chat goes by | `SimCards` |
| `phoneBook` | hand over the contacts of the phone the account is on | `PhoneBook` |
| `topPeople` | say whom A writes to most | `TopPeople` |
| `speechToText` | turn a voice or round video message into text on the network's own servers | `SpeechToText` |
| `stories` | the stories of the people the account sees, watched unseen; reply and react | `Stories` |
| `postStories` | A's own stories: put one up for chosen people, who saw it, take it down | `OwnStories` |
| `undoStoryReaction` | take a reaction to someone's story back | `Stories::undoes_reactions` |
| `posts` | the posts on someone's profile | `Posts` |
| `savedMessages` | A's own notes (Saved Messages, "Message yourself") | `SavedMessages` |
| `savedTopics` | A's own notes grouped by the chat they came from | `SavedTopics` |
| `firstMessage` | page a chat back to its first message, and download every chat in the background | `Backfill` |
| `translate` | translate a message | `Translate` |
| `secretMedia` | view-once media: open it, keep it once destroyed | `SecretMedia` |
| `listened` | report a voice or round video message as played | `Listened` |
| `approveLogin` | approve a QR login from a logged-in session | `ApproveLogin` |
| `cloneLogin` | log an account in once more from its own session, which the new one replaces in the app | `CloneLogin` |
| `silent` | send without sound | `Network::sends_silently` |
| `serviceLines` | tell what happened in a chat among its messages | `Network::tells_service` |
| `ghost` | read, play and type without telling the other side | `Network::ghost` |
| `hideOnline` | the online status hidden from one person only | `OnlineStatus::hides_online` |
| `pictureFiles` | send a photo or a video as a file, which is not shown as a picture there (Discord shows every picture as one) | `sendable` has `Document`, and `Network::pictures_as_files` |
| `voice` | send voice messages (B sending one needs it too) | `sendable` has `Voice` |
| `roundVideo` | send round video messages | `sendable` has `VideoNote` |
| `push` | take a Web Push address and push to it | `Network::pushes` |
| `deleteChat` | delete a chat (for the other side too where the row says it can), leave a group | `DeleteChats` |
| `writeRules` | say what this account may write in a chat: nothing, not this kind, slow mode's wait | `WriteRules` |
| `moderation` | change what others may do in a group or channel: make an admin, limit, remove, slow mode | `Moderation` |
| `slowMode` | make plain members wait between two messages | `Moderation::slows` |
| `kindRights` | refuse plain members one kind of message and leave them the others | `Moderation::refuses_kinds` |
| `limitMembers` | limit one member, or keep them out for good | `Moderation::limits_members` |
| `adminRights` | choose what each admin may do | `Moderation::chooses_rights` |
| `memberTags` | put words beside a member's name | `Moderation::tags_members` |
| `groupModeration` | a group the app makes has what the network's bigger ones have: roles, rules, plans (Discord has them in servers only) | `Moderation::moderates_groups` |
| `topicRules` | what members may write, and slow mode, are each topic's of a forum | `Moderation::rules_of_topics` |
| `adminLog` | tell what the chat's admins did lately | `Moderation::logs_admins` |
| `groupRules` | keep plain members from some of what they may do | `Moderation::rules` |
| `manyLinks` | several invite links to a chat, each with a name, an end and a limit | `InviteLinks::many_links` |
| `members` | list who is in a group or channel and what they are there | `Members` |
| `editChat` | change a group's or channel's name | `EditChat` |
| `inviteLinks` | make, change and end invite links, answer those who ask to join | `InviteLinks` |
| `editCaption` | change the words under a sent photo, video or file | `Edits::captions` |
| `clearHistory` | empty a chat, for everyone where it may, or some of its days | `ClearHistory` |
| `clearForAll` | empty a chat for everyone in it | `ClearHistory::for_everyone` |
| `editFolders` | make, change, order and delete folders | `EditFolders` |
| `folderKinds` | a folder of whole kinds of chat, not only of chosen ones | `EditFolders::takes_kinds` |
| `shareFolders` | a link that gives others a folder | `EditFolders::shares` |
| `related` | name the groups shared with someone and channels like this one; keep a note about someone | `Related` |
| `newChannel` | make a channel | `Joining::makes_channels` |
| `channelInvites` | give a channel an invite link that says what it leads to before one joins (a WhatsApp channel has one link, which opens it) | `Joining::channel_invites` |
| `channelAdmins` | make a channel's follower an admin at once (on WhatsApp they have to accept it first) | `Joining::channel_admins` |
| `channelMedia` | post photos, videos and files in a channel | `Joining::channel_media` |
| `orderPins` | put pinned chats in another order | `PinChats::orders` |
| `runForums` | make a forum, its topics and groups of topics, and delete them | `Network::run_forums` |
| `changeLinks` | an invite link is changed after it was made | `InviteLinks::changes_links` |
| `manageTopics` | rename, close, pin and mute a forum's topics, with an icon | `Forums::manages` |
| `groupAdmin` | make a group with chosen people, leave it, delete one A owns | `GroupAdmin` |
| `blocking` | block someone and unblock them (Instagram, Messenger and TikTok do it only in their own apps) | `People::blocks` |
| `people` | find people, ask to be friends, follow, answer those who ask, a chat with anyone | `People` |

Also in the vocabulary, for behaviour and for the test environment:

| Tag | The network can |
|---|---|
| `secondSession` | hold a second session of A at the same time ("A elsewhere") |
| `loginQr`, `loginCode`, `loginPairCode`, `loginPassword`, `loginWindow`, `loginKeys` | log in that way (`LoginMethod::Qr`, `Phone` then a code, `Phone` and a code of the network's to type on the phone, a password after it, `Window`, `Keys`: a pasted session or Slack's keys) |
| `news` | say that something happened in an account, so an app that stays connected while closed can notify by itself (`Network::news`; WhatsApp, which sends no pushes) |
| `nativePush` | take an FCM token minted for the network's own sender (`fcm_sender()`), so pushes come through Google's connection instead of a UnifiedPush distributor |
| `pushContent` | push the message itself, so `pushed()` shows it without connecting |
| `readPush` | push when a chat is read or a message deleted elsewhere, so notifications come down without a new message |
| `readReceipts` | read receipts, both ways (Discord has none) |
| `deliveryReceipts` | a delivered mark between sent and read |
| `recordingStatus` | recording status (voice), both ways |
| `groups` | group chats with several members |
| `mentions` | mark a message that mentions A |
| `requests` | keep a stranger's first message among message requests |
| `formatting` | bold, italic and other formatting in text |
| `spoilers` | text hidden until it is tapped |
| `draftSync` | keep a chat's draft with the network, so A's other devices have it |
| `largeFiles` | files of 70 MB both ways |
| `thirdAccount` | the test environment has a third account that has never written to A, to play B as a stranger (message requests) |
| `peerOffline` | B going offline takes all of B offline: no other device of B's (a WhatsApp account's phone) stays online to receive for it, so nothing is delivered meanwhile |
| `customEmojiText` | the test configuration gives `:test-custom-emoji:`, a text with a custom emoji B can send (on Telegram B needs Premium, or the server strips the emoji) |
| `deleteForBoth` | the network can delete the chat with B for B too (Telegram; WhatsApp deletes a chat for this account only) |
| `spareLogin` | the run may lose a session of A: it makes a spare one (`approveLogin` from a second session), or the configuration says `allow_logout` |
| `loginPhone` | the test configuration has a phone number to log in by (`login.phone`), whose code the run can read |
| `loginEmail` | the test configuration has an account whose login asks for an e-mail address (`login.email`), and someone who reads its mailbox |
| `chatTimer` | B's account in the test can set the chat's timer for new messages, and B's app shows when a message goes (WhatsApp, where the sender puts the timer on each message) |
| `albumMessages` | each photo of an album is a message of its own, counted unread (Telegram; on Discord an album is one message) |
| `mixedFiles` | one message can hold files of different kinds (Discord) |
| `mediaCaptions` | words sent with a photo are its caption (Instagram sends them as a message of their own, after the photo) |

The UI-only suite also uses `@shell:web`, `@shell:desktop` and
`@shell:android`: the scenario runs only on those shells. The website on a
phone (`web-phone`, `chrome-android`) counts as `web`. What a phone has
not is a need: `@needs:wideScreen` (the chat list beside an open chat) and
`@needs:keyboard` (a field has the focus without a tap).
`@needs:besideGoogleMessages` (Google Messages is the second network, so the
mock does not pose as it). `@needs:noSchedule`
is for "Send later": an app, on a network that schedules nothing itself.
`@needs:noStreaming` is for a video downloaded whole before it plays: a network
without `streaming`. `@needs:scriptedPage` is for steps that stand in for the
Android app's bridge before the page loads: the test's own browser (`web`,
`web-phone`).

## UI-only steps

The UI-only scenarios (`scenarios/ui-only/`) reuse the setup, action and
check sentences above where they fit, with their UI meaning. Their own
sentences are presentation, bound only in the UI half, and name the page's
controls by their accessible names (as `integration/features.mjs` does):
the message field, Send, Send's menu, the paper clip and its attach menu, the record button,
the player bar (Seek, Previous, Next, speed, Close player), the media
viewer (Close, Show in chat, Save, Video controls), the chat menu, the
menu, Settings, the profile and its tabs, Details, Deleted messages, the
Archive, the phone's Back, and Android's notification actions. A check
there names what is seen ("the photo is zoomed more than 1.2x", "the page
is not zoomed" meaning `visualViewport.scale` is 1, "the message field has
the focus"). They are not catalogued one by one: the UI half's check that
fails on an unbound step covers them.

## Coverage map

What today's tests check, and where it is now. "ui-only" points into
`scenarios/ui-only/`.

### `integration/qr-login.mjs`

| Old check | New |
|---|---|
| QR visible within 60 s; never asks for an API ID and hash | login: "Logging in by a QR code…"; ui-only login-page: "never asks for API credentials" |
| QR approved by the helper's copy of a saved session | login (A elsewhere approves) |
| 2FA account with no stored password fails clearly | ui-only login-page: "A 2FA account…"; login: password scenario |
| chat list without a reload within 15 s, a real last-message preview | login: QR scenario (`lists the chat with B within 15 seconds`, `the preview … is its newest message`) |
| opened history renders a message within 10 s | login: `A sees the newest messages … within 10 seconds` |
| scrolling back through older pages (up to 30, 120 s) | history: "Older pages join up…" |
| Android Back closes the chat, then leaves the app, comes back as it was | ui-only navigation |
| session stored (OPFS, not IndexedDB) | ui-only login-page |
| a reload stays signed in | ui-only login-page |
| a reopened browser / restarted app stays signed in | restart: "still logged in and the list shows at once" |

### `integration/media.mjs`

| Old section | New |
|---|---|
| real-time text | messages: "A message from B shows live" |
| receive photo, video, round video, voice, document | media: "Receiving a <kind>" |
| photo loads, bubble has no frame | media (downloads whole); ui-only media-display |
| photo opens fullscreen, large; viewer closes on Escape | ui-only viewer |
| viewer Save to Downloads, the app says where | ui-only saving |
| round video clean edge, plays, ring fills, tap seeks, tap pauses | ui-only media-display, player |
| video plays fullscreen | ui-only viewer |
| big video download progress centred, plays once downloaded | media: "A big file downloads whole…"; ui-only viewer |
| voice waveform, plays, bar shows it, speeds up, fills, seeks, pause, close stops | ui-only player |
| document downloads / saves to Downloads | media (downloads whole); ui-only saving |
| secret photo: Open button, shows unblurred, countdown, destroyed but kept, survives reload | media: "A view-once photo is kept…"; ui-only media-display |
| Saved Messages: menu opens it, bookmark avatar, no last-seen, shows messages, in the list | chat-list: "A's own notes…"; ui-only media-display |
| big document: progress, saves whole (desktop, Android, browser) | media; ui-only saving |
| big upload, reload mid-upload: page loads, message still there, finishes or offers retry, peer receives it | media: "A restart in the middle of an upload…" |
| send text | messages: "A message from A reaches B" |
| the paper clip opens the picker, several files | ui-only media-display |
| send photo, video, voice, audio, document, animation, sticker-as-photo, big photo, big video; shows at once, progress, finishes, still | media: "Sending a <kind>", "A big video…"; ui-only media-display |
| sent GIF shows | media (GIF row); ui-only media-display |
| recording shows the microphone level; recorded voice sent and plays | ui-only recording |
| peer received each kind and the text | media: "Sending a <kind>" (`B receives a <kind> with the bytes A sent`) |

### `integration/features.mjs` (by `CRM_CHAT_ONLY` step)

| Old step | New |
|---|---|
| login: connection bar goes, history loads | reconnect: "Coming online reports…"; login |
| `messages`: one check, two once B reads | receipts |
| `messages`: messages from B live | messages |
| `messages`: reply quotes; B received the reply | replies |
| `messages`: reaction shows; B sees it | reactions |
| `messages`: pinned message in the bar, unpinned leaves | pins |
| `messages`: Edit puts the text in the composer | ui-only composer |
| `messages`: edited shows marked edited; B received the edit | edit-delete |
| `messages`: deleted message goes; B has no copy | edit-delete |
| `messages`: select messages | ui-only chat-menu |
| `messages`: forward shows where it came from; B received it | forward |
| `messages`: B's reply, edit (earlier text kept), delete (kept, marked) | replies, edit-delete |
| `messages`: album as one group | media: "An album arrives as one group" |
| `messages`: search in the chat, across chats, found message highlighted | search; ui-only navigation |
| `messages`: Translate | messages: "Translating a message" |
| `messages`: swipe left replies, swipe right goes back | ui-only navigation |
| `messages`: Save to Downloads (Android) | ui-only saving |
| `composer` | ui-only composer |
| `voice`: 10 s recorded / file sent within 5 s; after coming back, Telegram reconnects and sends within 5 s | media: "A 10 second voice message…"; reconnect: "After a long time without network…"; ui-only recording |
| `player` | ui-only player |
| `emoji`: B sent a lone emoji, formatted text | messages: emoji and formatting scenarios |
| `emoji`: big emoji, animation, Apple image, spoiler veil in preview, composer image, panel, recent, custom emoji | ui-only emoji; stickers: custom emoji |
| `emoji`: A's markdown goes out bold, Edit keeps it, B receives the edit bold | messages: "Markdown A writes…"; edit-delete: "An edit keeps the formatting"; ui-only composer |
| `chatlist`: pin, mark unread, archive, Telegram has it so | chat-list; ui-only chat-list-display |
| `stickers` | stickers |
| `profile`: profile opens, Media tab, viewer, Links tab; Saved Messages by chat | profile; forward: "grouped by the chat"; ui-only navigation, chat-list-display |
| `profiletabs`: Files and Voice tabs, play from there, chat stays open; Android Back closes the profile | profile; ui-only chat-list-display, navigation |
| `ghost`: message stays unread for B; voice stays unplayed; off: read and played; dot goes | ghost; receipts; ui-only player |
| `roundghost` | ghost: round video; receipts: round video |
| `videoplayer` | ui-only viewer |
| `roundviewer` | ui-only viewer |
| `roundrecord` | ui-only recording; media: "Sending a round video message" |
| `polls` | polls; ui-only dialogs |
| `schedule`: Send without sound reaches B; scheduled, not in thread, not at B; list; reschedule a day; send now; delete; send when online | scheduling; messages: "Sending without sound"; ui-only dialogs |
| `sender` | search: "Finding a member's messages in a group"; ui-only (member picker): dropped, see below |
| `details` | ui-only chat-menu |
| `deleted`: deleted text and photo kept with picture, list, row goes to it, kept across restart, Clear | edit-delete; ui-only chat-menu |
| `join`: t.me link opens the channel, Join, read-only, Leave, post link, invite link, broken link | channels; ui-only dialogs |
| `typing`: B typing / recording shows; A typing / recording reaches B; ghost hides it | typing; ghost; ui-only chat-list-display |
| `topics` | channels: "A forum's topics…"; ui-only dialogs |
| `comments` | channels: "Commenting on a channel post"; ui-only dialogs |
| `zoom` | ui-only viewer |
| `chatactions`: Call notice; Auto-delete 1 day as B sees it, then Off | ui-only chat-menu; auto-delete |
| a message whose timer ran out stays, marked expired | ui-only chat-menu (on the mock's clock: networks' shortest timers are a day); each crate's own tests |
| `playerseek` | ui-only player |
| `showinchat` | ui-only navigation |
| `forwardnav`: channel post, Saved copy, hidden account | ui-only navigation, dialogs; forward |
| `buildline` | ui-only chat-menu |
| `firstmessage`: popup counts, first message shown, pages forward, second time at once, nothing read | history: "Paging back to the first message reads nothing", "The whole history is kept"; ui-only navigation |
| `backfill`: Settings counts, the count moves, off stops the client | history: background download; ui-only chat-menu |

### Per-network Rust checks

| Old check | New |
|---|---|
| `instagram_page_check` / `messenger_page_check`: restore opens both accounts; the first poll says the connection | reconnect: "Coming online reports…" |
| …: the chat of the two is listed; history oldest first; an older page ends before it | chat-list; history |
| …: text b → a live; the sender has a name | messages; groups (`is from B`) |
| …: reply a → b quotes | replies |
| …: reaction b → a, taken back | reactions |
| …: photo a → b downloads (whole) | media: sending a photo |
| …: file b → a downloads whole, caption after it | media: "A caption comes with its file", receiving a document |
| …: voice b → a is a voice message and downloads | media: receiving a voice message |
| …: read receipt a → b; the chat is read at a | receipts; unread |
| …: history has them all, oldest first | history |
| …: both accounts open again; the list shows at once; history outlives a restart; a file from before the restart still opens | restart |
| `instagram_read_check read`: the app's count and a fresh list from the network say read; the read mark reaches the newest message | unread: "Reading the chat here clears it", "…stays read on the network", "…clears it on another device" |
| `instagram_read_check live`: the row turns unread, the message reaches the open chat; a changed network connects again, then live | unread; reconnect: "A changed network…" |
| `instagram_read_check kept` | restart: "A chat read straight after a restart stays read" (and "…is read on the network") |
| `instagram_read_check gap` | catch-up |
| `whatsapp live_pair`: `state`, `history`, `older`, `older-b` | chat-list; history (`older-b`, B's phone paging: dropped, see below) |
| …: `text`, `reply`, `react`, `photo`, `file`, `voice` | messages, replies, reactions, media |
| …: `saved` (Message yourself) | chat-list: "A's own notes…" |
| …: `receipts` | receipts |
| …: `watch` (edits and deletes made on a phone) | edit-delete (B and A elsewhere edit and delete) |
| `push_check` (Instagram, Messenger) | push |

### Dropped

| Old check | Why |
|---|---|
| "Messages from" member picker finds B by typed letters | page widget over the same search; the search by sender stays (search) |
| "Forwarded from" a public channel post opens it at the post (needs a real public channel) | the origin is checked in forward; following a link is ui-only navigation |
| a forward from an account hidden in forwards: on a real network needs a third account with that privacy setting | kept in ui-only dialogs against the mock |
| `older-b` (WhatsApp asks B's phone for older messages) | a WhatsApp protocol detail with no app-visible behaviour beyond history paging |
| Telegram folders | not in today's tests; Telegram-only presentation |
