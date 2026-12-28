import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'

// First, as in the app: later.ts and main.ts import each other.
import './main'
import { LiveEvent, type StoredFace } from './chatFace'
import { TakeNotifiedChat } from './commands'
import {
  ChangeLater,
  LoadLater,
  SetDesktopSettings,
  arrivals,
  newestOf,
  nextTime,
  readyTimes,
  sendsLater,
} from './later'
import { type Reminder, type Snooze, initialLater } from './laterState'
import {
  App,
  BeginLogin,
  LoadPresence,
  MarkRead,
  Message,
  type Model,
  Restore,
  backMessage,
  initialModel,
} from './main'
import { settleStartLoads } from './startLoads'

// Saturday, December 12, 2026, 10:20 local time.
const NOW = new Date(2026, 11, 12, 10, 20)
const unixAt = (date: Date) => Math.floor(date.getTime() / 1000)
const now = unixAt(NOW)

beforeEach(() => {
  vi.useFakeTimers({ toFake: ['Date'] })
  vi.setSystemTime(NOW)
})
afterEach(() => {
  vi.useRealTimers()
})

const face = (id: string, extra: Partial<StoredFace> = {}): StoredFace => ({
  id,
  time: '09:00',
  preview: 'hi',
  unread: 0,
  receipt: 'none',
  lines: [],
  date: now - 1000,
  ...extra,
})

const reminder = (extra: Partial<Reminder> = {}): Reminder => ({
  id: 'r1',
  account: 'a',
  chatId: 'a:1',
  title: 'Ann',
  text: 'call me',
  at: now + 3600,
  fired: false,
  ...extra,
})

const snooze = (extra: Partial<Snooze> = {}): Snooze => ({
  account: 'a',
  chatId: 'a:1',
  title: 'Ann',
  newest: now - 1000,
  ...extra,
})

const base: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [
    {
      id: 'a',
      title: 'Me',
      network: 'whatsapp',
      chats: [
        { id: 'a:1', title: 'Ann', kind: 'Dialog' },
        { id: 'a:2', title: 'Bob', kind: 'Dialog' },
      ],
    },
  ],
  selectedAccountId: 'a',
  faces: [
    face('a:1', {
      unread: 2,
      history: 'Loaded',
      lines: [
        { id: 'm1', text: 'call me', mine: false, time: '09:00', date: now },
      ],
    }),
    face('a:2'),
  ],
})

const withLater = (later: Partial<Model['later']>): Model =>
  UiStruct.evolve(base, {
    later: { ...initialLater, readAt: now, ...later },
  })

const quiet = Message.CompletedQuietly()
const nothing = Message.LoadedLater({
  later: { reminders: [], snoozes: [] },
  now,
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

test('the ready times, and "This evening" only while it is ahead', () => {
  const times = (at: Date) => readyTimes(at).map(ready => ready.label)
  expect(readyTimes(NOW).map(ready => ready.at)).toEqual([
    now + 3600,
    unixAt(new Date(2026, 11, 12, 18)),
    unixAt(new Date(2026, 11, 13, 9)),
    unixAt(new Date(2026, 11, 14, 9)),
  ])
  expect(times(new Date(2026, 11, 12, 17, 0))).not.toContain('This evening')
  // From a Monday: the Monday after.
  expect(readyTimes(new Date(2026, 11, 14, 8)).at(-1)?.at).toBe(
    unixAt(new Date(2026, 11, 21, 9)),
  )
})

test('the next time is the soonest still ahead of the last look', () => {
  const later = {
    ...initialLater,
    readAt: now,
    reminders: [reminder({ at: now - 5 }), reminder({ at: now + 50 })],
    snoozes: [snooze({ until: now + 20 }), snooze()],
  }
  expect(nextTime(later)).toBe(now + 20)
  expect(nextTime(initialLater)).toBeUndefined()
})

test("only someone else's newer message brings a snoozed chat back", () => {
  const one = [snooze()]
  expect(arrivals(one, [face('a:1')])).toEqual([])
  expect(arrivals(one, [face('a:1', { date: now })])).toEqual([
    { chatId: 'a:1', date: now },
  ])
  // Our own message, sent from another device.
  expect(arrivals(one, [face('a:1', { date: now, receipt: 'sent' })])).toEqual(
    [],
  )
  const line = (mine: boolean) =>
    LiveEvent.NewLine({
      chatId: 'a:1',
      line: { id: 'm2', text: 'x', mine, time: '10:20', date: now },
    })
  expect(arrivals(one, [], [line(false)])).toHaveLength(1)
  expect(arrivals(one, [], [line(true)])).toHaveLength(0)
  expect(newestOf(base.faces, 'a:1', 5)).toBe(now)
  expect(newestOf([], 'a:1', 5)).toBe(5)
})

test('a chat is snoozed from its menu until a new message, on any network', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(base, {
        chatMenu: () => Option.some({ chatId: 'a:1', x: 10, y: 10 }),
      }),
    )
      .click(HtmlLocator.role('menuitem', { name: 'Snooze' }))
      .expect(HtmlLocator.role('dialog', { name: 'Snooze chat' }))
      .toExist()
      .click(HtmlLocator.role('button', { name: 'Until a new message' }))
    expect(pendingArgs(s, 'ChangeLater')).toEqual([
      {
        change: {
          _tag: 'Snooze',
          account: 'a',
          chatId: 'a:1',
          title: 'Ann',
          newest: now,
        },
      },
    ])
    s.resolve(
      ChangeLater,
      Message.LoadedLater({
        later: { reminders: [], snoozes: [snooze({ newest: now })] },
        now,
      }),
    )
      .expect(HtmlLocator.role('listitem'))
      .toHaveCount(1)
      .expect(HtmlLocator.role('listitem'))
      .toHaveText(/Bob/)
      // A search finds it all the same.
      .given(model => UiStruct.evolve(model, { query: () => 'ann' }))
      .expect(HtmlLocator.role('listitem'))
      .toHaveText(/Ann/)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a snoozed chat is off the list from its first drawing after a start', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.resolve(
      Restore,
      Message.CompletedRestore({
        accounts: base.accounts,
        faces: base.faces,
        snoozes: [snooze()],
      }),
    )
    s.resolve(TakeNotifiedChat, quiet)
    settleStartLoads(s)
    // The reminders are not read yet; the list is drawn already.
    expect(s.model.later.readAt).toBe(0)
    expect(s.model.later.snoozes).toEqual([snooze()])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a new message brings the chat back at once', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(withLater({ snoozes: [snooze()] })).send(
      Message.ReceivedLive({
        accountId: 'a',
        events: [
          LiveEvent.NewLine({
            chatId: 'a:1',
            line: {
              id: 'm2',
              text: 'x',
              mine: false,
              time: '10:21',
              date: now + 60,
            },
          }),
        ],
      }),
    )
    expect(s.model.later.snoozes).toEqual([])
    expect(pendingArgs(s, 'ChangeLater')).toEqual([
      { change: { _tag: 'Arrived', chatId: 'a:1', date: now + 60 } },
    ])
    s.resolve(
      ChangeLater,
      Message.LoadedLater({ later: { reminders: [], snoozes: [] }, now }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a snooze whose time came says the chat is back', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(withLater({ snoozes: [snooze({ until: now + 10 })] }))
      .send(Message.LaterCame())
      .resolve(
        LoadLater,
        Message.LoadedLater({
          later: { reminders: [], snoozes: [] },
          now: now + 10,
        }),
      )
    expect(s.model.notice).toBe('Ann is back in your chats')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a reminder of a message keeps its line and its time', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(base)
      .send(Message.ClickedRemind({ chatId: 'a:1', messageId: 'm1' }))
      .send(Message.UpdatedLaterDate({ value: '2026-12-11' }))
      .send(Message.ConfirmedLater())
    expect(Option.getOrUndefined(s.model.later.picker)?.error).toBe(
      'Choose a time in the future',
    )
    s.send(Message.UpdatedLaterDate({ value: '2026-12-13' }))
      .send(Message.UpdatedLaterTime({ value: '09:00' }))
      .send(Message.ConfirmedLater())
    expect(pendingArgs(s, 'ChangeLater')).toEqual([
      {
        change: {
          _tag: 'Remind',
          account: 'a',
          chatId: 'a:1',
          messageId: 'm1',
          title: 'Ann',
          text: 'call me',
          at: unixAt(new Date(2026, 11, 13, 9)),
        },
      },
    ])
    expect(s.model.notice).toBe('Reminder set for tomorrow at 09:00')
    s.resolve(
      ChangeLater,
      Message.LoadedLater({
        later: { reminders: [reminder()], snoozes: [] },
        now,
      }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('where messages delete themselves the reminder keeps no text', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(
      UiStruct.evolve(base, {
        faces: faces => faces.map(known => ({ ...known, autoDelete: 86_400 })),
      }),
    )
      .send(Message.ClickedRemind({ chatId: 'a:1', messageId: 'm1' }))
      .send(Message.ChoseLater({ at: now + 3600 }))
    expect(pendingArgs(s, 'ChangeLater')).toMatchObject([
      { change: { _tag: 'Remind', text: '' } },
    ])
    s.resolve(
      ChangeLater,
      Message.LoadedLater({ later: { reminders: [], snoozes: [] }, now }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a due reminder shows over the list; opening it goes to its message and ends it', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      withLater({
        reminders: [
          reminder({ messageId: 'm1', at: now - 60, fired: true }),
          reminder({ id: 'r2', title: 'Bob', chatId: 'a:2' }),
        ],
      }),
    )
      .click(HtmlLocator.role('button', { name: 'Reminder due' }))
      .expect(HtmlLocator.role('listitem', { name: 'Reminder: Ann' }))
      .toHaveText(/Due today at 10:19/)
      .expect(HtmlLocator.role('listitem', { name: 'Reminder: Bob' }))
      .toHaveText(/Today at 11:20/)
  }).pipe(Effect.scoped, Effect.runSync)
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(
      withLater({
        reminders: [reminder({ messageId: 'm1', at: now - 60, fired: true })],
      }),
    ).send(Message.ClickedReminder({ id: 'r1' }))
    expect(s.model.later.listOpen).toBe(false)
    expect(Option.getOrUndefined(s.model.maybeOpenChatId)).toBe('a:1')
    expect(Option.getOrUndefined(s.model.jump)?.messageId).toBe('m1')
    expect(pendingArgs(s, 'ChangeLater')).toEqual([
      { change: { _tag: 'Forget', id: 'r1' } },
    ])
    s.resolve(LoadPresence, quiet)
      .resolve(MarkRead, quiet)
      .resolve(ChangeLater, nothing)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a clicked notification waits until the reminders are read', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(base).send(Message.ClickedReminder({ id: 'r1' }))
    expect(Option.isNone(s.model.maybeOpenChatId)).toBe(true)
    s.send(
      Message.LoadedLater({
        later: { reminders: [reminder({ fired: true })], snoozes: [] },
        now,
      }),
    )
    expect(Option.getOrUndefined(s.model.maybeOpenChatId)).toBe('a:1')
    expect(pendingArgs(s, 'ChangeLater')).toEqual([
      { change: { _tag: 'Forget', id: 'r1' } },
    ])
    s.resolve(LoadPresence, quiet)
      .resolve(MarkRead, quiet)
      .resolve(ChangeLater, nothing)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('logging out forgets what the account had put off', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(withLater({ snoozes: [snooze()] })).send(
      Message.LoggedOut({ accountId: 'a' }),
    )
    expect(pendingArgs(s, 'ChangeLater')).toEqual([
      { change: { _tag: 'LoggedOut', account: 'a' } },
    ])
    s.resolve(ChangeLater, nothing).resolve(
      BeginLogin,
      Message.FailedAuthenticate({ error: 'offline', sourceId: '' }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('Back closes the picker, then the list', () => {
  const open = withLater({
    listOpen: true,
    picker: Option.some({
      kind: 'Remind',
      chatId: 'a:1',
      date: '',
      time: '',
      error: '',
    }),
  })
  expect(Option.getOrUndefined(backMessage(open))?._tag).toBe(
    'ClosedLaterPicker',
  )
  expect(
    Option.getOrUndefined(backMessage(withLater({ listOpen: true })))?._tag,
  ).toBe('ClosedLaterList')
})

test("the desktop's settings show in the desktop app alone", () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    const desktop = UiStruct.evolve(
      withLater({
        desktop: Option.some({
          closeToTray: true,
          openAtLogin: false,
          tray: false,
        }),
      }),
      { settingsOpen: true, settingsTab: 'Notifications', inApp: true },
    )
    s.given(desktop)
      .expect(HtmlLocator.role('region', { name: 'This computer' }))
      .toHaveText(/no tray icons, so closing the window quits/)
      .click(HtmlLocator.role('switch', { name: 'Open at login' }))
    expect(pendingArgs(s, 'SetDesktopSettings')).toEqual([
      { closeToTray: true, openAtLogin: true },
    ])
    s.resolve(
      SetDesktopSettings,
      Message.LoadedDesktopSettings({
        settings: { closeToTray: true, openAtLogin: true, tray: false },
      }),
    )
    s.given(UiStruct.evolve(desktop, { androidApp: true }))
      .expect(HtmlLocator.role('switch', { name: 'Open at login' }))
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})

const waiting = {
  id: 's1',
  network: 'whatsapp',
  account: 'a',
  chatId: 'a:1',
  title: 'Ann',
  text: 'happy birthday',
  at: now + 3600,
  tried: false,
}

test('"Send later" is for the apps, where the network schedules nothing', () => {
  const writing = (extra: Partial<Model>): Model => ({
    ...base,
    maybeOpenChatId: Option.some('a:1'),
    inApp: true,
    ...extra,
  })
  expect(sendsLater(writing({}), 'a:1')).toBe(true)
  // A browser's page sends nothing once it is closed.
  expect(sendsLater(writing({ inApp: false }), 'a:1')).toBe(false)
  const telegram = writing({
    accounts: base.accounts.map(account => ({
      ...account,
      network: 'telegram' as const,
    })),
  })
  expect(sendsLater(telegram, 'a:1')).toBe(false)
})

test('a text to send later leaves the field and is kept by the shell', () => {
  const story = Story.start(App, {})
    .given({
      ...withLater({}),
      maybeOpenChatId: Option.some('a:1'),
      inApp: true,
      draft: 'happy birthday',
    })
    .send(Message.ClickedSendLater())
    .send(Message.ChoseLater({ at: waiting.at }))
    .resolve(
      ChangeLater,
      Message.LoadedLater({
        later: { reminders: [], snoozes: [], sends: [waiting] },
        now,
      }),
    )
  const { model } = story
  expect(model.draft).toBe('')
  expect(model.later.sends).toEqual([waiting])
  expect(model.notice).toBe('Goes today at 11:20, if the app is running then')
})
