# Google Messages: the kept Google login, and the check that runs in it

Status (2026-12-22): built, and tested against a made-up Google on this
machine only. **Whether any of it satisfies Google is unproven until the owner's
next login.** What the check reads from a browser is in
[botguard-re.md](../research/botguard-re.md); the rest of Google Messages in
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
2. **Check, with the person.** The login window stays open. Once the account is
   known to have a phone, the window gets the newest cookies, goes on to
   Messages for web itself (`messages.google.com/web/`), and says above the page
   that Google checks here that a person is logging in, and to click once in the
   page. Google's check starts with the page and sees what goes on; its result
   is asked for after the person's click, then the window closes and its newer
   cookies are taken back.
   - The page does not come, or the check does not get going there: once more on
     `/web/config`, a page of data on the same site.
   - The window was closed before that: a new one of the same profile, with the
     same words.
   - No click in five minutes, the window closed, or nobody logged in there:
     the login ends, says why, and nothing is registered at Google.
   - Any other failure: the registration goes without a result, and Google
     decides.
3. **Registration** with the check's result, once, then the phone's part.
4. **Paired:** the profile is the account's from then on (`web.json` in the
   account's directory names it), and a renewal that needs the check runs it
   there (the weaker way, below). Logging the account out deletes the profile.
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

**Android** has no kept profile: the check's window is a second, clean one with
the cookies given, titled "Click once in Google's page", and a login refused with
49 is signed out. Its window is told of a domain's cookie in a way
that keeps it one, so the fault above was not there.

**At rest.** As every session in this app: a directory only this user can open
(0700), not encrypted. Nothing in the app encrypts sessions today, and this does
not either. It is the whole Google account, now also for a week after a try that
failed. To be rid of it at once: close the app, delete
`<app data>/googlemessages/.web`, and sign the device out at
myaccount.google.com → Security → Your devices.

## A real browser, a real page, a real person

The check looks at whether somebody sees the page and has touched it: it reads
`document.hidden` about 3,500 times, `navigator.userActivation`, an
`IntersectionObserver`, 32 kinds of input events, the page's address and its
history (botguard-re.md). So that is what there is, and nothing is made up:

- No value the page can read is changed, no event is sent in the person's name,
  and no mark of automation is hidden. `check.js` waits for a click whose
  `isTrusted` is true, which only the browser itself gives.
- **We had been faking one without knowing.** The app read how the check stood
  by evaluating a script in the page every half second, and WebKit counts each
  of those as a gesture of the person's: `navigator.userActivation` said
  `hasBeenActive` with nobody there (measured). On Linux the script is now
  given to WebKit as a user script and tells the app by a message handler;
  `userActivation` stays false until somebody clicks. Nothing is evaluated in
  the page before the result is there. The handler is WebKit's kind with a reply:
  Tauri hears every message to the plain kind, and answers one that is not for it
  by evaluating an error in the page, which was the same gesture again (found by
  the made-up Google).
- On Android the script is still evaluated again and again
  (`WebView.evaluateJavascript`). Whether that counts as a gesture there is not
  measured.
- What our own code leaves in the page, and does not hide: the message handler
  (`window.webkit.messageHandlers`), `window.crmChatCheck`, and what Tauri puts
  into every window.

**The weaker way: renewals.** Google may ask for the check when the login is
renewed, about once a day, with the person perhaps away. That one runs with
nobody asked: a window of the kept profile, on screen for some seconds without
taking the keyboard, on `/web/config` or `/robots.txt`. The check then sees a
page nobody touched, at another address. It is not the real page on purpose:
in a browser that is not paired that page may begin a pairing of its own, with
nobody there to see it. If Google refuses such a result, the account says that it
needs a new login. Asking the person to click at a renewal too would be the next
step.

**The real page may also begin its pairing at a login**, beside ours. The window
says to pair nothing there, and it closes after the click. Whether the page
does so by itself is not known; if a login ends with "another pairing was begun
meanwhile", look here first.

## Which browser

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
  a page no size. It is on screen now.
- **Left as it is, and the first suspect if 49 comes again:** the app's own
  requests to the relay carry WebKit's user agent (it is the browser that
  logged in) over a connection shaped like Chrome's (`crates/chrome-net`). The
  two do not agree. Sending the registration from the page itself would settle
  it.

**Chromium instead?** Not now:

- The refusal is explained by the missing login. No result from a logged-in
  window has been refused yet, so nothing says that WebKit is the problem.
- It would have to be a normal Chromium that the person uses, not one that is
  driven. Reading the result out of it takes a debugging connection, which
  Chromium rightly announces (`navigator.webdriver` is true with
  `--remote-debugging-pipe`, `--remote-debugging-port=0` and
  `--enable-automation`), and hiding that is not what this app does. With a
  fixed debugging port it says false, but every program on the machine can then
  take over a browser that is logged in to Google.
- It needs the person to log in once more, in Chromium, and Chromium on the
  machine.

If a result of a logged-in window that the person clicked in is refused, the way
to look at first is the person's own Chromium, with a small extension of ours
that hands the result over: nothing driven, and nothing to hide.

## The self-test

Tries the kept login by hand: opens the profile, runs Google's check, and
registers once at the relay, by the same code as a login. It stops where the
phone would be asked.

It shows that the kept session loads and is logged in, that a result comes back,
and, by Google's answer, that the request is well formed. **It does not stand in
for a person.** By itself nobody clicks, so it runs the weaker way above; a
refusal then says little about a login. With `--person` you are the person: the
window opens on the real page and waits for your click, as at a login.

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
- `--person` needs a screen you are at, not `xvfb-run`.
- It is live. Without `--mint-only` each run registers a computer at Google,
  also one that passes, and is one more try in Google's eyes. Not in a loop.

One line on stdout, and exit code 0 for `PASS`, 1 for `FAIL`. No cookie, result,
address or word of Google's is in it:

| | |
| --- | --- |
| `PASS page=…` | the relay registered the computer (with `--mint-only`: the check gave a result); the page the check ran on, `/web/` being the real one |
| `FAIL code=49 stage=registration` | the check gave a result and Google refused it |
| `FAIL code=49 stage=registration check=…` | the check gave none (`window`, `settings`, `challenge`, `load`, `run`: where it stopped), and Google wants one |
| `FAIL code=none stage=check check=account` | the window was not logged in; the relay was not asked |
| `FAIL code=none stage=check check=person` | nobody clicked, or the window was closed; the relay was not asked |
| `FAIL code=400 …` | the request is not well formed: ours to mend |
| `FAIL code=16 …` | Google does not know the login any more |
| `FAIL code=7 …` | Google does not let this account |
| `FAIL code=none stage=…` | `no-kept-login`, `unreadable-login`, `several-accounts`, `no-phone`, `the-app-is-open`, `no-window`, or another error at that stage |

The login the owner made on 2026-12-22 was not kept, and was signed out at
Google when it was refused. So one more login by hand has to come first, with
this build; the self-test works from then on.

## Checked, and not

Offline: the crate's tests (profiles, a refused login that waits, renewals, a
login nobody clicked in, the self-test's words), and the real windows against a
made-up Google behind a local proxy, with no network: which cookies arrive, the
check in the login's own window, no gesture before the click and one after it, no
result without it, the script by its address and as text. There a program
clicks, at that made-up Google only.

```sh
nix develop --accept-flake-config -c env WEBKIT_DISABLE_COMPOSITING_MODE=1 \
  xvfb-run -a cargo test -p crm-chat-desktop -- --ignored made_up_google
```

Only the owner's next login can say: whether Google takes a result made this way
at all; whether its real check runs in WebKit to its end; whether the real page
lets our script load the check there (its content rules and trusted types were
not tried; `/web/config` is there for that); whether that page begins a pairing;
whether the kept profile spares the password; how long the login lasts; and
everything after the registration.
