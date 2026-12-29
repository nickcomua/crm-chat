/**
 * What was read on this device of a forum's topics (readHere.ts), where a
 * network would tell others of it: a topic opened in ghost mode, and all of
 * them after "Mark as read" on the forum.
 */
import type { StoredFace } from './chatFace'
import type { Model } from './main'
import type { ReadHere } from './readHere'
import type { ForumTopic } from './topicSchema'
import { baseChatId, topicThreadId } from './topics'

type Reads = Model['readHere']
type Row = Pick<ForumTopic, 'id' | 'unread' | 'unreadAtLeast' | 'last'>

/** How many of a topic's unread messages this device still shows so. */
const left = (reads: Reads, chatId: string, topic: Row): number => {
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
export const topicHere = <T extends Row>(
  reads: Reads,
  chatId: string,
  topic: T,
): T => {
  const unread = left(reads, chatId, topic)
  return unread === topic.unread
    ? topic
    : {
        ...topic,
        unread,
        unreadAtLeast: false,
        ...(unread === 0 ? { mentions: 0 } : {}),
      }
}

const entry = (topic: Row): ReadHere => ({
  count: topic.unread,
  ...(topic.last?.id === undefined ? {} : { upTo: topic.last.id }),
  ...(topic.last?.date === undefined ? {} : { date: topic.last.date }),
})

/** A topic was read here: its number goes, and leaves its forum's. */
export const readTopicHere = (
  model: Pick<Model, 'faces' | 'readHere' | 'topics'>,
  threadId: string,
): Reads => {
  const reads = model.readHere
  const chatId = baseChatId(threadId)
  const list = model.topics[chatId]
  const topic = list?.topics.find(
    known => topicThreadId(chatId, known.id) === threadId,
  )
  if (list === undefined || topic === undefined || topic.unread === 0) {
    return reads
  }
  const next: Reads = { ...reads, [threadId]: entry(topic) }
  const face = model.faces.find(known => known.id === chatId)
  const was = reads[chatId]
  if (face === undefined) {
    return next
  }
  const nothingLeft =
    list.status === 'Loaded' &&
    list.next === undefined &&
    list.topics.every(known => left(next, chatId, known) === 0)
  const count = nothingLeft
    ? face.unread
    : Math.min(face.unread, (was?.count ?? 0) + left(reads, chatId, topic))
  return { ...next, [chatId]: { ...was, count } }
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

/** After the network's word on a forum's topics: what it no longer counts was
 *  read elsewhere, and is not taken off what comes next. */
export const settledTopics = (
  model: Pick<Model, 'readHere' | 'topics'>,
  chatId: string,
): Reads => {
  const topics = model.topics[chatId]?.topics ?? []
  const changed = topics.flatMap(topic => {
    const id = topicThreadId(chatId, topic.id)
    const read = model.readHere[id]
    return read !== undefined && read.count > topic.unread
      ? [[id, { ...read, count: topic.unread }] as const]
      : []
  })
  if (changed.length === 0) {
    return model.readHere
  }
  const next: Record<string, ReadHere> = { ...model.readHere }
  // Kept at nothing where the whole forum was read: its own word goes first.
  const whole = model.readHere[chatId]?.whole === true
  for (const [id, read] of changed) {
    if (read.count === 0 && !whole) {
      delete next[id]
    } else {
      next[id] = read
    }
  }
  return next
}
