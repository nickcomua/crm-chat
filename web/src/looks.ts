/**
 * The app's styles: its letters, shapes, lines, room and colours together.
 * Each is one file of CSS in src/looks/ and its line here; how one is made
 * is in docs/plans/styles.md.
 */
import { english } from './words'

type AppStyle = {
  readonly name: string
  // One line on what it is like.
  readonly about: string
  /**
   * The hardest paper the accent is written on, by day the darkest and by
   * night the lightest one: a chosen accent is made to be read there. The
   * usual style takes the accents as they are.
   */
  readonly paper?: { readonly day: string; readonly night: string }
  /** Whether own bubbles are filled with a chosen accent. */
  readonly fills?: boolean
}

export const USUAL_STYLE = 'usual'

const usual: AppStyle = {
  name: english('Usual##style'),
  about: english('Rounded cards over a background'),
}

export const STYLES: Readonly<Record<string, AppStyle>> = {
  usual,
  gallery: {
    name: english('Gallery'),
    about: english('Soft bubbles in a gradient, rings and room'),
    paper: { day: '#ececf0', night: '#25262b' },
    fills: true,
  },
  reference: {
    name: english('Reference'),
    about: english('Thin lines and tight type, like documentation'),
    paper: { day: '#efe6ec', night: '#2b1f27' },
  },
  terminal: {
    name: english('Terminal'),
    about: english('Chats as a log, in letters of one width'),
    paper: { day: '#e0e8d8', night: '#13251a' },
  },
  broadsheet: {
    name: english('Broadsheet'),
    about: english('Serif letters on paper, rules instead of boxes'),
    paper: { day: '#e6dcc8', night: '#383027' },
  },
  blocks: {
    name: english('Blocks'),
    about: english('Heavy lines, hard shadows, loud colours'),
    paper: { day: '#c9eee0', night: '#302c3c' },
    fills: true,
  },
}

/** The style kept, or the usual one where there is no such style. */
export const knownStyle = (id: string | undefined): string =>
  id !== undefined && Object.hasOwn(STYLES, id) ? id : USUAL_STYLE

// Colours that can be read.

const parts = (colour: string): ReadonlyArray<number> =>
  [1, 3, 5].map(at => Number.parseInt(colour.slice(at, at + 2), 16))

/** How far two colours are apart, from 1 to 21, as WCAG counts it. */
export const contrast = (one: string, other: string): number => {
  const light = (colour: string): number => {
    const [red = 0, green = 0, blue = 0] = parts(colour).map(value => {
      const part = value / 255
      return part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4
    })
    return red * 0.2126 + green * 0.7152 + blue * 0.0722
  }
  const [a, b] = [light(one), light(other)]
  return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05)
}

const INK = '#0c0d12'
const PAPER = '#ffffff'

/** Ink or paper, whichever is further from a colour: always 4.5 or more. */
const over = (colour: string): string =>
  contrast(PAPER, colour) >= contrast(INK, colour) ? PAPER : INK

const mixed = (colour: string, other: string, share: number): string => {
  const others = parts(other)
  return `#${parts(colour)
    .map((value, at) =>
      Math.round(value + ((others[at] ?? 0) - value) * share)
        .toString(16)
        .padStart(2, '0'),
    )
    .join('')}`
}

/**
 * A colour, darker or lighter only as far as it needs to be read on paper,
 * also where the paper has a little of the colour in it (a quote, a chip).
 */
const readOn = (colour: string, paper: string): string => {
  const towards = over(paper)
  const read = (one: string) => contrast(one, mixed(paper, one, 0.14)) >= 4.55
  let share = 0
  while (share < 1 && !read(mixed(colour, towards, share))) {
    share += 0.05
  }
  return mixed(colour, towards, Math.min(share, 1))
}

/** A filled bubble's colours: all that is written in it is read. */
const filled = (colour: string): ReadonlyArray<string> => [
  `--tg-bubble-out: ${colour}`,
  '--tg-bubble-out-paint: none',
  `--tg-bubble-out-text: ${over(colour)}`,
  `--tg-bubble-out-meta: ${over(colour)}`,
  `--tg-link-out: ${over(colour)}`,
  // A quote's box: away from the letters, so they stand out more, not less.
  `--tg-own-tint: ${over(colour) === PAPER ? '#000000' : '#ffffff'}`,
]

/**
 * An accent in a style that is not the usual one; the style's CSS makes the
 * rest of it (links, the chosen row). `mine`: the own bubble's colour, which
 * a network's chat theme says.
 */
export const accentIn = (
  id: string,
  at: 'day' | 'night',
  accent: string,
  mine?: string,
): ReadonlyArray<string> => {
  const style = STYLES[id] ?? usual
  const strong =
    style.paper === undefined ? accent : readOn(accent, style.paper[at])
  return [
    `--tg-primary: ${strong}`,
    `--tg-primary-text: ${over(strong)}`,
    ...(mine === undefined
      ? style.fills === true
        ? filled(strong)
        : []
      : [`--tg-link: ${strong}`, ...filled(mine)]),
  ]
}
