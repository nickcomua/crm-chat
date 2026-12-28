import * as Effect from 'effect/Effect'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'
import type { Html } from 'effect/ui/html'

/**
 * The people the networks know, in the Contacts panel: whom this app has a
 * private chat with, and who is in a network's own contact list
 * (`contacts`). Each account is asked for its list when the panel opens; the
 * networks answer from what their client keeps. No number is looked up, and
 * nobody's contacts are kept: a phone's own (`phoneBook`) come only with
 * their switch in Settings → Contacts.
 */
import { accountName, accountsWith } from './accountManager'
import { type Member, chatsOf } from './addressBookState'
import { faceFor } from './chatFace'
import { FindContactChat } from './contactsView'
import { networkIcon, searchIcon } from './icons'
import type { Model } from './main'
import { Message } from './message'
import { type Network, networkName } from './networks'
import type { Contact } from './places'
import { listContacts } from './placesCalls'
import { locale, t } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

/** The private chats with people: not those the network calls bots. */
export const peopleChats = (
  model: Model,
  account: Model['accounts'][number],
): Model['accounts'][number]['chats'] =>
  account.chats.filter(
    ({ id, kind }) =>
      kind === 'Dialog' && faceFor(model.faces, id).bot !== true,
  )

/** Someone a network knows: by their chat, or else by the network's list. */
export type Known = {
  readonly account: string
  readonly network: Network
  readonly name: string
  readonly chat?: string
  readonly contact?: Contact
}

export const LoadKnown = Command.make(
  'LoadKnown',
  { args: { accountId: Schema.String } },
  ({ accountId }) =>
    Effect.tryPromise(() => listContacts(accountId)).pipe(
      Effect.match({
        onSuccess: contacts => Message.LoadedKnown({ accountId, contacts }),
        // The chats are there without it.
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)

/** Asks each connected account for its network's contact list. */
export const askKnown = ($: Step): Step => {
  const { model } = $
  const phones = accountsWith(model, 'phoneBook').map(({ id }) => id)
  return model.fixturePreview
    ? $
    : accountsWith(model, 'contacts')
        .filter(
          ({ id }) => model.connection[id] === 'Ready' && !phones.includes(id),
        )
        .reduce(
          (step, { id }) => step.run(LoadKnown.make({ accountId: id })),
          $,
        )
}

export const knownUpdates = {
  LoadedKnown: ($: Step, { accountId, contacts }: Of<'LoadedKnown'>): Step =>
    $.evolve({
      addressBook: book => ({
        ...book,
        known: { ...book.known, [accountId]: contacts },
      }),
    }),
  // Their chat, made where there is none yet; it is the panel that asked.
  ClickedKnown: ($: Step, { accountId, contact }: Of<'ClickedKnown'>): Step =>
    $.evolve({
      addressBook: book => ({ ...book, open: false, notice: '', error: '' }),
    }).run(FindContactChat.make({ accountId, contact })),
}

/**
 * Everyone the networks know, by name. Who is joined across networks, or was
 * found from the contacts here, is in the panel already. A contact with a
 * chat is one row: a list and a chat name a person alike, and do not always
 * give them one id, so each chat takes one contact of its name.
 */
export const knownPeople = (model: Model): ReadonlyArray<Known> => {
  const { book, known } = model.addressBook
  const listed = new Set([
    ...book.people.flatMap(chatsOf),
    ...book.matches.flatMap(({ found }) =>
      found.flatMap(({ person }) => person.chatId ?? []),
    ),
  ])
  const collator = new Intl.Collator(locale())
  return model.accounts
    .flatMap(account => {
      const { id, network } = account
      const chats = peopleChats(model, account)
      const names = chats.map(chat => chat.title.trim().toLowerCase())
      const contacts = (known[id] ?? []).filter(contact => {
        const at = names.indexOf(contact.name.trim().toLowerCase())
        if (at >= 0) {
          names.splice(at, 1)
        }
        return at < 0 && contact.name.trim() !== ''
      })
      return [
        ...chats
          .filter(chat => !listed.has(chat.id))
          .map((chat): Known => ({
            account: id,
            network,
            name: chat.title,
            chat: chat.id,
          })),
        ...contacts.map((contact): Known => ({
          account: id,
          network,
          name: contact.name,
          contact,
        })),
      ]
    })
    .sort((a, b) => collator.compare(a.name, b.name))
}

/** Those whose name or number has what is searched for. */
export const matching = (
  people: ReadonlyArray<Known>,
  query: string,
): ReadonlyArray<Known> => {
  const needle = query.trim().toLowerCase()
  return needle === ''
    ? people
    : people.filter(
        ({ name, contact }) =>
          name.toLowerCase().includes(needle) ||
          (contact?.phones ?? []).some(phone => phone.includes(needle)),
      )
}

const memberOf = ({ account, network, name, chat }: Known): Member => ({
  account,
  network,
  name,
  ...(chat === undefined ? {} : { chat }),
})

/** One of them: a click opens their chat. */
export const knownRow = (
  model: Model,
  person: Known,
  index: number,
  h: Html.H<Message>,
) => {
  const account = model.accounts.find(({ id }) => id === person.account)
  const twins =
    model.accounts.filter(({ network }) => network === person.network).length >
    1
  const network = networkName[person.network]
  const where =
    twins && account !== undefined
      ? `${network} · ${accountName(model, account)}`
      : network
  return h.li.key(`${person.account} ${person.chat ?? index}`).children(
    h.button
      .class(
        'flex min-h-11 w-full cursor-pointer items-center gap-3 rounded-tg-row border-0 bg-transparent px-3 py-1.5 text-left text-tg-text hover:bg-tg-hover',
      )
      .attrs({
        type: 'button',
        'aria-label': t('{member} on {network}', {
          member: person.name,
          network: where,
        }),
      })
      .on(
        'click',
        person.contact === undefined
          ? Message.ClickedMember({ member: memberOf(person) })
          : Message.ClickedKnown({
              accountId: person.account,
              contact: person.contact,
            }),
      )
      .children(
        networkIcon(h, person.network, 'size-5 shrink-0'),
        h.span
          .class('min-w-0 flex-1')
          .children(
            h.span.class('block truncate text-[15px]').children(person.name),
            h.span
              .class('block truncate text-[13px] text-tg-muted')
              .children(where),
          ),
      ),
  )
}

/** The panel's search, over everyone in it. */
export const peopleSearch = (model: Model, h: Html.H<Message>) =>
  h.label
    .key('search')
    .class(
      'mb-1 flex shrink-0 items-center gap-2 rounded-tg-card bg-tg-hover px-3 py-1.5 text-tg-muted',
    )
    .children(
      searchIcon(h),
      h.input
        .class(
          'min-w-0 flex-1 border-0 bg-transparent text-[15px] text-tg-text outline-none',
        )
        .attrs({
          type: 'search',
          placeholder: t('Search contacts'),
          'aria-label': t('Search contacts'),
        })
        .value(model.addressBook.query)
        .on('input', ({ value }) => Message.UpdatedPeopleQuery({ value })),
    )
