import * as Schema from 'effect/Schema'
import { UiSchema } from 'effect/ui'

import { ChatActivity } from './activity'
import { Carriage, Closed } from './carriageSchema'
import { ChatKeyboard, Extras } from './extrasSchema'
import type { ChatKind } from './generated/core'
import { One } from './one'
import { Contact, Location } from './places'
import { Poll } from './poll'
import { Reach } from './reachSchema'
import { Schedule } from './sendOptions'
import { SimCard } from './simsSchema'
import { english, locale, t, tCount, toldLine } from './words'

// `extrasSchema.ts` imports this module: whichever comes first, these are made
// when they are used.
const extras = Schema.suspend((): typeof Extras => Extras)
const keyboard = Schema.suspend((): typeof ChatKeyboard => ChatKeyboard)

export const MediaKind = Schema.Literals([
  'photo',
  'video',
  'animation',
  'sticker',
  'voice',
  'videoNote',
  'audio',
  'document',
])
export type MediaKind = typeof MediaKind.Type

/** A message's photo, video, file, etc. (crates/telegram `Media`). */
export const Media = Schema.Struct({
  kind: MediaKind,
  fileId: Schema.Number,
  thumbFileId: Schema.optional(Schema.Number),
  // A tiny inline JPEG, base64, blurred in while the file loads.
  mini: Schema.optional(Schema.String),
  width: Schema.Number,
  height: Schema.Number,
  duration: Schema.Number,
  name: Schema.String,
  mime: Schema.String,
  size: Schema.Number,
  caption: Schema.String,
  // Self-destructing media, and media under a spoiler: hidden until tapped.
  secret: Schema.Boolean,
  spoiler: Schema.Boolean,
  // A secret message's timer: seconds from opening to destruction (0: once
  // viewed), and seconds left once Telegram counts.
  destruct: Schema.optional(
    Schema.Struct({ after: Schema.Number, left: Schema.Number }),
  ),
  // This client kept its own copy; Telegram destroyed the original.
  kept: Schema.optional(Schema.Boolean),
  destroyed: Schema.optional(Schema.Boolean),
  // A voice note's loudness over time, 0–31 per sample.
  waveform: Schema.optional(Schema.Array(Schema.Number)),
  // A sticker's pack, to open it from the sticker.
  setId: Schema.optional(Schema.String),
  // A voice or round video message someone played: this account for an
  // incoming one, the other side for one sent.
  listened: Schema.optional(Schema.Boolean),
})
export type Media = typeof Media.Type

/**
 * A link's preview card, as Telegram draws it under a text message
 * (crates/core `LinkPreview`). Its media download like a message's.
 */
export const LinkPreview = Schema.Struct({
  url: Schema.String,
  displayUrl: Schema.optional(Schema.String),
  site: Schema.optional(Schema.String),
  title: Schema.optional(Schema.String),
  description: Schema.optional(Schema.String),
  author: Schema.optional(Schema.String),
  media: Schema.optional(Schema.Array(Media)),
  // The media full width, rather than a small picture beside the text.
  large: Schema.optional(Schema.Boolean),
  // It can be of the other size too: some pages have one alone.
  resizable: Schema.optional(Schema.Boolean),
  mediaAbove: Schema.optional(Schema.Boolean),
  aboveText: Schema.optional(Schema.Boolean),
  // The page can be read in the app (articleView.ts).
  article: Schema.optional(Schema.Boolean),
})
export type LinkPreview = typeof LinkPreview.Type

/**
 * A TikTok, Instagram or YouTube link's media this client downloaded and
 * keeps with the message (crates/core `LinkMedia`, linkMedia.ts): a video
 * or a post's photos and videos, or a track.
 */
export const LinkMedia = Schema.Struct({
  url: Schema.String,
  site: Schema.String,
  title: Schema.optional(Schema.String),
  author: Schema.optional(Schema.String),
  media: Schema.Array(Media),
})
export type LinkMedia = typeof LinkMedia.Type

/** One emoji reaction: how many reacted, and whether this account did. */
export const Reaction = Schema.Struct({
  emoji: Schema.String,
  count: Schema.Number,
  chosen: Schema.Boolean,
  // A custom emoji reaction's id; `emoji` is then ''.
  custom: Schema.optional(Schema.String),
})

/**
 * A run of a message's text that Telegram marks (crates/telegram's
 * `Entity`): offsets and lengths in UTF-16 code units, as strings index.
 * `type`: bold, italic, underline, strike, spoiler, code, pre, quote, url,
 * textUrl (with `url`), mention, mentionName (with `userId`), email, phone, customEmoji
 * (with `id`).
 */
export const Entity = Schema.Struct({
  offset: Schema.Number,
  length: Schema.Number,
  type: Schema.String,
  url: Schema.optional(Schema.String),
  id: Schema.optional(Schema.String),
  userId: Schema.optional(Schema.String),
})
export type Entity = typeof Entity.Type

/** Telegram's animation of a message that is one emoji. */
export const BigEmoji = Schema.Struct({
  fileId: Schema.Number,
  mime: Schema.String,
  width: Schema.Number,
  height: Schema.Number,
})
export type BigEmoji = typeof BigEmoji.Type

/** A custom emoji's sticker (crates/telegram's `CustomEmoji`). */
export const CustomEmoji = Schema.Struct({
  id: Schema.String,
  fileId: Schema.Number,
  mime: Schema.String,
  thumbFileId: Schema.optional(Schema.Number),
  emoji: Schema.String,
})
export type CustomEmoji = typeof CustomEmoji.Type
export type Reaction = typeof Reaction.Type

/** A message's author: `user:<id>` or `chat:<id>`, and the name. */
export const Sender = Schema.Struct({ id: Schema.String, name: Schema.String })
export type Sender = typeof Sender.Type

/** The message a reply answers, as Telegram quotes it above the reply. */
export const Reply = Schema.Struct({
  messageId: Schema.String,
  // Set when the replied message is in another chat.
  chatId: Schema.optional(Schema.String),
  sender: Schema.String,
  // That author's `Sender.id`, where the network says.
  senderId: Schema.optional(Schema.String),
  text: Schema.String,
  label: Schema.optional(Schema.Boolean),
  // The text is the part answered, not the whole message's.
  quoted: Schema.optional(Schema.Boolean),
})
export type Reply = typeof Reply.Type

/**
 * Who a forwarded message is from, and where a tap on "Forwarded from"
 * goes (crates/telegram's `Forward`, TDLib's ids): the original message
 * (`chatId`, `messageId`), the message a Saved Messages copy was forwarded
 * from (`savedChatId`, `savedMessageId`), or the user in `source`.
 */
export const ForwardInfo = Schema.Struct({
  from: Schema.String,
  source: Schema.optional(Schema.String),
  origin: Schema.optional(
    Schema.Literals(['User', 'Hidden', 'Chat', 'Channel']),
  ),
  chatId: Schema.optional(Schema.String),
  messageId: Schema.optional(Schema.String),
  savedChatId: Schema.optional(Schema.String),
  savedMessageId: Schema.optional(Schema.String),
})
export type ForwardInfo = typeof ForwardInfo.Type

/** What a service line tells; the page only needs the pinned message's id,
 *  and the names in it. */
export const ServiceEvent = Schema.Struct({
  _tag: Schema.String,
  messageId: Schema.optional(Schema.String),
  who: Schema.optional(
    Schema.Array(
      Schema.Struct({
        name: Schema.String,
        id: Schema.optional(Schema.String),
      }),
    ),
  ),
})
export type ServiceEvent = typeof ServiceEvent.Type

export const ChatLine = Schema.Struct({
  // Telegram message id; absent in fixtures. Keys the thread's virtual list.
  id: Schema.optional(Schema.String),
  text: Schema.String,
  // `text` is the core's own words ("Photo", a grey line), not somebody's:
  // only then `shownText` says it in the app's language.
  label: Schema.optional(Schema.Boolean),
  // One's own, as it was typed, where `text` does not give that back.
  typed: Schema.optional(Schema.String),
  // Telegram's formatting and custom emoji in `text`.
  entities: Schema.optional(Schema.Array(Entity)),
  // Telegram's animation, when the message is one emoji.
  bigEmoji: Schema.optional(BigEmoji),
  // Unix seconds; absent in fixtures. Draws day separators.
  date: Schema.optional(Schema.Number),
  mine: Schema.Boolean,
  time: Schema.String,
  caption: Schema.optional(Schema.String),
  media: Schema.optional(Media),
  // Sent from this client and not yet confirmed by Telegram (uploading).
  sending: Schema.optional(Schema.Boolean),
  // Telegram refused it: why, and whether sending it again can work.
  failed: Schema.optional(
    Schema.Struct({ error: Schema.String, retry: Schema.Boolean }),
  ),
  sender: Schema.optional(Sender),
  reply: Schema.optional(Reply),
  // A forwarded message: who it is from, and where a tap goes.
  forward: Schema.optional(ForwardInfo),
  // Photos and videos sent together share an album id.
  album: Schema.optional(Schema.String),
  edited: Schema.optional(Schema.Boolean),
  reactions: Schema.optional(Schema.Array(Reaction)),
  // Texts this client saw before others edited it, oldest first.
  earlier: Schema.optional(Schema.Array(Schema.String)),
  // Deleted in Telegram; this client's copy of what it received.
  deleted: Schema.optional(Schema.Boolean),
  // Its chat's timer took it, nobody deleted it: a kept copy too.
  expired: Schema.optional(Schema.Boolean),
  // Pinned in its chat.
  pinned: Schema.optional(Schema.Boolean),
  // The forum topic or comment thread it is in, as that thread's chat id
  // ends: 't5', 'c1048576' (topics.ts).
  thread: Schema.optional(Schema.String),
  // A channel post's number of comments, when the channel has a
  // discussion group.
  comments: Schema.optional(Schema.Number),
  // A poll or quiz (poll.ts); `text` is its question.
  poll: Schema.optional(Poll),
  // A shared place and contacts (places.ts); `text` is their line for lists.
  location: Schema.optional(Location),
  contacts: Schema.optional(Schema.Array(Contact)),
  // A scheduled message: when it goes out. Never in the thread.
  scheduled: Schema.optional(Schedule),
  // The card Telegram shows for a link in the text.
  linkPreview: Schema.optional(LinkPreview),
  // Media this client downloaded from a link in the text.
  linkMedia: Schema.optional(LinkMedia),
  // The way it went, where the network has more than one (carriage.ts).
  carriage: Schema.optional(Carriage),
  // A bot's buttons, a card, a checklist, a die, an effect, a long post
  // (extrasSchema.ts).
  extras: Schema.optional(extras),
  // What happened in the chat rather than what somebody wrote: a grey line
  // with `text` as its words (crates/core's `ServiceEvent`).
  service: Schema.optional(ServiceEvent),
  // The name of a kind of message the client cannot show yet; `text` is
  // what it says besides, or the name again.
  unshown: Schema.optional(Schema.String),
  // It only passes something on: a post, a story (`isShared`).
  shared: Schema.optional(Schema.Boolean),
  // How many saw a channel's post, and who wrote it where the channel says.
  views: Schema.optional(Schema.Number),
  author: Schema.optional(Schema.String),
})
export type ChatLine = typeof ChatLine.Type

/** A tab of a chat's profile: Saved Messages' chats, or shared media. */
export const SharedTab = Schema.Literals([
  // Who is in a group (people.ts).
  'members',
  'chats',
  'messages',
  'media',
  'files',
  'links',
  'music',
  'voice',
  'gifs',
  // A person's posts (stories.ts).
  'posts',
])
export type SharedTab = typeof SharedTab.Type

/** What stands after a name: checked, paying, or a warning. */
export const Badge = Schema.Literals(['Verified', 'Premium', 'Scam', 'Fake'])
export type Badge = typeof Badge.Type

export const Birthday = Schema.Struct({
  day: Schema.Number,
  month: Schema.Number,
  year: Schema.optional(Schema.Number),
})
export type Birthday = typeof Birthday.Type

/** What a business says of itself (crates/core's `Shop`). */
export const Shop = Schema.Struct({
  about: Schema.String,
  address: Schema.String,
  hours: Schema.Array(Schema.String),
  email: Schema.String,
  websites: Schema.Array(Schema.String),
  catalogue: Schema.String,
})
export type Shop = typeof Shop.Type

/** Who or what a chat is (crates/core's `ChatProfile`). */
export const ProfileInfo = Schema.Struct({
  username: Schema.String,
  phone: Schema.String,
  bio: Schema.String,
  members: Schema.Number,
  // How many of them are online now, where the network says.
  online: Schema.optional(Schema.Number),
  badge: Schema.optional(Badge),
  birthday: Schema.optional(Birthday),
  // How many groups both are in.
  common: Schema.optional(Schema.Number),
  shop: Schema.optional(Shop),
})
export type ProfileInfo = typeof ProfileInfo.Type

/** A chat Saved Messages has messages from (a Saved Messages topic). */
export const SavedTopic = Schema.Struct({
  id: Schema.String,
  title: Schema.String,
  kind: Schema.String,
  photo: Schema.optional(Schema.Number),
  text: Schema.String,
  date: Schema.Number,
  pinned: Schema.Boolean,
  order: Schema.String,
})
export type SavedTopic = typeof SavedTopic.Type

/** A chat's open profile: its tab, what it lists, and where more starts. */
export const ProfileState = Schema.Struct({
  chatId: Schema.String,
  tab: SharedTab,
  // A Saved Messages topic filtering it.
  topic: Schema.optional(Schema.String),
  info: Schema.optional(ProfileInfo),
  // All of a long bio is shown.
  wholeBio: Schema.optional(Schema.Boolean),
  // Telegram's count for each shared media tab.
  counts: Schema.Record(Schema.String, Schema.Number),
  topics: Schema.Array(SavedTopic),
  items: Schema.Array(ChatLine),
  status: Schema.Literals(['Loading', 'Loaded', 'Failed']),
  next: Schema.optional(Schema.String),
})
export type ProfileState = typeof ProfileState.Type

/** One of the account's Telegram folders. */
export const Folder = Schema.Struct({
  id: Schema.Number,
  title: Schema.String,
  icon: Schema.String,
})
export type Folder = typeof Folder.Type

/** How a chat's history is: still loading, loaded, or failed to load. */
export const HistoryState = Schema.Literals(['Loading', 'Loaded', 'Failed'])
export type HistoryState = typeof HistoryState.Type

/** The connection to Telegram, as its apps say it in their title. */
export const Connection = Schema.Literals([
  'WaitingForNetwork',
  'ConnectingToProxy',
  'Connecting',
  'Updating',
  'Ready',
  // The network wants the person to do something on its own site first; the
  // account is paused until then, not logged out.
  'ActionRequired',
  // The network ended this login: the account has to log in again.
  'LoggedOut',
  // The network ended the connection, not the login: it is not tried again
  // until the app starts anew.
  'Replaced',
  'Banned',
  'Outdated',
  'Refused',
])
export type Connection = typeof Connection.Type

/** Whether the network ended the connection: nothing is tried any more. */
export const connectionEnded = (state: Connection | undefined): boolean => {
  switch (state) {
    case 'LoggedOut':
    case 'Replaced':
    case 'Banned':
    case 'Outdated':
    case 'Refused':
      return true
    default:
      return false
  }
}

/** What the chat list's title says for a connection, '' once ready. */
export const connectionLabel = (state: Connection | undefined): string => {
  switch (state) {
    case 'WaitingForNetwork':
      return t('Waiting for network…')
    case 'ConnectingToProxy':
      return t('Connecting to proxy…')
    case 'Connecting':
    case undefined:
      return t('Connecting…')
    case 'Updating':
      return t('Updating…')
    case 'ActionRequired':
      return t('Paused')
    case 'LoggedOut':
      return t('Logged out. Log in again under Accounts in the menu.')
    case 'Replaced':
      return t(
        'This login is in use somewhere else. Restart the app to connect here.',
      )
    case 'Banned':
      return t(
        'This account is temporarily banned. Restart the app when the ban ends.',
      )
    case 'Outdated':
      return t('This version of the app is too old to connect. Update the app.')
    case 'Refused':
      return t('The connection was refused. Restart the app to try again.')
    case 'Ready':
      return ''
  }
}

export const StoredFace = Schema.Struct({
  id: Schema.String,
  time: Schema.String,
  preview: Schema.String,
  // As a line's `label`, of `preview`.
  label: Schema.optional(Schema.Boolean),
  // The newest message is the network's own line, or somebody else's without
  // a word of their own (shownChat.ts).
  serviceLine: Schema.optional(Schema.Boolean),
  shared: Schema.optional(Schema.Boolean),
  // Who wrote what the preview says, in a group: "You" for this account.
  // Absent where the row names nobody.
  by: Schema.optional(Schema.String),
  // That author's `Sender.id`, where the network says.
  byId: Schema.optional(Schema.String),
  unread: Schema.Number,
  // There may be more unread than `unread` (unreadBadge.ts).
  unreadAtLeast: Schema.optional(Schema.Boolean),
  receipt: Schema.Literals(['none', 'sent', 'delivered', 'read']),
  lines: Schema.Array(ChatLine),
  // Paging cursor: the oldest loaded message id. Older pages load before it.
  oldestId: Schema.optional(Schema.String),
  // 'Complete' once a page before `oldestId` came back empty.
  older: Schema.optional(Schema.Literals(['Idle', 'Loading', 'Complete'])),
  // The last page asked for before `oldestId` did not come.
  olderFailed: Schema.optional(Schema.Boolean),
  // The chat's unsent Telegram draft; absent or '' when there is none.
  draft: Schema.optional(Schema.String),
  // Unix seconds of the last message; newer chats sort first.
  date: Schema.optional(Schema.Number),
  // The chat photo: its small file, and a tiny inline JPEG (base64).
  photo: Schema.optional(Schema.Number),
  mini: Schema.optional(Schema.String),
  // The chat as Telegram lists it: title and kind (for a chat new to the
  // page), pinned, in the Archive, its sort key (larger first; a decimal
  // string, past a JavaScript number), and muted.
  title: Schema.optional(Schema.String),
  kind: Schema.optional(
    Schema.Literals(['Dialog', 'Group', 'Channel', 'Saved']),
  ),
  pinned: Schema.optional(Schema.Boolean),
  archived: Schema.optional(Schema.Boolean),
  order: Schema.optional(Schema.String),
  muted: Schema.optional(Schema.Boolean),
  // The account's Telegram folders the chat is in.
  folders: Schema.optional(Schema.Array(Schema.Number)),
  // Marked unread by hand, whatever its count.
  markedUnread: Schema.optional(Schema.Boolean),
  // Seconds after which new messages are deleted (Telegram's auto-delete);
  // 0 or absent when off.
  autoDelete: Schema.optional(Schema.Number),
  // "Delete chat" may delete it for the other side too.
  canDeleteForAll: Schema.optional(Schema.Boolean),
  // The chat has scheduled messages: the header shows their button.
  scheduled: Schema.optional(Schema.Boolean),
  // How many of the unread messages mention this account: the row's "@".
  mentions: Schema.optional(Schema.Number),
  // How many of this account's messages have reactions it has not seen.
  reactions: Schema.optional(Schema.Number),
  // The newest message this account has read: the unread ones follow it.
  readInbox: Schema.optional(Schema.String),
  // The newest of this account's messages the other side has read: the
  // thread's double checks.
  readOutbox: Schema.optional(Schema.String),
  // The history: loading, loaded or failed. Absent before it was asked for.
  history: Schema.optional(HistoryState),
  // Why it failed, in words for a person; empty when nobody can say
  // (historyFailure.ts).
  historyError: Schema.optional(Schema.String),
  // After a jump to an older message the newest ones are not loaded:
  // 'Idle' or 'Loading' a page after `lines`' last. Absent when they are.
  newer: Schema.optional(Schema.Literals(['Idle', 'Loading'])),
  // A forum shown as topics: it opens to its topic list (topics.ts), and
  // the topic of its last message.
  forum: Schema.optional(Schema.Boolean),
  thread: Schema.optional(Schema.String),
  // That topic's name, where its topics are not loaded.
  threadName: Schema.optional(Schema.String),
  // The way its next message goes, and why nothing can be written in it
  // (carriage.ts).
  carriage: Schema.optional(Carriage),
  closed: Schema.optional(Closed),
  // What stands after its name.
  badge: Schema.optional(Badge),
  // The SIM card it goes by, where the phone has several (sims.ts).
  sim: Schema.optional(SimCard),
  // What is written here now goes end-to-end encrypted (carriage.ts).
  encrypted: Schema.optional(Schema.Boolean),
  // The other side is a bot, not a person.
  bot: Schema.optional(Schema.Boolean),
  // A mute here never ends by itself, though others of the network can.
  muteForGood: Schema.optional(Schema.Boolean),
  // What it is for every member: the same chat of another own account is
  // known by it (ones.ts).
  one: Schema.optional(One),
})
export type StoredFace = typeof StoredFace.Type

export type ChatFace = {
  readonly time: string
  readonly preview: string
  readonly label?: boolean | undefined
  readonly by?: string | undefined
  readonly byId?: string | undefined
  readonly unread: number
  readonly unreadAtLeast?: boolean | undefined
  readonly receipt: 'none' | 'sent' | 'delivered' | 'read'
  readonly lines: ReadonlyArray<ChatLine>
  readonly oldestId?: string | undefined
  readonly older?: 'Idle' | 'Loading' | 'Complete' | undefined
  readonly olderFailed?: boolean | undefined
  readonly draft?: string | undefined
  readonly date?: number | undefined
  readonly photo?: number | undefined
  readonly mini?: string | undefined
  readonly title?: string | undefined
  readonly kind?: ChatKind | undefined
  readonly pinned?: boolean | undefined
  readonly archived?: boolean | undefined
  readonly order?: string | undefined
  readonly muted?: boolean | undefined
  readonly folders?: ReadonlyArray<number> | undefined
  readonly markedUnread?: boolean | undefined
  readonly autoDelete?: number | undefined
  readonly canDeleteForAll?: boolean | undefined
  readonly scheduled?: boolean | undefined
  readonly mentions?: number | undefined
  readonly reactions?: number | undefined
  readonly readInbox?: string | undefined
  readonly readOutbox?: string | undefined
  readonly history?: HistoryState | undefined
  readonly historyError?: string | undefined
  readonly newer?: 'Idle' | 'Loading' | undefined
  readonly forum?: boolean | undefined
  readonly thread?: string | undefined
  readonly threadName?: string | undefined
  readonly carriage?: Carriage | undefined
  readonly closed?: Closed | undefined
  readonly badge?: Badge | undefined
  readonly sim?: SimCard | undefined
  readonly encrypted?: boolean | undefined
  readonly bot?: boolean | undefined
  readonly muteForGood?: boolean | undefined
  readonly one?: One | undefined
}

/** A message's text: the core's own words in the app's language, and what
 *  somebody wrote as it is. */
export const shownText = (said: {
  readonly text: string
  readonly label?: boolean | undefined
  readonly service?: ServiceEvent | undefined
}): string =>
  said.label === true
    ? toldLine(
        said.text,
        said.service?.who?.map(({ name }) => name),
      )
    : said.text

/** Whether older messages may exist before the loaded ones. */
export const hasOlder = (face: ChatFace): boolean =>
  face.oldestId !== undefined && face.older !== 'Complete'

export const emptyFace: ChatFace = {
  time: '',
  preview: '',
  unread: 0,
  receipt: 'none',
  lines: [],
}

// The faces by chat. The view asks for a face several times for every chat
// each time it renders, and a search through all of them for each made a
// render of a thousand chats take a million steps. The faces are only ever
// replaced, never changed, so one index serves them as long as they live.
const indexes = new WeakMap<
  ReadonlyArray<StoredFace>,
  ReadonlyMap<string, StoredFace>
>()

export const facesById = (
  faces: ReadonlyArray<StoredFace>,
): ReadonlyMap<string, StoredFace> => {
  const known = indexes.get(faces)
  if (known !== undefined) {
    return known
  }
  const index = new Map<string, StoredFace>()
  for (const face of faces) {
    // Of two with one id the first counts, as in a search.
    if (!index.has(face.id)) {
      index.set(face.id, face)
    }
  }
  indexes.set(faces, index)
  return index
}

export const faceFor = (
  faces: ReadonlyArray<StoredFace>,
  id: string,
): ChatFace => facesById(faces).get(id) ?? emptyFace

/** A user's last seen, as Telegram shares it. */
export const Presence = UiSchema.TaggedEnum({
  Online: {},
  Offline: { wasOnline: Schema.Number },
  Recently: {},
  LastWeek: {},
  LastMonth: {},
  LongAgo: {},
  Hidden: {},
  // Nobody's is told, as this account's own is off on the network, or as
  // whether it is could not be read.
  Off: {},
  Unread: {},
})
export type Presence = typeof Presence.Type

/** Telegram's header line for a user: "online", "last seen at 14:05", … */
export const presenceLabel = (
  presence: Presence,
  now: Date = new Date(),
): string => {
  switch (presence._tag) {
    case 'Online':
      return t('online')
    case 'Offline': {
      const seen = new Date(presence.wasOnline * 1000)
      const minutes = Math.floor((now.getTime() - seen.getTime()) / 60_000)
      if (minutes < 1) {
        return t('last seen just now')
      }
      if (minutes < 60) {
        return tCount(
          minutes,
          'last seen {count} minute ago',
          'last seen {count} minutes ago',
        )
      }
      const day = dayLabel(presence.wasOnline, now)
      const time = clockTime(presence.wasOnline)
      if (day === t('Today')) {
        return t('last seen at {time}', { time })
      }
      if (day === t('Yesterday')) {
        return t('last seen yesterday at {time}', { time })
      }
      return t('last seen {day} at {time}', { day, time })
    }
    case 'Recently':
      return t('last seen recently')
    case 'LastWeek':
      return t('last seen within a week')
    case 'LastMonth':
      return t('last seen within a month')
    case 'LongAgo':
      return t('last seen a long time ago')
    case 'Hidden':
      return ''
    case 'Off':
      return t('not shown: your online status is off')
    case 'Unread':
      return t('online status could not be read')
  }
}

/** "1:05" for seconds. */
export const durationLabel = (seconds: number): string => {
  const whole = Math.max(0, Math.round(seconds))
  const minutes = Math.floor(whole / 60)
  return `${minutes}:${(whole % 60).toString().padStart(2, '0')}`
}

/** "1.2 MB" for bytes. */
export const sizeLabel = (bytes: number): string => {
  if (bytes < 1024) {
    return t('{size} B', { size: bytes })
  }
  const units = [
    english('{size} KB'),
    english('{size} MB'),
    english('{size} GB'),
  ] as const
  let value = bytes / 1024
  let unit = 0
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024
    unit += 1
  }
  const digits = value < 10 ? 1 : 0
  const text = units[unit] ?? units[0]
  return t(text, {
    size: value.toLocaleString(locale(), {
      minimumFractionDigits: digits,
      maximumFractionDigits: digits,
      useGrouping: false,
    }),
  })
}

/** Where an account's background download of every chat is. */
export const BackfillStatus = Schema.Struct({
  done: Schema.Number,
  total: Schema.Number,
  current: Schema.String,
  wait: Schema.Number,
  finished: Schema.Boolean,
})
export type BackfillStatus = typeof BackfillStatus.Type

/** A forum topic's name, icon and state (crates/telegram's `TopicInfo`). */
export const TopicInfo = Schema.Struct({
  id: Schema.Number,
  name: Schema.String,
  // The icon's colour (RGB), and its custom emoji's id.
  color: Schema.Number,
  emoji: Schema.optional(Schema.String),
  // The General topic every forum has; closed to all but admins; hidden
  // (the General topic only).
  general: Schema.optional(Schema.Boolean),
  closed: Schema.optional(Schema.Boolean),
  hidden: Schema.optional(Schema.Boolean),
  // It holds posts and no messages of its own.
  posts: Schema.optional(Schema.Boolean),
  // People talk in it, which is not for here: only its messages are.
  voice: Schema.optional(Schema.Boolean),
  // The name of the group of topics it stands in.
  group: Schema.optional(Schema.String),
})
export type TopicInfo = typeof TopicInfo.Type

/**
 * A forum topic's pinned, read and muted state (crates/telegram's
 * `TopicState`): read up to `readInbox`, a message id.
 */
export const TopicState = Schema.Struct({
  pinned: Schema.Boolean,
  readInbox: Schema.String,
  mentions: Schema.Number,
  muted: Schema.Boolean,
  // It is as quiet as its forum, whatever `muted` says.
  followsMute: Schema.optional(Schema.Boolean),
  // The row of its forum does not count what is unread in it.
  uncounted: Schema.optional(Schema.Boolean),
  // Where the network's client counts them; absent: the page does.
  unread: Schema.optional(Schema.Number),
  unreadAtLeast: Schema.optional(Schema.Boolean),
})
export type TopicState = typeof TopicState.Type

/** A real-time change from Telegram, in the page's shapes. */
export const LiveEvent = UiSchema.TaggedEnum({
  NewLine: { chatId: Schema.String, line: ChatLine },
  Sent: { chatId: Schema.String, oldId: Schema.String, line: ChatLine },
  // Telegram refused a message this client sent; `line` carries why.
  SendFailed: { chatId: Schema.String, oldId: Schema.String, line: ChatLine },
  Edited: {
    chatId: Schema.String,
    messageId: Schema.String,
    text: Schema.String,
    entities: Schema.optional(Schema.Array(Entity)),
    media: Schema.optional(Media),
    // A poll's new counts, votes or closing.
    poll: Schema.optional(Poll),
    // Telegram often adds a link's preview after the message arrives.
    linkPreview: Schema.optional(LinkPreview),
  },
  // A message's extras changed: all of them, or none left.
  Extras: {
    chatId: Schema.String,
    messageId: Schema.String,
    extras: Schema.optional(extras),
  },
  // The keyboard a bot shows in a chat; none takes it away.
  Keyboard: {
    chatId: Schema.String,
    keyboard: Schema.optional(keyboard),
  },
  // A live location moved or ended (places.ts).
  Location: {
    chatId: Schema.String,
    messageId: Schema.String,
    location: Location,
  },
  // `kept`: of those, the ones this client keeps, marked deleted.
  Deleted: {
    chatId: Schema.String,
    messageIds: Schema.Array(Schema.String),
    kept: Schema.optional(Schema.Array(Schema.String)),
    // Of the kept ones, those a disappearing timer took.
    expired: Schema.optional(Schema.Array(Schema.String)),
  },
  WasEdited: { chatId: Schema.String, messageId: Schema.String },
  // What the account may write in the chat changed (writing.ts).
  Rules: { chatId: Schema.String },
  // How many of a group are online now, and are in it (rooms.ts).
  Headcount: {
    chatId: Schema.String,
    online: Schema.Number,
    members: Schema.optional(Schema.Number),
  },
  // How many saw a channel's post.
  Views: {
    chatId: Schema.String,
    messageId: Schema.String,
    views: Schema.Number,
  },
  Reactions: {
    chatId: Schema.String,
    messageId: Schema.String,
    reactions: Schema.Array(Reaction),
    // A channel post's number of comments, when it changed too.
    comments: Schema.optional(Schema.Number),
  },
  // A forum topic changed: its name, icon or state (`info`), or whether it
  // is pinned, read or muted (`state`) (topics.ts).
  Topic: {
    chatId: Schema.String,
    topicId: Schema.Number,
    info: Schema.optional(TopicInfo),
    state: Schema.optional(TopicState),
  },
  // It was deleted.
  TopicGone: { chatId: Schema.String, topicId: Schema.Number },
  Connection: { state: Connection },
  Folders: { folders: Schema.Array(Folder) },
  // The account's note on someone is another one than was read (aside.ts).
  PersonNote: { user: Schema.String, text: Schema.String },
  Pinned: {
    chatId: Schema.String,
    messageId: Schema.String,
    pinned: Schema.Boolean,
  },
  // Secret media was opened, here or on another device: its timer runs.
  Opened: { chatId: Schema.String, messageId: Schema.String },
  // A download or upload moved: `done` of `total` bytes.
  Progress: {
    fileId: Schema.Number,
    done: Schema.Number,
    total: Schema.Number,
    upload: Schema.Boolean,
    complete: Schema.Boolean,
  },
  Preview: { face: StoredFace },
  Status: { chatId: Schema.String, presence: Presence },
  // Someone's activity in a chat: "typing…", or `Cancel` (activity.ts).
  Activity: ChatActivity.fields,
  // Why the account's chats could not be loaded; '' once they were. `page`:
  // the network's own page where the person has to do something first.
  Trouble: { text: Schema.String, page: Schema.optional(Schema.String) },
  // Where others find the account was learnt, or changed.
  Reach: { reach: Reach },
  // The contacts of the phone the account is on changed.
  Contacts: {},
  // Who has stories changed (stories.ts).
  Stories: {},
  // "Go to the first message": `loaded` of the chat's messages are on this
  // device, of about `total` (0: Telegram did not say); `wait` seconds
  // Telegram asked to wait, 0 when not waiting.
  HistoryProgress: {
    chatId: Schema.String,
    loaded: Schema.Number,
    total: Schema.Number,
    wait: Schema.Number,
  },
  // The background download of every chat: `done` of `total` chats, the
  // one it is on ('' between chats), a flood wait, and whether this pass is
  // through every chat.
  Backfill: BackfillStatus.fields,
})
export type LiveEvent = typeof LiveEvent.Type

/** Names a running self-destruct countdown in the Model. */
export const countdownKey = (chatId: string, messageId: string): string =>
  `${chatId}/${messageId}`

/** Names a downloaded file in the Model: `account:fileId`. */
export const fileKey = (accountId: string, fileId: number): string =>
  `${accountId}:${fileId}`

export const markFor = (title: string): string =>
  title.slice(0, 1).toUpperCase()

export const tintFor = (kind: ChatKind): string => {
  if (kind === 'Group') {
    return 'bg-tg-tint-group'
  }
  if (kind === 'Channel') {
    return 'bg-tg-tint-channel'
  }
  if (kind === 'Saved') {
    return 'bg-tg-tint-saved'
  }
  return 'bg-tg-tint-person'
}

export const kindStatus: Record<ChatKind, string> = {
  Dialog: english('personal chat'),
  Group: english('group'),
  Channel: english('channel'),
  Saved: '',
}

/** "950", "1.2K", "3M": a count where there is little room. */
export const shortCount = (count: number): string => {
  const short = (value: number, unit: string) =>
    `${String(Math.floor(value * 10) / 10)}${unit}`
  return count < 1000
    ? String(count)
    : count < 1_000_000
      ? short(count / 1000, 'K')
      : short(count / 1_000_000, 'M')
}

/** HH:MM in local time for a Unix timestamp, '' when there is none. */
export const clockTime = (unix: number): string => {
  if (!Number.isFinite(unix) || unix <= 0) {
    return ''
  }
  const date = new Date(unix * 1000)
  const hours = date.getHours().toString().padStart(2, '0')
  const minutes = date.getMinutes().toString().padStart(2, '0')
  return `${hours}:${minutes}`
}

const startOfDay = (date: Date): number =>
  new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime()

/** The local day of a Unix timestamp, as a number to compare days by. */
export const dayOf = (unix: number): number => startOfDay(new Date(unix * 1000))

/**
 * When a chat's newest message was, for its row: the time today, the weekday
 * within a week, else the date.
 */
export const rowMoment = (
  face: { readonly time: string; readonly date?: number | undefined },
  now: Date = new Date(),
): string => {
  if (face.date === undefined || face.date <= 0) {
    return face.time
  }
  const date = new Date(face.date * 1000)
  const days = Math.round((startOfDay(now) - startOfDay(date)) / 86_400_000)
  return days <= 0
    ? face.time
    : date.toLocaleDateString(
        locale('en-GB'),
        days < 7
          ? { weekday: 'short' }
          : date.getFullYear() === now.getFullYear()
            ? { day: 'numeric', month: 'short' }
            : { day: '2-digit', month: '2-digit', year: '2-digit' },
      )
}

/** Telegram's day separator: Today, Yesterday, a weekday, or a date. */
export const dayLabel = (unix: number, now: Date = new Date()): string => {
  const date = new Date(unix * 1000)
  const days = Math.round((startOfDay(now) - startOfDay(date)) / 86_400_000)
  if (days === 0) {
    return t('Today')
  }
  if (days === 1) {
    return t('Yesterday')
  }
  if (days > 1 && days < 7) {
    return date.toLocaleDateString(locale('en-US'), { weekday: 'long' })
  }
  return date.toLocaleDateString(locale('en-US'), {
    month: 'long',
    day: 'numeric',
    ...(date.getFullYear() === now.getFullYear() ? {} : { year: 'numeric' }),
  })
}
