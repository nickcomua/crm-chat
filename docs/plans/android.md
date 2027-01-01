# Android shell

The Android shell is the desktop shell's Tauri app built for Android. It opens
the same page in Android's WebView, and Telegram runs natively: the same
Tauri commands (`desktop/src/lib.rs`) call `crates/telegram` linked against
TDLib built for Android. No wasm is involved.

    nix build .#android --accept-flake-config     # result/crm-chat-unsigned.apk
    nix run .#android-install --accept-flake-config

One universal APK holds arm64-v8a (phones) and x86_64 (Waydroid, the
emulator). Google ships the NDK and the SDK build tools for x86_64 hosts, so
that is where the Android outputs live; aarch64-linux has `.#android` alone,
built differently ("On an aarch64 host" below). The application id is
`app.crmchat.android` (`desktop/tauri.android.conf.json` overrides the desktop
identifier). Android 7.0 (API 24) is the oldest supported release; the app
targets API 37.

## Build

Everything is a pure flake output, cached like the rest:

- `nix/android-sdk.nix`: the SDK, NDK 29 and Google's CMake from nixpkgs'
  `androidenv`. The SDK is unfree and licence-gated, so `flake.nix` imports
  nixpkgs a second time with `android_sdk.accept_license` and `allowUnfree`
  for the SDK alone.
- `nix/boringssl.nix`, `nix/tdlib-android.nix`: BoringSSL as static
  libraries and TDLib's JSON interface as `libtdjson.so`, one per ABI, built
  the way TDLib's `example/android` scripts build them (static TLS library
  and libc++, 16 KB pages). The Rust side (btls-sys) links the same BoringSSL
  build for its target; `docs/plans/client-identity.md` has why. TDLib's generators run in a native configure first.
  The cross build uses the SDK's CMake: nixpkgs' CMake drops `/usr` from its
  search prefixes, so it cannot find the NDK sysroot's zlib. `.#tdlibAndroid`
  lays them out as `<abi>/libtdjson.so`.
- `third_party/tdlib-rs` links `libtdjson.so` from `TDLIB_ANDROID_DIR/<abi>`
  on Android.
- `nix/android-app.nix`: crane builds `desktop/`'s library for each Rust
  Android target with the NDK's clang, embedding the website build without
  the browser's wasm TDLib. That build also captures what Tauri's and wry's
  build scripts generate for Gradle: the Kotlin glue, `proguard-tauri.pro`,
  `tauri.build.gradle.kts`, and Tauri's Android library. Gradle then builds
  `desktop/gen/android` (flavour `universal`) with the libraries and
  `libtdjson.so` in `jniLibs`, skipping the Tauri CLI's Rust tasks.

`desktop/gen/android` is the project `cargo tauri android init` generated,
committed as Tauri recommends. Changes from the generated files:
`MainActivity.kt` (window insets, WebView debugging in the test build, and
the rest below), `RenderGuard.kt` (a dead renderer, below), the
microphone permissions in `AndroidManifest.xml`, and the debug build's
`.test` application id suffix.

### On an aarch64 host

`nix build .#android` on aarch64-linux builds the unsigned release APK for
arm64-v8a only (`nix/android-arm.nix`). rustc, the page, Java and Gradle run
natively. For Google's x86_64 programs:

- The C compiler and linker are nixpkgs' clang and lld (the NDK's clang major
  version, 21 for NDK 29), under the NDK's names. The sysroot and the Android
  runtime libraries come from the NDK, the compiler's headers from nixpkgs'
  clang: the NDK's fit only its own build. `llvm-ar` and `llvm-strip` are
  nixpkgs'.
- aapt2 is the SDK's x86_64 binary run by `qemu-x86_64` through x86_64
  glibc's loader (no binfmt needed), with glibc and libgcc_s from
  x86_64-linux's nixpkgs, which `cache.nixos.org` has.
- TDLib is x86_64-linux's `.#tdlibAndroid`, downloaded from the binary cache:
  building it needs the NDK's CMake and clang. If the cache lacks it, the
  build stops with a platform mismatch; build `.#tdlibAndroid` on an x86_64
  machine first.

When the NDK moves to a new clang major version, move `llvmPackages_21` in
`nix/android-arm.nix` with it.

Built once so far, on 2026-12-16. Its steps add up to about 25 minutes with
`--cores 6` on an 8-core machine that already had the SDK and Gradle's
downloads; 8 of them are the Rust dependencies, which Nix keeps. The APK has the right application
id, both native libraries for arm64, and 16 KB alignment for the libraries'
segments and their place in the APK. Not tried: running that APK on a device,
the debuggable test build, and x86_64 as a second ABI. `android-sign` and
`android-install` are still x86_64-linux only, so signing happens there.

Gradle's downloads are pinned in `nix/android-gradle-deps.json` by nixpkgs'
mitm-cache, recorded from a real run of both APK builds. After changing a
Gradle file or a dependency, regenerate it from the repository root:

    nix build .#android.mitmCache.updateScript --accept-flake-config && ./result

## Signing and installing

`.#android` is unsigned. `nix run .#android-install` aligns it, signs it with
a key it creates on first use at
`$XDG_DATA_HOME/crm-chat/android-signing.p12`, and installs it with adb
(`ANDROID_SERIAL` picks the device). Android accepts an update only from the
same key, so keep that file; anyone holding it can sign an update that
replaces the app and reads its Telegram session. The key is not in the
repository or the Nix store.

`nix run .#android-sign -- KEYSTORE UNSIGNED-APK SIGNED-APK` does the signing
alone and prints the certificate's digests. It needs only the SDK build tools,
not the whole SDK.

## Releases

Every push to `main` is a GitHub release, `build-N`, where N counts `main`'s
own pushes and merges (`git rev-list --count --first-parent`). The `check`
job keeps the unsigned APK it built; the `release` job signs it with
`android-sign` and publishes `crm-chat-build-N.apk`. The release title
matches the app menu's Build line (version, commit, date), and the notes give
the APK's and the signing certificate's SHA-256 above GitHub's list of merged
pull requests.

The key is the release environment's `ANDROID_SIGNING_P12` secret: the
keystore above in base64. Only `main` may deploy to that environment, so a
workflow on another branch cannot read it. The releases and the user's own
`android-install` builds share this key, so either installs over the other.
To replace the secret:

    base64 -w0 ~/.local/share/crm-chat/android-signing.p12 |
      gh secret set ANDROID_SIGNING_P12 --env release --repo nickcomua/crm-chat

Every release has the version code of version 0.1.0 (1000). Android
installs a build with the same version code as an update, so builds can also
go back to an older one.

## Data

TDLib keeps one database directory per account in the app's data directory,
`/data/user/0/app.crmchat.android/tdlib/<account-id>` (Tauri's app data
directory on Android is the app's own). Uninstalling the app removes it.

## Window

Android draws apps edge to edge (enforced from Android 15 for this target),
and the page has no safe-area layout. `MainActivity.kt` pads the web view by
the system bars, the display cutout and the keyboard, so the page sits
between the bars and the composer stays above the keyboard.

## Testing

`.#android.debuggable` is the test build: debuggable, installed as
`app.crmchat.android.test` beside the app, with WebView debugging on. The
release app never enables WebView debugging. The integration scenarios drive
it as the `android` shell (`integration/driver.mjs`), over the WebView's
DevTools socket through `adb forward`. Opening and closing the
shell clears the test app's data; the release app is not touched.

This build and `.#android.inspectable` (the app itself, debuggable, for the
owner's phone) have Effect UI's inspector in their page. Open
`chrome://inspect` with the phone on adb and call
`crmChatInspector.call('get_state', { instance: 0, path: ['model'] })` in its
console (`crmChatInspector.tools()` lists the rest). It listens on nothing: it
is reached only through the WebView's DevTools socket, which takes connections
from adb's shell, root and the app itself, not from other apps. It shows the
chats of the accounts in it, so put the normal build back afterwards.

    CRM_CHAT_SHELLS=android nix run .#integration-test-login --accept-flake-config
    CRM_CHAT_SHELLS=android nix run .#integration-test-media --accept-flake-config
    CRM_CHAT_SHELLS=android nix run .#integration-test-features --accept-flake-config

The scenario apps sign and install the test build first. They need one
device on adb: a phone, or Waydroid (`waydroid show-full-ui`, then
`adb connect <ip>:5555` with the address `waydroid status` prints).

## Back

The phone's Back goes to the page first. `MainActivity.kt` dispatches a
cancelable `crm:back` event on the document; the page closes the topmost
thing open, as a tap on its own control would (`backMessage` in
`web/src/main.ts`): the login card's Cancel, the media viewer, a dialog
(delete, forward, a sticker pack), a menu, settings, a voice recording, the
emoji and sticker panel, a selection, an edit or a reply, the header's search
or call bar, the open chat, the chat search, then the Archive. It cancels the
event when it closed something.
Otherwise Back does what it does in any app: Android 12 and later move the
app to the background, keeping its page. The login scenario checks both on a
device.

## In the background

The app's WebView keeps the page "visible" while the app is in the
background: `visibilitychange` never fires. `MainActivity.kt` therefore
tells the page itself, with a `crm:app` event on the document (false in
`onStop`, true in `onStart`; `APP_EVENT` in `web/src/main.ts`), which the
page treats as its visibility. The account is offline while the app is
away, and when the app is back after 10 s or more the page has TDLib reopen
its connections ("Dead connections" in `messaging-features.md`).

### Sharing a live location

`LiveShareService.kt` is a foreground service of type `location`. The page
starts it (`CrmAndroid.shareLocation`) after the person tapped a time in
the location picker and allowed the location, never by itself. It holds a
notification with Stop, moves the account's live locations through
`desktop/src/live_share.rs`, and ends when the last one's time ends, when
it is stopped here or on another device, and at logout. It asks for no
"all the time" location permission: a foreground service started while the
app is open may go on reading the position. It is not started again after a
reboot or after Android kills it; the live location then stays where it
last was until its time ends.

### Contacts

"From the phone…" opens the system's contact picker (`ContactPick.kt`),
which hands over only the number that is tapped, so the app has no contacts
permission. Save opens the system's own form, filled in.

## Touch

A swipe right on the open chat goes back to the chat list, and a swipe left
on a message replies to it, as in Telegram's app (`web/src/gestures.ts`: the
pane or the message follows the finger and springs back if the swipe was
short). A long press opens a message's or a chat's menu: the WebView sends
`contextmenu` for it.

## Logging in to Messenger, Instagram and TikTok

Their login is the network's own page. The desktop app shows it in a second
webview window and reads that window's cookies; Tauri answers no cookies on
Android, so `LoginPlugin.kt` shows it in a WebView of the app's own, in a
dialog over the page. `desktop/src/login_window.rs` is the same window to the
three login modules on both. It is a Tauri plugin only so that Rust can call
Kotlin: no capability names it, so the page cannot.

- The WebView has none of the app's bridges and goes to the network's sites
  only. The dialog shows the site's host above the page.
- It has a WebView profile of its own, so its cookies and storage are not the
  app page's or another login's. Android cannot delete a profile the running
  app has used: a closed login's is emptied at once and deleted at the next
  start. A WebView without profiles is told to update.
- It asks for the desktop site, as Chrome's "Desktop site" does: the clients
  speak the desktop site's protocols with the identity the login had.
- Another site's frame in the page, as a captcha's, loads and keeps its
  cookies and storage while the window is open: only the window itself is held
  to the network's sites. The log (tag `crm-chat`) names the site of a page the
  window did not go to, the site and short path of a request that failed, and
  the page's console errors: the script's site and a short text without
  addresses, e-mails, numbers and tokens.
- Back goes back in the login's page, then closes it; so does the ✕.

## Notifications

New messages on Telegram, Messenger and Instagram show as Android
notifications while the app is closed (WhatsApp's too, but not by pushes, see
below), through a UnifiedPush distributor
such as Sunup: no server of ours, and no Google services. The distributor
gives the app a Web Push address (an endpoint and its keys) per account; the
app gives it to the network as the network's web client registers a
browser's. The network then sends the account's pushes to the distributor's
server (Mozilla's, for Sunup), and the distributor wakes the app.

Whether each network could instead push through Google's FCM, as its own
app gets them, and the setting that would choose between the two:
`android-native-push.md`.

Telegram and Meta encrypt their pushes as `aesgcm` (the older Web Push
draft), whose salt and key travel in the HTTP headers `Encryption` and
`Crypto-Key`. Sunup drops them; the fork at
[github.com/nickcomua/sunup](https://github.com/nickcomua/sunup) puts them
before the body, as the UnifiedPush gateways do. The app keeps its own
Web Push keys (`PushKeys.kt`, in place of the connector's key manager) and
decrypts both `aesgcm` so framed and `aes128gcm` (RFC 8291):

- A Telegram push it reads goes to TDLib as it is
  (`processPushNotification`), which shows it without connecting first.
- A push it cannot read (upstream Sunup, or keys from before the app kept
  its own) still says "this account has something": the app connects the
  account, waits until it has caught up, and shows what is unread.
- An Instagram push it reads is shown at once from what it says (the text,
  the sender's username and ids, the thread's legacy id; see
  `crates/instagram/src/push.rs`) and the chat list the app keeps
  (`Accounts::pushed`, JNI `networkPushed`), joining the chat's
  notification if it is up. Then the account connects as for any push, to
  bring the notifications up to date; the chat just shown stays up even if
  Instagram does not count it unread yet. A push for a chat not kept yet,
  or not a message, is left to that catch-up.
- Messenger's pushes are not read yet: they wake the account.
- WhatsApp has never sent a push to a linked device of ours, whatever was
  registered. The app stays connected to it instead, in a foreground service
  (`StayConnected.kt`; `android-native-push.md`, "WhatsApp in the
  background").

- `Pushes.kt` picks the distributor (the one installed) at start and
  registers one UnifiedPush instance per account: a Telegram account by
  its folder under `tdlib/`, the others as `network:account`. When the app
  goes to the background it registers new accounts and unregisters those
  logged out. With no distributor installed the app says so once.
- `PushReceiver.kt`, the app's own UnifiedPush receiver (the connector's
  stands back for it), gets the address and the pushes. The address goes to
  the account's client, which keeps it in the account's folder
  (`push.json`) and registers it whenever the account is connected, so an
  address that arrives while it is not is not lost:
  - Telegram: TDLib's `registerDevice` (`deviceTokenWebPush`),
    `crates/telegram/src/push.rs`.
  - WhatsApp: an IQ in `urn:xmpp:whatsapp:push` with a `web` config, as
    WhatsApp Web sends it, `crates/whatsapp/src/push.rs`.
  - Messenger: `/push/register/service_worker/` on facebook.com for the
    chats that are not end-to-end encrypted, and the WhatsApp IQ on the
    encrypted chats' connection for those (`E2ee::register_push`),
    `crates/messenger/src/push.rs`. Facebook takes both, but in a test on
    2026-12-19 no push came for a message in an encrypted chat (most
    Messenger chats are). mautrix-meta dropped the second registration in
    September 2026: "Cookie-only Messenger sessions cannot register native
    encrypted push notifications" (its PR #351).
  - Instagram: `/api/v1/web/push/register/` on instagram.com,
    `crates/instagram/src/push.rs`.
  - Google Messages: `Registration/RegisterRefresh` at Google's relay, the
    call that renews the login, as Messages for web gives its browser's
    subscription: field 13 → 23 = {1: 3, 102: {1: `messages_web`, 2: the
    endpoint, 3: `p256dh`, 4: `auth`}}, an empty 102 to forget it
    (`crates/gmessages/src/relay.rs`; kept and given by the account kit,
    `crates/account-kit/src/push.rs`). Its addresses are made for the page's
    public key (`Network::push_key`), so nobody but Google can push to them.
    On since 2026-12-30 (`WOKEN` in `Pushes.kt`), by the owner's word. Google
    refusing the address does not touch the login (`set_push` and `renewed`
    in `crates/gmessages/src/client.rs`); logging out makes it forget the
    address. Read in the page's code on 2026-12-23 and never tried live:
    whether
    Google sends to an address that is not a browser's, how soon, and what a
    push holds are not known. A push only wakes the account; the phone must be
    on for the account to learn what came.

  An account's page in Settings has a switch for its notifications on this
  phone alone (`accountPushes.ts`; `Pushes.silence`), and for the networks of
  the account kit how its pushes stand: whether the network took the address,
  why not, and when the last push came (`push_state`, kept in `push.json`).
  Google Messages' log lines, with codes and without addresses, are in
  Android's log under `crm-chat-net` (`desktop/src/logs.rs`).

  WhatsApp, Messenger and Instagram are sent an address only when it
  changed since they were last given one, and none is asked to forget it.
  WhatsApp Web has a request for that (`<clear platform="web"/>` in
  `urn:xmpp:whatsapp:push`); we do not send it.
- A push goes to `PushWork.kt`, a foreground service while it works (the
  distributor raises the app to the foreground for a push, which allows
  starting one). It calls the Rust library through JNI (`TelegramPush.kt`,
  `desktop/src/push.rs`). The process may have no window and no Tauri app
  then, so the clients are the process's own (`telegram_at` in
  `desktop/src/lib.rs`, `accounts_at` in `whatsapp.rs`, `messenger.rs` and
  `instagram.rs`), which the Tauri commands use too once the window opens.
  The Telegram application id and hash the accounts log in with are saved
  beside them (`tdlib/application.json`) for that.
- Telegram: TDLib turns what came into notification groups, one per chat
  (`notification_group_count_max` set), and leaves out muted chats itself;
  a group that empties (read on another device, or deleted) takes its
  notification down.
- The others: once the account is connected and has read its chat list
  (`caught_up` in `crates/network/src/notices.rs`: at most 8 s; WhatsApp gets
  2.5 s more, for what it hands over after connecting), every unread chat
  that is not muted gets a notification with its newest unread messages.
  The answer is the account's whole list, so the account's other
  notifications come down.
- `Notices.kt` shows each chat as one notification (MessagingStyle), tagged
  by the account, with Reply and Mark read. A tap opens the app on the chat
  (`takeChat`, then `crm:notified-chat` and `TakeNotifiedChat` in the
  page).
- A chat's photo is where Android would draw the app's icon, and in a group
  each writer's is at their message; without one, the letter and colour of the
  chat list (`NoticeFaces.kt`, `ChatFace.kt`). Android takes a conversation's
  picture from a shortcut of the app that the notification names. The shortcut
  is published, named and taken out of the app's list again at each post:
  Android keeps it by itself from then on, and the list has room for the
  chats of the share sheet. Small copies of the photos stay on the device
  (`crates/share/src/faces.rs`), so one is there at once with the app closed
  and the account not connected; what is missing is asked for after the
  notification is up, which then changes without a sound. A member of a
  WhatsApp group with whom the account has no chat has a letter: WhatsApp would
  have to be asked about each. A locked app that hides names shows none of it.
- The app asks for Android 13's notification permission at start.

The website does the same with the browser's own push service in the
distributor's place: `web-push.md`.

The log has a line per push (`adb logcat -s CrmChatPush`): how long it took,
or why it was not shown. Never contents.

To see what a network pushes without a phone, run a Web Push receiver on
the computer and give a test account its address. The receiver connects to
Mozilla's push service as Sunup does and decrypts with the app's `Aesgcm`
(PushKeys.kt compiled for the JVM): `integration/push-probe/run.sh OUT`.
`push_check`, an example in the Instagram and Messenger crates, gives a test account under
`~/.local/share/crm-chat-dev/` the address (`register ADDRESS_JSON
ACCOUNT`) and sends from the other one (`send ACCOUNT CHAT_TITLE TEXT`).
An Instagram push came 0.4 s after the send.

## Saving files and streamer mode

The WebView ignores a page's download links, so Save did nothing here. The
app adds a JavaScript interface, `CrmAndroid` (`MainActivity.kt`):
`saveLater(path, name, mime, ticket)` copies a file from the app's own data
(TDLib's directory; other paths, and TDLib's binlog and databases, are
refused) to Downloads through MediaStore, or to the app's own Downloads
folder before Android 10 under a free name, "name (1).ext". It copies on a
thread of its own, because a call from the page holds up the page's script
and every other call to the app until it returns, then answers with a
`crm:saved` event carrying the ticket and where the file went ("" when it
could not). A MediaStore row stays pending until the copy is done, and a
failed copy is deleted. The page gets the path from `telegram_file_path`. `setSecure(on)` sets
`FLAG_SECURE` for streamer mode. See `docs/plans/messaging-features.md`.

## Timing log

Sending media leaves one line per step in logcat, all starting `crm-chat:`.
The client writes its steps to stderr, which the app sends to logcat (tag
`RustStdoutStderr`): staged, queued, the upload's start and end, and when
Telegram had the message, or why it failed; also each time the page has
TDLib reopen its connections ("network changed", see "Dead connections" in
`messaging-features.md`). The page writes its own (tag
`CrmChatPage`, through `CrmAndroid.log`, since a release WebView keeps the
console out of logcat): the recorder's path and the microphone's format,
when Send was tapped, how long stopping took, how long preparing the file
took and when the client answered. Logcat's timestamps then show where a
slow send spent its time. Durations, ids, sizes and Telegram's error codes
only, never contents. Read them with

    adb logcat -s RustStdoutStderr CrmChatPage | grep crm-chat:

## Picking, the camera and playback

- `MediaPicker.kt` answers the page's file inputs that take only photos and
  videos with Android's photo picker (several, in the order picked; no
  permission), and those with `capture` with the camera app, which writes to
  a file of the app's (`FileProvider`). Everything else keeps wry's picker.
- `PlaybackService.kt` shows what the page plays as a media notification and
  keeps the app running for it (`docs/plans/music-library.md`).
- The page asks for the keyboard when a message is chosen to answer or edit
  (`showKeyboard` in `MainActivity.kt`).

## A dead renderer

The WebView draws the page in a renderer process of its own. When that
process crashes, or Android kills it for memory, Chromium aborts the whole
app ("Render process's crash wasn't handled by all associated webviews")
unless the WebViewClient handles `onRenderProcessGone`, and wry's
`RustWebViewClient` does not. `MainActivity.kt` wraps wry's client once wry
has set it (`RenderGuard.kt`; every other callback goes to wry's client
unchanged). On a dead renderer the app logs it (`CrmChatPage`, "crm-chat:
the page's renderer crashed; reloading the page"), destroys that WebView and
recreates the activity: wry treats that as a configuration change, keeps its
state and builds a new WebView that loads the page again. The Telegram
client is not touched, so an upload it was sending goes on, and the page
comes back as after a reload. A renderer killed while the app is in the
background is reloaded once the app comes back, not there, and after three
reloads within a minute the app stops trying (it logs "keeps dying").
Android 7 has no separate renderer, so nothing to catch there.

## Commands on the JavaBridge thread

Tauri builds an async command's future on the thread that receives the call
and, in release builds, moves it by value into the task it spawns. On Android
that thread is the WebView's JavaBridge thread, whose stack is small, and
`telegram_restore`'s future (165 KB with Tauri's wrapper) overflowed it at
startup. `desktop/src/lib.rs` boxes every command's work (`on_heap`), so the
future built there is a pointer and the arguments (under 1 KB).

## Known limits

- Sending a 96 MB file crashed the app: the page sent the bytes as base64
  in one command, one JavaBridge message, and the renderer died. The page
  now streams files 2 MiB at a time ("Sending a file" in
  `web-telegram.md`); the media scenario's reload step, which sends 96 MB,
  is the check on a device.
- Downloads go through `telegram_file`, which returns bytes and stops at
  64 MB, as in the desktop app (`docs/plans/web-telegram.md`).
- The APK carries both ABIs, so it holds two copies of the native code
  (about 75 MB).
