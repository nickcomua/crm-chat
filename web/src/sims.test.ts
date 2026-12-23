import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { faceFor } from './chatFace'
import { SwipeGestures } from './gestures'
// main.ts first: the page's modules import each other.
import { App, Message, type Model, initialModel } from './main'
import { LoadSimCards, SetSimCard } from './sims'
import { decodeFace } from './telegram'

const blue = { id: '1', name: 'Blue', number: '+1 555 0100', rcs: true }
const red = { id: '2', name: 'Red', number: '+1 555 0200', rcs: false }

const seeded: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [
    {
      id: 'g',
      title: 'Phone',
      network: 'googlemessages',
      chats: [{ id: 'g:1', title: 'Rita', kind: 'Dialog' }],
    },
  ],
  faces: decodeFace({
    id: 'g:1',
    text: 'Hi',
    date: 1,
    unread: 0,
    carriage: 'Rcs',
    sim: blue,
  }).map(face => ({ ...face, history: 'Loaded' })),
  selectedAccountId: 'g',
  maybeOpenChatId: Option.some('g:1'),
  connection: { g: 'Ready' },
})

test('another card is taken for the chat, which goes as that card can', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(seeded).send(Message.ClickedSimCards({ chatId: 'g:1' }))
    s.resolve(
      LoadSimCards,
      Message.LoadedSimCards({ chatId: 'g:1', cards: [blue, red] }),
    )
    s.send(Message.ChoseSimCard({ chatId: 'g:1', sim: '2' }))
    // Not before the client took it.
    expect(faceFor(s.model.faces, 'g:1').sim).toEqual(blue)
    s.resolve(
      SetSimCard,
      Message.FailedSimCards({ chatId: 'g:1', error: 'Not now' }),
    )
    expect(Option.getOrThrow(s.model.simPick)).toMatchObject({
      busy: false,
      note: 'Not now',
    })
    s.send(Message.ChoseSimCard({ chatId: 'g:1', sim: '2' }))
    s.resolve(
      SetSimCard,
      Message.ChangedSimCard({
        chatId: 'g:1',
        sim: red,
        carriage: 'Sms',
        closed: 'CarrierOff',
      }),
    )
    expect(faceFor(s.model.faces, 'g:1')).toMatchObject({
      sim: red,
      carriage: 'Sms',
      closed: 'CarrierOff',
    })
    expect(Option.isNone(s.model.simPick)).toBe(true)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a chat closed for its card still offers the others', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    const line = HtmlLocator.role('button', {
      name: 'SIM card: Red, +1 555 0200',
    })
    s.given(
      UiStruct.evolve(seeded, {
        faces: faces =>
          faces.map(face => ({
            ...face,
            sim: red,
            carriage: 'Sms' as const,
            closed: 'CarrierOff' as const,
          })),
      }),
    )
      .expectMount(SwipeGestures({ back: true, reply: false }))
      .expect(line)
      .toExist()
      .expect(HtmlLocator.role('textbox', { name: 'Message' }))
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})
