import { expect, test } from 'vitest'

import { emojiImage, onlyEmoji, pieces } from './emoji'
import { markdownOf, veiled } from './richText'

test('emoji are Apple images and the rest stays text', () => {
  expect(pieces('hi 👍🏽 there')).toEqual([
    { kind: 'text', text: 'hi ' },
    { kind: 'emoji', emoji: '👍🏽', src: '/emoji/1f44d-1f3fd.webp' },
    { kind: 'text', text: ' there' },
  ])
  // A family, a flag and a keycap are one image each.
  expect(pieces('👨‍👩‍👧🇺🇦1️⃣').map(piece => piece.kind)).toEqual([
    'emoji',
    'emoji',
    'emoji',
  ])
  // A heart sent without the presentation selector is still one.
  expect(emojiImage('❤')).toBe('/emoji/2764-fe0f.webp')
  expect(pieces('❤').map(piece => piece.kind)).toEqual(['emoji'])
  // ©, digits and plain text stay text.
  expect(pieces('© 2026 #1')).toEqual([{ kind: 'text', text: '© 2026 #1' }])
  expect(pieces('')).toEqual([])
})

test('a message of up to three emoji alone shows big', () => {
  expect(onlyEmoji('😀')).toBe(1)
  expect(onlyEmoji(' 😀 🎉 ')).toBe(2)
  expect(onlyEmoji('😀🎉👍🏽')).toBe(3)
  expect(onlyEmoji('😀🎉👍🏽❤')).toBe(0)
  expect(onlyEmoji('ok 😀')).toBe(0)
  expect(onlyEmoji('')).toBe(0)
})

test('previews veil spoilers', () => {
  expect(
    veiled('ab secret 😀 x', [{ offset: 3, length: 9, type: 'spoiler' }]),
  ).toBe('ab ▒▒▒▒▒▒ ▒ x')
  expect(veiled('plain', undefined)).toBe('plain')
})

test('an edited message keeps its formatting as markdown', () => {
  expect(
    markdownOf('bold link secret 😀 plain', [
      { offset: 0, length: 4, type: 'bold' },
      { offset: 5, length: 4, type: 'textUrl', url: 'https://telegram.org' },
      { offset: 10, length: 6, type: 'spoiler' },
      { offset: 10, length: 6, type: 'italic' },
      { offset: 17, length: 2, type: 'customEmoji', id: '1' },
    ]),
  ).toBe('**bold** [link](https://telegram.org) ||__secret__|| 😀 plain')
  expect(markdownOf('plain', undefined)).toBe('plain')
})
