import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { EndSecretChat, LoadChatKey } from './chatKey'
// main.ts first: the page's modules import each other.
import { App, Message, type Model, initialModel } from './main'

const chatId = 'a:b'
const seeded: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [
    {
      id: 'a',
      title: 'Me',
      network: 'telegram',
      chats: [{ id: chatId, title: 'B', kind: 'Dialog' }],
    },
  ],
  reportedFeatures: [
    { network: 'telegram', features: ['chatKeys', 'secretChats'] },
  ],
  selectedAccountId: 'a',
  connection: { a: 'Ready' },
})

const key = {
  state: 'ready' as const,
  groups: ['E4', 'AB'],
  picture: [0, 1, 2, 3],
}

test('a chat ends only after a question', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(seeded)
      .send(Message.ClickedChatKey({ chatId }))
      .resolve(
        LoadChatKey,
        Message.LoadedChatKey({ chatId, key: Option.some(key) }),
      )
      .send(Message.ClickedEndSecretChat())
    expect(s.pending).toEqual([])
    s.send(Message.AnsweredEndSecretChat({ yes: true })).resolve(
      EndSecretChat,
      Message.LoadedChatKey({
        chatId,
        key: Option.some({ ...key, state: 'ended' as const }),
      }),
    )
    const panel = Option.getOrThrow(s.model.chatKey)
    expect(Option.getOrThrow(panel.key).state).toBe('ended')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the key is shown to compare; an unknown one claims nothing', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    const dialog = HtmlLocator.role('dialog', { name: 'Encryption' })
    const shown = (status: 'Loaded' | 'Failed', known: boolean) => ({
      ...seeded,
      chatKey: Option.some({
        chatId,
        title: 'B',
        status,
        key: known ? Option.some(key) : Option.none(),
        note: status === 'Failed' ? 'No answer' : '',
        ending: false,
      }),
    })
    s.given(shown('Loaded', true))
      .expect(dialog)
      .toHaveText(/E4 AB.*Compare/s)
      .given(shown('Loaded', false))
      .expect(dialog)
      .toHaveText(/not encrypted end to end/)
      .given(shown('Failed', false))
      .expect(dialog)
      .toHaveText(/^Encryption\s*No answer$/)
  }).pipe(Effect.scoped, Effect.runSync)
})
