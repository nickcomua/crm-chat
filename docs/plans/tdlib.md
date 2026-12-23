# TDLib

Telegram goes through TDLib 1.8.71, pinned in `nix/tdlib.nix`. The latest git
tag is v1.8.0 from 2021-12-29. That client cannot talk to current Telegram.
The flake pins the commit that set the CMake version to 1.8.71
(`f10611ee1f03f91ddae8185483a1ccfd3d664668`, 2026-11-21). Every build of it
(native, Android, wasm) is patched so TDLib connects only to Telegram's data
centers by IP: no DNS, no DNS-over-HTTPS, no Azure or Firebase config
fetches (`docs/plans/tdlib-network.md`). What the app as a whole may contact
is in `docs/plans/network-access.md`.

`third_party/tdlib-rs` is FedericoBruzzone/tdlib-rs v1.4.0, with `tl/api.tl`
replaced by that commit's `td_api.tl`. The crate generates Rust bindings from
that file when it builds. Regenerate the scheme from the pinned source:

    nix run .#regenerate-tdlib-bindings --accept-flake-config

Run that from this repository. The next native build regenerates the Rust.

Native TDLib is `nix build .#tdlib`. The desktop shell links it and keeps one
database directory per account at:

    $XDG_DATA_HOME/app.crmchat.desktop/tdlib/<account-id>

`$XDG_DATA_HOME` defaults to `$HOME/.local/share`. The database encryption key
is empty, so the files are protected by the OS user account, not by a key in
this repo. `CRM_CHAT_TDLIB_DIR` overrides the directory for tests.

`nix run .#integration-test` copies that directory, then opens the copy with
TDLib and the SecretSpec application credentials (`TG_ID`, `TG_HASH`). It does
not read BWS session entries and it does not write to the saved directory. A
restored account must match the desktop `Authorized` shape: `_tag` is
`Authorized`, and `account` holds the id, title, and chats. The chat list must
contain at least one chat. One saved account approves a fresh QR login, and
that session must list chats too. See `docs/secrets.md` for the skip when
`TG_ID` and `TG_HASH` are both absent. If the directory has no logged-in
account, it prints `NEEDS TEST ACCOUNTS:` and exits 2.
`nix flake check` runs only the offline `shape` command. Log in once in the
desktop shell, or with
`nix run .#login-test-account --accept-flake-config -- <1|2>`. That command
writes account `1` or `2` into the same directory. It does not create, delete,
or change BWS entries.

The browser runs the same Rust client, `crm_chat_telegram::Client`, compiled
to `wasm32-unknown-emscripten` with TDLib linked into the same module
(`crates/telegram-web`). There is no hand-written JS bridge to TDLib: Rust
calls `td_send`/`td_receive` over FFI, and `emcc -sWASM_BINDGEN` generates the
module's JS API. The API is the desktop's Tauri commands, `invoke(command,
args)`, so `web/src/telegram.ts` has one path for both shells.

The build is pure Nix, cached per step:

- `nix/emscripten.nix`: Emscripten 6.0.13, the official emsdk binary release
  fetched by hash (nixpkgs stops at 6.0.9; wasm-bindgen's emscripten target
  needs 6.0.10+). Its system library cache (libc, libc++, compiler-rt, zlib) is
  prebuilt in the store and frozen (`FROZEN_CACHE`), so later builds neither
  rebuild nor copy it.
- `nix/openssl-wasm.nix`, `nix/tdlib-wasm.nix`: OpenSSL 1.1.0l and TDLib as
  static wasm libraries (`nix build .#tdlibWasm`). The browser build keeps
  OpenSSL: TDLib uses it only for MTProto's own crypto there, and the
  connection's TLS is the browser's. The native builds link BoringSSL
  (`nix/boringssl.nix`, `docs/plans/client-identity.md`).
- `nix/tdlib-wasm-archive.nix`: one `libtdwasm.a` with every TDLib library,
  OpenSSL and a shim for TDLib's scheduler timeout. tdlib-rs links it on
  emscripten through `TDLIB_WASM_DIR`; a dependency's build script cannot pass
  `--start-group`, so the archives are merged instead.
- `telegramWeb` in `flake.nix`: crane builds `crates/telegram-web` with its
  own fenix toolchain (so the emscripten target does not invalidate desktop
  builds) and `wasm-bindgen-cli_0_2_129`, matching `Cargo.lock` exactly.

TDLib's JSON is decoded in one place, `payload.rs` of
`third_party/tdlib-rs`, for updates and answers alike. People's messages nest
(formatted posts), the sender picks how deep, and the generated types are
large: an unoptimised build takes 0.6 MB of stack for a plain message and 2.1
MB for the deepest JSON serde_json reads, more than a usual thread has, and
running out ends the whole app. So decoding makes a stack of its own where the
thread's is too small, and a message content nested deeper than 64 is replaced
by an empty one before anything goes down into it: the message shows as a
"Long formatted post", as all of them do for now, and its chat opens. A payload
that cannot be read at all answers its request with an error. Telegram's own
limit is 16 levels of blocks and texts (`rich_message_depth_max`, a number
its server sends). The browser build has one stack of 8 MB instead.

On wasm the client has one thread. `crates/telegram/src/rt.rs` replaces the
tokio runtime and the blocking receive thread with JS `setTimeout` timers and
a local task that drains `td_receive(0)` when a request is queued, when one
of TDLib's WebSockets has an event, or at TDLib's scheduler timeout.

The module is linked with WasmFS (`-sWASMFS`), not Emscripten's legacy
filesystem. TDLib's databases live in the Origin Private File System: `open()`
mounts the WasmFS OPFS backend at `/tdlib`, and TDLib reads and writes those
files directly, so nothing is copied or saved later. OPFS calls are
asynchronous, so the module uses JSPI (`-sJSPI`): only the
`crm_run_suspendable` export may suspend. `rt::blocking` queues a closure for
it, and the receive loop and every file access in `crates/telegram` run that
way. Every suspended stack shares Emscripten's one shadow stack, so the
module's pre-js (`crates/telegram-web/pre.js`) runs these tasks strictly one
at a time. While `td_receive` is suspended, other tasks may run; tdlib-rs
queues their `td_send` calls and the receive loop hands them to TDLib before
the next receive.

`nix/emscripten-wasmfs-sockets.patch` makes this possible. Upstream WasmFS has
no sockets (every socket syscall returns `ENOSYS`, emscripten#22907) and its
`poll()` ignores readiness and timeouts (emscripten#28205). The patch adds a
socket file type over WebSockets, a port of the legacy filesystem's SOCKFS
client side, per-file `poll()` readiness, a backport of #28205's blocking
`poll()`, and OPFS files opened with sync access handles in a worker. It also
fills POSIX gaps TDLib hits: `open()` flags such as `O_DIRECT`, `/dev/urandom`
polling readable (OpenSSL's seeding), and renaming or unlinking files that are
still open (TDLib's binlog reindex), which OPFS refuses for open files. Sync
access handles exist only in dedicated workers, so `web/src/telegramWorker.ts`
runs the module and `web/src/telegramWasm.ts` forwards commands to it. The
worker holds a Web Lock so one tab at a time owns the files.

Sessions saved by the earlier IndexedDB (IDBFS) build are not migrated: log
in again. The old `/tdlib` IndexedDB database is left unused; clear the site
data to remove it.

`nix flake check` checks the module's wasm magic, its wasm-bindgen API, the
JSPI entry point, OPFS and WebSocket support, and the Emscripten version.
`checks.emscripten-wasmfs` builds `nix/tests/emscripten-wasmfs/sockets.c`
with the patched toolchain and runs it in node against a local WebSocket echo
server.
