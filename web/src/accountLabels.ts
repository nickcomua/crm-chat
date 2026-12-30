/**
 * How an account is named where it stands beside others
 * (docs/plans/own-accounts.md): never two that look the same. The only one on
 * its network has the network's name; of several each has what tells it apart:
 * its @username, else its number, else the name the network has for it, and a
 * number behind it where even that is another's too. For one's own accounts
 * (`ownLabel`) and for somebody else's (`labelsOf`). Never for a log.
 */
import { knownNetwork } from './addressBookState'
import { networkName } from './networks'
import type { Account } from './telegram'

/** An account, one's own or somebody else's, by what may tell it apart. */
export type Labelled = {
  readonly network: string
  /** With or without its @. */
  readonly username?: string | undefined
  readonly number?: string | undefined
  /** What the network calls whoever has it. */
  readonly name: string
}

export const networkLabel = (network: string): string =>
  knownNetwork(network) ? networkName[network] : network

const at = (username: string): string =>
  username === '' || username.startsWith('@') ? username : `@${username}`

/** What tells an account apart, '' where nothing is known of it. */
export const tellingOf = ({ username, number, name }: Labelled): string =>
  at((username ?? '').trim()) || (number ?? '').trim() || name.trim()

/** A short label for each of them, in their order; no two are the same. */
export const labelsOf = (
  accounts: ReadonlyArray<Labelled>,
): ReadonlyArray<string> => {
  const several = (network: string): boolean =>
    accounts.filter(one => one.network === network).length > 1
  const taken = new Set<string>()
  return accounts.map(account => {
    const network = networkLabel(account.network)
    const label = several(account.network)
      ? tellingOf(account) || network
      : network
    const key = (text: string): string =>
      `${account.network}\u0000${text.toLowerCase()}`
    let free = label
    for (let next = 2; taken.has(key(free)); next += 1) {
      free = `${label} (${next})`
    }
    taken.add(key(free))
    return free
  })
}

/** One's own account as `labelsOf` takes it. */
export const labelledOwn = ({ network, title, handle }: Account): Labelled => ({
  network,
  name: title,
  // The user name where there is one, else the number: either tells it apart.
  number: handle,
})

const ownLabels = new WeakMap<
  ReadonlyArray<Account>,
  ReadonlyMap<string, string>
>()

/**
 * The short label of one of one's own accounts: "Telegram", or "@work" once
 * there are two of the network. Its network's sign belongs beside it.
 */
export const ownLabel = (
  accounts: ReadonlyArray<Account>,
  id: string,
): string => {
  let labels = ownLabels.get(accounts)
  if (labels === undefined) {
    const all = labelsOf(accounts.map(labelledOwn))
    labels = new Map(accounts.map((one, index) => [one.id, all[index] ?? '']))
    ownLabels.set(accounts, labels)
  }
  return labels.get(id) ?? ''
}

/** The same in words alone, for a screen reader: "Telegram @work". */
export const ownLabelSaid = (
  accounts: ReadonlyArray<Account>,
  id: string,
): string => {
  const label = ownLabel(accounts, id)
  const account = accounts.find(one => one.id === id)
  const network = account === undefined ? '' : networkLabel(account.network)
  return label === network ? label : `${network} ${label}`
}

/** Whether there are two of one's own on that account's network. */
export const hasTwin = (
  accounts: ReadonlyArray<Account>,
  id: string,
): boolean => {
  const network = accounts.find(one => one.id === id)?.network
  return accounts.filter(one => one.network === network).length > 1
}
