import { expect, test } from 'vitest'

import { emojiImage, emojiSections, onlyEmoji, pieces } from './emoji'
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

test('every emoji is found in a text, as one exact search would find them', () => {
  // What a text is searched for, in one go: right, and far too slow for
  // WebKitGTK (emoji.ts).
  const exact = new RegExp(
    String.raw`\p{RGI_Emoji}|\p{Extended_Pictographic}\uFE0F?`,
    'gv',
  )
  const drawn = (text: string) =>
    pieces(text).flatMap(piece => (piece.kind === 'emoji' ? [piece.emoji] : []))
  const all = emojiSections.flatMap(section => section.emoji)
  expect(all.length).toBeGreaterThan(1_000)
  const odd = ['🇺', '🏽', '1', '#', '\u200D', '\uFE0F', '\u20E3', 'я', '—', ' ']
  // Every third is enough, next to others from all over the set.
  all.forEach((emoji, index) => {
    if (index % 3 !== 0) {
      return
    }
    const text = [
      odd[index % odd.length],
      emoji,
      odd[(index * 7) % odd.length],
      all[(index * 31) % all.length],
      emoji.replaceAll('\uFE0F', ''),
    ].join('')
    expect(drawn(text)).toEqual(
      [...text.matchAll(exact)]
        .map(match => match[0])
        .filter(
          found => !/^[©®™]$/.test(found) && emojiImage(found) !== undefined,
        ),
    )
  })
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
    markdownOf(
      'bold link secret 😀 plain',
      [
        { offset: 0, length: 4, type: 'bold' },
        { offset: 5, length: 4, type: 'textUrl', url: 'https://telegram.org' },
        { offset: 10, length: 6, type: 'spoiler' },
        { offset: 10, length: 6, type: 'italic' },
        { offset: 17, length: 2, type: 'customEmoji', id: '1' },
      ],
      'telegram',
    ),
  ).toBe('**bold** [link](https://telegram.org) ||__secret__|| 😀 plain')
  expect(markdownOf('plain', undefined, 'telegram')).toBe('plain')
  const lines = 'a u\nq1\nq2\nz'
  const kinds = [
    { offset: 2, length: 1, type: 'underline' },
    { offset: 4, length: 5, type: 'quote' },
  ]
  expect(markdownOf(lines, kinds, 'telegram')).toBe('a <u>u</u>\n> q1\n> q2\nz')
  expect(markdownOf(lines, kinds, 'discord')).toBe('a __u__\n> q1\n> q2\nz')
})

test('a sign asked for as text stays one', () => {
  expect(pieces('a ↔\uFE0E b')).toEqual([{ kind: 'text', text: 'a ↔\uFE0E b' }])
  expect(pieces('a ↔ b').map(piece => piece.kind)).toContain('emoji')
})
