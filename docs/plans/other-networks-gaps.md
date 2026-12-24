# What WhatsApp, Signal, Instagram, Google Messages and Discord have and our client does not

Researched on 2026-12-22 at ea9cd3b3, by reading the code. Nothing was run,
neither on a live account nor on the mock, and nothing in the app was changed.
The owner picks from this list; the numbers are the same in the short list
sent to them. Telegram's own list is `telegram-gaps.md`.

**Compared with:** the library or protocol source each network uses (named at
each table) and what the real apps offer. The real apps were not opened: what
they do is from general knowledge of them, checked where possible against the
pages under "Sources". A few of their newest features may be missing here.

**How "missing" was checked:** the network's crate does not offer the
capability (`crates/network/src/capabilities.rs`), or the crate drops the
thing when it reads a message, or the page has no way to it.

**Columns.** "How": *library* = our library has a call for it; *protocol* =
the message or call is known from public sources, and we write it; *unknown* =
it must first be found out. None of these means that it was tried. "Trait" is
the capability it goes through; **new** means there is none yet, [T1] [T2]
[T3] [L] [V] mean that the Telegram round being built now makes it. Size is
agent work, a rough guess: S under half a day, M up to about two days, L more.
Use: A every day, B every week, C now and then, D rarely. Risk "none" means
nothing beyond using an unofficial app at all.

## Two faults found on the way

They are in things we already have, so they are not for picking:

1. **WhatsApp: what we send into a chat with disappearing messages does not
   disappear for the other side.** Such a message has to carry the chat's
   timer. We read the timer on received messages (`timers.rs`) and never set
   it on sent ones: no caller of the library's `with_ephemeral_expiration`,
   and `SendOptions::default()` in `lib.rs` and `outbox.rs`. The others
   believe that the chat clears itself. Size S. **Fixed** (`timers.rs`).
2. **Discord: of a message with several files only the first is shown.**
   `convert_message` in `page.rs` takes `msg.media.first()` and sets
   `album: None`. The rest is lost without a word. Size S. **Fixed**:
   each file is a line of its own (`<id>`, then `<id>#1`, ...), in one album.

Close to a fault: a bot's or a link's card on Discord is not read at all, so a
message that is only a card has no text and no media for us (D2).

## WhatsApp

Library: whatsapp-rust 0.8.0 (MIT). It can do much more than we use.

| # | Feature | In the real app | Ours now | How | Trait | Size | Risk | Use |
|---|---|---|---|---|---|---|---|---|
| W1 (built: `pictures.rs`) | Chat pictures in the chat list | A picture on every row | `photo: None` in `preview()` (`page.rs`); pictures only on a person's page | library: `pictures()`, group pictures | existing chat preview | S | many requests at once: load slowly | A |
| W2 | Bold, italic, code, lists | Shown formatted, sent by marks or menu | Built: shown formatted, marks taken off in the list, quotes and search; the composer's menu comes with [T1]. No bullet lists | text only, our `markup` reads marks already | `formatting`, `markup`; menu from [T1] | S | none | A |
| W3 | Mentions | "@" suggests members; a mark on a chat where you are named | Built (`mentions.rs`): names in place of numbers, the count of unread ones, a member's name or number after "@" names them; the list of suggestions comes with [T1] | library: message context | existing `mentions`; suggestions from [T1] | M | none | A |
| W4 | Search in messages, and jump to an old message | Both | Done [G2]: both, in our own store; the page says so | ours: local store | `Search`, `Jump` | M | none | A |
| W5 | Link cards | A card with picture and title, on both sides | Built (`cards.rs`): shown, and made here for a text with a link, as WhatsApp's apps do; can be left out. Advertisement cards are not shown | protocol: fields of the text message | existing preview; before sending from [T2] | M | fetching a page shows our address to that site | A |
| W6 | Lines such as "Ann joined", "missed call" | Small grey lines | **Built** (`crates/whatsapp/src/service.rs`): groups, calls, the timer, also from the history | library: group updates, `MissedCall`, `CallLogSync` | new: service lines, [L] | M | none | A |
| W7 | Group people and admin tools | See members, add, remove, make admin, rename, picture, who may write | **Built** (`crates/whatsapp/src/rooms.rs`) but for the picture: who is in it, add, remove, admin, name, who may write, change and add | library: `add_participants`, `promote_…`, `set_subject`, `set_announce` and more | [L] | M | adding strangers gets accounts limited | B |
| W8 | Invite links and requests to join | Make, reset, join by link, approve | **Built** (`rooms.rs`): the one link, a new one, requests, joining by link, `wa.me` links; an invite sent as a message has a button to join, and who may not be added is sent one (W14) | library: `get_invite_link`, `join_with_invite_v4`, requests | `Joining`; the rest [L] | S | joining many groups quickly | B |
| W9 | Who read it, in groups | Names with times | **Built**: "Who read it" on one's own message, from each person's receipt, also those the phone hands over at linking. The ticks still turn when the first one reads | library gives a receipt per person; we must keep them | [T2] | M | none | B |
| W10 | Disappearing messages, the setting | 24 hours, 7 or 90 days, per chat or for all new ones | **Built** per chat (`crates/whatsapp/src/timers.rs`), and for all new chats in the account's settings | library: `set_ephemeral`, `set_default_disappearing_mode` | `AutoDelete` | S | none | B |
| W11 | Pinned messages | Up to three on top of the chat | **Built** (`crates/whatsapp/src/pins.rs`), for 30 days | library: `pin_message` | `MessagePins`; all of them from [T2] | S | none | B |
| W12 | Starred messages | Star, and a list | **Built** (`crates/whatsapp/src/stars.rs`); not for a channel's posts, which WhatsApp does not star | library: `star_message` | new, small | S | none | B |
| W13 | Voice and video calls | One to one and groups | None, and nobody is told that a call came | library: behind its feature `voip`; we would supply camera, sound and picture | new: calls | L | untried; a wrong call flow is visible to the server | A |
| W14 | Events, business buttons, group invites | Answer an event, press a button | **Built** (`crates/whatsapp/src/events.rs`, `buttons.rs`): an event is a card with who comes, and is answered; an invite is a card that joins; a business's buttons, templates and lists are answered. Paying, sharing a place and WhatsApp's own forms are left to the phone. An event is made from the group's Events, which lists those among the newest 1000 messages this device has. Who lets nobody add them is sent an invite: WhatsApp gives its code only with that refusal | library: events; buttons are protocol | [T2] for buttons, new for events | M | none | B |
| W15 | Photos as an album, in high quality, view once, round videos | All | **Built** (`crates/whatsapp/src/albums.rs`). Photos and videos go with their own bytes, so in full quality. WhatsApp gives a received view-once picture to the phone alone: here a line says so | library for view once and round video, protocol for albums | `Albums`, `sendable`; view once from [T2] | M | none | B |
| W16 | Post a status, like one | Text, photo, video, who may see it | **Built** (`crates/whatsapp/src/statuses.rs`): words, a photo or a video, for all contacts, as set on the phone, or picked people; who saw it; taking it down; a like, which tells the poster | library: `status().send_text`, `send_image`, `send_video` | `Stories`, extended | M | a status goes to every contact | B |
| W17 | Privacy settings and blocked people | Last seen, photo, groups, read receipts, blocked list | **Built** (`crates/whatsapp/src/privacy.rs`). "My contacts except" is told, and chosen on the phone only: the library does not read that list | library: `set_privacy_setting`, `get_blocklist` | [T3] | S | none | C |
| W18 | Mute for a time, clear a chat | 8 hours, a week; empty it but keep it | **Built** (`clear_chat` and `mute_for` in `crates/whatsapp/src/people.rs`) | library: mute until, `clear_chat` | `Mute`, [L] | S | none | B |
| W19 | Log in with a code instead of a QR | Type 8 characters on the phone | **Built**: "Link with a phone number instead". The phone's typing it is seen on the mock only | library, ours is ready | existing login steps | S | none | C |
| W20 | "Played" mark on voice messages | Blue microphone | **Built** both ways | library: receipts | `Listened` | S | none | C |
| W21 | Channels: find, follow, react, make | A whole tab | **Built** (`crates/whatsapp/src/channels.rs`). Live on 2026-12-24 between two test accounts: made with a post, opened by its link, followed, left, deleted. Not proven live: a reaction under a post reaching the other side. There is no link to a single post to copy here: found by name in the search, opened by a link (to a post too), looked into, followed and left; reactions, votes and how many saw a post, with counts that move while the channel is open; one's own channel is made, named, described and given a picture, and takes words, polls and quizzes, which are changed and taken down. Not built: photos and files in one's own channel (they go up unencrypted, which the library has no call for), more admins (they must accept an invite), deleting one's own channel from the page. WhatsApp may ask to accept its channel terms on the phone before the first one is made | library: newsletter calls; the search is its raw query | `Joining`, Telegram's channel parts | M | none | C |
| W22 | Communities | Groups under one roof | **Built** (`crates/whatsapp/src/communities.rs`): a group's profile has "Community": its name, its description and its groups, which are opened, or joined where this account is not in them (an admin may have to let it in). Admins make a community of a group, make and take groups in and out, and end it. The chat list shows the groups side by side, not under their community. Leaving a whole community at once is not built: the library has no call for it, and each group is left by itself. Not seen live | library: community calls; the notices that link and unlink groups | new: `Communities` | M | none | C |
| W23 | Own name, find by username | Both | **Built** (`crates/whatsapp/src/details.rs`, `people.rs`): the name is changed; "@name" in the search asks WhatsApp who has that username, with their key after it where WhatsApp wants one. Setting a username is left to the phone (the library does not offer it: it cannot be undone). Not seen live: no test account has a username | library: `set_push_name`, `find_by_username` | [T3], `People` | S | many lookups in a row | C |
| W24 | Edit a caption | Yes | **Built** (`content::rewritten`), not tried live | protocol; to be tried | `Edits` | S | none | C |
| W25 | Sticker packs | Packs and a shop | **Built** (`crates/whatsapp/src/packs.rs`): a sticker of one of WhatsApp's own packs opens its pack once its file is here, and so does a pack someone sends; a pack is added and removed on this device only, as WhatsApp does it. Packs in WhatsApp's Lottie format are not shown: nothing here draws it. No shop: the library knows no list of the packs, only one by its id. Not built: sending a whole pack, and links to one. Not seen live. | library: `sticker_pack.rs` | `Stickers` | M | none | C |
| W26 | Quiz | In channels and groups | In groups and chats: made, answered and marked. In channels too, see W21. No explanation: WhatsApp has none. Not seen live. | library: `create_quiz` | `Polls` (has quizzes) | S | none | D |
| W27 | Live location | Share for a time | **WhatsApp has none for a linked device**: its help says that sharing and seeing one there "aren't currently supported" (faq.whatsapp.com/647349420360876). The moves go to phones over a way of their own that no public client reads, and WhatsApp's switch for showing them on linked devices is off (`live_location_companion_viewing_enabled`). One that comes in shows where it started, and says so. Sending the first point alone would look like sharing that never moves, so it is not offered | nothing to call | `LiveLocations` | M | none | D |
| W28 | Business labels, quick replies, catalogue | Business app; lists in the usual app | **Labels built** (`crates/whatsapp/src/lists.rs`): WhatsApp's lists, which are a shop's labels, are the page's folders: made, renamed, filled, ordered and deleted, both ways with the phone. A list has chosen chats, no kinds of chat, and no link. WhatsApp's own lists (Unread, Groups, Favourites) and labels on one message are not shown. Not seen live: a new list goes out as one the user made, in the first colour, and the order as each list's own number. **Quick replies built** (`crates/whatsapp/src/quick.rs`): "Quick replies" in the menu keeps them, "/" in an empty message puts one in. WhatsApp shares them between a shop's devices; an account that is no shop keeps them in this app only, for the usual WhatsApp has none. Their pictures are not in what WhatsApp shares here. Not seen live with a shop's account: we have none. **A business's profile built** (`crates/whatsapp/src/shop.rs`): what it says of itself, its address, hours, email and websites, and a link to its catalogue on WhatsApp's own page (`wa.me/c/…`). The catalogue is not shown inside the app: WhatsApp gives another's catalogue only for a token of its own apps, the library has none, and no public source tells how a linked device gets one. The link stands for every business, for the library does not say who has a catalogue | library, in part | new | M | none | D |

In progress: push messages while the app is closed ([K]).

## Signal

Libraries: presage and libsignal-service (AGPL, so only in the owner's own
build). "Patch" means that presage hides the call or drops the field, and we
must keep our own changed copy.

| # | Feature | In the real app | Ours now | How | Trait | Size | Risk | Use |
|---|---|---|---|---|---|---|---|---|
| S1 | Mute, pin, archive, mark unread | All, the same on every device | None (`FEATURES` in `client.rs`: `mute: false`, `archive: false`) | fields known (storage service). Reading them: a patch; writing them back: we write it | `Mute`, `PinChats`, `Archive`, `MarkUnread` | M to L | a wrong write could spoil settings on the phone: read first, write later | A |
| S2 | Formatting and mentions when sending | Bold, italic, spoiler, "@" | Shown when received, never sent | library: `body_ranges` | `formatting`, `mentions`; menu from [T1] | S | none | A |
| S3 | Link cards | Yes | Neither shown nor sent | library: `link_preview()` | existing preview; [T2] | S | a page fetch shows our address | A |
| S4 | Lines such as "Ann joined", "missed call" | Yes | Dropped | protocol: group changes, call events | new: service lines, [L] | M | none | A |
| S5 | Several photos in one message | Yes | Shown when received; sent one by one | library: a list of files | `Albums` | S | none | A |
| S6 | Polls | In groups and chats | The question as plain text; votes dropped | protocol: `PollCreate`, `PollVote`, `PollTerminate` | `Polls` | M | none | B |
| S7 | Pinned messages | Up to three, for 24 hours, 7 or 30 days, or for good | Ignored | protocol: `PinMessage`, `UnpinMessage` | `MessagePins` | S | none | B |
| S8 | Disappearing messages, the setting | Any time, per chat | Followed only; no setting | protocol; for groups a patch | `AutoDelete` | S people, M groups | none | B |
| S9 | Message requests and blocking | Accept, delete, block | None | library: `send_message_request_response` | `Requests`, `People` | M | none | B |
| S10 | Find people by number or username | Both | Only those the phone already sent us | library: `lookup_username`; by number needs its feature `cdsi` | `People`, `MatchContacts` | S username, M number | the server limits number lookups | B |
| S11 | Groups: make, people, admin, links | All | None | the service library can; a patch in presage | `GroupAdmin`, `Joining`, [L] | L | group rules are strict: a bad change is refused | B |
| S12 | Stickers | Packs, send, install | Received ones show | library: packs, install, download | `Stickers` | M | none | B |
| S13 | Stories | See, answer, post | None | library reads them (and marks as seen apart, so unseen stays possible); posting is protocol | `Stories` | M | none | C |
| S14 | Delete a chat everywhere | Yes | None | protocol: `DeleteForMe` | `DeleteChats` | S | none | B |
| S15 | Forward, Note to Self | Both | No forward; Note to Self is an ordinary chat | ours: send again | `Forwards`, `SavedMessages` | S | none | B |
| S16 | View-once photos, contacts | Both | Received contacts as text; neither sent | protocol | `Contacts`; view once from [T2] | S | none | C |
| S17 | Own name and photo, linked devices | Both | "About" only | library: `update_profile`, `devices()` | `OwnPhotos`, [T3] | S | none | C |
| S18 | Admin deletes others' messages | In groups | Ignored: the message stays here | protocol: `AdminDelete` | `Deletes` | S | none | C |
| S19 | Older messages when linking | The phone offers to pass them on | Starts empty | protocol: the encrypted archive | `Backfill` | L | none | B |
| S20 | Voice and video calls | One to one and groups | None | Signal's RingRTC (AGPL), a large library to build | new: calls | L | untried | B |
| S21 | Chat folders, nicknames, notes on people | Yes | None from Signal | same storage as S1 | Telegram's folders [L] | M after S1 | as S1 | D |

State on 24 December 2026: S1 to S19 and S21 are written. Tried live between two
test accounts and passed: S1 to S3, S5 to S9, S11, S14, S15, S17 and S21, and from S16
the contact and view-once photos. Not tried live: the service
lines other than "left" (S4), finding people (S10), adding a sticker pack (S12), stories (S13), an
admin deleting others' messages (S18) and older messages when linking (S19);
also refusing a request (S9) and a person's nickname (S21). What each does live is in [networks-features.md](networks-features.md). A note on
a person is `PersonNotes` (`personNotes`), as on the other networks.
S20 is left for later, as all calls are. A person's nickname is shown as the
phone gives it; nothing in the app changes it. Beyond the table, and live too: a
group's people with their part in it, its name, its one link and those who ask to come
in. The banned ones are written, not tried live.

Two parts of them cannot be done:

- Posting a story (S13): Signal's server takes one only with `?story=true` on
  the address it is sent to, which the library cannot add. Seeing, answering
  and reacting are written. In a group's story only a reaction can be given.
- Finding a person by number (S10): the lookup needs the library's feature
  `cdsi`, which brings a second copy of BoringSSL into the app. By username it
  is written.

Older messages (S19) come only if the person agrees on the phone while
linking. A file that the phone sent or got long ago may be gone from Signal's
server: the message then says that it is on the phone only, or its download
fails.

Signal gives a linked app no push that we know how to use: messages come when
the app runs.

## Instagram

Our own client of Instagram's website. Its calls have changing numbers that
come from the website. Those of I8 (GIFs), I13 and I15 are from the website's
own public page code, read on 2026-12-23 without a login; that code has the
same numbers for the calls of I7, the stickers of I8 and others in use. The
rest (I2, I9, I10 among them) are as public sources show them. They pass
against a stand-in; which of them were tried on a real account is below the
table.

| # | Feature | In the real app | Ours now | How | Trait | Size | Risk | Use |
|---|---|---|---|---|---|---|---|---|
| I1 | GIFs and stickers from others | Shown | **Built**: a GIF plays, a sticker is drawn, moving or not | protocol: addresses of the files are in the message | existing media | S | none | A |
| I2 | "typing…" | Both ways | **Built** (`typing.rs`): both ways, over two more sockets of the gateway; the one for one's own is opened by the first typing and closed after 90 quiet seconds. Ghost mode tells nothing | protocol: `indicate_activity`, and a subscription | `Typing` | M | one more steady connection | A |
| I3 | Lines such as "Ann joined", "named the group" | Small grey lines | **Built** (`convert.rs`): grey lines in Instagram's words, also live; the person's name is put before a line that lacks it | ours: the text is read already | new: service lines, [L] | S | none | A |
| I4 | Changes arrive at once: name, picture, people of a group | Yes | **Built**: name, picture and people of a group, and this account's mute and pin of a chat, as they change | protocol | existing updates | S | none | B |
| I5 | Search in messages, jump far back | Search, yes | Search done [G2], in what this device was given; the page says so. No jump: the page pages back to the message | ours, in what is loaded; the site's search is unknown | `Search`, `Jump` | M | the site's own search: more calls | B |
| I6 | Mentions | "@" in groups | **Built** (`page/mentions.rs`): "@" suggests the group's people and names them, names are marked, and the row counts the unread messages that name this account. Naming everybody is read, not sent | protocol: a field of the text call | `mentions`, [T1] | S | none | B |
| I7 | Pinned messages | Up to three | **Built** (`page/chats.rs`): up to three, pinned and unpinned for everyone, also live; the oldest makes room | protocol: pin and unpin calls | `MessagePins` | S | none | B |
| I8 | Send stickers and GIFs | A panel | **Built** (`page/stickers.rs`): Instagram's own stickers, by the headings of the website's panel, and its GIF search (those in fashion before anything is typed), as Instagram's own public page code asks for them. The website saves no GIFs, so saving is not offered (`saveGifs`) | protocol: sticker call; GIF search unknown | `Stickers`, [T1] | M | none | B |
| I9 | Groups: rename, picture, people, admins | All | **Built** (`page/groups.rs`): renamed, people added (those one has a chat with) and put out, admins made and unmade, and the profile says who is one. Not the picture: the only known call is the phone app's own, on another server with the phone app's headers; sent beside a website's session it would stand out | protocol: all calls seen | `GroupAdmin`, [L] | M | adding strangers | B |
| I10 | Block a person | Yes | **Built** (`page/people.rs`): blocked and unblocked from their card. No list of who is blocked: the website's call for it is not known | protocol: block and unblock calls | `People` | S | none | B |
| I11 | Forward a message | Yes | **Built** (`page/chats.rs`): a text, or a photo or video that is alone in its message, is sent on as Instagram's own forward, and marked, by the calls of the website; it forwards no voice message, other file or message with several files either, and those go as new messages, like stickers and cards | sending again: ours. A real forward: the field is known | `Forwards` | S | many forwards look like spam | B |
| I12 | Several photos in one message | Yes | Shown when received; sent one by one. **Not built**: the website's own call for sending a file takes one file (`attachment_fbid`), and its page code has no other that sends several together | not on the website | `Albums` | M | none | B |
| I13 | "Active now" | Yes | **Built** (`presence.rs`, `page/presence.rs`): who is active and when they last were, and this account while the app is in front, over the website's own stream. An account whose activity status is off sees and shows nothing, as on the website; the words in the header say so and lead to the switch, "Show when you're online" (`privacy`, `network/settings.rs`), which is read and written by the calls of the website's settings page. In ghost mode the stream is opened without a word about this account, and the setting stays as it is | unknown; public clients do not have it either | `OnlineStatus` | M | guessing | B |
| I14 | Post a story | Photo, video, text | Seeing (unseen), answering, liking. **Not built**: the website's public page code has where a picture is uploaded and how a post or a reel is made of it, but no call that makes a story; the module named for it is not given out without a login | the call is not known | `Stories`, extended | L | posting by unofficial apps is watched closely | C |
| I15 | Notes, themes, translation, scheduling | All in the phone app | **Translation built** (`page/chats.rs`): Instagram's own translator. **Themes built** (`page/themes.rs`): a private chat has the colours of its theme, and can be given another for everyone in it; the pictures some themes have are not shown. **Notes built** (`page/notes.rs`): a person's note is in their profile, one's own is written, for those who follow each other, and taken away (`ownNote`); no songs, no answers to a note. **Scheduling not built**: the website's page code has nothing for messages | the website's calls | `Translate`, `ChatThemes`, `OnlineStatus`, `Scheduling` | M each | none known | C |

### Instagram: what the live runs showed

On 2026-12-23, between the two test accounts. "Passed" means that both sides
were looked at.

| # | Tried | Result |
|---|---|---|
| I2 | Typing, both ways; it goes with the message | Passed. A typing can come after the message it led to; the app now drops it |
| I7 | Two pins, unpinned at once | Passed, the newest first |
| I8 | Search a GIF and send it | Sent; our app misread the answer. Mended (a73b4cd0), not run again |
| I8 | The sticker panel | Refused: a variable was missing in our call. Mended (7b44b41e), not run again |
| I11 | Forward a text | Passed, marked as forwarded |
| I11 | Forward the other side's photo | **Refused** (`field_exception`). Open |
| I13 | Active now, both ways | **Not testable with A and B**: both accounts' activity status is off, so nothing is told or shown. The app now says so. Whether Instagram names accounts that do not follow each other is not known |
| I13 | Ghost mode hides that A is active | Not tried: it would pass without proving anything while the above is so |
| I15 | Translate a message | **Failed** twice: no text; the second time code 10, for a German text into `en`. What 10 means is not known. Open |

On 2026-12-24, three visits, each two hours or more after the one before. No
security check and no refused call. All 11 scenarios passed in the end:

| # | Tried | Result |
|---|---|---|
| I8 | A GIF searched for and sent; a sticker from the panel | Passed |
| I11 | Forward the other side's photo | Passed |
| I15 | Translate a message | Passed, with `en_US` for the language |
| I15 | A chat's theme, and its usual look back | Passed after a fix (e4c9715d) |
| I15 | A's own note, set and cleared | Passed after a fix. Taking it away is answered with nothing, so the app reads it back |
| I13 | Going online and offline, seen both ways | Passed after a fix. An account that only closed its connection was still called active 150 seconds later, twice. The app now says goodbye first (5a9aa77d), and the other side was told within 30 seconds |
| I13 | Ghost mode hides that A is active | Passed, before the goodbye was added. Behind it is one answer "not active", a minute after A opened the chat |
| I10 | Block and unblock | Passed |
| | 🦔 as a reaction | Passed |

Of a person one does not follow, Instagram tells only when asked. The app asks
every 150 seconds, and at most every 30 when the chat is opened, so a change
can show that much later. Both accounts' activity status is off again.

Not tried, and why:

- **I15, B reads A's note:** A and B do not follow each other, and the note is
  shown only to people who do.
- **I3, I6, I9:** lines, names and changes in a group need a group of test
  accounts only, and there is none.
- **I1:** nobody looked at a received GIF or sticker on the page.

## Google Messages

[H] is building this network now. **In progress there, not for picking:** SIM
choice, contacts, failure reasons, delivered and read by person, sending
again, group rename, people and picture, MMS subject and fetching, contact
cards, places, business cards and suggested replies, the spam folder, pinned
chats as the phone shows them, link cards, any emoji as reaction, typing, mute
from the phone, search on the phone. Done: RCS and SMS told apart, SMS off by
default, senders that take no answer.

What is left outside that work (protocol facts from the public description):

| # | Feature | In the real app | Ours now | How | Trait | Size | Risk | Use |
|---|---|---|---|---|---|---|---|---|
| G1 | Notifications while the app is closed | On the phone itself; the website while open | **Built, switched off, never tried live** [H]: `googlemessages` is not in `WOKEN` (`Pushes.kt`), so no app registers with Google until the owner agrees. With it, on Android the relay is given the app's push address; a push wakes the account, which asks the phone what is new. Proven against the fake relay only | Google's own page gives the relay its browser's subscription with the call that renews the login (kind `messages_web`, endpoint, two keys) | `pushes`, `push_key` | M | one more renewal of the login when the address changes; a wake counts as a website being used, so a login as a website may take the updates from an open Messages for web (G8 avoids that) | A |
| G2 | Lines such as "Ann joined", "now RCS", "encrypted" | Grey lines | Not shown | protocol: a status on such messages | new: service lines, [L] | S | none | B |
| G3 | Lock mark for encrypted chats | A small lock | Done [H], against the fake phone: a lock and "RCS, end-to-end encrypted now" under the chat's name, only while the phone says so and the chat goes by RCS. Nothing is said of older messages. Not tried live | protocol: field 24 of a conversation, as Google's page reads it | `ChatPreview::encrypted` | S | must never claim more than is known | B |
| G4 | Forward a message | Yes, as a new message without a mark | Done: the app sends it again in the other chat (`crates/share`), by the same way as anything written there, so "Allow SMS and MMS" holds for it (every send of `crates/gmessages` passes one gate, tests_carrier.rs) | ours: send again | none: `Forwards` is for networks that mark a forward | S | as SMS it costs money: SMS switch applies | B |
| G5 | Block and report spam, list of blocked | Yes | Done [H], against the fake phone: a chat's menu, "Blocked people" and "Spam" in the account's settings. Not tried live | protocol: requests 7, 8 and 9 about a conversation, 53 for the blocked, folders 5 and 6 | `BlockedList`, `SpamReports` | S | a report cannot be taken back, and may go to the carrier | C |
| G6 | Stickers and GIFs | A panel | The app's own sticker shelf (**Stickers** in the composer) sends pictures, and GIF files go as moving pictures. **Not built:** searching for GIFs, which Google's page does at Tenor with Google's own page key, not ours to use; and the packs kept on the phone, which need Google's own sticker service | page code of Messages for web | `crates/share` | S | by MMS it costs money: the SMS switch holds for them too | C |
| G7 | People you write to most | On top of a new chat | Done [H], against the fake phone: on top of New group, those with a chat. Not tried live | protocol: request 28, eight of them as Google's page asks | `TopPeople` | S | none | C |
| G8 | Our app and Messages for Web side by side | One website and two tablets at a time | **Built, never tried:** the login offers "log in as a tablet", which the phone keeps connected beside a website. An account logged in as a website stays one until it is logged in again | Google's own page says so of itself inside the tablet app (fields 5 and 6 of what the phone lists a device by), and names the limit of two; a public client has done the same since 2023 | `Network::logs_in_beside` | M | new kind of session on a real Google account | B |

Wait with these until [H] is done: the same files.

## Discord

Our own client with a normal user's login. See the section on risk below.
"Site" means that the call is in the website's own scripts (our copy).

| # | Feature | In the real app | Ours now | How | Trait | Size | Risk | Use |
|---|---|---|---|---|---|---|---|---|
| D1 | Formatting, names and emoji in texts | **Bold**, @Ann, #channel, server emoji | Done [N]: formatting, names, channels, times, server emoji (formatting both ways and names checked live; channels and server emoji not: no shared server) | ours; the names are in what we already receive | entities, `CustomEmojis` | M | none | A |
| D2 | Link cards and bots' cards | Shown | Done [N]: both; a video plays on the site it is from (not checked live) | in the message already | existing preview; cards from [T2] | M | none | A |
| D3 | Lines such as "Ann joined", "pinned a message", "missed call" | Grey lines | Done [N] (someone leaving a group checked live; the other lines not) | in the message already | new: service lines, [L] | S | none | A |
| D4 | Who is online, own status | Dots, "playing…", custom text | Done [N]: dots and own status, custom text and what someone plays included (checked live, but for what someone plays) | the connection sends it | `OnlineStatus` | M | low if only for what is on screen | A |
| D5 | Search | In a chat or server, by person, kind, date | Done [G2] by words and by person, on Enter: a chat, a server from inside it, every DM at once. Checked live in the chat, in a group and across the DMs, and in a server of our own. Discord indexes a new message late, by half a minute or more. By kind and date: no | site: `messages/search` | `Search`, [T2] | M | one search per press of Enter, not per letter | A |
| D6 | Jump to an old message | Yes | Done [G2] with D5 (not checked live) | documented: messages around an id | `Jump` | S | low | A |
| D7 | Mute a server or a channel, for a time | Yes, and "only mentions" | Done [N]: servers, channels and chats, for a time, only mentions (checked live for a chat and a group DM, and for a server of our own set to mentions only with one channel set to everything; not muting it) | site | `Mute`, extended | M | low | A |
| D8 | All server emoji, who reacted | Full picker, names | Done [N]: both; emoji of other servers only as Nitro allows (who reacted checked live; server emoji not: no shared server) | site: reactions list | `CustomEmojis`, [T1] | M | low | B |
| D9 | "@" suggestions | Yes | Done [N]: those already seen (checked live in a group DM) | those already seen: ours; others: a search on the connection | [T1] | M | reading many members raises risk: seen ones only | B |
| D10 | Bots: buttons and slash commands | Yes | Done [N]: buttons, menus with one choice, commands typed after `/`. Not: forms a bot opens, files or channels in a command, menus for several choices or for people (mock only, see below) | site: `interactions` | bot buttons from [T2]; commands new | M buttons, L commands | middle: exact form is checked | B |
| D11 | Voice channels and calls | The heart of Discord | None | protocol, encrypted end to end; no library checked | new: calls | L | middle to high: one more thing that must match | A |
| D12 | Notifications while the app is closed | Phone push | Not possible as far as found: the site's scripts name device endpoints only and no web push, and the phone's push needs Discord's own sender | site registers devices; the rest unknown | `pushes` | M | middle | A |
| D13 | Pins in servers, moderators' delete | By right | Done [N], shown by right (checked live in a server of our own, 2026-12-24) | same calls as now, with a check of rights | `MessagePins`, `Deletes` | S | low | C |
| D14 | Silent message | `@silent` | Done [N] (checked live) | documented flag | `silent` | S | low | C |
| D15 | GIF panel | Search, favourites | Done [N]: search, trending and favourites (search and sending checked live) | site: `gifs/search`, `gifs/trending` | [T1] | M | low | B |
| D16 | Start a thread or a forum post | Yes | Done [N] (checked live in a server of our own, 2026-12-24) | documented | `Forums` | S | low | B |
| D17 | Server members, roles, own nickname | A side list | Done [N]: own nickname; members with their highest role, silence, remove, ban, the audit log; slow mode and what a channel refuses, from the channel's row. The whole list only for who may manage the server, others see those this app has seen write. Giving roles: no (own nickname, slow mode, a closed channel and the audit log checked live in a server of our own, 2026-12-24; silence, remove and ban not) | site and connection | [L] | M | middle: member lists are what scrapers read | C |
| D18 | Join, leave, make and run a server | By invite | Done [N]: joining and leaving; making a server with a picture, its text, forum and voice channels (voice without calls) and categories, renaming and deleting a channel, invites (make, list, end), deleting an own server (checked live 2026-12-24, but not leaving, the picture and voice channels). Not: servers with questions or rules to accept first, friends' invites. A server, a group DM and a category are renamed too (tests only) | site: `invites` | `Joining` | S | **high to join** (often asks for a captcha), low to leave | C |
| D19 | Message requests | A separate folder | Done [N] (mock only, see below) | site: message requests | `Requests` | S | low | C |
| D20 | Inbox of mentions, saved messages | Both | Done [N]: both (both checked live, mentions in a group DM) | site: `mentions`, `saved-messages` | `SavedMessages`, new | S | low | C |
| D21 | Own name and picture, devices, blocked people | Yes | Done [N]. Changing the username: no. A login can be ended only where Discord said which one is this one (devices, name, pictures and the list of the blocked checked live; ending a login not) | site: `auth/sessions` and others | `OwnPhotos`, [T3] | M | middle: changes to an account may ask for the password | C |
| D22 | Scheduled messages | In the site's scripts, listed as a Nitro extra | The app's own Send later [N], which needs the app running. Discord's own: no, its form is unknown and it is a Nitro extra (not checked live) | site: `scheduled-messages` | `Scheduling` | S | low | C |
| D23 | Notes on people, server events | Yes | Done [N]: both; events are listed, marked and planned, at a place outside Discord only (planning an event and coming to it checked live in a server of our own, 2026-12-24; notes not) | site | new | S each | low | D |

### Discord: what could not be built

- **D12, notifications while the app is closed.** The site's scripts only name
  the addresses `DEVICES`, `DEVICES_SYNC` and `DEVICES_SYNC_TOKEN`; nothing in
  them calls one, and the site has no service worker and no push subscription.
  A phone push needs a token for Discord's own sender, which only its phone
  app has, given by a session that says it is Chrome
  (`android-native-push.md` calls that a high risk).
- **D22, scheduled messages.** The scripts have the address and the Nitro
  extra (`SCHEDULED_MESSAGES`), but not what is sent there. It is not guessed
  and not gone round: the app's own "Send later" is offered.
- **D18, joining:** a server that asks questions, or has rules to accept
  after joining, is joined in Discord's own app.
- **D18, making a server:** the form is the site's "Create My Own" template,
  read from its public scripts; it worked live on 2026-12-24. Renaming a channel, a
  category or a server sends its new name only, where the site's settings send every field again.

### Discord: what raises the risk

Discord forbids using a user's login in any other application, whatever that
application does; its safety page says it may suspend or end the account for
it. So nothing here is allowed, only more or less likely to be noticed. One of
our test accounts was logged out once. No feature makes this go away. These
are our judgement, not published rules:

- **Raises it most:** friend requests and first messages to strangers, joining
  servers, reading a server's whole member list, doing the same to many people
  or messages at once, sending the phone's contacts.
- **Raises it some:** calls the website does not make, or makes in another
  form; searching while typing; running day and night; a client description
  that differs from the website's (ours does differ today: `capabilities`
  2047 against 1767421 on the site, and no `launch_signature`).
- **Low:** only showing better what already arrives. D1, D2 and D3 send
  nothing new at all.

## Which Telegram parts being built now fit which network

"Yes": through the same trait with what is known today. "Try": the way is not
known yet. "No": the network has no such thing, or no way for us. "Own": in
progress there.

| Telegram item | WhatsApp | Signal | Instagram | Google M. | Discord |
|---|---|---|---|---|---|
| 1 Desktop notifications, 11 shortcuts, 29 media editor, 36 speech to text, 54 lock, 55 themes, 59 languages | yes | yes | yes | yes | yes |
| 2 Open at first unread | yes | yes | yes | yes | yes |
| 3 Service lines | yes | yes | yes | yes | yes |
| 4 Jump to mentions | yes, after W3 | yes | after I6 | try | yes |
| 5 "@" suggestions | yes | yes | yes | try | yes, those seen |
| 6 Formatting menu | yes | yes | no | no | yes |
| 7 Quote a part | no | no | no | no | no |
| 8 Who reacted | yes | yes | yes | own | yes |
| 9 Play while downloading | try, the files are encrypted | try, the same | yes | no, comes through the phone | yes |
| 10 GIF panel | try | try | try | try | yes |
| 13, 16 to 20 Group people and tools | yes | yes, with a patch | yes | own | yes, with care |
| 21, 22 Invite links and requests | yes | yes, with a patch | no | no | invites: risk |
| 28 View once | yes | yes | no | no | no |
| 28 Spoiler on a photo | no | no | no | no | yes |
| 30 Link card before sending | yes | yes | try | no | no |
| 33 Who read it | yes | yes | yes | own | no |
| 34 Search by date and kind | yes, own store | yes, own store | loaded part | own | yes |
| 35 All pinned messages | yes | yes | yes | no | yes |
| 44 Bot buttons | business buttons | no | no | own | yes |
| 50 Privacy, blocked people | yes | blocked only | blocked only | blocked only | try |
| 51 Devices | no | yes | no | no | yes |
| 56 Storage, 60 save a chat | yes | yes | yes | yes | yes |
| 58 Proxy | try | try | try | try | try |

The rows 56, 58 and 60 depend on how [T3] builds them: if they are made for
Telegram's library alone, the other networks need their own part.

### Discord: what its unread counts are

Discord gives, for each chat and channel, the newest message, the last one
read, and how many of the unread ones mention the account. It gives no number
of unread messages; its own client shows a server or channel with a mark, and
the mentions with a number. So here:

- a DM or group DM is counted from one page of its history (100 messages), at
  most ten chats in a run. More than a page is "100+"; one not counted has a
  mark and no number;
- a server and its channels have the mark. Nobody asks for a channel's history
  to count it. A channel read to its end is counted from there on, as its
  messages come;
- a count that missed messages, as after a lost connection, is given up and
  made again, not kept too low;
- mentions in a server follow its settings for @everyone and roles. In a group
  DM of more than 100 unread messages an older mention is not found.

A channel opens at its first unread message, as a DM does. This is proven
against the pretended server, on the mock and live, 2026-12-24. A channel whose
newest unread message was deleted is read to its end: seen live in a server only,
not in a DM or a group DM. One with only this account's own messages left is
read when it is opened (against the pretended server only). In ghost mode
neither is told to Discord.

### Discord: on the mock only

These have unit tests and mock scenarios and no live one, because each would
need strangers, a server or a bot of ours:

- a bot's buttons, menus and slash commands (D10): a bot, and a server or a DM
  with it;
- message requests (D19): someone who is no friend and shares a server with A.

The accounts share no server, and the app makes none, so what only a server
has is not checked live either: rules and moderation, members, roles and the
audit log, joining by an invite, a nickname per server, server emoji and
stickers, threads and forum posts, events.

Taking one file off a message with several has a live scenario
(`scenarios/live-only/files.feature`), which has not run yet.

## Cannot be done, and why

- **WhatsApp:** seeing or ending other linked devices, and changing the
  number: only the phone may. Payments: tied to the phone and the country.
  Meta AI: not wanted without asking, it reads what it is given.
- **Signal:** payments and donations: money, left out. Registering as the main
  phone: it would throw the real phone out. Released builds: the licence keeps
  Signal in the owner's own build. The lasting safety of a linked device: it
  is unlinked after some weeks without use.
- **Instagram:** sending view-once photos and polls: public clients can do it
  only with the phone app's own login, which we do not use and which would add
  risk. Own bio: no call is known. Archive: our client knows none. Vanish mode
  and calls: nothing public describes them for the website.
- **Google Messages:** editing, deleting for everyone, scheduling, pinning a
  chat from here, group pictures, group invite links: the phone has some of
  these, but neither the public description of the link to the phone nor
  Google's own page has an action for them. Whether a chat is muted on the
  phone is not said. A message scheduled on the phone shows with the clock of
  one that has not gone out, without its time, which the phone does not say
  here; this app never sends it. The app's own Send later stands in, while the
  app runs, and the SMS switch holds for it when its time comes. Calls are
  not part of this app.
- **Discord:** read and delivered marks do not exist there. Nitro things
  (emoji of other servers, big files, scheduled messages) need the
  subscription; going round it is the surest way to lose the account.
  Streaming and activities: far beyond a chat client.
  Scheduling on the network itself: the form of the call is unknown, and it is a
  Nitro extra; the app's own Send later stands in, while the app runs.
  Notifications while the app is closed: the site's scripts name endpoints for
  phones only, there is no service worker and no web push, and a push to our
  phone app would have to come from Discord's own sender.
  Not offered: servers that ask questions or have rules to accept first,
  invites from friends, making a server, giving roles, changing the username.
  A login is ended only where Discord said which one is this one, so that this
  one is never ended by mistake. Files of every kind (photos, videos, music)
  are one right there: refusing one refuses all.

## Already there

So that nobody lists these as missing:

- **WhatsApp:** edits, deletes and kept deletes, polls, places, contacts,
  typing, online, pin and archive of chats, blocking, photos and "about", the
  status feed unseen.
- **Signal:** edits, deletes, typing, both receipts, search and jump, sending
  again.
- **Instagram:** requests, follow, mute, pin, edit, unsend, stories unseen,
  posts, push with content.
- **Discord:** servers with channels and threads, albums out, polls and votes,
  forwards, server stickers, group chats, typing.
- **Every network:** reminders, snooze, the tray, one person across networks.

## If the owner has no preference

A first round, all of it felt daily and none of it adding calls that look
strange:

1. The two faults above.
2. Shared by all five: service lines (W6, S4, I3, G2, D3), after [L] has the
   trait.
3. WhatsApp: W1, W2, W4, W3, W5.
4. Discord: D1, D2, D6, D7.
5. Signal: S2, S3, S5, S7.
6. Instagram: I1, I4, I7, I10.
7. Google Messages: nothing before [H] is done; then G4.

A second round: W7 to W11, S1 (reading first), S6, I2, I9, D4, D5. Calls (W13,
S20, D11) are the biggest gap everywhere and a job of their own for each
network; WhatsApp first, because its library already has them.

## Sources

Read on 2026-12-22:

- our crates and the pinned sources of whatsapp-rust, presage and
  libsignal-service;
- mautrix-gmessages, mautrix-signal and mautrix-meta (AGPL): facts about the
  protocols only, nothing copied;
- our saved copy of Discord's website scripts;
- <https://signal.org/blog/pinned-messages/>;
- <https://9to5google.com/2026/11/27/new-google-messages-features/>;
- <https://discord.com/blog/discord-patch-notes-december-14-2026> and
  <https://discord.com/blog/discord-update-september-25-2026>.

From search results only, the pages were not opened:

- Discord on user logins in other apps:
  <https://discord.com/safety/360044104071-Tips-against-spam-and-hacking> and
  <https://support.discord.com/hc/articles/115002192352>;
- Instagram's messages:
  <https://about.fb.com/news/2025/02/new-instagram-dm-features-stay-connected/>;
- WhatsApp:
  <https://blog.whatsapp.com/new-feature-roundup-missed-call-messages-new-status-stickers-and-more>.
