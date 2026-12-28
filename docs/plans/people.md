# People, stories, contacts, and the same features everywhere

The owner's request of 2026-12-21, and the choices made with them. The
contract is in the code (`crates/core/src/people.rs`,
`crates/network/src/people.rs`, `crates/network/src/capabilities.rs`); this
page says what is to come of it, and who does what.

## What the owner chose

- **Deleting a chat** is for this account only; a tick box, off at first,
  deletes it for the other side too where the network can
  (`ChatPreview::can_delete_for_all`).
- **Search**: typing shows this device's chats and contacts. "Search on
  networks" then asks the networks, all or one. Nothing typed goes to a
  network before that tap.
- **Requests, follows, new chats, searches** are each one tap of the
  person's, never done in the background. The app sets no limit of its own;
  it honours a network's own wait and stops at a security check (`pace`).
- **Stories** are always seen unseen: neither a call nor loading the media
  tells the author. A reply or reaction does, and only the person sends one.
- **A story of one's own** says who will see it before it goes. Where the
  network does not tell what the account has chosen, nothing is chosen.
- **Own photos**: the person sets, changes, adds and deletes the photos of
  their own profile, and of a group or channel where they may, from the
  app. Adding a photo makes it the current one; deleting the current one
  makes the one before it current where the network keeps more than one.
  Each is one tap of the person's, with the photo they picked.
- **Posts** are shown on a person's profile, and can be sent into a chat (as
  their link). No home feed, no likes, no comments.
- **Contacts** come from Android's address book (with its permission) and
  from `.vcf` files. A network is asked which of them it has only where the
  person switched that on for it; every switch is off at first.
- **One person on several networks**: the app suggests who is the same
  (number, address, then name and username), the person joins them, and can
  undo it. Their profile lists the other accounts. A setting, off at first,
  shows one row per joined person in the chat list, with a switch between
  the networks inside the chat.

## The contract

| Capability | Trait | What it is for |
|---|---|---|
| `deleteChat` | `DeleteChats` | delete a chat, for both where it can |
| `groupAdmin` | `GroupAdmin` | make a group with chosen people, leave it |
| `requests` | `Requests` | strangers' chats; `answer_request` accepts or turns down |
| `people` | `People` | find, befriend or follow, those who ask, a chat with anyone |
| `blocking` | `People::blocks` | block and unblock; not Instagram, Messenger, TikTok |
| `matchContacts` | `MatchContacts` | which contacts are on the network |
| `phoneBook` | `PhoneBook` | the contacts of the phone the account is on (Google Messages); `LiveEvent::Contacts` when they change |
| `topPeople` | `TopPeople` | whom the account writes to most, as the network counts it: first in New group |
| `profilePhotos` | `ProfilePhotos` | photos, large |
| `ownPhotos` | `OwnPhotos` | set, add, change and delete the account's own photos and a group's or channel's |
| `ownBio` | `OwnBio` | see and change the account's own bio; the network's length limit comes with it |
| `groupMembers` | `GroupMembers` | who is in a group, a page at a time, with its owner and admins where the network says |
| `stories` | `Stories` | stories, replies, reactions; `story_authors` says how new the newest is, which one was seen on another device (`seen`) and when the last runs out (`until`), 0 where the network does not say or tells itself |
| `storyNews` | `Stories::tells_of_stories` | the network tells as stories come and go (`LiveEvent::Stories`), so rings follow at once |
| `postStories` | `OwnStories` | a story of one's own: who may see it, putting it up, who saw it, taking it down |
| `undoStoryReaction` | `Stories::undoes_reactions` | taking a reaction to a story back (Telegram, WhatsApp) |
| `posts` | `Posts` | posts on a profile |

`Person::actions` says what can be done about someone now, so the page has no
rule about any network. Stories, posts and photos carry a `Message`, so the
viewer, downloads and sharing are the ones messages have.

The page's own photos (`web/src/ownPhotos.ts`): Settings → Accounts →
"Photos" on an account's row, and a group's or channel's profile → "Change
photo". The dialog lists the photos, newest (current) first: Add photo,
Set photo (an older one of the account's own; not a group's), Delete. A
picked picture goes as a square JPEG, 640 pixels a side, made in the page,
so WhatsApp gets the JPEG it needs. What the network refuses shows in the
dialog.

A bio (`web/src/profileBio.ts`) shows once in a profile: the chat's own
(`ChatProfile`), else the person's (`Person`), as "Bio", or "Description" for
a group or channel. Its lines, emoji and links are kept, and a long one shows
its first lines until "Show more". A profile opened again shows what was last
heard at once and asks the client, which keeps a network's answer for a while
where the network is not cheap to ask. The account's own
(`web/src/ownBio.ts`): Settings → Accounts → "Bio" on an account's row. A copy
kept on this device shows at once (`own_bio`, `stored`), and the network's
own takes its place when it comes (`own_bio_now`). Only saving waits for the
network. It
counts what the network takes; one that is too long cannot be saved, and when
the network refuses, the panel says why and keeps what was written.

Also wanted on every network that has them: `archive`, `mute`, `pinChats`,
`markUnread`, `typing`, `presence`, `edit`, `delete`, `forward`, `polls`,
`profile`, `contacts`, `albums`.

A network on the account kit (Signal, Google Messages, Google Chat, Slack,
LinkedIn, X) fills in the methods of `Client` and sets its `Features`; the
kit does the rest. The others implement the traits.

## Rules for a network's part

1. Do what the network's own client does at that tap: the same requests, no
   more. What it cannot do stays off (`None`), and the table in
   `docs/plans/networks-features.md` says so with the reason. No made-up
   data, and no working around a security check.
2. Facts come from the network's own client and public documents, noted in
   the code or the plan. No code is copied from AGPL or unlicensed projects.
3. Tests on this machine against the crate's own pretend server or recorded
   shapes, with made-up people. What a shared scenario covers gets no test of
   its own beyond the wire.
4. Live runs only between the owner's spare accounts, small and slow, one at
   a time under the network's lock, and never TikTok, Google, Slack, LinkedIn
   or X. Stop at the first security check. Undo what the run made.
5. Stories and photos load by files (`Hub::file`, the network's own file
   table), never by an address the page opens itself.

## The shared scenarios

`scenarios/people.feature`, `scenarios/stories.feature`,
`scenarios/own-stories.feature`,
`scenarios/profile-photos.feature`, `scenarios/bio.feature`,
`scenarios/delete-chat.feature`, and more in `requests.feature` and
`groups.feature`, run against every network that has the capability, on the
mock through the real page, and live between spare accounts.
