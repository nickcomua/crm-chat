/*
 * The shapes of looking after groups, channels, folders and people
 * (rooms.ts; crates/core's rooms.rs and groups.rs): what the Model keeps of
 * the panel that does it, and its messages, which `main.ts` and
 * `message.ts` add to their own.
 */
import * as Schema from 'effect/Schema'

import { Sender, StoredFace } from './chatFace'
import { MemberRight } from './writingSchema'

/** Something an admin may do. */
export const AdminRight = Schema.Literals([
  'ChangeInfo',
  'Post',
  'EditPosts',
  'DeleteMessages',
  'Invite',
  'Ban',
  'Pin',
  'Topics',
  'AddAdmins',
  'Calls',
  'Stories',
  'Tags',
  'Anonymous',
])
export type AdminRight = typeof AdminRight.Type

/** What someone is in a group or channel. */
export const Role = Schema.Union([
  Schema.TaggedStruct('Owner', {}),
  Schema.TaggedStruct('Admin', { rights: Schema.Array(AdminRight) }),
  Schema.TaggedStruct('Member', {}),
  Schema.TaggedStruct('Restricted', {
    refused: Schema.Array(MemberRight),
    // Unix seconds; 0 for good.
    until: Schema.optional(Schema.Number),
  }),
  Schema.TaggedStruct('Banned', { until: Schema.optional(Schema.Number) }),
  Schema.TaggedStruct('Left', {}),
])
export type Role = typeof Role.Type

export const MemberFilter = Schema.Literals([
  'All',
  'Admins',
  'Restricted',
  'Banned',
])
export type MemberFilter = typeof MemberFilter.Type

export const Member = Schema.Struct({
  user: Sender,
  role: Role,
  // The words beside the name.
  tag: Schema.optional(Schema.String),
  online: Schema.optional(Schema.Boolean),
  photo: Schema.optional(Schema.Number),
  mini: Schema.optional(Schema.String),
  own: Schema.optional(Schema.Boolean),
})
export type Member = typeof Member.Type

export const InviteLink = Schema.Struct({
  link: Schema.String,
  name: Schema.String,
  // Unix seconds; 0: it does not end by itself.
  expires: Schema.Number,
  // How many may come by it; 0: any number.
  limit: Schema.Number,
  used: Schema.Number,
  asks: Schema.Boolean,
  waiting: Schema.Number,
  ended: Schema.Boolean,
  main: Schema.Boolean,
})
export type InviteLink = typeof InviteLink.Type

export const JoinAsk = Schema.Struct({
  user: Sender,
  about: Schema.optional(Schema.String),
  date: Schema.Number,
})
export type JoinAsk = typeof JoinAsk.Type

export const AdminAction = Schema.Struct({
  id: Schema.String,
  date: Schema.Number,
  who: Sender,
  text: Schema.String,
})
export type AdminAction = typeof AdminAction.Type

export const NamedChat = Schema.Struct({
  id: Schema.String,
  title: Schema.String,
  kind: Schema.Literals(['Dialog', 'Group', 'Channel', 'Saved']),
  members: Schema.optional(Schema.Number),
  photo: Schema.optional(Schema.Number),
  mini: Schema.optional(Schema.String),
})
export type NamedChat = typeof NamedChat.Type

export const FolderRules = Schema.Struct({
  title: Schema.String,
  icon: Schema.String,
  chats: Schema.Array(Schema.String),
  without: Schema.Array(Schema.String),
  contacts: Schema.Boolean,
  others: Schema.Boolean,
  groups: Schema.Boolean,
  channels: Schema.Boolean,
  bots: Schema.Boolean,
  noMuted: Schema.Boolean,
  noRead: Schema.Boolean,
  noArchived: Schema.Boolean,
})
export type FolderRules = typeof FolderRules.Type

export const TopicIcon = Schema.Struct({
  id: Schema.String,
  emoji: Schema.String,
})
export type TopicIcon = typeof TopicIcon.Type

/** A heading some of a forum's topics stand under. */
export const TopicGroup = Schema.Struct({
  id: Schema.String,
  name: Schema.String,
})
export type TopicGroup = typeof TopicGroup.Type

/** What this account may do in a forum that is run from the app. */
export const ForumRule = Schema.Struct({
  topics: Schema.Boolean,
  links: Schema.Boolean,
  delete: Schema.Boolean,
})
export type ForumRule = typeof ForumRule.Type

/** Words kept to be sent again, by the name typed after a "/". */
export const QuickReply = Schema.Struct({
  id: Schema.String,
  shortcut: Schema.String,
  text: Schema.String,
})
export type QuickReply = typeof QuickReply.Type

export const EditRule = Schema.Struct({
  title: Schema.Boolean,
  description: Schema.Boolean,
  publicName: Schema.Boolean,
  photo: Schema.Boolean,
})
export type EditRule = typeof EditRule.Type

export const ClearRule = Schema.Struct({
  own: Schema.Boolean,
  everyone: Schema.Boolean,
  days: Schema.Boolean,
  daysEveryone: Schema.Boolean,
})
export type ClearRule = typeof ClearRule.Type

/** What the panel shows. */
export const RoomView = Schema.Literals([
  'members',
  'member',
  'add',
  'edit',
  'permissions',
  'links',
  'link',
  'asks',
  'log',
  'clear',
  'common',
  'similar',
  'folders',
  'folder',
  'channel',
  'topic',
  // Of a forum run from the app (forumView.ts).
  'forum',
  'topicGroups',
  'dropTopic',
  'dropForum',
  'replies',
  'reply',
])
export type RoomView = typeof RoomView.Type

/** What one view lists and lets change; empty for the others. */
export const roomParts = {
  members: Schema.Array(Member),
  total: Schema.Number,
  // Where the list's next page starts.
  next: Schema.optional(Schema.String),
  links: Schema.Array(InviteLink),
  asks: Schema.Array(JoinAsk),
  log: Schema.Array(AdminAction),
  chats: Schema.Array(NamedChat),
  icons: Schema.Array(TopicIcon),
  groups: Schema.Array(TopicGroup),
  replies: Schema.Array(QuickReply),
  // A form's fields and ticks, by name.
  fields: Schema.Record(Schema.String, Schema.String),
  picks: Schema.Array(Schema.String),
}

const RefusedPerson = Schema.Struct({
  // Their private chat, and them.
  chat: Schema.String,
  user: Schema.String,
})

export const RoomPanel = Schema.Struct({
  accountId: Schema.String,
  // '' for what is the account's own: folders, a new channel, quick replies.
  chatId: Schema.String,
  title: Schema.String,
  view: RoomView,
  // The views Back goes to, the last first.
  from: Schema.Array(RoomView),
  // `Busy`: a change is on its way to the network.
  status: Schema.Literals(['Loading', 'Loaded', 'Busy']),
  // What the network said to a change it refused, or a failure.
  note: Schema.String,
  filter: MemberFilter,
  query: Schema.String,
  // Who, which link, folder or topic the view is about.
  member: Schema.optional(Member),
  link: Schema.optional(Schema.String),
  folder: Schema.optional(Schema.Number),
  topic: Schema.optional(Schema.Number),
  reply: Schema.optional(QuickReply),
  // The forum is run from the app (`runForums`).
  runs: Schema.optional(Schema.Boolean),
  // Who the network did not let be added, to be sent an invite.
  refused: Schema.optional(RefusedPerson),
  // The fields as they came, to send only what changed.
  was: Schema.Record(Schema.String, Schema.String),
  ...roomParts,
})
export type RoomPanel = typeof RoomPanel.Type

/** What a load answers: the parts it has. */
export const RoomPart = Schema.Struct({
  members: Schema.optional(roomParts.members),
  total: Schema.optional(roomParts.total),
  next: roomParts.next,
  links: Schema.optional(roomParts.links),
  asks: Schema.optional(roomParts.asks),
  log: Schema.optional(roomParts.log),
  chats: Schema.optional(roomParts.chats),
  icons: Schema.optional(roomParts.icons),
  groups: Schema.optional(roomParts.groups),
  replies: Schema.optional(roomParts.replies),
  fields: Schema.optional(roomParts.fields),
  picks: Schema.optional(roomParts.picks),
})
export type RoomPart = typeof RoomPart.Type

/** What this account may do in the chat its profile is open for. */
export const RoomAccess = Schema.Struct({
  chatId: Schema.String,
  role: Schema.optional(Role),
  edit: Schema.optional(EditRule),
  clear: Schema.optional(ClearRule),
  forum: Schema.optional(ForumRule),
})
export type RoomAccess = typeof RoomAccess.Type

/** What the Model keeps (`rooms`). */
export const Rooms = Schema.Struct({
  panel: Schema.Option(RoomPanel),
  access: Schema.Option(RoomAccess),
  // By chat: how many are online now, and in it.
  counts: Schema.Record(
    Schema.String,
    Schema.Struct({
      online: Schema.Number,
      members: Schema.optional(Schema.Number),
    }),
  ),
  // The chats ticked in the list, while choosing several.
  chosen: Schema.Option(Schema.Array(Schema.String)),
  // The pinned chat being dragged.
  dragged: Schema.String,
})
export type Rooms = typeof Rooms.Type

/** What follows a change that went through. */
export const RoomThen = Schema.Literals([
  // The panel closes, or goes back a view and loads it again.
  'Close',
  'Back',
  // The view loads again.
  'Again',
  // The chat is no more.
  'Gone',
  // The answer is a chat to open, or a link to show.
  'Open',
  'Link',
])
export type RoomThen = typeof RoomThen.Type

export const RoomCall = Schema.Struct({
  command: Schema.String,
  args: Schema.Record(Schema.String, Schema.Unknown),
})
export type RoomCall = typeof RoomCall.Type

/** A change several chosen chats take at once. */
export const ChosenChange = Schema.Literals([
  'Read',
  'Mute',
  'Unmute',
  'Archive',
  'Unarchive',
  'Pin',
  'Unpin',
])
export type ChosenChange = typeof ChosenChange.Type

/** The messages, which `message.ts` adds to its own. */
export const roomMessages = {
  // Opens a view: of a chat, or of the account (`chatId` '').
  OpenedRoom: {
    view: RoomView,
    chatId: Schema.String,
    accountId: Schema.optional(Schema.String),
    member: Schema.optional(Member),
    link: Schema.optional(Schema.String),
    folder: Schema.optional(Schema.Number),
    topic: Schema.optional(Schema.Number),
    reply: Schema.optional(QuickReply),
  },
  LoadedRoom: {
    view: RoomView,
    chatId: Schema.String,
    // A page after those shown.
    more: Schema.Boolean,
    // The members' search and filter it answers.
    query: Schema.String,
    part: RoomPart,
  },
  FailedRoom: { error: Schema.String },
  RefusedRoomPerson: { error: Schema.String, person: RefusedPerson },
  ClickedInviteRefused: {},
  InvitedRefused: { chat: Schema.String },
  ChangedRoom: {
    chatId: Schema.String,
    then: RoomThen,
    face: Schema.optional(StoredFace),
    link: Schema.optional(Schema.String),
    // The topic it made.
    topicId: Schema.optional(Schema.Number),
  },
  // Another account's folders or quick replies, or the one to make a channel
  // with.
  PickedRoomAccount: { accountId: Schema.String },
  EditedRoomField: { name: Schema.String, value: Schema.String },
  // A picture for what is being made.
  ChoseRoomPhoto: { files: Schema.Array(Schema.instanceOf(File)) },
  ToggledRoomPick: { pick: Schema.String },
  FilteredRoomMembers: { filter: MemberFilter },
  SearchedRoomMembers: { query: Schema.String },
  ClickedMoreRoom: {},
  SubmittedRoom: {},
  // One change at once, from a row or a button.
  PressedRoom: { calls: Schema.Array(RoomCall), then: RoomThen },
  ClickedRoomBack: {},
  ClosedRoom: {},
  // A group in common, or a similar channel.
  ClickedNamedChat: { chat: NamedChat },
  CopiedRoomLink: { link: Schema.String },
  LoadedRoomAccess: { access: RoomAccess },
  // Choosing several chats in the list.
  ClickedChooseChats: { chatId: Schema.optional(Schema.String) },
  ToggledChosenChat: { chatId: Schema.String },
  ClosedChosenChats: {},
  ClickedChosenChange: { change: ChosenChange },
  ClickedReadAll: {},
  // The pinned chats' order: one up or down, or dropped on another.
  ClickedMovePinned: { chatId: Schema.String, by: Schema.Number },
  DraggedPinned: { chatId: Schema.String },
  DroppedPinned: { chatId: Schema.String },
}
