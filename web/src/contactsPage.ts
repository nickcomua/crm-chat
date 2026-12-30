/**
 * The Contacts page (docs/plans/contacts.md), over the whole window: everyone
 * once, A to Z, with a search, the networks and a rail of letters; and
 * beside it (in its place on a phone) somebody's own page: what they are
 * called and look like, every account of theirs with Message, their numbers
 * and addresses, a private note, and what goes with them. Also the form of a
 * contact and the question before one is deleted. Whom to connect is chosen
 * in `contactConnect.ts`; what the messages do is in `addressBookView.ts`.
 */
import * as Option from 'effect/Option'
import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'
import { VirtualList } from 'effect/ui/kit'

import { networkLabel, usernameShown } from './accountLabels'
import {
  type ContactDraft,
  DraftEdit,
  type DraftValue,
  type End,
  ME,
  type Member,
  PeopleRequest,
  type Whom,
  endOf,
  isMe,
  memberKey,
  photoKey,
} from './addressBookState'
import {
  type Entry,
  type Match,
  type Row,
  type Value,
  contactList,
  contactOf,
  contactRows,
  entryOf,
  latestMember,
  listedNetworks,
  matchesOf,
  noteOf,
  whomOf,
} from './contactBook'
import { isKeepable, phoneCardOf } from './contactDraft'
import {
  asOwn,
  eachOnce,
  entryFace,
  isSamePerson,
  labelOf,
  memberFace,
  memberIcon,
  networksOfEntry,
  whereOf,
} from './contactParts'
import { groupsInCommon, sharedOfAll } from './contactShared'
import { DIALOG, closeButton } from './dialogParts'
import { emptyButton, emptyState } from './emptyParts'
import {
  backIcon,
  chatIcon,
  closeIcon,
  copyIcon,
  nextIcon,
  pencilIcon,
  phoneIcon,
  plusIcon,
  searchIcon,
  trashIcon,
  userIcon,
  usersIcon,
} from './icons'
import type { Model } from './main'
import { Message } from './message'
import { isMeFound, myName } from './myCard'
import {
  askGiving,
  myDetails,
  myFace,
  myPhotoChoice,
  myRow,
  photoPick,
} from './myCardView'
import { type Network, networkName } from './networks'
import { factRow } from './profileParts'
import { emojiText } from './richText'
import {
  SHAPE,
  TYPE,
  actionRow,
  searchField,
  settingsGroup,
} from './settingsParts'
import { SIDE_SCROLL } from './sideScroll'
import { switchRow } from './switchRow'
import { PRESS_WHOLE, whoButton } from './whoButton'
import { english, t, tCount } from './words'

type H = Html.H<Message>
type Views = View.Input<Message>

const edited = (edit: DraftEdit): Message => Message.EditedContact({ edit })

const disconnected = (person: string, off: End): Message =>
  Message.AskedPeople({ request: PeopleRequest.Split({ person, off }) })

const SCROLLS =
  'tg-scroll min-h-0 flex-1 overflow-y-auto overscroll-contain [scrollbar-color:color-mix(in_srgb,var(--tg-muted)_45%,transparent)_transparent] [scrollbar-width:thin]'

const round = (
  label: string,
  icon: Views,
  message: Message,
  h: H,
  classes = '',
) =>
  h.button
    .key(label)
    .class(`${SHAPE.round} ${classes}`)
    .attrs({ type: 'button', 'aria-label': label, title: label })
    .on('click', message)
    .children(icon)

// The list

/** What is under a name: the name a search found them by, or a number. */
const underName = (entry: Entry, query: string): string => {
  const needle = query.trim().toLowerCase().replace(/^@/u, '')
  if (needle !== '' && !entry.name.toLowerCase().includes(needle)) {
    const other = entry.members.find(({ name }) =>
      name.toLowerCase().includes(needle),
    )
    if (other !== undefined) {
      return other.name
    }
    const named = entry.members.find(({ username }) =>
      (username ?? '').toLowerCase().includes(needle),
    )
    if (named !== undefined) {
      return `@${named.username ?? ''}`
    }
  }
  const username = entry.members.find(
    member => (member.username ?? '') !== '',
  )?.username
  return (
    entry.phones[0]?.value ??
    entry.emails[0]?.value ??
    (username === undefined ? '' : `@${username}`)
  )
}

/** At most this many signs of networks are on a row. */
const SIGNS = 4

const networkSigns = (entry: Entry, h: H) => {
  const networks = networksOfEntry(entry)
  return networks.length === 0
    ? null
    : h.span
        .class('flex shrink-0 items-center gap-1 text-[12px] opacity-70')
        .attr('aria-hidden', 'true')
        .children(
          ...networks
            .slice(0, SIGNS)
            .map(network => memberIcon({ network }, h, 'size-4 shrink-0')),
          networks.length > SIGNS ? `+${networks.length - SIGNS}` : null,
        )
}

const LOOK_OF_ROW =
  'flex min-h-[3.75rem] w-full items-center gap-3 rounded-tg-row border-0 px-3 py-2 text-left focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-tg-primary'

const nameAndMore = (entry: Entry, more: string, h: H) =>
  h.span
    .class('min-w-0 flex-1')
    .children(
      h.span
        .class('block truncate text-[16px] leading-6 font-medium')
        .children(...emojiText(entry.name, h)),
      more === ''
        ? null
        : h.span
            .class('block truncate text-[14px] leading-5 opacity-70')
            .children(...emojiText(more, h)),
    )

const entryRow = (model: Model, entry: Entry, chosen: boolean, h: H) =>
  h.button
    .class(
      `contact-row cursor-pointer ${LOOK_OF_ROW} ${PRESS_WHOLE} ${
        chosen
          ? 'bg-transparent text-tg-text hover:bg-tg-hover md:bg-tg-selected md:text-tg-selected-text md:hover:bg-tg-selected'
          : 'bg-transparent text-tg-text hover:bg-tg-hover'
      }`,
    )
    .attrs({
      type: 'button',
      'aria-label': [
        entry.name,
        ...networksOfEntry(entry).map(network => networkName[network]),
      ].join(', '),
      ...(chosen ? { 'aria-current': 'true' } : {}),
    })
    .on('click', Message.OpenedContact({ who: whomOf(entry) }))
    .children(
      entryFace(model, entry, 'size-11 text-[1.05rem]', h),
      nameAndMore(entry, underName(entry, model.addressBook.query), h),
      networkSigns(entry, h),
    )

const letterRow = (letter: string, h: H) =>
  h.div
    .class(`flex h-9 items-end px-4 pb-1 ${TYPE.heading} ${TYPE.accent}`)
    .attr('role', 'presentation')
    .children(letter)

/** From this many on a rail of letters is worth its place. */
const RAIL_FROM = 20

const letterRail = (rows: ReadonlyArray<Line>, h: H) => {
  const letters = rows.flatMap((row, index) =>
    row._tag === 'Letter' ? [{ letter: row.letter, index }] : [],
  )
  return letters.length < 3 || rows.length < RAIL_FROM
    ? null
    : h.nav
        .key('letters')
        .class(
          'absolute inset-y-1 right-0 z-1 flex w-6 flex-col items-stretch justify-center pointer-coarse:w-7',
        )
        .attr('aria-label', t('Letters'))
        .children(
          letters.map(({ letter, index }) =>
            h.button
              .key(letter)
              .class(
                `flex max-h-5 min-h-0 flex-1 cursor-pointer items-center justify-center border-0 bg-transparent p-0 text-[11px] leading-none font-semibold hover:bg-tg-hover ${TYPE.accent}`,
              )
              .attrs({
                type: 'button',
                // The list itself is gone through with the arrows.
                tabindex: '-1',
                'aria-label': t('Go to {letter}', { letter }),
              })
              .on('click', Message.ClickedLetter({ row: index }))
              .children(letter),
          ),
        )
}

// As tall as they are drawn: rows that turn out taller than the list took them
// for would move it when it comes back.
const LETTER_HEIGHT = 36
const ROW_HEIGHT = 60

const MY_HEIGHT = 72

/** The list as it is drawn: oneself on top of everyone. */
type Line = Row | { readonly _tag: 'Me' }

const rowKey = (row: Line): string =>
  row._tag === 'Letter'
    ? `letter ${row.letter}`
    : row._tag === 'Me'
      ? 'me'
      : row.entry.key

const heightOf = (row: Line): number =>
  row._tag === 'Letter'
    ? LETTER_HEIGHT
    : row._tag === 'Me'
      ? MY_HEIGHT
      : ROW_HEIGHT

const linesOf = (model: Model): ReadonlyArray<Line> => {
  const { query, network } = model.addressBook
  const rows = contactRows(model)
  return network === '' &&
    model.accounts.length > 0 &&
    (query.trim() === '' || isMeFound(model, query))
    ? [{ _tag: 'Me' }, ...rows]
    : rows
}

const listOf = (
  model: Model,
  rows: ReadonlyArray<Line>,
  shown: Entry | undefined,
  h: H,
) => {
  const { query, network, jump } = model.addressBook
  return h.div
    .key('rows')
    .class('relative flex min-h-0 flex-1 flex-col')
    .children(
      VirtualList(h, {
        // A new list for a new question: it begins at its top.
        key: `contacts ${network} ${query.trim()}`,
        props: {
          itemSize: ROW_HEIGHT,
          sizes: rows.map(heightOf),
          keys: rows.map(rowKey),
          initialCount: 20,
          ...(jump.count === 0
            ? {}
            : {
                scrollTo: {
                  target: { _tag: 'Index' as const, index: jump.row },
                  align: 'start' as const,
                  id: jump.count,
                },
              }),
        },
        view: list =>
          list.viewport(h.div.class(`${SCROLLS} pr-6 pb-4 pl-1`)).children(
            list
              .list(
                h.ul
                  .class('m-0 list-none p-0')
                  .attr('aria-label', t('Contacts')),
              )
              .children(
                list.items.flatMap(index => {
                  const row = rows[index]
                  return row === undefined
                    ? []
                    : [
                        list
                          .item({ element: h.li.key(rowKey(row)), index })
                          .children(
                            row._tag === 'Letter'
                              ? letterRow(row.letter, h)
                              : row._tag === 'Me'
                                ? myRow(
                                    model,
                                    Option.exists(
                                      model.addressBook.shown,
                                      isMe,
                                    ),
                                    h,
                                  )
                                : entryRow(
                                    model,
                                    row.entry,
                                    row.entry.key === shown?.key,
                                    h,
                                  ),
                          ),
                      ]
                }),
              ),
          ),
      }),
      letterRail(rows, h),
    )
}

export const chip = (
  label: string,
  icon: Views,
  on: boolean,
  message: Message,
  h: H,
) =>
  h.button
    .key(label)
    .class(
      `flex min-h-9 shrink-0 cursor-pointer items-center gap-1.5 rounded-tg-pill border-0 px-3 text-[14px] font-medium pointer-coarse:min-h-11 ${
        on
          ? 'bg-tg-primary text-tg-primary-text'
          : 'bg-tg-hover text-tg-text hover:bg-[color-mix(in_srgb,var(--tg-muted)_22%,var(--tg-panel))]'
      }`,
    )
    .attrs({ type: 'button', 'aria-pressed': on ? 'true' : 'false' })
    .on('click', message)
    .children(icon, label)

/** The networks to choose between; none where there is one or none. */
export const networkChips = (
  networks: ReadonlyArray<Network>,
  chosen: string,
  choose: (network: string) => Message,
  h: H,
) =>
  networks.length < 2
    ? null
    : h.div
        .key('networks')
        .class(`flex shrink-0 gap-2 overflow-x-auto px-3 pb-2 ${SIDE_SCROLL}`)
        .attrs({ role: 'group', 'aria-label': t('Networks') })
        .children(
          chip(t('All'), null, chosen === '', choose(''), h),
          ...networks.map(network =>
            chip(
              networkName[network],
              memberIcon({ network }, h, 'size-4 shrink-0'),
              chosen === network,
              choose(chosen === network ? '' : network),
              h,
            ),
          ),
        )

const matchesLine = (count: number, h: H) =>
  count === 0
    ? null
    : h.div
        .key('matches')
        .class('shrink-0 px-3 pb-2')
        .children(
          h.button
            .class(
              `flex min-h-11 w-full cursor-pointer items-center gap-3 rounded-tg-card border-0 bg-tg-hover px-3 py-2 text-left ${TYPE.row} ${TYPE.accent}`,
            )
            .attrs({ type: 'button' })
            .on('click', Message.OpenedMatches())
            .children(
              usersIcon(h),
              h.span
                .class('min-w-0 flex-1 font-medium')
                .children(
                  tCount(
                    count,
                    '{count} possible match',
                    '{count} possible matches',
                  ),
                ),
              nextIcon(h, 'size-4'),
            ),
        )

const noOne = (model: Model, h: H) => {
  const { query, network, loaded, busy } = model.addressBook
  if (query.trim() !== '' || network !== '') {
    return h.p
      .key('no-match')
      .class('m-0 px-6 py-8 text-center text-[15px] text-tg-muted')
      .attr('role', 'status')
      .children(t('Nobody by that name'))
  }
  return !loaded && busy
    ? h.p
        .key('loading')
        .class('m-0 px-6 py-8 text-center text-[15px] text-tg-muted')
        .attr('role', 'status')
        .children(t('Loading…'))
    : emptyState(
        {
          icon: usersIcon(h),
          title: t(
            'Nobody yet. The people you write with show here, and the contacts you make or import.',
          ),
          action: emptyButton(
            t('New contact'),
            Message.OpenedContactDraft({}),
            h,
          ),
        },
        h,
      )
}

export const errorLine = (model: Model, h: H) =>
  model.addressBook.error === ''
    ? null
    : h.p
        .key('error')
        .class(`m-0 shrink-0 px-4 pb-2 break-words ${TYPE.row} ${TYPE.danger}`)
        .attr('role', 'alert')
        .children(model.addressBook.error)

const listPane = (
  model: Model,
  shown: Entry | undefined,
  covered: boolean,
  h: H,
) => {
  const rows = linesOf(model)
  const nobody = !rows.some(({ _tag }) => _tag === 'Entry')
  const people = contactList(model).length
  return h.section
    .key('list')
    .class(
      // On a phone somebody's page is over it: laid out all the same, or it
      // would not be scrolled as it was on the way back.
      `${covered ? 'max-md:invisible max-md:absolute max-md:inset-0' : ''} flex w-full min-w-0 shrink-0 flex-col border-tg-border bg-tg-panel md:w-[22rem] md:border-r lg:w-[26rem]`,
    )
    .attr('aria-label', t('Everyone'))
    .children(
      h.div
        .class('flex min-h-14 shrink-0 items-center gap-1 px-2 py-1')
        .children(
          round(t('Close contacts'), backIcon(h), Message.ClosedContacts(), h),
          h.h2
            .class(`m-0 min-w-0 flex-1 px-1 ${TYPE.title}`)
            .children(t('Contacts')),
          round(
            t('New contact'),
            plusIcon(h),
            Message.OpenedContactDraft({}),
            h,
          ),
        ),
      people === 0
        ? null
        : h.div
            .key('search')
            .class('shrink-0 px-3 pb-2')
            .children(
              searchField(
                { label: t('Search contacts'), value: model.addressBook.query },
                value => Message.UpdatedPeopleQuery({ value }),
                searchIcon(h),
                h,
              ),
            ),
      networkChips(
        listedNetworks(contactList(model), model.accounts),
        model.addressBook.network,
        network => Message.ChoseContactsNetwork({ network }),
        h,
      ),
      model.addressBook.query.trim() === ''
        ? matchesLine(matchesOf(model).length, h)
        : null,
      // On somebody's page it is said there.
      covered ? null : errorLine(model, h),
      rows.length === 0 ? null : listOf(model, rows, shown, h),
      // "Me" alone is a short list, with what it says of others under it.
      nobody ? noOne(model, h) : null,
    )
}

// Somebody's page

const REASONS = {
  phone: english('Connected by the same number'),
  email: english('Connected by the same email address'),
  name: english('Connected by name'),
  username: english('Connected by username'),
} as const satisfies Readonly<Record<NonNullable<Member['by']>, string>>

export const WHY = {
  phone: english('The same number'),
  email: english('The same email address'),
  name: english('A similar name'),
  username: english('A similar username'),
} as const satisfies Readonly<Record<Match['reason'], string>>

/** The large buttons under a name. */
const tile = (
  label: string,
  icon: Views,
  message: Message,
  h: H,
  name = label,
) =>
  h.button
    .key(label)
    .class(
      `flex min-h-16 min-w-[5.5rem] flex-1 cursor-pointer flex-col items-center justify-center gap-1 rounded-tg-card border-0 bg-tg-panel px-3 py-2 text-[13px] font-medium hover:bg-tg-hover ${TYPE.accent}`,
    )
    .attrs({ type: 'button', 'aria-label': name })
    .on('click', message)
    .children(icon, label)

/** The picture, the name and the large buttons. */
const headOf = (face: Views, name: string, tiles: Views, h: H) =>
  h.div
    .key('head')
    .class('flex flex-col items-center gap-3 px-3 pt-2 text-center')
    .children(
      face,
      h.h2
        .class('m-0 text-[22px] leading-tight font-semibold wrap-anywhere')
        .children(...emojiText(name, h)),
      h.div.class('flex w-full max-w-[24rem] gap-2').children(tiles),
    )

const head = (model: Model, entry: Entry, h: H) => {
  const latest = latestMember(entry, model.faces)
  const phone = entry.phones[0]?.value
  return headOf(
    entryFace(model, entry, 'size-[7rem] text-[2.5rem]', h),
    entry.name,
    [
      latest === undefined
        ? null
        : tile(
            t('Message##write'),
            chatIcon(h),
            Message.ClickedMember({ member: latest }),
            h,
            t('Write on {network}', { network: whereOf(model, latest) }),
          ),
      phone === undefined
        ? null
        : tile(
            t('Call##verb'),
            phoneIcon(h),
            Message.ClickedLink({
              url: `tel:${phone.replace(/[^\d+]/gu, '')}`,
            }),
            h,
            t('Call {number}', { number: phone }),
          ),
      tile(
        t('Edit'),
        pencilIcon(h),
        Message.OpenedContactDraft({ who: whomOf(entry) }),
        h,
        t('Edit the contact'),
      ),
    ],
    h,
  )
}

const accountRow = (model: Model, entry: Entry, member: Member, h: H) => {
  const where = whereOf(model, member)
  const network = networkLabel(member.network)
  // What tells it from their others there is what is read first.
  const label = labelOf(model, member)
  const username = usernameShown(member.network, member.username ?? '')
  const own = asOwn(model, member)
  const details = [
    label.startsWith(network) ? '' : network,
    member.name === entry.name || label.startsWith(member.name)
      ? ''
      : member.name,
    username === '' || label.startsWith(username) ? '' : username,
    own,
  ].filter(part => part !== '')
  const single = entry.members.length + entry.cards.length < 2
  const words = [
    h.span
      .class(`block ${TYPE.row} [overflow-wrap:anywhere]`)
      .children(...emojiText(label, h)),
    details.length === 0
      ? null
      : h.span
          .class(`block ${TYPE.detail} [overflow-wrap:anywhere]`)
          .children(...emojiText(details.join(' · '), h)),
    member.by === undefined
      ? null
      : h.span.class(`block ${TYPE.detail}`).children(t(REASONS[member.by])),
  ]
  const face = [
    h.span.class('relative flex shrink-0').children(
      memberFace(model, member, member.name || entry.name, 'size-10', h),
      h.span
        .class(
          'absolute -right-1 -bottom-1 flex size-5 items-center justify-center rounded-tg-round bg-tg-panel text-tg-text',
        )
        .attr('aria-hidden', 'true')
        .children(memberIcon(member, h, 'size-3.5')),
    ),
    h.span.class('min-w-0 flex-1').children(...words),
  ]
  const look = 'flex min-w-0 flex-1 items-center gap-3 text-left'
  return h.li
    .key(memberKey(member))
    .class('flex min-h-14 items-center gap-1 py-1.5 pr-2 pl-4')
    .attr('aria-label', where)
    .children(
      // A network that lists them by a number alone has no profile of them.
      contactOf(member) === undefined
        ? whoButton(
            {
              accountId: member.account,
              id: member.user ?? '',
              name: member.name,
              ...((member.chat ?? '') === ''
                ? {}
                : { chatId: member.chat ?? '' }),
            },
            `${look} border-0 bg-transparent p-0 [font:inherit] text-inherit`,
            h,
          ).children(...face)
        : h.div.class(look).children(...face),
      round(
        t('Write on {network}', { network: where }),
        chatIcon(h),
        Message.ClickedMember({ member }),
        h,
      ),
      single || entry.person === undefined
        ? null
        : round(
            t('Disconnect {network}', { network: where }),
            closeIcon(h),
            disconnected(entry.person.id, endOf(member)),
            h,
          ),
    )
}

const accounts = (model: Model, entry: Entry, h: H) =>
  settingsGroup(
    { key: 'accounts', title: t('Accounts'), plain: true, list: t('Accounts') },
    [
      ...entry.members.map(member => accountRow(model, entry, member, h)),
      h.li.key('connect').children(
        actionRow(
          {
            label: t('Connect an account'),
            icon: plusIcon(h),
            message: Message.OpenedConnecting({
              who: whomOf(entry),
              to: 'account',
            }),
          },
          h,
        ),
      ),
    ],
    h,
  )

const fromWhere = (model: Model, { from, value }: Value): string =>
  typeof from === 'string'
    ? {
        here: t('Added here'),
        phone: t('From the phone'),
        account: t('From an account’s phone'),
        file: t('From a file'),
      }[from]
    : // A number does not say that it is from itself.
      labelOf(model, from) === value
      ? networkLabel(from.network)
      : whereOf(model, from)

const valueRow = (model: Model, value: Value, url: string, h: H) =>
  h.div
    .key(value.value)
    .class('flex items-center gap-1 pr-2')
    .children(
      h.div
        .class('min-w-0 flex-1')
        .children(
          factRow(
            fromWhere(model, value),
            [
              h.button
                .class(
                  `cursor-pointer border-0 bg-transparent p-0 text-left [font:inherit] hover:underline ${TYPE.accent}`,
                )
                .attrs({ type: 'button' })
                .on('click', Message.ClickedLink({ url }))
                .children(value.value),
            ],
            h,
          ),
        ),
      round(
        t('Copy {value}', { value: value.value }),
        copyIcon(h),
        Message.ClickedCopyValue({ value: value.value }),
        h,
      ),
    )

const values = (model: Model, entry: Entry, h: H) =>
  entry.phones.length + entry.emails.length === 0
    ? null
    : settingsGroup(
        { key: 'values', title: t('Numbers and addresses'), plain: true },
        [
          ...entry.phones.map(value =>
            valueRow(
              model,
              value,
              `tel:${value.value.replace(/[^\d+]/gu, '')}`,
              h,
            ),
          ),
          ...entry.emails.map(value =>
            valueRow(model, value, `mailto:${value.value}`, h),
          ),
        ],
        h,
      )

const CARD_FROM = {
  phone: english('In the phone’s contacts'),
  account: english('In the contacts of an account’s phone'),
  file: english('From an imported file'),
} as const

/** The contacts that are them: said where one can be taken off again. */
const cards = (entry: Entry, h: H) => {
  const { person } = entry
  return entry.cards.length === 0
    ? null
    : settingsGroup(
        {
          key: 'cards',
          title: t('Contact entries'),
          plain: true,
          list: t('Contact entries'),
        },
        entry.cards.map(card =>
          h.li
            .key(card.id)
            .class('flex min-h-12 items-center gap-1 py-1.5 pr-2 pl-4')
            .children(
              h.div
                .class('min-w-0 flex-1')
                .children(
                  h.div
                    .class(`truncate ${TYPE.row}`)
                    .children(...emojiText(card.name || entry.name, h)),
                  h.div.class(TYPE.detail).children(t(CARD_FROM[card.source])),
                ),
              person === undefined ||
                entry.members.length + entry.cards.length < 2
                ? null
                : round(
                    t('Disconnect the entry {name}', { name: card.name }),
                    closeIcon(h),
                    disconnected(person.id, { card: card.id }),
                    h,
                  ),
            ),
        ),
        h,
      )
}

/** Two who may be one person, and what to say to it. */
const matchCard = (
  model: Model,
  match: Match,
  besides: Entry | undefined,
  h: H,
) => {
  const shown = match.entries.filter(({ key }) => key !== besides?.key)
  const whom = match.entries.map(whomOf)
  return h.li
    .key(match.key)
    .class('flex flex-col gap-1 py-2')
    .attr('aria-label', match.entries.map(({ name }) => name).join(', '))
    .children(
      ...shown.map(entry =>
        h.button
          .key(entry.key)
          .class(
            `flex min-h-12 w-full cursor-pointer items-center gap-3 border-0 bg-transparent px-4 py-1 text-left text-tg-text hover:bg-tg-hover ${PRESS_WHOLE}`,
          )
          .attrs({
            type: 'button',
            'aria-label': t('Open the contact {name}', { name: entry.name }),
          })
          .on('click', Message.OpenedContact({ who: whomOf(entry) }))
          .children(
            entryFace(model, entry, 'size-10', h),
            nameAndMore(
              entry,
              entry.members[0] === undefined
                ? underName(entry, '')
                : [whereOf(model, entry.members[0]), underName(entry, '')]
                    .filter(part => part !== '')
                    .join(' · '),
              h,
            ),
            networkSigns(entry, h),
          ),
      ),
      h.div
        .class('flex flex-wrap items-center justify-end gap-1 px-2')
        .children(
          h.span
            .class(`min-w-0 flex-1 px-2 ${TYPE.detail}`)
            .children(t(WHY[match.reason])),
          h.button
            .class(DIALOG.button)
            .attrs({ type: 'button' })
            .disabled(model.addressBook.busy)
            .on(
              'click',
              Message.AskedPeople({ request: PeopleRequest.Apart({ whom }) }),
            )
            .children(t('Not the same')),
          h.button
            .class(DIALOG.button)
            .attrs({ type: 'button' })
            .disabled(model.addressBook.busy)
            .on(
              'click',
              Message.AskedPeople({ request: PeopleRequest.Join({ whom }) }),
            )
            .children(t('Connect##people')),
        ),
    )
}

const maybe = (model: Model, entry: Entry, h: H) => {
  const about = matchesOf(model).filter(({ entries }) =>
    entries.some(({ key }) => key === entry.key),
  )
  return about.length === 0
    ? null
    : settingsGroup(
        {
          key: 'maybe',
          title: t('Maybe the same person'),
          plain: true,
          list: t('Maybe the same person'),
        },
        about.map(match => matchCard(model, match, entry, h)),
        h,
      )
}

const note = (model: Model, who: Whom, h: H) =>
  settingsGroup(
    {
      key: 'note',
      title: t('Private note'),
      plain: true,
      hint: t('Only on this device. Nobody else sees it.'),
    },
    h.textarea
      .class(
        'block max-h-[40dvh] min-h-[4.5rem] w-full resize-none border-0 bg-transparent px-4 py-3 text-[16px] text-tg-text [field-sizing:content] outline-none placeholder:text-tg-muted focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-tg-primary',
      )
      .attrs({
        'aria-label': t('Private note'),
        placeholder: isMe(who) ? '' : t('What to remember about them'),
      })
      .value(Option.getOrElse(model.addressBook.note, () => noteOf(model, who)))
      .on('input', ({ value }) => Message.UpdatedContactNote({ value }))
      .on('blur', Message.LeftContactNote()),
    h,
  )

const NOT_WRITTEN = {
  notAllowed: english(
    'The change is kept here. The phone’s own contact was not changed: this app may not write to the phone’s contacts.',
  ),
  gone: english(
    'The change is kept here. The phone’s own contact was not changed: Android does not show it to this app.',
  ),
  failed: english(
    'The change is kept here. The phone’s own contact was not changed: the phone did not take it.',
  ),
} as const

const notWritten = (model: Model, h: H) =>
  Option.match(model.addressBook.notWritten, {
    onNone: () => null,
    onSome: ({ write, state }) =>
      h.div
        .key('not-written')
        .class('rounded-tg-card bg-tg-panel px-4 py-3')
        .attr('role', 'status')
        .children(
          h.p
            .class(`m-0 ${TYPE.row}`)
            .children(
              write.deletes === true
                ? t('The phone did not delete its contact.')
                : t(NOT_WRITTEN[state]),
            ),
          h.div
            .class(DIALOG.partActions)
            .children(
              h.button
                .class(DIALOG.button)
                .attrs({ type: 'button' })
                .on('click', Message.ClickedWriteAgain())
                .children(t('Try again')),
            ),
        ),
  })

const contactPage = (model: Model, entry: Entry, h: H) =>
  h.div
    .key(entry.key)
    .class(`${SCROLLS} px-3 pb-8`)
    .children(
      h.div.class('mx-auto flex w-full max-w-[36rem] flex-col gap-5').children(
        head(model, entry, h),
        errorLine(model, h),
        notWritten(model, h),
        accounts(model, entry, h),
        maybe(model, entry, h),
        values(model, entry, h),
        note(model, whomOf(entry), h),
        sharedOfAll(model, entry, h),
        groupsInCommon(model, h),
        cards(entry, h),
        // Whoever is only a chat has nothing kept to delete.
        entry.person === undefined && entry.cards.length === 0
          ? null
          : settingsGroup(
              { key: 'losses' },
              actionRow(
                {
                  label: t('Delete the contact'),
                  icon: trashIcon(h),
                  danger: true,
                  message: Message.DeletingContact({ answer: 'Ask' }),
                },
                h,
              ),
              h,
            ),
      ),
    )

/** One's own page: every number and username of one's accounts. */
const myPage = (model: Model, h: H) =>
  h.div
    .key('me')
    .class(`${SCROLLS} px-3 pb-8`)
    .children(
      h.div
        .class('mx-auto flex w-full max-w-[36rem] flex-col gap-5')
        .children(
          headOf(
            myFace(model, 'size-[7rem] text-[2.5rem]', h),
            myName(model),
            [
              tile(t('Copy or share'), copyIcon(h), askGiving('Text'), h),
              tile(
                t('Send as contact card'),
                userIcon(h),
                askGiving('Card'),
                h,
              ),
              tile(
                t('Edit'),
                pencilIcon(h),
                Message.OpenedContactDraft({ who: ME }),
                h,
                t('Edit your name and photo'),
              ),
            ],
            h,
          ),
          errorLine(model, h),
          ...myDetails(model, h),
          note(model, ME, h),
        ),
    )

const matchesPage = (model: Model, h: H) => {
  const all = matchesOf(model)
  return h.div
    .key('matches')
    .class(`${SCROLLS} px-3 pb-8`)
    .children(
      h.div.class('mx-auto flex w-full max-w-[36rem] flex-col gap-5').children(
        errorLine(model, h),
        all.length === 0
          ? emptyState(
              {
                icon: usersIcon(h),
                title: t('No more possible matches'),
              },
              h,
            )
          : settingsGroup(
              {
                key: 'all',
                list: t('Possible matches'),
                hint: t(
                  'Connecting is kept on this device and can be undone. Nobody is told.',
                ),
              },
              all.map(match => matchCard(model, match, undefined, h)),
              h,
            ),
      ),
    )
}

const detailPane = (
  model: Model,
  shown: Entry | undefined,
  covered: boolean,
  h: H,
) => {
  const { matches } = model.addressBook
  const asked = Option.isSome(model.addressBook.shown)
  const me = Option.exists(model.addressBook.shown, isMe)
  const title = me ? t('Me') : asked ? t('Contact') : t('Possible matches')
  return h.section
    .key('page')
    .class(
      `${covered ? 'flex' : 'hidden md:flex'} min-w-0 flex-1 flex-col ${SHAPE.ground}`,
    )
    .attrs({
      'aria-label': covered ? title : t('Contact'),
      'data-settings-pane': '',
    })
    .children(
      covered
        ? h.div
            .key('bar')
            .class('flex min-h-14 shrink-0 items-center gap-1 px-2 py-1')
            .children(
              round(
                t('Back'),
                backIcon(h),
                Message.ClosedContact(),
                h,
                asked && !model.addressBook.direct && !matches
                  ? 'md:hidden'
                  : '',
              ),
              h.h2
                .class(`m-0 min-w-0 flex-1 px-2 outline-none ${TYPE.title}`)
                .attr('tabindex', '-1')
                .children(title),
            )
        : null,
      me
        ? myPage(model, h)
        : shown !== undefined
          ? contactPage(model, shown, h)
          : asked
            ? h.p
                .key('gone')
                .class('m-0 px-6 py-8 text-center text-[15px] text-tg-muted')
                .attr('role', 'status')
                .children(
                  model.addressBook.loaded
                    ? t('This contact is no longer here.')
                    : t('Loading…'),
                )
            : matches
              ? matchesPage(model, h)
              : h.div
                  .key('nobody')
                  .class('flex flex-1 items-center justify-center')
                  .children(
                    emptyState(
                      {
                        icon: usersIcon(h),
                        title: t('Choose somebody to see their contact page'),
                      },
                      h,
                    ),
                  ),
    )
}

// The form

const FIELD =
  'min-h-12 w-full min-w-0 flex-1 rounded-tg-field border border-tg-border bg-transparent px-3 text-[16px] text-tg-text outline-none placeholder:text-tg-muted focus:border-tg-primary'

const draftLines = (
  list: 'phones' | 'emails',
  lines: ReadonlyArray<DraftValue>,
  words: { readonly name: string; readonly add: string; readonly off: string },
  type: 'tel' | 'email',
  h: H,
) =>
  h.div
    .key(list)
    .class('flex flex-col gap-2')
    .children(
      ...lines
        // Taken off, and remembered to be.
        .filter(({ off }) => off !== true)
        .map(line =>
          h.div
            .key(`${line.key}`)
            .class('flex items-center gap-1')
            .children(
              h.input
                .class(FIELD)
                .attrs({
                  type,
                  'aria-label': words.name,
                  placeholder: words.name,
                  autocomplete: 'off',
                })
                .value(line.to)
                .on('input', ({ value }) =>
                  edited(DraftEdit.Value({ list, key: line.key, value })),
                ),
              round(
                words.off,
                closeIcon(h),
                edited(DraftEdit.RemovedValue({ list, key: line.key })),
                h,
              ),
            ),
        ),
      h.button
        .key('add')
        .class(
          `flex min-h-11 cursor-pointer items-center gap-2 self-start rounded-tg-button border-0 bg-transparent px-2 hover:bg-tg-hover ${TYPE.row} ${TYPE.accent}`,
        )
        .attrs({ type: 'button' })
        .on('click', edited(DraftEdit.AddedValue({ list })))
        .children(plusIcon(h), words.add),
    )

/** Whose photo stands for them, where there is a choice. */
const photoChoice = (
  model: Model,
  entry: Entry | undefined,
  draft: ContactDraft,
  h: H,
) => {
  const withPhoto = eachOnce(
    (entry?.members ?? []).filter(({ chat }) => {
      const face = model.faces.find(({ id }) => id === chat)
      return face?.photo !== undefined || face?.mini !== undefined
    }),
  )
  const first = withPhoto[0]
  if (first === undefined || withPhoto.length < 2) {
    return null
  }
  const before = entry?.members.find(one => photoKey(one) === draft.photo)
  const chosen = photoKey(
    withPhoto.find(one => before !== undefined && isSamePerson(one, before)) ??
      first,
  )
  return h.div
    .key('photo')
    .class('flex flex-wrap justify-center gap-2')
    .attrs({ role: 'radiogroup', 'aria-label': t('Photo') })
    .children(
      ...withPhoto.map(member =>
        photoPick(
          {
            key: photoKey(member),
            on: photoKey(member) === chosen,
            label: labelOf(model, member),
            said: whereOf(model, member),
            face: memberFace(
              model,
              member,
              draft.name,
              'size-14 text-[1.3rem]',
              h,
            ),
            sign: memberIcon(member, h, 'size-4 shrink-0'),
          },
          h,
        ),
      ),
    )
}

/** The form of a contact, new or not, over whatever is open. */
export const contactDialog = (model: Model, h: H) => {
  const draft = Option.getOrUndefined(model.addressBook.draft)
  if (draft === undefined) {
    return null
  }
  const entry = Option.getOrUndefined(
    Option.flatMap(draft.who, who => Option.fromNullishOr(entryOf(model, who))),
  )
  const isNew = Option.isNone(draft.who)
  const me = Option.exists(draft.who, isMe)
  const title = isNew
    ? t('New contact')
    : me
      ? t('Edit your name and photo')
      : t('Edit the contact')
  const onPhone = entry === undefined ? undefined : phoneCardOf(entry)
  const { busy } = model.addressBook
  return h.div
    .key('contact-form')
    .class(DIALOG.backdrop)
    .children(
      h.form
        .class(`${DIALOG.form} gap-4`)
        .attrs({ role: 'dialog', 'aria-modal': 'true', 'aria-label': title })
        .on('submit', Message.SavedContactDraft(), { preventDefault: true })
        .children(
          h.div
            .class(DIALOG.head)
            .children(
              h.h2.class(DIALOG.title).children(title),
              closeButton(t('Close'), Message.ClosedContactDialog(), h),
            ),
          errorLine(model, h),
          me
            ? myPhotoChoice(model, draft, h)
            : photoChoice(model, entry, draft, h),
          h.input
            .key('name')
            .class(`${FIELD} flex-none`)
            .attrs({
              type: 'text',
              'aria-label': t('Name'),
              placeholder: t('Name'),
              autocomplete: 'off',
            })
            .value(draft.name)
            .on('input', ({ value }) => edited(DraftEdit.Name({ value }))),
          me
            ? null
            : draftLines(
                'phones',
                draft.phones,
                {
                  name: t('Phone number'),
                  add: t('Add a number'),
                  off: t('Take the number off'),
                },
                'tel',
                h,
              ),
          me
            ? null
            : draftLines(
                'emails',
                draft.emails,
                {
                  name: t('Email address'),
                  add: t('Add an address'),
                  off: t('Take the address off'),
                },
                'email',
                h,
              ),
          !model.androidApp || me
            ? null
            : onPhone === undefined
              ? h.div
                  .key('to-phone')
                  .class('-mx-4')
                  .children(
                    switchRow(
                      null,
                      t('Save to the phone’s contacts too'),
                      '',
                      draft.toPhone,
                      edited(DraftEdit.ToPhone()),
                      h,
                    ),
                  )
              : h.p
                  .key('on-phone')
                  .class(`m-0 ${TYPE.hint}`)
                  .children(
                    t(
                      'What you change here is changed in the phone’s own contact too.',
                    ),
                  ),
          h.div.class(DIALOG.actions).children(
            h.button
              .class(DIALOG.button)
              .attrs({ type: 'button' })
              .on('click', Message.ClosedContactDialog())
              .children(t('Cancel')),
            h.button
              .class(DIALOG.button)
              .attrs({ type: 'submit' })
              .disabled(busy || !isKeepable(draft))
              .children(t('Save')),
          ),
        ),
    )
}

const deleteQuestion = (entry: Entry, h: H) => {
  const onPhone = phoneCardOf(entry) !== undefined
  // The phone's alone: there is nothing else to delete.
  const onlyPhone = onPhone && entry.person === undefined
  const answer = (
    label: string,
    chosen: 'No' | 'Here' | 'Phone',
    look: string,
  ) =>
    h.button
      .key(label)
      .class(look)
      .attrs({ type: 'button' })
      .on('click', Message.DeletingContact({ answer: chosen }))
      .children(label)
  return h.div
    .key('delete-contact')
    .class(DIALOG.backdrop)
    .children(
      h.div
        .class(DIALOG.ask)
        .attrs({
          role: 'alertdialog',
          'aria-modal': 'true',
          'aria-label': t('Delete the contact'),
          'aria-describedby': 'delete-contact-text',
        })
        .children(
          h.p
            .class(`m-0 break-words ${TYPE.row}`)
            .attr('id', 'delete-contact-text')
            .children(
              onlyPhone
                ? t(
                    'Delete {name} from the phone’s contacts? Every app loses the contact.',
                    { name: entry.name },
                  )
                : t(
                    'Delete the contact {name}? The name, the note and the connections kept here go. The chats stay.',
                    { name: entry.name },
                  ),
            ),
          h.div
            .class(DIALOG.actions)
            .children(
              answer(t('Cancel'), 'No', DIALOG.button),
              onPhone
                ? answer(
                    onlyPhone
                      ? t('Delete from the phone')
                      : t('Delete here and from the phone'),
                    'Phone',
                    DIALOG.danger,
                  )
                : null,
              onlyPhone
                ? null
                : answer(
                    onPhone ? t('Delete here only') : t('Delete'),
                    'Here',
                    DIALOG.danger,
                  ),
            ),
        ),
    )
}

/** Contacts, over the whole window. */
export const contactsPage = (model: Model, h: H) => {
  const { open, shown: asked, matches, deleting } = model.addressBook
  if (!open) {
    return null
  }
  const shown = Option.getOrUndefined(
    Option.flatMap(asked, who => Option.fromNullishOr(entryOf(model, who))),
  )
  const covered = Option.isSome(asked) || matches
  return h.div
    .key('contacts')
    .class('fixed inset-0 z-100 bg-tg-panel text-tg-text')
    .children(
      h.div
        .class('relative flex h-dvh w-full overflow-hidden')
        .attrs({
          role: 'dialog',
          'aria-modal': 'true',
          'aria-label': t('Contacts'),
          'data-no-swipe': '',
        })
        .children(
          listPane(model, shown, covered, h),
          detailPane(model, shown, covered, h),
        ),
      deleting && shown !== undefined ? deleteQuestion(shown, h) : null,
    )
}
