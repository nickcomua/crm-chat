/**
 * "Me" (docs/plans/own-accounts.md): the person's own card, filled by itself
 * from the accounts logged in here, with the name, photo and note given to
 * it. What it has, and what it is as text, as a contact message and as a
 * vCard. Pure functions; the page is in `myCardView.ts`.
 */
import { ownLabel, usernameShown } from './accountLabels'
import { type Kept, photoKey } from './addressBookState'
import { sameValue } from './contactBook'
import { shownAccounts } from './duplicates'
import type { Model } from './main'
import { type Network, networkName } from './networks'
import { type Contact, vcardText } from './places'
import { type Reach, noReach } from './reachSchema'
import type { Account } from './telegram'

export type MyValue = {
  /** What it is ticked by. */
  readonly key: string
  readonly kind: 'username' | 'number' | 'address'
  /** As it is shown and copied. */
  readonly value: string
}

export type MyAccount = {
  readonly account: Account
  /** "Telegram", or what tells it from another one there. */
  readonly label: string
  readonly values: ReadonlyArray<MyValue>
}

type Known = Pick<Model, 'accounts' | 'addressBook' | 'connection'>

const valuesOf = (
  id: string,
  network: Network,
  { username, numbers, address }: Reach,
): ReadonlyArray<MyValue> => [
  ...(username === ''
    ? []
    : [
        {
          key: `${id} username`,
          kind: 'username' as const,
          value: usernameShown(network, username),
        },
      ]),
  ...numbers.map(value => ({
    key: `${id} ${value}`,
    kind: 'number' as const,
    value,
  })),
  ...(address === ''
    ? []
    : [{ key: `${id} address`, kind: 'address' as const, value: address }]),
]

/** The accounts logged in here, each once, with what each is found by. */
export const myAccounts = (model: Known): ReadonlyArray<MyAccount> => {
  const accounts = shownAccounts(model)
  return accounts.map(account => ({
    account,
    label: ownLabel(accounts, account.id),
    values: valuesOf(account.id, account.network, account.reach ?? noReach),
  }))
}

/** What the contact that became "Me" had besides: nothing of it is lost. */
export const myOthers = (model: Known): ReadonlyArray<MyValue> => {
  const { me, contacts } = model.addressBook.book
  if (me === undefined) {
    return []
  }
  const cards: ReadonlyArray<Kept> = contacts.filter(({ id }) =>
    me.cards?.includes(id),
  )
  const known = myAccounts(model).flatMap(({ values }) =>
    values.map(({ value }) => value),
  )
  const others: Array<MyValue> = []
  for (const [kind, values] of [
    [
      'number',
      [...(me.phones ?? []), ...cards.flatMap(card => card.phones ?? [])],
    ],
    [
      'address',
      [...(me.emails ?? []), ...cards.flatMap(card => card.emails ?? [])],
    ],
  ] as const) {
    for (const value of values) {
      if (!known.some(one => sameValue(one, value))) {
        known.push(value)
        others.push({ key: `kept ${value}`, kind, value })
      }
    }
  }
  return others
}

/** The name given here, else the first account's. */
export const myName = (model: Known): string =>
  model.addressBook.book.me?.ownName?.trim() ||
  (shownAccounts(model).find(({ title }) => title.trim() !== '')?.title ?? '')

const OWN = 'own/'

/** What says that an account's photo is the one chosen. */
export const ownPhotoKey = (account: string): string => `${OWN}${account}`

/**
 * The account whose photo stands for "Me", where one was chosen: here, or in
 * the contact that became it, where one's own account was seen from another.
 */
export const chosenAccount = (model: Known): Account | undefined => {
  const { me } = model.addressBook.book
  const photo = me?.photo ?? ''
  if (photo.startsWith(OWN)) {
    return model.accounts.find(({ id }) => ownPhotoKey(id) === photo)
  }
  const seen = me?.members.find(member => photoKey(member) === photo)
  if (photo === '' || seen === undefined) {
    return undefined
  }
  const ids = [
    (seen.user ?? '').replace(/^user:/u, ''),
    (seen.chat ?? '').slice(seen.account.length + 1),
  ].filter(id => id !== '')
  return model.accounts.find(
    ({ network, user }) =>
      network === seen.network &&
      ids.includes((user ?? '').replace(/^user:/u, '')),
  )
}

/** Whether "Me" is what is searched for. */
export const isMeFound = (model: Known, query: string): boolean => {
  const needle = query.trim().toLowerCase().replace(/^@/u, '')
  return [
    myName(model),
    ...myAccounts(model).flatMap(({ values }) =>
      values.map(({ value }) => value),
    ),
  ].some(text => text.toLowerCase().includes(needle))
}

// Given away

type Part = {
  /** Whose it is; none for what a contact had besides. */
  readonly account?: Account
  readonly value: MyValue
}

const partsOf = (
  model: Known,
  off: ReadonlyArray<string>,
): ReadonlyArray<Part> =>
  [
    ...myAccounts(model).flatMap(({ account, values }) =>
      values.map((value): Part => ({ account, value })),
    ),
    ...myOthers(model).map((value): Part => ({ value })),
  ].filter(({ value }) => !off.includes(value.key))

/** The name's own key among what is ticked. */
export const NAME = 'name'

/** Whether anything is left to give away. */
export const givesAnything = (
  model: Known,
  off: ReadonlyArray<string>,
): boolean => partsOf(model, off).length > 0

/** "Telegram: @olha, +15550100": a line for each account. */
const linesOf = (parts: ReadonlyArray<Part>): ReadonlyArray<string> => {
  const lines = new Map<Account | undefined, Array<string>>()
  for (const { account, value } of parts) {
    lines.set(account, [...(lines.get(account) ?? []), value.value])
  }
  return [...lines].map(([account, values]) =>
    account === undefined
      ? values.join(', ')
      : `${networkName[account.network]}: ${values.join(', ')}`,
  )
}

/** The card as text. */
export const cardText = (model: Known, off: ReadonlyArray<string>): string =>
  [
    ...(off.includes(NAME) || myName(model) === '' ? [] : [myName(model)]),
    ...linesOf(partsOf(model, off)),
  ].join('\n')

const numbersOf = (parts: ReadonlyArray<Part>): ReadonlyArray<string> => {
  const numbers: Array<string> = []
  for (const { value } of parts) {
    if (
      value.kind === 'number' &&
      !numbers.some(one => sameValue(one, value.value))
    ) {
      numbers.push(value.value)
    }
  }
  return numbers
}

/**
 * The card as a network's own contact message, which has a name and numbers
 * alone; and what it cannot say, as text beside it. No contact without a
 * number: no network takes one.
 */
export const cardMessage = (
  model: Known,
  off: ReadonlyArray<string>,
): { readonly contact?: Contact; readonly text: string } => {
  const parts = partsOf(model, off)
  const phones = numbersOf(parts)
  return phones.length === 0
    ? { text: cardText(model, off) }
    : {
        // No network takes a contact without a name either.
        contact: {
          name: (off.includes(NAME) ? '' : myName(model)) || (phones[0] ?? ''),
          phones,
        },
        text: linesOf(
          parts.filter(({ value }) => value.kind !== 'number'),
        ).join('\n'),
      }
}

const PAGES: Partial<Record<Network, string>> = {
  telegram: 'https://t.me/',
  instagram: 'https://www.instagram.com/',
  x: 'https://x.com/',
  tiktok: 'https://www.tiktok.com/@',
}

/** The card as a contact file, which any address book reads. */
export const cardFile = (model: Known, off: ReadonlyArray<string>): string => {
  const parts = partsOf(model, off)
  const name =
    (off.includes(NAME) ? '' : myName(model)) || (parts[0]?.value.value ?? '')
  const pages = parts.flatMap(({ account, value }) => {
    const page = account === undefined ? undefined : PAGES[account.network]
    return value.kind === 'username' && page !== undefined
      ? [`${page}${value.value.replace(/^@/u, '')}`]
      : value.kind === 'address' && !value.value.includes('@')
        ? [`https://${value.value}`]
        : []
  })
  const mails = parts.flatMap(({ value }) =>
    value.kind === 'address' && value.value.includes('@') ? [value.value] : [],
  )
  // Whatever has no field of its own is in the note, so that it is there.
  const names = linesOf(parts.filter(({ value }) => value.kind === 'username'))
  return [
    'BEGIN:VCARD',
    'VERSION:3.0',
    `N:;${vcardText(name)};;;`,
    `FN:${vcardText(name)}`,
    ...numbersOf(parts).map(phone => `TEL;TYPE=CELL:${vcardText(phone)}`),
    ...[...new Set(mails)].map(mail => `EMAIL:${vcardText(mail)}`),
    ...[...new Set(pages)].map(page => `URL:${page}`),
    ...(names.length === 0 ? [] : [`NOTE:${vcardText(names.join('\n'))}`]),
    'END:VCARD',
    '',
  ].join('\r\n')
}
