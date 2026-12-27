# Android: native (FCM) pushes

Status: research and offline code of 2026-12-20, branch
`t3/android-native-fcm-push`. Except for "Live results", "WhatsApp Web Push,
tested" and "WhatsApp in the background", nothing here sent traffic to any network,
to Google's FCM servers, or to any login. What is marked *inferred* was
reasoned from code and docs, not read in them.

## The question

The owner wants Android notifications to come "natively", through Google's
Firebase Cloud Messaging (FCM) as the official apps get them, for Telegram,
WhatsApp, Messenger, Instagram, Discord and TikTok. The Web Push path through
a UnifiedPush distributor (Sunup; `android.md`, "Notifications") stays as an
option in Settings.

Where things stand:

- Telegram: Web Push works live.
- WhatsApp: accepts a Web Push address and an FCM token, and has sent to
  neither in any test ("WhatsApp Web Push, tested", below). The app stays
  connected instead ("WhatsApp in the background").
- Messenger: a cookie (web) login gets no pushes for end-to-end encrypted
  chats (`client-identity.md`, "Why no push came for encrypted chats").
- Instagram: Web Push is implemented; not tested live.
- Discord and TikTok: no pushes at all.

## How an FCM push can reach our app

A network's server sends FCM with its own Firebase project's credentials. FCM
delivers to a registration token, and a token takes pushes only from the
sender (the Firebase project number) it was minted for. A mismatched sender
gets `SENDER_ID_MISMATCH` (403)
([FCM error codes](https://firebase.google.com/docs/cloud-messaging/error-codes)).
So our app can receive a network's FCM in three ways.

### (a) Play Services on the phone, for the network's sender

This is the only way that adds no connection of its own: Play Services' one
connection to Google carries it.

- **The Firebase SDK cannot do it.** `FirebaseInstanceId.getToken(senderId,
  scope)` went with `firebase-messaging` 22.0.0. `FirebaseMessaging.getToken()`
  takes no sender. Google said there are "no plans" to add one, and pointed
  to a second `FirebaseApp`
  ([firebase-android-sdk#2778](https://github.com/firebase/firebase-android-sdk/issues/2778),
  2021-10-26).
- **A second `FirebaseApp` with the network's options is blocked.** It needs
  a Firebase Installation (`firebaseinstallations.googleapis.com`), keyed by
  the network's API key and app id. The official apps' keys are restricted to
  their package and signing certificate, checked through the
  `X-Android-Package` and `X-Android-Cert` headers
  ([API key restrictions](https://docs.cloud.google.com/api-keys/docs/add-restrictions-api-keys);
  [firebase-android-sdk#4053](https://github.com/firebase/firebase-android-sdk/issues/4053)).
  Our package and certificate do not match. Sending theirs is impersonation.
- **The newest model does not help either.** It moves to FIDs, and a second
  sender must be invited into the app's project
  ([tokens to FIDs](https://firebase.google.com/docs/cloud-messaging/migrate/tokens-to-fids)).
- **Open: Play Services' own GCM registration.** This is the pre-Firebase
  `com.google.android.c2dm.intent.REGISTER` with a `sender` extra. It mints a
  token for our real package and certificate and for the network's sender,
  which is what FCM's sender check asks for. Two things are unknown:
  - whether current Play Services still serves it (*inferred* likely, since
    `register3` itself does not need a Firebase Installation for app
    registrations; [beeper/push-receiver `legacy_iid.go`](https://github.com/beeper/push-receiver/blob/main/legacy_iid.go));
  - whether each network delivers to a token whose package is not its own
    app. WeChat took such tokens and never delivered to them, until Beeper
    registered with WeChat's own package, certificate and app id
    ([mautrix/go#581](https://github.com/mautrix/go/pull/581),
    [beeper/push-receiver#5](https://github.com/beeper/push-receiver/pull/5)).

  Only a test on the phone answers this ("Live checks", 1). It is the route
  to try first, because it is the only one that is really "native": no
  connection of ours, and no claim to be anyone else.

### (b) Our own Google connection: checkin, `register3`, MCS

This is what [push-receiver](https://github.com/beeper/push-receiver) and
microG do, and what Beeper runs for Messenger and Instagram.

1. Check in at `android.clients.google.com/checkin` for an android id and a
   security token.
2. Register at `/c2dm/register3` for the network's sender.
3. Hold a TLS connection to `mtalk.google.com:5228` speaking MCS: version 41,
   a `LoginRequest`, then `DataMessageStanza`s and heartbeats.

What it claims to be:

- Beeper checks in as a Chrome browser (`DEVICE_CHROME_BROWSER`, Chrome 144
  on Linux) and registers with `app=org.chromium.linux`, so it claims to be
  Chrome to Google, not the network's app. Meta delivered encrypted Messenger
  pushes to such a token
  ([mautrix/meta#351](https://github.com/mautrix/meta/pull/351),
  [beeper/push-receiver#4](https://github.com/beeper/push-receiver/pull/4)).
- Its `LegacyIID` mode claims the official app's package, certificate and
  Firebase app id. That is impersonating the network's app. It exists for
  networks that do not deliver otherwise (WeChat).

What it costs and gives:

- It costs one persistent connection, as Sunup does. One connection serves
  every sender, so it could replace Sunup's for every network, but it never
  costs less than Sunup.
- It is worth having only for a network that pushes through FCM but not
  through Web Push: Messenger's and Instagram's native pushes, WhatsApp, and
  Discord.
- It works without Play Services.

### (c) The network's own support for a third-party app's FCM

Telegram alone has this.

- `registerDevice` takes `deviceTokenFirebaseCloudMessaging {token,
  encrypt}` ([td_api.tl](https://github.com/tdlib/td/blob/master/td/generate/scheme/td_api.tl)).
- Telegram keeps an FCM server credential per application (api_id), so it can
  send to the application's own Firebase project:
  - mautrix-telegram registers FCM under its own api_id and has it delivered
    straight to Beeper's app (`PushConfig{Native: true}`,
    [mautrix/telegram `push.go`](https://github.com/mautrix/telegram/blob/main/pkg/connector/push.go)).
  - Nekogram could not update the "FCM credentials" tied to its old api_id
    once that account was banned
    ([nekogram.app/api-id-migration](https://nekogram.app/api-id-migration)).
- The credential is set at my.telegram.org, on the application's page, under
  "Push credentials": the service account JSON of the application's own
  Firebase project. (An earlier version of this plan inferred that there was
  no such field, which was wrong.) Reported by developers there:
  [td#3721](https://github.com/tdlib/td/issues/3721) (it clears
  `APP_PUSH_APIKEY_MISSING`),
  [td#3815](https://github.com/tdlib/td/issues/3815) (FCM, WNS and APNS are
  offered). Not seen on our own application's page yet.
- Telegram for Android's own application (api_id 4, with the hash its source
  publishes in `BuildVars.java`) has that credential, for Telegram's own
  Firebase project (sender 760348033671, project `tmessages2`, in its
  `google-services.json`). Forks that keep that api_id get Telegram's FCM
  pushes this way.
- **The owner's decision, 2026-12-20:** (reversed on 2026-12-21, see "Live results") the Android app does as those forks
  do, and logs in to Telegram as api_id 4 (`web/src/telegramApp.ts`). The
  website and the desktop app keep our own api_id (705358).

## Per network

| Network | Native FCM? | How | Login it needs | What a push says | Account risk | Effort |
|---|---|---|---|---|---|---|
| Telegram | Yes, on Android, as Telegram for Android's application (api_id 4, the owner's decision). Web Push stays the fallback. | (c) with Telegram's own project: a token for sender 760348033671 through (a), then `deviceTokenFirebaseCloudMessaging` with `encrypt: true`. | The existing accounts; the Android app now presents api_id 4. | The message, encrypted with a key TDLib keeps (`"p"`). TDLib's `processPushNotification` reads it. Google sees no text. | Medium: Telegram asks each client to use its own api_id, and the session now names Telegram for Android's application. Many forks do this. | Done on this branch (below). Needs live check 1. |
| WhatsApp | No: the token is accepted and nothing is sent to it (2026-12-22). | IQ `urn:xmpp:whatsapp:push`, `<config platform="gcm" id=TOKEN num_acc=1>` from our linked device (whatsmeow `FCMPushConfig`). Token for WhatsApp's sender 293955441834, through (a), else (b). | The existing linked device. A linked device can register: whatsmeow sends it, and mautrix-whatsapp does so for Beeper ([client.go](https://github.com/mautrix/whatsapp/blob/main/pkg/connector/client.go)). So "only the primary phone gets FCM" is not right. | A wake-up only. The message is Signal-encrypted, so the push cannot carry it. mautrix-whatsapp ignores the data and syncs (*inferred* from its code). | Medium. WhatsApp Web never registers `gcm`, so a "web" companion that does is unusual, though Beeper does it at scale. | Small in Rust (one more `config` node). The token source is the work. |
| Messenger | Yes, as Beeper does. Not with our current login. | Messenger Lite Android login (Bloks, app id 256002347743983, `b-graph.facebook.com`). Then `POST b-graph.facebook.com/me/register_push_tokens` with the token, an AES key and an HPKE public key. Then IQ `platform="fb" appid deviceid` on the encrypted connection, whose device must have been made with the session's device id. Token for sender 622912139302, through (b) as Chrome, or (a). ([mautrix/meta#351](https://github.com/mautrix/meta/pull/351), `pkg/messagix/nativepush.go`) | **A new login path**: the Android app's, replacing cookies, and a new encrypted device. | HPKE-sealed (P-256, HKDF-SHA256, AES-128-GCM), optionally zstd: type, time, message id, params. For encrypted chats it is in effect a wake-up; the text comes from the encrypted sync (*inferred*; [mautrix/meta#713](https://github.com/mautrix/meta/pull/713)). | **High.** A new login path: Beeper's tests met captcha, a choice of login method, then TOTP, through a residential proxy ([#607](https://github.com/mautrix/meta/pull/607)), and one unexplained logout ([#467](https://github.com/mautrix/meta/pull/467)). Our accounts were already logged out once. | Large: login, device pairing, registration, HPKE. |
| Instagram | Yes, as Beeper does. Not with our current login. Web Push is untested. | Instagram Android session. `POST /api/v1/push/register/` with `device_type=android_fcm`, the token, ids and HPKE key. Sender 390017741467 ([mautrix/meta `instameow/push.go`](https://github.com/mautrix/meta/blob/main/pkg/instameow/push.go)). Or FBNS: Meta's own MQTT push (`mqtt-mini.facebook.com`, `device_type=android_mqtt`, [instagram_mqtt](https://github.com/Nerixyz/instagram_mqtt)), again a connection of our own. | **A new login path** (Android). | HPKE-sealed: message id, time. Beeper does not decrypt it yet. | **High**, as Messenger. | Large. Test Web Push first: it is built. |
| Discord | Technically, yes. | `POST /users/@me/devices {provider: "gcm", token}` ([userdoccers](https://discord-userdoccers.pages.dev/topics/push-notifications)). Token for Discord's sender, which only the APK names (`gcm_defaultSenderId`), through (a) or (b). | The existing one, but our session presents itself as the web client in Chrome (`client-identity.md`), which never registers a `gcm` device. | Plain FCM data: `MESSAGE_CREATE` with the content, channel, guild and author. `CHANNEL_ACK` takes a notification down. | **High.** A web identity registering an Android push device is an inconsistency Discord can see, and `account1` was already logged out. Nobody is known to do this third-party. | Small in Rust, but needs the APK's sender id. |
| TikTok | No known route. | None public: no sender id, no endpoint, no reimplementation. It would need the APK decompiled. | n/a | n/a | **High**: the accounts are blocked. | Not proposed. |

## Battery

- **(a) Play Services:** nothing extra. The phone's one Google connection
  carries it ([ntfy FAQ](https://docs.ntfy.sh/faq/)).
- **UnifiedPush (Sunup):** one WebSocket to Mozilla's autopush, shared by
  every app that uses the distributor. About 1 % a day for several apps,
  anecdotally ([Mozilla bug 1802846](https://bugzilla.mozilla.org/show_bug.cgi?id=1802846)).
- **(b) Our own MCS connection:** one more socket with heartbeats, about what
  Sunup costs (ntfy's own connection: "0–1 % of battery in 17 h"). Shared by
  every network, never one per network. Moving every network to it would
  swap Sunup's connection for ours, at no saving.
- **A periodic background connect** (WorkManager, at best every 15 minutes)
  wakes the radio each time and is late by design. It is the fallback for a
  network with no push at all.

So "native" saves battery only through (a). (b) earns its place only where
Web Push gets nothing.

## Recommended design

**One setting**, in the app's Settings, under Notifications: "Native (FCM)"
or "UnifiedPush (Sunup)".

- The default stays UnifiedPush until a network has been shown to deliver
  natively.
- "Native" is offered only when Play Services is on the phone.

**Per network, per account**, when the app registers pushes (`Pushes.sync`):

1. When "Native" is picked and the network names a sender
   (`Network::fcm_sender`), the app mints a token for that sender and gives it
   to the account (`set_push_address` with `PushAddress::Fcm`).
2. When the network names no sender, refuses the token, or Play Services
   cannot mint one, the account gets its UnifiedPush registration as today.
   So a phone has both at once: FCM for the networks that take it, Sunup for
   the rest.
3. A network with neither (Discord, TikTok, and Messenger's encrypted chats
   until the owner decides) can get a periodic background catch-up, if the
   owner wants it, behind its own setting.

**Receiving:**

- An FCM push arrives in the app's own receiver: the GCM `RECEIVE` intent for
  route (a), or our MCS service for (b).
- Its data, as a JSON object of the FCM data map, goes to Rust. For
  Telegram, TDLib reads it (`processPushNotification`).
- One token serves every Telegram account on the phone. The push names its
  account by a receiver id (`getPushReceiverId`), which Telegram gave each
  account when it registered (`push_receiver` in the account's folder).

**Built for Telegram** on this branch. The Kotlin and the Android-only Rust
have not been compiled yet: the APK build ran out of disk on 2026-12-20. None
of it has run on a phone (live check 1):

- **Settings → "Native notifications",** shown in the Android app only. It is
  kept with the page's other settings and passed to the app with
  `CrmAndroid.setPushMode`.
- **`Pushes.kt`:** the setting, and which accounts are on FCM now.
  - With the setting on, it asks Play Services for a token for Telegram's
    sender and gives it to every Telegram account (JNI `fcmToken`).
  - An account Telegram takes it for leaves UnifiedPush. `PushReceiver`
    ignores the distributor's address for it, which would replace the
    token.
  - With the setting off, or no token, the account goes back to UnifiedPush.
- **`FcmTokens.kt`:** Play Services' GCM registration (route (a)), without
  the Firebase SDK, as the SDK's `cloudmessaging.Rpc` makes it: bind to
  Play Services' `c2dm.intent.REGISTER` service, send a Message (`what` 1,
  `arg1` the request id, `replyTo`) with `{pkg, oneWay: false, data: {sender,
  subtype, scope, appid, gmsv, osv, app_ver, cliv}}`, read
  `data.registration_id` or `data.error` from the answer. Play Services
  12.0.0 and later no longer answer the older `startService` intent with a
  `google.messenger` (it got no answer in 30 s). It returns null and logs
  Play Services' error when there is no token.
- **`FcmReceiver.kt`:** the `RECEIVE` intent, which only Play Services may
  send. It passes the push's data to `PushWork` (`fcm`), then to JNI
  `fcmPush`, which finds the account and has TDLib read the push.
- **JNI** in `desktop/src/push.rs`: `fcmSender`, `fcmToken`, `fcmPush`.

This adds no Firebase SDK, no `google-services.json` and no Gradle
dependency. The other networks need the same pieces with their own sender,
once their verdicts allow it.

## Logging in again from the session that is here (`cloneLogin`)

Telegram keeps the application a session logged in as, so an account that
logged in under another api_id needs a new session before Telegram takes an
FCM token for it. The owner asked for a way to make one from the existing
session (2026-12-21). `crates/telegram/src/clone.rs`:

1. A second TDLib client opens in `<id>.clone`, beside the account's folder,
   as the wanted application, and asks for a QR code
   (`requestQrCodeAuthentication`).
2. The account's own session approves the code
   (`confirmQrCodeAuthentication`). A code that ran out is followed by the
   fresh one TDLib asks for, three at most.
3. With two-step verification, `AuthStep::Password` comes back with the
   account's hint. The new session waits while the person types, and after a
   wrong password too. The password goes to TDLib and nowhere else.
4. Once the new session is logged in and is the same user's, both databases
   close and the folders change places. The old one becomes
   `<id>.before-<time>`. If the new session does not open there, they change
   back, and any earlier failure leaves the account as it was.

- **QR is the only way in.** There is no fallback to a phone number and code.
  Telegram asks for a passkey only where a login is started by one, so an
  account with a passkey goes the same way as any other.
- **Kept:** the account's id, and with it its place in the list, its
  settings and its chats' ids; the history of edits and deletes, kept secret
  media and downloaded links (copied). Cloud drafts come from Telegram.
- **Not kept:** downloaded files, messages still being sent, and secret chats,
  which belong to one session. They stay in the old folder.
- **The old session is not logged out.** Telegram goes on listing it, and its
  folder stays on the phone, login key included, until the person decides.
  Only its push address is taken back, so a message does not push twice.
- **In the app:** Settings, under "Native notifications" while it is on. An
  account whose session is another application's
  (`getActiveSessions`) gets the button "Log in again for native
  notifications". The dialog says a new device will appear in Telegram's
  list before anything is done. After the switch the page loads anew,
  because file ids are a database's own.
- **In the trait:** `CloneLogin`, name `cloneLogin`. Not in the browser, whose
  file system cannot rename a folder.
- **Checked live** on a test account without a password, under our own
  api_id on both sides
  (`integration/networks/examples/clone_login.rs`): 8 seconds, same id and
  chats, the old session still logged in. The password, a wrong password, an
  expired code and a cut-off switch are covered by unit and mock tests only.

## Core and trait changes (done on this branch)

- `crm_chat_core::PushAddress` is now an enum:
  - `WebPush(WebPushAddress)`: the old struct, serialized flat as before, so
    existing `push.json` files read and are written back byte for byte.
  - `Fcm { fcm: FcmToken { token, sender } }`: `{"fcm": {"token", "sender"}}`.
  - `PushAddress::web_push_only` refuses an FCM token for a network that
    takes Web Push only.
- `Network::fcm_sender() -> Option<String>`: the sender a network sends FCM
  from, `None` by default. Its vocabulary name is `nativePush`
  (`vocabulary.rs`, `STEPS.md`, `network-contract.md`); the UI run lists it
  as missing outside Android.
- Telegram:
  - `set_push_address` takes `Fcm` and registers
    `deviceTokenFirebaseCloudMessaging` with `encrypt: true`.
  - The sender follows the application the accounts log in as. Telegram for
    Android's (api_id 4) sends from 760348033671; another application sends
    from none, unless the build names its own sender
    (`CRM_CHAT_TELEGRAM_FCM_SENDER`). A token minted for another sender is
    refused.
  - Each registration keeps Telegram's receiver id, and
    `Client::account_of_push` finds a push's account by it.
  - Forgetting unregisters a token of the kind that was registered.
  - Unit-tested.
- WhatsApp, Messenger, Instagram: their registration code works on
  `WebPushAddress`. An FCM token is refused with a message that names the
  network, and the app falls back to Web Push. Unit-tested through the
  existing tests.
- The mock network names a sender (`mock`) and keeps an FCM token. A push
  to the token is recorded as going to `fcm:<token>` and is not delivered.
- `crm-chat-webpush::mcs`: the codec of Google's MCS connection for route
  (b), from Chromium's `mcs.proto`. It covers framing (version 41, tag,
  varint length), the login request, heartbeats, data messages, selective
  acknowledgement, and an incremental decoder.
  - The tests pin the field numbers with a push written out by hand from the
    proto, not with prost round trips only.
  - There is no I/O, checkin or registration in it: those decide what we
    claim to be ("Impersonation").
  - No recorded traffic was used, because none was captured.

## Impersonation

| Route | What we claim | Flag |
|---|---|---|
| (a) Play Services GCM registration | Our own app, our own package and certificate | None. |
| (b) checkin as Chrome, `app=org.chromium.linux` (Beeper's way) | To Google, that we are a Chrome browser. The network is told nothing false. | Flag: Google sees a "Chrome" that is not Chrome. The networks' own Web Push registrations already show Chrome-like identities (`client-identity.md`). |
| (b) `LegacyIID` with the official package, certificate and app id | To Google, that we are the network's app | **Not without the owner.** It is impersonating the network's app. |
| (c) Telegram's sender with Telegram's api_id (Android app) | To Telegram, that we are Telegram for Android's application, as its forks do | **The owner chose it, 2026-12-20.** Telegram asks each client to use its own api_id. Its sessions list now names that application for our Android sessions. |
| Messenger and Instagram Android logins | To Meta, that we are its Android app | **Owner's decision.** It is a new login path and a new client identity, beyond what our clients present today (the web clients). |
| Discord `gcm` device from a web session | A web client with an Android push device | **Owner's decision**, given the account already logged out. |

## Live results on the owner's Pixel 9 Pro XL, 2026-12-21

Play Services 26.40.32, Android 17, Sunup 1.4.0 (the fork). Branch
`t3/android-push-device`.

- **Play Services mints a token for Telegram's sender (760348033671) for
  our package.** Only with an instance id of the older kind as `appid`
  (11 characters, 8 bytes whose first four bits are 0111, as
  FirebaseInstanceId made them) and `cliv` `fiid-21.1.0`. With a Firebase
  installation id (22 characters) it answers `FIS_AUTH_ERROR`: it wants that
  installation's auth token, which only the sender's own project gives.
  Route (a) exists.
- **Telegram refuses the token for the phone's account:**
  `registerDevice` answers `APP_PUSH_APIKEY_MISSING`. The account logged in
  under our own application (705358) before the Android app moved to
  api_id 4. The session keeps the application it logged in with, and ours has
  no FCM key with Telegram. So the switch to api_id 4 helps only an account
  that logs in again in the Android app. That is a new login under
  Telegram for Android's application, which waits for the owner. Until then
  every Telegram account stays on UnifiedPush.
- Before this branch, `set_push_address` saved an FCM token and answered
  "taken" for an account that was not open yet. The refusal then came later
  and only reached the log, which left the account with no push address at
  all. Now an FCM token is registered first, opening the account if it
  must, and saved only once Telegram takes it.
- **api_id 4 does not help either.** The owner logged the account in again
  from its own session at about 02:11 (`cloneLogin`; the first run on a phone,
  from 705358 to 4). The account came back with its chats, and Settings no
  longer offers it, so the session is most likely api_id 4's (the offer is
  also hidden when that check fails). Telegram still answers
  `APP_PUSH_APIKEY_MISSING`, also in a new process. So Telegram seems to have
  no FCM key for api_id 4, and the reason for moving to it is gone.
- **Our own Firebase project instead** (the owner's decision, 2026-12-21;
  AyuGram, exteraGram and NagramX have their own too). Project
  `crm-chat-cb3deb`, sender 770957351588, with the Android app
  `app.crmchat.android`. Telegram's key belongs to the service account
  `telegram-push`, whose only permission is `cloudmessaging.messages.create`
  (role `fcmSend`). FCM accepts it (`validate_only`). It is uploaded at
  my.telegram.org for 705358, and is never committed. The Android app logs in
  as 705358 again, so an account that moved to api_id 4 logs in again once
  more (`cloneLogin`).
- **It works with our own project.** After the key was uploaded and the
  account logged in again as 705358 (`cloneLogin`, 02:51), `registerDevice`
  took the token. With the app's process gone (swiped away, not
  force-stopped) and Sunup stopped, one message from test account a came as
  an FCM push: Play Services started the app for `FcmReceiver`, TDLib read
  the push in 658 ms, and the notification showed the sender and the text.
  The phone was awake and on power. Not tested: delivery in Doze (td#3721
  reports normal priority, so delays) and after a reboot.
- **UnifiedPush:** Sunup had been force-stopped in Settings (00:05:10)
  and stayed stopped, so nothing was listening for pushes. A stopped app
  gets no broadcasts until it is opened, not even the app's registrations.
  Up to 23:03 the app had posted message notifications with the app
  closed. After Sunup is opened, open crm-chat once: that registers every
  account again (`Pushes.sync`).
- `integration/networks/examples/send_one.rs` sends one message from a test
  account for such a check (`telegram b send CHAT TEXT`).

## Live checks wanted (each needs the owner's approval)

1. **Play Services on the phone**, with no network traffic: does the GCM
   `REGISTER` intent hand our app a token for a foreign sender? With the
   setting on, the log says (`CrmChatPush`): "N Telegram account(s) on FCM", or
   "no FCM token". Then try WhatsApp's 293955441834 the same way. This is traffic to Google only. It decides whether route (a)
   exists at all.
2. **Instagram Web Push**, with the code as it is: `push_check register` on
   a test account, one message from the other, the probe listening. It was
   never tried.
3. **WhatsApp:**
   - Pushes: settled, there are none ("WhatsApp Web Push, tested").
   - The background connection on a phone: with the app closed, how soon a
     message shows while the phone is in use, in Doze with and without
     battery limits, after a restart, and what the battery loses in a day.
4. **Telegram,** after 1 works:
   - Start the Android app once with an existing account: does the session
     carry on under api_id 4 (it was made under 705358)?
   - Turn on "Native notifications".
   - Send one message from B with the app closed. TDLib should show it from
     the push.
   - A new login under api_id 4 is a separate question: it is a new login
     path.
5. **Messenger native:** only if the owner accepts a new login path. One
   Messenger Lite Android login of a fresh test account, then a registration,
   then one message in an encrypted chat.
6. **Discord:** read the sender id from the APK, offline. Any registration
   waits for the owner.

## WhatsApp Web Push, tested

2026-12-21, test accounts only, with `push_check`
(`crates/whatsapp/examples/push_check.rs`). Each time A registered a new
address on Mozilla's push service, said `unavailable` and disconnected; then
B sent. **No push came in any run.**

| Step | What was different | Sent by B | Waited | Pushes |
|---|---|---|---|---|
| a | Presence set by hand, `unavailable` before the disconnect | text | 60 s | 0 |
| b | Asked WhatsApp for its push `settings` | – | – | – |
| c | Subscribed with WhatsApp's own server key, as its page does (2 runs) | text | 60 s | 0 |
| c+ | Also `lg`, `lc` and `push_preferences="1"`, over Chrome's TLS | text | 60 s | 0 |
| d | As c+ | text, voice, video | 600 s | 0 |

- **Step b** answers only `webserverkey`, WhatsApp's public key for Web Push.
  It does not say which address is kept, so it cannot show that ours is.
- The registration is answered without an error every time.

What WhatsApp Web's public JavaScript does, compared with us:

- It subscribes with `webserverkey` as `applicationServerKey`. Our app does
  not: `Pushes.kt` passes no key to UnifiedPush. That is where it would go,
  if it proves needed. The key alone changed nothing here.
- Its `config` has `platform`, `endpoint`, `auth`, `p256dh`, `lg` and `lc`.
  Ours now has the same; `lg` and `lc` were missing.
- `push_preferences` is sent only behind a server switch. Bit 1 is for
  messages, bit 2 for calls with the tab closed. So message pushes may be on
  only for some accounts. *Inferred.* We send it in the check only
  (`CRM_CHAT_PUSH_PREFERENCES`).
- `<clear platform="web"/>` takes an address back. We do not send it.

### 2026-12-22: every way tried, no push

The same accounts and `push_check`, with a copy of whatsapp-rust that lets
the connect reason, `passive` and the web fields be chosen. Each time A
registered, said `unavailable` and left; B sent texts; the wait was 45 to
90 s. A push receiver in Chromium 159 (Google's Web Push) got its own test
push in 1 s, so the receiving side works.

| What was different | Texts | Pushes |
|---|---|---|
| Google's Web Push address, as Chrome gives WhatsApp Web, with WhatsApp's key | 1 | 0 |
| An FCM token for WhatsApp's own sender (293955441834), `platform="gcm"` | 8 | 0 |
| The same with B as the receiver | 2 | 0 |
| The same, passive before leaving (`<passive/>`) | 1 | 0 |
| The same, connecting with the reason `PUSH` and the worker's fields | 1 | 0 |
| Web Push, passive, reason `PUSH` | 1 | 0 |
| Web Push with `push_preferences="3"` | 1 | 0 |
| Hours: a2 (A's other session) offline 2 h 14 min with a Google Web Push address, a text about every 25 minutes | 6 | 0 |
| Hours: a2 offline 2 h 30 min with an FCM token, texts every 2 to 25 minutes | about 35 | 0 |

The FCM receiver itself could not be tested with a push of our own (only
WhatsApp may send to that token), so its zeros weigh less than Web Push's.

- **"Accepted" says nothing.** WhatsApp answers a made-up address, made-up
  keys and the token `x` just as it answers real ones. Only a missing field
  gets no answer.
- **The messages do wait at WhatsApp:** at the next connect they are handed
  over as offline messages. The phone gets each at once, so it was online.
- **WhatsApp Web itself most likely gets no pushes on these accounts.** Its
  public script (client revision 1060421151) treats the web push as a
  "background sync", behind server switches
  (`web_background_sync_v2`, `web_pwa_background_sync`). The server names
  none of them for A or B, and their default is off. And where it is on, the
  worker unsubscribes itself after 10 pushes without the page being opened
  (`offline_push_limit`). So it is no message-by-message push even there.

Read together: WhatsApp takes the address and does not push to it, and this
is a decision on its side, not a fault in ours. *Inferred* from the switches;
the direct control (a real WhatsApp Web linked to a test account, its tab
closed) needs that account's phone to scan a code, and was not done. A login
with a phone number as WhatsApp's own Android app was not tried either: it
would take the account from the phone.

**Nothing more is to be tried** (the coordinator's decision, 2026-12-23), unless
WhatsApp's script or answers change.

So WhatsApp no longer promises `push` (`Network::pushes`). The address stays
registered: it costs nothing, and a push would still wake the account.

## WhatsApp in the background

What notifies instead: the app stays connected (`StayConnected.kt`).

- **A foreground service** of the type `remoteMessaging` keeps the process
  alive, with a quiet notification of the lowest importance. The app's listener
  ("Notifications without a push", below) waits in Rust for something to happen
  (`Network::news`, a count that goes up; it takes nothing from the page's
  `updates`) and then shows the chats with a message since the app was last on
  screen (`notifier::unread_since`). Who
  types or is online does not wake it.
- **The account stays `unavailable`**, as with a push, so the phone keeps
  getting its own notifications.
- **An alarm every 15 minutes** looks all the same
  (`setAndAllowWhileIdle`), and starts the service again if Android ended it.
  The phone's start and an app update do so too.
- **Doze** cuts the network off for an app with battery limits. The app asks
  once, with Android's own question, to run without them. Refused, messages
  come at once while the phone is in use, and at the alarms while it sleeps.
- **Another network** (Wi-Fi to mobile data) makes the account dial again at
  once.
- **A setting,** "Stay connected to WhatsApp", on by default and shown only in
  the Android app. Off, only the alarm is left.

In the trait this is the capability `news` (`Network::has_news`). Its scenarios
(`scenarios/closed-app.feature`) ask a live account what the service asks it.

## Notifications without a push

While the app's process lives and the app is not on screen, a message that
comes over an account's own connection makes its notification by itself, on
every network (`LiveNotices.kt`). `notifier::heard` waits for all networks at
once (`Network::news`); the network that had something is asked for the chats
with a message since the person last had them.

- **Once only.** The same message may come as a push too, before or after. One
  network is asked and shown at a time (`Notices.turn`), and the newest message
  each notification sounded for is kept over the app's processes
  (`Sounded.kt`).
- **How long.** Android stops a process with nothing to do: on the Pixel
  (GrapheneOS, Android 17) about 70 s after the app was left. Then only a push
  or a kept connection helps.
- **Telegram holds some back.** TDLib waits up to 30 s with a notification
  while the account is online in another app, and says so
  (`updateHavePendingNotifications`). The app stays up until nothing is held
  back, 45 s at most. Before 2026-12-27 it stopped after a second and such a
  message was lost: seen once, with the official Telegram app on the same phone.
- **An answer from a notification.** Since Android 15 the system keeps a
  notification that was answered from, whoever cancels it, until the app has
  posted it again (`notification_cancel_prevented`). `Notices.answered` does.

## Messenger in the background

Encrypted chats, which most are, get no push with a cookie login. Seen on
2026-12-27 as well: the address was registered on both ways, the distributor
was connected, and two texts to an encrypted chat brought nothing. The setting
"Stay connected to Messenger" keeps the app connected as WhatsApp's does, with
the same service, one notification for both, and the same alarm. It is off by
default: then nothing looks for these messages while the app is closed. The
Messenger Android login with FCM was not chosen.

Not measured: what the kept connection costs in battery, and whether Meta sends
pushes for plain chats while it stands. A message that comes both ways shows
once.

The desktop app stays connected in the tray as it is. That a new message shows
as a notification there is an item of its own (`telegram-gaps.md`, 1), for
every network.

### Measured

2026-12-23, live between the test accounts, on a computer: the client and the
calls are the service's own (`news`, 0.3 s for the events to settle, then
`notices`), but there was no phone, no Doze and no Kotlin.

| Case | Messages | From B's send until A shows it | Not shown |
|---|---|---|---|
| Connected, in two runs of 40 and 24 minutes | 22 | 0.33 to 0.72 s, median 0.36 s | 0 |
| The connection cut just before the send | 5 | 5.8 to 6.7 s | 0 |

- **The whole process stopped** (SIGSTOP) while B sent, once each for 3, 8, 20
  and 30 minutes: the message was there 1.5 to 2.2 s after it went on. So
  what comes while a phone sleeps shows when the phone lets the app run.
- **The six scenarios** of `closed-app.feature` pass live: 0.36 to 0.91 s
  connected, 5.7 s after a lost network.

Not proven: anything on a phone. That is how long Android really leaves the
service alone, Doze with and without battery limits, a restart, the battery,
and a connection of many hours.

## Sources

- mautrix-meta:
  - PR [#351](https://github.com/mautrix/meta/pull/351) (merged 2026-09-15),
    [#361](https://github.com/mautrix/meta/pull/361),
    [#467](https://github.com/mautrix/meta/pull/467),
    [#607](https://github.com/mautrix/meta/pull/607),
    [#713](https://github.com/mautrix/meta/pull/713).
  - `pkg/connector/push.go`, `pkg/messagix/nativepush.go`,
    `pkg/messagix/pushcrypto/native.go`, `pkg/igconnector/push.go`.
  - Local excerpts in `/var/cache/cargo/re/mautrix-meta/`, read as reference
    only (AGPL; nothing copied).
- [beeper/push-receiver](https://github.com/beeper/push-receiver):
  `checkin.go`, `gcm.go`, `legacy_iid.go`, PRs #4 and #5.
  [mautrix/go](https://github.com/mautrix/go) `bridgev2/networkinterface.go`
  (`PushConfig`, `FCMPushConfig{SenderID, LegacyIID}`), PR #581.
- whatsmeow `push.go` (`FCMPushConfig`, `WebPushConfig`,
  `RegisterForPushNotifications`); mautrix-whatsapp
  `pkg/connector/client.go`.
- TDLib `td_api.tl` and `NotificationManager.cpp`;
  [core.telegram.org/api/push-updates](https://core.telegram.org/api/push-updates);
  Telegram-Android `google-services.json`; mautrix-telegram
  `pkg/connector/push.go`.
- [Discord userdoccers, push notifications](https://discord-userdoccers.pages.dev/topics/push-notifications).
- Chromium `google_apis/gcm/protocol/mcs.proto`, `base/mcs_util.h`,
  `engine/connection_handler_impl.cc`.
- Firebase: [error codes](https://firebase.google.com/docs/cloud-messaging/error-codes),
  [tokens to FIDs](https://firebase.google.com/docs/cloud-messaging/migrate/tokens-to-fids),
  firebase-android-sdk [#2778](https://github.com/firebase/firebase-android-sdk/issues/2778)
  and [#4053](https://github.com/firebase/firebase-android-sdk/issues/4053).
- [ntfy FAQ](https://docs.ntfy.sh/faq/) for battery.
