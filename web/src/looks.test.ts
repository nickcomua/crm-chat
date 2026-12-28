import { UiStruct } from 'effect/ui'
import ts from 'typescript'
import { describe, expect, test } from 'vitest'

import { chatStyle, lookStyle, styleNow, usualLook } from './look'
import { STYLES, contrast } from './looks'
// main.ts first: the page's modules import each other.
import { type Model, initialModel } from './main'

const file = (path: string): string => ts.sys.readFile(path) ?? ''

const files: Readonly<Record<string, string>> = Object.fromEntries(
  ts.sys
    .readDirectory('src/looks', ['.css'])
    .map(path => [`./looks/${path.split('/').at(-1) ?? ''}`, file(path)]),
)
const styles = file('src/styles.css')

const ids = Object.keys(STYLES).filter(id => id !== 'usual')
const TIMES = ['day', 'night'] as const
type Time = (typeof TIMES)[number]
type Tokens = Readonly<Record<string, string>>

const inStyle = (style: string, colour = '', at: Time = 'day'): Model =>
  UiStruct.evolve(initialModel, {
    theme: () => (at === 'night' ? ('Night' as const) : ('Day' as const)),
    settings: settings => ({
      ...settings,
      look: { ...usualLook, style, colour },
    }),
  })

/** The variables a declaration block or a `style` attribute sets. */
const read = (text: string): Tokens =>
  Object.fromEntries(
    text
      .replaceAll(/\/\*[\s\S]*?\*\//gu, '')
      .split(';')
      .flatMap(part => {
        const found = /^\s*(--[\w-]+):\s*([\s\S]+?)\s*$/u.exec(part)
        return found === null ? [] : [[found[1] ?? '', found[2] ?? ''] as const]
      }),
  )

/** The variables of the rules with exactly this selector. */
const rule = (css: string, selector: string): Tokens =>
  Object.assign(
    {},
    ...css
      .split(/^\}/mu)
      .filter(part =>
        part
          .replaceAll(/\/\*[\s\S]*?\*\//gu, '')
          .trim()
          .startsWith(`${selector} {`),
      )
      .map(part => read(part.slice(part.indexOf('{') + 1))),
  )

const tokensOf = (id: string, at: Time, over: string): Tokens => {
  const common = files['./looks/common.css'] ?? ''
  const own = files[`./looks/${id}.css`] ?? ''
  return {
    ...rule(styles, ':where(:root, [data-style])'),
    ...rule(styles, `.theme-${at}`),
    ...rule(common, "[data-style]:where(:not([data-style='usual']))"),
    ...rule(
      common,
      `.theme-${at}.theme-${at}:where(:not([data-style='usual']))`,
    ),
    ...rule(own, `[data-style='${id}']`),
    ...rule(own, `.theme-${at}[data-style='${id}']`),
    ...read(over),
  }
}

const mix = (one: string, share: number, other: string): string =>
  `#${[1, 3, 5]
    .map(at =>
      Math.round(
        Number.parseInt(one.slice(at, at + 2), 16) * share +
          Number.parseInt(other.slice(at, at + 2), 16) * (1 - share),
      )
        .toString(16)
        .padStart(2, '0'),
    )
    .join('')}`

/** A token's colour, its variables and mixes worked out. */
const colour = (tokens: Tokens, value: string): string => {
  const variable = /^var\((--[\w-]+)\)$/u.exec(value)
  if (variable !== null) {
    return colour(tokens, tokens[variable[1] ?? ''] ?? '')
  }
  const mixed = /^color-mix\(in srgb, (.+) ([\d.]+)%, (.+)\)$/u.exec(value)
  if (mixed !== null) {
    return mix(
      colour(tokens, mixed[1] ?? ''),
      Number(mixed[2]) / 100,
      colour(tokens, mixed[3] ?? ''),
    )
  }
  if (!/^#[0-9a-f]{6}$/u.test(value)) {
    throw new Error(`not a colour this test can read: ${value}`)
  }
  return value
}

/** What is written on what: letters, then their paper. */
const pairs = (
  tokens: Tokens,
): ReadonlyArray<readonly [string, string, string]> => {
  const of = (name: string) => colour(tokens, `var(--tg-${name})`)
  const pair = (letters: string, paper: string) =>
    [`${letters} on ${paper}`, of(letters), of(paper)] as const
  const paint = tokens['--tg-bubble-out-paint'] ?? 'none'
  const filled = [
    of('bubble-out'),
    ...[...paint.matchAll(/#[0-9a-f]{6}/gu)].map(([stop]) => stop),
  ]
  return [
    ...[
      'panel',
      'card',
      'menu',
      'hover',
      'ground',
      // A style's own, where it has them.
      ...['raised', 'raised-hover'].filter(name => `--tg-${name}` in tokens),
    ].flatMap(paper =>
      ['text', 'muted', 'faint', 'primary', 'danger'].map(letters =>
        pair(letters, paper),
      ),
    ),
    pair('primary-text', 'primary'),
    pair('danger-text', 'danger'),
    pair('selected-text', 'selected'),
    pair('selected-meta', 'selected'),
    pair('selected-badge-text', 'selected-badge'),
    pair('badge-text', 'badge-muted'),
    pair('pill-text', 'pill'),
    pair('state-text', 'state'),
    ...['person', 'group', 'channel', 'saved'].map(
      kind => [`a letter on ${kind}`, '#ffffff', of(`tint-${kind}`)] as const,
    ),
    // The other's bubble: the text, the time, links, names, a quote in it and
    // a reaction not one's own.
    ...['bubble-text', 'bubble-meta', 'link', 'primary', 'danger'].map(
      letters => pair(letters, 'bubble-in'),
    ),
    ...[1, 2, 3, 4, 5, 6, 7, 8].map(n => pair(`name-${n}`, 'bubble-in')),
    ...[0.1, 0.14].map(
      share =>
        [
          `primary on ${share} of it in a bubble`,
          of('primary'),
          mix(of('primary'), share, of('bubble-in')),
        ] as const,
    ),
    // The own one, over each end of its gradient.
    ...filled.flatMap(paper => [
      ...['bubble-out-text', 'bubble-out-meta', 'link-out'].map(
        letters => [`${letters} on own ${paper}`, of(letters), paper] as const,
      ),
      ...[0.14, 0.18].map(
        share =>
          [
            `own meta on ${share} of it on ${paper}`,
            of('bubble-out-meta'),
            mix(of('own-tint'), share, paper),
          ] as const,
      ),
    ]),
  ]
}

const faint = (tokens: Tokens): ReadonlyArray<string> =>
  pairs(tokens)
    .filter(([, letters, paper]) => contrast(letters, paper) < 4.5)
    .map(
      ([name, letters, paper]) =>
        `${name}: ${contrast(letters, paper).toFixed(2)} (${letters}, ${paper})`,
    )

test('each style is one file, and each file a style', () => {
  const others = ['common', 'fonts']
  expect(
    Object.keys(files)
      .map(path => path.slice('./looks/'.length, -'.css'.length))
      .filter(name => !others.includes(name))
      .sort(),
  ).toEqual([...ids].sort())
  for (const id of ids) {
    expect(styles).toContain(`@import './looks/${id}.css';`)
  }
})

test.each(ids)('the ring of %s and its dot are seen on the list', id => {
  for (const at of TIMES) {
    const tokens = tokensOf(id, at, '')
    const panel = colour(tokens, 'var(--tg-panel)')
    const seen = (value: string) => contrast(colour(tokens, value), panel) >= 3
    expect(seen('var(--tg-online)')).toBe(true)
    expect(seen('var(--tg-ring-seen)')).toBe(true)
    // One colour, or a gradient whose lightest end may be paler than its rest.
    const stops =
      (tokens['--tg-ring-paint'] ?? 'none') === 'none'
        ? ['var(--tg-ring-unseen)']
        : ((tokens['--tg-ring-paint'] ?? '').match(/#[0-9a-f]{6}/gu) ?? [])
    expect(stops.filter(seen).length * 2).toBeGreaterThan(stops.length)
  }
})

test('a style kept that is no longer there is the usual one', () => {
  expect(styleNow(inStyle('gone'))).toBe('usual')
  expect(styleNow(inStyle('constructor'))).toBe('usual')
  expect(styleNow(initialModel)).toBe('usual')
  expect(styleNow(inStyle('terminal'))).toBe('terminal')
})

describe.each(ids)('%s', id => {
  test.each(TIMES)('all that is written is read by %s', at => {
    expect(faint(tokensOf(id, at, ''))).toEqual([])
  })

  test.each(
    TIMES.flatMap(at =>
      ['sea', 'forest', 'plum', 'brick', 'slate'].map(
        accent => [accent, at] as const,
      ),
    ),
  )('and with the colour %s by %s', (accent, at) => {
    const over = lookStyle(inStyle(id, accent, at))
    expect(over).toContain('--tg-primary:')
    expect(faint(tokensOf(id, at, over))).toEqual([])
  })

  test.each(TIMES)('a chat’s own theme is over it by %s', at => {
    const colours = {
      accent: '#ffcc00',
      mine: ['#ffe9a8'],
      background: ['#112233'],
    }
    const model: Model = {
      ...inStyle(id, '', at),
      chatLooks: {
        themes: { a: [{ id: 'x', name: 'x', day: colours, night: colours }] },
        ofChat: { 'a:1': 'x' },
      },
    }
    const over = chatStyle(model, 'a:1')
    expect(over).toContain('--tg-bubble-out: #ffe9a8')
    expect(over).toContain('background: #112233')
    const tokens = tokensOf(id, at, over)
    expect(tokens['--tg-bubble-out-paint']).toBe('none')
    expect(faint(tokens).filter(line => /own|link|bubble/u.test(line))).toEqual(
      [],
    )
  })
})
