/**
 * The person's contacts and who is one person across networks
 * (docs/plans/contacts.md): what the shell keeps of them (crates/share's
 * `people`, as `Book`), the page's own state, its messages, and the pure
 * rules of the chat list's "One row per person". Schemas and pure functions
 * only; who is in the list is worked out in `contactBook.ts`, the calls are
 * in `addressBookCalls.ts`, the updates in `addressBookView.ts` and the
 * pages in `contactsPage.ts`.
 */
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { UiSchema } from 'effect/ui'

import { ChatLine, StoredFace } from './chatFace'
import { Network } from './networks'
import { Contact } from './places'
import { NamedChat } from './roomsSchema'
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

export const Kept = Schema.Struct({
  name: Schema.String,
  phones: Schema.optional(Schema.Array(Schema.String)),
  emails: Schema.optional(Schema.Array(Schema.String)),
  source: Source,
  // Of source 'account': whose phone it is from.
  account: Schema.optional(Schema.String),
  // The shell's own id of it, and what the phone knows it by.
  id: Schema.String,
  key: Schema.optional(Schema.String),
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
  // Why the app connected them by itself.
  by: Schema.optional(Schema.Literals(['phone', 'email', 'name', 'username'])),
})
export type Member = typeof Member.Type

/** Someone kept here: what is connected, and what was given to them here. */
export const Joined = Schema.Struct({
  id: Schema.String,
  // The one that shows: the own one, else the contact's, else an account's.
  name: Schema.String,
  ownName: Schema.optional(Schema.String),
  members: Schema.Array(Member),
  // The contacts (`Kept.id`) that are them.
  cards: Schema.optional(Schema.Array(Schema.String)),
  phones: Schema.optional(Schema.Array(Schema.String)),
  emails: Schema.optional(Schema.Array(Schema.String)),
  // Those of the contacts that were taken off here.
  hidden: Schema.optional(Schema.Array(Schema.String)),
  note: Schema.optional(Schema.String),
  // Whose photo shows (`photoKey`).
  photo: Schema.optional(Schema.String),
})
export type Joined = typeof Joined.Type

/** Whom something is about: any one of these finds the person. */
export const Whom = Schema.Struct({
  person: Schema.optional(Schema.String),
  card: Schema.optional(Schema.String),
  member: Schema.optional(Member),
})
export type Whom = typeof Whom.Type

/** The person who uses the app, as a `Whom`. */
export const ME: Whom = { person: 'me' }
export const isMe = (whom: Whom | undefined): boolean =>
  whom?.person === ME.person

/** An account logged in here, as the shell takes it out of the contacts. */
export const Own = Schema.Struct({
  network: Schema.String,
  user: Schema.String,
  numbers: Schema.Array(Schema.String),
})
export type Own = typeof Own.Type

/** One thing that comes off a person: a contact, or an account of theirs. */
export const End = Schema.Struct({
  card: Schema.optional(Schema.String),
  network: Schema.optional(Schema.String),
  account: Schema.optional(Schema.String),
  chat: Schema.optional(Schema.String),
  user: Schema.optional(Schema.String),
})
export type End = typeof End.Type

export const Suggestion = Schema.Struct({
  key: Schema.String,
  reason: Schema.Literals(['phone', 'email', 'name', 'username']),
  name: Schema.String,
  members: Schema.Array(Member),
  cards: Schema.Array(Schema.String),
  people: Schema.Array(Schema.String),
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
  // The person who uses the app: their own name, photo and note, and what a
  // contact that held their accounts had (myCard.ts).
  me: Schema.optional(Joined),
  suggestions: Schema.Array(Suggestion),
  // The last change of who is who can be taken back.
  undo: Schema.optional(Schema.Boolean),
  // How many contacts a file added.
  added: Schema.optional(Schema.Number),
  // The person the request was about.
  person: Schema.optional(Schema.String),
  // The contacts in one file, for another device.
  file: Schema.optional(Schema.String),
})
export type Book = typeof Book.Type

export const emptyBook: Book = {
  contacts: [],
  matching: [],
  matches: [],
  people: [],
  suggestions: [],
}

/** What can be given to someone here; what is left out stays. */
const GIVEN = {
  name: Schema.optional(Schema.String),
  note: Schema.optional(Schema.String),
  photo: Schema.optional(Schema.String),
  phones: Schema.optional(Schema.Array(ValueChange)),
  emails: Schema.optional(Schema.Array(ValueChange)),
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
  Join: { whom: Schema.Array(Whom) },
  // One thing off a person, or everything off each other.
  Split: { person: Schema.String, off: Schema.optional(End) },
  // These are not one person.
  Apart: { whom: Schema.Array(Whom) },
  Add: { ...GIVEN, whom: Schema.Array(Whom) },
  Change: { ...GIVEN, who: Whom },
  // The phone has it now, new or by another key.
  Saved: { who: Whom, cards: Schema.Array(Card) },
  Delete: { who: Whom, phone: Schema.Boolean },
  Undo: {},
  Export: {},
})
export type PeopleRequest = typeof PeopleRequest.Type

/** The phone's address book: never asked, being asked, read, or refused. */
export const PhoneBook = Schema.Literals(['Off', 'Asking', 'On', 'Refused'])
export type PhoneBook = typeof PhoneBook.Type

/** A number or an address being written; `from` is what it was. */
const DraftValue = Schema.Struct({
  key: Schema.Number,
  from: Schema.String,
  to: Schema.String,
  // Taken off: a line that is only empty is still being written.
  off: Schema.optional(Schema.Boolean),
})
export type DraftValue = typeof DraftValue.Type

const ValueList = Schema.Literals(['phones', 'emails'])

/** What is done in the form of a contact. One message has them all: the page
 *  has nearly as many messages as TypeScript can tell apart. */
export const DraftEdit = UiSchema.TaggedEnum({
  Name: { value: Schema.String },
  Value: { list: ValueList, key: Schema.Number, value: Schema.String },
  AddedValue: { list: ValueList },
  RemovedValue: { list: ValueList, key: Schema.Number },
  Photo: { photo: Schema.String },
  ToPhone: {},
})
export type DraftEdit = typeof DraftEdit.Type

/** The form of a contact, new (`who` none) or one that is there. */
export const ContactDraft = Schema.Struct({
  who: Schema.Option(Whom),
  // Whom a new one is: the chat it was made from.
  whom: Schema.Array(Whom),
  name: Schema.String,
  // The name as it was.
  was: Schema.String,
  phones: Schema.Array(DraftValue),
  emails: Schema.Array(DraftValue),
  photo: Schema.String,
  wasPhoto: Schema.String,
  // It goes to the phone's contacts too.
  toPhone: Schema.Boolean,
  // Numbers the lines.
  count: Schema.Number,
})
export type ContactDraft = typeof ContactDraft.Type

/** Looking for whom to connect somebody to. */
export const Connecting = Schema.Struct({
  who: Whom,
  // An account for a contact, or a contact for somebody on an account.
  to: Schema.Literals(['account', 'contact']),
  query: Schema.String,
  // '' for every network.
  network: Schema.String,
})
export type Connecting = typeof Connecting.Type

/** A change on its way to the phone's contacts. */
export const PhoneWrite = Schema.Struct({
  id: Schema.String,
  who: Whom,
  change: PhoneChange,
  // The contact as it is then, for a new one.
  card: Card,
  // The contact here that is the phone's; none for a new one.
  cardId: Schema.optional(Schema.String),
  // Nothing of it: the contact is deleted.
  deletes: Schema.optional(Schema.Boolean),
})
export type PhoneWrite = typeof PhoneWrite.Type

const SharedKind = Schema.Literals(['media', 'files', 'links'])

/** What all chats of somebody have together (contactShared.ts). */
export const SharedOfAll = Schema.Struct({
  tab: SharedKind,
  // By chat; one not asked yet has none.
  chats: Schema.Record(
    Schema.String,
    Schema.Struct({
      lines: Schema.Array(ChatLine),
      next: Schema.optional(Schema.String),
      status: Schema.Literals(['Loading', 'Loaded', 'Failed']),
    }),
  ),
  // The groups in common, by the chat they were asked for.
  groups: Schema.Record(Schema.String, Schema.Array(NamedChat)),
  // All of those show, not the first few.
  allGroups: Schema.Boolean,
})
export type SharedOfAll = typeof SharedOfAll.Type

/** What is done with one's own card (myCard.ts). */
export const MineEvent = UiSchema.TaggedEnum({
  // To copy or share it as text, or to send it as a contact card.
  Opened: { as: Schema.Literals(['Text', 'Card']) },
  Closed: {},
  // One value goes in it, or stays out.
  Toggled: { key: Schema.String },
  Copied: {},
  Shared: {},
  // Into a chat, which is picked next.
  Sent: {},
  Saved: {},
})
export type MineEvent = typeof MineEvent.Type

/** One's own card being given away: what stays out of it. */
export const Giving = Schema.Struct({
  as: Schema.Literals(['Text', 'Card']),
  off: Schema.Array(Schema.String),
})
export type Giving = typeof Giving.Type

/** What happens to that, and to the file the contacts are saved to. */
export const SharedEvent = UiSchema.TaggedEnum({
  Tab: { tab: SharedKind },
  More: {},
  Got: {
    chatId: Schema.String,
    tab: Schema.String,
    lines: Schema.Array(ChatLine),
    next: Schema.optional(Schema.String),
  },
  Failed: { chatId: Schema.String, tab: Schema.String },
  GotGroups: { chatId: Schema.String, groups: Schema.Array(NamedChat) },
  AllGroups: {},
  // A picture, in the viewer.
  View: { chatId: Schema.String, messageId: Schema.String },
  // The question before the file, opened or closed.
  AskedExport: { open: Schema.Boolean },
  Exported: { where: Schema.String },
  Mine: { event: MineEvent },
})
export type SharedEvent = typeof SharedEvent.Type

export const noShared: SharedOfAll = {
  tab: 'media',
  chats: {},
  groups: {},
  allGroups: false,
}

export const AddressBookState = Schema.Struct({
  book: Book,
  // The book was read once since the page started.
  loaded: Schema.Boolean,
  // The Contacts page.
  open: Schema.Boolean,
  // Whose page is open in it.
  shown: Schema.Option(Whom),
  // That page was asked for elsewhere: closing it closes Contacts.
  direct: Schema.Boolean,
  // The page of those who may be one person.
  matches: Schema.Boolean,
  // Only those on this network; '' for everyone.
  network: Schema.String,
  // The row a letter leads to, and how often one was pressed.
  jump: Schema.Struct({ row: Schema.Number, count: Schema.Number }),
  draft: Schema.Option(ContactDraft),
  connecting: Schema.Option(Connecting),
  // A note being written, until it is kept.
  note: Schema.Option(Schema.String),
  // Asked before a contact goes.
  deleting: Schema.Boolean,
  // Asked before all of them are written to a file.
  exporting: Schema.Boolean,
  shared: SharedOfAll,
  // One's own card is being given away.
  giving: Schema.Option(Giving),
  // The note (`Model.notice`) with Undo for the last change of who is who.
  undoIn: Schema.String,
  // Changes for the phone's contacts: the first is on its way.
  writes: Schema.Array(PhoneWrite),
  // One that got no answer in time, whose answer may still come.
  late: Schema.Option(PhoneWrite),
  // One the phone did not take, and why.
  notWritten: Schema.Option(
    Schema.Struct({
      write: PhoneWrite,
      state: Schema.Literals(['notAllowed', 'gone', 'failed']),
    }),
  ),
  // Numbers the changes.
  writeCount: Schema.Number,
  // A request is on its way.
  busy: Schema.Boolean,
  error: Schema.String,
  // What the last import did, in words.
  notice: Schema.String,
  phone: PhoneBook,
  // What the Contacts page's search looks for.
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
  shown: Option.none(),
  direct: false,
  matches: false,
  network: '',
  jump: { row: 0, count: 0 },
  draft: Option.none(),
  connecting: Option.none(),
  note: Option.none(),
  deleting: false,
  exporting: false,
  shared: noShared,
  giving: Option.none(),
  undoIn: '',
  writes: [],
  late: Option.none(),
  notWritten: Option.none(),
  writeCount: 0,
  busy: false,
  error: '',
  notice: '',
  phone: 'Off',
  query: '',
  known: {},
}

export const addressBookMessages = {
  // The Contacts page, from the main menu.
  ClickedContacts: {},
  ClosedContacts: {},
  UpdatedPeopleQuery: { value: Schema.String },
  ChoseContactsNetwork: { network: Schema.String },
  ClickedLetter: { row: Schema.Number },
  // Somebody's page, from the list or from a profile.
  OpenedContact: { who: Whom },
  OpenedMatches: {},
  // Whichever of the two shows.
  ClosedContact: {},
  // The form of a contact.
  OpenedContactDraft: {
    who: Schema.optional(Whom),
    // A new contact who is this one.
    of: Schema.optional(Whom),
  },
  EditedContact: { edit: DraftEdit },
  SavedContactDraft: {},
  // The form, or whom to connect: whichever is on top.
  ClosedContactDialog: {},
  // A private note: written, and left.
  UpdatedContactNote: { value: Schema.String },
  LeftContactNote: {},
  // Asked for, and answered.
  DeletingContact: {
    answer: Schema.Literals(['Ask', 'No', 'Here', 'Phone']),
  },
  ContactShared: { event: SharedEvent },
  // Connecting by hand, from either side; what is chosen, taken off or taken
  // back is asked of the shell (`AskedPeople`).
  OpenedConnecting: { who: Whom, to: Schema.Literals(['account', 'contact']) },
  ChangedConnecting: {
    query: Schema.optional(Schema.String),
    network: Schema.optional(Schema.String),
  },
  // Another account of the person whose profile is open: in its place.
  SwitchedProfile: { member: Member },
  // The phone's answer to a change, or none for long.
  AnsweredPhoneWrite: { saved: PhoneSaved },
  WaitedForPhone: { id: Schema.String },
  ClickedWriteAgain: {},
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
  // Someone on an account: their chat, made where there is none yet.
  ClickedMember: { member: Member },
  FoundMemberChat: { face: StoredFace },
  // Whom an account's network knows.
  LoadedKnown: { accountId: Schema.String, contacts: Schema.Array(Contact) },
  // A number or an address of somebody's.
  ClickedCopyValue: { value: Schema.String },
  ToggledOnePerPerson: {},
}

// Rules

/** Contacts closed: a chat was opened from it. */
export const withoutPage = (book: AddressBookState): AddressBookState => ({
  ...book,
  open: false,
  shown: Option.none(),
  matches: false,
  direct: false,
  shared: noShared,
  giving: Option.none(),
})

/** Whether an account's network is asked which contacts it has. */
export const isMatching = (book: Book, account: string): boolean =>
  book.matching.some(place => place.account === account)

/** Whether the contacts of an account's phone are kept here. */
export const hasBook = (book: Book, account: string): boolean =>
  book.books?.some(place => place.account === account) === true

/** What an account's network found, and why it could not be asked. */
export const matchedOn = (book: Book, account: string): Matched | undefined =>
  book.matches.find(m => m.account === account)

const byChat = new WeakMap<ReadonlyArray<Joined>, ReadonlyMap<string, Joined>>()

/** The person a chat is with, once somebody is kept for it. */
export const personOfChat = (
  people: ReadonlyArray<Joined>,
  chatId: string,
): Joined | undefined => {
  const known = byChat.get(people)
  if (known !== undefined) {
    return known.get(chatId)
  }
  const found = new Map(
    people.flatMap(person =>
      chatsOf(person).map(chat => [chat, person] as const),
    ),
  )
  byChat.set(people, found)
  return found.get(chatId)
}

/** A joined person's chats, in the order they were joined. */
export const chatsOf = (person: Joined): ReadonlyArray<string> =>
  person.members.flatMap(m =>
    m.chat === undefined || m.chat === '' ? [] : [m.chat],
  )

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

/** Whether a network's name is one the page knows. */
export const knownNetwork = Schema.is(Network)

/** "3 contacts added", "No new contacts". */
export const addedText = (added: number): string =>
  added === 0
    ? t('No new contacts: they were all here already')
    : tCount(added, '{count} contact added', '{count} contacts added')

/** Tells one member from another. */
export const memberKey = (member: Member): string =>
  `${member.account}\u0000${member.chat ?? ''}\u0000${member.user ?? ''}`

/** Whether the note on the screen has Undo for a change of who is who. */
export const undoablePeople = (model: {
  readonly notice: string
  readonly addressBook: Pick<AddressBookState, 'book' | 'undoIn'>
}): boolean =>
  model.notice !== '' &&
  model.addressBook.undoIn === model.notice &&
  model.addressBook.book.undo === true

/** What the shell calls a member whose photo was chosen. */
export const photoKey = (member: Member): string =>
  (member.chat ?? '') === ''
    ? `${member.network}/${member.account}/u:${member.user ?? ''}`
    : `${member.network}/${member.account}/c:${member.chat ?? ''}`

/** The end a member is. */
export const endOf = (member: Member): End => ({
  network: member.network,
  account: member.account,
  ...(member.chat === undefined ? {} : { chat: member.chat }),
  ...(member.user === undefined ? {} : { user: member.user }),
})
