import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { expect, test } from 'vitest'

import { EmojiField } from './emojiField'
import { SwipeGestures } from './gestures'
// main.ts first: the page's modules import each other.
import { App, type Model, initialModel } from './main'
import { RecordButton } from './recordButton'
import { lineFrom, messageOrFail, showable } from './telegram'
import { WatchThread } from './threadWatch'

const told = (over: Record<string, unknown>) =>
  lineFrom(
    messageOrFail({ id: '1', text: '', outgoing: false, date: 1, ...over }),
  )

const left = told({ text: 'Ann left', service: { _tag: 'Left' } })
const pinned = told({
  id: '2',
  text: 'Bob pinned a message',
  service: { _tag: 'Pinned', messageId: '1' },
})
const unshown = told({
  id: '3',
  text: 'Interactive message',
  unshown: 'Interactive message',
})

const opened: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [
    {
      id: 'a',
      title: 'Ann',
      network: 'telegram',
      chats: [{ id: 'a:2', title: 'Makers', kind: 'Group' }],
    },
  ],
  faces: [
    {
      id: 'a:2',
      time: '',
      preview: '',
      unread: 0,
      receipt: 'none',
      lines: [left, pinned, unshown],
      history: 'Loaded',
    },
  ],
  selectedAccountId: 'a',
  connection: { a: 'Ready' },
  maybeOpenChatId: Option.some('a:2'),
})

test('what happened in a chat is a line, and an unknown kind of event is one too', () => {
  expect(showable(left)).toBe(true)
  expect(pinned.service?.messageId).toBe('1')
  // A network may tell of what this page does not know yet.
  expect(told({ text: 'x', service: { _tag: 'New', more: 1 } }).text).toBe('x')
})

test('service lines and unshown kinds are named in the thread', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(opened)
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(HtmlLocator.role('region', { name: 'Open chat' }))
      .toHaveText(/Ann left/)
      .expect(HtmlLocator.role('button', { name: 'Bob pinned a message' }))
      .toExist()
      .expect(HtmlLocator.role('region', { name: 'Open chat' }))
      .toHaveText(/Interactive message \(not shown in this app yet\)/)
  }).pipe(Effect.scoped, Effect.runSync)
})
