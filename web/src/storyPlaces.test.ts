// main.ts first: the page's modules import each other.
import './main'
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { App, Message, type Model, initialModel } from './main'
import { LoadStories } from './stories'
import { storiesOfChat } from './storyPlaces'
import { initialStories } from './storySchema'

const bob = { user: '1', name: 'Bob' }
const seeded: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [
    {
      id: 'a',
      title: 'Me',
      network: 'telegram',
      chats: [
        { id: 'a:1', title: 'Bob', kind: 'Dialog' },
        { id: 'a:2', title: 'Ann', kind: 'Dialog' },
      ],
    },
  ],
  reportedFeatures: [{ network: 'telegram', features: ['stories'] }],
  selectedAccountId: 'a',
  connection: { a: 'Ready' },
  stories: {
    ...initialStories(),
    asked: ['a'],
    authors: [{ accountId: 'a', person: bob, count: 1, newest: 100 }],
  },
})

const bar = HtmlLocator.role('group', { name: 'Stories' })
const ring = HtmlLocator.role('button', { name: 'Stories of Bob' })

test('the bar is there only when asked for; the ring always', () => {
  Effect.gen(function* () {
    const off = yield* HtmlScene.make(App, {})
    off.given(seeded).expect(bar).toBeAbsent().expect(ring).toExist()
    const on = yield* HtmlScene.make(App, {})
    on.given({ ...seeded, settings: { ...seeded.settings, storyBar: true } })
      .expect(bar)
      .toExist()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a ring is for whom the stories are of, and nobody else', () => {
  expect(storiesOfChat(seeded, 'a:1')?.person).toEqual(bob)
  expect(storiesOfChat(seeded, 'a:2')).toBeUndefined()
})

test('stories that are over take their ring away, and it is said', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(seeded)
      .send(Message.ClickedStoriesOf({ accountId: 'a', user: '1' }))
      .resolve(
        LoadStories,
        Message.LoadedStories({ accountId: 'a', user: '1', stories: [] }),
      )
    expect(Option.isNone(s.model.stories.viewer)).toBe(true)
    expect(s.model.stories.authors).toEqual([])
    expect(s.model.notice).not.toBe('')
  }).pipe(Effect.scoped, Effect.runSync)
})
