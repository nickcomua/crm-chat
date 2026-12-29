/**
 * What the Contacts page, a profile and the connecting have in common:
 * somebody's picture, the sign of a network, and how an account of theirs
 * is named.
 */
import type { Html } from 'effect/ui/html'

import { accountName } from './accountManager'
import { type Member, knownNetwork } from './addressBookState'
import { type Entry, photoMember } from './contactBook'
import { networkIcon } from './icons'
import type { Model } from './main'
import { ownAvatar } from './mediaView'
import type { Message } from './message'
import { type Network, networkName } from './networks'
import { whoFace } from './whoButton'
import { t } from './words'

type H = Html.H<Message>

export const memberIcon = (
  member: Pick<Member, 'network'>,
  h: H,
  className = 'size-3.5 shrink-0',
) =>
  knownNetwork(member.network)
    ? networkIcon(h, member.network, className)
    : null

export const networkLabel = (network: string): string =>
  knownNetwork(network) ? networkName[network] : network

/** Which of the owner's accounts, once there are two of a network. */
const twinOf = (model: Model, member: Member): string | undefined => {
  const account = model.accounts.find(({ id }) => id === member.account)
  return account !== undefined &&
    model.accounts.filter(({ network }) => network === account.network).length >
      1
    ? accountName(model, account)
    : undefined
}

/** "Telegram", or whose Telegram it is once there are two. */
export const whereOf = (model: Model, member: Member): string => {
  const network = networkLabel(member.network)
  const twin = twinOf(model, member)
  return twin === undefined
    ? network
    : t('{network} ({account})', { network, account: twin })
}

/** "B on Telegram", with the account once there are two of a network. */
export const memberLabel = (model: Model, member: Member): string => {
  const network = networkLabel(member.network)
  const twin = twinOf(model, member)
  return twin === undefined
    ? t('{member} on {network}', { member: member.name, network })
    : t('{member} on {network} ({account})', {
        member: member.name,
        network,
        account: twin,
      })
}

const chatsById = new WeakMap<
  Model['accounts'],
  ReadonlyMap<string, Model['accounts'][number]['chats'][number]>
>()

const chatOf = (model: Model, id: string) => {
  const known =
    chatsById.get(model.accounts) ??
    new Map(
      model.accounts.flatMap(({ chats }) =>
        chats.map(chat => [chat.id, chat] as const),
      ),
    )
  chatsById.set(model.accounts, known)
  return known.get(id)
}

/** The picture of somebody on one account; their letter where it has none. */
export const memberFace = (
  model: Model,
  member: Member | undefined,
  name: string,
  sizeClass: string,
  h: H,
) => {
  const chat =
    member === undefined ? undefined : chatOf(model, member.chat ?? '')
  return chat === undefined
    ? whoFace(model, member?.account ?? '', { name }, sizeClass, h)
    : ownAvatar(model, { ...chat, title: name }, sizeClass, h)
}

/** A contact's picture: the chosen account's, else the first there is. */
export const entryFace = (
  model: Model,
  entry: Entry,
  sizeClass: string,
  h: H,
) =>
  memberFace(model, photoMember(entry, model.faces), entry.name, sizeClass, h)

/** The networks somebody is on, each once. */
export const networksOfEntry = (entry: Entry): ReadonlyArray<Network> => [
  ...new Set(
    entry.members.flatMap(({ network }) =>
      knownNetwork(network) ? [network] : [],
    ),
  ),
]
