# Network access

A shell talks to the servers of the networks its accounts are on, and to
nothing else. Telegram's servers are reached from every shell. WhatsApp,
Instagram, Messenger, Discord and TikTok are reached from the desktop and
Android shells only: their servers refuse a page on another origin, so the
web shell offers Telegram alone and says the others are "Available in the
desktop and Android apps" ([ADR 0003](../adr/0003-several-networks-one-chat-list.md)).
No server of ours sits between a shell and a network, and none holds an
account's login.

Three exceptions, the first two started by the person and the third set up
by them:

- **A link they tap** opens in their own browser, mail or phone app
  (`open_link` in `desktop/src/lib.rs`, `openUrl` in `MainActivity.kt`, a new
  tab with `noopener,noreferrer` in the browser). The page never loads a
  link's target itself. A link preview's pictures and media are Telegram's
  files and come from TDLib like any message file.
- **Link media.** In the desktop and Android shells, `crates/linkmedia`
  fetches the video, music or photos behind a TikTok, Instagram, YouTube
  Shorts or YouTube Music link only when the person presses play or download
  on it. A link arriving in a chat contacts no one. The web shell has no
  link media: it shows Telegram's link preview, and a tap opens the link.
- **Push notifications** (Android). Telegram, WhatsApp, Messenger and
  Instagram send an account's pushes to the Web Push address of the
  UnifiedPush distributor the person installed (Sunup uses Mozilla's push
  service), encrypted to keys only the app holds. Each network is given
  the address as its web client gives it a browser's: one request per
  account, when the address is new. The app itself contacts no one new:
  the distributor app holds the connection, and a push makes the app
  connect the account as opening it would (`docs/plans/android.md`,
  "Notifications").
- **Push notifications** (the website, only once "Notifications" is
  turned on in Settings). The browser subscribes to its own push service
  (Mozilla's in Firefox, Google's in Chrome) and holds that connection;
  the page only hands Telegram the subscription (`registerDevice`, once
  per account and address). The service worker that shows a push contacts
  no one (`docs/plans/web-push.md`).

## What each shell contacts

- **Web shell.** The page's own files come from the host that serves it (GitHub
  Pages, or `vite dev`): the bundle, the emoji images (`vite.config.ts` copies
  them from `emoji-datasource-apple`, so there is no emoji CDN) and TDLib's wasm
  module (`public/tdlib`). Telegram is reached only by TDLib in the `telegram`
  worker. It opens WebSockets to `wss://{pluto,venus,aurora,vesta,flora}.web.telegram.org/apiws`
  (`apiws_test` on the test DCs). These are the defaults in TDLib's
  `ConnectionCreator.cpp` (`get_default_dc_options`, the `TD_EMSCRIPTEN`
  branch). The browser build ignores DC addresses that the server sends, and
  TDLib compiles out its CDN downloads and its "simple config" fetchers
  (`ConfigManager.cpp`, `FileDownloader.cpp`). No other network is reached:
  the page asks the browser for no network but Telegram (`shellNetworks` in
  `web/src/telegram.ts`).
- **Desktop and Android shells.** Native TDLib connects to Telegram's DCs over
  TCP. Each other network's client is a Rust crate (`crates/whatsapp`,
  `crates/instagram`, `crates/messenger`, `crates/discord`,
  `crates/tiktok`) that runs in the shell's own process and connects to that
  network's hosts, listed below. The shell routes an account's commands to
  its network's client (`desktop/src/networks.rs`). The page talks only to
  the app (`ipc:`, `tdfile:`), whatever the network. TDLib's own fallbacks
  (DNS over HTTPS, the config fetched through Google and Firebase when
  Telegram is blocked) are TDLib's code, not ours. They are dealt with in
  TDLib's build (`docs/plans/tdlib.md`).

- **Maps, in every shell.** `https://tiles.openfreemap.org` (OpenFreeMap:
  OpenStreetMap data, no key, no account), for the style, tiles, glyphs and
  sprites MapLibre draws (`web/src/map.ts`). It is asked only after a tap:
  Location in the attach menu, or a location's card. The host then learns
  the device's address and which area is looked at, not the account, the
  chat or the message. A card in the thread is drawn by the page and asks
  no one, and MapLibre itself is not loaded before a map opens. "Open in
  maps app" gives the point to the app the person picks.

## Hosts by network

**To fill in.** Each network's hosts are listed here when its client lands,
by the worker who writes it, with where in the crate they are named. A
network with no entry contacts nothing.

- **Telegram:** TDLib's DCs, as above.
- **WhatsApp** (`crates/whatsapp`, on the `whatsapp-rust` 0.8 library):
  - `wss://web.whatsapp.com/ws/chat`: the encrypted socket every message,
    receipt, login and history request goes over (`WHATSAPP_WEB_WS_URL` in
    `wacore`'s `net.rs`).
  - `https://web.whatsapp.com/sw.js`: WhatsApp Web's current version, read
    at each connect so the client says the version WhatsApp Web says
    (`version.rs` in `whatsapp-rust`).
  - Media: the hosts WhatsApp names in its media-connection answer, usually
    `mmg.whatsapp.net`, else `mmg.whatsapp.net` and
    `mmg-fallback.whatsapp.net` (`DEFAULT_MEDIA_HOSTS` in `wacore`'s
    `download.rs`). Photos, voice messages and files are uploaded there
    encrypted, received media is downloaded from there when the person opens
    it, and the history the phone sends after linking comes from there too.
    A channel post's media may come from the static URL the post names.
  The account is linked as a device of the person's phone by a QR code that
  the page draws from the link the socket hands out; nothing else is
  fetched to log in.
- **Instagram** (`crates/instagram`), with the cookies of the person's own
  logged-in www.instagram.com session:
  - `https://www.instagram.com/direct/inbox/`: the inbox page, loaded once
    per connect for the page's request tokens and ids (`inbox_url` in
    `client.rs`).
  - `https://www.instagram.com/graphql/query`: chats, history, sending
    text and media, reactions and marking read (`Client::graphql` in
    `client.rs`, the operations in `api.rs`).
  - `https://rupload.instagram.com/messenger_{image,video,file,audio}/…`:
    photos, files and voice messages, uploaded before they are sent
    (`UPLOAD_HOST` in `api.rs`).
  - `wss://gateway.instagram.com/ws/lightspeed`: live changes (new
    messages, reactions, read receipts, edits, deletions) (`GATEWAY` in
    `live.rs`).
  - Media: the signed CDN URLs a message names, seen as
    `scontent-*.xx.fbcdn.net` (photos, voice) and `cdn.fbsbx.com` (files),
    fetched without cookies only when the person opens the media, and the
    profile pictures of the chats the list shows (`Client::download`).
  Its login is Instagram's own page in an in-app window
  (`desktop/src/instagram_login.rs`). Instagram is connected to at each
  start while an account is logged in; a failed connection is tried again
  after 5 s, then ever more rarely, up to every 5 minutes.
- **Messenger** (`crates/messenger`):
  - `https://www.facebook.com`: the account's page at each connect, which
    carries what the sockets need (`bootstrap.rs`), and Facebook's GraphQL
    for the encrypted chats' token and uploads (`meta/graphql.rs`).
  - `wss://gateway.facebook.com/ws/lightspeed`: the chat list and the
    chats that are not encrypted (`mailbox.rs`).
  - `wss://web-chat-e2ee.facebook.com/ws/chat`: the encrypted chats
    (`e2ee/socket.rs`).
  - `https://reg-e2ee.facebook.com`: once per account, registering this app
    as one of its encrypted-chat devices (`e2ee/register.rs`).
  - Encrypted photos, voice messages and files: uploaded encrypted to
    `https://www.facebook.com/uploads/`, and downloaded from
    `https://scontent.xx.fbcdn.net` when the page shows them
    (`e2ee/media.rs`). Media of a chat that is not encrypted comes from the
    Facebook CDN URL its message names.
  - The login: Facebook's own pages in a window of
    its own (`desktop/src/messenger_login.rs`), opened when the person adds
    a Messenger account. The window may go to `facebook.com` and `fbsbx.com`
    and their subdomains only; what those pages load (Facebook's
    `fbcdn.net`) is theirs.
- **Discord** (`crates/discord`):
  - `https://discord.com`: `/login` and `/assets/*.js` to read the current web
    `client_build_number` (`crates/discord/src/properties.rs`), and `/api/v9/*`
    REST endpoints (`API_BASE` in `crates/discord/src/rest.rs`).
  - `wss://gateway.discord.gg` and the regional `resume_gateway_url`
    (`wss://gateway-*.discord.gg`) returned by `READY`
    (`DEFAULT_GATEWAY_URL` in `crates/discord/src/gateway.rs`).
  - `wss://remote-auth-gateway.discord.gg` for QR Remote Auth v2 login
    (`REMOTE_AUTH_GATEWAY_URL` in `crates/discord/src/remote_auth.rs`).
  - The other login: Discord's own page (`https://discord.com/login`) in a
    window of its own (`desktop/src/trait_login.rs`), opened when the
    person picks email or phone. The window may go to `discord.com` and
    the captcha pages Discord's login uses (`hcaptcha.com`,
    `challenges.cloudflare.com`) and their subdomains only.
  - `https://cdn.discordapp.com` and `https://media.discordapp.net` for
    avatars, icons, stickers, and attachment downloads
    (`crates/discord/src/model.rs`, `crates/discord/src/rest.rs`).
  - `https://discord-attachments-uploads-prd.storage.googleapis.com` (the
    pre-signed Google Cloud Storage URL returned by Discord's
    `POST /api/v9/channels/{id}/attachments` endpoint for two-step media
    uploads, in `crates/discord/src/rest.rs`).
- **TikTok** (`crates/tiktok`):
  - `https://www.tiktok.com`: the pages that say who is logged in and which
    IM hosts the account uses, and the QR login (`login.rs`). While a QR code
    is shown, `login-us.www.tiktok.com`, `login-eu.www.tiktok.com` and
    `web-sg.tiktok.com` are asked whether it was scanned.
  - `https://im-api.tiktok.com`: chats, history, sends, reactions and read
    marks (`im.rs`). Accounts in some regions use `im-api-sg.tiktok.com`; the
    page names the host (`Domains` in `session.rs`).
  - `wss://im-ws.tiktok.com/ws/v2`, or `im-ws-sg.tiktok.com`: the socket new
    messages are pushed over (`push.rs`).
  - Photos: the CDN addresses each message carries (`Im::download`). The
    files are encrypted, and the key is in the message.
  - People's names and pictures: `https://www.tiktok.com/tiktok/v1/im/user/profile/`
    (`people.rs`), and the CDN address it gives for each picture.
  - The login: TikTok's own page in a window of its
    own (`desktop/src/tiktok_login.rs`), opened when the person adds a TikTok
    account. The window may go to `tiktok.com` and its subdomains only; what
    that page loads is TikTok's.
- **Link media** (`crates/linkmedia`), in the desktop and Android shells.
  A site is contacted only when the person presses play or download on one
  of its links, and only that site and the CDN its answer names (below,
  "Only on a press"). Redirects are followed up to ten times (`http.rs`).
  - **TikTok** (`tiktok.rs`): the post page
    `https://www.tiktok.com/@{user}/video/{id}` (a photo post too), after
    the redirects of a share link (`vm.tiktok.com`, `vt.tiktok.com`,
    `www.tiktok.com/t/…`). The files come from the addresses the page
    names, seen as `v16-webapp-prime.tiktok.com` (video, with the page's
    `tt_chain_token` cookie and TikTok's Referer) and
    `p16-common-sign.tiktokcdn-eu.com`, `sf16-music.tiktokcdn-eu.com`
    (photos, music).
  - **Instagram** (`instagram.rs`): with the person's Instagram account in
    the app, `https://www.instagram.com/api/v1/media/{pk}/info/` with that
    account's cookies (read through `crates/instagram`'s `Session`, in
    `desktop/src/linkmedia.rs`). Otherwise, or when that is refused, the
    post page `https://www.instagram.com/p/{code}/` (`/reel/{code}/`), then
    its embed page `…/embed/captioned/`; a share link's redirect first. The
    files come from the CDN addresses the answer names (`*.fbcdn.net`,
    `*.cdninstagram.com`), without cookies.
  - **YouTube Shorts and YouTube Music** (`youtube.rs`):
    `https://www.youtube.com/youtubei/v1/player` (asked as the visionOS and
    iOS Producer apps), and for a song's title and artist
    `https://music.youtube.com/youtubei/v1/player`. The streams come from
    the `*.googlevideo.com` addresses the answer names, in byte ranges.
  - **The music library's links** (`song.rs`, `docs/plans/music-library.md`):
    when the person adds a link, its title, artist and cover, from the
    link's own site only, without cookies:
    `https://www.youtube.com/oembed`, `https://open.spotify.com/oembed` and
    `/embed/…`, `https://soundcloud.com/oembed`,
    `https://itunes.apple.com/lookup` for Apple Music,
    `https://api.deezer.com/track/…`, and the page itself for other Deezer
    links, Tidal and Bandcamp. The cover comes from the HTTPS address the
    answer names. No other host is asked, and the website asks none.
  - **Spotify** is not downloaded (KAM-140): its links show Telegram's
    card only, which is Telegram's file.

## What holds the app to that

- **Our code makes no other requests.** `crates/core` is the page model and
  has no sockets (a test reads its sources). `crates/telegram` has no HTTP
  client (serde, tdlib-rs, tokio). The only files it hands TDLib are
  `InputFile::Local` and `InputFile::Id`. It never sends `inputFileRemote`,
  `inputFileGenerated`, `getRemoteFile` or anything else that makes TDLib
  fetch a URL. A network's crate reaches only its network's hosts, and
  `crates/linkmedia` only the site of the link pressed. In the page, `fetch`
  reads only `blob:` URLs: a sticker's Lottie data (`lottie.ts`) and a file
  the browser saves (`SaveFile` in `main.ts`). The page has no service
  worker, analytics, error reporting, update check, web font or CDN. Scanning
  the built bundle for `(https?|wss?)://` finds only XML namespaces and a
  licence comment.
- **Link media only on a press.** Which links get a play or download
  button is decided from the URL alone (`link_media_sites`, the crate's
  `recognize`), with no request. The downloader is made on the first
  press (`downloader` in `desktop/src/linkmedia.rs`), and only
  `telegram_link_media`, which the page calls from the button's handler
  (`ClickedLinkMedia` in `web/src/linkMediaUpdates.ts`), resolves and
  downloads. Downloaded files are kept with the message and never fetched
  again; forwarding them sends the kept files through Telegram. The web
  shell asks no shell and shows no button. `web/src/linkMedia.test.ts`
  checks that a link arriving starts no download and that the browser asks
  nothing.
- **The page's Content Security Policy**, in `web/index.html`. All three
  shells load it, and the apps also send their own (`desktop/tauri.conf.json`).
  A resource loads only when every policy allows it. The other networks'
  clients run in the shell's process, not in the page, so neither policy
  names their hosts.
  - `connect-src`: the page itself (`'self'`; in `vite dev`, its reload
    socket), `blob:`, the apps' IPC (`ipc:`, `http://ipc.localhost`) and
    the five TDLib WebSocket hosts. The apps' policy leaves out the Telegram
    hosts: their TDLib is native.
  - `img-src` and `media-src`: the page itself, `data:`, `blob:` and the apps'
    big-file protocol (`tdfile:`, `http://tdfile.localhost` on Android). The
    page's policy must name `tdfile:` too, or it blocks the apps' videos over
    64 MB. `media-src` also has `http://127.0.0.1:*`, where the Linux app
    serves those videos to its own page (`desktop/src/media_server.rs`): the
    port is the system's choice at each start.
  - `font-src 'self'`, `style-src 'self' 'unsafe-inline'`, `frame-src 'none'`,
    `object-src 'none'`, `form-action 'none'`, `base-uri 'none'`. A TGS
    sticker is Lottie JSON, and Lottie loads any image, font or "footage" URL
    the file names. These directives keep a crafted sticker from reaching
    another host.
  - The apps' policy also sets `worker-src 'self'` (MapLibre's worker, a
    file of the app's own; no `blob:`) and drops `'wasm-unsafe-eval'` (they run no wasm).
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
  commands, each network's included, and `core:event:default`, in the main
  window only. The main window refuses to navigate away from the app's own
  pages (`stays_local` in `desktop/src/lib.rs`). Devtools are off. WebKitGTK
  has no Safe Browsing or telemetry, and its DNS prefetching is off by
  default (wry leaves it alone).
- **Android** (`desktop/gen/android/app/src/main/AndroidManifest.xml`):
  - `android.webkit.WebView.EnableSafeBrowsing` is false. The WebView would
    otherwise check the URLs it loads with Google.
  - `android.webkit.WebView.MetricsOptOut` is true. The WebView would
    otherwise send usage metrics to Google when the user has agreed to that.
  - `allowBackup` is false and `res/xml/data_extraction_rules.xml` excludes
    everything. Auto Backup would otherwise upload the app's data to Google
    Drive or copy it to another phone, TDLib's database and login key among it,
    and each network's session with them.
  - There is no network security config. At this targetSdk, Android already
    refuses cleartext (`usesCleartextTraffic` is false in release; the debug
    build allows it for `tauri android dev`) and user-installed CAs. TDLib does
    not use Android's HTTP stack, and the WebView loads only the app's own
    URLs. A config would change nothing, and it would override the debug
    build's cleartext switch.

## Not enforced yet

- The browser's Telegram worker is not under the page's policy (above).
- Lottie data is played as received. The policy blocks the URLs it may name;
  removing `fonts` and the URL-loaded `assets` before playing would also stop
  the attempts.
- Nothing checks yet that a network's crate reaches only its listed hosts.
  Each lands with its client.
- The in-app login windows (Messenger, Instagram, TikTok) load the network's own
  pages (`desktop/src/login_window.rs`). On the desktop each is a second
  window without the page's commands (the capability names the main window
  only), and the `stay-local` plugin keeps its navigations to that network's
  hosts. On Android it is a WebView with none of the app's bridges and a
  profile of its own, and `LoginPlugin.kt` keeps its navigations to the same
  hosts (Facebook's for Messenger;
  `instagram.com` and `fbsbx.com` for Instagram; TikTok's for TikTok); what those pages load
  themselves is not held back: a frame in
  them (a captcha's is often another site's) loads any `https:` page, on
  Android and Linux (`desktop/src/login_browser.rs`), and keeps its own
  cookies there as in a browser's ordinary window. The window's cookies go
  with it.

`integration/` fetches what its tests need (BWS secrets, browsers). The app
does not depend on it.
