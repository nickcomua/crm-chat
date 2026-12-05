import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { Html } from 'effect/ui/html'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Locator, Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import {
  type AvatarConfig,
  DemoComponent,
  Image,
  Message,
  Model,
  avatarColor,
  initials,
  view,
} from './avatar'

const makeAvatarComponent = (config: AvatarConfig, initialSource: string) =>
  Html.component({
    name: 'AvatarTest',
    model: Model,
    message: Message,
  }).make({
    init: () => ({ image: Image.Pending({ source: initialSource }) }),
    update: {
      FailedLoadImage: ($, { source }) =>
        $.evolve({ image: Image.Failed({ source }) }),
    },
    view: (h, model) => view(model, config, h),
  })

test('initials use the first letters of the first two words', () => {
  expect(initials('Nick Korniichuk')).toBe('NK')
  expect(initials('ada')).toBe('A')
  expect(initials('')).toBe('?')
  expect(initials('   ')).toBe('?')
  expect(initials('іван петренко')).toBe('ІП')
})

test('numeric peer ids use Telegram abs(id) % 7 colors', () => {
  expect(avatarColor('0')).toBe('#e17076')
  expect(avatarColor('1')).toBe('#faa774')
  expect(avatarColor('7')).toBe('#e17076')
  expect(avatarColor('8')).toBe('#faa774')
  expect(avatarColor('-1')).toBe('#faa774')
  expect(avatarColor('Ada Lovelace')).toBe(avatarColor('Ada Lovelace'))
})

test('a failed image records the source that failed', () => {
  const source = 'https://cdn.example/ada.png'
  const Avatar = makeAvatarComponent(
    { name: 'Ada Lovelace', peerId: '0', source: Option.some(source) },
    source,
  )
  Effect.gen(function* () {
    const s = yield* Story.make(Avatar, {})
    s.send(Message.FailedLoadImage({ source }))
    expect(s.model.image._tag).toBe('Failed')
    if (s.model.image._tag === 'Failed') {
      expect(s.model.image.source).toBe(source)
    }
    s.send(Message.FailedLoadImage({ source: 'https://cdn.example/next.png' }))
    expect(s.model.image._tag).toBe('Failed')
    if (s.model.image._tag === 'Failed') {
      expect(s.model.image.source).toBe('https://cdn.example/next.png')
    }
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a pending photo keeps its accessible name and is not a tab stop', () => {
  const source = 'https://cdn.example/ada.png'
  const Avatar = makeAvatarComponent(
    { name: 'Ada Lovelace', peerId: '0', source: Option.some(source) },
    source,
  )
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(Avatar, {})
    s.expect(Locator.attr('alt', 'Ada Lovelace'))
      .toHaveAttribute('src', source)
      .expect(Locator.attr('alt', 'Ada Lovelace'))
      .toHaveAttribute('tabindex', false)
      .expect(Locator.className('ui-avatar-fallback'))
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a failed photo falls back to colored initials', () => {
  const source = 'https://cdn.example/ada.png'
  const Avatar = makeAvatarComponent(
    { name: 'Ada Lovelace', peerId: '0', source: Option.some(source) },
    source,
  )
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(Avatar, {})
    s.given({ image: Image.Failed({ source }) })
      .expect(Locator.attr('alt', 'Ada Lovelace'))
      .toBeAbsent()
      .expect(HtmlLocator.role('img', { name: 'Ada Lovelace' }))
      .toHaveText('AL')
      .expect(HtmlLocator.role('img', { name: 'Ada Lovelace' }))
      .toHaveStyle({ backgroundColor: '#e17076' })
      .expect(HtmlLocator.role('img', { name: 'Ada Lovelace' }))
      .toHaveAttribute('tabindex', false)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('an image-less peer renders initials immediately', () => {
  const Avatar = makeAvatarComponent(
    { name: 'Book club', peerId: '3', source: Option.none() },
    '',
  )
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(Avatar, {})
    s.expect(HtmlLocator.role('img', { name: 'Book club' }))
      .toHaveText('BC')
      .expect(HtmlLocator.role('img', { name: 'Book club' }))
      .toHaveStyle({ backgroundColor: '#7bc862' })
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a stale failure does not hide a newer photo', () => {
  const Avatar = makeAvatarComponent(
    {
      name: 'Ada Lovelace',
      peerId: '1',
      source: Option.some('https://cdn.example/new.png'),
    },
    'https://cdn.example/old.png',
  )
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(Avatar, {})
    s.given({ image: Image.Failed({ source: 'https://cdn.example/old.png' }) })
      .expect(Locator.attr('alt', 'Ada Lovelace'))
      .toHaveAttribute('src', 'https://cdn.example/new.png')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the demo shows a photo and two initial avatars', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(DemoComponent, {})
    s.expect(Locator.attr('alt', 'Nick Korniichuk'))
      .toExist()
      .expect(HtmlLocator.role('img', { name: 'Ada Lovelace' }))
      .toHaveText('AL')
      .expect(HtmlLocator.role('img', { name: 'Book club' }))
      .toHaveText('BC')
  }).pipe(Effect.scoped, Effect.runSync)
})
