/*
 * What kind of failure an error of a picture's file is, and the failures of
 * photos on their way out, for the list of them (pictureLog.ts).
 */
import { diag } from './diag'
import { keepFailure } from './pictureLog'
import { networkOf } from './telegram'

/**
 * What a failure is, for the log and for what is done about it. An error's
 * own text may hold an address: it is never kept or shown.
 */
type Why =
  | 'offline'
  | 'slow'
  | 'refused'
  | 'missing'
  | 'too large'
  | 'too often'
  | 'not readable'
  | 'not decoded'
  | 'other'

export const whyOf = (error: unknown): Why => {
  const cause = error instanceof Error ? (error.cause ?? error) : error
  // The apps answer with a text or with a record that has one.
  const said: unknown =
    typeof cause === 'object' && cause !== null && !(cause instanceof Error)
      ? Reflect.get(cause, 'message')
      : cause
  // Numbers in an address say nothing.
  const text = String(said).replaceAll(/https?:\S+/gu, '')
  return /NotReadable|file could not be (read|found)/u.test(text)
    ? 'not readable'
    : /timed? ?out|too slow/iu.test(text)
      ? 'slow'
      : /connect|offline|dns|network is|unreachable|sending request/iu.test(
            text,
          )
        ? 'offline'
        : /429|FLOOD|too many/iu.test(text)
          ? 'too often'
          : /\b(401|403|410)\b|forbidden|expired/iu.test(text)
            ? 'refused'
            : /\b404\b|NOT_FOUND|no file|NOT_DOWNLOADED/iu.test(text)
              ? 'missing'
              : /TOO_LARGE/u.test(text)
                ? 'too large'
                : 'other'
}

/** Which photo a send is about, in this page. */
export const sendKey = (sending: string | undefined): string =>
  `send ${sending ?? ''}`

/** Counts the failed sends the page has no key for. */
let unnamed = 0

/** Says that a photo of one's own was not sent, and why. */
export const notSent = (
  accountId: string,
  error: unknown,
  sending?: string,
): void => {
  const why = whyOf(error)
  diag(`photo not sent: ${why}, ${networkOf(accountId)}`)
  unnamed += 1
  keepFailure(sending === undefined ? `unnamed ${unnamed}` : sendKey(sending), {
    accountId,
    what: 'sending',
    why,
    end: 'given up',
  })
}
