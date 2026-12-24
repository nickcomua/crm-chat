/**
 * The words of the app itself in the person's language
 * (docs/plans/languages.md). The English text is written where it is used
 * and is the key: `t('Set a PIN')`. A text a language does not have is shown
 * in English, so nothing is ever empty.
 *
 * Which language it is is the model's (`settings.language`). The root view
 * says it to this module before it draws (`speak`), so that no view has to
 * hand it on. Hence `t` is only for code that runs later than that: in a
 * view, a handler or a command. A constant holds the English text, marked
 * with `english`, and is translated where it is shown.
 */
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'

import { Language } from './languageSchema'
import { type Patterns, type Teller, teller } from './patterns'

/** A text by the number in it: the forms `Intl.PluralRules` names. */
export type Forms = Readonly<Partial<Record<Intl.LDMLPluralRule, string>>> & {
  readonly other: string
}

/** A language's texts by the English ones. */
export type Words = Readonly<Record<string, string | Forms>>

/** `{name}` in a text, by name. */
type Names<S extends string> = S extends `${string}{${infer Name}}${infer Rest}`
  ? Name | Names<Rest>
  : never

type Values<S extends string> = {
  readonly [Name in Names<S>]: string | number
}

type Given<S extends string> = [Names<S>] extends [never]
  ? readonly []
  : readonly [values: Values<S>]

type Loaded = { readonly words: Words; readonly patterns: Patterns }

const loads: Readonly<Record<Exclude<Language, 'en'>, () => Promise<Loaded>>> =
  {
    // The page's own words before those for what Rust says.
    uk: () =>
      import('./languages/uk').then(({ words, fromRust, patterns }) => ({
        patterns,
        words: Object.fromEntries(
          [...Object.values(fromRust), words].flatMap(group =>
            Object.entries<string | Forms>(group),
          ),
        ),
      })),
  }

const loaded = new Map<Language, Words>([['en', {}]])

const tellers = new Map<Language, Teller>()
/** Sentences with values, as they were told: a list says them at each draw. */
const kept = new Map<string, string>()
const KEPT = 2000

let current: Language = 'en'

/** Fetches a language's texts; English has none to fetch. */
export const loadLanguage = async (language: Language): Promise<void> => {
  if (language !== 'en' && !loaded.has(language)) {
    const { words, patterns } = await loads[language]()
    loaded.set(language, words)
    tellers.set(
      language,
      teller(patterns, language, text => {
        const said = Object.hasOwn(words, text) ? words[text] : undefined
        return typeof said === 'string' ? said : undefined
      }),
    )
  }
}

/** The language of everything said from now on. */
export const speak = (language: Language = 'en'): void => {
  if (language !== current) {
    kept.clear()
  }
  current = language
}

/**
 * The locale for `Intl`. Where English was written in one country's way,
 * `english` keeps it.
 */
export const locale = (english = 'en'): string =>
  current === 'en' ? english : current

const wordsFor = (key: string): string | Forms | undefined => {
  const words = loaded.get(current)
  // What the core or a network said may be any word at all.
  return words !== undefined && Object.hasOwn(words, key)
    ? words[key]
    : undefined
}

/** `Usual##colours` says "Usual": the rest tells it from another "Usual". */
const said = (text: string): string => text.replace(/##.*$/su, '')

const fill = (
  text: string,
  values: Readonly<Record<string, string | number>>,
): string =>
  text.replace(/\{(\w+)\}/gu, (whole, name: string) => {
    const value = values[name]
    return typeof value === 'number'
      ? value.toLocaleString(locale())
      : (value ?? whole)
  })

/** An English text, in the app's language. */
export const t = <const S extends string>(
  english: S,
  ...given: Given<S>
): string => {
  const words = wordsFor(english)
  return fill(typeof words === 'string' ? words : said(english), given[0] ?? {})
}

const toldBy = (
  how: string,
  text: string,
  say: (teller: Teller) => string | undefined,
): string => {
  const teller = tellers.get(current)
  if (teller === undefined) {
    return text
  }
  const key = `${how}\n${text}`
  const before = kept.get(key)
  if (before !== undefined) {
    return before
  }
  const words = wordsFor(text)
  const said = typeof words === 'string' ? words : (say(teller) ?? text)
  if (kept.size >= KEPT) {
    kept.clear()
  }
  kept.set(key, said)
  return said
}

/**
 * A sentence from Rust or a server: in the app's language where
 * `fromRust.uk.json` or, with values in it, `patterns.uk.json` has it,
 * else as it came.
 */
export const told = (text: string): string =>
  toldBy('', text, teller => teller.sentence(text))

/**
 * What the core wrote for a message without words of its own: "Photo", or
 * a grey line, "Ann added Bob". `who`: those added, where they are known.
 */
export const toldLine = (
  text: string,
  who: ReadonlyArray<string> = [],
): string =>
  toldBy(
    ['line', ...who].join('\n'),
    text,
    teller => teller.line(text, who) ?? teller.sentence(text),
  )

/** What an admin did, without who: "banned Bob". */
export const toldDeed = (text: string): string =>
  toldBy('deed', text, teller => teller.deed(text))

/**
 * A text with a number, `{count}`, whose words follow it: `tCount(3,
 * '{count} file', '{count} files')`. The key is the second one.
 */
export const tCount = (
  count: number,
  one: string,
  other: string,
  values: Readonly<Record<string, string | number>> = {},
): string => {
  const words = wordsFor(other)
  const text =
    typeof words === 'object'
      ? (words[new Intl.PluralRules(current).select(count)] ?? words.other)
      : said(count === 1 ? one : other)
  return fill(text, { ...values, count })
}

/** Marks a text kept in a constant, for the tests; `t` translates it later. */
export const english = <const S extends string>(text: S): S => text

const decodeKept = Schema.decodeUnknownOption(
  Schema.fromJsonString(
    Schema.Struct({ language: Schema.optional(Schema.Unknown) }),
  ),
)

/** The language kept from the last visit, before there is a model. */
export const keptLanguage = (): Language => {
  try {
    const kept = Option.getOrUndefined(
      decodeKept(localStorage.getItem('crm-chat.settings') ?? ''),
    )
    return (
      Language.literals.find(language => language === kept?.language) ?? 'en'
    )
  } catch {
    return 'en'
  }
}
