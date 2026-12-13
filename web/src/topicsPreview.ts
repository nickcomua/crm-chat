/*
 * Fixture screens for forum topics and comments (preview.html, topics.ts):
 * `?screen=topics` shows the group Ops as a forum with its topic list
 * open, `?screen=topic` one of its topics, and `?screen=comments` the
 * channel Announcements with its posts' comments bars.
 */
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'

import { type ChatLine, clockTime } from './chatFace'
import type { Model } from './main'
import type { ForumTopic } from './topicSchema'

const line = (
  id: string,
  text: string,
  minutesAgo: number,
  extra: Partial<ChatLine> = {},
): ChatLine => {
  const date = Math.floor(Date.now() / 1000) - minutesAgo * 60
  return { id, text, date, time: clockTime(date), mine: false, ...extra }
}

const topic = (
  id: number,
  name: string,
  color: number,
  extra: Partial<ForumTopic> = {},
): ForumTopic => ({
  id,
  name,
  color,
  pinned: false,
  unread: 0,
  mentions: 0,
  order: String(id),
  readOutbox: '0',
  muted: false,
  ...extra,
})

const topics = (): ReadonlyArray<ForumTopic> => [
  topic(5, 'Releases', 0xff_93_b2, {
    pinned: true,
    last: line('5', 'v2.4 is out', 300, {
      sender: { id: 'user:2', name: 'Mira' },
    }),
  }),
  topic(3, 'Incidents', 0xfb_6f_5f, {
    unread: 3,
    mentions: 1,
    last: line('9', 'The cache is warm again', 2, {
      sender: { id: 'user:3', name: 'Leo' },
    }),
  }),
  topic(1, 'General', 0, {
    general: true,
    last: line('8', 'Lunch at noon?', 20, { mine: true }),
  }),
  topic(7, 'On-call rota', 0x6f_b9_f0, {
    closed: true,
    muted: true,
    unread: 12,
    last: line('6', 'Swapped Tuesday with Noah', 90, {
      sender: { id: 'user:4', name: 'Noah' },
    }),
  }),
  topic(9, 'Ideas', 0x8e_e6_8b, { draft: 'What if the bot' }),
]

export const topicsPreview = (
  screen: string,
  model: Model,
): Model | undefined => {
  const forum = UiStruct.evolve(model, {
    faces: faces =>
      faces.map(face =>
        face.id === 'ops'
          ? {
              ...face,
              forum: true,
              thread: 't3',
              preview: 'The cache is warm again',
            }
          : face,
      ),
    topics: {
      ops: { status: 'Loaded', topics: topics(), total: 5, more: 'Idle' },
    },
    threads: Object.fromEntries(
      topics().map(item => [
        `ops~t${item.id}`,
        {
          chatId: 'ops',
          title: item.name,
          color: item.color,
          ...(item.closed === true ? { closed: true } : {}),
        },
      ]),
    ),
  })
  if (screen === 'topics') {
    return UiStruct.evolve(forum, {
      maybeOpenChatId: Option.some('ops~topics'),
    })
  }
  if (screen === 'topic') {
    return UiStruct.evolve(forum, {
      maybeOpenChatId: Option.some('ops~t3'),
      faces: faces => [
        ...faces,
        {
          id: 'ops~t3',
          time: '',
          preview: '',
          unread: 0,
          receipt: 'none',
          history: 'Loaded',
          older: 'Complete',
          lines: [
            line('1', 'The deploy failed on the cache step', 30, {
              sender: { id: 'user:3', name: 'Leo' },
            }),
            line('2', 'Looking', 25, { mine: true }),
            line('9', 'The cache is warm again', 2, {
              sender: { id: 'user:3', name: 'Leo' },
            }),
          ],
        },
      ],
    })
  }
  if (screen === 'comments') {
    return UiStruct.evolve(model, {
      maybeOpenChatId: Option.some('announcements'),
      faces: faces =>
        faces.map(face =>
          face.id === 'announcements'
            ? {
                ...face,
                history: 'Loaded' as const,
                lines: [
                  line('1', 'Office closed on Friday.', 600, { comments: 0 }),
                  line(
                    '2',
                    'The new build is out: faster sync and a dark theme.',
                    30,
                    {
                      comments: 14,
                    },
                  ),
                  line('3', 'One comment so far.', 5, { comments: 1 }),
                ],
              }
            : face,
        ),
    })
  }
  return undefined
}
