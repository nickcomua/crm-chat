# Signal, Google Messages, Google Chat, Slack, LinkedIn and X

The first three come first; [Slack, LinkedIn and X](#slack-linkedin-and-x)
have their own part below.

Status (2026-12-30): **Google Messages: one real account is logged in** (on
2026-12-22, after two refusals with code 49, and anew on 2026-12-30), and a
text by RCS to an own number arrived ([below](#google-messages),
[gmessages-session.md](gmessages-session.md)). The other two are built and
tested offline only. No account of the other two has been used, and
nothing has been asked of their services. Of Google Messages, the public web
page and its script were read without an account before that login.
"Works" below means: against a fake of the service written for the tests,
through the same contract the page uses. The app calls the three networks
experimental ("Experimental: not yet tested with a real account") until a
real account has used them; the list is `EXPERIMENTAL` in
`web/src/networks.ts`.

| | Signal | Google Messages | Google Chat |
|---|---|---|---|
| Crate | `crates/signal` | `crates/gmessages` | `crates/gchat` |
| Login | QR code, as a linked device | Google's own page in our login window, then an emoji on the phone | Google's own page in our login window |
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
| Push while the app is closed | No | Built and on for Android; whether Google sends any is not known yet ([android.md](android.md)) | No |

What each can do with people, groups and chats is in
[networks-features.md](networks-features.md).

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
- `libsignal-service-rs` (Whisperfish), commit e4b545d5, from the owner's public
  fork with two changes (`docs/research/signal-sent-copies.md`)
- `presage` (Whisperfish), commit 81815abf

This repository is public and has no licence. A program that contains these
libraries may only be given to anyone, or offered to them over a network,
under the AGPL, with its complete source. So Signal is behind the cargo
feature `agpl-signal`, which is off and in no shipped build. The choices (the
owner took the first on 2026-12-21, for a build of their own):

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

### The personal build

```
nix build .#android.personal --accept-flake-config     # crm-chat-unsigned.apk
nix build .#desktop-personal --accept-flake-config     # bin/crm-chat-desktop
```

The APK has the ordinary app's identifier: signed with the same key, it
installs over the app and keeps its data and logins (`nix run .#android-install
-- <the APK>` on x86_64). Installing an ordinary build over it later keeps the
Signal account's files, unused, until a personal build is back. The menu's last
line says "personal build, not to be given away".

**Do not give this build to anyone**, not as a file, a release or a link, unless
the whole app is put under the AGPL-3.0 first (choice 2). What keeps it apart:

- Neither output is in `nix flake check` or in a CI, release or deploy job.
- `checks.licence` fails if the released desktop app (and, on x86_64, the
  released Android library) contains Signal's linking code.
- `.github/attic-push.sh` leaves everything named "personal" out of the public
  binary cache. **This holds for CI only**: do not push these paths by hand.

In the development shell, for work on it: `cargo tauri build --features
agpl-signal` in `desktop/`.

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

**By phone number.** New chat, and the search's "Search on networks", take a
number with its country code. One this device does not know is asked of
Signal's contact discovery through the library (`crates/signal/src/numbers.rs`),
one at a time and only at that tap: never the address book. Signal answers with
the number's own id, so the chat is the number's until they answer; then it
becomes the account's. Until then nothing that is written about accounts in the
shared list (mute, archive, folders, block) is offered for it. How long Signal
wants to be left alone is kept over a restart. Signal's own client for this
needs `boring-sys`; the app has its BoringSSL as `btls-sys`, and two do not
link, so `crates/signal/boring-sys` is the one under the other's name.

**The account's own username.** Set, changed and given up under "Name and
username", with its link to copy (`crates/signal/src/own_username.rs`), as
Signal's app for computers does on a linked device. The server keeps only a
hash and a locked copy for the link, so the username itself goes into the
account's shared record. A phone whose record does not fit the server calls the
username broken after a few looks. So a change is refused while the two differ
or the phone shares no record. It is noted before it is asked for, and
finished at the next look if an answer or the write was lost. Other capitals keep the
digits and the link; another name gets a new link. Tested against a posed
server only, never at Signal.

**TLS.** Signal's servers have certificates of Signal's own authority. The
library carries it and trusts nothing else, so the phone's certificate store
is not used. Link previews, the one thing that would use it, are not made.

**View-once photos and videos** show like any others, with a mark, and can be
opened again, saved and forwarded: what was sent to the person is theirs.
Messages in a chat with a timer stay once the time is up, with their files,
marked "expired" (`timer.rs`); a file that comes with a timer is fetched
without waiting for a tap. Clearing one: Delete in its menu, on this device
only.

**A changed safety number** is trusted, with a note, as Signal's own apps do
for a contact nobody has verified.

**Risk to the account: low to moderate.** A linked device is an official
feature, and unofficial clients are used this way by many people. Signal does
not support them, and can unlink the device. It keeps at most five linked
devices, and removes one that has not been used for about a month. Never link
twice in quick succession: linking is rate limited.

**Linking on the phone that has Signal.** The code has to be on another
screen. Read in Signal for Android's source (main, 2026-12-21):

- The code's link (`sgnl://linkdevice?…`) opened on the phone only shows a
  dialog that says to go to Linked devices and scan
  ([DeviceProvisioningActivity](https://github.com/signalapp/Signal-Android/blob/main/app/src/main/java/org/thoughtcrime/securesms/DeviceProvisioningActivity.java)).
  The link is dropped, on purpose: it protects people from being tricked into
  linking a stranger's device. So the app offers no such button.
- The scanner takes the camera's picture only, none from the gallery
  ([LinkDeviceQrScanScreen](https://github.com/signalapp/Signal-Android/blob/main/app/src/main/java/org/thoughtcrime/securesms/linkdevice/LinkDeviceQrScanScreen.kt)).
- A code lasts 90 seconds
  ([the server's timeout](https://github.com/signalapp/Signal-Server/blob/main/service/src/main/java/org/whispersystems/textsecuregcm/WhisperServerService.java)).

Copying the desktop app's session to the phone is no way round it: two copies
of one linked device use up each other's keys, and messages are lost. The phone
and the desktop app each link as a device of their own.

What works is a photo of the code, taken with any second device and scanned
from its screen. The Android app's login page says so.

**First login, on the phone that has Signal.** Have a second device with a
camera and a screen at hand: another phone, a tablet, a laptop.

1. Install the personal build. In Signal, find Settings → Linked devices →
   Link a new device once, so that it goes quickly later, and go back.
2. In the app: Menu → Add account → Signal. Wait until the code changes to a
   fresh one, or press Cancel and choose Signal again.
3. Photograph the phone's screen with the second device, and show the photo
   there large.
4. On the phone, go to Signal → Link a new device, and scan the photo: within
   90 seconds of the code's appearing. If Signal offers to transfer messages,
   choose not to: this app does not take them.
5. Go back to CRM Chat at once and leave it open. Android may pause an app in
   the background, and it has to answer Signal to finish.
6. If the login page says why it failed, read that before trying again. If the
   code simply changed, the photo was too old: take a new one.

**First login, on the desktop app.** Start `.#desktop-personal`, Menu → Add
account → Signal, and scan the code with the phone.

**After either:**

1. The chat list is empty at first. Contacts and groups arrive within a minute
   or so; a chat is listed once something is said in it.
2. Send "test" to Note to Self, and look for it on the phone. Then have someone
   who expects it write to you.
3. To undo: log out in the app, which unlinks it at Signal; or on the phone →
   Linked devices → CRM Chat → Unlink. The app then says that the account is
   logged out, and "Log in again" links it anew and keeps its chats.

## Google Messages

**Live result, 2026-12-22: refused, code 49.** The owner logged in with a real
account in the desktop app (build 09068000), one attempt. Google's own login
page went through as normal. Then the relay answered code 49: it wants the
result of the check that only runs in Google's page (BotGuard, below). That
build had none to give. No phone was paired and no chat was fetched, so
nothing after that point has been seen live.

- Everything here goes through this relay, so nothing works before it lets the
  login through. Google does not ask every account, nor every time.
- Decided 2026-12-22, for the owner's own account: the app runs Google's check
  itself, in a real browser window ("Google's own check", below). Until a login has gone
  through, that this is enough is a hope, not a result.
- Not a second login right after a refused one. The app never tries again by
  itself.
- Second try, the same day, with the check: code 49 again, "the check did not
  run here: nobody is logged in there". The window did not get the account's
  cookies ([gmessages-session.md](gmessages-session.md), with the fix).
- Third try, the same day (build da564f39): **no code 49, and the phone
  answered**. The emoji was shown here; the phone then refused the last
  message with code 32 (client attestation missing) and showed nothing. What
  was missing is the sentence below ("The statement"), sent since.

**Sources.** Read for protocol knowledge, not copied:
[mautrix-gmessages](https://github.com/mautrix/gmessages) (AGPL-3.0, commit
203ca86, 52217b0 for the login by Google account, and bf85401 for contacts,
groups, the numbers of the actions and Google's check), including its `.proto`
files; its [pull request 203](https://github.com/mautrix/gmessages/pull/203) for
the check at a renewal; its [login page](https://docs.mau.fi/bridges/go/gmessages/authentication.html)
for the cookies; and Google's own public page and script at
messages.google.com/web (client `messagesweb.mw.en_US.gVRSlykjVlM.O`, read
without an account). Our message definitions (`crates/gmessages/src/wire.rs`)
are our own and hold only the fields used; field numbers are facts of the
protocol. The API key in `relay.rs` is the one Messages for web carries in its
page for everyone. The handshake with the phone is Google's
[UKEY2](https://github.com/google/ukey2) (Apache-2.0, commit 428e5c5), written
from its description in `ukey2.rs`. What the person sees is from
[Google's help](https://support.google.com/messages/answer/7611075), which also
says that its older way, a QR code, is no longer available in the US: this app
does not have it.

**The login.** The window opens Google's list of accounts, which goes on to a
page of Messages for web that does not pair by itself. The window goes through
every page of Google's own on the way: offers (a passkey, a recovery number),
consent, and the pages of the person's country, `google.nl` and the like. If an
offer ends on the front page of the Google account instead of going on, the app
sends the window on. A page of another company (a work account that logs in at
its employer's) is not opened; Android's window says so under its title. The
window closes once the account's cookies and the one of messages.google.com
(`OSID`) are there, whatever the last page shows: it is data, which a browser
may save instead of showing. The app then registers with the relay, asks which
phones the account has, picks the one whose device pairing was turned on last,
and does the handshake with it. A phone without that time is known by its
number in the relay's other list of devices. Both sides work out the same emoji from the
handshake's keys: the app shows it, the phone shows it among three, and the
person taps it. The phone then names its keys, and everything after that is
sealed with them, with Google's cookies on each request.

**Google's own check (BotGuard, code 49).** Google's page sends the result of a
check with the request that registers a computer (`SignInGaia` with a key,
field 2.39: the result, a random salt, 1, and 1 again where the relay had asked
for it). The app gets a genuine one, and only so (`crates/gmessages/src/check.rs`,
`check.js`, `desktop/src/google_check.rs`):

1. After Google's login, and once the account is known to have a phone, the
   login window goes on to Messages for web and asks the person to click once
   in the page: the check looks at whether somebody is there
   ([gmessages-session.md](gmessages-session.md)). On Android it is a second
   window, a clean one with the account's cookies.
2. There, the script asks Google which check is due, loads that code from
   Google, and lets it run. None of Google's code is in this repository or in
   a build, and nothing of it is imitated: if it does not run, there is no
   result, and the request goes without one. The result is asked for after the
   person's click; without a click the login ends there.
3. The result goes with that one request, which says it comes from the browser
   that ran the check. The window closes, and the cookies it was given
   meanwhile are kept.

At a **renewal** (`RegisterRefresh`, about once a day) the app first asks without
a result, since Google is not known to want one there. If it answers 49, the
app runs the check anew, names this computer as at its registration (field 13.1),
adds the result (13.39), and asks once more. Nobody is asked to click for
that one, which makes it the weaker of the two.

If Google still says 49, that is the end: no phone is paired. On the desktop
the login to Google stays for a week, for the next try; on Android it leaves
nothing here, and is signed out at Google as far as Google hears it. An account that could not be
renewed says so and waits for the person. No part of this goes round in
circles: at most one registration a login, two requests a renewal.

**When a login ends.** Live, 2026-12-30, on the desktop: a login of eight days
still brought messages in the night, the computer slept for hours, and the
first text sent after that was refused as "not paired" while the account
looked connected. "Log in again" then worked, with the click and the emoji.
Why Google ended it is **not known**: the release app wrote no log. It can be
the token, which ran out while no renewal could be made, or Google's cookies,
which a browser renews by itself and this app only as answers bring new ones.
Since then (`crates/gmessages/src/client.rs`):

- After a sleep of a minute or more the account connects anew within seconds,
  so an ended login shows without anybody sending something. The long poll
  is dead by then, and only its silence of a minute told so before.
- A refusal of any one request (HTTP 401 or 404, code 5 or 16) renews the
  login once, before its time, and repeats the same request with the same
  ids. Where the relay had trouble of its own before it refused, the message
  may have gone, and is not repeated. Another such renewal comes ten minutes
  later at the earliest.
- Only a refused renewal ends the login: "Log in again" stands in the
  message field's place. A request refused with a renewed login says so, with
  the code; one possible reason is that the phone registered with Google anew.
- Standard error (the journal) has the codes: what was refused, how long the
  token had left at each renewal, how long the device slept, how a connection
  ended. No names, numbers or words. After the next such end, look there
  first: `journalctl --user | grep crm_chat_gmessages`.

**On the phone itself, beside the desktop.** Read through on 2026-12-30, not
tried live. The person says first how the phone is to list this app, and only
then Google's page opens: on Android it covers the whole screen, so that a
choice under it was never seen, and a login as a website takes the place of
the desktop's (which says so and can take over again; it is not unpaired). A
login again asks the same. Once the emoji shows, the person leaves the app to
tap it in Google Messages, and Android may take the app's network away
meanwhile: the wait for the phone goes on trying until the five minutes are
over. Giving a try up ends only that try, and logging out on one device only
its own pairing. Unknown until tried: whether Google lets an Android WebView
log in, and whether its Messages page opens there for the click.

**The statement.** With its last pairing message Google's page sends a fixed
sentence (field 8): that this is an undocumented API, whose use without
Google's express authorization its API terms prohibit. It is the same for
everyone and in the script Google serves to anybody. The app left it out at
first; a real phone then refused with code 32. The owner was told what it
says, and that Google may block the pairing or act against the account, and
decided on 2026-12-22 to send it. If a phone still refuses (codes 32, 33 and
35), the app says so.

**SMS and MMS: off until allowed (2026-12-22, the owner's decision).** The
carrier may charge for them, so an account sends by RCS only until the person
turns on "Allow SMS and MMS" (Settings → the account, or the button in such a
chat). The switch is kept with the account on this device and starts off,
also after a new login. It is kept to in `crates/gmessages/src/client.rs`: what
is sent needs a `WayOut`, which only `Phone::way_out` makes. While off:

- Before every send the phone is asked anew how the chat goes
  (`GET_CONVERSATION`, action 43). Only a chat of type RCS with send mode
  "auto" goes on; SMS, MMS, a chat the person switched to text on the phone,
  and a phone that does not answer are refused, and nothing is left at the
  relay. After a file's upload it is asked again.
- The request says `forceRCS` (field 6).
- Reactions go by the same rule: in an SMS chat a reaction is a text of its
  own. So do the words after a picture, and a retry.
- An SMS chat has no composer; the page says why.

**RCS off on the phone.** The phone's settings say whether RCS is on (field 4)
and for which SIM cards. While it is off, or none of the cards has it, every
chat counts as SMS, also one the phone still calls RCS: it is closed, and the
page says that RCS is off on the phone or not connected yet, and where to turn
it on. Whether a real phone reports "still connecting" as off is not known.

What that cannot rule out:

- Whether a real phone keeps to `forceRCS` and fails instead of falling back
  is concluded from what mautrix-gmessages writes about it, not seen.
- The phone's own setting to resend a failed RCS message as text (Google
  Messages → RCS chats → "Automatically resend as text") is the phone's; no
  field for it is known. The page says to turn it off there.
- A message handed to the relay while SMS was allowed still goes after the
  switch is turned off.

**Which way a message went.** The conversation's type and each message's type
say it (RCS, SMS, MMS); the chat list marks chats by SMS, the header and the
message field say it, and the thread says where it changes. A sender that
takes no answers has no composer: the phone's `readOnly`, or a number it
gives as an alphanumeric sender or a service (kinds 4, 13, 14), never the
name's looks. A group's `readOnly` is not taken as that: a new RCS group has it
for a moment.

**SIM cards (2026-12-22).** The phone's settings (update field 5) name its
cards: carrier, number, whether each does RCS, and the person id its messages
are written under. With two or more, a chat says which one it goes by, and the
person can take another for that chat, also in a new one before its first
message (`crates/gmessages/src/sims.rs`). No request sets a conversation's card
on the phone: every message, reaction and typing notice says its own, so the
choice is kept here. It holds until the phone takes another card for the chat
or the card is gone. A chosen card counts as RCS only if the phone says it has
RCS; otherwise the chat counts as SMS and is closed while that is off. An RCS
group stays with the number that is in it. Not known: whether a real phone
moves an existing RCS chat to the other card, or begins another conversation.

**Checked offline.** Against a relay and phone in `fake.rs`, which check the
token, the encryption, the signature of a renewal and the acknowledgements:
pairing (also the wrong emoji, a phone that
does not answer, no phone, device pairing off, too late, cancelled here or
there, several accounts in the window, every refusal above), logging in again, the chat list, history, text, replies, reactions, files both ways,
receipts, typing, mute, archive, marking unread, deletes, blocking, contacts,
new chats, groups of both kinds, contacts' pictures, a phone that sleeps, a phone that
unpairs, another browser taking over, restarts. Of the check: that it is asked
for once, that its result goes in its place at the registration and at a
renewal, and every way it can fail. The script itself ran against a made-up
check only, in the app's own windows.

**Unproven.** The real login of 2026-12-22 came as far as the emoji; nothing
after it has been seen live: the version number we send, SIM selection on a phone with two SIMs, large
MMS and RCS files, and how often Google expects a renewal. Of the login,
all that follows Google's own page: the fake phone is ours, and taking our handshake
proves nothing about a real one. In particular:

- **The login window.** It went through once, on the desktop (2026-12-22).
  Google may still refuse it ("This browser or app may not be
  secure"). We do not disguise the window or work around that: Google
  Messages then cannot be used through the Google account on that device.
- Which pages come between the password and Messages for web, and that `OSID`
  comes with the last of them.
- Google Messages on the same phone as this app: Android may hold this app
  still while the person taps the emoji. The answer is then read as they come
  back.
- **Google's check**: that it runs in our window to its end (WebKit on Linux;
  Android's WebView), that messages.google.com shows one of the pages it is
  run on and lets the script load there, that the person's click is what was
  missing, and that Google takes the result from a request that this app sends
  rather than the page.
- Whether a phone pairs with the statement. Without it one refused (code 32).
- That the phone says when a contact changes: contacts are also read anew at
  every start, so at worst a change shows late.
- Contacts, new chats, groups, their pictures, and the numbers of the actions:
  all from what mautrix-gmessages sends. Archiving is as the
  code of Google's own web page has it.
- The emoji: that both sides work out the same one, and that the phone takes
  the older list of emoji (revision 1) we ask for.
- How long the cookies last. Google may renew them in the browser only, or
  bind them to the device (Device Bound Session Credentials); then the account
  asks to be logged in again after a while.
- How several accounts in the window are recognised, and that the newest
  pairing is the phone's to answer.
- Signing out at Google when the account is removed here.

**Pushes on Android: on since 2026-12-30, by the owner's word, and not seen
to work yet.** Google is given this phone's address once, with a renewal of
the login, and again only when the address changes. A refusal is logged with
its code, leaves the login as it is, and is not tried again for an hour.
Regular renewals say the address only once Google has taken it, and go
without it where it is refused. Logging out makes Google forget it. Settings →
the account says whether Google took the address and when the last push came:
that is where to look first. The same place has "Notifications on this
phone", for one account alone: off, its network forgets the address and the
phone shows nothing of it (Google Messages' own notifications stay). A push
makes the account connect, which counts as using it: logged in as a website,
it takes the place of Messages for web or of the desktop each time, so on a
phone beside the desktop the login as a tablet is the one to take.

**Not there.** Editing, adding people to a group or renaming it, Google Fi's "sync to your Google Account", and several Google accounts in one
login.

**Risk to the account: it is the whole Google account.** The session holds Google's login cookies (`google.json`, kept
as Google Chat's are) and on the desktop its browser profile: whoever has the account's directory has the Google
account, mail and all. Google does not support other clients, its terms
forbid using its services by ways it does not document, and it may ask for a
confirmation, end the login, or restrict the account. Sending the result of its
check from an app that is not its page is such a way, and one Google may look
for: the owner took that risk for their own account (2026-12-22). It is no
feature to offer to others without asking them. The phone sends the messages itself, and
pairing is an official feature. Messages cost what they cost on the phone. Only one paired
browser gets updates at a time: an open messages.google.com and this app take
over from each other.

**First login.** One try. If it is refused, write the exact words down here and
wait for another day.

1. The phone needs Google Messages as its SMS app, and a connection.
2. On the phone: Google Messages → your picture → Device pairing, and choose
   the Google account. Leave Google Messages open.
3. Close messages.google.com where it is open.
4. In the app: Menu → Accounts → Add account → Google Messages. A window with
   Google's login opens.
5. Log in there to the same Google account, and to no other. Passkey and
   recovery offers can be skipped. If it says that the browser or app may not be secure, stop: do
   not try repeatedly. Write the exact words down in this document.
   The window then goes on to Google's Messages page and asks you to click once
   on an empty place in it. Do that, and pair or scan nothing there. The window
   closes by itself. (On Android a second window asks for the click.)
6. The app shows one emoji. Tap the same one on the phone. If this app is on
   that same phone, remember the emoji, switch to Google Messages, tap it, and
   come back within five minutes. If the app shows an
   error with a code instead, write that down here too.
7. The chats arrive within half a minute. Keep the phone's screen on for this
   first time, in case its battery saver holds Messages back.
8. Go through the checks below, in their order.
9. To undo: the phone → Device pairing → the device → Unpair, then
   myaccount.google.com → Security → Your devices, and sign out the login.

If "Your phone does not answer" stays, open Google Messages on the phone.

**Ten minutes with the real phone** (points 1 to 10 below, for the owner or
the coordinator; nothing here goes to anybody but the owner's own numbers).
Before it: the phone awake with RCS "Connected", the account "Connected", SMS
and MMS **off** and left off, and a chat with an own number whose header says
RCS. If the header says SMS, or anything else surprises, stop and write the
words down. The owner looks at the phone where it says so.

| Minute | Do | Must be |
|---|---|---|
| 0 | Open the chat with the own number, scroll up; open a picture in any chat (1) | As on the phone; "RCS chat with …" once, no "now goes by RCS" between messages |
| 1 | New chat: search a contact by name, then by number, send nothing (2) | Found both ways, with the picture |
| 2 | Quit the app and start it (3) | The chats at once, no login |
| 3 | In the own chat: mark unread, then read; mute, unmute; archive, take back (4, 5) | The same on the phone each time |
| 5 | Send "test 1"; reply to it with "test 2"; react to it, take that back (6) | Once each, with RCS under it on the phone; delivered, then read |
| 6 | Send a picture without words, then one with words (7) | The words come as a message of their own |
| 7 | New chat with a second own number without a conversation, "test 3" (8). None: skip | A chat by RCS. If it says SMS is off: right, that number has no RCS now |
| 8 | Delete "test 1", then the chat of minute 7 (9) | Gone on the phone |
| 9 | Block the second own number, look at the phone, unblock (10) | Under "Spam & blocked", then not |
| later | Put the computer to sleep for over an hour, wake it, wait 15 s, send "test 4" | Sent once, or the account says by itself that it is logged out; then keep the journal's lines |

Known so far (live, 2026-12-30): the login, coming messages, and "test 1".

**What to check after the first login, smallest first.** Stop at the first
surprise. "Own number" is one of the person's own, or a friend's who agreed.

Nothing changes for anyone:

1. The chat list, names and times match the phone. Open two chats: the older
   messages come, and a picture opens.
2. Search a contact by name, then by number. Their picture shows.
   Then Settings → Contacts → "Contacts of …": the phone's contacts are listed,
   also those without a chat, each once. Change one's name on the phone and
   look again here. Turn it off: they are gone from this device, and the phone
   still has them.
3. Close and open the app: the chats are there without a new login.

Only on the person's own phone:

4. Mark a chat unread and read again; look at the phone each time.
5. Mute and unmute a chat; archive it and take it back.

To an own number:

6. A text by RCS; delivered and read show. Then a reply, a reaction, and
   taking it back. Look under each on the phone: it must say RCS.
   Then, and only if a text may cost money: allow SMS and MMS under Accounts,
   and a text by SMS. Turn it off again: that chat has no message field.
7. A photo without words, then one with words: by RCS the words arrive as a
   second message.
8. "New chat" with a typed number that has no conversation yet.
9. Delete one message, then that new chat; look at the phone.
10. Block that number, see it on the phone, unblock it.

Others see it, so ask them first:

11. A group with two own numbers (RCS), one message, leave it, delete it. If
    one of them has no RCS it may become an MMS group, which nobody can leave.

Later, by itself:

12. After a day or more the app is still connected: the login was renewed. If
    not, write down what it says.
13. Switch the phone off for an hour and on again: what came meanwhile arrives.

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

## Slack, LinkedIn and X

Status (2026-12-21): the same as above. Built and tested offline only, no
account used, none of the services contacted, called experimental in the app.

| | Slack | LinkedIn | X |
|---|---|---|---|
| Crate | `crates/slack` | `crates/linkedin` | `crates/x` |
| Login | Two keys of an app the person makes in their workspace | LinkedIn's own page in our login window | X's own page in our login window |
| Allowed by the network | **Yes**, this is Slack's official way | No | No |
| Older messages | Yes, as far as the workspace keeps them | Yes | Yes |
| Text, replies, reactions | Yes; a reply goes into the thread | Yes | Yes |
| Photos, videos, files | Yes, to 1 GB | Yes, to 20 MB | Photos, GIFs and videos; no other files |
| Voice messages | Yes, as audio files | Received only | Received only |
| Edit | Yes | Yes, within LinkedIn's hour | Shown, not made |
| Delete | Own messages, for everyone | Own messages, for everyone, within LinkedIn's hour | For this account only |
| Read receipts | Slack has none | Yes | When X sends the chat anew (after a login) |
| Typing | Slack does not tell apps | Both ways | Both ways, in the open chat |
| Mute | On this device only | Yes | Shown, not made |
| New messages arrive | At once (Socket Mode) | At once (one long answer) | At once in the open chat, else within 1–2 minutes |
| Encrypted chats | – | – | **X Chat: listed, not readable** |

None of them starts a chat with a new person, makes a group, or pushes while
the app is closed.

LinkedIn and X stop on their own when the network wants something of the
person (a check, a locked account): the account then says "action required",
sends nothing, and offers the network's own page and "Try again". The kit does
this for any network whose client ends with `End::ActionRequired`
(`crates/account-kit/src/guard.rs`; the waits are `crm_chat_network::pace`).
Nothing in the app answers a captcha or a check.

`crates/web-session` keeps a login taken over from a login window: cookies by
a browser's rules, and requests as that browser (`crates/chrome-net`). Google
Chat, LinkedIn and X use it.

### Licences

Every crate these three add is our own code. Slack's emoji names
(`crates/slack/src/emoji.tsv`) come from a list under the MIT licence, kept
beside it in `emoji.LICENSE`. No other new dependency was added. The mautrix
bridges were read for how the protocols work and not copied; they are under
the AGPL-3.0.

## Slack

**Sources.** Slack's own documentation (docs.slack.dev): the Web API, Socket
Mode, app manifests, rate limits, rich text blocks.
[mautrix-slack](https://github.com/mautrix/slack) (AGPL-3.0, commit a45f556)
was looked at and not needed.

**Why an app of one's own.** Slack's terms allow access through its API with an
app. Taking the token out of Slack's web client is what other clients do; it
breaks the terms, and workspaces are known to end such sessions. An app made
for one workspace also keeps Slack's normal limits (50 and more history
requests a minute); an app given out to many workspaces outside Slack's store
gets one a minute.

**Checked offline.** Against a service in `fake.rs`: wrong keys, the chat
list, threads, replies whose question is not held, text, files both ways with
Slack sharing them late, reactions, edits, deletes, read marks, a long absence
fetched in pages, 429, a replaced and a broken connection, revoked keys, an
app without Socket Mode, and an app shared with another device.

**Unproven until a real account is used.** That the link on the login page
fills in Slack's form, that the listed permissions are enough, how Slack
renders our rich text, and which address Slack gives for previews.

**Not there.** Typing and other people's read marks (Slack does not give them
to apps), mute settings from Slack, chats read on another device are noticed
within five minutes, custom emoji are shown as `:name:`, no scheduled
messages, canvases, huddles or calls. A deleted message's files stay in the
workspace's file list.

**Risk to the account: very low.** This is the supported way. The two keys open
everything the person can read in that workspace, so the account's directory
must be kept as carefully as the login. A company's workspace may not allow
apps, or its administrator is told of the new one: ask first where it is not
your own workspace.

**What the owner has to register: one app per workspace and per device.** With
two devices on one app, Slack gives each only a part of the events; the app
notices and says so.

**First login.**

1. In the app: Menu → Add account → Slack, then "Make the app on Slack's page".
   A browser opens. Log in to the workspace there if asked.
2. Choose the workspace, press Next, look over the list, press Create.
3. Settings → Basic Information → App-Level Tokens → Generate Token and
   Scopes. Any name; add the scope `connections:write`; Generate. Copy the token
   that begins with `xapp-` into the first field.
4. Settings → Install App → Install to Workspace → Allow. Copy the **User OAuth
   Token**, which begins with `xoxp-`, into the second field. If it says
   "Request to install", an administrator has to approve it first.
5. Log in. The latest 30 chats arrive within half a minute, the others over
   the next minutes. Channels begin muted, direct chats do not.
6. Send "test" to yourself (your own name in the list).
7. To undo: log out in the app, then
   [api.slack.com/apps](https://api.slack.com/apps) → the app → Delete App.
   Logging out alone does not end the keys at Slack.

## LinkedIn

**Sources.** Read for protocol knowledge, not copied:
[mautrix-linkedin](https://github.com/mautrix/linkedin) (AGPL-3.0, commit
af8c951): the addresses, the names of the queries, the fields of the answers.
LinkedIn has no messaging API for people; its partner APIs are for companies.

**Checked offline.** Against a service in `fake.rs`, which checks the cookies,
the token and the web client's headers: the login window's stages, the chat
list and its later changes, requests, history in pages, text, replies, files
both ways, an address of a file that has run out, edits, deletes, reactions,
read marks both ways, typing, an ended stream, a login LinkedIn doubts, a login
it ends, and a check that stops the account, also in the middle of sending.

**Unproven until a real account is used.** Everything on LinkedIn's side. Its
queries are named by hashes that change when LinkedIn releases a new web
client; those here are from the source above and may be old. If the chat list
stays empty with "LinkedIn refused this (400…)", that is the likely reason.

**Not there.** Sending voice messages (LinkedIn takes AAC only), who gave a
reaction in a group (LinkedIn gives counts), archiving, InMail with a subject,
calls. Junk and archived conversations are left out.

**Risk to the account: high.** LinkedIn forbids other clients in its User
Agreement and restricts accounts for it, sometimes for good, and more readily
than Meta does. This client behaves like one open browser tab (one event
stream, its heartbeat once a minute, history only for opened chats, pauses
between pages), but nobody can promise that LinkedIn does not notice. **Use a
spare account first. Do not use the owner's main profile until a spare one has
been fine for some days.** A new empty account is itself suspicious to
LinkedIn: one that is some months old is better.

**First login.**

1. With the spare account, log in on linkedin.com in an ordinary browser on the
   same connection, and settle whatever it asks. Have a conversation there.
2. In the app: Menu → Add account → LinkedIn. A window with LinkedIn's login
   opens. Use the email and password; "Continue with Google" does not work in
   this window.
3. Answer LinkedIn's checks in the window (a code, a puzzle). It closes once
   you are in.
4. The chats arrive within half a minute. Send "test" to an account of your
   own.
5. If the account says "action required", press the button, do what LinkedIn's
   page asks, then "Try again" once. If it comes back, log out and stop.
6. To undo: log out in the app (this ends the login at LinkedIn), then check
   Settings → Sign in & security → Where you're signed in.

## X

**Sources.** Read for protocol knowledge, not copied:
[mautrix-twitter](https://github.com/mautrix/twitter) (AGPL-3.0, commit
424ac03): the addresses, the fields, and which numbers in X Chat's events mean
what. The token in `web.rs` is the one x.com carries in its page for everyone.

**X has two kinds of messages.** The older ones go through its web API, and work
here. The newer ones, **X Chat**, are encrypted between devices, with keys that
X keeps behind the person's PIN, and signed. This app does not speak that: it
lists those chats with who wrote last and when, shows "🔒 Encrypted message (X
Chat). Read it in X", and refuses to send there. Words that X Chat carries
unencrypted are shown. X has been moving accounts over: **if most of the
owner's chats are in X Chat, this network is of little use so far**, and an
account that has nothing else cannot log in here (the app says so). Speaking X
Chat would be a piece of work of its own: the PIN, the keys, signatures and a
second connection.

**Checked offline.** Against a service in `fake.rs`: the login window's stages,
an account with X Chat only, the chat list, requests and hidden ones, history
in pages, going on after an absence, "too many requests", text, replies,
pictures both ways, reactions, edits by others, deletes, read marks both ways,
typing, encrypted chats, a locked account and an ended login.

**Unproven until a real account is used.** Everything on X's side. In
particular, X's page sends a proof of being a browser with its requests
(`x-client-transaction-id`), made by a script from what it saw. This app does
not make one up and sends none. X may refuse some requests without it, most
likely reactions, typing and deletes, and the list of X Chat.

**Not there.** X Chat (above), editing, muting, voice messages out, files other
than pictures and videos, leaving or making groups.

**Risk to the account: high.** X forbids automated access outside its paid API,
and locks accounts it takes for automated. This client asks for news every one
to two minutes and listens only to the chat that is open. **Use a spare account
first.**

**First login.**

1. With the spare account, log in on x.com in an ordinary browser on the same
   connection. Have a conversation there, and see whether it shows a lock or
   asked for a PIN: then it is in X Chat.
2. In the app: Menu → Add account → X. A window with X's login opens. Use the
   username and password; "Continue with Google" does not work in this window.
3. Answer X's checks in the window. It closes once you are in.
4. If it says that X keeps the messages in X Chat only, stop here: that account
   cannot be used yet.
5. Send "test" to an account of your own, in a chat without a lock.
6. If the account says "action required", go to X's page, do what it asks, then
   "Try again" once. If it comes back, log out and stop.
7. To undo: log out in the app (this ends the login at X), then check
   Settings → Security → Apps and sessions → Sessions.

## After the first login

For each network, in this order, before anything else: receive a message;
send one; restart the app and see that it is still logged in and that a
message sent meanwhile arrives. Then a photo each way, a reply, a reaction, a
read receipt. What fails goes with its exact words into this document. A
network leaves `EXPERIMENTAL` once all of that has worked.
