/**
 * Connecting by hand (docs/plans/contacts.md), from both sides: a contact
 * page looks for an account of theirs among everybody the networks know, and
 * a chat or a profile looks for whose contact it is, or makes a new one.
 * Also what a profile has right under the name: the same person's other
 * accounts, each a press away, and the way to their contact page.
 */
import * as Option from 'effect/Option'
import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'
import { VirtualList } from 'effect/ui/kit'

import { networkLabel, usernameShown } from './accountLabels'
import {
  type Member,
  PeopleRequest,
  type Whom,
  memberKey,
} from './addressBookState'
import {
  type Entry,
  contactList,
  contactOf,
  entryOf,
  entryOfMember,
  idsOf,
  isFound,
  isMemberFound,
  likeness,
  membersByName,
  whomOf,
} from './contactBook'
import {
  asOwn,
  cutLabel,
  entryFace,
  memberFace,
  memberIcon,
  networksOfEntry,
  shortOf,
  whereOf,
} from './contactParts'
import { networkChips } from './contactsPage'
import { DIALOG, closeButton } from './dialogParts'
import { personIcon, plusIcon, searchIcon, userPlusIcon } from './icons'
import type { Model } from './main'
import { Message } from './message'
import { networksOf } from './networks'
import { headButton } from './profileParts'
import { emojiText } from './richText'
import { TYPE, searchField } from './settingsParts'
import { PRESS_WHOLE } from './whoButton'
import { t } from './words'

type H = Html.H<Message>

const connected = (whom: ReadonlyArray<Whom>): Message =>
  Message.AskedPeople({ request: PeopleRequest.Join({ whom }) })

/** Somebody to choose, or a heading over some of them. */
type Line =
  | { readonly _tag: 'Heading'; readonly text: string }
  | {
      readonly _tag: 'Choice'
      readonly key: string
      readonly name: string
      readonly more: string
      readonly face: View.Input<Message>
      readonly sign: View.Input<Message>
      readonly message: Message
    }

type Choice = {
  readonly like: number
  readonly line: () => Extract<Line, { readonly _tag: 'Choice' }>
}

/** Those named alike on top, while nothing is searched for. */
const inOrder = (
  choices: ReadonlyArray<Choice>,
  searched: boolean,
): ReadonlyArray<Choice | string> => {
  const alike = searched ? [] : choices.filter(({ like }) => like > 0)
  if (alike.length === 0) {
    return choices
  }
  const first = [...alike].sort((a, b) => b.like - a.like).slice(0, 8)
  return [
    t('Similar names'),
    ...first,
    t('Everyone'),
    ...choices.filter(choice => !first.includes(choice)),
  ]
}

const accountChoices = (
  model: Model,
  who: Entry,
  query: string,
  network: string,
  h: H,
): ReadonlyArray<Choice> => {
  const theirs = new Set(who.members.flatMap(idsOf))
  return membersByName(model)
    .filter(
      member =>
        (network === '' || member.network === network) &&
        !idsOf(member).some(id => theirs.has(id)) &&
        isMemberFound(member, query),
    )
    .map(member => ({
      like: likeness(who.name, member.name),
      line: () => {
        const entry = entryOfMember(model, member)
        // Theirs already: connecting makes the two contacts one.
        const taken =
          entry !== undefined && entry.members.length + entry.cards.length > 1
            ? t('With {name}', { name: entry.name })
            : ''
        return {
          _tag: 'Choice' as const,
          key: memberKey(member),
          name: member.name,
          more: [
            networkLabel(member.network),
            // Two of one name on a network are told apart by it.
            usernameShown(member.network, member.username ?? '') ||
              (member.phones?.[0] ?? ''),
            asOwn(model, member),
            taken,
          ]
            .filter(part => part !== '')
            .join(' · '),
          face: memberFace(model, member, member.name, 'size-11', h),
          sign: memberIcon(member, h, 'size-4 shrink-0'),
          message: connected([whomOf(who), { member }]),
        }
      },
    }))
}

const contactChoices = (
  model: Model,
  who: Entry,
  query: string,
  h: H,
): ReadonlyArray<Choice> =>
  contactList(model)
    .filter(entry => entry.key !== who.key && isFound(entry, query))
    .map(entry => ({
      like: likeness(who.name, entry.name),
      line: () => ({
        _tag: 'Choice' as const,
        key: entry.key,
        name: entry.name,
        more: [
          entry.phones[0]?.value ?? '',
          ...networksOfEntry(entry).map(networkLabel),
        ]
          .filter(part => part !== '')
          .join(' · '),
        face: entryFace(model, entry, 'size-11', h),
        sign: null,
        message: connected([whomOf(entry), whomOf(who)]),
      }),
    }))

const ROW =
  'flex min-h-[3.75rem] w-full cursor-pointer items-center gap-3 rounded-tg-row border-0 bg-transparent px-3 py-2 text-left text-tg-text hover:bg-tg-hover focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-tg-primary disabled:opacity-50'

const choiceRow = (
  line: Extract<Line, { readonly _tag: 'Choice' }>,
  busy: boolean,
  h: H,
) =>
  h.button
    .class(`contact-row ${ROW} ${PRESS_WHOLE}`)
    .attrs({
      type: 'button',
      'aria-label': t('Connect {name}, {where}', {
        name: line.name,
        where: line.more,
      }),
    })
    .disabled(busy)
    .on('click', line.message)
    .children(
      line.face,
      h.span
        .class('min-w-0 flex-1')
        .children(
          h.span
            .class('block truncate text-[16px] leading-6 font-medium')
            .children(...emojiText(line.name, h)),
          h.span
            .class(`block truncate leading-5 ${TYPE.detail}`)
            .children(line.more),
        ),
      line.sign,
    )

/** Whom to connect, over whatever is open. */
export const connectDialog = (model: Model, h: H) => {
  const connecting = Option.getOrUndefined(model.addressBook.connecting)
  const who =
    connecting === undefined ? undefined : entryOf(model, connecting.who)
  if (connecting === undefined || who === undefined) {
    return null
  }
  const { to, query, network } = connecting
  const toAccount = to === 'account'
  const title = toAccount
    ? t('Connect an account to {name}', { name: who.name })
    : t('Whose account is this?')
  const lines = inOrder(
    toAccount
      ? accountChoices(model, who, query, network, h)
      : contactChoices(model, who, query, h),
    query.trim() !== '',
  )
  const lineAt = (index: number): Line | undefined => {
    const line = lines[index]
    return line === undefined
      ? undefined
      : typeof line === 'string'
        ? { _tag: 'Heading', text: line }
        : line.line()
  }
  const label = toAccount ? t('Search people') : t('Search contacts')
  return h.div
    .key('connect')
    .class(DIALOG.backdrop)
    .children(
      h.div
        .class(`${DIALOG.list} h-[min(38rem,calc(100dvh-2rem))]`)
        .attrs({ role: 'dialog', 'aria-modal': 'true', 'aria-label': title })
        .children(
          h.div
            .class(DIALOG.listHead)
            .children(
              h.h2.class(DIALOG.title).children(...emojiText(title, h)),
              closeButton(t('Close'), Message.ClosedContactDialog(), h),
            ),
          h.div
            .key('search')
            .class('shrink-0 px-3 pb-2')
            .children(
              searchField(
                { label, value: query },
                value => Message.ChangedConnecting({ query: value }),
                searchIcon(h),
                h,
              ),
            ),
          toAccount
            ? networkChips(
                networksOf(model.accounts),
                network,
                chosen => Message.ChangedConnecting({ network: chosen }),
                h,
              )
            : h.div
                .key('new')
                .class('shrink-0 px-1')
                .children(
                  h.button
                    .class(`${ROW} ${TYPE.accent}`)
                    .attrs({ type: 'button' })
                    .on(
                      'click',
                      Message.OpenedContactDraft({ of: whomOf(who) }),
                    )
                    .children(
                      h.span
                        .class(
                          'flex size-11 shrink-0 items-center justify-center rounded-tg-avatar bg-tg-hover',
                        )
                        .children(plusIcon(h)),
                      h.span
                        .class('text-[16px] font-medium')
                        .children(t('New contact')),
                    ),
                ),
          lines.length === 0
            ? h.p
                .key('none')
                .class('m-0 px-6 py-8 text-center text-[15px] text-tg-muted')
                .attr('role', 'status')
                .children(t('Nobody by that name'))
            : VirtualList(h, {
                key: `connect ${network} ${query.trim()}`,
                props: {
                  itemSize: 60,
                  sizes: lines.map(line =>
                    typeof line === 'string' ? 36 : 60,
                  ),
                  count: lines.length,
                  initialCount: 12,
                },
                view: list =>
                  list
                    .viewport(
                      h.div.class(
                        'tg-scroll min-h-0 flex-1 overflow-y-auto overscroll-contain px-1 pb-3',
                      ),
                    )
                    .children(
                      list
                        .list(
                          h.ul
                            .class('m-0 list-none p-0')
                            .attr('aria-label', title),
                        )
                        .children(
                          list.items.flatMap(index => {
                            const line = lineAt(index)
                            return line === undefined
                              ? []
                              : [
                                  list
                                    .item({
                                      element: h.li.key(
                                        line._tag === 'Heading'
                                          ? `heading ${line.text}`
                                          : line.key,
                                      ),
                                      index,
                                    })
                                    .children(
                                      line._tag === 'Heading'
                                        ? h.div
                                            .class(
                                              `flex h-9 items-end px-3 pb-1 ${TYPE.heading} text-tg-muted`,
                                            )
                                            .children(line.text)
                                        : choiceRow(
                                            line,
                                            model.addressBook.busy,
                                            h,
                                          ),
                                    ),
                                ]
                          }),
                        ),
                    ),
              }),
        ),
    )
}

// In a profile

const accountChip = (model: Model, member: Member, current: boolean, h: H) => {
  return h.button
    .key(memberKey(member))
    .class(
      `flex min-h-9 max-w-full cursor-pointer items-center gap-1.5 rounded-tg-pill border-0 px-3 text-[14px] font-medium pointer-coarse:min-h-11 ${
        current
          ? 'bg-tg-primary text-tg-primary-text'
          : 'bg-tg-panel text-tg-text hover:bg-tg-hover'
      }`,
    )
    .attrs({
      type: 'button',
      'aria-label': t('Profile on {network}', {
        network: whereOf(model, member),
      }),
      ...(current ? { 'aria-current': 'true' } : {}),
    })
    .on(
      'click',
      // Known by a number alone: there is a chat with them, and no profile.
      contactOf(member) === undefined
        ? Message.SwitchedProfile({ member })
        : Message.ClickedMember({ member }),
    )
    .children(
      memberIcon(member, h, 'size-4 shrink-0'),
      cutLabel(shortOf(model, member), h),
    )
}

/**
 * Right under the name in a profile: the person's accounts, the one that
 * shows marked, and the way to their contact page, or to connect them.
 * None for whoever is not listed: a bot, oneself, a group.
 */
export const profileAccounts = (
  model: Model,
  of: Pick<Member, 'account' | 'chat' | 'user'>,
  h: H,
): View.Input<Message> => {
  const account = model.accounts.find(({ id }) => id === of.account)
  const entry =
    account === undefined
      ? undefined
      : entryOfMember(model, { ...of, network: account.network })
  if (account === undefined || entry === undefined) {
    return null
  }
  const own = new Set(idsOf({ ...of, network: account.network }))
  const connected = entry.members.length + entry.cards.length > 1
  return h.div
    .key('person')
    .class('mt-3 flex w-full flex-col items-center gap-2')
    .children(
      entry.members.length < 2
        ? null
        : h.div
            .class(
              'tg-profile-also flex max-w-full flex-wrap justify-center gap-2',
            )
            .attrs({ role: 'group', 'aria-label': t('Their accounts') })
            .children(
              ...entry.members.map(member =>
                accountChip(
                  model,
                  member,
                  idsOf(member).some(id => own.has(id)),
                  h,
                ),
              ),
            ),
      h.div.class('flex flex-wrap justify-center gap-2').children(
        h.button
          .class(`inline-flex items-center gap-2 ${headButton}`)
          .attrs({ type: 'button' })
          .on('click', Message.OpenedContact({ who: whomOf(entry) }))
          .children(personIcon(h), t('Contact page')),
        connected
          ? null
          : h.button
              .class(`inline-flex items-center gap-2 ${headButton}`)
              .attrs({ type: 'button' })
              .on(
                'click',
                Message.OpenedConnecting({
                  who: whomOf(entry),
                  to: 'contact',
                }),
              )
              .children(userPlusIcon(h), t('Connect to contact')),
      ),
    )
}
