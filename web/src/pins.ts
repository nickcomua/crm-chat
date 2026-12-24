/**
 * All of a chat's pinned messages (`manyPins`): the bar under the header
 * steps through them, one further back with each tap, and has the list of
 * them, with Unpin all. Pinning asks first whether members get a
 * notification (`pinNotice`), as Telegram's apps ask.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component, type View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import type { ChatLine } from './chatFace'
import * as Commands from './commands'
import type { Chat } from './generated/core'
import { pinIcon } from './icons'
import type { Model } from './main'
import { Message } from './message'
import { accountIdOf, canInChat } from './networks'
import { dialogBackdrop, previewText, primaryButton } from './overlays'
import { type PinsState, initialPins } from './pinsSchema'
import { emojiText } from './richText'
import { accountCall, desktopFailure, lineFrom, messagesFrom } from './telegram'
import { t } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

const Page = Schema.Struct({
  messages: Schema.Unknown,
  next: Schema.optional(Schema.String),
})

export const LoadPins = Command.make(
  'LoadPins',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      from: Schema.optional(Schema.String),
    },
  },
  ({ accountId, chatId, from }) => {
    const asked = { chatId, ...(from === undefined ? {} : { from }) }
    return Effect.tryPromise(() =>
      accountCall(accountId, 'pinned_messages', asked),
    ).pipe(
      Effect.flatMap(Schema.decodeUnknownEffect(Page)),
      Effect.match({
        onSuccess: ({ messages, next }) =>
          Message.LoadedPins({
            ...asked,
            lines: messagesFrom(messages).map(lineFrom),
            ...(next === undefined ? {} : { next }),
          }),
        onFailure: error =>
          Message.LoadedPins({
            ...asked,
            lines: [],
            error: desktopFailure('cause' in error ? error.cause : error),
          }),
      }),
    )
  },
)

export const UnpinAll = Command.make(
  'UnpinAll',
  { args: { accountId: Schema.String, chatId: Schema.String } },
  ({ accountId, chatId }) =>
    Effect.tryPromise(() =>
      accountCall(accountId, 'unpin_all', { chatId }),
    ).pipe(
      Effect.match({
        onSuccess: () => Message.UnpinnedAll({ chatId }),
        onFailure: error =>
          Message.UnpinnedAll({ chatId, error: desktopFailure(error.cause) }),
      }),
    ),
)

export const PinWithNotice = Command.make(
  'PinWithNotice',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageId: Schema.String,
    },
  },
  ({ accountId, chatId, messageId }) =>
    Effect.tryPromise(() =>
      accountCall(accountId, 'pin_with_notice', { chatId, messageId }),
    ).pipe(
      Effect.match({
        onSuccess: () => Message.ChangedPin({ chatId }),
        onFailure: error =>
          Message.FailedPinMessage({
            chatId,
            messageId,
            pinned: true,
            error: desktopFailure(error.cause),
          }),
      }),
    ),
)

export type PinSteps = {
  readonly jumpTo: (step: Step, chatId: string, messageId: string) => Step
  /** Shows the message as pinned or not, here. */
  readonly showPinned: (
    step: Step,
    chatId: string,
    messageId: string,
    pinned: boolean,
  ) => Step
}

const evolvePins = ($: Step, change: (state: PinsState) => PinsState): Step =>
  $.evolve({ pins: change })

/** Asks for a chat's pins: when it opens with one, and when one changes. */
export const loadPins = ($: Step, chatId: string): Step =>
  $.model.fixturePreview || !canInChat($.model, chatId, 'manyPins')
    ? $
    : $.run(LoadPins.make({ accountId: accountIdOf($.model, chatId), chatId }))

/** The pins of a chat as they are known. */
const pinsOf = (model: Model, chatId: string): PinsState | undefined =>
  model.pins.chatId === chatId && model.pins.lines.length > 1
    ? model.pins
    : undefined

/** The pinned message the bar shows, and its number among them. */
export const barPin = (
  model: Model,
  chatId: string,
): { readonly line: ChatLine; readonly label: string } | undefined => {
  const pins = pinsOf(model, chatId)
  const line = pins?.lines[pins.at]
  if (pins !== undefined && line !== undefined) {
    return {
      line,
      label:
        pins.at === 0
          ? t('Pinned message')
          : // Counted from the oldest, once all of them are known.
            pins.next === undefined
            ? t('Pinned message #{number}', {
                number: pins.lines.length - pins.at,
              })
            : t('Earlier pinned message'),
    }
  }
  const one = model.pinnedBar[chatId]
  return one === undefined
    ? undefined
    : { line: one, label: t('Pinned message') }
}

export const pinUpdates = (steps: PinSteps) => ({
  LoadedPins: (
    $: Step,
    { chatId, from, lines, next, error }: Of<'LoadedPins'>,
  ): Step => {
    if (error !== undefined) {
      return evolvePins($, state => ({ ...state, loading: false })).evolve(
        $.model.pins.open ? { notice: error } : {},
      )
    }
    if (!Option.contains($.model.maybeOpenChatId, chatId)) {
      return $
    }
    const [newest] = lines
    // The newest one unpinned here leaves the bar to the one before it.
    const bar =
      from === undefined && newest !== undefined
        ? $.evolve({ pinnedBar: known => ({ ...known, [chatId]: newest }) })
        : $
    return evolvePins(bar, state => {
      const mine = state.chatId === chatId ? state : initialPins
      const all = from === undefined ? lines : [...mine.lines, ...lines]
      return {
        chatId,
        lines: all,
        ...(next === undefined ? {} : { next }),
        // The same one stays in the bar when another was pinned.
        at:
          from === undefined
            ? Math.max(
                0,
                all.findIndex(
                  line => mine.at > 0 && line.id === mine.lines[mine.at]?.id,
                ),
              )
            : mine.at,
        open: mine.open && all.length > 0,
        loading: false,
        unpinning: mine.unpinning,
        asking: mine.asking,
      }
    })
  },
  ClickedPinnedBar: (
    $: Step,
    { chatId, messageId }: Of<'ClickedPinnedBar'>,
  ): Step => {
    const pins = pinsOf($.model, chatId)
    const gone = steps.jumpTo($, chatId, messageId)
    if (pins === undefined) {
      return gone
    }
    const at = pins.at + 1
    const last = at >= pins.lines.length
    const stepped = evolvePins(gone, state => ({
      ...state,
      at: last ? (state.next === undefined ? 0 : state.at) : at,
    }))
    // Near the end of what is here, the next page.
    return pins.next !== undefined && at + 1 >= pins.lines.length
      ? more(stepped)
      : stepped
  },
  ClickedPinnedList: ($: Step, { chatId }: Of<'ClickedPinnedList'>): Step =>
    pinsOf($.model, chatId) === undefined
      ? $
      : evolvePins($, state => ({ ...state, open: true })),
  ClickedMorePins: ($: Step): Step => more($),
  ClickedPinnedRow: (
    $: Step,
    { chatId, messageId }: Of<'ClickedPinnedRow'>,
  ): Step =>
    steps.jumpTo(
      evolvePins($, state => ({ ...state, open: false })),
      chatId,
      messageId,
    ),
  ClosedPinnedList: ($: Step): Step =>
    evolvePins($, state => ({ ...state, open: false })),
  ClickedUnpinAll: ($: Step): Step =>
    evolvePins($, state => ({ ...state, unpinning: true })),
  ClosedUnpinAll: ($: Step): Step =>
    evolvePins($, state => ({ ...state, unpinning: false })),
  ConfirmedUnpinAll: ($: Step): Step => {
    const { chatId } = $.model.pins
    const closed = evolvePins($, state => ({ ...state, unpinning: false }))
    return $.model.fixturePreview
      ? closed
      : closed.run(
          UnpinAll.make({ accountId: accountIdOf($.model, chatId), chatId }),
        )
  },
  // Pinned or unpinned from here: a network need not say so to the device
  // that did it, and the bar steps through all of them.
  ChangedPin: ($: Step, { chatId }: Of<'ChangedPin'>): Step =>
    Option.contains($.model.maybeOpenChatId, chatId) ? loadPins($, chatId) : $,
  UnpinnedAll: ($: Step, { chatId, error }: Of<'UnpinnedAll'>): Step => {
    if (error !== undefined) {
      return $.evolve({ notice: error })
    }
    const ids = $.model.faces
      .find(face => face.id === chatId)
      ?.lines.flatMap(line =>
        line.pinned === true && line.id !== undefined ? [line.id] : [],
      )
    return (ids ?? []).reduce(
      (step, id) => steps.showPinned(step, chatId, id, false),
      $.model.pins.chatId === chatId
        ? $.evolve({ pins: () => initialPins }).evolve({
            pinnedBar: bar =>
              Object.fromEntries(
                Object.entries(bar).filter(([id]) => id !== chatId),
              ),
          })
        : $,
    )
  },
  AskedPin: ($: Step, { chatId, messageId }: Of<'AskedPin'>): Step =>
    evolvePins($.evolve({ messageMenu: Option.none() }), state => ({
      ...state,
      asking: Option.some({ chatId, messageId, notice: false }),
    })),
  ToggledPinNotice: ($: Step): Step =>
    evolvePins($, state => ({
      ...state,
      asking: Option.map(state.asking, asking => ({
        ...asking,
        notice: !asking.notice,
      })),
    })),
  ClosedPin: ($: Step): Step =>
    evolvePins($, state => ({ ...state, asking: Option.none() })),
  ConfirmedPin: ($: Step): Step =>
    Option.match($.model.pins.asking, {
      onNone: () => $,
      onSome: ({ chatId, messageId, notice }) => {
        const shown = steps.showPinned(
          evolvePins($, state => ({ ...state, asking: Option.none() })),
          chatId,
          messageId,
          true,
        )
        const at = {
          accountId: accountIdOf($.model, chatId),
          chatId,
          messageId,
        }
        return $.model.fixturePreview
          ? shown
          : shown.run(
              notice
                ? PinWithNotice.make(at)
                : Commands.SetMessagePinned.make({ ...at, pinned: true }),
            )
      },
    }),
})

const more = ($: Step): Step => {
  const { chatId, next, loading } = $.model.pins
  return next === undefined || loading || $.model.fixturePreview
    ? $
    : evolvePins($, state => ({ ...state, loading: true })).run(
        LoadPins.make({
          accountId: accountIdOf($.model, chatId),
          chatId,
          from: next,
        }),
      )
}

export const pinsBack = (model: Model): Option.Option<Message> =>
  Option.isSome(model.pins.asking)
    ? Option.some(Message.ClosedPin())
    : model.pins.unpinning
      ? Option.some(Message.ClosedUnpinAll())
      : model.pins.open
        ? Option.some(Message.ClosedPinnedList())
        : Option.none()

// The views.

const dialog =
  'tg-pins animate-menu-in flex max-h-[calc(100dvh-2rem)] w-full max-w-[26rem] flex-col rounded-2xl bg-tg-panel p-4 text-tg-text shadow-[0_0.25rem_1.5rem_rgba(0,0,0,0.4)]'

const press = (label: string, message: Message, h: Html.H<Message>) =>
  h.button
    .key(label)
    .class(primaryButton)
    .attrs({ type: 'button' })
    .on('click', message)
    .children(label)

const ask = (
  title: string,
  body: View.Input<Message>,
  yes: ReturnType<typeof press>,
  no: ReturnType<typeof press>,
  h: Html.H<Message>,
) =>
  h.div
    .key(title)
    .class(dialogBackdrop)
    .children(
      h.div
        .class(dialog)
        .attrs({ role: 'dialog', 'aria-modal': 'true', 'aria-label': title })
        .children(
          h.h2.class('m-0 mb-2 text-[18px] font-semibold').children(title),
          body,
          h.div.class('mt-3 flex justify-end gap-1').children(no, yes),
        ),
    )

/** The pinned message under the chat's header: a tap goes there. */
export const pinnedBar = (model: Model, chat: Chat, h: Html.H<Message>) => {
  const shown = barPin(model, chat.id)
  if (shown?.line.id === undefined) {
    return null
  }
  const { line, label } = shown
  return h.div
    .class(
      'tg-pinned-bar relative z-20 mx-auto mt-1 flex w-[calc(100%-1rem)] max-w-(--tg-column) items-center gap-1 rounded-xl bg-tg-panel pr-1 text-tg-text shadow-tg-edge md:w-[calc(100%-2rem)]',
    )
    .attr('data-no-swipe', '')
    .children(
      h.button
        .class(
          'flex min-w-0 flex-1 cursor-pointer items-center gap-2 rounded-xl border-0 bg-transparent px-3 py-1.5 text-left text-tg-text',
        )
        .attrs({
          type: 'button',
          'aria-label': `${label}: ${previewText(line)}`,
        })
        .on(
          'click',
          Message.ClickedPinnedBar({
            chatId: chat.id,
            messageId: line.id ?? '',
          }),
        )
        .children(
          h.span.class('h-8 w-[2px] shrink-0 rounded bg-tg-primary'),
          h.span
            .class('min-w-0 flex-1')
            .children(
              h.span
                .class('block text-[13px] font-semibold text-tg-primary')
                .children(label),
              h.span
                .class('block truncate text-[14px]')
                .children(...emojiText(previewText(line), h)),
            ),
          pinsOf(model, chat.id) === undefined
            ? h.span.class('flex shrink-0 text-tg-muted').children(pinIcon(h))
            : null,
        ),
      pinsOf(model, chat.id) === undefined
        ? null
        : h.button
            .class(
              'flex size-9 shrink-0 cursor-pointer items-center justify-center rounded-full border-0 bg-transparent text-tg-muted hover:bg-tg-hover',
            )
            .attrs({ type: 'button', 'aria-label': t('All pinned messages') })
            .on('click', Message.ClickedPinnedList({ chatId: chat.id }))
            .children(pinIcon(h)),
    )
}

/** The list, "Unpin all?", and "Pin this message?". */
export const pinDialogs = (model: Model, h: Html.H<Message>) => {
  const { pins } = model
  const { chatId } = pins
  if (Option.isSome(pins.asking)) {
    const { notice } = pins.asking.value
    return ask(
      t('Pin this message?'),
      h.label
        .key('notice')
        .class('flex items-center gap-3 py-1 text-[15px]')
        .children(
          h.input
            .class('size-[1.1rem]')
            .attrs({ type: 'checkbox' })
            .prop('checked', notice)
            .on('change', Message.ToggledPinNotice()),
          t('Notify everyone here'),
        ),
      press(t('Pin'), Message.ConfirmedPin(), h),
      press(t('Cancel'), Message.ClosedPin(), h),
      h,
    )
  }
  if (pins.unpinning) {
    return ask(
      t('Unpin all messages?'),
      h.p
        .key('body')
        .class('m-0 text-[15px]')
        .children(t('They stay in the chat, for everyone.')),
      press(t('Unpin all'), Message.ConfirmedUnpinAll(), h),
      press(t('Cancel'), Message.ClosedUnpinAll(), h),
      h,
    )
  }
  if (!pins.open) {
    return null
  }
  return h.div
    .key('list')
    .class(dialogBackdrop)
    .children(
      h.div
        .class(dialog)
        .attrs({
          role: 'dialog',
          'aria-modal': 'true',
          'aria-label': t('Pinned messages'),
          'aria-busy': pins.loading ? 'true' : 'false',
        })
        .children(
          h.h2
            .class('m-0 mb-2 text-[18px] font-semibold')
            .children(t('Pinned messages')),
          h.ul
            .class('m-0 flex min-h-0 list-none flex-col overflow-y-auto p-0')
            .children(
              ...pins.lines.map(line =>
                h.li.key(line.id ?? '').children(
                  h.button
                    .class(
                      'flex w-full cursor-pointer flex-col gap-0.5 rounded-lg border-0 bg-transparent px-2 py-2 text-left text-tg-text hover:bg-tg-hover',
                    )
                    .attrs({ type: 'button' })
                    .on(
                      'click',
                      Message.ClickedPinnedRow({
                        chatId,
                        messageId: line.id ?? '',
                      }),
                    )
                    .children(
                      h.span
                        .class('block w-full truncate text-[15px]')
                        .children(...emojiText(previewText(line), h)),
                      h.span
                        .class('text-[13px] text-tg-muted')
                        .children(
                          ...emojiText(
                            `${line.mine ? t('You') : (line.sender?.name ?? '')} ${line.time}`.trim(),
                            h,
                          ),
                        ),
                    ),
                ),
              ),
            ),
          h.div
            .class('mt-2 flex justify-end gap-1')
            .children(
              pins.next === undefined
                ? null
                : press(t('Show more'), Message.ClickedMorePins(), h),
              press(t('Unpin all'), Message.ClickedUnpinAll(), h),
              press(t('Close'), Message.ClosedPinnedList(), h),
            ),
        ),
    )
}
