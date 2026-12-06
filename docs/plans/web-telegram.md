# Browser Telegram login and chats (KAM-42, KAM-43)

`web/src/telegram.ts` is the page adapter. Both shells run the same Rust client (`crates/telegram`) behind the same commands: the desktop through Tauri with native TDLib, the browser through `crates/telegram-web`, that client compiled to wasm with TDLib linked into the module. One database directory per account; in the browser it lives in Emscripten's IDBFS at `/tdlib/<account-id>`, saved to IndexedDB. See `tdlib.md`.

The UI uses the Telegram application API ID and hash supplied at runtime by SecretSpec (`TG_ID` and `TG_HASH`). See `docs/secrets.md`. If that process was not started with `secretspec run`, the page asks for them instead. Enter a phone number with country code and the code Telegram sends, or choose QR and scan in Telegram → Settings → Devices → Link Desktop Device. Both paths handle a two-step verification password. New Telegram account registration is not supported: create the account in an official app first.

Pending codes stay in this tab. The TDLib database survives a reload through IndexedDB. The Model and input Messages wrap sensitive input in Effect Redacted; Foldkit runtime devtools and the Vite MCP relay are disabled. Do not enable devtools on accounts containing private data.

The browser talks to Telegram through TDLib's wasm client. There is no GramJS package, no Buffer polyfill, and no application backend. Serve on HTTPS or localhost so IndexedDB and Web Crypto are available.

Phone authentication uses `setAuthenticationPhoneNumber` and `checkAuthenticationCode`. Two-step verification uses `checkAuthenticationPassword`. QR uses `requestQrCodeAuthentication`; the page renders the `tg://login` link locally and polls the authorization state. Cancelling logs the client out and closes it. Authentication finishes before chat loading, so a chat-list error can be retried without another login.

Each account has its own list and selection. Refresh loads the main chat list through TDLib `getChats`. Users (including secret chats) map to Dialog; basic groups and megagroups map to Group; channels map to Channel. Unknown chat types are omitted. Peer IDs are namespaced by account id. Missing titles display “Unnamed chat”.

Opening a chat loads its newest 40 messages. Scrolling within five rows of the top loads the 100 before the oldest loaded one (`telegram_messages` with `before`), and an empty page marks the start of the chat. The thread is a virtual list keyed by message id, so a prepended page leaves the rows on screen in place; `preview.html?screen=huge` opens a 30,000-message fixture chat. `crm-chat-integration-desktop history [title]` pages whole chats with the shared client and prints counts and timings. Telegram rate-limits history requests (FLOOD_WAIT); TDLib waits those out, so a page can take tens of seconds when many are requested quickly.

The TDLib protocol (login phases, chat classification, history paging, previews) is tested in Rust, `crates/telegram`. `web/src/telegram.test.ts` pins the command layer both shells share. `nix run .#integration-test-web` logs the production website in by QR against Telegram and checks the chat list, history, scrolling back to the start of a chat (`CRM_CHAT_WEB_LONG_CHAT` picks a longer chat by title), reload and browser reopen. Mocked tests do not establish successful authentication against Telegram.

Application credentials are not copied into this repo; SecretSpec resolves the legacy BWS key names at runtime.
