/*
 * The shapes of the panels opened from a chat, a person or an account
 * (aside.ts): what a chat tells of, mentions and kept messages, the
 * account's own status, notes on people, a group's plans, and posts and
 * threads. One is open at a time. Schemas only, for `main.ts` and
 * `message.ts`.
 */
import * as Schema from 'effect/Schema'

import { ChatLine, StoredFace } from './chatFace'
import { ForumTopic } from './topicSchema'

/** Which messages a chat tells of (crates/core's `NoticeLevel`). */
export const NoticeLevel = Schema.Literals(['all', 'mentions', 'nothing'])
export type NoticeLevel = typeof NoticeLevel.Type

/** As what the account is shown (crates/core's `StatusKind`). */
export const StatusKind = Schema.Literals(['online', 'away', 'busy', 'hidden'])
export type StatusKind = typeof StatusKind.Type

export const FoundTab = Schema.Literals(['Mentions', 'Kept'])
export type FoundTab = typeof FoundTab.Type

/** A message out of its chat (crates/core's `NotedMessage`). */
export const NotedLine = Schema.Struct({
  chatId: Schema.String,
  title: Schema.String,
  line: ChatLine,
})
export type NotedLine = typeof NotedLine.Type

/** Something a group plans (crates/core's `PlannedEvent`). */
export const PlannedEvent = Schema.Struct({
  id: Schema.String,
  title: Schema.String,
  description: Schema.optional(Schema.String),
  place: Schema.optional(Schema.String),
  start: Schema.Number,
  end: Schema.optional(Schema.Number),
  on: Schema.Boolean,
  coming: Schema.Number,
  mine: Schema.Boolean,
})
export type PlannedEvent = typeof PlannedEvent.Type

/** A group of a community (crates/core's `CommunityGroup`). */
export const CommunityGroup = Schema.Struct({
  id: Schema.String,
  title: Schema.String,
  members: Schema.optional(Schema.Number),
  joined: Schema.Boolean,
  announcements: Schema.Boolean,
})
export type CommunityGroup = typeof CommunityGroup.Type

/** Where a group stands (crates/core's `CommunityPlace`). */
export const CommunityPlace = Schema.Struct({
  community: Schema.optional(
    Schema.Struct({
      id: Schema.String,
      title: Schema.String,
      description: Schema.optional(Schema.String),
      runs: Schema.Boolean,
      groups: Schema.Array(CommunityGroup),
    }),
  ),
  own: Schema.Array(Schema.Struct({ id: Schema.String, title: Schema.String })),
  mayMake: Schema.Boolean,
})
export type CommunityPlace = typeof CommunityPlace.Type

/** What the community's panel asks for before it does it. */
const CommunityForm = Schema.Literals(['None', 'Community', 'Group', 'End'])

/** A new event's fields as they are written; `end`: none is needed. */
export const PlanFields = Schema.Struct({
  name: Schema.String,
  place: Schema.String,
  about: Schema.String,
  date: Schema.String,
  time: Schema.String,
  endDate: Schema.String,
  endTime: Schema.String,
})
export type PlanFields = typeof PlanFields.Type

export const PlanField = Schema.Literals([
  'name',
  'place',
  'about',
  'date',
  'time',
  'endDate',
  'endTime',
])

// `Busy`: what was chosen or written is on its way to the network.
const shared = {
  accountId: Schema.String,
  status: Schema.Literals(['Loading', 'Loaded', 'Busy', 'Failed']),
  error: Schema.String,
}

export const Aside = Schema.Union([
  Schema.TaggedStruct('Notices', {
    ...shared,
    chatId: Schema.String,
    level: NoticeLevel,
  }),
  Schema.TaggedStruct('Found', {
    ...shared,
    tab: FoundTab,
    rows: Schema.Array(NotedLine),
    next: Schema.optional(Schema.String),
  }),
  Schema.TaggedStruct('Status', {
    ...shared,
    title: Schema.String,
    kind: StatusKind,
    text: Schema.String,
  }),
  Schema.TaggedStruct('Note', {
    ...shared,
    user: Schema.String,
    title: Schema.String,
    text: Schema.String,
    // As the network has it: what differs from it, the person wrote.
    was: Schema.String,
  }),
  // The account's own name in a group.
  Schema.TaggedStruct('OwnName', {
    ...shared,
    chatId: Schema.String,
    title: Schema.String,
    text: Schema.String,
  }),
  Schema.TaggedStruct('Plans', {
    ...shared,
    chatId: Schema.String,
    events: Schema.Array(PlannedEvent),
  }),
  // An event to make, from the group's plans.
  Schema.TaggedStruct('NewPlan', {
    ...shared,
    chatId: Schema.String,
    fields: PlanFields,
  }),
  // The community of the group `chatId`: `name` and `text` are the form's.
  Schema.TaggedStruct('Community', {
    ...shared,
    chatId: Schema.String,
    place: CommunityPlace,
    form: CommunityForm,
    name: Schema.String,
    text: Schema.String,
  }),
  // A forum topic that holds posts: `topicId` is its number.
  Schema.TaggedStruct('Posts', {
    ...shared,
    chatId: Schema.String,
    title: Schema.String,
    topics: Schema.Array(ForumTopic),
    next: Schema.optional(Schema.String),
  }),
  // A thread or post to start in the topic `chatId`.
  Schema.TaggedStruct('Thread', {
    ...shared,
    chatId: Schema.String,
    messageId: Schema.optional(Schema.String),
    post: Schema.Boolean,
    name: Schema.String,
    text: Schema.String,
  }),
])
export type Aside = typeof Aside.Type

export const asideMessages = {
  OpenedNotices: { chatId: Schema.String },
  LoadedNoticeLevel: { chatId: Schema.String, level: NoticeLevel },
  // For a time; for good is `ClickedMuteChat`.
  ChoseMute: { seconds: Schema.Number },
  ChoseNoticeLevel: { level: NoticeLevel },
  OpenedFound: { accountId: Schema.String, tab: FoundTab },
  LoadedFound: {
    accountId: Schema.String,
    tab: FoundTab,
    rows: Schema.Array(NotedLine),
    next: Schema.optional(Schema.String),
    more: Schema.Boolean,
  },
  ClickedMoreFound: {},
  ClickedFoundLine: { chatId: Schema.String, messageId: Schema.String },
  // Takes a mention or a kept message off its list.
  ClickedDropFound: { chatId: Schema.String, messageId: Schema.String },
  ClickedKeepMessage: { chatId: Schema.String, messageId: Schema.String },
  KeptMessage: {},
  OpenedOwnStatus: { accountId: Schema.String },
  LoadedOwnStatus: {
    accountId: Schema.String,
    kind: StatusKind,
    text: Schema.String,
  },
  ChoseStatusKind: { kind: StatusKind },
  OpenedNote: { chatId: Schema.String },
  LoadedNote: { user: Schema.String, text: Schema.String },
  OpenedOwnName: { chatId: Schema.String, title: Schema.String },
  LoadedOwnName: { chatId: Schema.String, text: Schema.String },
  OpenedPlans: { chatId: Schema.String },
  LoadedPlans: {
    chatId: Schema.String,
    events: Schema.Array(PlannedEvent),
  },
  ClickedCome: { event: Schema.String, come: Schema.Boolean },
  OpenedNewPlan: { chatId: Schema.String },
  UpdatedPlanField: { field: PlanField, value: Schema.String },
  MadePlan: { chatId: Schema.String },
  OpenedCommunity: { chatId: Schema.String },
  LoadedCommunity: { chatId: Schema.String, place: CommunityPlace },
  // Opens a group of the community, or joins it.
  ClickedCommunityGroup: { group: Schema.String },
  ChoseCommunityForm: { form: CommunityForm },
  ClickedPutInCommunity: { community: Schema.String },
  ClickedTakeOutOfCommunity: {},
  // The community is another now: it is read again.
  ChangedCommunity: { chatId: Schema.String },
  // The account is in a group made or joined here; no face: it asked to be.
  EnteredGroup: { face: Schema.optional(StoredFace) },
  OpenedPosts: { chatId: Schema.String, title: Schema.String },
  LoadedForumPosts: {
    chatId: Schema.String,
    topics: Schema.Array(ForumTopic),
    next: Schema.optional(Schema.String),
    more: Schema.Boolean,
  },
  ClickedMorePosts: {},
  ClickedForumPost: { topicId: Schema.Number },
  OpenedNewThread: {
    chatId: Schema.String,
    messageId: Schema.optional(Schema.String),
    post: Schema.Boolean,
  },
  StartedThread: { chatId: Schema.String, topic: ForumTopic },
  // The open panel's fields, and its one button.
  UpdatedAsideName: { value: Schema.String },
  UpdatedAsideText: { value: Schema.String },
  SubmittedAside: {},
  // What was chosen is with the network; `close`: there is no more to do.
  FinishedAside: { close: Schema.Boolean },
  FailedAside: { error: Schema.String },
  ClosedAside: {},
  // A person's few words about now, for their profile.
  LoadedStatusText: { chatId: Schema.String, text: Schema.String },
}
