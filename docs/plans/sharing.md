# Sharing into the app

What other apps share goes to a chat the person picks. Nothing is sent by
itself: one chat opens with the thing in its message field or preview; several,
ticked, get it at the press of "Send to N chats".

## Android

- `ShareEntry.kt` is what other apps start. It shows nothing and hands the share
  to `MainActivity`. An app may start it for a result (the menu over a selected
  text always does), and Android then puts the activity in that app's task, also
  a `singleTask` one: seen on the phone, 2026-12-29, as a second `MainActivity`.
- `ShareIn.kt` reads the intent (`SEND`, `SEND_MULTIPLE`, `PROCESS_TEXT`):
  text, HTML, subject, `EXTRA_STREAM` or, without it, `ClipData`. A picture
  beside a link is only a preview and goes when ticked. 30 files at most; the
  page says how many were left out.
- `Incoming.kt` keeps each share until the page is done with it, so a page that
  had to be loaded again gets it again, and a newer share only goes first.
- `PartReader.kt` reads on a thread of its own, 768 KiB at a time. A file that
  is only in a cloud can take minutes; the page shows how far it is, and can
  stop or try again. No file is in memory whole.
- `file:` addresses and this app's own provider are refused: another app could
  otherwise have the person send this app's sessions away.
- A contact's card with one contact opens the contact question, a `geo:`
  address the map. A link to a maps site stays a link.
- Not offered: `ACTION_VIEW`. It would list the app as an opener of every file.

## Chats in the share menu

`ShareTargets.kt` publishes chats as Android's sharing shortcuts, as the page
says (`web/src/shareTargets.ts`): recent (the default), pinned, chosen, or none.
Android then has their names and pictures. A chat that is archived, put off,
closed or gone is taken away at once, and all of them while streamer mode is on
or an app lock hides names. Android gets random ids, never a chat's own, which
may be a phone number.

## Photos from another app

Android's photo picker shows Google Photos' cloud only where the system knows
that app as its cloud provider. So there is a button for Google Photos' own
picker, known by its activity's name, also when the app is packed under another
name, and "More apps" for the others (`PhotoApps.kt`, `web/src/photoApps.ts`).
No Google login and no permission to the phone's photos.

## Desktop

`crm-chat-desktop FILE…` asks which chat the files go to, also when the app runs
already (`desktop/src/opened.rs`, over the session bus). So do files dropped or
pasted with no chat open.
