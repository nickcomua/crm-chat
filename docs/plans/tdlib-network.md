# TDLib network: Telegram only

TDLib connects to Telegram's data centers and to nothing else. Upstream TDLib
also reaches Microsoft, Google, Firebase and Cloudflare, and resolves host
names through the system resolver and DNS-over-HTTPS. That leaks every user's
IP address and the fact that they run a Telegram client to those companies and
to the local DNS server. `nix/tdlib-telegram-only-network.patch` removes all of
it.

`nix/tdlib.nix` applies the patch to the pinned source with `applyPatches`, so
`tdlib.src` is the patched tree. Every TDLib build takes that source:

- native `.#tdlib`: the desktop app, the Rust tests (`telegramTests`), the
  dev shell, and the integration helper
- Android `libtdjson.so` for each ABI (`nix/tdlib-android.nix`)
- wasm (`nix/tdlib-wasm.nix`, which adds its OPFS patch on top) and the merged
  archive (`nix/tdlib-wasm-archive.nix`, which compiles a shim against its
  headers)

The `tdlib-pin` check still compares the native and wasm sources. Both are the
patched tree.

## What was cut

| Path in TDLib 1.8.71 | Hosts | Now |
| --- | --- | --- |
| `td/telegram/ConfigManager.cpp`: `get_simple_config_impl`, reached from `get_simple_config_azure`, `_google_dns`, `_mozilla_dns`, `_firebase_realtime`, `_firebase_firestore` (`_firebase_remote_config` is commented out upstream) | `software-download.microsoft.com` (Host `tcdnb.azureedge.net`), `dns.google`, `mozilla.cloudflare-dns.com` (TXT `apv3.stel.com`), `reserve-5a846.firebaseio.com`, `www.google.com` (Host `firestore.googleapis.com`) | Fails at once with error 400. No actor, no lookup, no socket |
| `ConfigRecoverer::loop` calls one of the above every 5 to 30 seconds (5 minutes more while the client is offline) once TDLib has been "connecting" for 5 seconds (20 with `expect_blocking` off) | as above | Still runs. Each attempt fails at once and changes nothing |
| `tdnet/td/net/Wget.cpp`: `Wget::try_init`, TDLib's HTTP(S) client | any URL | Returns an error before parsing the URL. Nothing is resolved or opened |
| `tdnet/td/net/GetHostByNameActor.cpp`: `GoogleDnsResolver` (DoH) and `NativeDnsResolver` (`getaddrinfo`), behind `GetHostByNameActor::run` | `dns.google`, system DNS | `run` refuses any host that is not an IP literal. An IP literal resolves to itself |
| `td/telegram/net/ConnectionCreator.cpp`: `get_dns_resolver`, used by `ping_proxy` and `loop` (the active proxy) | the proxy's host name | Through `GetHostByNameActor`: proxies must be given as an IP address |
| `td/telegram/net/ProxyChecker.cpp`: `test_proxy` calls `IPAddress::init_host_port` directly | the proxy's host name | Through the `getaddrinfo` change below |
| `tdutils/td/utils/port/IPAddress.cpp`: `init_host_port`, the only `getaddrinfo` call in TDLib | any host name | Native and Android pass `AI_NUMERICHOST`: IP literals only, never a DNS query. The wasm build is unchanged (below) |

## What stays

- MTProto to data center IP addresses: the built-in `get_default_dc_options`,
  the `dc_options` Telegram sends in `help.getConfig` (CDN data centers
  included), and `ConnectionCreator::on_dc_update` (an `ip:port` from a push).
  These are IP addresses. None of them is resolved.
- `ConfigRecoverer` asking a known data center for `help.getConfig`. That is
  MTProto to Telegram.
- Proxies whose server is an IP address: SOCKS5, HTTP and MTProto. The fake-TLS
  domain inside an MTProto secret is only sent as SNI to the proxy's IP.
- The wasm build. Its data centers are `{pluto,venus,aurora,vesta,flora}.web.telegram.org/apiws`
  over WebSockets, and the browser resolves those names. `getaddrinfo` keeps
  names there (`#if !TD_EMSCRIPTEN`). TDLib's own fetchers are cut there too:
  the simple config already did nothing under Emscripten, and `Wget` and
  `GetHostByNameActor` fail as on native. Proxies are unsupported in that build
  anyway.

## Not a TDLib connection

These came up in the audit and need no patch:

- `#url#` files (`FileManager::register_url`, from a remote file id that is a
  URL). `FileGenerateManager` hands them to the client in
  `updateFileGenerationStart`; TDLib downloads nothing. Our client does not
  handle that update, so such a file never generates.
- Remotely generated files (`WebFileDownloadGenerateActor`) use
  `upload.getWebFile` over MTProto. Telegram fetches the URL, not TDLib.
- `WebProxyManager` listens on `127.0.0.1` for a web proxy that the client's
  page relays. It opens no outbound connection and is used only when such a
  proxy is added.
- Payment `tokenize_url` (`smart-glocal.com`) and the `t.me`, `x.com`,
  `youtube.com` and `instagram.com` strings are returned to the client, never
  fetched.

## How it was checked

Native `libtdjson.so`, patched and unpatched, was driven through
`testProxy`, `pingProxy` and `addProxy` with host names, then left
"connecting" for 25 seconds so `ConfigRecoverer` asked for a simple config. It
ran under `strace` in a user and network namespace with no network and the
`nscd` socket hidden, and it never logged in.

- Unpatched: it read `/etc/resolv.conf` and `/etc/hosts`, tried the `nscd`
  socket, made 24 connections to a DNS server on port 53, and logged
  `Request simple config from https://dns.google/...`.
- Patched: no resolver file read, no `nscd`, no port 53. The only connections
  were to DC 1 (`149.154.175.50` and `2001:b28:f23d:f001::a`, ports 443, 80,
  5222) and to the proxy given as `127.0.0.1`. The simple config failed at
  once with the error above.

With a proxy chosen (`crates/telegram/src/proxy.rs`), a new account's client
was started six times the same way: under `strace`, in a namespace with only
its loopback, with a SOCKS5 proxy at `127.0.0.1:1080` that nobody answers at
(the ignored test `a_new_account_reaches_for_its_proxy_only`). Every
connection was to the proxy, none to a data center.

A signed-in test account was traced on 2026-12-23
(`crates/telegram/src/proxy_trace.rs`, ignored, run by hand). It read chats
and loaded small photos again, since files have connections of their own. The
proxies ran on the same machine, one of each kind.

| What was done | To the proxy | Past it |
| --- | --- | --- |
| No network, a proxy that does not answer: SOCKS5, HTTP, MTProto | 9, 9, 12 | 0 |
| SOCKS5 from the start; HTTP and MTProto chosen while signed in | 6, 9, 4 | 0 |
| The proxy ends while signed in, about a minute and a half each: SOCKS5, HTTP, MTProto | 64, 66, 164 | 0 |
| The proxy is back: SOCKS5, HTTP, MTProto | 6, 6, 5 | 0 |
| No proxy chosen | 0 | 5 |
| SOCKS5 chosen while connected directly | 8 | 0; the old direct ones closed within 0.02 s |
| Closed and opened again behind SOCKS5 | 4 | 0 |

No name was looked up and no datagram sent. With the proxies removed the
account connected directly again. Not traced: Android, uploads and MTProto
proxies with a fake-TLS secret.

The `tdlib-pin` check fails if the native, wasm and Android sources differ or
the patch is missing from them.

## Cost

If every built-in and saved data center address is blocked, TDLib can no longer
learn new addresses from outside Telegram, and it keeps retrying the addresses
it has. Proxies given by host name stop working; give their IP address. Both
are accepted. The app can look a proxy's name up when the person agrees to
it: their DNS server then learns the name, and TDLib still gets the address.
