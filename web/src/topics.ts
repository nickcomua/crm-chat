/*
 * Forum topics and the comments under channel posts, as Telegram's apps
 * have them. A forum opens to its topic list; a topic opens as a thread of
 * its own; a channel post's comments bar opens its comments.
 *
 * The page opens a topic, or a post's comments, as a chat of its own: the
 * chat's id with the thread after a `~` (crates/telegram's `threads.rs`
 * reads it): `<forum>~t<topic>`, and `<discussion group>~c<message>` for
 * the replies to the group's copy of a post. History, paging, jumps,
 * sending, drafts and read marks then work as in any chat. A forum's topic
 * list is `<forum>~topics`. What the page knows of a thread (its title,
 * the chat it belongs to, the post) is in the Model's `threads`.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'

import {
  type ChatLine,
  type LiveEvent,
  type StoredFace,
  TopicInfo,
  type TopicState,
} from './chatFace'
import type { Chat } from './generated/core'
import { readHow } from './ghost'
import type { Model } from './main'
import { Message } from './message'
import { rowKeys } from './rowKeys'
import { TdMessage, accountCall, desktopFailure, lineFrom } from './telegram'
import {
  CommentThread,
  type ForumTopic,
  type ThreadInfo,
  type TopicList,
} from './topicSchema'
import {
  readTopicHere,
  settledForum,
  settledTopics,
  topicHere,
} from './topicsHere'
import { isPast } from './unreadMark'
import { t, tCount } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

/** What opening and leaving a chat does, from main.ts. */
export type Steps = {
  readonly openChat: (step: Step, id: string, load?: boolean) => Step
  readonly jumpTo: (step: Step, chatId: string, messageId: string) => Step
  readonly backToList: (step: Step) => Step
  readonly openPosts: (step: Step, chatId: string, title: string) => Step
  readonly askEmoji: (
    step: Step,
    accountId: string,
    ids: ReadonlyArray<string>,
  ) => Step
}

const SEPARATOR = '~'
const TOPIC_LIST = 'topics'
// Telegram's message ids are its server ids times this.
const SERVER_ID_STEP = 1_048_576

/** The id a forum's topic list opens as. */
export const topicListId = (chatId: string): string =>
  `${chatId}${SEPARATOR}${TOPIC_LIST}`

/** The id a forum topic opens as. */
export const topicThreadId = (chatId: string, topicId: number): string =>
  `${chatId}${SEPARATOR}t${topicId}`

/** The chat a thread or topic list is in; a chat's own id stays. */
export const baseChatId = (id: string): string => id.split(SEPARATOR)[0] ?? id

const suffixOf = (id: string): string | undefined => {
  const at = id.indexOf(SEPARATOR)
  return at < 0 ? undefined : id.slice(at + 1)
}

/** A forum's topic list. */
export const isTopicList = (id: string): boolean => suffixOf(id) === TOPIC_LIST

/** The chat a search in the open one goes through: a topic list's forum. */
export const searchedChat = (model: Pick<Model, 'maybeOpenChatId'>): string =>
  Option.match(model.maybeOpenChatId, {
    onNone: () => '',
    onSome: id => (isTopicList(id) ? baseChatId(id) : id),
  })

/** A forum topic or a post's comments. */
export const isThread = (id: string): boolean =>
  /^[tc]\d+$/.test(suffixOf(id) ?? '')

/** A forum topic (not a post's comments). */
export const isTopic = (id: string): boolean =>
  /^t\d+$/.test(suffixOf(id) ?? '')

/** A forum topic's id from a message's `thread` ('t5'). */
export const topicOfThread = (
  thread: string | undefined,
): number | undefined =>
  thread !== undefined && /^t\d+$/.test(thread)
    ? Number(thread.slice(1))
    : undefined

/**
 * The message a thread hangs from, by the thread's suffix: a topic's first
 * message (a topic's id is that message's server id), or the discussion
 * group's copy of the post. Replies to it quote nothing.
 */
export const threadRoot = (thread: string): string | undefined => {
  if (/^t\d+$/.test(thread)) {
    return String(Number(thread.slice(1)) * SERVER_ID_STEP)
  }
  return /^c\d+$/.test(thread) ? thread.slice(1) : undefined
}

/** A line in its thread: a reply to the thread's first message is not one. */
export const inThread = (line: ChatLine, thread: string): ChatLine => {
  if (
    line.reply === undefined ||
    line.reply.chatId !== undefined ||
    line.reply.messageId !== threadRoot(thread)
  ) {
    return line
  }
  const { reply: _reply, ...rest } = line
  return rest
}

/** Whether a chat opens to its topic list: a forum, opened as a chat. */
export const opensTopics = (model: Model, id: string): boolean =>
  !id.includes(SEPARATOR) &&
  model.faces.some(face => face.id === id && face.forum === true)

// ---------------------------------------------------------------------------
// Telegram

/** A forum topic as crates/telegram sends it. */
export const TdTopic = Schema.Struct({
  ...TopicInfo.fields,
  pinned: Schema.Boolean,
  unread: Schema.Number,
  unreadAtLeast: Schema.optional(Schema.Boolean),
  mentions: Schema.Number,
  order: Schema.String,
  last: Schema.optional(TdMessage),
  readInbox: Schema.optional(Schema.String),
  readOutbox: Schema.String,
  draft: Schema.optional(Schema.String),
  muted: Schema.Boolean,
  followsMute: Schema.optional(Schema.Boolean),
  uncounted: Schema.optional(Schema.Boolean),
})
type TdTopic = typeof TdTopic.Type

const TdTopicPage = Schema.Struct({
  topics: Schema.Array(TdTopic),
  total: Schema.Number,
  next: Schema.optional(Schema.String),
})

const failed = (): Error =>
  new Error(t('Telegram could not complete the request.'))

const decodePage = Schema.decodeUnknownOption(TdTopicPage)
const decodeTopic = Schema.decodeUnknownOption(TdTopic)
const decodeThread = Schema.decodeUnknownOption(CommentThread)

/** A topic as the list shows it: its newest message as a line. */
export const topicFrom = (topic: TdTopic): ForumTopic => {
  const { last, draft, ...rest } = topic
  const thread = `t${topic.id}`
  return {
    ...rest,
    ...(last === undefined ? {} : { last: inThread(lineFrom(last), thread) }),
    ...(draft === undefined || draft === '' ? {} : { draft }),
  }
}

/** A page of a forum's topics, from `next` (the page before's) or the first. */
export const forumTopics = async (
  id: string,
  chatId: string,
  next?: string,
): Promise<{
  readonly topics: ReadonlyArray<ForumTopic>
  readonly total: number
  readonly next?: string
}> => {
  const page = Option.getOrThrowWith(
    decodePage(
      await accountCall(
        id,
        'forum_topics',
        next === undefined ? { chatId } : { chatId, next },
      ),
    ),
    failed,
  )
  return {
    topics: page.topics.map(topicFrom),
    total: page.total,
    ...(page.next === undefined ? {} : { next: page.next }),
  }
}

/** One topic of a forum, fresh. */
export const forumTopic = async (
  id: string,
  chatId: string,
  topicId: number,
): Promise<ForumTopic> =>
  topicFrom(
    Option.getOrThrowWith(
      decodeTopic(await accountCall(id, 'forum_topic', { chatId, topicId })),
      failed,
    ),
  )

/** A channel post's comments: their thread's chat id and how many. */
export const commentThread = async (
  id: string,
  chatId: string,
  messageId: string,
): Promise<CommentThread> =>
  Option.getOrThrowWith(
    decodeThread(
      await accountCall(id, 'comment_thread', { chatId, messageId }),
    ),
    failed,
  )

export const LoadTopics = Command.make(
  'LoadTopics',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      next: Schema.optional(Schema.String),
    },
  },
  ({ accountId, chatId, next }) =>
    Effect.tryPromise(() => forumTopics(accountId, chatId, next)).pipe(
      Effect.match({
        onSuccess: page =>
          Message.LoadedTopics({
            chatId,
            topics: page.topics,
            total: page.total,
            ...(page.next === undefined ? {} : { next: page.next }),
            more: next !== undefined,
          }),
        onFailure: () =>
          Message.FailedTopics({ chatId, more: next !== undefined }),
      }),
    ),
)

export const LoadTopic = Command.make(
  'LoadTopic',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      topicId: Schema.Number,
    },
  },
  ({ accountId, chatId, topicId }) =>
    Effect.tryPromise(() => forumTopic(accountId, chatId, topicId)).pipe(
      Effect.match({
        onSuccess: topic => Message.LoadedTopic({ chatId, topic }),
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)

export const OpenComments = Command.make(
  'OpenComments',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageId: Schema.String,
    },
  },
  ({ accountId, chatId, messageId }) =>
    Effect.tryPromise(() => commentThread(accountId, chatId, messageId)).pipe(
      Effect.match({
        onSuccess: thread =>
          Message.OpenedComments({ chatId, messageId, thread }),
        onFailure: error =>
          Message.FailedComments({ error: desktopFailure(error.cause) }),
      }),
    ),
)

// ---------------------------------------------------------------------------
// The topic list

const lastDate = (topic: ForumTopic): number => topic.last?.date ?? 0

/**
 * Telegram's order: pinned topics first, as Telegram keeps them, then by
 * the newest message. Telegram's sort key follows the newest message too,
 * and breaks ties.
 */
export const sortTopics = (
  topics: ReadonlyArray<ForumTopic>,
): Array<ForumTopic> => {
  const order = (topic: ForumTopic) => BigInt(topic.order)
  const pinned = topics.filter(topic => topic.pinned)
  const rest = topics
    .filter(topic => !topic.pinned)
    .sort((a, b) => {
      const byDate = lastDate(b) - lastDate(a)
      return byDate !== 0
        ? byDate
        : order(b) > order(a)
          ? 1
          : order(b) < order(a)
            ? -1
            : 0
    })
  return [...pinned, ...rest]
}

/** The topic list's row keys (rowKeys.ts), by what `sortTopics` sorts by. */
export const topicRowKeys = (
  topics: ReadonlyArray<ForumTopic>,
): ReadonlyArray<string> =>
  rowKeys(topics, topic => [topic.pinned, lastDate(topic), topic.order])

/** Topics from a further page after those shown, each once. */
const withMore = (
  shown: ReadonlyArray<ForumTopic>,
  more: ReadonlyArray<ForumTopic>,
): Array<ForumTopic> => {
  const known = new Set(shown.map(topic => topic.id))
  return [...shown, ...more.filter(topic => !known.has(topic.id))]
}

/** A thread's entry for a topic: its name and icon. */
const topicThread = (chatId: string, topic: TopicInfo): ThreadInfo => ({
  chatId,
  title: topic.name,
  color: topic.color,
  ...(topic.general === true ? { general: true } : {}),
  ...(topic.closed === true ? { closed: true } : {}),
})

const withTopicThreads = (
  threads: Model['threads'],
  chatId: string,
  topics: ReadonlyArray<TopicInfo>,
): Model['threads'] => ({
  ...threads,
  ...Object.fromEntries(
    topics.map(topic => [
      topicThreadId(chatId, topic.id),
      topicThread(chatId, topic),
    ]),
  ),
})

const emptyList: TopicList = {
  status: 'Loading',
  topics: [],
  total: 0,
  more: 'Idle',
}

/**
 * Opens a forum's topic list (`<forum>~topics`, opened by the caller):
 * loaded the first time, and after a failure; live updates keep it.
 */
export const loadTopicList = (step: Step, listId: string): Step => {
  const { model } = step
  const chatId = baseChatId(listId)
  const current = model.topics[chatId]
  if (
    model.fixturePreview ||
    model.selectedAccountId === '' ||
    current?.status === 'Loaded' ||
    current?.status === 'Loading'
  ) {
    return step
  }
  return step
    .evolve({
      topics: lists => ({
        ...lists,
        [chatId]: { ...emptyList, topics: current?.topics ?? [] },
      }),
    })
    .run(LoadTopics.make({ accountId: model.selectedAccountId, chatId }))
}

const mapTopics = (
  step: Step,
  chatId: string,
  f: (topics: ReadonlyArray<ForumTopic>) => ReadonlyArray<ForumTopic>,
): Step =>
  step.model.topics[chatId] === undefined
    ? step
    : step.evolve({
        topics: lists => {
          const list = lists[chatId]
          return list === undefined
            ? lists
            : { ...lists, [chatId]: { ...list, topics: [...f(list.topics)] } }
        },
      })

/** What this device shows unread of a topic, by its thread's chat id. */
export const unreadRow = (
  model: Model,
  id: string,
): Pick<ForumTopic, 'unread' | 'unreadAtLeast' | 'readInbox'> | undefined => {
  const base = baseChatId(id)
  const topic = isTopic(id)
    ? model.topics[base]?.topics.find(
        known => topicThreadId(base, known.id) === id,
      )
    : undefined
  return topic === undefined ? undefined : topicHere(model, base, topic)
}

/** Whether what comes to a topic is taken as read by the network's count: it
 *  is open, and its network is told so (else topicsHere.ts has it). */
const readsOpen = (model: Model, threadId: string): boolean =>
  Option.contains(model.maybeOpenChatId, threadId) &&
  readHow(model, threadId) !== 'here'

/** After the network counted topics anew (topicsHere.ts). */
const settledHere = (
  step: Step,
  chatId: string,
  before?: ReadonlyArray<ForumTopic>,
): Step => withReads(step, settledTopics(step.model, chatId, before))

const withReads = (step: Step, readHere: Model['readHere']): Step =>
  readHere === step.model.readHere
    ? step
    : step.evolve({ readHere: () => readHere })

/** After the network's word on these chats' rows: a forum's says what its
 *  topics say. */
export const settledRows = (
  step: Step,
  faces: ReadonlyArray<Pick<StoredFace, 'forum' | 'id'>>,
): Step =>
  faces
    .filter(face => face.forum === true)
    .reduce(
      (next, { id }) => withReads(next, settledForum(next.model, id)),
      step,
    )

/** A topic opened and read here: its unread count goes, and leaves its
 *  forum's, whether the network knows yet or not. */
const readTopic = (step: Step, chatId: string, topicId: number): Step =>
  withReads(step, readTopicHere(step.model, topicThreadId(chatId, topicId)))

// ---------------------------------------------------------------------------
// Live updates

/**
 * The live events a thread open here takes too: a new message in its
 * topic or comments, and a change to a message it shows (sent, edited,
 * deleted, reacted to). The chat's own events stay as they are.
 */
export const routeLive = (
  model: Model,
  events: ReadonlyArray<LiveEvent>,
): Array<LiveEvent> => {
  const threads = model.faces.filter(face => isThread(face.id))
  if (threads.length === 0) {
    return [...events]
  }
  return events.flatMap(event => [event, ...copies(model, threads, event)])
}

const has = (face: StoredFace, messageId: string): boolean =>
  face.lines.some(line => line.id === messageId)

const copies = (
  model: Model,
  threads: ReadonlyArray<StoredFace>,
  event: LiveEvent,
): Array<LiveEvent> => {
  const of = (chatId: string) =>
    threads.filter(face => baseChatId(face.id) === chatId)
  switch (event._tag) {
    case 'NewLine': {
      const thread = event.line.thread
      if (thread === undefined) {
        return []
      }
      const id = `${event.chatId}${SEPARATOR}${thread}`
      return threads.some(face => face.id === id) ||
        Option.contains(model.maybeOpenChatId, id)
        ? [{ ...event, chatId: id, line: inThread(event.line, thread) }]
        : []
    }
    case 'Sent':
    case 'SendFailed': {
      // The send's answer may still be to come, and is then dropped: the
      // thread the message belongs to takes it from here.
      const own =
        event.line.thread === undefined
          ? undefined
          : `${event.chatId}${SEPARATOR}${event.line.thread}`
      return of(event.chatId)
        .filter(face => face.id === own || has(face, event.oldId))
        .map(face => ({
          ...event,
          chatId: face.id,
          line: inThread(event.line, suffixOf(face.id) ?? ''),
        }))
    }
    case 'Edited':
    case 'WasEdited':
    case 'Reactions':
    case 'Pinned':
    case 'Opened':
      return of(event.chatId)
        .filter(face => has(face, event.messageId))
        .map(face => ({ ...event, chatId: face.id }))
    case 'Deleted':
      return of(event.chatId)
        .filter(face => event.messageIds.some(id => has(face, id)))
        .map(face => ({ ...event, chatId: face.id }))
    default:
      return []
  }
}

/** A new message in a forum's topic: its row's newest message and count. */
const topicMessage = (
  step: Step,
  accountId: string,
  chatId: string,
  line: ChatLine,
): Step => {
  const { model } = step
  const topicId = topicOfThread(line.thread)
  const list = model.topics[chatId]
  if (topicId === undefined || list === undefined || line.id === undefined) {
    return step
  }
  const topic = list.topics.find(item => item.id === topicId)
  if (topic === undefined) {
    // A new topic, or one not listed yet.
    return model.fixturePreview || accountId !== model.selectedAccountId
      ? step
      : step.run(LoadTopic.make({ accountId, chatId, topicId }))
  }
  if (topic.last?.id === line.id) {
    return step
  }
  const id = topicThreadId(chatId, topicId)
  const read = line.mine || readsOpen(model, id)
  // What another own account wrote before was read: it is not to be unread
  // again with what comes after it.
  const known =
    topic.unread > 0 && topicHere(model, chatId, topic).unread === 0
      ? readTopic(step, chatId, topicId)
      : step
  const told = mapTopics(known, chatId, topics =>
    sortTopics(
      topics.map(item =>
        item.id === topicId
          ? {
              ...item,
              last: inThread(line, `t${topicId}`),
              unread: read ? item.unread : item.unread + 1,
            }
          : item,
      ),
    ),
  )
  return settledHere(told, chatId, list.topics)
}

/** A post's number of comments changed: its bar, and its thread's header. */
const commentCount = (
  step: Step,
  chatId: string,
  messageId: string,
  count: number,
): Step => {
  const shown = step.model.faces.some(
    face =>
      face.id === chatId &&
      face.lines.some(line => line.id === messageId && line.comments !== count),
  )
  const thread = Object.entries(step.model.threads).find(
    ([, info]) => info.chatId === chatId && info.postId === messageId,
  )
  if (!shown && thread === undefined) {
    return step
  }
  return step.evolve({
    faces: faces =>
      faces.map(face =>
        face.id !== chatId
          ? face
          : {
              ...face,
              lines: face.lines.map(line =>
                line.id === messageId && line.comments !== undefined
                  ? { ...line, comments: count }
                  : line,
              ),
            },
      ),
    threads: threads =>
      thread === undefined
        ? threads
        : { ...threads, [thread[0]]: { ...thread[1], count } },
  })
}

/**
 * The network took the read mark of a topic. It may not say so of the topic
 * itself, so what was read is gone from its number here, and nothing is left
 * to take off the next one, also after a restart.
 */
export const tookRead = (step: Step, threadId: string): Step => {
  const { model } = step
  if (
    !isTopic(threadId) ||
    model.readHere[threadId] === undefined ||
    readHow(model, threadId) === 'here'
  ) {
    return step
  }
  const chatId = baseChatId(threadId)
  const { [threadId]: _taken, ...readHere } = model.readHere
  const left = mapTopics(step, chatId, topics =>
    topics.map(topic =>
      topicThreadId(chatId, topic.id) === threadId
        ? topicHere(model, chatId, topic)
        : topic,
    ),
  ).evolve({ readHere: () => readHere })
  return withReads(left, settledForum(left.model, chatId))
}

/**
 * What live events change in topic lists and comment counts, after the
 * chats themselves took them (`ReceivedLive`).
 */
export const afterLive = (
  step: Step,
  accountId: string,
  events: ReadonlyArray<LiveEvent>,
): Step =>
  events.reduce<Step>((current, event) => {
    switch (event._tag) {
      case 'NewLine':
        return topicMessage(current, accountId, event.chatId, event.line)
      case 'Reactions':
        return event.comments === undefined
          ? current
          : commentCount(current, event.chatId, event.messageId, event.comments)
      default:
        return current
    }
  }, step)

/**
 * What is unread of a topic after its state changed: what the network's
 * client counted, else none once it is read up to its newest message. One
 * open here is read as it is looked at.
 */
const unreadAfter = (
  topic: ForumTopic,
  state: TopicState,
  open: boolean,
): Pick<ForumTopic, 'unread' | 'unreadAtLeast'> => {
  if (state.unread !== undefined && !(open && topic.unread === 0)) {
    return {
      unread: state.unread,
      unreadAtLeast: state.unreadAtLeast === true,
    }
  }
  const last = topic.last?.id
  return last !== undefined && isPast(last, state.readInbox) === false
    ? { unread: 0, unreadAtLeast: false }
    : { unread: topic.unread, unreadAtLeast: topic.unreadAtLeast === true }
}

/**
 * A topic changed in Telegram: its name, icon or state, or whether it is
 * pinned, read or muted. A topic the list does not have yet is asked for.
 */
export const topicEvent = (
  step: Step,
  accountId: string,
  event: Extract<LiveEvent, { readonly _tag: 'Topic' }>,
): Step => {
  const { chatId, topicId, info, state } = event
  const list = step.model.topics[chatId]
  const thread = topicThreadId(chatId, topicId)
  const open = readsOpen(step.model, thread)
  const named =
    info === undefined
      ? step
      : step.evolve({
          threads: threads => ({
            ...threads,
            [topicThreadId(chatId, topicId)]: {
              ...threads[topicThreadId(chatId, topicId)],
              ...topicThread(chatId, info),
            },
          }),
        })
  if (list === undefined) {
    return named
  }
  if (!list.topics.some(topic => topic.id === topicId)) {
    // Only a list with every page loaded lacks a topic because it is new:
    // TDLib tells of the topics of a page it loads before the page comes.
    return list.status !== 'Loaded' ||
      list.next !== undefined ||
      list.more === 'Loading' ||
      step.model.fixturePreview ||
      accountId !== step.model.selectedAccountId
      ? named
      : named.run(LoadTopic.make({ accountId, chatId, topicId }))
  }
  const changed = mapTopics(named, chatId, topics =>
    sortTopics(
      topics.map(topic =>
        topic.id !== topicId
          ? topic
          : {
              ...topic,
              ...(info === undefined ? {} : info),
              ...(state === undefined
                ? {}
                : {
                    pinned: state.pinned,
                    mentions: state.mentions,
                    muted: state.muted,
                    followsMute: state.followsMute === true,
                    uncounted: state.uncounted === true,
                    readInbox: state.readInbox,
                    ...unreadAfter(topic, state, open),
                  }),
            },
      ),
    ),
  )
  return settledHere(changed, chatId, list.topics)
}

/**
 * A topic was deleted: it leaves the lists it is in (a channel's posts have
 * one of their own), and who had it open sees the list.
 */
export const topicGone = (
  step: Step,
  { chatId, topicId }: Extract<LiveEvent, { readonly _tag: 'TopicGone' }>,
  steps: Steps,
): Step => {
  const id = topicThreadId(chatId, topicId)
  const without = step.evolve({
    topics: lists =>
      Object.fromEntries(
        Object.entries(lists).map(([key, list]) =>
          baseChatId(key) === chatId &&
          list.topics.some(topic => topic.id === topicId)
            ? [
                key,
                {
                  ...list,
                  topics: list.topics.filter(topic => topic.id !== topicId),
                  total: Math.max(0, list.total - 1),
                },
              ]
            : [key, list],
        ),
      ),
  })
  return Option.contains(step.model.maybeOpenChatId, id)
    ? steps.openChat(without, topicListId(chatId))
    : without
}

// ---------------------------------------------------------------------------
// Back

/**
 * Back from a topic goes to its forum's topic list, from a post's comments
 * to the channel at the post, from anything else to the chat list.
 */
export const back = (step: Step, steps: Steps): Step => {
  const id = Option.getOrUndefined(step.model.maybeOpenChatId)
  if (id === undefined || !isThread(id)) {
    return steps.backToList(step)
  }
  if (isTopic(id)) {
    return steps.openChat(step, topicListId(baseChatId(id)))
  }
  const info = step.model.threads[id]
  return info?.postId === undefined
    ? steps.backToList(step)
    : steps.jumpTo(
        steps.openChat(step, info.chatId, false),
        info.chatId,
        info.postId,
      )
}

// ---------------------------------------------------------------------------
// What the open chat shows

/**
 * The open chat as the pane shows it: a topic list as its forum, a thread
 * by its title (a topic's name, "Comments"), anything else as listed.
 */
export const openChatOf = (
  model: Model,
  chats: ReadonlyArray<Chat>,
  id: string,
): Option.Option<Chat> => {
  if (!id.includes(SEPARATOR)) {
    return Option.fromNullishOr(chats.find(chat => chat.id === id))
  }
  if (isTopicList(id)) {
    const forum = chats.find(chat => chat.id === baseChatId(id))
    return forum === undefined ? Option.none() : Option.some({ ...forum, id })
  }
  const info = model.threads[id]
  return Option.some({
    id,
    title: info?.title ?? (isTopic(id) ? t('Topic') : t('Comments')),
    kind: 'Group',
  })
}

/** The header's second line in a thread: its forum, or how many comments. */
export const threadStatus = (
  model: Model,
  chats: ReadonlyArray<Chat>,
  id: string,
): string | undefined => {
  if (!isThread(id)) {
    return undefined
  }
  const info = model.threads[id]
  if (isTopic(id)) {
    const forum = chats.find(chat => chat.id === baseChatId(id))
    return info?.closed === true
      ? `${forum?.title ?? t('Forum')} · ${t('closed')}`
      : (forum?.title ?? t('topic'))
  }
  return commentsLabel(info?.count ?? 0)
}

/** "3 comments", "1 comment", "Leave a comment", as Telegram says them. */
export const commentsLabel = (count: number): string =>
  count === 0
    ? t('Leave a comment')
    : tCount(count, '{count} comment', '{count} comments')

/** The name of the topic a forum's newest message is in, if known. */
export const rowTopicName = (
  model: Model,
  chatId: string,
  thread: string | undefined,
): string | undefined => {
  const topicId = topicOfThread(thread)
  return topicId === undefined
    ? undefined
    : (model.threads[topicThreadId(chatId, topicId)]?.title ??
        model.topics[chatId]?.topics.find(topic => topic.id === topicId)?.name)
}

// ---------------------------------------------------------------------------
// Updates

/** The update handlers for topics and comments (main.ts spreads them in). */
/** Asks for the pictures of the topics' icons. */
const askIcons = (
  $: Step,
  steps: Steps,
  topics: ReadonlyArray<ForumTopic>,
): Step =>
  steps.askEmoji(
    $,
    $.model.selectedAccountId,
    topics.flatMap(topic => (topic.emoji === undefined ? [] : [topic.emoji])),
  )

export const topicUpdates = (steps: Steps) => ({
  ClickedTopic: ($: Step, { chatId, topicId }: Of<'ClickedTopic'>): Step => {
    const topic = $.model.topics[chatId]?.topics.find(
      item => item.id === topicId,
    )
    const id = topicThreadId(chatId, topicId)
    if (topic?.posts === true) {
      return steps.openPosts($, id, topic.name)
    }
    const named = $.evolve({
      threads: threads => ({
        ...threads,
        [id]:
          topic === undefined
            ? (threads[id] ?? { chatId, title: t('Topic') })
            : topicThread(chatId, topic),
      }),
    })
    return readTopic(steps.openChat(named, id), chatId, topicId)
  },
  LoadedTopics: (
    $: Step,
    { chatId, topics, total, next, more }: Of<'LoadedTopics'>,
  ): Step => {
    const current = $.model.topics[chatId]
    const listed = askIcons($, steps, topics).evolve({
      topics: lists => ({
        ...lists,
        [chatId]: {
          status: 'Loaded' as const,
          topics:
            more && current !== undefined
              ? withMore(current.topics, topics)
              : sortTopics(topics),
          total,
          ...(next === undefined ? {} : { next }),
          more: 'Idle' as const,
        },
      }),
      threads: threads => withTopicThreads(threads, chatId, topics),
    })
    return settledHere(listed, chatId, more ? current?.topics : undefined)
  },
  FailedTopics: ($: Step, { chatId, more }: Of<'FailedTopics'>): Step =>
    $.evolve({
      topics: lists => {
        const current = lists[chatId] ?? emptyList
        return {
          ...lists,
          [chatId]: more
            ? { ...current, more: 'Idle' as const }
            : { ...current, status: 'Failed' as const },
        }
      },
    }),
  ClickedRetryTopics: ($: Step, { chatId }: Of<'ClickedRetryTopics'>): Step =>
    loadTopicList(
      $.evolve({
        topics: lists => {
          const { [chatId]: _failed, ...rest } = lists
          return rest
        },
      }),
      topicListId(chatId),
    ),
  ScrolledTopicsEnd: ($: Step, { chatId }: Of<'ScrolledTopicsEnd'>): Step => {
    const { model } = $
    const list = model.topics[chatId]
    if (
      list?.next === undefined ||
      list.more === 'Loading' ||
      model.fixturePreview ||
      model.selectedAccountId === ''
    ) {
      return $
    }
    return $.evolve({
      topics: lists => ({
        ...lists,
        [chatId]: { ...list, more: 'Loading' as const },
      }),
    }).run(
      LoadTopics.make({
        accountId: model.selectedAccountId,
        chatId,
        next: list.next,
      }),
    )
  },
  LoadedTopic: ($: Step, { chatId, topic }: Of<'LoadedTopic'>): Step =>
    settledHere(
      mapTopics(
        askIcons($, steps, [topic]).evolve({
          threads: threads => withTopicThreads(threads, chatId, [topic]),
        }),
        chatId,
        topics =>
          sortTopics(
            topics.some(item => item.id === topic.id)
              ? topics.map(item => (item.id === topic.id ? topic : item))
              : [...topics, topic],
          ),
      ),
      chatId,
      $.model.topics[chatId]?.topics,
    ),
  ClickedComments: (
    $: Step,
    { chatId, messageId }: Of<'ClickedComments'>,
  ): Step =>
    $.model.fixturePreview || $.model.selectedAccountId === ''
      ? $
      : $.run(
          OpenComments.make({
            accountId: $.model.selectedAccountId,
            chatId,
            messageId,
          }),
        ),
  OpenedComments: (
    $: Step,
    { chatId, messageId, thread }: Of<'OpenedComments'>,
  ): Step =>
    // Another chat was opened meanwhile: the comments do not take over.
    !Option.contains($.model.maybeOpenChatId, chatId)
      ? $
      : steps.openChat(
          $.evolve({
            threads: threads => ({
              ...threads,
              [thread.chatId]: {
                chatId,
                title: t('Comments'),
                postId: messageId,
                count: thread.count,
              },
            }),
          }),
          thread.chatId,
        ),
  FailedComments: ($: Step, { error }: Of<'FailedComments'>): Step =>
    $.evolve({ notice: t('Could not open the comments: {error}', { error }) }),
})
