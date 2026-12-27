// main.ts first: the page's modules import each other.
import './main'
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { LoadChatProfile, LoadSharedCounts, LoadSharedMedia } from './commands'
import { OpenNetworkLink } from './join'
import { LinkTarget } from './joinLink'
import { App, Message, type Model, initialModel } from './main'
import { LoadPersonOfChat } from './people'
import { LoadWho, chatOfWho, leadsBack } from './who'
import { LeavePlace, ReturnToPlace } from './whoPlace'

const seeded: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [
    {
      id: 'a',
      title: 'Me',
      network: 'telegram',
      chats: [
        { id: 'a:1', title: 'Bob', kind: 'Dialog' },
        { id: 'a:2', title: 'Two', kind: 'Group' },
      ],
    },
  ],
  reportedFeatures: [{ network: 'telegram', features: ['people', 'profile'] }],
  selectedAccountId: 'a',
  maybeOpenChatId: Option.some('a:2'),
  connection: { a: 'Ready' },
  reactors: Option.some({
    chatId: 'a:2',
    messageId: '7',
    emoji: '',
    counts: [],
    people: [],
    status: 'Loading' as const,
    error: '',
  }),
})

const cat = { user: '9', name: 'Cat', relation: 'none' as const }

test('someone with no chat gets a page, and Back the list they were in', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(seeded).send(
      Message.OpenedWho({ who: { id: 'user:9', name: 'Cat' } }),
    )
    expect(Option.isNone(s.model.reactors)).toBe(true)
    expect(leadsBack(s.model)).toBe(true)
    expect(
      s.pending.find(({ command }) => command.name === 'LoadWho')?.command.args,
    ).toEqual({ accountId: 'a', id: 'user:9', ofChat: false })
    // An answer about somebody else is not theirs.
    s.resolve(LeavePlace, Message.CompletedQuietly())
      .keepPending(LoadWho)
      .send(
        Message.LoadedWho({
          accountId: 'a',
          id: 'user:8',
          person: { ...cat, user: '8', name: 'Dan' },
        }),
      )
    expect(Option.getOrThrow(s.model.who.page).status).toBe('Loading')
    s.resolve(
      LoadWho,
      Message.LoadedWho({ accountId: 'a', id: 'user:9', person: cat }),
    )
    expect(Option.getOrThrow(s.model.who.page)).toMatchObject({
      status: 'Loaded',
      person: cat,
    })
    s.send(Message.ClosedProfile())
    expect(Option.isNone(s.model.who.page)).toBe(true)
    // What was on its way when it was put away does not wait for ever.
    expect(Option.getOrThrow(s.model.reactors).status).toBe('Loaded')
    s.resolve(ReturnToPlace, Message.CompletedQuietly())
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the cross closes the profile and all it was opened over', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(seeded)
      .send(Message.OpenedWho({ who: { id: 'user:9', name: 'Cat' } }))
      .resolve(LeavePlace, Message.CompletedQuietly())
      .resolve(
        LoadWho,
        Message.FailedWho({ accountId: 'a', id: 'user:9', error: 'Not now' }),
      )
    expect(Option.getOrThrow(s.model.who.page).error).toBe('Not now')
    s.send(Message.ClosedProfiles())
    expect(Option.isNone(s.model.who.page)).toBe(true)
    expect(Option.isNone(s.model.reactors)).toBe(true)
    expect(s.model.who.left).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('whom the network does not name is said, and nothing closes', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(seeded).send(Message.OpenedWho({ who: { id: '', name: 'Eve' } }))
    expect(s.model.notice).toContain('Eve')
    expect(Option.isSome(s.model.reactors)).toBe(true)
    expect(s.pending).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('someone with a chat here opens as that chat', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(seeded).send(
      Message.OpenedWho({ who: { id: 'user:1', name: 'Bob' } }),
    )
    expect(Option.getOrThrow(s.model.profile).chatId).toBe('a:1')
    expect(Option.isNone(s.model.who.page)).toBe(true)
    // The open chat stays.
    expect(s.model.maybeOpenChatId).toEqual(Option.some('a:2'))
    for (const load of [
      LeavePlace,
      LoadSharedMedia,
      LoadSharedCounts,
      LoadChatProfile,
      LoadPersonOfChat,
    ]) {
      s.resolve(load, Message.CompletedQuietly())
    }
  }).pipe(Effect.scoped, Effect.runSync)
})

test("one's own @name opens a page about oneself, not the saved messages", () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(seeded)
      .send(Message.ClickedHandle({ url: 'https://t.me/me' }))
      .resolve(
        OpenNetworkLink,
        Message.FoundLinkTarget({
          accountId: 'a',
          url: 'https://t.me/me',
          handle: true,
          target: LinkTarget.Chat({
            face: {
              id: 'a:7',
              title: 'Saved Messages',
              kind: 'Saved',
              time: '',
              preview: '',
              unread: 0,
              receipt: 'none',
              lines: [],
            },
            membership: {
              member: true,
              canJoin: false,
              request: false,
              joinToSend: false,
            },
          }),
        }),
      )
    expect(Option.getOrThrow(s.model.who.page).who).toEqual({
      accountId: 'a',
      id: '',
      chatId: 'a:7',
      name: '@me',
      oneself: true,
    })
    expect(
      s.pending.find(({ command }) => command.name === 'LoadWho')?.command.args,
    ).toEqual({ accountId: 'a', id: 'a:7', ofChat: true })
    s.resolve(LeavePlace, Message.CompletedQuietly()).resolve(
      LoadWho,
      Message.LoadedWho({
        accountId: 'a',
        id: 'a:7',
        person: { user: '7', name: 'Me', relation: 'me' },
      }),
    )
    expect(Option.getOrThrow(s.model.who.page).person?.name).toBe('Me')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a person is not a group of the same number, nor a group a person', () => {
  const chat = (id: string) => chatOfWho(seeded, 'a', { id })?.id
  expect(chat('user:1')).toBe('a:1')
  expect(chat('1')).toBe('a:1')
  expect(chat('user:2')).toBeUndefined()
  expect(chat('chat:2')).toBe('a:2')
  expect(chat('chat:1')).toBeUndefined()
})
