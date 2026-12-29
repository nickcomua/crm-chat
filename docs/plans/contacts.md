# Contacts: one page per person, accounts connected by hand

The owner's request of 2026-12-29: connecting contacts with accounts by hand
(their Discord, say), seeing in a profile the same person's profiles on other
networks, and a normal contact list with a page for each. What was there
(`people.md`) could only accept pairs the app suggested, a phone contact
could not be connected to a chat, and the panel was four lists in one window.

## What the owner chose

- **The list** has everyone once, A to Z: the phone's and imported contacts,
  joined people, and whoever there is a private chat with. Small network icons
  on the row, filters by network and a search on top.
- It is a **full page**, opened from the menu's Contacts.
- A tap opens the person's **contact page**: photo, name, numbers, addresses
  and every connected account, each with Message. Also: an own name and a
  choice of which account's photo to use, a private note, the photos, files
  and links of all their chats together, and the groups in common.
- **Connecting by hand**, both ways: "Connect an account" on the contact page
  searches the chats and known people of every network; "Connect to contact"
  in a chat's menu and in a profile picks a contact, or makes a new one.
  Every connection can be undone.
- **A profile** opened from a chat stays that network's own, with a row of the
  person's other accounts right under the name. A tap on one changes to that
  network's profile in place. "Contact page" is there too.
- **The contact's name shows everywhere** for all their accounts: chat list,
  chat header, notifications, search, share targets, and as the author in
  groups where the network says who wrote: over a message, in the group's row,
  in quotes, the player, lists of people and "is typing". The network's own
  name stays in the profile and in a message's details, and the search finds
  both. Written text is nobody's name to change: a mention stays as sent.
- **The photo chosen for a contact** is in the rows and over the chat of all
  their accounts. Where none was chosen each chat has its own; the profile
  always has the network's.
- **One row per person** in the chat list stays a setting, off at first.
- **By itself** the app connects only what has the same phone number or e-mail
  address; it can be undone, and is then not done again. A similar name or
  username is a suggestion: one line above the list ("5 possible matches")
  opens a page to go through them, and the contact page shows those about
  that person.
- **Per device** at first, with export to a file and import on another device.
  Real sync between devices is a task of its own afterwards.
- **The phone's contacts, both ways**: a new name, number or address given
  here is written to Android's contacts too.

## Rules that follow from it

- The same user seen from two accounts of the owner on one network is one
  person without asking: their id there is the same.
- A person may have several accounts on one network.
- Nobody is listed who is a bot, the owner, or a chat with oneself.
- Connecting, undoing, names and notes are kept on this device and told to no
  network. Matching by number goes by what is on the device already; asking a
  network stays behind its switch in Settings → Contacts, off at first.
- What was kept before (joined people, turned-down suggestions, contacts,
  switches) is carried over, never lost: the file's old form is still read.
- A log line never has a name, number, address or note.
- **Writing to the phone**: only the fields the person just changed, only of
  the contact it is connected to; the rest of that contact stays as it is.
  Reading and writing are asked for apart, writing at the first change. A
  contact is never deleted from the phone without its own question. With no
  permission, or where Android gives only some contacts, the change is kept
  here and the page says that the phone's contact was not changed. The note,
  the connections and the chosen photo are not written: they are this app's.
- The export has names, numbers and notes: the page says so before it is
  saved. Import joins with what is there, and asks nothing of a network.

## The parts

1. `crates/share/src/people`: the kept person (own name, photo choice, note,
   accounts, phone contact), connect, undo, connecting by number and address,
   the old file, export and import. Tests here.
2. The page: contact list, contact page, connecting both ways, the profile's
   row, suggestions, names everywhere, in every style, at both widths, in
   English and Ukrainian.
3. Android: writing the changed fields to the phone's contacts
   (`Contacts` in Kotlin), and names in notifications.
4. Scenarios on the mock for each choice above, on the web, the phone's width
   and the desktop.

## Writing to the phone: the call

The page (`web/src/addressBookCalls.ts`) and the Android app agree on this.

**Reading**: `crm:phone-contacts` with `{ allowed, cards }`, as before. A card
has, besides `name`, `phones` and `emails`:

- `key`: Android's `LOOKUP_KEY` of the contact, by which it is written to;
- `contact`: its `CONTACT_ID`, a number. The app here knows a contact again by
  its key, else by this number: a contact that is on the phone alone gets
  another key when it is renamed in the phone's own app.

**Writing**: `CrmAndroid.savePhoneContact(id: String, change: String)`. `id` is
the page's and comes back. `change` is JSON:

```json
{
  "key": "2045i5f3a",
  "name": "Jane Example",
  "phones": [
    { "from": "+1 555 0102", "to": "+1 555 0103" },
    { "to": "+1 555 0101" }
  ],
  "emails": [{ "from": "old@example.com" }]
}
```

- `key` is `""` for a new contact. The page makes one only with a name and at
  least one number or address, as the import reads no others.
- What did not change is left out: `name`, `phones`, `emails`, each by itself.
- `from` and `to`: changed, its label (mobile, home) stays. `to` alone: added,
  and not twice. `from` alone: taken off that contact. `from` is as the card
  had it; the phone's side also knows it with other spaces.
- An empty name is not written.

**Deleting**: `CrmAndroid.deletePhoneContact(id: String, key: String)`, after a
question of its own, and never by the call above.

**The answer**, one for each call, is the event `crm:phone-contact`:

```json
{ "id": "7", "state": "saved", "key": "2045i5f3b" }
```

| `state` | when |
| --- | --- |
| `saved` | all of it is written (or deleted); `key` is the contact's as it is now, for a new one too |
| `notAllowed` | the person said no, or Contact Scopes are on: the app is then told that it may write, and all writing is blocked |
| `gone` | no such contact, or one that Android does not show to this app: the page does not call it deleted, and drops nobody |
| `failed` | anything else, a value of another app's read-only entry too |

A change is written whole or not at all. Android asks for writing at the first
call, and the answer comes after the person's. After `saved` the contacts come
again by themselves (`crm:phone-contacts`, some 2 s later). A shell without
these methods cannot write: the change is kept here and the page says so.
Nothing of it is logged but `id` and `state`.
