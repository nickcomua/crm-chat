/*
 * The shapes of forum topics and comment threads (topics.ts): what the
 * Model keeps of them, and the messages about them, which `main.ts` and
 * `message.ts` add to their own.
 */
import * as Schema from 'effect/Schema'

import { ChatLine, TopicInfo } from './chatFace'

/** A row of a forum's topic list (crates/telegram's `ForumTopic`). */
export const ForumTopic = Schema.Struct({
  ...TopicInfo.fields,
  pinned: Schema.Boolean,
  unread: Schema.Number,
  // There may be more unread than `unread` (unreadBadge.ts).
  unreadAtLeast: Schema.optional(Schema.Boolean),
  // Unread messages that mention this account or reply to it.
  mentions: Schema.Number,
  // Telegram's sort key, larger first; a decimal string.
  order: Schema.String,
  // The topic's newest message.
  last: Schema.optional(ChatLine),
  // The newest message this account has read: the unread ones follow it.
  readInbox: Schema.optional(Schema.String),
  // The newest of this account's messages someone has read.
  readOutbox: Schema.String,
  draft: Schema.optional(Schema.String),
  muted: Schema.Boolean,
  // It is as quiet as its forum, whatever `muted` says.
  followsMute: Schema.optional(Schema.Boolean),
  // The row of its forum does not count what is unread in it.
  uncounted: Schema.optional(Schema.Boolean),
})
export type ForumTopic = typeof ForumTopic.Type

/**
 * A forum's topic list: loading (with the topics from before, if any),
 * loaded or failed; about how many topics there are, and where the next
 * page starts while there is one.
 */
export const TopicList = Schema.Struct({
  status: Schema.Literals(['Loading', 'Loaded', 'Failed']),
  topics: Schema.Array(ForumTopic),
  total: Schema.Number,
  next: Schema.optional(Schema.String),
  more: Schema.Literals(['Idle', 'Loading']),
})
export type TopicList = typeof TopicList.Type

/**
 * A forum topic or a post's comments, by its chat id (topics.ts): the
 * chat it belongs to (the forum, or the channel), what its header says,
 * and for comments the post and their number.
 */
export const ThreadInfo = Schema.Struct({
  chatId: Schema.String,
  title: Schema.String,
  postId: Schema.optional(Schema.String),
  count: Schema.optional(Schema.Number),
  color: Schema.optional(Schema.Number),
  general: Schema.optional(Schema.Boolean),
  closed: Schema.optional(Schema.Boolean),
})
export type ThreadInfo = typeof ThreadInfo.Type

/** A post's comments, opened (crates/telegram's `CommentThread`). */
export const CommentThread = Schema.Struct({
  // The thread's chat id: the discussion group's, with the thread.
  chatId: Schema.String,
  // The discussion group's title.
  title: Schema.String,
  count: Schema.Number,
  unread: Schema.Number,
})
export type CommentThread = typeof CommentThread.Type

/** What the Model keeps: topic lists by forum, threads by their chat id. */
export const topicModel = {
  topics: Schema.Record(Schema.String, TopicList),
  threads: Schema.Record(Schema.String, ThreadInfo),
}

export const topicMessages = {
  // A topic in a forum's list opens its thread.
  ClickedTopic: { chatId: Schema.String, topicId: Schema.Number },
  // "Mark as read" of a topic in the list.
  ReadTopic: { chatId: Schema.String, topicId: Schema.Number },
  // A page of a forum's topics (`more`: one after those shown).
  LoadedTopics: {
    chatId: Schema.String,
    topics: Schema.Array(ForumTopic),
    total: Schema.Number,
    next: Schema.optional(Schema.String),
    more: Schema.Boolean,
  },
  FailedTopics: { chatId: Schema.String, more: Schema.Boolean },
  ClickedRetryTopics: { chatId: Schema.String },
  // The topic list scrolled near its end: the next page loads.
  ScrolledTopicsEnd: { chatId: Schema.String },
  // One topic, fresh from Telegram after it changed.
  LoadedTopic: { chatId: Schema.String, topic: ForumTopic },
  // A channel post's comments bar, and the thread it opens.
  ClickedComments: { chatId: Schema.String, messageId: Schema.String },
  OpenedComments: {
    chatId: Schema.String,
    messageId: Schema.String,
    thread: CommentThread,
  },
  FailedComments: { error: Schema.String },
}
