# Reminders, snoozed chats, the tray, and safer sessions

What was taken over from `beeper-research.md` ("What to adopt"), how it works
and what it leaves out.

## Reminders and snoozed chats

- They belong to this device, on every network. No network hears of them.
- The rules are in `crates/core/src/later.rs`, with the time as an argument.
  They are kept in `later.json` in the app's data directory (the browser's
  own file system for the web app).
- **A reminder** is about a chat or a message. When its time comes it shows
  as a notification and as a row above the chat list. One whose time passed
  while the app was closed shows at the next start.
- **On Android** an alarm shows it with the app closed (`Reminders.kt`). It
  is an inexact alarm, so it can be some minutes late: an exact one needs a
  permission the person has to grant. `RECEIVE_BOOT_COMPLETED` (a normal
  permission) sets the alarms again after a restart of the phone.
- **In the browser** reminders show while a tab is open.
- **A snoozed chat** leaves the chat list and the unread counts until its
  time, or until a new message comes. Search and Archive still show it, and
  "Reminders and snoozed" in the menu lists it.
- A reminder about secret media or a chat with auto-delete keeps no text.

## The tray (desktop)

- Closing the window hides it, and the tray icon has Open and Quit
  (`desktop/src/background.rs`). Settings, "Desktop app", turns that off, and
  has "Open at login", which is off at first.
- On Linux the icon is a StatusNotifierItem (`ksni`). Where no tray shows it,
  closing the window quits the app, as before.

## WhatsApp's limits (`crates/whatsapp/src/limits.rs`)

- **Time lock.** WhatsApp tells its linked devices when an account may not
  start new chats, and until when. The page shows the end, and until then
  nothing the lock covers is sent: messages to people who have not written
  here, and new groups; with `RESTRICT_ALL_COMPANIONS`, everything. What was
  already waiting to go out waits on.
- After error 463 the app asks once how the lock stands, with the query
  WhatsApp Web has for it, as the notice may have gone to a connection that
  was down. It is not asked otherwise.
- **A ban for a while** shows its end too.
- **The phone.** WhatsApp drops linked devices after 14 days without the
  phone, and does not say how long it has been. The app goes by the signs
  that come by themselves: messages, receipts and history from the phone.
  After 12 days without one it says so. A phone that is online but unused
  gives no sign, so the warning can be wrong, and says only what is known.

## Messenger and Instagram: the same browser again

- `datr` (both), `mid` and `ig_did` (Instagram) name the browser. The login
  window of an account that logs in again starts with the ones its session
  has: `<network>_begin_login` takes `again`, the account's id.
- Only then. The app cannot know before a login who will log in, so a plain
  Add account starts from a clean browser, and so does an account that was
  removed: removing it deletes its cookies. The login of somebody else in a
  window opened with `again` is refused.
- "Log in again" in Settings' accounts passes `again`, and so does trying
  that login once more. The login then renews the account in place
  (`crates/network/src/renewal.rs`), with the new session's cookies.

## Discord

- Waits before a reconnect are spread: 1 to 2 s, then 2 to 4 s, up to 30 to
  60 s.
- **Strangers.** The first message in a DM with nobody's message in it, to
  someone who is not a friend, is not sent at the first try: the page says
  why and puts the text back, and sending again sends it. Once per person.
- **Capabilities stay 2047.** The web client sends 1767421
  (`client-identity.md`). That sets bits 17, 19 and 20, which
  [the public documentation](https://docs.discord.food/topics/gateway#gateway-capabilities)
  does not describe (it ends at bit 16), and others that change events we
  read (13, 14, 15). What `READY` looks like then has to be read from a live
  session first.

## Push registrations

No network has a call that says whether our address is registered:

- WhatsApp's push `settings` answer only its server key
  (`android-native-push.md`, step b).
- Messenger, Instagram and Telegram have the registering call alone. It is
  marked done only after the network said yes, and tried again at the next
  connect otherwise.

So nothing was added.
