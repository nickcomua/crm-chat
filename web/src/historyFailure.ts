import { type StoredFace } from './chatFace'

/**
 * Why a chat's messages did not come, as the thread says it. A network's
 * half answers with a sentence written for a person, or with an error's own
 * text (codes, addresses): only a sentence is shown, both go to the log.
 */
export const reasonShown = (reason: string): string =>
  /^\p{Lu}.*\s.*[.!?…]$/su.test(reason) &&
  !/https?:|\bHTTP\b|\b[A-Z]+_[A-Z_]+\b|\bcode\b|[{}<>]|\b\w*Error\b/u.test(
    reason,
  )
    ? reason
    : ''

/** The error of a command, for the log and for `reasonShown`. */
export const historyFailed = (cause: unknown): { error?: string } => {
  const said =
    typeof cause === 'string'
      ? cause
      : cause instanceof Error
        ? cause.message
        : ''
  console.error('messages not loaded:', said === '' ? cause : said)
  const error = reasonShown(said)
  return error === '' ? {} : { error }
}

/** The face of a chat whose messages did not come. */
export const withoutHistory = (
  face: StoredFace,
  error: string | undefined,
): StoredFace => ({
  ...face,
  history: 'Failed',
  historyError: error ?? '',
})
