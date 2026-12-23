// main.ts first: the page's modules import each other.
import './main'
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import type { ChatLine } from './chatFace'
import { App, Message, type Model, backMessage, initialModel } from './main'
import { ChangeOwnPhotos, LoadOwnPhotos } from './ownPhotos'

const photo = (id: string): ChatLine => ({
  id,
  text: '',
  mine: true,
  time: '12:00',
  date: 1_700_000_000,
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
      ],
    },
  ],
  reportedFeatures: [
    { network: 'telegram', features: ['ownPhotos', 'profilePhotos'] },
  ],
  selectedAccountId: 'a',
  connection: { a: 'Ready' },
})

const sent = (
  s: Story.Steps<typeof App>,
  name: string,
): ReadonlyArray<unknown> =>
  s.pending
    .filter(({ command }) => command.name === name)
    .map(({ command }) => command.args)

test('A’s own photos: one made current, one deleted, one change at a time', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(seeded).send(Message.ClickedOwnPhotos({ accountId: 'a' }))
    expect(sent(s, 'LoadOwnPhotos')).toEqual([{ accountId: 'a' }])
    s.resolve(
      LoadOwnPhotos,
      Message.LoadedOwnPhotos({
        accountId: 'a',
        photos: [photo('p2'), photo('p1')],
      }),
    )
    const panel = () => Option.getOrThrow(s.model.ownPhotos)
    expect(panel().status).toBe('Loaded')
    s.send(Message.ClickedSetOwnPhoto({ photo: 'p1' }))
    expect(panel().status).toBe('Busy')
    expect(sent(s, 'ChangeOwnPhotos')).toEqual([
      { accountId: 'a', change: { _tag: 'Set', photo: 'p1' } },
    ])
    // A second tap while the first goes is not sent.
    s.keepPending(ChangeOwnPhotos).send(
      Message.ClickedDeleteOwnPhoto({ photo: 'p2' }),
    )
    expect(sent(s, 'ChangeOwnPhotos')).toHaveLength(1)
    s.resolve(
      ChangeOwnPhotos,
      Message.LoadedOwnPhotos({
        accountId: 'a',
        photos: [photo('p1'), photo('p2')],
      }),
    )
    expect(panel().photos.map(line => line.id)).toEqual(['p1', 'p2'])
    s.send(Message.ClickedDeleteOwnPhoto({ photo: 'p2' }))
    expect(sent(s, 'ChangeOwnPhotos')).toEqual([
      { accountId: 'a', change: { _tag: 'Delete', photo: 'p2' } },
    ])
    s.resolve(
      ChangeOwnPhotos,
      Message.LoadedOwnPhotos({ accountId: 'a', photos: [photo('p1')] }),
    )
    expect(panel().photos.map(line => line.id)).toEqual(['p1'])
    // Opened from the settings: Escape and Back close it, not them.
    s.given(UiStruct.evolve(s.model, { settingsOpen: true }))
    const back = Option.getOrThrow(backMessage(s.model))
    expect(back).toEqual(Message.ClosedOwnPhotos())
    s.send(back)
    expect(Option.isNone(s.model.ownPhotos)).toBe(true)
    expect(s.model.settingsOpen).toBe(true)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a group’s photo: the network’s refusal shows, and the photos stay', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(
      UiStruct.evolve(seeded, {
        maybeOpenChatId: Option.some('a:g'),
        profile: Option.some({
          chatId: 'a:g',
          tab: 'media' as const,
          counts: {},
          topics: [],
          items: [],
          status: 'Loaded' as const,
        }),
      }),
    ).send(Message.ClickedChatOwnPhotos())
    expect(sent(s, 'LoadOwnPhotos')).toEqual([
      { accountId: 'a', chatId: 'a:g' },
    ])
    s.resolve(
      LoadOwnPhotos,
      Message.LoadedOwnPhotos({
        accountId: 'a',
        chatId: 'a:g',
        photos: [photo('g1')],
      }),
    )
    s.send(Message.ClickedDeleteOwnPhoto({ photo: 'g1' }))
    expect(sent(s, 'ChangeOwnPhotos')).toEqual([
      {
        accountId: 'a',
        chatId: 'a:g',
        change: { _tag: 'Delete', photo: 'g1' },
      },
    ])
    s.resolve(
      ChangeOwnPhotos,
      Message.FailedOwnPhotos({
        accountId: 'a',
        chatId: 'a:g',
        error: 'Only the group’s admins may change its photo',
      }),
    )
    const panel = Option.getOrThrow(s.model.ownPhotos)
    expect([panel.status, panel.note]).toEqual([
      'Loaded',
      'Only the group’s admins may change its photo',
    ])
    expect(panel.photos.map(line => line.id)).toEqual(['g1'])
  }).pipe(Effect.scoped, Effect.runSync)
})

const open = (chatId?: string): Model =>
  UiStruct.evolve(seeded, {
    ownPhotos: Option.some({
      accountId: 'a',
      ...(chatId === undefined ? {} : { chatId }),
      title: chatId === undefined ? 'Me' : 'Test group',
      status: 'Loaded' as const,
      photos: [photo('p2'), photo('p1')],
      note: '',
    }),
  })

test('A’s own older photo can be made current; a group’s cannot', () => {
  Effect.gen(function* () {
    const own = yield* HtmlScene.make(App, {})
    own
      .given(open())
      .expect(HtmlLocator.role('dialog', { name: 'Photos' }))
      .toExist()
      .expect(HtmlLocator.role('button', { name: 'Set photo 2' }))
      .toExist()
      .expect(HtmlLocator.role('button', { name: 'Delete current photo' }))
      .toExist()
      .expect(HtmlLocator.label('Add photo'))
      .toExist()
    const group = yield* HtmlScene.make(App, {})
    group
      .given(open('a:g'))
      .expect(HtmlLocator.role('button', { name: 'Set photo 2' }))
      .toBeAbsent()
      .expect(HtmlLocator.role('button', { name: 'Delete photo 2' }))
      .toExist()
  }).pipe(Effect.scoped, Effect.runSync)
})
