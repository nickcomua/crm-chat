import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Command, type Component, Subscription, type View } from 'effect/ui'
import { type Html, HtmlSubscription } from 'effect/ui/html'

import { accountName, accountsWith } from './accountManager'
import {
  PHONE_CONTACTS_EVENT,
  askPeople,
  hasPhoneBook,
  importPhoneContacts,
  memberChat,
  phoneAnswer,
  refreshPhoneContacts,
} from './addressBookCalls'
import {
  type AddressBookState,
  type Book,
  type Joined,
  Member,
  PeopleRequest,
  type Suggestion,
  addedText,
  cardDetails,
  chatsOf,
  foundFor,
  hasBook,
  isMatching,
  knownNetwork,
  matchedOn,
  memberKey,
  memberOf,
  personOfChat,
} from './addressBookState'
import type { StoredFace } from './chatFace'
import * as Commands from './commands'
/**
 * Contacts and one person across networks (docs/plans/people.md), in the
 * page: Settings → Contacts (importing the phone's address book or a .vcf
 * file, and a switch per account whose network can say which contacts it
 * has, off at first), the Contacts panel (suggestions of who is the same
 * person, the people joined, the contacts and where they were found, and
 * whom the networks know, knownPeople.ts), the other accounts in a person's profile, and, with "One row per person",
 * the switch between a joined person's networks in the chat's header.
 *
 * The contacts stay in the shell's file (crates/share's `people`); a
 * network is asked about them only where its switch is on. Schemas and
 * rules are in `addressBookState.ts`, the calls in `addressBookCalls.ts`.
 */
import { DIALOG, closeButton } from './dialogParts'
import { EMPTY_ACTION, emptyState } from './emptyParts'
import { isGhost } from './ghost'
import { networkIcon, usersIcon } from './icons'
import {
  askKnown,
  knownPeople,
  knownRow,
  matching,
  peopleSearch,
} from './knownPeople'
import { type Model, type Settings, openMessage } from './main'
import { Message } from './message'
import { type Network, networkName } from './networks'
import { profileGroup } from './profileParts'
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
import { NAME, whoButton } from './whoButton'
import { noWho } from './whoSchema'
import { english, t, tCount } from './words'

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

/**
 * The page's private chats, which the suggestions are over: each as
 * someone on its account.
 */
export const privateChats = (model: Model): ReadonlyArray<Member> =>
  model.accounts.flatMap(account =>
    account.chats
      .filter(chat => chat.kind === 'Dialog')
      .map(chat => ({
        network: account.network,
        account: account.id,
        chat: chat.id,
        name: chat.title,
      })),
  )

// Commands

export const CallPeople = Command.make(
  'CallPeople',
  {
    args: { request: PeopleRequest, chats: Schema.Array(Member) },
  },
  ({ request, chats }) =>
    Effect.tryPromise(() => askPeople(request, chats)).pipe(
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

/** Asks the shell; the book comes back with `GotBook`. */
const ask = ($: Step, request: PeopleRequest): Step =>
  $.model.fixturePreview
    ? $
    : evolvePeople($, () => ({ busy: true, error: '' })).run(
        CallPeople.make({ request, chats: privateChats($.model) }),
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

const suggestionOf = (book: Book, key: string): Suggestion | undefined =>
  book.suggestions.find(suggestion => suggestion.key === key)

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
          notice: '',
          query: '',
        })),
        PeopleRequest.Book(),
      ),
    ),
  ClosedContacts: ($: Step): Step =>
    evolvePeople($, () => ({ open: false, notice: '', error: '' })),
  UpdatedPeopleQuery: ($: Step, { value }: Of<'UpdatedPeopleQuery'>): Step =>
    evolvePeople($, () => ({ query: value })),
  AskedPeople: ($: Step, { request }: Of<'AskedPeople'>): Step =>
    ask($, request),
  GotBook: ($: Step, { book, request }: Of<'GotBook'>): Step => {
    const next = evolvePeople($, () => ({
      book,
      loaded: true,
      busy: false,
      error: '',
      ...(request._tag === 'Import'
        ? { notice: addedText(book.added ?? 0) }
        : {}),
    }))
    if ($.model.addressBook.loaded) {
      return next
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
      known,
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
  ClickedJoinPeople: ($: Step, { key }: Of<'ClickedJoinPeople'>): Step => {
    const suggestion = suggestionOf($.model.addressBook.book, key)
    return suggestion === undefined
      ? $
      : ask($, PeopleRequest.Join({ members: suggestion.members }))
  },
  ClickedNotSame: ($: Step, { key }: Of<'ClickedNotSame'>): Step =>
    ask($, PeopleRequest.Dismiss({ key })),
  ClickedSplit: ($: Step, { person }: Of<'ClickedSplit'>): Step =>
    ask($, PeopleRequest.Split({ person })),
  ClickedTakeOut: ($: Step, { person, member }: Of<'ClickedTakeOut'>): Step =>
    ask($, PeopleRequest.Split({ person, member })),
  ClickedMember: ($: Step, { member }: Of<'ClickedMember'>): Step => {
    const chat = member.chat ?? ''
    if (chat !== '' && listed($.model, chat)) {
      return openMessage(
        evolvePeople($, () => ({ open: false })).evolve({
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
    return evolvePeople($, () => ({ busy: true, error: '' })).run(
      FindMemberChat.make({ member }),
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

/** Back closes the Contacts panel. */
export const addressBookBack = (model: Model): Option.Option<Message> =>
  model.addressBook.open ? Option.some(Message.ClosedContacts()) : Option.none()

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

const rowButton =
  'cursor-pointer rounded-tg-button border-0 bg-transparent px-2 py-1 text-[13px] font-semibold text-tg-primary hover:bg-tg-hover disabled:opacity-50 pointer-coarse:min-h-11 pointer-coarse:min-w-11'
const headingClass = 'm-0 mt-3 mb-1 text-[14px] font-semibold text-tg-muted'
const listClass = 'm-0 flex list-none flex-col gap-1 p-0'
const lineClass = 'text-[13px] text-tg-muted'
const chipClass =
  'inline-flex max-w-full cursor-pointer items-center gap-1 rounded-tg-pill border-0 bg-tg-hover px-2 py-0.5 text-[13px] text-tg-text hover:bg-tg-selected hover:text-tg-selected-text'

/** At most this many contacts show at once; a search finds the others. */
const SHOWN_CONTACTS = 200

const accountOf = (model: Model, account: string) =>
  model.accounts.find(known => known.id === account)

/** "B on Telegram", with the account once there are two of a network. */
const memberLabel = (model: Model, member: Member): string => {
  const network = knownNetwork(member.network)
    ? networkName[member.network]
    : member.network
  const account = accountOf(model, member.account)
  const twins =
    account !== undefined &&
    model.accounts.filter(other => other.network === account.network).length > 1
  return twins
    ? t('{member} on {network} ({account})', {
        member: member.name,
        network,
        account: accountName(model, account),
      })
    : t('{member} on {network}', { member: member.name, network })
}

const memberIcon = (member: Member, h: H, className = 'size-3.5 shrink-0') =>
  knownNetwork(member.network)
    ? networkIcon(h, member.network, className)
    : null

/**
 * A contact's or a joined person's name: their profile on the first network
 * they are on. A contact found on none is this device's alone, and all there
 * is of it is in its row.
 */
const nameOf = (
  name: string,
  member: Member | undefined,
  classes: string,
  h: H,
) =>
  member === undefined
    ? h.div.class(`min-w-0 truncate text-[15px] ${classes}`).children(name)
    : whoButton(
        {
          accountId: member.account,
          id: member.user ?? '',
          name: (member.name ?? '') || name,
          ...((member.chat ?? '') === '' ? {} : { chatId: member.chat ?? '' }),
        },
        `block w-fit max-w-full min-w-0 truncate text-[15px] text-tg-text ${NAME} ${classes}`,
        h,
      ).children(name)

/** A member as a chip: one tap opens their chat. */
const memberChip = (model: Model, member: Member, h: H) =>
  h.button
    .key(memberKey(member))
    .class(chipClass)
    .attrs({
      type: 'button',
      'aria-label': t('Open {member}', { member: memberLabel(model, member) }),
    })
    .on('click', Message.ClickedMember({ member }))
    .children(
      memberIcon(member, h),
      h.span.class('truncate').children(member.name),
    )

const REASONS = {
  phone: english('The same number'),
  email: english('The same email address'),
  name: english('The same name, a username alike'),
} as const satisfies Readonly<Record<Suggestion['reason'], string>>

const suggestionRow = (model: Model, suggestion: Suggestion, h: H) =>
  h.li
    .key(suggestion.key)
    .class('rounded-tg-card bg-tg-card px-3 py-2')
    .attrs({ 'aria-label': `Suggested: ${suggestion.name}` })
    .children(
      nameOf(suggestion.name, suggestion.members[0], 'font-medium', h),
      h.div.class(lineClass).children(t(REASONS[suggestion.reason])),
      h.div
        .class('mt-1 flex flex-wrap gap-1')
        .children(...suggestion.members.map(m => memberChip(model, m, h))),
      h.div.class('-mx-2 mt-1 flex justify-end gap-0.5').children(
        h.button
          .class(rowButton)
          .attrs({ type: 'button' })
          .disabled(model.addressBook.busy)
          .on('click', Message.ClickedNotSame({ key: suggestion.key }))
          .children(t('Not the same')),
        h.button
          .class(rowButton)
          .attrs({ type: 'button' })
          .disabled(model.addressBook.busy)
          .on('click', Message.ClickedJoinPeople({ key: suggestion.key }))
          .children(t('Join##people')),
      ),
    )

const personRow = (model: Model, person: Joined, h: H) =>
  h.li
    .key(person.id)
    .class('rounded-tg-row px-3 py-2 hover:bg-tg-hover')
    .attrs({ 'aria-label': `Person: ${person.name}` })
    .children(
      h.div.class('flex items-center gap-2').children(
        nameOf(person.name, person.members[0], 'flex-1 font-medium', h),
        h.button
          .class(rowButton)
          .attrs({
            type: 'button',
            'aria-label': t('Split {person}', { person: person.name }),
          })
          .disabled(model.addressBook.busy)
          .on('click', Message.ClickedSplit({ person: person.id }))
          .children(t('Split')),
      ),
      h.div
        .class('mt-1 flex flex-wrap gap-1')
        .children(...person.members.map(m => memberChip(model, m, h))),
    )

const contactRow = (
  model: Model,
  card: Book['contacts'][number],
  index: number,
  h: H,
) => {
  const found = foundFor(model.addressBook.book, card)
  return h.li
    .key(`${index}`)
    .class('rounded-tg-row px-3 py-1.5 hover:bg-tg-hover')
    .attrs({ 'aria-label': t('Contact: {name}', { name: card.name }) })
    .children(
      nameOf(
        card.name,
        found[0] === undefined
          ? undefined
          : memberOf(found[0].place, found[0].match),
        '',
        h,
      ),
      h.div.class(`${lineClass} truncate`).children(cardDetails(card)),
      found.length === 0
        ? null
        : h.div.class('mt-1 flex flex-wrap gap-1').children(
            ...found.map(({ place, match }) => {
              const member = memberOf(place, match)
              const network = knownNetwork(place.network)
                ? networkName[place.network]
                : place.network
              return h.button
                .key(memberKey(member))
                .class(chipClass)
                .attrs({
                  type: 'button',
                  'aria-label': t('{card} is on {network} as {person}', {
                    card: card.name,
                    network,
                    person: match.person.name,
                  }),
                })
                .on('click', Message.ClickedMember({ member }))
                .children(
                  memberIcon(member, h),
                  h.span
                    .class('truncate')
                    .children(t('On {network}', { network })),
                )
            }),
          ),
    )
}

/** A label around a hidden input: the shell's own file picker. */
const vcfPicker = (h: H, look: string) =>
  h.label
    .class(
      `${look} has-focus-visible:outline-2 has-focus-visible:outline-tg-primary`,
    )
    .children(
      t('Import a .vcf file'),
      h.input
        .class('sr-only')
        .attrs({
          type: 'file',
          multiple: '',
          accept: '.vcf,text/vcard,text/x-vcard',
          'aria-label': t('Import a .vcf file'),
        })
        .on('change', ({ files }) => Message.ChoseVcfFiles({ files })),
    )

/** The ways contacts come in; `look` where they are an empty list's own. */
const importRow = (model: Model, h: H, look?: string) => {
  const button = look ?? rowButton
  return h.div
    .class(
      look === undefined
        ? '-mx-2 flex flex-wrap items-center gap-1'
        : 'flex flex-wrap items-center justify-center gap-2',
    )
    .children(
      hasPhoneBook()
        ? h.button
            .class(button)
            .attrs({ type: 'button' })
            .disabled(
              model.addressBook.busy || model.addressBook.phone === 'Asking',
            )
            .on('click', Message.ClickedImportPhone())
            .children(
              model.addressBook.phone === 'On'
                ? t('Read phone contacts again')
                : t('Import phone contacts'),
            )
        : null,
      // One of them is what to press: the phone's own contacts, where it has them.
      vcfPicker(h, hasPhoneBook() ? rowButton : button),
    )
}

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

/** The contacts that show for the panel's search. */
const shownContacts = (model: Model) => {
  const needle = model.addressBook.query.trim().toLowerCase()
  return model.addressBook.book.contacts
    .map((card, index) => ({ card, index }))
    .filter(
      ({ card }) =>
        needle === '' ||
        card.name.toLowerCase().includes(needle) ||
        cardDetails(card).toLowerCase().includes(needle),
    )
}

/** How the contacts of a phone or a file get here. */
const importHint = (model: Model): string =>
  accountsWith(model, 'phoneBook').length > 0
    ? t(
        'Turn on the contacts of an account’s phone in Settings → Contacts, or import a .vcf file: they stay on this device.',
      )
    : hasPhoneBook()
      ? t(
          'Import your phone’s contacts or a .vcf file: they stay on this device. Settings → Contacts says which networks may look for them.',
        )
      : t(
          'Import a .vcf file: its contacts stay on this device. Settings → Contacts says which networks may look for them.',
        )

const moreLine = (left: number, h: H) =>
  left <= 0
    ? null
    : h.p
        .class(`${lineClass} m-0 px-3 py-1`)
        .children(
          t('{value} more: search to find them', { value: String(left) }),
        )

/**
 * The Contacts panel: suggestions on top, then the people joined, the
 * contacts kept here, and whom the networks know.
 */
export const contactsPanel = (model: Model, h: H) => {
  if (!model.addressBook.open) {
    return null
  }
  const { book, query } = model.addressBook
  const contacts = shownContacts(model)
  const everyone = knownPeople(model)
  const known = matching(everyone, query)
  const nobody =
    book.contacts.length === 0 &&
    everyone.length === 0 &&
    book.people.length === 0 &&
    book.suggestions.length === 0
  const searched = book.contacts.length > 0 || everyone.length > 0
  return h.div.class(DIALOG.backdrop).children(
    h.div
      .class(DIALOG.form)
      .attrs({
        role: 'dialog',
        'aria-modal': 'true',
        'aria-label': t('Contacts'),
      })
      .children(
        h.div
          .class(DIALOG.head)
          .children(
            h.h2.class(DIALOG.title).children(t('Contacts')),
            closeButton(t('Close'), Message.ClosedContacts(), h),
          ),
        nobody ? null : importRow(model, h),
        !nobody && book.contacts.length === 0
          ? h.p
              .key('hint')
              .class(`${lineClass} m-0 mb-2`)
              .children(importHint(model))
          : null,
        ...statusLines(model, h),
        searched ? peopleSearch(model, h) : null,
        h.div.class('min-h-0 overflow-y-auto').children(
          book.suggestions.length === 0
            ? null
            : h.div.key('suggestions').children(
                h.h3.class(headingClass).children(t('Maybe the same person')),
                h.ul
                  .class(listClass)
                  .attr('aria-label', t('Suggestions'))
                  .children(
                    ...book.suggestions.map(s => suggestionRow(model, s, h)),
                  ),
              ),
          book.people.length === 0
            ? null
            : h.div.key('people').children(
                h.h3.class(headingClass).children(t('People')),
                h.ul
                  .class(listClass)
                  .attr('aria-label', t('People'))
                  .children(...book.people.map(p => personRow(model, p, h))),
              ),
          contacts.length === 0
            ? null
            : h.div.key('contacts').children(
                h.h3.class(headingClass).children(
                  t('Contacts ({length})', {
                    length: book.contacts.length,
                  }),
                ),
                h.ul
                  .class(listClass)
                  .attr('aria-label', t('Contacts'))
                  .children(
                    ...contacts
                      .slice(0, SHOWN_CONTACTS)
                      .map(({ card, index }) =>
                        contactRow(model, card, index, h),
                      ),
                  ),
                moreLine(contacts.length - SHOWN_CONTACTS, h),
              ),
          known.length === 0
            ? null
            : h.div.key('known').children(
                h.h3.class(headingClass).children(t('On your networks')),
                h.ul
                  .class(listClass)
                  .attr('aria-label', t('On your networks'))
                  .children(
                    ...known
                      .slice(0, SHOWN_CONTACTS)
                      .map((person, index) =>
                        knownRow(model, person, index, h),
                      ),
                  ),
                moreLine(known.length - SHOWN_CONTACTS, h),
              ),
          searched && contacts.length === 0 && known.length === 0
            ? h.p
                .key('no-match')
                .class(`${lineClass} m-0 px-3 py-4 text-center`)
                .attr('role', 'status')
                .children(t('Nobody by that name'))
            : null,
          nobody
            ? emptyState(
                {
                  icon: usersIcon(h),
                  title: t(
                    'Nobody yet. The people your networks know show here once you have a chat with them.',
                  ),
                  hint: importHint(model),
                  // Not while the kept ones are read: a file chosen from a
                  // button that then moves would be lost.
                  action:
                    !model.addressBook.loaded && model.addressBook.busy
                      ? null
                      : importRow(model, h, EMPTY_ACTION),
                },
                h,
              )
            : null,
        ),
      ),
  )
}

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
        'Chats with someone you joined across networks show as one row, with their networks to switch between in the chat.',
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
          vcfPicker(
            h,
            `${SHAPE.row} ${TYPE.row} ${TYPE.accent} cursor-pointer hover:bg-tg-hover`,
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

/** A person's other accounts, in their profile: one tap opens each. */
export const alsoOn = (
  model: Model,
  chatId: string,
  h: H,
): View.Input<Message> => {
  const person = personOfChat(model.addressBook.book.people, chatId)
  if (person === undefined) {
    return null
  }
  const self = person.members.find(m => m.chat === chatId)
  const others = person.members.filter(m => m.chat !== chatId)
  return profileGroup(
    { key: 'also-on', class: 'tg-profile-also', title: t('Also on') },
    [
      ...others.map(member =>
        h.button
          .key(memberKey(member))
          .class(`${SHAPE.row} cursor-pointer hover:bg-tg-hover`)
          .attrs({
            type: 'button',
            'aria-label': t('Open {member}', {
              member: memberLabel(model, member),
            }),
          })
          .on('click', Message.ClickedMember({ member }))
          .children(
            memberIcon(member, h, 'size-5 shrink-0 text-tg-muted'),
            h.span
              .class('min-w-0 flex-1')
              .children(
                h.span
                  .class('block truncate text-[15px]')
                  .children(member.name),
                h.span
                  .class(`block truncate ${lineClass}`)
                  .children(memberLabel(model, member)),
              ),
          ),
      ),
      self === undefined
        ? null
        : actionRow(
            {
              label: t('Not the same person'),
              disabled: model.addressBook.busy,
              message: Message.ClickedTakeOut({
                person: person.id,
                member: self,
              }),
            },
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
