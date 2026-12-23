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
