/*
 * The views of forum topics and comments (topics.ts): a forum's topic
 * list, the comments bar under a channel post, and a forum's chat row.
 */
import { Mount, type View } from 'effect/ui'
import type { Html } from 'effect/ui/html'
import { VirtualList } from 'effect/ui/kit'

import { rowMoment } from './chatFace'
import type { ChatFace, ChatLine } from './chatFace'
import { calledIn, senderIn } from './contactBook'
import type { Chat } from './generated/core'
import { type SwipeEvent, SwipeGestures } from './gestures'
import {
  backIcon,
  lockIcon,
  moreIcon,
  pinIcon,
  plusIcon,
  readIcon,
  searchIcon,
  speakerIcon,
} from './icons'
import { type Model, customEmojiShown } from './main'
import { avatar } from './mediaView'
import { Message } from './message'
import { canInChat } from './networks'
import {
  chatMenuItems,
  chatSearchBar,
  menuClass,
  previewText,
} from './overlays'
import { customEmojiView, emojiText, richText } from './richText'
import { forumRule, may } from './rooms'
import type { ForumTopic } from './topicSchema'
import { baseChatId, commentsLabel, rowTopicName, topicRowKeys } from './topics'
import { isTopicQuiet, topicHere } from './topicsHere'
import { newBadge, unreadLabel, unreadSaid } from './unreadBadge'
import { t, tCount } from './words'

const iconButtonClass =
  'flex size-10 shrink-0 items-center justify-center rounded-tg-round text-tg-muted hover:bg-tg-hover'

const statePill =
  'rounded-tg-pill bg-tg-state px-[0.9rem] py-[0.45rem] text-[14px] text-tg-state-text'

// Rows from the list's end at which the next page of topics loads.
const MORE_THRESHOLD = 5

/** A topic icon's colour, from Telegram's RGB number. */
const iconColor = (color: number): string =>
  `#${(color & 0xff_ff_ff).toString(16).padStart(6, '0')}`

/**
 * A topic's icon: its custom emoji, or without one (and until it is here)
 * a bubble in the topic's colour with its initial; the General topic's is
 * a grey `#`.
 */
const topicIcon = (model: Model, topic: ForumTopic, h: Html.H<Message>) => {
  const shown =
    topic.emoji === undefined ? undefined : customEmojiShown(model)(topic.emoji)
  if (shown !== undefined) {
    return h.span
      .class('tg-topic-icon flex size-10 shrink-0 items-center justify-center')
      .attrs({ 'aria-hidden': 'true', 'data-emoji': topic.emoji ?? '' })
      .children(customEmojiView(shown, '', h, 'size-8 object-contain'))
  }
  return h.span
    .class(
      'tg-topic-icon flex size-10 shrink-0 items-center justify-center rounded-tg-avatar text-[17px] font-semibold text-white',
    )
    .style({
      backgroundColor:
        topic.general === true ? '#8e98a3' : iconColor(topic.color),
    })
    .attr('aria-hidden', 'true')
    .children(
      topic.general === true
        ? '#'
        : (Array.from(topic.name)[0] ?? '?').toUpperCase(),
    )
}

/** What a topic's row says under its name: a draft, or its newest message. */
const topicPreview = (
  model: Model,
  chatId: string,
  topic: ForumTopic,
  h: Html.H<Message>,
): ReadonlyArray<View.Input<Message>> => {
  if (topic.draft !== undefined && topic.draft !== '') {
    return [
      h.span.class('font-medium text-tg-danger').children(`${t('Draft')}: `),
      ...emojiText(topic.draft, h),
    ]
  }
  const last = topic.last
  if (last === undefined) {
    return []
  }
  const who = last.mine
    ? t('You')
    : senderIn(model, chatId, last.sender) || undefined
  return [
    who === undefined
      ? null
      : h.span.class('text-tg-text').children(`${who}: `),
    ...emojiText(previewText(last), h),
  ]
}

/** What the button beside a topic opens, for who may change it. */
const topicChanges = (
  model: Model,
  chatId: string,
): 'topic' | 'permissions' | undefined =>
  canInChat(model, chatId, 'manageTopics') ||
  forumRule(model, chatId)?.topics === true
    ? 'topic'
    : canInChat(model, chatId, 'topicRules') && may(model, chatId, 'Topics')
      ? 'permissions'
      : undefined

const topicRow = (
  model: Model,
  chatId: string,
  topic: ForumTopic,
  opens: 'topic' | 'permissions' | undefined,
  h: Html.H<Message>,
): ReadonlyArray<View.Input<Message>> => [
  h.button
    .class(
      'tg-topic flex min-w-0 flex-1 cursor-pointer items-center gap-3 rounded-tg-row border-0 bg-transparent px-3 py-2 text-left text-tg-text hover:bg-tg-hover',
    )
    .attrs({
      type: 'button',
      'aria-label': t('Topic {topic}', { topic: topic.name }),
    })
    .on('click', Message.ClickedTopic({ chatId, topicId: topic.id }))
    .children(
      topicIcon(model, topic, h),
      h.div.class('min-w-0 flex-1').children(
        h.div.class('flex items-baseline justify-between gap-3').children(
          h.div
            .class('flex min-w-0 items-center gap-1 text-[16px] font-medium')
            .children(
              topic.voice === true
                ? h.span
                    .class('flex shrink-0 text-tg-muted')
                    .attrs({ role: 'img', 'aria-label': t('Voice##topic') })
                    .children(speakerIcon(h))
                : null,
              h.span.class('truncate').children(...emojiText(topic.name, h)),
              topic.closed === true
                ? h.span
                    .class('flex shrink-0 text-tg-muted')
                    .attrs({ role: 'img', 'aria-label': t('Closed##topic') })
                    .children(lockIcon(h))
                : null,
            ),
          h.div
            .class('shrink-0 text-xs text-tg-muted')
            .children(topic.last === undefined ? '' : rowMoment(topic.last)),
        ),
        h.div.class('flex items-center justify-between gap-3').children(
          h.div
            .class('truncate text-[15px] text-tg-muted')
            .children(
              ...(topic.last === undefined &&
              (topic.draft ?? '') === '' &&
              topic.group !== undefined
                ? emojiText(topic.group, h)
                : topicPreview(model, chatId, topic, h)),
            ),
          h.span.class('flex shrink-0 items-center gap-1').children(
            topic.mentions > 0
              ? h.span
                  .class(
                    'flex size-5 items-center justify-center rounded-tg-badge bg-tg-primary text-[12px] font-semibold text-tg-primary-text',
                  )
                  .attrs({ role: 'img', 'aria-label': t('Mentioned') })
                  .children('@')
              : null,
            topic.unread > 0 &&
              unreadLabel(topic.unread, topic.unreadAtLeast) === ''
              ? newBadge(
                  unreadSaid(topic.unread, topic.unreadAtLeast),
                  isTopicQuiet(model, chatId, topic),
                  h,
                )
              : topic.unread > 0
                ? h.span
                    .class(
                      `flex h-5 min-w-5 items-center justify-center rounded-tg-badge px-1.5 text-[11px] font-medium text-tg-primary-text ${isTopicQuiet(model, chatId, topic) ? 'bg-tg-badge-muted' : 'bg-tg-primary'}`,
                    )
                    .attrs({
                      'aria-label': unreadSaid(
                        topic.unread,
                        topic.unreadAtLeast,
                      ),
                    })
                    .children(unreadLabel(topic.unread, topic.unreadAtLeast))
                : topic.pinned
                  ? h.span
                      .class('flex shrink-0 text-tg-muted')
                      .attrs({ role: 'img', 'aria-label': t('Pinned') })
                      .children(pinIcon(h))
                  : null,
          ),
        ),
      ),
    ),
  topic.unread > 0
    ? h.button
        .class(iconButtonClass)
        .attrs({
          type: 'button',
          title: t('Mark as read'),
          'aria-label': t('Mark topic {topic} as read', { topic: topic.name }),
        })
        .on('click', Message.ReadTopic({ chatId, topicId: topic.id }))
        .children(readIcon(h))
    : null,
  // Its name, icon, pin, sound and lock, or what may be written in it
  // (roomsView.ts).
  opens !== undefined
    ? h.button
        .class(iconButtonClass)
        .attrs({
          type: 'button',
          'aria-label': t('Change topic {topic}', { topic: topic.name }),
        })
        .on(
          'click',
          Message.OpenedRoom({ view: opens, chatId, topic: topic.id }),
        )
        .children(moreIcon(h))
    : null,
]

/** The list itself, or what is happening instead. */
const topicsBody = (model: Model, chatId: string, h: Html.H<Message>) => {
  const list = model.topics[chatId]
  // The General topic, when hidden, is not listed (as in Telegram).
  const topics = (list?.topics ?? [])
    .filter(topic => topic.hidden !== true)
    .map(topic => topicHere(model, chatId, topic))
  if (topics.length === 0) {
    if (list?.status === 'Failed') {
      return h.div
        .class('flex min-h-0 flex-1 flex-col items-center justify-center gap-3')
        .attr('role', 'alert')
        .children(
          h.p.class(statePill).children(t('Could not load topics')),
          h.button
            .class(
              'cursor-pointer rounded-tg-pill border-0 bg-tg-primary px-4 py-2 text-[14px] font-semibold text-tg-primary-text',
            )
            .attrs({ type: 'button' })
            .on('click', Message.ClickedRetryTopics({ chatId }))
            .children(t('Retry')),
        )
    }
    return h.div
      .class('flex min-h-0 flex-1 items-center justify-center')
      .children(
        h.p
          .class(statePill)
          .attr('role', 'status')
          .children(
            list?.status === 'Loaded'
              ? t('No topics yet')
              : t('Loading topics…'),
          ),
      )
  }
  return VirtualList(h, {
    key: `topics:${chatId}`,
    props: {
      itemSize: 64,
      keys: topicRowKeys(topics),
      initialCount: 16,
    },
    onEmit: {
      Scrolled: ({ last }) =>
        list?.next !== undefined && last >= topics.length - MORE_THRESHOLD
          ? Message.ScrolledTopicsEnd({ chatId })
          : Message.CompletedQuietly(),
    },
    view: virtualList =>
      virtualList
        .viewport(
          h.div.class(
            'tg-scroll min-h-0 flex-1 overflow-y-auto bg-tg-panel px-2 py-2 md:mx-auto md:mt-2 md:mb-4 md:w-[calc(100%-2rem)] md:max-w-(--tg-column) md:rounded-tg-card',
          ),
        )
        .children(
          virtualList
            .list(
              h.ul
                .class('m-0 list-none p-0')
                .attrs({ 'aria-label': t('Topics') }),
            )
            .children(
              virtualList.items.map(index => {
                const topic = topics[index]!
                return virtualList
                  .item({ element: h.li.key(String(topic.id)), index })
                  .class('flex items-center')
                  .children(
                    ...topicRow(
                      model,
                      chatId,
                      topic,
                      topicChanges(model, chatId),
                      h,
                    ),
                  )
              }),
            ),
        ),
  })
}

/**
 * A forum's topic list, as it opens (`<forum>~topics`): the forum's header
 * (Back to the chat list, its profile, a new topic, search, its row's
 * menu), then its topics, pinned first, each with its newest message and
 * unread count. A topic opens its
 * thread.
 */
export const topicListPane = (model: Model, chat: Chat, h: Html.H<Message>) => {
  const chatId = baseChatId(chat.id)
  const forum = { ...chat, id: chatId }
  const list = model.topics[chatId]
  // One made since the list came is in it, not in its total.
  const count = Math.max(list?.total ?? 0, list?.topics.length ?? 0)
  return h.div
    .key(`topics:${chatId}`)
    .class('tg-topic-list flex h-full w-full touch-pan-y flex-col')
    .onMount(
      SwipeGestures({ back: true, reply: false }).pipe(
        Mount.map((event: SwipeEvent) =>
          event.kind === 'back'
            ? Message.SwipedBack()
            : Message.CompletedQuietly(),
        ),
      ),
    )
    .children(
      h.header
        .key('header')
        .class(
          'tg-header relative z-30 flex h-14 w-full shrink-0 items-center gap-2 bg-tg-panel px-2 text-tg-text shadow-tg-edge md:mx-auto md:mt-(--tg-bar-gap) md:w-[calc(100%-2*var(--tg-bar-side))] md:max-w-(--tg-bar-width) md:rounded-tg-header',
        )
        .children(
          h.button
            .class(iconButtonClass)
            .attr('aria-label', t('Back'))
            .on('click', Message.ClickedBack())
            .children(backIcon(h)),
          h.button
            .class(
              'tg-chat-info flex min-w-0 flex-1 cursor-pointer items-center gap-2 border-0 bg-transparent p-0 text-left text-inherit',
            )
            .attrs({ type: 'button', 'aria-label': t('Chat info') })
            .on('click', Message.ClickedChatInfo({ chatId }))
            .children(
              avatar(model, forum, 'size-10 text-sm', h),
              h.div
                .class('min-w-0 flex-1')
                .children(
                  h.div
                    .class('truncate text-[15px] font-semibold')
                    .children(...emojiText(chat.title, h)),
                  h.div
                    .class('truncate text-[13px] text-[var(--tg-muted)]')
                    .children(
                      count === 0
                        ? t('topics')
                        : tCount(count, '{count} topic', '{count} topics'),
                    ),
                ),
            ),
          canInChat(model, chatId, 'manageTopics') ||
            forumRule(model, chatId)?.topics === true
            ? h.button
                .class(iconButtonClass)
                .attrs({ type: 'button', 'aria-label': t('New topic') })
                .on('click', Message.OpenedRoom({ view: 'topic', chatId }))
                .children(plusIcon(h))
            : null,
          // Over all its topics: what is found opens among its messages.
          canInChat(model, chatId, 'search')
            ? h.button
                .class(iconButtonClass)
                .attrs({
                  type: 'button',
                  'aria-label': t('Search'),
                  'aria-pressed':
                    model.headerTool === 'Search' ? 'true' : 'false',
                })
                .on('click', Message.ClickedHeaderSearch())
                .children(searchIcon(h))
            : null,
          h.button
            .class(iconButtonClass)
            .attrs({ type: 'button', 'aria-label': t('Chat menu') })
            .on('click', Message.ClickedHeaderMenu())
            .children(moreIcon(h)),
          model.headerMenuOpen
            ? h.div
                .class(`${menuClass} absolute top-12 right-2 z-40 w-[13.5rem]`)
                .attrs({ role: 'menu', 'aria-label': t('Chat menu') })
                // What the forum's row has.
                .children(...chatMenuItems(model, chatId, false, h))
            : null,
        ),
      chatSearchBar(model, forum, h)?.key('search') ?? null,
      h.div
        .key('topics')
        .class('relative flex min-h-0 flex-1 flex-col')
        .children(topicsBody(model, chatId, h)),
    )
}

// The bar's speech bubble and its arrow to the comments.
const commentIcon = (h: Html.H<Message>) =>
  h.svg
    .class('size-5 shrink-0')
    .attrs({
      viewBox: '0 0 24 24',
      fill: 'none',
      stroke: 'currentColor',
      'stroke-width': '1.8',
      'stroke-linecap': 'round',
      'stroke-linejoin': 'round',
      'aria-hidden': 'true',
    })
    .children(h.path.attr('d', 'M4 5.5h16v10H9l-4.5 3.5V15.5H4z'))

const chevronIcon = (h: Html.H<Message>) =>
  h.svg
    .class('size-4 shrink-0')
    .attrs({
      viewBox: '0 0 24 24',
      fill: 'none',
      stroke: 'currentColor',
      'stroke-width': '2',
      'stroke-linecap': 'round',
      'stroke-linejoin': 'round',
      'aria-hidden': 'true',
    })
    .children(h.path.attr('d', 'm9 6 6 6-6 6'))

/**
 * Under a post in a channel with a discussion group, as in Telegram: "N
 * comments", or "Leave a comment" while there are none; a tap opens them.
 * For an album, the first of its messages that has comments.
 */
export const commentsBar = (
  model: Model,
  chat: Chat,
  lines: ReadonlyArray<ChatLine>,
  h: Html.H<Message>,
) => {
  if (chat.kind !== 'Channel') {
    return null
  }
  const post = lines.find(
    line => line.comments !== undefined && line.id !== undefined,
  )
  if (post?.id === undefined || post.comments === undefined) {
    return null
  }
  // The comments opened here know their count first: TDLib's copy of the
  // post keeps its old count until Telegram next sends the post. Their
  // thread's count, or the comments it shows (all but the post at its top).
  const opened = Object.entries(model.threads).find(
    ([, info]) => info.chatId === chat.id && info.postId === post.id,
  )
  const shown =
    opened === undefined
      ? 0
      : (model.faces
          .find(face => face.id === opened[0])
          ?.lines.filter(
            line =>
              line.id !== undefined &&
              `c${line.id}` !== opened[0].slice(opened[0].indexOf('~') + 1) &&
              line.deleted !== true,
          ).length ?? 0)
  const label = commentsLabel(
    Math.max(post.comments, opened?.[1].count ?? 0, shown),
  )
  // Below the time, which floats at the text's end (on a line of its own
  // when the text is long), as wide as the bubble.
  return h.div
    .class(
      'clear-both -mr-2 -mb-[0.375rem] -ml-[0.625rem] pt-[0.35rem] group-[.tg-bubble-visual]/bubble:m-0 group-[.tg-bubble-visual]/bubble:pt-0',
    )
    .children(
      h.button
        .class(
          'tg-comments relative z-1 mt-1 flex w-full min-w-[12rem] cursor-pointer items-center gap-2 rounded-b-[0.9375rem] border-0 border-t border-solid border-tg-border bg-transparent px-[0.625rem] py-2 text-left text-[14px] font-medium text-tg-primary hover:bg-tg-hover group-[.tg-bubble-visual]/bubble:mt-0',
        )
        .attrs({ type: 'button', 'aria-label': label })
        .on(
          'click',
          Message.ClickedComments({ chatId: chat.id, messageId: post.id }),
        )
        .children(
          commentIcon(h),
          h.span.class('min-w-0 flex-1 truncate').children(label),
          chevronIcon(h),
        ),
    )
}

/**
 * A forum's chat row says which topic its newest message is in, as
 * Telegram does: the topic's name before the message, when it is known.
 */
/** Whether something new is in a chat, counted or not. */
export const hasNew = (
  face: Pick<ChatFace, 'unread' | 'mentions' | 'unreadAtLeast'>,
): boolean =>
  face.unread > 0 || (face.mentions ?? 0) > 0 || face.unreadAtLeast === true

export const rowPreview = (
  model: Model,
  chatId: string,
  face: ChatFace,
  preview: string,
  h: Html.H<Message>,
): ReadonlyArray<View.Input<Message>> => {
  const name =
    face.forum === true
      ? (rowTopicName(model, chatId, face.thread) ?? face.threadName)
      : undefined
  const named = (text: string) =>
    h.span
      .class(
        'tg-row-topic font-medium text-tg-text group-[.chat-row-selected]/row:text-tg-selected-text',
      )
      .children(...emojiText(text, h))
  // Its words are not known, and nothing is new: where it is, is all there is.
  if (name !== undefined && face.preview === '' && !hasNew(face)) {
    return [named(`# ${name}`)]
  }
  const said = previewWithSpoilers(face, preview, h)
  // Some networks' own words name them already.
  const text =
    face.by === undefined ||
    face.preview === '' ||
    face.preview.startsWith(`${face.by}: `)
      ? said
      : [
          h.span
            .class(
              'tg-row-by text-tg-text group-[.chat-row-selected]/row:text-tg-selected-text',
            )
            .children(
              ...emojiText(
                `${face.by === 'You' ? t('You') : calledIn(model, chatId, face.byId ?? '', face.by)}: `,
                h,
              ),
            ),
          ...said,
        ]
  return name === undefined ? text : [named(name), ' · ', ...text]
}

/**
 * The row's preview with its spoilers veiled, as Telegram's chat list
 * shows them, when the newest message it comes from is loaded (a chat's
 * preview carries no formatting of its own).
 */
const previewWithSpoilers = (
  face: ChatFace,
  preview: string,
  h: Html.H<Message>,
): Array<View.Input<Message>> => {
  const line = [...face.lines].reverse().find(line => line.text === preview)
  const spoilers = (line?.entities ?? []).filter(
    entity => entity.type === 'spoiler',
  )
  return spoilers.length === 0
    ? emojiText(preview, h)
    : richText(preview, spoilers, () => undefined, h)
}
