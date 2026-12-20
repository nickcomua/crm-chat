# Client identity: how each network's own client presents itself, and how ours does

Status: research and changes of 2026-12-20, branch `t3/network-client-identity`.

## Why

In testing on 2026-12-19 and 2026-12-20:

- Discord logged out one session with a 401 (`account1`).
- Messenger logged out a second session of A (`a2`).
- TikTok blocked both test accounts for a while.

This page compares, network by network, what the official web client sends and does with what our crates send and do. It ranks the gaps by how likely they are to get an account flagged, and records what was changed.

It is about the owner's own accounts working through our client the way they work through the network's own page. It is not about hiding automation. When a network shows a challenge (captcha, checkpoint, "was this you?"), we show the person the network's own page; we never solve it.

## Evidence

Downloads and outputs are kept under `/var/cache/cargo/re/`. They are not in the repository, because they are other parties' code.

- **Discord.** The web client, build 698 700, fetched from `https://discord.com/app` (`discord-web/app.html`, `discord-web/assets/`, 311 scripts).
  - The REA CLI was run on these assets: `npx -y rea-agents@7.2.0 analyze-javascript-application … --json`.
  - The evidence id is `ev_cf86d15680f717e58e964bf276dcb65336bfcbb7bb9db7c6c4b27989a2ca291b`; its summary is in `evidence/discord-web-app.json`.
  - Specific facts below cite a file and a snippet from the same assets (`web.e0c8523067f57eee.js`, `fast-connect.c15ff27faacf7f2b.js`).
  - The userdoccers documentation (docs.discord.food) was used for the gateway events and capability bits.
- **Chromium 159.0.8154.58,** run headless on this machine against a local server that sends `Accept-CH`.
  - It shows which client hints Chrome sends, in which order, and what it sends after `Accept-CH`.
  - Chromium's `GenerateBrandVersionList` (GREASE brand and order from the major version) was checked against Chromium 158 and 159 and against Chrome 120 and 131.
- **facebook.com.** An anonymous `GET https://www.facebook.com/login/` (`meta-web/login.headers`, `meta-web/login.html`). It answers:
  - `accept-ch: viewport-width,dpr,Sec-CH-Prefers-Color-Scheme,Sec-CH-UA-Full-Version-List,Sec-CH-UA-Platform-Version,Sec-CH-UA-Model`
  - `accept-ch-lifetime: 4838400`
- **Messenger push.** Facebook's push registration is in the logged-in page's bundles, which the anonymous login page does not load (`/sw?s=push` answers 400). So the request is taken from mautrix-meta, read only as a reference and never copied (AGPL): `meta/pkg/messagix/facebook.go` `RegisterPushNotifications`, `httpclient/http.go` `NewHTTPQuery` and `BuildHeaders`, `connector/push.go`, and its PR #351. They are under `mautrix-meta/`. whatsmeow's `push.go` was read for the WhatsApp IQ.
- **TikTok.** No TikTok traffic: the accounts are blocked. Only our own code was read.

## Discord

### What the web client sends and does

- **One browser identity per installation.** `X-Super-Properties` is base64 JSON with these keys, in this order: `os`, `browser`, `device`, `system_locale`, `has_client_mods`, `browser_user_agent`, `browser_version`, `os_version`, `referrer`, `referring_domain`, `referrer_current`, `referring_domain_current`, `release_channel`, `client_build_number`, `client_event_source`, `client_launch_id`, `launch_signature`, `client_heartbeat_session_id`, `client_app_state`.
  - `client_launch_id` is a UUID per page load.
  - `client_heartbeat_session_id` is a UUID kept until 30 minutes after it was last used.
  - `launch_signature` comes from the `libdiscore` wasm module.
- **REST headers.**
  - Always: `Authorization`, `X-Super-Properties`, `X-Discord-Locale`, `X-Discord-Timezone`, and `X-Debug-Options` when set.
  - `X-Fingerprint`, kept in `localStorage.fingerprint` and still sent after login.
  - `X-Installation-ID`: the `installation` field of `/experiments`, kept in `localStorage.installation_id_v3`.
  - The browser's own headers: `sec-ch-ua*`, `sec-fetch-*` (same-origin), `origin` and `referer` (`/channels/@me`), and `priority`.
- **IDENTIFY.** `{token, capabilities: 1767421, properties: {…super properties, is_fast_connect: false, gateway_connect_reasons, installation_id}, presence, compress: false, client_state: {guild_versions: {}}}`.
- **Heartbeat.** Op 40 (QoS heartbeat): `{seq, qos: {active, ver: 32, reasons: [...]}}`. It replaces op 1.
- **Tokens rotate.**
  - READY may carry `auth_token`; the client replaces its token with it (`UPDATE_TOKEN`; userdoccers: "the client should discard the current auth token").
  - `AUTH_SESSION_CHANGE {auth_session_id_hash}` is sent when the session's auth session changes; the web client stores the hash.
  - Close code 4004 logs the client out.
  - Each client holds one token. Two programs that share one token and do not pass rotations to each other end with one of them holding a dead token.

### What we did before

- A fixed Chrome 131 `User-Agent` with `sec-ch-ua` in the wrong order for Chrome 131.
- Super properties without launch id, heartbeat session or app state.
- No `X-Fingerprint` or `X-Installation-ID` after login.
- Op 1 heartbeats.
- The token was read once when the account opened. A token rotated on a reconnect's READY reached the gateway but never the REST client, whose next call got a 401. Any 401 was taken as "logged out".

This is the most likely cause of `account1`'s logout: a rotated token that REST never received. Two processes on one session folder make it worse.

### Changes made

Commit 29c1cd7: "Discord: one browser per account, its token shared by Gateway and REST".

- **One identity per account** (`WebIdentity` in `properties.rs`, saved in the session): the user agent and its client hints, captured from a real browser when the session came from one. The default is Chrome `CHROME_MAJOR` on Linux, with hints as Chromium makes them. A synthetic identity follows newer Chrome versions, never older ones.
- **Super properties in the web client's key order,** with `client_launch_id` (once per process), `client_heartbeat_session_id` (kept with the session, renewed after 30 idle minutes) and `client_app_state`.
- **REST headers as the web client sends them** (`web_headers`), including `X-Fingerprint` and `X-Installation-ID`, which is read from `/experiments`.
- **Op 40 heartbeats.** IDENTIFY carries `is_fast_connect` and `installation_id`.
- **One session shared by the gateway and REST** (`RestClient::update_session`). READY's `auth_token` replaces the token in both and is saved. `AUTH_SESSION_CHANGE` is saved.
  - On a 401, REST reloads the saved session. If another process saved a newer token for the same user, REST takes it and retries once, instead of declaring the account logged out.

Commit bbfd3bb, plus the desktop and web commits after it: **Discord's own login page**.

- Discord offers both `[Qr, Window]` login kinds.
- The window opens `https://discord.com/login`. After login it reads the token, fingerprint, installation id, cookies and the browser's own identity. The session is then the browser that logged in.
- Captchas and two-factor codes are Discord's own, shown in that window.

The same commit as the pacing: Discord's REST client accepts `zstd`, as Chrome does.

The Discord pacing commit: the unread counts and the catch-up after a connect come at uneven intervals (`paced`). Discord's client reads a channel's history only when it is opened.

### Live check, 2026-12-20

Test account `account2`, run once with the CLI, a minute apart:

- `whoami` over REST: answered. The saved session gained its identity (Chrome 159 with matching hints).
- `chats` over the gateway, with the new IDENTIFY and op 40 heartbeats: READY came, the chats were listed, and READY's auth session hash was saved.
- The token did not change.

Existing sessions have no installation id: it comes from `/experiments` before login only.

### Gaps left, by detection impact

1. **TLS and HTTP/2 fingerprint.** rustls has its own JA3/JA4 and its own HTTP/2 SETTINGS and frame order, not Chrome's. Every network can see this; Discord and Cloudflare are known to score it. Matching it would mean BoringSSL with Chrome's settings (for example `rquest` or `boring`), which risks symbol clashes with TDLib's OpenSSL in one binary. This needs a decision.
2. **`capabilities` is 2047, not 1767421.** Discord's value adds bits that change the shape of events (`DEBOUNCE_MESSAGE_REACTIONS`, `PASSIVE_GUILD_UPDATE_V2`, and others), so adopting it means handling those shapes first.
3. **No `launch_signature`.** It comes from the `libdiscore` wasm module, which we do not run.
4. **No `qos_token`, no op 41,** and no `gateway_connect_reasons` detail beyond the field.
5. **`X-Discord-TC`, `X-Routing-Key`** are not sent.

## Messenger and Instagram (Meta)

### What a Chrome on facebook.com sends

- **User agent and the three low-entropy hints on every request:** `sec-ch-ua`, `sec-ch-ua-mobile`, `sec-ch-ua-platform`.
  - `sec-ch-ua` is the brand list Chromium derives from its major version: the GREASE brand's punctuation and version, and the order of the brands.
  - Chromium 159: `"Chromium";v="159", "Not/A)Brand";v="8"`.
  - Chrome 157: `"Not-A.Brand";v="99", "Google Chrome";v="157", "Chromium";v="157"`.
- **After facebook.com's `Accept-CH`,** to facebook.com's own host only: `sec-ch-ua-full-version-list`, `sec-ch-ua-platform-version` (`""` on Linux), `sec-ch-ua-model` (`""`), `sec-ch-prefers-color-scheme`, `dpr`, `viewport-width`.
- **`accept-encoding`** includes `zstd`. Our Messenger and Instagram clients send it too.

### What we did before

- **Instagram:** `from_user_agent` put `"Not.A/Brand";v="24"` on every Chrome version. That is right for 158 only, so any other version had a brand list no Chrome makes.
- **Messenger `a2`:** imported through the CLI with its default identity (158), while its cookies came from a Chromium 159. Facebook saw a cookie jar change browsers. This is the most likely cause of the logout.
- **Messenger CLI:** captured only the first three hints from the logged-in browser.

### Changes made

Commit dc426c8, plus the network crate's `browser.rs` (commit d1d9354).

- Hints are made from the user agent as Chromium makes them (`crm_chat_network::browser`). The default identity is Chromium 159 on Linux.
- A session whose hints disagree with its user agent is repaired when it is made or loaded. Sessions `a` and `b` already agreed and are unchanged.
- The `Accept-CH` hints go only to the origin host.
- `--cookies` in the Messenger CLI now requires the user agent of the browser the cookies came from. The CDP capture keeps every `sec-ch-*`, `dpr` and `viewport-width` header Chrome sent.

### Gaps left

1. **TLS and HTTP/2 fingerprint,** as for Discord.
2. **The login window is WebKitGTK.** It sends no client hints and has a Safari-like user agent. A session from the window is a consistent WebKit browser (no hints are invented for it), but it is not Chrome. That is fine as long as later requests stay WebKit, which they do.

## Messenger push

### What Facebook's web page sends

The page sends a form `POST https://www.facebook.com/push/register/service_worker/` with:

- The page's usual fields (`__user`, `__a`, `__req`, `__hs`, `dpr`, `__ccg`, `__rev`, `__s`, `__hsi`, `__dyn`, `__csr`, `__comet_req`, `fb_dtsg`, `jazoest`, `lsd`, `__spin_r/b/t`, `__aaid=0`, no `av`).
- `app_id=1443096165982425`.
- `push_endpoint`: the subscription's endpoint.
- `subscription_keys`: `{"p256dh":…,"auth":…}`, base64url without padding.

Headers are `accept: */*`, `sec-fetch-site: same-origin`, `referer`, `x-fb-lsd` and `x-asbd-id`.

The page subscribes with the application server (VAPID) key `BIBn3E_rWTci8Xn6P9Xj3btShT85Wdtne0LtwNUyRQ5XjFNkuTq9j4MPAVLvAFhXrUU1A9UxyxBA7YIOjqDIDHI` (the same as Instagram's).

The answer is `for (;;);{"__ar":1,"payload":{"success":true},…}`. Pushes are `aesgcm`.

### What we send

The same form, fields and headers (`crates/messenger/src/push.rs`, test `the_form_has_the_page_fields_and_the_address`).

The only differences:

- Our address is an autopush `wpush/v1` endpoint made without a VAPID key. Autopush takes any sender's pushes to it.
- We also send the WhatsApp-style IQ (`urn:xmpp:whatsapp:push`, `platform=web`) on the encrypted chats' connection. Facebook's web page does not.

### Why no push came for encrypted chats

mautrix-meta's PR #351 (September 2026) says: "Cookie-only Messenger sessions cannot register native encrypted push notifications". Its fix moves to the Messenger Android login and FCM.

Facebook accepts our IQ, but a web (cookie) session gets no pushes for end-to-end encrypted chats, and most Messenger chats are encrypted. The service-worker form covers chats that are not encrypted.

### Live check, 2026-12-20

This ran after the identity changes, on test account A, which was kept logged in.

1. A new address was made on Mozilla's push service with `crates/webpush/examples/probe.rs` (`wpush/v1`, no VAPID key).
2. At 12:06 UTC it was given to A with `push_check register`.
   - Facebook answered the service-worker form with `payload.success: true`.
   - The encrypted connection took the IQ.
   - A then disconnected.
3. At 12:09 B sent one message to A in their encrypted chat.
   - No push came in the 28 minutes the receiver listened.
4. The plain chat between them could not be tried:
   - B's list does not show it.
   - Our client sends only in encrypted chats ("sending is implemented for encrypted dialogs").

This matches mautrix-meta's finding. It does not rule out the plain-chat path, which still needs a message in a plain chat from someone to A while A is offline.

Before anyone spends more on Messenger pushes, there is a choice to make:

- Messenger's Android login and FCM, as mautrix-meta did; or
- a periodic background connect on Android in place of pushes for Messenger.

## TikTok

No traffic: the accounts are blocked. From our code only:

1. **The signer's environment is a captured Chrome 158 on Linux** (`sign/vectors.rs`), while a session from the login window is WebKitGTK. The window's user agent and hints are kept (`tiktok_login.rs`), but `X-Bogus`, `X-Gnarly` and `X-Dynosaur` describe the Chrome profile.
2. **The query hard-codes the browser's surroundings:** `screen_width=1920`, `screen_height=1080`, `browser_platform=Linux x86_64`, `browser_language=en-US`, `os=linux` (`web.rs` `common_query`, `login.rs` `passport_query`). These match the signer's profile but may not match the window the person logged in with.
   - This is left as it is: changing only the query would make it disagree with the signed environment, and it cannot be checked without live traffic.
3. **The default `sec-ch-ua` for Chrome 158 is right** (`"Chromium";v="158", "Not.A/Brand";v="24", "Google Chrome";v="158"`, as Chromium makes it).
4. **The block followed test runs** that logged in and out and sent many messages in a short time. TikTok's risk control scores the account's activity more than any one header. Test runs on TikTok should be few and slow.

## What needs the owner

- **Log in again:** Discord `account1` and Messenger `a2`. Use the login window (Discord: Add account → Discord → "Log in with email or phone instead"), or the CLI's CDP login, so the session is the browser that logged in.
- **Try Discord's login window** in the desktop app. Any captcha or code Discord asks for is shown in that window.
- **TLS fingerprint:** decide whether to bring in BoringSSL with Chrome's settings (it risks clashes with TDLib's OpenSSL).
- **Messenger pushes for encrypted chats:** these need the Messenger Android login and FCM, as mautrix-meta found. Deciding on that is the owner's call.
- **TikTok:** wait out the block, then test with a few slow, human-paced runs only.
- **Messenger plain-chat pushes:** to check this path, someone must send A a message in a chat that is not encrypted while A is offline. A's `push.json` still names the probe's address from the live check. Nobody listens on it any more, and the next address the app gives replaces it.
