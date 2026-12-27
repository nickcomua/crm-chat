# Several networks

Status: confirmed design. Decided by the owner in five interview rounds;
shared understanding accepted on 2026-12-15. Vocabulary: `GLOSSARY.md`
(Network, Account, Link preview, Link media). Decision record: [ADR 0003](../adr/0003-several-networks-one-chat-list.md).

The product adds WhatsApp, Instagram, Messenger, Discord and TikTok accounts
next to Telegram ones. Research reports with sources were collected on
2026-12-15 and are summarised under "Research".

## Accepted

- **One chat list.** Chats from every account on every network share the one
  chat list. Each chat carries its network's badge, and the list filters by
  network. A per-network switcher was rejected (ADR 0003).
- **Native shells only, no relay.** A network whose servers refuse a page on a
  foreign origin works in the desktop and Android shells only; the web shell
  says the network is available in the app. No server ever holds an
  account's session (ADR 0003). Research found that all five networks refuse
  the web shell today (Origin checks, CORS, HttpOnly cookies).
- **Discord in our terms.** A Discord server is a forum and its text channels
  are its topics. A DM is a dialog; a group DM is a group. A Discord channel
  is never a channel (a channel is a broadcast chat).
- **Login.** A QR code where the network has one (WhatsApp, Discord,
  TikTok), scanned with the network's phone app. Otherwise the network's own
  login page in an in-app window, keeping the cookies it sets (Instagram,
  Messenger). Discord offers its own login page in a window too, next to
  its QR code (approved by the owner on 2026-12-20, `client-identity.md`).
  The page never shows its own password form for another network.
- **One page model, routed by network.** Each network is its own Rust crate
  (`crates/whatsapp`, `crates/discord`, `crates/instagram`,
  `crates/messenger`, `crates/tiktok`). It turns its chats, messages and
  media into the page's model, which moves from `crates/telegram` into
  `crates/core`. The shells route each command by the account's network, so
  the page's chat, message, media and Player code serves every network.
  This foundation lands first.
- **Rust only, our own code.** Every network client is Rust, shared by the
  desktop and Android shells. Go or Python sidecars are not shipped.
  Existing implementations are used to prove a route works and as a running
  reference to compare against, never copied: mautrix/meta is AGPL-3.0, and
  the repository keeps its own licence. The Instagram and Messenger clients
  are written from captured traffic and Meta's own web client.
- **All networks in parallel.** After the foundation, one worker per network.
- **First milestone per network.** Login; chats in the chat list with the
  badge; history; live updates; sending and receiving text; viewing received
  photos, videos, voice messages and files; sending photos, files and voice;
  replies and reactions. Each passes a live test against two throwaway
  accounts. Edits, deletes, typing and read receipts come next.
- **Throwaway accounts.** Two per network, created by the owner, who
  completes each QR or login window when a worker shows it. What must be
  stored goes into BWS, like the Telegram test accounts. Real accounts only
  after the tests pass.

## Research (2026-12-15)

| Network | Route | Licence of reference | Effort | Notes |
| --- | --- | --- | --- | --- |
| WhatsApp | `oxidezap/whatsapp-rust` (Rust port of whatsmeow) | MIT | M | QR and phone-code pairing, Signal, app state and history sync, media. Pre-1.0. Linked device logs out after 14 days without the phone. |
| Discord | Own client: `twilight-model` types plus user-account payloads (READY, read states, lazy guilds), QR remote auth | ISC / MIT references (arikawa, discord.py-self) | M–L | Third-party clients break Discord's terms; browser-like TLS and `X-Super-Properties` lower the risk. No E2EE for messages. |
| Instagram | Own client from the web client's new 2026 DM protocol; mautrix/meta `instameow` as reference | AGPL (reference only) | L | Cookie login. Instagram dropped E2EE on 2026-05-08. Protocol churns often. |
| Messenger | Own client over Meta's gateway WebSocket; E2EE 1:1 chats on the WhatsApp protocol (whatsapp-rust's Signal stack) | AGPL (reference only) | XL | 1:1 chats are E2EE by default, so encryption is required. Old encrypted history comes from the encrypted backup, with its PIN or recovery code (built, switched off: see below). |
| TikTok | Own client for the web IM protocol (`im-api`, `im-ws`, protobuf) with web request signing | MIT references (ReLttk, xgnarly-decoded) | L | No E2EE. Highest ban and captcha risk; signing changes often; may need a browser-like TLS fingerprint. |

Reports: kept outside the repository (agent scratchpad), one per network.

TikTok's DM protocol and what it lacks: [tiktok-dm.md](tiktok-dm.md).

How each network's own client presents itself (headers, identity, token rotation, push), how ours compares, and the gaps left: [client-identity.md](client-identity.md).

## Link media

- **Telegram's link preview first.** A message's link preview (TDLib's
  `messageText.link_preview`, typed `LinkPreviewType`) is drawn in every
  shell. Its pictures and media are Telegram's files and download through
  TDLib like any message file. Today Telegram gives YouTube Shorts and
  YouTube Music a YouTube player preview with a thumbnail, Spotify a card,
  TikTok nothing (since early 2026) and Instagram usually nothing.
- **A downloader for four sites.** In the desktop and Android shells,
  `crates/linkmedia` (Rust) downloads the media behind TikTok, Instagram,
  YouTube Shorts and YouTube Music links: the video, the music, or every
  photo of a collection (with a TikTok slideshow's music). Instagram uses
  the person's Instagram account when one is in the app. The owner accepts
  that sites change and the extractors need fixing; their terms forbid
  downloading.
- **Only when asked.** Nothing is fetched from a link's site until the person
  presses play or download on it, or taps its preview card in an app, so a link arriving in a chat contacts no
  one. `network-access.md` is rewritten to say so.
- **Kept as regular media.** Downloaded link media is kept with its message,
  plays in the bubble (video, photos as an album) and in the Player (music),
  shows in the chat profile's media and music tabs, and forwards as a real
  file.
- **One press plays.** Play on a link downloads its media and then plays it:
  a video in the viewer, music in the Player. A kept file has a negative id
  the network does not know; `file_piece` reads those from the disk
  (`kept_piece` in `crates/telegram/src/chat_view.rs`).
- **Tested with made-up sites.** In the mock build the real downloader and
  muxer run against files a local server gives
  (`integration/ui/links.mjs`, `$CRM_CHAT_MOCK_ROOT/links.json`):
  `scenarios/ui-only/link-media.feature`.
- **The web shell** has no downloader (the sites refuse the page): it shows
  Telegram's link preview, and a tap opens the link.
- **Spotify is parked**: [KAM-140](https://linear.app/kaminazuma/issue/KAM-140/play-spotify-links-download-the-tracks-audio).
  librespot (Rust, MIT) can download Spotify's own audio with a Premium
  account; a YouTube Music match is the alternative. Until then a Spotify
  link shows Telegram's card only.

How it is built (Telegram messages; other networks' messages have no
button yet):

- The card is core's `LinkPreview` on the message (TDLib conversion in
  `crates/telegram/src/link_preview.rs`, drawn by `web/src/linkPreviewView.ts`).
- `link_media_sites` in `desktop/src/linkmedia.rs` says which links have a
  button, from the URL; `telegram_link_media` downloads on the press, with
  progress as a file's, and keeps the files beside kept secret media under
  negative file ids (`crates/telegram/src/linked.rs`). History, the profile's
  Media and Music tabs and their counts carry it as the message's
  `linkMedia`; a forward sends the kept files as new media (an album for a
  collection), with the message's text as the caption.
- The page shows each item as a line of its own (`linkItems` in
  `web/src/linkMedia.ts`), so the bubble, the viewer, the Player and the
  profile treat it as Telegram's media.
- Instagram links use the Instagram account in the app, read through
  `crates/instagram`'s `Session` from `<app data>/instagram/<account>/`.
  Without one they go logged out.
- A reel, post, story or link shared in an Instagram chat is a link card
  (`Share` in `crates/instagram`). Its download is kept in the account's
  `linked/` directory, with the message.

## Foundation (landed)

- The page model is in `crates/core`, with `Network` and `Account.network`;
  `crates/telegram` re-exports it.
- The page routes an account's commands to `<network>_<command>`
  (`web/src/telegram.ts`); `desktop/src/networks.rs` documents the contract
  and is where a network's commands are registered.
- `web/src/networks.ts` holds what each network has; `web/src/networkLogin.ts`
  is where a network's login view goes. Add account chooses the network.
- Every account's chats share the chat list; once the accounts are on more
  than one network, rows carry their network's mark and the folder tabs list
  the networks.
- `docs/plans/network-access.md` is rewritten for several networks, with a
  list of each network's hosts to fill as the clients land.

## Messenger's chat list

Two Lightspeed databases make it (`crates/messenger/src/mailbox.rs`): the
mailbox (1) has groups and unencrypted chats with their messages, the
encrypted chats' metadata (95) has the encrypted ones, which most one-to-one
chats are. Its `updateOrInsertThread` rows (thread type 15, or 16 for a
group) have no message, and a thread key that is not the other person's id:
`verifyHybridThreadExists` gives that. So a new login lists every encrypted
dialog, without its earlier messages: those are in the encrypted backup (next
section). Encrypted groups are listed but cannot be read yet. Each first
sync asks for 15 threads per page, and older pages are not fetched.

When an account cannot be loaded, the log has `crm-chat: messenger: …` with
the step and kind of error (`diag.rs`: no ids or contents), and the page shows
`LiveEvent::Trouble`'s sentence over the chat list.

## Messenger's encrypted backup

Older encrypted messages are in the backup Meta keeps for the person and
cannot open itself. `crates/messenger/src/backup` opens it with the PIN or the
40-character recovery code, adds this app to it as one more device, and pages
old messages into the local history (`e2ee/history.rs`) as the person scrolls
up. Its module docs have the steps, the formats and what is uncertain.

**It is off, and nothing of it has spoken to Meta.** `backup::LIVE` in
`crates/messenger/src/backup/mod.rs` is `false`: no request leaves
(`requests.rs` is the only sender and checks it), the page shows no "Restore
earlier messages", and the CLI's `backup` commands refuse. Turning it on needs
the account owner's word first. It is tested against a stand-in server on this
machine (`backup/tests.rs`), published test vectors (OPAQUE, HPKE's and the
message format's drafts) and made-up vault certificates.

Rules the code keeps:

- One press is one attempt. A PIN login is never repeated, not after a dropped
  connection either; the person presses again.
- The attempts left are asked first. With 3 or fewer, or when Messenger does
  not say, the PIN is not sent.
- Only the new device is added. No PIN, recovery method or setting changes,
  and no message is uploaded.
- The PIN and the code are not stored or logged. The backup's keys are in
  `backup.json` in the account's directory (this user only), and go with it on
  logout. The device stays listed in the backup at Facebook.

The page (`web/src/backup.ts`) asks `messenger_backup` whether to offer it,
where an encrypted chat's local messages begin. `messenger_backup_check` and
`messenger_backup_restore` do the rest; then `messenger_messages` has the
older pages. `preview.html?screen=backup` (and `backup-code`, `backup-pin`,
`backup-unfinished`) shows it.

The first live try, once approved, with the CLI and one account:

1. Set `LIVE` to `true` in a local build only. Run `backup status`: it reads,
   and proves the first two requests. Stop if it fails or logs out.
2. `backup code`, with the recovery code: it uses no PIN attempt. It adds the
   device. If its answer is lost, `backup finish` repeats that one request.
3. `history e:<person> --before …` for old messages.
4. The PIN only after that works, on an account not restored yet (a restored
   one asks nothing): check the attempts, then `backup pin`, once.

Not built: the oldest message format ("Echo") and expired media links (such
messages say they cannot be read here yet, such files do not load),
encrypted groups, correcting a mistyped recovery code, new vault roots, and
taking the device out of the backup again.
