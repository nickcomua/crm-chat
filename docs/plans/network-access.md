# Network access

The app talks to Telegram's servers and nothing else. The one exception is a
link the person taps: it opens in their own browser, mail or phone app
(`open_link` in `desktop/src/lib.rs`, `openUrl` in `MainActivity.kt`, a new tab
with `noopener,noreferrer` in the browser). The page never loads a link's
target itself. It draws no link previews, and every picture, video, sticker
and custom emoji comes from TDLib.

## What each shell contacts

- **Website.** The page's own files come from the host that serves it (GitHub
  Pages, or `vite dev`): the bundle, the emoji images (`vite.config.ts` copies
  them from `emoji-datasource-apple`, so there is no emoji CDN) and TDLib's wasm
  module (`public/tdlib`). Telegram is reached only by TDLib in the `telegram`
  worker. It opens WebSockets to `wss://{pluto,venus,aurora,vesta,flora}.web.telegram.org/apiws`
  (`apiws_test` on the test DCs). These are the defaults in TDLib's
  `ConnectionCreator.cpp` (`get_default_dc_options`, the `TD_EMSCRIPTEN`
  branch). The browser build ignores DC addresses that the server sends, and
  TDLib compiles out its CDN downloads and its "simple config" fetchers
  (`ConfigManager.cpp`, `FileDownloader.cpp`).
- **Desktop and Android.** Native TDLib connects to Telegram's DCs over TCP.
  The page talks only to the app (`ipc:`, `tdfile:`). TDLib's own fallbacks
  (DNS over HTTPS, the config fetched through Google and Firebase when
  Telegram is blocked) are TDLib's code, not ours. They are dealt with in
  TDLib's build (`docs/plans/tdlib.md`).

## What holds the app to that

- **Our code makes no other requests.** `crates/telegram` has no HTTP client
  (serde, tdlib-rs, tokio). The only files it hands TDLib are
  `InputFile::Local` and `InputFile::Id`. It never sends `inputFileRemote`,
  `inputFileGenerated`, `getRemoteFile` or anything else that makes TDLib
  fetch a URL. In the page, `fetch` reads only `blob:` URLs: a sticker's
  Lottie data (`lottie.ts`) and a file the browser saves (`SaveFile` in
  `main.ts`). The page has no service worker, analytics, error reporting,
  update check, web font or CDN. Scanning the built bundle for
  `(https?|wss?)://` finds only XML namespaces and a licence comment.
- **The page's Content Security Policy**, in `web/index.html`. All three
  shells load it, and the apps also send their own (`desktop/tauri.conf.json`).
  A resource loads only when every policy allows it.
  - `connect-src`: the page itself (`'self'`; in `vite dev`, its reload
    socket), `blob:`, the apps' IPC (`ipc:`, `http://ipc.localhost`) and
    the five TDLib WebSocket hosts. The apps' policy leaves out the Telegram
    hosts: their TDLib is native.
  - `img-src` and `media-src`: the page itself, `data:`, `blob:` and the apps'
    big-file protocol (`tdfile:`, `http://tdfile.localhost` on Android). The
    page's policy must name `tdfile:` too, or it blocks the apps' videos over
    64 MB.
  - `font-src 'self'`, `style-src 'self' 'unsafe-inline'`, `frame-src 'none'`,
    `object-src 'none'`, `form-action 'none'`, `base-uri 'none'`. A TGS
    sticker is Lottie JSON, and Lottie loads any image, font or "footage" URL
    the file names. These directives keep a crafted sticker from reaching
    another host.
  - The apps' policy also sets `worker-src 'none'` (they run no worker) and
    drops `'wasm-unsafe-eval'` (they run no wasm).
- **A worker gets its own policy.** A same-origin worker gets its policy from
  its own response headers, not from the page's `<meta>` (CSP 3; checked in
  Chromium). GitHub Pages sends no such header. So the page's policy does
  not cover the Telegram worker today, and only the code keeps TDLib on the
  hosts above. A worker started from a `blob:` URL takes the page's policy.
  `connect-src` already lists the exact TDLib hosts, so the worker would then
  be held to them. When TDLib is updated, compare its emscripten host list
  with `connect-src`.
- **No hints.** `x-dns-prefetch-control: off` stops the browser from resolving
  the hosts of links in messages before anyone taps them. Chromium, and so
  Android's WebView, does that by default for links on an `http:` page, and
  the Android page is `http://tauri.localhost`. `referrer: no-referrer` sends the page's
  address nowhere.
- **Desktop.** No Tauri plugins (no updater, http, shell or opener). The
  capability (`desktop/capabilities/default.json`) allows only the app's own
  commands and `core:event:default`. Devtools are off. WebKitGTK has no Safe
  Browsing or telemetry, and its DNS prefetching is off by default (wry
  leaves it alone).
- **Android** (`desktop/gen/android/app/src/main/AndroidManifest.xml`):
  - `android.webkit.WebView.EnableSafeBrowsing` is false. The WebView would
    otherwise check the URLs it loads with Google.
  - `android.webkit.WebView.MetricsOptOut` is true. The WebView would
    otherwise send usage metrics to Google when the user has agreed to that.
  - `allowBackup` is false and `res/xml/data_extraction_rules.xml` excludes
    everything. Auto Backup would otherwise upload the app's data to Google
    Drive or copy it to another phone, TDLib's database and login key among it.
  - There is no network security config. At this targetSdk, Android already
    refuses cleartext (`usesCleartextTraffic` is false in release; the debug
    build allows it for `tauri android dev`) and user-installed CAs. TDLib does
    not use Android's HTTP stack, and the WebView loads only the app's own
    URLs. A config would change nothing, and it would override the debug
    build's cleartext switch.

## Not enforced yet

- The browser's Telegram worker is not under the page's policy (above).
- The apps' webview does not refuse navigation away from the app's own
  pages. Nothing in the page navigates, but a guard (`on_navigation`) would
  make sure of it.
- Lottie data is played as received. The policy blocks the URLs it may name;
  removing `fonts` and the URL-loaded `assets` before playing would also stop
  the attempts.

`integration/` fetches what its tests need (BWS secrets, browsers). The app
does not depend on it.
