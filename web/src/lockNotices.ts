/**
 * What the app lock tells those that show notifications while nobody sees
 * the page: the Android app (AppLock.kt), the desktop app
 * (desktop/src/app_lock.rs) and the site's push worker (pushWorker.ts).
 * While the app is locked a notification says only that something came,
 * unless the person chose to see names and text. The worker loads this file,
 * so it imports nothing of the page (that part is lockTold.ts). Without the
 * page the app counts as locked: it opens shut.
 */
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'

import { newMessage } from './languageKept'

export const LockState = Schema.Struct({
  // A lock is set, and names and text are not to show while it is shut.
  hides: Schema.Boolean,
  locked: Schema.Boolean,
  // The lock's minutes (appLockSchema.ts): the phone counts them itself, as
  // it stops the page's clock when the app is left.
  idle: Schema.Number,
})
export type LockState = typeof LockState.Type

export const BARE_TITLE = 'CRM Chat'

// The worker reads no localStorage: the state is kept in a cache of its own.
const CACHE = 'crm-chat-lock'
const KEY = 'https://crm-chat.invalid/lock-state'

const decode = Schema.decodeUnknownOption(LockState)

/** Whether a notification hides its words; `windows`: how many are open. */
export const hidesWords = (
  state: Option.Option<LockState>,
  windows: number,
): boolean =>
  Option.exists(
    state,
    ({ hides, locked }) => hides && (locked || windows === 0),
  )

/** The state the page left; none when it never had a lock. */
export const keptLockState = async (): Promise<Option.Option<LockState>> => {
  if (!(await caches.has(CACHE))) {
    return Option.none()
  }
  const kept = await (await caches.open(CACHE)).match(KEY)
  return kept === undefined ? Option.none() : decode(await kept.json())
}

export const keepLockState = async (state: LockState): Promise<void> => {
  if (state.hides || (await caches.has(CACHE))) {
    const cache = await caches.open(CACHE)
    await cache.put(KEY, Response.json(state))
  }
}

/** Takes the words out of the site's notifications that are up. */
export const hideShownWords = async (): Promise<void> => {
  const body = await newMessage()
  for (const worker of await navigator.serviceWorker.getRegistrations()) {
    for (const shown of await worker.getNotifications()) {
      if (shown.body !== body) {
        await worker.showNotification(BARE_TITLE, {
          body,
          tag: shown.tag,
          silent: true,
          data: shown.data,
        })
      }
    }
  }
}
