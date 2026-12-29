/**
 * The person's contacts and the people they joined across networks
 * (docs/plans/people.md): what the shell keeps of them (crates/share's
 * `people`, as `Book`), the page's own state, its messages, and the pure
 * rules of the chat list's "One row per person". Schemas and pure
 * functions only; the views, updates and Commands are in `addressBookView.ts`,
 * the calls in `addressBookCalls.ts`.
 */
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { UiSchema } from 'effect/ui'

import { StoredFace } from './chatFace'
import { Network } from './networks'
import { Contact } from './places'
import { t, tCount } from './words'

/** A contact as the app keeps it. */
export const Card = Schema.Struct({
  name: Schema.String,
  phones: Schema.optional(Schema.Array(Schema.String)),
  emails: Schema.optional(Schema.Array(Schema.String)),
  // Of the phone's own: by what Android finds it again (PhoneContacts.kt).
  key: Schema.optional(Schema.String),
  contact: Schema.optional(Schema.Number),
})
export type Card = typeof Card.Type

/** `from` and `to`: changed; `to` alone: added; `from` alone: taken off. */
const ValueChange = Schema.Struct({
  from: Schema.optional(Schema.String),
  to: Schema.optional(Schema.String),
})
export type ValueChange = typeof ValueChange.Type

/** What of a phone's contact changed, and only that; `key` '': a new one. */
export const PhoneChange = Schema.Struct({
  key: Schema.String,
  name: Schema.optional(Schema.String),
  phones: Schema.optional(Schema.Array(ValueChange)),
  emails: Schema.optional(Schema.Array(ValueChange)),
})
export type PhoneChange = typeof PhoneChange.Type

/** What became of it (docs/plans/contacts.md, "Writing to the phone"). */
export const PhoneSaved = Schema.Struct({
  id: Schema.String,
  state: Schema.Literals(['saved', 'notAllowed', 'gone', 'failed']),
  key: Schema.optional(Schema.String),
})
export type PhoneSaved = typeof PhoneSaved.Type

export const Source = Schema.Literals(['phone', 'account', 'file'])
export type Source = typeof Source.Type

const Kept = Schema.Struct({
  name: Schema.String,
  phones: Schema.optional(Schema.Array(Schema.String)),
  emails: Schema.optional(Schema.Array(Schema.String)),
  source: Source,
  // Of source 'account': whose phone it is from.
  account: Schema.optional(Schema.String),
})
export type Kept = typeof Kept.Type

/** An account of a network. */
export const Place = Schema.Struct({
  network: Schema.String,
  account: Schema.String,
})
export type Place = typeof Place.Type

/** Someone a network found among the contacts (crates/core's `Person`). */
const FoundPerson = Schema.Struct({
  user: Schema.String,
  name: Schema.String,
  username: Schema.optional(Schema.String),
  phones: Schema.optional(Schema.Array(Schema.String)),
  emails: Schema.optional(Schema.Array(Schema.String)),
  chatId: Schema.optional(Schema.String),
})

export const ContactMatch = Schema.Struct({
  // The number or address it was found by.
  by: Schema.String,
  person: FoundPerson,
})
export type ContactMatch = typeof ContactMatch.Type

const Matched = Schema.Struct({
  network: Schema.String,
  account: Schema.String,
  found: Schema.Array(ContactMatch),
  error: Schema.optional(Schema.String),
  when: Schema.Number,
})
export type Matched = typeof Matched.Type

/** Someone on one account: a private chat, or a person a network found. */
export const Member = Schema.Struct({
  network: Schema.String,
  account: Schema.String,
  chat: Schema.optional(Schema.String),
  user: Schema.optional(Schema.String),
  name: Schema.String,
  username: Schema.optional(Schema.String),
  phones: Schema.optional(Schema.Array(Schema.String)),
  emails: Schema.optional(Schema.Array(Schema.String)),
})
export type Member = typeof Member.Type

/** One someone on several accounts, joined by the person. */
export const Joined = Schema.Struct({
  id: Schema.String,
  name: Schema.String,
  members: Schema.Array(Member),
})
export type Joined = typeof Joined.Type

export const Suggestion = Schema.Struct({
  key: Schema.String,
  reason: Schema.Literals(['phone', 'email', 'name']),
  name: Schema.String,
  members: Schema.Array(Member),
})
export type Suggestion = typeof Suggestion.Type

/** What every `people_*` command answers. */
export const Book = Schema.Struct({
  contacts: Schema.Array(Kept),
  matching: Schema.Array(Place),
  // The accounts whose phone's contacts are kept here.
  books: Schema.optional(Schema.Array(Place)),
  matches: Schema.Array(Matched),
  people: Schema.Array(Joined),
  suggestions: Schema.Array(Suggestion),
  // How many contacts a file added.
  added: Schema.optional(Schema.Number),
})
export type Book = typeof Book.Type

export const emptyBook: Book = {
  contacts: [],
  matching: [],
  matches: [],
  people: [],
  suggestions: [],
}

/** What is asked of the shell: one of crates/share's `people_*`. */
export const PeopleRequest = UiSchema.TaggedEnum({
  Book: {},
  Import: { text: Schema.String },
  Phone: { cards: Schema.Array(Card) },
  // One source's contacts, or all.
  Forget: { source: Schema.optional(Source) },
  Matching: {
    network: Schema.String,
    account: Schema.String,
    on: Schema.Boolean,
  },
  // The contacts of an account's phone: as they are now, or none of them.
  Account: {
    network: Schema.String,
    account: Schema.String,
    on: Schema.Boolean,
  },
  Join: { members: Schema.Array(Member) },
  // A whole person, or one member of them.
  Split: { person: Schema.String, member: Schema.optional(Member) },
  Dismiss: { key: Schema.String },
})
export type PeopleRequest = typeof PeopleRequest.Type

/** The phone's address book: never asked, being asked, read, or refused. */
export const PhoneBook = Schema.Literals(['Off', 'Asking', 'On', 'Refused'])
export type PhoneBook = typeof PhoneBook.Type

export const AddressBookState = Schema.Struct({
  book: Book,
  // The book was read once since the page started.
  loaded: Schema.Boolean,
  // The Contacts panel.
  open: Schema.Boolean,
  // A request is on its way.
  busy: Schema.Boolean,
  error: Schema.String,
  // What the last import did, in words.
  notice: Schema.String,
  phone: PhoneBook,
  // A filter typed in the Contacts panel.
  query: Schema.String,
  // Each account's own contact list, as its network last said it
  // (knownPeople.ts).
  known: Schema.Record(Schema.String, Schema.Array(Contact)),
})
export type AddressBookState = typeof AddressBookState.Type

export const initialAddressBook: AddressBookState = {
  book: emptyBook,
  loaded: false,
  open: false,
  busy: false,
  error: '',
  notice: '',
  phone: 'Off',
  query: '',
  known: {},
}

export const addressBookMessages = {
  // The Contacts panel, from the main menu.
  ClickedContacts: {},
  ClosedContacts: {},
  UpdatedPeopleQuery: { value: Schema.String },
  AskedPeople: { request: PeopleRequest },
  GotBook: { book: Book, request: PeopleRequest },
  FailedPeople: { error: Schema.String },
  // A .vcf file, read as text.
  ChoseVcfFiles: { files: Schema.Array(Schema.instanceOf(File)) },
  ReadVcf: { text: Schema.String },
  // The phone's address book (the Android app).
  ClickedImportPhone: {},
  GotPhoneContacts: {
    allowed: Schema.Boolean,
    cards: Schema.optional(Schema.Array(Card)),
  },
  ClickedForgetContacts: { source: Schema.optional(Source) },
  ToggledMatching: { network: Schema.String, account: Schema.String },
  ToggledAccountBook: { network: Schema.String, account: Schema.String },
  ClickedJoinPeople: { key: Schema.String },
  ClickedNotSame: { key: Schema.String },
  ClickedSplit: { person: Schema.String },
  ClickedTakeOut: { person: Schema.String, member: Member },
  // Someone on an account: their chat, made where there is none yet.
  ClickedMember: { member: Member },
  FoundMemberChat: { face: StoredFace },
  // Whom an account's network knows, and one of them, who has no chat here.
  LoadedKnown: { accountId: Schema.String, contacts: Schema.Array(Contact) },
  ClickedKnown: { accountId: Schema.String, contact: Contact },
  ToggledOnePerPerson: {},
}

// Rules

/** Whether an account's network is asked which contacts it has. */
export const isMatching = (book: Book, account: string): boolean =>
  book.matching.some(place => place.account === account)

/** Whether the contacts of an account's phone are kept here. */
export const hasBook = (book: Book, account: string): boolean =>
  book.books?.some(place => place.account === account) === true

/** What an account's network found, and why it could not be asked. */
export const matchedOn = (book: Book, account: string): Matched | undefined =>
  book.matches.find(m => m.account === account)

/** The joined person a chat is with. */
export const personOfChat = (
  people: ReadonlyArray<Joined>,
  chatId: string,
): Joined | undefined =>
  people.find(person => person.members.some(m => m.chat === chatId))

/** A joined person's chats, in the order they were joined. */
export const chatsOf = (person: Joined): ReadonlyArray<string> =>
  person.members.flatMap(m =>
    m.chat === undefined || m.chat === '' ? [] : [m.chat],
  )

/** The other members of the person a chat is with. */
export const othersOf = (
  people: ReadonlyArray<Joined>,
  chatId: string,
): ReadonlyArray<Member> =>
  personOfChat(people, chatId)?.members.filter(m => m.chat !== chatId) ?? []

/**
 * The chat list with one row per joined person: the first of their chats
 * (the newest, in the list's order) stands for them, and their other chats
 * leave the list. Chats of no one joined stay as they are.
 */
export const oneRowEach = <C extends { readonly id: string }>(
  people: ReadonlyArray<Joined>,
  chats: ReadonlyArray<C>,
): ReadonlyArray<C> => {
  if (people.length === 0) {
    return chats
  }
  const seen = new Set<string>()
  return chats.filter(chat => {
    const person = personOfChat(people, chat.id)
    if (person === undefined) {
      return true
    }
    if (seen.has(person.id)) {
      return false
    }
    seen.add(person.id)
    return true
  })
}

/**
 * The face a person's row shows: the newest chat's, with every chat's
 * unread messages added up; muted only when all are, marked unread when
 * any is. None for a chat of no one joined, or one whose other chats are
 * not listed.
 */
export const rowFace = <
  F extends {
    readonly unread: number
    readonly unreadAtLeast?: boolean | undefined
    readonly muted?: boolean | undefined
    readonly markedUnread?: boolean | undefined
    readonly mentions?: number | undefined
  },
>(
  people: ReadonlyArray<Joined>,
  chatId: string,
  faceOf: (chatId: string) => F | undefined,
): Option.Option<F> => {
  const person = personOfChat(people, chatId)
  const face = faceOf(chatId)
  if (person === undefined || face === undefined) {
    return Option.none()
  }
  const faces = chatsOf(person).flatMap(id => {
    const one = faceOf(id)
    return one === undefined ? [] : [one]
  })
  if (faces.length < 2) {
    return Option.none()
  }
  return Option.some({
    ...face,
    unread: faces.reduce((sum, one) => sum + one.unread, 0),
    unreadAtLeast: faces.some(
      one => one.unread > 0 && one.unreadAtLeast === true,
    ),
    muted: faces.every(one => one.muted === true),
    markedUnread: faces.some(one => one.markedUnread === true),
    mentions: faces.reduce((sum, one) => sum + (one.mentions ?? 0), 0),
  })
}

/** Whether two chats are one row: the same, or one joined person's. */
export const sameRow = (
  people: ReadonlyArray<Joined>,
  rowChat: string,
  chatId: string,
): boolean => {
  if (rowChat === chatId) {
    return true
  }
  const person = personOfChat(people, rowChat)
  return person !== undefined && chatsOf(person).includes(chatId)
}

/** A contact's numbers and addresses, for a line under its name. */
export const cardDetails = (card: {
  readonly phones?: ReadonlyArray<string> | undefined
  readonly emails?: ReadonlyArray<string> | undefined
}): string => [...(card.phones ?? []), ...(card.emails ?? [])].join(', ')

/** The networks' finds of a contact, by any of its numbers. */
export const foundFor = (
  book: Book,
  card: { readonly phones?: ReadonlyArray<string> | undefined },
): ReadonlyArray<{ readonly place: Matched; readonly match: ContactMatch }> =>
  book.matches.flatMap(place =>
    place.found
      .filter(match => (card.phones ?? []).includes(match.by))
      .map(match => ({ place, match })),
  )

/** A member as the network found them. */
export const memberOf = (place: Matched, match: ContactMatch): Member => ({
  network: place.network,
  account: place.account,
  name: match.person.name,
  user: match.person.user,
  ...(match.person.chatId === undefined ? {} : { chat: match.person.chatId }),
  ...(match.person.username === undefined
    ? {}
    : { username: match.person.username }),
})

/** Whether a network's name is one the page knows. */
export const knownNetwork = Schema.is(Network)

/** "3 contacts added", "No new contacts". */
export const addedText = (added: number): string =>
  added === 0
    ? t('No new contacts: they were all here already')
    : tCount(added, '{count} contact added', '{count} contacts added')

/** Whether a member's chat is one of the page's. */
export const memberKey = (member: Member): string =>
  `${member.account}\u0000${member.chat ?? ''}\u0000${member.user ?? ''}`
