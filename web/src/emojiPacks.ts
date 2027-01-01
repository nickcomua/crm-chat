/**
 * Custom emoji in the composer's panel, a tab for each pack: a network that
 * has them (`emojiPacks`) says what may be written in the open chat. A
 * pack's pictures are loaded once its tab is opened.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'

import { EmojiPack, NO_PACKS, packTab } from './emojiPacksSchema'
import type { Model } from './main'
import { Message } from './message'
import { accountIdOf, canInChat } from './networks'
import { accountCall } from './telegram'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

/** What these updates need of the app; this module does not load main.ts. */
export type Steps = {
  readonly loadFiles: (
    $: Step,
    accountId: string,
    files: ReadonlyArray<{ readonly fileId: number; readonly mime: string }>,
  ) => Step
}

const decodePacks = Schema.decodeUnknownOption(Schema.Array(EmojiPack))

export const LoadEmojiPacks = Command.make(
  'LoadEmojiPacks',
  { args: { accountId: Schema.String, chatId: Schema.String } },
  ({ accountId, chatId }) =>
    Effect.tryPromise(() =>
      accountCall(accountId, 'emoji_packs', { chatId }),
    ).pipe(
      Effect.match({
        onSuccess: packs =>
          Message.LoadedEmojiPacks({
            chatId,
            packs: Option.getOrElse(decodePacks(packs), () => []),
          }),
        // The ordinary emoji are still there; asked again next time.
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)

/** The emoji panel opened: which packs the open chat takes. */
export const askEmojiPacks = ($: Step): Step => {
  const { model } = $
  const chatId = Option.getOrUndefined(model.maybeOpenChatId)
  if (
    chatId === undefined ||
    model.composerTool !== 'Emoji' ||
    model.emojiPacks.chatId === chatId
  ) {
    return $
  }
  const next = $.evolve({ emojiPacks: NO_PACKS })
  return model.fixturePreview || !canInChat(model, chatId, 'emojiPacks')
    ? next
    : next.run(
        LoadEmojiPacks.make({ accountId: accountIdOf(model, chatId), chatId }),
      )
}

/** The pictures of the pack whose tab is open. */
export const showEmojiPack = ($: Step, { loadFiles }: Steps): Step => {
  const { emojiPacks, emojiTab } = $.model
  const pack = emojiPacks.packs.find(one => packTab(one.id) === emojiTab)
  return pack === undefined
    ? $
    : loadFiles(
        $,
        accountIdOf($.model, emojiPacks.chatId),
        pack.emoji.map(({ emoji }) => ({
          fileId: emoji.fileId,
          mime: emoji.mime,
        })),
      )
}

export const emojiPackUpdates = (steps: Steps) => ({
  LoadedEmojiPacks: (
    $: Step,
    { chatId, packs }: Of<'LoadedEmojiPacks'>,
  ): Step =>
    Option.contains($.model.maybeOpenChatId, chatId)
      ? showEmojiPack($.evolve({ emojiPacks: { chatId, packs } }), steps)
      : $,
  ClickedPackEmoji: ($: Step, { insert }: Of<'ClickedPackEmoji'>): Step =>
    $.evolve({
      // Two in a row, or one after a word, are read apart.
      draft: draft => `${draft}${/\S$/u.test(draft) ? ' ' : ''}${insert} `,
    }),
})
