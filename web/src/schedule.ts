/**
 * Sending without sound and scheduled messages, as Telegram's apps offer
 * them. A right click or a long press on Send opens its menu: "Send
 * without sound", "Schedule message" (a date and time picker) and, in a
 * private chat whose user's last seen is shared, "Send when online". A
 * chat with scheduled messages has a Scheduled messages button in its
 * header: the list, in the order they go out, each with Send now,
 * Reschedule and Delete. Scheduled messages never show in the thread; a
 * sent one arrives there as a new message.
 *
 * State and messages are in `scheduled.ts`, dates in `sendOptions.ts`, the
 * client's side in crates/telegram's `schedule.rs`.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import {
  type ChatLine,
  type LiveEvent,
  type StoredFace,
  shownText,
} from './chatFace'
import { dateField, dateTimeRow, timeField } from './dateTimeRow'
import { effectsFor, wantEffects } from './effects'
import { sendsLater } from './later'
import { type Model, mediaLabel, sendDraft } from './main'
import { Message } from './message'
import { canInChat } from './networks'
import { emojiText, richText } from './richText'
import type { ScheduleState } from './scheduled'
import {
  Schedule,
  type SendOptions,
  atLabel,
  dateValue,
  defaultSchedule,
  scheduleLabel,
  scheduleProblem,
  scheduledUnix,
  sendAtLabel,
  timeValue,
} from './sendOptions'
import { SIDE_SCROLL } from './sideScroll'
import {
  deleteMessages,
  desktopFailure,
  lineFrom,
  reschedule,
  scheduledMessages,
} from './telegram'
import { withLinks } from './textLinks'
import { english, t, told } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>
type List = Option.Option.Value<ScheduleState['list']>

// Commands

export const LoadScheduled = Command.make(
  'LoadScheduled',
  { args: { accountId: Schema.String, chatId: Schema.String } },
  ({ accountId, chatId }) =>
    Effect.tryPromise(() => scheduledMessages(accountId, chatId)).pipe(
      Effect.match({
        onSuccess: messages =>
          Message.LoadedScheduled({ chatId, lines: messages.map(lineFrom) }),
        onFailure: () => Message.FailedScheduled({ chatId }),
      }),
    ),
)

/** Moves a scheduled message to another time; none sends it now. */
export const Reschedule = Command.make(
  'Reschedule',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageId: Schema.String,
      schedule: Schema.optional(Schedule),
    },
  },
  ({ accountId, chatId, messageId, schedule }) =>
    Effect.tryPromise(() =>
      reschedule(accountId, chatId, messageId, schedule),
    ).pipe(
      Effect.match({
        onSuccess: () => Message.CompletedQuietly(),
        onFailure: error =>
          Message.FailedScheduledChange({
            chatId,
            error: desktopFailure(error.cause),
          }),
      }),
    ),
)

export const DeleteScheduled = Command.make(
  'DeleteScheduled',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageId: Schema.String,
    },
  },
  ({ accountId, chatId, messageId }) =>
    Effect.tryPromise(() =>
      deleteMessages(accountId, chatId, [messageId], true),
    ).pipe(
      Effect.match({
        onSuccess: () => Message.CompletedQuietly(),
        onFailure: error =>
          Message.FailedScheduledChange({
            chatId,
            error: desktopFailure(error.cause),
          }),
      }),
    ),
)

// Rules

/** The order scheduled messages go out: by time, then "when online". */
export const sendOrder = (lines: ReadonlyArray<ChatLine>): Array<ChatLine> =>
  [...lines].sort((a, b) => {
    const at = (line: ChatLine) =>
      line.scheduled?._tag === 'At'
        ? line.scheduled.date
        : Number.MAX_SAFE_INTEGER
    return at(a) - at(b) || Number(a.id ?? 0) - Number(b.id ?? 0)
  })

/** A scheduled line added to (or replacing `oldId` in) a list. */
const upsert = (
  lines: ReadonlyArray<ChatLine>,
  line: ChatLine,
  oldId?: string,
): Array<ChatLine> =>
  sendOrder([
    ...lines.filter(known => known.id !== line.id && known.id !== oldId),
    line,
  ])

/** Whether Telegram can send a message here once the user is online. */
export const offersWhenOnline = (model: Model, chatId: string): boolean => {
  const chat = model.accounts
    .find(account => account.id === model.selectedAccountId)
    ?.chats.find(known => known.id === chatId)
  const presence = model.presence[chatId]
  return (
    chat?.kind === 'Dialog' &&
    presence !== undefined &&
    (presence._tag === 'Online' || presence._tag === 'Offline')
  )
}

/** What a scheduled message is, in one line. */
export const scheduledText = (line: ChatLine): string =>
  line.poll !== undefined
    ? `📊 ${line.poll.question}`
    : line.media === undefined
      ? shownText(line)
      : line.text === ''
        ? told(mediaLabel(line))
        : `${told(mediaLabel(line))}, ${line.text}`

const withFlag =
  (chatId: string, scheduled: boolean) =>
  (faces: ReadonlyArray<StoredFace>): Array<StoredFace> =>
    faces.map(face => (face.id === chatId ? { ...face, scheduled } : face))

const evolveList = (
  $: Step,
  chatId: string,
  change: (list: List) => List,
): Step =>
  $.evolve({
    schedule: schedule => ({
      ...schedule,
      list: Option.map(schedule.list, list =>
        list.chatId === chatId ? change(list) : list,
      ),
    }),
  })

const loadList = ($: Step, chatId: string): Step =>
  $.model.fixturePreview || $.model.selectedAccountId === ''
    ? $
    : $.run(
        LoadScheduled.make({ accountId: $.model.selectedAccountId, chatId }),
      )

/** The composer's text sent with options; the menu and picker close. */
const sendWith = ($: Step, options: SendOptions): Step =>
  sendDraft(
    $.evolve({
      schedule: schedule => ({
        ...schedule,
        menu: Option.none(),
        picker: Option.none(),
      }),
    }),
    options,
  )

/**
 * A message scheduled from here: the chat has scheduled messages, its
 * list (when open) takes it, and a notice says when it goes.
 */
export const sentScheduled = ($: Step, chatId: string, line: ChatLine): Step =>
  evolveList(
    $.evolve({
      faces: withFlag(chatId, true),
      notice:
        line.scheduled?._tag === 'At'
          ? t('Message scheduled {at}', {
              at: atLabel(line.scheduled.date, new Date()),
            })
          : t('The message will be sent when the user is online'),
    }),
    chatId,
    list => ({ ...list, lines: upsert(list.lines, line) }),
  )

/**
 * What Android's Back closes first of these: the picker, the Send menu,
 * then the list (`backMessage` in main.ts).
 */
export const scheduleBack = (model: Model): Option.Option<Message> => {
  const shown = <A extends { readonly chatId: string }>(
    value: Option.Option<A>,
  ) =>
    Option.exists(value, item =>
      Option.contains(model.maybeOpenChatId, item.chatId),
    )
  return shown(model.schedule.picker)
    ? Option.some(Message.ClosedSchedulePicker())
    : shown(model.schedule.menu)
      ? Option.some(Message.ClosedSendMenu())
      : shown(model.schedule.list)
        ? Option.some(Message.ClosedScheduledMessages())
        : Option.none()
}

/** Live changes that concern only scheduled messages. */
export const onlyScheduled = (event: LiveEvent): boolean =>
  (event._tag === 'NewLine' ||
    event._tag === 'Sent' ||
    event._tag === 'SendFailed') &&
  event.line.scheduled !== undefined

/**
 * Applies a live change to the open list of scheduled messages: a new or
 * sent one joins it, a deleted one (sent at its time, or deleted) leaves
 * it, an edit changes it. Runs before the page's own handling, which a
 * scheduled message never reaches (`onlyScheduled`).
 */
export const applyScheduleLive = (step: Step, event: LiveEvent): Step => {
  switch (event._tag) {
    case 'NewLine':
    case 'Sent':
    case 'SendFailed': {
      const { chatId, line } = event
      if (line.scheduled === undefined) {
        return step
      }
      const oldId = event._tag === 'NewLine' ? undefined : event.oldId
      const next = evolveList(
        step.evolve({ faces: withFlag(chatId, true) }),
        chatId,
        list => ({ ...list, lines: upsert(list.lines, line, oldId) }),
      )
      return event._tag === 'SendFailed'
        ? next.evolve({
            error: t('Could not schedule a message: {error}.', {
              error: told(line.failed?.error ?? english('Telegram refused it')),
            }),
          })
        : next
    }
    case 'Deleted': {
      const { chatId, messageIds } = event
      return evolveList(step, chatId, list => ({
        ...list,
        lines: list.lines.filter(
          line => line.id === undefined || !messageIds.includes(line.id),
        ),
      }))
    }
    case 'Edited': {
      const { chatId, messageId, text, entities, media, poll, linkPreview } =
        event
      return evolveList(step, chatId, list => ({
        ...list,
        lines: list.lines.map(line =>
          line.id === messageId
            ? {
                ...line,
                text,
                ...(entities === undefined ? {} : { entities }),
                ...(media === undefined ? {} : { media }),
                ...(poll === undefined ? {} : { poll }),
                ...(linkPreview === undefined ? {} : { linkPreview }),
              }
            : line,
        ),
      }))
    }
    default:
      return step
  }
}

const closePicker = ($: Step): Step =>
  $.evolve({
    schedule: schedule => ({ ...schedule, picker: Option.none() }),
  })

/** The handlers of the schedule's messages, spread into `main.ts`'s update. */
export const scheduleUpdates = {
  OpenedSendMenu: ($: Step, { x, y }: Of<'OpenedSendMenu'>): Step => {
    const { model } = $
    // Not for an edit, and only with something to send.
    if (
      Option.isNone(model.maybeOpenChatId) ||
      model.draft.trim() === '' ||
      Option.isSome(
        Option.filter(model.editing, edit =>
          Option.contains(model.maybeOpenChatId, edit.chatId),
        ),
      )
    ) {
      return $
    }
    const chatId = model.maybeOpenChatId.value
    return wantEffects(
      $.evolve({
        schedule: schedule => ({
          ...schedule,
          menu: Option.some({ chatId, x, y }),
        }),
      }),
      chatId,
    )
  },
  ClosedSendMenu: ($: Step): Step =>
    $.evolve({ schedule: schedule => ({ ...schedule, menu: Option.none() }) }),
  ClickedSendSilently: ($: Step): Step => sendWith($, { silent: true }),
  ClickedSendWithEffect: (
    $: Step,
    { effect }: Of<'ClickedSendWithEffect'>,
  ): Step => sendWith($, { effect }),
  ClickedSendWhenOnline: ($: Step): Step =>
    sendWith($, { schedule: Schedule.WhenOnline() }),
  ClickedScheduleMessage: ($: Step): Step =>
    Option.match($.model.maybeOpenChatId, {
      onNone: () => $,
      onSome: chatId =>
        $.evolve({
          schedule: schedule => ({
            ...schedule,
            menu: Option.none(),
            picker: Option.some({
              chatId,
              ...defaultSchedule(new Date()),
              error: '',
            }),
          }),
        }),
    }),
  UpdatedScheduleDate: ($: Step, { value }: Of<'UpdatedScheduleDate'>): Step =>
    $.evolve({
      schedule: schedule => ({
        ...schedule,
        picker: Option.map(schedule.picker, picker => ({
          ...picker,
          date: value,
          error: '',
        })),
      }),
    }),
  UpdatedScheduleTime: ($: Step, { value }: Of<'UpdatedScheduleTime'>): Step =>
    $.evolve({
      schedule: schedule => ({
        ...schedule,
        picker: Option.map(schedule.picker, picker => ({
          ...picker,
          time: value,
          error: '',
        })),
      }),
    }),
  ClosedSchedulePicker: closePicker,
  ConfirmedSchedule: ($: Step): Step => {
    const { model } = $
    if (Option.isNone(model.schedule.picker)) {
      return $
    }
    const picker = model.schedule.picker.value
    const date = scheduledUnix(picker.date, picker.time)
    const problem = scheduleProblem(date, new Date())
    if (problem !== '' || date === undefined) {
      return $.evolve({
        schedule: schedule => ({
          ...schedule,
          picker: Option.map(schedule.picker, current => ({
            ...current,
            error: problem,
          })),
        }),
      })
    }
    const schedule = Schedule.At({ date })
    const { messageId } = picker
    if (messageId === undefined) {
      return sendWith($, { schedule })
    }
    // Moving a scheduled message: it shows at its new time at once.
    const next = evolveList(closePicker($), picker.chatId, list => ({
      ...list,
      lines: sendOrder(
        list.lines.map(line =>
          line.id === messageId ? { ...line, scheduled: schedule } : line,
        ),
      ),
    }))
    return model.fixturePreview || model.selectedAccountId === ''
      ? next
      : next.run(
          Reschedule.make({
            accountId: model.selectedAccountId,
            chatId: picker.chatId,
            messageId,
            schedule,
          }),
        )
  },
  ClickedScheduledMessages: ($: Step): Step =>
    Option.match($.model.maybeOpenChatId, {
      onNone: () => $,
      onSome: chatId =>
        loadList(
          $.evolve({
            headerMenuOpen: false,
            schedule: schedule => ({
              ...schedule,
              list: Option.some({
                chatId,
                status: 'Loading' as const,
                lines: [],
              }),
            }),
          }),
          chatId,
        ),
    }),
  ClosedScheduledMessages: ($: Step): Step =>
    $.evolve({
      schedule: schedule => ({
        ...schedule,
        list: Option.none(),
        picker: Option.none(),
      }),
    }),
  LoadedScheduled: ($: Step, { chatId, lines }: Of<'LoadedScheduled'>): Step =>
    evolveList(
      $.evolve({ faces: withFlag(chatId, lines.length > 0) }),
      chatId,
      list => ({ ...list, status: 'Loaded', lines: sendOrder(lines) }),
    ),
  FailedScheduled: ($: Step, { chatId }: Of<'FailedScheduled'>): Step =>
    evolveList($, chatId, list => ({ ...list, status: 'Failed' })),
  // Sent now, the message leaves the list; Telegram brings it into the
  // thread as a new message.
  ClickedSendScheduledNow: (
    $: Step,
    { chatId, messageId }: Of<'ClickedSendScheduledNow'>,
  ): Step => {
    const { model } = $
    const next = evolveList($, chatId, list => ({
      ...list,
      lines: list.lines.filter(line => line.id !== messageId),
    }))
    return model.fixturePreview || model.selectedAccountId === ''
      ? next
      : next.run(
          Reschedule.make({
            accountId: model.selectedAccountId,
            chatId,
            messageId,
          }),
        )
  },
  ClickedRescheduleScheduled: (
    $: Step,
    { chatId, messageId }: Of<'ClickedRescheduleScheduled'>,
  ): Step => {
    const line = Option.getOrUndefined($.model.schedule.list)?.lines.find(
      known => known.id === messageId,
    )
    const when =
      line?.scheduled?._tag === 'At'
        ? (() => {
            const at = new Date(line.scheduled.date * 1000)
            return { date: dateValue(at), time: timeValue(at) }
          })()
        : defaultSchedule(new Date())
    return $.evolve({
      schedule: schedule => ({
        ...schedule,
        picker: Option.some({ chatId, messageId, ...when, error: '' }),
      }),
    })
  },
  ClickedDeleteScheduled: (
    $: Step,
    { chatId, messageId }: Of<'ClickedDeleteScheduled'>,
  ): Step => {
    const { model } = $
    const next = evolveList($, chatId, list => ({
      ...list,
      lines: list.lines.filter(line => line.id !== messageId),
    }))
    return model.fixturePreview || model.selectedAccountId === ''
      ? next
      : next.run(
          DeleteScheduled.make({
            accountId: model.selectedAccountId,
            chatId,
            messageId,
          }),
        )
  },
  // Telegram refused a change: the list shows what Telegram has.
  FailedScheduledChange: (
    $: Step,
    { chatId, error }: Of<'FailedScheduledChange'>,
  ): Step => loadList($.evolve({ error }), chatId),
}

// Views

const icon = (h: Html.H<Message>, d: string, className = 'size-5') =>
  h.svg
    .class(className)
    .attrs({
      viewBox: '0 0 24 24',
      fill: 'none',
      stroke: 'currentColor',
      'stroke-width': '1.8',
      'stroke-linecap': 'round',
      'stroke-linejoin': 'round',
      'aria-hidden': 'true',
    })
    .children(h.path.attr('d', d))

/** The header's Scheduled messages: a calendar with a clock. */
export const scheduledIcon = (h: Html.H<Message>) =>
  icon(
    h,
    'M8 3v3M16 3v3M4 9h16M11 21H6a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2h12a2 2 0 0 1 2 2v4M17 14v3l2 1M17 21a4 4 0 1 0 0-8 4 4 0 0 0 0 8z',
  )
const silentIcon = (h: Html.H<Message>) =>
  icon(
    h,
    'M18 8a6 6 0 0 0-9.33-5M6.26 6.26A6 6 0 0 0 6 8c0 7-3 9-3 9h14M13.73 21a2 2 0 0 1-3.46 0M3 3l18 18',
  )
const calendarIcon = (h: Html.H<Message>) =>
  icon(
    h,
    'M8 3v3M16 3v3M4 9h16M6 5h12a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z',
  )
const onlineIcon = (h: Html.H<Message>) =>
  icon(
    h,
    'M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM4 21a8 8 0 0 1 12.5-6.6M19 16v6M16 19h6',
  )
const closeIcon = (h: Html.H<Message>) => icon(h, 'M6 6l12 12M18 6 6 18')

const menuClass =
  'animate-menu-in rounded-xl bg-tg-menu py-1.5 text-tg-text shadow-[0_0.25rem_1rem_rgba(0,0,0,0.35)] backdrop-blur-[12px]'
const menuItemClass =
  'mx-[0.3rem] flex w-[calc(100%-0.6rem)] cursor-pointer items-center gap-[1.1rem] rounded-lg border-0 bg-transparent px-3 py-[0.45rem] text-left text-[14px] font-medium text-tg-text hover:bg-tg-hover'
const dialogBackdrop =
  'fixed inset-0 z-100 flex items-center justify-center bg-black/45 p-4'
const dialogClass =
  'animate-menu-in flex max-h-[calc(100dvh-2rem)] w-full max-w-[24rem] flex-col rounded-2xl bg-tg-panel p-4 text-tg-text shadow-[0_0.25rem_1.5rem_rgba(0,0,0,0.4)]'
const textButton =
  'cursor-pointer rounded-lg border-0 bg-transparent px-3 py-2 text-[14px] font-semibold uppercase text-tg-primary hover:bg-tg-hover disabled:opacity-50'

const menuItem = (
  label: string,
  glyph: ReturnType<typeof icon>,
  message: Message,
  h: Html.H<Message>,
) =>
  h.button
    .class(menuItemClass)
    .attrs({ type: 'button', role: 'menuitem' })
    .on('click', message)
    .children(
      h.span.class('flex shrink-0 text-tg-muted').children(glyph),
      label,
    )

const MENU_WIDTH = '14rem'

/** The Send button's menu, above where it was opened. */
export const sendMenu = (model: Model, h: Html.H<Message>) => {
  const menu = Option.getOrUndefined(model.schedule.menu)
  if (
    menu === undefined ||
    !Option.contains(model.maybeOpenChatId, menu.chatId) ||
    model.draft.trim() === ''
  ) {
    return null
  }
  // What the chat's network takes (networks.ts).
  const silent = canInChat(model, menu.chatId, 'silent')
  const scheduled = canInChat(model, menu.chatId, 'scheduled')
  const later = sendsLater(model, menu.chatId)
  const effects = effectsFor(model, menu.chatId)
  if (!silent && !scheduled && !later && effects.length === 0) {
    return null
  }
  const online = scheduled && offersWhenOnline(model, menu.chatId)
  return h.div.children(
    h.button
      .class('fixed inset-0 z-90 cursor-default border-0 bg-transparent')
      .attrs({ type: 'button', 'aria-label': t('Close menu'), tabindex: '-1' })
      .on('click', Message.ClosedSendMenu())
      .on('contextmenu', Message.ClosedSendMenu(), { preventDefault: true }),
    h.div
      .class(`${menuClass} fixed z-100 w-[14rem]`)
      .style({
        left: `max(0.5rem, min(${Math.round(menu.x)}px - ${MENU_WIDTH}, calc(100vw - ${MENU_WIDTH} - 0.5rem)))`,
        top: `max(0.5rem, calc(${Math.round(menu.y)}px - ${online ? '8.5rem' : '6.25rem'}${effects.length === 0 ? '' : ' - 2.75rem'}))`,
      })
      .attrs({ role: 'menu', 'aria-label': t('Send options') })
      .children(
        // An animation that plays when it arrives (effects.ts).
        effects.length === 0
          ? null
          : h.div
              .class(
                `mx-[0.3rem] flex h-[2.75rem] items-center overflow-x-auto ${SIDE_SCROLL}`,
              )
              .attrs({ role: 'group', 'aria-label': t('Send with an effect') })
              .children(
                ...effects.map(({ id, emoji }) =>
                  h.button
                    .key(id)
                    .class(
                      'flex size-9 shrink-0 cursor-pointer items-center justify-center rounded-lg border-0 bg-transparent text-[20px] hover:bg-tg-hover',
                    )
                    .attrs({
                      type: 'button',
                      role: 'menuitem',
                      'aria-label': t('Send with effect {emoji}', { emoji }),
                    })
                    .on('click', Message.ClickedSendWithEffect({ effect: id }))
                    .children(...emojiText(emoji, h)),
                ),
              ),
        silent
          ? menuItem(
              t('Send without sound'),
              silentIcon(h),
              Message.ClickedSendSilently(),
              h,
            )
          : null,
        scheduled
          ? menuItem(
              t('Schedule message'),
              calendarIcon(h),
              Message.ClickedScheduleMessage(),
              h,
            )
          : null,
        later
          ? menuItem(
              t('Send later'),
              calendarIcon(h),
              Message.ClickedSendLater(),
              h,
            )
          : null,
        online
          ? menuItem(
              t('Send when online'),
              onlineIcon(h),
              Message.ClickedSendWhenOnline(),
              h,
            )
          : null,
      ),
  )
}

/** "Schedule message": a date and a time, and "Send today at 14:05". */
export const schedulePicker = (model: Model, h: Html.H<Message>) => {
  const picker = Option.getOrUndefined(model.schedule.picker)
  if (
    picker === undefined ||
    !Option.contains(model.maybeOpenChatId, picker.chatId)
  ) {
    return null
  }
  const now = new Date()
  const at = scheduledUnix(picker.date, picker.time)
  const moving = picker.messageId !== undefined
  return h.div.class(dialogBackdrop).children(
    h.div
      .class(dialogClass)
      .attrs({
        role: 'dialog',
        'aria-modal': 'true',
        'aria-label': moving ? t('Reschedule message') : t('Schedule message'),
      })
      .children(
        h.h2
          .class('m-0 mb-3 text-[18px] font-semibold')
          .children(moving ? t('Reschedule message') : t('Schedule message')),
        h.div.class(dateTimeRow).children(
          h.input
            .class(dateField)
            .attrs({
              type: 'date',
              'aria-label': t('Date'),
              min: dateValue(now),
              max: dateValue(new Date(now.getTime() + 365 * 86_400_000)),
            })
            .value(picker.date)
            .on('input', ({ value }) => Message.UpdatedScheduleDate({ value })),
          h.input
            .class(timeField)
            .attrs({ type: 'time', 'aria-label': t('Time') })
            .value(picker.time)
            .on('input', ({ value }) => Message.UpdatedScheduleTime({ value })),
        ),
        picker.error === ''
          ? null
          : h.p
              .key('error')
              .class('m-0 mt-2 text-[14px] text-tg-danger')
              .attr('role', 'alert')
              .children(picker.error),
        h.div
          .key('buttons')
          .class('mt-3 flex justify-end gap-1')
          .children(
            h.button
              .class(textButton)
              .attrs({ type: 'button' })
              .on('click', Message.ClosedSchedulePicker())
              .children(t('Cancel')),
            h.button
              .class(textButton)
              .attrs({ type: 'button' })
              .on('click', Message.ConfirmedSchedule())
              .children(
                moving
                  ? t('Reschedule')
                  : sendAtLabel(
                      scheduleProblem(at, now) === '' ? at : undefined,
                      now,
                    ),
              ),
          ),
      ),
  )
}

const rowButton =
  'cursor-pointer rounded-lg border-0 bg-transparent px-2 py-1 text-[13px] font-semibold text-tg-primary hover:bg-tg-hover'

/** The open chat's scheduled messages, each with what can be done to it. */
export const scheduledList = (model: Model, h: Html.H<Message>) => {
  const list = Option.getOrUndefined(model.schedule.list)
  if (
    list === undefined ||
    !Option.contains(model.maybeOpenChatId, list.chatId)
  ) {
    return null
  }
  const now = new Date()
  const { chatId } = list
  return h.div.class(dialogBackdrop).children(
    h.div
      .class(`${dialogClass} max-w-[28rem]`)
      .attrs({
        role: 'dialog',
        'aria-modal': 'true',
        'aria-label': t('Scheduled messages'),
      })
      .children(
        h.div.class('mb-2 flex items-center gap-2').children(
          h.h2
            .class('m-0 flex-1 text-[18px] font-semibold')
            .children(t('Scheduled messages')),
          h.button
            .class(
              'flex size-9 cursor-pointer items-center justify-center rounded-full border-0 bg-transparent text-tg-muted hover:bg-tg-hover',
            )
            .attrs({ type: 'button', 'aria-label': t('Close') })
            .on('click', Message.ClosedScheduledMessages())
            .children(closeIcon(h)),
        ),
        list.status === 'Loading' && list.lines.length === 0
          ? h.p
              .key('loading')
              .class('m-0 py-4 text-center text-[14px] text-tg-muted')
              .attr('role', 'status')
              .children(t('Loading scheduled messages…'))
          : list.status === 'Failed'
            ? h.p
                .key('failed')
                .class('m-0 py-4 text-center text-[14px] text-tg-muted')
                .attr('role', 'status')
                .children(t('Could not load scheduled messages'))
            : list.lines.length === 0
              ? h.p
                  .key('empty')
                  .class('m-0 py-4 text-center text-[14px] text-tg-muted')
                  .children(t('No scheduled messages here yet'))
              : h.ul
                  .key('rows')
                  .class(
                    'm-0 flex list-none flex-col gap-1 overflow-y-auto p-0',
                  )
                  .attr('aria-label', t('Scheduled messages'))
                  .children(
                    ...list.lines.map(line => {
                      const messageId = line.id ?? ''
                      const text = scheduledText(line)
                      return h.li
                        .key(messageId)
                        .class(
                          'tg-scheduled flex flex-col gap-1 rounded-xl bg-tg-hover px-3 py-2',
                        )
                        .attrs({
                          'aria-label': t('Scheduled message: {text}', {
                            text,
                          }),
                          'data-message-id': messageId,
                        })
                        .children(
                          h.div
                            .class(
                              'tg-scheduled-when text-[13px] font-medium text-tg-primary',
                            )
                            .children(
                              line.sending === true
                                ? t('Scheduling…')
                                : scheduleLabel(
                                    line.scheduled ?? Schedule.WhenOnline(),
                                    now,
                                  ),
                            ),
                          h.div
                            .class(
                              'tg-scheduled-text line-clamp-3 text-[15px] whitespace-pre-wrap [overflow-wrap:anywhere]',
                            )
                            .children(
                              ...(line.media === undefined &&
                              line.poll === undefined
                                ? richText(
                                    line.text,
                                    withLinks(line.text, line.entities),
                                    () => undefined,
                                    h,
                                  )
                                : [text]),
                            ),
                          h.div
                            .class('-mx-2 flex justify-end gap-0.5')
                            .children(
                              h.button
                                .class(rowButton)
                                .attrs({ type: 'button' })
                                .disabled(line.sending === true)
                                .on(
                                  'click',
                                  Message.ClickedSendScheduledNow({
                                    chatId,
                                    messageId,
                                  }),
                                )
                                .children(t('Send now')),
                              h.button
                                .class(rowButton)
                                .attrs({ type: 'button' })
                                .disabled(line.sending === true)
                                .on(
                                  'click',
                                  Message.ClickedRescheduleScheduled({
                                    chatId,
                                    messageId,
                                  }),
                                )
                                .children(t('Reschedule')),
                              h.button
                                .class(`${rowButton} text-tg-danger`)
                                .attrs({ type: 'button' })
                                .on(
                                  'click',
                                  Message.ClickedDeleteScheduled({
                                    chatId,
                                    messageId,
                                  }),
                                )
                                .children(t('Delete')),
                            ),
                        )
                    }),
                  ),
      ),
  )
}
