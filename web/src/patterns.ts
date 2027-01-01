/**
 * Sentences from Rust with values in them ("Slack answered with an error
 * (500)"), found again by the text they were made from
 * (`languages/patterns.uk.json`, docs/plans/languages.md).
 *
 * The key is the Rust string itself, `Made by {name}, {}`; the words name the
 * values by the same names, those without one by their number (`{1}`). A
 * value is handed on as it came: it may be a person's name. Only a mark says
 * that it is the app's own words too, and which: `{error|told}`.
 *
 * What fits two sentences, or one in two ways, stays in English: a name with
 * " added " in it must never be taken for a part of the sentence.
 */

/** The forms `Intl.PluralRules` names. */
type Forms = Readonly<Partial<Record<Intl.LDMLPluralRule, string>>> & {
  readonly other: string
}

type Groups<A> = Readonly<Record<string, Readonly<Record<string, A>>>>

export type Patterns = {
  /** Whole sentences, by who says them. */
  readonly sentences: Groups<string>
  /** Grey lines: what stands after "You" or somebody's name. */
  readonly lines: Groups<{ readonly you: string; readonly they: string }>
  /** What an admin did, without the name before it. */
  readonly log: Groups<string>
  /** What stands in a value that is marked as told. */
  readonly parts: Readonly<Record<string, string>>
  /** What is counted, by its English word for one. */
  readonly counts: Readonly<Record<string, Forms>>
  /** What the core says for people it does not name. */
  readonly names: Readonly<
    Record<
      | 'You'
      | 'Someone'
      | 'you'
      | 'someone'
      | 'several'
      | 'you##whom'
      | 'someone##whom'
      | 'several##whom'
      | 'and'
      | 'more',
      string
    >
  >
}

type Pattern = {
  readonly key: string
  /** Each value as short, and as long, as it can be. */
  readonly short: RegExp
  readonly long: RegExp
  readonly names: ReadonlyArray<string>
  readonly words: string
  /** The words with the values by their place: two crates may name one value
   *  in two ways. */
  readonly alike: string
}

/** `{}`, `{name}`, `{code:?}` and `{:04}`; `{{}}` is a value too (rooms.rs). */
const HOLE = /\{\{\}\}|\{(\w*)(?::[^}]*)?\}/gu

const escaped = (text: string): string =>
  text.replace(/[\\^$.*+?()[\]{}|/]/gu, String.raw`\$&`)

const compile = (key: string, words: string): Pattern => {
  const names: Array<string> = []
  let unnamed = 0
  const regex = (more: string) => {
    let from = 0
    let source = ''
    for (const hole of key.matchAll(HOLE)) {
      source += escaped(key.slice(from, hole.index))
      // " “Mods”" or nothing: where a value stands right after a word.
      const maybe = /\p{L}$/u.test(key.slice(0, hole.index))
      source += maybe ? `((?: .*)?)` : `(.+${more})`
      from = hole.index + hole[0].length
    }
    return new RegExp(`^${source}${escaped(key.slice(from))}$`, 'su')
  }
  for (const [, name = ''] of key.matchAll(HOLE)) {
    unnamed += name === '' ? 1 : 0
    names.push(name === '' ? String(unnamed) : name)
  }
  return {
    key,
    short: regex('?'),
    long: regex(''),
    names,
    words,
    alike: words.replace(
      /\{(\w+)/gu,
      (_, name: string) => `{${names.indexOf(name)}`,
    ),
  }
}

type Found = {
  readonly pattern: Pattern
  readonly values: ReadonlyMap<string, string>
}

/** The one pattern a text was made from, if there is no doubt. */
const find = (
  patterns: ReadonlyArray<Pattern>,
  text: string,
): Found | undefined => {
  const fitting = patterns.filter(({ short }) => short.test(text))
  // "removed {}'s tag" says more than "removed {}".
  const best = fitting.filter(
    one =>
      !fitting.some(
        other =>
          other !== one &&
          other.key !== one.key &&
          one.short.test(other.key) &&
          !other.short.test(one.key),
      ),
  )
  const pattern = best[0]
  const values = pattern?.short.exec(text)?.slice(1)
  const others = pattern?.long.exec(text)?.slice(1)
  return pattern === undefined ||
    values === undefined ||
    best.some(({ alike }) => alike !== pattern.alike) ||
    values.some((value, index) => value !== others?.[index])
    ? undefined
    : {
        pattern,
        values: new Map(
          pattern.names.map((name, index) => [name, values[index] ?? '']),
        ),
      }
}

const MONTHS = [
  'January',
  'February',
  'March',
  'April',
  'May',
  'June',
  'July',
  'August',
  'September',
  'October',
  'November',
  'December',
]

export type Teller = {
  /** A sentence; `undefined` where it has no words. */
  readonly sentence: (text: string) => string | undefined
  /** A grey line. `who`: the names in it, as the core knows them. */
  readonly line: (
    text: string,
    who?: ReadonlyArray<string>,
  ) => string | undefined
  readonly deed: (text: string) => string | undefined
}

export const teller = (
  table: Patterns,
  locale: string,
  /** The words of a sentence without values. */
  known: (text: string) => string | undefined,
): Teller => {
  const all = <A>(groups: Groups<A>) =>
    Object.values(groups).flatMap(group => Object.entries(group))
  const sentences = all(table.sentences).map(([key, words]) =>
    compile(key, words),
  )
  const log = all(table.log).map(([key, words]) => compile(key, words))
  const lines = all(table.lines).flatMap(([key, { you, they }]) => [
    compile(`You ${key}`, `${table.names.You} ${you}`),
    compile(`{actor} ${key}`, `{actor|actor} ${they}`),
  ])
  const rules = new Intl.PluralRules(locale)

  const counted = (value: string, what: string): string | undefined => {
    const forms = Object.hasOwn(table.counts, what)
      ? table.counts[what]
      : undefined
    const count = Number(value)
    return forms === undefined || !Number.isFinite(count)
      ? undefined
      : (forms[rules.select(count)] ?? forms.other).replace(
          '{count}',
          count.toLocaleString(locale),
        )
  }

  /** "2 hours", "a minute": in short, which no case changes. */
  const time = (value: string): string | undefined => {
    const [, count, unit] =
      /^(a|\d+) (second|minute|hour|day|week|month|year)s?$/u.exec(value) ?? []
    return unit === undefined
      ? undefined
      : new Intl.NumberFormat(locale, {
          style: 'unit',
          unit,
          unitDisplay: /second|minute|hour/u.test(unit) ? 'short' : 'long',
        }).format(count === 'a' ? 1 : Number(count))
  }

  /** "24 December, 10:00". */
  const date = (value: string): string | undefined => {
    const [, day, name = '', rest] = /^(\d+) (\p{L}+)(, .*)$/u.exec(value) ?? []
    const month = MONTHS.indexOf(name)
    return month === -1
      ? undefined
      : `${new Intl.DateTimeFormat(locale, {
          day: 'numeric',
          month: 'long',
          timeZone: 'UTC',
        }).format(new Date(Date.UTC(2000, month, Number(day))))}${rest}`
  }

  /**
   * "Ann", "you and Bob", "Ann, Bob and 3 more". Two names are only told
   * from one with an "and" in it by those the core sent apart.
   */
  const people = (
    value: string,
    who: ReadonlyArray<string>,
    whom: '' | '##whom',
  ): string => {
    const one = (name: string) =>
      name === 'you' || name === 'someone'
        ? table.names[`${name}${whom}`]
        : name
    if (!value.includes(' and ')) {
      return one(value)
    }
    const called = (name: string | undefined) => [
      ...(name === undefined || name === '' ? [] : [name]),
      'you',
      'someone',
    ]
    for (const first of called(who[0])) {
      if (who.length === 1 && value === first) {
        return first
      }
      for (const second of who.length > 1 ? called(who[1]) : []) {
        const { and, more } = table.names
        if (who.length === 2 && value === `${first} and ${second}`) {
          return and
            .replace('{first}', () => one(first))
            .replace('{last}', () => one(second))
        }
        if (value === `${first}, ${second} and ${who.length - 2} more`) {
          return more
            .replace('{first}', () => `${one(first)}, ${one(second)}`)
            .replace('{count}', String(who.length - 2))
        }
      }
    }
    return table.names[`several${whom}`]
  }

  const part = (text: string): string =>
    (Object.hasOwn(table.parts, text) ? table.parts[text] : undefined) ??
    known(text) ??
    sentence(text) ??
    text

  const marked = (
    value: string,
    mark: string,
    who: ReadonlyArray<string>,
  ): string => {
    switch (mark) {
      case '':
        return value
      case 'told':
        return part(value)
      case 'list':
        return value.split('; ').map(part).join('; ')
      case 'actor':
        return value === 'Someone' ? table.names.Someone : value
      case 'people':
        return people(value, who, '##whom')
      case 'names':
        return people(value, who, '')
      case 'channel':
        return value === 'a channel' ? part(value) : value
      case 'quoted':
        return value.replaceAll('“', '«').replaceAll('”', '»')
      case 'time':
        return time(value) ?? value
      case 'date':
        return date(value) ?? value
      case 'size':
        return value.replace(/^([\d.,]+) ([KMG]?B)$/u, (_, size, unit) =>
          (known(`{size} ${unit}`) ?? `{size} ${unit}`).replace('{size}', size),
        )
      // "a message", "3 messages": the number alone.
      case 'number':
        return /^\d+/u.exec(value)?.[0] ?? '1'
      case 'count': {
        const [, count = '', what = ''] = /^(\d+) (\w+?)s?$/u.exec(value) ?? []
        return counted(count, what) ?? value
      }
      default:
        return counted(value, mark) ?? value
    }
  }

  const say = (
    patterns: ReadonlyArray<Pattern>,
    text: string,
    who: ReadonlyArray<string> = [],
  ): string | undefined => {
    const found = find(patterns, text)
    return found?.pattern.words.replace(
      /\{(\w+)(?:\|(\w+))?\}/gu,
      (whole, name: string, mark = '') => {
        const value = found.values.get(name)
        return value === undefined ? whole : marked(value, mark, who)
      },
    )
  }

  const sentence: Teller['sentence'] = text => say(sentences, text)
  // "banned Bob: “spam”": why is what the admin wrote.
  const deed: Teller['deed'] = text => {
    const [, what = '', why = ''] = /^(.*?)(: “.*”)$/su.exec(text) ?? []
    const whole = what.split('“').length === what.split('”').length
    const said = why === '' || !whole ? undefined : say(log, what)
    return said === undefined ? say(log, text) : `${said}${why}`
  }
  return { sentence, deed, line: (text, who) => say(lines, text, who) }
}
