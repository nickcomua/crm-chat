import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { UiSchema } from 'effect/ui'
import QRCode from 'qrcode'

import {
  type ChatLine,
  LiveEvent,
  Media,
  type MediaKind,
  Presence,
  StoredFace,
  clockTime,
} from './chatFace'
import type { Chat } from './generated/core'
import { wasmInvoke } from './telegramWasm'

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null

type Invoke = (
  command: string,
  args?: Record<string, unknown>,
) => Promise<unknown>

const tauriInvoke = (): Invoke | undefined => {
  const internals: unknown = Reflect.get(globalThis, '__TAURI_INTERNALS__')
  if (!isRecord(internals)) {
    return undefined
  }
  const invoke: unknown = Reflect.get(internals, 'invoke')
  if (typeof invoke !== 'function') {
    return undefined
  }
  return (command, args) => Promise.resolve(invoke(command, args))
}

// Both shells run the same Rust client (crates/telegram) behind the same
// commands: the desktop through Tauri, the browser in a wasm module.
const invoke: Invoke = (command, args) =>
  (tauriInvoke() ?? wasmInvoke)(command, args)

const failed = (): Error =>
  new Error('Telegram could not complete the request.')

const stringField = (value: Record<string, unknown>, key: string): string => {
  const field = value[key]
  if (typeof field !== 'string') {
    throw failed()
  }
  return field
}

const decodeAccount = (value: unknown): Account => {
  if (
    !isRecord(value) ||
    typeof value['id'] !== 'string' ||
    typeof value['title'] !== 'string' ||
    !Array.isArray(value['chats'])
  ) {
    throw failed()
  }
  const chats = value['chats'].flatMap((chat): Array<Chat> => {
    if (
      !isRecord(chat) ||
      typeof chat['id'] !== 'string' ||
      typeof chat['title'] !== 'string'
    ) {
      return []
    }
    const kind = chat['kind']
    if (
      kind !== 'Dialog' &&
      kind !== 'Group' &&
      kind !== 'Channel' &&
      kind !== 'Saved'
    ) {
      return []
    }
    return [{ id: chat['id'], title: chat['title'], kind }]
  })
  return { id: value['id'], title: value['title'], chats }
}

const decodeAuth = async (value: unknown): Promise<AuthResult> => {
  if (!isRecord(value) || typeof value['_tag'] !== 'string') {
    throw failed()
  }
  if (value['_tag'] === 'Code') {
    return { _tag: 'Code', id: stringField(value, 'id') }
  }
  if (value['_tag'] === 'Password') {
    return { _tag: 'Password', id: stringField(value, 'id') }
  }
  if (value['_tag'] === 'Qr') {
    return {
      _tag: 'Qr',
      id: stringField(value, 'id'),
      image: await QRCode.toDataURL(stringField(value, 'link')),
    }
  }
  if (value['_tag'] === 'Authorized') {
    const account = decodeAccount(value['account'])
    return {
      _tag: 'Authorized',
      account,
      faces: await accountFaces(account.id),
    }
  }
  throw failed()
}

export const desktopFailure = (error: unknown): string => {
  const message =
    typeof error === 'string'
      ? error
      : error instanceof Error
        ? error.message
        : isRecord(error) && typeof error['message'] === 'string'
          ? error['message']
          : ''
  if (message.includes('PHONE_CODE_INVALID')) {
    return 'The code is incorrect. Try again.'
  }
  if (message.includes('PHONE_CODE_EXPIRED')) {
    return 'The code expired. Cancel and start again.'
  }
  if (message.includes('PASSWORD_HASH_INVALID')) {
    return 'The password is incorrect. Try again.'
  }
  if (message.includes('FLOOD_WAIT')) {
    return 'Telegram requires a wait before trying again.'
  }
  if (message.includes('API_ID_INVALID')) {
    return 'Check your Telegram API ID and hash.'
  }
  if (message.includes('PHONE_NUMBER_INVALID')) {
    return 'Enter your phone number with its country code.'
  }
  if (message !== '') {
    return message
  }
  return 'Telegram could not complete the request. Retry or cancel and start again.'
}

/**
 * A page of a chat's history, oldest first: the newest messages, or with
 * `before` (a message id) the page older than it. Empty at the chat's start.
 */
/** A message as crates/telegram sends it. */
const TdMessage = Schema.Struct({
  id: Schema.String,
  text: Schema.String,
  outgoing: Schema.Boolean,
  date: Schema.Number,
  media: Schema.optional(Media),
  sending: Schema.optional(
    UiSchema.TaggedEnum({
      Pending: {},
      Failed: { error: Schema.String, retry: Schema.Boolean },
    }),
  ),
})
export type TdMessage = typeof TdMessage.Type

const decodeMessage = Schema.decodeUnknownOption(TdMessage)

const messageOrFail = (value: unknown): TdMessage =>
  Option.getOrThrowWith(decodeMessage(value), failed)

/**
 * A message as a thread line. Media shows its caption under it; the text of
 * a media message without one is only a label ("Photo") for previews.
 */
export const lineFrom = (message: TdMessage): ChatLine => ({
  id: message.id,
  date: message.date,
  text: message.media === undefined ? message.text : message.media.caption,
  mine: message.outgoing,
  time: clockTime(message.date),
  ...(message.media === undefined ? {} : { media: message.media }),
  // Still on its way (also after a reload mid-upload), or refused.
  ...(message.sending?._tag === 'Pending' ? { sending: true } : {}),
  ...(message.sending?._tag === 'Failed'
    ? { failed: { error: message.sending.error, retry: message.sending.retry } }
    : {}),
})

/** Whether a line has anything to show: text or media. */
export const showable = (line: ChatLine): boolean =>
  line.text !== '' || line.media !== undefined

export const loadMessages = async (
  id: string,
  chatId: string,
  before?: string,
): Promise<Array<TdMessage>> => {
  const value = await invoke(
    'telegram_messages',
    before === undefined ? { id, chatId } : { id, chatId, before },
  )
  return Array.isArray(value)
    ? value.flatMap(item => Option.toArray(decodeMessage(item)))
    : []
}

/** Sends a text message. Resolves to the message as Telegram queued it. */
export const sendMessage = async (
  id: string,
  chatId: string,
  text: string,
): Promise<TdMessage> =>
  messageOrFail(await invoke('telegram_send_message', { id, chatId, text }))

const readBase64 = (file: Blob): Promise<string> =>
  new Promise((resolve, reject) => {
    const reader = new FileReader()
    reader.onload = () => {
      const url = String(reader.result)
      resolve(url.slice(url.indexOf(',') + 1))
    }
    reader.onerror = () => reject(failed())
    reader.readAsDataURL(file)
  })

/** Width, height and duration the browser can read from a chosen file. */
const measure = async (
  file: File,
): Promise<{ width: number; height: number; duration: number }> => {
  const none = { width: 0, height: 0, duration: 0 }
  const url = URL.createObjectURL(file)
  try {
    if (file.type.startsWith('image/')) {
      const image = new Image()
      image.src = url
      await image.decode()
      return { ...none, width: image.naturalWidth, height: image.naturalHeight }
    }
    if (file.type.startsWith('video/') || file.type.startsWith('audio/')) {
      const element = document.createElement(
        file.type.startsWith('video/') ? 'video' : 'audio',
      )
      element.preload = 'metadata'
      await new Promise<void>((resolve, reject) => {
        element.onloadedmetadata = () => resolve()
        element.onerror = () => reject(failed())
        element.src = url
      })
      const video = element instanceof HTMLVideoElement ? element : undefined
      return {
        width: video?.videoWidth ?? 0,
        height: video?.videoHeight ?? 0,
        duration: Number.isFinite(element.duration)
          ? Math.round(element.duration)
          : 0,
      }
    }
    return none
  } catch {
    return none
  } finally {
    URL.revokeObjectURL(url)
  }
}

// Thumbnails Telegram clients send with a video: JPEG, at most 320 px.
const THUMBNAIL_SIDE = 320

/**
 * A still frame of a video as a JPEG thumbnail, which Telegram clients send
 * along: without one the video shows as an empty box. undefined when the
 * browser cannot decode the video.
 */
const videoThumbnail = async (
  file: File,
): Promise<{ data: string; width: number; height: number } | undefined> => {
  const url = URL.createObjectURL(file)
  try {
    const video = document.createElement('video')
    video.muted = true
    video.preload = 'auto'
    video.playsInline = true
    await new Promise<void>((resolve, reject) => {
      video.onloadeddata = () => resolve()
      video.onerror = () => reject(failed())
      video.src = url
    })
    // A moment in, past a possibly black first frame.
    await new Promise<void>(resolve => {
      video.onseeked = () => resolve()
      video.currentTime = Math.min(0.5, (video.duration || 0) / 2)
    })
    const scale = Math.min(
      1,
      THUMBNAIL_SIDE / Math.max(video.videoWidth, video.videoHeight, 1),
    )
    const width = Math.max(1, Math.round(video.videoWidth * scale))
    const height = Math.max(1, Math.round(video.videoHeight * scale))
    const canvas = document.createElement('canvas')
    canvas.width = width
    canvas.height = height
    canvas.getContext('2d')?.drawImage(video, 0, 0, width, height)
    const blob = await new Promise<Blob | null>(resolve =>
      canvas.toBlob(resolve, 'image/jpeg', 0.82),
    )
    return blob === null
      ? undefined
      : { data: await readBase64(blob), width, height }
  } catch {
    return undefined
  } finally {
    URL.revokeObjectURL(url)
  }
}

/**
 * How a picked file is sent, by its type, as Telegram does: images as
 * photos, GIFs as animations, videos as videos, audio as audio files, and
 * anything else (an SVG, a PDF, an archive) as a file.
 */
export const kindForFile = (file: File): MediaKind => {
  if (file.type === 'image/gif') {
    return 'animation'
  }
  if (file.type.startsWith('video/')) {
    return 'video'
  }
  if (file.type.startsWith('image/') && file.type !== 'image/svg+xml') {
    return 'photo'
  }
  if (file.type.startsWith('audio/')) {
    return 'audio'
  }
  return 'document'
}

// Telegram clients send 100 samples for a voice note's waveform.
const WAVEFORM_SAMPLES = 100

/** Packs 0–31 samples into Telegram's 5-bit waveform, base64. */
export const packWaveform = (samples: ReadonlyArray<number>): string => {
  const bytes = new Uint8Array(Math.ceil((samples.length * 5) / 8))
  samples.forEach((sample, index) => {
    const bit = index * 5
    const value = Math.max(0, Math.min(31, Math.round(sample))) << (bit % 8)
    bytes[bit >> 3] = (bytes[bit >> 3] ?? 0) | (value & 0xff)
    if ((bit >> 3) + 1 < bytes.length) {
      bytes[(bit >> 3) + 1] = (bytes[(bit >> 3) + 1] ?? 0) | (value >> 8)
    }
  })
  return btoa(String.fromCharCode(...bytes))
}

/**
 * A voice note's waveform, as other Telegram clients draw it: the peak
 * loudness of 100 slices, scaled so the loudest is 31. '' when the browser
 * cannot decode the file.
 */
const voiceWaveform = async (file: File): Promise<string> => {
  try {
    const context = new OfflineAudioContext(1, 1, 48_000)
    const audio = await context.decodeAudioData(await file.arrayBuffer())
    const channel = audio.getChannelData(0)
    const slice = Math.max(1, Math.floor(channel.length / WAVEFORM_SAMPLES))
    const peaks = Array.from({ length: WAVEFORM_SAMPLES }, (_, index) => {
      let peak = 0
      const end = Math.min(channel.length, (index + 1) * slice)
      for (let at = index * slice; at < end; at += 1) {
        peak = Math.max(peak, Math.abs(channel[at] ?? 0))
      }
      return peak
    })
    const loudest = Math.max(...peaks, 1e-6)
    return packWaveform(peaks.map(peak => (peak / loudest) * 31))
  } catch {
    return ''
  }
}

/** Sends a file as one of the eight media kinds, with an optional caption. */
export const sendMedia = async (
  id: string,
  chatId: string,
  kind: MediaKind,
  file: File,
  caption: string,
): Promise<TdMessage> => {
  const [data, size, waveform, thumbnail] = await Promise.all([
    readBase64(file),
    measure(file),
    kind === 'voice' ? voiceWaveform(file) : Promise.resolve(''),
    (kind === 'video' || kind === 'videoNote' || kind === 'animation') &&
    file.type.startsWith('video/')
      ? videoThumbnail(file)
      : Promise.resolve(undefined),
  ])
  return messageOrFail(
    await invoke('telegram_send_media', {
      id,
      chatId,
      upload: {
        kind,
        name: file.name,
        data,
        caption,
        ...size,
        ...(waveform === '' ? {} : { waveform }),
        ...(thumbnail === undefined ? {} : { thumbnail }),
      },
    }),
  )
}

// In the browser TDLib's files live in the Origin Private File System, which
// the wasm module mounts at this path (crates/telegram-web).
const OPFS_MOUNT = '/tdlib/'

/**
 * A file TDLib keeps in OPFS, opened by the page itself: the browser reads
 * it from disk when it is used, so nothing is copied and any size works.
 */
const opfsFile = async (path: string, mime: string): Promise<Blob> => {
  if (!path.startsWith(OPFS_MOUNT)) {
    throw failed()
  }
  const parts = path
    .slice(OPFS_MOUNT.length)
    .split('/')
    .filter(part => part !== '')
  const name = parts.pop()
  if (name === undefined) {
    throw failed()
  }
  let directory = await navigator.storage.getDirectory()
  for (const part of parts) {
    directory = await directory.getDirectoryHandle(part)
  }
  const file = await (await directory.getFileHandle(name)).getFile()
  // A slice with the media type, still backed by the file on disk.
  return file.slice(0, file.size, mime)
}

/** A file's bytes as an object URL the page can show or play. */
export const fileUrl = async (
  id: string,
  fileId: number,
  mime: string,
): Promise<string> => {
  if (tauriInvoke() === undefined && 'storage' in navigator) {
    try {
      const path = await invoke('telegram_file_path', { id, fileId })
      if (typeof path === 'string') {
        return URL.createObjectURL(await opfsFile(path, mime))
      }
    } catch {
      // Below: the bytes through the client, up to its size limit.
    }
  }
  const value = await invoke('telegram_file', { id, fileId })
  if (typeof value !== 'string') {
    throw failed()
  }
  const binary = atob(value)
  const bytes = new Uint8Array(binary.length)
  for (let index = 0; index < binary.length; index += 1) {
    bytes[index] = binary.charCodeAt(index)
  }
  return URL.createObjectURL(new Blob([bytes], { type: mime }))
}

const decodePresence = Schema.decodeUnknownOption(Presence)

/** Last seen for a private chat's user. */
/** Saved Messages, the chat with oneself; Telegram has it for every account. */
export const savedMessages = async (id: string): Promise<Chat> =>
  Option.getOrThrowWith(
    Schema.decodeUnknownOption(ChatSchema)(
      await invoke('telegram_saved_messages', { id }),
    ),
    failed,
  )

export const loadPresence = async (
  id: string,
  chatId: string,
): Promise<Presence> =>
  Option.getOrElse(
    decodePresence(await invoke('telegram_presence', { id, chatId })),
    () => Presence.Hidden(),
  )

/** Saves this client's copy of a message's secret media. */
export const keepSecret = async (
  id: string,
  chatId: string,
  messageId: string,
): Promise<TdMessage> =>
  messageOrFail(await invoke('telegram_keep', { id, chatId, messageId }))

/**
 * Opens secret media, which starts its self-destruct timer in Telegram.
 * Resolves to the kept message with the running timer.
 */
export const openSecret = async (
  id: string,
  chatId: string,
  messageId: string,
): Promise<TdMessage> =>
  messageOrFail(await invoke('telegram_open_secret', { id, chatId, messageId }))

/** Sends again messages Telegram refused. */
export const resendMessages = async (
  id: string,
  chatId: string,
  messageIds: ReadonlyArray<string>,
): Promise<void> => {
  await invoke('telegram_resend', { id, chatId, messageIds })
}

/** Deletes this account's messages for everyone. */
export const deleteMessages = async (
  id: string,
  chatId: string,
  messageIds: ReadonlyArray<string>,
): Promise<void> => {
  await invoke('telegram_delete_messages', { id, chatId, messageIds })
}

/** Marks messages in a chat read. */
export const markRead = async (
  id: string,
  chatId: string,
  messageIds: ReadonlyArray<string>,
): Promise<void> => {
  await invoke('telegram_mark_read', { id, chatId, messageIds })
}

const liveEvent = (value: unknown): Array<LiveEvent> => {
  if (!isRecord(value) || typeof value['_tag'] !== 'string') {
    return []
  }
  const chatId = value['chatId']
  switch (value['_tag']) {
    case 'Message':
      return typeof chatId === 'string'
        ? Option.toArray(decodeMessage(value['message'])).map(message =>
            LiveEvent.NewLine({ chatId, line: lineFrom(message) }),
          )
        : []
    case 'SendFailed':
      return typeof chatId === 'string' && typeof value['oldId'] === 'string'
        ? Option.toArray(decodeMessage(value['message'])).map(message =>
            LiveEvent.SendFailed({
              chatId,
              oldId: String(value['oldId']),
              line: lineFrom(message),
            }),
          )
        : []
    case 'Sent':
      return typeof chatId === 'string' && typeof value['oldId'] === 'string'
        ? Option.toArray(decodeMessage(value['message'])).map(message =>
            LiveEvent.Sent({
              chatId,
              oldId: String(value['oldId']),
              line: lineFrom(message),
            }),
          )
        : []
    case 'Edited': {
      const media = Option.getOrUndefined(
        Schema.decodeUnknownOption(Media)(value['media']),
      )
      return typeof chatId === 'string' &&
        typeof value['messageId'] === 'string' &&
        typeof value['text'] === 'string'
        ? [
            LiveEvent.Edited({
              chatId,
              messageId: value['messageId'],
              text: media === undefined ? value['text'] : media.caption,
              ...(media === undefined ? {} : { media }),
            }),
          ]
        : []
    }
    case 'Deleted': {
      const ids = value['messageIds']
      return typeof chatId === 'string' && Array.isArray(ids)
        ? [
            LiveEvent.Deleted({
              chatId,
              messageIds: ids.filter(item => typeof item === 'string'),
            }),
          ]
        : []
    }
    case 'Progress': {
      const { fileId, done, total } = value
      return typeof fileId === 'number' &&
        typeof done === 'number' &&
        typeof total === 'number'
        ? [
            LiveEvent.Progress({
              fileId,
              done,
              total,
              upload: value['upload'] === true,
              complete: value['complete'] === true,
            }),
          ]
        : []
    }
    case 'Opened':
      return typeof chatId === 'string' &&
        typeof value['messageId'] === 'string'
        ? [LiveEvent.Opened({ chatId, messageId: value['messageId'] })]
        : []
    case 'Preview':
      return decodeFace(value['preview']).map(face =>
        LiveEvent.Preview({ face }),
      )
    case 'Status':
      return typeof chatId === 'string'
        ? Option.toArray(decodePresence(value['status'])).map(presence =>
            LiveEvent.Status({ chatId, presence }),
          )
        : []
    default:
      return []
  }
}

/**
 * Real-time updates for an account. Waits up to 25 s for one; call again
 * as soon as it resolves.
 */
export const liveUpdates = async (id: string): Promise<Array<LiveEvent>> => {
  const value = await invoke('telegram_updates', { id })
  return Array.isArray(value) ? value.flatMap(liveEvent) : []
}

/** Saves a chat's Telegram draft; blank text clears it. */
export const saveDraft = async (
  id: string,
  chatId: string,
  text: string,
): Promise<void> => {
  await invoke('telegram_set_draft', { id, chatId, text })
}

export const restoreAccounts = async (
  apiId: number,
  apiHash: string,
): Promise<Array<Account>> => {
  const value = await invoke('telegram_restore', {
    apiId: String(apiId),
    apiHash,
  })
  return Array.isArray(value) ? value.map(decodeAccount) : []
}

export const ChatSchema = Schema.Struct({
  id: Schema.String,
  title: Schema.String,
  kind: Schema.Literals(['Dialog', 'Group', 'Channel', 'Saved']),
})
export const Account = Schema.Struct({
  id: Schema.String,
  title: Schema.String,
  chats: Schema.Array(ChatSchema),
})
export type Account = typeof Account.Type

export const AuthResult = UiSchema.TaggedEnum({
  Code: { id: Schema.String },
  Password: { id: Schema.String },
  Qr: { id: Schema.String, image: Schema.String },
  Authorized: {
    account: Account,
    faces: Schema.optional(Schema.Array(StoredFace)),
  },
})
export type AuthResult = typeof AuthResult.Type

export const loadAccount = async (id: string): Promise<Account> =>
  decodeAccount(await invoke('telegram_load_account', { id }))

const decodeFace = (value: unknown): Array<StoredFace> => {
  if (
    !isRecord(value) ||
    typeof value['id'] !== 'string' ||
    typeof value['text'] !== 'string' ||
    typeof value['date'] !== 'number' ||
    typeof value['unread'] !== 'number'
  ) {
    return []
  }
  const receipt = value['receipt']
  const draft = value['draft']
  const photo = value['photo']
  const mini = value['mini']
  return [
    {
      id: value['id'],
      time: clockTime(value['date']),
      preview: value['text'],
      unread: value['unread'],
      receipt: receipt === 'sent' || receipt === 'read' ? receipt : 'none',
      lines: [],
      ...(typeof draft === 'string' && draft !== '' ? { draft } : {}),
      ...(value['date'] > 0 ? { date: value['date'] } : {}),
      ...(typeof photo === 'number' ? { photo } : {}),
      ...(typeof mini === 'string' && mini !== '' ? { mini } : {}),
    },
  ]
}

/** Chat-list rows (last message, time, unread, receipt) for a logged-in account. */
export const accountFaces = async (id: string): Promise<Array<StoredFace>> => {
  const value = await invoke('telegram_chat_previews', { id }).catch(() => [])
  return Array.isArray(value) ? value.flatMap(decodeFace) : []
}

export const beginLogin = async (
  id: string,
  apiId: number,
  apiHash: string,
  phone: string,
  qr: boolean,
): Promise<AuthResult> =>
  decodeAuth(
    await invoke('telegram_begin_login', {
      id,
      phone,
      qr,
      apiId: String(apiId),
      apiHash,
    }),
  )

export const submitCode = async (
  id: string,
  code: string,
): Promise<AuthResult> =>
  decodeAuth(await invoke('telegram_submit_code', { id, code }))

export const submitPassword = async (
  id: string,
  password: string,
): Promise<AuthResult> =>
  decodeAuth(await invoke('telegram_submit_password', { id, password }))

export const pollAccount = async (id: string): Promise<AuthResult> =>
  decodeAuth(await invoke('telegram_poll', { id }))

export const pollQr = pollAccount

export const removeConnection = async (id: string): Promise<void> => {
  await invoke('telegram_logout', { id })
}
