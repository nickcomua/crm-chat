/**
 * Speech's commands, handlers and subscription (speech.ts). Kept apart from
 * the view, which `mediaView.ts` and so main.ts load.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Command, type Component, Subscription } from 'effect/ui'

import type { ChatLine } from './chatFace'
import type { Model } from './main'
import { Message } from './message'
import { accountIdOf, canInChat } from './networks'
import {
  KeptTexts,
  Place,
  SpeechAllowance,
  SpeechChoice,
  type SpeechEntry,
  SpeechNews,
  SpeechSettings,
  type SpeechState,
  SpeechStatus,
  Transcript,
  awaitsNews,
  isSpoken,
  otherLanguages,
  recogniserFor,
  speechKey,
} from './speech'
import { accountCall, desktopFailure, tauriInvoke } from './telegram'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

const BROWSER_KEY = 'crm-chat.speech'

/**
 * A browser recognises nothing itself (docs/plans/voice-to-text.md, "The
 * website"); a network's own recogniser can be chosen there, and the choice
 * is kept as the page's other settings are.
 */
const inBrowser = (
  command: string,
  args: Record<string, unknown>,
): SpeechSettings | ReadonlyArray<never> => {
  const choice = Schema.decodeUnknownOption(SpeechChoice)(args['choice'])
  if (
    command === 'speech_choose' &&
    Option.isSome(choice) &&
    choice.value.kind === 'source'
  ) {
    localStorage.setItem(BROWSER_KEY, choice.value.source)
  }
  return command === 'speech_kept'
    ? []
    : {
        available: false,
        source:
          localStorage.getItem(BROWSER_KEY) === 'network'
            ? 'network'
            : 'device',
        autoDetect: true,
        languages: [],
        helpers: 0,
        used: 0,
        kept: 0,
        failed: null,
      }
}

/** Asks the app's own recogniser. */
const ask = <A, I>(
  schema: Schema.Codec<A, I>,
  command: string,
  args: Record<string, unknown> = {},
): Effect.Effect<A, string> =>
  Effect.tryPromise(async () => {
    const tauri = tauriInvoke()
    return tauri === undefined ? inBrowser(command, args) : tauri(command, args)
  }).pipe(
    Effect.flatMap(Schema.decodeUnknownEffect(schema)),
    Effect.mapError(error =>
      desktopFailure('cause' in error ? error.cause : error),
    ),
  )

const settingsOr = Effect.match({
  onSuccess: (settings: SpeechSettings) =>
    Message.LoadedSpeechSettings({ settings }),
  onFailure: (error: string) => Message.FailedSpeechSettings({ error }),
})

const quietly = Effect.match({
  onSuccess: () => Message.AskedNothingMore(),
  onFailure: () => Message.AskedNothingMore(),
})

// Commands

export const LoadSpeech = Command.make('LoadSpeech', {}, () =>
  ask(SpeechSettings, 'speech_state').pipe(
    Effect.match({
      onSuccess: settings => Message.LoadedSpeechSettings({ settings }),
      // An app without the recogniser shows no button.
      onFailure: () => Message.AskedNothingMore(),
    }),
  ),
)

export const FindKeptTexts = Command.make(
  'FindKeptTexts',
  {
    args: {
      places: Schema.Array(Place),
      files: Schema.Record(Schema.String, Schema.Number),
    },
  },
  ({ places, files }) =>
    ask(KeptTexts, 'speech_kept', { places }).pipe(
      Effect.match({
        onSuccess: texts => Message.FoundKeptTexts({ texts, files }),
        onFailure: () => Message.AskedNothingMore(),
      }),
    ),
)

const answered = (key: string) =>
  Effect.match({
    onSuccess: (status: SpeechStatus) =>
      Message.AnsweredTranscribe({ key, status }),
    onFailure: (why: string) =>
      Message.AnsweredTranscribe({ key, status: { kind: 'failed', why } }),
  })

/** This device's own: puts the recording in its queue. */
export const TranscribeHere = Command.make(
  'TranscribeHere',
  {
    args: {
      place: Place,
      fileId: Schema.Number,
      language: Schema.optional(Schema.String),
    },
  },
  ({ place, fileId, language }) =>
    ask(SpeechStatus, 'speech_transcribe', {
      place,
      fileId,
      language,
    }).pipe(answered(speechKey(place))),
)

/** The network's own recogniser; the app keeps the text it gives. */
export const TranscribeByNetwork = Command.make(
  'TranscribeByNetwork',
  { args: { place: Place } },
  ({ place }) =>
    Effect.tryPromise(() =>
      accountCall(place.account, 'transcribe', {
        chatId: place.chatId,
        messageId: place.messageId,
      }),
    ).pipe(
      Effect.flatMap(Schema.decodeUnknownEffect(Transcript)),
      Effect.mapError(error =>
        desktopFailure('cause' in error ? error.cause : error),
      ),
      Effect.tap(transcript =>
        Effect.ignore(
          ask(Schema.Unknown, 'speech_keep', { place, transcript }),
        ),
      ),
      Effect.map((transcript): SpeechStatus =>
        transcript.text.trim() === ''
          ? { kind: 'noWords' }
          : { kind: 'done', transcript },
      ),
      answered(speechKey(place)),
    ),
)

export const StopTranscribing = Command.make(
  'StopTranscribing',
  { args: { place: Place } },
  ({ place }) => ask(Schema.Unknown, 'speech_cancel', { place }).pipe(quietly),
)

export const LoadSpeechAllowance = Command.make(
  'LoadSpeechAllowance',
  { args: { accountId: Schema.String } },
  ({ accountId }) =>
    Effect.tryPromise(() => accountCall(accountId, 'speech_allowance')).pipe(
      Effect.flatMap(Schema.decodeUnknownEffect(SpeechAllowance)),
      Effect.match({
        onSuccess: allowance =>
          Message.LoadedSpeechAllowance({ accountId, allowance }),
        onFailure: () => Message.AskedNothingMore(),
      }),
    ),
)

export const ChooseSpeech = Command.make(
  'ChooseSpeech',
  { args: { choice: SpeechChoice } },
  ({ choice }) =>
    ask(SpeechSettings, 'speech_choose', { choice }).pipe(settingsOr),
)

export const DownloadSpeech = Command.make(
  'DownloadSpeech',
  { args: { language: Schema.String } },
  ({ language }) =>
    ask(SpeechSettings, 'speech_download', { language }).pipe(
      Effect.match({
        onSuccess: settings => Message.FinishedSpeechDownload({ settings }),
        onFailure: error => Message.FailedSpeechSettings({ error }),
      }),
    ),
)

export const StopSpeechDownload = Command.make(
  'StopSpeechDownload',
  { args: { language: Schema.String } },
  ({ language }) =>
    ask(Schema.Unknown, 'speech_stop_download', { language }).pipe(quietly),
)

export const DeleteSpeech = Command.make('DeleteSpeech', {}, () =>
  ask(SpeechSettings, 'speech_delete').pipe(settingsOr),
)

/** Forgets the kept texts: an account's that is gone, or all. */
export const ForgetTexts = Command.make(
  'ForgetTexts',
  { args: { account: Schema.optional(Schema.String) } },
  ({ account }) =>
    ask(SpeechSettings, 'speech_forget', { account }).pipe(settingsOr),
)

// Updates

const setSpeech = ($: Step, change: (state: SpeechState) => SpeechState) =>
  $.evolve({ speech: change })

const setStatus = ($: Step, key: string, status: SpeechEntry['status']): Step =>
  setSpeech($, state => {
    const entry = state.entries[key]
    return entry === undefined
      ? state
      : { ...state, entries: { ...state.entries, [key]: { ...entry, status } } }
  })

const withoutEntry = ($: Step, key: string): Step =>
  setSpeech($, state => ({
    ...state,
    entries: Object.fromEntries(
      Object.entries(state.entries).filter(([known]) => known !== key),
    ),
  }))

/** Asks whoever recognises in the entry's chat. */
const transcribe = ($: Step, entry: SpeechEntry): Step => {
  const { place, fileId, language } = entry
  const { settings } = $.model.speech
  // A language is said to this device only.
  const source =
    language !== undefined && settings?.available === true
      ? 'device'
      : recogniserFor(
          settings,
          canInChat($.model, place.chatId, 'speechToText'),
        )
  if (source === undefined) {
    return $
  }
  const next = setSpeech($, state => ({
    ...state,
    entries: {
      ...state.entries,
      [speechKey(place)]: { ...entry, shown: true, status: { kind: 'asked' } },
    },
  }))
  return source === 'network'
    ? next.run(TranscribeByNetwork.make({ place }))
    : next.run(
        TranscribeHere.make({
          place,
          fileId,
          ...(language === undefined ? {} : { language }),
        }),
      )
}

/** Asks what the shell can do, the first time it matters. */
const askSettings = ($: Step): Step =>
  $.model.speech.asked
    ? $
    : setSpeech($, state => ({ ...state, asked: true })).run(LoadSpeech.make())

/**
 * With the first recording on the page, asks who can read it; and for the
 * texts kept of those in `lines`, once each.
 */
export const findKeptTexts = (
  $: Step,
  accountId: string,
  lines: ReadonlyArray<ChatLine>,
): Step => {
  const { model } = $
  const chatId = Option.getOrUndefined(model.maybeOpenChatId)
  if (chatId === undefined) {
    return $
  }
  const wanted = lines.flatMap(line => {
    if (!isSpoken(line) || line.id === undefined || line.media === undefined) {
      return []
    }
    const place = { account: accountId, chatId, messageId: line.id }
    return speechKey(place) in model.speech.looked
      ? []
      : [{ place, fileId: line.media.fileId }]
  })
  if (wanted.length === 0) {
    return $
  }
  const known = askSettings($)
  // A browser keeps none.
  if (!model.inApp) {
    return known
  }
  const keys = wanted.map(each => speechKey(each.place))
  return setSpeech(known, state => ({
    ...state,
    looked: {
      ...state.looked,
      ...Object.fromEntries(keys.map(key => [key, true])),
    },
  })).run(
    FindKeptTexts.make({
      places: wanted.map(each => each.place),
      files: Object.fromEntries(
        wanted.map(each => [speechKey(each.place), each.fileId]),
      ),
    }),
  )
}

/** An account that is gone takes its texts along. */
export const forgetAccount = ($: Step, account: string): Step => {
  const next = setSpeech($, state => ({
    ...state,
    entries: Object.fromEntries(
      Object.entries(state.entries).filter(
        ([, entry]) => entry.place.account !== account,
      ),
    ),
  }))
  return $.model.speech.settings === null
    ? next
    : next.run(ForgetTexts.make({ account }))
}

/** The Transcription tab: what each network still reads is asked anew. */
export const openedTab = ($: Step): Step =>
  $.model.accounts
    .filter(account => canInChat($.model, `${account.id}:`, 'speechToText'))
    .reduce(
      (step, account) =>
        step.run(LoadSpeechAllowance.make({ accountId: account.id })),
      askSettings($),
    )

const withSettings = ($: Step, settings: SpeechSettings): Step =>
  setSpeech($, state => ({ ...state, settings }))

/** The speech messages' handlers, spread into `main.ts`'s update. */
export const speechUpdates = {
  LoadedSpeechSettings: (
    $: Step,
    { settings }: Of<'LoadedSpeechSettings'>,
  ): Step => withSettings($, settings),
  FailedSpeechSettings: (
    $: Step,
    { error }: Of<'FailedSpeechSettings'>,
  ): Step =>
    $.evolve({
      notice: error,
      speech: state => ({
        ...state,
        settings:
          state.settings === null
            ? null
            : {
                ...state.settings,
                languages: state.settings.languages.map(each => ({
                  ...each,
                  downloading: null,
                })),
              },
      }),
    }),
  FoundKeptTexts: ($: Step, { texts, files }: Of<'FoundKeptTexts'>): Step =>
    setSpeech($, state => ({
      ...state,
      entries: {
        ...Object.fromEntries(
          texts.map(({ transcript, ...place }) => [
            speechKey(place),
            {
              place,
              fileId: files[speechKey(place)] ?? 0,
              shown: true,
              status: { kind: 'done' as const, transcript },
            },
          ]),
        ),
        // What the person asked for meanwhile stands.
        ...state.entries,
      },
    })),
  ReceivedSpeechNews: ($: Step, { news }: Of<'ReceivedSpeechNews'>): Step => {
    if (news === null) {
      return $
    }
    const told = setSpeech($, state => ({
      ...state,
      number: news.number,
      settings: news.state ?? state.settings,
    }))
    return news.heard.reduce(
      (step, { status, ...place }) =>
        status.kind === 'cancelled'
          ? withoutEntry(step, speechKey(place))
          : setStatus(step, speechKey(place), status),
      told,
    )
  },
  ClickedTranscribe: (
    $: Step,
    { chatId, messageId, fileId }: Of<'ClickedTranscribe'>,
  ): Step => {
    const place = { account: accountIdOf($.model, chatId), chatId, messageId }
    const key = speechKey(place)
    const entry = $.model.speech.entries[key]
    const kind = entry?.status.kind
    if (entry === undefined || kind === 'failed' || kind === 'needs') {
      return transcribe($, {
        place,
        fileId,
        shown: true,
        status: { kind: 'asked' },
      })
    }
    // A second tap hides the text, a third shows it again.
    return setSpeech($, state => ({
      ...state,
      entries: { ...state.entries, [key]: { ...entry, shown: !entry.shown } },
    }))
  },
  ChoseSpokenLanguage: (
    $: Step,
    { key, language }: Of<'ChoseSpokenLanguage'>,
  ): Step => {
    const entry = $.model.speech.entries[key]
    return entry === undefined ||
      !otherLanguages($.model.speech.settings, entry).includes(language)
      ? $
      : transcribe($, { ...entry, language })
  },
  ClickedStopTranscribing: (
    $: Step,
    { key }: Of<'ClickedStopTranscribing'>,
  ): Step => {
    const entry = $.model.speech.entries[key]
    return entry === undefined
      ? $
      : withoutEntry($, key).run(StopTranscribing.make({ place: entry.place }))
  },
  AnsweredTranscribe: (
    $: Step,
    { key, status }: Of<'AnsweredTranscribe'>,
  ): Step =>
    // The news may have been faster than the answer.
    $.model.speech.entries[key]?.status.kind === 'asked'
      ? setStatus($, key, status)
      : $,
  OpenedSpeechSettings: ($: Step): Step =>
    openedTab(
      $.evolve({
        settingsOpen: true,
        settingsTab: 'Transcription',
        accountPanel: Option.none(),
      }),
    ),
  LoadedSpeechAllowance: (
    $: Step,
    { accountId, allowance }: Of<'LoadedSpeechAllowance'>,
  ): Step =>
    setSpeech($, state => ({
      ...state,
      allowances: { ...state.allowances, [accountId]: allowance },
    })),
  ChoseSpeech: ($: Step, { choice }: Of<'ChoseSpeech'>): Step =>
    $.run(ChooseSpeech.make({ choice })),
  ClickedSpeechDownload: (
    $: Step,
    { language }: Of<'ClickedSpeechDownload'>,
  ): Step =>
    // Marked here at once, so that the news is asked for.
    setSpeech($, state => ({
      ...state,
      settings:
        state.settings === null
          ? null
          : {
              ...state.settings,
              failed: null,
              languages: state.settings.languages.map(each =>
                each.together.includes(language) && each.downloading === null
                  ? { ...each, downloading: 0 }
                  : each,
              ),
            },
    })).run(DownloadSpeech.make({ language })),
  FinishedSpeechDownload: (
    $: Step,
    { settings }: Of<'FinishedSpeechDownload'>,
  ): Step =>
    // What waited for a language is asked again: the person had asked.
    Object.values($.model.speech.entries)
      .filter(({ status }) => status.kind === 'needs')
      .filter(({ status }) => {
        const language = status.kind === 'needs' ? status.language : null
        return settings.languages.some(
          each =>
            each.here && (language === null || each.language === language),
        )
      })
      .reduce(transcribe, withSettings($, settings)),
  ClickedStopSpeechDownload: (
    $: Step,
    { language }: Of<'ClickedStopSpeechDownload'>,
  ): Step => $.run(StopSpeechDownload.make({ language })),
  ChangedSpeechQuery: ($: Step, { query }: Of<'ChangedSpeechQuery'>): Step =>
    setSpeech($, state => ({ ...state, query })),
  ClickedDeleteSpeech: ($: Step): Step =>
    setSpeech($, state => ({ ...state, deleting: true })),
  CancelledDeleteSpeech: ($: Step): Step =>
    setSpeech($, state => ({ ...state, deleting: false })),
  ConfirmedDeleteSpeech: ($: Step): Step =>
    setSpeech($, state => ({ ...state, deleting: false })).run(
      DeleteSpeech.make(),
    ),
  ClickedForgetTexts: ($: Step): Step =>
    setSpeech($, state => ({
      ...state,
      // Those being made go on; their texts are new.
      entries: Object.fromEntries(
        Object.entries(state.entries).filter(
          ([, { status }]) => status.kind !== 'done',
        ),
      ),
    })).run(ForgetTexts.make({})),
  AskedNothingMore: ($: Step): Step => $,
}

// Subscription

/** The shell's news, asked for only while a recording or a download runs. */
export const speechSubscriptions = (model: Model) =>
  !model.inApp || !awaitsNews(model.speech)
    ? []
    : [
        Subscription.make('speech', 'news', () => {
          let after = model.speech.number
          return Stream.fromEffectRepeat(
            Effect.suspend(() =>
              ask(SpeechNews, 'speech_news', { after }),
            ).pipe(
              Effect.map(news => {
                after = news.number
                return Message.ReceivedSpeechNews({ news })
              }),
              Effect.catch(() =>
                Effect.sleep('3 seconds').pipe(
                  Effect.as(Message.ReceivedSpeechNews({ news: null })),
                ),
              ),
            ),
          )
        }),
      ]
