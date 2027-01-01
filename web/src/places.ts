/**
 * Locations, live locations and contacts (crates/core's `places.rs`): what
 * a message carries, the page's own state for them (the map to pick from,
 * the map a card opens, the contact list, the live locations shared now),
 * their messages, and what each shows when. Schemas and pure functions
 * only, as in `poll.ts`. The views, updates and Commands are in
 * `placesView.ts` and `contactsView.ts`, the client's calls in
 * `placesCalls.ts`, the map in `map.ts`.
 */
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'

import { english, t } from './words'

/** The live part of a location; times in Unix seconds, 0 when not said. */
const LiveLocation = Schema.Struct({
  until: Schema.Number,
  updated: Schema.Number,
  heading: Schema.optional(Schema.Number),
  // Stopped before its time.
  stopped: Schema.optional(Schema.Boolean),
})

/** A point, a venue (with a title), or a live location. */
export const Location = Schema.Struct({
  latitude: Schema.Number,
  longitude: Schema.Number,
  // Metres; left out when not said.
  accuracy: Schema.optional(Schema.Number),
  title: Schema.optional(Schema.String),
  address: Schema.optional(Schema.String),
  live: Schema.optional(LiveLocation),
})
export type Location = typeof Location.Type

export const Contact = Schema.Struct({
  name: Schema.String,
  phones: Schema.optional(Schema.Array(Schema.String)),
  // The network's own id for the person, for its `contact_chat` alone.
  user: Schema.optional(Schema.String),
})
export type Contact = typeof Contact.Type

/** Where this device is. */
export const LivePoint = Schema.Struct({
  latitude: Schema.Number,
  longitude: Schema.Number,
  accuracy: Schema.Number,
  heading: Schema.Number,
})
export type LivePoint = typeof LivePoint.Type

/** A live location an account shares now, from this device. */
export const LiveShare = Schema.Struct({
  chatId: Schema.String,
  messageId: Schema.String,
  until: Schema.Number,
})
export type LiveShare = typeof LiveShare.Type

/** What the device's position is asked for: the map, or to share it live. */
const Purpose = Schema.Literals(['Point', 'Live'])

/** The map to pick a point on. */
const LocationPicker = Schema.Struct({
  chatId: Schema.String,
  // The map's middle: the point that is sent. None until the map moved or
  // the device said where it is.
  point: Schema.Option(
    Schema.Struct({ latitude: Schema.Number, longitude: Schema.Number }),
  ),
  // The device's position, once asked for; the map goes there.
  here: Schema.Option(LivePoint),
  // How often it went there: the same point again is a move back to it.
  flights: Schema.Number,
  locating: Schema.Boolean,
  // A name for the place: it is sent as a venue then.
  title: Schema.String,
  // The live location's times to choose from are open.
  choosing: Schema.Boolean,
  error: Schema.String,
})
export type LocationPicker = typeof LocationPicker.Type

const ContactPicker = Schema.Struct({
  chatId: Schema.String,
  // None while they load.
  contacts: Schema.Option(Schema.Array(Contact)),
  query: Schema.String,
  // Chosen, and asked about before it is sent.
  chosen: Schema.Option(Contact),
  error: Schema.String,
})
export type ContactPicker = typeof ContactPicker.Type

export const PlacesState = Schema.Struct({
  picker: Schema.Option(LocationPicker),
  // The map a message's card opened.
  viewing: Schema.Option(
    Schema.Struct({ chatId: Schema.String, messageId: Schema.String }),
  ),
  // It could not be loaded.
  mapFailed: Schema.Boolean,
  contacts: Schema.Option(ContactPicker),
  // By account: what each shares now.
  shares: Schema.Record(Schema.String, Schema.Array(LiveShare)),
  // The clock the cards' "ends in" goes by, Unix seconds; ticks while one
  // of them shows.
  now: Schema.Number,
})
export type PlacesState = typeof PlacesState.Type

export const initialPlaces: PlacesState = {
  picker: Option.none(),
  viewing: Option.none(),
  mapFailed: false,
  contacts: Option.none(),
  shares: {},
  now: 0,
}

const Target = { chatId: Schema.String, messageId: Schema.String }

/**
 * The page's messages for locations (merged into `message.ts`, which has
 * the thread line's schema: `chatFace.ts` imports this module).
 */
export const placesMessages = <Line extends Schema.Top>(Line: Line) => ({
  // The attach menu's Location: the map opens. Nothing is asked of the
  // device until "My location" or a live location's time is tapped.
  ClickedMyLocation: {},
  MovedMap: { latitude: Schema.Number, longitude: Schema.Number },
  FailedMap: {},
  RetriedMap: {},
  LocatedDevice: { purpose: Purpose, seconds: Schema.Number, point: LivePoint },
  FailedLocate: { error: Schema.String },
  UpdatedPlaceTitle: { value: Schema.String },
  ClickedSendLocation: {},
  ClickedLiveTimes: {},
  // Share live for this long: the only thing that starts it.
  ClickedShareLive: { seconds: Schema.Number },
  // It joins the thread as a sent message does.
  SharedLive: { accountId: Schema.String, chatId: Schema.String, line: Line },
  ClosedLocationPicker: {},
  // A card in the thread, its map, and the maps app.
  ClickedLocation: Target,
  ClosedLocationMap: {},
  ClickedOpenInMaps: Target,
  // This device moved while it shares, in the shells without a service.
  MovedDevice: { point: LivePoint },
  LoadedShares: { accountId: Schema.String, shares: Schema.Array(LiveShare) },
  ClickedStopLive: Target,
  FailedStopLive: { accountId: Schema.String, error: Schema.String },
  TickedPlaces: { now: Schema.Number },
  // The app's sharing service was stopped from its notification.
  StoppedSharing: {},
})

/** The page's messages for contacts (merged into `message.ts`). */
export const contactMessages = <Face extends Schema.Top>(Face: Face) => ({
  LoadedContacts: { chatId: Schema.String, contacts: Schema.Array(Contact) },
  FailedContacts: { error: Schema.String },
  UpdatedContactQuery: { value: Schema.String },
  // The phone's own contact list (Android, or a browser that has one).
  ClickedDeviceContacts: {},
  PickedContact: { contact: Contact },
  ClickedUnpickContact: {},
  ClickedSendContact: {},
  ClosedContactPicker: {},
  // A contact's card in the thread.
  ClickedMessageContact: { contact: Contact },
  FoundContactChat: {
    contact: Contact,
    // Whose network was asked, where it is not the open account's.
    accountId: Schema.optional(Schema.String),
    face: Schema.optional(Face),
  },
  ClickedCopyContact: { contact: Contact },
  ClickedSaveContact: { contact: Contact },
})

/** The times a live location may be shared for, as Telegram's apps offer. */
export const LIVE_TIMES = [
  [15 * 60, english('15 minutes')],
  [3600, english('1 hour')],
  [8 * 3600, english('8 hours')],
] as const satisfies ReadonlyArray<readonly [number, string]>

/** Whether a live location still moves. */
export const isLive = (place: Location, now: number): boolean =>
  place.live !== undefined &&
  place.live.stopped !== true &&
  // Not said (WhatsApp): it cannot be told to be over.
  (place.live.until === 0 || place.live.until > now)

const minutesText = (seconds: number): string => {
  const minutes = Math.max(1, Math.ceil(seconds / 60))
  return minutes < 60
    ? t('{minutes} min', { minutes })
    : minutes % 60 === 0
      ? t('{hours} h', { hours: minutes / 60 })
      : t('{hours} h {minutes} min', {
          hours: Math.floor(minutes / 60),
          minutes: minutes % 60,
        })
}

/** "12 min left" of a time that ends then. */
export const leftText = (until: number, now: number): string =>
  t('{time} left', { time: minutesText(until - now) })

/** A card's title: the venue's name, or what it is. */
export const placeTitle = (place: Location): string =>
  place.live === undefined
    ? place.title === undefined || place.title === ''
      ? t('Location')
      : place.title
    : t('Live location')

/** The line under it: an address, a live location's state, or the point. */
export const placeLine = (place: Location, now: number): string => {
  const { live } = place
  if (live !== undefined) {
    if (!isLive(place, now)) {
      return t('Sharing ended')
    }
    if (live.until === 0) {
      return t('Where it started')
    }
    const ago = now - live.updated
    const seen =
      live.updated === 0 || ago < 60
        ? t('Updated just now')
        : t('Updated {time} ago', { time: minutesText(ago) })
    return `${seen} · ${leftText(live.until, now)}`
  }
  return place.address !== undefined && place.address !== ''
    ? place.address
    : pointText(place)
}

/** A point as people write it: "48.85837, 2.29448". */
export const pointText = (point: {
  readonly latitude: number
  readonly longitude: number
}): string => `${point.latitude.toFixed(5)}, ${point.longitude.toFixed(5)}`

/**
 * What opens a point in a maps app: `geo:` where the phone asks which app
 * (the Android app), else OpenStreetMap's page.
 */
export const mapsLink = (place: Location, android: boolean): string => {
  const lat = place.latitude.toFixed(6)
  const lon = place.longitude.toFixed(6)
  if (android) {
    const label = encodeURIComponent(placeTitle(place))
    return `geo:${lat},${lon}?q=${lat},${lon}(${label})`
  }
  return `https://www.openstreetmap.org/?mlat=${lat}&mlon=${lon}#map=16/${lat}/${lon}`
}

/** A contact's name, or its number when it has none. */
export const contactName = (contact: Contact): string =>
  contact.name.trim() === ''
    ? (contact.phones?.[0] ?? t('Contact'))
    : contact.name.trim()

/** What Copy puts on the clipboard: the numbers, or the name without one. */
export const contactText = (contact: Contact): string =>
  contact.phones === undefined || contact.phones.length === 0
    ? contactName(contact)
    : contact.phones.join('\n')

/** The contacts whose name or number holds what is typed. */
export const foundContacts = (
  contacts: ReadonlyArray<Contact>,
  query: string,
): ReadonlyArray<Contact> => {
  const words = query.trim().toLowerCase()
  const digits = words.replace(/\D/g, '')
  return words === ''
    ? contacts
    : contacts.filter(
        contact =>
          contact.name.toLowerCase().includes(words) ||
          (digits !== '' &&
            (contact.phones ?? []).some(phone =>
              phone.replace(/\D/g, '').includes(digits),
            )),
      )
}

export const vcardText = (text: string): string =>
  text
    .replace(/\\/g, '\\\\')
    .replace(/\r?\n/g, '\\n')
    .replace(/([,;])/g, '\\$1')

/** A contact as a vCard file, for a browser to save. */
export const vcardOf = (contact: Contact): string => {
  const name = vcardText(contactName(contact))
  return [
    'BEGIN:VCARD',
    'VERSION:3.0',
    `N:;${name};;;`,
    `FN:${name}`,
    ...(contact.phones ?? []).map(phone => `TEL;type=CELL:${vcardText(phone)}`),
    'END:VCARD',
    '',
  ].join('\r\n')
}

/** Every live location shared now, whichever account shares it. */
export const sharesNow = (
  state: PlacesState,
): ReadonlyArray<LiveShare & { readonly accountId: string }> =>
  Object.entries(state.shares).flatMap(([accountId, shares]) =>
    shares
      .filter(share => share.until > state.now)
      .map(share => ({ ...share, accountId })),
  )
