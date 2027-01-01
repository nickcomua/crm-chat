# Vendored tdlib-rs

Upstream: https://github.com/FedericoBruzzone/tdlib-rs tag v1.4.0
(`73f220ae28dfd612e1e6ca6f9adfb4b69d411477`). License: MIT OR Apache-2.0.
The license files in this directory are the upstream ones.

`tdlib-rs/tl/api.tl` is TDLib `td/generate/scheme/td_api.tl` from the commit
pinned in `nix/tdlib.nix` (TDLib 1.8.71). `tdlib-rs` generates Rust types from
that file at build time.

Regenerate it from the pinned TDLib source:

    nix run .#regenerate-tdlib-bindings --accept-flake-config

Run that from this repository. It copies `td_api.tl` over `tdlib-rs/tl/api.tl`.
The next native build regenerates the Rust bindings.

Local patches:

- The pkg-config dependency is `tdjson` 1.8.71 so the crate links the
  Nix-built library.
- `tdlib-rs-gen` generates functions that return `Err` instead of panicking
  when TDLib answers with an error or a response that does not decode
  (`decode_response` and `decode_ok` in `tdlib-rs/src/lib.rs`). A dropped
  request also returns `Err`.
- Functions TDLib documents as "Can be called synchronously" also get a
  `name_sync` variant that runs through `td_execute`. The raw `execute` and
  `send_json` entry points are no longer public, so callers use typed
  functions only.
- Every generated enum has `tl_name()`, which returns its TL constructor (the
  JSON `@type`).
- On `target_os = "emscripten"` the build script links one static archive,
  `libtdwasm.a`, from `TDLIB_WASM_DIR` (built by `nix/tdlib-wasm-archive.nix`)
  instead of probing pkg-config.
- `receive_payload(timeout)` returns one raw payload, so a single-threaded
  caller can drain TDLib with a 0 timeout and pass each payload to
  `decode_incoming`. On emscripten, `main_timeout()` returns TDLib's scheduler
  timeout through the archive's `crm_td_main_timeout` shim.
- On emscripten, requests are queued instead of passed to `td_send` at once;
  `flush_sends()` hands them to TDLib. The caller's `td_receive` may be
  suspended (JSPI) inside TDLib's scheduler while other tasks send requests,
  so the receive loop flushes before each receive. `set_send_waker(fn)`
  registers a function called whenever a request is queued, so the loop
  wakes for it instead of waiting for its next poll.
- `wake_receive()` ends a `receive` that is waiting (a request to a client id
  that cannot exist, whose answer is dropped), and `send_close(client_id)`
  closes a client for a caller that reads the payloads itself, so the receive
  thread can close every client and end before TDLib's statics are destroyed
  at exit.
