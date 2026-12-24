/**
 * The calls behind locations and contacts: the account's client
 * (`send_location` and the like, crates/network's `Locations`,
 * `LiveLocations` and `Contacts`), and the device: where it is, its contact
 * list, and the Android app's sharing service (LiveShareService.kt).
 */
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'

import type { StoredFace } from './chatFace'
import {
  Contact,
  type LivePoint,
  LiveShare,
  type Location,
  contactName,
  vcardOf,
} from './places'
import {
  type TdMessage,
  accountCall,
  decodeFace,
  messageOrFail,
} from './telegram'
import { t } from './words'

export const sendLocation = async (
  id: string,
  chatId: string,
  location: Pick<Location, 'latitude' | 'longitude' | 'title'>,
): Promise<TdMessage> =>
  messageOrFail(await accountCall(id, 'send_location', { chatId, location }))

export const startLiveLocation = async (
  id: string,
  chatId: string,
  point: LivePoint,
  seconds: number,
): Promise<TdMessage> =>
  messageOrFail(
    await accountCall(id, 'start_live_location', { chatId, point, seconds }),
  )

export const moveLiveLocation = async (
  id: string,
  chatId: string,
  messageId: string,
  point: LivePoint,
): Promise<void> => {
  await accountCall(id, 'move_live_location', { chatId, messageId, point })
}

export const stopLiveLocation = async (
  id: string,
  chatId: string,
  messageId: string,
): Promise<void> => {
  await accountCall(id, 'stop_live_location', { chatId, messageId })
}

const decodeShares = Schema.decodeUnknownOption(Schema.Array(LiveShare))

/** The live locations the account shares now. */
export const liveShares = async (
  id: string,
): Promise<ReadonlyArray<LiveShare>> =>
  Option.getOrElse(decodeShares(await accountCall(id, 'live_shares')), () => [])

export const sendContact = async (
  id: string,
  chatId: string,
  contact: Contact,
): Promise<TdMessage> =>
  messageOrFail(await accountCall(id, 'send_contact', { chatId, contact }))

const decodeContacts = Schema.decodeUnknownOption(Schema.Array(Contact))

/** The network's own contact list, by name. */
export const listContacts = async (
  id: string,
): Promise<ReadonlyArray<Contact>> =>
  Option.getOrElse(decodeContacts(await accountCall(id, 'contacts')), () => [])

/** The chat with a contact, when they are on the network. */
export const contactChat = async (
  id: string,
  contact: Contact,
): Promise<StoredFace | undefined> =>
  decodeFace(await accountCall(id, 'contact_chat', { contact }))[0]

// The device

/** How the Android app answers `pickContact` (MainActivity.kt). */
const CONTACT_EVENT = 'crm:contact'
/** The sharing service was stopped from its notification. */
export const SHARING_STOPPED_EVENT = 'crm:sharing-stopped'

const androidCall = (name: string, ...args: ReadonlyArray<unknown>) => {
  const bridge: unknown = Reflect.get(globalThis, 'CrmAndroid')
  if (typeof bridge !== 'object' || bridge === null) {
    return false
  }
  const call: unknown = Reflect.get(bridge, name)
  if (typeof call !== 'function') {
    return false
  }
  Reflect.apply(call, bridge, args)
  return true
}

export const pointOf = (position: GeolocationPosition): LivePoint => {
  const { latitude, longitude, accuracy, heading } = position.coords
  // Degrees 1–360, as the networks take it; 0 when not moving.
  const way = heading === null || Number.isNaN(heading) ? 0 : heading
  return {
    latitude,
    longitude,
    accuracy: Math.round(accuracy),
    heading: way === 0 ? 0 : Math.max(1, Math.round(way)),
  }
}

const refusal = (error: GeolocationPositionError): string =>
  error.code === error.PERMISSION_DENIED
    ? t(
        'Location access is off for this app. Allow it in the settings, or pick a point on the map.',
      )
    : t('Could not find where this device is. Pick a point on the map.')

/**
 * Where the device is. The browser, or Android, asks the person first; only
 * a tap calls this.
 */
export const locateDevice = (): Promise<LivePoint> =>
  new Promise((resolve, reject) => {
    if (typeof navigator === 'undefined' || !('geolocation' in navigator)) {
      reject(
        new Error(
          t('This device does not say where it is. Pick a point on the map.'),
        ),
      )
      return
    }
    navigator.geolocation.getCurrentPosition(
      position => resolve(pointOf(position)),
      error => reject(new Error(refusal(error))),
      { enableHighAccuracy: true, timeout: 20_000, maximumAge: 30_000 },
    )
  })

/** The account was logged out: the app's service forgets it. */
export const forgetSharesOf = (accountId: string) =>
  androidCall('forgetShares', accountId)

/** The app shares in the background itself, for this account. */
export const shareInBackground = (network: string, accountId: string) =>
  androidCall('shareLocation', network, accountId)

/** What is shared changed: the app's service looks again, and may end. */
export const sharesChanged = () => androidCall('sharesChanged')

type ContactsManager = {
  readonly select: (properties: ReadonlyArray<string>) => Promise<
    ReadonlyArray<{
      readonly name?: ReadonlyArray<string>
      readonly tel?: ReadonlyArray<string>
    }>
  >
}

const isManager = (value: unknown): value is ContactsManager =>
  typeof value === 'object' &&
  value !== null &&
  typeof Reflect.get(value, 'select') === 'function'

const browserContacts = (): ContactsManager | undefined => {
  const manager: unknown =
    typeof navigator === 'undefined'
      ? undefined
      : Reflect.get(navigator, 'contacts')
  return isManager(manager) ? manager : undefined
}

const androidPicks = (): boolean => {
  const bridge: unknown = Reflect.get(globalThis, 'CrmAndroid')
  return (
    typeof bridge === 'object' &&
    bridge !== null &&
    typeof Reflect.get(bridge, 'pickContact') === 'function'
  )
}

/** Whether the device's own contact list can be picked from. */
export const deviceHasContacts = (): boolean =>
  androidPicks() || browserContacts() !== undefined

/**
 * One contact out of the phone's own list. The system's picker gives only
 * the one that is tapped, so the app needs no permission for contacts.
 * Undefined when none was.
 */
export const pickDeviceContact = async (): Promise<Contact | undefined> => {
  if (androidPicks()) {
    return new Promise(resolve => {
      document.addEventListener(
        CONTACT_EVENT,
        event => {
          const detail: unknown =
            event instanceof CustomEvent ? event.detail : undefined
          resolve(
            Option.getOrUndefined(Schema.decodeUnknownOption(Contact)(detail)),
          )
        },
        { once: true },
      )
      androidCall('pickContact')
    })
  }
  const [picked] = (await browserContacts()?.select(['name', 'tel'])) ?? []
  return picked === undefined
    ? undefined
    : { name: picked.name?.[0] ?? '', phones: [...new Set(picked.tel)] }
}

/** Whether a contact can be saved: the app's contacts, or a browser's file. */
export const savesContacts = (inApp: boolean): boolean =>
  androidPicks() || !inApp

/** Android's "new contact" form, filled in; a vCard file in a browser. */
export const saveContact = (contact: Contact): void => {
  if (
    androidCall('saveContact', contactName(contact), contact.phones?.[0] ?? '')
  ) {
    return
  }
  const url = URL.createObjectURL(
    new Blob([vcardOf(contact)], { type: 'text/vcard' }),
  )
  const link = document.createElement('a')
  link.href = url
  link.download = `${contactName(contact).replace(/[\\/:*?"<>|]/g, '_')}.vcf`
  link.click()
  setTimeout(() => URL.revokeObjectURL(url), 10_000)
}
