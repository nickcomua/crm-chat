/**
 * What an account hears all the time and the page does not show leaves the
 * Model as it is, the very same object: the page is drawn again for any
 * other, all of it.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { LiveEvent, Presence, type StoredFace } from './chatFace'
import { LoadRequests } from './join'
// main.ts first: the page's modules import each other.
import { App, Message, type Model, initialModel } from './main'
import { LoadPeopleAsking, type Person } from './people'

const signedIn: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [
    {
      id: 'a',
      title: 'Me',
      network: 'telegram',
      chats: [
        { id: 'a:1', title: 'Ann', kind: 'Dialog' },
        { id: 'a:2', title: 'Bea', kind: 'Dialog' },
      ],
    },
  ],
  selectedAccountId: 'a',
  connection: { a: 'Ready' },
})

const person: Person = {
  user: 'user:d',
  name: 'Dana',
  relation: 'asks',
}

const request: StoredFace = {
  id: 'a:9',
  time: '12:00',
  preview: 'hello',
  unread: 1,
  receipt: 'none',
  lines: [],
}

test('the same answer about who asks and who writes draws nothing', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    // Each answer asks again in five seconds: the next one is that one's.
    const requests = (faces: ReadonlyArray<StoredFace>) =>
      Message.LoadedRequests({ accountId: 'a', faces })
    const asking = (people: ReadonlyArray<Person>) =>
      Message.LoadedPeopleAsking({ accountId: 'a', people })
    s.given(signedIn)
    s.send(requests([request])).resolve(LoadRequests, requests([request]))
    expect(s.model.requests.faces).toEqual([request])
    const before = s.model
    s.resolve(LoadRequests, requests([{ ...request }]))
    expect(s.model).toBe(before)
    s.resolve(LoadRequests, requests([]))
    expect(s.model.requests.faces).toEqual([])
    s.keepPending(LoadRequests)
    s.send(asking([person]))
    expect(s.model.people.asking).toEqual([{ accountId: 'a', person }])
    const known = s.model
    s.resolve(LoadPeopleAsking, asking([{ ...person }]))
    expect(s.model).toBe(known)
    s.resolve(LoadPeopleAsking, asking([]))
    expect(s.model.people.asking).toEqual([])
    // Of an account logged out, asking ends.
    s.resolve(
      LoadRequests,
      Message.LoadedRequests({ accountId: 'gone', faces: [] }),
    ).resolve(
      LoadPeopleAsking,
      Message.LoadedPeopleAsking({ accountId: 'gone', people: [] }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('only the open chat hears who is online', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const online = (chatId: string) =>
      s.send(
        Message.ReceivedLive({
          accountId: 'a',
          events: [LiveEvent.Status({ chatId, presence: Presence.Online() })],
        }),
      )
    s.given(
      UiStruct.evolve(signedIn, {
        maybeOpenChatId: Option.some('a:1'),
        presence: { 'a:2': Presence.Recently() },
      }),
    )
    online('a:1')
    // What a chat closed since knew is dropped: it asks again when it opens.
    online('a:2')
    expect(s.model.presence).toEqual({ 'a:1': Presence.Online() })
    const before = s.model
    online('a:2')
    online('a:777')
    expect(s.model).toBe(before)
  }).pipe(Effect.scoped, Effect.runSync)
})
