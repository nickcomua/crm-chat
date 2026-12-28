// main.ts first: the page's modules import each other.
import './main'
import * as Effect from 'effect/Effect'
import * as Fiber from 'effect/Fiber'
import * as Option from 'effect/Option'
import * as Stream from 'effect/Stream'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { type StoredFace, shortCount } from './chatFace'
import { ChangeChat } from './commands'
import { EmojiField } from './emojiField'
import { SwipeGestures } from './gestures'
import { App, Message, type Model, initialModel } from './main'
import { FEATURES } from './networks'
import { RecordButton } from './recordButton'
import {
  AddToRoom,
  ChangeRoom,
  InviteToRoom,
  LoadRoom,
  OrderPinned,
  birthdayLabel,
  countSubscriptions,
  countingOnline,
  dayEdge,
  folderRules,
  headcount,
  lookedAfter,
  noRooms,
  pinnedBeside,
  placed,
  unreadChats,
} from './rooms'
import type { Member, Role } from './roomsSchema'
import { shopFacts } from './roomsView'
import { LoadTopic } from './topics'

const face = (id: string, more: Partial<StoredFace> = {}): StoredFace => ({
  id,
  time: '',
  preview: '',
  unread: 0,
  receipt: 'none',
  lines: [],
  ...more,
})

const seeded: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [
    {
      id: 'a',
      title: 'Me',
      network: 'telegram',
      chats: [
        { id: 'a:b', title: 'B', kind: 'Dialog' },
        { id: 'a:g', title: 'Test group', kind: 'Group' },
        { id: 'a:n', title: 'News', kind: 'Channel' },
      ],
    },
  ],
  reportedFeatures: [{ network: 'telegram', features: FEATURES }],
  selectedAccountId: 'a',
  connection: { a: 'Ready' },
})

const asRole = (role: Role, chatId = 'a:g'): Model =>
  UiStruct.evolve(seeded, {
    rooms: {
      ...noRooms,
      access: Option.some({ chatId, role }),
    },
  })

const args = (
  s: Story.Steps<typeof App>,
  name: string,
): ReadonlyArray<unknown> =>
  s.pending
    .filter(({ command }) => command.name === name)
    .map(({ command }) => command.args)

const calls = (s: Story.Steps<typeof App>) => args(s, 'ChangeRoom')

const ann: Member = {
  user: { id: 'user:7', name: 'Ann' },
  role: { _tag: 'Member' },
}

test('a member becomes an admin with the rights ticked, and goes back', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(asRole({ _tag: 'Owner' })).send(
      Message.OpenedRoom({ view: 'members', chatId: 'a:g' }),
    )
    s.resolve(
      LoadRoom,
      Message.LoadedRoom({
        view: 'members',
        chatId: 'a:g',
        more: false,
        query: 'All ',
        part: { members: [ann], total: 1 },
      }),
    )
    s.send(Message.OpenedRoom({ view: 'member', chatId: 'a:g', member: ann }))
    s.send(Message.EditedRoomField({ name: 'role', value: 'Admin' }))
    s.send(Message.ToggledRoomPick({ pick: 'Ban' }))
    s.send(Message.EditedRoomField({ name: 'tag', value: 'boss' }))
    s.send(Message.SubmittedRoom())
    expect(calls(s)).toEqual([
      {
        accountId: 'a',
        chatId: 'a:g',
        calls: [
          {
            command: 'set_role',
            args: {
              chatId: 'a:g',
              user: 'user:7',
              role: {
                _tag: 'Admin',
                rights: [
                  'ChangeInfo',
                  'DeleteMessages',
                  'Invite',
                  'Pin',
                  'Topics',
                ],
              },
            },
          },
          {
            command: 'set_tag',
            args: { chatId: 'a:g', user: 'user:7', tag: 'boss' },
          },
        ],
        then: 'Back',
      },
    ])
    // A second tap while the first goes is not sent.
    s.keepPending(ChangeRoom).send(Message.SubmittedRoom())
    expect(calls(s)).toHaveLength(1)
    s.resolve(ChangeRoom, Message.ChangedRoom({ chatId: 'a:g', then: 'Back' }))
    expect(Option.getOrThrow(s.model.rooms.panel).view).toBe('members')
    s.resolve(LoadRoom, Message.FailedRoom({ error: '' }))
  }).pipe(Effect.scoped, Effect.runSync)
})

test('one who may not be added is sent an invite, and those before are in', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(asRole({ _tag: 'Owner' }))
      .send(Message.OpenedRoom({ view: 'add', chatId: 'a:g' }))
      .send(Message.ToggledRoomPick({ pick: 'a:1' }))
      .send(Message.ToggledRoomPick({ pick: 'a:2' }))
      .send(Message.SubmittedRoom())
    s.resolve(
      AddToRoom,
      Message.RefusedRoomPerson({
        error: 'They choose who may add them',
        person: { chat: 'a:2', user: 'user:2' },
      }),
    )
    expect(Option.getOrThrow(s.model.rooms.panel)).toMatchObject({
      picks: ['a:2'],
      note: 'They choose who may add them',
      status: 'Loaded',
    })
    s.send(Message.ClickedInviteRefused())
    s.resolve(InviteToRoom, Message.InvitedRefused({ chat: 'a:2' }))
    expect(Option.isNone(s.model.rooms.panel)).toBe(true)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('what the network refuses is said, and the panel stays', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(asRole({ _tag: 'Owner' }))
      .send(Message.OpenedRoom({ view: 'clear', chatId: 'a:g' }))
      .send(Message.SubmittedRoom())
    expect(calls(s)).toMatchObject([
      {
        calls: [
          {
            command: 'clear_history',
            args: { chatId: 'a:g', from: 0, to: 0, everyone: false },
          },
        ],
      },
    ])
    s.resolve(ChangeRoom, Message.FailedRoom({ error: 'No rights' }))
    expect(Option.getOrThrow(s.model.rooms.panel)).toMatchObject({
      view: 'clear',
      status: 'Loaded',
      note: 'No rights',
    })
  }).pipe(Effect.scoped, Effect.runSync)
})

test('only what changed of a name, a text and an address is sent', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(seeded).send(Message.OpenedRoom({ view: 'edit', chatId: 'a:g' }))
    s.resolve(
      LoadRoom,
      Message.LoadedRoom({
        view: 'edit',
        chatId: 'a:g',
        more: false,
        query: 'All ',
        part: { fields: { title: 'Test group', description: '', name: '' } },
      }),
    )
    s.send(Message.EditedRoomField({ name: 'name', value: '@place' }))
    s.send(Message.SubmittedRoom())
    expect(calls(s)).toMatchObject([
      {
        calls: [
          {
            command: 'set_public_name',
            args: { chatId: 'a:g', name: 'place' },
          },
        ],
        then: 'Close',
      },
    ])
    s.resolve(ChangeRoom, Message.ChangedRoom({ chatId: 'a:g', then: 'Close' }))
    expect(Option.isNone(s.model.rooms.panel)).toBe(true)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a range of days is the first second to the last', () => {
  const from = dayEdge('2026-03-01', false) ?? 0
  const to = dayEdge('2026-03-02', true) ?? 0
  expect(to - from).toBe(2 * 86_400 - 1)
  expect(new Date(from * 1000).getHours()).toBe(0)
  expect(dayEdge('', false)).toBeUndefined()
})

test('who is online is counted while a group profile is in front, no longer', () => {
  const profile = (chatId: string, more: Partial<Model> = {}): Model => ({
    ...seeded,
    visible: true,
    profile: Option.some({
      chatId,
      tab: 'media',
      counts: {},
      topics: [],
      items: [],
      status: 'Loaded',
    }),
    ...more,
  })
  const counted = (model: Model) => countSubscriptions(model).length
  expect(counted(profile('a:g'))).toBe(1)
  // Closed, in the background, or its account gone.
  expect(counted(profile('a:g', { profile: Option.none() }))).toBe(0)
  expect(counted(profile('a:g', { visible: false }))).toBe(0)
  expect(counted(profile('a:g', { accounts: [] }))).toBe(0)
  // A person or a channel has no such count.
  expect(counted(profile('a:b'))).toBe(0)
  expect(counted(profile('a:n'))).toBe(0)
})

test('the count is ended, also after its start failed, and asks for nothing else', async () => {
  const run = async (fails: boolean) => {
    const asked: Array<unknown> = []
    const call = (id: string, name: string, given = {}) => {
      asked.push([id, name, given])
      return fails ? Promise.reject(new Error('no')) : Promise.resolve(null)
    }
    await Effect.gen(function* () {
      const fiber = yield* Effect.forkChild(
        Stream.runDrain(countingOnline('a', 'a:g', call)),
      )
      yield* Effect.sleep('20 millis')
      expect(asked).toHaveLength(1)
      yield* Fiber.interrupt(fiber)
    }).pipe(Effect.runPromise)
    return asked
  }
  const both = [
    ['a', 'count_online', { chatId: 'a:g', on: true }],
    ['a', 'count_online', { chatId: 'a:g', on: false }],
  ]
  expect(await run(false)).toEqual(both)
  expect(await run(true)).toEqual(both)
})

test('days go for everyone only where the network does that', () => {
  const cleared = (daysEveryone: boolean) =>
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      const clear = { own: true, everyone: true, days: true, daysEveryone }
      s.given(
        UiStruct.evolve(seeded, {
          rooms: {
            ...noRooms,
            access: Option.some({
              chatId: 'a:g',
              role: { _tag: 'Owner' as const },
              clear,
            }),
          },
        }),
      )
        .send(Message.OpenedRoom({ view: 'clear', chatId: 'a:g' }))
        .send(Message.ToggledRoomPick({ pick: 'everyone' }))
        .send(Message.EditedRoomField({ name: 'what', value: 'days' }))
        .send(Message.EditedRoomField({ name: 'from', value: '2026-03-01' }))
        .send(Message.SubmittedRoom())
      const sent = calls(s)
      s.resolve(
        ChangeRoom,
        Message.ChangedRoom({ chatId: 'a:g', then: 'Close' }),
      )
      return sent
    }).pipe(Effect.scoped, Effect.runSync)
  expect(cleared(true)).toMatchObject([
    { calls: [{ command: 'clear_history', args: { everyone: true } }] },
  ])
  expect(cleared(false)).toMatchObject([
    { calls: [{ command: 'clear_history', args: { everyone: false } }] },
  ])
})

test('several chats take one change, but those whose network has not got it', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const two = UiStruct.evolve(seeded, {
      faces: [face('a:b', { unread: 2 }), face('a:g'), face('a:n')],
    })
    s.given(two)
      .send(Message.ClickedChooseChats({ chatId: 'a:b' }))
      .send(Message.ToggledChosenChat({ chatId: 'a:g' }))
      .send(Message.ClickedChosenChange({ change: 'Mute' }))
    expect(
      s.model.faces.map(known => [known.id, known.muted === true]),
    ).toEqual([
      ['a:b', true],
      ['a:g', true],
      ['a:n', false],
    ])
    expect(Option.isNone(s.model.rooms.chosen)).toBe(true)
    expect(args(s, 'ChangeChat')).toHaveLength(2)
    s.resolve(ChangeChat, Message.CompletedQuietly()).resolve(
      ChangeChat,
      Message.CompletedQuietly(),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('all is marked read but the Archive', () => {
  const model = UiStruct.evolve(seeded, {
    faces: [
      face('a:b', { unread: 2 }),
      face('a:g', { unread: 1, archived: true }),
      face('a:n', { markedUnread: true }),
    ],
  })
  expect(unreadChats(model)).toEqual(['a:b', 'a:n'])
})

test('a pinned chat dropped on another takes its place', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const pinned = UiStruct.evolve(seeded, {
      faces: [
        face('a:b', { pinned: true, order: '30' }),
        face('a:g', { pinned: true, order: '20' }),
        face('a:n', { pinned: true, order: '10' }),
      ],
    })
    s.given(pinned)
      .send(Message.DraggedPinned({ chatId: 'a:n' }))
      .send(Message.DroppedPinned({ chatId: 'a:b' }))
    expect(pinnedBeside(s.model, 'a:b')).toEqual(['a:n', 'a:b', 'a:g'])
    expect(args(s, 'OrderPinned')).toEqual([
      { accountId: 'a', chatIds: ['a:n', 'a:b', 'a:g'], archived: false },
    ])
    s.resolve(OrderPinned, Message.CompletedQuietly())
  }).pipe(Effect.scoped, Effect.runSync)
  expect(placed([1, 2, 3], 0, 2)).toEqual([2, 3, 1])
})

test('a folder keeps the chats it leaves out', () => {
  expect(
    folderRules({
      fields: { title: ' Work ', icon: 'Work', without: '["a:n"]' },
      picks: ['groups', 'noMuted', 'a:b'],
    }),
  ).toMatchObject({
    title: 'Work',
    chats: ['a:b'],
    without: ['a:n'],
    groups: true,
    channels: false,
    noMuted: true,
  })
})

test('a business says where and when', () => {
  const shop = {
    about: 'Bread',
    address: '1 Mill Lane',
    hours: ['Monday: 09:00–17:30', 'Friday: by appointment'],
    email: '',
    websites: ['https://bread.example'],
    catalogue: 'https://wa.me/c/15552223333',
  }
  expect(shopFacts(undefined, '')).toEqual([])
  const facts = new Map(shopFacts(shop, 'Bread '))
  // Its about says it already.
  expect(facts.get('About the business')).toBe('')
  expect(facts.get('Opening hours')).toBe(
    'Monday: 09:00–17:30\nFriday: by appointment',
  )
  expect(new Map(shopFacts(shop, '')).get('About the business')).toBe('Bread')
})

test('members, a birthday and views in words', () => {
  const model = UiStruct.evolve(seeded, {
    rooms: {
      ...noRooms,
      counts: {
        'a:g': { online: 14, members: 1200 },
        'a:n': { online: 0, members: 1 },
      },
    },
  })
  expect(headcount(model, 'a:g')).toBe('1,200 members, 14 online')
  expect(headcount(model, 'a:n')).toBe('1 subscriber')
  expect(headcount(model, 'a:b')).toBe('')
  expect(birthdayLabel({ day: 9, month: 2 })).toBe('9 February')
  expect(birthdayLabel({ day: 9, month: 2, year: 1990 })).toBe(
    '9 February 1990',
  )
  expect([950, 1240, 3_000_000].map(shortCount)).toEqual(['950', '1.2K', '3M'])
})

const inProfile = (model: Model, chatId: string): Model =>
  UiStruct.evolve(model, {
    profile: Option.some({
      chatId,
      tab: 'media' as const,
      counts: {},
      topics: [],
      items: [],
      status: 'Loaded' as const,
    }),
    maybeOpenChatId: Option.some(chatId),
  })

test('a plain member is offered no admin’s rows', () => {
  const row = (name: string) => HtmlLocator.role('button', { name })
  Effect.gen(function* () {
    const member = yield* HtmlScene.make(App, {})
    member
      .given(inProfile(asRole({ _tag: 'Member' }), 'a:g'))
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(row('Search members'))
      .toExist()
      .expect(row('Invite links'))
      .toBeAbsent()
      .expect(row('Recent actions'))
      .toBeAbsent()
    const owner = yield* HtmlScene.make(App, {})
    owner
      .given(inProfile(asRole({ _tag: 'Owner' }), 'a:g'))
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(row('Manage members'))
      .toExist()
      .expect(row('Invite links'))
      .toExist()
      .expect(row('What members may do'))
      .toExist()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a topic made here is asked for, whatever the list has loaded', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(seeded).send(Message.OpenedRoom({ view: 'topic', chatId: 'a:g' }))
    s.resolve(
      LoadRoom,
      Message.LoadedRoom({
        view: 'topic',
        chatId: 'a:g',
        more: false,
        query: 'All ',
        part: { icons: [] },
      }),
    )
    s.send(Message.ChangedRoom({ chatId: 'a:g', then: 'Close', topicId: 7 }))
    expect(args(s, 'LoadTopic')).toEqual([
      { accountId: 'a', chatId: 'a:g', topicId: 7 },
    ])
    expect(Option.isNone(s.model.rooms.panel)).toBe(true)
    s.resolve(LoadTopic, Message.CompletedQuietly())
  }).pipe(Effect.scoped, Effect.runSync)
})

test("a topic's rights are asked for from the topic list, with no profile open", () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(seeded)
    expect(lookedAfter(s.model)).toBe('')
    s.send(Message.OpenedRoom({ view: 'topic', chatId: 'a:g' }))
    expect(Option.isNone(s.model.profile)).toBe(true)
    expect(lookedAfter(s.model)).toBe('a:g')
    s.resolve(LoadRoom, Message.FailedRoom({ error: '' }))
  }).pipe(Effect.scoped, Effect.runSync)
})

test("what may be written in one topic is that topic's own, where rules are the topics'", () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(
      UiStruct.evolve(asRole({ _tag: 'Admin', rights: ['Topics'] }), {
        maybeOpenChatId: Option.some('a:g~topics'),
        topics: {
          'a:g': {
            status: 'Loaded' as const,
            topics: [
              {
                id: 3,
                name: 'general',
                color: 0,
                unread: 0,
                mentions: 0,
                order: '1',
                readOutbox: '',
                pinned: false,
                muted: false,
              },
            ],
            total: 1,
            more: 'Idle' as const,
          },
        },
      }),
    )
    // Who may change them is asked for while the topic list is open.
    expect(lookedAfter(s.model)).toBe('a:g')
    s.send(Message.OpenedRoom({ view: 'permissions', chatId: 'a:g', topic: 3 }))
    s.resolve(
      LoadRoom,
      Message.LoadedRoom({
        view: 'permissions',
        chatId: 'a:g',
        more: false,
        query: 'All ',
        part: { fields: { slow: '0' }, picks: ['Text', 'Photos'] },
      }),
    )
    expect(Option.getOrThrow(s.model.rooms.panel).title).toBe('general')
    s.send(Message.EditedRoomField({ name: 'slow', value: '30' }))
    s.send(Message.SubmittedRoom())
    expect(calls(s)).toEqual([
      {
        accountId: 'a',
        chatId: 'a:g',
        calls: [
          {
            command: 'set_slow_mode',
            args: { chatId: 'a:g~t3', seconds: 30 },
          },
        ],
        then: 'Close',
      },
    ])
    s.resolve(ChangeRoom, Message.FailedRoom({ error: '' }))
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a profile’s row shows what is already known of it', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(inProfile(asRole({ _tag: 'Owner' }), 'a:g'), {
        rooms: rooms => ({
          ...rooms,
          counts: { 'a:g': { online: 2, members: 12 } },
        }),
      }),
    )
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(HtmlLocator.role('button', { name: /^Manage members\s*12$/u }))
      .toExist()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('an empty list has the button that fills it, and has it once', () => {
  Effect.gen(function* () {
    const opened = yield* Story.make(App, {})
    opened
      .given({ ...seeded, folders: {} })
      .send(Message.OpenedRoom({ view: 'folders', chatId: '', accountId: 'a' }))
    const s = yield* HtmlScene.make(App, {})
    s.given(opened.model)
    const made = HtmlLocator.role('button', { name: 'New folder' })
    s.expect(made)
      .toHaveCount(1)
      .click(made)
      .expect(HtmlLocator.role('dialog', { name: 'Folder' }))
      .toExist()
  }).pipe(Effect.scoped, Effect.runSync)
})
