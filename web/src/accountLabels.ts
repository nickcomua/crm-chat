/**
 * How an account is named where it stands beside others
 * (docs/plans/own-accounts.md): never two that look the same. The only one on
 * its network has the network's name; of several each has what tells it apart:
 * its @username, else its number or address, else the name the network has for
 * it, and a number behind it where even that is another's too. For one's own
 * accounts (`ownLabel`) and for somebody else's (`labelsOf`). Never for a
 * log.
 */
import { knownNetwork } from './addressBookState'
import { networkName } from './networks'
import { noReach } from './reachSchema'
import type { Account } from './telegram'

/** An account, one's own or somebody else's, by what may tell it apart. */
export type Labelled = {
  readonly network: string
  /** With or without its @. */
  readonly username?: string | undefined
  readonly number?: string | undefined
  /** An e-mail address, or that of a page. */
  readonly address?: string | undefined
  /** What the network calls whoever has it. */
  readonly name: string
}

export const networkLabel = (network: string): string =>
  knownNetwork(network) ? networkName[network] : network

/** A username as its network writes it: Signal's have no @. */
export const usernameShown = (network: string, username: string): string => {
  const bare = username.trim().replace(/^@/u, '')
  return bare === '' || network === 'signal' ? bare : `@${bare}`
}

/** What tells an account apart, '' where nothing is known of it. */
export const tellingOf = ({
  network,
  username,
  number,
  address,
  name,
}: Labelled): string =>
  usernameShown(network, username ?? '') ||
  (number ?? '').trim() ||
  (address ?? '').trim() ||
  name.trim()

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
export const labelledOwn = ({
  network,
  title,
  handle,
  reach = noReach,
}: Pick<Account, 'network' | 'title' | 'handle' | 'reach'>): Labelled => ({
  network,
  name: title,
  username: reach.username,
  // From a shell that says no more than the first of them.
  number: reach.numbers[0] ?? handle,
  address: reach.address,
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

/**
 * A label in two parts, for where it may not fit: the first is cut, and the
 * end stays, so that "@shop_kyiv_1" and "@shop_kyiv_2" are still two. Only
 * what a network's user name, number or address is made of is taken apart.
 */
export const inTwo = (label: string): readonly [string, string] =>
  label.length > 12 && /^[\p{L}\p{N}_@+.,() -]+$/u.test(label)
    ? [label.slice(0, -5), label.slice(-5)]
    : [label, '']

/** Whether there are two of one's own on that account's network. */
export const hasTwin = (
  accounts: ReadonlyArray<Account>,
  id: string,
): boolean => {
  const network = accounts.find(one => one.id === id)?.network
  return accounts.filter(one => one.network === network).length > 1
}
