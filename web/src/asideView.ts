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
import { DIALOG } from './dialogParts'
import { emptyButton, emptyState } from './emptyParts'
/** The views of the panels in `aside.ts`, and the buttons that open them. */
import {
  bookmarkIcon,
  closeIcon,
  dayIcon,
  editIcon,
  mentionIcon,
  userIcon,
  usersIcon,
} from './icons'
import type { Model } from './main'
import { Message } from './message'
import { canInChat } from './networks'
import { previewText } from './overlays'
import { factRow } from './profileParts'
import { emojiText } from './richText'
import { atLabel } from './sendOptions'
import { navRow } from './settingsParts'
import { baseChatId } from './topics'
import { english, t, tCount } from './words'

type H = Html.H<Message>
type Panel<T extends Aside['_tag']> = Extract<Aside, { readonly _tag: T }>

const HOUR = 3600

const MUTES: ReadonlyArray<readonly [label: string, seconds: number]> = [
  [english('For 15 minutes'), HOUR / 4],
  [english('For 1 hour'), HOUR],
  [english('For 3 hours'), 3 * HOUR],
  [english('For 8 hours'), 8 * HOUR],
  [english('For 24 hours'), 24 * HOUR],
]

const LEVELS: ReadonlyArray<readonly [NoticeLevel, string]> = [
  ['all', english('All messages')],
  ['mentions', english('Only mentions of me')],
  ['nothing', english('Nothing')],
]

const KINDS: ReadonlyArray<readonly [StatusKind, string, string]> = [
  ['online', english('Online'), ''],
  ['away', english('Away'), ''],
  [
    'busy',
    english('Do not disturb'),
    english('The network tells you of nothing.'),
  ],
  ['hidden', english('Hidden'), english('You are shown as offline.')],
]

const FOUND: Readonly<Record<FoundTab, readonly [string, string]>> = {
  Mentions: [english('Mentions'), english('Nobody has mentioned you lately')],
  Kept: [
    english('Kept'),
    english('None. Choose Keep in the menu of a message.'),
  ],
}

const rowClass =
  'flex w-full cursor-pointer items-center gap-3 rounded-tg-item border-0 bg-transparent px-3 py-2 text-left text-[15px] text-tg-text hover:bg-tg-hover disabled:cursor-default disabled:opacity-50'

const fieldClass =
  'block w-full min-w-0 rounded-tg-field border-2 border-tg-border bg-transparent px-3 py-2 text-[16px] text-tg-text outline-none placeholder:text-tg-muted focus:border-tg-primary disabled:opacity-50'

const headingClass = 'm-0 mt-1 text-[14px] font-semibold text-tg-muted'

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
          `size-4 shrink-0 rounded-tg-tick border-2 ${on ? 'border-tg-primary bg-tg-primary' : 'border-tg-muted'}`,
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
    .class(DIALOG.button)
    .attrs({ type: 'button' })
    .disabled(panel.status !== 'Loaded')
    .on('click', message)
    .children(panel.status === 'Busy' ? t('Loading…') : t('Show more'))

const notices = (model: Model, panel: Panel<'Notices'>, h: H) => {
  const { chatId } = panel
  const muted = faceFor(model.faces, chatId).muted === true
  const busy = panel.status !== 'Loaded'
  return [
    canInChat(model, chatId, 'noticeLevels')
      ? h.div
          .key('levels')
          .attrs({ role: 'radiogroup', 'aria-label': t('Tell me of') })
          .children(
            h.h3.class(headingClass).children(t('Tell me of')),
            ...LEVELS.map(([level, label]) =>
              choice(
                t(label),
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
      h.h3.class(headingClass).children(muted ? t('Muted') : t('Mute')),
      muted
        ? h.button
            .key('unmute')
            .class(rowClass)
            .attrs({ type: 'button' })
            .on('click', Message.ClickedMuteChat({ chatId, muted: false }))
            .children(t('Unmute'))
        : null,
      ...(canInChat(model, chatId, 'muteFor')
        ? MUTES.map(([label, seconds]) =>
            h.button
              .key(label)
              .class(rowClass)
              .attrs({ type: 'button' })
              .disabled(panel.status === 'Busy')
              .on('click', Message.ChoseMute({ seconds }))
              .children(t(label)),
          )
        : []),
      muted
        ? null
        : h.button
            .key('good')
            .class(rowClass)
            .attrs({ type: 'button' })
            .on('click', Message.ClickedMuteChat({ chatId, muted: true }))
            .children(t('Until I turn it back on')),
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
          .attrs({ role: 'group', 'aria-label': t('Account') })
          .children(
            ...accounts.map(account =>
              h.button
                .key(account.id)
                .class(
                  `cursor-pointer rounded-tg-pill border-0 px-3 py-1 text-[14px] ${account.id === panel.accountId ? 'bg-tg-primary text-tg-primary-text' : 'bg-tg-hover text-tg-text'}`,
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
            .children(t(FOUND[tab][0])),
        ),
      ),
    panel.rows.length === 0 && panel.status === 'Loaded'
      ? emptyState(
          {
            icon: panel.tab === 'Kept' ? bookmarkIcon(h) : mentionIcon(h),
            title: t(FOUND[panel.tab][1]),
          },
          h,
        )
      : h.ul
          .key('rows')
          .class('m-0 flex list-none flex-col p-0')
          .attr('aria-label', t(FOUND[panel.tab][0]))
          .children(
            ...panel.rows.flatMap(({ chatId, title, line }) => {
              const messageId = line.id
              if (messageId === undefined) {
                return []
              }
              const who = line.mine ? t('You') : (line.sender?.name ?? '')
              return [
                h.li
                  .key(`${chatId}/${messageId}`)
                  .class('tg-noted flex items-center gap-1')
                  .children(
                    h.button
                      .class(
                        'min-w-0 flex-1 cursor-pointer rounded-tg-item border-0 bg-transparent px-3 py-2 text-left text-tg-text hover:bg-tg-hover',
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
                        'flex size-9 shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-tg-muted hover:bg-tg-hover',
                      )
                      .attrs({
                        type: 'button',
                        'aria-label': t('Take off this list'),
                        title: t('Take off this list'),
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
    .class(DIALOG.partActions)
    .children(
      h.button
        .class(DIALOG.button)
        .attrs({ type: 'button' })
        .on('click', Message.ClosedAside())
        .children(t('Cancel')),
      h.button
        .class(DIALOG.button)
        .attrs({ type: 'button' })
        .disabled(!canSubmit(panel))
        .on('click', Message.SubmittedAside())
        .children(panel.status === 'Busy' ? t('Saving…') : label),
    )

const status = (model: Model, panel: Panel<'Status'>, h: H) => {
  const waits = panel.status !== 'Loaded'
  return [
    onlyNote(model, panel.accountId)
      ? h.p
          .key('about')
          .class('m-0 text-[13px] text-tg-muted')
          .children(t('Others see it beside your name for a day.'))
      : h.div
          .key('kinds')
          .attrs({ role: 'radiogroup', 'aria-label': t('Shown as') })
          .children(
            ...KINDS.map(([kind, label, detail]) =>
              choice(
                t(label),
                detail === '' ? '' : t(detail),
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
        'aria-label': t('Status text'),
        placeholder: t('A few words, seen by others'),
      })
      .disabled(waits)
      .value(panel.text)
      .on('input', ({ value }) => Message.UpdatedAsideText({ value })),
    buttons(panel, t('Save'), h),
  ]
}

const note = (panel: Panel<'Note'>, h: H) => [
  h.p
    .key('about')
    .class('m-0 text-[13px] text-tg-muted')
    .children(t('Only you see it, on all your devices.')),
  textField(
    t('Note'),
    t('What to remember about them'),
    panel.text,
    panel.status !== 'Loaded',
    h,
  ),
  buttons(panel, t('Save'), h),
]

const ownName = (panel: Panel<'OwnName'>, h: H) => [
  h.p
    .key('about')
    .class('m-0 text-[13px] text-tg-muted')
    .children(t('Everyone there sees it. Empty: your usual name.')),
  h.input
    .key('name')
    .class(fieldClass)
    .attrs({
      type: 'text',
      maxlength: '32',
      'aria-label': t('Your name here'),
      placeholder: t('Your usual name'),
    })
    .disabled(panel.status !== 'Loaded')
    .value(panel.text)
    .on('input', ({ value }) => Message.UpdatedAsideText({ value })),
  buttons(panel, t('Save'), h),
]

const planned = (panel: Panel<'Plans'>, event: PlannedEvent, h: H) =>
  h.li
    .key(event.id)
    .class('tg-planned rounded-tg-card bg-tg-hover px-3 py-2')
    .children(
      h.div
        .class('text-[13px] font-medium text-tg-primary')
        .children(
          event.on
            ? t('On now')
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
          .children(
            tCount(event.coming, '{count} interested', '{count} interested'),
          ),
        h.button
          .class(DIALOG.button)
          .attrs({
            type: 'button',
            'aria-pressed': event.mine ? 'true' : 'false',
          })
          .disabled(panel.status !== 'Loaded')
          .on(
            'click',
            Message.ClickedCome({ event: event.id, come: !event.mine }),
          )
          .children(
            event.mine ? t('Not interested any more') : t('Interested'),
          ),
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
  planInput(panel, 'name', t('Name of the event'), h),
  h.h3.key('starts').class(headingClass).children(t('Starts')),
  h.div
    .key('start')
    .class(dateTimeRow)
    .children(
      planInput(panel, 'date', t('Start date'), h),
      planInput(panel, 'time', t('Start time'), h),
    ),
  h.h3.key('ends').class(headingClass).children(t('Ends (may be empty)')),
  h.div
    .key('end')
    .class(dateTimeRow)
    .children(
      planInput(panel, 'endDate', t('End date'), h),
      planInput(panel, 'endTime', t('End time'), h),
    ),
  planInput(panel, 'place', t('Where (may be empty)'), h),
  h.textarea
    .key('about')
    .class(
      `${fieldClass} max-h-[40dvh] min-h-[5rem] resize-none [field-sizing:content]`,
    )
    .attrs({
      'aria-label': t('About the event'),
      placeholder: t('About (may be empty)'),
    })
    .disabled(panel.status === 'Busy')
    .value(panel.fields.about)
    .on('input', ({ value }) =>
      Message.UpdatedPlanField({ field: 'about', value }),
    ),
  buttons(panel, t('Create'), h),
]

const plans = (model: Model, panel: Panel<'Plans'>, h: H) => [
  canInChat(model, panel.chatId, 'makeEvents') &&
  (panel.events.length > 0 || panel.status !== 'Loaded')
    ? h.button
        .key('new')
        .class(`${DIALOG.button} self-start`)
        .attrs({ type: 'button' })
        .on('click', Message.OpenedNewPlan({ chatId: panel.chatId }))
        .children(t('New event'))
    : null,
  panel.events.length === 0
    ? panel.status === 'Loaded'
      ? emptyState(
          {
            icon: dayIcon(h),
            title: t('Nothing is planned'),
            action: canInChat(model, panel.chatId, 'makeEvents')
              ? emptyButton(
                  t('New event'),
                  Message.OpenedNewPlan({ chatId: panel.chatId }),
                  h,
                )
              : null,
          },
          h,
        )
      : null
    : h.ul
        .key('events')
        .class('m-0 flex list-none flex-col gap-2 p-0')
        .attr('aria-label', t('Events'))
        .children(...panel.events.map(event => planned(panel, event, h))),
]

const communityGroup = (
  panel: Panel<'Community'>,
  group: CommunityGroup,
  h: H,
) => {
  const facts = [
    group.announcements ? t('Announcements') : '',
    group.members === undefined
      ? ''
      : tCount(group.members, '{count} member', '{count} members'),
  ].filter(fact => fact !== '')
  return h.li.key(group.id).children(
    h.button
      .class(rowClass)
      .attrs({
        type: 'button',
        'aria-label': group.joined
          ? t('Open {chat}', { chat: group.title })
          : t('Join {chat}', { chat: group.title }),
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
              .children(t('Join')),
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
          t(
            'Its groups stay, each on its own. The group for announcements goes away for everyone. This cannot be taken back.',
          ),
        ),
      buttons(panel, t('End the community'), h),
    ]
  }
  const label =
    panel.form === 'Group' ? t('Name of the group') : t('Name of the community')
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
          t('About the community'),
          t('About (may be empty)'),
          panel.text,
          busy,
          h,
        ),
    buttons(panel, t('Create'), h),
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
      .class(`${DIALOG.button} self-start`)
      .attrs({ type: 'button' })
      .disabled(panel.status !== 'Loaded')
      .on('click', message)
      .children(label)
  if (panel.status === 'Loading' || panel.status === 'Failed') {
    return []
  }
  if (roof === undefined) {
    return [
      emptyState(
        {
          icon: usersIcon(h),
          title: mayMake
            ? t('This group is in no community')
            : t(
                'This group is in no community. Its admins can put it into one.',
              ),
          action: mayMake
            ? emptyButton(
                t('New community with this group'),
                Message.ChoseCommunityForm({ form: 'Community' }),
                h,
                panel.status !== 'Loaded',
              )
            : null,
        },
        h,
      ),
      ...own.map(one =>
        h.button
          .key(one.id)
          .class(`${DIALOG.button} self-start`)
          .attrs({ type: 'button' })
          .disabled(panel.status !== 'Loaded')
          .on('click', Message.ClickedPutInCommunity({ community: one.id }))
          .children(
            ...emojiText(
              t('Put into {community}', { community: one.title }),
              h,
            ),
          ),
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
      .attr('aria-label', t('Groups of the community'))
      .children(...roof.groups.map(group => communityGroup(panel, group, h))),
    ...(roof.runs
      ? [
          action(t('New group'), Message.ChoseCommunityForm({ form: 'Group' })),
          stays
            ? null
            : action(
                t('Take this group out'),
                Message.ClickedTakeOutOfCommunity(),
              ),
          action(
            t('End the community'),
            Message.ChoseCommunityForm({ form: 'End' }),
          ),
        ]
      : []),
  ]
}

const communityTitle: Readonly<Record<Panel<'Community'>['form'], string>> = {
  None: 'Community',
  Community: english('New community'),
  Group: english('New group in the community'),
  End: english('End the community'),
}

const posts = (panel: Panel<'Posts'>, h: H) => [
  h.button
    .key('new')
    .class(`${DIALOG.button} self-start`)
    .attrs({ type: 'button' })
    .on('click', Message.OpenedNewThread({ chatId: panel.chatId, post: true }))
    .children(t('New post')),
  panel.topics.length === 0
    ? panel.status === 'Loaded' && panel.next === undefined
      ? emptyState(
          {
            icon: editIcon(h),
            title: t('No posts yet'),
            action: emptyButton(
              t('New post'),
              Message.OpenedNewThread({ chatId: panel.chatId, post: true }),
              h,
            ),
          },
          h,
        )
      : null
    : h.ul
        .key('posts')
        .class('m-0 flex list-none flex-col p-0')
        .attr('aria-label', t('Posts'))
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
        'aria-label': panel.post ? t('Title') : t('Name of the thread'),
        placeholder: panel.post ? t('Title') : t('Name of the thread'),
      })
      .disabled(busy)
      .value(panel.name)
      .on('input', ({ value }) => Message.UpdatedAsideName({ value })),
    textField(
      t('Text'),
      panel.post ? t('Text') : t('First message (may be empty)'),
      panel.text,
      busy,
      h,
    ),
    buttons(panel, panel.post ? t('Post##publish') : t('Start'), h),
  ]
}

const titleOf = (panel: Aside): string => {
  switch (panel._tag) {
    case 'Notices':
      return t('Notifications')
    case 'Found':
      return t('Mentions and kept messages')
    case 'Status':
      return t('Status of {account}', { account: panel.title })
    case 'Note':
      return t('Note on {name}', { name: panel.title })
    case 'OwnName':
      return t('Your name in {chat}', { chat: panel.title })
    case 'Plans':
      return t('Events')
    case 'NewPlan':
      return t('New event')
    case 'Community':
      return t(communityTitle[panel.form])
    case 'Posts':
      return panel.title
    case 'Thread':
      return panel.post ? t('New post') : t('New thread')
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
    .class(DIALOG.backdrop)
    .children(
      h.div
        .class(`tg-aside ${DIALOG.form} gap-2`)
        .attrs({
          role: 'dialog',
          'aria-modal': 'true',
          'aria-label': title,
          'aria-busy': waits ? 'true' : 'false',
        })
        .children(
          h.div.class(DIALOG.head).children(
            h.h2.class(DIALOG.title).children(...emojiText(title, h)),
            h.button
              .class(
                'flex size-9 shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-tg-muted hover:bg-tg-hover',
              )
              .attrs({ type: 'button', 'aria-label': t('Close') })
              .on('click', Message.ClosedAside())
              .children(closeIcon(h)),
          ),
          panel.status === 'Loading'
            ? h.p
                .key('loading')
                .class('m-0 text-[14px] text-tg-muted')
                .children(t('Loading…'))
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

const profileRow = (
  label: string,
  icon: View.Input<Message>,
  message: Message,
  h: H,
) => navRow({ icon, title: label, message }, h)

/** What the person says about now, among what is known of them. */
export const statusFact = (
  model: Model,
  chat: { readonly id: string; readonly kind: string },
  h: H,
) => {
  const text = chat.kind === 'Dialog' ? (model.statusTexts[chat.id] ?? '') : ''
  return text === '' ? null : factRow(t('Status'), emojiText(text, h), h)
}

/** A profile's rows: the note, the name in a server, the plans. */
export const profileAside = (
  model: Model,
  chat: { readonly id: string; readonly kind: string; readonly title: string },
  h: H,
): ReadonlyArray<View.Input<Message>> => [
  chat.kind === 'Dialog' &&
  model.people.ofChat[chat.id] !== undefined &&
  canInChat(model, chat.id, 'personNotes')
    ? profileRow(
        t('Note'),
        editIcon(h),
        Message.OpenedNote({ chatId: chat.id }),
        h,
      )
    : null,
  // In a server; a group DM has no names of its own.
  faceFor(model.faces, baseChatId(chat.id)).forum === true &&
  canInChat(model, chat.id, 'ownNames')
    ? profileRow(
        t('Your name here'),
        userIcon(h),
        Message.OpenedOwnName({ chatId: chat.id, title: chat.title }),
        h,
      )
    : null,
  chat.kind !== 'Dialog' && canInChat(model, chat.id, 'groupEvents')
    ? profileRow(
        t('Events'),
        dayIcon(h),
        Message.OpenedPlans({ chatId: chat.id }),
        h,
      )
    : null,
  chat.kind === 'Group' && canInChat(model, chat.id, 'communities')
    ? profileRow(
        t('Community'),
        usersIcon(h),
        Message.OpenedCommunity({ chatId: chat.id }),
        h,
      )
    : null,
]
