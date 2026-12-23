/** The views of the panels in `aside.ts`, and the buttons that open them. */
import * as Option from 'effect/Option'
import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { canSubmit, foundTabs, onlyNote } from './aside'
import type {
  Aside,
  CommunityGroup,
  FoundTab,
  NoticeLevel,
  PlanFields,
  PlannedEvent,
  StatusKind,
} from './asideSchema'
import { faceFor } from './chatFace'
import { dateField, dateTimeRow, timeField } from './dateTimeRow'
import { closeIcon } from './icons'
import type { Model } from './main'
import { Message } from './message'
import { canInChat } from './networks'
import { previewText } from './overlays'
import { emojiText } from './richText'
import { atLabel } from './sendOptions'
import { baseChatId } from './topics'

type H = Html.H<Message>
type Panel<T extends Aside['_tag']> = Extract<Aside, { readonly _tag: T }>

const HOUR = 3600

const MUTES: ReadonlyArray<readonly [label: string, seconds: number]> = [
  ['15 minutes', HOUR / 4],
  ['1 hour', HOUR],
  ['3 hours', 3 * HOUR],
  ['8 hours', 8 * HOUR],
  ['24 hours', 24 * HOUR],
]

const LEVELS: ReadonlyArray<readonly [NoticeLevel, string]> = [
  ['all', 'All messages'],
  ['mentions', 'Only mentions of me'],
  ['nothing', 'Nothing'],
]

const KINDS: ReadonlyArray<readonly [StatusKind, string, string]> = [
  ['online', 'Online', ''],
  ['away', 'Away', ''],
  ['busy', 'Do not disturb', 'The network tells you of nothing.'],
  ['hidden', 'Hidden', 'You are shown as offline.'],
]

const FOUND: Readonly<Record<FoundTab, readonly [string, string]>> = {
  Mentions: ['Mentions', 'Nobody has mentioned you lately'],
  Kept: ['Kept', 'None. Choose Keep in the menu of a message.'],
}

const rowClass =
  'flex w-full cursor-pointer items-center gap-3 rounded-lg border-0 bg-transparent px-3 py-2 text-left text-[15px] text-tg-text hover:bg-tg-hover disabled:cursor-default disabled:opacity-50'

const linkClass =
  'cursor-pointer rounded-lg border-0 bg-transparent px-3 py-2 text-[15px] font-semibold text-tg-primary hover:bg-tg-hover disabled:cursor-default disabled:opacity-50'

const fieldClass =
  'block w-full min-w-0 rounded-lg border-2 border-tg-border bg-transparent px-3 py-2 text-[16px] text-tg-text outline-none placeholder:text-tg-muted focus:border-tg-primary disabled:opacity-50'

const headingClass = 'm-0 mt-1 text-[14px] font-semibold text-tg-muted'

const empty = (text: string, h: H) =>
  h.p
    .class('m-0 px-3 py-6 text-center text-[14px] text-tg-muted')
    .children(text)

/** A choice of a few, one of which holds. */
const choice = (
  label: string,
  detail: string,
  on: boolean,
  disabled: boolean,
  message: Message,
  h: H,
) =>
  h.button
    .key(label)
    .class(rowClass)
    .attrs({
      type: 'button',
      role: 'radio',
      'aria-checked': on ? 'true' : 'false',
    })
    .disabled(disabled)
    .on('click', message)
    .children(
      h.span
        .class(
          `size-4 shrink-0 rounded-full border-2 ${on ? 'border-tg-primary bg-tg-primary' : 'border-tg-muted'}`,
        )
        .attr('aria-hidden', 'true'),
      h.span
        .class('min-w-0')
        .children(
          h.span.class('block').children(label),
          detail === ''
            ? null
            : h.span.class('block text-[13px] text-tg-muted').children(detail),
        ),
    )

const more = (panel: Aside, message: Message, h: H) =>
  h.button
    .key('more')
    .class(linkClass)
    .attrs({ type: 'button' })
    .disabled(panel.status !== 'Loaded')
    .on('click', message)
    .children(panel.status === 'Busy' ? 'Loading…' : 'Show more')

const notices = (model: Model, panel: Panel<'Notices'>, h: H) => {
  const { chatId } = panel
  const muted = faceFor(model.faces, chatId).muted === true
  const busy = panel.status !== 'Loaded'
  return [
    canInChat(model, chatId, 'noticeLevels')
      ? h.div
          .key('levels')
          .attrs({ role: 'radiogroup', 'aria-label': 'Tell me of' })
          .children(
            h.h3.class(headingClass).children('Tell me of'),
            ...LEVELS.map(([level, label]) =>
              choice(
                label,
                '',
                panel.level === level && panel.status !== 'Loading',
                busy,
                Message.ChoseNoticeLevel({ level }),
                h,
              ),
            ),
          )
      : null,
    h.div.key('mute').children(
      h.h3.class(headingClass).children(muted ? 'Muted' : 'Mute'),
      muted
        ? h.button
            .key('unmute')
            .class(rowClass)
            .attrs({ type: 'button' })
            .on('click', Message.ClickedMuteChat({ chatId, muted: false }))
            .children('Unmute')
        : null,
      ...(canInChat(model, chatId, 'muteFor')
        ? MUTES.map(([label, seconds]) =>
            h.button
              .key(label)
              .class(rowClass)
              .attrs({ type: 'button' })
              .disabled(panel.status === 'Busy')
              .on('click', Message.ChoseMute({ seconds }))
              .children(`For ${label}`),
          )
        : []),
      muted
        ? null
        : h.button
            .key('good')
            .class(rowClass)
            .attrs({ type: 'button' })
            .on('click', Message.ClickedMuteChat({ chatId, muted: true }))
            .children('Until I turn it back on'),
    ),
  ]
}

const found = (model: Model, panel: Panel<'Found'>, h: H) => {
  const accounts = model.accounts.filter(
    account => foundTabs(model, account.id).length > 0,
  )
  const tabs = foundTabs(model, panel.accountId)
  return [
    accounts.length < 2
      ? null
      : h.div
          .key('accounts')
          .class('flex flex-wrap gap-1')
          .attrs({ role: 'group', 'aria-label': 'Account' })
          .children(
            ...accounts.map(account =>
              h.button
                .key(account.id)
                .class(
                  `cursor-pointer rounded-full border-0 px-3 py-1 text-[14px] ${account.id === panel.accountId ? 'bg-tg-primary text-tg-primary-text' : 'bg-tg-hover text-tg-text'}`,
                )
                .attrs({
                  type: 'button',
                  'aria-pressed':
                    account.id === panel.accountId ? 'true' : 'false',
                })
                .on(
                  'click',
                  Message.OpenedFound({
                    accountId: account.id,
                    tab: foundTabs(model, account.id).includes(panel.tab)
                      ? panel.tab
                      : (foundTabs(model, account.id)[0] ?? 'Mentions'),
                  }),
                )
                .children(account.title),
            ),
          ),
    h.div
      .key('tabs')
      .class('flex gap-1 border-b border-tg-border')
      .attrs({ role: 'tablist' })
      .children(
        ...tabs.map(tab =>
          h.button
            .key(tab)
            .class(
              `cursor-pointer border-0 border-b-2 bg-transparent px-3 py-2 text-[14px] font-medium ${tab === panel.tab ? 'border-tg-primary text-tg-primary' : 'border-transparent text-tg-muted'}`,
            )
            .attrs({
              type: 'button',
              role: 'tab',
              'aria-selected': tab === panel.tab ? 'true' : 'false',
            })
            .on(
              'click',
              Message.OpenedFound({ accountId: panel.accountId, tab }),
            )
            .children(FOUND[tab][0]),
        ),
      ),
    panel.rows.length === 0 && panel.status === 'Loaded'
      ? h.div.key('none').children(empty(FOUND[panel.tab][1], h))
      : h.ul
          .key('rows')
          .class('m-0 flex list-none flex-col p-0')
          .attr('aria-label', FOUND[panel.tab][0])
          .children(
            ...panel.rows.flatMap(({ chatId, title, line }) => {
              const messageId = line.id
              if (messageId === undefined) {
                return []
              }
              const who = line.mine ? 'You' : (line.sender?.name ?? '')
              return [
                h.li
                  .key(`${chatId}/${messageId}`)
                  .class('tg-noted flex items-center gap-1')
                  .children(
                    h.button
                      .class(
                        'min-w-0 flex-1 cursor-pointer rounded-lg border-0 bg-transparent px-3 py-2 text-left text-tg-text hover:bg-tg-hover',
                      )
                      .attrs({ type: 'button' })
                      .on(
                        'click',
                        Message.ClickedFoundLine({ chatId, messageId }),
                      )
                      .children(
                        h.span
                          .class('flex gap-2 text-[13px] text-tg-muted')
                          .children(
                            h.span
                              .class('min-w-0 flex-1 truncate')
                              .children(...emojiText(title, h)),
                            h.span
                              .class('shrink-0')
                              .children(
                                line.date === undefined
                                  ? line.time
                                  : atLabel(line.date, new Date()),
                              ),
                          ),
                        h.span
                          .class('line-clamp-3 text-[15px] wrap-anywhere')
                          .children(
                            who === ''
                              ? null
                              : h.span
                                  .class('font-medium')
                                  .children(`${who}: `),
                            ...emojiText(previewText(line), h),
                          ),
                      ),
                    h.button
                      .class(
                        'flex size-9 shrink-0 cursor-pointer items-center justify-center rounded-full border-0 bg-transparent text-tg-muted hover:bg-tg-hover',
                      )
                      .attrs({
                        type: 'button',
                        'aria-label': 'Take off this list',
                        title: 'Take off this list',
                      })
                      .on(
                        'click',
                        Message.ClickedDropFound({ chatId, messageId }),
                      )
                      .children(closeIcon(h)),
                  ),
              ]
            }),
          ),
    panel.next === undefined
      ? null
      : more(panel, Message.ClickedMoreFound(), h),
  ]
}

const textField = (
  label: string,
  placeholder: string,
  value: string,
  disabled: boolean,
  h: H,
) =>
  h.textarea
    .key('text')
    .class(
      `${fieldClass} max-h-[40dvh] min-h-[5rem] resize-none [field-sizing:content]`,
    )
    .attrs({ 'aria-label': label, placeholder })
    .disabled(disabled)
    .value(value)
    .on('input', ({ value }) => Message.UpdatedAsideText({ value }))

/** The form's own buttons. */
const buttons = (panel: Aside, label: string, h: H) =>
  h.div
    .key('buttons')
    .class('flex justify-end gap-1')
    .children(
      h.button
        .class(linkClass)
        .attrs({ type: 'button' })
        .on('click', Message.ClosedAside())
        .children('Cancel'),
      h.button
        .class(linkClass)
        .attrs({ type: 'button' })
        .disabled(!canSubmit(panel))
        .on('click', Message.SubmittedAside())
        .children(panel.status === 'Busy' ? 'Saving…' : label),
    )

const status = (model: Model, panel: Panel<'Status'>, h: H) => {
  const waits = panel.status !== 'Loaded'
  return [
    onlyNote(model, panel.accountId)
      ? h.p
          .key('about')
          .class('m-0 text-[13px] text-tg-muted')
          .children('Others see it beside your name for a day.')
      : h.div
          .key('kinds')
          .attrs({ role: 'radiogroup', 'aria-label': 'Shown as' })
          .children(
            ...KINDS.map(([kind, label, detail]) =>
              choice(
                label,
                detail,
                panel.kind === kind && panel.status !== 'Loading',
                waits,
                Message.ChoseStatusKind({ kind }),
                h,
              ),
            ),
          ),
    h.input
      .key('words')
      .class(fieldClass)
      .attrs({
        type: 'text',
        maxlength: '128',
        'aria-label': 'Status text',
        placeholder: 'A few words, seen by others',
      })
      .disabled(waits)
      .value(panel.text)
      .on('input', ({ value }) => Message.UpdatedAsideText({ value })),
    buttons(panel, 'Save', h),
  ]
}

const note = (panel: Panel<'Note'>, h: H) => [
  h.p
    .key('about')
    .class('m-0 text-[13px] text-tg-muted')
    .children('Only you see it, on all your devices.'),
  textField(
    'Note',
    'What to remember about them',
    panel.text,
    panel.status !== 'Loaded',
    h,
  ),
  buttons(panel, 'Save', h),
]

const ownName = (panel: Panel<'OwnName'>, h: H) => [
  h.p
    .key('about')
    .class('m-0 text-[13px] text-tg-muted')
    .children('Everyone there sees it. Empty: your usual name.'),
  h.input
    .key('name')
    .class(fieldClass)
    .attrs({
      type: 'text',
      maxlength: '32',
      'aria-label': 'Your name here',
      placeholder: 'Your usual name',
    })
    .disabled(panel.status !== 'Loaded')
    .value(panel.text)
    .on('input', ({ value }) => Message.UpdatedAsideText({ value })),
  buttons(panel, 'Save', h),
]

const planned = (panel: Panel<'Plans'>, event: PlannedEvent, h: H) =>
  h.li
    .key(event.id)
    .class('tg-planned rounded-xl bg-tg-hover px-3 py-2')
    .children(
      h.div
        .class('text-[13px] font-medium text-tg-primary')
        .children(
          event.on
            ? 'On now'
            : atLabel(event.start, new Date()).replace(/^./, first =>
                first.toUpperCase(),
              ),
        ),
      h.div
        .class('text-[16px] font-medium wrap-anywhere')
        .children(...emojiText(event.title, h)),
      event.place === undefined
        ? null
        : h.div
            .class('text-[14px] text-tg-muted wrap-anywhere')
            .children(...emojiText(event.place, h)),
      event.description === undefined
        ? null
        : h.div
            .class('mt-1 text-[14px] wrap-anywhere whitespace-pre-wrap')
            .children(...emojiText(event.description, h)),
      h.div.class('mt-1 flex items-center gap-2').children(
        h.span
          .class('flex-1 text-[13px] text-tg-muted')
          .children(`${event.coming} interested`),
        h.button
          .class(linkClass)
          .attrs({
            type: 'button',
            'aria-pressed': event.mine ? 'true' : 'false',
          })
          .disabled(panel.status !== 'Loaded')
          .on(
            'click',
            Message.ClickedCome({ event: event.id, come: !event.mine }),
          )
          .children(event.mine ? 'Not interested any more' : 'Interested'),
      ),
    )

const planInput = (
  panel: Panel<'NewPlan'>,
  field: keyof PlanFields,
  label: string,
  h: H,
) => {
  const type =
    field === 'date' || field === 'endDate'
      ? 'date'
      : field === 'time' || field === 'endTime'
        ? 'time'
        : 'text'
  return h.input
    .key(field)
    .class(
      type === 'date' ? dateField : type === 'time' ? timeField : fieldClass,
    )
    .attrs({
      type,
      'aria-label': label,
      ...(type === 'text' ? { placeholder: label, maxlength: '100' } : {}),
    })
    .disabled(panel.status === 'Busy')
    .value(panel.fields[field])
    .on('input', ({ value }) => Message.UpdatedPlanField({ field, value }))
}

const newPlan = (panel: Panel<'NewPlan'>, h: H) => [
  planInput(panel, 'name', 'Name of the event', h),
  h.h3.key('starts').class(headingClass).children('Starts'),
  h.div
    .key('start')
    .class(dateTimeRow)
    .children(
      planInput(panel, 'date', 'Start date', h),
      planInput(panel, 'time', 'Start time', h),
    ),
  h.h3.key('ends').class(headingClass).children('Ends (may be empty)'),
  h.div
    .key('end')
    .class(dateTimeRow)
    .children(
      planInput(panel, 'endDate', 'End date', h),
      planInput(panel, 'endTime', 'End time', h),
    ),
  planInput(panel, 'place', 'Where (may be empty)', h),
  h.textarea
    .key('about')
    .class(
      `${fieldClass} max-h-[40dvh] min-h-[5rem] resize-none [field-sizing:content]`,
    )
    .attrs({
      'aria-label': 'About the event',
      placeholder: 'About (may be empty)',
    })
    .disabled(panel.status === 'Busy')
    .value(panel.fields.about)
    .on('input', ({ value }) =>
      Message.UpdatedPlanField({ field: 'about', value }),
    ),
  buttons(panel, 'Create', h),
]

const plans = (model: Model, panel: Panel<'Plans'>, h: H) => [
  canInChat(model, panel.chatId, 'makeEvents')
    ? h.button
        .key('new')
        .class(`${linkClass} self-start`)
        .attrs({ type: 'button' })
        .on('click', Message.OpenedNewPlan({ chatId: panel.chatId }))
        .children('New event')
    : null,
  panel.events.length === 0
    ? panel.status === 'Loaded'
      ? h.div.key('none').children(empty('Nothing is planned', h))
      : null
    : h.ul
        .key('events')
        .class('m-0 flex list-none flex-col gap-2 p-0')
        .attr('aria-label', 'Events')
        .children(...panel.events.map(event => planned(panel, event, h))),
]

const communityGroup = (
  panel: Panel<'Community'>,
  group: CommunityGroup,
  h: H,
) => {
  const facts = [
    group.announcements ? 'Announcements' : '',
    group.members === undefined
      ? ''
      : group.members === 1
        ? '1 member'
        : `${group.members} members`,
  ].filter(fact => fact !== '')
  return h.li.key(group.id).children(
    h.button
      .class(rowClass)
      .attrs({
        type: 'button',
        'aria-label': `${group.joined ? 'Open' : 'Join'} ${group.title}`,
      })
      .disabled(panel.status !== 'Loaded')
      .on('click', Message.ClickedCommunityGroup({ group: group.id }))
      .children(
        h.span
          .class('min-w-0 flex-1')
          .children(
            h.span
              .class('block truncate')
              .children(...emojiText(group.title, h)),
            facts.length === 0
              ? null
              : h.span
                  .class('block text-[13px] text-tg-muted')
                  .children(facts.join(' · ')),
          ),
        group.joined
          ? null
          : h.span
              .class('shrink-0 font-semibold text-tg-primary')
              .children('Join'),
      ),
  )
}

/** The form for a new community or group, or the question before the end. */
const communityForm = (panel: Panel<'Community'>, h: H) => {
  const busy = panel.status === 'Busy'
  if (panel.form === 'End') {
    return [
      h.p
        .key('ask')
        .class('m-0 text-[15px]')
        .children(
          'Its groups stay, each on its own. The group for announcements goes away for everyone. This cannot be taken back.',
        ),
      buttons(panel, 'End the community', h),
    ]
  }
  const label =
    panel.form === 'Group' ? 'Name of the group' : 'Name of the community'
  return [
    h.input
      .key('name')
      .class(fieldClass)
      .attrs({
        type: 'text',
        maxlength: '100',
        'aria-label': label,
        placeholder: label,
      })
      .disabled(busy)
      .value(panel.name)
      .on('input', ({ value }) => Message.UpdatedAsideName({ value })),
    panel.form === 'Group'
      ? null
      : textField(
          'About the community',
          'About (may be empty)',
          panel.text,
          busy,
          h,
        ),
    buttons(panel, 'Create', h),
  ]
}

const community = (panel: Panel<'Community'>, h: H) => {
  if (panel.form !== 'None') {
    return communityForm(panel, h)
  }
  const { community: roof, own, mayMake } = panel.place
  const action = (label: string, message: Message) =>
    h.button
      .key(label)
      .class(`${linkClass} self-start`)
      .attrs({ type: 'button' })
      .disabled(panel.status !== 'Loaded')
      .on('click', message)
      .children(label)
  if (panel.status === 'Loading' || panel.status === 'Failed') {
    return []
  }
  if (roof === undefined) {
    return [
      h.div
        .key('none')
        .children(
          empty(
            mayMake
              ? 'This group is in no community'
              : 'This group is in no community. Its admins can put it into one.',
            h,
          ),
        ),
      mayMake
        ? action(
            'New community with this group',
            Message.ChoseCommunityForm({ form: 'Community' }),
          )
        : null,
      ...own.map(one =>
        h.button
          .key(one.id)
          .class(`${linkClass} self-start`)
          .attrs({ type: 'button' })
          .disabled(panel.status !== 'Loaded')
          .on('click', Message.ClickedPutInCommunity({ community: one.id }))
          .children('Put into ', ...emojiText(one.title, h)),
      ),
    ]
  }
  const stays = roof.groups.some(
    group => group.id === panel.chatId && group.announcements,
  )
  return [
    h.h3
      .key('title')
      .class('m-0 px-3 text-[17px] font-semibold wrap-anywhere')
      .children(...emojiText(roof.title, h)),
    roof.description === undefined
      ? null
      : h.p
          .key('about')
          .class('m-0 px-3 text-[14px] wrap-anywhere whitespace-pre-wrap')
          .children(...emojiText(roof.description, h)),
    h.ul
      .key('groups')
      .class('m-0 flex list-none flex-col p-0')
      .attr('aria-label', 'Groups of the community')
      .children(...roof.groups.map(group => communityGroup(panel, group, h))),
    ...(roof.runs
      ? [
          action('New group', Message.ChoseCommunityForm({ form: 'Group' })),
          stays
            ? null
            : action(
                'Take this group out',
                Message.ClickedTakeOutOfCommunity(),
              ),
          action(
            'End the community',
            Message.ChoseCommunityForm({ form: 'End' }),
          ),
        ]
      : []),
  ]
}

const communityTitle: Readonly<Record<Panel<'Community'>['form'], string>> = {
  None: 'Community',
  Community: 'New community',
  Group: 'New group in the community',
  End: 'End the community',
}

const posts = (panel: Panel<'Posts'>, h: H) => [
  h.button
    .key('new')
    .class(`${linkClass} self-start`)
    .attrs({ type: 'button' })
    .on('click', Message.OpenedNewThread({ chatId: panel.chatId, post: true }))
    .children('New post'),
  panel.topics.length === 0
    ? panel.status === 'Loaded' && panel.next === undefined
      ? h.div.key('none').children(empty('No posts yet', h))
      : null
    : h.ul
        .key('posts')
        .class('m-0 flex list-none flex-col p-0')
        .attr('aria-label', 'Posts')
        .children(
          ...panel.topics.map(topic =>
            h.li.key(String(topic.id)).children(
              h.button
                .class(rowClass)
                .attrs({ type: 'button' })
                .on('click', Message.ClickedForumPost({ topicId: topic.id }))
                .children(
                  h.span
                    .class('min-w-0 flex-1 wrap-anywhere')
                    .children(...emojiText(topic.name, h)),
                ),
            ),
          ),
        ),
  panel.next === undefined ? null : more(panel, Message.ClickedMorePosts(), h),
]

const thread = (panel: Panel<'Thread'>, h: H) => {
  const busy = panel.status === 'Busy'
  return [
    h.input
      .key('name')
      .class(fieldClass)
      .attrs({
        type: 'text',
        maxlength: '100',
        'aria-label': panel.post ? 'Title' : 'Name of the thread',
        placeholder: panel.post ? 'Title' : 'Name of the thread',
      })
      .disabled(busy)
      .value(panel.name)
      .on('input', ({ value }) => Message.UpdatedAsideName({ value })),
    textField(
      'Text',
      panel.post ? 'Text' : 'First message (may be empty)',
      panel.text,
      busy,
      h,
    ),
    buttons(panel, panel.post ? 'Post' : 'Start', h),
  ]
}

const titleOf = (panel: Aside): string => {
  switch (panel._tag) {
    case 'Notices':
      return 'Notifications'
    case 'Found':
      return 'Mentions and kept messages'
    case 'Status':
      return `Status of ${panel.title}`
    case 'Note':
      return `Note on ${panel.title}`
    case 'OwnName':
      return `Your name in ${panel.title}`
    case 'Plans':
      return 'Events'
    case 'NewPlan':
      return 'New event'
    case 'Community':
      return communityTitle[panel.form]
    case 'Posts':
      return panel.title
    case 'Thread':
      return panel.post ? 'New post' : 'New thread'
  }
}

const contents = (
  model: Model,
  panel: Aside,
  h: H,
): ReadonlyArray<View.Input<Message>> => {
  switch (panel._tag) {
    case 'Notices':
      return notices(model, panel, h)
    case 'Found':
      return found(model, panel, h)
    case 'Status':
      return status(model, panel, h)
    case 'Note':
      return note(panel, h)
    case 'OwnName':
      return ownName(panel, h)
    case 'Plans':
      return plans(model, panel, h)
    case 'NewPlan':
      return newPlan(panel, h)
    case 'Community':
      return community(panel, h)
    case 'Posts':
      return posts(panel, h)
    case 'Thread':
      return thread(panel, h)
  }
}

/** The open panel, over everything. */
export const asideDialog = (model: Model, h: H) => {
  const panel = Option.getOrUndefined(model.aside)
  if (panel === undefined) {
    return null
  }
  const title = titleOf(panel)
  const waits = panel.status === 'Loading' || panel.status === 'Busy'
  return h.div
    .key(`aside:${panel._tag}`)
    .class(
      'fixed inset-0 z-100 flex items-center justify-center bg-black/45 p-4',
    )
    .children(
      h.div
        .class(
          'tg-aside animate-menu-in flex max-h-[calc(100dvh-2rem)] w-full max-w-[26rem] flex-col gap-2 rounded-2xl bg-tg-panel p-4 text-tg-text shadow-[0_0.25rem_1.5rem_rgba(0,0,0,0.4)]',
        )
        .attrs({
          role: 'dialog',
          'aria-modal': 'true',
          'aria-label': title,
          'aria-busy': waits ? 'true' : 'false',
        })
        .children(
          h.div
            .class('flex items-center gap-2')
            .children(
              h.h2
                .class('m-0 min-w-0 flex-1 truncate text-[18px] font-semibold')
                .children(...emojiText(title, h)),
              h.button
                .class(
                  'flex size-9 shrink-0 cursor-pointer items-center justify-center rounded-full border-0 bg-transparent text-tg-muted hover:bg-tg-hover',
                )
                .attrs({ type: 'button', 'aria-label': 'Close' })
                .on('click', Message.ClosedAside())
                .children(closeIcon(h)),
            ),
          panel.status === 'Loading'
            ? h.p
                .key('loading')
                .class('m-0 text-[14px] text-tg-muted')
                .children('Loading…')
            : null,
          panel.error === ''
            ? null
            : h.p
                .key('error')
                .class('m-0 text-[14px] break-words text-tg-danger')
                .attr('role', 'alert')
                .children(panel.error),
          h.div
            .key('contents')
            .class('flex min-h-0 flex-col gap-2 overflow-y-auto')
            .children(...contents(model, panel, h)),
        ),
    )
}

const profileRow = (label: string, message: Message, h: H) =>
  h.button
    .key(label)
    .class(
      'block w-full cursor-pointer border-0 bg-transparent px-4 py-2 text-left text-[15px] text-tg-primary hover:bg-tg-hover',
    )
    .attrs({ type: 'button' })
    .on('click', message)
    .children(label)

/** A profile's rows: what the person says about now, the note, the plans. */
export const profileAside = (
  model: Model,
  chat: { readonly id: string; readonly kind: string; readonly title: string },
  h: H,
): View.Input<Message> => {
  const text = chat.kind === 'Dialog' ? (model.statusTexts[chat.id] ?? '') : ''
  const rows = [
    text === ''
      ? null
      : h.div
          .key('status')
          .class('px-4 py-1.5')
          .children(
            h.div
              .class('text-[15px] wrap-anywhere text-tg-text')
              .children(...emojiText(text, h)),
            h.div.class('text-[13px] text-tg-muted').children('Status'),
          ),
    chat.kind === 'Dialog' &&
    model.people.ofChat[chat.id] !== undefined &&
    canInChat(model, chat.id, 'personNotes')
      ? profileRow('Note', Message.OpenedNote({ chatId: chat.id }), h)
      : null,
    // In a server; a group DM has no names of its own.
    faceFor(model.faces, baseChatId(chat.id)).forum === true &&
    canInChat(model, chat.id, 'ownNames')
      ? profileRow(
          'Your name here',
          Message.OpenedOwnName({ chatId: chat.id, title: chat.title }),
          h,
        )
      : null,
    chat.kind !== 'Dialog' && canInChat(model, chat.id, 'groupEvents')
      ? profileRow('Events', Message.OpenedPlans({ chatId: chat.id }), h)
      : null,
    chat.kind === 'Group' && canInChat(model, chat.id, 'communities')
      ? profileRow('Community', Message.OpenedCommunity({ chatId: chat.id }), h)
      : null,
  ]
  return rows.every(row => row === null)
    ? null
    : h.div
        .key('aside')
        .class('pb-2')
        .children(...rows)
}
