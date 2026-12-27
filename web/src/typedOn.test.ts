import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { EditMessage } from './commands'
import { fieldText, sharedText } from './emojiField'
import { App, Message, type Model, SendMessage, initialModel } from './main'
import { written } from './suggest'

// The composer's field and a busy page: what is typed and sent goes on in the
// field, and the page hears of it later, in order.

const chat = 'me:1'
const line = { id: 'm1', text: 'before', mine: true, time: '', date: 1 }

const open: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [
    {
      id: 'me',
      title: 'Me',
      network: 'slack',
      chats: [{ id: chat, title: 'Ann', kind: 'Dialog' }],
    },
  ],
  selectedAccountId: 'me',
  maybeOpenChatId: Option.some(chat),
  faces: [
    {
      id: chat,
      time: '',
      date: 0,
      preview: '',
      unread: 0,
      receipt: 'none',
      lines: [line],
    },
  ],
})

const busy = (model: Model = open) =>
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(model)
    const node = document.createElement('div')
    const args = () => ({
      text: s.model.draft,
      taken: s.model.draftTaken,
      heard: s.model.draftHeard,
      took: s.model.draftTook,
    })
    const field = sharedText(node, args())
    const waiting: Array<Message> = []
    return {
      s,
      shown: () => fieldText(node),
      /** Types at the end of the field. */
      type: (more: string) => {
        node.textContent = `${fieldText(node)}${more}`
        waiting.push(written(field.input(fieldText(node))))
      },
      /** Deletes the last character. */
      erase: () => {
        node.textContent = fieldText(node).slice(0, -1)
        waiting.push(written(field.input(fieldText(node))))
      },
      enter: () => {
        waiting.push(written(field.send(fieldText(node))))
      },
      press: (message: Message) => {
        waiting.push(message)
      },
      /** The page hears the next `count` of them, or all. */
      hear: (count = waiting.length) => {
        for (const message of waiting.splice(0, count)) {
          s.send(message)
          s.pending.forEach(({ command }) => {
            s.keepPending(command)
          })
        }
      },
      draw: () => {
        field.show(args())
      },
      /** Every command is answered, so the test may end. */
      done: () => {
        s.pending.forEach(({ command }) => {
          if (command.name === SendMessage.name) {
            s.resolve(SendMessage, Message.SentMessage({ id: chat, line }))
          } else {
            s.resolve(
              EditMessage,
              Message.EditedMessage({ chatId: chat, line }),
            )
          }
        })
      },
      sent: () =>
        s.pending
          .filter(({ command }) => command.name === SendMessage.name)
          .map(({ command }) => Reflect.get(Object(command.args), 'text')),
    }
  })

test('text typed right after Enter does not bring the sent text back', () => {
  Effect.gen(function* () {
    // However much the page heard before it drew the field again.
    for (const heard of [1, 2, 3, 4]) {
      const page = yield* busy()
      page.type('hello')
      page.enter()
      page.type('x')
      page.type('y')
      page.hear(heard)
      page.draw()
      expect(page.shown()).toBe(heard === 1 ? 'helloxy' : 'xy')
      page.type('z')
      page.hear()
      page.draw()
      expect(page.shown()).toBe('xyz')
      expect(page.s.model.draft).toBe('xyz')
      expect(page.sent()).toEqual(['hello'])
      page.done()
    }
  }).pipe(Effect.scoped, Effect.runSync)
})

test('nor does text typed right after a press on Send', () => {
  Effect.gen(function* () {
    const page = yield* busy()
    page.type('hello')
    page.press(Message.ClickedSend())
    page.type('x')
    page.hear()
    page.draw()
    expect(page.shown()).toBe('x')
    expect(page.s.model.draft).toBe('x')
    page.done()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('two messages written in a row go as two, without the first in the second', () => {
  Effect.gen(function* () {
    // The page draws between any two of them, or not at all.
    for (const drawn of [1, 2, 3, 4, 5, 6]) {
      const page = yield* busy()
      page.type('one')
      page.enter()
      page.type('two')
      page.enter()
      page.type('x')
      page.hear(drawn)
      page.draw()
      page.type('y')
      page.hear()
      page.draw()
      expect(page.sent()).toEqual(['one', 'two'])
      expect(page.shown()).toBe('xy')
      expect(page.s.model.draft).toBe('xy')
      page.done()
    }
  }).pipe(Effect.scoped, Effect.runSync)
})

test('Enter pressed twice sends once', () => {
  Effect.gen(function* () {
    const page = yield* busy()
    page.type('hello')
    page.enter()
    page.enter()
    page.hear()
    page.draw()
    expect(page.sent()).toEqual(['hello'])
    expect(page.shown()).toBe('')
    page.done()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('what is erased right after Enter was sent already', () => {
  Effect.gen(function* () {
    const page = yield* busy()
    page.type('hello')
    page.enter()
    page.erase()
    page.hear()
    page.draw()
    expect(page.shown()).toBe('')
    expect(page.s.model.draft).toBe('')
    page.done()
  }).pipe(Effect.scoped, Effect.runSync)
})

test("after an edit, what is typed at once joins the chat's own draft, unsent", () => {
  Effect.gen(function* () {
    const page = yield* busy(
      UiStruct.evolve(open, {
        draft: 'fixed',
        editing: Option.some({ chatId: chat, messageId: 'm1' }),
        faces: faces => faces.map(face => ({ ...face, draft: 'later ' })),
      }),
    )
    page.enter()
    page.enter()
    page.type('x')
    page.hear()
    page.draw()
    expect(page.sent()).toEqual([])
    expect(page.shown()).toBe('later x')
    expect(page.s.model.draft).toBe('later x')
    page.done()
  }).pipe(Effect.scoped, Effect.runSync)
})
