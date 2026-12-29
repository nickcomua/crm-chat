import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Scope from 'effect/Scope'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { expect, test, vi } from 'vitest'

import { type Connection, LiveEvent, type StoredFace } from './chatFace'
import { App, Message, type Model, initialModel } from './main'
import { NETWORKS, type Network } from './networks'
import { waiting } from './notices'
import { kept, keptSubscriptions, shownFace } from './readHere'

const CHAT = 'a:1'

const line = (id: string, mine = false) => ({
  id,
  text: `text ${id}`,
  mine,
  time: '12:00',
  date: 1_700_000_000,
})

const face = (unread: number, more: Partial<StoredFace> = {}): StoredFace => ({
  id: CHAT,
  order: '1',
  time: '12:00',
  preview: 'hi',
  unread,
  receipt: 'none',
  history: 'Loaded',
  lines: [line('1'), line('2'), line('3')],
  ...more,
})

/** A chat with 2 of 3 messages unread; the list is open. */
const list = (
  network: Network = 'whatsapp',
  connection: Connection = 'WaitingForNetwork',
  of: StoredFace = face(2),
): Model =>
  UiStruct.evolve(initialModel, {
    login: { _tag: 'Closed' },
    accounts: [
      {
        id: 'a',
        title: 'Me',
        network,
        chats: [{ id: CHAT, title: 'Ann', kind: 'Dialog' as const }],
      },
    ],
    selectedAccountId: 'a',
    connection: { a: connection },
    faces: [of],
  })

/** These messages, one after another, and what the last one left to do. The
 *  scope stays open, so nothing has to be settled first. */
const after = (from: Model, ...messages: ReadonlyArray<Message>) =>
  messages.reduce<{ model: Model; commands: ReadonlyArray<string> }>(
    (last, message) =>
      Effect.gen(function* () {
        const s = yield* Story.make(App, {})
        s.given(last.model).send(message)
        return {
          model: s.model,
          commands: s.pending.map(item => item.command.name),
        }
      }).pipe(
        Effect.provideService(Scope.Scope, Scope.makeUnsafe()),
        Effect.runSync,
      ),
    { model: from, commands: [] },
  )

const live = (...events: ReadonlyArray<typeof LiveEvent.Type>) =>
  Message.ReceivedLive({ accountId: 'a', events })
/** The network's count, which carries no history. */
const counts = (unread: number, more: Partial<StoredFace> = {}) =>
  LiveEvent.Preview({ face: face(unread, { lines: [], ...more }) })
const comes = (id: string) =>
  LiveEvent.NewLine({ chatId: CHAT, line: line(id) })
const open = Message.ClickedChat({ id: CHAT })
const back = Message.ClickedBack()
const ready = live(LiveEvent.Connection({ state: 'Ready' }))
const ghostOn = (model: Model): Model =>
  UiStruct.evolve(model, {
    settings: settings => ({ ...settings, ghost: true }),
  })
const shown = (model: Model) => shownFace(model, CHAT).unread
/** Read without a network, and closed again. */
const readOffline = (network?: Network) =>
  after(list(network), open, back).model

test('on every network a chat read without a connection has no number', () => {
  for (const network of NETWORKS) {
    const opened = after(list(network), open)
    expect(opened.commands, network).toContain('MarkRead')
    expect(shown(opened.model), network).toBe(0)
    const read = after(opened.model, back).model
    expect(shown(read), network).toBe(0)
    // The network's own count is left as it was, and the app's icon goes
    // by what is shown.
    expect(read.faces[0]?.unread, network).toBe(2)
    expect(waiting(read), network).toBe(0)
  }
})

test('the network taking the read mark leaves nothing behind', () => {
  const read = after(readOffline(), ready, live(counts(0))).model
  expect(read.readHere).toEqual({})
  expect(shown(after(read, live(counts(1))).model)).toBe(1)
})

test('what comes since is counted, whatever order the network tells it in', () => {
  // The new one counted, then the read mark taken.
  const later = after(readOffline(), ready, live(comes('4'), counts(3))).model
  expect(shown(later)).toBe(1)
  expect(shown(after(later, live(counts(1))).model)).toBe(1)
  // The other way round.
  const first = after(readOffline(), live(counts(0)), live(counts(1))).model
  expect(shown(first)).toBe(1)
  // Both at once: the same number, of other messages.
  const same = after(
    readOffline(),
    live(comes('4'), comes('5'), counts(2)),
  ).model
  expect(shown(same)).toBe(2)
  // The account's own message is not new.
  const own = LiveEvent.NewLine({ chatId: CHAT, line: line('4', true) })
  expect(shown(after(readOffline(), live(own, counts(2))).model)).toBe(0)
})

test('with ghost mode on meanwhile nothing goes out and the number stays away', () => {
  const failed = Message.FailedMarkRead({
    accountId: 'a',
    chatId: CHAT,
    messageIds: ['1', '2', '3'],
    retried: false,
  })
  const ghost = ghostOn(after(readOffline('telegram'), failed).model)
  const again = after(ghost, ready)
  expect(again.commands).not.toContain('MarkRead')
  expect(shown(after(again.model, live(counts(2))).model)).toBe(0)
  const more = after(again.model, live(comes('4'), counts(3)))
  expect(more.commands).not.toContain('MarkRead')
  expect(shown(more.model)).toBe(1)
  // Without ghost mode it is told, and still has no number.
  const told = after(after(readOffline('telegram'), failed).model, ready)
  expect(told.commands).toContain('MarkRead')
  expect(shown(told.model)).toBe(0)
})

test('a message deleted for everyone brings no number back', () => {
  const ghost = after(ghostOn(list()), open, back).model
  expect(shown(ghost)).toBe(0)
  expect(shown(after(ghost, live(counts(1))).model)).toBe(0)
})

test('what comes while the app is locked is not read', () => {
  const locked = UiStruct.evolve(after(list(), open).model, {
    appLock: lock => ({ ...lock, locked: true }),
  })
  const next = after(locked, live(comes('4'), counts(3)))
  expect(next.commands).not.toContain('MarkRead')
  expect(shown(next.model)).toBe(1)
})

test('newest messages that are not shown are not read', () => {
  const jumped = list(
    'whatsapp',
    'WaitingForNetwork',
    face(2, { newer: 'Idle' }),
  )
  expect(shown(after(jumped, open).model)).toBe(2)
  // One read before keeps its number away after a jump to an older message.
  const read = after(list(), open).model
  const away = UiStruct.evolve(read, {
    faces: faces => faces.map(one => ({ ...one, newer: 'Idle' as const })),
  })
  expect(shown(after(away, back).model)).toBe(0)
})

test('at the first message a chat is as read as it was at its newest', () => {
  const start = Message.LoadedAround({
    id: CHAT,
    messageId: '0',
    lines: [line('0')],
    oldestId: '0',
    newest: false,
    start: true,
  })
  const newest = Message.LoadedHistory({
    id: CHAT,
    lines: [line('1'), line('2'), line('3')],
    oldestId: '1',
  })
  const closed = ghostOn(
    list('telegram', 'Ready', face(2, { history: undefined, lines: [] })),
  )
  // Its newest messages were shown first: read, here only.
  const seen = after(closed, open, newest, start, back)
  expect(seen.commands).not.toContain('MarkRead')
  expect(seen.model.faces[0]?.unread).toBe(2)
  expect(shown(seen.model)).toBe(0)
  expect(shown(after(seen.model, live(counts(3))).model)).toBe(1)
  // They never were: nothing was read.
  expect(shown(after(closed, open, start, back).model)).toBe(2)
})

test('marked unread after it was read, it stays so once the read mark went', () => {
  const unread = Message.ClickedMarkRead({ chatId: CHAT, read: false })
  const marked = after(readOffline(), unread)
  expect(marked.commands).toContain('ChangeChat')
  expect(shownFace(marked.model, CHAT)).toMatchObject({
    unread: 0,
    markedUnread: true,
  })
  const went = Message.CompletedMarkRead({ accountId: 'a', chatId: CHAT })
  const again = after(marked.model, live(counts(0)), went)
  expect(again.commands).toContain('ChangeChat')
  // Once, and not where it was opened again since.
  expect(after(again.model, went).commands).toEqual([])
  const reopened = after(marked.model, open)
  expect(shownFace(reopened.model, CHAT).markedUnread).toBe(false)
  expect(after(reopened.model, went).commands).not.toContain('ChangeChat')
  // A read mark kept here by ghost mode undid nothing.
  const here = after(readOffline('telegram'), unread)
  expect(after(ghostOn(here.model), went).commands).toEqual([])
})

test('opened again, nothing in it is new', () => {
  const reopened = after(readOffline(), open).model
  expect(Option.isNone(reopened.unreadMark)).toBe(true)
  const fresh = after(readOffline(), live(comes('4'), counts(3)), open).model
  expect(Option.getOrThrow(fresh.unreadMark)).toMatchObject({ messageId: '4' })
})

/** What the network, or its client on this device, is asked in ghost mode. */
const asked = (from: Model, message: Message) =>
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(from).send(message)
    return {
      model: s.model,
      reads: s.pending
        .filter(item => item.command.name === 'MarkRead')
        .map(item => Object(item.command.args)),
      changes: s.pending.filter(item => item.command.name === 'ChangeChat')
        .length,
    }
  }).pipe(
    Effect.provideService(Scope.Scope, Scope.makeUnsafe()),
    Effect.runSync,
  )
const read = Message.ClickedMarkRead({ chatId: CHAT, read: true })
/** Where reading always tells the sender: the page keeps it by itself. */
const TELLS: ReadonlyArray<Network> = [
  'telegram',
  'instagram',
  'messenger',
  'tiktok',
]

test('in ghost mode a chat opened or marked read is read, and nobody is told', () => {
  for (const network of NETWORKS) {
    const ghost = ghostOn(
      list(network, 'Ready', face(2, { markedUnread: true })),
    )
    for (const [how, message] of [
      ['opened', open],
      ['marked', read],
    ] as const) {
      const done = asked(ghost, message)
      const said = `${network} ${how}`
      expect(shown(done.model), said).toBe(0)
      expect(shownFace(done.model, CHAT).markedUnread, said).not.toBe(true)
      expect(waiting(done.model), said).toBe(0)
      expect(done.changes, said).toBe(0)
      if (TELLS.includes(network)) {
        expect(done.reads, said).toEqual([])
      } else {
        expect(done.reads.length, said).toBeGreaterThan(0)
        expect(
          done.reads.every(one => one.quiet === true),
          said,
        ).toBe(true)
      }
      // The next message is new again.
      const more = after(
        done.model,
        back,
        live(counts(3, { date: 1_700_000_500 })),
      ).model
      expect(shown(more), said).toBeGreaterThan(0)
    }
  }
})

test('that it stays on this device is said once, and not where it does not', () => {
  const said = asked(ghostOn(list('telegram', 'Ready')), read).model
  expect(said.notice).toContain('Telegram')
  const again = asked({ ...said, notice: '' }, read).model
  expect(again.notice).toBe('')
  const discord = asked(ghostOn(list('discord', 'Ready')), read).model
  expect(discord.notice).toBe('')
})

test('what was read here is kept over a restart, until the network says otherwise', () => {
  const before = after(
    ghostOn(list('telegram', 'Ready', face(5, { date: 100 }))),
    read,
  ).model
  const store = new Map<string, string>()
  const storage = {
    getItem: (key: string) => store.get(key) ?? null,
    setItem: (key: string, value: string) => void store.set(key, value),
  }
  vi.stubGlobal('localStorage', storage)
  try {
    const [subscription] = keptSubscriptions({
      ...before,
      starting: false,
      fixturePreview: false,
    })
    expect(subscription).toBeDefined()
    store.set('crm-chat.read-here', JSON.stringify(before.readHere))
    const started = (row: StoredFace) =>
      after(
        {
          ...ghostOn(list('telegram', 'Ready', row)),
          faces: [],
          readHere: kept(),
        },
        live(LiveEvent.Preview({ face: row })),
      ).model
    const row = (unread: number, date: number) =>
      face(unread, { lines: [], date })
    expect(shown(started(row(5, 100)))).toBe(0)
    expect(shown(started(row(6, 200)))).toBe(1)
    // Read elsewhere, and written to since: as many as before, or fewer.
    expect(shown(started(row(5, 200)))).toBe(1)
    expect(shown(started(row(2, 200)))).toBe(1)
    expect(started(row(0, 100)).readHere).toEqual({})
    store.set('crm-chat.read-here', '{"a:1":')
    expect(kept()).toEqual({})
  } finally {
    vi.unstubAllGlobals()
  }
})

test('marked read, the number does not come back while the network is told', () => {
  const server = face(66, { date: 100, forum: true, unreadAtLeast: true })
  for (const [mode, from] of [
    ['ghost mode', ghostOn(list('discord', 'Ready', server))],
    ['no ghost mode', list('discord', 'Ready', server)],
  ] as const) {
    const pressed = after(from, read).model
    expect(shown(pressed), mode).toBe(0)
    // News of the row on the way, with the count as it was.
    const old = { date: 100, forum: true, unreadAtLeast: true }
    const between = after(pressed, live(counts(66, old))).model
    expect(shownFace(between, CHAT), mode).toMatchObject({
      unread: 0,
      unreadAtLeast: false,
    })
    // Something new meanwhile does show.
    const newer = after(pressed, live(counts(67, { ...old, date: 200 }))).model
    expect(shown(newer), mode).toBe(1)
    // Once it was told nothing is left behind: what comes counts in full.
    const told = after(between, live(counts(0, { date: 100 }))).model
    expect(told.readHere, mode).toEqual({})
    expect(shown(after(told, live(counts(3))).model), mode).toBe(3)
  }
})
