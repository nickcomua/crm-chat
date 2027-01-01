/**
 * The page as it is drawn: everybody by the name the person has for them in
 * Contacts (docs/plans/contacts.md), in every list of people the Model keeps:
 * a group's members, who reacted, read or voted, stories, requests, blocked
 * people, who is typing. The Model keeps the networks' own names, by which
 * it goes on; a profile shows those (`who.page`, `people.ofChat`), and names
 * inside messages are looked up where they are drawn (`calledIn`).
 */
import * as Option from 'effect/Option'

import { type Book } from './addressBookState'
import { kept, nameOfSender, namesAnyone, withNames } from './contactBook'
import type { Model } from './main'
import { accountOfChat } from './networks'

type Known = {
  readonly accounts: Model['accounts']
  readonly addressBook: { readonly book: Book }
}

const known = (accounts: Model['accounts'], book: Book): Known => ({
  accounts,
  addressBook: { book },
})

/** The same list where nothing in it changed: what is drawn from it need not
 *  be worked out again. */
const each = <A>(
  list: ReadonlyArray<A>,
  change: (one: A) => A,
): ReadonlyArray<A> => {
  let changed = false
  const next = list.map(one => {
    const other = change(one)
    changed ||= other !== one
    return other
  })
  return changed ? next : list
}

const put = <A extends object, K extends keyof A>(
  of: A,
  key: K,
  value: A[K],
): A => (of[key] === value ? of : { ...of, [key]: value })

const inside = <A>(
  option: Option.Option<A>,
  change: (value: A) => A,
): Option.Option<A> => {
  if (Option.isNone(option)) {
    return option
  }
  const next = change(option.value)
  return next === option.value ? option : Option.some(next)
}

/** Somebody by their contact's name, by the id the network gave. */
const call = <P extends { readonly name: string }>(
  of: Known,
  accountId: string,
  id: string,
  one: P,
): P => put<P, 'name'>(one, 'name', nameOfSender(of, accountId, id, one.name))

/** The same for those a network lists as `user`. */
const users =
  (of: Known, accountId: string) =>
  <P extends { readonly user: string; readonly name: string }>(one: P): P =>
    call(of, accountId, one.user, one)

/** The same for those it lists as `id`. */
const senders =
  (of: Known, accountId: string) =>
  <P extends { readonly id: string; readonly name: string }>(one: P): P =>
    call(of, accountId, one.id, one)

const people = kept(
  (state: Model['people'], accounts: Model['accounts'], book: Book) => {
    const of = known(accounts, book)
    const found = each(state.found, one =>
      put(one, 'people', each(one.people, users(of, one.accountId))),
    )
    const asking = each(state.asking, one =>
      put(one, 'person', users(of, one.accountId)(one.person)),
    )
    const members = inside(state.members, one =>
      put(
        one,
        'list',
        each(
          one.list,
          users(of, accountOfChat(accounts, one.chatId)?.id ?? ''),
        ),
      ),
    )
    const question = inside(state.question, one =>
      users(of, one.accountId)(one),
    )
    return put(
      put(
        put(put(state, 'found', found), 'asking', asking),
        'members',
        members,
      ),
      'question',
      question,
    )
  },
)

const activity = kept(
  (state: Model['activity'], accounts: Model['accounts'], book: Book) => {
    const of = known(accounts, book)
    let changed = false
    const chats = Object.fromEntries(
      Object.entries(state.chats).map(([chatId, shown]) => {
        const accountId = accountOfChat(accounts, chatId)?.id ?? ''
        const next = each(shown, one => call(of, accountId, one.senderId, one))
        changed ||= next !== shown
        return [chatId, next]
      }),
    )
    return changed ? { ...state, chats } : state
  },
)

const stories = kept(
  (state: Model['stories'], accounts: Model['accounts'], book: Book) => {
    const of = known(accounts, book)
    const authors = each(state.authors, one =>
      put(one, 'person', users(of, one.accountId)(one.person)),
    )
    const viewer = inside(state.viewer, one => {
      const accountId = one.order[one.at]?.accountId ?? ''
      const seen = put(
        one,
        'stories',
        each(one.stories, story =>
          story.viewers === undefined
            ? story
            : put(
                story,
                'viewers',
                put(
                  story.viewers,
                  'people',
                  each(story.viewers.people, senders(of, accountId)),
                ),
              ),
        ),
      )
      return one.person === undefined
        ? seen
        : put(seen, 'person', users(of, accountId)(one.person))
    })
    const draft = inside(state.draft, one =>
      put(
        one,
        'audience',
        put(
          one.audience,
          'people',
          each(one.audience.people, senders(of, one.accountId)),
        ),
      ),
    )
    return put(
      put(put(state, 'authors', authors), 'viewer', viewer),
      'draft',
      draft,
    )
  },
)

const rooms = kept(
  (state: Model['rooms'], accounts: Model['accounts'], book: Book) => {
    const of = known(accounts, book)
    return put(
      state,
      'panel',
      inside(state.panel, panel => {
        const name = senders(of, panel.accountId)
        const lists = put(
          put(
            put(
              panel,
              'members',
              each(panel.members, one => put(one, 'user', name(one.user))),
            ),
            'asks',
            each(panel.asks, one => put(one, 'user', name(one.user))),
          ),
          'log',
          each(panel.log, one => put(one, 'who', name(one.who))),
        )
        return panel.member === undefined
          ? lists
          : put(
              lists,
              'member',
              put(panel.member, 'user', name(panel.member.user)),
            )
      }),
    )
  },
)

const accountPanel = kept(
  (state: Model['accountPanel'], accounts: Model['accounts'], book: Book) => {
    const of = known(accounts, book)
    return inside(state, panel => {
      const name = users(of, panel.accountId)
      const privacy = inside(panel.privacy, settings =>
        each(settings, one => {
          const always =
            one.always === undefined
              ? one
              : put(one, 'always', each(one.always, name))
          return one.never === undefined
            ? always
            : put(always, 'never', each(one.never, name))
        }),
      )
      const blocked = inside(panel.blocked, page =>
        put(page, 'blocked', each(page.blocked, name)),
      )
      return put(
        put(put(panel, 'privacy', privacy), 'blocked', blocked),
        'found',
        each(panel.found, name),
      )
    })
  },
)

const reactors = kept(
  (state: Model['reactors'], accounts: Model['accounts'], book: Book) =>
    inside(state, one =>
      put(
        one,
        'people',
        each(
          one.people,
          senders(
            known(accounts, book),
            accountOfChat(accounts, one.chatId)?.id ?? '',
          ),
        ),
      ),
    ),
)

const roster = kept(
  (state: Model['roster'], accounts: Model['accounts'], book: Book) =>
    inside(state, one => {
      const name = senders(
        known(accounts, book),
        accountOfChat(accounts, one.of.chatId)?.id ?? '',
      )
      return put(
        one,
        'people',
        each(one.people, person => put(person, 'who', name(person.who))),
      )
    }),
)

// What a pick puts into the message stays the network's own: it is taken
// from the Model, by its place in the list.
const suggestions = kept(
  (
    state: Model['suggestions'],
    accountId: string,
    accounts: Model['accounts'],
    book: Book,
  ) =>
    inside(state, one =>
      put(
        one,
        'people',
        each(one.people, users(known(accounts, book), accountId)),
      ),
    ),
)

export const drawnNames = (model: Model): Model => {
  const { accounts } = model
  const { book } = model.addressBook
  if (!namesAnyone(book)) {
    // Two own accounts' chat is called by both with no contacts either.
    return withNames(model)
  }
  const chat = Option.getOrElse(model.maybeOpenChatId, () => '')
  const account = accountOfChat(accounts, chat)?.id ?? model.selectedAccountId
  const steps: ReadonlyArray<(of: Model) => Model> = [
    of => put(of, 'people', people(of.people, accounts, book)),
    of => put(of, 'activity', activity(of.activity, accounts, book)),
    of => put(of, 'stories', stories(of.stories, accounts, book)),
    of => put(of, 'rooms', rooms(of.rooms, accounts, book)),
    of =>
      put(of, 'accountPanel', accountPanel(of.accountPanel, accounts, book)),
    of => put(of, 'reactors', reactors(of.reactors, accounts, book)),
    of => put(of, 'roster', roster(of.roster, accounts, book)),
    of =>
      put(
        of,
        'suggestions',
        suggestions(of.suggestions, account, accounts, book),
      ),
  ]
  // The chats last: until then the lists are found by the Model's own.
  return withNames(steps.reduce((of, step) => step(of), model))
}
