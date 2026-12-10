# Android shell

The Android shell is the desktop shell's Tauri app built for Android. It opens
the same page in Android's WebView, and Telegram runs natively: the same
Tauri commands (`desktop/src/lib.rs`) call `crates/telegram` linked against
TDLib built for Android. No wasm is involved.

    nix build .#android --accept-flake-config     # result/crm-chat-unsigned.apk
    nix run .#android-install --accept-flake-config

One universal APK holds arm64-v8a (phones) and x86_64 (Waydroid, the
emulator). The Android outputs exist on x86_64-linux only: Google ships the
NDK and the SDK build tools for x86_64 hosts. The application id is
`app.crmchat.android` (`desktop/tauri.android.conf.json` overrides the desktop
identifier). Android 7.0 (API 24) is the oldest supported release; the app
targets API 37.

## Build

Everything is a pure flake output, cached like the rest:

- `nix/android-sdk.nix`: the SDK, NDK 29 and Google's CMake from nixpkgs'
  `androidenv`. The SDK is unfree and licence-gated, so `flake.nix` imports
  nixpkgs a second time with `android_sdk.accept_license` and `allowUnfree`
  for the SDK alone.
- `nix/openssl-android.nix`, `nix/tdlib-android.nix`: OpenSSL as static
  libraries and TDLib's JSON interface as `libtdjson.so`, one per ABI, built
  the way TDLib's `example/android` scripts build them (static OpenSSL and
  libc++, 16 KB pages). TDLib's generators run in a native configure first.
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
`MainActivity.kt` (window insets, WebView debugging in the test build), the
microphone permissions in `AndroidManifest.xml`, and the debug build's
`.test` application id suffix.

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
repository or the Nix store. A release key is a later decision.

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
it as the `android` shell (`integration/driver.mjs`): Playwright attaches to
the WebView's DevTools socket through `adb forward`. Opening and closing the
shell clears the test app's data; the release app is not touched.

    CRM_CHAT_SHELLS=android nix run .#integration-test-login --accept-flake-config
    CRM_CHAT_SHELLS=android nix run .#integration-test-media --accept-flake-config

The scenario apps sign and install the test build first. They need one
device on adb: a phone, or Waydroid (`waydroid show-full-ui`, then
`adb connect <ip>:5555` with the address `waydroid status` prints).

## Back

The phone's Back goes to the page first. `MainActivity.kt` dispatches a
cancelable `crm:back` event on the document; the page closes the topmost
thing open, as a tap on its own control would (`backMessage` in
`web/src/main.ts`): the login card's Cancel, the media viewer, a menu, a
voice recording, the emoji panel, the header's search or call bar, the open
chat, then the chat search. It cancels the event when it closed something.
Otherwise Back does what it does in any app: Android 12 and later move the
app to the background, keeping its page. The login scenario checks both on a
device.

## Commands on the JavaBridge thread

Tauri builds an async command's future on the thread that receives the call
and, in release builds, moves it by value into the task it spawns. On Android
that thread is the WebView's JavaBridge thread, whose stack is small, and
`telegram_restore`'s future (165 KB with Tauri's wrapper) overflowed it at
startup. `desktop/src/lib.rs` boxes every command's work (`on_heap`), so the
future built there is a pointer and the arguments (under 1 KB).

## Known limits

- Sending a 96 MB file crashes the app; the scenario's other files, a few
  MB each, send fine, and sizes in between are untested. The page sends a
  file's bytes as base64 inside one command call; on Android that call
  crosses the WebView's JavaBridge as one message, the renderer dies, and
  the WebView takes the app with it. Uploading in pieces would lift this in
  every shell.
- Downloads go through `telegram_file`, which returns bytes and stops at
  64 MB, as in the desktop app (`docs/plans/web-telegram.md`).
- The APK carries both ABIs, so it holds two copies of the native code
  (about 75 MB).
