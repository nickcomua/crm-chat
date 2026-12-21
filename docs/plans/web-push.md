# Notifications in the browser: Web Push

New Telegram messages show as the browser's notifications while the site's
tab is closed (or hidden), through the browser's own Web Push service. It is
the Android app's mechanism (`android.md`, "Notifications") with the
browser in the distributor's place: the browser's push service (Mozilla's
autopush in Firefox, FCM in Chrome) gives the address, and the browser
decrypts each push for a service worker. No server of ours.

## What runs where

The website runs one network, Telegram: `crates/telegram` built for wasm
with TDLib inside, in a dedicated worker that holds the tab's Web Lock on
TDLib's OPFS files (`tdlib.md`, `web-telegram.md`). The other networks need
the desktop or Android app. So the website's pushes are Telegram's.

A service worker cannot run that client: it has no OPFS sync access
handles, no JSPI promise, and the open tab owns the files. So the worker
never connects. It shows each push from what the push says, and the page,
once open, is the catch-up: it loads the chat list and its unread counts as
at any start, and takes down the notification of a chat it opens.

This is the `pushContent` path of the network contract (`Network::pushed`):
Telegram's Web Push carries the message. TDLib's `processPushNotification`
does not come into it; the worker reads Telegram's JSON itself
(`web/src/pushNotice.ts`).

## Flow

1. **Turning it on.** Settings has "Notifications" in the browser (not in
   the apps, which have their own). The switch is the user gesture the
   permission prompt needs: `Notification.requestPermission()`, then a
   subscription per account. Off unsubscribes every account. The choice is
   kept with the other per-device settings (`notify`).
2. **One subscription per account.** The worker (`web/src/pushWorker.ts`,
   built to `push-sw.js` at the site's root) is registered once per account,
   at the scope `push/<account id>/`. A scope has its own `PushSubscription`,
   so each account has its own endpoint, and the worker knows the account
   from its scope; no page lives under those scopes, so the worker controls
   no page and never sees the app's requests.
3. **Registering.** `pushManager.subscribe({ userVisibleOnly: true })` with
   no application server key: Telegram does not sign its pushes with ours
   (VAPID). Firefox accepts that; Chrome needs the legacy sender id in the
   manifest (`public/manifest.webmanifest`, `gcm_sender_id` 103953800507),
   as Telegram's own web clients have. The subscription's endpoint and keys
   are the `PushAddress` Telegram's website hands Telegram, and go to
   `telegram_set_push_address` (TDLib `registerDevice`,
   `deviceTokenWebPush`; `crates/telegram/src/push.rs`). Telegram limits
   `registerDevice` (a flood wait of minutes after a handful), so the page
   remembers per account the endpoint it last registered (localStorage
   `crm-chat.push.<account>`) and registers again only when it changed: at
   start, after a login, and when the setting is turned on.
4. **A push.** The browser decrypts it (Telegram sends `aesgcm`) and wakes
   the worker:
   - `mute` "1", or `MESSAGE_MUTED`: nothing shown (Telegram applies the
     account's mute settings when it sends; this is its own flag).
   - `READ_HISTORY`, `READ_REACTION`, `MESSAGE_DELETED`: the chat's
     notification comes down (read or deleted on another device). Telegram
     has not been seen to send these to a Web Push address: on 2026-12-21
     none came within 60 s of a read, or 30 s of a delete, while message
     pushes came in 8 to 9 s. So Telegram does not claim `readPush`, and
     the notification stays until the next wake. FCM is not tried.
   - Anything else with a `loc_key`: one notification per chat (tag
     `<account>:<chat>`), titled by Telegram's `title`, its text Telegram's
     `description`; `custom.silent` makes it silent.
   - No `loc_key`, or a body it cannot read: "New message", from the account.
   - A visible, focused tab of the site shows nothing: the page is open.
   The chat is the page's chat id: `<account>:<TDLib chat id>`, where the
   TDLib id is `from_id` for a person, `-chat_id` for a basic group and
   `-(10^12 + channel_id)` for a supergroup or channel.
5. **A click.** The notification closes; an open tab of the site is focused
   and told the chat (`postMessage`); else the site opens with
   `?chat=<chat id>`. Either way the page takes it as the Android app's
   tapped notification (`TakeNotifiedChat`, `NotifiedChat`), so the chat
   opens once the accounts are back.
6. **Opening a chat** in the page takes its notifications down.
7. **Logging out** forgets the account's address with Telegram first
   (`set_push_address` with none: an empty `registerDevice`), then
   unsubscribes and unregisters its worker.

`pushsubscriptionchange` (the push service rotated the endpoint): the worker
subscribes again; the page, at its next start, sees the new endpoint and
registers it with Telegram. Pushes between the two are lost.

## Other networks

Should the website ever run another network, the same worker serves it:
WhatsApp's, Messenger's and Instagram's clients register a browser's
address as their websites do (`android.md`). Their pushes are not read in
the browser yet; they would show "New message" for the account and leave
the catch-up to the page. Discord and TikTok have no Web Push.

## Tests

- `web/src/pushNotice.test.ts`: Telegram's push JSON to what is shown or
  taken down, chat ids, scopes.
- `web/src/push.test.ts`: the page's side with Stories: the switch asks and
  stores, a refusal says so and stays off, start and login register, logout
  forgets, opening a chat takes its notification down, a clicked
  notification's chat opens.
- The shared scenarios' UI half does not run the web shell yet
  (`network-contract.md`, "The web shell"), and its push steps are bound for
  Android only; nothing here is checked against a real push service in CI.
