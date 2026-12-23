# Client identity: how each network's own client presents itself, and how ours does

Status: research and changes of 2026-12-20, branches `t3/network-client-identity` (Discord, Messenger, Instagram client hints) and `t3/client-identity-research` (Telegram, WhatsApp, Instagram headers and pacing, TikTok, test-run hygiene); TLS and HTTP/2 on branch `t3/chrome-tls-boringssl`.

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
- **TikTok.** No TikTok traffic: the accounts are blocked. Our own code, and public write-ups and open-source clients (cited where used).
- **WhatsApp Web,** build 2.3000.1060085773, fetched anonymously from `https://web.whatsapp.com/` (`whatsapp-web/index.html` and the nine scripts it loads, `whatsapp-web/js/`). The protocol library we use, whatsapp-rust 0.8.0 and wacore 0.8.0, was read from the cargo registry. The whatsmeow and Baileys issue trackers and WhatsApp's help pages are cited by URL.
- **instagram.com,** an anonymous `GET https://www.instagram.com/` and the nine scripts it loads (`instagram-web/`), at a few seconds apart. The Relay environment, `getAsyncHeaders`, `PolarisInstajax` and `WebSession` are in `js/5.js`.
- **Telegram.** No traffic. The API terms and method pages on core.telegram.org, TDLib's source, and the TDLib, Telethon and Telegram Desktop issue trackers, cited by URL.

## TLS and HTTP/2: every connection as Chrome makes it

Branch `t3/chrome-tls-boringssl`.

A server sees the TLS ClientHello before any header, and on HTTP/2 the SETTINGS frame and the first HEADERS frame too. Before this change, every Rust network spoke rustls: Discord, Messenger, Instagram, TikTok, Web Push, link previews, and WhatsApp through whatsapp-rust's own transport and ureq. Its JA3/JA4 and HTTP/2 frames are no browser's, while the headers said Chrome. TDLib linked OpenSSL.

### What changed

- **One TLS library: BoringSSL,** Chrome's own, built once in Nix (`nix/boringssl.nix`).
  - The source is the BoringSSL that `btls-sys` 0.5.6 vendors, with that crate's patches. Our patch (`nix/boringssl-chrome.patch`) adds what Chrome 159 sends and that BoringSSL lacks: a GREASE signature algorithm, the ML-DSA signature algorithms, and Chrome's trust anchor IDs. All three are sent only by contexts with GREASE on, which only our Chrome profile turns on.
  - The Rust side (`btls`, `wreq`) links this build through `BORING_BSSL_PATH`, so it compiles no copy of its own.
  - TDLib links the same build in place of OpenSSL (`nix/tdlib.nix`, `nix/tdlib-android.nix`). `libtdjson.so` keeps its copy's symbols to itself (`--exclude-libs`), so the process exports one set. The two copies are the same version from the same source.
  - Android builds the same BoringSSL per ABI, for both TDLib and btls-sys.
  - The browser build of TDLib (`nix/tdlib-wasm.nix`) keeps OpenSSL. TDLib uses it only for MTProto's own cryptography there, and the browser does the connection's TLS.
  - OpenSSL, rustls, ureq and native-tls are gone from the app's dependencies. In `Cargo.lock`, rustls and ureq remain only behind tdlib-rs's `download-tdlib` feature, which we do not enable. ring remains as AES-GCM and HMAC in TikTok and Messenger; it does no TLS.
- **`crates/chrome-net`** holds the Chrome profile, the WebSocket upgrade, and the tools that check them.
  - `Profile::for_user_agent` picks the Chrome major version that the User-Agent names. A User-Agent that names no Chrome gets the current one.
  - The TLS settings follow Chrome: cipher and signature-algorithm lists, GREASE, extension permutation, ECH GREASE, X25519MLKEM768 then X25519, P-256 and P-384, ALPN `h2` and `http/1.1`, ALPS with the new codepoint, Brotli certificate compression, OCSP and SCT requests.
  - The settings differ by era. Chrome 130 and older use the Kyber draft key share. Chrome 131 uses ML-KEM with the old ALPS codepoint.
  - HTTP/2 follows Chrome too: the SETTINGS values and their order, the 15 MB connection window, the pseudo-header order (`m,a,s,p`), and the HEADERS priority (exclusive, weight 256).
  - `client_builder(user_agent)` gives an HTTP client. Each network keeps sending its own headers, as before.
  - `websocket_client(user_agent)` with `websocket(…)` or `websocket_request(…)` gives a WebSocket. Like Chrome's WebSocket pool, it offers only `http/1.1`, with no ALPS. The upgrade request uses Chrome's header order.
- **Every network uses it:**
  - Discord: REST, the gateway, and remote auth.
  - Instagram and Messenger: HTTP, the DGW socket, and Messenger's E2EE socket and media.
  - TikTok: HTTP and push.
  - link previews (`linkmedia`).
  - Web Push (autopush).
  - WhatsApp: `crates/whatsapp/src/transport.rs` replaces whatsapp-rust's rustls transport and ureq client. The chat socket and the media and version requests now come from the current Chrome on Linux, which is what the linked device says it is.

### Evidence

- **Real Chrome:** Chromium 159.0.8154.58, headless, on this machine, against `crates/chrome-net`'s capture server (`cargo run -p crm-chat-chrome-net --example capture`).
  - The server logs the ClientHello and the first HTTP/2 or HTTP/1.1 request.
  - It serves a page over h2 that opens `wss://…/ws`, so one run captures both of Chrome's connection kinds.
  - The captures are `crates/chrome-net/tests/fixtures/chromium-159-{https,wss}.json`.
- **Chrome 159's page connection:**
  - JA4 `t13d1517h2_8daaf6152771_cb7bf5808d99`
  - Akamai HTTP/2 `1:65536;2:0;4:6291456;6:262144|15663105|0|m,a,s,p`
- **Chrome 159's WebSocket connection:** ALPN `http/1.1` only, with no ALPS. Its JA4 without the session-resumption extension is `t13d1516h1_8daaf6152771_5b37b36a67c0`. Chrome had resumed the session, so the capture also has `pre_shared_key`.
- **Ours:** `crates/chrome-net/tests/fingerprint.rs` runs our client against the same server and compares it with the captures. `nix flake check` runs it (cargoTests). It compares:
  - the cipher list
  - the set of extensions (Chrome and we both shuffle their order on every connection)
  - each extension's content: groups, key shares, signature algorithms with GREASE and ML-DSA, ALPN, ALPS, certificate compression, supported versions, PSK modes, trust anchor IDs
  - each extension's length
  - the JA4
  - the Akamai string, the HEADERS priority, and the header order of the page request and of the WebSocket upgrade

  Two things are left out of the comparison. The ECH GREASE length varies from connection to connection in Chrome as well. The PSK extension is present only on a resumed session.

  Ours equals Chrome 159 on all of the compared parts, with the same JA4 on both connection kinds.

### Live check, 2026-12-20

`nix run .#integration-test-networks`. Scenarios that failed were run again on the base commit (9c44d07, rustls and OpenSSL) and compared.

- **WhatsApp, full set:** 77 of 97 scenarios passed over the new transport and HTTP client.
  - The base fails the same way in 10 of the 20 that failed: pushes within 10 seconds, the lost network, message order, and others.
  - "Reading the chat here tells B" failed once and passed when run again.
  - The others were not run on the base. They are refused by configuration (logging out), not in the network half yet (ending a session), about transfer progress, which `crates/whatsapp` never reports, or push scenarios like the ones the base fails.
- **Telegram, full set, TDLib on BoringSSL:** 159 of 193 passed.
  - 20 of the failures also fail on the base.
  - Three failed on the branch only (a restart, ghost mode, two notifications) and passed when run again.
  - The others were not run on the base: log-in secrets that are not configured, steps the network half does not have, and FLOOD_WAIT on push registration.
  - The runner aborted while exiting, after its results: TDLib's receiver thread against its static destructor. A run with the OpenSSL TDLib aborted in the same race.
- **Discord, Messenger, Instagram, TikTok:** not run live. Unit tests only.

### A pasted session

A session the person pastes (`paste-login.md`) goes on as the browser its cURL copy names, and else as a login by QR code does: this app's own Chromium on Linux. The network can see that session move between browsers; that file has the risks.

### Gaps left

1. **The extras of our patch are Chrome 159's and process-wide.** These are the ML-DSA signature algorithms and the trust anchor IDs. A session whose User-Agent names an older Chrome (157 and 158 are in use) gets them too. Those versions' hellos were not captured, so whether they sent the extras is not checked.
2. **Sessions from the WebKitGTK login windows** keep a WebKit User-Agent (see Messenger and Instagram) but get the current Chrome's TLS. Before this change, rustls did not match them either. The windows' own traffic goes through WebKitGTK and GnuTLS, which we do not control.
3. **No permessage-deflate** on WebSockets. Chrome offers it, but the WebSocket libraries we use do not speak it. Otherwise the upgrade headers and their order are Chrome's.
4. **Session resumption** (PSK on a reconnect) was not compared with Chrome's.
5. **The APK was not built.** Its TDLib (`nix/tdlib-android.nix`, now on BoringSSL) builds on x86_64 only, and this work was done on aarch64. Checked on aarch64: BoringSSL for arm64 Android builds, and `crates/chrome-net` compiles and links against it with the environment `nix/android-app.nix` sets.

## Load on the networks, and stopping on a warning

Branch `t3/network-safety`, items 2, 4, 5 and 6 of `beeper-research.md`'s ranked list. The pauses are in `crates/network/src/pace.rs` and are kept per account in `pace.json`, so a restart of the app does not shorten them. Tested against local stand-ins only; no live run yet.

### Full reloads (Messenger, Instagram)

A **full reload** loads the network's web page for its tokens and does the first sync behind it. A **reconnect** opens the socket again with what the last page gave.

- **A dropped socket reconnects at once** and loads no page.
- **A loaded page is kept for 24 hours**, over restarts of the app. A tab left open is the same thing.
- **The app reloads by itself once an hour at most** (`RELOAD_EVERY`). An hour is the public default of the mautrix-meta bridge. A page the server answered with something else is tried again after 5 minutes, doubling up to the hour.
- **The person's own action waits for nothing:** a login, or "Try again".
- **A refused login gets one full reload** with a new page before the account counts as logged out, once an hour at most.

### Requests per connect and reconnect

"Before" is read from the code at 9c58071. "After" is counted by the tests against a stand-in (`page/against_server.rs` in both crates). For Messenger they leave the encrypted chats' socket out: it is one more socket and one key request per connection, before and after.

| | Before | After |
|---|---|---|
| Instagram, first connect | 1 page, up to 10 list pages, up to 20 chat reads, 1 socket | 1 page, 1 list page, 1 socket. Older list pages follow slowly, once |
| Instagram, dropped socket | the same again | 1 socket |
| Instagram, app restart within a day | the same again | 1 socket, and 1 list page only when an unknown chat wrote |
| Messenger, first connect | 1 page, 1 socket, 4 sync requests | the same |
| Messenger, dropped socket | the same again | 1 socket, 2 sync requests |
| Messenger, app restart within a day | the same again | 1 socket, 4 sync requests, no page |

### A network that wants the person first

`Connection::ActionRequired`: a checkpoint, a consent page, a phone number to verify. The account is paused, not logged out, and the session stays.

- **Nothing goes out for the account:** no sync, poll, send or push registration.
- **The app shows it** above the chat list, with the network's own page to open and "I've done it". We never answer a challenge.
- **It looks again** after 5 minutes, doubling up to 20 hours, or at once when the person says it is done. Said while a look is under way, that brings one more after it, however often they press: the answer coming may be from before they did it. X and LinkedIn begin the look again instead, as their client may be waiting out a limit. A check that comes back within a day goes on from the last pause.
- **What counts as one:**
  - Instagram: a redirect to such a page, or `checkpoint_required`, `challenge_required`, `consent_required`, `feedback_required` in an answer.
  - Messenger: a redirect to such a page, or an answer that names one (`checkpoint_url`, `redirect`).
  - Discord: `required_action` in READY, `USER_REQUIRED_ACTION_UPDATE`, or REST error 40002. The Gateway connection stays open while it lasts, silent but for heartbeats, so the end is heard at once. If it drops, it is only made again to look.
- **A captcha on one Discord request** is that request's failure, with a text that says so. Unread counts stop for the run when one meets it.
- **Texts sent meanwhile:** Messenger and Instagram queue them, and they show as sending. Messenger's queue is in memory, so closing the app loses it. Discord has no queue: the send fails and says the account is paused.

### Only assumed about the networks

- That a page's tokens still work after hours, and that Messenger goes on from old sync cursors.
- The shapes of facebook.com's checkpoint answers, and that Discord uses 40002 only for the account itself, not for one server's rules.
- That a page opened in the person's own browser clears a check on our session. A check tied to our session may need the app's own login window.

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

1. **`capabilities` is 2047, not 1767421.** Discord's value adds bits that change the shape of events (`DEBOUNCE_MESSAGE_REACTIONS`, `PASSIVE_GUILD_UPDATE_V2`, and others), so adopting it means handling those shapes first.
2. **No `launch_signature`.** It comes from the `libdiscore` wasm module, which we do not run.
3. **No `qos_token`, no op 41,** and no `gateway_connect_reasons` detail beyond the field.
4. **`X-Discord-TC`, `X-Routing-Key`** are not sent.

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

1. **The login window is WebKitGTK.** It sends no client hints and has a Safari-like user agent. A session from the window is a consistent WebKit browser (no hints are invented for it), but it is not Chrome. That is fine as long as later requests stay WebKit, which their headers do. Their TLS is Chrome's (see the TLS section, gap 2).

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

## Instagram: request headers and pacing

Client hints are under "Messenger and Instagram" above. This section covers the rest of the request headers, and how often we ask.

### What instagram.com sends

From today's bundle (`instagram-web/js/5.js`):

- **GraphQL (`/graphql/query`)** goes through the page's Relay environment (`PolarisRelayEnvironment`, `RelayFBNetwork`).
  - From Relay: `X-FB-Friendly-Name`, and `X-Root-Field-Name` only when the query's metadata names one.
  - From `RelayAPIConfigDefaults.customHeaders`: `X-IG-App-ID: 936619743392459` and `X-IG-D: www`.
  - From the environment: `X-CSRFToken` (the `csrftoken` cookie), `X-IG-App-ID`, and `X-IG-Max-Touch-Points: String(navigator.maxTouchPoints)`. That is `"0"` on a desktop without a touch screen.
  - From `getAsyncHeaders`: `X-FB-LSD`, and `X-ASBD-ID` (`BDHeaderConfig.ASBD_ID`, `"359341"`). Two more come only behind switches: `X-FB-Entry-Nonce` (justknob 7189) and `x-suz` (9203).
- **REST (`PolarisInstajax`,** used for push registration and the `/api/v1/` calls), in this order:
  - `X-Mid`, only while cookies are not yet confirmed.
  - `X-CSRFToken`.
  - `X-Instagram-AJAX`: `InstagramWebPushInfo.rollout_hash`, the same number as `client_revision`. On POSTs only.
  - `X-IG-App-ID`, then `X-ASBD-ID`.
  - `X-BLOKS-VERSION-ID`, only when the caller asks and justknob 1126 is on.
  - `X-IG-WWW-Claim`: the claim Instagram last set (response header `x-ig-set-www-claim`), else `"0"`.
  - `X-Web-Device-Id`, only if `sendDeviceIdHeader()`.
  - `X-Web-Session-ID`: `WebSession.getId()`, `<session>:<tab>:<page>`, three 6-character base-36 words. The GraphQL form's `__s` is the same value (`getAsyncParams`, `js/9.js`: `__s=o("WebSession").getId()`).
  - `X-IG-Max-Touch-Points`, then `X-Requested-With: XMLHttpRequest`.
- **Realtime.** Messages arrive over the gateway socket (`gateway.instagram.com/ws/lightspeed`, pinged every 10 s). Encrypted chats use `web-chat-e2ee.instagram.com`.
  - No polling of the inbox was found in the scripts read. The inbox loads its next page of chats as the person scrolls.

### What we sent

- **GraphQL:** everything above except `X-IG-Max-Touch-Points`.
- **Push registration (Instajax):** no `X-Web-Session-ID` and no `X-IG-Max-Touch-Points`, and the headers in a different order.
- **At each connect:** up to 10 chat-list pages (500 chats), back to back. Then up to 20 chat histories to count unread messages and catch up the chats the page had open, also back to back.
  - Discord's catch-up was the same burst before its pacing commit.

### Changes made

- **`X-IG-Max-Touch-Points: 0`** on every GraphQL call (`client.rs` `api_headers`) and on push registration (`api::MAX_TOUCH_POINTS`).
- **Push registration** sends `X-Web-Session-ID`, which is the page load's `__s` (`PageRequests::session`). Its headers are now in `PolarisInstajax`'s order (test `the_headers_are_the_web_pages`).
- **A connect goes on from the last one** instead of reading the list again: see "Load on the networks". What is still read behind the person is spread out (`page.rs` `paced`):
  - each further chat-list page waits about 1.2 s;
  - each chat read for unread counts or catch-up waits about 0.7 s;
  - every pause is 0.8 to 1.6 times its base, never the same twice (test `requests_nobody_asked_for_come_at_an_uneven_beat`).

### Gaps left, by detection impact

1. **TLS and HTTP/2 fingerprint.** Another branch is moving this to BoringSSL with Chrome's fingerprint.
2. **The www-claim is always `"0"`.** We never store `x-ig-set-www-claim`. Only push registration uses Instajax, once per address, so this is minor. A new tab also starts at `"0"`.
3. **A chat deleted elsewhere** goes from our list only when the whole list fits one read, and an unread older chat found by the slow pass shows 1.
4. **Checkpoints** (`checkpoint_required`, `challenge_required`) and **action blocks** (`feedback_required`, "Please wait a few minutes") are what Instagram answers when it scores an account.
   - instagrapi's advice is "Avoid repeated fresh password logins. Save settings and reuse the same device/session identity", with one IP per account and volume raised "over days, not minutes" ([best practices](https://subzeroid.github.io/instagrapi/latest/usage-guide/best-practices/)).
   - instaloader warns that "restarting or reinstantiating Instaloader often within short time is prone to cause a 429" ([troubleshooting](https://instaloader.github.io/troubleshooting.html)).
   - The app stops on both ("A network that wants the person first").
   - Our login window shows Instagram's own checkpoint page. A test run must never log in again to get past one.

## TikTok

No traffic: the accounts are blocked. The sources are our code, and public write-ups and open-source clients. Where those sources disagree with each other, it is said.

### What tiktok.com's web IM client does

- **HTTP:** protobuf POSTs to `im-api(-<region>).tiktok.com`:
  - `/v2/message/get_by_user_init` (cmd 203, the inbox);
  - `/v1/message/get_by_conversation` (cmd 301);
  - sends.
  - The envelope carries `aid 1988`, `device_id`, an ordered header map with `Web-Sdk-Ms-Token`, and a rising `sequence_id`. Source: catbus, a port of cv-cat's client ([im.ts](https://github.com/cv-cat/catbus/blob/HEAD/src/platforms/tiktok/web/im.ts)).
- **WebSocket:** `wss://im-ws(-<region>).tiktok.com/ws/v2`, with `aid=1459`, `fpid=9`, and `access_key` = md5(`fpid` + app key + device id + salt).
- **Signing:** the web SDK wraps `fetch` and appends `X-Dynosaur`, `msToken`, `X-Bogus=1` and `X-Gnarly` (Evil0ctal's [tiktok_sign.py](https://github.com/Evil0ctal/Douyin_TikTok_Download_API/blob/main/src/dtk/signing/native/tiktok_sign.py), from webmssdk 2.0.0.561). Older write-ups compute a real `X-Bogus` per request; the newer SDK puts one only on the socket handshake (`frontierSign`).
- **Tokens:**
  - `msToken` is minted by the SDK's report endpoint and rotated through the `x-ms-token` response header, every few requests.
  - `ttwid` comes as a cookie with the first page, or from `ttwid/check`.
  - `verifyFp` and `s_v_web_id` are `verify_…` strings the page makes.
  - The web `device_id` is a random 19-digit number that starts with 7. TikTok-Api uses a random one too; no source shows a registration call for it.

### What we do

The client already follows all of the above:

- `aid` 1988 over HTTP and 1459 on the socket;
- the same `access_key`;
- `X-Bogus=1` with `X-Gnarly` and `X-Dynosaur`;
- `msToken` taken from `x-ms-token` (`web.rs`);
- the ticket guard on sends (`guard.rs`).

The open points from the first pass still stand: the signer's environment is a Chrome profile while the session may come from WebKitGTK, and the query fixes the screen and platform.

**Pacing before this change:** a look at the inbox every 60 s (every 300 s once the socket has delivered a message), and exactly 1 s between pages. That is a machine's even beat.

### How TikTok scores activity

TikTok publishes no numbers for personal accounts.

- **Message limits.** Rule violations lead to "a restriction on sending direct messages". Strikes "expire from an account's record after 90 days" ([enforcement](https://newsroom.tiktok.com/account-enforcement-system?lang=en-GB)).
  - A message request cannot be sent if you are banned from messaging, blocked, or the person does not take requests.
  - Business integrations get "up to 10 messages" per 48 h until the person replies ([Chatfuel](https://chatfuel.com/docs/tiktok/messaging-rules-for-tiktok)). That is business only, but it shows the shape of the limits.
- **"Maximum number of attempts reached"** limits logins, codes and resets, per device, number, e-mail or IP. It lasts from under an hour to 24 h, and retrying extends it (secondary sources only).
- **"You're visiting too frequently"** and the slider captcha follow rapid repeated logins, new devices or browsers, and emulators (secondary sources only).
- **Our block** followed test runs that logged in and out and sent many messages in a short time. All of the above points at that pattern, not at a header.

### Changes made

The inbox look and the pause between pages are now uneven (`page/live.rs` `paced`, 0.8 to 1.6 times their base; test `looks_at_tiktok_at_an_uneven_beat`).

### Recommended pacing once the block lifts

1. **Open the saved session.** Never log in again in a test run, and never log out.
2. **At most one short run a day.**
   - Send at most a handful of messages, to the other test account only. That account already follows and has written back, so no message request is involved.
   - Leave at least 20–60 s between sends, and vary the gap.
3. **No new-device logins in a row.** If a login is needed, do it once, in the login window, by hand, and wait a day before automated sends.

## WhatsApp

The owner's belief is that WhatsApp has no bot detection. The evidence says otherwise. Nothing shows a ban only for being a library rather than a browser. But WhatsApp checks the client's identity when it connects, scores behaviour, and warns or bans accounts for "unauthorized tools".

### Evidence

- **WhatsApp's own pages:**
  - "WhatsApp uses both machine learning technology and reports from users to detect and ban accounts that send unwanted automated messages" ([faq 5957850900902049](https://faq.whatsapp.com/5957850900902049)).
  - "Your account may be temporarily or permanently banned if you link to an unofficial WhatsApp app or website" ([faq 1217634902127718](https://faq.whatsapp.com/1217634902127718)).
  - A restricted account cannot start chats with new contacts "or use linked devices", and "may also be logged out of some companion devices" ([faq 717472490411581](https://faq.whatsapp.com/717472490411581)).
  - These were read through search excerpts; the help pages do not render for a fetch.
- **The 2019 white paper** ("Stopping Abuse"): bans "at registration, during messaging, and in response to user reports", with over 75% "without a recent user report". Its examples include a new account messaging "dozens of recipients who do not have the sender's account in their contacts", and "100 messages in 15 seconds".
- **whatsmeow and Baileys trackers:**
  - **"Your account may be at risk … using unauthorized tools",** including accounts that were only replying or idle: [whatsmeow #807](https://github.com/tulir/whatsmeow/issues/807), [#810](https://github.com/tulir/whatsmeow/issues/810) (May 2025), and [Baileys #2658](https://github.com/WhiskeySockets/Baileys/issues/2658) (June 2026, 2 alerts in 700 instances). A Baileys maintainer calls it "mostly a behavioral issue".
  - **"You have been logged out for using an unofficial app"** (`stream:error 503`): [whatsmeow #561](https://github.com/tulir/whatsmeow/issues/561).
  - **Bans after bulk sends,** and "blocked again after just 9 messages": [Baileys #2850](https://github.com/WhiskeySockets/Baileys/issues/2850). Also a ban after 5 messages to strangers: [whatsmeow #465](https://github.com/tulir/whatsmeow/issues/465).
  - **Error 463, a "reach-out timelock" on messages to new contacts,** which counts messages without privacy tokens (`tctoken`) as reaching out: [Baileys #2441](https://github.com/WhiskeySockets/Baileys/issues/2441), [whatsmeow #1197](https://github.com/tulir/whatsmeow/issues/1197).
  - **Identity checks at connect:**
    - an old version gets 405 `client_too_old` (whatsmeow #415 … #1164);
    - Baileys' stale built-in version locked every user out on 30 Nov 2026 ([#2943](https://github.com/WhiskeySockets/Baileys/issues/2943));
    - `webSubPlatform` `WIN32` or `DARWIN` from a library gets 428 before the QR ([#2677](https://github.com/WhiskeySockets/Baileys/issues/2677)).

### What WhatsApp Web sends, and what we send

From `whatsapp-web/js/3.js`. The device's `UserAgent` comes from `getDeviceInfo` in the web worker, a bundle the page did not load; its values below are whatsmeow's and Baileys', which are taken from the web client.

| Field | WhatsApp Web, Chrome on Linux | Ours (whatsapp-rust 0.8, `session.rs`) |
|---|---|---|
| `UserAgent.platform` | `WEB` | `WEB` |
| `UserAgent.appVersion` | `2.3000.<client_revision>`, now 1060085773 | Fetched from `sw.js` at most once a day; if the fetch fails, the connect fails rather than send an old version. The built-in fallback is 1054751086. |
| `releaseChannel` | from `getReleaseChannel()` | `RELEASE` |
| `mcc`/`mnc` | `000`/`000` | `000`/`000` |
| `osVersion`, `osBuildNumber` | `0.1` (whatsmeow, Baileys) | `0.1.0` |
| `device` | `Desktop` | `Desktop` |
| `phoneId` | not set | not set |
| locale | the browser's | `en`/`US` |
| `WebInfo.webSubPlatform` | `WEB_BROWSER` | `WEB_BROWSER` |
| `DeviceProps.os` | `WAWebBrowserInfo().os`: UAParser's OS name, `Linux` | `Linux` |
| `DeviceProps.version` | the OS version if it is all digits and dots. Linux's is `x86_64`, so none is sent | `0.1.0` (whatsapp-rust's default; the override cannot clear it) |
| `DeviceProps.platformType` | `CHROME` | `CHROME` |
| `historySyncConfig` | about a dozen `support*` flags, some behind switches, and `storageQuotaMb` | whatsapp-rust's `default_history_sync_config`, the static flags without the storage quota |
| WAM telemetry (`w:stats`) | sent | not sent |

### WhatsApp presence

WhatsApp Web says `available` while its page is in use and `unavailable` otherwise. whatsapp-rust says `available` on every connect by itself, unless told not to. We did not tell it, so the account showed online at every connect, also when a push woke the app with no page to correct it. WhatsApp also stops notifying the phone while a companion is `available`.

Now (`crates/whatsapp/src/presence.rs`):

- The one place that builds a client (`session.rs`, `bot`) sets `PresencePolicy::Manual`.
- `available` is sent only while the page wants it (on screen, ghost mode off) and the app is not in the background. Everything else is `unavailable`, which is also what a connect says first.
- WhatsApp forgets the status with the connection, so the wanted one is kept and said again after each connect. Before, the page said it only when it changed.
- **Android** also tells WhatsApp directly when the app is shown or left (`MainActivity.kt`, `onStart` and `onStop`). A page that is loading, frozen or gone cannot.
- **Desktop** tells the page when the window is hidden in the tray
  (`crm:app`, `desktop/src/background.rs`), and the page says it.
- Delivery receipts follow from the status: whatsapp-rust marks them `inactive` while `unavailable`, as WhatsApp Web does. So a sender's second tick may wait until the phone has the message.

Checked live on 2026-12-21 between the test accounts A and B (`push_check presence`), over the old transport and over Chrome's TLS:

| A | What B sees | What A gets of B |
|---|---|---|
| Connects in the background | A never online | No typing |
| Shown | Online at once | B's online status at once, and typing |
| Hidden | Offline | No typing |
| Shown again | Online | B's present status, and typing |
| Connection dropped while shown | Online again after about 6 s, by itself | Typing |

WhatsApp needs a moment after `available` before it passes on the other side's status and typing: what B did within milliseconds of A showing was lost, 3 s later it came. The presence and typing scenarios wait for that, and pass on WhatsApp.

### Gaps, by detection impact

1. **Behaviour.** This is what the evidence ties to bans: bulk or quick sends, messages to people who do not have the number, groups made or filled, and blocks or reports from recipients.
   - Our test runs message only between the owner's own accounts, which know each other, so this risk is low if runs stay small.
   - whatsapp-rust sends `tctoken` privacy tokens (`features/tctoken.rs`), which keeps messages to known contacts out of the 463 timelock.
2. **No WAM telemetry.** The web client reports usage statistics and we send none. whatsmeow contributors suspected this behind the "unofficial app" logouts. That is not proven. Sending WAM would mean making up usage data, which this project does not do.
3. **`DeviceProps.version` `0.1.0`** where WhatsApp Web on Linux sends none. It is sent only when linking and shows nowhere visible. Removing it needs a change to whatsapp-rust: `DevicePropsOverride` can set fields, not clear them.
4. **`osVersion` `0.1.0`** where whatsmeow and Baileys send `0.1`. Today's worker bundle was not read, so this is not confirmed. Overriding it means replacing whatsapp-rust's `ClientProfile`; that is left until the worker's `getDeviceInfo` is read.
5. **Locale fixed at `en`/`US`.** WhatsApp Web sends the browser's.

### Changes made

Presence, above. In the identity table, none: the version is not stale (it is read from `sw.js` daily and is fatal if missing), and the other mismatches need a change in whatsapp-rust or are unconfirmed.

## Telegram

Short, as the owner asked. These are facts with sources, not a reason to throttle tests.

- **Our identity.** Our own api_id (705358, `web/src/telegramApp.ts`) with `device_model` "CRM Chat", `application_version` "0.1.0", `system_language_code` "en", and an empty `system_version`.
  - TDLib fills an empty `system_version` from the OS ([setTdlibParameters](https://core.telegram.org/tdlib/docs/classtd_1_1td__api_1_1set_tdlib_parameters.html)).
- **Third-party api_id rules** ([API terms](https://core.telegram.org/api/terms)):
  - each app must use its own api_id (§2.1);
  - the title must not contain "Telegram" unless "Unofficial" comes first (§2.3);
  - no official logo (§2.4);
  - the app must say it uses the Telegram API (§2.2);
  - a client that shows channels must show their sponsored messages (§3.3).
  - The sanction is losing API access after 10 days' notice to the developer (§4).
  - "All accounts that sign up or log in using unofficial Telegram API clients are automatically put under observation" ([obtaining_api_id](https://core.telegram.org/api/obtaining_api_id)).
  - A TDLib maintainer calls a ban just for using a third-party app "a false claim" ([td #2940](https://github.com/tdlib/td/issues/2940)).
- **Logins.** About 5 login attempts per number a day, then a FLOOD error until the next day ([api/auth](https://core.telegram.org/api/auth)).
  - A new session cannot end other sessions for 24 h (`FRESH_RESET_AUTHORISATION_FORBIDDEN`, [auth.resetAuthorizations](https://core.telegram.org/method/auth.resetAuthorizations)).
  - A new session can start out "unconfirmed".
  - TDLib keeps the auth key in its database, so keeping the database is what avoids all of this.
- **`FLOOD_WAIT_X`** means wait X seconds ([errors](https://core.telegram.org/api/errors)). Telethon: "Nobody knows the exact limits".
  - For bots, Telegram's limits are one message per second per chat and 20 a minute per group ([bots FAQ](https://core.telegram.org/bots/faq)).
- **`registerDevice` flood.** The method page lists no limit.
  - TDLib does not call the server when the token is the same as last time (`DeviceTokenManager.cpp`).
  - So each call that reached Telegram carried a new address, and the scenario runner does make one: a new push receiver per run, and a new address for each "new address" step (`integration/networks/src/steps/push.rs`).
  - Keeping the run's push address across runs would avoid it.
- **Spam limits and freezes.**
  - Reports from people who got unwanted messages limit an account to messaging its contacts, for days, or for good on repeat ([faq_spam](https://telegram.org/faq_spam)). Check and appeal with @SpamBot.
  - Since 2025 an account can be **frozen**: read-only, with `FROZEN_METHOD_INVALID` and an appeal link in the app config ([api/auth](https://core.telegram.org/api/auth)).
- **April 2026:** Telegram started marking some users of unofficial clients to the people they talk to ([Meduza](https://meduza.io/en/news/2026/04/06/telegram-now-flags-accounts-using-unofficial-versions-of-the-app)). It is unclear whether every third-party api_id is marked.

## Test-run hygiene, all networks

What every network above rewards, and what got Discord, Messenger and TikTok accounts logged out or blocked:

1. **Reuse sessions. Never log in again in a run, and never log out a saved session.**
   - A login is the most watched event on every network: Telegram's daily login limit and 24 h rule, TikTok's "Maximum number of attempts", Instagram's checkpoints, WhatsApp's checks at linking.
   - Log in by hand, once, in the network's own window, and keep the session.
2. **One process per session folder.** Two processes on one session diverge (Discord's rotated token).
3. **Keep each identity stable:** the same browser, user agent, hints, device id and push address as the session was made with.
   - A new push address per run is what flooded Telegram's `registerDevice`.
4. **Human timing.**
   - Pauses that vary (`paced`, 0.8–1.6 times a base), never an even beat.
   - Seconds between sends, not milliseconds.
   - Catch-up and history reads spread out as a person opening chats.
5. **Small runs.**
   - A handful of messages, between the owner's own accounts that already know each other, with no new contacts, groups or message requests.
   - At most one live run a day on TikTok, Instagram and Messenger. Discord, a few a day.
   - Telegram and WhatsApp as their limits allow.
6. **Quiet hours.** Run when the account's person would be awake in its time zone, not at 4 a.m. for days in a row. An account that never sleeps does not look like a person.
7. **Stop at the first warning.**
   - A captcha, a checkpoint, FLOOD_WAIT over a minute, "account at risk", a 401 or a 405.
   - Stop the run, show the network's own page, and wait a day. Never retry in a loop.

## What needs the owner

- **Log in again:** Discord `account1` and Messenger `a2`. Use the login window (Discord: Add account → Discord → "Log in with email or phone instead"), or the CLI's CDP login, so the session is the browser that logged in.
- **Try Discord's login window** in the desktop app. Any captcha or code Discord asks for is shown in that window.
- **Messenger pushes for encrypted chats:** these need the Messenger Android login and FCM, as mautrix-meta found. Deciding on that is the owner's call.
- **TikTok:** wait out the block, then test with a few slow, human-paced runs only.
- **Messenger plain-chat pushes:** to check this path, someone must send A a message in a chat that is not encrypted while A is offline. A's `push.json` still names the probe's address from the live check. Nobody listens on it any more, and the next address the app gives replaces it.
- **WhatsApp has detection.** WhatsApp's own pages and the library trackers show bans and "unauthorized tools" warnings, mostly after bulk sends or messages to strangers, sometimes on idle accounts. Keep WhatsApp runs small and between the owner's own accounts.
- **WhatsApp identity details** (`DeviceProps.version`, `osVersion`): these need a change in whatsapp-rust (upstream or a fork). Decide whether they are worth that.
- **Telegram test pushes:** keep the scenario runner's push address across runs, so `registerDevice` is not called with a new token each run.
- **Quiet hours** for live runs (the hygiene list above): decide the hours per account.
