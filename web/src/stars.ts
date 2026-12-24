/**
 * Starred messages (`starMessages`): Star in a message's menu, the mark
 * beside its time, and the menu's list of every starred message of an
 * account, where a tap goes to the message in its chat. A star is this
 * account's alone; the network keeps it for all its devices.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import * as Struct from 'effect/Struct'
import { Command, type Component } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { accountsWith, forAccount } from './accountManager'
import type { ChatLine } from './chatFace'
import type { Model } from './main'
import { Message } from './message'
import { accountIdOf } from './networks'
import { dialogBackdrop, previewText, primaryButton } from './overlays'
import { emojiText } from './richText'
import { accountCall, desktopFailure, foundMessages } from './telegram'
import { t } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

export const LoadStarred = Command.make(
  'LoadStarred',
  { args: { accountId: Schema.String } },
  ({ accountId }) =>
    Effect.tryPromise(() => accountCall(accountId, 'starred', {})).pipe(
      Effect.match({
        onSuccess: value =>
          Message.LoadedStarred({ accountId, found: foundMessages(value) }),
        onFailure: error =>
          Message.LoadedStarred({
            accountId,
            found: [],
            error: desktopFailure(error.cause),
          }),
      }),
    ),
)

export const SetStarred = Command.make(
  'SetStarred',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageId: Schema.String,
      starred: Schema.Boolean,
    },
  },
  ({ accountId, chatId, messageId, starred }) =>
    Effect.tryPromise(() =>
      accountCall(accountId, 'set_starred', { chatId, messageId, starred }),
    ).pipe(
      Effect.match({
        onSuccess: () => Message.CompletedQuietly(),
        onFailure: error =>
          Message.FailedStar({
            chatId,
            messageId,
            starred,
            error: desktopFailure(error.cause),
          }),
      }),
    ),
)

/** The line with a star or without one. */
export const withStar = (line: ChatLine, starred: boolean): ChatLine => {
  const others = Struct.omit(line.extras ?? {}, ['starred'])
  const extras = starred ? { ...others, starred } : others
  return Object.keys(extras).length === 0
    ? Struct.omit(line, ['extras'])
    : { ...line, extras }
}

const showStar = (
  $: Step,
  chatId: string,
  messageId: string,
  starred: boolean,
): Step =>
  $.evolve({
    faces: faces =>
      faces.map(face =>
        face.id === chatId
          ? {
              ...face,
              lines: face.lines.map(line =>
                line.id === messageId ? withStar(line, starred) : line,
              ),
            }
          : face,
      ),
  })

/** Opens the list of an account's starred messages. */
export const openStarred = ($: Step, accountId: string): Step => {
  const opened = $.evolve({
    stars: () =>
      Option.some({
        accountId,
        found: [],
        loading: !$.model.fixturePreview,
      }),
  })
  return $.model.fixturePreview
    ? opened
    : opened.run(LoadStarred.make({ accountId }))
}

export const starUpdates = (steps: {
  /** Opens the chat at the message. */
  readonly openAt: (step: Step, chatId: string, messageId: string) => Step
  readonly closeMenus: (step: Step) => Step
}) => ({
  ClickedStar: (
    $: Step,
    { chatId, messageId, starred }: Of<'ClickedStar'>,
  ): Step => {
    const shown = showStar(
      $.evolve({ messageMenu: Option.none() }),
      chatId,
      messageId,
      starred,
    )
    return $.model.fixturePreview
      ? shown
      : shown.run(
          SetStarred.make({
            accountId: accountIdOf($.model, chatId),
            chatId,
            messageId,
            starred,
          }),
        )
  },
  FailedStar: (
    $: Step,
    { chatId, messageId, starred, error }: Of<'FailedStar'>,
  ): Step => showStar($, chatId, messageId, !starred).evolve({ notice: error }),
  ClickedStarred: ($: Step): Step =>
    forAccount(
      steps.closeMenus($),
      { _tag: 'Starred' },
      accountsWith($.model, 'starMessages'),
      openStarred,
    ),
  LoadedStarred: (
    $: Step,
    { accountId, found, error }: Of<'LoadedStarred'>,
  ): Step =>
    $.evolve({
      stars: Option.map(state =>
        state.accountId === accountId
          ? {
              accountId,
              found,
              loading: false,
              ...(error === undefined ? {} : { error }),
            }
          : state,
      ),
    }),
  ClickedStarredRow: (
    $: Step,
    { chatId, messageId }: Of<'ClickedStarredRow'>,
  ): Step =>
    steps.openAt($.evolve({ stars: () => Option.none() }), chatId, messageId),
  ClosedStarred: ($: Step): Step => $.evolve({ stars: () => Option.none() }),
})

export const starsBack = (model: Model): Option.Option<Message> =>
  Option.map(model.stars, () => Message.ClosedStarred())

/** The list of an account's starred messages. */
export const starredDialog = (model: Model, h: Html.H<Message>) => {
  const state = Option.getOrUndefined(model.stars)
  if (state === undefined) {
    return null
  }
  const chats = model.accounts.flatMap(account => account.chats)
  const title = (chatId: string) =>
    chats.find(chat => chat.id === chatId)?.title ?? t('Chat')
  return h.div
    .key('starred')
    .class(dialogBackdrop)
    .children(
      h.div
        .class(
          'tg-starred animate-menu-in flex max-h-[calc(100dvh-2rem)] w-full max-w-[26rem] flex-col rounded-2xl bg-tg-panel p-4 text-tg-text shadow-[0_0.25rem_1.5rem_rgba(0,0,0,0.4)]',
        )
        .attrs({
          role: 'dialog',
          'aria-modal': 'true',
          'aria-label': t('Starred messages'),
          'aria-busy': state.loading ? 'true' : 'false',
        })
        .children(
          h.h2
            .class('m-0 mb-2 text-[18px] font-semibold')
            .children(t('Starred messages')),
          state.found.length > 0
            ? null
            : h.p
                .class('m-0 text-[15px] text-tg-muted')
                .children(
                  state.loading
                    ? t('Loading…')
                    : (state.error ?? t('No message has a star yet.')),
                ),
          h.ul
            .class('m-0 flex min-h-0 list-none flex-col overflow-y-auto p-0')
            .children(
              ...state.found.map(({ chatId, line }) =>
                h.li.key(`${chatId}/${line.id ?? ''}`).children(
                  h.button
                    .class(
                      'flex w-full cursor-pointer flex-col gap-0.5 rounded-lg border-0 bg-transparent px-2 py-2 text-left text-tg-text hover:bg-tg-hover',
                    )
                    .attrs({ type: 'button' })
                    .on(
                      'click',
                      Message.ClickedStarredRow({
                        chatId,
                        messageId: line.id ?? '',
                      }),
                    )
                    .children(
                      h.span
                        .class('block w-full truncate text-[15px]')
                        .children(...emojiText(previewText(line), h)),
                      h.span
                        .class(
                          'block w-full truncate text-[13px] text-tg-muted',
                        )
                        .children(
                          ...emojiText(
                            [
                              title(chatId),
                              line.mine ? t('You') : (line.sender?.name ?? ''),
                              line.time,
                            ]
                              .filter(
                                (text, at, all) =>
                                  text !== '' && text !== all[at - 1],
                              )
                              .join(' · '),
                            h,
                          ),
                        ),
                    ),
                ),
              ),
            ),
          h.div
            .class('mt-2 flex justify-end')
            .children(
              h.button
                .class(primaryButton)
                .attrs({ type: 'button' })
                .on('click', Message.ClosedStarred())
                .children(t('Close')),
            ),
        ),
    )
}
