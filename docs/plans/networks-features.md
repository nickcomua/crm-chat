# What each network can do

One row per network and capability: "yes", "no: reason" or "later: reason".
The capability names are the shell's vocabulary
(`crates/network/src/vocabulary.rs`). A "yes" marked *unverified* was built
from the network's web client and tested only against this repository's
stand-ins (no live run was allowed or possible); it needs one live check
before it is trusted.

Stories are always seen anonymously: where a network cannot show one without
telling the author, stories stay off.

| Network | Capability | Status |
|---|---|---|
| Discord | deleteChat | yes, checked live (DM closed and opened again): closes a DM or leaves a group DM, for this account only (Discord has no deleting for both) |
| Discord | archive | no: Discord has no archive |
| Discord | mute | yes, checked live (muted, unmuted, seen from a fresh login): the DM's notification override, as the web client sets it |
| Discord | pinChats | later: Discord's private-channel ordering is client-side only; would be this device's own |
| Discord | markUnread | yes, checked live: a manual ack just before the newest message, as the web client's "Mark Unread" |
| Discord | requests | later: incoming friend requests are listed by `people_asking`; message requests (spam inbox) are not modelled yet |
| Discord | groupAdmin | yes (was there): group DMs |
| Discord | people | yes: find among friends and known users, profile, add friend / accept / decline / cancel / remove, block / unblock, open a DM. Friend requests are sent only on a tap, as the web client sends them (`PUT /users/@me/relationships/{id}` with its "User Profile" context). Checked live: the profile popout. Not checked live: friend requests and blocking (the spare accounts are already friends; unfriending them to test was not worth the account-flag risk) |
| Discord | matchContacts | no: Discord's contact sync is phone-app only and a known account-flag trigger |
| Discord | profilePhotos | yes: the current avatar at 1024 px (Discord keeps no older ones) |
| Discord | stories | no: Discord has none |
| Discord | posts | no: Discord has none |
| Discord | typing, edit, delete, forward, polls | yes (were there) |
| Discord | presence | later: needs the gateway's presence events wired to the page |
| Signal | deleteChat | later: a linked device deletes through a sync message (DeleteForMe), not built yet |
| Signal | archive, mute, pinChats, markUnread | later: kept in Signal's storage service, which presage does not write yet |
| Signal | requests | later: message requests need the profile-sharing state presage does not expose |
| Signal | groupAdmin | later: group changes (create, leave) need presage's group-change sending |
| Signal | people | yes, partly: who someone is and finding them among the phone's contacts (by name or number), their chat. Finding a number not in the contacts (contact discovery) and blocking: later |
| Signal | matchContacts | later: Signal's contact discovery (CDSI) is not wired |
| Signal | profilePhotos | yes: the profile picture (one; Signal keeps no older ones) |
| Signal | stories | later: presage keeps received stories, but showing them needs care that no viewed receipt is ever sent |
| Signal | posts | no: Signal has none |
| Signal | typing, edit, delete | yes (were there) |
| Signal | presence | no: Signal shows none |
| Signal | forward, polls | later: the kit has no forward or polls yet |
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
| Google Messages | deleteChat | yes, *unverified*: moves the conversation to the phone's deleted folder |
| Google Messages | archive, mute | yes (were there) |
| Google Messages | pinChats, markUnread | later: their requests are not known here |
| Google Messages | requests | no: SMS has none (spam goes to the phone's spam folder) |
| Google Messages | groupAdmin | later: starting conversations is not built |
| Google Messages | people | yes, partly: who a conversation is with (name, number), block and unblock (actions 7/9, *unverified*). Finding numbers and starting a conversation: later |
| Google Messages | matchContacts | no: every number can be written to |
| Google Messages | profilePhotos | later: the phone sends contact pictures by a request not built yet |
| Google Messages | stories, posts, presence, polls | no: SMS/RCS through the phone have none |
| Google Messages | typing, delete | yes (were there) |
| Google Messages | edit | no: SMS and RCS through the phone cannot be edited |
| Google Messages | forward | later: the kit has no forward yet |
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

Kit networks (Google Messages, Google Chat, Slack, LinkedIn, X, Signal): the
account kit has no forward, polls or presence yet, so none of them can offer
those until the kit does.

## The mock, in the wide form

The people worker kept the mock as one wide row; same meaning of yes / no / later.

| Network | deleteChat | groupAdmin | requests | people | matchContacts | profilePhotos | stories | posts | archive | mute | pinChats | markUnread | typing | presence | edit | delete | forward | polls | profile | contacts | albums |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Mock | yes [M1] | yes [M2] | yes [M3] | yes [M4] | yes [M5] | yes (stories.rs) | yes (stories.rs) | yes (stories.rs) | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes |

## Mock (`crates/mock-network/src/people.rs`, `network.rs`)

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
- [M5] By the digits of the number.
