/**
 * Contacts (docs/plans/contacts.md) in the page: what its messages do, the
 * phone's address book, Settings → Contacts (importing, and a switch per
 * account whose network can say which contacts it has, off at first), and,
 * with "One row per person", the switch between a person's networks in the
 * chat's header. The list and a contact's page are in `contactsPage.ts`.
 *
 * The contacts stay in the shell's file (crates/share's `people`); a
 * network is asked about them only where its switch is on. Schemas and
 * rules are in `addressBookState.ts`, who is listed in `contactBook.ts`, the
 * calls in `addressBookCalls.ts`.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import * as Struct from 'effect/Struct'
import { Command, type Component, Subscription, type View } from 'effect/ui'
import { type Html, HtmlSubscription } from 'effect/ui/html'

import { accountName, accountsWith } from './accountManager'
import {
  PHONE_CONTACTS_EVENT,
  PHONE_SAVED_EVENT,
  askPeople,
  deletePhoneContact,
  hasPhoneBook,
  importPhoneContacts,
  memberChat,
  phoneAnswer,
  phoneSaved,
  refreshPhoneContacts,
  savePhoneContact,
} from './addressBookCalls'
import {
  type AddressBookState,
  type Joined,
  Member,
  MineEvent,
  Own,
  PeopleRequest,
  PhoneWrite,
  SharedEvent,
  type Whom,
  addedText,
  chatsOf,
  hasBook,
  isMatching,
  matchedOn,
  memberKey,
  noShared,
  personOfChat,
} from './addressBookState'
import type { StoredFace } from './chatFace'
import * as Commands from './commands'
import {
  contactOf,
  entryOf,
  everyMember,
  membersKey,
  noteOf,
  ownAccounts,
} from './contactBook'
import {
  changedDraft,
  draftOf,
  editedDraft,
  freshDraft,
  phoneCardOf,
  phoneWriteOf,
  requestOf,
} from './contactDraft'
import { memberIcon, memberLabel } from './contactParts'
import { SaveContactsFile, loadOfAll } from './contactShared'
import { FindContactChat } from './contactsView'
import { isGhost } from './ghost'
import { networkIcon } from './icons'
import { askKnown } from './knownPeople'
import { type Model, type Settings, openMessage } from './main'
import { Message } from './message'
import { type Network, networkName } from './networks'
import {
  SHAPE,
  TYPE,
  actionRow,
  emptyRow,
  settingsBody,
  settingsGroup,
  settingsPage,
} from './settingsParts'
import { switchRow } from './switchRow'
import { desktopFailure } from './telegram'
import { noWho } from './whoSchema'
import { t, tCount } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

/** What opening a chat the page did not list does, from main.ts. */
export type PeopleSteps = {
  readonly openFace: (
    step: Step,
    face: StoredFace,
    messageId: string | undefined,
  ) => Step
  /** The newest messages of the open chat are read. */
  readonly readOpen: (step: Step) => Step
}

// Commands

export const CallPeople = Command.make(
  'CallPeople',
  {
    args: {
      request: PeopleRequest,
      chats: Schema.Array(Member),
      own: Schema.Array(Own),
    },
  },
  ({ request, chats, own }) =>
    Effect.tryPromise(() => askPeople(request, chats, own)).pipe(
      Effect.match({
        onSuccess: book => Message.GotBook({ book, request }),
        onFailure: error =>
          Message.FailedPeople({ error: desktopFailure(error.cause) }),
      }),
    ),
)

/** The .vcf files' text, one after the other. */
export const ReadVcfFiles = Command.make(
  'ReadVcfFiles',
  { args: { files: Schema.Array(Schema.instanceOf(File)) } },
  ({ files }) =>
    Effect.tryPromise(() => Promise.all(files.map(file => file.text()))).pipe(
      Effect.match({
        onSuccess: texts => Message.ReadVcf({ text: texts.join('\r\n') }),
        onFailure: () =>
          Message.FailedPeople({ error: t('The file could not be read.') }),
      }),
    ),
)

export const FindMemberChat = Command.make(
  'FindMemberChat',
  { args: { member: Member } },
  ({ member }) =>
    Effect.tryPromise(() => memberChat(member)).pipe(
      Effect.match({
        onSuccess: face =>
          face === undefined
            ? Message.FailedPeople({
                error: t('{member} has no chat on this account.', {
                  member: member.name,
                }),
              })
            : Message.FoundMemberChat({ face }),
        onFailure: error =>
          Message.FailedPeople({ error: desktopFailure(error.cause) }),
      }),
    ),
)

export const ImportPhoneContacts = Command.make('ImportPhoneContacts', {}, () =>
  Effect.sync(() =>
    importPhoneContacts()
      ? Message.CompletedQuietly()
      : Message.GotPhoneContacts({ allowed: false }),
  ),
)

/** How long the phone has for a change: it may ask the person first, and the
 *  app may be closed with that question open. */
export const PHONE_ANSWERS_IN = '2 minutes'

/** Hands a change to the phone's contacts; the event has the answer. */
export const WriteToPhone = Command.make(
  'WriteToPhone',
  { args: { write: PhoneWrite } },
  ({ write }) =>
    Effect.sync(() => {
      const { id, change, deletes } = write
      const asked =
        deletes === true
          ? deletePhoneContact(id, change.key)
          : savePhoneContact(id, change)
      return asked
        ? Message.CompletedQuietly()
        : Message.AnsweredPhoneWrite({ saved: { id, state: 'failed' } })
    }),
)

// Updates

const evolvePeople = (
  $: Step,
  change: (people: AddressBookState) => Partial<AddressBookState>,
): Step =>
  $.evolve({ addressBook: people => ({ ...people, ...change(people) }) })

const storeSettings = ($: Step, settings: Settings): Step =>
  $.evolve({ settings }).run(
    Commands.StoreSettings.make({ json: JSON.stringify(settings) }),
  )

/**
 * A look at whether anything changed, which nobody asked for: no button waits
 * for it, or a press on "Save" just then would be lost.
 */
const isQuiet = (people: AddressBookState, request: PeopleRequest): boolean =>
  people.loaded && request._tag === 'Book'

/** Asks the shell; the book comes back with `GotBook`. */
const ask = ($: Step, request: PeopleRequest): Step =>
  $.model.fixturePreview
    ? $
    : evolvePeople($, people =>
        isQuiet(people, request) ? {} : { busy: true, error: '' },
      ).run(
        CallPeople.make({
          request,
          chats: everyMember($.model),
          own: ownAccounts($.model.accounts),
        }),
      )

/**
 * The contacts of an account's phone as they are now, where the person took
 * them in: the account is connected, or its phone said they changed.
 */
export const readAccountBook = ($: Step, accountId: string): Step => {
  const place = $.model.addressBook.book.books?.find(
    ({ account }) => account === accountId,
  )
  return place === undefined
    ? $
    : ask($, PeopleRequest.Account({ ...place, on: true }))
}

/** An account that is logged out takes its phone's contacts with it. */
export const forgetAccountBook = ($: Step, accountId: string): Step => {
  const place = $.model.addressBook.book.books?.find(
    ({ account }) => account === accountId,
  )
  return place === undefined
    ? $
    : ask($, PeopleRequest.Account({ ...place, on: false }))
}

/** Keeps a note that is written and not kept yet. */
const keepNote = ($: Step): Step => {
  const { note, shown } = $.model.addressBook
  const who = Option.getOrUndefined(shown)
  if (Option.isNone(note)) {
    return $
  }
  return who === undefined || noteOf($.model, who) === note.value
    ? evolvePeople($, () => ({ note: Option.none() }))
    : ask($, PeopleRequest.Change({ who, note: note.value }))
}

/** Leaves the page that shows: its note is kept, its questions go. */
const leavePage = ($: Step): Step =>
  evolvePeople(keepNote($), () => ({
    note: Option.none(),
    deleting: false,
    draft: Option.none(),
    error: '',
    notWritten: Option.none(),
    shared: noShared,
    giving: Option.none(),
  }))

/** The first change is on its way; the next go one after the other. */
const enqueue = ($: Step, write: Omit<PhoneWrite, 'id'>): Step => {
  const { writes, writeCount } = $.model.addressBook
  const next: PhoneWrite = { ...write, id: String(writeCount + 1) }
  const kept = evolvePeople($, () => ({
    writes: [...writes, next],
    writeCount: writeCount + 1,
    notWritten: Option.none(),
  }))
  return writes.length === 0
    ? kept.run(WriteToPhone.make({ write: next }))
    : kept
}

/** What became of the first change; the next one goes. */
const settled = (
  $: Step,
  write: PhoneWrite,
  state: 'saved' | 'notAllowed' | 'gone' | 'failed',
  key: string | undefined,
): Step => {
  const writes = $.model.addressBook.writes.filter(({ id }) => id !== write.id)
  const next = writes[0]
  const kept = evolvePeople($, people => ({
    writes,
    notWritten:
      state === 'saved'
        ? Option.filter(people.notWritten, one => one.write.id !== write.id)
        : Option.some({ write, state }),
  }))
  const told =
    state !== 'saved'
      ? kept
      : ask(
          kept,
          write.deletes === true
            ? PeopleRequest.Delete({ who: write.who, phone: true })
            : PeopleRequest.Saved({
                who: write.who,
                cards: [{ ...write.card, key: key ?? write.change.key }],
              }),
        )
  return next === undefined || next.id === $.model.addressBook.writes[0]?.id
    ? told
    : told.run(WriteToPhone.make({ write: next }))
}

/** What a change of who is who says, with Undo beside it. */
const toldOf = (request: PeopleRequest): string => {
  switch (request._tag) {
    case 'Join':
      return t('Connected##people')
    case 'Split':
      return t('Disconnected##people')
    case 'Apart':
      return t('Kept as different people')
    default:
      return ''
  }
}

const told = ($: Step, request: PeopleRequest, undo: boolean): Step => {
  const notice = toldOf(request)
  return notice === ''
    ? $
    : evolvePeople($, () => ({ undoIn: undo ? notice : '' })).evolve({
        notice,
        undo: Option.none(),
      })
}

/** Whether the request wrote the open form. */
const wroteDraft = (request: PeopleRequest): boolean =>
  request._tag === 'Add' ||
  (request._tag === 'Change' && request.note === undefined)

/** The form is kept: it closes, and the phone's contact gets the same. */
const closeDraft = ($: Step, before: Model, person: string): Step => {
  const draft = Option.getOrUndefined(before.addressBook.draft)
  if (draft === undefined) {
    return $
  }
  const who: Whom = Option.getOrElse(draft.who, () => ({ person }))
  const write = phoneWriteOf(
    draft,
    Option.match(draft.who, {
      onNone: () => undefined,
      onSome: old => entryOf(before, old),
    }),
  )
  const closed = evolvePeople($, people => ({
    draft: Option.none(),
    // A new one, made from a chat or in the list, shows.
    ...(Option.isNone(draft.who) && people.open
      ? { shown: Option.some(who), matches: false }
      : {}),
  }))
  return write === undefined
    ? closed
    : enqueue(closed, {
        ...write,
        who: write.cardId === undefined ? who : { ...who, card: write.cardId },
      })
}

/** Whether a chat is listed on one of the accounts. */
const listed = (model: Model, chatId: string): boolean =>
  model.accounts.some(account => account.chats.some(chat => chat.id === chatId))

/** The contacts' messages' handlers, spread into `main.ts`'s update. */
export const addressBookUpdates = ({ openFace, readOpen }: PeopleSteps) => ({
  ClickedContacts: ($: Step): Step =>
    askKnown(
      ask(
        evolvePeople($.evolve({ menuOpen: false }), () => ({
          open: true,
          shown: Option.none(),
          direct: false,
          matches: false,
          notice: '',
          query: '',
          network: '',
          jump: { row: 0, count: 0 },
        })),
        PeopleRequest.Book(),
      ),
    ),
  ClosedContacts: ($: Step): Step =>
    evolvePeople(leavePage($), () => ({ open: false, notice: '' })),
  UpdatedPeopleQuery: ($: Step, { value }: Of<'UpdatedPeopleQuery'>): Step =>
    evolvePeople($, () => ({ query: value, jump: { row: 0, count: 0 } })),
  ChoseContactsNetwork: (
    $: Step,
    { network }: Of<'ChoseContactsNetwork'>,
  ): Step => evolvePeople($, () => ({ network, jump: { row: 0, count: 0 } })),
  ClickedLetter: ($: Step, { row }: Of<'ClickedLetter'>): Step =>
    evolvePeople($, ({ jump }) => ({ jump: { row, count: jump.count + 1 } })),
  OpenedContact: ($: Step, { who }: Of<'OpenedContact'>): Step => {
    const elsewhere = !$.model.addressBook.open
    const next = evolvePeople(leavePage($), ({ direct }) => ({
      open: true,
      shown: Option.some(who),
      direct: elsewhere || direct,
      ...(elsewhere ? { matches: false, query: '', network: '' } : {}),
    })).evolve({ headerMenuOpen: false, chatMenu: Option.none() })
    return loadOfAll(elsewhere ? askKnown(next) : next)
  },
  ClosedContact: ($: Step): Step =>
    evolvePeople(leavePage($), ({ direct, shown }) => ({
      shown: Option.none(),
      direct: false,
      ...(Option.isNone(shown) ? { matches: false } : {}),
      ...(direct ? { open: false } : {}),
    })),
  OpenedMatches: ($: Step): Step =>
    evolvePeople(leavePage($), () => ({
      matches: true,
      shown: Option.none(),
      direct: false,
    })),
  OpenedContactDraft: ($: Step, { who, of }: Of<'OpenedContactDraft'>): Step =>
    evolvePeople($, () => ({
      draft: Option.some(draftOf($.model, who, of)),
      connecting: Option.none(),
      error: '',
    })),
  EditedContact: ($: Step, { edit }: Of<'EditedContact'>): Step =>
    evolvePeople($, ({ draft }) => ({
      draft: Option.map(draft, one => editedDraft(one, edit)),
    })),
  SavedContactDraft: ($: Step): Step => {
    const draft = Option.getOrUndefined($.model.addressBook.draft)
    if (draft === undefined || $.model.addressBook.busy) {
      return $
    }
    // Nothing is another, but the phone may be to have it.
    return !changedDraft(draft)
      ? closeDraft($, $.model, '')
      : ask($, requestOf(draft))
  },
  ClosedContactDialog: ($: Step): Step =>
    evolvePeople($, ({ draft }) =>
      Option.isSome(draft)
        ? { draft: Option.none(), error: '' }
        : { connecting: Option.none() },
    ),
  UpdatedContactNote: ($: Step, { value }: Of<'UpdatedContactNote'>): Step =>
    evolvePeople($, () => ({ note: Option.some(value) })),
  LeftContactNote: ($: Step): Step => keepNote($),
  DeletingContact: ($: Step, { answer }: Of<'DeletingContact'>): Step => {
    if (answer === 'Ask') {
      return evolvePeople($, () => ({ deleting: true }))
    }
    const who = Option.getOrUndefined($.model.addressBook.shown)
    const closed = evolvePeople($, () => ({ deleting: false }))
    const entry = who === undefined ? undefined : entryOf($.model, who)
    if (answer === 'No' || entry === undefined || who === undefined) {
      return closed
    }
    const card = phoneCardOf(entry)
    // The phone first: what it keeps would come back by itself.
    return answer === 'Phone' && card !== undefined
      ? enqueue(closed, {
          who,
          change: { key: card.key ?? '' },
          card: { name: card.name },
          deletes: true,
        })
      : ask(closed, PeopleRequest.Delete({ who, phone: false }))
  },
  OpenedConnecting: ($: Step, { who, to }: Of<'OpenedConnecting'>): Step =>
    askKnown(
      evolvePeople(
        $.evolve({ headerMenuOpen: false, chatMenu: Option.none() }),
        () => ({
          connecting: Option.some({ who, to, query: '', network: '' }),
          error: '',
        }),
      ),
    ),
  ChangedConnecting: ($: Step, change: Of<'ChangedConnecting'>): Step =>
    evolvePeople($, ({ connecting }) => ({
      connecting: Option.map(connecting, one => ({
        ...one,
        query: change.query ?? one.query,
        network: change.network ?? one.network,
      })),
    })),
  AnsweredPhoneWrite: ($: Step, { saved }: Of<'AnsweredPhoneWrite'>): Step => {
    const { writes, late } = $.model.addressBook
    const write = writes[0]
    if (write !== undefined && write.id === saved.id) {
      return settled($, write, saved.state, saved.key)
    }
    // It came after all: only that it is written matters now.
    return Option.isSome(late) &&
      late.value.id === saved.id &&
      saved.state === 'saved'
      ? settled(
          evolvePeople($, () => ({ late: Option.none() })),
          late.value,
          'saved',
          saved.key,
        )
      : $
  },
  WaitedForPhone: ($: Step, { id }: Of<'WaitedForPhone'>): Step => {
    const write = $.model.addressBook.writes[0]
    return write === undefined || write.id !== id
      ? $
      : settled(
          evolvePeople($, () => ({ late: Option.some(write) })),
          write,
          'failed',
          undefined,
        )
  },
  ClickedWriteAgain: ($: Step): Step =>
    Option.match($.model.addressBook.notWritten, {
      onNone: () => $,
      onSome: ({ write }) => enqueue($, write),
    }),
  ClickedCopyValue: ($: Step, { value }: Of<'ClickedCopyValue'>): Step =>
    $.run(Commands.CopyText.make({ text: value })),
  AskedPeople: ($: Step, { request }: Of<'AskedPeople'>): Step =>
    ask(
      request._tag === 'Join'
        ? evolvePeople($, () => ({ connecting: Option.none() }))
        : request._tag === 'Undo'
          ? $.evolve({ notice: '' })
          : $,
      request,
    ),
  GotBook: ($: Step, { book, request }: Of<'GotBook'>): Step => {
    const kept = evolvePeople($, people => ({
      book: Struct.omit(book, ['file']),
      loaded: true,
      ...(isQuiet(people, request) ? {} : { busy: false, error: '' }),
      ...(request._tag === 'Import'
        ? { notice: addedText(book.added ?? 0) }
        : {}),
      // Kept, unless it was written on meanwhile.
      ...(request._tag === 'Change' &&
      request.note !== undefined &&
      Option.contains(people.note, request.note)
        ? { note: Option.none<string>() }
        : {}),
    }))
    const drawn = evolvePeople(kept, ({ draft }) => ({
      draft: Option.map(draft, open => freshDraft(open, $.model, kept.model)),
    }))
    const next = told(
      wroteDraft(request)
        ? closeDraft(kept, $.model, book.person ?? '')
        : drawn,
      request,
      book.undo === true,
    )
    if ($.model.addressBook.loaded) {
      return request._tag === 'Export' && book.file !== undefined
        ? next.run(SaveContactsFile.make({ text: book.file }))
        : // Somebody's page has another account now.
          loadOfAll(next)
    }
    // The open chat was not told read while its person was not known
    // (ghost.ts).
    const open = Option.getOrUndefined($.model.maybeOpenChatId)
    const known =
      open !== undefined && isGhost($.model, open) && !isGhost(next.model, open)
        ? readOpen(next)
        : next
    // What changed on a phone while the page was away.
    return (book.books ?? []).reduce(
      (step, { account }) =>
        step.model.connection[account] === 'Ready'
          ? readAccountBook(step, account)
          : step,
      loadOfAll(known),
    )
  },
  FailedPeople: ($: Step, { error }: Of<'FailedPeople'>): Step =>
    evolvePeople($, people => ({
      busy: false,
      error,
      phone: people.phone === 'Asking' ? 'Off' : people.phone,
    })),
  ChoseVcfFiles: ($: Step, { files }: Of<'ChoseVcfFiles'>): Step =>
    files.length === 0
      ? $
      : evolvePeople($, () => ({ busy: true, error: '', notice: '' })).run(
          ReadVcfFiles.make({ files }),
        ),
  ReadVcf: ($: Step, { text }: Of<'ReadVcf'>): Step =>
    ask($, PeopleRequest.Import({ text })),
  ClickedImportPhone: ($: Step): Step =>
    evolvePeople($, () => ({ phone: 'Asking', error: '', notice: '' })).run(
      ImportPhoneContacts.make(),
    ),
  GotPhoneContacts: (
    $: Step,
    { allowed, cards }: Of<'GotPhoneContacts'>,
  ): Step => {
    const asked = $.model.addressBook.phone === 'Asking'
    if (!allowed) {
      // Kept as they were last read, until the person forgets them.
      return evolvePeople($, () => ({
        phone: 'Refused',
        ...(asked
          ? {
              error: t(
                "Contacts access is off for this app. Allow it in Android's settings to import the phone's contacts.",
              ),
            }
          : {}),
      }))
    }
    const kept =
      $.model.settings.phoneContacts === true
        ? $
        : storeSettings($, { ...$.model.settings, phoneContacts: true })
    return ask(
      evolvePeople(kept, () => ({ phone: 'On' })),
      PeopleRequest.Phone({ cards: cards ?? [] }),
    )
  },
  ClickedForgetContacts: (
    $: Step,
    { source }: Of<'ClickedForgetContacts'>,
  ): Step => {
    // The phone's contacts are no longer read once forgotten.
    const phone = source === undefined || source === 'phone'
    const next = phone
      ? evolvePeople(
          storeSettings($, { ...$.model.settings, phoneContacts: false }),
          () => ({ phone: 'Off' }),
        )
      : $
    return ask(
      next,
      PeopleRequest.Forget(source === undefined ? {} : { source }),
    )
  },
  ToggledMatching: (
    $: Step,
    { network, account }: Of<'ToggledMatching'>,
  ): Step =>
    ask(
      $,
      PeopleRequest.Matching({
        network,
        account,
        on: !isMatching($.model.addressBook.book, account),
      }),
    ),
  ToggledAccountBook: (
    $: Step,
    { network, account }: Of<'ToggledAccountBook'>,
  ): Step =>
    ask(
      $,
      PeopleRequest.Account({
        network,
        account,
        on: !hasBook($.model.addressBook.book, account),
      }),
    ),
  ClickedMember: ($: Step, { member }: Of<'ClickedMember'>): Step => {
    const chat = member.chat ?? ''
    if (chat !== '' && listed($.model, chat)) {
      return openMessage(
        evolvePeople(leavePage($), () => ({ open: false })).evolve({
          profile: Option.none(),
          who: noWho,
        }),
        chat,
      )
    }
    if ((member.user ?? '') === '') {
      return evolvePeople($, () => ({
        error: t('{member} has no chat here yet.', { member: member.name }),
      }))
    }
    // A network that lists them by a number alone finds them by it.
    const contact = contactOf(member)
    return contact === undefined
      ? evolvePeople($, () => ({ busy: true, error: '' })).run(
          FindMemberChat.make({ member }),
        )
      : evolvePeople(leavePage($), () => ({ open: false })).run(
          FindContactChat.make({ accountId: member.account, contact }),
        )
  },
  FoundMemberChat: ($: Step, { face }: Of<'FoundMemberChat'>): Step =>
    openFace(
      evolvePeople($, () => ({ open: false, busy: false })),
      face,
      undefined,
    ),
  ToggledOnePerPerson: ($: Step): Step =>
    storeSettings($, {
      ...$.model.settings,
      onePerPerson: $.model.settings.onePerPerson !== true,
    }),
})

/** Back closes what is on top of Contacts, a page of it, and then it. */
export const addressBookBack = (model: Model): Option.Option<Message> => {
  const { open, shown, matches, draft, connecting, deleting, exporting } =
    model.addressBook
  if (Option.isSome(model.addressBook.giving)) {
    return Option.some(
      Message.ContactShared({
        event: SharedEvent.Mine({ event: MineEvent.Closed() }),
      }),
    )
  }
  if (exporting) {
    return Option.some(
      Message.ContactShared({
        event: SharedEvent.AskedExport({ open: false }),
      }),
    )
  }
  if (Option.isSome(draft)) {
    return Option.some(Message.ClosedContactDialog())
  }
  if (Option.isSome(connecting)) {
    return Option.some(Message.ClosedContactDialog())
  }
  if (!open) {
    return Option.none()
  }
  return Option.some(
    deleting
      ? Message.DeletingContact({ answer: 'No' })
      : Option.isSome(shown) || matches
        ? Message.ClosedContact()
        : Message.ClosedContacts(),
  )
}

/** A pause in writing a note keeps it. */
const NOTE_PAUSE = '1 second'
/** Chats come many at once as the accounts start. */
const MEMBERS_PAUSE = '3 seconds'

export const addressBookSubscriptions = (model: Model) => {
  if (model.fixturePreview || model.starting || model.accounts.length === 0) {
    return []
  }
  return [
    // Read once the accounts are back: the chat list and profiles need it.
    Subscription.make('contacts', 'read', () =>
      Stream.succeed(Message.AskedPeople({ request: PeopleRequest.Book() })),
    ),
    ...(model.settingsOpen && model.settingsTab === 'Contacts'
      ? [
          Subscription.make('contacts-settings', 'read', () =>
            Stream.succeed(
              Message.AskedPeople({ request: PeopleRequest.Book() }),
            ),
          ),
        ]
      : []),
    // Somebody new, or a number the network told: they may be a contact.
    Subscription.make('contacts-members', membersKey(model), () =>
      Stream.fromEffect(
        Effect.sleep(MEMBERS_PAUSE).pipe(
          Effect.as(Message.AskedPeople({ request: PeopleRequest.Book() })),
        ),
      ),
    ),
    ...Option.match(model.addressBook.note, {
      onNone: () => [],
      onSome: note => [
        Subscription.make('contact-note', note, () =>
          Stream.fromEffect(
            Effect.sleep(NOTE_PAUSE).pipe(Effect.as(Message.LeftContactNote())),
          ),
        ),
      ],
    }),
    ...model.addressBook.writes
      .slice(0, 1)
      .map(({ id }) =>
        Subscription.make('phone-write', id, () =>
          Stream.fromEffect(
            Effect.sleep(PHONE_ANSWERS_IN).pipe(
              Effect.as(Message.WaitedForPhone({ id })),
            ),
          ),
        ),
      ),
    HtmlSubscription.onCustomEvent(PHONE_SAVED_EVENT, ({ detail }) =>
      Option.match(phoneSaved(detail), {
        onNone: () => undefined,
        onSome: saved => Message.AnsweredPhoneWrite({ saved }),
      }),
    ),
    HtmlSubscription.onCustomEvent(PHONE_CONTACTS_EVENT, ({ detail }) =>
      Option.match(phoneAnswer(detail), {
        onNone: () => undefined,
        onSome: ({ allowed, cards }) =>
          Message.GotPhoneContacts({
            allowed,
            ...(cards === undefined ? {} : { cards }),
          }),
      }),
    ),
    // The address book as it is now, while the app may read it.
    ...(model.settings.phoneContacts === true
      ? [
          Subscription.make('phone-book', 'refresh', () =>
            Stream.fromEffect(
              Effect.sync(() => {
                refreshPhoneContacts()
                return Message.CompletedQuietly()
              }),
            ),
          ),
        ]
      : []),
  ]
}

// Views

type H = Html.H<Message>

/** A label around a hidden input: the shell's own file picker. */
const vcfPicker = (h: H) =>
  h.label
    .class(
      `${SHAPE.row} ${TYPE.row} ${TYPE.accent} cursor-pointer hover:bg-tg-hover has-focus-visible:outline-2 has-focus-visible:outline-tg-primary`,
    )
    .children(
      t('Import contacts from a file'),
      h.input
        .class('sr-only')
        .attrs({
          type: 'file',
          multiple: '',
          // Cards (.vcf), or what another device saved here.
          accept: '.vcf,.json,text/vcard,text/x-vcard,application/json',
          'aria-label': t('Import contacts from a file'),
        })
        .on('change', ({ files }) => Message.ChoseVcfFiles({ files })),
    )

const statusLines = (model: Model, h: H) => [
  model.addressBook.error === ''
    ? null
    : h.p
        .key('error')
        .class('m-0 my-1 text-[13px] text-tg-danger')
        .attr('role', 'alert')
        .children(model.addressBook.error),
  model.addressBook.notice === ''
    ? null
    : h.p
        .key('notice')
        .class('m-0 my-1 text-[13px] text-tg-muted')
        .attr('role', 'status')
        .children(model.addressBook.notice),
]

const matchingDetail = (model: Model, account: string, network: Network) => {
  const name = networkName[network]
  const matched = matchedOn(model.addressBook.book, account)
  if (!isMatching(model.addressBook.book, account) || matched === undefined) {
    return t(
      "Off. On, your contacts' numbers go to {name} to see who is on it.",
      { name },
    )
  }
  if ((matched.error ?? '') !== '') {
    return t('{network} could not be asked: {error}', {
      network: name,
      error: matched.error ?? '',
    })
  }
  const found = matched.found.length
  return tCount(
    found,
    "Your contacts' numbers go to {network}. {count} contact is on it.",
    "Your contacts' numbers go to {network}. {count} contacts are on it.",
    { network: name },
  )
}

/** Settings → Chats: a person's chats across networks as one row. */
export const onePerPersonSetting = (model: Model, h: H) =>
  settingsGroup(
    {
      key: 'people',
      hint: t(
        'Chats with a person whose accounts are connected show as one row, with their networks to switch between in the chat.',
      ),
    },
    switchRow(
      null,
      t('One row per person'),
      '',
      model.settings.onePerPerson === true,
      Message.ToggledOnePerPerson(),
      h,
    ),
    h,
  )

/** Settings → Contacts. */
export const contactsSettings = (model: Model, h: H) => {
  const { book, busy } = model.addressBook
  const phone = book.contacts.filter(card => card.source === 'phone').length
  const files = book.contacts.filter(card => card.source === 'file').length
  const accounts = book.contacts.length - phone - files
  const holders = accountsWith(model, 'phoneBook')
  const matchers = accountsWith(model, 'matchContacts')
  const forget = (source: 'phone' | 'file', label: string) =>
    actionRow(
      {
        label,
        message: Message.ClickedForgetContacts({ source }),
        disabled: busy,
        danger: true,
      },
      h,
    )
  return settingsPage(
    'contacts',
    [
      settingsGroup(
        {
          key: 'book',
          hint:
            accounts === 0 && holders.length === 0
              ? t(
                  'From the phone: {phone}. From files: {files}. They are sent nowhere unless a switch below is on.',
                  { phone, files },
                )
              : t(
                  'From the phone: {phone}. From accounts: {accounts}. From files: {files}. They are sent nowhere unless a switch below is on.',
                  { phone, accounts, files },
                ),
        },
        [
          settingsBody(
            'count',
            [
              tCount(
                book.contacts.length,
                '{count} contact on this device',
                '{count} contacts on this device',
              ),
              ...statusLines(model, h),
            ],
            h,
          ),
          hasPhoneBook()
            ? actionRow(
                {
                  label:
                    model.addressBook.phone === 'On'
                      ? t('Read phone contacts again')
                      : t('Import phone contacts'),
                  message: Message.ClickedImportPhone(),
                  disabled: busy || model.addressBook.phone === 'Asking',
                },
                h,
              )
            : null,
          vcfPicker(h),
          book.contacts.length + book.people.length === 0
            ? null
            : actionRow(
                {
                  label: t('Save the contacts to a file'),
                  message: Message.ContactShared({
                    event: SharedEvent.AskedExport({ open: true }),
                  }),
                  disabled: busy,
                },
                h,
              ),
          phone === 0 ? null : forget('phone', t('Forget phone contacts')),
          files === 0 ? null : forget('file', t('Forget imported files')),
        ],
        h,
      ),
      holders.length === 0
        ? null
        : settingsGroup(
            { key: 'holders' },
            holders.map(account =>
              switchRow(
                networkIcon(h, account.network, 'size-5'),
                t('Contacts of {account}', {
                  account: accountName(model, account),
                }),
                hasBook(book, account.id)
                  ? t(
                      'The contacts of its phone are here too, and change as they change there.',
                    )
                  : t(
                      'Off. On, the contacts of its phone are kept on this device too.',
                    ),
                hasBook(book, account.id),
                Message.ToggledAccountBook({
                  network: account.network,
                  account: account.id,
                }),
                h,
              ),
            ),
            h,
          ),
      settingsGroup(
        { title: t('Find contacts on networks') },
        matchers.length === 0
          ? emptyRow(
              t('None of your accounts’ networks can look for contacts.'),
              h,
            )
          : matchers.map(account =>
              switchRow(
                networkIcon(h, account.network, 'size-5'),
                t('Find contacts on {account}', {
                  account: accountName(model, account),
                }),
                matchingDetail(model, account.id, account.network),
                isMatching(book, account.id),
                Message.ToggledMatching({
                  network: account.network,
                  account: account.id,
                }),
                h,
              ),
            ),
        h,
      ),
    ],
    h,
  )
}

/**
 * With "One row per person": the person's networks in the chat's header,
 * the open one marked; a tap opens that chat.
 */
export const networkSwitch = (
  model: Model,
  chatId: string,
  h: H,
): View.Input<Message> => {
  if (model.settings.onePerPerson !== true) {
    return null
  }
  const person = personOfChat(model.addressBook.book.people, chatId)
  const chats = person === undefined ? [] : chatsOf(person)
  if (person === undefined || chats.length < 2) {
    return null
  }
  return h.span
    .class('tg-network-switch flex shrink-0 items-center gap-0.5')
    .attrs({ role: 'group', 'aria-label': t('Networks') })
    .children(
      ...person.members
        .filter(m => (m.chat ?? '') !== '' && listed(model, m.chat ?? ''))
        .map(member => {
          const open = member.chat === chatId
          return h.button
            .key(memberKey(member))
            .class(
              `flex size-8 cursor-pointer items-center justify-center rounded-tg-round border-0 ${open ? 'bg-tg-primary text-tg-primary-text' : 'bg-transparent text-tg-muted hover:bg-tg-hover'}`,
            )
            .attrs({
              type: 'button',
              'aria-label': t('Open {member}', {
                member: memberLabel(model, member),
              }),
              'aria-pressed': open ? 'true' : 'false',
            })
            .on('click', Message.ClickedMember({ member }))
            .children(memberIcon(member, h, 'size-4'))
        }),
    )
}

/** The joined people the chat list merges, when the setting is on. */
export const mergedPeople = (
  model: Pick<Model, 'settings' | 'addressBook'>,
): ReadonlyArray<Joined> =>
  model.settings.onePerPerson === true ? model.addressBook.book.people : []
