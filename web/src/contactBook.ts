/**
 * Who is in Contacts (docs/plans/contacts.md): everyone once, A to Z. The
 * people kept here, the contacts of the phone and of files, whoever there is
 * a private chat with, and whom the networks' own lists have. Not listed: a
 * bot, the owner, a chat with oneself.
 *
 * Also what each chat is called: a contact's name goes before the network's
 * (`withNames`), and a search finds both. Pure functions, each worked out
 * again only when what it is of has changed.
 */
import { ownLabel } from './accountLabels'
import {
  type AddressBookState,
  type Book,
  type Joined,
  type Kept,
  type Member,
  type Own,
  type Suggestion,
  type Whom,
  isMe,
  photoKey,
} from './addressBookState'
import { type StoredFace, facesById } from './chatFace'
import { shownAccounts } from './duplicates'
import type { Model } from './main'
import { accountOfChat } from './networks'
import { ownChats } from './oneIndex'
import type { Contact } from './places'
import { locale } from './words'

/** What everything here is worked out from. */
export type Known = Pick<
  Model,
  'accounts' | 'addressBook' | 'chatInfos' | 'connection' | 'faces' | 'people'
>
type Account = Model['accounts'][number]

/** Remembers the last answers, by what they were worked out from. */
export const kept = <Of extends ReadonlyArray<unknown>, A>(
  work: (...of: Of) => A,
  most = 2,
): ((...of: Of) => A) => {
  let last: ReadonlyArray<{ readonly of: Of; readonly answer: A }> = []
  return (...of) => {
    const known = last.find(one =>
      one.of.every((value, index) => value === of[index]),
    )
    if (known !== undefined) {
      return known.answer
    }
    const answer = work(...of)
    last = [{ of, answer }, ...last.slice(0, most - 1)]
    return answer
  }
}

/** `user:42` in one place is `42` in another. */
const bare = (id: string): string => id.replace(/^user:/u, '')

/** A chat's id without its account: on most networks the other's own. */
const peerOf = (account: string, chat: string): string =>
  chat.startsWith(`${account}:`) ? chat.slice(account.length + 1) : chat

/**
 * What someone is known by on their account, as `Member::ids` in
 * crates/share says it: two members with one id in common are one.
 */
export const idsOf = (
  member: Pick<Member, 'network' | 'account' | 'chat' | 'user'>,
): ReadonlyArray<string> => {
  const local = member.network === 'googlemessages'
  const peer = peerOf(member.account, member.chat ?? '')
  const user = bare(member.user ?? '')
  return [
    ...(peer === '' ? [] : [`${local ? 'chat ' : ''}${peer}`]),
    ...(user === '' ? [] : [`${local ? 'user ' : ''}${user}`]),
  ].map(id => `${member.network}\u0000${member.account}\u0000${id}`)
}

/**
 * The id of somebody a network lists by a number alone: it says who they are
 * when their chat is asked for (`contactOf`).
 */
const BY_NUMBER = 'phone:'

/** Whom to ask the network for, where it knows them by a number alone. */
export const contactOf = (member: Member): Contact | undefined =>
  (member.user ?? '').startsWith(BY_NUMBER)
    ? { name: member.name, phones: member.phones ?? [] }
    : undefined

const isBot = (faces: ReadonlyMap<string, StoredFace>, chat: string): boolean =>
  faces.get(chat)?.bot === true

/** The bots among the chats: what of the faces decides who is listed. */
const botsOf = kept((faces: Model['faces']): string => {
  const found: Array<string> = []
  for (const face of faces) {
    if (face.bot === true) {
      found.push(face.id)
    }
  }
  return found.join('\u0000')
})

const nameKey = (name: string): string => name.trim().toLowerCase()

/** How often each name is there. */
const countNames = (names: ReadonlyArray<string>): Map<string, number> => {
  const count = new Map<string, number>()
  for (const name of names) {
    count.set(name, (count.get(name) ?? 0) + 1)
  }
  return count
}

/**
 * An account's people: its private chats, and its network's own contacts. A
 * contact with a chat is one with it, by the id where the network gives the
 * same one, else by a name that only the two of them have.
 */
const membersOf = (
  account: Account,
  bots: ReadonlySet<string>,
  contacts: ReadonlyArray<Contact>,
  ofChat: Model['people']['ofChat'],
  infos: Model['chatInfos'],
): ReadonlyArray<Member> => {
  const { id, network } = account
  const chats = account.chats.filter(
    ({ id: chat, kind }) => kind === 'Dialog' && !bots.has(chat),
  )
  const peers = new Map(
    chats.map((chat, index) => [peerOf(id, chat.id), index] as const),
  )
  const names = countNames(chats.map(chat => nameKey(chat.title)))
  const contactNames = countNames(contacts.map(({ name }) => nameKey(name)))
  const byName = new Map(
    chats.map((chat, index) => [nameKey(chat.title), index] as const),
  )
  const sameIds = contacts.some(({ user }) => peers.has(bare(user ?? '')))
  const theirs = new Map<number, Contact>()
  const others: Array<Contact> = []
  for (const contact of contacts) {
    const user = bare(contact.user ?? '')
    const name = nameKey(contact.name)
    const alone =
      (names.get(name) ?? 0) === 1 && (contactNames.get(name) ?? 0) === 1
    const at =
      (user === '' ? undefined : peers.get(user)) ??
      (alone && !(sameIds && user !== '') ? byName.get(name) : undefined)
    if (at !== undefined && !theirs.has(at)) {
      theirs.set(at, contact)
    } else if (contact.name.trim() !== '') {
      others.push(contact)
    }
  }
  return [
    ...chats.map((chat, index): Member => {
      const person = ofChat[chat.id]
      const contact = theirs.get(index)
      const info = infos[chat.id]
      const user = person?.user ?? contact?.user ?? ''
      const username = person?.username ?? info?.username ?? ''
      const phones = [
        ...new Set([
          ...(person?.phones ?? []),
          ...(contact?.phones ?? []),
          ...((info?.phone ?? '') === '' ? [] : [phoneOf(info?.phone ?? '')]),
        ]),
      ]
      return {
        network,
        account: id,
        chat: chat.id,
        name: chat.title,
        ...(user === '' ? {} : { user }),
        ...(username === '' ? {} : { username }),
        ...(phones.length === 0 ? {} : { phones }),
      }
    }),
    ...others.flatMap((contact): ReadonlyArray<Member> => {
      const phones = contact.phones ?? []
      const user =
        (contact.user ?? '') !== ''
          ? contact.user
          : phones[0] === undefined
            ? undefined
            : `${BY_NUMBER}${phones[0].replace(/\D/gu, '')}`
      return user === undefined
        ? []
        : [
            {
              network,
              account: id,
              user,
              name: contact.name,
              ...(phones.length === 0 ? {} : { phones }),
            },
          ]
    }),
  ]
}

/** Telegram gives the digits alone. */
const phoneOf = (phone: string): string =>
  /^\d{7,}$/u.test(phone) ? `+${phone}` : phone

const members = kept(
  (
    accounts: Model['accounts'],
    bots: string,
    known: AddressBookState['known'],
    ofChat: Model['people']['ofChat'],
    infos: Model['chatInfos'],
  ): ReadonlyArray<Member> => {
    const themselves = new Set(bots.split('\u0000'))
    // The owner, seen from another account of theirs, is nobody to list.
    const own = new Set(
      accounts.flatMap(({ network, user }) =>
        (user ?? '') === '' ? [] : [`${network}\u0000${bare(user ?? '')}`],
      ),
    )
    const isOwn = (member: Member): boolean =>
      idsOf(member).some(id => {
        const [network, , peer] = id.split('\u0000')
        return own.has(`${network}\u0000${peer}`)
      })
    return accounts
      .flatMap(account =>
        membersOf(account, themselves, known[account.id] ?? [], ofChat, infos),
      )
      .filter(member => !isOwn(member))
  },
)

/** The accounts by the networks' own names of their chats, none twice. */
const rawAccounts = kept(
  (
    accounts: Model['accounts'],
    connection: Model['connection'],
  ): Model['accounts'] =>
    shownAccounts({
      accounts: asNamed.get(accounts) ?? accounts,
      connection,
    }),
)

/** The accounts logged in here, for the shell. */
export const ownAccounts = kept(
  (accounts: Model['accounts']): ReadonlyArray<Own> =>
    accounts.flatMap(({ network, user, reach }) =>
      (user ?? '') === '' && (reach?.numbers ?? []).length === 0
        ? []
        : [{ network, user: user ?? '', numbers: reach?.numbers ?? [] }],
    ),
)

/** Everyone on every account: what the shell connects and suggests from. */
export const everyMember = (model: Known): ReadonlyArray<Member> =>
  members(
    rawAccounts(model.accounts, model.connection),
    botsOf(model.faces),
    model.addressBook.known,
    model.people.ofChat,
    model.chatInfos,
  )

const sorted = kept((everyone: ReadonlyArray<Member>, language: string) => {
  const collator = new Intl.Collator(language, { sensitivity: 'base' })
  return [...everyone].sort((a, b) => collator.compare(a.name, b.name))
})

/** The same, A to Z. */
export const membersByName = (model: Known): ReadonlyArray<Member> =>
  sorted(everyMember(model), locale())

const keys = new WeakMap<ReadonlyArray<Member>, string>()

/** Another once somebody came, went, or has another number: then the shell
 *  is asked again who is who. */
export const membersKey = (model: Known): string => {
  const everyone = everyMember(model)
  const known = keys.get(everyone)
  if (known !== undefined) {
    return known
  }
  let hash = 0
  for (const member of everyone) {
    for (const part of [
      ...idsOf(member),
      member.name,
      ...(member.phones ?? []),
      ...(member.emails ?? []),
    ]) {
      for (let at = 0; at < part.length; at += 1) {
        hash = (Math.imul(hash, 31) + part.charCodeAt(at)) | 0
      }
    }
  }
  const key = `${everyone.length} ${hash}`
  keys.set(everyone, key)
  return key
}

/** Where a number or an address of somebody is from. */
export type Value = {
  readonly value: string
  readonly from: 'here' | 'phone' | 'account' | 'file' | Member
}

/** One line of the list, and what its page shows. */
export type Entry = {
  readonly key: string
  readonly whom: Whom
  readonly name: string
  /** The letter it is under. */
  readonly letter: string
  /** What a search looks in: every name of theirs, in small letters. */
  readonly words: string
  readonly members: ReadonlyArray<Member>
  readonly cards: ReadonlyArray<Kept>
  readonly person?: Joined
  readonly phones: ReadonlyArray<Value>
  readonly emails: ReadonlyArray<Value>
}

const digits = (text: string): string => text.replace(/\D/gu, '')

/** Whether both are written for one number, or are one address. */
export const sameValue = (a: string, b: string): boolean => {
  if (a.trim().toLowerCase() === b.trim().toLowerCase()) {
    return true
  }
  if (a.includes('@') || b.includes('@')) {
    return false
  }
  const [one = '', other = ''] = [a, b]
    .map(text => digits(text).replace(/^0+/u, ''))
    .sort((x, y) => x.length - y.length)
  return (
    one.length >= 6 &&
    (one === other || (one.length >= 9 && other.endsWith(one)))
  )
}

const eachOnce = (values: ReadonlyArray<Value>): ReadonlyArray<Value> => {
  const out: Array<Value> = []
  for (const one of values) {
    if (!out.some(({ value }) => sameValue(value, one.value))) {
      out.push(one)
    }
  }
  return out
}

const valuesOf = (
  list: 'phones' | 'emails',
  person: Joined | undefined,
  cards: ReadonlyArray<Kept>,
  theirs: ReadonlyArray<Member>,
): ReadonlyArray<Value> => {
  const hidden = person?.hidden ?? []
  return eachOnce([
    ...(person?.[list] ?? []).map((value): Value => ({ value, from: 'here' })),
    ...cards.flatMap(card =>
      (card[list] ?? [])
        .filter(value => !hidden.includes(value))
        .map((value): Value => ({ value, from: card.source })),
    ),
    ...theirs.flatMap(member =>
      (member[list] ?? [])
        // What was taken off stays off, also where a network says it.
        .filter(value => !hidden.some(gone => sameValue(gone, value)))
        .map((value): Value => ({ value, from: member })),
    ),
  ])
}

const NO_LETTER = '#'

const letterOf = (name: string): string => {
  const first = [...name.normalize('NFC')][0] ?? ''
  return /\p{L}/u.test(first) ? first.toLocaleUpperCase(locale()) : NO_LETTER
}

const entry = (
  key: string,
  whom: Whom,
  name: string,
  theirs: ReadonlyArray<Member>,
  cards: ReadonlyArray<Kept>,
  person?: Joined,
): Entry => {
  const phones = valuesOf('phones', person, cards, theirs)
  const emails = valuesOf('emails', person, cards, theirs)
  const shown =
    name.trim() || (phones[0]?.value ?? emails[0]?.value ?? '').trim()
  return {
    key,
    whom,
    name: shown,
    letter: letterOf(shown),
    words: [
      shown,
      ...cards.map(card => card.name),
      ...theirs.flatMap(({ name: called, username }) => [
        called,
        username ?? '',
      ]),
      ...emails.map(({ value }) => value),
    ]
      .join('\n')
      .toLowerCase(),
    members: theirs,
    cards,
    ...(person === undefined ? {} : { person }),
    phones,
    emails,
  }
}

const entries = kept(
  (
    book: Book,
    everyone: ReadonlyArray<Member>,
    accounts: Model['accounts'],
    // The letters and the order are the language's.
    language: string,
  ): ReadonlyArray<Entry> => {
    const here = new Set(accounts.map(({ id }) => id))
    const now = new Map(
      everyone.flatMap(member =>
        idsOf(member).map(id => [id, member] as const),
      ),
    )
    // Whom a network listed by a number alone, once they have a chat.
    const byNumber = new Map(
      everyone.flatMap(member =>
        (member.phones ?? []).map(
          phone => [`${member.account} ${digits(phone)}`, member] as const,
        ),
      ),
    )
    const liveOf = (member: Member): Member | undefined =>
      idsOf(member)
        .map(id => now.get(id))
        .find(found => found !== undefined) ??
      (contactOf(member) === undefined
        ? undefined
        : byNumber.get(
            `${member.account} ${(member.user ?? '').slice(BY_NUMBER.length)}`,
          ))
    const cards = new Map(book.contacts.map(card => [card.id, card] as const))
    // One's own are on one's own card (myCard.ts).
    const takenCards = new Set<string>(book.me?.cards ?? [])
    const taken = new Set<string>()
    const all: Array<Entry> = []
    for (const person of book.people) {
      // As the page knows them now; those of an account that is not here
      // wait for it.
      const theirs = person.members
        .filter(({ account }) => here.has(account))
        .map((member): Member => {
          const live = liveOf(member)
          return live === undefined
            ? member
            : {
                ...member,
                ...live,
                ...(member.by === undefined ? {} : { by: member.by }),
              }
        })
        .filter(
          (member, index, all) =>
            all.findIndex(other => idsOf(other)[0] === idsOf(member)[0]) ===
            index,
        )
      const own = (person.cards ?? []).flatMap(id => cards.get(id) ?? [])
      theirs.flatMap(idsOf).forEach(id => taken.add(id))
      own.forEach(({ id }) => takenCards.add(id))
      const given =
        (person.ownName ?? '') !== '' ||
        (person.note ?? '') !== '' ||
        (person.phones ?? []).length + (person.emails ?? []).length > 0
      if (theirs.length + own.length > 0 || given) {
        all.push(
          entry(
            `p:${person.id}`,
            { person: person.id },
            person.name,
            theirs,
            own,
            person,
          ),
        )
      }
    }
    for (const card of book.contacts) {
      if (!takenCards.has(card.id)) {
        all.push(
          entry(`c:${card.id}`, { card: card.id }, card.name, [], [card]),
        )
      }
    }
    for (const member of everyone) {
      const ids = idsOf(member)
      if (!ids.some(id => taken.has(id))) {
        ids.forEach(id => taken.add(id))
        all.push(
          entry(`m:${ids[0] ?? ''}`, { member }, member.name, [member], []),
        )
      }
    }
    const collator = new Intl.Collator(language, { sensitivity: 'base' })
    const last = (one: Entry): number => (one.letter === NO_LETTER ? 1 : 0)
    return all
      .filter(({ name }) => name !== '')
      .sort((a, b) => last(a) - last(b) || collator.compare(a.name, b.name))
  },
)

/** Everyone in Contacts, A to Z. */
export const contactList = (model: Known): ReadonlyArray<Entry> =>
  entries(
    model.addressBook.book,
    everyMember(model),
    rawAccounts(model.accounts, model.connection),
    locale(),
  )

const indexed = kept((list: ReadonlyArray<Entry>) => {
  const person = new Map<string, Entry>()
  const card = new Map<string, Entry>()
  const member = new Map<string, Entry>()
  for (const one of list) {
    if (one.person !== undefined) {
      person.set(one.person.id, one)
    }
    one.cards.forEach(({ id }) => card.set(id, one))
    one.members.flatMap(idsOf).forEach(id => member.set(id, one))
  }
  return { person, card, member }
})

/** Whoever `whom` is now: a chat may have become a person's meanwhile. */
export const entryOf = (model: Known, whom: Whom): Entry | undefined => {
  const { person, card, member } = indexed(contactList(model))
  return (
    person.get(whom.person ?? '') ??
    card.get(whom.card ?? '') ??
    (whom.member === undefined
      ? undefined
      : idsOf(whom.member)
          .map(id => member.get(id))
          .find(found => found !== undefined))
  )
}

/** The private note on somebody, or on oneself. */
export const noteOf = (model: Known, whom: Whom): string =>
  (isMe(whom)
    ? model.addressBook.book.me?.note
    : entryOf(model, whom)?.person?.note) ?? ''

/** By everything known of them, so that they are found after any change. */
export const whomOf = (one: Entry): Whom => ({
  ...one.whom,
  ...(one.cards[0] === undefined ? {} : { card: one.cards[0].id }),
  ...(one.members[0] === undefined ? {} : { member: one.members[0] }),
})

/** The one somebody on an account is; none for a bot or oneself. */
export const entryOfMember = (
  model: Known,
  member: Pick<Member, 'network' | 'account' | 'chat' | 'user'>,
): Entry | undefined => {
  const { member: byId } = indexed(contactList(model))
  return idsOf(member)
    .map(id => byId.get(id))
    .find(found => found !== undefined)
}

/** The one a private chat is with; none for a group, a bot or oneself. */
export const entryOfChat = (
  model: Known,
  chatId: string,
): Entry | undefined => {
  const account = model.accounts.find(({ chats }) =>
    chats.some(({ id }) => id === chatId),
  )
  return account === undefined
    ? undefined
    : entryOfMember(model, {
        network: account.network,
        account: account.id,
        chat: chatId,
      })
}

/** Whether they are what is searched for: a name, a username, an address,
 *  or a number however it is written. */
export const isFound = (one: Entry, query: string): boolean => {
  const needle = query.trim().toLowerCase()
  if (needle === '') {
    return true
  }
  const number = /^[\d\s()+.-]+$/u.test(needle) ? digits(needle) : ''
  return (
    needle
      .replace(/^@/u, '')
      .split(/\s+/u)
      .every(word => one.words.includes(word)) ||
    (number.length > 1 &&
      one.phones.some(({ value }) => digits(value).includes(number)))
  )
}

/** The same for somebody on one account. */
export const isMemberFound = (member: Member, query: string): boolean => {
  const needle = query.trim().toLowerCase().replace(/^@/u, '')
  const number = /^[\d\s()+.-]+$/u.test(needle) ? digits(needle) : ''
  const words = `${member.name}\n${member.username ?? ''}`.toLowerCase()
  return (
    needle.split(/\s+/u).every(word => words.includes(word)) ||
    (number.length > 1 &&
      (member.phones ?? []).some(phone => digits(phone).includes(number)))
  )
}

const wordsOf = (name: string): ReadonlyArray<string> =>
  name
    .normalize('NFD')
    .replace(/\p{M}/gu, '')
    .toLowerCase()
    .split(/[^\p{L}\p{N}]+/u)
    .filter(word => word.length > 1)

/** How much alike two names are: 0 for not, more for more words alike. */
export const likeness = (a: string, b: string): number => {
  const others = wordsOf(b)
  return wordsOf(a).reduce(
    (sum, word) =>
      sum +
      (others.includes(word)
        ? 2
        : word.length > 3 &&
            others.some(
              other =>
                other.length > 3 &&
                (other.startsWith(word) || word.startsWith(other)),
            )
          ? 1
          : 0),
    0,
  )
}

/** The list with a letter over the first of each. */
export type Row =
  | { readonly _tag: 'Letter'; readonly letter: string }
  | { readonly _tag: 'Entry'; readonly entry: Entry }

const rowsOf = kept(
  (
    list: ReadonlyArray<Entry>,
    query: string,
    network: string,
  ): ReadonlyArray<Row> => {
    const rows: Array<Row> = []
    let letter = ''
    for (const one of list) {
      if (
        (network === '' ||
          one.members.some(member => member.network === network)) &&
        isFound(one, query)
      ) {
        if (one.letter !== letter && query.trim() === '') {
          letter = one.letter
          rows.push({ _tag: 'Letter', letter })
        }
        rows.push({ _tag: 'Entry', entry: one })
      }
    }
    return rows
  },
)

export const contactRows = (model: Known): ReadonlyArray<Row> =>
  rowsOf(contactList(model), model.addressBook.query, model.addressBook.network)

/** The networks somebody in the list is on, in the accounts' order. */
export const listedNetworks = kept(
  (
    list: ReadonlyArray<Entry>,
    accounts: Model['accounts'],
  ): ReadonlyArray<Account['network']> => {
    const used = new Set(
      list.flatMap(one => one.members.map(({ network }) => network)),
    )
    return [...new Set(accounts.map(({ network }) => network))].filter(
      network => used.has(network),
    )
  },
)

/** Whose photo stands for them: the chosen one, else the first there is. */
export const photoMember = (
  one: Entry,
  faces: ReadonlyArray<StoredFace>,
): Member | undefined => {
  const byId = facesById(faces)
  const has = (member: Member): boolean => {
    const face = byId.get(member.chat ?? '')
    return face?.photo !== undefined || face?.mini !== undefined
  }
  const chosen = one.person?.photo ?? ''
  return (
    one.members.find(
      member => chosen !== '' && photoKey(member) === chosen && has(member),
    ) ?? one.members.find(has)
  )
}

/** The member written with last: whom Message writes to. */
export const latestMember = (
  one: Entry,
  faces: ReadonlyArray<StoredFace>,
): Member | undefined => {
  const byId = facesById(faces)
  const when = (member: Member): number =>
    byId.get(member.chat ?? '')?.date ?? -1
  return one.members.reduce<Member | undefined>(
    (best, member) =>
      best === undefined || when(member) > when(best) ? member : best,
    undefined,
  )
}

/** Two or more who may be one person, as they are in the list now. */
export type Match = {
  readonly key: string
  readonly reason: Suggestion['reason']
  readonly entries: ReadonlyArray<Entry>
}

const matched = kept(
  (
    suggestions: Book['suggestions'],
    list: ReadonlyArray<Entry>,
  ): ReadonlyArray<Match> => {
    const { person, card, member } = indexed(list)
    return suggestions.flatMap(({ key, reason, ...of }) => {
      const found = [
        ...of.people.map(id => person.get(id)),
        ...of.cards.map(id => card.get(id)),
        ...of.members.flatMap(one => idsOf(one).map(id => member.get(id))),
      ].filter(one => one !== undefined)
      const unique = [...new Set(found)]
      // Somebody left out of the list (a bot, oneself) is no match.
      return unique.length < 2 ? [] : [{ key, reason, entries: unique }]
    })
  },
)

export const matchesOf = (model: Known): ReadonlyArray<Match> =>
  matched(model.addressBook.book.suggestions, contactList(model))

// Names

/** What a contact is called, by their chats and by their ids, and the chat
 *  whose photo was chosen for them, by their others. */
const namesOf = kept((book: Book) => {
  const chats = new Map<string, string>()
  const users = new Map<string, string>()
  const photos = new Map<string, string>()
  for (const person of book.people) {
    const chosen = person.members.find(
      member => (member.chat ?? '') !== '' && photoKey(member) === person.photo,
    )?.chat
    if (chosen !== undefined) {
      for (const { chat = '' } of person.members) {
        if (chat !== '' && chat !== chosen) {
          photos.set(chat, chosen)
        }
      }
    }
    if (person.name !== '') {
      for (const member of person.members) {
        if ((member.chat ?? '') !== '') {
          chats.set(member.chat ?? '', person.name)
        }
        idsOf(member).forEach(id => users.set(id, person.name))
      }
    }
  }
  return { chats, users, photos }
})

type Books = { readonly addressBook: Pick<AddressBookState, 'book'> }

/** Whether anybody is called something by their contact. */
export const namesAnyone = (book: Book): boolean => namesOf(book).users.size > 0

/** A chat's contact's name, where there is one. */
export const contactNameOf = (
  model: Books,
  chatId: string,
): string | undefined => namesOf(model.addressBook.book).chats.get(chatId)

/** What somebody who wrote in a group is called: by a contact's name first. */
export const nameOfSender = (
  model: Books & Pick<Model, 'accounts'>,
  accountId: string | undefined,
  id: string,
  name: string,
): string => {
  const { users } = namesOf(model.addressBook.book)
  if (users.size === 0 || id.startsWith('chat:')) {
    return name
  }
  const account = model.accounts.find(one => one.id === accountId)
  return account === undefined
    ? name
    : (users.get(
        idsOf({ network: account.network, account: account.id, user: id })[0] ??
          '',
      ) ?? name)
}

/**
 * What somebody named in a chat is called. In a private chat the other's own
 * name is known without an id too: not every network's chats are named by
 * their person's.
 */
export const calledIn = (
  model: Books & Pick<Model, 'accounts'>,
  chatId: string,
  id: string,
  name: string,
): string => {
  const known = nameOfSender(
    model,
    accountOfChat(model.accounts, chatId)?.id,
    id,
    name,
  )
  if (known !== name || name === '') {
    return known
  }
  const contact = contactNameOf(model, chatId)
  return contact !== undefined &&
    networkTitle(model, { id: chatId, title: titleOf(model, chatId) }) === name
    ? contact
    : name
}

const titleOf = (model: Pick<Model, 'accounts'>, chatId: string): string =>
  accountOfChat(model.accounts, chatId)?.chats.find(({ id }) => id === chatId)
    ?.title ?? ''

/** Who wrote a message, by their contact's name first; "" for nobody said. */
export const senderIn = (
  model: Books & Pick<Model, 'accounts'>,
  chatId: string,
  sender: { readonly id: string; readonly name: string } | undefined,
): string =>
  sender === undefined || sender.name === ''
    ? ''
    : calledIn(model, chatId, sender.id, sender.name)

/**
 * The chat whose photo stands for a private chat's: where a contact's photo
 * was chosen, that account's; else its own.
 */
export const photoChatOf = (
  model: Books & Pick<Model, 'faces'>,
  chatId: string,
): string => {
  const chosen = namesOf(model.addressBook.book).photos.get(chatId)
  const face =
    chosen === undefined ? undefined : facesById(model.faces).get(chosen)
  return chosen !== undefined &&
    (face?.photo !== undefined || face?.mini !== undefined)
    ? chosen
    : chatId
}

/** The accounts as the networks name their chats, by those `withNames` made. */
const asNamed = new WeakMap<Model['accounts'], Model['accounts']>()

const named = kept(
  (accounts: Model['accounts'], book: Book): Model['accounts'] => {
    const { chats: names } = namesOf(book)
    if (names.size === 0) {
      return accounts
    }
    let changed = false
    const renamed = accounts.map(account => {
      let own = false
      const chats = account.chats.map(chat => {
        const name = chat.kind === 'Dialog' ? names.get(chat.id) : undefined
        if (name === undefined || name === chat.title) {
          return chat
        }
        own = true
        return { ...chat, title: name }
      })
      changed ||= own
      return own ? { ...account, chats } : account
    })
    if (!changed) {
      return accounts
    }
    asNamed.set(renamed, asNamed.get(accounts) ?? accounts)
    return renamed
  },
)

/**
 * The page as it is drawn: every private chat by its contact's name. The
 * Model keeps the networks' own names, which a profile shows
 * (`networkTitle`), and by which the shell is asked.
 */
export const withNames = (model: Model): Model => {
  const accounts = named(
    betweenOwn(model.accounts, ownChats(model)),
    model.addressBook.book,
  )
  return accounts === model.accounts ? model : { ...model, accounts }
}

/** A chat of two own accounts with each other is called by both, the same
 *  whichever of them is looked from. */
const betweenOwn = kept(
  (
    accounts: Model['accounts'],
    own: ReturnType<typeof ownChats>,
  ): Model['accounts'] => {
    if (own.size === 0) {
      return accounts
    }
    const order = accounts.map(({ id }) => id)
    const renamed = accounts.map(account =>
      account.chats.some(chat => own.has(chat.id))
        ? {
            ...account,
            chats: account.chats.map(chat => {
              const side = own.get(chat.id)
              return side === undefined
                ? chat
                : {
                    ...chat,
                    title: [account.id, side.id]
                      .sort((a, b) => order.indexOf(a) - order.indexOf(b))
                      .map(id => ownLabel(accounts, id))
                      .join(' ↔\uFE0E '),
                  }
            }),
          }
        : account,
    )
    asNamed.set(renamed, accounts)
    return renamed
  },
)

/** What the network calls a chat, whatever the page does. */
export const networkTitle = (
  model: Pick<Model, 'accounts'>,
  chat: { readonly id: string; readonly title: string },
): string =>
  (asNamed.get(model.accounts) ?? [])
    .flatMap(({ chats }) => chats)
    .find(({ id }) => id === chat.id)?.title ?? chat.title

const titles = new WeakMap<Model['accounts'], ReadonlyMap<string, string>>()

/** The network's own names, for a search that goes over all of them. */
const networkTitles = (
  accounts: Model['accounts'],
): ReadonlyMap<string, string> => {
  const known = titles.get(accounts)
  if (known !== undefined) {
    return known
  }
  const found = new Map(
    (asNamed.get(accounts) ?? []).flatMap(({ chats }) =>
      chats.map(({ id, title }) => [id, title] as const),
    ),
  )
  titles.set(accounts, found)
  return found
}

/** Whether a chat goes by `needle` (in small letters): by its contact's
 *  name or by the network's. */
export const isTitled = (
  model: Pick<Model, 'accounts'> & Books,
  chat: { readonly id: string; readonly title: string },
  needle: string,
): boolean =>
  [
    chat.title,
    contactNameOf(model, chat.id),
    networkTitles(model.accounts).get(chat.id),
  ].some(name => name?.toLowerCase().includes(needle) === true)

/** Whether a private chat's row is a bot's, for those who ask one chat. */
export const isBotChat = (
  model: Pick<Model, 'faces'>,
  chatId: string,
): boolean => isBot(facesById(model.faces), chatId)
