/**
 * Profile photos, stories and posts (docs/plans/people.md): the client's
 * calls, the Commands, and the handlers `main.ts` spreads into its update.
 * Schemas are in `storySchema.ts`, the views in `storiesView.ts`.
 *
 * Stories are always seen unseen: nothing here tells a network that this
 * account watched one. What was watched is this device's own
 * (`StoriesState.seen`, in localStorage), to grey the circle. A reply or a
 * reaction does tell, and only the person's tap sends one.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import * as Struct from 'effect/Struct'
import { Command, type Component, Subscription } from 'effect/ui'

import { accountsWith } from './accountManager'
import { plainForward } from './across'
import { type ChatLine, Sender, fileKey } from './chatFace'
import { contactNameOf, nameOfSender } from './contactBook'
import type { Model } from './main'
import { Message } from './message'
import { accountOfChat, can } from './networks'
import {
  type Gallery,
  PostItem,
  SEEN_STORIES_KEY,
  StoryAuthor,
  StoryItem,
  StoryPerson,
  type StoryPlace,
  type StoryViewer,
  mergeAuthors,
  nextEnd,
  sameEmoji,
  seenKey,
} from './storySchema'
import { TdMessage, accountCall, desktopFailure, lineFrom } from './telegram'
import { isPageKey, pageKey } from './who'
import { t, told } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

/** What the handlers need of main.ts. */
export type StorySteps = {
  // Opens the media viewer on a gallery's message.
  readonly viewGallery: (step: Step, chatId: string, messageId: string) => Step
  readonly loadFiles: (
    step: Step,
    accountId: string,
    wanted: ReadonlyArray<{ readonly fileId: number; readonly mime: string }>,
  ) => Step
}

// How long a photo or text story stays before the next.
export const STORY_MS = 5_000

// The client's calls.

const read = <A>(
  decode: (value: unknown) => Option.Option<A>,
  value: unknown,
): A =>
  Option.getOrThrowWith(
    decode(value),
    () => new Error(t('The network answered something the page cannot read.')),
  )

const AuthorWire = Schema.Struct({
  person: StoryPerson,
  count: Schema.Number,
  newest: Schema.Number,
  until: Schema.optional(Schema.Number),
  seen: Schema.optional(Schema.Number),
})

/** Everyone the account sees stories of, the newest first. */
export const storyAuthors = async (
  accountId: string,
): Promise<ReadonlyArray<StoryAuthor>> =>
  read(
    Schema.decodeUnknownOption(Schema.Array(AuthorWire)),
    await accountCall(accountId, 'story_authors'),
  ).map(author => ({ accountId, ...author }))

const StoryWire = Schema.Struct({
  message: TdMessage,
  until: Schema.Number,
  canReply: Schema.Boolean,
  canReact: Schema.Boolean,
  link: Schema.optional(Schema.String),
  reactions: Schema.optional(Schema.Array(Schema.String)),
  canDelete: Schema.optional(Schema.Boolean),
})

/** Someone's stories, oldest first. Nobody is told. */
export const storiesOf = async (
  accountId: string,
  user: string,
): Promise<ReadonlyArray<StoryItem>> =>
  read(
    Schema.decodeUnknownOption(Schema.Array(StoryWire)),
    await accountCall(accountId, 'stories', { user }),
  ).map(story => {
    const line = lineFrom(story.message)
    const given = line.reactions?.find(
      // A custom emoji has no text to show it by here.
      reaction => reaction.chosen && reaction.emoji !== '',
    )?.emoji
    return {
      line,
      until: story.until,
      canReply: story.canReply,
      canReact: story.canReact,
      link: story.link ?? '',
      ...(story.reactions === undefined || story.reactions.length === 0
        ? {}
        : { reactions: story.reactions }),
      ...(story.canDelete === undefined ? {} : { canDelete: story.canDelete }),
      ...(given === undefined ? {} : { reaction: given }),
    }
  })

const SeenBy = Schema.Struct({
  people: Schema.Array(
    Schema.Struct({ who: Sender, reaction: Schema.optional(Schema.String) }),
  ),
  refusal: Schema.optional(Schema.String),
})

/** Who a private chat is with, where the network says (`people`). */
const personUser = async (
  accountId: string,
  chatId: string,
): Promise<string | undefined> => {
  const value = await accountCall(accountId, 'person_of_chat', { chatId })
  return value === null || value === undefined
    ? undefined
    : read(
        Schema.decodeUnknownOption(Schema.Struct({ user: Schema.String })),
        value,
      ).user
}

/**
 * The user a chat is with: the network's answer, or else the one the
 * stories row knows by that chat.
 */
const userOfChat = async (
  accountId: string,
  chatId: string,
  known: string | undefined,
): Promise<string | undefined> =>
  // Someone's page is asked for them, not for a chat (who.ts).
  isPageKey(chatId)
    ? known
    : personUser(accountId, chatId).then(
        user => user ?? known,
        () => known,
      )

const PhotoPage = Schema.Struct({ photos: Schema.Array(TdMessage) })

/** A chat's profile photos: the person's in a private chat. */
export const photosOf = async (
  accountId: string,
  chatId: string,
  dialog: boolean,
  known: string | undefined,
): Promise<ReadonlyArray<ChatLine>> => {
  const user = dialog ? await userOfChat(accountId, chatId, known) : undefined
  const page = read(
    Schema.decodeUnknownOption(PhotoPage),
    user === undefined
      ? await accountCall(accountId, 'chat_photos', { chatId })
      : await accountCall(accountId, 'profile_photos', { user }),
  )
  return page.photos.map(lineFrom)
}

const PostPage = Schema.Struct({
  posts: Schema.Array(
    Schema.Struct({
      messages: Schema.Array(TdMessage),
      link: Schema.optional(Schema.String),
    }),
  ),
})

/** The posts on the profile of whom a private chat is with. */
export const postsOf = async (
  accountId: string,
  chatId: string,
  known: string | undefined,
): Promise<ReadonlyArray<PostItem>> => {
  const user = await userOfChat(accountId, chatId, known)
  if (user === undefined) {
    throw new Error(t('The network does not say who this chat is with.'))
  }
  return read(
    Schema.decodeUnknownOption(PostPage),
    await accountCall(accountId, 'posts', { user }),
  ).posts.map(post => ({
    lines: post.messages.map(lineFrom),
    link: post.link ?? '',
  }))
}

// Commands.

export const LoadStoryAuthors = Command.make(
  'LoadStoryAuthors',
  { args: { accountId: Schema.String } },
  ({ accountId }) =>
    Effect.tryPromise(() => storyAuthors(accountId)).pipe(
      Effect.match({
        onSuccess: authors =>
          Message.LoadedStoryAuthors({ accountId, authors }),
        onFailure: () => Message.FailedStoryAuthors({ accountId }),
      }),
    ),
)

// Stories that come one after another are asked for once.
const NEWS_PAUSE = '1 second'

/** Asks again who has stories, once the news of them pause. */
export const ReloadStoryAuthors = Command.make(
  'ReloadStoryAuthors',
  {
    args: { accountId: Schema.String },
    mode: 'switch',
    group: ['accountId'],
  },
  ({ accountId }) =>
    Effect.sleep(NEWS_PAUSE).pipe(
      Effect.andThen(Effect.tryPromise(() => storyAuthors(accountId))),
      Effect.match({
        onSuccess: authors =>
          Message.LoadedStoryAuthors({ accountId, authors }),
        onFailure: () => Message.FailedStoryAuthors({ accountId }),
      }),
    ),
)

export const LoadStories = Command.make(
  'LoadStories',
  { args: { accountId: Schema.String, user: Schema.String } },
  ({ accountId, user }) =>
    Effect.tryPromise(() => storiesOf(accountId, user)).pipe(
      Effect.match({
        onSuccess: stories =>
          Message.LoadedStories({ accountId, user, stories }),
        onFailure: error =>
          Message.FailedStories({
            accountId,
            user,
            error: desktopFailure(error.cause),
          }),
      }),
    ),
)

/** A story's time: its end says to go on, unless a newer one started. */
export const StoryTimer = Command.make(
  'StoryTimer',
  {
    args: { timer: Schema.Number, ms: Schema.Number },
    // A new story's time takes the place of the last one's.
    mode: 'switch',
  },
  ({ timer, ms }) =>
    Effect.sleep(ms).pipe(Effect.as(Message.EndedStoryTime({ timer }))),
)

export const ReplyToStory = Command.make(
  'ReplyToStory',
  {
    args: {
      accountId: Schema.String,
      user: Schema.String,
      story: Schema.String,
      text: Schema.String,
    },
  },
  ({ accountId, user, story, text }) =>
    Effect.tryPromise(() =>
      accountCall(accountId, 'reply_to_story', { user, story, text }),
    ).pipe(
      Effect.match({
        onSuccess: () => Message.SentStoryReply({ user }),
        onFailure: error =>
          Message.FailedStoryReply({ error: desktopFailure(error.cause) }),
      }),
    ),
)

export const ReactToStory = Command.make(
  'ReactToStory',
  {
    args: {
      accountId: Schema.String,
      user: Schema.String,
      story: Schema.String,
      emoji: Schema.String,
    },
  },
  ({ accountId, user, story, emoji }) =>
    Effect.tryPromise(() =>
      accountCall(accountId, 'react_to_story', { user, story, emoji }),
    ).pipe(
      Effect.match({
        onSuccess: () =>
          Message.ReactedToStory({ user, storyId: story, emoji }),
        onFailure: error =>
          Message.FailedStoryReaction({
            storyId: story,
            error: desktopFailure(error.cause),
          }),
      }),
    ),
)

/** Who saw a story of one's own; what fails is said in its place. */
export const LoadStoryViewers = Command.make(
  'LoadStoryViewers',
  { args: { accountId: Schema.String, story: Schema.String } },
  ({ accountId, story }) =>
    Effect.tryPromise(async () =>
      read(
        Schema.decodeUnknownOption(SeenBy),
        await accountCall(accountId, 'story_viewers', { story }),
      ),
    ).pipe(
      Effect.match({
        onSuccess: ({ people, refusal }) => ({
          people: people.map(({ who, reaction }) => ({
            ...who,
            reaction: reaction ?? '',
          })),
          refusal: told(refusal ?? ''),
        }),
        onFailure: error => ({
          people: [],
          refusal: desktopFailure(error.cause),
        }),
      }),
      Effect.map(viewers =>
        Message.LoadedStoryViewers({ storyId: story, viewers }),
      ),
    ),
)

export const DeleteStory = Command.make(
  'DeleteStory',
  { args: { accountId: Schema.String, story: Schema.String } },
  ({ accountId, story }) =>
    Effect.tryPromise(() =>
      accountCall(accountId, 'delete_story', { story }),
    ).pipe(
      Effect.match({
        onSuccess: () => Message.DeletedStory({ accountId, storyId: story }),
        onFailure: error =>
          Message.FailedStoryDeletion({ error: desktopFailure(error.cause) }),
      }),
    ),
)

/** Keeps what this device watched in localStorage. */
export const StoreSeenStories = Command.make(
  'StoreSeenStories',
  { args: { json: Schema.String } },
  ({ json }) =>
    Effect.sync(() => {
      try {
        localStorage.setItem(SEEN_STORIES_KEY, json)
      } catch {
        // Still grey in this tab when storage is blocked.
      }
      return Message.CompletedQuietly()
    }),
)

export const LoadProfilePhotos = Command.make(
  'LoadProfilePhotos',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      title: Schema.String,
      dialog: Schema.Boolean,
      known: Schema.optional(Schema.String),
    },
  },
  ({ accountId, chatId, title, dialog, known }) =>
    Effect.tryPromise(() => photosOf(accountId, chatId, dialog, known)).pipe(
      Effect.match({
        onSuccess: lines =>
          Message.LoadedProfilePhotos({ chatId, title, lines }),
        onFailure: error =>
          Message.FailedProfilePhotos({
            chatId,
            error: desktopFailure(error.cause),
          }),
      }),
    ),
)

export const LoadPosts = Command.make(
  'LoadPosts',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      known: Schema.optional(Schema.String),
    },
  },
  ({ accountId, chatId, known }) =>
    Effect.tryPromise(() => postsOf(accountId, chatId, known)).pipe(
      Effect.match({
        onSuccess: posts => Message.LoadedPosts({ chatId, posts }),
        onFailure: () => Message.FailedPosts({ chatId }),
      }),
    ),
)

// Rules.

export const evolveStories = (
  $: Step,
  change: (stories: Model['stories']) => Model['stories'],
): Step => $.evolve({ stories: change })

const evolveViewer = (
  $: Step,
  change: (viewer: StoryViewer) => StoryViewer,
): Step =>
  evolveStories($, stories => ({
    ...stories,
    viewer: Option.map(stories.viewer, change),
  }))

/** The user the stories row knows a chat by. */
const knownUser = (model: Model, chatId: string): string | undefined =>
  model.stories.authors.find(author => author.person.chatId === chatId)?.person
    .user

/** Asks each account with stories that was not asked yet for its row. */
export const startStories = (step: Step): Step => {
  const { model } = step
  const fresh = model.fixturePreview
    ? []
    : accountsWith(model, 'stories')
        .map(account => account.id)
        .filter(id => !model.stories.asked.includes(id))
  return fresh.length === 0
    ? step
    : evolveStories(step, stories => ({
        ...stories,
        asked: [...stories.asked, ...fresh],
      })).run(...fresh.map(accountId => LoadStoryAuthors.make({ accountId })))
}

/** Who has stories changed on an account: asked again, if it was asked. */
export const storiesChanged = (step: Step, accountId: string): Step =>
  step.model.stories.asked.includes(accountId)
    ? step.run(ReloadStoryAuthors.make({ accountId }))
    : step

// A sleeping computer's timers stand still: the clock is looked at this
// often.
const LONGEST_WAIT = 60_000

/** Waits for the next author's last story to be over. */
export const storyEndSubscriptions = (model: Model) => {
  const end = nextEnd(model.stories.authors)
  return end === undefined || model.fixturePreview
    ? []
    : [
        Subscription.make('story-end', end, until =>
          Stream.fromEffect(
            Effect.gen(function* () {
              for (;;) {
                const left = until * 1000 - Date.now()
                if (left <= 0) {
                  return Message.EndedStories({
                    now: Math.floor(Date.now() / 1000),
                  })
                }
                yield* Effect.sleep(Math.min(left, LONGEST_WAIT))
              }
            }),
          ),
        ),
      ]
}

/** Loads the Posts tab of a chat's profile, or of a person's page. */
export const loadPosts = (step: Step, chatId: string, user?: string): Step => {
  const { model } = step
  const next = evolveStories(step, stories => ({
    ...stories,
    posts: Option.some({ chatId, posts: [], status: 'Loading' as const }),
  }))
  const account = accountOfChat(model.accounts, chatId)
  if (model.fixturePreview || account === undefined) {
    return next
  }
  const known = user ?? knownUser(model, chatId)
  return next.run(
    LoadPosts.make({
      accountId: account.id,
      chatId,
      ...(known === undefined ? {} : { known }),
    }),
  )
}

const current = (viewer: StoryViewer): StoryPlace | undefined =>
  viewer.order[viewer.at]

/** Whether the viewer's story stays though its time is over. */
const waits = (viewer: StoryViewer): boolean =>
  viewer.paused ||
  viewer.picking === true ||
  (viewer.reacting !== undefined &&
    viewer.reacting.storyId === viewer.stories[viewer.index]?.line.id)

/** Lets the story go on, its time anew, unless something else holds it. */
const goOn = ($: Step, steps: StorySteps): Step => {
  const viewer = Option.getOrUndefined($.model.stories.viewer)
  return viewer === undefined || waits(viewer) ? $ : show($, steps)
}

/** Shows this account's reaction on a story, wherever the story is kept. */
const withReaction = (
  $: Step,
  storyId: string,
  emoji: string | undefined,
): Step => {
  const put = (stories: ReadonlyArray<StoryItem>) =>
    stories.map(story =>
      story.line.id !== storyId
        ? story
        : emoji === undefined || emoji === ''
          ? Struct.omit(story, ['reaction'])
          : { ...story, reaction: emoji },
    )
  return evolveStories($, stories => ({
    ...stories,
    viewer: Option.map(stories.viewer, viewer => ({
      ...viewer,
      stories: put(viewer.stories),
    })),
    shown: Option.map(stories.shown, shown => ({
      ...shown,
      stories: put(shown.stories),
    })),
  }))
}

/** The answer to the reaction on its way came. */
const answered = ($: Step, storyId: string): Step =>
  evolveViewer($, viewer =>
    viewer.reacting?.storyId === storyId
      ? Struct.omit(viewer, ['reacting'])
      : viewer,
  )

/** The files a line shows: a photo's own, a video's and its still. */
const filesOf = (lines: ReadonlyArray<ChatLine>) =>
  lines.flatMap(line => {
    const media = line.media
    if (media === undefined) {
      return []
    }
    return [
      {
        fileId: media.fileId,
        mime: media.kind === 'photo' ? 'image/jpeg' : media.mime,
      },
      ...(media.thumbFileId === undefined
        ? []
        : [{ fileId: media.thumbFileId, mime: 'image/jpeg' }]),
    ]
  })

/** Whether the story shown is a photo that is not here: its time waits, for
 *  it to come or for a tap to load it again. */
const isLate = (model: Model): boolean => {
  const viewer = Option.getOrUndefined(model.stories.viewer)
  const place = viewer === undefined ? undefined : current(viewer)
  const media = viewer?.stories[viewer.index]?.line.media
  if (place === undefined || media?.kind !== 'photo') {
    return false
  }
  const url = model.files[fileKey(place.accountId, media.fileId)]
  return url === '' || url === 'failed'
}

/**
 * Shows the viewer's story: noted as watched on this device (only), its
 * file loading, its time running.
 */
export const show = ($: Step, steps: StorySteps): Step => {
  const viewer = Option.getOrUndefined($.model.stories.viewer)
  const place = viewer === undefined ? undefined : current(viewer)
  const story = viewer?.stories[viewer.index]
  if (viewer === undefined || place === undefined || story === undefined) {
    return $
  }
  const key = seenKey(place.accountId, place.user)
  const date = story.line.date ?? 0
  const seen = { ...$.model.stories.seen }
  const marked = (seen[key] ?? 0) < date
  if (marked) {
    seen[key] = date
  }
  const timer = viewer.timer + 1
  const media = story.line.media
  const ms =
    media?.kind === 'video' && media.duration > 0
      ? media.duration * 1000
      : STORY_MS
  const next = evolveStories($, stories => ({
    ...stories,
    seen,
    viewer: Option.some({ ...viewer, timer, note: '' }),
  }))
  const photo =
    viewer.person?.photo ??
    $.model.stories.authors.find(
      ({ accountId, person }) =>
        accountId === place.accountId && person.user === place.user,
    )?.person.photo
  return steps
    .loadFiles(next, place.accountId, [
      ...filesOf([story.line]),
      ...(photo === undefined ? [] : [{ fileId: photo, mime: 'image/jpeg' }]),
    ])
    .run(
      ...(viewer.paused ? [] : [StoryTimer.make({ timer, ms })]),
      ...(story.line.mine && story.line.id !== undefined
        ? [
            LoadStoryViewers.make({
              accountId: place.accountId,
              story: story.line.id,
            }),
          ]
        : []),
      ...(marked
        ? [StoreSeenStories.make({ json: JSON.stringify(seen) })]
        : []),
    )
}

/** Opens the viewer on the `at`-th author of `order`. */
export const openAt = (
  $: Step,
  order: ReadonlyArray<StoryPlace>,
  at: number,
  timer: number,
): Step => {
  const place = order[at]
  if (place === undefined) {
    return close($)
  }
  return evolveStories($, stories => ({
    ...stories,
    viewer: Option.some({
      order,
      at,
      status: 'Loading' as const,
      stories: [],
      index: 0,
      paused: false,
      timer,
      reply: '',
      sending: false,
      note: '',
    }),
  })).run(LoadStories.make({ accountId: place.accountId, user: place.user }))
}

/** Closes the viewer; the row puts what was watched after the rest. */
const close = ($: Step): Step =>
  evolveStories($, stories => ({
    ...stories,
    viewer: Option.none(),
    // The same accounts again: only sorted anew.
    authors: mergeAuthors(stories, '', []),
  }))

/** On by `step` stories: past the last, the next person's. */
const stepStory = ($: Step, step: number, steps: StorySteps): Step => {
  const viewer = Option.getOrUndefined($.model.stories.viewer)
  if (viewer === undefined) {
    return $
  }
  const index = viewer.index + step
  if (viewer.status !== 'Loaded' || index >= viewer.stories.length) {
    return openAt($, viewer.order, viewer.at + 1, viewer.timer + 1)
  }
  if (index < 0) {
    return viewer.at === 0
      ? show(
          evolveViewer($, current => ({ ...current, index: 0 })),
          steps,
        )
      : openAt($, viewer.order, viewer.at - 1, viewer.timer + 1)
  }
  return show(
    evolveViewer($, current => ({
      ...current,
      index,
      reply: '',
      picking: false,
    })),
    steps,
  )
}

/** The handlers of the story messages, spread into main.ts's update. */
export const storyUpdates = (steps: StorySteps) => ({
  LoadedStoryAuthors: (
    $: Step,
    { accountId, authors }: Of<'LoadedStoryAuthors'>,
  ): Step =>
    steps.loadFiles(
      evolveStories($, stories => ({
        ...stories,
        authors: mergeAuthors(stories, accountId, authors),
      })),
      accountId,
      // A ring is round the chat's own picture; only the bar shows theirs.
      authors.flatMap(author =>
        $.model.settings.storyBar !== true || author.person.photo === undefined
          ? []
          : [{ fileId: author.person.photo, mime: 'image/jpeg' }],
      ),
    ),
  // The row stays as it was; it is asked again at the next start, or when
  // stories change.
  FailedStoryAuthors: ($: Step): Step => $,
  EndedStories: ($: Step, { now }: Of<'EndedStories'>): Step =>
    evolveStories($, stories => ({
      ...stories,
      authors: stories.authors.filter(
        ({ until = 0 }) => until === 0 || until > now,
      ),
    })),
  ClickedStoryAuthor: (
    $: Step,
    { accountId, user }: Of<'ClickedStoryAuthor'>,
  ): Step => {
    const order = $.model.stories.authors.map(author => ({
      accountId: author.accountId,
      user: author.person.user,
    }))
    const at = order.findIndex(
      place => place.accountId === accountId && place.user === user,
    )
    const timer = Option.match($.model.stories.viewer, {
      onNone: () => 0,
      onSome: viewer => viewer.timer + 1,
    })
    return at < 0 ? $ : openAt($, order, at, timer)
  },
  LoadedStories: (
    $: Step,
    { accountId, user, stories }: Of<'LoadedStories'>,
  ): Step => {
    const viewer = Option.getOrUndefined($.model.stories.viewer)
    const place = viewer === undefined ? undefined : current(viewer)
    if (place?.accountId !== accountId || place.user !== user) {
      return $
    }
    if (stories.length === 0) {
      // Over since the authors were asked for: no ring any more.
      const over = evolveStories($, state => ({
        ...state,
        authors: state.authors.filter(
          author =>
            author.accountId !== accountId || author.person.user !== user,
        ),
      }))
      return viewer?.order.length === 1
        ? close(over).evolve({ notice: t('These stories are over.') })
        : stepStory(over, 1, steps)
    }
    // From the first one not watched here, as Telegram's.
    const seen = $.model.stories.seen[seenKey(accountId, user)] ?? 0
    const first = stories.findIndex(story => (story.line.date ?? 0) > seen)
    return show(
      evolveViewer($, viewer => ({
        ...viewer,
        status: 'Loaded' as const,
        stories,
        index: first < 0 ? 0 : first,
      })),
      steps,
    )
  },
  FailedStories: ($: Step, { error }: Of<'FailedStories'>): Step =>
    evolveViewer($, viewer => ({
      ...viewer,
      status: 'Failed' as const,
      note: error,
    })),
  SteppedStory: ($: Step, { step }: Of<'SteppedStory'>): Step =>
    stepStory($, step, steps),
  SteppedStoryPerson: ($: Step, { step }: Of<'SteppedStoryPerson'>): Step =>
    Option.match($.model.stories.viewer, {
      onNone: () => $,
      onSome: viewer =>
        viewer.at + step < 0
          ? $
          : openAt($, viewer.order, viewer.at + step, viewer.timer + 1),
    }),
  HeldStory: ($: Step, { held }: Of<'HeldStory'>): Step => {
    const viewer = Option.getOrUndefined($.model.stories.viewer)
    if (viewer === undefined || viewer.paused === held) {
      return $
    }
    const next = evolveViewer($, current => ({ ...current, paused: held }))
    // Let go, the story's time starts again.
    return held || viewer.reply !== '' ? next : show(next, steps)
  },
  EndedStoryTime: ($: Step, { timer }: Of<'EndedStoryTime'>): Step =>
    Option.match($.model.stories.viewer, {
      onNone: () => $,
      onSome: viewer =>
        viewer.timer !== timer || waits(viewer) || viewer.status !== 'Loaded'
          ? $
          : isLate($.model)
            ? show($, steps)
            : stepStory($, 1, steps),
    }),
  ClosedStories: ($: Step): Step => close($),
  UpdatedStoryReply: ($: Step, { value }: Of<'UpdatedStoryReply'>): Step => {
    const viewer = Option.getOrUndefined($.model.stories.viewer)
    if (viewer === undefined) {
      return $
    }
    // Typing holds the story; an emptied box lets it go on.
    const next = evolveViewer($, current => ({
      ...current,
      reply: value,
      paused: value !== '',
    }))
    return value === '' && viewer.paused ? show(next, steps) : next
  },
  SubmittedStoryReply: ($: Step): Step => {
    const viewer = Option.getOrUndefined($.model.stories.viewer)
    const place = viewer === undefined ? undefined : current(viewer)
    const story = viewer?.stories[viewer.index]
    const text = viewer?.reply.trim() ?? ''
    if (
      viewer === undefined ||
      place === undefined ||
      story?.line.id === undefined ||
      text === '' ||
      viewer.sending
    ) {
      return $
    }
    return evolveViewer($, current => ({ ...current, sending: true })).run(
      ReplyToStory.make({ ...place, story: story.line.id, text }),
    )
  },
  SentStoryReply: ($: Step): Step =>
    show(
      evolveViewer($, viewer => ({
        ...viewer,
        reply: '',
        sending: false,
        paused: false,
      })),
      steps,
    ).pipe(step =>
      evolveViewer(step, viewer => ({ ...viewer, note: t('Reply sent') })),
    ),
  FailedStoryReply: ($: Step, { error }: Of<'FailedStoryReply'>): Step =>
    evolveViewer($, viewer => ({ ...viewer, sending: false, note: error })),
  ClickedStoryReaction: (
    $: Step,
    { emoji }: Of<'ClickedStoryReaction'>,
  ): Step => {
    const viewer = Option.getOrUndefined($.model.stories.viewer)
    const place = viewer === undefined ? undefined : current(viewer)
    const story = viewer?.stories[viewer.index]
    const network = $.model.accounts.find(
      account => account.id === place?.accountId,
    )?.network
    if (
      place === undefined ||
      story?.line.id === undefined ||
      network === undefined ||
      // One at a time: the answers would not say which came last.
      viewer?.reacting !== undefined
    ) {
      return $
    }
    const again = sameEmoji(story.reaction, emoji)
    if (again && !can(network, 'undoStoryReaction', $.model.reportedFeatures)) {
      return $
    }
    // The same one again takes it back.
    const given = again ? '' : emoji
    const storyId = story.line.id
    // Shown at once; the story waits for the answer.
    return withReaction(
      evolveViewer($, open => ({
        ...open,
        note: '',
        picking: false,
        reacting: {
          storyId,
          ...(story.reaction === undefined ? {} : { before: story.reaction }),
        },
      })),
      storyId,
      given,
    ).run(ReactToStory.make({ ...place, story: storyId, emoji: given }))
  },
  ReactedToStory: ($: Step, { storyId, emoji }: Of<'ReactedToStory'>): Step => {
    const viewer = Option.getOrUndefined($.model.stories.viewer)
    const next = answered(withReaction($, storyId, emoji), storyId)
    return viewer?.stories[viewer.index]?.line.id === storyId
      ? goOn(next, steps)
      : next
  },
  FailedStoryReaction: (
    $: Step,
    { storyId, error }: Of<'FailedStoryReaction'>,
  ): Step => {
    const viewer = Option.getOrUndefined($.model.stories.viewer)
    // A code of the network's says nothing to a person.
    const note = /^[A-Z0-9_]*$/.test(error)
      ? t('The reaction was not sent')
      : t('The reaction was not sent: {error}', { error })
    if (viewer === undefined) {
      return $.evolve({ notice: note })
    }
    const reacting = viewer.reacting
    const next =
      reacting?.storyId === storyId
        ? answered(withReaction($, storyId, reacting.before), storyId)
        : $
    return (
      viewer.stories[viewer.index]?.line.id === storyId
        ? goOn(next, steps)
        : next
    ).pipe(step => evolveViewer(step, open => ({ ...open, note })))
  },
  ToggledStoryReactions: ($: Step): Step => {
    const viewer = Option.getOrUndefined($.model.stories.viewer)
    if (viewer === undefined) {
      return $
    }
    const picking = viewer.picking !== true
    const next = evolveViewer($, open => ({ ...open, picking }))
    return picking ? next : goOn(next, steps)
  },
  LoadedStoryViewers: (
    $: Step,
    { storyId, viewers }: Of<'LoadedStoryViewers'>,
  ): Step =>
    evolveViewer($, viewer => ({
      ...viewer,
      stories: viewer.stories.map(story =>
        story.line.id === storyId ? { ...story, viewers } : story,
      ),
    })),
  ClickedDeleteStory: ($: Step): Step => {
    const viewer = Option.getOrUndefined($.model.stories.viewer)
    const place = viewer === undefined ? undefined : current(viewer)
    const id = viewer?.stories[viewer.index]?.line.id
    if (place === undefined || id === undefined || viewer?.sending === true) {
      return $
    }
    // It stays on the screen until the network answered.
    return evolveViewer($, open => ({
      ...open,
      paused: true,
      sending: true,
    })).run(DeleteStory.make({ accountId: place.accountId, story: id }))
  },
  DeletedStory: ($: Step, { accountId, storyId }: Of<'DeletedStory'>): Step => {
    const viewer = Option.getOrUndefined($.model.stories.viewer)
    const again = LoadStoryAuthors.make({ accountId })
    if (viewer?.stories.some(story => story.line.id === storyId) !== true) {
      return $.run(again)
    }
    const left = viewer.stories.filter(story => story.line.id !== storyId)
    return left.length === 0
      ? close($).run(again)
      : show(
          evolveViewer($, open => ({
            ...open,
            stories: left,
            index: Math.min(open.index, left.length - 1),
            paused: false,
            sending: false,
          })),
          steps,
        ).run(again)
  },
  FailedStoryDeletion: ($: Step, { error }: Of<'FailedStoryDeletion'>): Step =>
    evolveViewer($, viewer => ({ ...viewer, sending: false, note: error })),
  ClickedProfilePhotos: ($: Step): Step => {
    const { model } = $
    const profile = Option.getOrUndefined(model.profile)
    const page = Option.getOrUndefined(model.who.page)
    if (page?.person !== undefined && !model.fixturePreview) {
      const key = pageKey(page.accountId, page.person.user)
      return evolveStories($, stories => ({
        ...stories,
        photosFor: Option.some(key),
      })).run(
        LoadProfilePhotos.make({
          accountId: page.accountId,
          chatId: key,
          title: nameOfSender(
            model,
            page.accountId,
            page.person.user,
            page.person.name,
          ),
          dialog: true,
          known: page.person.user,
        }),
      )
    }
    if (profile === undefined || model.fixturePreview) {
      return $
    }
    const account = accountOfChat(model.accounts, profile.chatId)
    const chat = account?.chats.find(known => known.id === profile.chatId)
    if (account === undefined || chat === undefined) {
      return $
    }
    const known = knownUser(model, profile.chatId)
    return evolveStories($, stories => ({
      ...stories,
      photosFor: Option.some(profile.chatId),
    })).run(
      LoadProfilePhotos.make({
        accountId: account.id,
        chatId: profile.chatId,
        title: contactNameOf(model, chat.id) ?? chat.title,
        dialog: chat.kind === 'Dialog',
        ...(known === undefined ? {} : { known }),
      }),
    )
  },
  LoadedProfilePhotos: (
    $: Step,
    { chatId, title, lines }: Of<'LoadedProfilePhotos'>,
  ): Step => {
    const first = lines[0]?.id
    if (
      !Option.contains($.model.stories.photosFor, chatId) ||
      first === undefined
    ) {
      return evolveStories($, stories => ({
        ...stories,
        photosFor: Option.none(),
      }))
    }
    return steps.viewGallery(
      openGallery($, { chatId, title, items: lines }),
      chatId,
      first,
    )
  },
  FailedProfilePhotos: ($: Step, { error }: Of<'FailedProfilePhotos'>): Step =>
    evolveStories($, stories => ({
      ...stories,
      photosFor: Option.none(),
    })).evolve({ notice: error }),
  LoadedPosts: ($: Step, { chatId, posts }: Of<'LoadedPosts'>): Step => {
    const shown = Option.getOrUndefined($.model.stories.posts)
    if (shown?.chatId !== chatId) {
      return $
    }
    const account = accountOfChat($.model.accounts, chatId)
    const next = evolveStories($, stories => ({
      ...stories,
      posts: Option.some({ chatId, posts, status: 'Loaded' as const }),
    })).evolve({
      profile: profile =>
        Option.map(profile, open =>
          open.chatId === chatId && open.tab === 'posts'
            ? { ...open, status: 'Loaded' as const }
            : open,
        ),
    })
    // Each post's first photo or still, for the grid.
    return account === undefined
      ? next
      : steps.loadFiles(
          next,
          account.id,
          filesOf(posts.flatMap(post => post.lines.slice(0, 1))),
        )
  },
  FailedPosts: ($: Step, { chatId }: Of<'FailedPosts'>): Step =>
    evolveStories($, stories => ({
      ...stories,
      posts: Option.map(stories.posts, posts =>
        posts.chatId === chatId
          ? { ...posts, status: 'Failed' as const }
          : posts,
      ),
    })),
  ClickedPost: ($: Step, { index }: Of<'ClickedPost'>): Step => {
    const shown = Option.getOrUndefined($.model.stories.posts)
    const post = shown?.posts[index]
    const first = post?.lines[0]?.id
    if (shown === undefined || post === undefined || first === undefined) {
      return $
    }
    const title =
      contactNameOf($.model, shown.chatId) ??
      accountOfChat($.model.accounts, shown.chatId)?.chats.find(
        chat => chat.id === shown.chatId,
      )?.title ??
      Option.getOrUndefined($.model.who.page)?.person?.name ??
      ''
    return steps.viewGallery(
      openGallery($, {
        chatId: shown.chatId,
        title,
        items: post.lines,
        ...(post.link === '' ? {} : { link: post.link }),
      }),
      shown.chatId,
      first,
    )
  },
  ClickedSendLink: ($: Step): Step => {
    const gallery = Option.getOrUndefined($.model.stories.gallery)
    if (gallery?.link === undefined) {
      return $
    }
    return $.evolve({
      viewer: Option.none(),
      forward: Option.some({
        fromChatId: gallery.chatId,
        messageIds: [],
        query: '',
        picked: [],
        how: plainForward,
        text: gallery.link,
      }),
    })
  },
})

export const openGallery = ($: Step, gallery: Gallery): Step =>
  evolveStories($, stories => ({
    ...stories,
    gallery: Option.some(gallery),
    photosFor: Option.none(),
  }))
