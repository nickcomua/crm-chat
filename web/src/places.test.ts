import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { type ChatLine, LiveEvent, type StoredFace } from './chatFace'
import { FindContactChat, LoadContacts, SendContact } from './contactsView'
import {
  App,
  Message,
  type Model,
  backMessage,
  initialModel,
  lineIn,
} from './main'
import {
  type Location,
  contactName,
  foundContacts,
  isLive,
  mapsLink,
  placeLine,
  placeTitle,
  sharesNow,
  vcardOf,
} from './places'
import {
  LoadShares,
  LocateDevice,
  MoveLive,
  SendLocation,
  StartLive,
  StopLive,
  TellService,
} from './placesView'
import { lineFrom, showable } from './telegram'

// A made-up place, in the sea.
const place: Location = { latitude: 12.5, longitude: -30.25 }
const point = { latitude: 12.5, longitude: -30.25, accuracy: 9, heading: 0 }
const live = (until: number, stopped = false): Location => ({
  ...place,
  live: { until, updated: 1000, stopped },
})

const ada = { name: 'Ada', phones: ['+1 555 0101'], user: '7' }
const bo = { name: 'Bo', phones: ['+1 555 0102'] }

const face = (id: string, lines: ReadonlyArray<ChatLine> = []): StoredFace => ({
  id,
  time: '12:00',
  preview: 'hi',
  unread: 0,
  receipt: 'none',
  lines,
  history: 'Loaded',
})

const sentLine = (id: string, location: Location): ChatLine => ({
  id,
  text: '📍 Location',
  mine: true,
  time: '12:00',
  date: 1000,
  location,
})

const open = (
  network: 'telegram' | 'whatsapp' = 'telegram',
  extra: Partial<Model> = {},
): Model => ({
  ...UiStruct.evolve(initialModel, {
    login: { _tag: 'Closed' },
    accounts: [
      {
        id: 'a',
        title: 'Me',
        network,
        chats: [{ id: 'a:1', title: 'Ann', kind: 'Dialog' as const }],
      },
    ],
    selectedAccountId: 'a',
    connection: { a: 'Ready' },
    maybeOpenChatId: Option.some('a:1'),
    faces: [face('a:1', [sentLine('5', live(2000))])],
  }),
  ...extra,
})

type Pending = {
  readonly pending: ReadonlyArray<{
    readonly command: { readonly name: string; readonly args: unknown }
  }>
}
const pending = (s: Pending) => s.pending.map(item => item.command.name)
const argsOf = (s: Pending, name: string) =>
  s.pending
    .filter(item => item.command.name === name)
    .map(item => item.command.args)

const attach = (key: 'location' | 'contact') =>
  Message.ClickedAttachEntry({ key })

test('a card says what the place is, and how long a live one lasts', () => {
  expect(placeTitle(place)).toBe('Location')
  expect(placeLine(place, 0)).toBe('12.50000, -30.25000')
  const cafe = { ...place, title: 'Café', address: '1 Quay' }
  expect([placeTitle(cafe), placeLine(cafe, 0)]).toEqual(['Café', '1 Quay'])
  expect(isLive(live(2000), 1500)).toBe(true)
  expect(placeLine(live(2000), 1500)).toBe('Updated 9 min ago · 9 min left')
  expect(placeLine(live(1000 + 5400), 1000)).toBe(
    'Updated just now · 1 h 30 min left',
  )
  expect(isLive(live(2000), 2000)).toBe(false)
  expect(placeLine(live(9000, true), 1500)).toBe('Sharing ended')
  // WhatsApp does not say when it ends.
  expect(placeLine(live(0), 1500)).toBe('Where it started')
})

test('a place opens in the maps app of the phone, or on a page', () => {
  expect(mapsLink({ ...place, title: 'A & B' }, true)).toBe(
    'geo:12.500000,-30.250000?q=12.500000,-30.250000(A%20%26%20B)',
  )
  expect(mapsLink(place, false)).toBe(
    'https://www.openstreetmap.org/?mlat=12.500000&mlon=-30.250000#map=16/12.500000/-30.250000',
  )
})

test('contacts are found by name or number, and save as a vCard', () => {
  expect(foundContacts([ada, bo], 'BO')).toEqual([bo])
  expect(foundContacts([ada, bo], '5550101')).toEqual([ada])
  expect(foundContacts([ada, bo], ' ')).toHaveLength(2)
  expect(contactName({ name: ' ', phones: ['+1'] })).toBe('+1')
  expect(vcardOf({ name: 'Lovelace, Ada', phones: ['+1 555 0101'] })).toBe(
    'BEGIN:VCARD\r\nVERSION:3.0\r\nN:;Lovelace\\, Ada;;;\r\nFN:Lovelace\\, Ada\r\nTEL;type=CELL:+1 555 0101\r\nEND:VCARD\r\n',
  )
})

test('a message carries its place and contacts into the thread', () => {
  const base = { id: '9', outgoing: false, date: 1000 }
  const located = lineFrom({ ...base, text: '', location: place })
  expect(located.location).toEqual(place)
  const shared = lineFrom({ ...base, text: '', contacts: [ada] })
  expect(shared.contacts).toEqual([ada])
  expect(showable(located) && showable(shared)).toBe(true)
})

test('Location opens the map and asks nothing of the device', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(open()).send(attach('location'))
    expect(Option.isSome(s.model.places.picker)).toBe(true)
    expect(pending(s)).toEqual([])
    // Nothing is chosen yet: Send does nothing.
    s.send(Message.ClickedSendLocation())
    expect(pending(s)).toEqual([])
    s.send(Message.MovedMap({ latitude: 1, longitude: 2 }))
      .send(Message.UpdatedPlaceTitle({ value: ' Pier ' }))
      .send(Message.ClickedSendLocation())
    expect(argsOf(s, 'SendLocation')).toEqual([
      {
        accountId: 'a',
        chatId: 'a:1',
        latitude: 1,
        longitude: 2,
        title: 'Pier',
      },
    ])
    expect(Option.isNone(s.model.places.picker)).toBe(true)
    s.resolve(SendLocation, Message.FailedAction({ error: 'no' }))
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a refused position leaves the map to pick on', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(open())
      .send(attach('location'))
      .send(Message.ClickedMyLocation())
      .resolve(LocateDevice, Message.FailedLocate({ error: 'Location is off' }))
    expect(Option.getOrThrow(s.model.places.picker)).toMatchObject({
      locating: false,
      error: 'Location is off',
    })
    expect(backMessage(s.model)).toEqual(
      Option.some(Message.ClosedLocationPicker()),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a live location starts only from its time, runs, and stops', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(open()).send(attach('location')).send(Message.ClickedLiveTimes())
    expect(pending(s)).toEqual([])
    s.send(Message.ClickedShareLive({ seconds: 900 })).resolve(
      LocateDevice,
      Message.LocatedDevice({ purpose: 'Live', seconds: 900, point }),
    )
    expect(argsOf(s, 'StartLive')).toEqual([
      { accountId: 'a', chatId: 'a:1', point, seconds: 900 },
    ])
    s.resolve(
      StartLive,
      Message.SharedLive({
        accountId: 'a',
        chatId: 'a:1',
        line: sentLine('6', live(1900)),
      }),
    ).resolve(
      LoadShares,
      Message.LoadedShares({
        accountId: 'a',
        shares: [{ chatId: 'a:1', messageId: '6', until: 1900 }],
      }),
    )
    expect(sharesNow(s.model.places)).toHaveLength(1)
    // It moves with the device.
    s.send(Message.MovedDevice({ point }))
    expect(argsOf(s, 'MoveLive')).toEqual([{ accountId: 'a', point }])
    s.resolve(MoveLive, Message.CompletedQuietly())
    s.send(Message.ClickedStopLive({ chatId: 'a:1', messageId: '6' }))
    expect(sharesNow(s.model.places)).toEqual([])
    expect(lineIn(s.model, 'a:1', '6')?.location?.live?.stopped).toBe(true)
    s.resolve(StopLive, Message.LoadedShares({ accountId: 'a', shares: [] }))
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a position that comes after the map was closed shares nothing', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(open())
      .send(attach('location'))
      .send(Message.ClosedLocationPicker())
      // The answer to a question asked before it closed.
      .send(Message.LocatedDevice({ purpose: 'Live', seconds: 900, point }))
    expect(pending(s)).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a network without live locations never starts one', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(open('whatsapp'))
      .send(attach('location'))
      .send(Message.ClickedShareLive({ seconds: 900 }))
    expect(pending(s)).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('its time ending ends it, and the Android app is told', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(open('telegram', { androidApp: true })).send(
      Message.LoadedShares({
        accountId: 'a',
        shares: [{ chatId: 'a:1', messageId: '5', until: 2000 }],
      }),
    )
    expect(argsOf(s, 'TellService')).toEqual([
      { network: 'telegram', accountId: 'a', sharing: true },
    ])
    s.resolve(TellService, Message.CompletedQuietly())
    s.send(Message.TickedPlaces({ now: 1999 }))
    expect(sharesNow(s.model.places)).toHaveLength(1)
    s.send(Message.TickedPlaces({ now: 2000 }))
    expect(sharesNow(s.model.places)).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a live location in the thread moves with its events', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const moved = { ...live(2000), latitude: 13 }
    s.given(open()).send(
      Message.ReceivedLive({
        accountId: 'a',
        events: [
          LiveEvent.Location({
            chatId: 'a:1',
            messageId: '5',
            location: moved,
          }),
        ],
      }),
    )
    expect(lineIn(s.model, 'a:1', '5')?.location).toEqual(moved)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a contact is shown before it is sent', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(open('whatsapp'))
      .send(attach('contact'))
      .resolve(
        LoadContacts,
        Message.LoadedContacts({ chatId: 'a:1', contacts: [ada, bo] }),
      )
      .send(Message.PickedContact({ contact: bo }))
    expect(pending(s)).toEqual([])
    expect(backMessage(s.model)).toEqual(
      Option.some(Message.ClickedUnpickContact()),
    )
    s.send(Message.ClickedSendContact())
    expect(argsOf(s, 'SendContact')).toEqual([
      { accountId: 'a', chatId: 'a:1', contact: bo },
    ])
    s.resolve(SendContact, Message.FailedAction({ error: 'no' }))
  }).pipe(Effect.scoped, Effect.runSync)
})

test('Message on a card says when they are not on the network', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(open('whatsapp'))
      .send(Message.ClickedMessageContact({ contact: bo }))
      .resolve(FindContactChat, Message.FoundContactChat({ contact: bo }))
    expect(s.model.notice).toBe('Bo is not on WhatsApp')
  }).pipe(Effect.scoped, Effect.runSync)
})
