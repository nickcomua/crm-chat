// main.ts first: the page's modules import each other.
import './main'
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { App, Message, type Model, initialModel } from './main'
import { LoadStoryAudience, PostStory, canPost } from './ownStories'
import { DeleteStory, LoadStoryAuthors } from './stories'
import {
  type StoryItem,
  type StoryViewer,
  initialStories,
  mergeAuthors,
} from './storySchema'

const seeded: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [
    {
      id: 'w',
      title: 'Me',
      network: 'whatsapp',
      chats: [{ id: 'w:1', title: 'Bob', kind: 'Dialog' }],
    },
  ],
  reportedFeatures: [
    { network: 'whatsapp', features: ['stories', 'postStories'] },
  ],
  selectedAccountId: 'w',
  connection: { w: 'Ready' },
})

const audience = {
  choices: [
    { id: 'contacts', label: 'All my contacts', picks: false },
    { id: 'picked', label: 'Only the people I pick', picks: true },
  ],
  people: [{ id: 'b', name: 'Bob' }],
}

const draft = (model: Model) => Option.getOrUndefined(model.stories.draft)

test('nothing is sent while the network does not say who sees it', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(seeded)
      .send(Message.ClickedAddStory())
      .resolve(
        LoadStoryAudience,
        Message.LoadedStoryAudience({ accountId: 'w', audience }),
      )
      .send(Message.UpdatedStoryText({ value: ' hello ' }))
      .send(Message.SubmittedStory())
    expect(draft(s.model)?.chosen).toBe('')
    expect(s.pending).toEqual([])

    // Picked people alone, and none picked: not yet either.
    s.send(Message.ChoseStoryAudience({ id: 'picked' }))
    const open = draft(s.model)
    expect(open !== undefined && canPost(open)).toBe(false)
    s.send(Message.ToggledStoryPerson({ user: 'b' })).send(
      Message.SubmittedStory(),
    )
    expect(s.pending.map(({ command }) => command.args)).toEqual([
      { accountId: 'w', text: 'hello', audience: 'picked', people: ['b'] },
    ])

    // What the network refuses is said, and the words stay.
    s.resolve(
      PostStory,
      Message.FailedStoryDraft({ accountId: 'w', error: 'Not now' }),
    )
    expect(draft(s.model)).toMatchObject({ note: 'Not now', text: ' hello ' })
    s.send(Message.SubmittedStory())
      .resolve(PostStory, Message.PostedStory({ accountId: 'w' }))
      .resolve(
        LoadStoryAuthors,
        Message.LoadedStoryAuthors({ accountId: 'w', authors: [] }),
      )
    expect(draft(s.model)).toBeUndefined()
  }).pipe(Effect.scoped, Effect.runSync)
})

const mine: StoryItem = {
  line: { id: 's1', text: 'hello', mine: true, time: '12:00', date: 100 },
  until: 1_800_000_000,
  canReply: false,
  canReact: false,
  canDelete: true,
  viewers: {
    people: [{ id: 'user:2', name: 'Bob', reaction: '💚' }],
    refusal: '',
  },
  link: '',
}

const viewer: StoryViewer = {
  order: [{ accountId: 'w', user: 'me' }],
  at: 0,
  status: 'Loaded',
  stories: [mine],
  index: 0,
  paused: true,
  timer: 1,
  reply: '',
  sending: false,
  note: '',
}

test('one’s own story says who saw it, and is taken down', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(
      UiStruct.evolve(seeded, {
        stories: { ...initialStories(), viewer: Option.some(viewer) },
      }),
    ).send(Message.ClickedDeleteStory())
    // Twice is once.
    s.keepPending(DeleteStory).send(Message.ClickedDeleteStory())
    expect(s.pending).toHaveLength(1)
    s.resolve(
      DeleteStory,
      Message.DeletedStory({ accountId: 'w', storyId: 's1' }),
    ).resolve(
      LoadStoryAuthors,
      Message.LoadedStoryAuthors({ accountId: 'w', authors: [] }),
    )
    expect(Option.isNone(s.model.stories.viewer)).toBe(true)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the dialog offers the choices, and people for the one that takes them', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(seeded, {
        stories: {
          ...initialStories(),
          draft: Option.some({
            accountId: 'w',
            status: 'Ready' as const,
            text: 'hello',
            audience,
            chosen: 'picked',
            picked: [],
            note: '',
          }),
        },
      }),
    )
      .expect(HtmlLocator.role('radio', { name: 'All my contacts' }))
      .toExist()
      .expect(HtmlLocator.role('checkbox', { name: 'Bob' }))
      .toExist()
      .expect(HtmlLocator.role('button', { name: 'Put up' }))
      .toBeDisabled()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('one’s own stories come first in the row', () => {
  const author = (user: string, newest: number, relation?: string) => ({
    accountId: 'w',
    person: {
      user,
      name: user,
      ...(relation === undefined ? {} : { relation }),
    },
    count: 1,
    newest,
  })
  const sorted = mergeAuthors(initialStories(), 'w', [
    author('b', 200, 'friend'),
    author('me', 100, 'me'),
  ])
  expect(sorted.map(one => one.person.user)).toEqual(['me', 'b'])
})
