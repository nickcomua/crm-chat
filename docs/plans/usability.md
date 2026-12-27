# Usability

What the owner asked for on 2026-12-27: a press on anybody's picture or name
opens their profile, stories out of the way of the chat list, and the other
faults of daily use found and mended.

## 1. A name or a picture opens the profile

One part draws them all: `whoButton` in `web/src/whoButton.ts`. It is a button,
so the keyboard reaches it; it is called "Profile of …", has a hand cursor and
sends `OpenedWho` with what the place knows: an id, a name, maybe a chat.
`whoIn` does the same for the names inside one of the app's own lines
("B added C"). `web/src/who.ts` answers:

- **They have a chat here**: that chat's profile, as from its header.
- **They have none**: a page of their own, asked of the network by the id the
  place had. The command is `person_named`, `People::person` in the network
  trait, so it is the same on every network. It shows their picture, bio,
  username, numbers and link, what they are to the account with the buttons
  for it, their posts where the network has posts, and "Message".
- **The network does not say who it is** (a sender hidden in forwards, a
  deleted account): a notice says so. X, LinkedIn and TikTok know only the
  people they have already shown the account; for others the page says what the
  network answered.

A profile opened over something puts that away and has Back, besides the
cross. Back brings the dialog or the profile back with what it had loaded,
scrolled to where it was, and with the focus on the name pressed
(`LeftPlace` in `whoSchema.ts`, `whoPlace.ts`). The cross closes all of it. A
story comes back paused.

Ids that were missing were added in the crates: the author of a quoted message
(`Reply::sender_id`) for every network.

| Place | Before | Now |
|---|---|---|
| Header of the open chat | the profile | the same |
| Name over a message in a group | nothing | their profile |
| "Forwarded from" a person | a notice, or their chat | their profile |
| "Forwarded from" where the original can be shown | the original message | the same; whose it was is in the message's menu |
| "Forwarded from" a hidden account | says it is hidden | the same |
| Author in a reply's quote | the quoted message | the same (*); the author is in the message's menu |
| Mention of someone by name | nothing | their profile |
| `@username` in a text | opened their chat, or a browser | their profile (one's own: a page about oneself); a group's or channel's opens as before |
| Who reacted | nothing | their profile |
| Who read or played a message | their chat, for a few | their profile |
| Who voted, "Added by" on a poll's option | nothing | their profile |
| Who ticked a task of a checklist | nothing | their profile |
| Lines of what happened ("B added C") | pressed as a whole, only for a pinned message | each name its profile; "pinned a message" still leads to the message |
| A shared contact's card | nothing on the name | their profile, where the card says who they are |
| Members of a group in its profile | their chat | their profile, which has "Message" |
| Members, admins and join requests in a group's settings, and its log | nothing | their profile |
| People found, friends, requests to be friends | nothing | their profile |
| Contacts of the device; suggestions to join | nothing | the profile on the first network they are on; one found on no network has no profile, and is plain |
| Message requests | nothing | the profile, before answering |
| Blocked people; people named in a privacy setting | nothing | their profile |
| Author of a story; who saw one's own story | nothing | their profile |
| Who shares a live location | nothing | the chat's profile |
| "From" and "Forwarded from" in a message's details | nothing | their profile |
| Photo viewer, notifications' settings | show no one to press | – |

Where the row itself does something else (*):

| Place | A press does | The profile is |
|---|---|---|
| Rows of the chat list and of the archive | opens the chat | in the row's menu, "View profile" |
| Messages found, starred, pinned, mentions, deleted | goes to the message | on the name over it there |
| A reply's quote | goes to the message quoted | in the message's menu, "Profile of …" |
| Choosing people or chats: forwarding, a new group, naming someone, search by sender, offered mentions | picks them | not offered: a press there must do one thing |
| Groups in common, similar channels, a community's groups | opens that chat | on its header |
| "Also on …" and a contact's networks | opens the chat on the network named | on its header |
| A post's signature | – | the network sends a name and no id |
| "B is typing", the player's bar, notifications | belong to the chat | on the chat's header |

## 2. Stories out of the way

"I don't like stories as this crap on top of the app; I want to see stories
just in profile of a user and around their avatar if there are any in the chat
list."

- **Settings → General → "Stories above the chat list"** is off for everyone
  until switched on, also for those who had the bar before (`storyBar`). It is
  there once an account's network has stories, and holds for all of them.
- **A ring** is round the picture of whoever has stories, in the chat list, in
  the archive and in the open chat's header: coloured until this device showed
  the newest, then grey. The Terminal style has no picture in the header, and
  so no ring there. A joined person's row has it for any of their chats.
- **A press on a ringed picture** opens that person's stories and nothing
  else; the rest of the row opens the chat, and the name in the header the
  profile. The ring is a button of its own: Tab reaches it after its row,
  Enter and Space press it, Up and Down go on to the next chat. While chats
  are being chosen a press on the picture chooses, as on the rest of the row.
- **A profile lists the stories** of whoever it is of, also of someone the
  account has no chat with. They open at the one pressed.
- **One's own** are in the main menu as "Your stories" while there are any,
  above "Add a story", which was there already.
- **What is asked of the networks**: who has stories, once for each account as
  the app starts, as before; the rings need that. The pictures of everyone
  with stories are asked for only with the bar on. Someone's stories are asked
  for when their profile or their stories are opened. Nobody is told
  either way.

Not there: a ring shows what was known when the app started, or since their
profile was opened. A story put up later shows after the next start, as it did
in the bar. A press on a ring whose stories have ended says so, and the ring
goes.
