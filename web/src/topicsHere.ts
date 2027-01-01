/**
 * What was read on this device of a forum's topics (readHere.ts): until the
 * network has taken it, and for as long as it is not told, as in ghost mode.
 *
 * A forum's row and its topics say the same: once every topic is here, the
 * row has what they have together (`settledForum`). Its own number alone
 * would not do: a network may count a forum apart from its topics.
 */
import * as Option from 'effect/Option'

import { type StoredFace, facesById } from './chatFace'
import { readHow } from './ghost'
import type { Model } from './main'
import { ownWriter } from './oneIndex'
import type { ReadHere } from './readHere'
import type { ForumTopic } from './topicSchema'
import { baseChatId, topicThreadId } from './topics'

type Reads = Model['readHere']
type Row = Pick<ForumTopic, 'hidden' | 'id' | 'unread' | 'last'>

/** How many of a topic's unread messages this device still shows so. */
const left = (
  model: Pick<Model, 'accounts' | 'connection' | 'faces'>,
  reads: Reads,
  chatId: string,
  topic: Row,
): number => {
  if (
    topic.unread === 0 ||
    // In no list, so there is nothing to open.
    topic.hidden === true ||
    // Who wrote there as another own account has read it.
    ownWriter(model, chatId, topic.last?.sender?.id) !== undefined
  ) {
    return 0
  }
  const own = reads[topicThreadId(chatId, topic.id)]
  const all = reads[chatId]
  const date = topic.last?.date ?? 0
  if (own !== undefined) {
    const newer = topic.last?.mine !== true && date > (own.date ?? date)
    return Math.max(
      topic.unread - Math.min(own.count, topic.unread),
      Math.min(newer ? 1 : 0, topic.unread),
    )
  }
  // A topic the page did not have as all of them were read.
  return all?.whole === true && date <= (all.date ?? 0) ? 0 : topic.unread
}

/** A topic's row as this device shows it: without what was read here. */
export const topicHere = (
  model: Pick<Model, 'accounts' | 'connection' | 'faces' | 'readHere'>,
  chatId: string,
  topic: ForumTopic,
): ForumTopic => {
  const unread = left(model, model.readHere, chatId, topic)
  return unread === topic.unread
    ? topic
    : {
        ...topic,
        unread,
        ...(unread === 0 ? { mentions: 0, unreadAtLeast: false } : {}),
      }
}

/** Whether a topic has no sound: by itself, or as its forum has none. */
export const isTopicQuiet = (
  model: Pick<Model, 'faces'>,
  chatId: string,
  topic: Pick<ForumTopic, 'followsMute' | 'muted'>,
): boolean =>
  topic.muted ||
  (topic.followsMute === true &&
    facesById(model.faces).get(chatId)?.muted === true)

const entry = (topic: Row): ReadHere => ({
  count: topic.unread,
  ...(topic.last?.id === undefined ? {} : { upTo: topic.last.id }),
  ...(topic.last?.date === undefined ? {} : { date: topic.last.date }),
})

/** What the row of a forum hides of the network's number, so that it says
 *  what its topics say. Not before all of them are here. */
export const settledForum = (
  model: Model,
  chatId: string,
  reads: Reads = model.readHere,
): Reads => {
  const list = model.topics[chatId]
  const face = facesById(model.faces).get(chatId)
  if (
    face === undefined ||
    face.forum !== true ||
    list?.status !== 'Loaded' ||
    list.next !== undefined ||
    // The row has a message of a topic that is not here yet.
    (face.date ?? 0) >
      Math.max(0, ...list.topics.map(topic => topic.last?.date ?? 0))
  ) {
    return reads
  }
  const was = reads[chatId]
  const sum = (topics: ReadonlyArray<ForumTopic>): number =>
    topics.reduce((all, topic) => all + left(model, reads, chatId, topic), 0)
  const unread = sum(list.topics.filter(topic => topic.uncounted !== true))
  const hidden = unread === 0 ? face.unread : Math.max(0, face.unread - unread)
  const marked = was?.marked === true ? { marked: true } : {}
  if (hidden === 0 && was?.marked !== true) {
    if (was === undefined) {
      return reads
    }
    const { [chatId]: _none, ...rest } = reads
    return rest
  }
  const next: ReadHere = {
    count: hidden,
    ...marked,
    ...(unread === 0 && face.date !== undefined ? { date: face.date } : {}),
    // Only as the person had it: a topic's next message may be of the same
    // second as the row's.
    ...(unread === 0 && was?.whole === true && was.date === face.date
      ? { whole: true }
      : {}),
  }
  return was !== undefined &&
    was.count === next.count &&
    was.date === next.date &&
    was.upTo === undefined &&
    was.whole === next.whole
    ? reads
    : { ...reads, [chatId]: next }
}

/**
 * A topic was read here: its number goes, and leaves its forum's. One whose
 * list is not here was read up to `date`, however many that were.
 */
export const readTopicHere = (
  model: Model,
  threadId: string,
  date?: number,
): Reads => {
  const reads = model.readHere
  const chatId = baseChatId(threadId)
  const topic = model.topics[chatId]?.topics.find(
    known => topicThreadId(chatId, known.id) === threadId,
  )
  if (topic === undefined) {
    return date === undefined || (reads[threadId]?.date ?? 0) >= date
      ? reads
      : {
          ...reads,
          [threadId]: { count: Number.MAX_SAFE_INTEGER, date },
        }
  }
  if (topic.unread === 0) {
    return reads
  }
  const next: Reads = { ...reads, [threadId]: entry(topic) }
  const settled = settledForum(model, chatId, next)
  const face = facesById(model.faces).get(chatId)
  if (settled !== next || face === undefined) {
    return settled
  }
  // Not all of its topics are here: what was read goes off the row.
  const was = reads[chatId]
  const count = Math.min(
    face.unread,
    (was?.count ?? 0) + left(model, reads, chatId, topic),
  )
  return count === (was?.count ?? 0)
    ? next
    : { ...next, [chatId]: { ...was, count } }
}

/** Every topic of a forum was read here, those not loaded too; with `upTo`
 *  only what was written until then. */
export const readForumHere = (
  model: Pick<Model, 'topics'>,
  reads: Reads,
  face: StoredFace,
  upTo = Number.POSITIVE_INFINITY,
): Reads => {
  const was = reads[face.id]
  return {
    ...reads,
    ...Object.fromEntries(
      (model.topics[face.id]?.topics ?? [])
        .filter(topic => topic.unread > 0 && (topic.last?.date ?? 0) <= upTo)
        .map(topic => [topicThreadId(face.id, topic.id), entry(topic)]),
    ),
    [face.id]: { count: face.unread, ...was, whole: true },
  }
}

/** The topic is open here, and was read: what comes to it is read too. */
const isSeen = (model: Model, id: string): boolean =>
  Option.contains(model.maybeOpenChatId, id) &&
  !model.appLock.locked &&
  facesById(model.faces).get(id)?.newer === undefined &&
  (model.readHere[id] !== undefined || readHow(model, id) === 'here')

/**
 * After the network's word on a forum's topics: what it no longer counts was
 * read elsewhere, and is not taken off what comes next. `before` are the
 * topics as they were.
 */
export const settledTopics = (
  model: Model,
  chatId: string,
  before: ReadonlyArray<ForumTopic> = [],
): Reads => {
  // Kept at nothing where the whole forum was read: its own word goes first.
  const whole = model.readHere[chatId]?.whole === true
  const changed = (model.topics[chatId]?.topics ?? []).flatMap(topic => {
    const id = topicThreadId(chatId, topic.id)
    const read = model.readHere[id]
    if (topic.unread > 0 && isSeen(model, id)) {
      return [[id, entry(topic)] as const]
    }
    if (read === undefined) {
      return []
    }
    const was = before.find(known => known.id === topic.id)
    const fewer = was === undefined ? 0 : was.unread - topic.unread
    // Taken: what is left is what came since.
    const taken =
      was !== undefined &&
      fewer > 0 &&
      topic.unread <= left(model, model.readHere, chatId, was)
    const count = taken
      ? 0
      : Math.max(0, Math.min(read.count - Math.max(0, fewer), topic.unread))
    return count === read.count ? [] : [[id, { ...read, count }] as const]
  })
  if (changed.length === 0) {
    return settledForum(model, chatId)
  }
  const next: Record<string, ReadHere> = { ...model.readHere }
  for (const [id, read] of changed) {
    if (read.count === 0 && !whole) {
      delete next[id]
    } else {
      next[id] = read
    }
  }
  return settledForum(model, chatId, next)
}
