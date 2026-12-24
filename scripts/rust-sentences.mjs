/**
 * The page has Ukrainian words for sentences that Rust says, looked up by
 * their English text: `web/src/languages/fromRust.uk.json`, and
 * `patterns.uk.json` beside it for those with values in them
 * (docs/plans/languages.md). A sentence changed in Rust shows in English
 * again and nothing else tells of it: this does.
 *
 *     node scripts/rust-sentences.mjs         fails for words whose sentence
 *                                             is no longer in the Rust code
 *     node scripts/rust-sentences.mjs --new   lists the sentences of errors
 *                                             that have no words yet
 */
import fs from 'node:fs'
import path from 'node:path'

const WORDS = 'web/src/languages/fromRust.uk.json'
/** Those with values in them. */
const PATTERNS = 'web/src/languages/patterns.uk.json'

/** Strings, and what must not be taken for one: comments and characters. */
const TOKENS =
  /\/\/[^\n]*|\/\*[\s\S]*?\*\/|b?r(#*)"[\s\S]*?"\1|"(?:\\[\s\S]|[^"\\])*"|'(?:\\.|[^'\\])'/g

const isTest = file =>
  /(^|\/)(tests|examples|benches|target)\/|(^|\/)(fake|posed|\w*samples|tests\w*|\w+_tests?|\w*against_server)\.rs$|^crates\/mock-network\//.test(
    file,
  )

const rustFiles = folder =>
  fs
    .readdirSync(folder, { recursive: true })
    .map(name => path.join(folder, name))
    .filter(file => file.endsWith('.rs') && !isTest(file))

/** What a string literal says. */
const said = literal =>
  literal
    .slice(1, -1)
    .replace(/\\\r?\n\s*/g, '')
    .replace(/\\u\{(\w+)\}/g, (_, code) =>
      String.fromCodePoint(parseInt(code, 16)),
    )
    .replace(/\\n/g, '\n')
    .replace(/\\(["\\])/g, '$1')

/** Each string of the code that is not a test's, with what stands before it. */
const strings = ['crates', 'desktop'].flatMap(rustFiles).flatMap(file => {
  const all = fs.readFileSync(file, 'utf8')
  const tests = all.search(/#\[cfg\(test\)\]\s*(?:pub )?mod \w+ \{/)
  const code = tests < 0 ? all : all.slice(0, tests)
  return [...code.matchAll(TOKENS)]
    .filter(([token]) => token.startsWith('"'))
    .map(token => ({
      file,
      text: said(token[0]),
      before: code.slice(Math.max(0, token.index - 60), token.index).trimEnd(),
    }))
})

const words = Object.values(JSON.parse(fs.readFileSync(WORDS, 'utf8')))
const patterns = JSON.parse(fs.readFileSync(PATTERNS, 'utf8'))
const keysOf = groups => Object.values(groups).flatMap(Object.keys)
/** A grey line is written after a name: "{actor} joined", or without it. */
const lines = new Set(keysOf(patterns.lines))
const known = new Set([
  ...words.flatMap(group => Object.keys(group)),
  ...keysOf(patterns.sentences),
  ...keysOf(patterns.log),
  ...Object.keys(patterns.parts),
  ...lines,
])

if (process.argv.includes('--new')) {
  const error =
    /(?:Error::\w+|\bErr|bad|failed|refused|ok_or|Failed|Failed::\w+|\bno|\bnote|unavailable|Refused|trouble)\($|(?:error|refusal|reason|note|also):$/
  const fresh = new Map(
    strings
      .filter(
        ({ text, before }) =>
          error.test(before) &&
          /^[A-Z].* /.test(text) &&
          !known.has(text),
      )
      .map(({ file, text }) => [text, file]),
  )
  for (const [text, file] of fresh) {
    console.log(`${file}: ${text}`)
  }
} else {
  const there = new Set(strings.map(({ text }) => text))
  const gone = [...known].filter(
    text =>
      !there.has(text) && !(lines.has(text) && there.has(`{actor} ${text}`)),
  )
  for (const text of gone) {
    console.error(`No longer said in Rust: ${text}`)
  }
  if (gone.length > 0) {
    console.error(
      `\nChange or remove ${gone.length === 1 ? 'it' : 'them'} in ${WORDS} or ${PATTERNS}: the sentence is the key of its Ukrainian words.`,
    )
    process.exit(1)
  }
  console.log(`${known.size} sentences of Rust have their words.`)
}

/**
 * Notifications are also made without the page, so Rust and Kotlin keep the
 * few words of theirs themselves. They say the same as the page does.
 */
const page = new Map([
  ...words.flatMap(Object.entries),
  ...[...Object.values(patterns.lines)].flatMap(group =>
    Object.entries(group).map(([key, { you, they }]) => [key, `${you}|${they}`]),
  ),
])
const own = [
  [
    'desktop/src/language/uk.rs',
    /\(\s*("(?:\\.|[^"\\])*"),\s*("(?:\\.|[^"\\])*"),?\s*(?:("(?:\\.|[^"\\])*"),?\s*)?\)/g,
  ],
]
for (const [file, pairs] of own) {
  const table = [...fs.readFileSync(file, 'utf8').matchAll(pairs)]
  const other = table
    .map(([, ...all]) => all.filter(Boolean).map(said))
    .filter(
      ([key, ...told]) => page.has(key) && page.get(key) !== told.join('|'),
    )
  for (const [key] of other) {
    console.error(`${file} says it in another way than the page: ${key}`)
    process.exitCode = 1
  }
  console.log(`${file}: ${table.length} words.`)
}
