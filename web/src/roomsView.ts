import * as Option from 'effect/Option'
import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { accountName } from './accountManager'
import {
  type Badge,
  type Sender,
  type Shop,
  clockTime,
  dayLabel,
  markFor,
  tintFor,
} from './chatFace'
/**
 * What rooms.ts shows: the panel of a group's, channel's, folder's or
 * topic's changes, the rows that lead there from a chat's profile, the bar
 * of the chats chosen in the list, and the badge after a name.
 */
import { canDeleteChat, deleteChatLabel } from './deleteChat'
import { DIALOG, closeButton } from './dialogParts'
import { emptyButton, emptyState } from './emptyParts'
import {
  dropForumView,
  dropTopicView,
  forumView,
  newTopicFields,
  topicGroupsView,
  topicWays,
} from './forumView'
import type { Chat } from './generated/core'
import {
  archiveIcon,
  backIcon,
  bellIcon,
  bellOffIcon,
  channelIcon,
  closeIcon,
  editIcon,
  folderIcon,
  linkIcon,
  logOutIcon,
  pinIcon,
  quoteIcon,
  readIcon,
  shieldIcon,
  timerIcon,
  trashIcon,
  unpinIcon,
  userPlusIcon,
  usersIcon,
} from './icons'
import type { Model } from './main'
import { Message } from './message'
import { type Feature, accountOfChat, canInChat } from './networks'
import { emojiText } from './richText'
import {
  ADMIN_RIGHTS,
  FOLDER_KINDS,
  FOLDER_LESS,
  LINK_LIMITS,
  LINK_SPANS,
  MEMBER_RIGHTS,
  SLOW,
  SPANS,
  birthdayLabel,
  channelAccounts,
  clearRule,
  editRule,
  folderAccounts,
  foldersCan,
  forumRule,
  isRoom,
  may,
  placed,
  replyAccounts,
  rightsToChoose,
  runs,
  submission,
  takesChange,
  viewTitle,
} from './rooms'
import type {
  ChosenChange,
  Member,
  MemberFilter,
  Role,
  RoomPanel,
  RoomView,
} from './roomsSchema'
import { actionRow, navRow } from './settingsParts'
import { lever } from './switchRow'
import { opensTopics } from './topics'
import { isTopicQuiet } from './topicsHere'
import { whoButton, whoIn } from './whoButton'
import { english, t, tCount, told, toldDeed } from './words'

type H = Html.H<Message>
type Child = View.Input<Message>

const small =
  'cursor-pointer rounded-tg-button border-0 bg-transparent px-2 py-1 text-[14px] font-semibold hover:bg-tg-hover pointer-coarse:min-h-11 disabled:cursor-default disabled:opacity-50'
export const textButton = `${small} text-tg-primary`
export const danger = `${small} text-tg-danger`
export const fieldClass =
  'w-full min-w-0 rounded-tg-field border border-tg-border bg-transparent px-3 py-2 text-[15px] text-tg-text outline-none focus:border-tg-primary disabled:opacity-50'
export const muted = 'm-0 text-[14px] text-tg-muted'
const rowClass =
  'tg-room-row flex w-full items-center gap-3 rounded-tg-row border-0 bg-transparent px-2 py-2 text-left text-tg-text'
export const listClass = 'm-0 flex list-none flex-col p-0'

export const button = (
  label: string,
  message: Message,
  h: H,
  style = textButton,
  disabled = false,
) =>
  h.button
    .key(label)
    .class(style)
    .attrs({ type: 'button' })
    .disabled(disabled)
    .on('click', message)
    .children(label)

export const field = (panel: RoomPanel, name: string) =>
  panel.fields[name] ?? ''

/** The panel's field that says which asking button was pressed. */
const ASKED = 'asked'

/**
 * A button for what cannot simply be taken back: it asks in its own place.
 * Cancel stands where the button stood and keeps its focus, so that a double
 * press does nothing.
 */
const askingButton = (
  panel: RoomPanel,
  label: string,
  question: string,
  message: Message,
  h: H,
  // Where the panel has several with one label: whose it is.
  of = '',
) => {
  const own = `${label} ${of}`
  const asks = field(panel, ASKED) === own
  const press = (value: string) =>
    Message.EditedRoomField({ name: ASKED, value })
  const off = panel.status !== 'Loaded'
  const one = (
    key: string,
    words: string,
    pressed: Message,
    style: string,
    disabled: boolean,
  ) =>
    h.button
      .key(key)
      .class(style)
      .attrs({ type: 'button' })
      .disabled(disabled)
      .on('click', pressed)
      .children(words)
  return h.div
    .key(label)
    .class('flex flex-wrap items-center gap-1')
    .children(
      asks
        ? h.p
            .key('question')
            .class('m-0 w-full px-2 text-[14px]')
            .attr('role', 'alert')
            .children(question)
        : null,
      asks
        ? one('first', t('Cancel'), press(''), textButton, false)
        : one('first', label, press(own), danger, off),
      asks ? one('sure', label, message, danger, off) : null,
    )
}
/** A form's text field, named by its label. */
export const text = (
  panel: RoomPanel,
  name: string,
  label: string,
  h: H,
  { type = 'text', off = false }: { type?: string; off?: boolean } = {},
) =>
  h.label
    .key(name)
    .class('flex flex-col gap-1 text-[13px] text-tg-muted')
    .children(
      label,
      h.input
        .class(fieldClass)
        .attrs({ type, 'aria-label': label })
        .value(field(panel, name))
        .disabled(off || panel.status !== 'Loaded')
        .on('input', ({ value }) => Message.EditedRoomField({ name, value })),
    )

const longText = (panel: RoomPanel, name: string, label: string, h: H) =>
  h.label
    .key(name)
    .class('flex flex-col gap-1 text-[13px] text-tg-muted')
    .children(
      label,
      h.textarea
        .class(`${fieldClass} min-h-20 resize-y`)
        .attrs({ rows: '3', 'aria-label': label })
        .value(field(panel, name))
        .disabled(panel.status !== 'Loaded')
        .on('input', ({ value }) => Message.EditedRoomField({ name, value })),
    )

export const select = (
  panel: RoomPanel,
  name: string,
  label: string,
  choices: ReadonlyArray<readonly [string, string]>,
  h: H,
) =>
  h.label
    .key(name)
    .class('flex flex-col gap-1 text-[13px] text-tg-muted')
    .children(
      label,
      h.select
        .class(`${fieldClass} bg-tg-panel`)
        .attrs({ 'aria-label': label })
        .disabled(panel.status !== 'Loaded')
        .on('change', ({ value }) => Message.EditedRoomField({ name, value }))
        .children(
          ...choices.map(([value, words]) =>
            h.option
              .key(value)
              .attrs({ value })
              .prop('selected', field(panel, name) === value)
              .children(t(words)),
          ),
        ),
    )

const tick = (panel: RoomPanel, pick: string, label: Child, h: H) =>
  h.li.key(pick).children(
    h.label
      .class(
        'relative flex min-h-11 cursor-pointer items-center gap-3 rounded-tg-item px-2 py-1.5 text-[15px] hover:bg-tg-hover has-focus-visible:outline-2 has-focus-visible:outline-tg-primary has-disabled:cursor-default has-disabled:opacity-50',
      )
      .children(
        h.span.class('min-w-0 flex-1 break-words').children(label),
        // Heard and pressed as the check box it is, seen as a switch.
        h.input
          .class(
            'absolute inset-0 m-0 size-full cursor-pointer opacity-0 disabled:cursor-default',
          )
          .attrs({ type: 'checkbox' })
          .prop('checked', panel.picks.includes(pick))
          .disabled(panel.status !== 'Loaded')
          .on('change', Message.ToggledRoomPick({ pick })),
        lever(panel.picks.includes(pick), h),
      ),
  )

const ticks = (
  panel: RoomPanel,
  label: string,
  choices: ReadonlyArray<readonly [string, string]>,
  h: H,
) =>
  h.ul
    .key(label)
    .class(listClass)
    .attrs({ 'aria-label': label })
    .children(...choices.map(([pick, words]) => tick(panel, pick, t(words), h)))

/** The same at the form's end, where it stays while the form scrolls. */
export const submitRow = (
  panel: RoomPanel,
  label: string,
  h: H,
  style: string = DIALOG.button,
) =>
  h.div
    .key('submit-row')
    .class(DIALOG.actions)
    .children(submit(panel, label, h, style))

/** The form's own button, asleep until there is something whole to send. */
export const submit = (
  panel: RoomPanel,
  label: string,
  h: H,
  style: string = DIALOG.button,
) =>
  h.button
    .key('submit')
    .class(style)
    .attrs({ type: 'button' })
    .disabled(
      panel.status !== 'Loaded' ||
        (panel.view === 'add'
          ? panel.picks.length === 0
          : submission(panel) === undefined),
    )
    .on('click', Message.SubmittedRoom())
    .children(panel.status === 'Busy' ? t('Saving…') : label)

/** A chat's picture, or its first letter. */
export const roomFace = (
  name: string,
  mini: string | undefined,
  kind: Chat['kind'],
  h: H,
) =>
  h.span
    .class(
      `flex size-10 shrink-0 items-center justify-center overflow-hidden rounded-tg-avatar text-[16px] font-medium text-white ${tintFor(kind)}`,
    )
    .attr('aria-hidden', 'true')
    .children(
      mini === undefined || mini === ''
        ? markFor(name)
        : h.img
            .class('size-full object-cover')
            .attrs({ src: `data:image/jpeg;base64,${mini}`, alt: '' }),
    )

const named = (title: string, under: string, h: H) =>
  h.span
    .class('flex min-w-0 flex-1 flex-col')
    .children(
      h.span
        .class('truncate text-[15px] font-medium')
        .children(...emojiText(title, h)),
      under === ''
        ? null
        : h.span
            .class('truncate text-[13px] text-tg-muted')
            .children(...emojiText(under, h)),
    )

const more = (panel: RoomPanel, h: H) =>
  panel.next === undefined
    ? null
    : button(
        t('Show more'),
        Message.ClickedMoreRoom(),
        h,
        `${textButton} self-center`,
        panel.status !== 'Loaded',
      )

const day = (unix: number): string => `${dayLabel(unix)}, ${clockTime(unix)}`

// Who is in it.

const roleWords: Readonly<Record<Role['_tag'], string>> = {
  Owner: english('owner'),
  Admin: english('admin'),
  Member: '',
  Restricted: english('restricted'),
  Banned: english('banned'),
  Left: '',
}

const FILTERS: ReadonlyArray<readonly [MemberFilter, string]> = [
  ['All', english('All##people')],
  ['Admins', english('Admins')],
  ['Restricted', english('Restricted##people')],
  ['Banned', english('Banned##people')],
]

/** A row's name and picture, which open the profile. */
const someone = (accountId: string, user: Sender, h: H, mini?: string) =>
  whoButton(
    { accountId, ...user, ...(mini === undefined ? {} : { mini }) },
    `${rowClass} min-w-0 flex-1 hover:bg-tg-hover`,
    h,
  )

/** A member: a tap opens them; an admin's Edit changes what they are. */
const memberRow = (model: Model, panel: RoomPanel, member: Member, h: H) => {
  const { accountId, chatId } = panel
  const words = [
    member.online === true ? t('online') : '',
    t(roleWords[member.role._tag]),
    member.tag ?? '',
  ].filter(part => part !== '')
  const own = member.own === true
  const changes =
    canInChat(model, chatId, 'moderation') &&
    !own &&
    member.role._tag !== 'Owner' &&
    (may(model, chatId, 'Ban') || may(model, chatId, 'AddAdmins'))
  return h.li
    .key(member.user.id)
    .class('flex items-center')
    .attrs({ 'aria-label': member.user.name })
    .children(
      someone(accountId, member.user, h, member.mini).children(
        roomFace(member.user.name, member.mini, 'Dialog', h),
        named(
          own
            ? t('{user} (you)', { user: member.user.name })
            : member.user.name,
          words.join(' · '),
          h,
        ),
      ),
      changes
        ? h.button
            .class(textButton)
            .attrs({
              type: 'button',
              'aria-label': t('Change {user}', { user: member.user.name }),
            })
            .on('click', Message.OpenedRoom({ view: 'member', chatId, member }))
            .children(t('Change'))
        : null,
    )
}

const membersView = (
  model: Model,
  panel: RoomPanel,
  h: H,
): ReadonlyArray<Child> => [
  h.input
    .key('search')
    .class(fieldClass)
    .attrs({
      type: 'search',
      placeholder: t('Search members'),
      'aria-label': t('Search members'),
    })
    .value(panel.query)
    .on('input', ({ value }) => Message.SearchedRoomMembers({ query: value })),
  !runs(model, panel.chatId)
    ? null
    : h.div
        .key('filters')
        .class('flex flex-wrap gap-1')
        .attrs({ role: 'tablist', 'aria-label': t('Which members') })
        .children(
          ...FILTERS.filter(
            ([filter]) =>
              filter === 'All' ||
              (filter === 'Admins'
                ? may(model, panel.chatId, 'AddAdmins')
                : false) ||
              canInChat(model, panel.chatId, 'limitMembers'),
          ).map(([filter, label]) =>
            h.button
              .key(filter)
              .class(
                `cursor-pointer rounded-tg-pill border-0 px-3 py-1 text-[13px] font-medium ${filter === panel.filter ? 'bg-tg-primary text-tg-primary-text' : 'bg-transparent text-tg-muted'}`,
              )
              .attrs({
                type: 'button',
                role: 'tab',
                'aria-selected': filter === panel.filter ? 'true' : 'false',
              })
              .on('click', Message.FilteredRoomMembers({ filter }))
              .children(t(label)),
          ),
        ),
  may(model, panel.chatId, 'Invite') && panel.filter === 'All'
    ? button(
        t('Add people##button'),
        Message.OpenedRoom({ view: 'add', chatId: panel.chatId }),
        h,
        `${textButton} self-start`,
      )
    : null,
  h.ul
    .key('list')
    .class(listClass)
    .attrs({ 'aria-label': t('Members') })
    .children(
      ...panel.members.map(member => memberRow(model, panel, member, h)),
    ),
  panel.members.length === 0 && panel.status === 'Loaded'
    ? emptyState({ icon: usersIcon(h), title: t('Nobody here') }, h)
    : null,
  more(panel, h),
]

const memberView = (
  model: Model,
  panel: RoomPanel,
  h: H,
): ReadonlyArray<Child> => {
  const { member, chatId } = panel
  if (member === undefined) {
    return []
  }
  const channel = kindIn(model, chatId) === 'Channel'
  const role = field(panel, 'role')

  const roles: ReadonlyArray<readonly [string, string]> = [
    ['Member', channel ? english('Subscriber') : english('Member')],
    ...(may(model, chatId, 'AddAdmins')
      ? [['Admin', english('Admin')] as const]
      : []),
    ...(may(model, chatId, 'Ban') && canInChat(model, chatId, 'limitMembers')
      ? [
          ...(channel ? [] : [['Restricted', english('Restricted')] as const]),
          ['Banned', english('Banned')] as const,
        ]
      : []),
  ]
  const removed = {
    calls: [
      {
        command: 'set_role',
        args: { chatId, user: member.user.id, role: { _tag: 'Left' } },
      },
    ],
    then: 'Back' as const,
  }
  return [
    someone(panel.accountId, member.user, h, member.mini)
      .key('who')
      .children(
        roomFace(member.user.name, member.mini, 'Dialog', h),
        named(member.user.name, t(roleWords[member.role._tag]), h),
      ),
    roles.length === 1
      ? null
      : select(panel, 'role', t('What they are here'), roles, h),
    role === 'Admin' && canInChat(model, chatId, 'adminRights')
      ? ticks(
          panel,
          t('What this admin may do'),
          ADMIN_RIGHTS.filter(([right]) =>
            channel
              ? !['Pin', 'Topics', 'Tags', 'Anonymous'].includes(right)
              : !['Post', 'EditPosts'].includes(right),
          ),
          h,
        )
      : null,
    role === 'Restricted'
      ? ticks(panel, t('What they may still do'), MEMBER_RIGHTS, h)
      : null,
    role === 'Restricted' || role === 'Banned'
      ? select(panel, 'span', t('For how long'), SPANS, h)
      : null,

    channel ||
    role === 'Banned' ||
    !canInChat(model, chatId, 'memberTags') ||
    !(may(model, chatId, 'Tags') || role === 'Admin')
      ? null
      : text(panel, 'tag', t('Tag beside the name'), h),
    h.div
      .key('buttons')
      .class(DIALOG.actions)
      .children(
        may(model, chatId, 'Ban') && member.role._tag !== 'Banned'
          ? askingButton(
              panel,
              channel ? t('Remove from channel') : t('Remove from group'),
              t('Remove {name}?', { name: member.user.name }),
              Message.PressedRoom(removed),
              h,
            )
          : h.span,
        roles.length === 1 ? null : submit(panel, t('Save'), h),
      ),
  ]
}

const chatsOf = (model: Model, accountId: string) =>
  model.accounts.find(account => account.id === accountId)?.chats ?? []

const addView = (
  model: Model,
  panel: RoomPanel,
  h: H,
): ReadonlyArray<Child> => [
  h.ul
    .key('people')
    .class(listClass)
    .attrs({ 'aria-label': t('People to add') })
    .children(
      ...chatsOf(model, panel.accountId)
        .filter(chat => chat.kind === 'Dialog')
        .map(chat =>
          tick(panel, chat.id, h.span.children(...emojiText(chat.title, h)), h),
        ),
    ),
  panel.refused !== undefined && canInChat(model, panel.chatId, 'inviteMembers')
    ? button(
        t('Send an invite'),
        Message.ClickedInviteRefused(),
        h,
        `${textButton} self-start`,
        panel.status !== 'Loaded',
      )
    : null,
  submitRow(panel, t('Add'), h),
]

const kindIn = (model: Model, chatId: string): Chat['kind'] | undefined =>
  accountOfChat(model.accounts, chatId)?.chats.find(chat => chat.id === chatId)
    ?.kind

// What it is called, and what its members may do.

const editView = (
  model: Model,
  panel: RoomPanel,
  h: H,
): ReadonlyArray<Child> => {
  const rule = editRule(model, panel.chatId)
  return [
    text(panel, 'title', t('Name##chat'), h, { off: rule?.title !== true }),
    rule?.description === true
      ? longText(panel, 'description', t('Description'), h)
      : null,
    rule?.publicName === true
      ? text(panel, 'name', t('Public address (empty: private)'), h)
      : null,
    submitRow(panel, t('Save'), h),
  ]
}

const permissionsView = (
  model: Model,
  panel: RoomPanel,
  h: H,
): ReadonlyArray<Child> => [
  // Of one topic: which.
  panel.topic === undefined
    ? null
    : h.p
        .key('topic')
        .class(muted)
        .children(...emojiText(panel.title, h)),
  ticks(panel, t('What members may do'), rightsToChoose(panel), h),
  canInChat(model, panel.chatId, 'slowMode')
    ? select(
        panel,
        'slow',
        t('Slow mode: between two messages of one'),
        SLOW,
        h,
      )
    : null,
  submitRow(panel, t('Save'), h),
]

// Coming in.

const linkFacts = (
  link: RoomPanel['links'][number],
  many: boolean,
  change: boolean,
): string =>
  [
    !many ? '' : link.main ? t('the lasting link') : link.name,
    link.ended
      ? t('ended')
      : link.expires > 0
        ? t('ends {day}', { day: day(link.expires) })
        : '',
    !many
      ? ''
      : link.limit > 0
        ? t('{used} of {limit} came', { used: link.used, limit: link.limit })
        : t('{used} came', { used: link.used }),
    link.asks
      ? t('an admin lets each in')
      : many || !change
        ? ''
        : t('everyone with it comes in'),
  ]
    .filter(part => part !== '')
    .join(' · ')

const linksView = (
  model: Model,
  panel: RoomPanel,
  h: H,
): ReadonlyArray<Child> => {
  const { chatId } = panel
  // Otherwise there is one, which can only be made anew.
  const many = canInChat(model, chatId, 'manyLinks')
  const change = changesLinks(model, chatId)
  return [
    panel.links.length === 0 && panel.status === 'Loaded'
      ? emptyState(
          {
            icon: linkIcon(h),
            title: t('No links yet'),
            action: many
              ? emptyButton(
                  t('New link'),
                  Message.OpenedRoom({ view: 'link', chatId }),
                  h,
                )
              : null,
          },
          h,
        )
      : null,
    many && !(panel.links.length === 0 && panel.status === 'Loaded')
      ? button(
          t('New link'),
          Message.OpenedRoom({ view: 'link', chatId }),
          h,
          `${textButton} self-start`,
        )
      : null,
    h.ul
      .key('list')
      .class(listClass)
      .attrs({ 'aria-label': t('Invite links') })
      .children(
        ...panel.links.map(link =>
          h.li
            .key(link.link)
            .class('flex flex-col gap-0.5 rounded-tg-row px-2 py-2')
            .attrs({ 'aria-label': link.name || link.link })
            .children(
              h.span
                .class('truncate text-[15px] select-text')
                .children(link.link),
              h.span
                .class('text-[13px] text-tg-muted')
                .children(linkFacts(link, many, change)),
              h.span.class('flex gap-1').children(
                button(
                  t('Copy'),
                  Message.CopiedRoomLink({ link: link.link }),
                  h,
                ),
                link.ended || (link.main && many) || !change
                  ? null
                  : button(
                      t('Change'),
                      Message.OpenedRoom({
                        view: 'link',
                        chatId,
                        link: link.link,
                      }),
                      h,
                    ),
                link.ended
                  ? null
                  : askingButton(
                      panel,
                      many ? t('End##link') : t('Make another'),
                      t('Nobody can join by this link any more. Go on?'),
                      Message.PressedRoom({
                        calls: [
                          {
                            command: 'end_link',
                            args: { chatId, link: link.link },
                          },
                        ],
                        then: 'Again',
                      }),
                      h,
                      link.link,
                    ),
              ),
            ),
        ),
      ),
  ]
}

/**
 * Whether links are changed after they were made, and can let in only those
 * an admin accepts. A chat with one link always can.
 */
const changesLinks = (model: Model, chatId: string): boolean =>
  !canInChat(model, chatId, 'manyLinks') ||
  canInChat(model, chatId, 'changeLinks')

const linkView = (
  model: Model,
  panel: RoomPanel,
  h: H,
): ReadonlyArray<Child> => {
  if (!changesLinks(model, panel.chatId)) {
    return [
      select(panel, 'span', t('Ends after'), LINK_SPANS, h),
      select(
        panel,
        'limit',
        t('How many may come'),
        LINK_LIMITS.map(
          limit =>
            [limit, limit === '0' ? english('Any number') : limit] as const,
        ),
        h,
      ),
      submitRow(panel, t('Make link'), h),
    ]
  }
  return [
    ...(canInChat(model, panel.chatId, 'manyLinks')
      ? [
          text(panel, 'name', t('Name (only admins see it)'), h),
          select(
            panel,
            'span',
            t('Ends after'),
            [
              ...(Number(field(panel, 'expires')) > 0
                ? [
                    [
                      'kept',
                      t('As it is: {day}', {
                        day: day(Number(field(panel, 'expires'))),
                      }),
                    ] as const,
                  ]
                : []),
              ...SPANS.map(([value, words]) =>
                value === '0'
                  ? ([value, english('Never')] as const)
                  : ([value, words] as const),
              ),
            ],
            h,
          ),
        ]
      : []),
    ticks(panel, t('Coming in'), [['asks', t('An admin lets each one in')]], h),
    panel.picks.includes('asks') || !canInChat(model, panel.chatId, 'manyLinks')
      ? null
      : text(panel, 'limit', t('How many may come (0: any number)'), h, {
          type: 'number',
        }),
    submitRow(panel, panel.link === undefined ? t('Make link') : t('Save'), h),
  ]
}

const asksView = (panel: RoomPanel, h: H): ReadonlyArray<Child> => [
  panel.asks.length === 0 && panel.status === 'Loaded'
    ? emptyState({ icon: userPlusIcon(h), title: t('Nobody asks to join') }, h)
    : null,
  h.ul
    .key('list')
    .class(listClass)
    .attrs({ 'aria-label': t('Requests to join') })
    .children(
      ...panel.asks.map(({ user, about, date }) => {
        const answer = (accept: boolean) =>
          Message.PressedRoom({
            calls: [
              {
                command: 'answer_ask',
                args: { chatId: panel.chatId, user: user.id, accept },
              },
            ],
            then: 'Again',
          })
        const busy = panel.status !== 'Loaded'
        return h.li
          .key(user.id)
          .class(`${rowClass} flex-wrap`)
          .attrs({ 'aria-label': user.name })
          .children(
            someone(panel.accountId, user, h).children(
              roomFace(user.name, undefined, 'Dialog', h),
              named(
                user.name,
                (about ?? '') === '' ? day(date) : (about ?? ''),
                h,
              ),
            ),
            button(t('Let in'), answer(true), h, textButton, busy),
            button(t('Turn down'), answer(false), h, danger, busy),
          )
      }),
    ),
]

const logView = (panel: RoomPanel, h: H): ReadonlyArray<Child> => [
  panel.log.length === 0 && panel.status === 'Loaded'
    ? emptyState({ icon: timerIcon(h), title: t('Nothing lately') }, h)
    : null,
  h.ul
    .key('list')
    .class(listClass)
    .attrs({ 'aria-label': t('Recent actions') })
    .children(
      ...panel.log.map(action =>
        h.li
          .key(action.id)
          .class('px-2 py-1.5 text-[15px] wrap-anywhere')
          .children(
            ...whoIn(
              action.who.name,
              [action.who],
              h,
              undefined,
              panel.accountId,
            ),
            ' ',
            ...emojiText(toldDeed(action.text), h),
            h.span
              .class('block text-[13px] text-tg-muted')
              .children(day(action.date)),
          ),
      ),
    ),
  more(panel, h),
]

// Clearing.

const clearView = (
  model: Model,
  panel: RoomPanel,
  h: H,
): ReadonlyArray<Child> => {
  const rule = clearRule(model, panel.chatId)
  const days = field(panel, 'what') === 'days'
  return [
    rule?.days === true
      ? select(
          panel,
          'what',
          t('What to clear'),
          [
            ['all', english('Everything')],
            ['days', t('Some days')],
          ],
          h,
        )
      : null,
    days ? text(panel, 'from', t('From##date'), h, { type: 'date' }) : null,
    days ? text(panel, 'to', t('Up to and with'), h, { type: 'date' }) : null,
    rule?.everyone === true && rule.own && (!days || rule.daysEveryone)
      ? ticks(panel, t('For whom'), [['everyone', t('For everyone in it')]], h)
      : null,
    h.p
      .key('warning')
      .class(muted)
      .children(
        rule?.own === false
          ? t(
              'It goes for everyone, and cannot be brought back. The chat stays.',
            )
          : t('It cannot be brought back. The chat stays in the list.'),
      ),
    submitRow(panel, t('Clear'), h, DIALOG.danger),
  ]
}

// Chats that go with it.

const chatsView = (panel: RoomPanel, h: H): ReadonlyArray<Child> => [
  panel.chats.length === 0 && panel.status === 'Loaded'
    ? emptyState({ icon: usersIcon(h), title: t('None') }, h)
    : null,
  h.ul
    .key('list')
    .class(listClass)
    .attrs({ 'aria-label': t(viewTitle[panel.view]) })
    .children(
      ...panel.chats.map(chat =>
        h.li.key(chat.id).children(
          h.button
            .class(`${rowClass} cursor-pointer hover:bg-tg-hover`)
            .attrs({
              type: 'button',
              'aria-label': t('Open {chat}', { chat: chat.title }),
            })
            .on('click', Message.ClickedNamedChat({ chat }))
            .children(
              roomFace(chat.title, chat.mini, chat.kind, h),
              named(
                chat.title,
                (chat.members ?? 0) === 0
                  ? ''
                  : chat.kind === 'Channel'
                    ? tCount(
                        chat.members ?? 0,
                        '{count} subscriber',
                        '{count} subscribers',
                      )
                    : tCount(
                        chat.members ?? 0,
                        '{count} member',
                        '{count} members',
                      ),
                h,
              ),
            ),
        ),
      ),
    ),
  more(panel, h),
]

// Folders.

const foldersView = (
  model: Model,
  panel: RoomPanel,
  h: H,
): ReadonlyArray<Child> => {
  const folders = model.folders[panel.accountId] ?? []
  const ids = folders.map(folder => folder.id)
  const moved = (at: number, by: number) =>
    Message.PressedRoom({
      calls: [
        {
          command: 'order_folders',
          args: {
            folders: placed(ids, at, at + by),
          },
        },
      ],
      then: 'Again',
    })
  const busy = panel.status !== 'Loaded'
  return [
    accountPick(model, panel, folderAccounts(model), h),
    folders.length === 0
      ? emptyState(
          {
            icon: folderIcon(h),
            title: t('No folders yet'),
            action: emptyButton(
              t('New folder'),
              Message.OpenedRoom({ view: 'folder', chatId: '' }),
              h,
            ),
          },
          h,
        )
      : null,
    h.ul
      .key('list')
      .class(listClass)
      .attrs({ 'aria-label': t('Folders') })
      .children(
        ...folders.map((folder, at) =>
          h.li
            .key(String(folder.id))
            .class('flex items-center gap-1')
            .attrs({ 'aria-label': folder.title })
            .children(
              h.button
                .class(`${rowClass} cursor-pointer hover:bg-tg-hover`)
                .attrs({
                  type: 'button',
                  'aria-label': t('Change {folder}', { folder: folder.title }),
                })
                .on(
                  'click',
                  Message.OpenedRoom({
                    view: 'folder',
                    chatId: '',
                    folder: folder.id,
                  }),
                )
                .children(...emojiText(folder.title, h)),
              button(t('Up'), moved(at, -1), h, textButton, busy || at === 0),
              button(
                t('Down'),
                moved(at, 1),
                h,
                textButton,
                busy || at === folders.length - 1,
              ),
            ),
        ),
      ),
    folders.length === 0
      ? null
      : button(
          t('New folder'),
          Message.OpenedRoom({ view: 'folder', chatId: '' }),
          h,
          `${textButton} self-start`,
        ),
  ]
}

// Quick replies.

const noReplies = (panel: RoomPanel): boolean =>
  panel.replies.length === 0 && panel.status === 'Loaded'

const repliesView = (
  model: Model,
  panel: RoomPanel,
  h: H,
): ReadonlyArray<Child> => [
  accountPick(model, panel, replyAccounts(model), h),
  noReplies(panel)
    ? emptyState(
        {
          icon: quoteIcon(h),
          title: t(
            'No quick replies yet. Keep words you send often, and put them into a message with “/”.',
          ),
          action: emptyButton(
            t('New quick reply'),
            Message.OpenedRoom({ view: 'reply', chatId: '' }),
            h,
          ),
        },
        h,
      )
    : h.p
        .key('how')
        .class(muted)
        .children(t('Type “/” and the shortcut in an empty message.')),
  h.ul
    .key('list')
    .class(listClass)
    .attrs({ 'aria-label': t('Quick replies') })
    .children(
      ...panel.replies.map(reply =>
        h.li.key(reply.id).children(
          h.button
            .class(`${rowClass} w-full cursor-pointer hover:bg-tg-hover`)
            .attrs({
              type: 'button',
              'aria-label': t('Change /{shortcut}', {
                shortcut: reply.shortcut,
              }),
            })
            .on(
              'click',
              Message.OpenedRoom({ view: 'reply', chatId: '', reply }),
            )
            .children(
              h.span
                .class('shrink-0 font-semibold')
                .children(`/${reply.shortcut}`),
              h.span
                .class('min-w-0 truncate text-tg-muted')
                .children(...emojiText(reply.text, h)),
            ),
        ),
      ),
    ),
  noReplies(panel)
    ? null
    : button(
        t('New quick reply'),
        Message.OpenedRoom({ view: 'reply', chatId: '' }),
        h,
        `${textButton} self-start`,
      ),
]

const replyView = (panel: RoomPanel, h: H): ReadonlyArray<Child> => [
  text(panel, 'shortcut', t('Shortcut, one word'), h),
  longText(panel, 'text', t('Text##of a quick reply'), h),
  h.div
    .key('buttons')
    .class(DIALOG.actions)
    .children(
      panel.reply === undefined
        ? null
        : askingButton(
            panel,
            t('Delete quick reply'),
            t('Delete this quick reply?'),
            Message.PressedRoom({
              calls: [
                {
                  command: 'delete_quick_reply',
                  args: { replyId: panel.reply.id },
                },
              ],
              then: 'Back',
            }),
            h,
          ),
      submit(panel, t('Save'), h),
    ),
]

const folderView = (
  model: Model,
  panel: RoomPanel,
  h: H,
): ReadonlyArray<Child> => {
  const { folder } = panel
  const shared = field(panel, 'shared')
  const busy = panel.status !== 'Loaded'
  const kinds = foldersCan(model, panel.accountId, 'folderKinds')
  const press = (command: string, then: 'Back' | 'Link') =>
    Message.PressedRoom({ calls: [{ command, args: { folder } }], then })
  return [
    text(panel, 'title', t('Folder name'), h),
    kinds
      ? ticks(panel, t('Kinds of chat'), [...FOLDER_KINDS, ...FOLDER_LESS], h)
      : null,
    h.h3
      .key('chats-title')
      .class('m-0 text-[14px] font-semibold text-tg-muted')
      .children(kinds ? t('Always in it') : t('Chats in it')),
    h.ul
      .key('chats')
      .class(`${listClass} max-h-60 overflow-y-auto`)
      .attrs({ 'aria-label': t('Chats in the folder') })
      .children(
        ...chatsOf(model, panel.accountId).map(chat =>
          tick(panel, chat.id, h.span.children(...emojiText(chat.title, h)), h),
        ),
      ),
    shared === ''
      ? null
      : h.div
          .key('shared')
          .class('flex items-center gap-2')
          .children(
            h.span
              .class('tg-folder-link min-w-0 flex-1 truncate select-text')
              .children(shared),
            button(t('Copy'), Message.CopiedRoomLink({ link: shared }), h),
          ),
    h.div
      .key('buttons')
      .class(DIALOG.actions)
      .children(
        folder === undefined
          ? null
          : askingButton(
              panel,
              t('Delete folder'),
              t('Delete this folder? Its chats stay.'),
              press('delete_folder', 'Back'),
              h,
            ),
        folder === undefined ||
          !foldersCan(model, panel.accountId, 'shareFolders')
          ? null
          : button(
              t('Share folder'),
              press('folder_link', 'Link'),
              h,
              textButton,
              busy,
            ),
        submit(panel, t('Save'), h),
      ),
  ]
}

/** Which account it is for, where several could. */
export const accountPick = (
  model: Model,
  panel: RoomPanel,
  accounts: Model['accounts'],
  h: H,
) =>
  accounts.length < 2
    ? null
    : h.select
        .key('account')
        .class(`${fieldClass} bg-tg-panel`)
        .attrs({ 'aria-label': t('Account') })
        .on('change', ({ value }) =>
          Message.PickedRoomAccount({ accountId: value }),
        )
        .children(
          ...accounts.map(account =>
            h.option
              .key(account.id)
              .attrs({ value: account.id })
              .prop('selected', account.id === panel.accountId)
              .children(accountName(model, account)),
          ),
        )

const channelView = (
  model: Model,
  panel: RoomPanel,
  h: H,
): ReadonlyArray<Child> => [
  accountPick(model, panel, channelAccounts(model), h),
  text(panel, 'title', t('Channel name'), h),
  longText(panel, 'description', t('Description'), h),
  submitRow(panel, t('Create'), h),
]

// A forum's topic.

const topicView = (
  model: Model,
  panel: RoomPanel,
  h: H,
): ReadonlyArray<Child> => {
  const { chatId, topic: topicId } = panel
  const topic = model.topics[chatId]?.topics.find(known => known.id === topicId)
  const quiet = topic !== undefined && isTopicQuiet(model, chatId, topic)
  const busy = panel.status !== 'Loaded'
  const manages = may(model, chatId, 'Topics')
  const looks = canInChat(model, chatId, 'manageTopics')
  const press = (
    label: string,
    command: string,
    args: Record<string, unknown>,
  ) =>
    button(
      label,
      Message.PressedRoom({
        calls: [{ command, args: { chatId, topicId, ...args } }],
        then: 'Close',
      }),
      h,
      textButton,
      busy,
    )
  return [
    text(panel, 'name', t('Topic name'), h),
    // The General topic has no picture, and a new one gets its colour.
    topicId === undefined || topic?.general === true || !looks
      ? null
      : h.div
          .key('icons')
          .class('flex max-h-40 flex-wrap gap-1 overflow-y-auto')
          .attrs({ role: 'radiogroup', 'aria-label': t('Icon') })
          .children(
            ...[{ id: '', emoji: '' }, ...panel.icons].map(icon =>
              h.button
                .key(icon.id)
                .class(
                  `flex size-10 cursor-pointer items-center justify-center rounded-tg-button border-0 text-[20px] ${field(panel, 'icon') === icon.id ? 'bg-tg-hover ring-2 ring-tg-primary' : 'bg-transparent'}`,
                )
                .attrs({
                  type: 'button',
                  role: 'radio',
                  'aria-checked':
                    field(panel, 'icon') === icon.id ? 'true' : 'false',
                  'aria-label': icon.id === '' ? t('No icon') : icon.emoji,
                })
                .on(
                  'click',
                  Message.EditedRoomField({ name: 'icon', value: icon.id }),
                )
                .children(
                  ...(icon.id === '' ? ['–'] : emojiText(icon.emoji, h)),
                ),
            ),
          ),
    ...(panel.runs === true && topicId === undefined
      ? newTopicFields(panel, h)
      : []),
    ...(panel.runs === true ? topicWays(panel, h) : []),
    topic === undefined || !looks
      ? null
      : h.div
          .key('state')
          .class('flex flex-wrap gap-1')
          .children(
            press(quiet ? t('Unmute') : t('Mute'), 'set_topic_muted', {
              muted: !quiet,
            }),
            manages
              ? press(
                  topic.pinned ? t('Unpin') : t('Pin'),
                  'set_topic_pinned',
                  {
                    pinned: !topic.pinned,
                  },
                )
              : null,
            manages
              ? press(
                  topic.closed === true ? t('Reopen') : t('Close topic'),
                  'set_topic_closed',
                  { closed: topic.closed !== true },
                )
              : null,
          ),
    submitRow(panel, topicId === undefined ? t('Create') : t('Save'), h),
  ]
}

const body = (model: Model, panel: RoomPanel, h: H): ReadonlyArray<Child> => {
  switch (panel.view) {
    case 'members':
      return membersView(model, panel, h)
    case 'member':
      return memberView(model, panel, h)
    case 'add':
      return addView(model, panel, h)
    case 'edit':
      return editView(model, panel, h)
    case 'permissions':
      return permissionsView(model, panel, h)
    case 'links':
      return linksView(model, panel, h)
    case 'link':
      return linkView(model, panel, h)
    case 'asks':
      return asksView(panel, h)
    case 'log':
      return logView(panel, h)
    case 'clear':
      return clearView(model, panel, h)
    case 'common':
    case 'similar':
      return chatsView(panel, h)
    case 'folders':
      return foldersView(model, panel, h)
    case 'folder':
      return folderView(model, panel, h)
    case 'channel':
      return channelView(model, panel, h)
    case 'replies':
      return repliesView(model, panel, h)
    case 'reply':
      return replyView(panel, h)
    case 'topic':
      return topicView(model, panel, h)
    case 'forum':
      return forumView(model, panel, h)
    case 'topicGroups':
      return topicGroupsView(panel, h)
    case 'dropTopic':
      return dropTopicView(model, panel, h)
    case 'dropForum':
      return dropForumView(model, panel, h)
  }
}

/** The panel, over everything, while open. */
export const roomDialog = (model: Model, h: H) => {
  const panel = Option.getOrUndefined(model.rooms.panel)
  if (panel === undefined) {
    return null
  }
  const title = t(viewTitle[panel.view])
  const iconButton =
    '-my-1 -ml-2 flex size-9 shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-tg-muted hover:bg-tg-hover pointer-coarse:size-11'
  return h.div.class(DIALOG.backdrop).children(
    h.div
      .class(`tg-room ${DIALOG.form} gap-3`)
      .attrs({
        role: 'dialog',
        'aria-modal': 'true',
        'aria-label': title,
        'aria-busy': panel.status === 'Loaded' ? 'false' : 'true',
      })
      .children(
        h.div
          .key('head')
          .class(DIALOG.head)
          .children(
            panel.from.length === 0
              ? null
              : h.button
                  .class(iconButton)
                  .attrs({ type: 'button', 'aria-label': t('Back') })
                  .on('click', Message.ClickedRoomBack())
                  .children(backIcon(h)),
            h.h2.class(DIALOG.title).children(title),
            closeButton(t('Close'), Message.ClosedRoom(), h),
          ),
        panel.note === ''
          ? null
          : h.p
              .key('note')
              .class('m-0 text-[14px] text-tg-danger')
              .attr('role', 'alert')
              .children(panel.note),
        panel.status === 'Loading'
          ? h.p
              .key('loading')
              .class(muted)
              .attr('role', 'status')
              .children(t('Loading…'))
          : null,
        h.div
          .key(panel.view)
          .class('flex flex-col gap-3')
          .children(...body(model, panel, h)),
      ),
  )
}

// The ways there.

const roomIcons: Partial<Record<RoomView, (h: H) => View.Input<Message>>> = {
  members: usersIcon,
  edit: editIcon,
  permissions: shieldIcon,
  links: linkIcon,
  asks: userPlusIcon,
  log: timerIcon,
  common: usersIcon,
  similar: channelIcon,
  clear: trashIcon,
  dropForum: trashIcon,
}

/** A profile's rows: what the account may look at and change there, and
 *  what of it is lost for good. */
export const profileRooms = (model: Model, chat: Chat, h: H) => {
  const chatId = chat.id
  const offers = (feature: Feature) => canInChat(model, chatId, feature)
  const info = model.chatInfos[chatId]
  const edit = editRule(model, chatId)
  const clear = clearRule(model, chatId)
  const run = forumRule(model, chatId)
  const group = isRoom(model, chatId)
  const rows: ReadonlyArray<readonly [RoomView, string, boolean]> = [
    [
      'members',
      // A group's plain list is its Members tab (membersView.ts).
      chat.kind === 'Channel'
        ? t('Subscribers')
        : runs(model, chatId)
          ? t('Manage members')
          : t('Search members'),
      group &&
        offers('members') &&
        (chat.kind === 'Group' || runs(model, chatId)),
    ],
    [
      'edit',
      chat.kind === 'Channel' ? t('Edit channel') : t('Edit group'),
      edit?.title === true || edit?.description === true,
    ],
    [
      'permissions',
      t(viewTitle.permissions),
      chat.kind === 'Group' &&
        offers('groupRules') &&
        !(opensTopics(model, chatId) && offers('topicRules')) &&
        may(model, chatId, 'Ban'),
    ],
    [
      'links',
      t(viewTitle.links),
      group &&
        offers('inviteLinks') &&
        (may(model, chatId, 'Invite') || run?.links === true),
    ],
    [
      'asks',
      t(viewTitle.asks),
      group &&
        offers('inviteLinks') &&
        changesLinks(model, chatId) &&
        may(model, chatId, 'Invite'),
    ],
    [
      'log',
      t(viewTitle.log),
      group && offers('adminLog') && runs(model, chatId),
    ],
    [
      'common',
      t(viewTitle.common),
      chat.kind === 'Dialog' && offers('related') && (info?.common ?? 0) > 0,
    ],
    [
      'similar',
      t(viewTitle.similar),
      chat.kind === 'Channel' && offers('related'),
    ],
    [
      'clear',
      t(viewTitle.clear),
      offers('clearHistory') &&
        (clear?.own === true || clear?.everyone === true),
    ],
    ['dropForum', t(viewTitle.dropForum), run?.delete === true],
  ]
  // What the app knows of a row already; nothing is asked for it.
  const members = model.rooms.counts[chatId]?.members ?? info?.members ?? 0
  const values: Partial<Record<RoomView, string>> = {
    members: members === 0 ? '' : `${members}`,
    common: `${info?.common ?? 0}`,
  }
  const shown = (losing: boolean) =>
    rows
      .filter(
        ([view, , wanted]) =>
          wanted && losing === (view === 'clear' || view === 'dropForum'),
      )
      .map(([view, label]) => {
        const icon = roomIcons[view]?.(h)
        const message = Message.OpenedRoom({ view, chatId })
        return losing
          ? actionRow({ icon, label, message, danger: true }, h)
          : navRow(
              { icon, title: label, value: values[view] ?? '', message },
              h,
            )
      })
  // As in the menus: a group is left where it is looked at.
  const leaves = chat.kind !== 'Saved' && canDeleteChat(model, chat)
  return {
    rows: shown(false),
    losses: [
      ...shown(true),
      leaves
        ? actionRow(
            {
              icon: chat.kind === 'Dialog' ? trashIcon(h) : logOutIcon(h),
              label: deleteChatLabel(chat.kind),
              message: Message.ClickedDeleteListed({ chatId }),
              danger: true,
            },
            h,
          )
        : null,
    ],
  }
}

/** "Monday: all day", as the core writes it. */
const openHours = (line: string): string => {
  const [, day, open] = /^(\w+): (.*)$/u.exec(line) ?? []
  return day === undefined || open === undefined
    ? told(line)
    : `${told(day)}: ${told(open)}`
}

/** What a business says of itself, under its about. */
export const shopFacts = (
  shop: Shop | undefined,
  bio: string,
): ReadonlyArray<readonly [string, string]> =>
  shop === undefined
    ? []
    : [
        [t('About the business'), shop.about === bio.trim() ? '' : shop.about],
        [t('Address'), shop.address],
        [t('Opening hours'), shop.hours.map(openHours).join('\n')],
        [t('Email'), shop.email],
        [t('Website'), shop.websites.join('\n')],
        [t('Catalogue'), shop.catalogue],
      ]

/** A person's birthday and business, for the profile's facts. */
export const personFacts = (
  model: Model,
  chatId: string,
): ReadonlyArray<readonly [string, string]> => {
  const info = model.chatInfos[chatId]
  return [
    [t('Birthday'), birthdayLabel(info?.birthday)],
    ...shopFacts(info?.shop, info?.bio ?? ''),
  ]
}

const badgeLook: Readonly<Record<Badge, readonly [string, string, string]>> = {
  Verified: ['✓', 'bg-tg-primary text-tg-primary-text', english('Verified')],
  Premium: ['★', 'bg-[#8b6cf0] text-white', english('Premium')],
  Scam: ['SCAM', 'bg-tg-danger text-tg-danger-text', english('Scam')],
  Fake: ['FAKE', 'bg-tg-danger text-tg-danger-text', english('Fake')],
}

/** What stands after a name: checked, paying, or a warning. */
export const nameBadge = (badge: Badge | undefined, h: H) => {
  if (badge === undefined) {
    return null
  }
  const [mark, look, name] = badgeLook[badge]
  const label = t(name)
  return h.span
    .key('badge')
    .class(
      `tg-name-badge ml-1 inline-flex h-4 min-w-4 shrink-0 items-center justify-center rounded-tg-badge px-1 align-[1px] text-[10px] leading-none font-bold ${look}`,
    )
    .attrs({ role: 'img', 'aria-label': label, title: label })
    .children(mark)
}

const barButton =
  'flex size-9 shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-tg-muted hover:bg-tg-hover disabled:cursor-default disabled:opacity-40 pointer-coarse:size-11'

/** The bar over the list while several chats are chosen. */
export const chosenBar = (model: Model, h: H) => {
  const chosen = Option.getOrUndefined(model.rooms.chosen)
  if (chosen === undefined) {
    return null
  }
  const faces = model.faces.filter(face => chosen.includes(face.id))
  const every = (is: (face: Model['faces'][number]) => boolean) =>
    faces.length > 0 && faces.every(is)
  const all: ReadonlyArray<readonly [ChosenChange, string, Child]> = [
    ['Read', t('Mark as read'), readIcon(h)],
    every(face => face.muted === true)
      ? ['Unmute', t('Unmute'), bellIcon(h)]
      : ['Mute', t('Mute'), bellOffIcon(h)],
    every(face => face.pinned === true)
      ? ['Unpin', t('Unpin'), unpinIcon(h)]
      : ['Pin', t('Pin'), pinIcon(h)],
    every(face => face.archived === true)
      ? ['Unarchive', t('Unarchive'), archiveIcon(h)]
      : ['Archive', t('Archive'), archiveIcon(h)],
  ]
  // What no chat in the list can take is not there, as in a chat's own menu;
  // what only the chosen ones cannot is dimmed until another is chosen.
  const changes = all.filter(([change]) =>
    model.faces.some(face => takesChange(model, face.id, change)),
  )
  return h.div
    .key('chosen')
    .class(
      'tg-chosen-chats flex items-center gap-1 border-b border-tg-border px-3 py-2',
    )
    .attrs({ role: 'toolbar', 'aria-label': t('Chosen chats') })
    .children(
      h.button
        .key('close')
        .class(barButton)
        .attrs({ type: 'button', 'aria-label': t('Stop choosing chats') })
        .on('click', Message.ClosedChosenChats())
        .children(closeIcon(h)),
      h.span
        .key('count')
        .class('min-w-0 flex-1 truncate text-[15px] font-medium')
        .children(t('{count} chosen', { count: chosen.length })),
      ...changes.map(([change, label, icon]) =>
        h.button
          .key(change)
          .class(barButton)
          .attrs({ type: 'button', 'aria-label': label, title: label })
          .disabled(!chosen.some(id => takesChange(model, id, change)))
          .on('click', Message.ClickedChosenChange({ change }))
          .children(icon),
      ),
    )
}
