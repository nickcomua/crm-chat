import * as Option from 'effect/Option'
import type { Html } from 'effect/ui/html'

import { accountName } from './accountManager'
import { contactNameOf } from './contactBook'
/**
 * What people.ts shows: "Search on networks" and the people it found, the
 * same in the New chat dialog, the people asking with the message requests, a private chat's person in its
 * profile, and the New group dialog. Every person's buttons come from
 * `Person.actions`, whatever the network.
 */
import { DIALOG, closeButton } from './dialogParts'
import { globeIcon } from './icons'
import type { Model } from './main'
import { Message } from './message'
import { networkName, networkOfChat } from './networks'
import {
  type Person,
  type PersonAction,
  actionLabel,
  actionQuestion,
  asksFirst,
  groupAccounts,
  isBusy,
  isSearching,
  peopleAccounts,
  relationLabel,
} from './people'
import { headButton } from './profileParts'
import { emojiText } from './richText'
import { pickRow } from './settingsParts'
import { whoButton, whoFace } from './whoButton'
import { t } from './words'

const smallButton =
  'cursor-pointer rounded-tg-pill border border-tg-border bg-transparent px-3 py-1 text-[13px] font-medium text-tg-primary hover:bg-tg-hover disabled:opacity-50'
const sectionTitle = 'px-4 pt-3 pb-1 text-[14px] font-semibold text-tg-muted'

const accountLabel = (model: Model, accountId: string): string => {
  const account = model.accounts.find(known => known.id === accountId)
  return account === undefined ? '' : accountName(model, account)
}

/** What can be done about someone, a button each. */
export const personButtons = (
  model: Model,
  accountId: string,
  person: Person,
  h: Html.H<Message>,
  look = smallButton,
) =>
  (person.actions ?? []).map(action =>
    h.button
      .key(action)
      .class(look)
      .attrs({ type: 'button' })
      .disabled(isBusy(model, accountId, person.user))
      .on('click', pressed(accountId, person, action))
      .children(t(actionLabel[action])),
  )

/**
 * A person's row: their letter, name, username and what the account is to
 * them, then Message (where asked) and their buttons.
 */
export const personCard = (
  model: Model,
  accountId: string,
  person: Person,
  message: boolean,
  h: Html.H<Message>,
) => {
  const busy = isBusy(model, accountId, person.user)
  const relation = t(relationLabel[person.relation])
  const details = [
    person.username === undefined || person.username === ''
      ? ''
      : `@${person.username}`,
    relation,
  ].filter(part => part !== '')
  return h.li
    .key(`${accountId} ${person.user}`)
    .class(
      'tg-person flex flex-wrap items-center gap-3 rounded-tg-row px-3 py-2',
    )
    .attrs({ 'aria-label': person.name })
    .children(
      whoButton(
        {
          accountId,
          id: person.user,
          name: person.name,
          ...(person.photo === undefined ? {} : { photo: person.photo }),
          ...(person.mini === undefined ? {} : { mini: person.mini }),
        },
        'flex min-w-0 flex-1 items-center gap-3 border-0 bg-transparent p-0 text-left text-tg-text',
        h,
      ).children(
        whoFace(model, accountId, person, 'size-11 text-[17px]', h),
        h.span
          .class('min-w-0 flex-1')
          .children(
            h.span
              .class('block truncate text-[15px] font-medium')
              .children(...emojiText(person.name, h)),
            details.length === 0
              ? null
              : h.span
                  .class(
                    'tg-person-relation block truncate text-[13px] text-tg-muted',
                  )
                  .children(details.join(' · ')),
          ),
      ),
      h.div.class('flex flex-wrap gap-1').children(
        message
          ? h.button
              .class(smallButton)
              .attrs({ type: 'button' })
              .disabled(busy)
              .on(
                'click',
                Message.ClickedPersonMessage({ accountId, user: person.user }),
              )
              .children(t('Message##write'))
          : null,
        ...personButtons(model, accountId, person, h),
      ),
    )
}

/** Which account's network to ask; nothing where there is but one. */
const whereToSearch = (model: Model, h: Html.H<Message>) => {
  const accounts = peopleAccounts(model)
  return accounts.length < 2
    ? null
    : pickRow(
        {
          label: t('Where to search'),
          value: model.people.where,
          options: [
            ['', t('All networks')],
            ...accounts.map(
              account => [account.id, accountName(model, account)] as const,
            ),
          ],
        },
        accountId => Message.ChangedPeopleWhere({ accountId }),
        h,
      )
}

/** What each account's network answered to the last search. */
const foundPeople = (model: Model, h: Html.H<Message>) =>
  h.div
    .attrs({
      role: 'region',
      'aria-label': t('People on the networks'),
    })
    .children(
      ...model.people.found.map(found =>
        h.div.key(found.accountId).children(
          h.div.class(sectionTitle).children(
            t('People on {account}', {
              account: accountLabel(model, found.accountId),
            }),
          ),
          found.status === 'Loading'
            ? h.p
                .class('m-0 px-4 py-1 text-[14px] text-tg-muted')
                .attr('role', 'status')
                .children(t('Searching…'))
            : found.status === 'Failed'
              ? h.p
                  .class('m-0 px-4 py-1 text-[14px] text-tg-danger')
                  .children(found.error ?? t('The search failed'))
              : found.people.length === 0
                ? h.p
                    .class('m-0 px-4 py-1 text-[14px] text-tg-muted')
                    .children(t('Nobody found'))
                : h.ul
                    .class('m-0 list-none px-2 py-0')
                    .children(
                      ...found.people.map(person =>
                        personCard(model, found.accountId, person, true, h),
                      ),
                    ),
        ),
      ),
    )

/**
 * The New chat dialog: someone by name, username or number, on the picked
 * networks, asked at Find and not while it is typed. Message opens the chat.
 */
export const newChatDialog = (model: Model, h: Html.H<Message>) =>
  Option.match(model.people.newChat, {
    onNone: () => null,
    onSome: typed => {
      const query = typed.trim()
      const { people } = model
      return h.div.class(DIALOG.backdrop).children(
        h.div
          .class(DIALOG.ask)
          .attrs({
            role: 'dialog',
            'aria-modal': 'true',
            'aria-label': t('New chat'),
          })
          .children(
            h.h2.class(DIALOG.titleAlone).children(t('New chat')),
            whereToSearch(model, h),
            h.form
              .class('flex items-center gap-1')
              .on('submit', Message.SubmittedNewChat(), {
                preventDefault: true,
              })
              .children(
                h.input
                  .class(
                    'min-w-0 flex-1 rounded-tg-field border border-tg-border bg-transparent px-3 py-2 text-[15px] text-tg-text outline-none focus:border-tg-primary',
                  )
                  .attrs({
                    type: 'text',
                    autofocus: '',
                    autocomplete: 'off',
                    placeholder: t('Name, username or number'),
                    'aria-label': t('Name, username or number'),
                  })
                  .value(typed)
                  .on('input', ({ value }) =>
                    Message.ChangedNewChat({ query: value }),
                  ),
                h.button
                  .class(DIALOG.button)
                  .attrs({ type: 'submit' })
                  .disabled(query === '' || isSearching(people, query))
                  .children(t('Find')),
              ),
            h.div
              .class('-mx-2 min-h-0 overflow-y-auto')
              .children(
                query !== '' && people.query === query
                  ? foundPeople(model, h)
                  : null,
              ),
            h.div
              .class(DIALOG.actions)
              .children(
                h.button
                  .class(DIALOG.button)
                  .attrs({ type: 'button' })
                  .on('click', Message.ClosedNewChat())
                  .children(t('Cancel')),
              ),
          ),
      )
    },
  })

/**
 * "Search on networks" under the search's own results, then what each
 * account's network found. Shown while something is typed and an account
 * finds people.
 */
export const networkSearch = (model: Model, h: Html.H<Message>) => {
  const query = model.query.trim()
  if (query === '' || peopleAccounts(model).length === 0) {
    return null
  }
  return h.div
    .key('network-search')
    .class('tg-network-search')
    .children(
      h.button
        .class(
          'tg-search-networks mx-2 mt-2 flex min-h-11 w-[calc(100%-1rem)] cursor-pointer items-center gap-3 rounded-tg-row border-0 bg-transparent px-3 py-2 text-left text-[15px] font-medium text-tg-primary hover:bg-tg-hover',
        )
        .attrs({ type: 'button' })
        .on('click', Message.ClickedSearchNetworks())
        .children(
          h.span
            .class('flex size-6 shrink-0 items-center justify-center')
            .attr('aria-hidden', 'true')
            .children(globeIcon(h)),
          h.span
            .class('min-w-0 flex-1 wrap-anywhere')
            .children(t('Search on networks for “{query}”', { query })),
        ),
      whereToSearch(model, h),
      model.people.query === query ? foundPeople(model, h) : null,
    )
}

/** Those asking the accounts, and those they asked, with the requests. */
export const askingList = (model: Model, h: Html.H<Message>) =>
  model.people.asking.length === 0
    ? null
    : h.div
        .key('asking')
        .attrs({ role: 'region', 'aria-label': t('Friend requests') })
        .children(
          h.h3
            .class('m-0 px-3 pt-3 pb-1 text-[15px] font-semibold')
            .children(t('Friend requests')),
          h.ul
            .class('m-0 list-none p-0')
            .children(
              ...model.people.asking.map(({ accountId, person }) =>
                personCard(model, accountId, person, false, h),
              ),
            ),
        )

/** How many wait among the friend requests: those asking the account. */
export const askingCount = (model: Model): number =>
  model.people.asking.filter(entry => entry.person.relation === 'asks').length

/** What the account is to a private chat's person: friends, asked, … */
export const profileRelation = (model: Model, chatId: string): string => {
  const person = model.people.ofChat[chatId]
  return person === undefined || (person.actions ?? []).length === 0
    ? ''
    : t(relationLabel[person.relation])
}

/** The buttons under a person's name in their profile. */
export const profilePerson = (
  model: Model,
  chatId: string,
  h: Html.H<Message>,
) => {
  const person = model.people.ofChat[chatId]
  const accountId = chatId.slice(0, chatId.indexOf(':'))
  if (person === undefined || (person.actions ?? []).length === 0) {
    return null
  }
  return h.div
    .key('person')
    .class('tg-profile-person flex flex-wrap justify-center gap-2 pt-3')
    .children(...personButtons(model, accountId, person, h, headButton))
}

/** What a person's button does: at once, or once the person is sure. */
const pressed = (
  accountId: string,
  person: Person,
  action: PersonAction,
): Message =>
  asksFirst(action)
    ? Message.AskedPersonAction({
        accountId,
        user: person.user,
        name: person.name,
        action,
      })
    : Message.ClickedPersonAction({ accountId, user: person.user, action })

/** Blocking someone, or letting a friend go, asks first. */
export const personQuestion = (model: Model, h: Html.H<Message>) =>
  Option.match(model.people.question, {
    onNone: () => null,
    onSome: ({ accountId, user, name, action }) => {
      const network = networkName[networkOfChat(model, `${accountId}:`)]
      const title = actionQuestion(action, name)
      return h.div.class(DIALOG.backdrop).children(
        h.div
          .class(DIALOG.ask)
          .attrs({ role: 'dialog', 'aria-modal': 'true', 'aria-label': title })
          .children(
            h.h2.class(DIALOG.titleAlone).children(title),
            h.p.class('m-0 mb-4 text-[15px] wrap-anywhere').children(
              action === 'block'
                ? t('{name} will not be able to write to you on {network}.', {
                    name,
                    network,
                  })
                : t(
                    'You and {name} will no longer be connected on {network}.',
                    { name, network },
                  ),
            ),
            h.div
              .class(DIALOG.actions)
              .children(
                h.button
                  .class(DIALOG.button)
                  .attrs({ type: 'button' })
                  .on('click', Message.ClosedPersonQuestion())
                  .children(t('Cancel')),
                h.button
                  .class(DIALOG.danger)
                  .attrs({ type: 'button' })
                  .on(
                    'click',
                    Message.ClickedPersonAction({ accountId, user, action }),
                  )
                  .children(t(actionLabel[action])),
              ),
          ),
      )
    },
  })

/**
 * Deleting a message request asks first: the message is all there is of the
 * person, and nothing brings it back.
 */
export const deleteRequestDialog = (model: Model, h: Html.H<Message>) => {
  const chatId = Option.getOrUndefined(model.people.deletingRequest)
  const face = model.requests.faces.find(item => item.id === chatId)
  if (chatId === undefined || face === undefined) {
    return null
  }
  const name = contactNameOf(model, chatId) ?? face.title ?? t('this person')
  const network = networkName[networkOfChat(model, chatId)]
  return h.div.class(DIALOG.backdrop).children(
    h.div
      .class(DIALOG.ask)
      .attrs({
        role: 'dialog',
        'aria-modal': 'true',
        'aria-label': t('Delete the request?'),
      })
      .children(
        h.h2.class(DIALOG.titleAlone).children(t('Delete the request?')),
        h.p
          .class('m-0 mb-4 text-[15px] wrap-anywhere')
          .children(
            ...emojiText(
              t(
                'The message from {name} goes from {network}, and they are not told.',
                { name, network },
              ),
              h,
            ),
          ),
        h.div
          .class(DIALOG.actions)
          .children(
            h.button
              .class(DIALOG.button)
              .attrs({ type: 'button' })
              .on('click', Message.ClosedDeleteRequest())
              .children(t('Cancel')),
            h.button
              .class(DIALOG.danger)
              .attrs({ type: 'button' })
              .on('click', Message.ClickedDeleteRequest({ chatId }))
              .children(t('Delete')),
          ),
      ),
  )
}

/**
 * New group: which account (when several make groups), the title, and the
 * people of the account's private chats to tick.
 */
export const newGroupDialog = (model: Model, h: Html.H<Message>) =>
  Option.match(model.people.newGroup, {
    onNone: () => null,
    onSome: group => {
      const accounts = groupAccounts(model)
      const account = model.accounts.find(known => known.id === group.accountId)
      const chats = (account?.chats ?? []).filter(
        chat => chat.kind === 'Dialog',
      )
      const top = group.top.flatMap(id => chats.filter(chat => chat.id === id))
      const rest = chats.filter(chat => !group.top.includes(chat.id))
      const row = (chat: (typeof chats)[number]) =>
        h.li.key(chat.id).children(
          h.label
            .class(
              'flex cursor-pointer items-center gap-3 rounded-tg-item px-2 py-2 text-[15px] hover:bg-tg-hover',
            )
            .children(
              h.input
                .class('size-[1.1rem] accent-[var(--tg-primary)]')
                .attrs({ type: 'checkbox' })
                .prop('checked', group.picked.includes(chat.id))
                .disabled(group.busy)
                .on(
                  'change',
                  Message.ToggledNewGroupMember({ chatId: chat.id }),
                ),
              ...emojiText(chat.title, h),
            ),
        )
      return h.div.class(DIALOG.backdrop).children(
        h.div
          .class(DIALOG.form)
          .attrs({
            role: 'dialog',
            'aria-modal': 'true',
            'aria-label': t('New group'),
          })
          .children(
            h.div
              .class(DIALOG.head)
              .children(
                h.h2.class(DIALOG.title).children(t('New group')),
                closeButton(t('Close'), Message.ClosedNewGroup(), h),
              ),
            accounts.length < 2
              ? null
              : h.select
                  .class(
                    'mb-3 rounded-tg-field border border-tg-border bg-tg-panel px-2 py-2 text-[14px] text-tg-text',
                  )
                  .attrs({ 'aria-label': t('Account') })
                  .disabled(group.busy)
                  .on('change', ({ value }) =>
                    Message.ChangedNewGroupAccount({ accountId: value }),
                  )
                  .children(
                    ...accounts.map(known =>
                      h.option
                        .key(known.id)
                        .attrs({ value: known.id })
                        .prop('selected', known.id === group.accountId)
                        .children(accountName(model, known)),
                    ),
                  ),
            h.label
              .class('mb-3 flex flex-col gap-1 text-[13px] text-tg-muted')
              .children(
                t('Group name'),
                h.input
                  .class(
                    'w-full min-w-0 rounded-tg-field border border-tg-border bg-transparent px-3 py-2 text-[15px] text-tg-text outline-none focus:border-tg-primary',
                  )
                  .attrs({
                    type: 'text',
                    'aria-label': t('Group name'),
                  })
                  .value(group.title)
                  .disabled(group.busy)
                  .on('input', ({ value }) =>
                    Message.ChangedNewGroupTitle({ title: value }),
                  ),
              ),
            h.div
              .class('mb-1 text-[14px] font-semibold text-tg-muted')
              .children(t('Add members')),
            chats.length === 0
              ? h.p
                  .class('m-0 py-2 text-[14px] text-tg-muted')
                  .children(t('No private chats on this account yet'))
              : h.div.class('min-h-0 flex-1 overflow-y-auto').children(
                  top.length === 0
                    ? null
                    : h.div
                        .key('top')
                        .class('mb-1 border-b border-tg-border pb-1')
                        .children(
                          h.div
                            .class('px-2 pt-1 text-[13px] text-tg-muted')
                            .children(t('You write to most')),
                          h.ul
                            .class('m-0 list-none p-0')
                            .attrs({ 'aria-label': t('You write to most') })
                            .children(...top.map(row)),
                        ),
                  h.ul
                    .key('rest')
                    .class('m-0 list-none p-0')
                    .children(...rest.map(row)),
                ),
            group.error === undefined
              ? null
              : h.p
                  .class('m-0 mt-2 text-[14px] text-tg-danger')
                  .attr('role', 'alert')
                  .children(group.error),
            h.div.class(DIALOG.actions).children(
              h.button
                .class(DIALOG.button)
                .attrs({ type: 'button' })
                .disabled(
                  group.busy ||
                    group.title.trim() === '' ||
                    group.picked.length === 0,
                )
                .on('click', Message.ClickedCreateGroup())
                .children(group.busy ? t('Creating…') : t('Create')),
            ),
          ),
      )
    },
  })
