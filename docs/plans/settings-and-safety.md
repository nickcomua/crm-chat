# Settings, safety and look

Items 50 to 61 of [telegram-gaps.md](telegram-gaps.md). What a network does
goes through the traits of `crates/network/src/settings.rs`; what is this
app's own (lock, look, automatic download, export, viewer) is for every
network alike.

## What a network does

One trait per matter, each reported as a feature and `None` by default:
`devices`, `ownDetails`, `privacy`, `blockedList`, `storage`, `secretChats`,
`chatKeys`, `proxy`, `accountPassword`, `passkeys`, `chatThemes`. Telegram and
the mock have all of them. The commands are answered in one place,
`crates/network/src/commands.rs`, for the desktop, Android and the browser.

The page: Settings → the account's card (`accountPanel.ts` and a file
per page), the proxy there and on the login screen (`proxy.ts`),
"Encryption" and "Chat theme" in a private chat's profile (`chatKey.ts`,
`look.ts`).

Whatever can lock an account or log it out (ending a login, the password, the
e-mail addresses, passkeys) is asked twice, and runs only on the mock. The
harness for real accounts has no code for these calls at all.

- **Storage.** Clearing takes only files the network can send again. Kept
  deleted messages, their media, saved self-destructing media and the music
  library stay; the page says so.
- **Proxy.** With one chosen, nothing goes to Telegram past it. Traced on
  Linux for a signed-in account through SOCKS5, HTTP and MTProto proxies, also
  while the proxy was gone and when one was chosen or changed; not traced on
  Android, and the page says so. A TDLib client
  that does not take it loses its network, and a list that cannot be read
  counts as "no network", not as "no proxy". A name is looked up only after
  the person agrees, since the DNS server learns it
  ([tdlib-network.md](tdlib-network.md)). It covers Telegram only.
- **Chat themes** are the network's, seen by both people. Its colours are
  checked before they reach a style. A shared background picture
  (`setChatBackground`) is not built.

## What is the app's own

- **App lock** (`appLock.ts`, `pinHash.ts`). The PIN is kept as
  PBKDF2-SHA256 with 600,000 rounds and a salt; it is redacted in the page's
  model, so no log can have it. It shuts the app at the start, by hand, and
  after a chosen idle time. After five wrong tries each next one waits, up to
  an hour. A recovery code is shown once when the lock is made: it opens the
  app and takes the lock away, and deletes nothing. A kept lock that cannot be
  read keeps the app shut. On Android a fingerprint can open it. It guards the
  window, not the files on the disk, and the settings say so.
  While it is locked, a notification says only "New message": no name, text,
  picture or reply field, and those already up lose theirs. A switch under the
  lock shows them. The page tells how the lock stands (`lockTold.ts`) and each
  shell keeps it, as without the page the app counts as locked:
  `desktop/src/app_lock.rs`, Android's `AppLock.hidesWords` (asked by
  `Notices.kt` alone), and a cache the site's push worker reads. Not covered:
  what the phone shows of a song or a voice message being played.
- **Look** (`look.ts`, its page `lookPage.ts`). Night by hand, as the device has it, or between two
  hours; text size; colour pairs; backgrounds, or an own picture. All colours
  and backgrounds were made for this app.
- **Automatic download** (`autoLoad.ts`). Photos and GIFs: always, not on
  mobile data, never. The rest waits for a tap, as before.
- **Save chat to files** (`export.ts`, `desktop/src/export.rs`). One chat, to
  a folder the person picks. Unopened self-destructing media is left out:
  loading it would open it. In the apps only.
- **Viewer** (`viewerWindow.ts`). Full screen, volume, and picture in picture
  where the engine has it. Android has no picture in picture yet.
- **Sharing in and shortcuts** (`shareIn.ts`, `ShareIn.kt`, `Shortcuts.kt`).
  Android. What is shared waits in the composer of the chat picked and is
  never sent by itself. Addresses of this app's own files are refused, so
  another app cannot have the person send them.
