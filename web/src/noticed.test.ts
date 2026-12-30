import * as Effect from 'effect/Effect'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import type { ChatLine, StoredFace } from './chatFace'
import { App, type Model, initialModel } from './main'
import { Message } from './message'
import { TakeNoticeReads, seenHere, seenSubscriptions } from './noticed'
import { shownFace } from './readHere'

const CHAT = 'a:1'
const line = (id: string, date: number, mine = false): ChatLine => ({
  id,
  time: '',
  text: `m${id}`,
  mine,
  date,
})
const row = (over: Partial<StoredFace>): StoredFace => ({
  id: CHAT,
  time: '',
  preview: '',
  unread: 0,
  receipt: 'none',
  lines: [],
  ...over,
})
const having = (faces: ReadonlyArray<StoredFace>): Model =>
  UiStruct.evolve(initialModel, {
    accounts: () => [
      {
        id: 'a',
        title: 'A',
        network: 'telegram' as const,
        chats: [{ id: CHAT, title: 'B', kind: 'Dialog' as const }],
      },
    ],
    selectedAccountId: () => 'a',
    faces: () => faces,
  })

/** The model once the app said that these were read. */
const told = (model: Model, reads: Readonly<Record<string, number>>): Model =>
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(model).send(Message.FoundNoticeReads({ reads }))
    // The app forgets what the page has.
    s.resolve(TakeNoticeReads, Message.CompletedQuietly())
    return s.model
  }).pipe(Effect.scoped, Effect.runSync)

test('a chat read from its notification is read here', () => {
  const read = told(
    having([row({ unread: 2, date: 20, markedUnread: true })]),
    { [CHAT]: 20 },
  )
  expect(shownFace(read, CHAT)).toMatchObject({
    unread: 0,
    markedUnread: false,
  })
})

test('what came after the notification is unread still', () => {
  const lines = [line('1', 10), line('2', 20), line('3', 30), line('4', 40)]
  const known = told(having([row({ unread: 4, date: 40, lines })]), {
    [CHAT]: 20,
  })
  expect(shownFace(known, CHAT).unread).toBe(2)
  // Its messages are not here: at least the newest one is.
  const unknown = told(having([row({ unread: 4, date: 40 })]), { [CHAT]: 20 })
  expect(shownFace(unknown, CHAT).unread).toBe(1)
  // An answer from the notification is no news.
  const answered = told(
    having([row({ unread: 1, date: 40, receipt: 'sent' })]),
    { [CHAT]: 20 },
  )
  expect(shownFace(answered, CHAT).unread).toBe(0)
})

test('an older notification takes nothing back, and strangers are left out', () => {
  const read = told(having([row({ unread: 3, date: 30 })]), { [CHAT]: 30 })
  expect(told(read, { [CHAT]: 10, 'gone:1': 10 }).readHere).toEqual(
    read.readHere,
  )
})

test('the app is told what was read here, for its notifications', () => {
  const read = (over: Partial<StoredFace>, whole?: boolean) =>
    UiStruct.evolve(having([row({ unread: 3, date: 20, ...over })]), {
      inApp: () => true,
      starting: () => false,
      readHere: () => ({
        [CHAT]: {
          count: 3,
          date: 20,
          ...(whole === undefined ? {} : { whole }),
        },
      }),
    })
  expect(seenHere(read({}))).toStrictEqual({ [CHAT]: 20 })
  // One topic of a forum is not the forum.
  expect(seenHere(read({ forum: true }))).toStrictEqual({})
  expect(seenHere(read({ forum: true }, true))).toStrictEqual({ [CHAT]: 20 })
  expect(seenSubscriptions(read({}))).toHaveLength(1)
  // Nothing before the page knows what it has.
  expect(
    seenSubscriptions(UiStruct.evolve(read({}), { starting: () => true })),
  ).toHaveLength(0)
})
