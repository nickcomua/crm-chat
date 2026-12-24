import * as Effect from 'effect/Effect'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { describe, expect, test } from 'vitest'

import { LoadBots } from './botCalls'
import { type ChatLine, LiveEvent, type StoredFace } from './chatFace'
import {
  App,
  LoadHistory,
  LoadPresence,
  MarkRead,
  Message,
  NoteReadSkipped,
  initialModel,
} from './main'
import type { Account } from './telegram'

// The phone's state on 2026-12-18: an Instagram account beside Telegram,
// the A↔B chat "mm" unread in the list, its newest message "Fghu" from the
// other side. The page kept its lines (loaded from history in an earlier
// run of the app).
const telegram: Account = {
  id: 'tg',
  title: 'Ann',
  network: 'telegram',
  chats: [{ id: 'tg:1', title: 'Ada', kind: 'Dialog' }],
}
const instagram: Account = {
  id: 'ig',
  title: 'a',
  network: 'instagram',
  chats: [{ id: 'ig:340282366841710301', title: 'mm', kind: 'Dialog' }],
}
const CHAT = 'ig:340282366841710301'

const kept: ReadonlyArray<ChatLine> = [
  { id: 'mid.1', text: 'Vvhh', mine: false, time: '23:37' },
  { id: 'mid.2', text: 'Ccv', mine: true, time: '23:37' },
  {
    id: 'mid.3',
    text: 'after the network changed',
    mine: false,
    time: '00:50',
  },
  { id: 'mid.4', text: 'Fghu', mine: false, time: '01:06' },
]

const row = (lines: ReadonlyArray<ChatLine>): StoredFace => ({
  id: CHAT,
  time: '01:06',
  preview: 'Fghu',
  unread: 1,
  receipt: 'none',
  order: '1797548760000',
  lines,
})

const phone = (lines: ReadonlyArray<ChatLine>) =>
  UiStruct.evolve(initialModel, {
    login: () => ({ _tag: 'Closed' as const }),
    accounts: () => [telegram, instagram],
    // The list shows every account's chats; Telegram was selected last.
    selectedAccountId: () => 'tg',
    faces: () => [row(lines)],
  })

const pendingArgs = (
  s: {
    readonly pending: ReadonlyArray<{
      readonly command: { readonly name: string; readonly args: unknown }
    }>
  },
  name: string,
) =>
  s.pending
    .filter(item => item.command.name === name)
    .map(item => Object(item.command.args))

const quiet = Message.CompletedQuietly()
const incoming = ['mid.1', 'mid.3', 'mid.4']

describe('opening an unread Instagram chat marks it read', () => {
  test('its kept lines, the first time and the second', () => {
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.given(phone(kept)).send(Message.ClickedChat({ id: CHAT }))
      expect(pendingArgs(s, 'MarkRead')).toEqual([
        { accountId: 'ig', chatId: CHAT, messageIds: incoming },
      ])
      s.resolve(LoadPresence, quiet).resolve(MarkRead, quiet)
      // Back to the list, and in again: read again.
      s.send(Message.ClickedBack()).send(Message.ClickedChat({ id: CHAT }))
      expect(pendingArgs(s, 'MarkRead')).toEqual([
        { accountId: 'ig', chatId: CHAT, messageIds: incoming },
      ])
      s.resolve(LoadPresence, quiet).resolve(MarkRead, quiet)
      expect(pendingArgs(s, 'NoteReadSkipped')).toEqual([])
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test('lines it loads from history, then one that comes live', () => {
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.given(phone([])).send(Message.ClickedChat({ id: CHAT }))
      expect(pendingArgs(s, 'MarkRead')).toEqual([])
      s.resolve(LoadPresence, quiet).resolve(
        LoadHistory,
        Message.LoadedHistory({ id: CHAT, lines: kept, oldestId: 'mid.1' }),
      )
      expect(pendingArgs(s, 'MarkRead')).toEqual([
        { accountId: 'ig', chatId: CHAT, messageIds: incoming },
      ])
      s.resolve(MarkRead, quiet).send(
        Message.ReceivedLive({
          accountId: 'ig',
          events: [
            LiveEvent.NewLine({
              chatId: CHAT,
              line: {
                id: 'mid.5',
                text: 'read check',
                mine: false,
                time: '15:30',
              },
            }),
          ],
        }),
      )
      expect(pendingArgs(s, 'MarkRead')).toEqual([
        { accountId: 'ig', chatId: CHAT, messageIds: ['mid.5'] },
      ])
      s.resolve(MarkRead, quiet)
    }).pipe(Effect.scoped, Effect.runSync)
  })
})

describe('an Instagram chat left unread says why', () => {
  test('ghost mode everywhere: no read, and the reason for the log', () => {
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.given(
        UiStruct.evolve(phone(kept), {
          settings: settings => ({ ...settings, ghost: true }),
        }),
      ).send(Message.ClickedChat({ id: CHAT }))
      expect(pendingArgs(s, 'MarkRead')).toEqual([])
      expect(pendingArgs(s, 'NoteReadSkipped')).toEqual([
        { network: 'instagram', reason: 'ghost mode is on everywhere' },
      ])
      s.resolve(LoadPresence, quiet).resolve(NoteReadSkipped, quiet)
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test('ghost mode in that chat', () => {
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.given(
        UiStruct.evolve(phone(kept), {
          settings: settings => ({ ...settings, ghostChats: [CHAT] }),
        }),
      ).send(Message.ClickedChat({ id: CHAT }))
      expect(pendingArgs(s, 'NoteReadSkipped')).toEqual([
        { network: 'instagram', reason: 'ghost mode is on in this chat' },
      ])
      s.resolve(LoadPresence, quiet).resolve(NoteReadSkipped, quiet)
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test('a Telegram chat in ghost mode adds nothing to the log', () => {
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.given(
        UiStruct.evolve(phone(kept), {
          settings: settings => ({ ...settings, ghost: true }),
          faces: faces => [...faces, { ...row(kept), id: 'tg:1', order: '2' }],
        }),
      ).send(Message.ClickedChat({ id: 'tg:1' }))
      expect(pendingArgs(s, 'MarkRead')).toEqual([])
      expect(pendingArgs(s, 'NoteReadSkipped')).toEqual([])
      s.resolve(LoadPresence, quiet).resolve(
        LoadBots,
        Message.CompletedQuietly(),
      )
    }).pipe(Effect.scoped, Effect.runSync)
  })
})

test('a mark read that fails is tried once more after Instagram reconnects', () => {
  const ready = Message.ReceivedLive({
    accountId: 'ig',
    events: [LiveEvent.Connection({ state: 'Ready' })],
  })
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(phone(kept))
      .send(Message.ClickedChat({ id: CHAT }))
      .resolve(LoadPresence, quiet)
      .resolve(
        MarkRead,
        Message.FailedMarkRead({
          accountId: 'ig',
          chatId: CHAT,
          messageIds: incoming,
          retried: false,
        }),
      )
    expect(s.model.unsentReads).toHaveLength(1)
    // Back to the list: it is still read once Instagram is back.
    s.send(Message.ClickedBack()).send(ready)
    expect(pendingArgs(s, 'MarkRead')).toEqual([
      { accountId: 'ig', chatId: CHAT, messageIds: incoming, retry: true },
    ])
    s.resolve(
      MarkRead,
      Message.FailedMarkRead({
        accountId: 'ig',
        chatId: CHAT,
        messageIds: incoming,
        retried: true,
      }),
    )
    // Once only: the next connection does not try again.
    expect(s.model.unsentReads).toEqual([])
    s.send(ready)
    expect(pendingArgs(s, 'MarkRead')).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a mark read that failed is not tried again once ghost mode is on', () => {
  const turnedOn = [
    [{ ghost: true }, 0],
    [{ ghostChats: [CHAT] }, 0],
    [{ ghostPeople: { [CHAT]: 'Always' } }, 0],
    [{ ghostChats: ['ig:another'] }, 1],
  ] as const
  for (const [settings, told] of turnedOn) {
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.given(
        UiStruct.evolve(phone(kept), {
          settings: before => ({ ...before, ...settings }),
          unsentReads: () => [
            { accountId: 'ig', chatId: CHAT, messageIds: incoming },
          ],
        }),
      ).send(
        Message.ReceivedLive({
          accountId: 'ig',
          events: [LiveEvent.Connection({ state: 'Ready' })],
        }),
      )
      expect(pendingArgs(s, 'MarkRead')).toHaveLength(told)
      // Nor later, when it is off again.
      expect(s.model.unsentReads).toEqual([])
      if (told > 0) {
        s.resolve(MarkRead, quiet)
      }
    }).pipe(Effect.scoped, Effect.runSync)
  }
})
