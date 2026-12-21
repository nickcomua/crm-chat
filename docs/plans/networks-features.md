# What each network can do

One row per network, one column per capability of `docs/plans/people.md`
(the names of `crates/network/src/vocabulary.rs`). A cell is "yes",
"no: <reason>" (the network itself has no such thing, or has it only where
this app must not go) or "later: <reason>" (the network has it; this app
does not do it yet). Each network's worker keeps its own row; the notes
under the table say more where a cell cannot.

| Network | deleteChat | groupAdmin | requests | people | matchContacts | profilePhotos | stories | posts | archive | mute | pinChats | markUnread | typing | presence | edit | delete | forward | polls | profile | contacts | albums |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Mock | yes [M1] | yes [M2] | yes [M3] | yes [M4] | yes [M5] | later: stories.rs, another worker's part | later: stories.rs, another worker's part | later: stories.rs, another worker's part | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes |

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

## Matching contacts on the other networks

Until a network's worker fills in its row above, this is its
`matchContacts` cell. Settings → Contacts shows the "Find contacts on …"
switch only for an account whose network has it.

| Network | matchContacts |
|---|---|
| Telegram | later: no `MatchContacts` yet (an import-contacts call) |
| WhatsApp | later: no `MatchContacts` yet |
| Discord | later: no `MatchContacts` yet |
| Messenger | later: no `MatchContacts` yet |
| Instagram | later: no `MatchContacts` yet |
| Signal | later: no `MatchContacts` yet |
| Others | later: no `MatchContacts` yet |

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
