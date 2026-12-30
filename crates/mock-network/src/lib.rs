//! The mock network for the UI half (`docs/plans/network-contract.md`,
//! decision 7, and its section "The mock network"). **Test builds only.**
//!
//! [`MockNetwork`] implements `crm_chat_network::Network` with every
//! capability, every login kind and every behaviour, over one in-memory
//! world kept as JSON under its root (`<root>/world.json`, files in
//! `<root>/files`), so a restarted shell finds it as it was. Its other side
//! is the same world seen by B ([`MockNetwork::peer_b`]), "A elsewhere"
//! ([`MockNetwork::elsewhere`]) and a third account C
//! ([`MockNetwork::third`]), each a [`MockPeer`] implementing
//! `crm_chat_network::peer::Peer`. A test drives the other side, and sets
//! the world up, over the control port ([`MockNetwork::start_control`]).
//!
//! # The world
//!
//! - Users `a` (A), `b` (B) and `c` (C), named "A", "B", "C". A's accounts
//!   on the shell's side are *sessions* of `a` (the id the page chose at
//!   login, `a` when seeded). "A elsewhere" is `a` with no session: it
//!   shares A's network state (read marks, pins, archive, mute, marked
//!   unread, drafts) but not the device's own (ghost-mode reads, kept
//!   copies of deleted messages, earlier texts).
//! - Seeded chats: the direct chat with B (`b`; with `dialogs:
//!   ["plain","encrypted"]` also `b-e2e`), "Test group" (`g`, A and B),
//!   "Test channel" (`ch`, B owns it, A follows it, one post), "Test forum"
//!   (`f`, topics "General" 1 and "Test topic" 2) and each user's notes
//!   (`notes-a`, …; listed once non-empty). C has no chat with A until it
//!   writes; that chat is then a message request of A's until A sends in
//!   it or `Joining::join_chat`s it (or `Requests::answer_request`
//!   accepts it; turned down, it is hidden from A until C writes again).
//! - People ([`people`]): A and B are friends; C and the made-up "Dana
//!   Example" (`d`) and "Eli Example" (`e`) are strangers A can find,
//!   befriend, follow, block and write to (`person_chat` makes a chat the
//!   other side sees only once A writes). B and C ask and answer over the
//!   control port.
//! - Delete chat: a private chat leaves the list (its messages gone for A,
//!   for both with `revoke`) until its next message; a group or channel is
//!   left, or taken down by its owner with `revoke`, which only its owner
//!   may (`can_delete_for_all`).
//! - Sticker packs "Test pack" (`test_pack`, 3 stickers, not installed)
//!   and "Other pack". `:test-custom-emoji:` in a text is a custom emoji of
//!   "Test pack"; `**bold**`, `__italic__`, `~~strike~~`, `||spoiler||` and
//!   `` `code` `` are parsed into entities; `@a` mentions A.
//! - A's chat ids are `<account>:<key>`, `~t<n>` for a forum topic,
//!   `~c<post>` for a channel post's comments. The world numbers a chat's
//!   messages in the order the network took them; the page sees ids that
//!   look like the posed network's (`manners`): in order for Telegram only.
//! - Sends go as with the posed network's client (`manners::Sends`): the
//!   id may change once the network has the message, and what the page
//!   hears of it may come before the answer, after it, or not at all.
//!   `/world/refuse_send` has the network refuse the next ones.
//! - What the open chat asks for besides (`chat_view.rs`): unseen mentions
//!   and reactions, names, hashtags, who reacted, GIFs, videos in pieces.
//! - Unread: messages from others above the read mark (the network's, or
//!   this device's in ghost mode) that are not deleted. A's own messages
//!   never count. `mark_read` takes the highest id given.
//! - Receipts on A's last message: `Sent`, `Delivered` once the other side
//!   is online (now or later: B going offline holds it back), `Read` once
//!   it read. `read_outbox` is the others' newest read mark.
//! - Edits keep earlier texts and deletes keep the message (marked
//!   deleted, its file too) for A's device, until `clear_deleted`;
//!   deletes by A itself are gone.
//! - Connection: `Connecting` for `connectMs` (300 ms) after
//!   `restore`, a login or the network coming back, then `Ready`;
//!   `WaitingForNetwork` while the network is lost; `LoggedOut` once the
//!   session was ended elsewhere. `updates` long-polls up to `pollMs`
//!   (25 s), reporting every connection change. What A sends while its
//!   network is lost is `Sending::Pending`, seen by nobody else, and goes
//!   out (`LiveEvent::Sent`) when the network comes back.
//! - Pushes: while A's session is closed (the app not running) and has a
//!   push address, each new message from someone else in an unmuted chat
//!   makes a `message` push carrying the chat's notification as it stands
//!   (the newest 5 unread); a read, edit or delete elsewhere makes an
//!   `update` push (the group maybe empty: take it down). Pushes are
//!   recorded (see `/world/pushes`) and, when the address's endpoint is
//!   `http://127.0.0.1…` or `http://localhost…`, POSTed there as JSON.
//!   `pushed` reads them back; `notices` is the default from the chat list.
//! - Login: QR (`tg://login?token=…`, a new one every `qrSeconds`, 10 s,
//!   until approved), phone then code (`12345` unless set) then password
//!   (when the world has one), and a window: `login_page` is the control
//!   port's `/login`, whose link goes to `/logged-in` and sets the cookie
//!   `mock_session`; `finish_window` is done once the URL is there or the
//!   cookie is handed over. `/world/login_page_done` (`emoji`) says the
//!   person is through that page, without opening it: the login is in, or
//!   goes on with that emoji to pick on the phone (`""`: the phone has not
//!   answered yet), which `/world/tap_emoji` (`right`, true unless given)
//!   does.
//! - A lost network: a read mark waits 15 s for it, then fails; ghost mode
//!   that comes on meanwhile holds for it (`Network::ghosts`).
//! - Ghost mode: no read marks, played or opened marks, typing or online
//!   status leave A's device; reads count here only.
//! - Media: see [`samples`]. Files over 1 MiB report `Progress` events
//!   (upload on `send_media`, download on `file_path`). Files of a given
//!   size are generated on disk, never held whole.
//! - The page's model has no "mock" network: the mock answers
//!   `crm_chat_core::Network::Telegram` unless built with
//!   [`MockNetwork::posing_as`]. Its name for reports is [`NAME`].
//!
//! # The control port
//!
//! HTTP/1.1 on `127.0.0.1`, the port from `CRM_CHAT_MOCK_PORT` (default:
//! any free one), printed to stderr as `mock-network: control on
//! 127.0.0.1:PORT`. Every operation is `POST /<group>/<op>` with a JSON
//! object body (empty is `{}`), answering `200 {"ok": <value>}` or
//! `400 {"error": "<text>"}`; an unknown path is 404. `GET /` gives this
//! summary as text. The shell's notifier state is not here: the shell
//! exposes it.
//!
//! A chat is named by `chat` (default `"direct"`): `"direct"`,
//! `{"group": "Test group"}`, `{"channel": "Test channel"}`, `"notes"`,
//! `{"topic": {"forum": "Test forum", "topic": "Test topic"}}` or
//! `{"comments": {"channel": "Test channel", "post": "<post text>"}}`.
//! Messages are named by their text (the newest with it).
//!
//! **World** (`/world/<op>`):
//!
//! | op | body | answers |
//! |---|---|---|
//! | `reset` | `{loggedOut?, account?, dialogs?, password?, email?, notInChannel?, twice?, bIsMine?}` | `{}` |
//! | `state` | | the whole world and the running sessions |
//! | `settings` | `{pollMs?, connectMs?, pieceMs?, qrSeconds?, page?, code?, password?}` | the settings |
//! | `seed_history` | `{chat, count}` | `{}`: `count` older read messages, B and A in turn |
//! | `seed_heavy` | `{accounts?, chats?, long?, media?, each?, short?, topics?}` | `{}`: a heavy account in the world's place, for the performance scenarios (`heavy.rs`); before the shell starts. Only `save` and `shutdown` write it to disk |
//! | `traffic` | `{messages?, statuses?}` | `{}`: that many new messages, each in the next short chat, and people coming and going |
//! | `clock` | `{set?: unix, advance?: seconds}` | `{now}` |
//! | `offline` | `{user: "b"\|"c", offline: bool}` | `{}` |
//! | `lose_network` / `network_back` | `{account?}` | `{}`: A's connections dropped silently / back |
//! | `require_action` | `{account?, text?, page?}` | `{}`: the network wants the person at `page` first; the account is paused |
//! | `action_done` | `{account?}` | `{}`: they did it; the app finds out when it tries again |
//! | `push` | `{account?, kind?: "wake"\|"message"\|"update", chat?}` | `{seq}`: makes a push now |
//! | `pushes` | `{after?: seq, waitMs?}` | the pushes after `after` (waits up to `waitMs` for one) |
//! | `file` | `{fileId}` | `{path, name, mime, size, sha256}` |
//! | `sample` | `{kind}` | `{name, mime, size, sha256, duration, data}` (base64) |
//! | `link` | `{chat, kind: "public"\|"post"\|"invite"\|"broken"}` | the URL |
//! | `membership` | `{chat, user?: "a", member: bool}` | `{}` |
//! | `refuse_send` | `{times?: 1, error?, atOnce?: false}` | `{}`: the network says no to A's next `times` sends; `atOnce`: as an error of the send, whichever network it is |
//! | `slow_send` | `{seconds, times?: 1}` | `{}`: A's next `times` sends take that long to reach the network; an app that closes meanwhile never sent them |
//! | `refuse` | `{what: "edit"\|"delete"\|"pin"\|"react"\|"bio"\|"button"\|"task"\|"speech"\|"media"\|"search"\|"people"\|…, error?}` | `{}`: the same for A's next edit, deletion, pin, reaction or own bio, or a setting (`settings.rs`) |
//! | `file_fault` | `{times, error?, broken?: false}` | `{}`: the first `times` requests A's device makes of each file fail with `error`; `broken`: answer bytes that are no picture. 0: none any more |
//! | `add_pack` | `{pack?: "test_pack"}` | `{}`: A has the sticker pack |
//! | `protect` | `{chat, on?: true}` | `{}`: the chat's messages may not be forwarded |
//! | `carriage` | `{chat, carriage?: "Rcs"\|"Sms"\|"Mms", noReplies?}` | `{}`: the way the chat's messages go, and whether its sender takes answers (`carriage.rs`) |
//! | `rcs` | `{on}` | `{}`: RCS is on on the phone, or off (`carriage.rs`) |
//! | `carrier_texts` | `{account?}` | whether A allowed SMS and MMS |
//! | `phone_book` | `{cards: [{name, phones}]}` | `{}`: the contacts of A's phone (`phone_book.rs`) |
//! | `sims` | `{cards: [{id, name, number?, rcs?}]}` | `{}`: the SIM cards of A's phone (`sims.rs`) |
//! | `sim` | `{chat, sim?}` | the id of the card the chat goes by, after taking `sim` if given |
//! | `speech` | `{text?, left?, longest?}` | `{asked}`: what the network's recogniser hears in recordings, and what A may have recognised (`speech.rs`) |
//! | `role` | `{chat, user?: "a", role}` | `{}`: what someone is in the chat (`groups.rs`) |
//! | `refused` / `slow_mode` | `{chat, refused}` / `{chat, seconds}` | `{}`: what its plain members may not do, and how often they may write |
//! | `rights` | `{chat}` | who runs it, and those |
//! | `login` | | the logins under way (QR links), the code, the password |
//! | `approve_qr` | `{link?}` | `{}` |
//! | `end_session` | `{account?}` | `{}`: A's session ended elsewhere |
//! | `notices` | `{account?}` | what the mock's `notices` answers now |
//! | `capabilities` | | the vocabulary names the mock has |
//! | `save` | | `{}` |
//! | `shutdown` | | `{}`, then a standalone host exits |
//!
//! **Peers** (`/peer/b/<op>`, `/peer/elsewhere/<op>`, `/peer/c/<op>`; any
//! body may add `dialog: "encrypted"` to mean the encrypted direct chat):
//!
//! | op | body | answers |
//! |---|---|---|
//! | `send` | `{chat, text, silent?}` | `{id}` |
//! | `send_mentioning_a` | `{chat, text}` | `{id}` |
//! | `send_hidden_forward` | `{chat, text}`: as a forward from an account hidden in forwards | `{id}` |
//! | `send_media` | `{chat, kind, caption?, duration?, size?, data?, name?, selfDestruct?, qualities?}` | `{id, sha256}` |
//! | `send_album` | `{chat, count?}` or `{chat, items: [media]}` | `{ids}` |
//! | `send_sticker` | `{chat, pack}` | `{id}` |
//! | `send_poll` | `{chat, poll: {question, options, quiz?, correct?, explanation?, multiple?, anonymous?, duration?}}` | `{id}` |
//! | `send_location` | `{chat, location: {latitude, longitude, title?, address?}}` | `{id}` |
//! | `send_contact` | `{chat, contact: {name, phones}}` | `{id}` |
//! | `start_live` | `{chat, point: {latitude, longitude, heading?}, seconds}` | `{id}` |
//! | `move_live` / `stop_live` | `{chat, point}` (the newest live location) | `{}` |
//! | `vote` / `retract_vote` / `close_poll` | `{chat, question, option}` | `{}` |
//! | `forward` | `{from, text, to}` | `{id}` |
//! | `reply` | `{chat, to, text, quote?}`: `quote` a part of `to` | `{id}` |
//! | `edit` | `{chat, text, newText}` | `{}` |
//! | `delete` | `{chat, text, forEveryone?: true}` (`text` "" or a caption: newest media) | `{}` |
//! | `react` | `{chat, text, emoji, add?: true}` | `{}` |
//! | `pin` | `{chat, text, pinned?: true}` | `{}` |
//! | `open_content` | `{chat, text?}` (plays, or opens view-once media) | `{}` |
//! | `read` | `{chat}` | `{}` |
//! | `typing` | `{chat, activity?: "Typing"\|"RecordingVoice"\|"Cancel"\|…}` | `{}` |
//! | `go_offline` / `go_online` | | `{}` |
//! | `push_to_a` | | `{}`: a push for the peer's last message |
//! | `view` | `{chat}` | `{preview, messages, activity, presence, activityReports, pinned, scheduled, marks}` |
//! | `chats` | | the peer's chat list |
//! | `change_chat` | `{chat, pinned?, archived?, muted?, markedUnread?, countsTo?, draft?}` | `{}` (A elsewhere's marks) |
//! | `approve_qr` | `{link?}` | `{}` |
//! | `end_session` | `{account?}` | `{}` |
//! | `send_extras`, `set_extras`, `keyboard`, `be_bot`, `mark_task`, `extras` | | a bot's buttons and keyboard, cards, checklists, dice, articles (`extras.rs`) |
//! | `set_bio` / `set_description` | `{text}` / `{chat, text}` | the text before: the peer's own bio, or what a group or channel says about itself |
//! | `relate` / `person` / `people_asking` | see [`people`](crate::people): friend requests, follows and blocks, the peer's side |
//! | `post_story` | `{kind?: "photo"\|"video"\|"text", text?, seconds?}` | `{id}`: a story for a day, or for `seconds` |
//! | `take_down_stories` | | `{}`: all of the peer's stories go |
//! | `add_post` | `{kind?: "photo"\|"album"\|"video"\|"text", text?, count?}` | `{id}` |
//! | `add_photo` | | `{id}`: a new profile photo |
//! | `stories_of` | `{user}` | `[{id, text, kind}]`: the stories of `user` up for this peer |
//! | `see_story` | `{id}` | the author is told this peer saw the story |
//! | `story_views` | | `[{id, text, viewers, reactions}]`: who was told they saw each story (A never is) |
//!
//! Profile photos, stories and posts are seeded: see `stories.rs`.
//!
//! `marks` has one entry per message: `id`, `from`, `text`, `readBy`,
//! `deliveredTo`, `playedBy`, `openedBy`, `reactions` (by user), `votes`
//! (by user), `pollClosed`, `location`, `contacts`, `silent`, `forwarded`, `replyTo`, `thread`,
//! `pinned`, `kind`, `fileId`, `duration`, `setId`, `sha256`.
//!
//! **The window login**: `GET /login` (a page with a "Log in as A" link),
//! `GET /logged-in` (sets `mock_session`).
//!
//! # When the shell is closed
//!
//! The control port lives in the process that holds the [`MockNetwork`].
//! For steps while A's app is closed ("A goes offline", then "B sends"),
//! run the standalone host (`crm-chat-mock-network --root <root>`, same
//! `CRM_CHAT_MOCK_PORT`) on the same root, and `POST /world/shutdown` it
//! before starting the shell again: one process owns the world at a time.

mod bio;
mod carriage;
mod chat_view;
mod communities;
mod contacts;
mod control;
mod extras;
pub mod format;
mod forums;
mod groups;
mod heavy;
mod inbox;
mod manners;
mod network;
mod own_photos;
mod peer;
pub mod people;
mod phone_book;
mod places;
pub mod poses;
mod quick;
mod quiet;
mod rooms;
pub mod samples;
mod service;
mod settings;
mod shown;
mod sims;
mod spam;
mod speech;
mod stories;
mod world;

#[cfg(test)]
mod tests;

pub use network::{MockNetwork, NAME};
pub use peer::{ChatChange, MediaSpec, MockPeer, Place};
pub use places::{B_PHONE, C_PHONE};
pub use world::{keys, PushPayload, PushRecord, Settings, Setup, A, B, C};

/// The control protocol, as `GET /` answers it.
pub const PROTOCOL: &str = "\
crm-chat mock network: control port (test only)
POST /world/<op> or /peer/<b|elsewhere|c>/<op> with a JSON body; answers {\"ok\": ...} or {\"error\": ...}.
chat: \"direct\" | {\"group\": t} | {\"channel\": t} | \"notes\" | {\"topic\": {\"forum\": f, \"topic\": t}} | {\"comments\": {\"channel\": c, \"post\": p}}
world: reset settings state seed_history seed_heavy traffic protect clock offline lose_network network_back require_action action_done push pushes file sample link membership refuse_send refuse carriage carrier_texts role refused slow_mode rights account_settings add_device proxy_dead login approve_qr login_page_done tap_emoji end_session notices capabilities save speech slow_send rcs sims sim phone_book file_fault shutdown
peer: send send_mentioning_a send_media send_album send_sticker send_poll send_location send_contact start_live move_live stop_live vote retract_vote close_poll forward reply edit delete react pin open_content read typing go_offline go_online push_to_a view chats change_chat approve_qr end_session relate person people_asking set_bio set_description post_story take_down_stories add_post add_photo set_timer send_extras set_extras keyboard be_bot mark_task extras stories_of see_story story_views
login window: GET /login, GET /logged-in
Full description: crates/mock-network/src/lib.rs and docs/plans/network-contract.md, \"The mock network\".
";
