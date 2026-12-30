/** The same chat of several own accounts is one row (docs/plans/own-accounts.md). */
// main.ts first: the page's modules import each other.
import './main'
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import samples from '../../crates/core/src/one_samples.json'
import type { ChatLine, StoredFace } from './chatFace'
import { LiveEvent } from './chatFace'
import { ChangeChat, ReadElsewhere } from './commands'
import { withNames } from './contactBook'
import { drawnNames } from './drawnNames'
import { App, Message, type Model, initialModel } from './main'
import { Network } from './networks'
import { noticeOf, toldBefore, waiting } from './notices'
import { One, oneName, sharesMessageIds } from './one'
import { indexOf } from './oneIndex'
import { chosenChat, oneRowForAll, rowOf } from './ones'
import { ownChatsSubscriptions, ownChatsTable } from './ownChatsTold'
import { shareTargets } from './shareTargets'
import { shownChats } from './shellView'
import { nextToAsk, notAnswered } from './shownChat'
import { writerMessage } from './writer'
import { WriterMessage } from './writerSchema'

const Samples = Schema.decodeUnknownSync(
  Schema.Array(
    Schema.Struct({
      network: Network,
      me: Schema.String,
      one: One,
      name: Schema.NullOr(Schema.String),
    }),
  ),
)

const GROUP = { group: '-1001234567890' }

const face = (id: string, extra: Partial<StoredFace> = {}): StoredFace => ({
  id,
  order: '20',
  time: '12:00',
  preview: 'hello',
  date: 100,
  unread: 0,
  receipt: 'none',
  lines: [],
  ...extra,
})

const line = (id: string, extra: Partial<ChatLine> = {}): ChatLine => ({
  id,
  text: 'hello',
  time: '12:00',
  mine: false,
  date: 100,
  ...extra,
})

// Two accounts of one person, both in Team; they wrote to each other, and
// each has a chat with Bob.
const base: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [
    {
      id: 'a',
      title: 'Work',
      handle: '@work',
      user: '1',
      network: 'telegram',
      chats: [
        { id: 'a:g', title: 'Team', kind: 'Group' },
        { id: 'a:2', title: 'Private', kind: 'Dialog' },
        { id: 'a:9', title: 'Bob', kind: 'Dialog' },
      ],
    },
    {
      id: 'b',
      title: 'Private',
      handle: '@private',
      user: '2',
      network: 'telegram',
      chats: [
        { id: 'b:g', title: 'Team', kind: 'Group' },
        { id: 'b:1', title: 'Work', kind: 'Dialog' },
        { id: 'b:9', title: 'Bob', kind: 'Dialog' },
      ],
    },
  ],
  selectedAccountId: 'a',
  connection: { a: 'Ready', b: 'Ready' },
  faces: [
    face('a:g', { one: GROUP, unread: 3, mentions: 1 }),
    face('b:g', { one: GROUP, unread: 3, mentions: 1 }),
    face('a:2', { one: { with: '2' }, unread: 1 }),
    face('b:1', { one: { with: '1' } }),
    face('a:9', { one: { with: '9' }, unread: 1 }),
    face('b:9', { one: { with: '9' }, unread: 2 }),
  ],
})

const withFace = (
  model: Model,
  id: string,
  extra: Partial<StoredFace>,
): Model =>
  UiStruct.evolve(model, {
    faces: faces =>
      faces.map(one => (one.id === id ? { ...one, ...extra } : one)),
  })

const rows = (model: Model) => shownChats(model).map(({ id }) => id)

test("a chat's name is the one the core makes", () => {
  for (const { network, me, one, name } of Samples(samples)) {
    expect(oneName(network, me, one) ?? null).toBe(name)
  }
})

test('only what every member numbers alike is found by its id', () => {
  expect(sharesMessageIds('telegram', { group: '-1001234567890' })).toBe(true)
  expect(sharesMessageIds('telegram', { group: '-1005' })).toBe(false)
  expect(sharesMessageIds('telegram', { with: '1' })).toBe(false)
  expect(sharesMessageIds('discord', { group: '5' })).toBe(true)
})

test('a group and two own accounts have one row, a person of both has two', () => {
  expect(rows(base)).toEqual(['a:g', 'a:2', 'a:9', 'b:9'])
})

test('the row has one number, and own chats have none', () => {
  expect(rowOf(base, 'a:g')).toMatchObject({ unread: 3, mentions: 2 })
  expect(rowOf(base, 'a:2').unread).toBe(0)
  expect(waiting(base)).toBe(3 + 1 + 2)
})

test('what one account read is read; one that lags behind says nothing', () => {
  const read = withFace(base, 'a:g', { unread: 0 })
  expect(rowOf(read, 'b:g').unread).toBe(0)
  // b has a newer message, a has not got it yet.
  const newer = withFace(read, 'b:g', { unread: 4, date: 200, preview: 'new' })
  expect(rowOf(newer, 'a:g')).toMatchObject({ unread: 4, preview: 'new' })
})

test('muted and archived when all are, pinned when one is', () => {
  const one = withFace(base, 'a:g', {
    muted: true,
    archived: true,
    pinned: true,
  })
  expect(rowOf(one, 'a:g')).toMatchObject({
    muted: false,
    archived: false,
    pinned: true,
  })
  expect(rows(one)).toContain('a:g')
  const all = withFace(one, 'b:g', { muted: true, archived: true })
  expect(rowOf(all, 'a:g')).toMatchObject({ muted: true, archived: true })
  expect(rows(all)).not.toContain('a:g')
})

test('the account kept for the chat is the one shown, unless logged out', () => {
  const kept = UiStruct.evolve(base, {
    settings: settings => ({
      ...settings,
      writeAs: { 'telegram g -1001234567890': 'b' },
    }),
  })
  expect(chosenChat(kept, 'a:g')).toBe('b:g')
  expect(rows(kept)).toContain('b:g')
  const out = UiStruct.evolve(kept, {
    connection: { a: 'Ready', b: 'LoggedOut' },
  })
  expect(chosenChat(out, 'a:g')).toBe('a:g')
  expect(rows(out)).toContain('a:g')
})

test('one that may not write is not chosen by itself', () => {
  const closed = withFace(base, 'a:g', { closed: 'CarrierOff' })
  expect(chosenChat(closed, 'a:g')).toBe('b:g')
})

test('an account taken away takes only its part', () => {
  const gone = UiStruct.evolve(base, {
    accounts: accounts => accounts.slice(1),
  })
  expect(rows(gone)).toContain('b:g')
})

test('a message does not make the index anew', () => {
  const index = indexOf(base)
  const next = withFace(base, 'a:g', { unread: 4, one: { ...GROUP } })
  expect(indexOf(next)).toBe(index)
  // Nor does drawing by other names in between.
  indexOf(withNames(next))
  expect(indexOf(withFace(next, 'a:g', { unread: 5 }))).toBe(index)
})

test('two own accounts are called by both, from either side', () => {
  const drawn = withNames(base)
  const title = (id: string) =>
    drawn.accounts.flatMap(({ chats }) => chats).find(c => c.id === id)?.title
  expect(title('a:2')).toBe('@work ↔\uFE0E @private')
  expect(title('b:1')).toBe('@work ↔\uFE0E @private')
  expect(title('a:9')).toBe('Bob')
})

test('mute, pin and archive go to every account that is not so yet', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const change = (
      accountId: string,
      chatId: string,
      what: 'Mute' | 'Archive',
    ) => ChangeChat.make({ accountId, chatId, change: what, archived: false })
    s.given(base).send(Message.ClickedMuteChat({ chatId: 'a:g', muted: true }))
    s.resolve(change('a', 'a:g', 'Mute'), Message.CompletedQuietly())
    s.resolve(change('b', 'b:g', 'Mute'), Message.CompletedQuietly())
    expect(rowOf(s.model, 'b:g').muted).toBe(true)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('leaving asks: this account, or all', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(base).send(Message.ClickedDeleteListed({ chatId: 'a:g' }))
    s.send(writerMessage(WriterMessage.ToggledDeleteEverywhere()))
    expect(Option.getOrUndefined(s.model.deletingChat)).toEqual({
      chatId: 'a:g',
      revoke: false,
      everywhere: true,
    })
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a message is told of once, whichever account has it first', () => {
  const said = { date: 5, text: 'ok' }
  const first = toldBefore([], said, 'a')
  expect(first.before).toBe(false)
  // The same words again in the same second, still by a: another message.
  const again = toldBefore(first.told, said, 'a')
  expect(again.before).toBe(false)
  // b has both, late.
  const late = toldBefore(again.told, said, 'b')
  expect(late.before).toBe(true)
  const later = toldBefore(late.told, said, 'b')
  expect(later.before).toBe(true)
  expect(toldBefore(later.told, said, 'b').before).toBe(false)
})

test('own accounts never notify each other', () => {
  const desktop = UiStruct.evolve(base, {
    later: later => ({
      ...later,
      desktop: Option.some({
        closeToTray: true,
        openAtLogin: false,
        tray: true,
      }),
    }),
  })
  const from = (id: string) => ({ id: `user:${id}`, name: 'x' })
  expect(noticeOf(desktop, 'a', 'a:2', line('1'))).toBeUndefined()
  expect(
    noticeOf(desktop, 'a', 'a:g', line('1', { sender: from('2') })),
  ).toBeUndefined()
  expect(
    noticeOf(desktop, 'a', 'a:g', line('1', { sender: from('9') })),
  ).toBeDefined()
})

test('a share target of several accounts is there once', () => {
  const ids = shareTargets(base).map(({ chat }) => chat.id)
  expect(ids.filter(id => id.endsWith(':g'))).toEqual(['a:g'])
})

test('news of the open chat is read as the other account too', () => {
  const open = withFace(
    UiStruct.evolve(base, { maybeOpenChatId: Option.some('a:g') }),
    'a:g',
    { unread: 0, history: 'Loaded', lines: [line('1')] },
  )
  const news = (date: number) =>
    Message.ReceivedLive({
      accountId: 'b',
      events: [
        LiveEvent.Preview({
          face: face('b:g', { one: GROUP, unread: 4, date }),
        }),
      ],
    })
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(open).send(news(100))
    s.resolve(
      ReadElsewhere.make({ accountId: 'b', chatId: 'b:g' }),
      Message.CompletedQuietly(),
    )
    expect(rowOf(s.model, 'a:g').unread).toBe(0)
    expect(s.model.faces.find(({ id }) => id === 'b:g')?.unread).toBe(0)
  }).pipe(Effect.scoped, Effect.runSync)
  // One that is not in the open thread yet was not seen.
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(open).send(news(200))
    expect(s.model.faces.find(({ id }) => id === 'b:g')?.unread).toBe(4)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a topic is read as the other account too, up to the same message', () => {
  const read = (chatId: string, model: Model) =>
    Story.start(App, {})
      .given({ ...model, maybeOpenChatId: Option.some(chatId) })
      .send(Message.LoadedHistory({ id: chatId, lines: [line('7')] }))
      .pending.filter(({ command }) => command.name === 'MarkRead')
      .map(({ command }) => command.args)
  expect(read('a:g~t5', base)).toEqual([
    expect.objectContaining({ accountId: 'a', chatId: 'a:g~t5' }),
    { accountId: 'b', chatId: 'b:g~t5', messageIds: ['7'] },
  ])
})

test('a list without shared chats stays the same list', () => {
  const alone = UiStruct.evolve(base, {
    accounts: accounts => accounts.slice(0, 1),
  })
  const chats = alone.accounts[0]?.chats ?? []
  expect(oneRowForAll(alone, chats)).toBe(chats)
})

test('the app is told who is oneself and what is one, the chosen first', () => {
  expect(ownChatsTable(base)).toEqual({
    accounts: {
      a: { network: 'telegram', user: '1' },
      b: { network: 'telegram', user: '2' },
    },
    chats: {
      'telegram g -1001234567890': [
        { account: 'a', chat: 'a:g' },
        { account: 'b', chat: 'b:g' },
      ],
      'telegram p 1 2': [
        { account: 'a', chat: 'a:2' },
        { account: 'b', chat: 'b:1' },
      ],
    },
  })
  const keys = (model: Model) =>
    ownChatsSubscriptions(model).map(({ key }) => key)
  // A message changes nothing of it.
  expect(keys(withFace(base, 'a:g', { unread: 9 }))).toEqual(keys(base))
  const asB = UiStruct.evolve(base, {
    settings: settings => ({
      ...settings,
      writeAs: { 'telegram g -1001234567890': 'b' },
    }),
  })
  expect(
    ownChatsTable(asB).chats['telegram g -1001234567890']?.map(
      one => one.account,
    ),
  ).toEqual(['b', 'a'])
  expect(keys(asB)).not.toEqual(keys(base))
})

test('an account that may not write there is passed over, unless chosen', () => {
  const ask = (model: Model) =>
    Story.start(App, {})
      .given(model)
      .send(
        Message.LoadedWriteRule({
          chatId: 'a:g',
          rule: { slow: 0, nextAt: 0, closed: 'AdminsOnly' },
          now: 1,
        }),
      ).model
  const open: Model = { ...base, maybeOpenChatId: Option.some('a:g') }
  expect(ask(open).maybeOpenChatId).toEqual(Option.some('b:g'))
  // It is not kept as a choice.
  expect(ask(open).settings.writeAs).toBeUndefined()
  const byHand = UiStruct.evolve(open, {
    settings: settings => ({
      ...settings,
      writeAs: { 'telegram g -1001234567890': 'a' },
    }),
  })
  expect(ask(byHand).maybeOpenChatId).toEqual(Option.some('a:g'))
  // Neither may: it stays.
  const both: Model = {
    ...open,
    shutChats: ['b:g'],
  }
  expect(ask(both).maybeOpenChatId).toEqual(Option.some('a:g'))
})

/** Strangers put aside on Telegram, and these chats never answered. */
const asideFor = (model: Model, ids: ReadonlyArray<string>): Model =>
  UiStruct.evolve(model, {
    settings: settings => ({ ...settings, strangersApart: { telegram: true } }),
    shownChats: known => ({
      ...known,
      talks: Object.fromEntries(
        ids.map(id => [id, { talk: 'unanswered', date: 100 }] as const),
      ),
    }),
  })

test('a stranger who wrote to two own accounts waits once for each', () => {
  const model = asideFor(base, ['a:9', 'b:9'])
  expect(rows(model)).toStrictEqual(['a:g', 'a:2'])
  expect(
    new Set(notAnswered(model, 'telegram').map(({ id }) => id)),
  ).toStrictEqual(new Set(['a:9', 'b:9']))
  // The group alone counts, once.
  expect(waiting(model)).toBe(3)
})

test('a stranger one account answered stays in the list by that one', () => {
  const model = asideFor(base, ['a:9'])
  expect(rows(model)).toContain('b:9')
  expect(rows(model)).not.toContain('a:9')
})

test('two own accounts are never strangers to each other', () => {
  const model = asideFor(base, ['a:2', 'b:1'])
  expect(notAnswered(model, 'telegram')).toStrictEqual([])
  expect(rows(model)).toContain('a:2')
  // Nor is their history looked at for it.
  const asked = asideFor(
    UiStruct.evolve(base, {
      shownChats: known => ({ ...known, told: true }),
      reportedFeatures: () => [
        { network: 'telegram' as const, features: ['talk' as const] },
      ],
      faces: faces => faces.filter(({ id }) => id === 'a:2' || id === 'b:1'),
    }),
    [],
  )
  expect(nextToAsk(asked)).toBeUndefined()
})

test('they are called by both with nobody in the contacts', () => {
  expect(
    drawnNames(base)
      .accounts.flatMap(({ chats }) => chats)
      .find(({ id }) => id === 'a:2')?.title,
  ).toBe('@work ↔\uFE0E @private')
})
