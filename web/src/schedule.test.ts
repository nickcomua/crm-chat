import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Locator, Story } from 'effect/ui/testing'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'

import { type ChatLine, LiveEvent, Presence, type StoredFace } from './chatFace'
import { EmojiField } from './emojiField'
import { initialExtras } from './extrasSchema'
import { SwipeGestures } from './gestures'
import {
  App,
  Message,
  type Model,
  SaveDraft,
  SendMessage,
  initialModel,
} from './main'
import { RecordButton } from './recordButton'
import {
  DeleteScheduled,
  LoadScheduled,
  Reschedule,
  offersWhenOnline,
  scheduledText,
  sendOrder,
} from './schedule'
import {
  Schedule,
  atLabel,
  defaultSchedule,
  scheduleLabel,
  scheduleProblem,
  scheduledUnix,
  sendAtLabel,
  sendOptionsArg,
} from './sendOptions'
import { lineFrom, showable } from './telegram'
import { WatchThread } from './threadWatch'

const quiet = Message.CompletedQuietly()

// Saturday, December 12, 2026, 10:20 local time.
const NOW = new Date(2026, 11, 12, 10, 20)
const unixAt = (date: Date) => Math.floor(date.getTime() / 1000)

beforeEach(() => {
  vi.useFakeTimers({ toFake: ['Date'] })
  vi.setSystemTime(NOW)
})
afterEach(() => {
  vi.useRealTimers()
})

const line = (id: string, text: string, extra: Partial<ChatLine> = {}) =>
  ({
    id,
    text,
    mine: true,
    time: '12:00',
    date: 1_700_000_000,
    ...extra,
  }) satisfies ChatLine

const face = (id: string, extra: Partial<StoredFace> = {}): StoredFace => ({
  id,
  time: '12:00',
  preview: 'hi',
  unread: 0,
  receipt: 'none',
  lines: [],
  ...extra,
})

const account = {
  id: 'a',
  title: 'Me',
  network: 'telegram',
  chats: [
    { id: 'a:1', title: 'Ann', kind: 'Dialog' },
    { id: 'a:2', title: 'Team', kind: 'Group' },
  ],
} satisfies typeof import('./telegram').Account.Type

/** Ann's chat open with one message, `draft` typed. */
const openAnn = (draft = '', extra: Partial<StoredFace> = {}): Model =>
  UiStruct.evolve(initialModel, {
    login: { _tag: 'Closed' },
    accounts: [account],
    selectedAccountId: 'a',
    connection: { a: 'Ready' },
    maybeOpenChatId: Option.some('a:1'),
    draft,
    presence: { 'a:1': Presence.Offline({ wasOnline: unixAt(NOW) - 600 }) },
    // No effects to send with, already asked for (effects.ts).
    extras: { ...initialExtras, offered: { a: [] } },
    faces: [
      face('a:1', {
        history: 'Loaded',
        lines: [line('1048576', 'Hello', { mine: false })],
        ...extra,
      }),
      face('a:2'),
    ],
  })

const pendingArgs = (
  s: {
    readonly pending: ReadonlyArray<{
      readonly command: { readonly name: string; readonly args: unknown }
    }>
  },
  name: string,
) =>
  s.pending
    .filter(item => item.command.name === name)
    .map(item => Object(item.command.args))

const tomorrowNine = unixAt(new Date(2026, 11, 13, 9, 0))

test('times read as Telegram says them', () => {
  expect(defaultSchedule(NOW)).toEqual({ date: '2026-12-12', time: '11:00' })
  expect(defaultSchedule(new Date(2026, 11, 12, 10, 55))).toEqual({
    date: '2026-12-12',
    time: '12:00',
  })
  expect(defaultSchedule(new Date(2026, 11, 31, 23, 55))).toEqual({
    date: '2027-01-01',
    time: '01:00',
  })
  expect(scheduledUnix('2026-12-13', '09:00')).toBe(tomorrowNine)
  expect(scheduledUnix('', '09:00')).toBeUndefined()
  expect(scheduleProblem(undefined, NOW)).toBe('Choose a date and a time')
  expect(scheduleProblem(unixAt(NOW) - 60, NOW)).toBe(
    'Choose a time in the future',
  )
  expect(scheduleProblem(unixAt(NOW) + 400 * 86_400, NOW)).toBe(
    'Choose a time within a year',
  )
  expect(scheduleProblem(tomorrowNine, NOW)).toBe('')
  expect(atLabel(unixAt(NOW) + 3600, NOW)).toBe('today at 11:20')
  expect(sendAtLabel(tomorrowNine, NOW)).toBe('Send tomorrow at 09:00')
  expect(
    scheduleLabel(
      Schedule.At({ date: unixAt(new Date(2026, 11, 20, 18, 5)) }),
      NOW,
    ),
  ).toBe('On December 20 at 18:05')
  expect(scheduleLabel(Schedule.WhenOnline(), NOW)).toBe('When online')
})

test('send options reach the client as its SendOptions reads them', () => {
  expect(sendOptionsArg({ silent: true })).toEqual({ silent: true })
  expect(sendOptionsArg({ schedule: Schedule.At({ date: 5 }) })).toEqual({
    silent: false,
    schedule: { _tag: 'At', date: 5 },
  })
  expect(sendOptionsArg({ schedule: Schedule.WhenOnline() })).toEqual({
    silent: false,
    schedule: { _tag: 'WhenOnline' },
  })
})

test('a scheduled message never shows in the thread', () => {
  const scheduled = lineFrom({
    id: '9',
    text: 'later',
    outgoing: true,
    date: 1,
    scheduled: { _tag: 'At', date: tomorrowNine },
  })
  expect(scheduled.scheduled).toEqual({ _tag: 'At', date: tomorrowNine })
  expect(showable(scheduled)).toBe(false)
  expect(showable(line('10', 'now'))).toBe(true)
})

test('scheduled messages list in the order they go out', () => {
  const at = (id: string, date: number) =>
    line(id, id, { scheduled: Schedule.At({ date }) })
  expect(
    sendOrder([
      line('4', '4', { scheduled: Schedule.WhenOnline() }),
      at('3', 20),
      at('2', 10),
      at('1', 20),
    ]).map(known => known.id),
  ).toEqual(['2', '1', '3', '4'])
  expect(
    scheduledText(
      line('5', '', {
        media: {
          kind: 'photo',
          fileId: 1,
          width: 1,
          height: 1,
          duration: 0,
          name: '',
          mime: 'image/jpeg',
          size: 1,
          caption: '',
          secret: false,
          spoiler: false,
        },
      }),
    ),
  ).toBe('Photo')
})

test('"Send when online" is offered where Telegram knows when the user is online', () => {
  expect(offersWhenOnline(openAnn('hi'), 'a:1')).toBe(true)
  expect(
    offersWhenOnline(
      UiStruct.evolve(openAnn('hi'), {
        presence: { 'a:1': Presence.Recently() },
      }),
      'a:1',
    ),
  ).toBe(false)
  expect(offersWhenOnline(openAnn('hi'), 'a:2')).toBe(false)
})

test('Send without sound sends the text with notifications off', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(openAnn('quiet one')).send(
      Message.OpenedSendMenu({ x: 300, y: 500 }),
    )
    expect(s.model.schedule.menu).toEqual(
      Option.some({ chatId: 'a:1', x: 300, y: 500 }),
    )
    s.send(Message.ClickedSendSilently())
    expect(pendingArgs(s, 'SendMessage')).toEqual([
      {
        accountId: 'a',
        chatId: 'a:1',
        text: 'quiet one',
        fixture: false,
        options: { silent: true },
      },
    ])
    expect(s.model.draft).toBe('')
    expect(Option.isNone(s.model.schedule.menu)).toBe(true)
    s.resolve(
      SendMessage,
      Message.SentMessage({
        id: 'a:1',
        line: line('2097152', 'quiet one', { sending: true }),
      }),
    )
    // A silent message shows as any other.
    expect(
      s.model.faces[0]?.lines.some(known => known.text === 'quiet one'),
    ).toBe(true)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the Send menu needs text to send, and is not offered for an edit', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(openAnn('')).send(Message.OpenedSendMenu({ x: 1, y: 1 }))
    expect(Option.isNone(s.model.schedule.menu)).toBe(true)
    s.given(
      UiStruct.evolve(openAnn('fixed'), {
        editing: Option.some({ chatId: 'a:1', messageId: '1048576' }),
      }),
    ).send(Message.OpenedSendMenu({ x: 1, y: 1 }))
    expect(Option.isNone(s.model.schedule.menu)).toBe(true)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('Schedule message picks a time, and the message waits in the scheduled list', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(openAnn('see you'))
      .send(Message.OpenedSendMenu({ x: 300, y: 500 }))
      .send(Message.ClickedScheduleMessage())
    expect(Option.getOrUndefined(s.model.schedule.picker)).toEqual({
      chatId: 'a:1',
      date: '2026-12-12',
      time: '11:00',
      error: '',
    })
    // In the past: refused, nothing sent.
    s.send(Message.UpdatedScheduleTime({ value: '09:00' })).send(
      Message.ConfirmedSchedule(),
    )
    expect(Option.getOrUndefined(s.model.schedule.picker)?.error).toBe(
      'Choose a time in the future',
    )
    expect(pendingArgs(s, 'SendMessage')).toEqual([])
    s.send(Message.UpdatedScheduleDate({ value: '2026-12-13' })).send(
      Message.ConfirmedSchedule(),
    )
    expect(pendingArgs(s, 'SendMessage')).toEqual([
      {
        accountId: 'a',
        chatId: 'a:1',
        text: 'see you',
        fixture: false,
        options: { schedule: { _tag: 'At', date: tomorrowNine } },
      },
    ])
    expect(Option.isNone(s.model.schedule.picker)).toBe(true)
    s.resolve(
      SendMessage,
      Message.SentMessage({
        id: 'a:1',
        line: line('-1', 'see you', {
          sending: true,
          scheduled: Schedule.At({ date: tomorrowNine }),
        }),
      }),
    )
    // Not in the thread; the chat has scheduled messages now.
    const ann = s.model.faces.find(known => known.id === 'a:1')
    expect(ann?.lines.map(known => known.text)).toEqual(['Hello'])
    expect(ann?.scheduled).toBe(true)
    expect(s.model.notice).toBe('Message scheduled tomorrow at 09:00')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('Send when online schedules it for when the user is online', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    // The network has it as the draft: that goes at once (closing.feature).
    s.given(openAnn('ping', { draft: 'ping' }))
      .send(Message.OpenedSendMenu({ x: 300, y: 500 }))
      .send(Message.ClickedSendWhenOnline())
    expect(pendingArgs(s, 'SendMessage')).toMatchObject([
      { text: 'ping', options: { schedule: { _tag: 'WhenOnline' } } },
    ])
    expect(pendingArgs(s, 'SaveDraft')).toEqual([
      { accountId: 'a', chatId: 'a:1', text: '' },
    ])
    s.resolve(SaveDraft, Message.CompletedSaveDraft())
    s.resolve(
      SendMessage,
      Message.SentMessage({
        id: 'a:1',
        line: line('-2', 'ping', { scheduled: Schedule.WhenOnline() }),
      }),
    )
    expect(s.model.notice).toBe(
      'The message will be sent when the user is online',
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the scheduled list loads, sends now, reschedules and deletes', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const at = Schedule.At({ date: tomorrowNine })
    s.given(openAnn('', { scheduled: true })).send(
      Message.ClickedScheduledMessages(),
    )
    expect(pendingArgs(s, 'LoadScheduled')).toEqual([
      { accountId: 'a', chatId: 'a:1' },
    ])
    s.resolve(
      LoadScheduled,
      Message.LoadedScheduled({
        chatId: 'a:1',
        lines: [
          line('30', 'third', { scheduled: Schedule.WhenOnline() }),
          line('20', 'second', {
            scheduled: Schedule.At({ date: tomorrowNine + 60 }),
          }),
          line('10', 'first', { scheduled: at }),
        ],
      }),
    )
    const listed = () =>
      Option.getOrUndefined(s.model.schedule.list)?.lines.map(
        known => known.text,
      )
    expect(listed()).toEqual(['first', 'second', 'third'])
    // Send now: it leaves the list; Telegram brings it to the thread.
    s.send(Message.ClickedSendScheduledNow({ chatId: 'a:1', messageId: '10' }))
    expect(pendingArgs(s, 'Reschedule')).toEqual([
      { accountId: 'a', chatId: 'a:1', messageId: '10' },
    ])
    expect(listed()).toEqual(['second', 'third'])
    s.resolve(Reschedule, quiet)
    // Reschedule: the picker starts at its time, and it moves.
    s.send(
      Message.ClickedRescheduleScheduled({ chatId: 'a:1', messageId: '20' }),
    )
    expect(Option.getOrUndefined(s.model.schedule.picker)).toEqual({
      chatId: 'a:1',
      messageId: '20',
      date: '2026-12-13',
      time: '09:01',
      error: '',
    })
    s.send(Message.UpdatedScheduleTime({ value: '08:00' })).send(
      Message.ConfirmedSchedule(),
    )
    expect(pendingArgs(s, 'Reschedule')).toEqual([
      {
        accountId: 'a',
        chatId: 'a:1',
        messageId: '20',
        schedule: { _tag: 'At', date: tomorrowNine - 3600 },
      },
    ])
    s.resolve(Reschedule, quiet)
    s.send(Message.ClickedDeleteScheduled({ chatId: 'a:1', messageId: '30' }))
    expect(pendingArgs(s, 'DeleteScheduled')).toEqual([
      { accountId: 'a', chatId: 'a:1', messageId: '30' },
    ])
    expect(listed()).toEqual(['second'])
    // Refused: the list shows what Telegram has again.
    s.resolve(
      DeleteScheduled,
      Message.FailedScheduledChange({ chatId: 'a:1', error: 'offline' }),
    )
    expect(s.model.error).toBe('offline')
    expect(pendingArgs(s, 'LoadScheduled')).toHaveLength(1)
    s.resolve(
      LoadScheduled,
      Message.LoadedScheduled({ chatId: 'a:1', lines: [] }),
    )
    expect(s.model.faces.find(known => known.id === 'a:1')?.scheduled).toBe(
      false,
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('live: a scheduled message joins the list, never the thread, and leaves it when sent', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(
      UiStruct.evolve(openAnn(), {
        schedule: {
          menu: Option.none(),
          picker: Option.none(),
          list: Option.some({
            chatId: 'a:1',
            status: 'Loaded' as const,
            lines: [],
          }),
        },
      }),
    )
    const scheduled = line('16777220', 'later', {
      scheduled: Schedule.At({ date: tomorrowNine }),
    })
    s.send(
      Message.ReceivedLive({
        accountId: 'a',
        events: [
          LiveEvent.NewLine({ chatId: 'a:1', line: scheduled }),
          LiveEvent.Sent({
            chatId: 'a:1',
            oldId: '16777220',
            line: { ...scheduled, id: '33554436' },
          }),
        ],
      }),
    )
    const ann = () => s.model.faces.find(known => known.id === 'a:1')
    expect(ann()?.lines.map(known => known.text)).toEqual(['Hello'])
    expect(ann()?.scheduled).toBe(true)
    expect(
      Option.getOrUndefined(s.model.schedule.list)?.lines.map(
        known => known.id,
      ),
    ).toEqual(['33554436'])
    // At its time Telegram deletes the scheduled copy and sends it.
    s.send(
      Message.ReceivedLive({
        accountId: 'a',
        events: [
          LiveEvent.Deleted({ chatId: 'a:1', messageIds: ['33554436'] }),
          LiveEvent.NewLine({
            chatId: 'a:1',
            line: line('2097152', 'later'),
          }),
        ],
      }),
    )
    expect(Option.getOrUndefined(s.model.schedule.list)?.lines).toEqual([])
    expect(ann()?.lines.map(known => known.text)).toEqual(['Hello', 'later'])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a right click on Send opens its menu; the header shows Scheduled messages', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(openAnn('hello', { scheduled: true }))
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(EmojiField({ text: 'hello' }))
      .fire(HtmlLocator.role('button', { name: 'Send' }), 'contextmenu', {
        x: 300,
        y: 500,
      })
      .expect(HtmlLocator.role('menu', { name: 'Send options' }))
      .toExist()
      .expect(HtmlLocator.role('menuitem', { name: 'Send without sound' }))
      .toExist()
      .expect(HtmlLocator.role('menuitem', { name: 'Send when online' }))
      .toExist()
      .click(HtmlLocator.role('menuitem', { name: 'Schedule message' }))
      .expect(HtmlLocator.role('dialog', { name: 'Schedule message' }))
      .toHaveText(/Send today at 11:00/)
      .click(
        Locator.inside(
          HtmlLocator.role('dialog', { name: 'Schedule message' }),
          HtmlLocator.role('button', { name: 'Cancel' }),
        ),
      )
      .expect(HtmlLocator.role('dialog', { name: 'Schedule message' }))
      .toBeAbsent()
      .click(HtmlLocator.role('button', { name: 'Scheduled messages' }))
      .expect(HtmlLocator.role('dialog', { name: 'Scheduled messages' }))
      .toHaveText(/Loading scheduled messages/)
      .resolve(
        LoadScheduled,
        Message.LoadedScheduled({
          chatId: 'a:1',
          lines: [
            line('16777220', 'later', {
              scheduled: Schedule.At({ date: tomorrowNine }),
            }),
          ],
        }),
      )
      .expect(
        HtmlLocator.role('listitem', { name: 'Scheduled message: later' }),
      )
      .toHaveText(/Tomorrow at 09:00/)
      .click(HtmlLocator.role('button', { name: 'Send now' }))
    expect(pendingArgs(s, 'Reschedule')).toEqual([
      { accountId: 'a', chatId: 'a:1', messageId: '16777220' },
    ])
    s.resolve(Reschedule, quiet)
      .expect(HtmlLocator.role('dialog', { name: 'Scheduled messages' }))
      .toHaveText(/No scheduled messages here yet/)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a group offers no Send when online', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(openAnn('hello'), {
        maybeOpenChatId: Option.some('a:2'),
      }),
    )
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(EmojiField({ text: 'hello' }))
      .fire(HtmlLocator.role('button', { name: 'Send' }), 'contextmenu', {
        x: 300,
        y: 500,
      })
      .expect(HtmlLocator.role('menuitem', { name: 'Schedule message' }))
      .toExist()
      .expect(HtmlLocator.role('menuitem', { name: 'Send when online' }))
      .toBeAbsent()
      .expect(HtmlLocator.role('button', { name: 'Scheduled messages' }))
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})

// RecordButton is mounted while the draft is empty.
test('with nothing typed the record button shows, and no Send menu', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(openAnn(''))
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(HtmlLocator.role('button', { name: 'Send' }))
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})
