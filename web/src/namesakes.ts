/*
 * Equal rows of two accounts: a server or a person both accounts have looks
 * the same in the one chat list, so each such row says whose it is.
 */
import { labelledOwn, labelsOf } from './accountLabels'
import type { ChatKind } from './generated/core'
import type { Network } from './networks'
import type { Reach } from './reachSchema'

type Chat = {
  readonly id: string
  readonly title: string
  readonly kind: ChatKind
}

type Account = {
  readonly id: string
  readonly title: string
  readonly network: Network
  readonly handle?: string | undefined
  readonly reach?: Reach | undefined
  readonly chats: ReadonlyArray<Chat>
}

const looks = (network: Network, chat: Chat): string =>
  `${network} ${chat.kind} ${chat.title}`

/** Whose rows look alike: an account's label by chat id. */
const index = (
  accounts: ReadonlyArray<Account>,
): ReadonlyMap<string, string> => {
  const found = new Map<string, string>()
  const networks = new Map<Network, Array<Account>>()
  for (const account of accounts) {
    networks.set(account.network, [
      ...(networks.get(account.network) ?? []),
      account,
    ])
  }
  for (const [network, own] of networks) {
    if (own.length < 2) {
      continue
    }
    // How many accounts have a chat that looks so.
    const having = new Map<string, number>()
    for (const account of own) {
      for (const look of new Set(
        account.chats.map(chat => looks(network, chat)),
      )) {
        having.set(look, (having.get(look) ?? 0) + 1)
      }
    }
    const labels = labelsOf(own.map(labelledOwn))
    own.forEach((account, at) => {
      for (const chat of account.chats) {
        if ((having.get(looks(network, chat)) ?? 0) > 1) {
          found.set(chat.id, labels[at] ?? account.title)
        }
      }
    })
  }
  return found
}

// The accounts are only ever replaced, never changed.
const indexes = new WeakMap<
  ReadonlyArray<Account>,
  ReadonlyMap<string, string>
>()

/**
 * The name of the account a row is of, where another account of the network
 * has a row that looks the same. `shown`: the accounts whose chats the list
 * has (duplicates.ts).
 */
export const namesakeAccount = (
  accounts: ReadonlyArray<Account>,
  shown: () => ReadonlyArray<Account>,
  chatId: string,
): string | undefined => {
  const known = indexes.get(accounts) ?? index(shown())
  indexes.set(accounts, known)
  return known.get(chatId)
}
