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
- **Keep what the app has:** Google's script, unchanged, in a real browser
  window (`crates/gmessages/src/check.js`, `desktop/src/google_check.rs`). It is
  needed at a login and at some renewals, so there is little to save.

**Not known:** whether Google accepts any of these results, the app's own
included. No result was sent to Google. Only a real login can show that.

## What was done, and what was not

- Fetched, logged out: the public `/web/config`, seven challenges (six
  for Messages, one for YouTube's public check name) and the scripts they name.
  The browser runs of `check.js` fetched four more.
- Ran the script in Node 24 (bare V8, and jsdom 31.3) and in Chromium 159, with
  made-up zeros or a dummy device name as the content to vouch for.
- No account, no cookies of one, no result sent. The program itself loads one
  picture, `messages.google.com/generate_204?<6 characters>` (read where the
  network was blocked). In the four `check.js` runs that request went out.
- Google's script, the challenges and the traces are outside the repository.
- Time: about 20 minutes by the clock, of the 4 hours allowed. It stopped
  because the answer was clear, not because everything was mapped. The bytecode
  was **not** disassembled in full, and the result was **not** decrypted.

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

**What a program does.** About 845 instructions from about 435 places, then the
result. In three programs:

1. Opens a hidden iframe and takes `String` and `Function.prototype.toString`
   from it, so that a page that replaced its own is noticed.
2. Reads the source text of the interpreter's functions and handlers and feeds
   each, with its name, to one collecting function: by the look of it, a hash for
   an integrity check. The text of a native `toString` is among
   what is written out.
3. Edits that text (`==` to `>`, `+` to `-`, `>>>` to `<<`) and `eval`s it as
   new instructions, and replaces interpreter functions with fresh copies.
4. Listens for 32 kinds of input (keys, pointer, touch, wheel, clipboard).

No read of `navigator`, `screen`, canvas or the like was caught. That is weak
evidence: the traces miss reads made by replaced functions. Others report such
reads in other BotGuard programs.

**Noise.** Every program runs cleanly for about 832 instructions and then hits
71–106 undefined registers and unknown instructions. This was the same in
jsdom, headless Chromium and an ordinary Chromium window, so it does not tell a
browser from anything else. Why it happens is not known.

## How fast it changes

- **Program:** different in every one of the challenges compared. Of the 25 or 26
  instruction numbers a program used, 17 were common to three programs; the other
  8 or 9 were its own.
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
text; reproduce the iframe's behaviour and the error stacks; and be redone
when the script changes. Since programs carry JavaScript, a full copy needs a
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
| Chromium | yes, 0.2–0.3 s | 1,413–1,424 |

The ranges did not overlap in any of three challenges. So the result depends on
where the script ran, though the instructions executed were almost the same.
What the difference consists of was not decoded.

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
5. **If Google still answers 49**, look first at what differs from Google's own
   page: the window's engine, that it is hidden and gets no input, the page it
   is on, and the time between check and request. These are guesses.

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
worked was reading the script, debugger logpoints, and V8's call counts.
radare2 and Frida were not needed: there is no native code.

## Mistakes made on the way

Kept because each looked convincing:

- With hooks added to the source, the run seemed to have stopped early for
  tampering. It had not; about 845 instructions is a full run.
- The noise above seemed to be caused by the debugger, then by a failed check.
  An ordinary browser window shows it too.
- A hook on one "read property" handler showed no reads at all. It was the
  wrong handler.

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
