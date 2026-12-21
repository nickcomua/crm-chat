// main.ts first: the page's modules import each other.
import './main'
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import type { KeptSticker } from './across'
import type { ChatLine } from './chatFace'
import { App, LoadFile, Message, type Model, initialModel } from './main'
import {
  LoadKept,
  LoadOtherPacks,
  LoadShelf,
  RemoveSticker,
  SaveSticker,
  SearchStickers,
  SendAnySticker,
  otherTab,
} from './stickerShelf'

const kept = (key: string, extra: Partial<KeptSticker> = {}): KeptSticker => ({
  key,
  mime: 'image/webp',
  emoji: '🌵',
  name: '',
  network: 'whatsapp',
  ...extra,
})

const sticker = {
  fileId: 5,
  emoji: '😀',
  mime: 'image/webp',
  width: 512,
  height: 512,
  setId: '77',
}

const received: ChatLine = {
  id: '1048576',
  text: '',
  mine: false,
  time: '12:00',
  date: 1_700_000_000,
  media: {
    kind: 'sticker',
    fileId: 9,
    width: 160,
    height: 160,
    duration: 0,
    name: 'Wave.json',
    mime: 'application/json',
    size: 0,
    caption: '',
    secret: false,
    spoiler: false,
  },
}

/** A Messenger chat open, with a Telegram account beside it. */
const inMessenger: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [
    {
      id: 'm',
      title: 'Me',
      network: 'messenger',
      chats: [{ id: 'm:1', title: 'Bob', kind: 'Dialog' }],
    },
    { id: 'a', title: 'Me', network: 'telegram', chats: [] },
  ],
  selectedAccountId: 'm',
  connection: { a: 'Ready', m: 'Ready' },
  maybeOpenChatId: Option.some('m:1'),
  faces: [
    {
      id: 'm:1',
      time: '12:00',
      preview: 'hi',
      unread: 0,
      receipt: 'none',
      lines: [received],
      history: 'Loaded',
    },
  ],
})

const sent = Message.SentMessage({
  id: 'm:1',
  line: { id: '2097152', text: '', mine: true, time: '12:01' },
})

const pack = {
  id: '77',
  title: 'Cats',
  name: 'cats',
  installed: true,
  archived: false,
  official: false,
  count: 1,
  stickers: [sticker],
}

test('a network without stickers sends the app’s and the other accounts’', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(inMessenger)
      .send(Message.ClickedComposerTab({ tab: 'Stickers' }))
      .resolve(
        LoadShelf,
        Message.LoadedShelf({ shelf: { saved: [kept('k1')], recent: [] } }),
      )
      .resolve(LoadKept, Message.LoadedFile({ key: 'kept:k1', url: 'blob:1' }))
      .resolve(
        LoadOtherPacks,
        Message.LoadedOtherPacks({ accountId: 'a', packs: [pack] }),
      )
    expect(s.model.stickers.status).toBe('Loaded')
    expect(s.model.files['kept:k1']).toBe('blob:1')
    s.send(Message.ClickedStickerTab({ tab: otherTab('a', '77') })).resolve(
      LoadFile,
      Message.LoadedFile({ key: 'a:5', url: 'blob:5' }),
    )
    s.send(
      Message.ClickedAnySticker({ choice: { accountId: 'a', sticker } }),
    ).resolve(SendAnySticker, sent)
    expect(s.model.composerTool).toBe('Closed')
    s.send(Message.ClickedAnySticker({ choice: { key: 'k1' } })).resolve(
      SendAnySticker,
      sent,
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a search asks the accounts that have stickers, and typing on starts it over', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(inMessenger)
      .send(Message.UpdatedStickerQuery({ value: 'cat' }))
      .keepPending(SearchStickers)
      .send(Message.UpdatedStickerQuery({ value: 'cats' }))
      // The search for "cat" was cut short.
      .expectExact(SearchStickers.make({ accountId: 'a', query: 'cats' }))
      .resolve(
        SearchStickers,
        Message.FoundAccountStickers({
          query: 'cats',
          accountId: 'a',
          stickers: [sticker],
        }),
      )
      .resolve(LoadFile, Message.LoadedFile({ key: 'a:5', url: 'blob:5' }))
    expect(s.model.shelf.found).toEqual([
      { accountId: 'a', stickers: [sticker] },
    ])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a received sticker is saved, and a saved one removed', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(inMessenger)
      .send(Message.ClickedSaveSticker({ chatId: 'm:1', messageId: '1048576' }))
      .resolve(SaveSticker, Message.SavedSticker())
    expect(s.model.notice).toBe('Sticker saved')
    s.given(
      UiStruct.evolve(inMessenger, {
        shelf: shelf => ({
          ...shelf,
          removing: true,
          shelf: { saved: [kept('k1')], recent: [] },
        }),
      }),
    )
      .send(Message.ClickedRemoveSticker({ key: 'k1' }))
      .resolve(RemoveSticker, Message.CompletedQuietly())
    expect(s.model.shelf.shelf.saved).toEqual([])
    expect(s.model.shelf.removing).toBe(false)
  }).pipe(Effect.scoped, Effect.runSync)
})
