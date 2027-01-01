/**
 * Typing status as the page keeps it (crates/telegram's `typing.rs`):
 * what others are doing in each chat, from `Activity` live events, until
 * Telegram cancels it or it goes 6 s without being renewed, and what this
 * account reported last. Pure: the subscriptions that send and expire it
 * are in `typing.ts`.
 */
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'

import { t } from './words'

/** What someone is doing in a chat (crates/telegram's `Activity`). */
export const ActivityKind = Schema.Literals([
  'Typing',
  'RecordingVideo',
  'UploadingVideo',
  'RecordingVoice',
  'UploadingVoice',
  'UploadingPhoto',
  'UploadingDocument',
  'ChoosingSticker',
  'ChoosingLocation',
  'ChoosingContact',
  'PlayingGame',
  'RecordingVideoNote',
  'UploadingVideoNote',
  'Cancel',
])
export type ActivityKind = typeof ActivityKind.Type

/** Someone's activity in a chat, as the client reports it. */
export const ChatActivity = Schema.Struct({
  chatId: Schema.String,
  senderId: Schema.String,
  // A group's "Ann is typing…"; '' in a private chat.
  name: Schema.String,
  action: ActivityKind,
})
export type ChatActivity = typeof ChatActivity.Type

/** What this account reports while it does it. */
export const OwnAction = Schema.Literals([
  'Typing',
  'RecordingVoice',
  'RecordingVideoNote',
  'ChoosingSticker',
])
export type OwnAction = typeof OwnAction.Type

/** One person's activity shown in a chat; `seq` names its expiry. */
const Shown = Schema.Struct({
  senderId: Schema.String,
  name: Schema.String,
  action: ActivityKind,
  seq: Schema.Number,
})
export type Shown = typeof Shown.Type

export const ActivityState = Schema.Struct({
  // Bumped on every activity shown or renewed, so each has its own expiry.
  seq: Schema.Number,
  // Who is doing what, by chat id, in the order they started.
  chats: Schema.Record(Schema.String, Schema.Array(Shown)),
  // What this account reported last, until it lapses (`OWN_EVERY`) or is
  // cancelled: while it stands nothing is reported again.
  reported: Schema.Option(
    Schema.Struct({
      accountId: Schema.String,
      chatId: Schema.String,
      action: OwnAction,
      nonce: Schema.Number,
    }),
  ),
})
export type ActivityState = typeof ActivityState.Type

/** The page's messages for typing status (spread into `Message`). */
export const activityMessages = {
  // This account's report went out (or failed: it is not retried at once).
  ReportedChatAction: {
    accountId: Schema.String,
    chatId: Schema.String,
    action: OwnAction,
  },
  // It lapsed, or was cancelled.
  LapsedChatAction: { nonce: Schema.Number },
  // Someone's activity went unrenewed.
  ExpiredActivity: {
    chatId: Schema.String,
    senderId: Schema.String,
    seq: Schema.Number,
  },
}

export const noActivity: ActivityState = {
  seq: 0,
  chats: {},
  reported: Option.none(),
}

/** Without renewal someone's activity goes after this long (ms), as in Telegram. */
export const SHOWN_FOR_MS = 6_000

/** This account renews what it is doing this often (ms): Telegram shows each report for about 6 s. */
export const OWN_EVERY_MS = 5_000

const without = (
  chats: ActivityState['chats'],
  chatId: string,
  keep: (shown: Shown) => boolean,
): ActivityState['chats'] => {
  const left = (chats[chatId] ?? []).filter(keep)
  const { [chatId]: _gone, ...rest } = chats
  return left.length === 0 ? rest : { ...rest, [chatId]: left }
}

/** An `Activity` live event: shown, renewed, or (`Cancel`) gone. */
export const received = (
  state: ActivityState,
  activity: ChatActivity,
): ActivityState => {
  const { chatId, senderId, name, action } = activity
  if (action === 'Cancel') {
    return {
      ...state,
      chats: without(state.chats, chatId, shown => shown.senderId !== senderId),
    }
  }
  const seq = state.seq + 1
  const shown = state.chats[chatId] ?? []
  const known = shown.find(item => item.senderId === senderId)
  const next = { senderId, name: name || (known?.name ?? ''), action, seq }
  return {
    ...state,
    seq,
    chats: {
      ...state.chats,
      [chatId]:
        known === undefined
          ? [...shown, next]
          : shown.map(item => (item.senderId === senderId ? next : item)),
    },
  }
}

/** Someone's message came: what they were doing is over. Telegram says so
 *  itself; Discord and Messenger leave it to the app. Without a name it is a
 *  private chat's, where only the other person can be doing something. */
export const wrote = (
  state: ActivityState,
  chatId: string,
  senderId: string | undefined,
): ActivityState => {
  const isOver = (shown: Shown) =>
    shown.senderId === senderId || shown.name === ''
  return state.chats[chatId]?.some(isOver) === true
    ? {
        ...state,
        chats: without(state.chats, chatId, shown => !isOver(shown)),
      }
    : state
}

/** Someone's activity went unrenewed for `SHOWN_FOR_MS`. */
export const expired = (
  state: ActivityState,
  chatId: string,
  senderId: string,
  seq: number,
): ActivityState => ({
  ...state,
  chats: without(
    state.chats,
    chatId,
    shown => shown.senderId !== senderId || shown.seq !== seq,
  ),
})

/** Telegram's words for an activity, without whom or the dots. */
export const verb = (action: ActivityKind): string => {
  switch (action) {
    case 'Typing':
      return t('typing')
    case 'RecordingVideo':
      return t('recording a video')
    case 'UploadingVideo':
      return t('sending a video')
    case 'RecordingVoice':
      return t('recording a voice message')
    case 'UploadingVoice':
      return t('sending a voice message')
    case 'UploadingPhoto':
      return t('sending a photo')
    case 'UploadingDocument':
      return t('sending a file')
    case 'ChoosingSticker':
      return t('choosing a sticker')
    case 'ChoosingLocation':
      return t('choosing a location')
    case 'ChoosingContact':
      return t('choosing a contact')
    case 'PlayingGame':
      return t('playing a game')
    case 'RecordingVideoNote':
      return t('recording a video message')
    case 'UploadingVideoNote':
      return t('sending a video message')
    case 'Cancel':
      return ''
  }
}

/**
 * What a chat's header and row say while someone is doing something, as
 * Telegram's apps do: "typing…" in a private chat; in a group "Ann is
 * typing…", "Ann and Bob are typing…", "Ann and 2 others are typing…".
 * '' when nobody is.
 */
export const activityLabel = (
  state: ActivityState,
  chatId: string,
  group: boolean,
): string => {
  const shown = state.chats[chatId] ?? []
  const first = shown[0]
  if (first === undefined) {
    return ''
  }
  if (!group) {
    return `${verb(first.action)}…`
  }
  const names = shown.map(item => item.name || t('Someone'))
  if (shown.length === 1) {
    return t('{name} is {doing}…', {
      name: names[0] ?? '',
      doing: verb(first.action),
    })
  }
  if (shown.length === 2) {
    return t('{name} and {other} are typing…', {
      name: names[0] ?? '',
      other: names[1] ?? '',
    })
  }
  return t('{name} and {count} others are typing…', {
    name: names[0] ?? '',
    count: shown.length - 1,
  })
}

/** This account's report went out: nothing more until it lapses. */
export const reported = (
  state: ActivityState,
  accountId: string,
  chatId: string,
  action: OwnAction,
): ActivityState => {
  // Never one used before, so a late lapse cannot end a newer report.
  const nonce = state.seq + 1
  return {
    ...state,
    seq: nonce,
    reported: Option.some({ accountId, chatId, action, nonce }),
  }
}

/** This account's report lapsed, or was cancelled. */
export const lapsed = (state: ActivityState, nonce: number): ActivityState =>
  Option.exists(state.reported, last => last.nonce === nonce)
    ? { ...state, reported: Option.none() }
    : state

/** Where this account is and what it is doing there, from the page's state. */
export interface OwnState {
  readonly accountId: string
  readonly chatId: string | undefined
  // Ghost mode for that chat: nothing is reported.
  readonly ghost: boolean
  readonly recording: 'Voice' | 'Video' | undefined
  readonly stickers: boolean
  // Text typed and not yet saved as the draft (a pause saves it).
  readonly typing: boolean
  // The composer holds text, saved or not, and is not editing a message.
  readonly drafting: boolean
}

/** What to report now: recording, choosing a sticker, or typing. */
export const wanted = (own: OwnState): OwnAction | undefined =>
  own.recording === 'Voice'
    ? 'RecordingVoice'
    : own.recording === 'Video'
      ? 'RecordingVideoNote'
      : own.stickers
        ? 'ChoosingSticker'
        : own.typing
          ? 'Typing'
          : undefined

/**
 * What this account is still at in the open chat: as `wanted`, but typing
 * lasts while the composer holds text, through a pause. Once nothing is,
 * a report still standing is cancelled.
 */
export const engaged = (own: OwnState): OwnAction | undefined =>
  wanted(own) ?? (own.drafting ? 'Typing' : undefined)
