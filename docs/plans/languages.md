# The app in other languages

Item 59 of `telegram-gaps.md`. The mechanism is built and Settings has the
choice; the first files are moved over. The rest of the page waits until the
branches that still change its texts are in.

**The Ukrainian and Russian words are written by a machine. Somebody who
speaks the language has to read them, in the app and not only in the file,
before anyone calls them good.** Tests can say that a text is there and has
its values, never that it is right.

## What there is (counted on 2026-12-23, bba5676d)

The page, by a script that reads the code; about, because it guesses which
texts are for people:

- About 1,900 different texts in some 140 files, 11,000 words. `overlays.ts`
  has 200, `shellView.ts` 130, `roomsView.ts` 125.
- About 370 of them are put together with values (`` `Proxy for ${name}` ``).
- Some 30 places choose between one and many by `=== 1`. Ukrainian and
  Russian need three forms, so each of these is a change, not a lookup.
- About half are names for screen readers (`aria-label`), which are as much
  a text as the rest.
- Dates and numbers: 20 calls of `Intl` or `toLocale…`, with `en`, `en-US`
  and `en-GB` written in. `timerLabel` and the like make "3 days" by hand.

Outside the page:

- Rust: about 500 different error texts in 119 files. The page shows them as
  they come. Some go on with what a network's server said, which no
  list of ours can have.
- Rust also writes the words of notifications: "New message", "Media".
- Android: 14 texts in Kotlin (notifications, their channels and buttons).
- The mock and the preview page: names and messages of made-up people. They
  stand for what others write and are not translated.

The UI steps look for elements by their English names in about 880 places.

## What the platform offers

- Effect UI has nothing for texts; only its `DatePicker` takes a `locale`.
- `Intl` has the plural rules, numbers, dates, lists and names of languages
  and is in every web view we use.
- `Intl.MessageFormat`, which would do whole messages, is still a proposal
  at an early stage at TC39. Nothing here waits for it.
- A library (i18next, FormatJS) would bring its own message language and a
  parser for what is one lookup, `Intl.PluralRules` and a replacement: the
  whole of `words.ts` is shorter than its setup. So there is none.

## How it works (`web/src/words.ts`)

The English text stays where it is used, and is the key:

```ts
t('Set a PIN')
t('Proxy for {network}', { network: 'Telegram' })
tCount(files, '{count} file', '{count} files')
```

- **The code stays readable**, a search for what the screen says finds the
  place, and the English app cannot lack a text. The price: changing an
  English text means changing its key in every language. A test says so.
- **Values** are checked by the compiler: `t` wants exactly the names in the
  braces. A number among them is written as the language writes it.
- **Numbers**: `tCount` takes the forms `Intl.PluralRules` names. English has
  its two in the call; the others have theirs in their file.
- **The same English, another meaning**: `Usual##colours`. What follows `##`
  is never shown; Ukrainian needs "Звичайні" for colours and "Звичайний" for
  a size.
- **Constants** are read before the language is known. They hold
  `english('Sea')`, and `t(name)` is where it is shown.
- **Dates** go through `Intl` with `locale('en-GB')`: that country's way for
  English as now, the app's language otherwise.

Which language it is belongs to the model (`settings.language`). The root view
tells `words.ts` before it draws. So no view needs a new argument, which would
be a change to nearly every function of the page. That works because the page
is drawn from the root each time; `h.lazy`, which nothing uses, would keep old
words, and a view that takes it up has to have the language among its
arguments.

Each language is a file of its own (`web/src/languages/uk.ts`) and is fetched
only when it is chosen, before the page starts or at the choice.

### When a text is missing

It is shown in English, the values filled in. If the whole file does not come,
the app starts in English. A text already on the screen from before a change
of language, such as an error, stays as it was until it goes.

A test fails for a missing text all the same: fallback is for the running app,
not a way to leave work.

## What the tests hold (`words.test.ts`)

- Each text in the code has its words in each language, and no language has
  words for a text that is gone.
- The values are the same, and each form of a number is there.
- No text is put together in the call, and none is said before the language is
  known.
- In a file that was moved over, no text for people is left outside `t`. The
  test guesses what is a text: a single word is only seen where it is plainly
  shown (a label, a button, a child), so it can still miss one.

## The UI scenarios

They stay in English. The app is English unless a person chose otherwise,
and each scenario starts with empty storage. One scenario ("The app speaks
another language, and English again", `lock-and-look.feature`) changes the
language and back. The label of the choice always has "Language" in it, for the
step and for a person who got into a language they cannot read.

If the app ever follows the device's language by itself, the runner must
choose English first.

## Which languages

English, Ukrainian, Russian. Nothing speaks against them: both have files of
the same shape, both need the three forms, so the mechanism is tried where it
is hard. Neither is written from right to left; Arabic or Hebrew would need
the layout looked at too, and is not part of this.

**The app stays English until a person chooses.** Following the device comes
when all of the page is moved: a page half in Ukrainian is a choice one can
make and not a surprise. Until then Settings says that only a part is there.
Screen readers are told the chosen language for the whole page, so they read
the English rest with the wrong voice until then.

## What stays as it is

- What people wrote, and the names of chats, files and themes that come from a
  network.
- Names: networks, SOCKS5, GIF.
- What a server said, where we have no words for it.
- Logs, and what only a developer sees.
- The texts that must match something outside the app, such as the names of
  menus in another network's site a person is told to press.

## Words that are the same everywhere

For whoever moves a file: the same thing has one word in the whole app. These
words too are a machine's choice, for a speaker to confirm or change; a change
is made in all of the file at once.

Never translated: the names of networks and apps (Telegram, WhatsApp, Discord,
Messenger, Instagram, Signal, TikTok, Google Messages), SOCKS5, HTTP, MTProto,
QR, GIF.

| English | Ukrainian | Russian |
| --- | --- | --- |
| account | обліковий запис | аккаунт |
| device | пристрій | устройство |
| to log in / to log out | увійти / вийти | войти / выйти |
| login code | код для входу | код для входа |
| password | пароль | пароль |
| PIN | PIN-код | PIN-код |
| passkey | ключ доступу | ключ доступа |
| recovery e-mail | пошта для відновлення | почта для восстановления |
| login e-mail | пошта для входу | почта для входа |
| username | ім’я користувача | имя пользователя |
| proxy | проксі | прокси |
| disappearing messages | зникомі повідомлення | исчезающие сообщения |
| self-destructing media | самознищувані медіа | самоуничтожающиеся медиа |
| read receipts | сповіщення про прочитання | отчёты о прочтении |
| last seen | час останнього відвідування | время последнего посещения |
| to block / to unblock | заблокувати / розблокувати | заблокировать / разблокировать |
| stories | історії | истории |
| sticker | стікер | стикер |
| ghost mode | режим привида | режим призрака |
| streamer mode | режим стримера | режим стримера |

"This app" is "ця програма" and "это приложение". A person is addressed as
"ви" / "вы", in small letters. A button says what it does as a verb without a
person: "Зберегти", "Сохранить". A name put into a sentence stands after a
colon or in quotes («Lost Phone»), as we cannot decline it.

## The order of the rest

1. *Done:* the mechanism, the choice, App lock, Look, what loads by itself,
   saving a chat, proxies, and the parts of the settings' panels.
2. *Done:* the account's pages (devices, details, privacy, new chats,
   password, passkeys, storage, spam) and `dates.ts`. What
   comes from Rust on these pages (a privacy setting's note, why the network
   said no) is still English, and so are the units of sizes ("12 MB").
3. The rest of the page, in the order of "The files that are left", once all
   branches are in. A file joins `MOVED` in the test when it is done.
4. The texts from Rust, as "What Rust says" proposes.
5. Notifications: Android's texts to `strings.xml`, with the app's language
   set through Android's own per-app setting (13 and later; before it the
   device's language). The words from Rust: the page tells the core the
   language, as it tells it of the lock.
6. The hint in Settings goes, and the choice "as the device" comes.

## The files that are left

Counted on 2026-12-23 at e509efad by the script that guesses texts: 117 files,
about 1,700 places. The number behind a file is its places; the same text in
two places counts twice. Each group is one commit, so that it can be checked
and merged by itself.

1. **Settings and accounts**, what the pages already moved hang off:
   `networkLogin` 68, `loginView` 34, `pasteLogin` 23, `backup` 19,
   `accountManager` 16, `accountTrouble` 14, `cloneLogin` 12, `slackLogin` 11,
   `ghostView` 9, `loginFields` 3, `pushNotice` 2.
2. **Menus and what opens over a chat**: `overlays` 122, `forward` 20,
   `chatKey` 14, `pins` 14, `deletedView` 14, `shareIn` 9, `messageInfo` 9 (with
   the units of sizes), `details` 10, `spam` 8, `attachMenu` 3.
3. **Writing and sending**: `later` 48, `schedule` 26, `writing` 24,
   `replying` 8, `voiceRecorder` 6, `sendOptions` 5, `unsentTexts` 5,
   `videoRecorder` 5, `formatting` 3, `sendHow` 3, `suggest` 3, `recordButton` 2.
4. **Groups, people, contacts**: `roomsView` 82, `asideView` 69, `rooms` 47,
   `addressBookView` 44, `profileView` 32, `peopleView` 26, `join` 15,
   `contactsView` 11, `people` 8, `ownBio` 7, `membersView` 6, `roster` 4,
   `senderSearch` 4, `aside` 3.
5. **Media, polls, places, stories**: `libraryView` 55, `mediaView` 36,
   `pollView` 36, `speechView` 34, `storiesView` 26, `placesView` 25,
   `ownPhotos` 17, `libraryUpdates` 15, `ownStories` 15, `stickerShelf` 15,
   `viewerVideo` 15, `gifs` 13, `poll` 13, `articleView` 11, `cameraView` 11,
   `mediaEditorView` 11, `cardsView` 8, `player` 8, `linkMediaView` 6,
   `linkCard` 5, `places` 5, `emoji` 4, `stars` 4, `stories` 3.
6. **Shortcuts, bots, finding, SIM cards**: `shortcuts` 51, `bots` 17,
   `activity` 13, `carriage` 12, `finder` 11, `shortcutsView` 11, `commands` 5,
   `sims` 4, `push` 3.
7. **Last, as other branches have them open now**: `shellView` 74, `main` 35,
   `threadView` 34, `chatFace` 18, `telegram` 15, `reactions` 10,
   `topicsView` 7, `topics` 3, `networks` 2, `unseen` 2, `addressBookState` 1.
   `shellView` and `threadView` are what a person sees most, so the app looks
   half moved until this group is in.

The files with one or two places that are not named go with the group they
belong to. Workers (`telegramWorker`, `mediaWorker`, `pushWorker`) do not know
the language: what they say is treated as a text from Rust, below.

How a group is done: the texts are put through `t` by a script, the counts
with one and many (some 50 places) and the texts put together by hand, then the
words, then the guard test, then a look in Ukrainian at a phone's width. That
look found what no test had: titles cut off, and a button left in English.

## What Rust says (a proposal, nothing of it is built)

By a search of the sources there are about 700 places where an error has fixed
words and about 160 where values are put in. All arrive at the page as one
bare string (`crates/network/src/error.rs`), and `desktopFailure`
(`telegram.ts`) hands it to the views from about 40 files.

### Fixed words: nothing changes in Rust

The English sentence is the key, as in the page: `desktopFailure` looks the
text up and shows it as it came when no language has it. What a server said
passes through unharmed. The table of Telegram's codes that is in
`desktopFailure` today (`EMAIL_INVALID` and others) stays there and goes
through `t`. One place in the page and no Rust, for about four of five places.

### Values: the sentence with holes is the code

```rust
Err(say!("Telegram asks to wait {time}.", time = Seconds(wait)))
```

`Error` then holds the sentence with its holes and the values beside the
finished English text, and is sent as

```json
{ "message": "Telegram asks to wait 40 seconds.",
  "say": "Telegram asks to wait {time}.", "values": { "time": { "seconds": 40 } } }
```

- An error without values stays the bare string it is now.
- `desktopFailure` reads `message` of an object already, so a page that knows
  nothing of `say` shows English. Logs and the Rust tests read `message`.
- A value is a text (a name, a file, what a server said), a number, or a time
  in seconds, which the page writes with `timerLabel`. A number that changes
  the words around it says so (`count`), and the page takes `tCount`.
- Not chosen: codes of their own (`WAIT_SECONDS`). Each would need a name, an
  English sentence somewhere else, and a table that keeps the two together;
  the sentence is all three. The price is the same as in the page: a changed
  sentence is a new key. Where the page must *act* on an error and not only
  show it, a code of its own is right, and is not a matter of languages.
- The first to move are those a person meets: waiting, limits of length and
  size, the proxy. An error only a developer sees can stay.

### Keeping the list true

The website is built from `web/` alone, so a page test cannot read the Rust
sources. A committed list, `web/src/languages/fromRust.json`, holds the
sentences. A Rust test collects those of `Error::new`, `Err` and `say!` and
fails when the list differs, and writes it when asked to; `words.test.ts` wants
the words for each in it. Whoever changes a sentence in Rust is so told to
change the list, and by that the words. The Rust builds of `flake.nix` need the
file named among their sources, as `slackManifest.json` is. The first list needs reading by hand:
texts for developers are left out by a mark in it, with the reason.

### What is not an error

- **Notes of settings** (`note`, `also`): fixed words, looked up in the same way.
  Instagram's switch for being seen online does it already, as one sentence
  the page knows by heart.
- **"Photo", "Voice message" in the chat list**: these stand in the field for
  what a person wrote. They must not be looked up: somebody may have written
  "Photo". The core has to say which it is (the kind of the last message, with
  an empty text), which is a change of the chat's data and a step of its own.
- **Notifications** are made while the page may be closed: step 5.

### Order

First the fixed words with the list (no change on the wire), then `say!` and
its first users, then the chat list's labels. Each is a commit of its own.
To be decided by the coordinator: whether `say!` goes in with the first step,
as it touches `crates/network`, which every network uses.
