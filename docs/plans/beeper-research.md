# What Beeper's apps do, and what we should take from them

Status: research of 2026-12-21, branch `t3/beeper-research`. No code was changed. Static reading only: neither app was run, no account was made, and nothing was sent to a chat network. **The Android app could not be examined** (see "What was examined").

## Read this first: Beeper's terms

Beeper's terms forbid what part of this research did. [Beeper Terms of Use](https://www.beeper.com/terms), "Last updated July 16, 2025", section 3:

> You also may not … (iii) attempt to decipher, decompile, disassemble, or reverse-engineer any of the software comprising or in any way making up a part of Beeper.

[Automattic's terms](https://automattic.com/tos/), which Beeper's incorporate, say the same, except for technology "that is not open source".

- The Linux app was unpacked, its JavaScript searched, and a few functions of its native library disassembled. Those findings are marked **package**. They are what the owner should judge.
- Most findings come from Beeper's public bridge code and are marked **code**. They do not depend on unpacking.
- Nothing here is copied code. The bridges are AGPL-3.0, whatsmeow is MPL-2.0, `beeper/push-receiver` has no licence, and the apps are proprietary.

## Why

The owner's accounts should work through our client as they do through the networks' own apps. Beeper does this for many people, so its choices show what holds up: how it stays logged in, how it presents itself, and how a message reaches a sleeping phone.

Challenges stay as in `client-identity.md`: we show the person the network's own page and never solve it.

## Short answers

1. **Where networks run:** on the device for most networks now, with Beeper's cloud as the other choice.
2. **Identity:** web clients with Chrome's TLS for Meta, Discord and WhatsApp; Android app identities for some Meta logins; its own application for Telegram.
3. **Staying logged in:** few full reloads, saved positions, one device identity kept across logins, and a stop when the network warns.
4. **Android push:** for every network but Telegram, a relay on Beeper's server receives the network's push and wakes the app. The phone does not mint the networks' tokens itself (inferred).
5. **Desktop:** closing the window hides it. The connections stay up and make the notifications.
6. **For us, first:** stop announcing WhatsApp as online on every connect. Our own library does that by default.

## What was examined

Marks used below:

- **code**: read in public source.
- **package**: seen in the Linux app's files.
- **docs**: Beeper's help pages or changelog.
- **inferred**: reasoned, not read.

| What | Version | Notes |
|---|---|---|
| Beeper Desktop, Linux x86_64 | 4.3.446, built 2026-12-17 | AppImage from Beeper's own download host. SHA-256 `140fb9516e9bb86f2eb3dce748aed216828d0d0d50133d3b7718a7d145223684`. No published hash was found to compare it with. |
| Its native library, `@beeper/beeper-client-sdk` | built 2026-12-17, Go 1.27.4 | Holds the networks. The bridges in it are dated 2026-12-09 to 12-15. |
| Beeper for Android | **none** (latest is 4.70.2, 2026-12-20) | Beeper links only to Google Play. The mirrors refused automated downloads or put a bot check in front, which I did not work around. With no file and no second source for its certificate, I stopped there, as the brief says. |
| [mautrix/whatsapp](https://github.com/mautrix/whatsapp) | `1f61c97`, 2026-12-17 | |
| [mautrix/meta](https://github.com/mautrix/meta) | `3fd0a30`, 2026-12-17 | Messenger and Instagram |
| [mautrix/discord](https://github.com/mautrix/discord), branch `megadiscord` | 2026-12-17 | The rewrite the app embeds |
| [mautrix/telegram](https://github.com/mautrix/telegram) | `8d9b9592`, 2026-12-20 | |
| [mautrix/go](https://github.com/mautrix/go) | `9bdcebb`, 2026-12-19 | |
| [tulir/whatsmeow](https://github.com/tulir/whatsmeow) | `6986d87`, 2026-12-16 | |
| [beeper/push-receiver](https://github.com/beeper/push-receiver) | `ec98f48`, 2026-12-04 | |
| [beeper/bridge-manager](https://github.com/beeper/bridge-manager) | `730db75`, 2026-12-03 | Settings for people who host bridges themselves |

What is said about Android comes from the bridge code, the desktop build of the shared library, the help pages and the changelog. That the phone app uses the same library is inferred: it links Go's mobile package and has an `android` push type.

Downloads are under `/var/cache/cargo/re/beeper/`, outside git.

## 1. Where the networks run

- **On the device (docs):** WhatsApp, Instagram, Messenger, Signal, Telegram, LinkedIn, X, Google Voice and others. The account's session stays there, and messages go straight to the network ([help page](https://help.beeper.com/en_US/troubleshooting/beeper-on-device-vs-beeper-cloud-what-goes-to-beeper-servers)).
- **In Beeper's cloud (docs):** the same networks as a choice, plus some that page lists as cloud only.
- **Discord:** the help page says cloud only, but the app embeds the Discord bridge (package) and the changelog names "On-device Discord" (docs). The help page is probably out of date.
- **TikTok:** not offered. No TikTok code is in the app (package).
- On-device needs "unrestricted battery and data access because the app handles everything directly" (docs).

For us: we already run everything on the device. What Beeper keeps on a server is the push relay (section 4).

## 2. Identity per network

| Network | Beeper | Ours |
|---|---|---|
| WhatsApp | Web companion through whatsmeow: platform `WEB`, `WEB_BROWSER`, OS version `0.1`. Web version read once per process and kept, with a fallback if the fetch fails (code). | Web companion, "Linux" and Chrome. Version read daily; the connect fails if the read fails. OS version `0.1.0`. |
| Messenger | Web cookies as Chrome 157 on Linux, or the Messenger Android or iOS app's login (code). | Web cookies only. |
| Instagram | Web as Chrome, or the Instagram Android app 454 on a Pixel 8 Pro (code). | Web only. |
| Telegram | Its own library (gotd), with device name "Beeper" (package) and an application id set by the app. | TDLib with our own application id. |
| Discord | Web client, Chrome on Windows 10. Build number read from Discord's page. Capabilities 1767421. Sends a launch signature and `is_fast_connect` (code). | Web client. Build number read daily. Capabilities 2047; no launch signature. |
| TikTok | Not offered. | Web client. |

- **TLS (code):** Meta and Discord connections copy Chrome's TLS and HTTP/2 through uTLS, WebSockets included. Ours is done on `t3/chrome-tls-boringssl`, not merged here.
- **Versions (code):** WhatsApp's and Discord's are read at run time. Meta's Chrome and app versions are constants that people update by hand.
- **Telegram's application id (package):** it is stored encrypted in the app. I did not decrypt it, so "its own pair" is inferred. The bridge has no built-in pair, and the Telegram push goes to Beeper's own app, which needs its own application.
- **WhatsApp's device name (package):** the caller passes it in, and I did not trace the value. "Beeper Desktop (Linux)" is in the app, but only for its Matrix sessions.

### Is an openly named client flagged more?

No evidence either way.

- Beeper's self-hosting template calls the device "Beeper (self-hosted)" with browser `unknown`, and the bridge's default is also an open name (code). Beeper would hardly ship that if it got accounts banned, but that is inference.
- The reports blame behaviour. The bridge's docs say using it alone "shouldn't cause any bans", and name emulators, VoIP numbers, new accounts and messages to strangers as what adds risk ([docs](https://docs.mau.fi/bridges/go/whatsapp/authentication.html)).
- Some reporters say idle accounts were warned too ([whatsmeow #810](https://github.com/tulir/whatsmeow/issues/810)). None of the threads I read ties a warning to the device name.

Keep "Linux" and Chrome. Changing it needs a new link, for no known gain.

### Invented usage data

The app fills a hook in the WhatsApp bridge with a client that sends WhatsApp's usage statistics, including a made-up screen size and a Chrome-on-Mac profile (package; the hook is in the public code). **We should not do this.** `client-identity.md` already rules out made-up usage data, and nothing shows that it helps.

## 3. Staying logged in

### The settings, and what the app really uses

The bridge-manager templates are for self-hosting. The app sets its own values, read from its setup functions (package). They differ:

| Setting | Template | Desktop app |
|---|---|---|
| Meta: least time between full reconnects | 1 h | **25 min** |
| Meta: periodic full refresh | 20 h | **12 h** |
| Messenger: keep connection state | no | **yes** |
| Instagram: keep connection state | yes | yes |
| Messenger: older chats | all, 2 s apart | all, 2 s apart |
| Instagram: older chats | none | **all** |
| WhatsApp: always send active delivery receipts | no | **yes** |
| WhatsApp: history asked for at link | 1825 days, 512 MB | the same |
| Telegram: chats synced | limited | **no limit** |

The periodic refresh is shortened by a random amount, up to 10 % (code).

### Messenger and Instagram

**A "full reconnect"** drops the sockets, deletes the saved position, loads the messages page again and connects anew (code). It is what follows a page that asks for a reload, an unauthorized socket or a failed push registration. If the last one was too recent, Beeper does not do another. An ordinary drop reuses the saved position and loads no chat list.

| Case | Beeper | Our Messenger | Our Instagram |
|---|---|---|---|
| Socket drops | Reconnect from the saved position | New client from scratch (`keep_open`, `crates/messenger/src/page.rs`) | New client, whole chat list again: up to 10 pages, 500 chats |
| Network changed | Reconnect | Sockets closed, then a new client at once | Same client, first page only |
| Wait between tries | 2ⁿ s, up to 10 tries; Messenger at most 1 h apart | 5 s to 5 min, no end | 5 s to 5 min, no end |
| Limit on full reloads | One per 25 min | None | None |
| Older chats | Once, in the background, 2 s apart, position saved | Not checked | Again at every full connect |

So our Instagram client does its most expensive read exactly when the connection is unstable. This is the clearest traffic difference from Beeper and from the web page.

Also in the code:

- **One device per person.** A new device identity per login attempt brought captchas and "We prevented a login" ([#600](https://github.com/mautrix/meta/pull/600)). Beeper now keeps the Messenger installation ids. For Instagram web it keeps the cookies `mid`, `ig_did` and `datr` for the next login ([#748](https://github.com/mautrix/meta/pull/748)).
- **An unauthorized socket is not a logout yet.** The page often loads with the same cookies, so Beeper tries one full reconnect first ([#565](https://github.com/mautrix/meta/pull/565)). Only a refusal from the page itself ends the login.
- **Checkpoints.** Beeper stops, gives the person a link, and looks again after 5 minutes, doubling to at most 20 hours (Instagram). At login, a Messenger checkpoint opens in a web view ([#813](https://github.com/mautrix/meta/pull/813)). Some Instagram challenge pages stay blank there, so the person is sent to the Instagram app instead ([#761](https://github.com/mautrix/meta/pull/761)). Captchas are shown to the person.
- **Attestation.** The Android login sends a device attestation made by the bridge ([#604](https://github.com/mautrix/meta/pull/604)). Do not copy this: it claims a device that is not there.
- **Proxy.** `proxy_messenger_lite` and `proxy_other` only choose which traffic uses a proxy that someone configured; with none set, nothing is proxied. They suit bridges hosted in a data centre. We connect from the owner's own address and need none.

### WhatsApp (code)

- **Presence:** Beeper sends "unavailable" after connecting, and "available" only while the person is looking at a chat. Its changelog has the bug this avoids: the phone's own WhatsApp stopped notifying while Beeper was in the background.
- **Ours announced "available" on every connect,** also on a push wake-up and in ghost mode, because `whatsapp-rust` does so unless `PresencePolicy::Manual` is set. **Fixed on 2026-12-21:** `client-identity.md`, "WhatsApp presence".
- **Reconnect:** 2 s more after each failure. No retry when another client took the session or the version is too old. A temporary ban stops it.
- **Limits:** a "reach-out timelock" is kept with its end time and shown. A phone offline for 12 days gets a warning, before WhatsApp unlinks devices at 14.
- **Receipts:** with active receipts always on, senders see two ticks when only Beeper got the message. WhatsApp Web sends that only in the foreground. Keep to WhatsApp Web's way.

### Discord (code)

- **It watches the account's standing:** required actions, unread system messages, quarantine, the spammer flag. On a required action or an unread system message it stops all activity and asks the person to open Discord. We have no such check: only close code 4004 or a 401 stops us.
- **No messages to strangers** by default. Replies to message requests are allowed.
- **Reconnect** waits a random time, growing to 5 minutes. Our gateway doubles from 1 s to 30 s with no randomness (`crates/discord/src/gateway.rs`).
- A new token that Discord sends in `READY` is saved. I did not check whether ours is.

### Telegram (code)

- Ping every 30 s, reconnect waits up to 1 minute. A dropped connection reuses its key instead of making a new one.
- TDLib handles this for us. Nothing to change.

## 4. Push on Android

### How it works

`mautrix/go` has a push setting per network. One value, `Native`, is described as "delivered directly to the app without the use of a push relay". Only Telegram uses it (code). For the others the app logs "failed to register with hungry push relay", where "hungry" is Beeper's own server, hungryserv (package).

1. The app asks Beeper's server for a push address for the network's sender id or web push key.
2. It registers that address with the network, over its own connection.
3. The network pushes to Beeper's server, which forwards it to the app's own Firebase token.
4. The app wakes, connects that one account for a few seconds, then disconnects.

Steps 2 and 4 are in the code. Steps 1 and 3 are **inferred** from the log texts and from `push-receiver`, which holds Google connections as Chrome.

This corrects `android-native-push.md`, which reads as if that Google connection ran on the phone. The app holds only small parts of `push-receiver`, so the connection seems to be on the server.

| Network | Address registered (code) | What the push does | Ours |
|---|---|---|---|
| Telegram | FCM token of Beeper's own Firebase project | Decrypted and shown at once; then up to 10 s of catch-up in that chat | The same through TDLib. Our own Firebase project is on another branch (`44663ce`). |
| WhatsApp | `gcm` for sender 293955441834, or `web` | Wake-up only. The text comes from the connection. | `web` through Sunup. Nothing arrived in the live test. |
| Messenger | Web push for cookie logins; FCM for Android logins | Decrypted for the message id, then a connection of about 10 s | Web push. Nothing for encrypted chats. |
| Instagram | Web push; FCM for Android logins | Decrypted for the message id, then up to 15 s | Web push, shown at once. Not tested live. |
| Discord | None in the bridge | n/a | None |

**After waking, Beeper checks that the pushed message arrived** (Messenger and Instagram), and asks for that chat if it did not. For Instagram it also notices a dead web push: messages come, but no push for 72 hours. We could register again in that case.

**WhatsApp's wake-up, exactly (code):**

- Connect with the connect reason `PUSH`, not "user activated".
- Use the saved web version instead of fetching it first.
- Wait until WhatsApp says the waiting messages are delivered.
- If the push has a `pn` value, send it to WhatsApp and return the `cat` token from the answer.
- Disconnect.

**Not known without the Android app:** which service or worker it uses, its push priority, and how it handles Doze. The help page only asks for unrestricted battery use.

### Recommendation for WhatsApp push

**Tried on 2026-12-21:** steps 1 to 4 are done on test accounts, and Web Push stays silent. The results and what is left are in `android-native-push.md`, "WhatsApp Web Push, tested". Step 2 cannot show what WhatsApp stored: `settings` answers only with WhatsApp's public key. Before step 6, check whether a real WhatsApp Web gets pushes on a test account.

Stay on Web Push and find out why it is silent before adding anything new. It fits what we claim to be, a web companion. Beeper lists both types for WhatsApp, but nothing I read shows its Web Push delivering for WhatsApp.

1. **Set presence to manual** (`PresencePolicy::Manual`) and send "available" only when the app is visible. While an account is announced as online, WhatsApp may see no reason to push. It was not the cause of the silence: with it fixed, nothing came either.
2. **Ask WhatsApp what it stored.** The same namespace takes a `settings` query (`GetServerPushNotificationConfig` in whatsmeow). It answers only with the server's public key.
3. **Test again** on a test account, really disconnected, with Sunup running. On 2026-12-21 Sunup turned out to have been force-stopped on the owner's phone.
4. **Try WhatsApp Web's public key.** A browser subscribes with it; we do not. Whether WhatsApp checks this is unknown, and the distributor must support it.
5. **Connect on a push as Beeper does,** in the five steps above. `whatsapp-rust` 0.8 always sends "user activated", so the reason needs a change in that library.
6. **Only if Web Push stays silent:** one `gcm` registration on a test account with a token from Play Services for sender 293955441834. Play Services already gave our app a token for Telegram's foreign sender, so this may work. It makes a web companion register an Android push, which is why it comes last.

Do not build a relay server, a Google connection of our own, or registration under WhatsApp's package name.

## 5. Desktop notifications

- Closing the main window hides it, unless "quit on close" is set. On Linux there is a tray icon, with an unread version (package).
- Notifications come from the live connections in the same process, sent to the desktop's notification service over D-Bus (package). I found no web push in the desktop app.
- After the computer wakes, the app tells the networks that the connection changed (package).
- There is a setting to open at login (package).

Ours: `desktop/src` has no tray and nothing that keeps the app running once its window is closed, so notifications stop there. Beeper's way needs no server and no new identity.

## 6. Beeper and us, per network

| Network | Beeper does better | We do as well or better |
|---|---|---|
| WhatsApp | Presence, connect reason on a push, timelock and offline-phone warnings | No invented statistics; receipts as WhatsApp Web |
| Messenger | Saved position, limit on full reloads, one retry before "logged out" | No claimed app or attestation |
| Instagram | Saved position, chats read once, checkpoint back-off | A push is shown at once from its text |
| Telegram | Nothing we need | TDLib; our own application and Firebase project |
| Discord | Account standing, no messages to strangers, current capabilities | No password login of our own |
| TikTok | Not offered | We have it |

## What to adopt, ranked

"Risk" is the risk to the accounts of making the change.

| # | What | Benefit | Effort | Risk | Changes in our plans |
|---|---|---|---|---|---|
| 1 (done) | WhatsApp: manual presence, "available" only when the app is visible | The phone keeps notifying; the account is not shown online at each wake-up; ghost mode holds | Small | Lowers it | `client-identity.md`, "WhatsApp presence" |
| 2 | Instagram: read the first page on a reconnect, older chats once, slowly, with the position saved | Up to 10 list requests fewer per reconnect | Medium | Lowers it | `client-identity.md`, "Instagram's chat list at a connect": answers that open question. |
| 3 | WhatsApp: the push steps above | Decides whether WhatsApp needs FCM at all | Small to medium; the connect reason needs a library change | Low | `android-native-push.md`, live check 3 |
| 4 | Discord: stop on a required action or system message and send the person to Discord; ask before a first message to a stranger | Avoids making a warning worse | Medium | Lowers it | `client-identity.md`, Discord: new |
| 5 | Meta: a least time between full reloads, and one full retry before "logged out" | Fewer page loads when unstable; fewer false logouts | Small | Lowers it | `client-identity.md`, Messenger and Instagram: new |
| 6 | Meta: stop on a checkpoint, show the page, look again after 5 min, doubling to 20 h | No hammering of a locked account | Medium | Lowers it | The rule on challenges in `client-identity.md` |
| 7 | Merge Chrome's TLS | Headers and TLS agree | Done on its branch | Lowers it | "TLS fingerprint" under "What needs the owner" |
| 8 (done) | Desktop: hide on close, tray icon, open at login | Notifications with the window closed | Medium | None | `web-push.md` or a new desktop plan |
| 9 (done, for "Log in again") | Meta: keep `datr`, `mid` and `ig_did` for the next login of the same person | A new login is not a new browser | Small to medium | Lowers it | `client-identity.md`, logins |
| 10 | After a push, check that its message arrived; register Instagram's push again when it goes quiet | Fewer missed notifications | Medium | Low | `android.md`, "Notifications" |
| 11 (waits spread; capabilities open) | Discord: current capabilities, and random reconnect waits up to 5 min | Closer to the web client | Medium: the new `READY` format must be read | Low if tested | Already a gap in `client-identity.md` |
| 12 (done) | WhatsApp: show the timelock's end, and warn at 12 days with the phone offline | The person knows why something stopped | Small | None | New |

What became of 4, 8, 9, 11 and 12: `reminders-and-limits.md`.

**Do not adopt:**

- made-up usage statistics
- app attestation, or password logins that claim to be the network's app
- importing sessions from the person's browser, which the desktop app offers
- the push mode that claims another app's package and certificate
- always-active WhatsApp receipts

## What needs the owner

- **The terms above:** whether to use the findings marked "package". The top three items of the list rest on public code and our own code, not on unpacking.
- **WhatsApp Web as a control:** a real WhatsApp Web login on a test account, to see whether WhatsApp sends it any push.
- **The library change** for the connect reason: a fork of `whatsapp-rust`, or a request upstream.
- **Android:** if the owner has Beeper installed from Google Play, its APK copied from the phone would settle the open questions. Its certificate would still need a second source.
- **Desktop:** whether closing the window should hide the app or quit it by default.

## What could not be found out

- Anything specific to the Android app: services, push priority, Doze, permissions.
- What the push relay does on Beeper's server. That code is not public.
- The device name the app gives WhatsApp.
- What Beeper's cloud uses for the settings in section 3.
- How often Beeper's users are warned, logged out or banned. The public issues are single reports, not rates.
- Why our WhatsApp Web Push got nothing. Live tests ruled out presence, the server key, the language fields, the message kind and a wait of 10 minutes.
- Whether WhatsApp delivers to a Play Services token made for our package.
