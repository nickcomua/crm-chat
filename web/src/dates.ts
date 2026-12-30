/** Dates in words, for the settings' pages, in the app's language. */
import { locale, t, tCount } from './words'

/** "22 Dec 2026" of a Unix time in seconds. */
export const dayOf = (seconds: number): string =>
  new Date(seconds * 1000).toLocaleDateString(locale('en-GB'), {
    day: 'numeric',
    month: 'short',
    year: 'numeric',
  })

/** "today at 14:05", or the day. */
export const momentOf = (seconds: number, now: number): string => {
  const date = new Date(seconds * 1000)
  return date.toDateString() === new Date(now).toDateString()
    ? t('today at {time}', {
        time: date.toLocaleTimeString(locale('en-GB'), {
          hour: '2-digit',
          minute: '2-digit',
        }),
      })
    : dayOf(seconds)
}

/** "today at 14:05", or the day with the time. */
export const clockOf = (seconds: number, now: number): string => {
  const date = new Date(seconds * 1000)
  return date.toDateString() === new Date(now).toDateString()
    ? momentOf(seconds, now)
    : `${dayOf(seconds)}, ${date.toLocaleTimeString(locale('en-GB'), {
        hour: '2-digit',
        minute: '2-digit',
      })}`
}

/** A month's name by itself, from 1. */
export const monthName = (month: number): string =>
  new Date(2000, month - 1, 1).toLocaleDateString(locale('en-GB'), {
    month: 'long',
  })

const years = (count: number) => tCount(count, '{count} year', '{count} years')
const months = (count: number) =>
  tCount(count, '{count} month', '{count} months')
const weeks = (count: number) => tCount(count, '{count} week', '{count} weeks')
const days = (count: number) => tCount(count, '{count} day', '{count} days')
const hours = (count: number) => tCount(count, '{count} hour', '{count} hours')
const minutes = (count: number) =>
  tCount(count, '{count} minute', '{count} minutes')
const seconds = (count: number) =>
  tCount(count, '{count} second', '{count} seconds')

const TIME_UNITS: ReadonlyArray<
  readonly [size: number, said: (count: number) => string]
> = [
  [365 * 86_400, years],
  [31 * 86_400, months],
  [30 * 86_400, months],
  [7 * 86_400, weeks],
  [86_400, days],
  [3_600, hours],
  [60, minutes],
]

/** An auto-delete timer as Telegram's menu says it: "Off", "1 week". */
export const timerLabel = (time: number): string => {
  if (time <= 0) {
    return t('Off##timer')
  }
  const [size, said] = TIME_UNITS.find(([size]) => time % size === 0) ?? [
    1,
    seconds,
  ]
  return said(time / size)
}

/** "30 days". */
export const daysLabel = days
