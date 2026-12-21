# Signal, Google Messages and Google Chat

Status (2026-12-21): built and tested offline only. **No account of any of
the three has been used, and none of the services has been contacted.**
"Works" below means: against a fake of the service written for the tests,
through the same contract the page uses. The app calls the three networks
experimental ("Experimental: not yet tested with a real account") until a
real account has used them; the list is `EXPERIMENTAL` in
`web/src/networks.ts`.

| | Signal | Google Messages | Google Chat |
|---|---|---|---|
| Crate | `crates/signal` | `crates/gmessages` | `crates/gchat` |
| Login | QR code, as a linked device | QR code, as Messages for web | Google's own page in our login window |
| In ordinary builds | **No** (licence, below) | Yes | Yes |
| Older messages | No: only what comes after linking | Yes, from the phone | Yes, up to 1000 topics a chat |
| Text, replies, reactions | Yes | Yes (replies in RCS chats only) | Yes; replies go into the thread in spaces with threads |
| Photos, videos, files | Yes | Yes | Yes |
| Voice messages | Yes | Sent as an audio file | No |
| Edit | Yes | No | Yes |
| Delete | For everyone, or here | On this account's devices only | Own messages, for everyone |
| Read and delivery receipts | Both | Both, where RCS gives them | Read only |
| Typing | Both ways | Both ways, RCS chats only | Both ways |
| Mute, archive | Shown as not possible | Yes | No (mute is read, not set) |
| Works while the phone is off | Yes | No | No phone involved |
| Push while the app is closed | No | No | No |

None of them starts a chat with a new person or makes a group yet: chats
appear once they exist on the phone or in Google's own app.

## How it is put together

`crates/account-kit` implements the network contract
(`docs/plans/network-contract.md`) once: accounts on disk, a local store of
chats and messages, live events, files, uploads, drafts, search, login steps,
reconnects with growing waits. A network supplies a `Protocol` (the login) and
a `Client` (stay connected, send, tell what happened). The three registrations
are in `desktop/src/kit_networks.rs`.

An account is a directory, `<app data>/<network>/<account id>/`, readable by
its owner only. It holds the session, so copying it copies the login.

## Signal's licence: the owner decides

There is no other way to speak Signal's protocol than Signal's own library,
and writing our own cryptography is out of the question. The libraries used
are all **AGPL-3.0-only** (checked in their manifests and licence files):

- `libsignal` (Signal Messenger), v0.108.2
- `libsignal-service-rs` (Whisperfish), commit e4b545d5
- `presage` (Whisperfish), commit 81815abf

This repository is public and has no licence. A program that contains these
libraries may only be given to anyone, or offered to them over a network,
under the AGPL, with its complete source. So Signal is behind the cargo
feature `agpl-signal`, which is off and in no shipped build. The choices:

1. **Leave it off.** Nothing changes; Signal can still be used in a build made
   on one's own machine for oneself.
2. **Put the whole app under the AGPL-3.0** and turn the feature on. Everything
   linked into the app must then allow that, and everyone may reuse our code
   under the same terms.
3. **Ask Signal and Whisperfish for another licence.** Unlikely to be given.

Splitting Signal into a program of its own is sometimes suggested. Whether
that keeps the rest free of the AGPL is a question for a lawyer, not one this
document answers.

What is in the repository either way: the names and hashes of these packages
in `Cargo.lock`, and our own `crates/signal`, written against their public
interfaces. Their source is not in it. Cargo and Nix do download it with all
the other dependencies even when the feature is off; it is not compiled.

To build with Signal, for oneself (needs `protoc`, which the development shell
has):

```
nix develop --accept-flake-config
cargo tauri build --features agpl-signal     # in desktop/
```

## Signal

**Sources.** The documentation and interfaces of presage and
libsignal-service. mautrix-signal was read to learn which sync messages a
linked device gets. No code was copied.

**Checked offline.** Two stores exchanging encrypted messages through
libsignal, one-time keys used up, the last-resort key not accepting the same
first message twice, changed safety numbers, stale keys; and the translation
of every message kind listed in the table, from messages built by hand.

**Unproven until a real account is used.** Linking itself, the connection, and
everything that needs Signal's servers: sending, groups, attachments, contact
names. There is no fake Signal server in the tests.

**Not there.** Calls, stories, stickers from Signal's packs, message requests
as something separate (they are ordinary chats), history from the phone,
and deletes made by a group's administrator.

**A changed safety number** is trusted, with a note, as Signal's own apps do
for a contact nobody has verified.

**Risk to the account: low to moderate.** A linked device is an official
feature, and unofficial clients are used this way by many people. Signal does
not support them, and can unlink the device. It keeps at most five linked
devices, and removes one that has not been used for about a month. Never link
twice in quick succession: linking is rate limited.

**First login.**

1. Build with `agpl-signal` (above) and start the app.
2. Menu → Add account → Signal.
3. On the phone: Signal → Settings → Linked devices → Link a new device. Scan
   the code. If Signal offers to transfer messages, choose not to: this app
   does not take them.
4. The chat list is empty at first. Contacts and groups arrive within a minute
   or so; a chat is listed once something is said in it.
5. Send "test" to Note to Self, and look for it on the phone. Then have someone
   who expects it write to you.
6. To undo: the phone → Linked devices → CRM Chat → Unlink.

## Google Messages

**Sources.** Read for protocol knowledge, not copied:
[mautrix-gmessages](https://github.com/mautrix/gmessages) (AGPL-3.0, commit
203ca86), including its `.proto` files. Our message definitions
(`crates/gmessages/src/wire.rs`) are our own and hold only the fields used;
field numbers are facts of the protocol. The API key in `relay.rs` is the one
Messages for web carries in its page for everyone.

**Checked offline.** Against a relay and phone in `fake.rs`, which check the
token, the encryption, the signature of a renewal and the acknowledgements:
pairing, the chat list, history, text, replies, reactions, files both ways,
receipts, typing, mute, archive, deletes, a phone that sleeps, a phone that
unpairs, another browser taking over, restarts.

**Unproven until a real account is used.** That Google accepts our requests at
all, the version number we send, SIM selection on a phone with two SIMs, large
MMS and RCS files, and how often Google expects a renewal.

**Not there.** Pairing by Google account (only the QR code), editing, starting
a chat with a number, group creation, push.

**Risk to the account: low.** The phone keeps sending the messages itself, and
pairing is an official feature. Google does not support other clients and can
end the pairing. Messages cost what they cost on the phone. Only one paired
browser gets updates at a time: an open messages.google.com and this app take
over from each other.

**First login.**

1. The phone needs Google Messages as its SMS app, and a connection.
2. Close messages.google.com where it is open.
3. In the app: Menu → Add account → Google Messages.
4. On the phone: Google Messages → your picture → Device pairing → QR code
   scanner. Scan the code. It is renewed by itself while the page is open.
5. The chats arrive within half a minute. Keep the phone's screen on for this
   first time, in case its battery saver holds Messages back.
6. Send a text to a number of your own, first in an RCS chat, then by SMS.
7. To undo: the phone → Device pairing → the device → Unpair.

If "Your phone does not answer" stays, open Google Messages on the phone.

## Google Chat

**Sources.** Read for protocol knowledge, not copied:
[mautrix-googlechat](https://github.com/mautrix/googlechat) (AGPL-3.0, commit
a835bcc), above all its library maugclib and the field numbers in its
`googlechat.proto`. Our definitions are in `crates/gchat/src/wire.rs`. The API
key in `web.rs` is the one the web client carries in its page for everyone.
Google has a public Chat API, but it is for apps in paid Workspace accounts
and does not serve a person's own account.

**Checked offline.** Against a service in `fake.rs`, which checks the cookies,
the request token and the channel's session: the login's end, the chat list,
threads, text, replies in and out of threads, files both ways, edits that keep
their file, deletes, reactions, read marks, receipts, typing, a dropped
channel, a refused token, an ended login, and restarts.

**Unproven until a real account is used.** More than for the other two:

- **The login window.** Google refuses logins in some embedded browsers ("This
  browser or app may not be secure"). We do not work around that. If it
  happens, Google Chat cannot be used from that device yet.
- Whether the web client still speaks what maugclib speaks.
- The size of pictures, which is a guess from the shape of the data.
- Signing out, which visits Google's sign-out page as that browser.

**Not there.** Starting a chat or space, setting mute, custom emoji
reactions, cards from apps (a line says that Google Chat has to show them),
voice messages, push. Edits and deletes made while the app was closed are
seen only for messages still among a chat's latest.

**Risk to the account: moderate, and it is the whole Google account.** The
session is Google's login cookies, which open more than Chat: whoever has the
account's directory has the Google account. Google may ask for a confirmation,
or end the session, after a login from a new browser. Use a spare Google
account first, not the main one, and not a Workspace account whose
administrator has rules about it.

**First login.**

1. With a spare Google account, open chat.google.com in an ordinary browser
   once, and accept whatever it asks. Have at least one chat there.
2. In the app: Menu → Add account → Google Chat. A window with Google's login
   opens.
3. Log in there, with whatever second step Google wants. The window closes
   once Google Chat has opened in it.
4. If the window says the browser is not secure, stop: do not try repeatedly.
   Write the exact words down in this document.
5. The chats arrive within half a minute. Send "test" in a chat with another
   account of your own.
6. To undo: log out in the app, then check
   [your devices](https://myaccount.google.com/device-activity).

## After the first login

For each network, in this order, before anything else: receive a message;
send one; restart the app and see that it is still logged in and that a
message sent meanwhile arrives. Then a photo each way, a reply, a reaction, a
read receipt. What fails goes with its exact words into this document. A
network leaves `EXPERIMENTAL` once all of that has worked.
