# Looking after groups, channels, topics and folders

What the owner picked from [telegram-gaps.md](telegram-gaps.md) on 2026-12-22:
items 13 and 16 to 25. Every part goes through a capability in
`crates/network`, "not supported" by default. Telegram and the mock have them;
the page asks what a chat offers and never which network it is on. The types
are plain words any network can fill (`crates/core/src/rooms.rs`).

| Capability | Trait | What it is for |
|---|---|---|
| `members` | `Members` | for those who look after it (the plain list on any network is `groupMembers`, the Members tab): who is in a group or channel, page by page: all, admins, restricted, banned; what they are, the words beside the name, online |
| `moderation` | `Moderation` | make an admin, restrict, ban, remove; what members may do and slow mode (`group_rules`); tags (`set_tag`); what admins did lately (`admin_log`) |
| `editChat` | `EditChat` | the name; `edit_rule` says which of name, description, public address and photo this account may change |
| `inviteLinks` | `InviteLinks` | make, change and end links; those who ask to come in |
| `clearHistory` | `ClearHistory` | empty a chat; `clear_rule` says for whom, and whether a range of days works |
| `editFolders` | `EditFolders` | what a folder holds, a new one, their order, deleting, a link to share (`shareFolders`); whole kinds of chat in one (`folderKinds`) |
| `related` | `Related` | groups shared with someone, channels like this one (a note about someone is `PersonNotes`, `personNotes`, on any network that keeps them) |
| `newChannel` | `Joining::makes_channels` | make a channel |
| `orderPins` | `PinChats::orders` | put pinned chats in another order |
| `manageTopics` | `Forums::manages` | rename, close, pin and mute topics, and their icons |

Told without being asked: `LiveEvent::Headcount` (how many are online),
`LiveEvent::Views` (how many saw a post); a row and a profile carry a `Badge`
(verified, premium, scam, fake); a message its `views` and `author`; a profile
the birthday and how many groups are shared.

TDLib answers `getUserFullInfo` with what it kept and asks Telegram behind it,
so a note read just after a start may be an old one, even one since deleted.
`LiveEvent::PersonNote` then says what it is, and the open panel follows, but
for what is being written there. Discord's own update can feed it too.

## In the page

`web/src/rooms.ts` (state and commands), `roomsView.ts` (the panel),
`roomsSchema.ts` (shapes). One panel shows one view at a time, with Back to
the one before. The ways there:

- a chat's profile: Manage members (Search members for others, Subscribers in a channel), Edit, What members may do, Invite links, Requests
  to join, Recent actions, Groups in common, Similar channels, Note (`aside.ts`), Clear
  history; each only where the chat offers it and the account may;
- the menu: New channel, Folders, Choose chats, Mark all as read;
- a pinned row is dragged to its place, or moved by "Move up" and "Move down"
  in its menu (for the keyboard and touch);
- a forum's list: New topic, and "Change topic" on each.

## What stays as it is

- Nothing here pays or asks to: a folder over Telegram's limit is refused by
  Telegram, and the panel says its reason.
- Removing someone (`Role::Left`) lets them come back; banning does not.
- Clearing a channel goes for everyone, as Telegram has no other way.
- Some days can be cleared in a private chat (for both, too) and in a small
  group (for oneself alone, `ClearRule::days_everyone`). Telegram refuses it in
  a supergroup.
- Telegram's client counts who is online only in a chat it has open. So while
  a group's profile is open and the app is in front, the page has it counted
  (`Profiles::count_online`): `openChat`, and `closeChat` when the profile
  closes, the account goes, or the app goes to the back. Neither marks anything
  read or shows the account online (`viewMessages` and the option `online` do),
  so ghost mode stays whole. The client counts the openings: a chat open for
  another reason stays open.

## Not tried live, on purpose

A public address (item 19) and a birthday (item 25) are seen by strangers: an
address of a test group could be found by anyone, and a birthday shows on the
account's own profile. Both stay checked on the mock only.

## Checked

State on 2026-12-23. "Live": its scenario passed on Telegram between the test
accounts A and B, at c8c85b3d (`rooms.feature` 11 of 11, `rights.feature` 3 of
4) or at 1a60d25b (slow mode, the note). That is the network half, which goes
through the capability; the page was checked on the mock only, where all of
these scenarios pass at 742b6b7d. "Mock only": not tried on Telegram.

| Item | What | Scenario | State |
|---|---|---|---|
| 13 | members in a profile | A group says who is in it | live |
| 16 | views on channel posts | A post in a channel of one's own says how many saw it | live |
| 16 | a post's author | none | mock only, not live |
| 17 | make and delete a folder | A folder is made and deleted | live |
| 17 | order of folders, a link to share one | none | mock only, not live |
| 18 | badges, how many are online | A verified person has a badge after the name; A group says how many of its members are online | mock only, not live |
| 19 | make a channel, change a name | A group gets another name; the channel of item 16's scenario | live |
| 19 | change a description or public address | none | mock only, not live |
| 20 | make an admin, tag, remove, recent actions | B becomes an admin, a member again, and is removed | live |
| 20 | restrict, ban, what members may do, slow mode | none here (`rights.feature` has the writing side of the last two) | what members may do: live (`rights.feature`); slow mode live, at 1a60d25b; restrict and ban mock only |
| 21 | invite links, requests to join | An admin lets in who came by an invite link | live |
| 22 | clear history | A group's history is cleared for everyone | live |
| 22 | a range of days | none | mock only, not live |
| 23 | choose many chats, mark all read, order pinned | Several chats are muted at once; All chats are marked read; Pinned chats are put in another order | order of pinned chats: live; the rest mock only |
| 24 | make, rename, pin and close a topic | A forum's topic is made, renamed, pinned and closed | live |
| 24 | mute a topic, its icon | none | mock only, not live |
| 25 | groups in common, a note | A person's profile names the groups A shares with them; A note on B stays with B (`found.feature`) | groups in common: live; the note: live, after a restart too (742b6b7d); that an old one is corrected while the panel is open: unit and page tests only |
| 25 | birthday, similar channels | none | mock only, not live |
