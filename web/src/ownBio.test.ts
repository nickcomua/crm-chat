import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { LoadChatProfile, LoadSharedCounts, LoadSharedMedia } from './commands'
import { EmojiField } from './emojiField'
import { SwipeGestures } from './gestures'
// main.ts first: the page's modules import each other.
import { App, BACK_EVENT, Message, type Model, initialModel } from './main'
import { LoadOwnBio, RefreshOwnBio, SaveOwnBio, bioLength } from './ownBio'
import { LoadPersonOfChat } from './people'
import { bioOf, isLongBio } from './profileBio'
import { LeavePlace } from './whoPlace'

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
      ],
    },
  ],
  reportedFeatures: [
    { network: 'telegram', features: ['ownBio', 'people', 'profile'] },
  ],
  selectedAccountId: 'a',
  connection: { a: 'Ready' },
})

const oneLine = (text: string) => ({ text, limit: 10, oneLine: true })

const saves = (s: Story.Steps<typeof App>): ReadonlyArray<unknown> =>
  s.pending
    .filter(({ command }) => command.name === 'SaveOwnBio')
    .map(({ command }) => command.args)

test('the length is in characters, without the space around', () => {
  expect(bioLength(' a🌱é \n')).toBe(3)
})

test('A’s own bio: too long is not sent, a refusal keeps what was written', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const panel = () => Option.getOrThrow(s.model.ownBio)
    s.given(seeded).send(Message.ClickedOwnBio({ accountId: 'a' }))
    s.resolve(
      LoadOwnBio,
      Message.LoadedOwnBio({ accountId: 'a', bio: oneLine('Tea') }),
    )
    expect(panel()).toMatchObject({ status: 'Loaded', text: 'Tea' })
    // The same text again is nothing to save.
    s.send(Message.ClickedSaveOwnBio())
    expect(saves(s)).toEqual([])
    s.send(Message.UpdatedOwnBio({ value: 'eleven char' }))
    s.send(Message.ClickedSaveOwnBio())
    expect(saves(s)).toEqual([])
    // Its lines become one, as the network has them.
    s.send(Message.UpdatedOwnBio({ value: 'Tea\nmaps ' }))
    s.send(Message.ClickedSaveOwnBio())
    expect(saves(s)).toEqual([{ accountId: 'a', text: 'Tea maps' }])
    s.resolve(
      SaveOwnBio,
      Message.FailedOwnBio({ accountId: 'a', error: 'Not now' }),
    )
    expect(panel()).toMatchObject({
      status: 'Loaded',
      text: 'Tea maps ',
      note: 'Not now',
      saved: { text: 'Tea' },
    })
    s.send(Message.ClickedSaveOwnBio())
    s.resolve(
      SaveOwnBio,
      Message.SavedOwnBio({ accountId: 'a', bio: oneLine('Tea maps') }),
    )
    expect(Option.isNone(s.model.ownBio)).toBe(true)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a stored bio shows at once, and the network’s own takes its place', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const panel = () => Option.getOrThrow(s.model.ownBio)
    const open = () =>
      s.send(Message.ClickedOwnBio({ accountId: 'a' })).resolve(
        LoadOwnBio,
        Message.LoadedOwnBio({
          accountId: 'a',
          bio: { ...oneLine('Old'), stored: true },
        }),
      )
    const refreshed = Message.RefreshedOwnBio({
      accountId: 'a',
      bio: oneLine('Tea'),
    })
    s.given(seeded)
    open()
    expect(panel()).toMatchObject({ status: 'Loaded', text: 'Old' })
    s.resolve(RefreshOwnBio, refreshed)
    expect(panel()).toMatchObject({ text: 'Tea', saved: { text: 'Tea' } })
    // What was written meanwhile stays.
    s.send(Message.ClosedOwnBio())
    open()
    s.keepPending(RefreshOwnBio).send(Message.UpdatedOwnBio({ value: 'Maps' }))
    s.resolve(RefreshOwnBio, refreshed)
    expect(panel()).toMatchObject({ text: 'Maps', saved: { text: 'Tea' } })
    // Offline, the stored one stays.
    s.send(Message.ClosedOwnBio())
    open()
    s.resolve(RefreshOwnBio, Message.CompletedQuietly())
    expect(panel()).toMatchObject({ status: 'Loaded', text: 'Old', note: '' })
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a bio that did not load is not there to overwrite', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(seeded).send(Message.ClickedOwnBio({ accountId: 'a' }))
    s.resolve(
      LoadOwnBio,
      Message.FailedOwnBio({ accountId: 'a', error: 'No connection' }),
    )
    expect(Option.getOrThrow(s.model.ownBio)).toMatchObject({
      status: 'Failed',
      note: 'No connection',
    })
    s.send(Message.UpdatedOwnBio({ value: 'x' }))
    s.send(Message.ClickedSaveOwnBio())
    expect(saves(s)).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the panel counts, says when it is too long, and Back closes it', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(seeded, {
        ownBio: Option.some({
          accountId: 'a',
          title: 'Me',
          status: 'Loaded' as const,
          saved: oneLine('Tea'),
          text: 'twelve chars',
          note: '',
        }),
      }),
    )
      .expect(HtmlLocator.role('dialog', { name: 'Bio' }))
      .toHaveText(/Too long by 2.*12 \/ 10/s)
      .expect(HtmlLocator.role('button', { name: 'Save' }))
      .toBeDisabled()
      .fireCustomEvent(BACK_EVENT)
      .expect(HtmlLocator.role('dialog', { name: 'Bio' }))
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a profile has one bio, whichever answer it is in', () => {
  const info = { username: '', phone: '', bio: ' From the chat ', members: 0 }
  const person = {
    user: 'b',
    name: 'B',
    bio: 'From the card',
    relation: 'none' as const,
  }
  expect(bioOf(info, person)).toBe('From the chat')
  expect(bioOf({ ...info, bio: '' }, person)).toBe('From the card')
  expect(bioOf(undefined, person)).toBe('From the card')
  expect(bioOf(undefined, undefined)).toBe('')
  expect(isLongBio('a\n'.repeat(9))).toBe(true)
  expect(isLongBio('a')).toBe(false)
})

test('a profile opened again shows what was last heard, and asks again', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const info = {
      username: '',
      phone: '+15550001111',
      bio: 'Tea',
      members: 0,
    }
    s.given(seeded)
      .send(Message.LoadedChatProfile({ chatId: 'a:b', info }))
      .send(Message.ClickedChatInfo({ chatId: 'a:b' }))
    expect(Option.getOrThrow(s.model.profile).info).toEqual(info)
    s.resolve(LeavePlace, Message.CompletedQuietly())
      .resolve(
        LoadChatProfile,
        Message.LoadedChatProfile({
          chatId: 'a:b',
          info: { ...info, bio: 'Coffee' },
        }),
      )
      .resolve(
        LoadSharedMedia,
        Message.FailedSharedMedia({ chatId: 'a:b', tab: 'media' }),
      )
      .resolve(LoadSharedCounts, Message.CompletedQuietly())
      .resolve(LoadPersonOfChat, Message.CompletedQuietly())
    expect(Option.getOrThrow(s.model.profile).info?.bio).toBe('Coffee')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a long bio opens and closes, its links open, a group’s is its description', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    const profile = {
      tab: 'media' as const,
      counts: {},
      topics: [],
      items: [],
      status: 'Loaded' as const,
    }
    const bio = `See https://example.com/a\n${'words '.repeat(80)}`
    s.given(
      UiStruct.evolve(seeded, {
        maybeOpenChatId: Option.some('a:g'),
        profile: Option.some({
          ...profile,
          chatId: 'a:g',
          info: { username: '', phone: '+15550001111', bio, members: 2 },
        }),
      }),
    )
      .expect(HtmlLocator.role('complementary', { name: 'Profile' }))
      .toHaveText(/Description.*(?<!\+)\+15550001111/s)
      .expect(HtmlLocator.role('link', { name: 'https://example.com/a' }))
      .toExist()
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(EmojiField({ text: '' }))
      .click(HtmlLocator.role('button', { name: 'Show more' }))
      .click(HtmlLocator.role('button', { name: 'Show less' }))
      .expect(HtmlLocator.role('button', { name: 'Show more' }))
      .toExist()
  }).pipe(Effect.scoped, Effect.runSync)
})
