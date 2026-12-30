/**
 * Which chats of the own accounts are one (docs/plans/own-accounts.md), as an
 * index of them. Apart from the rest (ones.ts), which draws on modules that
 * ask this.
 */
import { type StoredFace, facesById } from './chatFace'
import { shownAccounts } from './duplicates'
import type { Model } from './main'
import { accountOfChat } from './networks'
import { type One, oneName } from './one'
import type { Account } from './telegram'

export type Known = Pick<Model, 'accounts' | 'connection' | 'faces'>

type Index = {
  /** The chats that are one, by each of them; none for a chat alone. */
  readonly together: ReadonlyMap<string, ReadonlyArray<string>>
  readonly names: ReadonlyMap<string, string>
  /** The chats of two own accounts with each other. */
  readonly own: ReadonlyMap<string, Account>
}

const sameOne = (one: One | undefined, other: One | undefined): boolean =>
  one === other ||
  (one !== undefined &&
    other !== undefined &&
    ('group' in one
      ? 'group' in other && one.group === other.group
      : 'with' in other &&
        one.with === other.with &&
        (one.way ?? '') === (other.way ?? '')))

const makeIndex = (
  accounts: ReadonlyArray<Account>,
  faces: ReadonlyArray<StoredFace>,
): Index => {
  const byId = facesById(faces)
  const byName = new Map<string, Array<string>>()
  const names = new Map<string, string>()
  const own = new Map<string, Account>()
  for (const account of accounts) {
    const me = account.user ?? ''
    const others = accounts.filter(
      other =>
        other.id !== account.id &&
        other.network === account.network &&
        (other.user ?? '') !== '',
    )
    // One account of a network shares nothing.
    if (others.length === 0) {
      continue
    }
    for (const { id } of account.chats) {
      const one = byId.get(id)?.one
      const name =
        one === undefined ? undefined : oneName(account.network, me, one)
      if (one === undefined || name === undefined) {
        continue
      }
      names.set(id, name)
      const known = byName.get(name)
      if (known === undefined) {
        byName.set(name, [id])
      } else {
        known.push(id)
      }
      const side =
        'with' in one ? others.find(({ user }) => user === one.with) : undefined
      if (side !== undefined) {
        own.set(id, side)
      }
    }
  }
  const together = new Map<string, ReadonlyArray<string>>()
  for (const ids of byName.values()) {
    if (ids.length > 1) {
      for (const id of ids) {
        together.set(id, ids)
      }
    }
  }
  return { together, names, own }
}

type Made = {
  readonly accounts: Model['accounts']
  readonly shown: ReadonlyArray<Account>
  readonly faces: ReadonlyArray<StoredFace>
  readonly index: Index
}

/** Whether these faces say of every chat what it is as the last ones did. */
const saysTheSame = (
  before: ReadonlyArray<StoredFace>,
  now: ReadonlyArray<StoredFace>,
): boolean =>
  before === now ||
  (before.length === now.length &&
    now.every((face, at) => {
      const was = before[at]
      return (
        was === face ||
        (was !== undefined && was.id === face.id && sameOne(was.one, face.one))
      )
    }))

const sameChats = (
  before: ReadonlyArray<Account>,
  now: ReadonlyArray<Account>,
): boolean =>
  before.length === now.length &&
  before.every((account, at) => {
    const other = now[at]
    return (
      account.id === other?.id &&
      account.user === other.user &&
      account.chats === other.chats
    )
  })

// Two: the Model's, and the same as it is drawn, by the contacts' names
// (`withNames`).
let made: ReadonlyArray<Made> = []

/**
 * Kept from one message to the next: a message replaces a face, and only a
 * new account, chat or name makes the index anew.
 */
export const indexOf = (model: Known): Index => {
  const { accounts, faces } = model
  const known = made.find(
    one => one.accounts === accounts && one.faces === faces,
  )
  if (known !== undefined) {
    return known.index
  }
  const shown = shownAccounts(model)
  const like = made.find(
    one => sameChats(one.shown, shown) && saysTheSame(one.faces, faces),
  )
  const index = like?.index ?? makeIndex(shown, faces)
  made = [
    { accounts, shown, faces, index },
    ...made.filter(one => one !== like).slice(0, 1),
  ]
  return index
}

/** A chat and those of the other own accounts that are the same one, each
 *  still in its account's list. The chat itself is always among them. */
export const chatsOfOne = (
  model: Known,
  chatId: string,
): ReadonlyArray<string> => {
  const together = indexOf(model).together.get(chatId)
  if (together === undefined) {
    return [chatId]
  }
  const faces = facesById(model.faces)
  const listed = together.filter(
    id => id === chatId || faces.get(id)?.order !== '0',
  )
  return listed.length === together.length ? together : listed
}

/** The other accounts' chats that are the same as this one. */
export const othersOfOne = (
  model: Known,
  chatId: string,
): ReadonlyArray<string> =>
  chatsOfOne(model, chatId).filter(id => id !== chatId)

/** The own account each chat between two own ones is with. */
export const ownChats = (model: Known): ReadonlyMap<string, Account> =>
  indexOf(model).own

/** The own account a private chat is with. */
export const ownSide = (model: Known, chatId: string): Account | undefined =>
  indexOf(model).own.get(chatId)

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
