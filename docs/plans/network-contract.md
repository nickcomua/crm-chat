# One network contract, one scenario list, two test halves

Status: being designed (decisions below are settled; open questions are
listed at the end).

## Goal

1. One Rust trait every network implements: the ones we have (Telegram,
   WhatsApp, Messenger, Instagram, TikTok, Discord) and any added later.
2. The behaviour the app promises, written once as plain-text scenarios,
   including what no test covers today: unread counts, read on another
   device, read receipts, push and notifications (per chat, last messages,
   cleared when read), catch-up after offline, muted chats, groups.
3. One integration test in two halves that run the same scenarios:
   - **UI half:** the real shell and page, with a mock network behind the
     trait.
   - **Network half:** each real network through the trait, no UI.

## Where things stand (2026-12-19)

- No trait. WhatsApp, Messenger, Instagram and TikTok each have a
  `page::Accounts` with the same method names by convention; Telegram's
  `Client` differs (API credentials, many more methods); Discord has no
  crate-level layer (its page API is the Tauri commands in
  `desktop/src/discord.rs`). The contract is prose in
  `desktop/src/networks.rs`. Android push reaches three networks through a
  string-matching macro (`with_accounts!`, `desktop/src/push.rs`).
- Scenarios exist for Telegram only (`integration/qr-login.mjs`,
  `media.mjs`, `features.mjs`), driven through the UI against a real
  second account. The other networks have hand-run Rust examples with
  different coverage. Nothing checks unread counts (except Instagram's
  `instagram_read_check`), read on another device, notifications, catch-up
  after offline, muted chats or groups. Example of what slipped through:
  Messenger's encrypted chats always report 0 unread
  (`crates/messenger/src/kept.rs`, `chat_list`), so neither the chat list
  nor push notifications show them.

## Decisions

1. **The trait is the one seam.** The shells (desktop, Android) reach every
   network only through the trait (`dyn` network). The UI half runs the
   real shell with a scripted mock network that implements the same trait
   and plays the other person. The network half calls the trait directly
   with two real test accounts. So the page, the IPC, the shell's Rust glue
   (dispatch, Android push and notifications) are all under the UI half;
   the web shell needs the mock built for wasm too.
2. **A core trait plus capability traits.** Every network implements the
   core (accounts, chat list, history, live updates, send, mark read,
   react, files, connection, push). Features only some networks have
   (edit, forward, polls, search, stickers, scheduling, …) are traits of
   their own that a network hands out through accessors such as
   `fn edits(&self) -> Option<&dyn Edits>`. What a network supports comes
   from the types; the page's feature list (`featuresOf` in
   `web/src/networks.ts`, kept by hand today) is generated from them. The
   mock implements every capability, so the UI half covers every feature.
3. **Scenarios are Gherkin `.feature` files** in one folder: plain English
   Given/When/Then. The network half runs them in Rust (cucumber-rs)
   against the trait with two real accounts; the UI half runs them in Node
   on `integration/driver.mjs` against the shell with the mock. Each step
   is bound in both halves, and a check fails the build when a step lacks a
   binding in either, so the halves cannot drift.
4. **The shared list is behaviour seen through the network** (messages,
   unread, read receipts, notifications, reconnect, …) and runs in both
   halves. A scenario that needs a capability is tagged
   `@needs:<capability>` and is skipped, and reported as skipped, on a
   network without it. Pure presentation (photo zoom, player seek, the
   composer keeping focus, Android Back) is a separate UI-only suite, also
   run on the mock, outside the shared list.
5. **Login is one state machine in the core trait.** `begin_login(id,
   method)` and `submit(id, input)` answer an `AuthStep`: a QR link, a code
   wanted, a password wanted, a web page to open, or done. The shell's
   login window (Messenger, Instagram, TikTok) is only how it answers "open
   this page": `finish_window(id, cookies, identity)`. Telegram's API id
   and hash are given once when its network is built, so every login call
   has the same shape. The mock walks the same states, so the UI half
   covers every kind of login.
6. **Push and notifications are in the core trait**, three methods:
   - `set_push_address(id, address)`;
   - `pushed(id, payload) -> Vec<NoticeGroup>`: from the push alone,
     without connecting, possibly empty (Telegram through TDLib, Instagram
     from its payload, today);
   - `notices(id) -> Vec<NoticeGroup>`: the whole truth once caught up:
     which chats show a notification, with their last unread messages;
     any notification not in it comes down.

   `notices` has a default made from the unread chats and their history
   (today's `desktop/src/notices.rs`), which Telegram overrides with TDLib's
   notification groups. Notification scenarios assert on `NoticeGroup`s in
   the network half and on Android's notifications in the UI half.
7. **Steps reach the other person (B) through one `Peer` interface**:
   send, reply, edit, delete, react, read, type, go offline, push to A, and
   what B saw (receipts, delivered text). In the network half B is the
   second real test account through the same trait. In the UI half B is the
   mock's other side: a `mock-network` crate built only into test builds
   (a cargo feature), keeping its state on disk so restart scenarios work,
   driven by the Node runner over a test-only localhost control port
   (forwarded over adb on Android).
8. **A third actor, "A elsewhere"**: account A on another device, for
   read elsewhere, sent elsewhere, notifications coming down. In the network
   half it is a second saved session of test account A (a second TDLib
   database, second cookies, a second linked WhatsApp device), kept with
   the other test secrets. Where a network cannot hold two sessions, those
   scenarios are tagged `@needs:second-session` and skipped (reported).
9. **Web Push is Rust only; the Kotlin code goes.** The receiver (Mozilla's
   push service, as Sunup uses it) and the decryption (`aesgcm` and
   `aes128gcm`) are Rust. The network-half harness registers A's push
   address with its own receiver, takes A offline, lets B send, then
   decrypts the push and asserts on `pushed(A, payload)`, `notices(A)` and
   the time it took. On Android the app's keys and decryption move to Rust
   too: the UnifiedPush `KeyManager` in Kotlin only hands the sealed push
   and the key calls to Rust over JNI, and `integration/push-probe`
   (Kotlin) is removed. One decryption, tested once. The aim is no Kotlin of
   our own beyond what Android requires. On the phone the distributor stays
   the patched Sunup (github.com/nickcomua/sunup) for now.
10. **When each half runs.** The UI half (mock: no accounts, no network)
    runs in `nix flake check`, on the web and desktop shells, headless, so
    every change and every PR goes through it. The network half (real
    accounts, secrets, rate limits) is a manual app,
    `nix run .#integration-test-networks` (`CRM_CHAT_NETWORKS=messenger,…`
    picks networks), run before merging a change to a network crate, with
    its result noted in the PR. The Android UI half runs when a device is
    attached (opt-in, as today).
11. **All of it, in parallel where the work allows.** First the contract
    (the trait with its capabilities, and the scenario list), since
    everything else builds on it. Then, side by side: the mock network and
    the UI half; each network moved onto the trait with its network half
    passing (Messenger, with its encrypted-chat unread fix, Instagram,
    WhatsApp, TikTok, Discord, Telegram); push in Rust. Last, one
    dispatcher over `dyn` network replaces the per-network Tauri commands,
    `with_accounts!` and the JNI push branches.

## Open questions

- How scenarios are written so both halves run them.
- Login in the trait (QR inside the crate vs a login window in the shell;
  Telegram's API credentials).
- Push and notifications in the trait.
- Where the mock lives and how a test scripts it.
