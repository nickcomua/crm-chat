/**
 * The shell's side of reminders, snoozed chats and the desktop's settings:
 * `later`, `later_change` (desktop/src/later.rs, crates/telegram-web) and
 * `desktop_settings` (desktop/src/background.rs). One request at a time:
 * the browser's client may not read the file while it writes it, and
 * answers that overtook each other would leave the page with an old state.
 */
import * as Schema from 'effect/Schema'

import {
  DesktopSettings,
  Later,
  type LaterChange,
  Reminder,
} from './laterState'
import { inApp, invoke } from './telegram'

let last: Promise<unknown> = Promise.resolve()

const inTurn = <A>(work: () => Promise<A>): Promise<A> => {
  const next = last.then(work, work)
  last = next.catch(() => undefined)
  return next
}

const decodeLater = Schema.decodeUnknownSync(Later)
const decodeDue = Schema.decodeUnknownSync(Schema.Array(Reminder))
const decodeSettings = Schema.decodeUnknownSync(DesktopSettings)

/** The Android app's bridge: show what is due, and set the next alarm. */
const checkReminders = (): void => {
  const bridge: unknown = Reflect.get(globalThis, 'CrmAndroid')
  if (typeof bridge === 'object' && bridge !== null) {
    const check: unknown = Reflect.get(bridge, 'checkReminders')
    if (typeof check === 'function') {
      Reflect.apply(check, bridge, [])
    }
  }
}

/**
 * What is put off now. In the browser also the reminders that came due,
 * each once: no shell shows them there.
 */
export const readLater = (): Promise<{
  readonly later: Later
  readonly due: ReadonlyArray<Reminder>
}> =>
  inTurn(async () => {
    checkReminders()
    const due = inApp() ? [] : decodeDue(await invoke('later_due'))
    return { later: decodeLater(await invoke('later')), due }
  })

/** What is snoozed, for the chat list's first drawing; [] when unread. */
export const readSnoozes = (): Promise<Later['snoozes']> =>
  inTurn(async () => decodeLater(await invoke('later')).snoozes).catch(() => [])

export const changeLater = (change: LaterChange): Promise<Later> =>
  inTurn(async () => {
    const later = decodeLater(await invoke('later_change', { change }))
    if (change._tag !== 'Arrived') {
      checkReminders()
    }
    return later
  })

export const desktopSettings = async (): Promise<DesktopSettings> =>
  decodeSettings(await invoke('desktop_settings'))

export const setDesktopSettings = async (
  closeToTray: boolean,
  openAtLogin: boolean,
): Promise<DesktopSettings> =>
  decodeSettings(
    await invoke('set_desktop_settings', { closeToTray, openAtLogin }),
  )

/** What a clicked notification of the desktop app opens; '' for none. */
export const desktopNotified = async (): Promise<string> => {
  const taken = await invoke('take_notified_chat')
  return typeof taken === 'string' ? taken : ''
}
