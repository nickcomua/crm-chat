/** Dates in words, for the settings' pages. */

/** "22 Dec 2026" of a Unix time in seconds. */
export const dayOf = (seconds: number): string =>
  new Date(seconds * 1000).toLocaleDateString('en-GB', {
    day: 'numeric',
    month: 'short',
    year: 'numeric',
  })

/** "today at 14:05", or the day. */
export const momentOf = (seconds: number, now: number): string => {
  const date = new Date(seconds * 1000)
  return date.toDateString() === new Date(now).toDateString()
    ? `today at ${date.toLocaleTimeString('en-GB', {
        hour: '2-digit',
        minute: '2-digit',
      })}`
    : dayOf(seconds)
}

const TIME_UNITS: ReadonlyArray<readonly [number, string]> = [
  [365 * 86_400, 'year'],
  [31 * 86_400, 'month'],
  [30 * 86_400, 'month'],
  [7 * 86_400, 'week'],
  [86_400, 'day'],
  [3_600, 'hour'],
  [60, 'minute'],
  [1, 'second'],
]

/** An auto-delete timer as Telegram's menu says it: "Off", "1 week". */
export const timerLabel = (seconds: number): string => {
  if (seconds <= 0) {
    return 'Off'
  }
  const [size, unit] = TIME_UNITS.find(([size]) => seconds % size === 0) ?? [
    1,
    'second',
  ]
  const count = seconds / size
  return `${count} ${unit}${count === 1 ? '' : 's'}`
}
