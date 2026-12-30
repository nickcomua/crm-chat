/**
 * One row for the same chat of several own accounts
 * (docs/plans/own-accounts.md): a group or channel two of them are in, and
 * two of them writing to each other. Which chats are the same is the core's
 * rule (one.ts): a chat's row says what it is for every member
 * (`StoredFace.one`).
 *
 * Every account keeps its own chat. The row stands for them all, shows what
 * they have together (`joinedFace`), and opens the chosen account's
 * (`chosenChat`): rights, drafts and ids are that account's by themselves.
 */
import {
  type ChatFace,
  type StoredFace,
  connectionEnded,
  emptyFace,
  facesById,
} from './chatFace'
import type { Chat } from './generated/core'
import { isSnoozed } from './later'
import type { Model } from './main'
import { accountOfChat } from './networks'
import { sharesMessageIds } from './one'
import { type Known, chatsOfOne, indexOf, ownSide } from './oneIndex'
import { countedFace } from './shownChat'
import type { Account } from './telegram'

type Rows = Known &
  Pick<
    Model,
    'addressBook' | 'readHere' | 'settings' | 'shownChats' | 'shutChats'
  >

/** Whether these are the same chat of two own accounts, or one of one. */
export const isSameChat = (
  model: Known,
  chatId: string,
  other: string,
): boolean =>
  chatId === other ||
  indexOf(model).together.get(chatId)?.includes(other) === true

/** Whether the row is put off: what was said of one of its chats holds for
 *  all of them. */
export const isRowSnoozed = (
  model: Known & Pick<Model, 'later'>,
  chatId: string,
): boolean => chatsOfOne(model, chatId).some(id => isSnoozed(model, id))

/** Whether the row is in the Archive: no account has the chat outside it. */
export const isRowArchived = (model: Known, chatId: string): boolean => {
  const faces = facesById(model.faces)
  return chatsOfOne(model, chatId).every(id => faces.get(id)?.archived === true)
}

/** Whether a message has one id for all the accounts that are in its chat. */
export const sharesIds = (model: Known, chatId: string): boolean => {
  const network = accountOfChat(model.accounts, chatId)?.network
  const one = facesById(model.faces).get(chatId)?.one
  return (
    network !== undefined && one !== undefined && sharesMessageIds(network, one)
  )
}

/** The same step for each account's chat that the row stands for. */
export const forAllOf = <S extends { readonly model: Known }>(
  $: S,
  chatId: string,
  step: ($: S, chatId: string) => S,
): S => chatsOfOne($.model, chatId).reduce(step, $)

/** Another own account that wrote this message, by its author's id. */
export const ownWriter = (
  model: Known,
  chatId: string,
  sender: string | undefined,
): Account | undefined => {
  if (sender === undefined || sender === '') {
    return undefined
  }
  const account = accountOfChat(model.accounts, chatId)
  const user = sender.startsWith('user:') ? sender.slice(5) : sender
  return account === undefined || user === account.user
    ? undefined
    : model.accounts.find(
        other =>
          other.id !== account.id &&
          other.network === account.network &&
          (other.user ?? '') !== '' &&
          other.user === user,
      )
}

/** What a choice of account for this chat is kept under. */
export const nameOfOne = (model: Known, chatId: string): string | undefined =>
  indexOf(model).names.get(chatId)

/**
 * Of the accounts that have the chat, the one it is seen and written as: the
 * one chosen or written with last, else the first that may write. One that is
 * logged out is passed over while another is not.
 */
export const chosenChat = (
  model: Known & Pick<Model, 'settings' | 'shutChats'>,
  chatId: string,
): string => {
  const ids = chatsOfOne(model, chatId)
  if (ids.length < 2) {
    return chatId
  }
  const name = nameOfOne(model, chatId)
  const kept = name === undefined ? undefined : model.settings.writeAs?.[name]
  const faces = facesById(model.faces)
  const accountOf = (id: string) => accountOfChat(model.accounts, id)?.id ?? ''
  const works = ids.filter(
    id => !connectionEnded(model.connection[accountOf(id)]),
  )
  return (
    works.find(id => accountOf(id) === kept) ??
    works.find(
      id =>
        faces.get(id)?.closed === undefined && !model.shutChats.includes(id),
    ) ??
    works[0] ??
    ids.find(id => accountOf(id) === kept) ??
    ids[0] ??
    chatId
  )
}

type Row = ChatFace & { readonly id: string }

/**
 * What several accounts' faces of one chat say together. The newest one tells
 * its last message and how many are unread: of several as new, the one with
 * the fewest, as what one of them read is read. An account that is offline
 * lags behind and says nothing of newer messages.
 */
export const joinedFace = <F extends Row>(
  faces: ReadonlyArray<F>,
  chosen: string,
  own: boolean,
): F | undefined => {
  const main = faces.find(face => face.id === chosen) ?? faces[0]
  if (main === undefined) {
    return undefined
  }
  const newest = Math.max(...faces.map(face => face.date ?? 0))
  const current = faces.filter(face => (face.date ?? 0) === newest)
  const last = current.includes(main) ? main : (current[0] ?? main)
  const fewest = current.reduce(
    (least, face) => (face.unread < least.unread ? face : least),
    last,
  )
  const unread = own ? 0 : fewest.unread
  const sum = (of: (face: F) => number | undefined): number =>
    faces.reduce((all, face) => all + (of(face) ?? 0), 0)
  return {
    ...main,
    time: last.time,
    preview: last.preview,
    label: last.label,
    by: last.by,
    byId: last.byId,
    date: last.date,
    receipt: last.receipt,
    thread: last.thread,
    threadName: last.threadName,
    draft: main.draft ?? faces.find(face => (face.draft ?? '') !== '')?.draft,
    unread,
    unreadAtLeast: !own && fewest.unreadAtLeast === true && unread > 0,
    markedUnread: faces.some(face => face.markedUnread === true),
    // Each account counts who mentions it alone.
    mentions: own
      ? 0
      : Math.min(
          unread,
          sum(face => face.mentions),
        ),
    reactions: sum(face => face.reactions),
    muted: faces.every(face => face.muted === true),
    pinned: faces.some(face => face.pinned === true),
    archived: faces.every(face => face.archived === true),
  }
}

// A face is only ever replaced: the same ones say the same again.
const joinedFaces = new WeakMap<
  StoredFace,
  {
    readonly of: ReadonlyArray<StoredFace>
    readonly chosen: string
    readonly own: boolean
    readonly face: StoredFace
  }
>()

/**
 * A chat's face as its row shows it: with the unread messages that count
 * (shownChat.ts), and what the other own accounts in it say with it.
 */
export const rowOf = (model: Rows, chatId: string): ChatFace => {
  const byId = facesById(model.faces)
  const here = (id: string): ReadonlyArray<StoredFace> => {
    const face = byId.get(id)
    return face === undefined ? [] : [countedFace(model, face)]
  }
  const own = ownSide(model, chatId) !== undefined
  const ids = chatsOfOne(model, chatId)
  if (ids.length < 2 && !own) {
    return here(chatId)[0] ?? emptyFace
  }
  const faces = ids.flatMap(here)
  const chosen = chosenChat(model, chatId)
  const first = faces[0]
  if (first === undefined) {
    return emptyFace
  }
  const known = joinedFaces.get(first)
  if (
    known !== undefined &&
    known.chosen === chosen &&
    known.own === own &&
    known.of.length === faces.length &&
    known.of.every((face, at) => face === faces[at])
  ) {
    return known.face
  }
  const face = joinedFace(faces, chosen, own) ?? first
  joinedFaces.set(first, { of: faces, chosen, own, face })
  return face
}

/**
 * The list with one row for each chat: the first of the accounts' chats, in
 * the list's order, gives the place, and the chosen one stands in it.
 */
export const oneRowForAll = (
  model: Known & Pick<Model, 'settings' | 'shutChats'>,
  chats: ReadonlyArray<Chat>,
): ReadonlyArray<Chat> => {
  const { together } = indexOf(model)
  if (together.size === 0) {
    return chats
  }
  const seen = new Set<string>()
  return chats.flatMap(chat => {
    if (seen.has(chat.id)) {
      return []
    }
    const ids = together.get(chat.id)
    if (ids === undefined) {
      return [chat]
    }
    for (const id of ids) {
      seen.add(id)
    }
    const chosen = chosenChat(model, chat.id)
    return [
      chosen === chat.id
        ? chat
        : (accountOfChat(model.accounts, chosen)?.chats.find(
            ({ id }) => id === chosen,
          ) ?? chat),
    ]
  })
}
