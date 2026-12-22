# Google's check (BotGuard): could we make its result ourselves?

Research, 2026-12-22. Question: can the app get a genuine BotGuard result for
the owner's own Google Messages login without running Google's script in a
browser each time?

## Verdict

- **Writing our own generator: no.** The program is new on every request and
  builds part of its own interpreter while it runs, out of the text of Google's
  script. A copy would in effect be a JavaScript engine running Google's script.
- **Running Google's script without a browser (jsdom): it runs, but do not use it.**
  A result comes out in about 0.4 s. Nothing here shows that Google would take
  it, and it differs measurably from a browser's. Making it look like a
  browser's would be forging it.
- **It is a fingerprinter.** The Messages program makes the same 105 reads of the
  browser each time: automation, screen, device, network, input, time ([below](#what-it-reads-from-the-browser)).
- **Keep what the app has:** Google's script, unchanged, in a real browser
  window (`crates/gmessages/src/check.js`, `desktop/src/google_check.rs`). It is
  needed at a login and at some renewals, so there is little to save.

**Not known:** whether Google accepts any of these results, the app's own
included. No result was sent to Google. Only a real login can show that.

## What was done, and what was not

- Fetched, logged out: the public `/web/config`, nine challenges (eight
  for Messages, one for YouTube's public check name) and the scripts they name.
  The browser runs of `check.js` fetched four more.
- Ran the script in Node 24 (bare V8, and jsdom 31.3) and in Chromium 159, with
  made-up zeros or a dummy device name as the content to vouch for.
- No account, no cookies of one, no result sent. The program itself loads one
  picture, `messages.google.com/generate_204?<6 characters>` (read where the
  network was blocked). In the four `check.js` runs that request went out.
- Google's script, the challenges and the traces are outside the repository.
- Time: two sittings, about 17 and 35 minutes by the clock. The first answered
  "can we build one" and got the reads wrong; the second watched it as a black
  box. The bytecode was **not** disassembled in full, and the result was **not**
  decrypted.

Below, *seen* means measured here; *reported* means somebody else's claim.

## How it is built (seen)

**Delivery.** `Waa/Create` answers with base64 of bytes moved by 97. Inside:
the script's address (or the script itself, see "For the app"), its hash, the
program (28–30 KB of base64) and the name of the global (`botguard`). The file
name of the script is the base64url SHA-256 of its content.

**Script.** 64 KB. An outer shell `eval`s an inner script of 63 KB with 296
functions, with 40 loops flattened into state machines. It calls
itself version 41. The program's first three characters choose the entry
(`RtT…` → `botguard.RtT_`).

**Machine.**

| Part | What it is |
|---|---|
| Registers | One numbered space for data *and* instructions: an instruction's number is the register its handler is in |
| Reading | A bit reader, not byte-aligned; the position is register 169 |
| Bytecode encryption | XOR with a keystream from a 14-round add-rotate-xor block function (rotations 8 and 3, constant 273), keyed from register 481 |
| Rekeying | An instruction can write into 481, so the key can change as the program runs |
| Calls out | Generic "read property", "write property", "call", "construct", "add listener" |
| `eval` | An instruction evaluates a string of the program's as JavaScript |
| New instructions | One handler builds further instructions from descriptions in the bytecode |
| Errors | Recorded with message and stack and written into an encrypted output register |
| Output | `!` and base64url; about 1,335–1,480 characters; different each time for the same input |

**What a program does.** In four programs for Messages:

1. Opens a hidden iframe and takes clean built-ins from it (`Object`, `Math`,
   `String`), so that a page that replaced its own is noticed.
2. Reads the source text of the interpreter's functions and handlers and feeds
   each, with its name, to one collecting function: by the look of it, a hash for
   an integrity check.
3. Edits that text (`==` to `>`, `+` to `-`, `>>>` to `<<`) and `eval`s it as
   new instructions, and swaps the interpreter's functions for fresh copies. About
   250 pieces of script are evaluated in one run.
4. Reads the browser, as listed next.

## What it reads from the browser

Seen from outside, with Google's script unchanged. A breakpoint that never stops
was put on each of 9,834 native functions of Chromium 159 (every getter and method
of its interfaces, plus `Date`, `Math`, `Intl` and the like), which the page
cannot see. A control script's reads were all caught, also those inside a new
iframe. A second run put logpoints on every copy the program makes of its
interpreter; it gives the names that do *not* exist, and the arguments. The two
agree. Whether and how a value ends up in the result was not seen: only that it
is read.

**The same in all four programs:**

| About | What is read |
|---|---|
| Automation, standard | `navigator.webdriver` (three times, also by its property descriptor); the `webdriver` attribute on `<html>` |
| Automation, by name | `domAutomationController`, `callPhantom`, `__nightmare`, `Cypress`, `cefsharp_CreatePromise`, `boundObject`, `awesomium`, `windmill`, `ubot`, `____LocationIntercept`, `PerfTestReturnValue`, `window.webdriver`, `document.__webdriver_script_fn`, ChromeDriver's `document.$cdc_…` and `$wdc_` |
| Is it really Chrome | `window.chrome`, `chrome.csi()` and its `pageT`; `a.hrefTranslate`; the wording of the error from `null.toString()`; whether the getters of `plugins` and `mimeTypes`, called directly, are native code |
| Device | `hardwareConcurrency`, `deviceMemory`, `maxTouchPoints`, `platform`, `any-pointer: fine` and `coarse`, `performance.memory` (all three values) |
| Graphics | `navigator.gpu.requestAdapter({powerPreference: "low-power"})` |
| Screen and window | `screen` width, height and the four `avail…`; `devicePixelRatio`; `outer…` and `inner…` sizes; `window.parent`, `opener` |
| Text layout | Height of "monospace" in a 5-character box, with `hyphens` on and off, language `en-US` |
| Media | `canPlayType("audio/x-m4a")` |
| Language, privacy | `navigator.languages`; `doNotTrack` (both places) |
| Permissions | `Permissions.query({name: "notifications"})` |
| Network | `connection.effectiveType`, `rtt`, `downlink`; DNS, connect and first-byte times of the page; a picture, `/generate_204?…`, and whether it fails |
| Page | `document.URL` against `location.hostname` and `pathname`; `history.length`; `isSecureContext`; `readyState` |
| Seen by a person? | `document.hidden` (about 3,500 times); an `IntersectionObserver` with `trackVisibility` on `<body>`; 61 animation frames; `navigator.userActivation` |
| Input | 32 kinds of event: keys, clipboard, pointer, mouse, drag, touch, wheel. With real input it read `key` and `timeStamp` of the key events |
| Time | `performance.now()` about 4,700 times, `timeOrigin`, `Date.now()`, local hours and minutes, time zone offset and the zone's name in the date's text |

**Different each time:** the names of the properties of about ten interfaces
picked at random from the iframe's window (`HIDDevice`, `OffscreenCanvas`,
`WebGL2RenderingContext`, …), and one or two reads of random properties of an
image. One of the four also laid out some `<span>`s and measured one. So a fixed
list of answers would not do.

**Read when the result is asked for,** not before: ChromeDriver's two names, the
window's sizes and `userActivation`.

**Not read, though common elsewhere:** `userAgent` and `userAgentData` (Google
has the request's headers), cookies, `localStorage`, `indexedDB`, canvas
pictures, WebGL parameters, audio, the list of fonts, media devices, `vendor`,
`referrer`. *Not read here* only: the test machine has no graphics card, so what
is asked of a real GPU adapter would not show.

**YouTube's program reads almost none of this.** In one run the same net caught
only the hidden iframe, random interfaces, clocks, `readyState` and the integrity
check. (Probes for names that do not exist were not looked for there.) The
interpreter is alike; each service's program decides what is read.

## How fast it changes

- **Program:** different in every one of the challenges compared, while its fixed
  reads stayed the same.
- **Script:** the same for Messages throughout these minutes. YouTube's, fetched
  at the same time and also "version 41", had other names, other instruction
  numbers and another cipher constant (856 instead of 273).
- **Rate:** not measured. The Wayback Machine did not answer (timeout, 504).
  RESONEO report two scripts with different constants 20 minutes apart, and 14,
  15 or 16 rounds in different copies, all "version 41".

## Three ways

### 1. Our own generator

It would have to: decrypt and disassemble each program; follow instructions
that exist only once `eval` has run on Google's text; answer for that exact
text; have true answers to all the reads above, the random ones included; and be
redone when the script changes. Since programs carry JavaScript, a full copy needs a
JavaScript engine and Google's script, which is option 2.

There is also **no way to tell that it is right**. A deliberately altered script
still gave an ordinary-looking `!…` result, with no error. Only Google can tell
a good result from a bad one, and trying that out means sending bad ones from
the owner's account.

### 2. Google's script without a browser

| Where | Result | Length, same challenge |
|---|---|---|
| Bare V8 | none: `E:document is not defined` | – |
| jsdom, as itself | yes, 0.3–0.4 s | 1,335–1,369 |
| Chromium | yes, 0.2–0.3 s | 1,397–1,443 |

The ranges did not overlap in any of three challenges. So the result depends on
where the script ran.

And now it is plain why. Of what the program reads, jsdom 31.3 has no `webdriver`,
`deviceMemory`, `maxTouchPoints`, `connection`, `gpu`, `userActivation`,
`doNotTrack`, `chrome`, `Permissions`, `IntersectionObserver`,
`performance.memory`, `getEntriesByType`, `isSecureContext` or `hrefTranslate`;
its `platform` is empty, and every height is 0.

`botguard-re/mint-offline.mjs` repeats this. It names itself as jsdom, prints
only the length, and sends nothing.

Why not use it:

- It most likely tells Google that no browser ran it, while the request it
  travels with would claim a browser.
- Closing the gap means inventing a browser's answers. That is forgery, and a
  moving target.
- It would put Node or an embedded engine and a DOM into the app, whose
  desktop and Android shells already have a browser window for this.

### 3. Google's script in a real browser window (now)

`check.js`, unchanged, on the real logged-out page with a dummy device name,
gave a result in all four runs: Chromium under automation, headless, and in an
ordinary window, on both `/web/config` and `/robots.txt`. Until now
it was only known to run against a made-up check (`docs/plans/new-networks.md`). It was not tried in the app's own
WebKitGTK or Android windows.

## For the app

1. **Keep the browser window.** Do not add a second route.
2. **Never touch the script's text**: no bundling, reformatting, caching of an
   edited copy, or hooks. Its text is an input, and damage shows nowhere.
3. **"A result came" is not "the check passed".** The messages in `google.rs`
   already keep the two apart; keep it so.
4. **A gap in `check.js`:** it knows only challenges that name the script's
   *address*. YouTube's came with the script *inline* (second field, sixth
   place). If Messages changes to that, the check ends with "the check came in a
   form not known here". Worth handling when that file is next changed; not done
   here.
5. **If Google still answers 49, look at our window first.** On the desktop it is
   hidden (`visible(!login.hidden())` in `desktop/src/login_window.rs`), gets no
   input, and sits on `/web/config` or `/robots.txt`. The program reads all three:
   visibility, activation and input, address. Google's own page, in use, is
   visible, just clicked, and at another address. A result still comes from a hidden tab (4 of
   4 in Chromium), so nothing here would tell us. The honest thing to try is to
   *show* the window on Google's real page and let the person click in it. Not
   tried, and no proof that this is the reason.
6. **WebKitGTK is not Chrome.** On Linux the shell's window has no `chrome`,
   `connection`, `deviceMemory` or `performance.memory` to read. Safari has none
   either, so that need not matter. Not measured here.

## The rea toolkit

[rea](https://github.com/morluto/rea) (MIT, npm `rea-agents` 7.2.0) gives a
coding agent one interface to many analysis tools. Its strength is native code
(Ghidra, IDA, Hopper), Android and Electron apps, and page captures. For
JavaScript it maps modules, imports, routes and source maps.

It helped little here. `analyze-javascript-application` parsed the inner script
(27,867 syntax nodes) and found 0 modules and 10,810 unknowns: there is nothing
for it to map in one flattened file, and no command for a custom machine in
JavaScript was found. Its
runtime commands use the same V8 inspector that was used directly here. What
worked was reading the script and breakpoints on the browser's own functions.
radare2 and Frida were not needed: there is no native code.

## Mistakes made on the way

Kept because each looked convincing:

- **"No read of `navigator` was caught."** The first version of this report said
  so. The hooks were on the interpreter's original functions, which the program
  replaces early on, so they went blind after about 845 instructions. That was
  taken for a full run. Watching the browser instead of the script put it right.
- For the same reason, the 71–106 decoding faults seen at that point say nothing
  about the run as a whole.
- Visible and hidden tabs first looked alike because the test tool made every
  page say it was visible.

## Sources

Read for understanding; nothing copied.

- RESONEO, [BotGuard analysis](https://think.resoneo.com/botguard-google/) and
  its [October 2026 update](https://think.resoneo.com/botguard-google/update-oct26/):
  builds, rounds and constants; that reformatting the script changes its output;
  that in their Google Search tests refusal followed `navigator.webdriver`.
- [dsekz/botguard-reverse](https://github.com/dsekz/botguard-reverse): the
  machine as used by reCAPTCHA. Its author says the tool works for the one
  sample only. The code is not in the repository, and the linked site did not open.
- [LuanRT/BgUtils](https://github.com/luanrt/bgutils): a library for
  YouTube's use of it. It runs Google's script, and says that it "does not bypass
  BotGuard; you still need a runtime environment that meets its checks".
- [pixelmelt](https://blog.pixelmelt.dev/recursive-vs-linear-jsvm-disassembly):
  second-hand, on instructions made at run time.

None of them shows an independent generator that a server accepted.
