# Forward anything anywhere, and stickers from every network

Two things that cross networks: a message forwarded to any chat of any
account, and one sticker panel for every network. Both live in
`crates/share` (`crm-chat-share`), above the network trait, so a network
says what it takes and nothing here knows how it sends.

## The pieces

- `crates/network` gained what a target says of itself: `takes(kind, mime,
  size)`, `sticker_spec()`, `markup()`, `upload_file` (from a path, not
  through the page), beside `upload_limit` and `sendable`.
  `markup.rs` reads and writes each network's formatting marks.
- `crates/share`: `forward.rs` (a run of messages to one chat, with its
  stage), `carry.rs` (one message made into what the target takes),
  `stickers.rs` (the app's shelf, and any sticker to any chat).
- `crates/stickers`: the shelf on disk, and conversion between WebP, PNG,
  GIF, Lottie/TGS and WebM.
- Both shells have one command, `across { command, args }`, which calls
  `crm_chat_share::run` (`desktop/src/share.rs`, `crates/telegram-web`).
- The page: `web/src/across.ts` (the calls), `forward.ts` (the picker, the
  runs and their tray), `stickerShelf.ts` (the panel).

## Forwarding

- **The picker** lists the chats of every account but channels. A tap on a
  chat sends at once, as before. The round tick at its end picks it instead;
  with one picked, taps pick too and a button says "Forward to N chats".
- **Within one account** the network's own forward is used, 100 messages at
  a time, and says whom it is from. Anything else is sent again as the
  user's own message. Two accounts of one network count as different, for
  one cannot forward what only the other can see.
- **The media goes as the best kind the target takes**: a GIF, else a video,
  else a file; a round video, else a video, else a file; a voice message,
  else audio, else a file. The bytes go from the client's file to the
  target's upload and are not re-encoded, except stickers.
- **When no kind fits** (too big, or no files at all): the message's link if
  it has one, else a clear reason. The size limit is asked before the file is
  downloaded, and again when the network had not said its size.
- **Text** keeps its formatting where the target has marks for it. One too
  long goes in several messages; a caption too long follows its media.
- **Polls** go as a new poll where the target has polls, else as text. What the
  target lacks is left out: anonymity off Telegram, quizzes where there are
  none. Votes and a time limit stay behind.
- **Places and contacts** go as the target's own kind, else as text: a place
  as its name, address and an OpenStreetMap link, a contact as name and
  numbers. A live location goes as the point it is at.
- **A refused poll, place or contact** goes in words too: Telegram takes no
  polls in private chats, WhatsApp no contact without a number.
- **Music** keeps its title, artist and cover on Telegram, the one network
  with fields for them. They come from the file's ID3 tags, else from its
  name ("Artist – Title"). Elsewhere the file's name and its own tags say it.
- **The six networks on the account kit** (Signal, Google Messages, Google
  Chat, Slack, LinkedIn, X) are sources and targets like the others. They
  have no forward of their own that this app uses, so all is sent again. X
  takes only photos, videos and GIFs. Their stickers go as pictures.
- **Nothing is held back.** What was sent to the person is theirs (the
  owner's decision, 2026-12-21): messages of protected chats, view-once and
  self-destructing media, secret chats and deleted messages kept here can all
  be forwarded and saved. Where the network's own forward refuses
  (`Forwards::forwards_itself`), the message is written again as a new one,
  without "Forwarded from", also within one account. View-once media arrives
  as ordinary media, and forwarding it does not open it, so its sender is not
  told. Only a message still being sent, or still scheduled, waits.
- **Failures** are kept per chat, in a tray that says why, with Retry for
  the messages that did not go.

`carry::pack` is where a new kind of message is taught to travel. WhatsApp's
"…: not supported here yet" stand-ins are refused with a reason, not sent as if
a person had written them.

## Stickers

- **The panel** has Recent, Saved (★), the account's own packs, then the
  packs of the other accounts, and a search by emoji or name.
- **Save sticker** is on any received sticker. Its file is copied into
  `<app data>/stickers`, so it outlives the message, the login and the
  network. The same sticker saved twice is one.
- **Conversion** runs on the device and only when the target needs it:

| Target | A sticker goes as |
|---|---|
| Telegram | a sticker: WebP, TGS and WebM as they are, the rest as WebP or WebM |
| WhatsApp | a sticker: WebP 512×512, still up to 100 kB, animated up to 500 kB |
| Discord | the server's own sticker where the account may; else a picture or GIF |
| Messenger | a picture (PNG) or a GIF, transparent where kept |
| Instagram | a picture (PNG), also of a moving sticker: it takes a GIF only as a file |
| TikTok | not offered |

- **Where they come from**: Telegram's packs, recents and favourites;
  WhatsApp's favourites, received ones and added packs; Discord's server stickers.
  Messenger and Instagram offer no list; a received one can be saved.

## Libraries

All are compiled in, and read untrusted files, so each is built with only the
loader that is needed.

| Library | Licence | For |
|---|---|---|
| ThorVG (`thorvg-sys`), the Lottie loader alone | MIT | drawing TGS and Lottie |
| libwebp (`webp-animation`) | BSD-3 | reading and writing WebP |
| libvpx, VP9 decoder and encoder (`nix/libvpx.nix`) | BSD-3 | WebM stickers |

The WebM container is read and written by our own `webm.rs`. The browser
build has none of these: it has Telegram only, which takes its own stickers.

**Size** (desktop, aarch64, 2026-12-21): the binary grew from 111.3 to 124.4 MB,
30.1 to 33.2 MB compressed. Code is 7.7 MB of it, the rest mostly symbols.
The libraries and `crates/stickers` are the small part. 4.8 MB is Telegram's
`Network` implementation: the desktop app did not use it before, so it was left
out, and now it stands beside the older `telegram_*` commands. One copy goes
when those commands go through the dispatcher. The APK is not measured.

## Tests

- `crates/share/tests/across.rs`: two mock networks, each kind across.
- `crates/stickers/tests/convert.rs`: each conversion on real sample files.
- `scenarios/ui-only/sharing.feature`: the app with two mocks.
- `integration/networks/examples/across.rs`: live, between two test accounts on
  two networks. All of it passed between Telegram and WhatsApp, both ways: text,
  media, stickers, a song, a place and a contact, and a WhatsApp poll in words
  (2026-12-21). Take both `live-*.lock`s first.
- `integration/networks/examples/small.rs`: live, a few chosen sends from
  Telegram to Discord, Messenger or Instagram, 30 seconds apart, ending at the
  first thing that goes wrong. Passed on 2026-12-21: Discord (photo, forward,
  song, poll, sticker) and Messenger (photo, sticker, GIF, file). On Instagram
  the photo and the GIF arrived; the sticker did as a file, and has gone as a
  PNG since, not sent live yet.
- `web/src/forward.test.ts`, `web/src/stickerShelf.test.ts`.
