/** A line of what was found, with the words looked for marked in it. */

/** How much stands before the match where the text is cut: it is seen then. */
const BEFORE = 24

export type Found = readonly [before: string, match: string, after: string]

/**
 * `text` split round the first place that has `query`, or its first word
 * there; all of it is `before` where neither is. A match far into the text
 * brings its place to the start of the line, which shows one line only.
 */
export const foundIn = (text: string, query: string): Found => {
  const low = text.toLowerCase()
  const whole = query.trim().toLowerCase()
  const at = [whole, ...whole.split(/\s+/u)]
    .filter(words => words !== '')
    .map(words => ({ at: low.indexOf(words), length: words.length }))
    .find(match => match.at >= 0)
  // Lower case can be longer than what it is of ("İ"): then nothing is marked.
  if (at === undefined || low.length !== text.length) {
    return [text, '', '']
  }
  const end = at.at + at.length
  const before = text.slice(0, at.at)
  // From a word's start, so that no word or emoji is cut.
  const space =
    before.length <= BEFORE ? -1 : before.indexOf(' ', before.length - BEFORE)
  return [
    space < 0 ? before : `…${before.slice(space + 1)}`,
    text.slice(at.at, end),
    text.slice(end),
  ]
}
