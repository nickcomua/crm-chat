import * as Array from 'effect/Array'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { UiSchema } from 'effect/ui'

import type { ChatKind } from './generated/core'

export const MediaKind = Schema.Literals([
  'photo',
  'video',
  'animation',
  'sticker',
  'voice',
  'videoNote',
  'audio',
  'document',
])
export type MediaKind = typeof MediaKind.Type

/** A message's photo, video, file, etc. (crates/telegram `Media`). */
export const Media = Schema.Struct({
  kind: MediaKind,
  fileId: Schema.Number,
  thumbFileId: Schema.optional(Schema.Number),
  // A tiny inline JPEG, base64, blurred in while the file loads.
  mini: Schema.optional(Schema.String),
  width: Schema.Number,
  height: Schema.Number,
  duration: Schema.Number,
  name: Schema.String,
  mime: Schema.String,
  size: Schema.Number,
  caption: Schema.String,
  // Self-destructing media, and media under a spoiler: hidden until tapped.
  secret: Schema.Boolean,
  spoiler: Schema.Boolean,
  // A secret message's timer: seconds from opening to destruction (0: once
  // viewed), and seconds left once Telegram counts.
  destruct: Schema.optional(
    Schema.Struct({ after: Schema.Number, left: Schema.Number }),
  ),
  // This client kept its own copy; Telegram destroyed the original.
  kept: Schema.optional(Schema.Boolean),
  destroyed: Schema.optional(Schema.Boolean),
  // A voice note's loudness over time, 0–31 per sample.
  waveform: Schema.optional(Schema.Array(Schema.Number)),
})
export type Media = typeof Media.Type

export const ChatLine = Schema.Struct({
  // Telegram message id; absent in fixtures. Keys the thread's virtual list.
  id: Schema.optional(Schema.String),
  text: Schema.String,
  // Unix seconds; absent in fixtures. Draws day separators.
  date: Schema.optional(Schema.Number),
  mine: Schema.Boolean,
  time: Schema.String,
  caption: Schema.optional(Schema.String),
  media: Schema.optional(Media),
  // Sent from this client and not yet confirmed by Telegram (uploading).
  sending: Schema.optional(Schema.Boolean),
  // Telegram refused it: why, and whether sending it again can work.
  failed: Schema.optional(
    Schema.Struct({ error: Schema.String, retry: Schema.Boolean }),
  ),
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
  // The chat's unsent Telegram draft; absent or '' when there is none.
  draft: Schema.optional(Schema.String),
  // Unix seconds of the last message; newer chats sort first.
  date: Schema.optional(Schema.Number),
  // The chat photo: its small file, and a tiny inline JPEG (base64).
  photo: Schema.optional(Schema.Number),
  mini: Schema.optional(Schema.String),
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
  readonly draft?: string | undefined
  readonly date?: number | undefined
  readonly photo?: number | undefined
  readonly mini?: string | undefined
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

/** A user's last seen, as Telegram shares it. */
export const Presence = UiSchema.TaggedEnum({
  Online: {},
  Offline: { wasOnline: Schema.Number },
  Recently: {},
  LastWeek: {},
  LastMonth: {},
  Hidden: {},
})
export type Presence = typeof Presence.Type

/** Telegram's header line for a user: "online", "last seen at 14:05", … */
export const presenceLabel = (
  presence: Presence,
  now: Date = new Date(),
): string => {
  switch (presence._tag) {
    case 'Online':
      return 'online'
    case 'Offline': {
      const seen = new Date(presence.wasOnline * 1000)
      const minutes = Math.floor((now.getTime() - seen.getTime()) / 60_000)
      if (minutes < 1) {
        return 'last seen just now'
      }
      if (minutes < 60) {
        return `last seen ${minutes} minute${minutes === 1 ? '' : 's'} ago`
      }
      const day = dayLabel(presence.wasOnline, now)
      const time = clockTime(presence.wasOnline)
      if (day === 'Today') {
        return `last seen at ${time}`
      }
      if (day === 'Yesterday') {
        return `last seen yesterday at ${time}`
      }
      return `last seen ${day} at ${time}`
    }
    case 'Recently':
      return 'last seen recently'
    case 'LastWeek':
      return 'last seen within a week'
    case 'LastMonth':
      return 'last seen within a month'
    case 'Hidden':
      return 'last seen a long time ago'
  }
}

/** "1:05" for seconds. */
export const durationLabel = (seconds: number): string => {
  const whole = Math.max(0, Math.round(seconds))
  const minutes = Math.floor(whole / 60)
  return `${minutes}:${(whole % 60).toString().padStart(2, '0')}`
}

/** "1.2 MB" for bytes. */
export const sizeLabel = (bytes: number): string => {
  if (bytes < 1024) {
    return `${bytes} B`
  }
  const units = ['KB', 'MB', 'GB']
  let value = bytes / 1024
  let unit = 0
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024
    unit += 1
  }
  return `${value.toFixed(value < 10 ? 1 : 0)} ${units[unit]}`
}

/** A real-time change from Telegram, in the page's shapes. */
export const LiveEvent = UiSchema.TaggedEnum({
  NewLine: { chatId: Schema.String, line: ChatLine },
  Sent: { chatId: Schema.String, oldId: Schema.String, line: ChatLine },
  // Telegram refused a message this client sent; `line` carries why.
  SendFailed: { chatId: Schema.String, oldId: Schema.String, line: ChatLine },
  Edited: {
    chatId: Schema.String,
    messageId: Schema.String,
    text: Schema.String,
    media: Schema.optional(Media),
  },
  Deleted: { chatId: Schema.String, messageIds: Schema.Array(Schema.String) },
  // Secret media was opened, here or on another device: its timer runs.
  Opened: { chatId: Schema.String, messageId: Schema.String },
  // A download or upload moved: `done` of `total` bytes.
  Progress: {
    fileId: Schema.Number,
    done: Schema.Number,
    total: Schema.Number,
    upload: Schema.Boolean,
    complete: Schema.Boolean,
  },
  Preview: { face: StoredFace },
  Status: { chatId: Schema.String, presence: Presence },
})
export type LiveEvent = typeof LiveEvent.Type

/** Names a running self-destruct countdown in the Model. */
export const countdownKey = (chatId: string, messageId: string): string =>
  `${chatId}/${messageId}`

/** Names a downloaded file in the Model: `account:fileId`. */
export const fileKey = (accountId: string, fileId: number): string =>
  `${accountId}:${fileId}`

export const markFor = (title: string): string =>
  title.slice(0, 1).toUpperCase()

export const tintFor = (kind: ChatKind): string => {
  if (kind === 'Group') {
    return 'bg-[#3e9e6a]'
  }
  if (kind === 'Channel') {
    return 'bg-[#c47a2c]'
  }
  if (kind === 'Saved') {
    return 'bg-[#3d9de0]'
  }
  return 'bg-[#5288c1]'
}

export const kindStatus: Record<ChatKind, string> = {
  Dialog: 'personal chat',
  Group: 'group',
  Channel: 'channel',
  Saved: '',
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
