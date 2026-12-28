/**
 * Reactions in full: every one a message takes behind an arrow in its menu,
 * who gave which (a right click or a long press on a reaction, or
 * "Reactions" in the menu), and the one a double tap gives.
 *
 * The double tap's reaction is kept with the account where the network
 * keeps one (`quickReaction`), and on this device for the others.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { closedChat } from './carriage'
import { clockTime, dayLabel } from './chatFace'
import type { SwipeEvent } from './gestures'
import {
  type Model,
  isServerId,
  lineIn,
  loadPeople,
  reactWith,
  storeSettings,
} from './main'
import { loaded } from './mediaView'
import { Message } from './message'
import {
  accountIdOf,
  can,
  canInChat,
  networkOfChat,
  selectedNetwork,
} from './networks'
import { ReactorPage } from './reactionsSchema'
import { emojiText } from './richText'
import { settingsGroup } from './settingsParts'
import { SIDE_SCROLL } from './sideScroll'
import { accountCall, desktopFailure } from './telegram'
import { reactionEmoji } from './threadView'
import { WHO_ROW, whoButton } from './whoButton'
import { t } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

/** Offered while the network's list for the message loads. */
export const QUICK_REACTIONS = [
  '👍',
  '❤',
  '🔥',
  '🥰',
  '👏',
  '😁',
  '🤔',
  '😢',
] as const

/** The double tap's, until another is chosen. */
export const USUAL_QUICK = '❤'

const reason = (error: unknown) => desktopFailure(error)

// Commands

const pageOf = Schema.decodeUnknownEffect(ReactorPage)

export const LoadReactors = Command.make(
  'LoadReactors',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageId: Schema.String,
      emoji: Schema.String,
      from: Schema.optional(Schema.String),
    },
  },
  ({ accountId, chatId, messageId, emoji, from }) =>
    Effect.tryPromise({
      try: () =>
        accountCall(accountId, 'who_reacted', {
          chatId,
          messageId,
          ...(emoji === '' ? {} : { emoji }),
          ...(from === undefined ? {} : { from }),
        }),
      catch: reason,
    }).pipe(
      Effect.flatMap(value =>
        pageOf(value).pipe(Effect.mapError(() => t('Could not read the list'))),
      ),
      Effect.match({
        onSuccess: page =>
          Message.LoadedReactors({ chatId, messageId, emoji, page }),
        onFailure: error =>
          Message.FailedReactors({ chatId, messageId, emoji, error }),
      }),
    ),
)

const Place = Schema.Struct({
  chatId: Schema.String,
  messageId: Schema.String,
})

export const LoadQuickReaction = Command.make(
  'LoadQuickReaction',
  { args: { accountId: Schema.String, on: Schema.optional(Place) } },
  ({ accountId, on }) =>
    Effect.tryPromise(() => accountCall(accountId, 'quick_reaction')).pipe(
      Effect.map(value =>
        typeof value === 'string' && value !== '' ? value : USUAL_QUICK,
      ),
      Effect.orElseSucceed(() => USUAL_QUICK),
      Effect.map(emoji =>
        Message.LoadedQuickReaction({
          accountId,
          emoji,
          ...(on === undefined ? {} : { on }),
        }),
      ),
    ),
)

export const SetQuickReaction = Command.make(
  'SetQuickReaction',
  {
    args: {
      accountId: Schema.String,
      emoji: Schema.String,
      before: Schema.String,
    },
  },
  ({ accountId, emoji, before }) =>
    Effect.tryPromise({
      try: () => accountCall(accountId, 'set_quick_reaction', { emoji }),
      catch: reason,
    }).pipe(
      Effect.match({
        onSuccess: () => Message.CompletedQuietly(),
        onFailure: error =>
          Message.FailedQuickReaction({ accountId, before, error }),
      }),
    ),
)

// Rules

const keepsQuick = (model: Model): boolean =>
  model.selectedAccountId !== '' &&
  can(selectedNetwork(model), 'quickReaction', model.reportedFeatures)

/** The double tap's reaction for the selected account, if known already. */
export const quickReactionOf = (model: Model): string | undefined =>
  keepsQuick(model)
    ? model.quickReactions[model.selectedAccountId]
    : (model.settings.quickReaction ?? USUAL_QUICK)

/** Settings open where it shows: the account's own is asked for, once. */
export const askQuickReaction = ($: Step): Step =>
  $.model.fixturePreview ||
  $.model.settingsTab !== 'Chats' ||
  quickReactionOf($.model) !== undefined
    ? $
    : $.run(LoadQuickReaction.make({ accountId: $.model.selectedAccountId }))

const isShown = (
  model: Model,
  {
    chatId,
    messageId,
    emoji,
  }: {
    readonly chatId: string
    readonly messageId: string
    readonly emoji: string
  },
): boolean =>
  Option.exists(
    model.reactors,
    list =>
      list.chatId === chatId &&
      list.messageId === messageId &&
      list.emoji === emoji,
  )

// Updates

/** The handlers of the messages in `reactionsSchema.ts`. */
export const reactionUpdates = {
  ToggledEveryReaction: ($: Step): Step =>
    $.evolve({
      messageMenu: Option.map(menu => ({
        ...menu,
        everyReaction: menu.everyReaction !== true,
      })),
    }),
  OpenedReactors: (
    $: Step,
    { chatId, messageId, emoji }: Of<'OpenedReactors'>,
  ): Step => {
    const { model } = $
    if (!canInChat(model, chatId, 'whoReacted')) {
      return $
    }
    const next = $.evolve({
      messageMenu: Option.none(),
      reactors: Option.some({
        chatId,
        messageId,
        emoji,
        people: [],
        status: model.fixturePreview ? 'Loaded' : 'Loading',
        error: '',
      }),
    })
    return model.fixturePreview
      ? next
      : next.run(
          LoadReactors.make({
            accountId: model.selectedAccountId,
            chatId,
            messageId,
            emoji,
          }),
        )
  },
  LoadedReactors: ($: Step, message: Of<'LoadedReactors'>): Step =>
    isShown($.model, message)
      ? loadPeople(
          $.evolve({
            reactors: Option.map(({ next: _asked, ...list }) => ({
              ...list,
              people: [...list.people, ...message.page.people],
              ...(message.page.next === undefined
                ? {}
                : { next: message.page.next }),
              status: 'Loaded' as const,
            })),
          }),
          message.page.people,
        )
      : $,
  FailedReactors: ($: Step, message: Of<'FailedReactors'>): Step =>
    isShown($.model, message)
      ? $.evolve({
          reactors: Option.map(list => ({
            ...list,
            status: 'Failed' as const,
            error: message.error,
          })),
        })
      : $,
  ClickedMoreReactors: ($: Step): Step => {
    const list = Option.getOrUndefined($.model.reactors)
    return list?.next === undefined || list.status === 'Loading'
      ? $
      : $.evolve({
          reactors: Option.some({ ...list, status: 'Loading' }),
        }).run(
          LoadReactors.make({
            accountId: $.model.selectedAccountId,
            chatId: list.chatId,
            messageId: list.messageId,
            emoji: list.emoji,
            from: list.next,
          }),
        )
  },
  ClosedReactors: ($: Step): Step => $.evolve({ reactors: Option.none() }),
  DoubleTapped: ($: Step, { chatId, messageId }: Of<'DoubleTapped'>): Step => {
    const { model } = $
    const line = lineIn(model, chatId, messageId)
    if (
      line === undefined ||
      line.deleted === true ||
      Option.isSome(model.selection) ||
      closedChat(model, chatId) !== undefined ||
      !isServerId(messageId, networkOfChat(model, chatId))
    ) {
      return $
    }
    const emoji = quickReactionOf(model)
    return emoji === undefined
      ? $.run(
          LoadQuickReaction.make({
            accountId: model.selectedAccountId,
            on: { chatId, messageId },
          }),
        )
      : reactWith($, chatId, messageId, emoji)
  },
  LoadedQuickReaction: (
    $: Step,
    { accountId, emoji, on }: Of<'LoadedQuickReaction'>,
  ): Step => {
    // One chosen while the network was asked stays chosen.
    const chosen = $.model.quickReactions[accountId] ?? emoji
    const next = $.evolve({
      quickReactions: known => ({ ...known, [accountId]: chosen }),
    })
    return on === undefined || accountId !== $.model.selectedAccountId
      ? next
      : reactWith(next, on.chatId, on.messageId, chosen)
  },
  ChoseQuickReaction: ($: Step, { emoji }: Of<'ChoseQuickReaction'>): Step => {
    const { model } = $
    const accountId = model.selectedAccountId
    return keepsQuick(model)
      ? $.evolve({
          quickReactions: known => ({ ...known, [accountId]: emoji }),
        }).run(
          SetQuickReaction.make({
            accountId,
            emoji,
            before: quickReactionOf(model) ?? USUAL_QUICK,
          }),
        )
      : storeSettings($, { ...model.settings, quickReaction: emoji })
  },
  FailedQuickReaction: (
    $: Step,
    { accountId, before, error }: Of<'FailedQuickReaction'>,
  ): Step =>
    $.evolve({
      error,
      quickReactions: known => ({ ...known, [accountId]: before }),
    }),
}

/** What the open chat's gestures ask for (gestures.ts). */
export const swiped = (chatId: string, event: SwipeEvent): Message => {
  switch (event.kind) {
    case 'back':
      return Message.SwipedBack()
    case 'reply':
      return Message.SwipedReply({ messageId: event.messageId })
    case 'tap':
      return Message.DoubleTapped({ chatId, messageId: event.messageId })
    case 'who':
      return Message.OpenedReactors({
        chatId,
        messageId: event.messageId,
        emoji: event.emoji,
      })
  }
}

// Views

const tab = (
  label: ReadonlyArray<ReturnType<typeof emojiText>[number]>,
  name: string,
  active: boolean,
  message: Message,
  h: Html.H<Message>,
) =>
  h.button
    .key(name)
    .class(
      `flex shrink-0 cursor-pointer items-center gap-1 rounded-tg-pill border-0 px-3 py-1 text-[14px] font-medium ${
        active
          ? 'bg-tg-primary text-tg-primary-text'
          : 'bg-transparent text-tg-muted hover:bg-tg-hover'
      }`,
    )
    .attrs({
      type: 'button',
      role: 'tab',
      'aria-label': name,
      'aria-selected': active ? 'true' : 'false',
    })
    .on('click', message)
    .children(...label)

/** Who reacted to a message, with a tab for each reaction. */
export const reactorsDialog = (model: Model, h: Html.H<Message>) => {
  if (Option.isNone(model.reactors)) {
    return null
  }
  const { chatId, messageId, emoji, people, next, status, error } =
    model.reactors.value
  const reactions = lineIn(model, chatId, messageId)?.reactions ?? []
  const total = reactions.reduce((sum, { count }) => sum + count, 0)
  return h.div
    .class(
      'fixed inset-0 z-100 flex items-center justify-center bg-black/45 p-4',
    )
    .children(
      h.button
        .class('fixed inset-0 cursor-default border-0 bg-transparent')
        .attrs({ type: 'button', 'aria-label': t('Close'), tabindex: '-1' })
        .on('click', Message.ClosedReactors()),
      h.div
        .class(
          'tg-reactors animate-menu-in relative flex max-h-[70dvh] w-full max-w-[22rem] flex-col rounded-tg-panel bg-tg-panel py-3 text-tg-text shadow-tg-panel',
        )
        .attrs({
          role: 'dialog',
          'aria-modal': 'true',
          'aria-label': t('Reactions'),
        })
        .children(
          h.div
            .class(
              `flex shrink-0 gap-1 overflow-x-auto px-3 pb-2 ${SIDE_SCROLL}`,
            )
            .attrs({ role: 'tablist' })
            .children(
              tab(
                [t('All {total}', { total })],
                t('All reactions'),
                emoji === '',
                Message.OpenedReactors({ chatId, messageId, emoji: '' }),
                h,
              ),
              ...reactions.flatMap(reaction =>
                reaction.custom === undefined
                  ? [
                      tab(
                        [
                          ...emojiText(
                            reaction.emoji,
                            h,
                            'inline-block size-[18px] object-contain',
                          ),
                          String(reaction.count),
                        ],
                        t('{emoji} reactions', { emoji: reaction.emoji }),
                        emoji === reaction.emoji,
                        Message.OpenedReactors({
                          chatId,
                          messageId,
                          emoji: reaction.emoji,
                        }),
                        h,
                      ),
                    ]
                  : [],
              ),
            ),
          h.ul
            .class('m-0 min-h-0 flex-1 list-none overflow-y-auto p-0')
            .attrs({
              'aria-label': t('Who reacted'),
              'aria-busy': status === 'Loading' ? 'true' : 'false',
            })
            .children(
              ...people.map((person, index) => {
                const photo = loaded(model, person.photo)
                return h.li.key(`${index} ${person.id}`).children(
                  whoButton(
                    {
                      accountId: accountIdOf(model, chatId),
                      id: person.id,
                      name: person.name,
                      ...(person.photo === undefined
                        ? {}
                        : { photo: person.photo }),
                    },
                    `${WHO_ROW} px-4 py-1.5`,
                    h,
                    true,
                  ).children(
                    h.span
                      .class(
                        'flex size-9 shrink-0 items-center justify-center overflow-hidden rounded-tg-avatar bg-tg-primary text-[15px] font-medium text-tg-primary-text',
                      )
                      .children(
                        photo !== undefined
                          ? h.img
                              .class('block size-full object-cover')
                              .attrs({ src: photo, alt: '' })
                          : ([...person.name][0]?.toUpperCase() ?? '?'),
                      ),
                    h.span
                      .class('flex min-w-0 flex-1 flex-col')
                      .children(
                        h.span
                          .class('truncate text-[15px] font-medium')
                          .children(...emojiText(person.name, h)),
                        person.date > 0
                          ? h.span
                              .class('text-[13px] text-tg-muted')
                              .children(
                                `${dayLabel(person.date)}, ${clockTime(person.date)}`,
                              )
                          : null,
                      ),
                    h.span
                      .class('flex shrink-0 text-[18px] leading-none')
                      .children(...reactionEmoji(model, person, h)),
                  ),
                )
              }),
              status === 'Loaded' && people.length > 0
                ? null
                : h.li
                    .key('status')
                    .class('px-4 py-3 text-[14px] text-tg-muted')
                    .attrs({ role: status === 'Failed' ? 'alert' : 'status' })
                    .children(
                      status === 'Loading'
                        ? t('Loading…')
                        : status === 'Failed'
                          ? error
                          : t('Nobody'),
                    ),
            ),
          next !== undefined && status !== 'Loading'
            ? h.button
                .class(
                  'mx-3 mt-1 cursor-pointer rounded-tg-button border-0 bg-transparent px-3 py-2 text-[14px] font-semibold text-tg-primary hover:bg-tg-hover',
                )
                .attr('type', 'button')
                .on('click', Message.ClickedMoreReactors())
                .children(t('Show more'))
            : null,
        ),
    )
}

/** Settings' part for it: the selected account's, or this device's. */
export const quickReactionSetting = (model: Model, h: Html.H<Message>) => {
  const chosen = quickReactionOf(model)
  const choices = [
    ...new Set([...(chosen === undefined ? [] : [chosen]), ...QUICK_REACTIONS]),
  ]
  return settingsGroup(
    {
      title: t('Double tap reaction'),
      hint: keepsQuick(model)
        ? t('A double tap on a message adds it. Kept with {account}.', {
            account:
              model.accounts.find(({ id }) => id === model.selectedAccountId)
                ?.title ?? '',
          })
        : t('A double tap on a message adds it. Kept on this device.'),
    },
    h.div
      .class('flex flex-wrap gap-1 px-3 py-2')
      .attrs({ role: 'radiogroup', 'aria-label': t('Double tap reaction') })
      .children(
        ...choices.map(emoji =>
          h.button
            .key(emoji)
            .class(
              `flex size-11 cursor-pointer items-center justify-center rounded-tg-round border-0 text-[1.3rem] hover:bg-tg-hover ${emoji === chosen ? 'bg-tg-hover outline-2 outline-tg-primary' : 'bg-transparent'}`,
            )
            .attrs({
              type: 'button',
              role: 'radio',
              'aria-label': emoji,
              'aria-checked': emoji === chosen ? 'true' : 'false',
            })
            .on('click', Message.ChoseQuickReaction({ emoji }))
            .children(...emojiText(emoji, h, 'size-[1.5rem] object-contain')),
        ),
      ),
    h,
  )
}
