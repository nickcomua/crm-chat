# Voice messages as text, on this device

Item 36 of [telegram-gaps.md](telegram-gaps.md). The owner, 2026-12-22:
"Voice to text is not premium anymore its on device; copy all their manager
and settings for on device models."

## What Telegram really has (read on 2026-12-22)

**The owner is right.** Telegram's own source confirms it: the interface
strings of Desktop, Android and iOS, and an integration guide in the iOS
repository. The press reported the announcement on 2 December 2026. The one
gap: Telegram's blog index showed no post on it (its newest was of 25
August), so the facts below rest on the source, not on an announcement of
Telegram's own.

| | On the device | "Cloud-based" |
|---|---|---|
| Who | everyone: no Premium, no weekly number, no waiting | Premium (others have a few tries a week through the older call) |
| Default | for accounts without Premium | for accounts with Premium |
| The recording | stays on the device | goes to Telegram's servers |
| Languages | 75, in 38 packs of 29 to 38 MiB | more, Telegram says |

- **How it starts:** a tap on the button by a voice message. We found no
  automatic mode and no choice by chat.
- **Settings, "Transcription":** Auto-Detect (on at first); the languages, each
  with its size, Download, progress, Update when a newer file is there, and
  for a few a choice of script (Uzbek, Kurdish); "Delete all languages";
  "Voice message transcription: On device / Cloud-based"; "Transcribe while
  recording" (on at first), which sends text in place of a voice message; and
  a page "Private by Design".
- **Downloads:** by a tap, or by themselves when the automatic media download
  allows it on this connection; updates on Wi-Fi.
- **Rules:** which language a message is in is always detected, whatever is
  picked in the settings, since it may be someone else's language. A language
  no model has gives "No words recognized." About 82 minutes is the longest.
  The text and the words' times are kept with the message. Secret chats are
  never sent to the server.
- **Also there:** dictation, captions for calls, stories and videos. Not part
  of item 36.

Sources:
[lang.strings of Desktop](https://github.com/telegramdesktop/tdesktop/blob/dev/Telegram/Resources/langs/lang.strings) (`lng_dictation_…`),
[Desktop's changelog](https://github.com/telegramdesktop/tdesktop/blob/dev/changelog.txt) (7.5, 3 December),
[strings.xml of Android](https://github.com/DrKLO/Telegram/blob/master/TMessagesProj/src/main/res/values/strings.xml) (`SpeechToText…`),
[the guide in the iOS repository](https://github.com/TelegramMessenger/Telegram-iOS/blob/master/docs/superpowers/specs/2026-11-24-speech-on-device-guide.md),
[Lapaas Voice, 3 December](https://lapaasvoice.com/telegram-adds-on-device-speech-to-text-across-chats-plans-to-open-source-ai-models),
[Unite.AI, 2 December](https://www.unite.ai/telegram-debuts-dictator-for-mac-and-an-algorithmic-news-feed/).
Behaviour and settings were read; no code and no artwork is copied.

## The models

**TinyASR**, made by Telegram: the
[models](https://huggingface.co/TelegramMessenger/TinyASR) (revision
`66eb28e9aa05ea81270ea0d4d65a4e1676df85b7`) and the
[library](https://github.com/dkaraush/tinyasr) (Rust, no dependencies, with a
WebAssembly build). Besides the packs: language detection (4 MB), Silero VAD
that finds the speech (2 MB, MIT), paragraphs (0.7 MB).

**Licence: GPL-3.0-or-later, library and models.** This repository is public
and has no licence, so a build given to anyone may not contain the library
unless the whole app goes under the GPL: the same question as Signal's
(`new-networks.md`, "Signal's licence"). Until the owner decides, the library
is behind the cargo feature `gpl-speech`, off in every released build and on
in personal ones.

## The network's own recogniser

`SpeechToText` in `crates/network/src/speech.rs` (`speechToText`), the second
choice, off at first. Telegram implements it with `recognizeSpeech`: without
Premium it has the tries Telegram allows and says how many are left. The mock
has it too. The types fit WhatsApp and Messenger, should their clients learn
theirs.

## What is built

`crates/speech` does it for every network: the page hands it a downloaded
voice or round message, never a network. It keeps the settings, the models and
the texts in the app's folder, and reads one message at a time on a thread of
low priority. A reading can be stopped, and works offline. The models are let
go from memory a minute after the last one. What recognises is behind the
trait `Recogniser`, so another engine can take TinyASR's place.

Settings, "Transcription", has Auto-Detect, the languages with their size,
Download, Stop, Delete and script, "Delete all languages", and who reads: this
device (at first) or the network's servers, where the network has that.

Models come from Telegram's Hugging Face page, at the revision above. Each
file's address and SHA-256 are in `crates/speech/src/catalog.rs`; one that does
not match is thrown away. No recording leaves the device.

Under a text, "Transcribe again as…" lists the other languages that are here,
for a message whose language was heard wrongly. The detector is not asked then.

**Other than in Telegram:**

- With Auto-Detect off, only the languages picked are recognised.
- Models are downloaded only when the person asks, never by themselves.
- There is no "Transcribe while recording" and no dictation.

**The website** has no recogniser of its own: the library's WebAssembly build
would put GPL code into the released site. There the network's recogniser can
still be chosen, where there is one. The same holds for released desktop and
Android builds until the owner decides on the licence.

**Tests** use a pretended recogniser (`posed.rs`), which serves its own models
on the machine. They show the manager, the queue and the page, not how well
speech is recognised.

## Measured (2026-12-23)

Real people reading single sentences: the first 30 test recordings of each
language in [FLEURS](https://huggingface.co/datasets/google/fleurs) (Google,
CC BY 4.0), made into Opus of 32 kbit/s, as a voice message is, and compared
with its transcripts. Auto-Detect was on, and only that language's pack was
there. Case and punctuation do not count; a number written another way does.

Machine: the project's server, ARM Neoverse-N1, 16 processors, four threads
used, with other builds running (load 37 to 63). The third column depends on
that load, the fourth much less.

| Language (pack) | Words wrong | Seconds of waiting per second of speech | Seconds of processor per second of speech | Most memory |
|---|---|---|---|---|
| English (en-ru-uk) | 7.6 % | 0.34 | 0.14 | 177 MB |
| Russian (en-ru-uk) | 9.7 % | 0.25 | 0.16 | 238 MB |
| Ukrainian (en-ru-uk) | 8.0 % | 0.22 | 0.15 | 173 MB |
| German | 10.7 % | 0.18 | 0.15 | 240 MB |
| Spanish | 4.4 % | 0.15 | 0.12 | 180 MB |
| French | 10.2 % | 0.17 | 0.19 | 197 MB |

- Memory is of the whole test program, which has 11 MB before anything.
- 14 and a half minutes of English in one recording: 10.2 % of the words
  wrong, 148 s, 257 MB. Nothing is lost where a recording is cut into
  sections.
- Of 180 recordings, three were taken for a language whose pack was not there
  (Ukrainian for Belarusian; German for Romanian and for Slovenian). The app
  then offers to download it; with Auto-Detect off this cannot happen. Their
  words count as wrong above. One Russian recording was written in Ukrainian.
- Speech from a synthesizer (espeak-ng) is not a fair test: of eleven minutes
  of it, ten words were found, though the same eleven seconds alone gave 31.
- A second language in one recording is lost, since the language is decided
  from the start.
- Not measured: a noisy room, and the other packs.

The same recordings on a desktop computer: x86_64, AMD Ryzen 7 5800H (8 cores,
16 threads), four threads used, load 1.5 to 3.5, the program held to six
processors and a low priority. Done twice: the times
differ by about 1 %, and the memory is the higher of the two. Times are of the
whole program, its start included.

| Language (pack) | Words wrong | Seconds of waiting per second of speech | Seconds of processor per second of speech | Most memory |
|---|---|---|---|---|
| English (en-ru-uk) | 7.8 % | 0.033 | 0.075 | 142 MB |
| Russian (en-ru-uk) | 9.7 % | 0.037 | 0.084 | 186 MB |
| Ukrainian (en-ru-uk) | 7.8 % | 0.034 | 0.077 | 137 MB |
| German | 10.7 % | 0.036 | 0.083 | 191 MB |
| Spanish | 4.5 % | 0.030 | 0.070 | 147 MB |
| French | 10.3 % | 0.043 | 0.100 | 159 MB |

- So half a minute of speech takes about a second there.
- The 14 and a half minutes of English: 10.2 % of the words wrong, 19 s,
  212 MB, the first words after 1.6 s.
- The waiting cannot be compared with the server's, which was busy; the
  processor time can, roughly: this computer needs a little over half of it.
- The program has 5 MB before anything here.

The same recordings on a phone: Pixel 9 Pro XL, Android 17, on USB power and
cool (thermal status 0 all the time). These numbers come from the test program
`crates/speech/examples/read.rs`, started over adb beside the app. They do
not come from the app's own button.

| Language (pack) | Threads | Screen | Words wrong | Seconds of waiting per second of speech | Seconds of processor per second of speech | Most memory |
|---|---|---|---|---|---|---|
| English (en-ru-uk) | 4, any core | on | 7.8 % | 0.19 | 0.46 | 141 MB |
| Ukrainian (en-ru-uk) | 4, any core | on | 7.8 % | 0.19 | 0.46 | 142 MB |
| English (en-ru-uk) | 2, cores 4 to 7 | off | 7.8 % | 0.18 | 0.29 | 142 MB |
| Ukrainian (en-ru-uk) | 2, cores 4 to 7 | off | 7.8 % | 0.18 | 0.29 | 142 MB |

- So half a minute of speech takes five to six seconds in the program. The
  app's own button was faster in two single tries with the app in front: 14.7 s
  of Ukrainian read in 1.1 s, and 15.6 s of English in 1.6 s with the model's
  loading. Why is not known; Android gives the app in front more speed.
- Two threads on the faster cores waited no longer than four on any core, and
  took over a third less processor time. The passes differ in the cores and in
  the screen too, so this does not yet prove that two threads are enough.
- The 14 and a half minutes of English, four threads: 9.4 % of the words
  wrong, 128 s, 186 MB, the first words after 5.6 s.
- The pack en-ru-uk is a download of 38 MB with its helper files, and 46 MB on
  the phone.
- Not measured there: Russian to the end (the run broke off; 25 of the 30
  recordings had 9.7 % of the words wrong), German, Spanish, French, battery.
