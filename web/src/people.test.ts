import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

// main.ts first: the page's modules import each other.
import { App, Message, type Model, initialModel } from './main'
import { FEATURES } from './networks'
import { CreateGroup, DeleteRequest, FindPeople } from './people'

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

test('a message request is deleted through answer_request', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(signedIn).send(Message.ClickedDeleteRequest({ chatId: 'a:b' }))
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
    s.given(signedIn)
      .send(Message.ClickedNewGroup())
      .send(Message.ToggledNewGroupMember({ chatId: 'a:b' }))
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
