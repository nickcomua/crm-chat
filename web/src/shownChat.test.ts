import * as Schema from 'effect/Schema'
import { UiStruct } from 'effect/ui'
import { expect, test } from 'vitest'

import { type ChatLine, type StoredFace, rowMoment } from './chatFace'
// First of the app's: shownChat.ts and main.ts import each other.
import { type Model, initialModel } from './main'
import { NETWORKS } from './networks'
import { waiting } from './notices'
import cases from './shownCases.json'
import {
  asks,
  isShared,
  listedFace,
  mayNotify,
  nextToAsk,
  notAnswered,
  placeIn,
  placeOf,
  settled,
  unreadOf,
} from './shownChat'
import { Talk } from './shownChatState'

const face = (id: string, extra: Partial<StoredFace> = {}): StoredFace => ({
  id,
  time: '09:00',
  preview: '',
  unread: 0,
  receipt: 'none',
  lines: [],
  ...extra,
})

// The JSON's own type is a union of as many shapes as it has cases.
const Case = Schema.Struct({
  says: Schema.String,
  network: Schema.Literals(NETWORKS),
  rules: Schema.optional(
    Schema.Struct({
      hideService: Schema.optional(Schema.Boolean),
      aside: Schema.optional(Schema.Record(Schema.String, Schema.Boolean)),
      shown: Schema.optional(Schema.Array(Schema.String)),
      quietShares: Schema.optional(Schema.Boolean),
    }),
  ),
  talk: Talk,
  wordless: Schema.optional(Schema.Number),
  chat: Schema.optional(
    Schema.Struct({
      group: Schema.optional(Schema.Boolean),
      serviceLine: Schema.optional(Schema.Boolean),
      shared: Schema.optional(Schema.Boolean),
      unread: Schema.optional(Schema.Number),
      answeredLast: Schema.optional(Schema.Boolean),
      pinned: Schema.optional(Schema.Boolean),
      archived: Schema.optional(Schema.Boolean),
      markedUnread: Schema.optional(Schema.Boolean),
      draft: Schema.optional(Schema.String),
    }),
  ),
  place: Schema.Literals(['shown', 'hidden', 'aside']),
  unread: Schema.Number,
})
const CASES: ReadonlyArray<typeof Case.Type> = Schema.decodeUnknownSync(
  Schema.Array(Case),
)(cases)

test.each(CASES)('$says', one => {
  const { network, talk, chat = {} } = one
  const rules = {
    hideService: one.rules?.hideService ?? true,
    aside: one.rules?.aside ?? {},
    shown: one.rules?.shown ?? [],
    quietShares: one.rules?.quietShares ?? false,
  }
  const { answeredLast, group, unread, ...row } = chat
  const kind = group === true ? 'Group' : 'Dialog'
  const shown = face('a:1', {
    ...row,
    unread: unread ?? 0,
    receipt: answeredLast === true ? 'read' : 'none',
  })
  const place = placeOf(rules, network, kind, shown, talk)
  expect(place).toBe(one.place)
  expect(unreadOf(rules, network, kind, shown, talk, one.wordless ?? 0)).toBe(
    one.unread,
  )
  if (place !== 'shown') {
    expect(asks(rules, network, kind, shown)).toBe(true)
  }
})

const line = (extra: Partial<ChatLine>): ChatLine => ({
  id: '5',
  text: '',
  time: '09:00',
  mine: false,
  date: 1_000,
  ...extra,
})

test('what has no word of the sender’s own', () => {
  const linkPreview = { url: 'https://example.com', title: 'A reel' }
  expect(isShared(line({ linkPreview }))).toBe(true)
  expect(isShared(line({ linkPreview, text: 'look' }))).toBe(false)
  expect(
    isShared(line({ text: ' https://a.example/x  http://b.example' })),
  ).toBe(true)
  expect(isShared(line({ text: 'https://a.example is good' }))).toBe(false)
  expect(isShared(line({ shared: true, text: 'Story' }))).toBe(true)
  expect(isShared(line({ text: 'hello' }))).toBe(false)
  expect(isShared(line({}))).toBe(false)
})

const model = UiStruct.evolve(initialModel, {
  starting: false,
  accounts: [
    {
      id: 'm',
      title: 'Me',
      network: 'messenger',
      chats: [
        { id: 'm:1', title: 'Ann', kind: 'Dialog' },
        { id: 'm:2', title: 'Bob', kind: 'Dialog' },
        { id: 'm:3', title: 'Friends', kind: 'Group' },
        { id: 'm:4', title: 'Cid', kind: 'Dialog' },
      ],
    },
  ],
  connection: { m: 'Ready' },
  faces: [
    face('m:1', { unread: 1, date: 40, serviceLine: true }),
    face('m:2', { unread: 2, date: 30 }),
    face('m:3', { unread: 3, date: 50 }),
    face('m:4', { unread: 0, date: 20, receipt: 'read' }),
  ],
  shownChats: known => ({ ...known, told: true, since: 100 }),
  addressBook: state => ({ ...state, loaded: true }),
})

const known = (talks: Model['shownChats']['talks']): Model =>
  UiStruct.evolve(model, { shownChats: state => ({ ...state, talks }) })

test('until it is known a chat is shown, and the newest is asked about', () => {
  expect(placeIn(model, 'm:1')).toBe('shown')
  expect(placeIn(model, 'm:2')).toBe('shown')
  expect(nextToAsk(model)?.chat).toBe('m:1')
  const one = known({ 'm:1': { talk: 'service', date: 40 } })
  expect(placeIn(one, 'm:1')).toBe('hidden')
  expect(nextToAsk(one)?.chat).toBe('m:2')
  const both = known({
    'm:1': { talk: 'service', date: 40 },
    'm:2': { talk: 'unanswered', date: 30 },
  })
  expect(nextToAsk(both)).toBeUndefined()
  expect(notAnswered(both, 'messenger').map(({ id }) => id)).toEqual(['m:2'])
  // Neither is in a number.
  expect(waiting(both)).toBe(3)
  expect(listedFace(both, 'm:2').unread).toBe(0)
})

test('an answer brings a chat back at once', () => {
  const talks = { 'm:2': { talk: 'unanswered', date: 30 } } as const
  const aside = known(talks)
  expect(placeIn(aside, 'm:2')).toBe('aside')
  const answered = settled(aside.shownChats, [
    face('m:2', { date: 60, receipt: 'sent' }),
  ])
  expect(answered.talks['m:2']?.talk).toBe('answered')
  // Nothing to change: the same state.
  expect(settled(answered, model.faces)).toBe(answered)
})

test('a contact is no stranger, a friend on the network is', () => {
  const talks = { 'm:2': { talk: 'unanswered', date: 30 } } as const
  const contact = UiStruct.evolve(known(talks), {
    addressBook: state => ({
      ...state,
      book: {
        ...state.book,
        people: [
          {
            id: 'p',
            name: 'Bob',
            members: [
              { network: 'messenger', account: 'm', chat: 'm:2', name: 'Bob' },
            ],
          },
        ],
      },
    }),
  })
  expect(placeIn(contact, 'm:2')).toBe('shown')
  expect(mayNotify(contact, 'm:2', line({ text: 'hi' }))).toBe(true)
})

test('until the contacts are read, those of the last visit hold', () => {
  const aside = known({ 'm:2': { talk: 'unanswered', date: 30 } })
  const starting = UiStruct.evolve(aside, {
    addressBook: state => ({ ...state, loaded: false }),
  })
  expect(placeIn(starting, 'm:2')).toBe('aside')
  const kept = UiStruct.evolve(starting, {
    shownChats: state => ({ ...state, contacts: ['m:2'] }),
  })
  expect(placeIn(kept, 'm:2')).toBe('shown')
})

test('what notifies: words of somebody answered', () => {
  const friends = line({ service: { _tag: 'Note' } })
  expect(mayNotify(model, 'm:1', friends)).toBe(false)
  // Whether they were ever answered has to be found out first.
  expect(mayNotify(model, 'm:2', line({ text: 'hi' }))).toBe('ask')
  const answered = known({ 'm:2': { talk: 'answered', date: 1 } })
  expect(mayNotify(answered, 'm:2', line({ text: 'hi' }))).toBe(true)
  const post = line({ shared: true, text: 'Story' })
  expect(mayNotify(answered, 'm:2', post)).toBe(true)
  const quiet = UiStruct.evolve(answered, {
    settings: settings => ({ ...settings, quietShares: true }),
  })
  expect(mayNotify(quiet, 'm:2', post)).toBe(false)
  expect(mayNotify(quiet, 'm:3', post)).toBe(true)
})

test('a row says the day of what is not from today', () => {
  const now = new Date(2026, 11, 30, 15, 0)
  const at = (...of: [number, number, number, number, number]) => ({
    time: 'clock',
    date: new Date(...of).getTime() / 1000,
  })
  expect(rowMoment(at(2026, 11, 30, 0, 1), now)).toBe('clock')
  expect(rowMoment(at(2026, 11, 29, 23, 59), now)).toBe('Tue')
  expect(rowMoment(at(2026, 11, 24, 1, 0), now)).toBe('Thu')
  expect(rowMoment(at(2026, 11, 23, 23, 0), now)).toBe('23 Dec')
  expect(rowMoment(at(2025, 3, 2, 9, 0), now)).toBe('02/04/25')
  expect(rowMoment({ time: '' }, now)).toBe('')
})
