import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import {
  LoadCarrierTexts,
  SetCarrierTexts,
  composerHint,
  goesEncrypted,
  turnOf,
} from './carriage'
import type { StoredFace } from './chatFace'
import { SwipeGestures } from './gestures'
// main.ts first: the page's modules import each other.
import { App, Message, type Model, initialModel } from './main'
import { decodeFace, lineFrom } from './telegram'

const face = (over: Partial<StoredFace> & { id: string }): StoredFace => ({
  time: '',
  preview: 'Hi',
  unread: 0,
  receipt: 'none',
  lines: [],
  history: 'Loaded',
  ...over,
})

const seeded: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [
    {
      id: 'g',
      title: 'Phone',
      network: 'googlemessages',
      chats: [
        { id: 'g:rcs', title: 'Rita', kind: 'Dialog' },
        { id: 'g:sms', title: 'Sam', kind: 'Dialog' },
        { id: 'g:shop', title: 'SHOP', kind: 'Dialog' },
      ],
    },
  ],
  faces: [
    face({ id: 'g:rcs', carriage: 'Rcs' }),
    face({ id: 'g:sms', carriage: 'Sms', closed: 'CarrierOff' }),
    face({ id: 'g:shop', carriage: 'Sms', closed: 'NoReplies' }),
  ],
  selectedAccountId: 'g',
  connection: { g: 'Ready' },
})

const closedOf = (model: Model) =>
  model.faces.map(({ id, closed }) => [id, closed])

test('allowing SMS opens the chats that waited for it, and no other', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(seeded).send(Message.ClickedAccounts())
    s.resolve(
      LoadCarrierTexts,
      Message.LoadedCarrierTexts({ accountId: 'g', on: false }),
    )
    expect(s.model.carrierTexts['g']?.on).toBe(false)
    s.send(Message.ClickedCarrierTexts({ accountId: 'g', on: true }))
    // Nothing is open before the client has kept it.
    expect(closedOf(s.model)[1]).toEqual(['g:sms', 'CarrierOff'])
    s.resolve(
      SetCarrierTexts,
      Message.FailedCarrierTexts({ accountId: 'g', error: 'Not now' }),
    )
    expect(s.model.carrierTexts['g']).toEqual({
      on: false,
      busy: false,
      note: 'Not now',
    })
    s.send(Message.ClickedCarrierTexts({ accountId: 'g', on: true }))
    s.resolve(
      SetCarrierTexts,
      Message.ChangedCarrierTexts({ accountId: 'g', on: true }),
    )
    expect(closedOf(s.model)).toEqual([
      ['g:rcs', undefined],
      ['g:sms', undefined],
      ['g:shop', 'NoReplies'],
    ])
    s.send(Message.ClickedCarrierTexts({ accountId: 'g', on: false }))
    s.resolve(
      SetCarrierTexts,
      Message.ChangedCarrierTexts({ accountId: 'g', on: false }),
    )
    expect(closedOf(s.model)).toEqual([
      ['g:rcs', undefined],
      ['g:sms', 'CarrierOff'],
      ['g:shop', 'NoReplies'],
    ])
  }).pipe(Effect.scoped, Effect.runSync)
})

const field = HtmlLocator.role('textbox', { name: 'Message' })
const allow = HtmlLocator.role('button', { name: 'Allow SMS and MMS' })

const opened = (id: string): Model =>
  UiStruct.evolve(seeded, { maybeOpenChatId: Option.some(id) })

test('a closed chat says why in the composer’s place', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(opened('g:sms'))
      .expectMount(SwipeGestures({ back: true, reply: false }))
      .expect(field)
      .toBeAbsent()
      .expect(HtmlLocator.role('note'))
      .toHaveText(/Your carrier may charge/)
      .expect(allow)
      .toExist()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('with RCS off on the phone a closed chat says that', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(opened('g:sms'), {
        faces: faces =>
          faces.map(one =>
            one.id === 'g:sms' ? { ...one, closed: 'RcsOff' as const } : one,
          ),
      }),
    )
      .expectMount(SwipeGestures({ back: true, reply: false }))
      .expect(HtmlLocator.role('note'))
      .toHaveText(/RCS is off on your phone/)
      .expect(allow)
      .toExist()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a group’s header says its way and how many are in it', () => {
  const group = (over: Partial<StoredFace>): Model =>
    UiStruct.evolve(opened('g:trip'), {
      accounts: accounts =>
        accounts.map(account => ({
          ...account,
          chats: [{ id: 'g:trip', title: 'Trip', kind: 'Group' as const }],
        })),
      faces: () => [face({ id: 'g:trip', closed: 'NoReplies', ...over })],
      chatInfos: () => ({
        'g:trip': { username: '', phone: '', bio: '', members: 3, online: 0 },
      }),
    })
  const info = HtmlLocator.role('button', { name: 'Chat info' })
  Effect.gen(function* () {
    const sms = yield* HtmlScene.make(App, {})
    sms
      .given(group({ carriage: 'Mms' }))
      .expectMount(SwipeGestures({ back: true, reply: false }))
      .expect(info)
      .toHaveText(/Text message \(SMS\/MMS\) · 3 members/)
    const rcs = yield* HtmlScene.make(App, {})
    rcs
      .given(group({ carriage: 'Rcs', encrypted: true }))
      .expectMount(SwipeGestures({ back: true, reply: false }))
      .expect(info)
      .toHaveText(/RCS, end-to-end encrypted now · 3 members/)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the ways are decoded and named', () => {
  const [row] = decodeFace({
    id: 'g:1',
    text: '',
    date: 0,
    unread: 0,
    carriage: 'Mms',
    closed: 'CarrierOff',
  })
  expect(row).toMatchObject({ carriage: 'Mms', closed: 'CarrierOff' })
  const line = (carriage: 'Rcs' | 'Sms' | 'Mms') =>
    lineFrom({ id: '1', text: 'x', outgoing: true, date: 1, carriage })
  expect(turnOf(line('Sms'), 'Rcs')).toBe('Sent as text message (SMS/MMS)')
  expect(turnOf(line('Rcs'), 'Mms')).toBe('Sent by RCS')
  // A picture among texts is no change of way.
  expect(turnOf(line('Mms'), 'Sms')).toBe('')
  expect(turnOf(line('Sms'), undefined)).toBe('')
  expect(composerHint(undefined)).toBe('Message')
  expect(composerHint('Rcs')).toBe('RCS message')
  expect(composerHint('Mms')).toBe('Text message')
})

test('a chat is called encrypted only while it goes that way', () => {
  expect(goesEncrypted({ carriage: 'Rcs', encrypted: true })).toBe(true)
  expect(goesEncrypted({ carriage: 'Rcs' })).toBe(false)
  expect(goesEncrypted({ carriage: 'Sms', encrypted: true })).toBe(false)
})
