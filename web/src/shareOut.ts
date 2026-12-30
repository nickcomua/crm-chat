/**
 * Text given to another app: Android's share sheet (MainActivity.kt), or the
 * browser's where it has one. Only at a tap; the person picks where it goes.
 */
import * as Effect from 'effect/Effect'
import * as Schema from 'effect/Schema'
import { Command } from 'effect/ui'

import { Message } from './message'
import { inAndroidApp } from './telegramApp'
import { t } from './words'

const androidShare = (): ((text: string) => unknown) | undefined => {
  const bridge: unknown = Reflect.get(globalThis, 'CrmAndroid')
  if (!inAndroidApp() || typeof bridge !== 'object' || bridge === null) {
    return undefined
  }
  const share: unknown = Reflect.get(bridge, 'shareText')
  return typeof share === 'function'
    ? text => Reflect.apply(share, bridge, [text])
    : undefined
}

/** Whether this device has a share sheet the app can open. */
export const sharesOut = (): boolean =>
  androidShare() !== undefined ||
  (typeof navigator !== 'undefined' && 'share' in navigator)

export const ShareText = Command.make(
  'ShareText',
  { args: { text: Schema.String } },
  ({ text }) =>
    Effect.tryPromise(async () => {
      const share = androidShare()
      await (share === undefined ? navigator.share({ text }) : share(text))
    }).pipe(
      Effect.match({
        onSuccess: () => Message.CompletedQuietly(),
        onFailure: ({ cause }) =>
          // Closed without a choice.
          cause instanceof DOMException && cause.name === 'AbortError'
            ? Message.CompletedQuietly()
            : Message.FailedAction({ error: t('It could not be shared') }),
      }),
    ),
)
