/*
 * The shapes of profile photos, stories and posts (stories.ts,
 * storiesView.ts, docs/plans/people.md): what the Model keeps of them, and
 * the messages about them, which `main.ts` and `message.ts` add to their
 * own. A story, a post and a photo carry a message (`ChatLine`), so the
 * media viewer and file loading are the ones messages have.
 */
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'

import { ChatLine, Sender } from './chatFace'

/** Someone, as crates/core's `Person` has them (what stories need). */
export const StoryPerson = Schema.Struct({
  user: Schema.String,
  name: Schema.String,
  username: Schema.optional(Schema.String),
  photo: Schema.optional(Schema.Number),
  mini: Schema.optional(Schema.String),
  chatId: Schema.optional(Schema.String),
  // `me`: this account itself, whose stories are its own.
  relation: Schema.optional(Schema.String),
})
export type StoryPerson = typeof StoryPerson.Type

/** Someone with stories now, on one account. */
export const StoryAuthor = Schema.Struct({
  accountId: Schema.String,
  person: StoryPerson,
  count: Schema.Number,
  // When the newest was posted (Unix seconds).
  newest: Schema.Number,
  // When the last of them goes; without it the network tells once it is gone.
  until: Schema.optional(Schema.Number),
  // When the newest the account saw on another device was posted, where the
  // network says.
  seen: Schema.optional(Schema.Number),
})
export type StoryAuthor = typeof StoryAuthor.Type

/** Whether the stories are the account's own. */
export const isOwn = (author: StoryAuthor): boolean =>
  author.person.relation === 'me'

/**
 * Who saw a story of one's own, and the emoji they gave it, or why the
 * network does not say.
 */
export const StoryViewers = Schema.Struct({
  people: Schema.Array(
    Schema.Struct({ ...Sender.fields, reaction: Schema.String }),
  ),
  refusal: Schema.String,
})
export type StoryViewers = typeof StoryViewers.Type

/** Who a story of one's own can go to (crates/core's `StoryAudience`). */
export const StoryAudience = Schema.Struct({
  choices: Schema.Array(
    Schema.Struct({
      id: Schema.String,
      label: Schema.String,
      picks: Schema.Boolean,
    }),
  ),
  // The account's choice; left out where the network does not tell it.
  chosen: Schema.optional(Schema.String),
  people: Schema.Array(
    Schema.Struct({ id: Schema.String, name: Schema.String }),
  ),
})
export type StoryAudience = typeof StoryAudience.Type

/** A story being written (ownStories.ts). */
export const StoryDraft = Schema.Struct({
  accountId: Schema.String,
  status: Schema.Literals(['Loading', 'Ready', 'Posting']),
  text: Schema.String,
  file: Schema.optional(Schema.instanceOf(File)),
  audience: StoryAudience,
  // The choice's id, '' for none yet, and the people picked with it.
  chosen: Schema.String,
  picked: Schema.Array(Schema.String),
  // Why it could not be put up.
  note: Schema.String,
})
export type StoryDraft = typeof StoryDraft.Type

/** A story, shown. */
export const StoryItem = Schema.Struct({
  line: ChatLine,
  until: Schema.Number,
  canReply: Schema.Boolean,
  canReact: Schema.Boolean,
  link: Schema.String,
  // The emoji it takes, spelled as the network spells them; left out where it
  // takes any.
  reactions: Schema.optional(Schema.Array(Schema.String)),
  // One's own, which can be taken down from here.
  canDelete: Schema.optional(Schema.Boolean),
  viewers: Schema.optional(StoryViewers),
  // The emoji this account gave it.
  reaction: Schema.optional(Schema.String),
})
export type StoryItem = typeof StoryItem.Type

// Offered where the network does not say which emoji it takes.
const USUAL_REACTIONS = ['❤️', '🔥', '👍', '😂']
const QUICK = 4

/** Whether two are one emoji: "❤" and "❤️" (with U+FE0F) are. */
export const sameEmoji = (one: string | undefined, other: string): boolean =>
  one?.replaceAll('\u{fe0f}', '') === other.replaceAll('\u{fe0f}', '')

/**
 * The reactions under a story, and all of them where there are more. The
 * usual ones come first, as far as the network takes them; the one given is
 * always there, to be seen and taken back.
 */
export const storyReactions = (
  story: StoryItem,
): {
  readonly quick: ReadonlyArray<string>
  readonly every: ReadonlyArray<string>
} => {
  const taken = story.reactions ?? USUAL_REACTIONS
  const given = story.reaction
  const every =
    given === undefined || taken.some(emoji => sameEmoji(given, emoji))
      ? taken
      : [...taken, given]
  const usual = USUAL_REACTIONS.flatMap(
    emoji => every.find(one => sameEmoji(one, emoji)) ?? [],
  )
  const quick = [...new Set([...usual, ...every])].slice(0, QUICK)
  const own = every.find(emoji => sameEmoji(given, emoji))
  return {
    quick:
      own === undefined || quick.includes(own)
        ? quick
        : [...quick.slice(0, QUICK - 1), own],
    every,
  }
}

/** Whose stories the viewer goes through: an account's author. */
export const StoryPlace = Schema.Struct({
  accountId: Schema.String,
  user: Schema.String,
})
export type StoryPlace = typeof StoryPlace.Type

/** The full-screen story viewer. */
export const StoryViewer = Schema.Struct({
  // The authors in the row's order, and which one is shown.
  order: Schema.Array(StoryPlace),
  at: Schema.Number,
  // Whose they are, for someone who is not among the authors: opened from
  // their profile.
  person: Schema.optional(StoryPerson),
  status: Schema.Literals(['Loading', 'Loaded', 'Failed']),
  stories: Schema.Array(StoryItem),
  index: Schema.Number,
  // Held down, or typing a reply: the story stays.
  paused: Schema.Boolean,
  // Each move starts a timer of this number; an older one's end is
  // ignored.
  timer: Schema.Number,
  reply: Schema.String,
  sending: Schema.Boolean,
  // The reaction on its way, shown already, and the one to go back to if it
  // is refused. Its story waits for the answer.
  reacting: Schema.optional(
    Schema.Struct({
      storyId: Schema.String,
      before: Schema.optional(Schema.String),
    }),
  ),
  // All the reactions are open; the story waits.
  picking: Schema.optional(Schema.Boolean),
  // What the viewer says: sent, or why it could not.
  note: Schema.String,
})
export type StoryViewer = typeof StoryViewer.Type

/** A post: its messages (an album's several), and its link. */
export const PostItem = Schema.Struct({
  lines: Schema.Array(ChatLine),
  link: Schema.String,
})
export type PostItem = typeof PostItem.Type

/** The Posts tab of the open profile. */
export const PostsState = Schema.Struct({
  chatId: Schema.String,
  posts: Schema.Array(PostItem),
  status: Schema.Literals(['Loading', 'Loaded', 'Failed']),
})
export type PostsState = typeof PostsState.Type

/** The stories the open profile lists (storyPlaces.ts). */
export const ShownStories = Schema.Struct({
  author: StoryAuthor,
  stories: Schema.Array(StoryItem),
})
export type ShownStories = typeof ShownStories.Type

/**
 * Messages the media viewer steps through that are no chat's: someone's
 * profile photos, or a post's photos and videos. `link` is what "Send to
 * chat" shares; `chatId` the chat they were opened from.
 */
export const Gallery = Schema.Struct({
  chatId: Schema.String,
  title: Schema.String,
  items: Schema.Array(ChatLine),
  link: Schema.optional(Schema.String),
})
export type Gallery = typeof Gallery.Type

/** Everything of stories, posts and photos the Model keeps. */
export const StoriesState = Schema.Struct({
  // The accounts whose authors were asked for.
  asked: Schema.Array(Schema.String),
  // Every account's authors, merged, the newest first.
  authors: Schema.Array(StoryAuthor),
  // What this device watched: by `account|user`, the newest story's date.
  // Local only: no network is told.
  seen: Schema.Record(Schema.String, Schema.Number),
  viewer: Schema.Option(StoryViewer),
  // The story being written.
  draft: Schema.Option(StoryDraft),
  gallery: Schema.Option(Gallery),
  posts: Schema.Option(PostsState),
  shown: Schema.Option(ShownStories),
  // A profile's photos on their way, by chat.
  photosFor: Schema.Option(Schema.String),
})
export type StoriesState = typeof StoriesState.Type

export const SEEN_STORIES_KEY = 'crm-chat.seen-stories'

const decodeSeen = Schema.decodeUnknownOption(
  Schema.fromJsonString(Schema.Record(Schema.String, Schema.Number)),
)

/** What this device watched, as it keeps it. */
export const storedSeen = (): Record<string, number> => {
  try {
    return Option.getOrElse(
      decodeSeen(localStorage.getItem(SEEN_STORIES_KEY) ?? ''),
      () => ({}),
    )
  } catch {
    return {}
  }
}

export const initialStories = (
  seen: Record<string, number> = {},
): StoriesState => ({
  asked: [],
  authors: [],
  seen,
  viewer: Option.none(),
  draft: Option.none(),
  gallery: Option.none(),
  posts: Option.none(),
  shown: Option.none(),
  photosFor: Option.none(),
})

export const seenKey = (accountId: string, user: string): string =>
  `${accountId}|${user}`

/**
 * Whether an author's stories were watched up to the newest: here, or on
 * another of the account's devices, where the network says so.
 */
export const watched = (stories: StoriesState, author: StoryAuthor): boolean =>
  Math.max(
    stories.seen[seenKey(author.accountId, author.person.user)] ?? 0,
    author.seen ?? 0,
  ) >= author.newest

/** When the next author's last story goes (Unix seconds), if it is known. */
export const nextEnd = (
  authors: ReadonlyArray<StoryAuthor>,
): number | undefined => {
  const ends = authors.flatMap(({ until = 0 }) => (until > 0 ? [until] : []))
  return ends.length === 0 ? undefined : Math.min(...ends)
}

/**
 * One account's authors put among the others': its earlier ones out, one's
 * own before the rest, the newest first, unwatched before watched (as
 * Telegram's row).
 */
export const mergeAuthors = (
  stories: StoriesState,
  accountId: string,
  fresh: ReadonlyArray<StoryAuthor>,
): ReadonlyArray<StoryAuthor> =>
  [
    ...stories.authors.filter(author => author.accountId !== accountId),
    ...fresh,
  ].sort(
    (one: StoryAuthor, other: StoryAuthor) =>
      Number(isOwn(other)) - Number(isOwn(one)) ||
      Number(watched(stories, one)) - Number(watched(stories, other)) ||
      other.newest - one.newest,
  )

/** The story messages, which `message.ts` adds to its own. */
export const storyMessages = {
  LoadedStoryAuthors: {
    accountId: Schema.String,
    authors: Schema.Array(StoryAuthor),
  },
  FailedStoryAuthors: { accountId: Schema.String },
  // The last story of someone is over, at `now` (Unix seconds).
  EndedStories: { now: Schema.Number },
  // A ring round someone's picture, or one's own in the menu: theirs alone.
  ClickedStoriesOf: { accountId: Schema.String, user: Schema.String },
  // The strip in a profile.
  LoadedProfileStories: {
    accountId: Schema.String,
    user: Schema.String,
    stories: Schema.Array(StoryItem),
  },
  ClickedProfileStory: { index: Schema.Number },
  ToggledStoryBar: {},
  ClickedStoryAuthor: { accountId: Schema.String, user: Schema.String },
  LoadedStories: {
    accountId: Schema.String,
    user: Schema.String,
    stories: Schema.Array(StoryItem),
  },
  FailedStories: {
    accountId: Schema.String,
    user: Schema.String,
    error: Schema.String,
  },
  // A tap on the story's left or right, or its buttons.
  SteppedStory: { step: Schema.Number },
  // To the previous or next person's stories (a swipe, or the buttons).
  SteppedStoryPerson: { step: Schema.Number },
  HeldStory: { held: Schema.Boolean },
  EndedStoryTime: { timer: Schema.Number },
  ClosedStories: {},
  UpdatedStoryReply: { value: Schema.String },
  SubmittedStoryReply: {},
  SentStoryReply: { user: Schema.String },
  FailedStoryReply: { error: Schema.String },
  ClickedStoryReaction: { emoji: Schema.String },
  ReactedToStory: {
    user: Schema.String,
    storyId: Schema.String,
    emoji: Schema.String,
  },
  FailedStoryReaction: { storyId: Schema.String, error: Schema.String },
  ToggledStoryReactions: {},
  // A story of one's own: who saw it, and taking it down.
  LoadedStoryViewers: { storyId: Schema.String, viewers: StoryViewers },
  ClickedDeleteStory: {},
  DeletedStory: { accountId: Schema.String, storyId: Schema.String },
  FailedStoryDeletion: { error: Schema.String },
  // Putting one up (ownStories.ts).
  ClickedAddStory: {},
  ChangedStoryAccount: { accountId: Schema.String },
  LoadedStoryAudience: { accountId: Schema.String, audience: StoryAudience },
  UpdatedStoryText: { value: Schema.String },
  ChoseStoryFile: { files: Schema.Array(Schema.instanceOf(File)) },
  RemovedStoryFile: {},
  ChoseStoryAudience: { id: Schema.String },
  ToggledStoryPerson: { user: Schema.String },
  SubmittedStory: {},
  PostedStory: { accountId: Schema.String },
  FailedStoryDraft: { accountId: Schema.String, error: Schema.String },
  ClosedStoryDraft: {},
  // The profile's photo: its photos, large.
  ClickedProfilePhotos: {},
  LoadedProfilePhotos: {
    chatId: Schema.String,
    title: Schema.String,
    lines: Schema.Array(ChatLine),
  },
  FailedProfilePhotos: { chatId: Schema.String, error: Schema.String },
  LoadedPosts: { chatId: Schema.String, posts: Schema.Array(PostItem) },
  FailedPosts: { chatId: Schema.String },
  ClickedPost: { index: Schema.Number },
  // "Send to chat" in the viewer: the gallery's link, through the forward
  // picker.
  ClickedSendLink: {},
}
