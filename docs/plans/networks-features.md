# What each network can do

One row per network, one column per capability of `docs/plans/people.md`
(the names of `crates/network/src/vocabulary.rs`). A cell is "yes",
"no: <reason>" (the network itself has no such thing, or has it only where
this app must not go) or "later: <reason>" (the network has it; this app
does not do it yet). Each network's worker keeps its own row; the notes
under the table say more where a cell cannot.

| Network | deleteChat | groupAdmin | requests | people | matchContacts | profilePhotos | ownPhotos | stories | posts | archive | mute | pinChats | markUnread | typing | presence | edit | delete | forward | polls | profile | contacts | albums |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Telegram | yes | yes | no: Telegram has no message requests | yes [T1] | yes [T2] | yes | yes [T5] | yes [T3] | yes [T4] | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes |
| WhatsApp | yes [W1] | yes | no: WhatsApp shows a stranger's chat in the list | yes [W2] | yes [W3] | yes [W4] | yes [W6] | yes [W5] | no: WhatsApp has no posts on a profile | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | later: a chat's profile and shared media from this device's copy | yes | later: WhatsApp's album message (`albumMessage`) is not sent yet; photos go one by one |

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
  message answering the story; a reaction `setStoryReaction`.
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
  the status in the dialog with its poster. Reactions (status likes) are
  off: they are a protocol of their own.
- [W6] `ownPhotos`: WhatsApp keeps one picture. Setting it replaces it
  (`w:profile:picture`, a JPEG); removing it leaves none. A group's is the
  same query to the group, for its admins (whatsapp-rust 0.8,
  `profile().set_profile_picture`, `groups()` set and remove). Only a JPEG is
  taken (the page makes one); making an older picture current answers that
  WhatsApp keeps one (`crates/whatsapp/src/own_photos.rs`).

## Checked live (2026-12-21)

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
