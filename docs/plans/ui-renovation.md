# UI renovation

The owner, 2026-12-27: the Telegram settings look bad, and much of the
interface needs to be looked into and mended. The aim is an app as complete and
as finished as Telegram's own.

This file has the audit (what is wrong, ranked), the new structure of Settings
with a table of where each setting went, and the shared parts the rest is to be
built from.

## How the audit was made

At d3e05446 every screen the mock app could be led to was photographed and
looked at: Telegram, WhatsApp and Discord, the website at 1440 and 1000 px,
phone width (412 px), day and night; and the fixture screens of
`preview.html`. Not photographed: the desktop shell's own window (it shows the
same page), an open channel, an open story, a call, and the settings of
Instagram, Messenger, TikTok, Signal, Slack, Google Messages and the other
networks (their pages are made of the same parts).

Rank = how bad × how often it is seen. A: seen daily and bad. B: seen daily and
untidy, or bad and seen now and then. C: rare.

## The list

### A

| # | Where | Fault | Mend |
|---|---|---|---|
| 1 | Settings | A 28 rem box on a 1440 px screen, with five words as tabs that wrap to a second line. No first page, no picture of whose settings these are, no search. | Settings is a window with two panes (a list, and the page chosen), one pane on a phone. The list begins with search and the accounts. |
| 2 | Settings → General | Ghost mode, notifications, start with the computer, language, look, lock and data in one long column. "Look" and "App lock" start below the fold. | A page for each subject; the list says the value of each. |
| 3 | Settings → Accounts | "Photos Status Bio Settings Log out" as 14 px links in one row, 20 px high, "Log out" next to "Settings". The proxy is another loose link. | An account is a card in the list; its page has one row for each of these, 44 px and more, with "Log out" alone at the end. |
| 4 | Settings of an account | A second box over the first one, with bare words: no icon, no value; it changes its size on each page, and Back is a word among the title. | The same window and the same page header as all settings. |
| 5 | All settings | A switch, a check box, a native select in a box, radio buttons, blue words and centred red words, all for choices of the same kind. | One kind of row for each kind of choice (below). |
| 6 | Settings | Two or three lines of grey text under every switch, also where the name says it all. | Text only where the choice has a result the name does not say; under the group, not in the row. |
| 7 | Main menu | 17 entries in one list, four of them once a year ("New channel", "Quick replies"). Icons of two widths, so the words of "Add a story", "Choose chats" and "Mark all as read" begin elsewhere. | Groups with a line between; one icon box; rare ones move to where they belong. |
| 8 | Profile | Blue words, grey pills, a native select, black words without icons and a paragraph on ghost mode, each with its own indent. | Shared rows with icons; actions as one row of buttons under the name; ghost mode a row with its value. |
| 9 | Dialogs | Close is at the left in Music, Forward and Profile, at the right in most, and missing in New group, Delete, Remind me. "CANCEL / CREATE" in some, "Save" in others. Five widths. | One dialog: title, close at the right, the actions at the bottom right in one case, three widths. |

### B

| # | Where | Fault | Mend |
|---|---|---|---|
| 10 | Group management | "Events", "Community", "Save chat to files" in blue, "Manage members" and the rest in black, no icons, no values (how many ask to join?). | Rows with icon and value, in groups. |
| 11 | What members may do, New folder | 14 check boxes with one Save far below. | Switch rows in groups. |
| 12 | Empty lists (Starred, Later, Finder, Contacts, Archive, Folders, Requests to join, no chats) | One grey line at the top left of a tiny box; "Nobody asks to join" is a box of 60 px. | One empty state: icon, what would be here, how to get it, and the button that does it. |
| 13 | Profile at 1000 px | Covers the chat list and the chat. | Beside the chat, over the list only if it must. |
| 14 | Search in the chat list | "Search on networks for…" underlined and cut off beside a native select. | A row like the others, which opens the choice. |
| 15 | Choose chats | The bar wraps: "Archive" on a second line at the usual width of the list. | Icon buttons with names. |
| 16 | Row of stories, tabs | "Add a st…", "Person…" cut. | Shorter words; the tab row fades at its end. |
| 17 | Scheduled messages, "Not sent · Retry · Delete" | 13 px words as buttons, 18 px high. | 44 px on a phone. |
| 18 | Notices | The red notice lies over the name in the chat's head. | Below the head. |
| 19 | Red on the night bubble ("Stop sharing") | Red on violet, contrast under 2. | The bubble's own text colour. |
| 20 | Emoji, stickers, GIFs | Three panels of three widths and heights: the panel jumps when the tab changes. | One size. |

### C

| # | Where | Fault | Mend |
|---|---|---|---|
| 21 | Login | Two or three buttons in capitals of the same weight; at 700 px height "Cancel" is below the fold on the QR page; "Experimental…" at every network. | One main button, the other ways as rows; the mark on the network's own page. |
| 22 | Unread line in a chat | Wider than the column of messages. | As wide as the column. |
| 23 | Attach → Location, no connection | The map's place stays grey, the reason is below it. | The reason in the map's place, with "Try again". |

### What became of it

Mended as the list says: 1–9, 11, 13, 14, 16, 17, 18, 19, 21, 22, 23. The rest,
and where a mend is less than the list asked for:

| # | Now |
|---|---|
| 9 | One box in three widths. Close is at the right in dialogs with a head (and beside the field of Find messages); a short question has only its buttons (Cancel and the action) and Escape. |
| 10 | Rows with icons, in groups. A row says its value where the app has it already: members, groups in common, folders, spam, username. Nothing is asked of a network for it, so how many ask to join stays unsaid until that page has asked. |
| 12 | One empty state with a sign, what would be here, and a button where one next step is plain: events, communities, posts, invite links, folders, quick replies, own photos, contacts, music. The button is then only there, not in the head as well. None where the step is elsewhere: starred, later, no chats, nothing found, passkeys, scheduled messages. |
| 13 | Beside the chat from 1024 px. From 768 to 1023 px it has the chat's place, with an arrow back to the chat; the list stays. |
| 15 | Icon buttons with names, in one line. |
| 20 | Not a fault of the app now: the three panels have one size in the pictures. |
| 21 | One main button; the other ways in are rows with icons in a card of their own, and so are other networks and proxies. The list of networks says only "Experimental", the network's own page the whole sentence. |

Left as it is: the title "Name and username" also on networks without
usernames, as the scenarios find the page by it.

## Settings: the new structure

Telegram's apps have, from top to bottom: search, the person, then rows with an
icon that each open a page (notifications, privacy, data, look, folders,
devices, language). They have one network. This app has many accounts on many
networks, so it keeps two kinds apart: **an account's settings** are kept by its
network and are behind the account's card; **the app's settings** are kept on
this device and are the rows below the cards.

```
Settings                            | Privacy and lock
 [ Search settings ]                |  Ghost mode            ( o)
 ACCOUNTS                           |  Streamer mode         (o )
  (A) A · Telegram · Connected   >  |  …
  (A) A · WhatsApp · Logged out  >  |
  +  Add account                    |
 THIS APP                           |
  Privacy and lock   Ghost mode on  |
  Notifications      On             |
  Appearance         Night mode off |
  Chats                             |
  Data and storage                  |
  Contacts                          |
  Shortcuts                         |
  Transcription                     |
  Language           English        |
```

At 768 px and wider the list and the page are side by side; below that one of
them is shown and Back leads from the page to the list.

Rows (`web/src/settingsParts.ts`):

| Choice | Row |
|---|---|
| go to a page | icon, title, value, chevron |
| on or off | title, switch at the right; the whole row is the switch |
| one of a few or many | title, chosen value, native list on tap |
| one of a few, worth seeing | radio rows, one line each |
| do something | the accent colour |
| lose something | red, alone in the last group, and asks |

### Old place → new place

| Setting | Old place | New place |
|---|---|---|
| Accounts, their state, "Added twice" | Accounts tab | the cards at the top of the list |
| Add account | Accounts tab, bottom | under the cards |
| Log in again | a link in the account's row | a row under the card, and on the account's page |
| New session for native notifications (Android) | under the account's row | the same two places |
| Photos, Bio, Status | links in the account's row | rows of the account's page, "Profile" |
| Name and username (name, username, birthday, bio) | Settings of the account → | account's page, "Profile" |
| Privacy, Blocked people, Spam, Disappearing messages in new chats, Devices, Password and login e-mail, Passkeys | Settings of the account → | account's page, "Privacy and security" |
| Storage of an account | Settings of the account → | account's page, "This device"; also Data and downloads → Storage |
| SMS and MMS (Google Messages) | under the network in Accounts | account's page |
| Proxy | a link under the network in Accounts | account's page; on the login screen as before |
| Log out, Remove | a link in the account's row | account's page, last, alone, red |
| Ghost mode, Streamer mode | General | Privacy and lock |
| App lock (PIN, when, now, recovery code, off, fingerprint, names in notifications) | General | Privacy and lock |
| Notifications of the website | General | Notifications |
| Native notifications, Stay connected to WhatsApp, Stay connected to Messenger (Android) | General | Notifications |
| Keep running when closed, Open at login (desktop) | General | Notifications, "This computer" |
| Style | (new, `styles.md`) | Appearance, first |
| Night mode with its hours, Text size, Colours, Background, own picture | General, "Look" | Appearance, with a sample chat over them |
| Double tap reaction | General | Chats |
| Stories above the chat list | General | Chats |
| One row per person | Contacts tab | Chats |
| Photos and GIFs: load by themselves | General | Data and downloads, "Loading by itself" |
| Download all chats in the background, and how far it is | General | Data and downloads |
| Contacts: .vcf file, the phone's, finding on networks, forget | Contacts tab | Contacts |
| Folders, Quick replies | main menu | account's page, "Chats" |
| Shortcuts | Shortcuts tab | Shortcuts |
| Transcription and its languages | Transcription tab | Transcription |
| Language | General | Language |
| Build | bottom of the main menu | there still, and at the end of the list of settings |

Checked in two ways: every message the old settings could send is sent by the
new ones too (compared by a script over the changed files), and
`web/src/settingsView.test.ts` finds each of the app's own settings on its page.

Ghost mode for one chat and the chat's theme stay in the chat's profile. The
place for the choice of a whole style is marked in `lookPage.ts`, over
"Night mode".
