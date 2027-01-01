/**
 * Forums made and run from the app (`runForums`, rooms.ts): a new one, its
 * new topics and the groups they stand in, and deleting a topic or the whole
 * of it, each after a question that names it.
 */
import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { DIALOG } from './dialogParts'
import { emptyState } from './emptyParts'
import { folderIcon } from './icons'
import type { Model } from './main'
import { Message } from './message'
import { photoAppButtons } from './photoApps'
import { forumAccounts, forumRule } from './rooms'
import type { RoomPanel, TopicGroup } from './roomsSchema'
import {
  accountPick,
  button,
  danger,
  field,
  fieldClass,
  listClass,
  muted,
  select,
  submitRow,
  text,
  textButton,
} from './roomsView'
import { t } from './words'

type H = Html.H<Message>
type Children = ReadonlyArray<View.Input<Message>>

/** The form of a new server: whose, its name, and its picture. */
export const forumView = (model: Model, panel: RoomPanel, h: H): Children => {
  const photo = field(panel, 'photo')
  const off = panel.status !== 'Loaded'
  return [
    accountPick(model, panel, forumAccounts(model), h),
    text(panel, 'title', t('Server name'), h),
    h.div
      .key('photo')
      .class('flex items-center gap-3')
      .children(
        photo === ''
          ? null
          : h.img.class('size-16 rounded-tg-avatar object-cover').attrs({
              src: `data:image/jpeg;base64,${photo}`,
              alt: t('The server’s picture'),
            }),
        // A label around a hidden file input opens the shell's picker.
        h.label
          .class(`${textButton} ${off ? 'pointer-events-none opacity-50' : ''}`)
          .children(
            t('Choose a picture'),
            h.input
              .class('sr-only')
              .attrs({
                type: 'file',
                accept: 'image/*',
                'aria-label': t('Choose a picture'),
              })
              .disabled(off)
              .on('change', ({ files }) => Message.ChoseRoomPhoto({ files })),
          ),
        photo === ''
          ? null
          : button(
              t('No picture'),
              Message.EditedRoomField({ name: 'photo', value: '' }),
              h,
              textButton,
              off,
            ),
        photoAppButtons(model, { _tag: 'Room' }, h, off),
      ),
    submitRow(panel, t('Create'), h),
  ]
}

/** What a new topic is for, and the group it goes into. */
export const newTopicFields = (panel: RoomPanel, h: H): Children => [
  select(
    panel,
    'kind',
    t('What it is for'),
    [
      ['text', t('Messages')],
      ['posts', t('Posts, each with its own messages')],
      ['voice', t('Voice (here only its messages)')],
    ],
    h,
  ),
  panel.groups.length === 0
    ? null
    : select(
        panel,
        'group',
        t('Group of topics'),
        [
          ['', t('None')],
          ...panel.groups.map(group => [group.id, group.name] as const),
        ],
        h,
      ),
]

/** What else there is to do with a topic of such a forum. */
export const topicWays = (panel: RoomPanel, h: H): Children => {
  const { chatId, topic } = panel
  const off = panel.status !== 'Loaded'
  const to = (label: string, view: RoomPanel['view'], style = textButton) =>
    button(label, Message.OpenedRoom({ view, chatId, topic }), h, style, off)
  return topic === undefined
    ? [to(t('Groups of topics'), 'topicGroups', `${textButton} self-start`)]
    : [
        h.div
          .key('ways')
          .class('flex flex-wrap gap-1')
          .children(
            to(t('What may be written in it'), 'permissions'),
            to(t('Delete topic'), 'dropTopic', danger),
          ),
      ]
}

/** What a group of topics is to be called: as it is, until it is written
 *  over. */
const groupName = (panel: RoomPanel, group: TopicGroup): string =>
  panel.fields[`group:${group.id}`] ?? group.name

export const topicGroupsView = (panel: RoomPanel, h: H): Children => [
  panel.groups.length === 0 && panel.status === 'Loaded'
    ? emptyState({ icon: folderIcon(h), title: t('No groups yet') }, h)
    : null,
  h.ul
    .key('list')
    .class(listClass)
    .attrs({ 'aria-label': t('Groups of topics') })
    .children(
      ...panel.groups.map(group =>
        h.li
          .key(group.id)
          .class('flex items-center gap-2 px-2 py-1 text-[15px]')
          .attrs({ 'aria-label': group.name })
          .children(
            h.input
              .class(`${fieldClass} min-w-0 flex-1`)
              .attrs({
                type: 'text',
                'aria-label': t('Name of the group {name}', {
                  name: group.name,
                }),
              })
              .value(groupName(panel, group))
              .disabled(panel.status !== 'Loaded')
              .on('input', ({ value }) =>
                Message.EditedRoomField({ name: `group:${group.id}`, value }),
              ),
            groupName(panel, group).trim() === group.name ||
              groupName(panel, group).trim() === ''
              ? null
              : button(
                  t('Save'),
                  Message.PressedRoom({
                    calls: [
                      {
                        command: 'rename_topic_group',
                        args: {
                          chatId: panel.chatId,
                          group: group.id,
                          name: groupName(panel, group).trim(),
                        },
                      },
                    ],
                    then: 'Again',
                  }),
                  h,
                  textButton,
                  panel.status !== 'Loaded',
                ),
            button(
              t('Delete'),
              Message.PressedRoom({
                calls: [
                  {
                    command: 'delete_topic_group',
                    args: { chatId: panel.chatId, group: group.id },
                  },
                ],
                then: 'Again',
              }),
              h,
              danger,
              panel.status !== 'Loaded',
            ),
          ),
      ),
    ),
  h.p
    .key('stay')
    .class(muted)
    .children(t('The topics of a deleted group stay.')),
  text(panel, 'name', t('New group’s name'), h),
  submitRow(panel, t('Add'), h),
]

/** Asks before a topic goes, by its name. */
export const dropTopicView = (
  model: Model,
  panel: RoomPanel,
  h: H,
): Children => {
  const topics = model.topics[panel.chatId]?.topics ?? []
  const name = topics.find(({ id }) => id === panel.topic)?.name ?? ''
  return [
    h.p
      .key('question')
      .class('m-0 text-[15px] wrap-anywhere')
      .children(
        t(
          'Delete {name} with all that is written in it? It goes for everyone, and cannot be brought back.',
          { name },
        ),
      ),
    submitRow(panel, t('Delete topic'), h, DIALOG.danger),
  ]
}

/** Asks before a server goes, by its name; only its owner gets here. */
export const dropForumView = (
  model: Model,
  panel: RoomPanel,
  h: H,
): Children => [
  h.p
    .key('question')
    .class('m-0 text-[15px] wrap-anywhere')
    .children(
      t(
        'Delete {name} with all its topics and messages? It goes for everyone in it, and cannot be brought back.',
        { name: panel.title },
      ),
    ),
  forumRule(model, panel.chatId)?.delete === true
    ? submitRow(panel, t('Delete server'), h, DIALOG.danger)
    : null,
]
