// main.ts first: the page's modules import each other.
import './main'
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Predicate from 'effect/Predicate'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import type { ChatLine } from './chatFace'
import { EmojiField } from './emojiField'
import { ForwardAcross, WatchForward } from './forward'
import { SwipeGestures } from './gestures'
import { App, LoadFile, Message, type Model, initialModel } from './main'
import { WatchFailed } from './pictures'
import {
  LoadPosts,
  LoadProfilePhotos,
  LoadStories,
  ReactToStory,
  ReplyToStory,
  StoreSeenStories,
  StoryTimer,
} from './stories'
import { StoryGestures } from './storiesView'
import { type StoryItem, initialStories, storyReactions } from './storySchema'
import { ZoomPhoto } from './viewerZoom'

const line = (id: string, text: string, media = true): ChatLine => ({
  id,
  text,
  mine: false,
  time: '12:00',
  date: 1_700_000_000 + Number(id.replace(/\D/g, '') || 0),
  ...(media
    ? {
        media: {
          kind: 'photo' as const,
          fileId: Number(id.replace(/\D/g, '') || 1),
          width: 800,
          height: 600,
          duration: 0,
          name: 'photo.png',
          mime: 'image/png',
          size: 10,
          caption: text,
          secret: false,
          spoiler: false,
        },
      }
    : {}),
})

const story = (id: string): StoryItem => ({
  line: line(id, `story ${id}`),
  until: 1_800_000_000,
  canReply: true,
  canReact: true,
  link: '',
})

const person = (user: string, name: string) => ({
  user,
  name,
  chatId: `a:${user}`,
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
        { id: 'a:c', title: 'C', kind: 'Dialog' },
      ],
    },
    {
      id: 'w',
      title: 'Me',
      network: 'whatsapp',
      chats: [{ id: 'w:1', title: 'Bob', kind: 'Dialog' }],
    },
  ],
  reportedFeatures: [
    { network: 'telegram', features: ['stories', 'posts', 'profilePhotos'] },
  ],
  selectedAccountId: 'a',
  connection: { a: 'Ready', w: 'Ready' },
  stories: {
    ...initialStories(),
    asked: ['a'],
    authors: [
      { accountId: 'a', person: person('c', 'C'), count: 1, newest: 200 },
      { accountId: 'a', person: person('b', 'B'), count: 2, newest: 100 },
    ],
  },
})

const names = (model: Model) =>
  model.stories.authors.map(author => author.person.name)

const pending = (s: {
  readonly pending: ReadonlyArray<{
    readonly command: { readonly name: string }
  }>
}) => s.pending.map(({ command }) => command.name)

/** Files load, what was watched is kept, story timers run out unseen. */
const drain = (s: Story.Steps<typeof App>) => {
  for (;;) {
    const next = s.pending.find(({ command }) =>
      ['LoadFile', 'StoreSeenStories', 'StoryTimer'].includes(command.name),
    )
    if (next === undefined) {
      return s
    }
    const { name, args } = next.command
    if (name === 'LoadFile') {
      s.resolve(
        LoadFile,
        Message.LoadedFile({
          key:
            Predicate.hasProperty(args, 'key') && Predicate.isString(args.key)
              ? args.key
              : '',
          url: 'blob:x',
        }),
      )
    } else if (name === 'StoreSeenStories') {
      s.resolve(StoreSeenStories, Message.CompletedQuietly())
    } else {
      s.resolve(StoryTimer, Message.EndedStoryTime({ timer: -1 }))
    }
  }
}

test('a person’s stories play on, and only this device notes them watched', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(seeded).send(
      Message.ClickedStoryAuthor({ accountId: 'a', user: 'b' }),
    )
    expect(Option.getOrUndefined(s.model.stories.viewer)?.status).toBe(
      'Loading',
    )
    s.resolve(
      LoadStories,
      Message.LoadedStories({
        accountId: 'a',
        user: 'b',
        stories: [story('s1'), story('s2')],
      }),
    )
    const viewer = () => Option.getOrThrow(s.model.stories.viewer)
    expect(viewer().index).toBe(0)
    // Watched here, and kept here; no call tells the network.
    expect(s.model.stories.seen['a|b']).toBe(1_700_000_001)
    expect(pending(s)).toContain('StoreSeenStories')
    expect(pending(s)).toContain('StoryTimer')
    expect(pending(s)).not.toContain('ReplyToStory')
    expect(pending(s)).not.toContain('ReactToStory')
    drain(s)
    // Its photo is not here yet: it waits for that.
    const files = s.model.files
    const late = Object.keys(files).map(key => [key, ''])
    s.given({ ...s.model, files: Object.fromEntries(late) }).send(
      Message.EndedStoryTime({ timer: viewer().timer }),
    )
    expect(viewer().index).toBe(0)
    drain(s)
    s.given({ ...s.model, files })
    // Its time ends: the next one.
    s.send(Message.EndedStoryTime({ timer: viewer().timer }))
    expect(viewer().index).toBe(1)
    drain(s)
    // Held, it stays.
    s.send(Message.HeldStory({ held: true }))
    s.send(Message.EndedStoryTime({ timer: viewer().timer }))
    expect(viewer().index).toBe(1)
    s.send(Message.HeldStory({ held: false }))
    drain(s)
    // An old timer's end does nothing.
    s.send(Message.EndedStoryTime({ timer: viewer().timer - 1 }))
    expect(viewer().index).toBe(1)
    // Past the last one, the next person (B was the last): it closes.
    s.send(Message.SteppedStory({ step: 1 }))
    expect(Option.isNone(s.model.stories.viewer)).toBe(true)
    // B now comes after the people not watched.
    expect(names(s.model)).toEqual(['C', 'B'])
    drain(s)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a reply holds the story and goes to its author', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(seeded)
      .send(Message.ClickedStoryAuthor({ accountId: 'a', user: 'c' }))
      .resolve(
        LoadStories,
        Message.LoadedStories({
          accountId: 'a',
          user: 'c',
          stories: [story('s9')],
        }),
      )
    drain(s).send(Message.UpdatedStoryReply({ value: 'nice' }))
    expect(Option.getOrThrow(s.model.stories.viewer).paused).toBe(true)
    s.send(Message.SubmittedStoryReply())
    expect(
      s.pending
        .filter(({ command }) => command.name === 'ReplyToStory')
        .map(({ command }) => command.args),
    ).toEqual([{ accountId: 'a', user: 'c', story: 's9', text: 'nice' }])
    s.resolve(ReplyToStory, Message.SentStoryReply({ user: 'c' }))
    const viewer = Option.getOrThrow(s.model.stories.viewer)
    expect([viewer.reply, viewer.paused, viewer.note]).toEqual([
      '',
      false,
      'Reply sent',
    ])
    drain(s)
  }).pipe(Effect.scoped, Effect.runSync)
})

/** The viewer open on C's story, on `network`. */
const watching = (network: 'telegram' | 'instagram', shown: StoryItem): Model =>
  UiStruct.evolve(seeded, {
    accounts: accounts =>
      accounts.map(account =>
        account.id === 'a' ? { ...account, network } : account,
      ),
    reportedFeatures: [],
    stories: stories => ({
      ...stories,
      viewer: Option.some({
        order: [{ accountId: 'a', user: 'c' }],
        at: 0,
        status: 'Loaded' as const,
        stories: [shown, story('s10')],
        index: 0,
        paused: false,
        timer: 1,
        reply: '',
        sending: false,
        note: '',
      }),
    }),
  })

const asked = (s: Story.Steps<typeof App>) =>
  s.pending
    .filter(({ command }) => command.name === 'ReactToStory')
    .map(({ command }) => command.args)

test('a reaction shows at once, holds its story, and is taken back', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const viewer = () => Option.getOrThrow(s.model.stories.viewer)
    s.given(watching('telegram', story('s9'))).send(
      Message.ClickedStoryReaction({ emoji: '❤' }),
    )
    expect(viewer().stories[0]?.reaction).toBe('❤')
    // The story does not run on under the finger, and a second press waits.
    s.keepPending(ReactToStory).send(
      Message.EndedStoryTime({ timer: viewer().timer }),
    )
    expect(viewer().index).toBe(0)
    s.keepPending(ReactToStory).send(
      Message.ClickedStoryReaction({ emoji: '🔥' }),
    )
    expect(asked(s)).toEqual([
      { accountId: 'a', user: 'c', story: 's9', emoji: '❤' },
    ])
    s.resolve(
      ReactToStory,
      Message.ReactedToStory({ user: 'c', storyId: 's9', emoji: '❤' }),
    )
    expect(pending(s)).toContain('StoryTimer')
    drain(s)
    // The page's own heart is the same one: it takes it back.
    s.send(Message.ClickedStoryReaction({ emoji: '❤️' }))
    expect(asked(s)).toEqual([
      { accountId: 'a', user: 'c', story: 's9', emoji: '' },
    ])
    expect(viewer().stories[0]?.reaction).toBeUndefined()
    s.resolve(
      ReactToStory,
      Message.ReactedToStory({ user: 'c', storyId: 's9', emoji: '' }),
    )
    drain(s)
    s.send(Message.EndedStoryTime({ timer: viewer().timer }))
    expect(viewer().index).toBe(1)
    drain(s)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a refused reaction goes back to the one before, and says so', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const viewer = () => Option.getOrThrow(s.model.stories.viewer)
    const refuse = () =>
      s.resolve(
        ReactToStory,
        Message.FailedStoryReaction({
          storyId: 's9',
          error: 'REACTION_INVALID',
        }),
      )
    s.given(watching('telegram', { ...story('s9'), reaction: '🔥' })).send(
      Message.ClickedStoryReaction({ emoji: '👍' }),
    )
    refuse()
    expect(viewer().stories[0]?.reaction).toBe('🔥')
    expect(viewer().note).toBe('The reaction was not sent')
    drain(s)
    // The next story meanwhile is not held, and the failure is still said.
    s.send(Message.ClickedStoryReaction({ emoji: '👍' }))
    s.keepPending(ReactToStory).send(Message.SteppedStory({ step: 1 }))
    expect(pending(s)).toContain('StoryTimer')
    refuse()
    expect(viewer().index).toBe(1)
    expect(viewer().note).toBe('The reaction was not sent')
    expect(viewer().stories[0]?.reaction).toBe('🔥')
    drain(s)
    // So it is with the viewer closed.
    s.send(Message.SteppedStory({ step: -1 }))
    drain(s).send(Message.ClickedStoryReaction({ emoji: '👍' }))
    s.keepPending(ReactToStory).send(Message.ClosedStories())
    refuse()
    expect(s.model.notice).toBe('The reaction was not sent')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a network that takes no reaction back is not asked to', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(watching('instagram', { ...story('s9'), reaction: '❤️' })).send(
      Message.ClickedStoryReaction({ emoji: '❤️' }),
    )
    expect(asked(s)).toEqual([])
    expect(Option.getOrThrow(s.model.stories.viewer).stories[0]?.reaction).toBe(
      '❤️',
    )
    s.send(Message.ClickedStoryReaction({ emoji: '🔥' }))
    expect(asked(s)).toHaveLength(1)
    s.resolve(
      ReactToStory,
      Message.ReactedToStory({ user: 'c', storyId: 's9', emoji: '🔥' }),
    )
    drain(s)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a story offers what its network takes, the given one among them', () => {
  expect(storyReactions(story('s1')).quick).toEqual(['❤️', '🔥', '👍', '😂'])
  const telegram = {
    ...story('s1'),
    reactions: ['👍', '❤', '🥰', '🔥', '🎉', '🤣'],
  }
  expect(storyReactions(telegram).quick).toEqual(['❤', '🔥', '👍', '🥰'])
  expect(storyReactions({ ...telegram, reaction: '🤣' }).quick).toEqual([
    '❤',
    '🔥',
    '👍',
    '🤣',
  ])
  expect(storyReactions({ ...telegram, reaction: '🌭' }).quick).toContain('🌭')
  expect(storyReactions({ ...story('s1'), reactions: ['💚'] }).quick).toEqual([
    '💚',
  ])
})

test('all the reactions open while the story waits', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    const reactions = ['👍', '❤', '🥰', '🔥', '🎉', '🤣']
    s.given(watching('telegram', { ...story('s9'), reactions, reaction: '❤️' }))
      .expectMount(StoryGestures({ paused: false }))
      .expect(HtmlLocator.role('button', { name: 'React ❤' }))
      .toHaveAttribute('aria-pressed', 'true')
      .expect(HtmlLocator.role('button', { name: 'React 🎉' }))
      .toBeAbsent()
      .click(HtmlLocator.role('button', { name: 'More reactions' }))
      .expect(HtmlLocator.role('button', { name: 'React 🎉' }))
      .toHaveAttribute('aria-pressed', 'false')
      .expect(HtmlLocator.role('button', { name: 'Fewer reactions' }))
      .toExist()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a post opens in the viewer, and its link goes to a chat', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const album = [line('p1', 'an album'), line('p2', '')]
    s.given(
      UiStruct.evolve(seeded, {
        maybeOpenChatId: Option.some('a:b'),
        profile: Option.some({
          chatId: 'a:b',
          tab: 'media' as const,
          counts: {},
          topics: [],
          items: [],
          status: 'Loaded' as const,
        }),
      }),
    ).send(Message.ClickedProfileTab({ tab: 'posts' }))
    expect(
      s.pending
        .filter(({ command }) => command.name === 'LoadPosts')
        .map(({ command }) => command.args),
    ).toEqual([{ accountId: 'a', chatId: 'a:b', known: 'b' }])
    s.resolve(
      LoadPosts,
      Message.LoadedPosts({
        chatId: 'a:b',
        posts: [
          { lines: album, link: 'https://example.org/p/1' },
          { lines: [line('p3', 'words', false)], link: '' },
        ],
      }),
    )
    drain(s).send(Message.ClickedPost({ index: 0 }))
    expect(Option.getOrUndefined(s.model.viewer)).toEqual({
      chatId: 'a:b',
      messageId: 'p1',
      gallery: true,
    })
    drain(s).send(Message.SteppedViewer({ step: 1 }))
    expect(Option.getOrUndefined(s.model.viewer)?.messageId).toBe('p2')
    drain(s).send(Message.ClickedSendLink())
    expect(Option.isNone(s.model.viewer)).toBe(true)
    expect(Option.getOrUndefined(s.model.forward)?.text).toBe(
      'https://example.org/p/1',
    )
    s.send(Message.ChoseForwardChat({ chatId: 'w:1' }))
    const sent = s.pending.find(
      ({ command }) => command.name === ForwardAcross.name,
    )
    expect(sent?.command.args).toMatchObject({
      to: { accountId: 'w', chatId: 'w:1' },
      lines: [{ text: 'https://example.org/p/1' }],
    })
    s.resolve(
      ForwardAcross,
      Message.FinishedForward({ job: 'f1', sent: [], failed: [] }),
    ).resolve(WatchForward, Message.GotForwardStage({ job: 'f1' }))
  }).pipe(Effect.scoped, Effect.runSync)
})

/** B's profile, on its posts. */
const onPosts = (lines: ReadonlyArray<ChatLine>): Model =>
  UiStruct.evolve(seeded, {
    maybeOpenChatId: Option.some('a:b'),
    profile: Option.some({
      chatId: 'a:b',
      tab: 'posts' as const,
      counts: {},
      topics: [],
      items: [],
      status: 'Loaded' as const,
    }),
    stories: {
      ...seeded.stories,
      posts: Option.some({
        chatId: 'a:b',
        status: 'Loaded' as const,
        posts: [{ lines: [...lines], link: 'https://example.org/p/2' }],
      }),
    },
  })

const viewerDialog = HtmlLocator.role('dialog', { name: 'Media viewer' })

test('a post of words alone opens in full, and its link goes to a chat', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      onPosts([line('p3', 'only words', false), line('p4', 'more', false)]),
    )
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(EmojiField({ text: '' }))
      .click(HtmlLocator.role('button', { name: 'Post: only words' }))
      .expect(viewerDialog)
      .toHaveText(/only words/)
      .click(HtmlLocator.role('button', { name: 'Next' }))
      .expect(viewerDialog)
      .toHaveText(/more/)
      .click(HtmlLocator.role('button', { name: 'Send to chat' }))
      .expect(viewerDialog)
      .toBeAbsent()
      .expect(HtmlLocator.role('dialog', { name: 'Forward to' }))
      .toHaveText(/Send to…/)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a post whose picture has not loaded opens with its words', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(onPosts([line('p5', 'a photo post')]))
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(EmojiField({ text: '' }))
      .click(HtmlLocator.role('button', { name: 'Post: a photo post' }))
      .expectMount(ZoomPhoto({ id: 'p5' }))
      .resolve(LoadFile, Message.LoadedFile({ key: 'a:5', url: 'failed' }))
      .expectMount(WatchFailed({ key: 'a:5' }))
      .expect(viewerDialog)
      .toHaveText(/a photo post/)
      .expect(HtmlLocator.role('button', { name: 'Tap to load again' }))
      .toExist()
      .click(HtmlLocator.role('button', { name: 'Send to chat' }))
      .expect(HtmlLocator.role('dialog', { name: 'Forward to' }))
      .toExist()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a story of words alone shows them', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(seeded)
      .click(HtmlLocator.role('button', { name: 'Stories of C' }))
      .expectMount(StoryGestures({ paused: false }))
      .resolve(
        LoadStories,
        Message.LoadedStories({
          accountId: 'a',
          user: 'c',
          stories: [{ ...story('s9'), line: line('s9', 'said it', false) }],
        }),
      )
      .expectMount(StoryGestures({ paused: false }))
      .resolve(StoreSeenStories, Message.CompletedQuietly())
      .expect(HtmlLocator.role('dialog', { name: 'Stories' }))
      .toHaveText(/said it/)
      .click(HtmlLocator.role('button', { name: 'Close stories' }))
      .resolve(StoryTimer, Message.EndedStoryTime({ timer: 0 }))
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the profile photo opens the person’s photos', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(
      UiStruct.evolve(seeded, {
        profile: Option.some({
          chatId: 'a:b',
          tab: 'media' as const,
          counts: {},
          topics: [],
          items: [],
          status: 'Loaded' as const,
        }),
      }),
    ).send(Message.ClickedProfilePhotos())
    s.resolve(
      LoadProfilePhotos,
      Message.LoadedProfilePhotos({
        chatId: 'a:b',
        title: 'B',
        lines: [line('ph1', ''), line('ph2', '')],
      }),
    )
    expect(Option.getOrUndefined(s.model.viewer)).toEqual({
      chatId: 'a:b',
      messageId: 'ph1',
      gallery: true,
    })
    drain(s)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the row shows each person, a watched one grey', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(seeded, {
        stories: { ...seeded.stories, seen: { 'a|b': 100 } },
      }),
    )
      .expect(HtmlLocator.role('button', { name: 'Stories of C' }))
      .toHaveAttribute('data-seen', 'false')
      .expect(HtmlLocator.role('button', { name: 'Stories of B' }))
      .toHaveAttribute('data-seen', 'true')
  }).pipe(Effect.scoped, Effect.runSync)
})
