/**
 * What stays on the screen when chats move in the chat list: the keys it
 * gives the virtual list (`chatRowKeys`), put through the virtual list's own
 * arithmetic.
 */
import { expect, test } from 'vitest'

import type { StoredFace } from './chatFace'
import type { Chat } from './generated/core'
// main.ts first: the page's modules import each other.
import { initialModel } from './main'
import { byOrder, chatRowKeys } from './overlays'
import * as Screen from './rowsOnScreen'

type Faces = ReadonlyArray<StoredFace>

const chats: ReadonlyArray<Chat> = Array.from({ length: 40 }, (_, n) => ({
  id: `a:${n}`,
  title: `Chat ${n}`,
  kind: 'Dialog',
}))

/** a:0 is the newest, a:39 the oldest. */
const faces: Faces = chats.map(({ id }, n) => ({
  id,
  time: '12:00',
  preview: 'hello',
  unread: 0,
  receipt: 'none',
  order: String(1000 - n),
  date: 1000 - n,
  lines: [],
}))

const change = (all: Faces, id: string, to: Partial<StoredFace>): Faces =>
  all.map(face => (face.id === id ? { ...face, ...to } : face))

/** `id` gets a message, newer than any there is. */
const newMessage = (all: Faces, id: string): Faces => {
  const date = Math.max(...all.map(face => face.date ?? 0)) + 1
  return change(all, id, { date, order: String(date) })
}

const everyone = (_: Chat): boolean => true

const listOf = (all: Faces, inFolder: (chat: Chat) => boolean) => {
  const items = chats
    .filter(inFolder)
    .sort(byOrder({ accounts: initialModel.accounts, faces: all }))
  return { ids: items.map(chat => chat.id), keys: chatRowKeys(all, items) }
}

/** The chats on the screen after `next`, with the list scrolled by `rows` before it. */
const shownAfter = (
  before: Faces,
  next: Faces,
  rows: number,
  inFolder = everyone,
): ReadonlyArray<string> =>
  Screen.shownAfter(listOf(before, inFolder), listOf(next, inFolder), rows)

const ids = (...numbers: ReadonlyArray<number>) => numbers.map(n => `a:${n}`)

test('at its top, the list stays there and shows the chat that moves up', () => {
  const next = newMessage(faces, 'a:30')
  expect(shownAfter(faces, next, 0)).toEqual(ids(30, 0, 1, 2, 3))
  // And the next one.
  expect(shownAfter(next, newMessage(next, 'a:2'), 0)).toEqual(
    ids(2, 30, 0, 1, 3),
  )
})

test('scrolled down, the rows on the screen stay when a chat goes above them', () => {
  const next = newMessage(faces, 'a:30')
  expect(shownAfter(faces, next, 10)).toEqual(ids(10, 11, 12, 13, 14))
  expect(shownAfter(next, newMessage(next, 'a:31'), 10)).toEqual(
    // Row 10 is a:9 now that a:30 is first.
    ids(9, 10, 11, 12, 13),
  )
})

test('the chat at the top of the screen moves up without the list', () => {
  // a:9 comes down into its place; the rest stay.
  expect(shownAfter(faces, newMessage(faces, 'a:10'), 10)).toEqual(
    ids(9, 11, 12, 13, 14),
  )
  // Pinned, too; and unpinned, it goes down without the list.
  const pinned = change(faces, 'a:10', { pinned: true })
  expect(shownAfter(faces, pinned, 10)).toEqual(ids(9, 11, 12, 13, 14))
  const two = change(pinned, 'a:20', { pinned: true })
  expect(listOf(two, everyone).ids.slice(0, 3)).toEqual(ids(10, 20, 0))
  expect(shownAfter(two, change(two, 'a:20', { pinned: false }), 1)).toEqual(
    ids(0, 1, 2, 3, 4),
  )
})

test('a chat that moves up comes below the pinned ones, and shows', () => {
  const pinned = ['a:5', 'a:6'].reduce(
    (all, id) => change(all, id, { pinned: true }),
    faces,
  )
  const next = newMessage(pinned, 'a:30')
  expect(shownAfter(pinned, next, 0)).toEqual(ids(5, 6, 30, 0, 1))
  // One pinned while the list is at its top shows there.
  expect(shownAfter(faces, change(faces, 'a:30', { pinned: true }), 0)).toEqual(
    ids(30, 0, 1, 2, 3),
  )
  // Below the pinned ones, the rows on the screen stay.
  expect(shownAfter(pinned, next, 10)).toEqual(ids(10, 11, 12, 13, 14))
})

test('a folder does as the whole list', () => {
  const even = ({ id }: Chat) => Number(id.slice(2)) % 2 === 0
  const next = newMessage(faces, 'a:30')
  expect(shownAfter(faces, next, 0, even)).toEqual(ids(30, 0, 2, 4, 6))
  expect(shownAfter(faces, next, 5, even)).toEqual(ids(10, 12, 14, 16, 18))
  // News of a chat in another folder moves nothing.
  expect(shownAfter(faces, newMessage(faces, 'a:31'), 5, even)).toEqual(
    ids(10, 12, 14, 16, 18),
  )
})
