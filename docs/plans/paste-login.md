# Logging in with a pasted session

Status: built 2026-12-21, checked with made-up data only. No real session was
pasted into any network yet.

## Why

A network's login page can refuse a person in our login window (Instagram's
captcha on the phone) while the same person is logged in in their browser.
"Paste a session" is a second way in, under each network's own login: the
person copies their session themselves. The app never reads another browser's
cookies on its own.

## What is taken

| Network | From | What it needs |
| --- | --- | --- |
| Discord | the token, or a request copied as cURL that carries it | a token of three parts |
| Instagram, Messenger, TikTok, Google Chat, LinkedIn, X | a cookie extension's JSON (a list, or a list under `cookies`), `{"name": "value"}`, a `Cookie` header, or a request copied as cURL | the cookies each network's `pasted()` names |

- `crates/network/src/paste.rs` reads it. Only the cookies a network names
  are kept, and only those a browser would send to that network's host.
  Missing or expired ones are named; nothing else of the paste is ever
  repeated in an error.
- The result is a `WindowLogin` and goes through the network's
  `finish_window`: the same check with the network before anything is saved,
  the same storage, the same rule that one user is one account.
- "Log in again" by paste refuses another person's session.
- In the contract it is `LoginMethod::Keys` with two keys: the text and the
  device's time zone. `LoginKind::Keys` says a network takes it.

## The text itself

It acts as the person. The field is masked; the page keeps the text redacted,
and drops it when it is sent, whatever the answer. It is not logged. The
session is stored as a session from the login window is. On a phone or a
computer the clipboard still holds the text: clearing it is the person's to do.

## Which browser we say we are

Decision: a request copied as cURL says which browser made it (User-Agent,
client hints, language), and the app goes on as that browser. Any other paste
does not say, and the app presents itself as it does after a QR login
(Chromium on Linux). It does not guess a device, and the page does not ask.

The risks:

- The network may see one session move from one browser to another, or used
  from two at once, and ask for a check or end the session. This is likeliest
  where the paste does not name its browser, so the page asks for cURL first.
- Our TLS is always Chrome's (`client-identity.md`). A session copied from
  Firefox or Safari then says one browser and connects as another. Copying
  from Chrome avoids it.
- The User-Agent of the copy grows old, as it does for the login windows.

## Limits

- The browser and the app share one session. Logging out in the browser ends
  it here, and logging out here ends it there. A network that renews its
  cookies may do so for only one of the two; "Log in again" is the way back.
- TikTok signs a message with a key its page keeps in IndexedDB. A paste does
  not have it, so messages go out unsigned and TikTok may refuse them.
- The lists of needed cookies come from the clients' own code and from what is
  known of the sites, not from a login: a network may want one we do not name.
- Phone browsers do not show their cookies. The realistic way on a phone is to
  copy on a computer.
- Slack, WhatsApp and Telegram have their own ways in, and no paste.

## Tests

`crates/network/src/paste.rs`, each network's `pasted` test, the mock's
`a_pasted_session_logs_in_or_says_what_is_wrong`, `web/src/pasteLogin.test.ts`,
and `scenarios/ui-only/paste-login.feature` in the desktop app.
