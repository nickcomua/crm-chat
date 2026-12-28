# What each network can do

One row per network and capability: "yes", "no: reason", "later: reason" or
"not planned: reason" (the owner decided against it).
The capability names are the shell's vocabulary
(`crates/network/src/vocabulary.rs`). "Live" or "checked live" means that a
run on the real network passed; "failing" and "mock only" mean what they say.
A plain "yes" is built and passes on the mock or against made-up answers, and
no live result is written down for it here. A "yes" marked *unverified* was
built from the network's web client and tested only against this repository's
stand-ins (no live run was allowed or possible); it needs one live check
before it is trusted.

Stories are always seen anonymously: where a network cannot show one without
telling the author, stories stay off.

**Google Messages has not been used with a real account yet** (2026-12-22):
one real login passed Google's own page, then the relay refused it with code
49, for want of the result of Google's own check (BotGuard). The app now runs
that check in a browser window and sends its result; whether Google takes it,
only the next login shows. Every "yes" in its rows is *unverified* until then
([new-networks.md](new-networks.md#google-messages)).

| Network | Capability | Status |
|---|---|---|
| Discord | deleteChat | yes, checked live (DM closed and opened again): closes a DM or leaves a group DM, for this account only (Discord has no deleting for both) |
| Discord | archive | no: Discord has no archive |
| Discord | mute | yes, checked live (muted, unmuted, seen from a fresh login): the DM's notification override, as the web client sets it |
| Discord | pinChats | later: Discord's private-channel ordering is client-side only; would be this device's own |
| Discord | markUnread | yes, checked live: a manual ack just before the newest message, as the web client's "Mark Unread" |
| Discord | requests | yes, on the mock only: message requests, accepted or refused (a live check needs a stranger). Friend requests are listed by `people_asking` |
| Discord | groupAdmin | yes (was there): group DMs |
| Discord | people | yes: find among friends and known users, profile, add friend / accept / decline / cancel / remove, block / unblock, open a DM. Friend requests are sent only on a tap, as the web client sends them (`PUT /users/@me/relationships/{id}` with its "User Profile" context). Checked live: the profile popout. Not checked live: friend requests and blocking (the spare accounts are already friends; unfriending them to test was not worth the account-flag risk) |
| Discord | matchContacts | no: Discord's contact sync is phone-app only and a known account-flag trigger |
| Discord | profilePhotos | yes: the current avatar at 1024 px (Discord keeps no older ones) |
| Discord | stories | no: Discord has none |
| Discord | posts | no: Discord has none |
| Discord | typing, edit, delete, forward, polls | yes (were there) |
| Discord | presence | yes, checked live both ways; an account goes offline at once only after a normal close of the connection |
| Signal | (live runs) | on 2026-12-23, two test accounts that were linked before: what is "live" below passed on the real network. Linking a new device was not repeated; the QR code and its change every 45 seconds are live |
| Signal | deleteChat | live (2026-12-24): for A only (`DeleteForMe`); B keeps the chat |
| Signal | archive, mute, pinChats, markUnread, folders, personNotes | live, in Signal's storage service. A group made seconds before is shown muted at once and stays so over a restart; the change waits and is written to the account when the phone has made its record of the group. That later write is not seen live: the phone made no such record while the tests ran, probably for the same reason as the profile key under "people" |
| Signal | requests | live: accepting, when the two test accounts first met. Refusing one was not tried live |
| Signal | groupAdmin | live: make, rename, leave (an only admin names another first), description, picture, admins and members, removing, one invite link that can ask first, only admins write, folders with groups. A group's name has 32 characters at most |
| Signal | people | live: who someone is, their "about", name and picture, read again when looked at; shared groups. Finding a number not in the contacts: no, the library has no such lookup here. Blocking: live (2026-12-24), blocking, unblocking and the list of the blocked. An hour after a block Signal gave this device no credential for the account any more, and no group could be made (seen live). By the public sources the phone makes a new profile key at a block, and only the current one gets a credential. Signal's Android app shares it when it is opened, or in the background at most once in 6 hours (not seen live) |
| Signal | matchContacts | the contacts the phone shared; Signal's contact discovery (CDSI) is not wired. Not tried live: neither test account is in the other phone's contacts |
| Signal | profilePhotos, ownPhotos, ownBio, own name | live, both ways (one picture; Signal keeps no older ones) |
| Signal | stories | seeing, answering and reacting are written, not tried live; a reaction is remembered here (the library keeps none) and cannot be taken back; posting one: no, the library cannot |
| Signal | stickers | sending one by its pack's link and receiving it: live. Adding and removing a pack is written, not tried live |
| Signal | posts | no: Signal has none |
| Signal | typing, edit, delete, receipts, ghost mode, view once, pinned messages, contacts, formatting, mentions | live |
| Signal | presence | no: Signal shows none |
| Signal | forward, polls, albums, files up to 70 MB both ways, GIF, voice, timers | live; also a link's card and a sticker of a pack that was not added. Upload progress: no, the library does not tell |
| TikTok | deleteChat, mute, pinChats, markUnread, archive | later: TikTok's IM commands for these are unknown here and cannot be tried (no live runs on TikTok) |
| TikTok | requests | later: TikTok's message-request inbox (`inbox_type`) is not listed yet |
| TikTok | groupAdmin | yes (was there), *unverified* |
| TikTok | people | yes, partly: who the people in the chats are (name, @name, link, picture) and their chat. Finding people and following are TikTok's signed web calls: later |
| TikTok | matchContacts | no: phone-app only |
| TikTok | profilePhotos | yes: the largest picture the IM's profile answer gives; *unverified* that it carries `avatar_larger` (falls back to the medium one) |
| TikTok | stories | no: TikTok marks stories seen |
| TikTok | posts | later: profile videos come from a signed `item_list` call, not tried |
| TikTok | typing, edit, presence, forward, polls | no (off before this work): not in what TikTok's web DMs were seen to do |
| TikTok | delete | yes (was there): for this account only |
| Google Messages | deleteChat | yes, *unverified*: the phone's own "Delete" (action 1, with the conversation and, for one person, their number), for this account only. An RCS group is left first, or its next message would bring it back |
| Google Messages | archive, mute | yes, *unverified*. Archiving is sub-action 4 of action 15 and taking back 3, as in the code of Google's own web page |
| Google Messages | markUnread | yes, *unverified*: action 14; read again by the read mark on the last message. A mark set on the phone shows here |
| Google Messages | pinChats | later: a conversation pinned on the phone shows as pinned here, but no action to pin one is known |
| Google Messages | requests | no: SMS has none (what the phone takes for spam is under `reportSpam`) |
| Google Messages | blockedList, reportSpam | yes, *unverified*: whom the phone blocked (action 53 and its folder 6); a person's chat is blocked and reported at once (sub-action 8 of action 15), a group only reported (9), asked first, as the messages go to Google and may go to the carrier. The phone's spam (folder 5) is a list in the account's settings, with "Not spam" (sub-action 2) |
| Google Messages | groupAdmin | yes, *unverified*: a group of two or more people, RCS where the phone says all of them have it, else MMS. Only an RCS group can be left; an MMS group can be muted or deleted here |
| Google Messages | members, editChat, moderation | yes, *unverified*, RCS groups only: rename (sub-action 17), add (action 20, only someone the phone says has RCS, and in an encrypted group only one who can encrypt), remove (action 54). The phone does not say who made a group, so everyone in one is offered this, as on Google's own web page. No group pictures: that page has none either |
| Google Messages | readBy | yes, *unverified*: only the names the phone puts in a message's own line ("Read by …") |
| Google Messages | bots | yes, *unverified*: the replies and cards a business offers, and "Download" on an MMS that waits. Links, calls and places open here and the business is not told; an answer goes by RCS or not at all |
| Google Messages | search | what is kept here, and chats the phone finds by name (action 49), 4 s at most |
| Google Messages | people | yes, *unverified*: the phone's contacts by name or number, any typed number, who a conversation is with, their chat (nothing is sent by opening it), block (action 7) and unblock (action 2), from an existing conversation only |
| Google Messages | carrierTexts | yes, *unverified*: "Allow SMS and MMS", off at first; until then RCS only, and an SMS chat shows why it has no message field ([new-networks.md](new-networks.md)) |
| Google Messages | simCards | yes, *unverified*: where the phone has two or more SIM cards, a chat names its own above the message field and another can be taken for it; an RCS group stays with its number ([new-networks.md](new-networks.md)) |
| Google Messages | phoneBook | yes, *unverified*: the phone's contacts (names, all numbers; their pictures come with their chats) are kept on this device once "Contacts of …" in Settings → Contacts is on; changes and deletes on the phone follow at once, and are also looked for at every start. Chats and groups use the names whether it is on or not. Nothing about them is sent to anyone unless "Find contacts on …" is on for a network |
| Google Messages | topPeople | yes, *unverified*: the eight the phone counts (action 28), first in New group |
| Google Messages | whoReacted | yes: from the reactions the phone hands over with a message |
| Google Messages | contacts | yes, *unverified*: the phone's contacts are listed when one is to be sent, and it goes as a vCard file, by RCS or (with the switch on) MMS; one that comes shows as a contact. Opening a contact's chat sends nothing |
| Google Messages | matchContacts | no: every number can be written to |
| Google Messages | profilePhotos | yes, *unverified*: the picture the phone's contact has (one) |
| Google Messages | stories, posts, presence, polls | no: SMS/RCS through the phone have none |
| Google Messages | typing, delete | yes, *unverified* |
| Google Messages | edit | no: the code of Google's own web page (read 2026-12-22, without a login) sends the phone no action that edits, deletes for everyone or schedules. Edits and deletions made on a phone are shown |
| Google Messages | forward | no mark of a forward exists there: a message sent on is a new one, by the same way as anything written in that chat, so "Allow SMS and MMS" holds for it (`crates/share`) |
| Google Chat | markUnread | yes, *unverified*: the read mark moved to just before the newest message |
| Google Chat | deleteChat, archive, pinChats, mute | later: their requests are not known here |
| Google Chat | requests | later: Google Chat's "message requests" are not listed yet |
| Google Chat | groupAdmin | later |
| Google Chat | people | yes, partly: who someone is (name, email, picture) and their existing DM. Finding people and starting a DM: later |
| Google Chat | matchContacts | no: Workspace directory only |
| Google Chat | profilePhotos | yes: the current picture at 1024 px |
| Google Chat | stories, posts, presence, polls | no |
| Google Chat | typing, edit, delete | yes (were there) |
| Slack | markUnread | yes: `conversations.mark` just before the newest message |
| Slack | mute | yes (was there): this device's own |
| Slack | deleteChat, archive, pinChats | no: Slack has no such thing for a person's DMs (archive is for channels, admin only) |
| Slack | requests | no: Slack Connect invitations are not messages |
| Slack | groupAdmin | yes: private channels made, members invited, left |
| Slack | people | yes: find in the workspace, who someone is, open a DM. No friends or follows in Slack |
| Slack | matchContacts | no: needs `users:read.email` and emails, which the shell's contacts do not have |
| Slack | profilePhotos | yes: the largest custom image |
| Slack | stories, posts, polls | no |
| Slack | typing | no (off before this work): Slack sends typing only over its RTM socket |
| Slack | presence | later: `users.getPresence` per person, not wired to the page |
| Slack | edit, delete | yes (were there) |
| LinkedIn | markUnread | yes, *unverified* |
| LinkedIn | deleteChat | yes, *unverified* |
| LinkedIn | requests | yes, *unverified*: pending message requests listed, accepted, or turned down (the conversation is deleted) |
| LinkedIn | mute | yes (was there) |
| LinkedIn | archive, pinChats | later |
| LinkedIn | groupAdmin | later |
| LinkedIn | people | yes, partly: who someone in a chat is (name, headline, link, 1st degree), their chat. Finding people and connection requests: later (*unverified* endpoints are a known account-restriction risk) |
| LinkedIn | matchContacts | no |
| LinkedIn | profilePhotos | yes, *unverified*: the largest picture in the conversation's answer |
| LinkedIn | stories | no: LinkedIn has none |
| LinkedIn | posts | later: profile posts need the feed's GraphQL queries |
| LinkedIn | typing, edit, delete | yes (were there) |
| X | mute | yes, *unverified* |
| X | deleteChat | yes, *unverified*: for this account only |
| X | requests | yes, *unverified*: untrusted conversations listed, accepted, or deleted |
| X | archive, pinChats, markUnread | later |
| X | groupAdmin | later |
| X | people | yes, *unverified*: find (typeahead), who someone is, follow / unfollow / cancel, block / unblock, their chat |
| X | matchContacts | no |
| X | profilePhotos | yes: the original-size avatar |
| X | stories | no: X has none |
| X | posts | later: profile tweets with media need X's GraphQL `UserMedia` query and its rotating ids |
| X | typing, delete | yes (were there) |
| X | edit | no: X DMs edit only in X Premium |

The account kit (Google Messages, Google Chat, Slack, LinkedIn, X, Signal) has
forwarding and polls now, and Signal uses both. It has no presence, so none of
them can offer that until the kit does.

## The mock, in the wide form

The people worker kept the mock as one wide row; same meaning of yes / no / later.

| Network | deleteChat | groupAdmin | requests | people | matchContacts | profilePhotos | stories | posts | archive | mute | pinChats | markUnread | typing | presence | edit | delete | forward | polls | profile | contacts | albums |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Mock | yes [M1] | yes [M2] | yes [M3] | yes [M4] | yes [M5] | yes (stories.rs) | yes (stories.rs) | yes (stories.rs) | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes |

## Mock (`crates/mock-network/src/people.rs`, `contacts.rs`, `network.rs`)

The mock is no network: its row is what the shared scenarios and the page
check against, for every network that implements the same traits. Its
people are made up (A, B, C, "Dana Example", "Eli Example").

- [M1] Delete chat for A takes A's messages and hides the chat until the
  next message; "for both sides" only on a private chat or a chat A owns
  (`can_delete_for_all`), as a network allows it. A group A does not own
  is left.
- [M2] `create_group` with any of the mock's people; leaving is Delete chat
  without "for both sides".
- [M3] Accept joins the chat; Decline hides it and its messages from A, and
  a new message brings it back as a request.
- [M4] Finding by name, username (exact, prefix, contains) or by four or
  more digits of a number; friends both ways, requests both ways, follow
  and block (`Relations`). A number shows only to friends. A chat with
  someone found is made when A asks for it and stays out of the list until
  someone writes. The peer side relates through the control port
  (`/peer/<who>/relate`, `person`, `people_asking`).
- [M5] By the digits of the number (`contacts.rs`): anyone in the people
  directory but A, one answer per person, as `People::person` gives them.

## Bios on every network (`ownBio`, 2026-12-22)

"Shown" is in the person's profile, or the group's; "own" is Settings →
Accounts → Bio (`ownBio`, `web/src/ownBio.ts`). Telegram's and
WhatsApp's passed live on 2026-12-22 (one's own, the other side's, a group's
description), and Discord's too (one's own and the other side's, 4 of 4
scenarios, one run); on every other network the shapes are only checked against
made-up answers, and *unverified* marks a
call whose shape itself comes from no client's own code here.

| Network | A person's | A group's or channel's | Own, and its length |
|---|---|---|---|
| Telegram | yes (`getUserFullInfo`) | yes (the full info's description) | yes: `setBio`, one line, `bio_length_max` characters (70, 140 with Premium). TDLib sends no text its stored copy already has, so a change first brings that copy up to date, and is read again after |
| WhatsApp | yes: the text status (emoji and words, `WAWebMexFetchTextStatusListJobQuery`), else the older "about", kept a minute | yes: the group's description | yes: the text status, one line of 139 characters (the length is from memory, *unverified*: the app refuses a longer one itself). Removing it takes the text status away; an older "about" set before may then show again. The app sets the text status because phones no longer read the older one's update |
| Discord | live (2026-12-22): the profile popout's "About me", kept a minute | no: a group DM has none; a server's description is not shown yet | live (2026-12-22): `PATCH /users/@me/profile`, any lines (one line tried live), 190 characters as the web client's form has it (the app refuses a longer one itself; Discord was not sent one) |
| Signal | yes: the profile's emoji and "about", asked again when looked at; live both ways (2026-12-23) | yes: the group's description | yes: one line of 140 characters (from memory, *unverified*); the name, picture and emoji stay |
| Instagram | yes: the profile page's own query (`PolarisProfilePageContentQuery`), kept five minutes; the hover card has no bio. Live (2026-12-22) it answered for both spare accounts, whose bios are empty; one with words in it is *unverified* | no: Instagram's groups have none | no: the call that changes it is in no part of the web client seen here, and a guessed one on an account is not worth its risk |
| Slack | yes: the "title" (what someone does), its marks as words | yes: a channel's purpose and topic | yes: `users.profile.set` with `title`, one line; Slack documents no length. Needs the scope `users.profile:write`, which `web/src/slackManifest.json` now asks for: a login made before says `missing_scope` until the Slack app is updated and logged in again |
| X | yes, its links written out | no: X's groups have none | yes, *unverified*: `account/update_profile` with `description`, 160 characters, any lines |
| LinkedIn | yes: the headline | no | no: editing the headline goes through the profile editor's calls, not known here, on a network known to restrict accounts |
| Messenger | no: the intro is not in the profile header this client reads, and no call for it is known here | no: Messenger's groups have none | no, for the same reason |
| TikTok | no: the IM's profile answer is not known to carry the signature, and the web page's own call is signed | no | no: a signed web call, never tried (no live runs on TikTok) |
| Google Chat | no: Google Chat has none for a person | later: a space has a description (`GroupDetails`), in an answer this client does not ask for yet | no: there is none |
| Google Messages | no: SMS and RCS through the phone have none | no | no: there is none |

A new bio is checked against the network's length before it is sent, and is
refused, never cut. `Profiles::set_description` (Telegram, WhatsApp and the
mock) is for the shared scenario; the page does not offer it.

## Who is in a group (`groupMembers`, 2026-12-22)

A group's profile opens on its Members tab (`web/src/membersView.ts`); a tap
on someone opens the private chat with them. On the mock and against made-up
answers only: no live run has asked for a group's members yet.

| Network | Where they come from | Owner and admins |
|---|---|---|
| Telegram | `getBasicGroupFullInfo`, or `getSupergroupMembers` 100 at a time; a group that hides its members says so | yes |
| WhatsApp | the group's metadata, as for its description, kept a minute. No photos: WhatsApp would have to be asked about each person | yes |
| Signal | the group as this device keeps it | admins; Signal has no owner |
| Discord | a group DM's people, kept up by `CHANNEL_RECIPIENT_ADD` and `_REMOVE`. A server's members are not given to a client that is no bot | its owner |
| Slack | `conversations.members`, 100 at a time | no: Slack says it of the workspace, not of a channel |
| Instagram | the inbox's own list of the group | not in the inbox |
| Messenger | the mailbox's participants. Someone leaving (`removeParticipantFromThread`) is *unverified* | not read |
| LinkedIn | the conversation's participants as last listed | no |
| X | the conversation, asked for again; of an X Chat only chat, as last listed | not read |
| TikTok | the inbox's first page of participants (offline only: no live runs) | not read: what its `role` numbers mean is not known |
| Google Chat | not yet: the shape of the answer cannot be checked without a live account | |
| Google Messages | not yet | |

## The same on every network (the app's own)

- Contacts from a .vcf file on every shell (vCard 2.1, 3 and 4,
  `crates/share/src/people/vcard.rs`), and on Android from the phone's
  address book (READ_CONTACTS, asked for only on "Import phone contacts").
- They stay on this device (`<data>/.people.json`; `/tdlib/.people.json`
  in the browser). A network gets an account's contacts only once its
  "Find contacts on …" switch is on; the switches start off.
- Only numbers go to a network: `crm_chat_core::Contact` has no email, so
  emails only help suggest the same person on this device.
- One person across networks (suggestions by phone, email, then name and a
  similar username; Join, Not the same, Split; "One row per person") is
  the app's, in `crates/share/src/people` and the page's
  `addressBook*.ts`.


## Telegram and WhatsApp

What the shared scenarios did between the test accounts A and B on the real
networks (`integration/networks`), from one full run of each on 2026-12-22,
Telegram at da564f39 and WhatsApp at 6113c21c
([the results](#the-full-runs-of-2026-12-22)).
"Live" means every scenario that needs the capability and could run passed;
"part live" names what could not run. "Mock only" means that
no real account was tried.

| Capability | Telegram | WhatsApp |
|---|---|---|
| typing, recordingStatus, presence | live | live |
| edit, delete, kept (deleted and edited messages) | live | live |
| forward | live | live |
| polls | live, with quizzes and closing | live; quizzes and closing: no |
| locations, contacts | live, with live locations | live; live locations: no |
| photos, files, voice, mediaCaptions, largeFiles | live | live, every file byte for byte |
| roundVideo, albums, secretMedia, listened | live | no. An album (`albumMessage`) is later: photos go one by one |
| archive, mute, pinChats, markUnread | live | live |
| pinMessages, search, scheduled, silent, translate, formatting, draftSync, mentions | live | no |
| stickers, stickerPacks | live; a custom emoji: mock only (it needs a Premium account) | stickers: mock only, no scenario runs for it without packs; packs: no |
| groups, groupAdmin | live | live |
| join, comments, forums, savedTopics, autoDelete, approveLogin | live | no |
| savedMessages | live | live |
| profile (shared media, files, voice messages, links) | live | live, from this device's own copy of the messages [W7] |
| deleteChat | live, for A alone and for both | live, for A alone; for both: no [W1] |
| people [T1] [W2] | part live: finding, blocking and who someone is. Asking, accepting and writing to a stranger need a third account: mock only | the same |
| matchContacts [T2] [W3] | live | live |
| profilePhotos, ownPhotos [T5] [W4] [W6] | live, a group's too | live, a group's too |
| ownBio, and a group's description | live | live |
| stories [T3] [W5] | live: listed, seen without the author being told, answered; reactions on the mock and in unit tests only (with A and B swapped: B may post no story until 28 December 2026, 22:02 UTC) | live, the same; reactions live too: given and seen by the author, kept over a restart, taken back (28 December 2026) |
| posts [T4] | live: listed, and one sent to a chat (swapped too) | no: WhatsApp has no posts on a profile |
| firstMessage (the whole history) | live | no |
| ghost | live | no |
| readReceipts | live | live. Sent, delivered, read apart (`deliveryReceipts`): mock only, B's phone would have to be offline |
| requests | no: Telegram has no message requests | no: a stranger's chat is in the list |
| secondSession (another device of A) | live | live |
| logging out, and a session ended elsewhere | live, on a spare login | mock only: it would end a saved session |
| loginQr | live | live as far as showing a code and a fresh one after it; linking by it: mock only |
| loginCode, loginPassword | mock only: no test number (`loginPhone`) | no |
| push, pushContent | live; while Telegram limits registrations (`FLOOD_WAIT`, about 20 minutes in the full run) no push address is registered | **failing**: no Web Push arrives ([android-native-push.md](android-native-push.md)) |
| nativePush | on a phone only, outside the scenarios | no |

### The full runs of 2026-12-22

Test accounts A and B. Each account's bio, name and photos were saved first and
were the same afterwards. No security check or logout.

| | Commit | Passed | Failed | Skipped |
|---|---|---|---|---|
| Telegram | da564f39 | 213 | 8 | 16 |
| WhatsApp | 6113c21c | 153 | 7 | 76 |

WhatsApp was not run again: its crate did not change between the two commits,
and the shared code only gained the word `deleteForAll`.

Telegram, failed; each passed when run again on the same commit:

- Five story and post scenarios ("A sees B's posts", "A sends B's post to a
  chat", "B's story is among A's stories", "B's story is seen without B being
  told", "A replies to B's story"): Telegram lets B post no more stories this
  week. All five passed with A and B swapped.
- "The push address outlasts a restart" and "An address given while offline is
  registered once A is online": Telegram limited the registrations
  (`FLOOD_WAIT` of about 20 minutes). Both passed after the wait.
- "An unmuted chat notifies again": no notification within 15 seconds, where it
  usually takes one or two. The likely cause, by TDLib's source: it sends two
  changes of a chat's notifications side by side, so Telegram may keep the
  older one. A mute now waits for Telegram's answer before the next change
  (`crates/telegram/src/actions.rs`, `set_muted`).

An earlier full run the same day, at 6113c21c (211 passed, 9 failed), found two
faults in the app, both fixed before da564f39:

- A scheduled message that went out while the app was closed left its chat at
  1 unread, because Telegram counts it as unread for its own sender
  (`crates/telegram/src/schedule.rs`, `went_out`).
- TDLib could crash when the program quit while it was busy. Quitting now
  closes the clients first (`crates/telegram/src/quit.rs`), and the full run
  ended cleanly.

In that run "A scheduled message waits, then goes when sent now" also failed
once: the message was missing from A's list for 15 seconds right after a
restart, but not lost. The likely cause, by TDLib's source: the list it reads
after a reconnect can be older than the message, and TDLib then drops the
message. The app now asks Telegram for a dropped one again
(`crates/telegram/src/schedule.rs`, `look_again`).

Telegram, skipped, for want of: a test number (`loginPhone`, 2), a login window
(1), a push only a phone can read (1), a third account (10), a phone that is
offline (`deliveryReceipts`, 1), a Premium account (`customEmojiText`, 1).

Both Telegram faults were then tried on purpose, twelve rounds each on account A
(2026-12-23): without the two changes each was seen once in twelve, with them
not again. That does not prove them gone.

WhatsApp, failed:

- All six push scenarios: no Web Push arrives.
- "Reading the chat here clears it on another device": WhatsApp usually takes
  about 11 seconds to tell the account's other device, and the scenario waited
  15. It passed when run again with a longer wait; it now waits 60 seconds.

WhatsApp, skipped: what WhatsApp lacks, and what needs a third account, a spare
login or sticker packs.

## Telegram (`crates/telegram/src/people.rs`)

- [T1] Finding: `searchUserByPhoneNumber` for a number, `searchContacts` and
  `searchPublicChats` for a name or username (users only; public groups and
  channels are the chat search's). Add and Remove are the contacts
  (`addContact` without sharing the number, `removeContacts`); Block and
  Unblock `setMessageSenderBlockList`. Telegram has no friend requests or
  following: `people_asking` is always empty, and Follow, Accept and the
  like answer an error.
- [T2] One number at a time with `searchUserByPhoneNumber`, each number
  once per run of the app. `importContacts` would be fewer requests, but it
  adds every number found to the account's contacts, which the person did
  not ask for. A flood wait of up to 30 s is waited out; a longer one is
  said (`FLOOD_WAIT_<seconds>`), and what was asked stays known for the
  next try.
- [T3] Never marked seen: TDLib counts a view only through `openStory`
  (which calls `readStories`), and this client never calls it; the list
  (`loadActiveStories`, `getChatActiveStories`), the story (`getStory`) and
  its file tell the poster nothing. Live stories are left out. Telegram
  does not say when an active story ends, so `until` is 0. A reply is a
  message answering the story; a reaction `setStoryReaction`, in Telegram's
  spelling ("❤" without U+FE0F). The story offers what
  `getStoryAvailableReactions` answers, and its `chosen_reaction_type` is
  this account's own reaction, shown when the story is opened again.
- [T4] A Telegram user posts nothing to a profile but the stories kept
  there (`getChatPostedToChatPageStories`): those are their posts, one story
  each, pinned ones first.
- [T5] `ownPhotos`: Telegram keeps several profile photos. `setProfilePhoto`
  adds one and makes it current (`deleteProfilePhoto` takes one away, by
  the id `getUserProfilePhotos` gives); a group's or channel's is
  `setChatPhoto`, where the account may change it. An older one is made current
  again with `inputChatPhotoPrevious`; a video or GIF becomes an animated
  photo. A group's older photos are its "changed the photo" messages,
  deleted as messages. Where the account may not change it, TDLib's error
  is passed on (`crates/telegram/src/own_photos.rs`).
- The desktop and Android shells answer these as `telegram_<command>`
  through Telegram's trait (`desktop/src/networks.rs`, `TELEGRAM_ON_TRAIT`);
  the browser's Telegram worker has a command for each
  (`crates/telegram-web`).

## WhatsApp (`crates/whatsapp/src/people.rs`)

- [W1] On every device of this account (the `deleteChat` app state
  mutation); a group is left first. WhatsApp deletes no whole chat for the
  other side, so `canDeleteForAll` stays off.
- [W2] By number only (the usync exists query): WhatsApp has no directory
  of names. A name finds the account's own address book. A linked device
  adds no contacts and WhatsApp has no requests: Block and Unblock are all
  there is.
- [W3] All the numbers in one exists query, as WhatsApp Web checks a
  contact list.
- [W4] Only the current picture: WhatsApp keeps no older ones. It is asked
  for (`w:profile:picture`) when the profile opens, and downloaded when
  shown.
- [W5] Status updates from contacts, kept here for their 24 hours. Seeing
  one sends no read receipt (only the delivery receipt every message gets),
  so the poster's viewer list does not show this account. A reply quotes
  the status in the dialog with its poster. The one reaction is WhatsApp's
  green heart (`statuses.rs`, a like); it is kept with the status here, can
  be taken back, and the likes of one's own status show among who saw it.
- [W6] `ownPhotos`: WhatsApp keeps one picture. Setting it replaces it
  (`w:profile:picture`, a JPEG); removing it leaves none. A group's is the
  same query to the group, for its admins (whatsapp-rust 0.8,
  `profile().set_profile_picture`, `groups()` set and remove). Only a JPEG is
  taken (the page makes one); making an older picture current answers that
  WhatsApp keeps one (`crates/whatsapp/src/own_photos.rs`).
- [W7] `profile`: who the chat is from WhatsApp (the number, the bio, a
  group's description and size), its shared media, files, voice messages and
  links from this device's copy of the messages
  (`crates/whatsapp/src/bio.rs`).

## Checked live by hand (2026-12-21)

Before the scenarios for these existed; the table above has the newer results.

`integration/networks/examples/people_live.rs`, between the spare test
accounts A and B only, each check once:

- Telegram: find (by username, B finds A; by name, A finds B), match (B's
  number to B, no contact added), block and unblock (relation as before
  afterwards), story (B posts a story only A may see; A lists and loads it;
  B's viewer count stays 0; A's reply and reaction then count as one
  interaction; the reply is deleted and the story taken down). Neither
  account has a profile photo, so `profilePhotos` was seen only empty.
- WhatsApp: find and match by B's number, block and unblock, status (B
  posts a text status only A receives; A lists it; no read receipt reaches
  B; A's reply quotes it and is deleted; the status is revoked). No
  profile picture on either account either.
- `ownphoto`, on both: B sets a made-up 640×640 JPEG as its profile
  photo, A sees it through `profilePhotos` and downloads it, B deletes it,
  and A sees none again. So the photo download is checked too.


## Messenger and Instagram

| Network | Capability | State |
|---|---|---|
| Messenger | deleteChat | yes: the web client's task 146 (`remove_type` 0) deletes the chat for this account, both for normal (`m:`) and encrypted (`e:`) chats; an encrypted chat's kept history goes too. For everyone: no, Messenger has no such thing. Checked live once, from the spare account on an encrypted dialog (2026-12-21): the chat was gone after a fresh start, and a new message sent from the same account brought it back. That row is made from the messages this device keeps: Messenger itself had not listed the chat again two starts later, and until it does, muting, archiving, marking unread and deleting it again answer "Messenger has not listed this chat yet". Not checked: a message from the other side |
| Messenger | archive | yes: task 146 (`remove_type` 1) and task 242 to take it back, for both kinds of chat |
| Messenger | mute | yes: task 144, muted for good or unmuted, for both kinds of chat |
| Messenger | markUnread | yes: task 49 sets the read mark before the newest message; task 21 marks read |
| Messenger | typing | yes for normal chats: fire-and-forget task 3. In encrypted chats it goes over the encrypted protocol, both ways (`<chatstate>` with `composing` or `paused`). Its server tells a device who is typing only after the device said it is in use (`<presence type="available"/>`), which the app says while it is on screen and not in ghost mode: so in ghost mode, or in the background, nobody's typing shows. Tried live between the test accounts (2026-12-23): nothing came before that, everything after |
| Messenger | edit | yes: in normal chats task 742 (at most 5 edits within 15 minutes); in encrypted dialogs an encrypted edit message (`EditMessage` keyed to the account's own message, the stanza marked `edit="1"`), within 15 minutes. Checked live from the spare account: the other side's client got the new words. Encrypted groups: no, this client does not send to them yet |
| Messenger | delete | yes: unsend for everyone, as the web client offers: task 33 in normal chats; in encrypted dialogs an encrypted revoke (application data, the stanza marked `edit="7"`), for the account's own messages kept on this device. Checked live from the spare account: the other side's client marked it unsent. Encrypted groups: no, as for edit |
| Messenger | requests | yes: the pending and "other" folders; accepting is task 66, turning down is task 146 (`remove_type` 2) |
| Messenger | pinChats | no: facebook.com/messages has no pinned chats |
| Messenger | groupAdmin | not planned: Messenger is second tier (owner, 2026-12-21). Leaving a group (task 140) is written, never tried live |
| Messenger | people | yes: through facebook.com's own GraphQL. Finding is the search page's people tab (`SearchCometResultsInitialResultsQuery`); someone's card is their profile header (`ProfileCometHeaderQuery`), where the deferred action bar says what this account is to them; friend requests are the requests page and its "sent requests" dialog. The friend buttons (add, cancel, confirm, delete, unfriend: `FriendingComet*Mutation`, the web page's inputs) are sent once, on a tap only. Reading was checked live from the spare account; the buttons were checked offline only, since the only other spare account is already a friend and the main one is a real account. A person's chat is their existing dialog: Messenger makes one with the first message |
| Messenger | profilePhotos | yes: the current photo, large, from the profile header. Older photos: later, they are in the profile's photo albums (another set of queries) |
| Messenger | stories | not planned: Messenger is second tier (owner, 2026-12-21). Whether viewing one marks it seen was never checked, so they stay off |
| Messenger | posts | not planned: Messenger is second tier (owner, 2026-12-21) |
| Instagram | deleteChat | yes: "Delete chat" hides it for this account (`IGDInboxInfoDeleteThreadDialogOffMsysMutation`); a new message brings it back. For everyone: no, Instagram has no such thing |
| Instagram | archive | no: Instagram has no Archive |
| Instagram | mute | yes: `useIGDMuteThreadMutation`, muted for good or unmuted |
| Instagram | pinChats | yes: `useIGDPinThreadMutation` / `useIGDUnpinThreadMutation` |
| Instagram | markUnread | yes: `IGDThreadListActionsMarkUnreadOptionOffMsysMutation`; marking read also marks the newest message seen |
| Instagram | typing | later: the web client sends it over MQTT (`/ig_send_message`, `indicate_activity`), which this crate does not speak |
| Instagram | edit | yes: `IGDirectEditMessageMutation`, the account's own texts, within 15 minutes |
| Instagram | delete | yes: unsend for everyone (`IGDMessageUnsendDialogOffMsysMutation`); no deleting for this account alone |
| Instagram | requests | yes: the `PENDING` folder; accept (`useIGDirectAcceptMessageRequestMutation`) or delete (`IGDBulkDeleteMessageRequestsDialogOffMsysMutation`, the sender is not told) |
| Instagram | groupAdmin | yes: make a group of three or more, and leave it; Instagram deletes no group |
| Instagram | people | yes: search, the profile card, follow, unfollow or take a request back, and answer follow requests. A chat with someone is the dialog there is: Instagram makes one with the first message only. Blocking is not offered |
| Instagram | profilePhotos | yes: the current photo, large; Instagram keeps no older ones |
| Instagram | stories | yes, seen unseen: the tray and someone's stories, without the viewer's seen calls (`PolarisAPIReelSeenMutation`, `PolarisAPIForceStorySeenMutation`), and the CDN tells nobody. Replying and reacting: yes, a DM to the author (`IGDirectStoryShareReplyMutation`, words or an emoji). A reaction cannot be taken back, and Instagram's answer does not say which was given: it is remembered on the device for the story's day. Checked offline only so far: the spare b has no story |
| Instagram | posts | yes: a profile's posts, 12 at a time, an album as one message per photo or video |
| Instagram | matchContacts | no: Instagram's web client does not match contacts |

### Discord, live on 2026-12-23

One full run between the spare accounts, then only the failed scenarios again,
each after its fix. No security check.

- 77 passed in the full run; every one that failed passed when run again.
- Not tried that day: "A forum's topics are their own threads" (the next day,
  below).
- Discord never says that someone stopped typing: it goes ten seconds after the
  last word of it, as in its own client.
- Discord changes one's picture only from a session that is connected to its
  gateway; one that only calls the REST API is answered "Unknown Session".

The features added since were run live the same day, in small blocks with pauses:
search, formatting, mentions, silent messages, GIFs, notes on people, own
status, pictures, the list of the blocked, one file of several taken away, and
others. Each scenario passes; 13 of the first 39 did so only after a fix. No
captcha and no refused login. What the live runs found in the app, all mended:

- A group DM never showed that a message names the account: Discord counts
  every message of a DM as a mention.
- An app that ended without a goodbye left the account shown as online.
- A group's new picture, and a friend's, were not learned while running.
- A silent message was not marked as one when received.
- Right after a restart, what is known of a person (a note on them, say) was
  asked for before the connection stood, and was missing.
- Discord finds a new message late, by half a minute or more, and refuses
  searches that come too often.

Not tried that day, as the test accounts shared no server: a server's rules,
moderation, invites, nicknames, emoji and threads (all but the emoji: below). No scenario
covers bots' buttons and commands, message requests or server events.

Later that day the 41 scenarios that the new features made possible were
started in blocks. No security check. What failed was mended and run again,
and passed, except:

- the two about mentions in a group DM: the app never showed "@" for one
  (6d28f748), not run live since;
- "The blocked are listed and let go", kept for last, as it ends a friendship.

What stays on the mock only, and why: `other-networks-gaps.md`, "Discord: on
the mock only".

### Discord's servers, live on 2026-12-24

In one server that the run made through the app (`runForums`), with the spare
accounts A and B in it, and deleted at the end. No security check. All 16
scenarios passed: making the server, its channels and categories, an invite
made, joined by and ended, threads, posts and answers, the first unread
message, closing a channel to members, slow mode, notification levels, pins,
the log, search, an event, one's own name there, and an emoji reaction that is
not among the usual ones (in the DM).

- Discord names the first channels of a new server in the account's language
  ("загальний"), so no scenario may count on "general".
- It goes on naming a deleted message as a channel's last one. A channel whose
  unread message was deleted stayed unread for good; it is now read up to what
  Discord names. Seen live in a channel, not in a DM.
- It limits asking for a server's events (twice, 9 seconds each).
- An invite for one person is gone once used, so there is nothing to end.

Not tried: where someone else's invite leads (it needs one more invite), and
giving a server, a group DM or a category another name.

### Messenger, live on 2026-12-23

One full run, all in the encrypted chat of the spare accounts, then only the
failed scenarios again. No security check. 78 passed and 25 failed. Of those 25:

- 18 cannot be tried here: 11 need a test group (Messenger is second tier,
  without groups; 4 of them need pushes too), 5 need pushes, which a web session
  does not get for encrypted chats, one would log A in on a new device, and one
  blocks B, which Messenger's web page did not offer.
- The other 7 passed when run again: unsending, a big file each way, older
  pages, typing both ways, and a restart in the middle of an upload.
- A file on its way as the app closes is not kept by this network's client; the
  page keeps its name and shows it as not sent (`web/src/outgoingKept.ts`).
  That is the page's, so this run does not prove it.
- Found on the way: after an encrypted chat was deleted and written in again,
  Messenger lists neither the chat nor the person, and the app had no name for
  them. It now keeps the names it knew and asks for one it does not know.
- Nobody says that typing is over when the message comes (nor does Discord): the
  page ends it (`web/src/activity.ts`).

### Instagram, live on 2026-12-22

A few scenarios each once, between the spare accounts, with long pauses; no
security check came.

- Passed: receiving and sending a video, a voice message, a music file and a
  GIF, B's profile photos, messages that came during a restart,
  and a push to a new address.
- Instagram makes files of its own: photos and videos are encoded anew, a
  voice message is packed anew with the same sound, and a GIF (an MP4) is a
  video. Other files keep their bytes.
- Settled on 2026-12-23, each passed live: a chat read right after a restart
  is read on Instagram too, a photo opened after a restart is the same
  picture, and a message sent while the network was lost goes out once.
- Not checked: posts (B has none) and a bio with words in it (both accounts'
  are empty, and Instagram's cannot be set here).

The features added on 2026-12-23 were tried the same day, each once, and once
more where the cause had changed. The runs stopped for the day at the second
call Instagram refused; no security check came. What was left open passed on
2026-12-24. Item by item:
`other-networks-gaps.md`, "Instagram: what the live runs showed".
