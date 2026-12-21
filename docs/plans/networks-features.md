# What each network can do

One row per capability, one column per network. Each cell says "yes",
"no: reason" or "later: reason". What a network cannot do stays off in the
app. Capability names come from `crates/network/src/vocabulary.rs`. Each
worker adds their own rows and keeps everyone else's.

## Contacts and people

| Capability | Mock | Telegram | WhatsApp | Discord | Messenger | Instagram | Signal | Others |
|---|---|---|---|---|---|---|---|---|
| `matchContacts` (which address-book contacts are on the network, by phone number) | yes (`crates/mock-network/src/contacts.rs`) | later: the network has no `MatchContacts` yet (an import-contacts call), so its switch is not shown | later: no `MatchContacts` yet | later: no `MatchContacts` yet | later: no `MatchContacts` yet | later: no `MatchContacts` yet | later: no `MatchContacts` yet | later: no `MatchContacts` yet |
| Contacts from a .vcf file | yes (app-level, every shell; vCard 2.1/3/4, `crates/share/src/people/vcard.rs`) | same | same | same | same | same | same | same |
| Contacts from Android's address book | yes (app-level, Android only; asks for READ_CONTACTS only on "Import phone contacts") | same | same | same | same | same | same | same |
| One person across networks (suggest, Join, Split, "One row per person") | yes (app-level, `crates/share/src/people`) | same | same | same | same | same | same | same |

Notes:

- Contacts stay on this device (`<data>/.people.json`; `/tdlib/.people.json`
  in the browser). A network gets an account's contacts only after its
  "Find contacts on …" switch is turned on in Settings → Contacts. The
  switches start off.
- Only numbers are sent. `crm_chat_core::Contact` has no email field, so
  emails are used only for the "same person" suggestions on this device,
  never for matching on a network.
