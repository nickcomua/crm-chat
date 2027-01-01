/**
 * What the Contacts page, a profile and the connecting have in common:
 * somebody's picture, the sign of a network, and how an account of theirs
 * is named.
 */
import type { Html } from 'effect/ui/html'

import {
  hasTwin,
  inTwo,
  labelsOf,
  networkLabel,
  ownLabel,
} from './accountLabels'
import { type Member, knownNetwork } from './addressBookState'
import {
  type Entry,
  entryOfMember,
  idsOf,
  kept,
  photoMember,
} from './contactBook'
import { networkIcon } from './icons'
import type { Model } from './main'
import { ownAvatar } from './mediaView'
import type { Message } from './message'
import type { Network } from './networks'
import { emojiText } from './richText'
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

/** The number WhatsApp's id of somebody is. */
const numberInId = ({ network, chat, user }: Member): string | undefined =>
  network === 'whatsapp'
    ? [chat ?? '', user ?? ''].flatMap(id => {
        const digits = /(?:^|:)(\d+)@s\.whatsapp\.net$/u.exec(id)?.[1]
        return digits === undefined ? [] : [`+${digits}`]
      })[0]
    : undefined

/** Whether both are one person of the network, seen from two own accounts. */
export const isSamePerson = (a: Member, b: Member): boolean => {
  // Everybody's ids without the own account they are seen from. Google
  // Messages' are one phone's alone.
  const known = (member: Member) =>
    idsOf(member).map(id =>
      member.network === 'googlemessages'
        ? id
        : id.replace(`\u0000${member.account}\u0000`, '\u0000'),
    )
  const ids = known(a)
  return known(b).some(id => ids.includes(id))
}

/** What each of somebody's accounts is called beside the others. */
const labelled = new WeakMap<
  ReadonlyArray<Member>,
  ReadonlyArray<{ readonly label: string; readonly twice: boolean }>
>()

const labelsIn = (members: ReadonlyArray<Member>) => {
  const known = labelled.get(members)
  if (known !== undefined) {
    return known
  }
  const people: Array<Array<Member>> = []
  for (const member of members) {
    const same = people.find(([one]) =>
      one === undefined ? false : isSamePerson(one, member),
    )
    if (same === undefined) {
      people.push([member])
    } else {
      same.push(member)
    }
  }
  const labels = labelsOf(
    people.map(seen => {
      const first = <A>(of: (member: Member) => A | undefined) =>
        seen.map(of).find(value => value !== undefined && value !== '')
      return {
        network: seen[0]?.network ?? '',
        username: first(({ username }) => username),
        number: first(member => member.phones?.[0] ?? numberInId(member)),
        name: first(({ name }) => name) ?? '',
      }
    }),
  )
  const all = members.map(member => {
    const at = people.findIndex(seen => seen.includes(member))
    return { label: labels[at] ?? '', twice: (people[at]?.length ?? 0) > 1 }
  })
  labelled.set(members, all)
  return all
}

/** Which of one's own accounts it is seen from, once there are two. */
export const asOwn = (
  model: Pick<Model, 'accounts'>,
  member: Pick<Member, 'account'>,
): string =>
  hasTwin(model.accounts, member.account)
    ? t('you as {account}', {
        account: ownLabel(model.accounts, member.account),
      })
    : ''

const labelIn = (model: Model, member: Member) => {
  const members = entryOfMember(model, member)?.members ?? []
  const at = members.findIndex(one => isSame(one, member))
  return (
    labelsIn(members)[at] ?? {
      label: networkLabel(member.network),
      twice: false,
    }
  )
}

/**
 * What an account of somebody's is called: "Telegram", or what tells it from
 * their others there ("@anna_work").
 */
export const labelOf = (model: Model, member: Member): string =>
  labelIn(model, member).label

/**
 * The same, and as whom one writes to it, where two of one's own accounts
 * have a chat with the same one.
 */
export const shortOf = (model: Model, member: Member): string => {
  const { label, twice } = labelIn(model, member)
  const own = twice ? asOwn(model, member) : ''
  return own === '' ? label : `${label}, ${own}`
}

const isSame = (a: Member, b: Member): boolean =>
  idsOf(a).some(id => idsOf(b).includes(id))

/** The same in words alone: "Telegram", "Telegram @anna_work". */
export const whereOf = (model: Model, member: Member): string => {
  const network = networkLabel(member.network)
  const short = shortOf(model, member)
  return short.startsWith(network) ? short : `${network} ${short}`
}

/** "B on Telegram", with which account of B's it is where there are two. */
export const memberLabel = (model: Model, member: Member): string =>
  t('{member} on {network}', {
    member: member.name,
    network: whereOf(model, member),
  })

/** The photos of an account seen from two of one's own are one. */
export const eachOnce = (
  members: ReadonlyArray<Member>,
): ReadonlyArray<Member> =>
  members.filter(
    (member, at) =>
      !members.slice(0, at).some(before => isSamePerson(before, member)),
  )

type Telling = {
  /** '' where the network's name says it. */
  readonly label: string
  /** The own account, where another one has a chat with the same one. */
  readonly own: string
}

const tellings = kept((people: Model['addressBook']['book']['people']) => {
  const found = new Map<string, Telling>()
  for (const { members } of people) {
    const labels = labelsIn(members)
    members.forEach((member, index) => {
      const { label = '', twice = false } = labels[index] ?? {}
      const chat = member.chat ?? ''
      const telling = {
        label: label === networkLabel(member.network) ? '' : label,
        own: twice ? member.account : '',
      }
      if (chat !== '' && (telling.label !== '' || telling.own !== '')) {
        found.set(chat, telling)
      }
    })
  }
  return found
})

/**
 * Which of a contact's accounts a chat is with, where the contact has two on
 * the network: every one of these chats has the contact's name.
 */
export const tellingChat = (
  model: Pick<Model, 'addressBook'>,
  chatId: string,
): string | undefined =>
  tellings(model.addressBook.book.people).get(chatId)?.label || undefined

/**
 * What tells a contact's row in the chat list from their others there: with
 * which account of theirs it is, or, of two with the same one, as whom.
 */
export const tellingRow = (
  model: Pick<Model, 'accounts' | 'addressBook'>,
  chatId: string,
): string | undefined => {
  const telling = tellings(model.addressBook.book.people).get(chatId)
  return telling === undefined
    ? undefined
    : (telling.own === '' ? '' : asOwn(model, { account: telling.own })) ||
        telling.label ||
        undefined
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

/** A label that may be cut, never at its end (`inTwo`). */
export const cutLabel = (label: string, h: H, className = '') => {
  const [start, end] = inTwo(label)
  return h.span
    .class(`inline-flex min-w-0 max-w-full ${className}`)
    .children(
      h.span
        .class('min-w-0 overflow-hidden text-ellipsis whitespace-pre')
        .children(...emojiText(start, h)),
      end === '' ? null : h.span.class('shrink-0 whitespace-pre').children(end),
    )
}
