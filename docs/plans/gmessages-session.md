# Google Messages: the kept Google login, and the check that runs in it

Status (2026-12-22): built, and tested against a made-up Google on this
machine. Not tried at Google: whether Google takes the check's result is still
open. The rest of Google Messages is in
[new-networks.md](new-networks.md#google-messages).

## What went wrong

The owner's second try ended with code 49 and "the check did not run here:
nobody is logged in there". Google's check runs in a window on
messages.google.com, and that window did get the account's cookies. Most of
them did not arrive there:

- Google's login (`SID`, `HSID`, `SSID`, `SAPISID`, …) is cookies of the
  domain `.google.com`. The dot is what makes them go to its subdomains.
- `tauri::webview::Cookie` (the `cookie` crate) drops that dot when asked for
  the domain, and wry passes the rest to libsoup, which then keeps the cookie
  for the host google.com alone.
- So messages.google.com got its own cookie (`OSID`) and no login, its settings
  named no account, and the script stopped where it should.

`desktop/src/google_check_tests.rs` shows both: Tauri's `set_cookie` losing the
cookie, and that same sentence. The app now sets cookies itself
(`login_browser::set_cookies`). Messenger's and Instagram's "Log in again"
windows used the same call, so the browser cookies they were meant to begin with
did not arrive either; they do now.

## How it works now (Linux desktop)

1. **Login.** The window opens in a browser profile of its own that is kept:
   `<app data>/googlemessages/.web/<random name>/`, cookies, local storage and
   the rest as WebKit writes them. As soon as Google has let the person in, the
   cookies are also written to `google.json` in it, before the relay is asked
   anything.
2. **Check.** The window for Google's check is another window of the same
   profile, so it is the browser that is logged in. Newer cookies the app got
   meanwhile are put in first. After the check, whatever came of it, the
   window's newer cookies are taken back.
3. **Registration** with the check's result, once, then the phone's part.
4. **Paired:** the profile is the account's from then on (`web.json` in the
   account's directory names it), and a renewal that needs the check runs it
   there. Logging the account out deletes the profile.
5. **Not paired** (code 49, no phone, a wrong emoji, …): the Google login stays,
   here and at Google, for a week. The next try opens in the same profile:
   Google shows the account, and a click should do instead of a password. The
   window starts without the old `OSID`, so that Google has to let the login in
   again; a login that has ended asks for the password. A login with several
   accounts, or one Google does not know any more, is deleted at once.

Leftover profiles are deleted when the app starts: those of accounts that are
gone, and logins older than a week.

"Log in again" on an account uses that account's profile. A new account never
gets another account's.

**Android** is as before: a clean window with the cookies given, and a login
refused with 49 is signed out. Its window is told of a domain's cookie in a way
that keeps it one, so the fault above was not there.

**At rest.** As every session in this app: a directory only this user can open
(0700), not encrypted. Nothing in the app encrypts sessions today, and this does
not either. It is the whole Google account, now also for a week after a try that
failed. To be rid of it at once: close the app, delete
`<app data>/googlemessages/.web`, and sign the device out at
myaccount.google.com → Security → Your devices.

## Does our window look automated?

Measured with local pages, WebKitGTK 2.54.1 and Chromium 159 under Xvfb. What
Google's check makes of any of it is not known.

| | our window | Chromium, started plainly |
| --- | --- | --- |
| `navigator.webdriver` | false | false |
| User agent | WebKit's own: `… Version/60.5 Safari/605.1.15`, on Linux | `… Chrome/159.0.0.0 …` |
| Client hints, `window.chrome` | none, as in any WebKit | there |
| `navigator.vendor` | Apple Computer, Inc. | Google Inc. |
| Page size, visibility | **was 0×0 and `hidden`**, now 461×730 and `visible` | as its window |

- Nothing marks the window as driven. It is a rare browser (WebKit on Linux),
  and says so. Messages for web is a page for all browsers.
- One thing was odd and ours: the window was never shown, and WebKit gives such
  a page no size. It is now on screen for the seconds the check takes, without
  taking the keyboard.
- **Left as it is, and the first suspect if 49 comes again:** the app's own
  requests to the relay carry WebKit's user agent (it is the browser that
  logged in) over a connection shaped like Chrome's (`crates/chrome-net`). The
  two do not agree. Sending the registration from the page itself would settle
  it.

**Chromium instead?** Not now:

- The refusal is explained by the missing login. No result from a logged-in
  window has been refused yet, so nothing says that WebKit is the problem.
- It is not quieter. To read the result out of Chromium something has to drive
  it, and Chromium says so: `navigator.webdriver` is true with
  `--remote-debugging-pipe`, with `--remote-debugging-port=0` and with
  `--enable-automation`. It is false with a fixed debugging port, which every
  program on the machine can then use to take over a browser that is logged in
  to Google. Switching the flag off by hand would be hiding, which this app does
  not do (new-networks.md).
- It needs the person to log in once more, in Chromium, and Chromium on the
  machine.

If a logged-in window's result is refused, the way to look at first is a
Chromium the person logs in to, with a small extension of ours that hands the
result over: no debugging, and nothing to hide.

## The self-test

Tries the kept login again without the person: opens the profile, runs Google's
check, and registers once at the relay, by the same code as a login. It stops
where the phone would be asked.

```sh
nix develop --accept-flake-config -c \
  cargo run -q -p crm-chat-desktop --example google-self-test -- --data-dir <dir>
```

- `<dir>` is the app's data directory, the one with `googlemessages/` in it
  (`~/.local/share/app.crmchat.desktop`). Close the app first: with a session
  bus the test sees an open app and stops. Do not run it on a copy: Google
  renews cookies as they are used, and the original is then out of date.
- It takes the newest login that waits for a try, else an account's.
- It needs a display. Over SSH, use the person's own session (`WAYLAND_DISPLAY`
  or `DISPLAY`, and `XDG_RUNTIME_DIR`), or put `xvfb-run -a` before `cargo`,
  which is a stranger place for a browser: no GPU and a small screen.
- `--mint-only` runs the check and asks the relay nothing. Begin with it.
- It is live. Without `--mint-only` each run registers a computer at Google,
  also one that passes, and is one more try in Google's eyes. Not in a loop.

One line on stdout, and exit code 0 for `PASS`, 1 for `FAIL`. No cookie, result,
address or word of Google's is in it:

| | |
| --- | --- |
| `PASS` | the relay registered the computer (with `--mint-only`: the check gave a result) |
| `FAIL code=49 stage=registration` | the check gave a result and Google refused it |
| `FAIL code=49 stage=registration check=account` | the window was not logged in |
| `… check=window` / `settings` / `challenge` / `load` / `run` | where else the check stopped |
| `FAIL code=16 …` | Google does not know the login any more |
| `FAIL code=7 …` | Google does not let this account |
| `FAIL code=none stage=…` | `no-kept-login`, `unreadable-login`, `several-accounts`, `no-phone`, `the-app-is-open`, `no-window`, or another error at that stage |

The login the owner made on 2026-12-22 was not kept, and was signed out at
Google when it was refused. So one more login by hand has to come first, with
this build; the self-test works from then on.

## Checked, and not

Offline: the crate's tests (profiles, a refused login that waits, renewals, the
self-test's words), and the real windows against a made-up Google behind a local
proxy, with no network:

```sh
nix develop --accept-flake-config -c env WEBKIT_DISABLE_COMPOSITING_MODE=1 \
  xvfb-run -a cargo test -p crm-chat-desktop -- --ignored made_up_google
```

Only a live try can say: whether Google's real check runs in WebKit to its end,
whether Google takes its result, whether the kept profile spares the password,
how long the login lasts, and everything after the registration.
