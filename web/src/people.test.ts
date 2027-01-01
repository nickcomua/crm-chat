import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { LoadChatProfile, LoadSharedCounts } from './commands'
// main.ts first: the page's modules import each other.
import { App, Message, type Model, backMessage, initialModel } from './main'
import { FEATURES } from './networks'
import {
  CreateGroup,
  DeleteRequest,
  FindPeople,
  LoadGroupMembers,
  LoadTopPeople,
  OpenPersonChat,
  Relate,
  asksFirst,
} from './people'
import { LeavePlace } from './whoPlace'

const account = {
  id: 'a',
  title: 'Me',
  network: 'telegram',
  chats: [
    { id: 'a:b', title: 'Bea', kind: 'Dialog' },
    { id: 'a:g', title: 'Team', kind: 'Group' },
  ],
} satisfies typeof import('./telegram').Account.Type

// An account whose network says it has every feature, people too.
const signedIn: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [account],
  selectedAccountId: 'a',
  connection: { a: 'Ready' },
  reportedFeatures: [{ network: 'telegram', features: FEATURES }],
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

test('nothing goes to a network until Search on networks is tapped', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(UiStruct.evolve(signedIn, { query: 'dana' }))
    expect(pendingArgs(s, 'FindPeople')).toEqual([])
    s.send(Message.ClickedSearchNetworks())
    expect(pendingArgs(s, 'FindPeople')).toEqual([
      { accountId: 'a', query: 'dana' },
    ])
    s.resolve(
      FindPeople,
      Message.FoundPeople({
        accountId: 'a',
        query: 'dana',
        people: [
          {
            user: 'user:d',
            name: 'Dana Example',
            relation: 'none',
            actions: ['add', 'block'],
          },
        ],
      }),
    )
    expect(s.model.people.found).toEqual([
      {
        accountId: 'a',
        status: 'Done',
        people: [
          {
            user: 'user:d',
            name: 'Dana Example',
            relation: 'none',
            actions: ['add', 'block'],
          },
        ],
      },
    ])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('New chat asks the networks at Find only, once, and closes on the chat', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(signedIn).send(Message.ClickedNewChat())
    // Nothing typed: nobody is asked.
    s.send(Message.SubmittedNewChat())
    s.send(Message.ChangedNewChat({ query: ' +1 555 010 0123 ' }))
    expect(pendingArgs(s, 'FindPeople')).toEqual([])
    s.send(Message.SubmittedNewChat())
      .keepPending(FindPeople)
      .send(Message.SubmittedNewChat())
    expect(pendingArgs(s, 'FindPeople')).toEqual([
      { accountId: 'a', query: '+1 555 010 0123' },
    ])
    s.resolve(
      FindPeople,
      Message.FoundPeople({
        accountId: 'a',
        query: '+1 555 010 0123',
        people: [{ user: 'user:d', name: 'Dana Example', relation: 'none' }],
      }),
    ).send(Message.ClickedPersonMessage({ accountId: 'a', user: 'user:d' }))
    // A chat that did not open leaves the dialog, to try again.
    s.resolve(
      OpenPersonChat,
      Message.OpenedPersonChat({
        accountId: 'a',
        user: 'user:d',
        error: 'not now',
      }),
    )
    expect(Option.isSome(s.model.people.newChat)).toBe(true)
    expect(backMessage(s.model)).toEqual(Option.some(Message.ClosedNewChat()))
    s.send(Message.ClosedNewChat())
    expect(Option.isNone(s.model.people.newChat)).toBe(true)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('blocking someone is asked first, and Back takes it back', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const person = { accountId: 'a', user: 'user:d', action: 'block' } as const
    s.given(signedIn).send(
      Message.AskedPersonAction({ ...person, name: 'Dana Example' }),
    )
    expect(pendingArgs(s, 'Relate')).toEqual([])
    expect(backMessage(s.model)).toEqual(
      Option.some(Message.ClosedPersonQuestion()),
    )
    s.send(Message.ClosedPersonQuestion())
    expect(Option.isNone(s.model.people.question)).toBe(true)

    s.send(Message.AskedPersonAction({ ...person, name: 'Dana Example' })).send(
      Message.ClickedPersonAction(person),
    )
    expect(Option.isNone(s.model.people.question)).toBe(true)
    expect(pendingArgs(s, 'Relate')).toEqual([person])
    s.resolve(Relate, Message.RelatedPerson({ accountId: 'a', user: 'user:d' }))
  }).pipe(Effect.scoped, Effect.runSync)
  expect(asksFirst('add')).toBe(false)
  expect(asksFirst('remove')).toBe(true)
})

test('a message request is deleted through answer_request', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    // Its Delete asks first; Cancel and Back leave the request.
    s.given(signedIn).send(Message.AskedDeleteRequest({ chatId: 'a:b' }))
    expect(pendingArgs(s, 'DeleteRequest')).toEqual([])
    expect(backMessage(s.model)).toEqual(
      Option.some(Message.ClosedDeleteRequest()),
    )
    s.send(Message.ClosedDeleteRequest())
    expect(Option.isNone(s.model.people.deletingRequest)).toBe(true)
    s.send(Message.AskedDeleteRequest({ chatId: 'a:b' })).send(
      Message.ClickedDeleteRequest({ chatId: 'a:b' }),
    )
    expect(Option.isNone(s.model.people.deletingRequest)).toBe(true)
    expect(pendingArgs(s, 'DeleteRequest')).toEqual([
      { accountId: 'a', chatId: 'a:b' },
    ])
    s.resolve(
      DeleteRequest,
      Message.DeletedRequest({ accountId: 'a', chatId: 'a:b' }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('New group sends the title and the people picked', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(signedIn).send(Message.ClickedNewGroup())
    // Those written to most come first, where the network counts them.
    expect(pendingArgs(s, 'LoadTopPeople')).toEqual([{ accountId: 'a' }])
    s.resolve(
      LoadTopPeople,
      Message.LoadedTopPeople({ accountId: 'a', chatIds: ['a:b'] }),
    )
    expect(Option.getOrThrow(s.model.people.newGroup).top).toEqual(['a:b'])
    s.send(Message.ToggledNewGroupMember({ chatId: 'a:b' }))
      // No title yet: Create does nothing.
      .send(Message.ClickedCreateGroup())
    expect(pendingArgs(s, 'CreateGroup')).toEqual([])
    s.send(Message.ChangedNewGroupTitle({ title: ' Made by A ' })).send(
      Message.ClickedCreateGroup(),
    )
    expect(pendingArgs(s, 'CreateGroup')).toEqual([
      { accountId: 'a', title: 'Made by A', chatIds: ['a:b'], people: true },
    ])
    // A failure keeps the dialog open, to try again.
    s.resolve(
      CreateGroup,
      Message.CreatedGroup({ accountId: 'a', error: 'not allowed' }),
    )
    expect(Option.isSome(s.model.people.newGroup)).toBe(true)
  }).pipe(Effect.scoped, Effect.runSync)
})

test("a group's profile opens on its members, page by page, and a tap writes to one", () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const ann = {
      user: 'user:n',
      name: 'Ann',
      relation: 'none',
      role: 'owner',
    } as const
    const me = { user: 'user:me', name: 'Me', relation: 'me' } as const
    s.given(signedIn).send(Message.ClickedChatInfo({ chatId: 'a:g' }))
    expect(Option.getOrThrow(s.model.profile).tab).toBe('members')
    s.resolve(LoadSharedCounts, Message.CompletedQuietly())
    s.resolve(LoadChatProfile, Message.CompletedQuietly())
    s.resolve(LeavePlace, Message.CompletedQuietly())
    expect(pendingArgs(s, 'LoadGroupMembers')).toEqual([
      { accountId: 'a', chatId: 'a:g' },
    ])
    s.resolve(
      LoadGroupMembers,
      Message.LoadedGroupMembers({
        chatId: 'a:g',
        members: [ann],
        next: '1',
        more: false,
      }),
    ).send(Message.ClickedMoreMembers())
    expect(pendingArgs(s, 'LoadGroupMembers')).toEqual([
      { accountId: 'a', chatId: 'a:g', from: '1' },
    ])
    // The next page does not come: what is here stays, to try again.
    s.resolve(
      LoadGroupMembers,
      Message.FailedGroupMembers({ chatId: 'a:g', error: 'offline' }),
    )
    expect(Option.getOrThrow(s.model.people.members)).toEqual({
      chatId: 'a:g',
      list: [ann],
      status: 'Failed',
      error: 'offline',
      next: '1',
    })
    s.send(Message.ClickedMoreMembers()).resolve(
      LoadGroupMembers,
      // One who moved between the pages comes twice.
      Message.LoadedGroupMembers({
        chatId: 'a:g',
        members: [ann, me],
        more: true,
      }),
    )
    expect(Option.getOrThrow(s.model.people.members)).toEqual({
      chatId: 'a:g',
      list: [ann, me],
      status: 'Loaded',
    })
    s.send(Message.ClickedPersonMessage({ accountId: 'a', user: 'user:n' }))
    expect(pendingArgs(s, 'OpenPersonChat')).toEqual([
      { accountId: 'a', user: 'user:n' },
    ])
    s.resolve(
      OpenPersonChat,
      Message.OpenedPersonChat({ accountId: 'a', user: 'user:n', error: 'no' }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})
