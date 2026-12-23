import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { LoadFile } from './main'
import { LoadEmojiPacks } from './emojiPacks'
import { packTab } from './emojiPacksSchema'
// main.ts first: the page's modules import each other.
import { App, Message, type Model, initialModel } from './main'

const seeded = (network: 'discord' | 'telegram'): Model =>
  UiStruct.evolve(initialModel, {
    login: { _tag: 'Closed' },
    accounts: [
      {
        id: 'a',
        title: 'Me',
        network,
        chats: [{ id: 'a:b', title: 'B', kind: 'Dialog' }],
      },
    ],
    selectedAccountId: 'a',
    maybeOpenChatId: Option.some('a:b'),
    connection: { a: 'Ready' },
  })

const packs = [
  {
    id: '1',
    title: 'Den',
    emoji: [
      {
        emoji: { id: '44', fileId: 7, mime: 'image/webp', emoji: ':wave:' },
        name: 'wave',
        insert: ':wave:',
      },
    ],
  },
]

test('a chat’s own emoji are asked for once, and written apart', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(seeded('discord')).send(Message.ClickedEmoji())
    s.resolve(
      LoadEmojiPacks,
      Message.LoadedEmojiPacks({ chatId: 'a:b', packs }),
    )
    // Their pictures wait for their tab.
    expect(s.pending).toEqual([])
    s.send(Message.ClickedEmojiTab({ tab: packTab('1') }))
    s.resolve(LoadFile, Message.LoadedFile({ key: 'a:7', url: 'blob:7' }))
    s.send(Message.ClickedPackEmoji({ insert: ':wave:' }))
    s.send(Message.ClickedPackEmoji({ insert: ':wave:' }))
    expect(s.model.draft).toBe(':wave: :wave: ')
    s.send(Message.ClickedEmoji())
    s.send(Message.ClickedEmoji())
    expect(s.pending).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a network without them is not asked', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(seeded('telegram')).send(Message.ClickedEmoji())
    expect(s.pending).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})
