# What each network can do

One row per network, one column per capability of `docs/plans/people.md`
(the names of `crates/network/src/vocabulary.rs`). A cell is "yes",
"no: <reason>" (the network itself has no such thing, or has it only where
this app must not go) or "later: <reason>" (the network has it; this app
does not do it yet). Each network's worker keeps its own row; the notes
under the table say more where a cell cannot.

| Network | deleteChat | groupAdmin | requests | people | matchContacts | profilePhotos | stories | posts | archive | mute | pinChats | markUnread | typing | presence | edit | delete | forward | polls | profile | contacts | albums |
| Mock | yes [M1] | yes [M2] | yes [M3] | yes [M4] | yes [M5] | later: stories.rs, another worker's part | later: stories.rs, another worker's part | later: stories.rs, another worker's part | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes |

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
