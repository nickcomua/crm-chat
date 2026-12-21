import { describe, expect, test } from 'vitest'

import { withLinks } from './textLinks'

const links = (text: string) =>
  (withLinks(text, undefined) ?? []).map(({ type, offset, length }) => [
    type,
    text.slice(offset, offset + length),
  ])

describe('the links in plain text', () => {
  test.each([
    ['see https://example.com/a?b=1#c now', 'https://example.com/a?b=1#c'],
    ['HTTP://EXAMPLE.COM', 'HTTP://EXAMPLE.COM'],
    ['(see https://example.com/a).', 'https://example.com/a'],
    [
      'https://en.wikipedia.org/wiki/A_(b)',
      'https://en.wikipedia.org/wiki/A_(b)',
    ],
    ['here:https://example.com, ok', 'https://example.com'],
    ['<https://example.com/x>', 'https://example.com/x'],
    ['**https://example.com/x**', 'https://example.com/x'],
    ['http://localhost:3000/a', 'http://localhost:3000/a'],
    ['www.example.museum', 'www.example.museum'],
    ['go to example.com.', 'example.com'],
    ['youtu.be/dQw4w9WgXcQ!', 'youtu.be/dQw4w9WgXcQ'],
    ['смотри https://пример.рф/путь', 'https://пример.рф/путь'],
    ['😀 instagram.com/p/abc', 'instagram.com/p/abc'],
  ])('%s', (text, link) => {
    expect(links(text)).toEqual([['url', link]])
  })

  test('several, and an address', () => {
    expect(links('a.com b https://b.org/x me.you+1@mail.example.com')).toEqual([
      ['url', 'a.com'],
      ['url', 'https://b.org/x'],
      ['email', 'me.you+1@mail.example.com'],
    ])
  })

  test.each([
    'ok.no',
    'call.me',
    'e.g. this',
    'main.rs and notes.md',
    '3.14',
    'wait...what',
    'https://',
    '@some.company',
    'v1.2.3',
  ])('none in: %s', text => {
    expect(withLinks(text, undefined)).toBeUndefined()
  })

  test('not where the network marked one, nor in code', () => {
    const marked = [{ type: 'url', offset: 0, length: 9 }]
    expect(withLinks('a.com/b/c', marked)).toBe(marked)
    const code = [{ type: 'code', offset: 0, length: 5 }]
    expect(withLinks('a.com', code)).toBe(code)
  })

  test('formatting stays beside a found link', () => {
    const bold = { type: 'bold', offset: 0, length: 4 }
    expect(withLinks('look a.com', [bold])).toEqual([
      bold,
      { type: 'url', offset: 5, length: 5 },
    ])
  })

  test('a long text does not stall the page', () => {
    const started = performance.now()
    for (const part of [
      'a',
      'a.',
      'a-',
      'a@',
      'www.',
      'https://a.b/)',
      'a.com',
    ]) {
      withLinks(`${part.repeat(20_000)} .`, undefined)
    }
    expect(performance.now() - started).toBeLessThan(2000)
  })
})
