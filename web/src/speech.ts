/**
 * Voice and round video messages as text (docs/plans/voice-to-text.md), on
 * every network: the button beside one, the text under it, and Settings'
 * Transcription tab. The apps recognise speech on the device
 * (desktop/src/speech.rs); a network that has a recogniser of its own
 * (`speechToText`) can be chosen in its place.
 *
 * State, messages and pure rules; commands and handlers are in
 * `speechUpdates.ts`, the view in `speechView.ts`.
 */
import * as Schema from 'effect/Schema'

import type { ChatLine } from './chatFace'
import { english, locale, t } from './words'

/** What a recording says (crates/core `Transcript`). */
export const Transcript = Schema.Struct({
  text: Schema.String,
  words: Schema.optional(
    Schema.Array(
      Schema.Struct({
        start: Schema.Number,
        end: Schema.Number,
        from: Schema.Number,
        to: Schema.Number,
      }),
    ),
  ),
  language: Schema.optional(Schema.String),
  onDevice: Schema.Boolean,
})
export type Transcript = typeof Transcript.Type

/** Who recognises: this device, or the network's own servers. */
export const SpeechSource = Schema.Literals(['device', 'network'])
export type SpeechSource = typeof SpeechSource.Type

export const SpeechLanguage = Schema.Struct({
  language: Schema.String,
  bytes: Schema.Number,
  together: Schema.Array(Schema.String),
  here: Schema.Boolean,
  update: Schema.Boolean,
  downloading: Schema.NullOr(Schema.Number),
  picked: Schema.Boolean,
  variants: Schema.Array(Schema.String),
  variant: Schema.NullOr(Schema.String),
})
export type SpeechLanguage = typeof SpeechLanguage.Type

/** The shell's settings (crates/speech `State`). */
export const SpeechSettings = Schema.Struct({
  available: Schema.Boolean,
  source: SpeechSource,
  autoDetect: Schema.Boolean,
  languages: Schema.Array(SpeechLanguage),
  helpers: Schema.Number,
  used: Schema.Number,
  kept: Schema.Number,
  failed: Schema.NullOr(Schema.String),
})
export type SpeechSettings = typeof SpeechSettings.Type

/** What the network still reads for an account (crates/core). */
export const SpeechAllowance = Schema.Struct({
  // None: no limit.
  left: Schema.optional(Schema.Number),
  // Seconds.
  longest: Schema.optional(Schema.Number),
  resets: Schema.optional(Schema.Number),
})
export type SpeechAllowance = typeof SpeechAllowance.Type

/** A message, as the shell names it. */
export const Place = Schema.Struct({
  account: Schema.String,
  chatId: Schema.String,
  messageId: Schema.String,
})
export type Place = typeof Place.Type

/** Where a recording is (crates/speech `Status`). */
export const SpeechStatus = Schema.Union([
  Schema.Struct({ kind: Schema.Literal('waiting') }),
  Schema.Struct({
    kind: Schema.Literal('working'),
    text: Schema.String,
    done: Schema.Number,
  }),
  Schema.Struct({ kind: Schema.Literal('done'), transcript: Transcript }),
  Schema.Struct({
    kind: Schema.Literal('needs'),
    language: Schema.NullOr(Schema.String),
    bytes: Schema.Number,
  }),
  Schema.Struct({ kind: Schema.Literal('noWords') }),
  Schema.Struct({ kind: Schema.Literal('cancelled') }),
  Schema.Struct({ kind: Schema.Literal('failed'), why: Schema.String }),
])
export type SpeechStatus = typeof SpeechStatus.Type

/** What the page shows with a message. */
export const SpeechEntry = Schema.Struct({
  place: Place,
  // The recording, to ask again once a language is here.
  fileId: Schema.Number,
  // Asked: before the shell or the network has said anything.
  status: Schema.Union([
    Schema.Struct({ kind: Schema.Literal('asked') }),
    SpeechStatus,
  ]),
  // What the person said it is in, when it was heard wrongly.
  language: Schema.optional(Schema.String),
  // Hidden by a second tap; the text stays here.
  shown: Schema.Boolean,
})
export type SpeechEntry = typeof SpeechEntry.Type

export const SpeechState = Schema.Struct({
  // None until the shell has said, and in a browser.
  settings: Schema.NullOr(SpeechSettings),
  // Whether the shell was asked for them.
  asked: Schema.Boolean,
  // The last news this page has.
  number: Schema.Number,
  // By `speechKey`.
  entries: Schema.Record(Schema.String, SpeechEntry),
  // Messages whose kept text the shell was asked for, by `speechKey`.
  looked: Schema.Record(Schema.String, Schema.Boolean),
  // By account, once its network has said (Transcription tab).
  allowances: Schema.Record(Schema.String, SpeechAllowance),
  // The languages of the settings being looked through.
  query: Schema.String,
  // Asking before every model goes.
  deleting: Schema.Boolean,
})
export type SpeechState = typeof SpeechState.Type

export const initialSpeech: SpeechState = {
  settings: null,
  asked: false,
  number: 0,
  entries: {},
  looked: {},
  allowances: {},
  query: '',
  deleting: false,
}

const KeptText = Schema.Struct({ ...Place.fields, transcript: Transcript })
export type KeptText = typeof KeptText.Type
export const KeptTexts = Schema.Array(KeptText)

export const SpeechNews = Schema.Struct({
  number: Schema.Number,
  state: Schema.NullOr(SpeechSettings),
  heard: Schema.Array(Schema.Struct({ ...Place.fields, status: SpeechStatus })),
})
export type SpeechNews = typeof SpeechNews.Type

/** A choice in the settings (desktop/src/speech.rs `Choice`). */
export const SpeechChoice = Schema.Union([
  Schema.Struct({ kind: Schema.Literal('source'), source: SpeechSource }),
  Schema.Struct({ kind: Schema.Literal('detect') }),
  Schema.Struct({ kind: Schema.Literal('pick'), language: Schema.String }),
  Schema.Struct({
    kind: Schema.Literal('variant'),
    language: Schema.String,
    code: Schema.String,
  }),
])
export type SpeechChoice = typeof SpeechChoice.Type

export const speechMessages = {
  // The shell's settings, asked for or after a change.
  LoadedSpeechSettings: { settings: SpeechSettings },
  FailedSpeechSettings: { error: Schema.String },
  FoundKeptTexts: {
    texts: KeptTexts,
    files: Schema.Record(Schema.String, Schema.Number),
  },
  ReceivedSpeechNews: { news: Schema.NullOr(SpeechNews) },
  // The button beside a voice message: its text, or away with it.
  ClickedTranscribe: {
    chatId: Schema.String,
    messageId: Schema.String,
    fileId: Schema.Number,
  },
  // "Transcribe again as…", by `speechKey`.
  ChoseSpokenLanguage: { key: Schema.String, language: Schema.String },
  ClickedStopTranscribing: { key: Schema.String },
  // The shell's or the network's answer.
  AnsweredTranscribe: { key: Schema.String, status: SpeechStatus },
  // Settings' Transcription tab.
  OpenedSpeechSettings: {},
  LoadedSpeechAllowance: {
    accountId: Schema.String,
    allowance: SpeechAllowance,
  },
  ChoseSpeech: { choice: SpeechChoice },
  ClickedSpeechDownload: { language: Schema.String },
  FinishedSpeechDownload: { settings: SpeechSettings },
  ClickedStopSpeechDownload: { language: Schema.String },
  ChangedSpeechQuery: { query: Schema.String },
  ClickedDeleteSpeech: {},
  CancelledDeleteSpeech: {},
  ConfirmedDeleteSpeech: {},
  ClickedForgetTexts: {},
  AskedNothingMore: {},
} as const

export const speechKey = (place: Place): string =>
  `${place.account}/${place.chatId}/${place.messageId}`

/** Whether a message is a recording this can read. */
export const isSpoken = (line: ChatLine): boolean =>
  (line.media?.kind === 'voice' || line.media?.kind === 'videoNote') &&
  !line.media.secret &&
  line.sending !== true &&
  line.id !== undefined

/**
 * Who recognises in a chat, if anyone: the person's choice where it can be
 * done there, else this device.
 */
export const recogniserFor = (
  settings: SpeechSettings | null,
  networkHas: boolean,
): SpeechSource | undefined =>
  settings === null
    ? undefined
    : settings.source === 'network' && networkHas
      ? 'network'
      : settings.available
        ? 'device'
        : undefined

/**
 * The languages a message can be read in again on this device: those that are
 * here, but the one it was read in. None while it is being read, and none for
 * a text of the network's.
 */
export const otherLanguages = (
  settings: SpeechSettings | null,
  { status }: SpeechEntry,
): ReadonlyArray<string> => {
  const read =
    status.kind === 'done' && status.transcript.onDevice
      ? status.transcript.language
      : undefined
  const over =
    (status.kind === 'done' && status.transcript.onDevice) ||
    status.kind === 'noWords' ||
    (status.kind === 'needs' && status.language !== null)
  return over && settings?.available === true
    ? settings.languages
        .filter(each => each.here && each.language !== read)
        .map(each => each.language)
    : []
}

/** Something goes on that the shell will tell more of. */
export const awaitsNews = (state: SpeechState): boolean =>
  Object.values(state.entries).some(
    ({ status }) => status.kind === 'waiting' || status.kind === 'working',
  ) ||
  (state.settings?.languages.some(each => each.downloading !== null) ?? false)

// Languages Android's WebView knows no name for: it gives the code back.
const UNNAMED: Readonly<Record<string, string>> = {
  as: english('Assamese'),
  ba: english('Bashkir'),
  be: english('Belarusian'),
  bs: english('Bosnian'),
  ku: english('Kurdish'),
  or: english('Odia'),
  tg: english('Tajik'),
  tk: english('Turkmen'),
  tt: english('Tatar'),
  yue: english('Cantonese'),
}

const unnamed = (code: string): string => {
  const name = UNNAMED[code] ?? code
  return t(name)
}

/** What `Intl` speaks: the app's language, or the device's for English. */
const speaks = (): string | undefined => locale('') || undefined

/** A language in the person's own words; its code when nobody knows it. */
export const languageName = (code: string): string => {
  try {
    const tag = code.replaceAll('_', '-')
    const name = new Intl.DisplayNames(speaks(), { type: 'language' }).of(tag)
    return name === undefined || name.toLowerCase() === tag.toLowerCase()
      ? unnamed(code)
      : name
  } catch {
    return unnamed(code)
  }
}

// What the codes of the models say that no locale's name does.
const VARIANTS: Readonly<Record<string, string>> = {
  sr_latn: english('Latin'),
  sr: english('Cyrillic'),
}

/** A way of writing, without the language's name: "Cyrillic". */
export const variantName = (code: string): string => {
  const known = VARIANTS[code]
  if (known !== undefined) {
    return t(known)
  }
  const [language = '', ...rest] = code.split(/[-_]/)
  const script = rest[0]
  if (script === undefined) {
    return languageName(language)
  }
  try {
    const name = /^[A-Z][a-z]{3}$/.test(script)
      ? new Intl.DisplayNames(speaks(), { type: 'script' }).of(script)
      : /^[A-Z]{2}$/.test(script)
        ? new Intl.DisplayNames(speaks(), { type: 'region' }).of(script)
        : undefined
    return [name ?? script, ...rest.slice(1)].join(', ')
  } catch {
    return rest.join(', ')
  }
}

/** The languages the settings list: those here first, as `query` finds them. */
export const listedLanguages = (
  settings: SpeechSettings,
  query: string,
): ReadonlyArray<SpeechLanguage> => {
  const wanted = query.trim().toLocaleLowerCase()
  const found = settings.languages.filter(
    ({ language }) =>
      wanted === '' ||
      languageName(language).toLocaleLowerCase().includes(wanted) ||
      language === wanted,
  )
  return [
    ...found.filter(each => each.here),
    ...found.filter(each => !each.here),
  ]
}

/** "2 left, of up to 5:00 each"; nothing where there is no limit. */
export const allowanceLabel = (allowance: SpeechAllowance): string =>
  allowance.left === undefined
    ? ''
    : allowance.left === 0
      ? t('None left for this account now.')
      : allowance.longest === undefined
        ? t('{left} left.', { left: allowance.left })
        : t('{left} left, of up to {length} each.', {
            left: allowance.left,
            length: `${Math.floor(allowance.longest / 60)}:${String(allowance.longest % 60).padStart(2, '0')}`,
          })
