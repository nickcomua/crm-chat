/**
 * The links in a message's text. Telegram marks them itself; the other
 * networks send plain text, so the page finds them, as their own apps do.
 */
import type { Entity } from './chatFace'

// Endings an address without `https://` may have. The second list are also
// words people write after a full stop ("ok.no"): those need a path.
const ENDINGS =
  'com|org|net|edu|gov|io|dev|app|ai|co|info|biz|shop|store|online|site|xyz|tv|gg|ly|page|link|news|blog|cloud|uk|de|fr|eu|ua|pl|nl|es|ch|ca|au|cz|sk|ro|pt|se|dk|fi|jp|kr|br|cn|kz'
const WORDS = 'me|to|be|it|in|is|no|at|so|am|us|id|do|im'
const REST = '[^\\s<>"`]*'

const FOUND = new RegExp(
  [
    `(?<email>(?<![\\w.+-])[\\w.+-]+@(?:[a-z0-9-]+\\.)+[a-z]{2,}(?![\\w-]))`,
    `(?<![\\p{L}\\p{N}_])(?:https?:\\/\\/[^\\s<>"\`/?#]${REST}` +
      `|www\\.(?:[\\p{L}\\p{N}-]+\\.)+[\\p{L}]{2,}(?:[:/?#]${REST})?)`,
    `(?<![\\p{L}\\p{N}_@/.:-])(?:[a-z0-9-]+\\.)+(?:` +
      `(?:${ENDINGS})(?::\\d+)?(?:[/?#]${REST}|(?![\\p{L}\\p{N}_@-]|\\.[\\p{L}\\p{N}]))` +
      `|(?:${WORDS})(?::\\d+)?\\/${REST})`,
  ].join('|'),
  'giu',
)

const count = (text: string, char: string): number =>
  text.split(char).length - 1

/** The address without the punctuation of the sentence around it. */
const trimmed = (link: string): string => {
  let end = link.length
  for (; end > 0; end -= 1) {
    const last = link[end - 1] ?? ''
    if (/[.,:;!?'…*~\]}»”’]/u.test(last)) {
      continue
    }
    // "(see https://a.b/c)", but not "https://a.b/c_(d)".
    const kept = link.slice(0, end)
    if (last === ')' && count(kept, ')') > count(kept, '(')) {
      continue
    }
    break
  }
  return link.slice(0, end)
}

// What a link may not be found inside: links already, and code.
const CLOSED: ReadonlySet<string> = new Set([
  'url',
  'textUrl',
  'email',
  'phone',
  'mention',
  'mentionName',
  'code',
  'pre',
])

/** The text's entities, with the links nobody marked. */
export const withLinks = (
  text: string,
  entities: ReadonlyArray<Entity> | undefined,
): ReadonlyArray<Entity> | undefined => {
  if (!/\.|:\/\//.test(text)) {
    return entities
  }
  const closed = (entities ?? []).filter(entity => CLOSED.has(entity.type))
  const found = [...text.matchAll(FOUND)].flatMap((match): Array<Entity> => {
    const email = match.groups?.['email'] !== undefined
    const link = email ? match[0] : trimmed(match[0])
    const end = match.index + link.length
    return closed.some(
      entity =>
        entity.offset < end && match.index < entity.offset + entity.length,
    )
      ? []
      : [
          {
            type: email ? 'email' : 'url',
            offset: match.index,
            length: link.length,
          },
        ]
  })
  return found.length === 0 ? entities : [...(entities ?? []), ...found]
}
