# Several accounts of one's own

The owner's request of 2026-12-30, after connecting four Telegram accounts of
theirs to one contact: it was not clear which was which, they want a card of
their own with every number to copy, and the app should know when their own
accounts write to each other or are in the same group.

## What the owner chose

- **The same group or channel in several own accounts is one row**: one
  unread number, one notification. Inside, a small photo by the message field
  shows the account one writes as; a tap changes it, and it is kept per chat.
- **Reading it reads it in all of those accounts**, also at the network.
- **Two own accounts writing to each other are one chat**, "@work ↔ @private",
  with a choice of the side one writes from. One's own messages never count as
  unread and never notify.
- **"Me" on top of Contacts**: name, photo, every number and username with a
  copy button, filled by itself from the accounts logged in here. "Copy or
  share" as text with a choice of what goes in it, and "Send as contact card"
  into a chat or as a contact file. No QR code and no lines added by hand.

## Rules that follow from it

- **Never two accounts that look the same.** Where a person has several
  accounts on one network, each is named by what tells it apart: @username,
  else number, else the network's own name. So in the profile's row of
  accounts, on the contact page, in the photo choice, in pickers and in chat
  rows. With one account on a network its name alone stays.
- A connected own account is not a contact: accounts logged in here belong to
  "Me". A contact that holds them (made by hand) is shown as "Me": its own
  name, photo and note are carried over, nothing is lost, and other people's
  accounts in it stay a contact.
- The same chat is told by the network's own id of it, never by its title:
  same network, same id that is the same for every member. Where a network has
  no such id the rows stay apart, and say which account they are of.
- Ids of messages may differ between accounts (Telegram's small groups):
  changing the account keeps the place by time and author, not by id.
- What an account may do (write, delete, pin) goes by the account chosen.
  One that may not write is not chosen by itself; the account first chosen is
  the one written with last, else the first that may write.
- Mute, pin, archive and "Mark as read/unread" on the one row go to all its
  accounts. Leaving asks: this account, or all.
- A message is shown once. One sent by any own account is on the own side,
  with the account's name where it is not the chosen one; a mention of or
  reply to any of them counts as one of me.
- Reading in all accounts keeps ghost mode's rules for each account and chat:
  what must not be told is not told.
- One notification, also from pushes with the app closed, and also when the
  accounts' pushes come minutes apart. Its reply goes from the account chosen
  for that chat.
- An account that is logged out or offline does not hide the row while
  another has it. Taking an account away takes only its part.
- Drafts and scheduled messages are the account's own; none is lost or sent
  from another account by changing it.
- Folders: the row is in every folder where one of its accounts has it.
- A direct chat with somebody else from two own accounts stays two chats:
  these are two conversations. Each says which own account it is of.
- Nothing is told to a network about which accounts belong together. A log
  line has no name, number or username.

## The parts

1. Labels, and "Me" ([C]).
2. One row for the same group and for two own accounts; reading, mute,
   notifications and pushes; the account by the message field ([N]).
Each with scenarios on the mock: web, the phone's width, desktop.

## What is the same chat, per network

Read from the code and the libraries on 2026-12-30; nothing was run live.
Every page chat id is `<account>:<the network's own id>`, so the second half
is what is compared. "Pair" is the direct chat of two accounts, told by both
users' ids, whichever side it is seen from.

| Network | Group or channel | Pair | Message ids | A push carries |
|---|---|---|---|---|
| Telegram | TDLib's chat id, the same for every member: `-100…` for supergroups and channels, `-<id>` for small groups | the chat id is the other's user id | the same in supergroups and channels; **each account's own** in small groups and private chats | the chat and the message; TDLib makes the group, with the page's chat id |
| WhatsApp | `…@g.us`, `…@newsletter` | the other's number JID, once WhatsApp told the number of their LID | the same (the sender makes them) | nothing: it wakes, or the app stays connected |
| Signal | the hash of the group's key | the other's ACI | the same (time and author) | nothing: it wakes |
| Discord | the channel's id; a server by its own | the channel's id, the same on both sides | the same | none; the app hears it while it runs |
| Messenger | the thread key (`m:`), or the encrypted group's id (`eg:`) | the other's id; the plain and the encrypted chat are two | the same for `mid.…`; not relied on | nothing: it wakes |
| Instagram | the long `thread_id`; not confirmed to be one for all members | the other's id | not confirmed | the `thread_id`, the message and its sender |
| Google Chat | the space's id | the space's id, the same on both sides | the same | nothing: it wakes |
| Slack | team and channel id | team and both users | the same (`ts`) | nothing |
| LinkedIn | the last part of the conversation's name; not confirmed to be one for all members | the other's id | not confirmed | nothing |
| X | the conversation's id | the id names both users | the same | nothing |
| TikTok | the conversation's id | the id names both users | the same | nothing |
| Google Messages | **none**: ids are the phone's own | none | the phone's own | nothing: it wakes |

- Two rows become one only where their ids are equal, and these ids are never
  given out twice. So where "not confirmed" turns out wrong the rows only stay
  apart, with their account's name: two different chats are never joined.
- Telegram's secret chats are kept by one device and are never joined.

## How it is built

- **The rule is in the core** (`crates/core/src/one.rs`). Each network says of
  a chat, in its row (`ChatPreview::one`) and its notification
  (`NoticeGroup::one`), the name that is the same for every member. Equal
  names are one chat. The page, the pushes, share targets and widgets compare
  that name and know nothing of networks.
- **The page keeps every account's chat as it was.** One row stands for them,
  and opens the chat of the account chosen. So what may be written, drafts,
  scheduled messages, files and ids stay the account's own without a rule of
  their own, and a message is shown once: as the chosen account has it.
- **The merge is an index** of name to chats, made anew when an account, a
  chat or a name changes, not for each message.

## Decided while building

- **The number** on the row is that of the account with the newest message;
  of several as new, the smallest: what one of them read is read. An account
  that is offline lags behind and says nothing about newer messages.
- **Muted** is the row when all its accounts are; it is in the **Archive**
  when all are. One that is not keeps it in the list and notifying.
- An account whose copy of the chat is newer than what is on the screen is
  not read by it: the person has not seen that message.
- Two own accounts' chat is known by the other side's user id, so it stays
  quiet also where only one of the two still has it.
- Two own accounts' chat keeps its **two sides**: what the chosen account wrote
  is on its own side, the other's on the other, as in any chat between two. In
  a group what any own account wrote is on the own side.
- "Only in this chat" of **ghost mode** goes to the chats of all the row's
  accounts; Settings' and the person's switch are asked for each as before.
- The **order of pinned chats** stays each account's; the row stands where the
  account that has it highest puts it.
- A **kept place** is found by the message's id where every member has the
  same, else by its time and words.

### Pushes with no page

- The page hands the app a table (`own_chats`, `crates/share/src/own_chats.rs`):
  who each account is, and the chats several have, the chosen account first.
  With the page closed the last one holds. A group two accounts joined since is
  one all the same, by the name the core gives it.
- The app keeps, for each such chat, which messages were shown: their time and
  a hash of their words, no words and no names. A second account's push,
  minutes later, brings no notification and no sound; one with a newer message
  adds it to the same notification.
- It comes down when an account that has the newest message shown says that it
  is read. One that lags behind takes nothing down.
- "Mark read" reads it in each account, by ghost mode's rules for each. One
  that is logged out or offline does not stop the others.
- "Reply" goes from the account the chat is written as; then all have read it.
- **The site** has a push worker for each Telegram account, and none sees the
  others' notifications. So the first to hear of a message shows it, by the
  message's number, which only supergroups and channels share: a small group
  notifies for each account there. A chat read as one account on another
  device leaves the other worker's notification up until the page opens.

### With the rule of which chats are shown

`quiet-chats.md` decides per account's chat whether it is in the list, counts
and notifies; this plan which chats are one. They come in one order, in the
page and in the pushes: **first what of each account's chat is shown and
counts, then the joining**.

- The page: `rowOf` joins faces that `countedFace` (shownChat.ts) went over.
  A row is shown if any of its accounts shows it; its number is the one left
  after both.
- Pushes with no page: `hold`, `count` and `sift` (`crates/share/src/shown.rs`,
  `desktop/src/notifier.rs`) take out what does not notify, then
  `own_chats::gather` makes one notification of what is left.
- Two own accounts are no strangers to each other: their chat is never "Not
  answered yet", and its history is not looked at for it.
- A stranger who wrote to two own accounts is two chats, so waits twice, each
  row with the account they wrote to ("To @work").

### Forums

- A **topic** read as one account is read as the others up to the same
  message, by ghost mode's rules for each: the networks with topics number
  their messages alike for every member.
