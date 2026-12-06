import * as Array from 'effect/Array'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'

import type { ChatKind } from './generated/core'

export const ChatLine = Schema.Struct({
  // Telegram message id; absent in fixtures. Keys the thread's virtual list.
  id: Schema.optional(Schema.String),
  text: Schema.String,
  // Unix seconds; absent in fixtures. Draws day separators.
  date: Schema.optional(Schema.Number),
  mine: Schema.Boolean,
  time: Schema.String,
  caption: Schema.optional(Schema.String),
})
export type ChatLine = typeof ChatLine.Type

export const StoredFace = Schema.Struct({
  id: Schema.String,
  time: Schema.String,
  preview: Schema.String,
  unread: Schema.Number,
  receipt: Schema.Literals(['none', 'sent', 'read']),
  lines: Schema.Array(ChatLine),
  // Paging cursor: the oldest loaded message id. Older pages load before it.
  oldestId: Schema.optional(Schema.String),
  // 'Complete' once a page before `oldestId` came back empty.
  older: Schema.optional(Schema.Literals(['Idle', 'Loading', 'Complete'])),
})
export type StoredFace = typeof StoredFace.Type

export type ChatFace = {
  readonly time: string
  readonly preview: string
  readonly unread: number
  readonly receipt: 'none' | 'sent' | 'read'
  readonly lines: ReadonlyArray<ChatLine>
  readonly oldestId?: string | undefined
  readonly older?: 'Idle' | 'Loading' | 'Complete' | undefined
}

/** Whether older messages may exist before the loaded ones. */
export const hasOlder = (face: ChatFace): boolean =>
  face.oldestId !== undefined && face.older !== 'Complete'

export const emptyFace: ChatFace = {
  time: '',
  preview: '',
  unread: 0,
  receipt: 'none',
  lines: [],
}

export const faceFor = (
  faces: ReadonlyArray<StoredFace>,
  id: string,
): ChatFace =>
  Option.match(
    Array.findFirst(faces, face => face.id === id),
    {
      onNone: () => emptyFace,
      onSome: face => face,
    },
  )

export const markFor = (title: string): string =>
  title.slice(0, 1).toUpperCase()

export const tintFor = (kind: ChatKind): string => {
  if (kind === 'Group') {
    return 'bg-[#3e9e6a]'
  }
  if (kind === 'Channel') {
    return 'bg-[#c47a2c]'
  }
  return 'bg-[#5288c1]'
}

export const kindStatus: Record<ChatKind, string> = {
  Dialog: 'personal chat',
  Group: 'group',
  Channel: 'channel',
}

/** HH:MM in local time for a Unix timestamp, '' when there is none. */
export const clockTime = (unix: number): string => {
  if (!Number.isFinite(unix) || unix <= 0) {
    return ''
  }
  const date = new Date(unix * 1000)
  const hours = date.getHours().toString().padStart(2, '0')
  const minutes = date.getMinutes().toString().padStart(2, '0')
  return `${hours}:${minutes}`
}

const startOfDay = (date: Date): number =>
  new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime()

/** The local day of a Unix timestamp, as a number to compare days by. */
export const dayOf = (unix: number): number => startOfDay(new Date(unix * 1000))

/** Telegram's day separator: Today, Yesterday, a weekday, or a date. */
export const dayLabel = (unix: number, now: Date = new Date()): string => {
  const date = new Date(unix * 1000)
  const days = Math.round((startOfDay(now) - startOfDay(date)) / 86_400_000)
  if (days === 0) {
    return 'Today'
  }
  if (days === 1) {
    return 'Yesterday'
  }
  if (days > 1 && days < 7) {
    return date.toLocaleDateString('en-US', { weekday: 'long' })
  }
  return date.toLocaleDateString('en-US', {
    month: 'long',
    day: 'numeric',
    ...(date.getFullYear() === now.getFullYear() ? {} : { year: 'numeric' }),
  })
}
