/**
 * Emoji drawn as Apple's images, as Telegram's apps draw them, so they look
 * the same on every device (the images and their licence: vite.config.ts).
 */
import names, { categories } from 'virtual:apple-emoji'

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
const EMOJI = new RegExp(
  String.raw`\p{RGI_Emoji}|\p{Extended_Pictographic}\uFE0F?`,
  'gv',
)

// Characters Unicode counts as pictographs that read as text without the
// selector: ©, ®, ™.
const TEXT_LIKE = new Set(['©', '®', '™'])

/** A run of text: plain text, or one emoji that has an image. */
export type Piece =
  | { readonly kind: 'text'; readonly text: string }
  | { readonly kind: 'emoji'; readonly emoji: string; readonly src: string }

/** Splits text into plain runs and the emoji Apple's set draws. */
export const pieces = (text: string): Array<Piece> => {
  const out: Array<Piece> = []
  let plain = ''
  let at = 0
  for (const match of text.matchAll(EMOJI)) {
    const emoji = match[0]
    const src = TEXT_LIKE.has(emoji) ? undefined : emojiImage(emoji)
    if (src === undefined) {
      continue
    }
    plain += text.slice(at, match.index)
    if (plain !== '') {
      out.push({ kind: 'text', text: plain })
      plain = ''
    }
    out.push({ kind: 'emoji', emoji, src })
    at = match.index + emoji.length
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
  'Smileys & People': '😀',
  'Animals & Nature': '🐻',
  'Food & Drink': '🍔',
  Activity: '⚽',
  'Travel & Places': '🚗',
  Objects: '💡',
  Symbols: '💕',
  Flags: '🏳️',
}

/** The emoji panel's sections, all of Apple's emoji in Unicode's order. */
export const emojiSections: ReadonlyArray<EmojiSection> = categories.map(
  ([name, emoji]) => ({
    name,
    icon: ICONS[name] ?? emoji.split(' ')[0] ?? '',
    emoji: emoji.split(' ').filter(item => item !== ''),
  }),
)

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
