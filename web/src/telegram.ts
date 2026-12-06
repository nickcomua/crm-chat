import * as Schema from 'effect/Schema'
import { UiSchema } from 'effect/ui'
import QRCode from 'qrcode'

import { StoredFace, clockTime } from './chatFace'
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
    if (kind !== 'Dialog' && kind !== 'Group' && kind !== 'Channel') {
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
export const loadMessages = async (
  id: string,
  chatId: string,
  before?: string,
): Promise<
  Array<{ id: string; text: string; outgoing: boolean; date: number }>
> => {
  const value = await invoke(
    'telegram_messages',
    before === undefined ? { id, chatId } : { id, chatId, before },
  )
  return Array.isArray(value) ? value : []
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
  kind: Schema.Literals(['Dialog', 'Group', 'Channel']),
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
  return [
    {
      id: value['id'],
      time: clockTime(value['date']),
      preview: value['text'],
      unread: value['unread'],
      receipt: receipt === 'sent' || receipt === 'read' ? receipt : 'none',
      lines: [],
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
