/**
 * How picked photos and videos go out (docs/plans/telegram-gaps.md, 28): as
 * they are, as files with nothing made smaller, covered until a tap, or to
 * be seen once or for some seconds. Schemas and pure rules only, so
 * `message.ts` can import it; the preview's dialog draws them
 * (sendPreviewView.ts).
 */
import * as Schema from 'effect/Schema'

import { t, tCount } from './words'

export const SendHow = Schema.Struct({
  // Every byte as it was picked, shown as a file.
  asFile: Schema.Boolean,
  // Blurred until it is tapped.
  covered: Schema.Boolean,
  // Seconds from opening it until it is gone: 0 seen once, '' it stays.
  timer: Schema.Literals(['', 0, 3, 5, 10, 30, 60]),
})
export type SendHow = typeof SendHow.Type

export const plainHow: SendHow = { asFile: false, covered: false, timer: '' }

/** What the chat's network lets one choose there. */
export type HowOffered = {
  readonly asFile: boolean
  readonly covered: boolean
  readonly once: boolean
  readonly timer: boolean
}

/** What may be chosen for these files: only photos and videos have choices. */
export const offeredFor = (
  kinds: ReadonlyArray<string>,
  network: HowOffered,
  privateChat: boolean,
): HowOffered => {
  const pictures = kinds.some(kind => kind === 'picture' || kind === 'video')
  // Which file goes away after a look must be plain: all of them, or none.
  const only = kinds.every(kind => kind === 'picture' || kind === 'video')
  return {
    asFile: network.asFile && pictures,
    covered: network.covered && pictures,
    once: network.once && only && privateChat,
    timer: network.timer && only && privateChat,
  }
}

/**
 * The choices as they are sent: a file is never covered or timed, and what
 * is not offered here is not asked for.
 */
export const settledHow = (how: SendHow, offered: HowOffered): SendHow => {
  const asFile = how.asFile && offered.asFile
  const timed = how.timer === 0 ? offered.once : offered.timer
  return {
    asFile,
    covered: how.covered && offered.covered && !asFile,
    timer: timed && !asFile ? how.timer : '',
  }
}

/** The timers to choose from, with their words. */
export const timersOf = (
  offered: HowOffered,
): ReadonlyArray<{
  readonly value: SendHow['timer']
  readonly label: string
}> =>
  offered.once || offered.timer
    ? [
        { value: '', label: t('Keep in the chat') },
        ...(offered.once ? [{ value: 0 as const, label: t('View once') }] : []),
        ...(offered.timer
          ? ([3, 5, 10, 30, 60] as const).map(value => ({
              value,
              label: tCount(
                value,
                '{count} second after opening',
                '{count} seconds after opening',
              ),
            }))
          : []),
      ]
    : []

/** A select's value as a timer. */
export const timerFrom = (value: string): SendHow['timer'] => {
  const seconds = Number(value)
  return value === '' || !Schema.is(SendHow.fields.timer)(seconds)
    ? ''
    : seconds
}

/** The upload's fields for the choices (crates/core `Upload`). */
export const howFields = (how: {
  readonly covered?: boolean | undefined
  readonly timer?: number | undefined
}): { spoiler?: true; selfDestruct?: number } => ({
  ...(how.covered === true ? { spoiler: true as const } : {}),
  ...(how.timer === undefined ? {} : { selfDestruct: how.timer }),
})
