/**
 * Where stories are besides the bar above the chat list, which is off unless
 * asked for (docs/plans/usability.md): a ring round the picture of a chat
 * whose person has some, in the list and in the open chat's header; a strip
 * in their profile; and one's own in the main menu.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component, type View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { accountsWith } from './accountManager'
import { chatsOf, personOfChat } from './addressBookState'
import { mergedPeople } from './addressBookView'
import { fileKey } from './chatFace'
import type { Chat } from './generated/core'
import type { Model } from './main'
import { avatar } from './mediaView'
import { Message } from './message'
import { remembered } from './remembered'
import { emojiText } from './richText'
import { settingsGroup } from './settingsParts'
import { SIDE_SCROLL } from './sideScroll'
import {
  type StorySteps,
  evolveStories,
  openAt,
  show,
  storiesOf,
} from './stories'
import {
  type StoryAuthor,
  type StoryItem,
  type StoryPerson,
  isOwn,
  seenKey,
  watched,
} from './storySchema'
import { switchRow } from './switchRow'
import { chatOfWho } from './who'
import { t } from './words'

type H = Html.H<Message>
type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

/** Whether the bar above the chat list is asked for. */
export const barShown = (model: Pick<Model, 'settings'>): boolean =>
  model.settings.storyBar === true

/** Everyone with stories, by the chat they have here. */
const authorsByChat = remembered(
  ['stories', 'accounts', 'people'],
  (model): ReadonlyMap<string, StoryAuthor> =>
    new Map(
      model.stories.authors.flatMap(author => {
        const chat = isOwn(author)
          ? undefined
          : chatOfWho(model, author.accountId, {
              id: author.person.user,
              chatId: author.person.chatId,
            })
        return chat === undefined ? [] : [[chat.id, author] as const]
      }),
    ),
)

/** Whose stories a chat's picture has a ring for. */
export const storiesOfChat = (
  model: Model,
  chatId: string,
): StoryAuthor | undefined => {
  const authors = authorsByChat(model)
  const own = authors.get(chatId)
  if (own !== undefined || authors.size === 0) {
    return own
  }
  // A joined person's row stands for all their chats.
  const person = personOfChat(mergedPeople(model), chatId)
  return person === undefined
    ? undefined
    : chatsOf(person)
        .map(id => authors.get(id))
        .find(author => author !== undefined)
}

/**
 * A chat's picture, with a ring while there are stories: coloured until this
 * device showed them, then grey. The ring is a button that opens them,
 * unless a press there does something else (`plain`).
 */
export const ringedAvatar = (
  model: Model,
  chat: Chat,
  sizeClass: string,
  h: H,
  plain = false,
): View.Input<Message> => {
  const author = storiesOfChat(model, chat.id)
  if (author === undefined) {
    return avatar(model, chat, sizeClass, h)
  }
  const seen = watched(model.stories, author)
  const ring = `tg-story-ring tg-ring flex ${sizeClass} shrink-0${seen ? ' tg-ring-seen' : ''}`
  const face = avatar(model, chat, 'size-full', h)
  return plain
    ? h.span.class(ring).children(face)
    : h.button
        .class(
          `${ring} cursor-pointer font-medium text-inherit focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-tg-primary *:pointer-events-none`,
        )
        .attrs({
          type: 'button',
          'aria-label': t('Stories of {person}', {
            person: author.person.name,
          }),
          'data-seen': seen ? 'true' : 'false',
        })
        // An event goes to the innermost element with a handler for it: the
        // row, which opens the chat, gets neither the press nor Enter, which
        // the browser makes a press of.
        .on(
          'click',
          Message.ClickedStoriesOf({
            accountId: author.accountId,
            user: author.person.user,
          }),
        )
        .on('keydown', () => undefined)
        .children(face)
}

/** Settings' switch for the bar, once an account's network has stories. */
export const storyBarSetting = (model: Model, h: H) =>
  accountsWith(model, 'stories').length === 0
    ? null
    : settingsGroup(
        {
          key: 'story-bar',
          hint: t(
            'A bar with everyone who has stories. Off, a ring round someone’s picture shows they have some, and their profile has them.',
          ),
        },
        switchRow(
          null,
          t('Stories above the chat list'),
          '',
          barShown(model),
          Message.ToggledStoryBar(),
          h,
        ),
        h,
      )

/** One's own stories, for the main menu: the bar may be off. */
export const ownAuthors = (model: Model): ReadonlyArray<StoryAuthor> =>
  model.stories.authors.filter(isOwn)

// The strip in a profile.

export const LoadProfileStories = Command.make(
  'LoadProfileStories',
  { args: { accountId: Schema.String, user: Schema.String } },
  ({ accountId, user }) =>
    Effect.tryPromise(() => storiesOf(accountId, user)).pipe(
      Effect.match({
        onSuccess: stories =>
          Message.LoadedProfileStories({ accountId, user, stories }),
        // A profile without stories says nothing of them.
        onFailure: () =>
          Message.LoadedProfileStories({ accountId, user, stories: [] }),
      }),
    ),
)

/** Asks for the stories of whom the open profile is of, once. */
export const askStories = (
  step: Step,
  accountId: string,
  person: StoryPerson | undefined,
): Step => {
  const { model } = step
  if (
    person === undefined ||
    model.fixturePreview ||
    !accountsWith(model, 'stories').some(({ id }) => id === accountId) ||
    Option.exists(
      model.stories.shown,
      ({ author }) =>
        author.accountId === accountId && author.person.user === person.user,
    )
  ) {
    return step
  }
  return evolveStories(step, stories => ({
    ...stories,
    shown: Option.some({
      author: { accountId, person, count: 0, newest: 0 },
      stories: [],
    }),
  })).run(LoadProfileStories.make({ accountId, user: person.user }))
}

/** The same for a chat's profile, once it is known who the chat is with. */
export const askChatStories = (step: Step, chatId: string): Step => {
  const { model } = step
  const author = storiesOfChat(model, chatId)
  const account = model.accounts.find(({ chats }) =>
    chats.some(chat => chat.id === chatId),
  )
  return account === undefined
    ? step
    : askStories(
        step,
        account.id,
        author?.accountId === account.id
          ? author.person
          : model.people.ofChat[chatId],
      )
}

/** What a story's cell shows: its still, or its photo. */
const stillOf = (story: StoryItem): number | undefined => {
  const media = story.line.media
  return (
    media?.thumbFileId ?? (media?.kind === 'photo' ? media.fileId : undefined)
  )
}

/** The strip of someone's stories in their profile; nothing without any. */
export const profileStories = (model: Model, h: H) => {
  const shown = Option.getOrUndefined(model.stories.shown)
  if (shown === undefined || shown.stories.length === 0) {
    return null
  }
  const { accountId, person } = shown.author
  const seen = model.stories.seen[seenKey(accountId, person.user)] ?? 0
  return h.div
    .key('stories')
    .class('tg-profile-stories mx-3 rounded-tg-card bg-tg-panel px-4 py-2.5')
    .attrs({ role: 'region', 'aria-label': t('Stories') })
    .children(
      h.h3.class('m-0 pb-2 text-[14px] font-medium').children(t('Stories')),
      h.div.class(`flex gap-2 overflow-x-auto p-0.5 ${SIDE_SCROLL}`).children(
        ...shown.stories.map((story, index) => {
          const file = stillOf(story)
          const url =
            file === undefined
              ? undefined
              : model.files[fileKey(accountId, file)]
          const mini = story.line.media?.mini
          const image =
            url === undefined || url === '' || url === 'failed'
              ? mini === undefined
                ? undefined
                : `data:image/jpeg;base64,${mini}`
              : url
          return h.button
            .key(story.line.id ?? String(index))
            .class(
              `tg-profile-story flex h-24 w-[4.5rem] shrink-0 cursor-pointer items-center justify-center overflow-hidden rounded-tg-thumb border-2 bg-tg-hover p-0 text-[11px] text-tg-text *:pointer-events-none ${
                (story.line.date ?? 0) > seen
                  ? 'border-tg-primary'
                  : 'border-tg-muted/50'
              }`,
            )
            .attrs({
              type: 'button',
              'aria-label': t('Story, {time}', { time: story.line.time ?? '' }),
            })
            .on('click', Message.ClickedProfileStory({ index }))
            .children(
              image === undefined
                ? h.span
                    .class('line-clamp-5 px-1 wrap-anywhere')
                    .children(...emojiText(story.line.text, h))
                : h.img
                    .class('block size-full object-cover')
                    .attrs({ src: image, alt: '', draggable: 'false' }),
            )
        }),
      ),
    )
}

export const storyPlaceUpdates = (
  steps: StorySteps & {
    readonly storeSettings: (step: Step, settings: Model['settings']) => Step
  },
) => ({
  ToggledStoryBar: ($: Step): Step => {
    const { settings, stories } = $.model
    const storyBar = !barShown($.model)
    const next = steps.storeSettings($, { ...settings, storyBar })
    // Their pictures were not asked for while nothing showed them.
    return storyBar
      ? stories.authors.reduce(
          (step, author) =>
            author.person.photo === undefined
              ? step
              : steps.loadFiles(step, author.accountId, [
                  { fileId: author.person.photo, mime: 'image/jpeg' },
                ]),
          next,
        )
      : next
  },
  // From a ring: theirs alone, and back to where one was.
  ClickedStoriesOf: (
    $: Step,
    { accountId, user }: Of<'ClickedStoriesOf'>,
  ): Step =>
    openAt(
      $.evolve({ menuOpen: false }),
      [{ accountId, user }],
      0,
      Option.match($.model.stories.viewer, {
        onNone: () => 0,
        onSome: viewer => viewer.timer + 1,
      }),
    ),
  LoadedProfileStories: (
    $: Step,
    { accountId, user, stories }: Of<'LoadedProfileStories'>,
  ): Step => {
    const shown = Option.getOrUndefined($.model.stories.shown)
    if (
      shown?.author.accountId !== accountId ||
      shown.author.person.user !== user
    ) {
      return $
    }
    return steps.loadFiles(
      evolveStories($, state => ({
        ...state,
        shown: Option.some({ ...shown, stories }),
        // The ring says no more than there is.
        authors:
          stories.length === 0
            ? state.authors
            : state.authors.map(author =>
                author.accountId === accountId && author.person.user === user
                  ? {
                      ...author,
                      count: stories.length,
                      newest: Math.max(
                        ...stories.map(story => story.line.date ?? 0),
                      ),
                    }
                  : author,
              ),
      })),
      accountId,
      stories.flatMap(story => {
        const fileId = stillOf(story)
        return fileId === undefined ? [] : [{ fileId, mime: 'image/jpeg' }]
      }),
    )
  },
  // They are here already: nothing is asked again.
  ClickedProfileStory: (
    $: Step,
    { index }: Of<'ClickedProfileStory'>,
  ): Step => {
    const shown = Option.getOrUndefined($.model.stories.shown)
    if (shown === undefined || shown.stories[index] === undefined) {
      return $
    }
    const { accountId, person } = shown.author
    return show(
      evolveStories($, stories => ({
        ...stories,
        viewer: Option.some({
          order: [{ accountId, user: person.user }],
          at: 0,
          person,
          status: 'Loaded' as const,
          stories: shown.stories,
          index,
          paused: false,
          timer: 0,
          reply: '',
          sending: false,
          note: '',
        }),
      })),
      steps,
    )
  },
})
