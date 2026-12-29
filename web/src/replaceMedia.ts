/**
 * Another photo or file in a sent message (`replaceMedia`), its words kept.
 * The message menu offers it where the network says this message can.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'

import { ChatLine, type StoredFace } from './chatFace'
import type { Model } from './main'
import { Message } from './message'
import { accountIdOf } from './networks'
import { notSent } from './pictureFailure'
import { desktopFailure, kindForFile, lineFrom, replaceMedia } from './telegram'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

export const ReplaceMedia = Command.make(
  'ReplaceMedia',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      before: ChatLine,
      file: Schema.instanceOf(File),
    },
  },
  ({ accountId, chatId, before, file }) =>
    Effect.tryPromise(() => replaceMedia(accountId, chatId, before, file)).pipe(
      Effect.match({
        onSuccess: message =>
          Message.ReplacedMedia({ chatId, line: lineFrom(message) }),
        onFailure: error => {
          if (kindForFile(file) === 'photo') {
            notSent(accountId, error)
          }
          return Message.FailedReplaceMedia({
            chatId,
            messageId: before.id ?? '',
            error: desktopFailure(error.cause),
          })
        },
      }),
    ),
)

/** One line of a chat, changed. */
const withLine = (
  faces: ReadonlyArray<StoredFace>,
  chatId: string,
  messageId: string,
  change: (line: ChatLine) => ChatLine,
): Array<StoredFace> =>
  faces.map(face =>
    face.id === chatId
      ? {
          ...face,
          lines: face.lines.map(line =>
            line.id === messageId ? change(line) : line,
          ),
        }
      : face,
  )

export type ReplaceSteps = {
  readonly loadAssets: (
    step: Step,
    accountId: string,
    lines: ReadonlyArray<ChatLine>,
  ) => Step
}

const settle = ($: Step, chatId: string, messageId: string): Step =>
  $.evolve({
    replacing: known => known.filter(key => key !== `${chatId}/${messageId}`),
  })

export const replaceUpdates = (steps: ReplaceSteps) => ({
  ChoseReplacement: (
    $: Step,
    { chatId, messageId, files }: Of<'ChoseReplacement'>,
  ): Step => {
    const file = files[0]
    const closed = $.evolve({ messageMenu: Option.none() })
    const before = $.model.faces
      .find(face => face.id === chatId)
      ?.lines.find(line => line.id === messageId)
    return file === undefined || before === undefined || $.model.fixturePreview
      ? closed
      : closed
          .evolve({
            replacing: known => [...known, `${chatId}/${messageId}`],
          })
          .run(
            ReplaceMedia.make({
              accountId: accountIdOf($.model, chatId),
              chatId,
              before,
              file,
            }),
          )
  },
  ReplacedMedia: ($: Step, { chatId, line }: Of<'ReplacedMedia'>): Step =>
    steps.loadAssets(
      settle($, chatId, line.id ?? '').evolve({
        faces: faces =>
          withLine(faces, chatId, line.id ?? '', known => ({
            ...known,
            ...line,
          })),
      }),
      accountIdOf($.model, chatId),
      [line],
    ),
  FailedReplaceMedia: (
    $: Step,
    { chatId, messageId, error }: Of<'FailedReplaceMedia'>,
  ): Step => settle($, chatId, messageId).evolve({ notice: error }),
})
