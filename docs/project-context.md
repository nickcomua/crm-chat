# Rebuild context

Read this before changing shells, the Rust core, or Telegram behavior. The product being rebuilt is a local messaging client: Telegram, and WhatsApp, Instagram, Messenger, Discord and TikTok accounts next to it in one chat list (`docs/plans/networks.md`, ADR 0003). Three shells open one page. Vocabulary is in `GLOSSARY.md`.

## Do not revive the legacy stack

The old product lives at `~/Documents/crm-chat-legacy`. Use it as a reference. Do not import its history or port its architecture. Do not copy Clerk, Convex, or other legacy credentials into this repo. Telegram application credentials are the exception: they are not secret, so they are committed in `web/src/telegramApp.ts` and built into the website and the desktop shell. See `docs/secrets.md`.

Legacy shape: a React + Vite page talked to self-hosted Convex over WebSocket. A Rust worker talked to Telegram with grammers and to Convex with the Rust SDK. Clerk authenticated humans. The worker used Clerk machine-to-machine JWTs. Convex was the database, file store, and queue: worker jobs subscribed to `pendingWork` queries and spawned a tokio task per entity. There was no separate durable-workflow runtime and no worker HTTP API.

Legacy layout:

- `bins/crm-chat-web` — React, TanStack Router, shadcn/ui, Clerk, Convex React SDK
- `bins/convex-backend` — schema and functions. Tables included humans, robots, clients, chats, messages, phoneAuths, qrAuths, and notifications
- `bins/crm-worker` — DialogSync, ChatScanner, MediaDownloader, UpdateListener, ProfilePhotoSync, PhoneAuth, QrAuth
- `libs/messanger-interface` — messenger traits. Do not port this trait
- `libs/messanger-telegram` — grammers implementation
- `libs/convex-typegen` — Rust types generated from the Convex schema
- Optional Elasticsearch embeddings and Sentry

Login was phone-code or QR, then dialog sync, history scan, live updates, and media download. Summaries of promises, plans, and recurring topics were the product goal. Those behaviors are later tickets, not the current shells.

## This repo

Public `nickcomua/crm-chat`, empty history. `main` moves only by pull-request merge. A ruleset blocks direct pushes, including from admins, and requires the `check` workflow. Do not merge to `main` and do not push `main`. Do not open or update a pull request until the local CI job has passed: `nix flake check`, `nix build .#website .#desktop`, and `nix develop -c true`.

- `web/` is the web shell: an Effect UI (`effect/ui`) page with browser Telegram login and a Telegram Web chat shell. Read `web/AGENTS.md` and `web/node_modules/effect/AGENTS.md` before changing it. No React. The `check` workflow deploys it from `main` to GitHub Pages (https://nickcomua.github.io/crm-chat/). See `docs/secrets.md`.
- `desktop/` is the desktop shell: Tauri 2, packaged with crane as `cargo tauri build --no-bundle`. The Nix package is the app. AppImage and deb are withdrawn. It opens the same page in a webview. Telegram runs natively: Tauri commands call `crates/telegram` linked against native TDLib, which connects to Telegram over TCP. No wasm is involved. Each other network's client is its own Rust crate (`crates/whatsapp`, `crates/instagram`, `crates/messenger`, `crates/discord`, `crates/tiktok`), reached through `<network>_<command>` Tauri commands that `desktop/src/networks.rs` routes; those networks work in the desktop and Android shells only. The wrapper puts GStreamer's plugins (base, good, bad, libav) on `GST_PLUGIN_SYSTEM_PATH_1_0`: WebKitGTK plays audio and video through them, and without them its web process crashes at the first player. The live scenarios in `integration/` run in this app as well as the website (`docs/plans/web-telegram.md`).
- The Android shell is the same Tauri app built for Android (`desktop/gen/android`, `nix/android-app.nix`): one APK for arm64 phones and x86_64 (Waydroid). Telegram runs natively through the same Tauri commands, with TDLib built for Android. `.#android` is the unsigned APK and `nix run .#android-install` signs and installs it. Every push to `main` publishes it, signed, as a GitHub release. The live scenarios run in its test build as well (`CRM_CHAT_SHELLS=android`). See `docs/plans/android.md`.
- `crates/core` is the shared Rust core (`crm-chat-core`). It compiles for Linux and wasm32. It holds the page model: what every network's client hands the page (accounts and their `Network`, chats, chat previews, messages, media, live events, polls, profiles, search results, topics), as the JSON the page decodes. `crates/telegram` fills it from TDLib and re-exports it; each network's crate fills it from its own protocol. TypeScript types for `ChatId`, `ChatKind`, `Chat`, `Network` and `Account` are generated from it and committed at `web/src/generated/core.ts`. Beside the types it has one set of rules, reminders and snoozed chats (`later.rs`, `docs/plans/reminders-and-limits.md`); no fixture function, no chat-list API, no sockets, no grammers. Design: `docs/plans/shared-core.md`.
- Rust checks use crane, fenix, and `cargo clippy --all-targets -- --deny warnings`.
- One dev shell: `nix develop` (`nix develop .#web` on aarch64-linux adds the browser Telegram client for the dev server), plus `nix develop .#android` for the Tauri CLI's Android commands. Acceptance is `nix build` of the website and desktop package, plus `nix flake check`, which builds the APK on x86_64-linux. A launched window is not the acceptance test.
- No Convex, no Clerk, and no worker. The Telegram application ID and hash are not secret. They live in `web/src/telegramApp.ts` and ship in every website build and the desktop shell. A static host such as GitHub Pages has no other way to supply them. The page never asks for them. Only the integration tools still read `TG_ID` and `TG_HASH` from BWS. See `docs/secrets.md`.
- Effect skills are real files in `.agents/skills/`. Effect UI documentation and source ship inside `web/node_modules/effect/`.

What a person does with messages and chats (reply, edit, delete, react, forward, albums, search, Telegram folders, pins and the Archive, stickers, kept copies of edits and deletes, ghost and streamer mode) is in `docs/plans/messaging-features.md`.

The page adapter is `web/src/telegram.ts`. It routes each command by the account's network: `telegram_<command>` for a Telegram account, `<network>_<command>` (`whatsapp_messages`) for the others, with the same arguments and results. `web/src/networks.ts` says what each network has, and the page hides what a network lacks. In the desktop shell it calls Tauri commands backed by TDLib (`docs/plans/tdlib.md`), one database directory per account. In the browser it runs that same client and TDLib as WebAssembly in a worker and keeps each account in the Origin Private File System (Emscripten WasmFS with a patched toolchain, see `docs/plans/tdlib.md`). The core stays free of any protocol. The page passes the built-in application API ID and hash (`web/src/telegramApp.ts`) to the client.
