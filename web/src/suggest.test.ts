import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

// First, as in the app: suggest.ts and main.ts import each other.
import './main'
import { emojiNamed } from './emoji'
import { App, Message, type Model, initialModel } from './main'
import {
  FindEmojiStickers,
  FindHashtags,
  FindPeopleToName,
  FindQuickReplies,
  offered,
  wantedAt,
} from './suggest'

const model: Model = UiStruct.evolve(initialModel, {
  starting: false,
  login: { _tag: 'Closed' },
  accounts: [
    {
      id: 'a',
      title: 'Me',
      network: 'telegram',
      chats: [{ id: 'a:1', title: 'Group', kind: 'Group' }],
    },
  ],
  selectedAccountId: 'a',
  maybeOpenChatId: Option.some('a:1'),
  faces: [],
})

const ann = { user: '1', name: 'Ann', username: 'ann', insert: '@ann' }
const andy = { user: '2', name: 'Andy', insert: '[Andy](tg://user?id=2)' }

const end = (text: string) => ({ start: text.length, end: text.length })

test('what the caret stands in', () => {
  const at = (text: string) => wantedAt(text, end(text))
  expect(at('hi @an')).toEqual({ kind: 'people', query: 'an', from: 3, to: 6 })
  expect(at('@')).toEqual({ kind: 'people', query: '', from: 0, to: 1 })
  expect(at('mail me: a@b')).toBeUndefined()
  expect(at('#')).toBeUndefined()
  expect(at('#ne')?.kind).toBe('hashtags')
  expect(at(':sm')?.kind).toBe('emoji')
  expect(at('at 12:30')).toBeUndefined()
  expect(at(':)')).toBeUndefined()
  expect(at('👍')?.kind).toBe('stickers')
  expect(at('👍👍')).toBeUndefined()
  expect(at('/ho')).toEqual({ kind: 'replies', query: 'ho', from: 0, to: 3 })
  expect(at('/ho ')).toBeUndefined()
  expect(at('and/or')).toBeUndefined()
  // In the middle of the text, only what is before the caret counts.
  expect(wantedAt('@an x', { start: 3, end: 3 })?.query).toBe('an')
  expect(wantedAt('@an x', { start: 0, end: 3 })).toBeUndefined()
})

test('a quick reply is put into the message, not sent', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const slash = Message.UpdatedDraft({ value: '/ho', caret: end('/ho') })
    // Telegram has none here: nothing is asked.
    s.given(model).send(slash)
    expect(offered(s.model)).toBeUndefined()

    const accounts = model.accounts.map(account => ({
      ...account,
      network: 'whatsapp' as const,
    }))
    const hours = { id: '1', shortcut: 'Hours', text: 'We open at 9' }
    const bye = { id: '2', shortcut: 'bye', text: 'See you' }
    s.given({ ...model, accounts })
      .send(slash)
      .resolve(
        FindQuickReplies,
        Message.FoundQuickReplies({ query: 'ho', replies: [bye, hours] }),
      )
    expect(offered(s.model)?.replies).toEqual([hours])
    s.send(Message.PressedInSuggestions({ key: 'take' }))
    expect(s.model.draft).toBe('We open at 9')
    expect(offered(s.model)).toBeUndefined()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('emoji by their names, the closest first', () => {
  expect(emojiNamed('heart', 3)[0]).toBe('❤️')
  expect(emojiNamed('grin', 5)).toContain('😀')
  expect(emojiNamed('nosuchword', 5)).toEqual([])
})

test('a name is taken with Enter into the middle of the text', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(model).send(
      Message.UpdatedDraft({
        value: 'hi @a there',
        caret: { start: 5, end: 5 },
      }),
    )
    expect(offered(s.model)).toBeUndefined()
    s.resolve(
      FindPeopleToName,
      Message.FoundPeopleToName({
        chatId: 'a:1',
        query: 'a',
        people: [ann, andy],
      }),
    )
    s.send(Message.PressedInSuggestions({ key: 'down' }))
    expect(offered(s.model)?.at).toBe(1)
    s.send(Message.PressedInSuggestions({ key: 'down' })).send(
      Message.PressedInSuggestions({ key: 'take' }),
    )
    expect(s.model.draft).toBe('hi @ann  there')
    expect(s.model.chooseInField).toEqual(
      Option.some({ start: 8, end: 8, nonce: 1 }),
    )
    expect(offered(s.model)).toBeUndefined()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('closed with Escape they stay away until another word begins', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(model).send(Message.UpdatedDraft({ value: ':smi' }))
    expect(offered(s.model)?.for.kind).toBe('emoji')
    s.send(Message.PressedInSuggestions({ key: 'close' })).send(
      Message.UpdatedDraft({ value: ':smil' }),
    )
    expect(offered(s.model)).toBeUndefined()
    s.send(Message.UpdatedDraft({ value: ':smil :hea' }))
    expect(offered(s.model)?.emoji.length).toBeGreaterThan(0)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('answers for what was typed before are dropped', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(model).send(Message.UpdatedDraft({ value: '#ne' }))
    s.resolve(
      FindHashtags,
      Message.FoundHashtags({ query: 'n', hashtags: ['no'] }),
    )
    expect(offered(s.model)).toBeUndefined()
    s.send(Message.UpdatedDraft({ value: '#new' })).resolve(
      FindHashtags,
      Message.FoundHashtags({ query: 'new', hashtags: ['news'] }),
    )
    s.send(Message.ClickedSuggestion({ index: 0 }))
    expect(s.model.draft).toBe('#news ')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a sticker takes the place of the emoji it is for', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(model).send(Message.UpdatedDraft({ value: '👍' }))
    s.resolve(
      FindEmojiStickers,
      Message.FoundEmojiStickers({ query: '👍', stickers: [] }),
    )
    expect(offered(s.model)).toBeUndefined()
    expect(s.model.draft).toBe('👍')
  }).pipe(Effect.scoped, Effect.runSync)
})
