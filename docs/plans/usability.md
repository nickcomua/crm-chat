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
  the archive and in the open chat's header: coloured until the newest was seen
  here or, where the network says so, on another device; then grey. The Terminal style has no picture in the header, and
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
  the app starts, and again a second after the network tells of a change; the
  rings need that. The pictures of everyone
  with stories are asked for only with the bar on. Someone's stories are asked
  for when their profile or their stories are opened. Nobody is told
  either way.

**Rings follow the stories** while the app runs (`LiveEvent::Stories`, network
word `storyNews`): a new one puts a ring up or colours it again, one taken
down or run out takes it away. What each network tells:

| Network | New, taken down | Run out | Seen on another device |
|---|---|---|---|
| Telegram | told | told | told |
| WhatsApp | told | by this device's clock | not told |
| Signal | new ones told; one its author took down stays until it runs out | by this device's clock | not told |
| Instagram | not told: known at the next start, or when a profile or story is opened | by this device's clock | as it was at the last answer |

Instagram is not asked again and again for it: that is more traffic than its
page makes, so it is left as it is. A press on a ring whose stories have ended
says so, and the ring goes.

## 3. Faults found on a walk through the app

Walked on the mock as a user would, 2026-12-27: Telegram at both widths most
of all; WhatsApp, Instagram and Google Messages on a phone's width; Discord by
its scenarios only. First by how often one meets it and how bad it is.

### Mended

| Steps | What happened | Now |
|---|---|---|
| Anything fails, then go on | a red line lay over the open chat's name, for ever and in every chat | under the header, over dialogs, with a cross; gone after ten seconds. On a login page it stays |
| Search, open a message found, look at the next one | the search was gone, and had to be typed again | the results stay until Escape, Back or the cross |
| Archive a chat (by its menu, a swipe or several at once) | it vanished without a word | "Chat archived", with Undo for six seconds, which gives its pin back too |
| Pin, archive or mute, and the network says no | an error, yet the row stayed as if done | the row goes back to what it was |
| A message waits for the network, or was refused; look at the list | a tick, as if it had been sent | a ring while it waits, a red "!" where one was refused |
| Lose the network with a chat open on a phone | nothing said so | the header says "Waiting for network…" where "online" was |
| Look at what a search found | the words were not marked, and often stood past the line's end | marked, and brought into the line |
| Remove a member, end an invite link, delete a folder or a quick reply | done at the first press | asks in the button's place; Cancel stands where the button stood, so a double press does nothing |
| Delete or Leave, in most dialogs and menus | blue or black like Cancel: a second colour lost to the first in the stylesheet | red everywhere |
| Leave a group or delete a chat | only in the open chat's own menu | in its row's menu and its profile too, and it asks |
| Remove a member with the group's profile open | the profile went on listing and counting them | asked for again |
| Forward something, cancel | an empty "Saved Messages" stayed in the list | shown once there is something in it |
| Open a row's menu | names of its entries did not stand in line | they do |
| "B pinned a message" | read "Bpinned a message" | has its space |
| Open a forum: mute it, search it | only "New topic" in the header of its topics | search and the row's own menu too; a message found opens among all of the forum's |
| Look at a chat with no message yet | its row said "group", as if somebody had written it | "No messages yet", and only where nothing hints at one; "New messages" where some are unread and the network has not told their words |
| Scroll up in a wide window | the buttons that lead down stood at the window's far edge | beside the messages |
| Somebody puts up a story, or it ends | the ring was that of the app's start | follows (section 2) |
| Anything fails while a phone shows the chat list | the red line lay over the folders | at the bottom of the list |
| Write the first message of an empty chat | now and then it was drawn 32 pixels too low for a moment: the list guessed a row's height before it had measured it | in its place from the start (mended on t3/ui-renovation, a873ab4b; the same lines here) |
| Mute, snooze or read from the open chat's menu | the menu stayed open in some of them | it closes |
| Open a message found, in a chat not opened since the start, on Instagram and others that cannot load around a message | "Loading messages…" for ever | opens there |
| Ukrainian: a person the network does not name | "хто такий", said of a man | worded for anybody |

While results are shown, Up in an empty message field does not edit the last
message: there it goes through the results.

### Looked at and found right

An empty or wrong number, code or password at login says so and keeps what
was typed; every login leads back to the networks' list. A draft outlives a
cancelled photo, another chat and the list. Without a network the list says
"Waiting for network…", and what is sent waits and goes once.

### Chosen by the owner

Asked on 2026-12-28, and yes to all four:

- **"Mute" is one entry** in a chat's menus; "Notifications…" is gone. Where
  the network only turns notifications off and on (Messenger, Slack and
  others), it does that at once. Else it opens "For an hour" and "Until…"
  (Telegram, WhatsApp, Discord, Signal: `muteFor`), "Until unmuted",
  "Unmute" on a muted chat, and "Sounds" (Discord: `noticeLevels`).
  WhatsApp's channels can only be muted for good, and their rows say so
  (`muteForGood`), so Mute acts at once there. No other chat of these four
  networks has such a limit in their clients here.
  "Sounds" is which messages the chat tells of; no network's client here has
  a sound per chat. Times that are gone from the list (15 minutes, 3, 8 and 24
  hours) are picked with "Until…". A topic's own menu and the bar over
  several chosen chats keep their plain Mute.
- **"Ghost mode" is one entry**: "As in Settings", "On with B", "Off with B",
  "Only in this chat"; a group has the first and the last. The profile has the
  same choice. What was chosen before holds: a chat that had its own switch on
  says "Only in this chat", a person set to Always "On with B", to Never "Off
  with B". "Only in this chat" ends "On with B" in their other chats, and
  leaves "Off with B" there.
- **"Also delete for B"** (in a group "Delete for everyone") is as it was left
  when a message was last deleted, also after a restart. A message that can go
  only one way changes nothing in it, and a whole chat asks with the box empty
  each time.
- **Contacts lists whom the networks know**: everyone with a private chat, on
  every network, and the networks' own contact lists where they have one
  (Telegram, WhatsApp, Signal), asked once for each account as the panel
  opens. Listing them looks up no number. Google Messages' list is the phone's, which
  has a switch in Settings → Contacts, so it shows only with that on. A press
  opens the chat, and the search looks through everyone. Whom Telegram or
  Discord calls a bot is left out (a row's `bot`); the other networks'
  clients here do not say it.

## Pictures stay (2026-12-29)

A picture could end as the web view's broken icon, or as an empty box, until
the app was started again. `web/src/pictures.ts` mends that for every picture:

- **A request that failed was final.** Now it is made again after 2, 8 and 30
  seconds (after 2 and 8 where the network refused or has no such file), at
  once when the network or the app comes back, once more when the account
  connects, and when the picture comes back on the screen after a rest. A
  request without an answer for two minutes counts as failed.
- **Nothing listened to a picture that could not be drawn**: its file gone,
  its bytes damaged, memory short. One listener on the document hears every
  `<img>`, hides the icon and has the file fetched anew, in the apps from the
  copy on the disk (`tdfile:`) rather than the page's memory.
- **A photo just sent was shown from the picked file for good**, also in the
  network's message. The page now shows a copy of its own in memory, about 2048
  pixels at most, and falls back to the network's file.
- **The networks' clients.** Messenger asks for the message again when a file's
  address has expired. Instagram reads back up to 200 messages for it, not 40,
  one reading for all files, and rests 10 minutes after one in vain. WhatsApp
  gives a downloaded file without a connection. Telegram downloads a file again
  whose copy went from the disk.
- **A story's time ran while its photo was still coming**, and the viewer went
  on without showing it. Its time waits for the photo now.

Only a photo that is still not here says "Tap to load again"; its blurred
preview stays under it. HEIC and AVIF where the web view knows neither say that
they cannot be shown here, and a tap saves them. The Android app's log has a
line for each failure: its kind and the network, nothing else.

The app keeps the last 50 failures itself (`web/src/pictureLog.ts`), since that
log is gone within minutes: when, the network, the kind of failure, how often,
and whether the picture came again, was given up, or the app closed first. A
photo of one's own is told apart: its preview, or its sending. They stay over a
restart, on this device, and "Pictures that failed" in Settings, Data and
downloads, copies them; it shows only when there are any.

Scenarios: `scenarios/ui-only/photos-stay.feature`, with the mock's
`file_fault`.
