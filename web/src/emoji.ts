/**
 * Emoji drawn as Apple's images, as Telegram's apps draw them, so they look
 * the same on every device (the images and their licence: vite.config.ts).
 */
import names, { categories, words } from 'virtual:apple-emoji'

import { english } from './words'

// An image's name is its code points in hex, at least four digits, joined
// with '-' ("1f44d-1f3fb", "0031-fe0f-20e3"). Looked up without U+FE0F, the emoji presentation
// selector, which a text may have or leave out ("❤" and "❤️").
const SELECTOR = 'fe0f'

const withoutSelector = (name: string) =>
  name
    .split('-')
    .filter(point => point !== SELECTOR)
    .join('-')

const images = new Map(
  names
    .split(' ')
    .filter(name => name !== '')
    .map(name => [withoutSelector(name), name]),
)

const keyOf = (emoji: string) =>
  withoutSelector(
    [...emoji]
      .map(char => (char.codePointAt(0) ?? 0).toString(16).padStart(4, '0'))
      .join('-'),
  )

/** The URL of an emoji's image, or undefined when there is none. */
export const emojiImage = (emoji: string): string | undefined => {
  const name = images.get(keyOf(emoji))
  return name === undefined
    ? undefined
    : `${import.meta.env.BASE_URL}emoji/${name}.webp`
}

// Whole emoji first (a family, a flag, a skin tone), then lone
// pictographs a text may send without the selector ("❤"). The `v` flag's
// set notation is newer than this project's TypeScript target, hence the
// constructor.
//
// It is only ever tried where an emoji may start (STARTS, sticky): it holds
// every emoji there is as a string of its own, and WebKitGTK tries them all
// at each character. Searching a line of Cyrillic with it took 15 ms there,
// for every text on the page each time the page was drawn.
const EMOJI = new RegExp(
  // U+FE0E asks for the sign as text.
  String.raw`(?:\p{RGI_Emoji}|\p{Extended_Pictographic}\uFE0F?)(?!\uFE0E)`,
  'vy',
)

// What every emoji starts with: a pictograph, half a flag, a skin tone
// alone, or a keycap's digit.
const STARTS =
  /\p{Extended_Pictographic}|\p{Regional_Indicator}|\p{Emoji_Modifier}|[#*0-9]\uFE0F?\u20E3/gu

/** Every emoji in a text, and where. */
const emojiIn = (
  text: string,
): ReadonlyArray<{ readonly emoji: string; readonly index: number }> => {
  const found: Array<{ readonly emoji: string; readonly index: number }> = []
  STARTS.lastIndex = 0
  for (
    let start = STARTS.exec(text);
    start !== null;
    start = STARTS.exec(text)
  ) {
    EMOJI.lastIndex = start.index
    const emoji = EMOJI.exec(text)?.[0]
    if (emoji !== undefined) {
      found.push({ emoji, index: start.index })
      STARTS.lastIndex = start.index + emoji.length
    }
  }
  return found
}

// Characters Unicode counts as pictographs that read as text without the
// selector: ©, ®, ™.
const TEXT_LIKE = new Set(['©', '®', '™'])

/** A run of text: plain text, or one emoji that has an image. */
export type Piece =
  | { readonly kind: 'text'; readonly text: string }
  | { readonly kind: 'emoji'; readonly emoji: string; readonly src: string }

// The texts with emoji split so far: the same ones are drawn over and over,
// and telling which emoji it is stays slow. Forgotten all at once when full.
const split = new Map<string, ReadonlyArray<Piece>>()
const SPLIT_MOST = 2_000

/** Splits text into plain runs and the emoji Apple's set draws. */
export const pieces = (text: string): ReadonlyArray<Piece> => {
  const known = split.get(text)
  if (known !== undefined) {
    return known
  }
  const emoji = emojiIn(text)
  if (emoji.length === 0) {
    return text === '' ? [] : [{ kind: 'text', text }]
  }
  const out = splitAt(text, emoji)
  if (split.size >= SPLIT_MOST) {
    split.clear()
  }
  split.set(text, out)
  return out
}

const splitAt = (
  text: string,
  found: ReturnType<typeof emojiIn>,
): ReadonlyArray<Piece> => {
  const out: Array<Piece> = []
  let plain = ''
  let at = 0
  for (const { emoji, index } of found) {
    const src = TEXT_LIKE.has(emoji) ? undefined : emojiImage(emoji)
    if (src === undefined) {
      continue
    }
    plain += text.slice(at, index)
    if (plain !== '') {
      out.push({ kind: 'text', text: plain })
      plain = ''
    }
    out.push({ kind: 'emoji', emoji, src })
    at = index + emoji.length
  }
  plain += text.slice(at)
  if (plain !== '') {
    out.push({ kind: 'text', text: plain })
  }
  return out
}

/** A section of the emoji panel, as Telegram's: its name, the emoji its
 *  tab shows, and its emoji. */
export type EmojiSection = {
  readonly name: string
  readonly icon: string
  readonly emoji: ReadonlyArray<string>
}

// Each section's tab, by name.
const ICONS: Readonly<Record<string, string>> = {
  [english('Smileys & People')]: '😀',
  [english('Animals & Nature')]: '🐻',
  [english('Food & Drink')]: '🍔',
  [english('Activity')]: '⚽',
  [english('Travel & Places')]: '🚗',
  [english('Objects')]: '💡',
  [english('Symbols')]: '💕',
  [english('Flags')]: '🏳️',
}

/** The emoji panel's sections, all of Apple's emoji in Unicode's order. */
export const emojiSections: ReadonlyArray<EmojiSection> = categories.map(
  ([name, emoji]) => ({
    name,
    icon: ICONS[name] ?? emoji.split(' ')[0] ?? '',
    emoji: emoji.split(' ').filter(item => item !== ''),
  }),
)

type Named = {
  readonly emoji: string
  readonly names: ReadonlyArray<string>
}

let named: ReadonlyArray<Named> | undefined

const allNamed = (): ReadonlyArray<Named> =>
  (named ??= words.map(item => {
    const [emoji = '', ...rest] = item.split(' ')
    return { emoji, names: rest }
  }))

/**
 * Emoji by a word of their names, at most `most`: those called so first,
 * then those whose name starts so, then those with a word that does.
 */
export const emojiNamed = (word: string, most: number): Array<string> => {
  const query = word.toLowerCase()
  const rank = ({ names: known }: Named): number =>
    known[0] === query
      ? 0
      : known[0]?.startsWith(query) === true
        ? 1
        : known.some(name => name.startsWith(query))
          ? 2
          : known.some(name => name.includes(`_${query}`))
            ? 3
            : 4
  return allNamed()
    .map(item => ({ emoji: item.emoji, rank: rank(item) }))
    .filter(item => item.rank < 4)
    .sort((a, b) => a.rank - b.rank)
    .slice(0, most)
    .map(({ emoji }) => emoji)
}

// Telegram shows a message of up to three emoji, and nothing else, big.
const BIG_EMOJI_MOST = 3

/**
 * How many emoji a text is, when it is only emoji (spaces aside) and at
 * most three of them: Telegram shows those big, without a bubble. 0
 * otherwise.
 */
export const onlyEmoji = (text: string): number => {
  const parts = pieces(text.trim())
  if (
    parts.length === 0 ||
    parts.length > BIG_EMOJI_MOST * 2 ||
    parts.some(part => part.kind === 'text' && part.text.trim() !== '')
  ) {
    return 0
  }
  const count = parts.filter(part => part.kind === 'emoji').length
  return count <= BIG_EMOJI_MOST ? count : 0
}
