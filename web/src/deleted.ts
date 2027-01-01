/**
 * A chat's deleted messages: what the page does when the open chat's menu
 * lists them (`deletedView.ts` draws the list). The client keeps them
 * (crates/telegram's `history.rs`): `deleted_messages` reads a chat's,
 * newest first, and `clear_deleted` forgets them and their kept files.
 *
 * This module does not load `main.ts` (main.ts reads `deletedUpdates` as
 * it loads), so it has its own jump and file loading.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'

import { type ChatLine, type Media, fileKey } from './chatFace'
import * as Commands from './commands'
import type { Model } from './main'
import { Message } from './message'
import { lineOf } from './messageInfo'
import { clearDeleted, deletedMessages, fileUrl, lineFrom } from './telegram'
import { noWho } from './whoSchema'
import { t } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

/** The chat's kept deleted messages, newest first. */
export const LoadDeleted = Command.make(
  'LoadDeleted',
  { args: { accountId: Schema.String, chatId: Schema.String } },
  ({ accountId, chatId }) =>
    Effect.tryPromise(() => deletedMessages(accountId, chatId)).pipe(
      Effect.match({
        onSuccess: messages =>
          Message.LoadedDeleted({
            chatId,
            lines: messages.map(message => ({
              ...lineFrom(message),
              deleted: true,
            })),
          }),
        onFailure: () => Message.FailedDeleted({ chatId }),
      }),
    ),
)

/** Forgets the chat's kept deleted messages and their files. */
export const ClearDeleted = Command.make(
  'ClearDeleted',
  { args: { accountId: Schema.String, chatId: Schema.String } },
  ({ accountId, chatId }) =>
    Effect.tryPromise(() => clearDeleted(accountId, chatId)).pipe(
      Effect.match({
        onSuccess: () => Message.ClearedDeleted({ chatId }),
        onFailure: () => Message.FailedClearDeleted({ chatId }),
      }),
    ),
)

/** A kept file's picture for the list (main.ts's LoadFile, without main). */
export const LoadKeptStill = Command.make(
  'LoadKeptStill',
  {
    args: {
      accountId: Schema.String,
      fileId: Schema.Number,
      mime: Schema.String,
      key: Schema.String,
    },
  },
  ({ accountId, fileId, mime, key }) =>
    Effect.tryPromise(() => fileUrl(accountId, fileId, mime)).pipe(
      Effect.match({
        onSuccess: url => Message.LoadedFile({ key, url }),
        onFailure: () => Message.FailedFile({ key }),
      }),
    ),
)

/** The kept file a row's picture is (a negative id), when it has one. */
const keptStill = (media: Media) =>
  (media.kind === 'photo' || media.kind === 'sticker') && media.fileId < 0
    ? { fileId: media.fileId, mime: media.mime }
    : media.thumbFileId !== undefined && media.thumbFileId < 0
      ? { fileId: media.thumbFileId, mime: 'image/jpeg' }
      : undefined

/** Loads the kept pictures the list shows, once each. */
const loadStills = ($: Step, lines: ReadonlyArray<ChatLine>): Step => {
  const { model } = $
  const accountId = model.selectedAccountId
  if (model.fixturePreview || accountId === '') {
    return $
  }
  const wanted = new Map<string, { fileId: number; mime: string }>()
  for (const line of lines) {
    const still = line.media === undefined ? undefined : keptStill(line.media)
    if (still !== undefined) {
      const key = fileKey(accountId, still.fileId)
      if (!(key in model.files)) {
        wanted.set(key, still)
      }
    }
  }
  if (wanted.size === 0) {
    return $
  }
  return $.evolve({
    files: files => ({
      ...files,
      ...Object.fromEntries([...wanted.keys()].map(key => [key, ''])),
    }),
  }).run(
    ...[...wanted].map(([key, still]) =>
      LoadKeptStill.make({
        accountId,
        fileId: still.fileId,
        mime: still.mime,
        key,
      }),
    ),
  )
}

/** Scrolls the open thread to a message, as main.ts's `jumpTo` does. */
const jumpTo = ($: Step, chatId: string, messageId: string): Step => {
  const { model } = $
  if (lineOf(model, chatId, messageId) !== undefined) {
    return $.evolve({
      jump: jump =>
        Option.some({
          chatId,
          messageId,
          nonce: Option.match(jump, {
            onNone: () => 1,
            onSome: current => current.nonce + 1,
          }),
        }),
    })
  }
  return model.fixturePreview || model.selectedAccountId === ''
    ? $
    : $.run(
        Commands.LoadAround.make({
          accountId: model.selectedAccountId,
          chatId,
          messageId,
        }),
      )
}

const listed = (model: Model, chatId: string) =>
  Option.exists(model.deletedList, list => list.chatId === chatId)

export const deletedUpdates = {
  ClickedDeletedMessages: (
    $: Step,
    { chatId }: Of<'ClickedDeletedMessages'>,
  ): Step => {
    const { model } = $
    const next = $.evolve({
      headerMenuOpen: false,
      autoDeleteOpen: false,
      deletedList: Option.some({
        chatId,
        status: 'Loading' as const,
        lines: [],
        confirming: false,
        clearing: false,
      }),
    })
    return model.fixturePreview || model.selectedAccountId === ''
      ? next
      : next.run(
          LoadDeleted.make({ accountId: model.selectedAccountId, chatId }),
        )
  },
  LoadedDeleted: ($: Step, { chatId, lines }: Of<'LoadedDeleted'>): Step =>
    listed($.model, chatId)
      ? loadStills(
          $.evolve({
            deletedList: list =>
              Option.map(list, current => ({
                ...current,
                status: 'Loaded' as const,
                lines,
              })),
          }),
          lines,
        )
      : $,
  FailedDeleted: ($: Step, { chatId }: Of<'FailedDeleted'>): Step =>
    listed($.model, chatId)
      ? $.evolve({
          deletedList: list =>
            Option.map(list, current => ({
              ...current,
              status: 'Failed' as const,
            })),
        })
      : $,
  ClosedDeleted: ($: Step): Step => $.evolve({ deletedList: Option.none() }),
  ClickedClearDeleted: ($: Step): Step =>
    $.evolve({
      deletedList: list =>
        Option.map(list, current => ({ ...current, confirming: true })),
    }),
  CancelledClearDeleted: ($: Step): Step =>
    $.evolve({
      deletedList: list =>
        Option.map(list, current => ({ ...current, confirming: false })),
    }),
  ConfirmedClearDeleted: ($: Step): Step => {
    const { model } = $
    const list = Option.getOrUndefined(model.deletedList)
    if (list === undefined || list.clearing) {
      return $
    }
    const next = $.evolve({
      deletedList: Option.some({ ...list, confirming: false, clearing: true }),
    })
    return model.fixturePreview || model.selectedAccountId === ''
      ? next
      : next.run(
          ClearDeleted.make({
            accountId: model.selectedAccountId,
            chatId: list.chatId,
          }),
        )
  },
  // The kept copies leave the thread too.
  ClearedDeleted: ($: Step, { chatId }: Of<'ClearedDeleted'>): Step =>
    $.evolve({
      deletedList: list =>
        Option.map(list, current =>
          current.chatId === chatId
            ? {
                ...current,
                lines: [],
                clearing: false,
                status: 'Loaded' as const,
              }
            : current,
        ),
      faces: faces =>
        faces.map(face =>
          face.id === chatId && face.lines.some(line => line.deleted === true)
            ? {
                ...face,
                lines: face.lines.filter(line => line.deleted !== true),
              }
            : face,
        ),
      notice: t('Deleted messages cleared'),
    }),
  FailedClearDeleted: ($: Step, { chatId }: Of<'FailedClearDeleted'>): Step =>
    $.evolve({
      deletedList: list =>
        Option.map(list, current =>
          current.chatId === chatId ? { ...current, clearing: false } : current,
        ),
      notice: t('Could not clear the deleted messages'),
    }),
  // A row goes to the message in the thread, highlighted.
  ClickedDeletedLine: (
    $: Step,
    { chatId, messageId }: Of<'ClickedDeletedLine'>,
  ): Step =>
    Option.contains($.model.maybeOpenChatId, chatId)
      ? jumpTo(
          $.evolve({
            deletedList: Option.none(),
            profile: Option.none(),
            who: noWho,
          }),
          chatId,
          messageId,
        )
      : $.evolve({ deletedList: Option.none() }),
}
