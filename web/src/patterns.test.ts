import { afterEach, beforeEach, describe, expect, it } from 'vitest'

import { shownText } from './chatFace'
import { fromRust, patterns } from './languages/uk'
// main.ts first: the page's modules import each other.
import './main'
import { loadLanguage, speak, told, toldDeed, toldLine } from './words'

const MARKS =
  /^(?:told|list|actor|people|names|channel|quoted|time|date|size|number|count)$/u

type Said = readonly [key: string, words: ReadonlyArray<string>]

const sentences: ReadonlyArray<Said> = Object.values(
  patterns.sentences,
).flatMap(group =>
  Object.entries(group).map(([key, words]): Said => [key, [words]]),
)
const log: ReadonlyArray<Said> = Object.values(patterns.log).flatMap(group =>
  Object.entries(group).map(([key, words]): Said => [key, [words]]),
)
const lines: ReadonlyArray<Said> = Object.values(patterns.lines).flatMap(
  group =>
    Object.entries(group).map(([key, { you, they }]): Said => [
      key,
      [you, they],
    ]),
)

/** The names of a key's values, those without one by their number. */
const valuesOf = (key: string): ReadonlyArray<string> => {
  let unnamed = 0
  return [...key.matchAll(/\{\{\}\}|\{(\w*)(?::[^}]*)?\}/gu)].map(
    ([, name = '']) => {
      unnamed += name === '' ? 1 : 0
      return name === '' ? String(unnamed) : name
    },
  )
}

beforeEach(async () => {
  await loadLanguage('uk')
  speak('uk')
})
afterEach(() => speak())

describe('the table of sentences with values', () => {
  it('has the values of the Rust string in each of its words', () => {
    for (const [key, words] of [...sentences, ...log, ...lines]) {
      for (const text of words) {
        const used = [...text.matchAll(/\{(\w+)(?:\|(\w+))?\}/gu)]
        expect([key, used.map(([, name]) => name).sort()]).toEqual([
          key,
          [...valuesOf(key)].sort(),
        ])
        for (const [, , mark] of used) {
          expect([
            key,
            mark === undefined ||
              MARKS.test(mark) ||
              Object.hasOwn(patterns.counts, mark),
          ]).toEqual([key, true])
        }
      }
    }
  })

  it('has only sentences that nothing else is taken for', () => {
    for (const [key] of sentences) {
      const fixed = key
        .replaceAll(/\{\{\}\}|\{[^}]*\}/gu, '')
        .replaceAll(/[^\p{L}]/gu, '')
      expect([key, fixed.length >= 5]).toEqual([key, true])
    }
  })

  it('finds each sentence again, and never leaves a hole', () => {
    const made = (key: string) => {
      let at = 0
      // " “Mods”" stands right after a word: with its space (audit.rs).
      return key.replaceAll(
        /(\p{L}?)(?:\{\{\}\}|\{[^}]*\})/gu,
        (_, letter: string) =>
          `${letter}${letter === '' ? '' : ' '}${String((at += 7))}`,
      )
    }
    for (const [key] of sentences) {
      const text = made(key)
      expect(told(text)).not.toBe(text)
      expect(told(text)).not.toMatch(/[{}]/u)
    }
    for (const [key] of log) {
      expect(toldDeed(made(key))).not.toBe(made(key))
    }
    for (const [key] of lines) {
      for (const text of [`Ann ${made(key)}`, `You ${made(key)}`]) {
        expect(toldLine(text)).not.toBe(text)
      }
    }
  })

  it('does not say one sentence in two ways', () => {
    const all = [
      ...sentences,
      ...Object.values(fromRust).flatMap(group =>
        Object.entries<string>(group).map(([key, words]): Said => [
          key,
          [words],
        ]),
      ),
    ]
    const seen = new Map<string, string>()
    for (const [key, [words = '']] of all) {
      expect([key, words]).toEqual([key, seen.get(key) ?? words])
      seen.set(key, words)
    }
  })
})

describe('a sentence with values', () => {
  it('is said with them as they came', () => {
    expect(told('Slack answered with an error (500)')).toBe(
      'Slack повертає помилку (500)',
    )
    // A server's own words stay; ours in a value are said too.
    expect(told('Slack could not be reached: dns error')).toBe(
      'Немає зв’язку зі Slack: dns error',
    )
    expect(told('Could not save the file: The network did not answer')).toBe(
      'Не вдалося зберегти файл: Мережа не відповіла',
    )
    expect(told('Username @photo not found.')).toBe(
      'Ім’я користувача @photo не знайдено.',
    )
  })

  it('has the form its number wants', () => {
    const most = (count: number) => told(`A poll has at most ${count} options`)
    expect(most(1)).toContain('1 варіант')
    expect(most(3)).toContain('3 варіанти')
    expect(most(12)).toContain('12 варіантів')
    expect(most(21)).toContain('21 варіант')
    expect(told('Turned into 5 Stars')).toBe('Обміняно на 5 зірок')
  })

  it('has its times and dates in the language', () => {
    expect(told('Telegram wants a pause. Try again in 2 hours.')).toBe(
      'Telegram просить зробити паузу. Спробуйте ще раз через 2 год.',
    )
    expect(told('WhatsApp banned this account until 24 December, 10:00.')).toBe(
      'WhatsApp блокує цей обліковий запис до 24 грудня, 10:00.',
    )
  })

  it('is left alone where nothing fits', () => {
    expect(told('INTERNAL_SERVER_ERROR')).toBe('INTERNAL_SERVER_ERROR')
    expect(told('Ann joined')).toBe('Ann joined')
    speak('en')
    expect(told('Slack answered with an error (500)')).toBe(
      'Slack answered with an error (500)',
    )
  })
})

describe('a grey line', () => {
  it('says what this account and what others did', () => {
    expect(toldLine('You joined')).toBe('Ви приєдналися')
    expect(toldLine('Ann joined')).toBe('Ann приєднується')
    expect(toldLine('Someone left')).toBe('Хтось виходить')
    expect(toldLine('Ann took a screenshot')).toBe('Ann робить знімок екрана')
    expect(toldLine('Ann set messages to disappear after 1 day')).toBe(
      'Ann вмикає зникомі повідомлення: 1 день',
    )
    expect(toldLine('Incoming video call, 2 minutes')).toBe(
      'Вхідний відеодзвінок, 2 хв',
    )
  })

  it('never says a name, or a part of one, in another way', () => {
    expect(toldLine('Ann added you')).toBe('Ann додає вас')
    const added = 'Ann added Tom and Jerry'
    // Two people, or one who is called so: only their names tell.
    expect(toldLine(added)).toBe('Ann додає кількох людей')
    expect(toldLine(added, ['Tom', 'Jerry'])).toBe('Ann додає Tom і Jerry')
    expect(toldLine(added, ['Tom and Jerry'])).toBe('Ann додає Tom and Jerry')
    expect(toldLine('Ann added you and Bob', ['Me', 'Bob'])).toBe(
      'Ann додає вас і Bob',
    )
    expect(
      toldLine('Ann added A, B and 3 more', ['A', 'B', 'C', 'D', 'E']),
    ).toBe('Ann додає A, B та ще 3')
    expect(toldLine('You created “Photo left”')).toBe(
      'Ви створили «Photo left»',
    )
    // It may be Ann who added "Bob left", or "Ann added Bob" who left.
    expect(toldLine('Ann added Bob left')).toBe('Ann added Bob left')
  })

  it('is told of the core’s own words only', () => {
    const text = 'Ann joined'
    expect(shownText({ text })).toBe(text)
    expect(shownText({ text, label: true })).toBe('Ann приєднується')
    const who = [{ name: 'Tom' }, { name: 'Jerry' }]
    expect(
      shownText({
        text: 'Ann removed Tom and Jerry',
        label: true,
        service: { _tag: 'Removed', who },
      }),
    ).toBe('Ann вилучає Tom і Jerry')
  })
})

describe('what an admin did', () => {
  it('is said by its words, the reason as it was written', () => {
    expect(toldDeed('banned Bob')).toBe('блокує Bob')
    expect(toldDeed('banned bob: “spam left”')).toBe('блокує bob: “spam left”')
    expect(toldDeed("changed the server's settings: “new”")).toBe(
      'змінює налаштування сервера: “new”',
    )
    expect(toldDeed("removed Bob's tag")).toBe('прибирає позначку: Bob')
    expect(toldDeed('changed the name to “a: “b””')).toBe(
      'змінює назву на «a: “b”»',
    )
    expect(toldDeed('made the role “Mods”')).toBe('створює роль «Mods»')
    expect(toldDeed('made the role')).toBe('створює роль')
    expect(toldDeed('deleted 3 messages of bob in #general')).toBe(
      'видаляє повідомлення (3) у #general, автор: bob',
    )
  })
})
