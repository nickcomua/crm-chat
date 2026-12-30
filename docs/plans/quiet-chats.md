# Chats nobody wrote in, and people never answered

Networks fill the chat list by themselves: "You are now friends", "Ann joined
Telegram", a row for everybody who sent a post around. Three switches keep
that out of the way (Settings, Chats), the second for each network by itself:

| Switch | At first | What it does |
| --- | --- | --- |
| Hide chats nobody wrote in | on | A private chat that holds nothing but the network's own lines is not in the list, in no number and never notifies. The first real message of either side brings it back. Search and Contacts find it meanwhile. |
| Put people I never answered aside | on for Messenger and Instagram | A private chat this account never answered waits under "Not answered yet · 9" over the chats of its network: no number, no notification. There each can be opened and answered, deleted, or shown among the chats for good. |
| Shared posts and stories don't notify | off | In a private chat that is in the list, a post, story, link or forwarded message without a word of the sender's own makes no number and no notification. |

Nothing of it is told to the network: no chat is read, deleted or blocked.

## The rule

One rule, in two places tested on the same cases (`web/src/shownCases.json`):
`crates/core/src/shown.rs` for pushes, `web/src/shownChat.ts` for the page.

- It goes by what the network's data says a message is, never by its text,
  which comes in the account's language.
- What is not known is shown. "Never answered" has to be proven:
  `Network::talk` reads a chat back to its first message, three pages at the
  most, and says `answered`, `unanswered`, `service` or `unknown`.
- An answer is a message, a reaction or a call taken by this account.
- Somebody in the phone's or the app's contacts is no stranger. A friend on
  the network is one, until answered.
- Pinned chats, chats with a draft and chats marked unread by hand stay.
- What was found out is kept on the device (`.shown.json`, `crates/share`),
  so a push that comes with the app closed goes by it too.
- The page asks about one chat at a time, 3 seconds apart, the newest first
  and 60 in one run.

## What each network can tell

"Lines" are messages the network writes by itself; "shared" is a message
without a word of the sender's own.

| Network | Answered? | Lines | Shared |
| --- | --- | --- | --- |
| Telegram | yes | "joined Telegram". Birthday and other suggestions are no messages there. Other service messages (a gift, a timer) are somebody's doing and count. | stories, forwarded messages, bare links |
| Messenger | yes; an encrypted chat only once its backup is restored and read to the start | everything with the admin flag and nothing attached: now friends, a wave, "say hi", "is on Messenger", games, polls. They cannot be told from each other, and need not be. | cards with an address (posts, reels, stories, links), forwarded messages, bare links |
| Instagram | yes | what comes as an admin message | cards (posts, reels, stories, mentions and reactions in one), forwarded messages, bare links |
| Discord | yes | every system message but a call | forwarded messages, bare links |
| LinkedIn | yes | the client keeps none of them: a chat with one is empty here, and counts as one with only a line | bare links and link cards |
| Google Messages | yes, from the phone's own history | the phone's own lines (sent as SMS or RCS from now on) | bare links |
| WhatsApp | no: a linked device has only part of the history | none reach the chat list | forwarded messages, bare links |
| Signal | no: the same | known, but the chat stays | forwarded messages, bare links |
| TikTok | no | none can be told | posts, profiles, stories and other cards, by their type |
| Slack, Google Chat, X | no | none can be told | bare links |

Where the answer is "no", no chat goes aside or is hidden; the third switch
works all the same.

## What cannot be told

- **A birthday, a memory, a page's or Marketplace's automatic message on
  Messenger** is a line only if it has the admin flag. One that comes as an
  ordinary message of a page counts as written by the page: aside if never
  answered, a normal message otherwise. The same goes for a line with a button
  attached, since a call looks like that too.
- **Shared posts in encrypted Messenger chats** come as a kind the client does
  not know, and count as normal messages.
- **A card without an address** may be anything, and counts as normal.
- **History deleted on another device** can make a chat look unanswered. It is
  then on the quiet row, not gone.
- Which columns of Messenger's data hold the flag of a row's last line, and
  the character of its Like button, were not checked against a live account.
