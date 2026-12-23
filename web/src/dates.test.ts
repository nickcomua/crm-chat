import { afterEach, beforeAll, expect, test } from 'vitest'

import { dayOf, daysLabel, momentOf, monthName, timerLabel } from './dates'
import { loadLanguage, speak } from './words'

const at = (hour: number) => new Date(2026, 11, 22, hour, 5).getTime() / 1000
const now = new Date(2026, 11, 22, 18).getTime()

beforeAll(async () => {
  await loadLanguage('uk')
  await loadLanguage('ru')
})
afterEach(() => speak())

// The UI steps and people read these: a language added changes none.
test('English says days and timers as it always did', () => {
  expect(dayOf(at(14))).toBe('22 Dec 2026')
  expect(momentOf(at(14), now)).toBe('today at 14:05')
  expect(momentOf(at(14) - 86_400, now)).toBe('21 Dec 2026')
  expect([1, 5, 12].map(monthName)).toEqual(['January', 'May', 'December'])
  expect(
    [0, 1, 60, 7200, 86_400, 604_800, 1_209_600, 2_592_000, 2_678_400].map(
      timerLabel,
    ),
  ).toEqual([
    'Off',
    '1 second',
    '1 minute',
    '2 hours',
    '1 day',
    '1 week',
    '2 weeks',
    '1 month',
    '1 month',
  ])
  expect(timerLabel(31_536_000)).toBe('1 year')
  expect(daysLabel(183)).toBe('183 days')
})

test('another language says them in its own way', () => {
  speak('uk')
  expect(dayOf(at(14))).toMatch(/^22 груд\. 2026/u)
  expect(momentOf(at(14), now)).toBe('сьогодні о 14:05')
  expect(monthName(1)).toBe('січень')
  expect([0, 172_800, 604_800].map(timerLabel)).toEqual([
    'Вимкнено',
    '2 дні',
    '1 тиждень',
  ])
  speak('ru')
  expect(monthName(5)).toBe('май')
  expect(daysLabel(183)).toBe('183 дня')
})
