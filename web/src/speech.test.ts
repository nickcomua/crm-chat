import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test, vi } from 'vitest'

import type { ChatLine, Media } from './chatFace'
import { EmojiField } from './emojiField'
import { SwipeGestures } from './gestures'
import { App, Message, type Model, initialModel } from './main'
import { RecordButton } from './recordButton'
import {
  type SpeechSettings,
  type Transcript,
  awaitsNews,
  initialSpeech,
  isSpoken,
  languageName,
  listedLanguages,
  otherLanguages,
  recogniserFor,
  variantName,
} from './speech'
import { TranscribeByNetwork, TranscribeHere } from './speechUpdates'
import { WatchThread } from './threadWatch'

const row = (
  language: string,
  extra: Partial<SpeechSettings['languages'][number]> = {},
): SpeechSettings['languages'][number] => ({
  language,
  bytes: 33_400_935,
  together: [language],
  here: false,
  update: false,
  downloading: null,
  picked: false,
  variants: [],
  variant: null,
  ...extra,
})

const settings = (extra: Partial<SpeechSettings> = {}): SpeechSettings => ({
  available: true,
  source: 'device',
  autoDetect: true,
  languages: [row('de'), row('en', { here: true }), row('ru')],
  helpers: 0,
  used: 34_000_000,
  kept: 0,
  failed: null,
  ...extra,
})

const spoken = (kind: Media['kind'] = 'voice'): Media => ({
  kind,
  fileId: 7,
  width: 0,
  height: 0,
  duration: 12,
  name: '',
  mime: 'audio/ogg',
  size: 1000,
  caption: '',
  secret: false,
  spoiler: false,
  kept: true,
})

const line = (media: Media = spoken()): ChatLine => ({
  id: '1048576',
  text: '',
  mine: false,
  time: '12:00',
  date: 1_700_000_000,
  media,
})

const withLine = (
  shown: ChatLine = line(),
  own: SpeechSettings | null = settings(),
): Model =>
  UiStruct.evolve(initialModel, {
    login: { _tag: 'Closed' },
    accounts: [
      {
        id: 'a',
        title: 'Me',
        network: 'telegram' as const,
        chats: [{ id: 'a:1', title: 'Ann', kind: 'Dialog' as const }],
      },
    ],
    selectedAccountId: 'a',
    connection: { a: 'Ready' },
    inApp: true,
    maybeOpenChatId: Option.some('a:1'),
    speech: { ...initialSpeech, settings: own, asked: true },
    faces: [
      {
        id: 'a:1',
        time: '12:00',
        preview: 'hi',
        unread: 0,
        receipt: 'none',
        history: 'Loaded',
        lines: [shown],
      },
    ],
  })

const place = { account: 'a', chatId: 'a:1', messageId: '1048576' }
const key = 'a/a:1/1048576'
const click = Message.ClickedTranscribe({
  chatId: 'a:1',
  messageId: '1048576',
  fileId: 7,
})
const transcript: Transcript = {
  text: 'Buy milk and bread.',
  language: 'en',
  onDevice: true,
}

const names = (s: {
  readonly pending: ReadonlyArray<{
    readonly command: { readonly name: string }
  }>
}) => s.pending.map(item => item.command.name)

test('who reads a message: the choice where it can be done, else this device', () => {
  expect(recogniserFor(null, true)).toBeUndefined()
  expect(recogniserFor(settings(), true)).toBe('device')
  const network = settings({ source: 'network' })
  expect(recogniserFor(network, true)).toBe('network')
  expect(recogniserFor(network, false)).toBe('device')
  const neither = settings({ available: false })
  expect(recogniserFor(neither, true)).toBeUndefined()
})

test('only voice and round messages that stay have a text', () => {
  expect(isSpoken(line())).toBe(true)
  expect(isSpoken(line(spoken('videoNote')))).toBe(true)
  expect(isSpoken(line(spoken('audio')))).toBe(false)
  expect(isSpoken(line({ ...spoken(), secret: true }))).toBe(false)
  expect(isSpoken({ ...line(), sending: true })).toBe(false)
})

test('the languages here come first, and a search finds by name', () => {
  const all = listedLanguages(settings(), '')
  expect(all.map(each => each.language)).toEqual(['en', 'de', 'ru'])
  const found = listedLanguages(settings(), ' germ')
  expect(found.map(each => each.language)).toEqual(['de'])
  expect(variantName('uz-Cyrl')).toBe('Cyrillic')
  expect(variantName('sr_latn')).toBe('Latin')
})

test('a language the browser has no name for has the one here', () => {
  // Android's WebView gives the code of Odia and nine others back.
  const names = vi
    .spyOn(Intl.DisplayNames.prototype, 'of')
    .mockImplementation(code => code)
  expect(languageName('or')).toBe('Odia')
  expect(languageName('be')).toBe('Belarusian')
  expect(languageName('xx')).toBe('xx')
  names.mockRestore()
  expect(languageName('uk')).toBe('Ukrainian')
})

test('a tap reads a message, a second hides the text, nothing is asked twice', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(withLine()).send(click)
    expect(names(s)).toEqual(['TranscribeHere'])
    s.resolve(
      TranscribeHere,
      Message.AnsweredTranscribe({ key, status: { kind: 'waiting' } }),
    )
    expect(awaitsNews(s.model.speech)).toBe(true)
    s.send(
      Message.ReceivedSpeechNews({
        news: {
          number: 4,
          state: null,
          heard: [{ ...place, status: { kind: 'done', transcript } }],
        },
      }),
    )
    expect(awaitsNews(s.model.speech)).toBe(false)
    expect(s.model.speech.number).toBe(4)
    expect(s.model.speech.entries[key]?.status).toEqual({
      kind: 'done',
      transcript,
    })
    s.send(click)
    expect(s.model.speech.entries[key]?.shown).toBe(false)
    s.send(click)
    expect(s.model.speech.entries[key]?.shown).toBe(true)
    expect(names(s)).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('news that came before the answer is not undone by it', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(withLine()).send(click)
    s.keepPending(TranscribeHere).send(
      Message.ReceivedSpeechNews({
        news: {
          number: 2,
          state: null,
          heard: [{ ...place, status: { kind: 'noWords' } }],
        },
      }),
    )
    s.resolve(
      TranscribeHere,
      Message.AnsweredTranscribe({ key, status: { kind: 'waiting' } }),
    )
    expect(s.model.speech.entries[key]?.status.kind).toBe('noWords')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a message in a language that is missing is read once it is here', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(withLine()).send(click)
    s.resolve(
      TranscribeHere,
      Message.AnsweredTranscribe({
        key,
        status: { kind: 'needs', language: 'de', bytes: 30_000_000 },
      }),
    )
    // Another language's download does not start it.
    s.send(Message.FinishedSpeechDownload({ settings: settings() }))
    expect(names(s)).toEqual([])
    const german = settings({ languages: [row('de', { here: true })] })
    s.send(Message.FinishedSpeechDownload({ settings: german }))
    expect(names(s)).toEqual(['TranscribeHere'])
    s.resolve(
      TranscribeHere,
      Message.AnsweredTranscribe({ key, status: { kind: 'done', transcript } }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a message heard in the wrong language is read again in the one chosen', () => {
  const both = settings({
    languages: [
      row('en', { here: true }),
      row('ru', { here: true }),
      row('de'),
    ],
  })
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(withLine(line(), both)).send(click)
    s.resolve(
      TranscribeHere,
      Message.AnsweredTranscribe({ key, status: { kind: 'done', transcript } }),
    )
    const entry = s.model.speech.entries[key]
    if (entry === undefined) {
      throw new Error('no text')
    }
    // Not the one it was read in, nor one that is not here.
    expect(otherLanguages(both, entry)).toEqual(['ru'])
    s.send(Message.ChoseSpokenLanguage({ key, language: 'de' }))
    expect(names(s)).toEqual([])
    s.send(Message.ChoseSpokenLanguage({ key, language: 'ru' }))
    expect(s.pending.map(item => item.command.args)).toMatchObject([
      { fileId: 7, language: 'ru' },
    ])
    s.resolve(
      TranscribeHere,
      Message.AnsweredTranscribe({ key, status: { kind: 'noWords' } }),
    )
    const byNetwork = { ...transcript, onDevice: false }
    expect(
      otherLanguages(both, {
        ...entry,
        status: { kind: 'done', transcript: byNetwork },
      }),
    ).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})

test("the network's own recogniser is asked only where it was chosen", () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(withLine(line(), settings({ source: 'network' }))).send(click)
    expect(names(s)).toEqual(['TranscribeByNetwork'])
    s.resolve(
      TranscribeByNetwork,
      Message.AnsweredTranscribe({ key, status: { kind: 'noWords' } }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

const show = Effect.fnUntraced(function* (model: Model) {
  const s = yield* HtmlScene.make(App, {})
  return s
    .given(model)
    .expectMount(SwipeGestures({ back: true, reply: true }))
    .expectMount(WatchThread({ first: '1048576' }))
    .expectMount(EmojiField({ text: '' }))
    .expectMount(RecordButton({}))
})

const button = HtmlLocator.role('button', { name: 'Show as text' })

test('the button shows with a voice message where someone can read it', () => {
  Effect.gen(function* () {
    const s = yield* show(withLine())
    s.expect(button).toExist()
  }).pipe(Effect.scoped, Effect.runSync)
  Effect.gen(function* () {
    const s = yield* show(withLine(line(), settings({ available: false })))
    s.expect(button).toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the text shows under the message, with the way to stop it before', () => {
  const entry = (status: Model['speech']['entries'][string]['status']) => ({
    ...withLine(),
    speech: {
      ...initialSpeech,
      settings: settings(),
      entries: { [key]: { place, fileId: 7, shown: true, status } },
    },
  })
  Effect.gen(function* () {
    const s = yield* show(entry({ kind: 'done', transcript }))
    s.expect(
      HtmlLocator.role('note', { name: 'Voice message as text' }),
    ).toHaveText('Buy milk and bread.')
  }).pipe(Effect.scoped, Effect.runSync)
  Effect.gen(function* () {
    const s = yield* show(entry({ kind: 'working', text: 'Buy', done: 0.4 }))
    s.expect(HtmlLocator.role('status')).toHaveText('Reading… 40%')
    s.expect(HtmlLocator.role('button', { name: 'Stop reading' })).toExist()
  }).pipe(Effect.scoped, Effect.runSync)
})
