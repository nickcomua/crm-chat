import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Command, type Component, Subscription } from 'effect/ui'
import { type Html, HtmlSubscription } from 'effect/ui/html'

import type { LiveEvent, StoredFace } from './chatFace'
import { contactNameOf } from './contactBook'
import { dateField, dateTimeRow, timeField } from './dateTimeRow'
/**
 * Reminders and snoozed chats, on every network, kept on this device
 * (crates/core's `later.rs`). "Remind me" is in a message's and a chat
 * row's menu; "Snooze" in a chat row's: the chat leaves the list until a
 * time, or until a new message, whichever is first. The menu's "Reminders
 * and snoozed" lists both, and the texts "Send later" keeps for the
 * networks that schedule none: the app sends those itself while it runs; a row over the chat list says when a reminder
 * is due. The apps notify at the time themselves, open or not
 * (desktop/src/later.rs, `Reminders.kt`); in a browser the page does,
 * while it is open. The desktop's own settings (closing to the tray, open
 * at login) are here too.
 *
 * State and messages are in `laterState.ts`.
 */
import { DIALOG, closeButton } from './dialogParts'
import { emptyState } from './emptyParts'
import { moonIcon, timerIcon } from './icons'
import {
  changeLater,
  desktopSettings,
  readLater,
  setDesktopSettings,
} from './laterClient'
import {
  LaterChange,
  type LaterState,
  type Reminder,
  type Snooze,
} from './laterState'
import { type Model, lineIn, openMessage } from './main'
import { Message } from './message'
import { mutedFor } from './muteMenu'
import {
  accountOfChat,
  canInChat,
  networkName,
  networkOfChat,
} from './networks'
import { chatsOfOne } from './oneIndex'
import { scheduledText } from './schedule'
import {
  atLabel,
  dateValue,
  defaultSchedule,
  scheduleProblem,
  scheduledUnix,
} from './sendOptions'
import { settingsGroup } from './settingsParts'
import { switchRow } from './switchRow'
import { takeDraft } from './takenDraft'
import { desktopFailure } from './telegram'
import { baseChatId } from './topics'
import { t, tCount } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

const unix = (): number => Math.floor(Date.now() / 1000)

// Commands

/** A due reminder in the browser: its own notification, where allowed. */
const notify = (reminder: Reminder): void => {
  try {
    if (
      typeof Notification !== 'undefined' &&
      Notification.permission === 'granted'
    ) {
      new Notification(`Reminder: ${reminder.title}`, {
        body: reminder.text,
        tag: `reminder:${reminder.id}`,
      })
    }
  } catch {
    // Chrome on Android has no such constructor; the page's notice and its
    // Reminders row say it.
  }
}

const failed = (error: { readonly cause?: unknown }) =>
  Message.FailedLater({ error: desktopFailure(error.cause) })

export const LoadLater = Command.make('LoadLater', {}, () =>
  Effect.tryPromise(async () => {
    const { later, due } = await readLater()
    due.forEach(notify)
    return Message.LoadedLater({
      later,
      now: unix(),
      ...(due.length === 0 ? {} : { due }),
    })
  }).pipe(Effect.catch(error => Effect.succeed(failed(error)))),
)

export const ChangeLater = Command.make(
  'ChangeLater',
  { args: { change: LaterChange } },
  ({ change }) =>
    Effect.tryPromise(() => changeLater(change)).pipe(
      Effect.match({
        onSuccess: later => Message.LoadedLater({ later, now: unix() }),
        onFailure: failed,
      }),
    ),
)

export const LoadDesktopSettings = Command.make('LoadDesktopSettings', {}, () =>
  Effect.tryPromise(desktopSettings).pipe(
    Effect.match({
      onSuccess: settings => Message.LoadedDesktopSettings({ settings }),
      onFailure: () => Message.CompletedQuietly(),
    }),
  ),
)

export const SetDesktopSettings = Command.make(
  'SetDesktopSettings',
  {
    args: {
      closeToTray: Schema.Boolean,
      openAtLogin: Schema.Boolean,
    },
  },
  ({ closeToTray, openAtLogin }) =>
    Effect.tryPromise(() => setDesktopSettings(closeToTray, openAtLogin)).pipe(
      Effect.match({
        onSuccess: settings => Message.LoadedDesktopSettings({ settings }),
        onFailure: failed,
      }),
    ),
)

// Rules

const evolveLater = (
  $: Step,
  change: (later: LaterState) => Partial<LaterState>,
): Step => $.evolve({ later: later => ({ ...later, ...change(later) }) })

/** Whether the app keeps a text of this chat until its time, as the network
 * cannot (`scheduled`). A browser's page sends nothing once it is closed. */
export const sendsLater = (model: Model, chatId: string): boolean =>
  model.inApp && !canInChat(model, chatId, 'scheduled')

/** Whether a chat is off the list for now. */
export const isSnoozed = (
  model: Pick<Model, 'later'>,
  chatId: string,
): boolean => model.later.snoozes.some(snooze => snooze.chatId === chatId)

/** Whether a reminder's time has come. */
export const isDue = (reminder: Reminder, now: number): boolean =>
  reminder.fired || reminder.at <= now

/** The date of a chat's newest known message; now when none is known. */
export const newestOf = (
  faces: ReadonlyArray<StoredFace>,
  chatId: string,
  now: number,
): number => {
  const face = faces.find(known => known.id === chatId)
  const newest = Math.max(
    face?.date ?? 0,
    ...(face?.lines ?? []).map(line => line.date ?? 0),
  )
  return newest > 0 ? newest : now
}

/**
 * The snoozed chats someone else's message came to: from the live changes,
 * and from the chats' previews, which also tell of one that came while the
 * app was closed.
 */
export const arrivals = (
  snoozes: ReadonlyArray<Snooze>,
  faces: ReadonlyArray<StoredFace>,
  events: ReadonlyArray<LiveEvent> = [],
): ReadonlyArray<{ readonly chatId: string; readonly date: number }> =>
  snoozes.flatMap(({ chatId, newest }) => {
    const dates = [
      ...events.flatMap(event =>
        event._tag === 'NewLine' &&
        baseChatId(event.chatId) === chatId &&
        !event.line.mine
          ? [event.line.date ?? 0]
          : [],
      ),
      // `receipt` is 'none' for a message that is not this account's.
      ...faces.flatMap(face =>
        face.id === chatId && face.receipt === 'none' ? [face.date ?? 0] : [],
      ),
    ]
    const date = Math.max(0, ...dates)
    return date > newest ? [{ chatId, date }] : []
  })

/** Brings back the snoozed chats with a new message. */
export const afterArrivals = (
  $: Step,
  events: ReadonlyArray<LiveEvent> = [],
): Step =>
  arrivals($.model.later.snoozes, $.model.faces, events).reduce(
    (step, { chatId, date }) =>
      // Back at once; the shell's answer confirms it.
      evolveLater(step, later => ({
        snoozes: later.snoozes.filter(snooze => snooze.chatId !== chatId),
      })).run(ChangeLater.make({ change: { _tag: 'Arrived', chatId, date } })),
    $,
  )

/** Nothing of a logged out account stays. */
export const forgetAccount = ($: Step, account: string): Step =>
  $.model.fixturePreview ||
  ![
    ...$.model.later.reminders,
    ...$.model.later.snoozes,
    ...$.model.later.sends,
  ].some(kept => kept.account === account)
    ? $
    : $.run(ChangeLater.make({ change: { _tag: 'LoggedOut', account } }))

/** The next time something is due, after what is known now. */
export const nextTime = (later: LaterState): number | undefined => {
  const times = [
    ...later.reminders.map(reminder => reminder.at),
    ...later.snoozes.flatMap(({ until }) => until ?? []),
  ].filter(at => at > later.readAt)
  return times.length === 0 ? undefined : Math.min(...times)
}

const at = (now: Date, days: number, hour: number): number =>
  Math.floor(
    new Date(
      now.getFullYear(),
      now.getMonth(),
      now.getDate() + days,
      hour,
    ).getTime() / 1000,
  )

/** The picker's ready times; "This evening" only while it is ahead. */
export const readyTimes = (
  now: Date,
): ReadonlyArray<{ readonly label: string; readonly at: number }> => [
  { label: t('In 1 hour'), at: Math.floor(now.getTime() / 1000) + 3600 },
  ...(now.getHours() < 17
    ? [{ label: t('This evening'), at: at(now, 0, 18) }]
    : []),
  { label: t('Tomorrow morning'), at: at(now, 1, 9) },
  // Monday, a week on when today is one.
  { label: t('Next week'), at: at(now, (8 - now.getDay()) % 7 || 7, 9) },
]

const titleOf = (model: Model, chatId: string): string => {
  const base = baseChatId(chatId)
  return (
    contactNameOf(model, base) ??
    accountOfChat(model.accounts, base)?.chats.find(chat => chat.id === base)
      ?.title ??
    model.faces.find(face => face.id === base)?.title ??
    t('Chat')
  )
}

/** A message's line for its reminder; none where messages delete themselves. */
const textOf = (model: Model, chatId: string, messageId: string): string => {
  const face = model.faces.find(known => known.id === baseChatId(chatId))
  const line = lineIn(model, chatId, messageId)
  return line === undefined ||
    line.media?.secret === true ||
    (face?.autoDelete ?? 0) > 0
    ? ''
    : scheduledText(line)
}

// Updates

const openPicker = (
  $: Step,
  kind: 'Remind' | 'Snooze' | 'Send' | 'Mute',
  chatId: string,
  messageId?: string,
): Step =>
  evolveLater(
    $.evolve({
      chatMenu: Option.none(),
      headerMenuOpen: false,
      muteMenuOpen: false,
      messageMenu: Option.none(),
    }),
    () => ({
      picker: Option.some({
        kind,
        chatId,
        ...(messageId === undefined ? {} : { messageId }),
        ...defaultSchedule(new Date()),
        error: '',
      }),
    }),
  )

/** Puts off what the picker is for, until `when`; none: a new message. */
const putOff = ($: Step, when: number | undefined): Step => {
  const { model } = $
  const picker = Option.getOrUndefined(model.later.picker)
  if (picker === undefined) {
    return $
  }
  const { kind, chatId, messageId } = picker
  const account = accountOfChat(model.accounts, chatId)?.id
  const closed = evolveLater($, () => ({ picker: Option.none() }))
  if (account === undefined || model.fixturePreview) {
    return closed
  }
  const title = titleOf(model, chatId)
  const now = new Date()
  if (kind === 'Mute') {
    return when === undefined
      ? $
      : mutedFor(
          closed.evolve({
            notice: t('{title} is muted until {at}', {
              title,
              at: atLabel(when, now),
            }),
          }),
          chatId,
          Math.max(1, when - unix()),
        )
  }
  if (kind === 'Send') {
    const text = model.draft
    return when === undefined || text.trim() === ''
      ? $
      : closed
          .evolve({
            ...takeDraft(model),
            faces: faces =>
              faces.map(face =>
                face.id === chatId && face.draft !== undefined
                  ? { ...face, draft: '' }
                  : face,
              ),
            notice: t('Goes {at}, if the app is running then', {
              at: atLabel(when, now),
            }),
          })
          .run(
            ChangeLater.make({
              change: {
                _tag: 'SendAt',
                network: networkOfChat(model, chatId),
                account,
                chatId,
                title,
                text,
                at: when,
              },
            }),
          )
  }
  if (kind === 'Remind') {
    return when === undefined
      ? $
      : closed
          .evolve({
            notice: t('Reminder set for {at}', { at: atLabel(when, now) }),
          })
          .run(
            ChangeLater.make({
              change: {
                _tag: 'Remind',
                account,
                chatId,
                ...(messageId === undefined ? {} : { messageId }),
                title,
                text:
                  messageId === undefined
                    ? ''
                    : textOf(model, chatId, messageId),
                at: when,
              },
            }),
          )
  }
  return closed
    .evolve({
      notice:
        when === undefined
          ? t('{title} is snoozed until a new message', { title })
          : t('{title} is snoozed until {at}, or a new message', {
              title,
              at: atLabel(when, now),
            }),
    })
    .run(
      ChangeLater.make({
        change: {
          _tag: 'Snooze',
          account,
          chatId,
          title,
          ...(when === undefined ? {} : { until: when }),
          newest: newestOf(model.faces, chatId, unix()),
        },
      }),
    )
}

const editPicker = (
  $: Step,
  change: { readonly date?: string; readonly time?: string; error: string },
): Step =>
  evolveLater($, ({ picker }) => ({
    picker: Option.map(picker, open => ({ ...open, ...change })),
  }))

const change = ($: Step, change: LaterChange): Step =>
  $.model.fixturePreview ? $ : $.run(ChangeLater.make({ change }))

/** Opens what a reminder is about; one that is due is then done with. */
const openReminder = ($: Step, id: string): Step => {
  const { model } = $
  const reminder = model.later.reminders.find(known => known.id === id)
  if (reminder === undefined) {
    // From a notification, before the reminders were read.
    return model.later.readAt === 0
      ? evolveLater($, () => ({ opening: Option.some(id) }))
      : $
  }
  const { chatId, messageId } = reminder
  if (
    accountOfChat(model.accounts, chatId)?.chats.some(
      chat => chat.id === baseChatId(chatId),
    ) !== true
  ) {
    return $.evolve({
      notice: t('{chat} is not in your chats now', { chat: reminder.title }),
    })
  }
  const opened = openMessage(
    evolveLater($, () => ({ listOpen: false })),
    chatId,
    messageId,
  )
  return isDue(reminder, unix())
    ? change(opened, { _tag: 'Forget', id })
    : opened
}

const changeDesktop = (
  $: Step,
  f: (settings: { closeToTray: boolean; openAtLogin: boolean }) => {
    closeToTray: boolean
    openAtLogin: boolean
  },
): Step =>
  Option.match($.model.later.desktop, {
    onNone: () => $,
    onSome: ({ closeToTray, openAtLogin }) =>
      $.run(SetDesktopSettings.make(f({ closeToTray, openAtLogin }))),
  })

/** The handlers of the messages in `laterState.ts`. */
export const laterUpdates = {
  LaterCame: ($: Step): Step =>
    $.model.fixturePreview ? $ : $.run(LoadLater.make()),
  LoadedLater: ($: Step, { later, now, due }: Of<'LoadedLater'>): Step => {
    // A snooze that its time ended says so: the chat may be far down.
    const back = $.model.later.snoozes.filter(
      ({ chatId, until }) =>
        until !== undefined &&
        until <= now &&
        !later.snoozes.some(snooze => snooze.chatId === chatId),
    )
    const first = due?.[0]
    const opening = $.model.later.opening
    const read = evolveLater($, () => ({
      reminders: later.reminders,
      snoozes: later.snoozes,
      sends: later.sends ?? [],
      readAt: now,
      opening: Option.none(),
    })).evolve({
      notice: notice =>
        first !== undefined
          ? `Reminder: ${first.title}`
          : back[0] !== undefined
            ? t('{title} is back in your chats', { title: back[0].title })
            : notice,
    })
    return afterArrivals(
      Option.match(opening, {
        onNone: () => read,
        onSome: id => openReminder(read, id),
      }),
    )
  },
  FailedLater: ($: Step, { error }: Of<'FailedLater'>): Step =>
    $.evolve({ notice: error }),
  ClickedRemind: ($: Step, { chatId, messageId }: Of<'ClickedRemind'>): Step =>
    openPicker($, 'Remind', chatId, messageId),
  ClickedMuteUntil: ($: Step, { chatId }: Of<'ClickedMuteUntil'>): Step =>
    openPicker($, 'Mute', chatId),
  ClickedSnooze: ($: Step, { chatId }: Of<'ClickedSnooze'>): Step =>
    openPicker($, 'Snooze', chatId),
  ClickedSendLater: ($: Step): Step =>
    Option.match($.model.maybeOpenChatId, {
      onNone: () => $,
      onSome: chatId =>
        openPicker(
          $.evolve({
            schedule: schedule => ({ ...schedule, menu: Option.none() }),
          }),
          'Send',
          chatId,
        ),
    }),
  ClickedSendNow: ($: Step, { id }: Of<'ClickedSendNow'>): Step =>
    change($, { _tag: 'SendNow', id }),
  ClickedDropSend: ($: Step, { id }: Of<'ClickedDropSend'>): Step =>
    change($, { _tag: 'DropSend', id }),
  ClickedUnsnooze: ($: Step, { chatId }: Of<'ClickedUnsnooze'>): Step =>
    // Whichever of the own accounts' chats it was that was put off.
    chatsOfOne($.model, chatId)
      .filter(id => id === chatId || isSnoozed($.model, id))
      .reduce<Step>(
        (step, id) => change(step, { _tag: 'Unsnooze', chatId: id }),
        $.evolve({ chatMenu: Option.none(), headerMenuOpen: false }),
      ),
  ChoseLater: ($: Step, { at }: Of<'ChoseLater'>): Step => putOff($, at),
  UpdatedLaterDate: ($: Step, { value }: Of<'UpdatedLaterDate'>): Step =>
    editPicker($, { date: value, error: '' }),
  UpdatedLaterTime: ($: Step, { value }: Of<'UpdatedLaterTime'>): Step =>
    editPicker($, { time: value, error: '' }),
  ConfirmedLater: ($: Step): Step =>
    Option.match($.model.later.picker, {
      onNone: () => $,
      onSome: ({ date, time }) => {
        const when = scheduledUnix(date, time)
        const error = scheduleProblem(when, new Date())
        return error === '' ? putOff($, when) : editPicker($, { error })
      },
    }),
  ClosedLaterPicker: ($: Step): Step =>
    evolveLater($, () => ({ picker: Option.none() })),
  ClickedLaterList: ($: Step): Step =>
    evolveLater($.evolve({ menuOpen: false }), () => ({ listOpen: true })),
  ClosedLaterList: ($: Step): Step =>
    evolveLater($, () => ({ listOpen: false })),
  ClickedReminder: ($: Step, { id }: Of<'ClickedReminder'>): Step =>
    openReminder($, id),
  ClickedForgetReminder: ($: Step, { id }: Of<'ClickedForgetReminder'>): Step =>
    change($, { _tag: 'Forget', id }),
  ClickedSnoozedChat: ($: Step, { chatId }: Of<'ClickedSnoozedChat'>): Step =>
    openMessage(
      evolveLater($, () => ({ listOpen: false })),
      chatId,
    ),
  AskedDesktopSettings: ($: Step): Step => $.run(LoadDesktopSettings.make()),
  LoadedDesktopSettings: (
    $: Step,
    { settings }: Of<'LoadedDesktopSettings'>,
  ): Step => evolveLater($, () => ({ desktop: Option.some(settings) })),
  ToggledCloseToTray: ($: Step): Step =>
    changeDesktop($, settings => ({
      ...settings,
      closeToTray: !settings.closeToTray,
    })),
  ToggledOpenAtLogin: ($: Step): Step =>
    changeDesktop($, settings => ({
      ...settings,
      openAtLogin: !settings.openAtLogin,
    })),
}

/** What Back closes first of these (`backMessage` in main.ts). */
export const laterBack = (model: Model): Option.Option<Message> =>
  Option.isSome(model.later.picker)
    ? Option.some(Message.ClosedLaterPicker())
    : model.later.listOpen
      ? Option.some(Message.ClosedLaterList())
      : Option.none()

// Subscriptions

/** The shell's word that a reminder fired (desktop/src/later.rs). */
export const LATER_EVENT = 'crm:later'

// A computer that slept wakes with its timers behind: look this often.
const LOOK_EVERY_MS = 60_000

/** Ends once the clock reads `time`, in Unix seconds. */
const reached = (time: number): Effect.Effect<void> =>
  Effect.suspend(() => {
    const left = time * 1000 - Date.now()
    return left <= 0
      ? Effect.void
      : Effect.sleep(Math.min(left, LOOK_EVERY_MS)).pipe(
          Effect.andThen(reached(time)),
        )
  })

export const laterSubscriptions = (model: Model) => {
  if (model.fixturePreview || model.starting || model.accounts.length === 0) {
    return []
  }
  const next = nextTime(model.later)
  return [
    // Read once the accounts are back.
    Subscription.make('later', 'read', () =>
      Stream.succeed(Message.LaterCame()),
    ),
    HtmlSubscription.onCustomEvent(LATER_EVENT, Message.LaterCame()),
    ...(next === undefined
      ? []
      : [
          Subscription.make('later-next', String(next), () =>
            Stream.fromEffect(
              reached(next).pipe(Effect.as(Message.LaterCame())),
            ),
          ),
        ]),
    // At the start too: the notifications ask whether this is the desktop.
    ...(model.inApp && !model.androidApp
      ? [
          Subscription.make(
            'desktop-settings',
            model.settingsOpen ? 'settings' : 'start',
            () => Stream.succeed(Message.AskedDesktopSettings()),
          ),
        ]
      : []),
  ]
}

// Views

const rowButton =
  'cursor-pointer rounded-tg-button border-0 bg-transparent px-2 py-1 text-[13px] font-semibold text-tg-primary hover:bg-tg-hover pointer-coarse:min-h-11 pointer-coarse:min-w-11'
const choiceClass =
  'flex w-full cursor-pointer items-baseline justify-between gap-3 rounded-tg-item border-0 bg-transparent px-3 py-2 text-left text-[15px] text-tg-text hover:bg-tg-hover'

const capital = (text: string): string =>
  text.charAt(0).toUpperCase() + text.slice(1)

/** "Remind me" and "Snooze": ready times, then a date and a time. */
export const laterPicker = (model: Model, h: Html.H<Message>) => {
  const picker = Option.getOrUndefined(model.later.picker)
  if (picker === undefined) {
    return null
  }
  const now = new Date()
  const snoozing = picker.kind === 'Snooze'
  const sending = picker.kind === 'Send'
  const muting = picker.kind === 'Mute'
  const label = snoozing
    ? t('Snooze chat')
    : sending
      ? t('Send later')
      : muting
        ? t('Mute until')
        : t('Remind me')
  return h.div.class(DIALOG.backdrop).children(
    h.div
      .class(DIALOG.ask)
      .attrs({ role: 'dialog', 'aria-modal': 'true', 'aria-label': label })
      .children(
        h.h2.class(DIALOG.titleAlone).children(label),
        h.p.class('m-0 mt-1 mb-2 text-[13px] text-tg-muted').children(
          snoozing
            ? t(
                '{title} leaves the chat list until then, or until a new message.',
                { title: titleOf(model, picker.chatId) },
              )
            : sending
              ? t(
                  '{network} cannot schedule this, so the app sends it itself: it has to be running and connected at that time.',
                  {
                    network: networkName[networkOfChat(model, picker.chatId)],
                  },
                )
              : muting
                ? t('{title} is silent until then.', {
                    title: titleOf(model, picker.chatId),
                  })
                : picker.messageId === undefined
                  ? t('About {chat}. Kept on this device only.', {
                      chat: titleOf(model, picker.chatId),
                    })
                  : t('About a message in {chat}. Kept on this device only.', {
                      chat: titleOf(model, picker.chatId),
                    }),
        ),
        h.div.class('-mx-1 mb-2 flex flex-col').children(
          ...readyTimes(now).map(ready =>
            h.button
              .key(ready.label)
              .class(choiceClass)
              .attrs({ type: 'button', 'aria-label': ready.label })
              .on('click', Message.ChoseLater({ at: ready.at }))
              .children(
                h.span.children(ready.label),
                h.span
                  .class('text-[13px] text-tg-muted')
                  .children(capital(atLabel(ready.at, now))),
              ),
          ),
          snoozing
            ? h.button
                .key('message')
                .class(choiceClass)
                .attrs({ type: 'button' })
                .on('click', Message.ChoseLater({}))
                .children(t('Until a new message'))
            : null,
        ),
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
            .on('input', ({ value }) => Message.UpdatedLaterDate({ value })),
          h.input
            .class(timeField)
            .attrs({ type: 'time', 'aria-label': t('Time') })
            .value(picker.time)
            .on('input', ({ value }) => Message.UpdatedLaterTime({ value })),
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
          .class(DIALOG.actions)
          .children(
            h.button
              .class(DIALOG.button)
              .attrs({ type: 'button' })
              .on('click', Message.ClosedLaterPicker())
              .children(t('Cancel')),
            h.button
              .class(DIALOG.button)
              .attrs({ type: 'button' })
              .on('click', Message.ConfirmedLater())
              .children(
                snoozing
                  ? t('Snooze')
                  : sending
                    ? t('Send then')
                    : muting
                      ? t('Mute')
                      : t('Set reminder'),
              ),
          ),
      ),
  )
}

/** Over the chat list while a reminder is due: opens the list of them. */
export const dueRow = (model: Model, h: Html.H<Message>) => {
  const count = model.later.reminders.filter(reminder =>
    isDue(reminder, model.later.readAt),
  ).length
  const unsent = model.later.sends.filter(
    send => (send.problem ?? '') !== '',
  ).length
  if (unsent > 0) {
    return h.button
      .class(
        'tg-unsent mx-2 flex cursor-pointer items-center gap-3 rounded-tg-card border-0 bg-tg-hover px-3 py-2 text-left text-tg-text',
      )
      .attrs({ type: 'button' })
      .on('click', Message.ClickedLaterList())
      .children(
        h.span.class('flex text-tg-danger').children(timerIcon(h)),
        h.span
          .class('flex-1 text-[15px] font-medium')
          .children(
            unsent === 1
              ? t('A message was not sent')
              : tCount(
                  unsent,
                  '{count} message was not sent',
                  '{count} messages were not sent',
                ),
          ),
      )
  }
  return count === 0
    ? null
    : h.button
        .class(
          'tg-due mx-2 flex cursor-pointer items-center gap-3 rounded-tg-card border-0 bg-tg-hover px-3 py-2 text-left text-tg-text',
        )
        .attrs({
          type: 'button',
          'aria-label':
            count === 1
              ? t('Reminder due')
              : tCount(count, '{count} reminder due', '{count} reminders due'),
        })
        .on('click', Message.ClickedLaterList())
        .children(
          h.span.class('flex text-tg-primary').children(timerIcon(h)),
          h.span
            .class('flex-1 text-[15px] font-medium')
            .children(count === 1 ? t('Reminder due') : t('Reminders due')),
          h.span
            .class(
              'min-w-[1.4rem] rounded-tg-badge bg-tg-primary px-[0.4rem] text-center text-[12.5px] leading-[1.4rem] text-tg-primary-text',
            )
            .children(String(count)),
        )
}

const kept = (
  key: string,
  name: string,
  title: string,
  text: string,
  when: string,
  due: boolean,
  open: Message,
  end: { readonly label: string; readonly message: Message },
  h: Html.H<Message>,
  opens = 'Open',
) =>
  h.li
    .key(key)
    .class(
      'tg-later flex flex-col gap-0.5 rounded-tg-card bg-tg-hover px-3 py-2',
    )
    .attrs({ 'aria-label': name })
    .children(
      h.div
        .class(
          `text-[13px] font-medium ${due ? 'text-tg-danger' : 'text-tg-primary'}`,
        )
        .children(when),
      h.div.class('truncate text-[15px] font-medium').children(title),
      text === ''
        ? null
        : h.div
            .class(
              'line-clamp-2 text-[14px] text-tg-muted [overflow-wrap:anywhere]',
            )
            .children(text),
      h.div
        .class('-mx-2 flex justify-end gap-0.5')
        .children(
          h.button
            .class(rowButton)
            .attrs({ type: 'button' })
            .on('click', open)
            .children(opens),
          h.button
            .class(rowButton)
            .attrs({ type: 'button' })
            .on('click', end.message)
            .children(end.label),
        ),
    )

const listClass = 'm-0 flex list-none flex-col gap-1 p-0'
const headingClass = 'm-0 mt-2 mb-1 text-[14px] font-semibold text-tg-muted'

/** The reminders, due ones first, and the snoozed chats. */
export const laterList = (model: Model, h: Html.H<Message>) => {
  if (!model.later.listOpen) {
    return null
  }
  const now = new Date()
  const { reminders, snoozes, sends, readAt } = model.later
  return h.div.class(DIALOG.backdrop).children(
    h.div
      .class(DIALOG.form)
      .attrs({
        role: 'dialog',
        'aria-modal': 'true',
        'aria-label': t('Reminders and snoozed chats'),
      })
      .children(
        h.div
          .class(DIALOG.head)
          .children(
            h.h2.class(DIALOG.title).children(t('Reminders and snoozed chats')),
            closeButton(t('Close'), Message.ClosedLaterList(), h),
          ),
        h.div.class('overflow-y-auto').children(
          h.h3.class(headingClass).children(t('Reminders')),
          reminders.length === 0
            ? emptyState(
                {
                  icon: timerIcon(h),
                  title: t(
                    'None. Choose Remind me in the menu of a message or a chat.',
                  ),
                  key: 'no-reminders',
                  small: true,
                },
                h,
              )
            : h.ul
                .class(listClass)
                .attr('aria-label', t('Reminders'))
                .children(
                  ...reminders.map(reminder => {
                    const due = isDue(reminder, readAt)
                    const when = atLabel(reminder.at, now)
                    return kept(
                      reminder.id,
                      `Reminder: ${reminder.title}`,
                      reminder.title,
                      reminder.text,
                      due ? t('Due {when}', { when }) : capital(when),
                      due,
                      Message.ClickedReminder({ id: reminder.id }),
                      {
                        label: due ? t('Done') : t('Cancel reminder'),
                        message: Message.ClickedForgetReminder({
                          id: reminder.id,
                        }),
                      },
                      h,
                    )
                  }),
                ),
          sends.length === 0
            ? null
            : h.div.key('sends').children(
                h.h3.class(headingClass).children(t('Messages to send')),
                h.ul
                  .class(listClass)
                  .attr('aria-label', t('Messages to send'))
                  .children(
                    ...sends.map(send => {
                      const problem = send.problem ?? ''
                      return kept(
                        send.id,
                        t('To send: {chat}', { chat: send.title }),
                        send.title,
                        send.text,
                        problem !== ''
                          ? problem
                          : send.tried
                            ? t('Being sent')
                            : t('{when}, if the app is running', {
                                when: capital(atLabel(send.at, now)),
                              }),
                        problem !== '',
                        Message.ClickedSendNow({ id: send.id }),
                        {
                          label: t('Delete'),
                          message: Message.ClickedDropSend({ id: send.id }),
                        },
                        h,
                        t('Send now'),
                      )
                    }),
                  ),
              ),
          h.h3.class(headingClass).children(t('Snoozed chats')),
          snoozes.length === 0
            ? emptyState(
                {
                  icon: moonIcon(h),
                  title: t('None. Choose Snooze in the menu of a chat.'),
                  key: 'no-snoozes',
                  small: true,
                },
                h,
              )
            : h.ul
                .class(listClass)
                .attr('aria-label', t('Snoozed chats'))
                .children(
                  ...snoozes.map(snooze =>
                    kept(
                      snooze.chatId,
                      t('Snoozed: {chat}', { chat: snooze.title }),
                      snooze.title,
                      '',
                      snooze.until === undefined
                        ? t('Until a new message')
                        : t('Until {at}, or a new message', {
                            at: atLabel(snooze.until, now),
                          }),
                      false,
                      Message.ClickedSnoozedChat({ chatId: snooze.chatId }),
                      {
                        label: t('Unsnooze'),
                        message: Message.ClickedUnsnooze({
                          chatId: snooze.chatId,
                        }),
                      },
                      h,
                    ),
                  ),
                ),
        ),
      ),
  )
}

/** The desktop app: the notifications it shows. */
export const desktopNotices = (model: Model, h: Html.H<Message>) =>
  isDesktopApp(model)
    ? settingsGroup(
        {
          key: 'notices',
          hint: t(
            'Shows new messages, but not those of muted and snoozed chats or of the chat you are reading.',
          ),
        },
        switchRow(
          null,
          t('Notifications'),
          '',
          model.settings.notices !== false,
          Message.ToggledNotices(),
          h,
        ),
        h,
      )
    : null

const isDesktopApp = (model: Model): boolean =>
  model.inApp && !model.androidApp && Option.isSome(model.later.desktop)

/** The desktop app: closing to the tray, open at login. */
export const desktopSection = (model: Model, h: Html.H<Message>) => {
  const settings = Option.getOrUndefined(model.later.desktop)
  return settings === undefined || !isDesktopApp(model)
    ? null
    : settingsGroup(
        {
          title: t('This computer'),
          hint: settings.tray
            ? t(
                'Closing the window hides it; the tray icon opens it again, or quits.',
              )
            : t(
                'This desktop shows no tray icons, so closing the window quits.',
              ),
        },
        [
          switchRow(
            null,
            t('Keep running when closed'),
            '',
            settings.closeToTray,
            Message.ToggledCloseToTray(),
            h,
          ),
          switchRow(
            null,
            t('Open at login'),
            '',
            settings.openAtLogin,
            Message.ToggledOpenAtLogin(),
            h,
          ),
        ],
        h,
      )
}
