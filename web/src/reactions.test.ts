import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

// First, as in the app: reactions.ts and main.ts import each other.
import './main'
import { React, StoreSettings } from './commands'
import { FindReactionEffect } from './effects'
import { App, Message, type Model, initialModel } from './main'
import {
  LoadQuickReaction,
  LoadReactors,
  SetQuickReaction,
  quickReactionOf,
} from './reactions'

const quiet = Message.CompletedQuietly()

const place = { chatId: 'a:1', messageId: '1048576' }

const having = (network: 'telegram' | 'whatsapp'): Model =>
  UiStruct.evolve(initialModel, {
    starting: false,
    login: { _tag: 'Closed' },
    accounts: [
      {
        id: 'a',
        title: 'Me',
        network,
        chats: [{ id: 'a:1', title: 'Ann', kind: 'Dialog' }],
      },
    ],
    selectedAccountId: 'a',
    faces: [
      {
        id: 'a:1',
        time: '09:00',
        preview: 'hi',
        unread: 0,
        receipt: 'none',
        history: 'Loaded',
        lines: [
          {
            id: place.messageId,
            text: 'hi',
            time: '09:00',
            mine: false,
            reactions: [{ emoji: '👍', count: 2, chosen: false }],
          },
        ],
      },
    ],
  })

const reactionsOf = (model: Model) => model.faces[0]?.lines[0]?.reactions

test("the double tap gives the account's own reaction, asked for once", () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(having('telegram')).send(Message.DoubleTapped(place))
    s.resolve(
      LoadQuickReaction,
      Message.LoadedQuickReaction({ accountId: 'a', emoji: '🔥', on: place }),
    )
    expect(reactionsOf(s.model)?.map(({ emoji }) => emoji)).toEqual([
      '👍',
      '🔥',
    ])
    expect(s.pending.map(({ command }) => command.name)).toEqual([
      'FindReactionEffect',
      'React',
    ])
    s.resolve(FindReactionEffect, quiet)
    s.resolve(React, quiet)
    // Another one chosen, and refused by the network.
    s.send(Message.ChoseQuickReaction({ emoji: '👏' }))
    expect(quickReactionOf(s.model)).toBe('👏')
    s.resolve(
      SetQuickReaction,
      Message.FailedQuickReaction({
        accountId: 'a',
        before: '🔥',
        error: 'no',
      }),
    )
    expect(quickReactionOf(s.model)).toBe('🔥')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('one chosen while the network is asked for its own stays', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(having('telegram')).send(Message.DoubleTapped(place))
    s.keepPending(LoadQuickReaction).send(
      Message.ChoseQuickReaction({ emoji: '👏' }),
    )
    s.resolve(
      LoadQuickReaction,
      Message.LoadedQuickReaction({ accountId: 'a', emoji: '🔥', on: place }),
    )
    expect(quickReactionOf(s.model)).toBe('👏')
    expect(reactionsOf(s.model)?.map(({ emoji }) => emoji)).toEqual([
      '👍',
      '👏',
    ])
    s.resolve(SetQuickReaction, quiet)
    s.resolve(FindReactionEffect, quiet)
    s.resolve(React, quiet)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('where the network keeps none, this device does', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(having('whatsapp'))
    expect(quickReactionOf(s.model)).toBe('❤')
    s.send(Message.ChoseQuickReaction({ emoji: '😁' }))
    expect(s.model.settings.quickReaction).toBe('😁')
    s.resolve(StoreSettings, quiet).send(Message.DoubleTapped(place))
    expect(reactionsOf(s.model)?.map(({ emoji }) => emoji)).toEqual([
      '👍',
      '😁',
    ])
    s.resolve(React, quiet)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('who reacted comes a page at a time, and a late page of another tab is dropped', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(having('telegram')).send(
      Message.OpenedReactors({ ...place, emoji: '' }),
    )
    const page = (name: string, next?: string) => ({
      total: 2,
      people: [{ id: `user:${name}`, name, emoji: '👍', date: 0 }],
      ...(next === undefined ? {} : { next }),
    })
    s.resolve(
      LoadReactors,
      Message.LoadedReactors({ ...place, emoji: '', page: page('Ann', 'n') }),
    )
    s.send(Message.ClickedMoreReactors()).resolve(
      LoadReactors,
      Message.LoadedReactors({ ...place, emoji: '', page: page('Bob') }),
    )
    const list = Option.getOrThrow(s.model.reactors)
    expect(list.people.map(({ name }) => name)).toEqual(['Ann', 'Bob'])
    expect(list.next).toBeUndefined()
    s.send(
      Message.LoadedReactors({ ...place, emoji: '👍', page: page('Late') }),
    )
    expect(Option.getOrThrow(s.model.reactors).people).toHaveLength(2)
    s.send(Message.ClosedReactors())
    expect(Option.isNone(s.model.reactors)).toBe(true)
  }).pipe(Effect.scoped, Effect.runSync)
})
