/**
 * Files sent as plain files that play where they are, like the network's own
 * videos and music (playable.ts): the row in the thread, the look at the
 * first bytes of one whose type and name say nothing, and what comes after a
 * file did not play.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Queue from 'effect/Queue'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Command, type Component, Subscription } from 'effect/ui'

import { type ChatLine, type Media, fileKey } from './chatFace'
import type { Model } from './main'
import { isStream } from './mediaOpening'
import { Message } from './message'
import type { Seen } from './playFilesState'
import {
  type Playable,
  asPlayed,
  lineAsPlayed,
  playableByBytes,
} from './playable'
import {
  fileHead,
  givesPieces,
  makePlayable,
  makesPlayable,
  openElsewhere,
  stopMaking,
} from './telegram'
import { t } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

const seenOf = (model: Model, media: Media): Playable | undefined => {
  const seen =
    model.playFiles.seen[fileKey(model.selectedAccountId, media.fileId)]
  return seen === undefined || seen.kind === ''
    ? undefined
    : { kind: seen.kind, mime: seen.mime }
}

/** Whether the file was looked at, and does not play. */
export const isOther = (model: Model, media: Media): boolean =>
  model.playFiles.seen[fileKey(model.selectedAccountId, media.fileId)]?.kind ===
  ''

/** Whether a sound was tried, and does not play here. */
export const doesNotSound = (model: Model, fileId: number): boolean =>
  model.playFiles.mute.includes(fileKey(model.selectedAccountId, fileId))

export const isLookedAt = (model: Model, fileId: number): boolean =>
  model.playFiles.looking.includes(fileKey(model.selectedAccountId, fileId))

/** A message's media, or line, as it plays. */
export const playedMedia = (model: Model, media: Media): Media =>
  asPlayed(media, seenOf(model, media))
export const playedLine = (model: Model, line: ChatLine): ChatLine =>
  line.media === undefined
    ? line
    : lineAsPlayed(line, seenOf(model, line.media))

// Commands

const File = {
  accountId: Schema.String,
  fileId: Schema.Number,
  mime: Schema.String,
  key: Schema.String,
}

export const LookAtFile = Command.make(
  'LookAtFile',
  {
    args: { ...File, chatId: Schema.String, messageId: Schema.String },
  },
  ({ accountId, fileId, mime, key, chatId, messageId }) =>
    Effect.tryPromise(() => fileHead(accountId, fileId, mime)).pipe(
      Effect.map((head): Seen => playableByBytes(head) ?? { kind: '', mime }),
      Effect.match({
        onSuccess: seen =>
          Message.LookedAtFile({ chatId, messageId, fileId, mime, key, seen }),
        onFailure: () => Message.FailedFile({ key }),
      }),
    ),
)

export const AskForPieces = Command.make(
  'AskForPieces',
  { args: File },
  ({ accountId, fileId, mime, key }) =>
    Effect.tryPromise(() => givesPieces(accountId, fileId)).pipe(
      Effect.orElseSucceed(() => false),
      Effect.map(gives =>
        gives
          ? Message.FoundUnplayable({ fileId, key })
          : Message.LostPieces({ fileId, mime, key }),
      ),
    ),
)

export const OpenElsewhere = Command.make(
  'OpenElsewhere',
  { args: { ...File, name: Schema.String } },
  ({ accountId, fileId, mime, name }) =>
    Effect.tryPromise(() => openElsewhere(accountId, fileId, name, mime)).pipe(
      Effect.match({
        onSuccess: () => Message.CompletedQuietly(),
        onFailure: () =>
          Message.FailedAction({
            error: t('No app on this device opens this file.'),
          }),
      }),
    ),
)

// Updates

/** How far the app is with making a file playable, in percent. */
export const makingOf = (model: Model, fileId: number): number | undefined =>
  Option.getOrUndefined(
    Option.filter(
      model.playFiles.making,
      now => now.key === fileKey(model.selectedAccountId, fileId),
    ),
  )?.percent

/** Nobody waits any more for the file the app is making playable. */
export const leaveMaking = ($: Step): Step =>
  Option.match($.model.playFiles.making, {
    onNone: () => $,
    onSome: ({ key }) =>
      $.evolve({
        playFiles: state => ({
          ...state,
          making: Option.none(),
          asked: state.asked.filter(known => known !== key),
        }),
      }),
  })

/** No way is left: the viewer says it of a video itself. */
const giveUp = ($: Step, fileId: number, key: string): Step => {
  // The next press may try again: the phone may have been in the way.
  const next = $.evolve({
    playFiles: state => ({
      ...state,
      asked: state.asked.filter(known => known !== key),
    }),
  })
  return Option.exists($.model.audio, now => now.track.fileId === fileId)
    ? next.evolve({
        audio: Option.none(),
        playFiles: state => ({
          ...state,
          mute: [...state.mute.filter(known => known !== key), key],
        }),
      })
    : next
}

/** The app makes a file playable, where it can and nobody asked before. */
const make = ($: Step, fileId: number, key: string): Step =>
  !makesPlayable() || $.model.playFiles.asked.includes(key)
    ? giveUp($, fileId, key)
    : leaveMaking($).evolve({
        playFiles: state => ({
          ...state,
          making: Option.some({
            accountId: $.model.selectedAccountId,
            fileId,
            key,
            percent: 0,
          }),
          asked: [...state.asked, key],
        }),
      })

/** The app makes the file while someone waits for it. */
export const makingSubscriptions = (model: Model) =>
  Option.match(model.playFiles.making, {
    onNone: () => [],
    onSome: ({ accountId, fileId, key }) => [
      Subscription.make('make-playable', key, () =>
        Stream.callback<Message>(queue =>
          Effect.gen(function* () {
            yield* Effect.addFinalizer(() => Effect.sync(stopMaking))
            const url = yield* Effect.tryPromise(() =>
              makePlayable(accountId, fileId, percent => {
                Queue.offerUnsafe(
                  queue,
                  Message.ReportedMaking({ key, percent }),
                )
              }),
            ).pipe(Effect.orElseSucceed(() => ''))
            Queue.offerUnsafe(queue, Message.MadePlayable({ fileId, key, url }))
          }),
        ),
      ),
    ],
  })

const without = (
  files: Readonly<Record<string, string>>,
  key: string,
): Record<string, string> =>
  Object.fromEntries(Object.entries(files).filter(([known]) => known !== key))

/** What the handlers need of main.ts. */
export type PlayFilesSteps = {
  readonly view: (step: Step, chatId: string, messageId: string) => Step
  readonly play: (step: Step, chatId: string, line: ChatLine) => Step
  readonly lineOf: (
    model: Model,
    chatId: string,
    messageId: string,
  ) => ChatLine | undefined
  /** What a press on a file that does not play does. */
  readonly fetch: (step: Step, fileId: number, mime: string) => Step
  readonly load: (step: Step, fileId: number, mime: string) => Step
}

export const playFilesUpdates = (steps: PlayFilesSteps) => ({
  ClickedUnknownFile: (
    $: Step,
    { chatId, messageId, fileId, mime }: Of<'ClickedUnknownFile'>,
  ): Step => {
    const accountId = $.model.selectedAccountId
    const key = fileKey(accountId, fileId)
    return $.model.fixturePreview ||
      accountId === '' ||
      $.model.playFiles.looking.includes(key)
      ? $
      : $.evolve({
          playFiles: state => ({ ...state, looking: [...state.looking, key] }),
          files: files =>
            files[key] === 'failed' ? without(files, key) : files,
        }).run(
          LookAtFile.make({ accountId, fileId, mime, key, chatId, messageId }),
        )
  },
  LookedAtFile: (
    $: Step,
    { chatId, messageId, fileId, mime, key, seen }: Of<'LookedAtFile'>,
  ): Step => {
    const next = $.evolve({
      playFiles: state => ({
        ...state,
        seen: { ...state.seen, [key]: seen },
        looking: state.looking.filter(known => known !== key),
      }),
    })
    if (seen.kind === '') {
      return steps.fetch(next, fileId, mime)
    }
    const line = steps.lineOf(next.model, chatId, messageId)
    // Not when the person has gone on to something else meanwhile.
    return line === undefined ||
      !Option.contains($.model.maybeOpenChatId, chatId) ||
      Option.isSome($.model.viewer)
      ? next
      : seen.kind === 'audio'
        ? steps.play(next, chatId, playedLine(next.model, line))
        : steps.view(next, chatId, messageId)
  },
  FailedToPlay: ($: Step, { fileId, mime }: Of<'FailedToPlay'>): Step => {
    const accountId = $.model.selectedAccountId
    const key = fileKey(accountId, fileId)
    return isStream($.model.files[key] ?? '')
      ? $.run(AskForPieces.make({ accountId, fileId, mime, key }))
      : make($, fileId, key)
  },
  ClickedOpenElsewhere: (
    $: Step,
    { fileId, mime, name }: Of<'ClickedOpenElsewhere'>,
  ): Step => {
    const accountId = $.model.selectedAccountId
    return $.run(
      OpenElsewhere.make({
        accountId,
        fileId,
        mime,
        key: fileKey(accountId, fileId),
        name,
      }),
    )
  },
  FoundUnplayable: ($: Step, { fileId, key }: Of<'FoundUnplayable'>): Step =>
    make($, fileId, key),
  ReportedMaking: ($: Step, { key, percent }: Of<'ReportedMaking'>): Step =>
    $.evolve({
      playFiles: state => ({
        ...state,
        making: Option.map(state.making, now =>
          now.key === key ? { ...now, percent } : now,
        ),
      }),
    }),
  MadePlayable: ($: Step, { fileId, key, url }: Of<'MadePlayable'>): Step => {
    // One nobody waits for any more says so by its end.
    if (!Option.exists($.model.playFiles.making, now => now.key === key)) {
      return $
    }
    const next = $.evolve({
      playFiles: state => ({ ...state, making: Option.none() }),
    })
    return url === ''
      ? giveUp(next, fileId, key)
      : next.evolve({ files: files => ({ ...files, [key]: url }) })
  },
  LostPieces: ($: Step, { fileId, mime, key }: Of<'LostPieces'>): Step =>
    isStream($.model.files[key] ?? '')
      ? steps.load(
          $.evolve({
            files: files => without(files, key),
          }),
          fileId,
          mime,
        )
      : $,
})
