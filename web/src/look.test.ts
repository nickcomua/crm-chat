import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { expect, test } from 'vitest'

import {
  byHand,
  chatStyle,
  inHours,
  lookStyle,
  readableOn,
  usualLook,
} from './look'
// main.ts first: the page's modules import each other.
import { type Model, initialModel } from './main'

const withLook = (look: Partial<typeof usualLook>): Model =>
  UiStruct.evolve(initialModel, {
    settings: settings => ({ ...settings, look: { ...usualLook, ...look } }),
  })

test('night by the clock may pass midnight', () => {
  const at = (hour: number) => inHours(hour * 60, '22:00', '07:00')
  expect([21, 22, 0, 6, 7].map(at)).toEqual([false, true, true, true, false])
  expect(inHours(13 * 60, '12:00', '14:00')).toBe(true)
  expect(inHours(14 * 60, '12:00', '14:00')).toBe(false)
})

test('the usual look sets nothing over the page’s own', () => {
  expect(lookStyle(initialModel)).toBe('')
  expect(lookStyle(withLook({ text: 22 }))).toBe('--tg-text-size: 22px')
})

test('a kept name that is no longer offered is the usual look', () => {
  expect(lookStyle(withLook({ colour: 'gone', wallpaper: 'gone' }))).toBe('')
})

test('the day and night button takes night back into the person’s hand', () => {
  const { settings } = withLook({ night: 'device' })
  expect(byHand(settings).look?.night).toBe('hand')
})

test('a chat’s look takes colours only from the network', () => {
  const colours = {
    accent: '#112233',
    mine: ['#ffffff'],
    background: ['#abcdef', 'url(https://example.org/)'],
  }
  const model: Model = {
    ...initialModel,
    maybeOpenChatId: Option.some('a:1'),
    chatLooks: {
      themes: { a: [{ id: 't', name: 'T', day: colours, night: colours }] },
      ofChat: { 'a:1': 't' },
    },
  }
  const style = chatStyle(model, 'a:1')
  expect(style).toContain('--tg-primary: #112233')
  expect(style).toContain('background: #abcdef')
  expect(style).not.toContain('url')
  expect(chatStyle(model, 'a:2')).toBe('')
})

test('links and the time are seen on a bubble of the accent’s own colour', () => {
  const styled = (accent: string, mine: string) => {
    const colours = { accent, mine: [mine], background: [] }
    const theme = { id: '1', name: 'Ocean', day: colours, night: colours }
    return chatStyle(
      UiStruct.evolve(initialModel, {
        chatLooks: () => ({ themes: { a: [theme] }, ofChat: { 'a:1': '1' } }),
      }),
      'a:1',
    )
  }
  expect(styled('#1b5560', '#1b5560')).toContain('--tg-link-out: #ffffff')
  expect(styled('#1b5560', '#ffffff')).not.toContain('--tg-link-out: #ffffff')
})

test('the text on a bubble is the one that can be read', () => {
  expect(readableOn('#ffffff')).toBe('#222222')
  expect(readableOn('#1b5560')).toBe('#ffffff')
})
