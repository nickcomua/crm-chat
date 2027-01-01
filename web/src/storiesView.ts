/**
 * Stories and posts in the page (stories.ts): the row of people with
 * stories above the chat list, the full-screen story viewer, and the
 * Posts tab of a profile.
 *
 * The viewer goes on by itself; a tap on the story's right goes on, on its
 * left goes back, holding it pauses, a swipe goes to the next or previous
 * person. Its buttons do the same for a keyboard and the tests.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Queue from 'effect/Queue'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Mount, type View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { type ChatLine, durationLabel, fileKey, markFor } from './chatFace'
import {
  closeIcon,
  downIcon,
  nextIcon,
  pauseIcon,
  playIcon,
  plusIcon,
  previousIcon,
  upIcon,
} from './icons'
import type { Model } from './main'
import { Message } from './message'
import { storyAccounts } from './ownStories'
import { isGivenUp, loadAgain, watchFailed } from './pictures'
import { emojiText } from './richText'
import { SIDE_SCROLL } from './sideScroll'
import {
  type StoryAuthor,
  type StoryItem,
  isOwn,
  sameEmoji,
  storyReactions,
  watched,
} from './storySchema'
import { PRESS_WHOLE, whoButton, whoIn } from './whoButton'
import { t } from './words'

/** A file of an account's, once it is here. */
const fileUrl = (
  model: Model,
  accountId: string,
  fileId: number | undefined,
): string | undefined => {
  if (fileId === undefined) {
    return undefined
  }
  const url = model.files[fileKey(accountId, fileId)]
  return url === undefined || url === '' || url === 'failed' ? undefined : url
}

const miniUrl = (mini: string | undefined): string | undefined =>
  mini === undefined ? undefined : `data:image/jpeg;base64,${mini}`

/** Someone's round photo, or their letter. */
const personFace = (
  model: Model,
  author: StoryAuthor,
  sizeClass: string,
  h: Html.H<Message>,
) => {
  const image =
    fileUrl(model, author.accountId, author.person.photo) ??
    miniUrl(author.person.mini)
  return h.span
    .class(
      `flex ${sizeClass} shrink-0 items-center justify-center overflow-hidden rounded-tg-avatar bg-tg-primary font-medium text-tg-primary-text`,
    )
    .children(
      image === undefined
        ? markFor(author.person.name)
        : h.img
            .class('block size-full object-cover')
            .attrs({ src: image, alt: '', draggable: 'false' }),
    )
}

/** The row's first circle: a story of one's own. */
const addStory = (h: Html.H<Message>) =>
  h.button
    .key('add')
    .class(
      'tg-story-add flex w-[4.25rem] shrink-0 cursor-pointer flex-col items-center gap-1 border-0 bg-transparent p-0 text-tg-text',
    )
    .attrs({ type: 'button', 'aria-label': t('Add a story') })
    .on('click', Message.ClickedAddStory())
    .children(
      h.span
        .class(
          'flex size-[3.6rem] items-center justify-center rounded-tg-ring border-[2.5px] border-dashed border-tg-border text-tg-primary',
        )
        .children(plusIcon(h)),
      h.span
        .class('w-full truncate text-center text-[12px]')
        .children(t('Story##under the plus')),
    )

/**
 * The row of people with stories, every account's together, one's own first,
 * then the newest. A circle watched on this device is grey. Only with its
 * switch in Settings on (storyPlaces.ts), and without any it is not there: "Add a story" is in the main menu too.
 */
export const storyRow = (model: Model, h: Html.H<Message>) => {
  const authors = model.stories.authors
  if (
    model.settings.storyBar !== true ||
    authors.length === 0 ||
    model.query.trim() !== ''
  ) {
    return null
  }
  return h.div
    .class(
      `tg-story-row flex shrink-0 gap-3 overflow-x-auto px-3 pt-1 pb-2 ${SIDE_SCROLL}`,
    )
    .attrs({ role: 'group', 'aria-label': t('Stories') })
    .children(
      storyAccounts(model).length > 0 ? addStory(h) : null,
      ...authors.map(author => {
        const seen = watched(model.stories, author)
        return h.button
          .key(`${author.accountId}|${author.person.user}`)
          .class(
            `tg-story-author flex w-[4.25rem] shrink-0 cursor-pointer flex-col items-center gap-1 border-0 bg-transparent p-0 text-tg-text ${PRESS_WHOLE}`,
          )
          .attrs({
            type: 'button',
            'aria-label': isOwn(author)
              ? t('Your stories')
              : t('Stories of {person}', { person: author.person.name }),
            'data-seen': seen ? 'true' : 'false',
          })
          .on(
            'click',
            Message.ClickedStoryAuthor({
              accountId: author.accountId,
              user: author.person.user,
            }),
          )
          .children(
            h.span
              .class(
                `tg-ring flex size-[3.6rem] items-center justify-center${seen ? ' tg-ring-seen' : ''}`,
              )
              .children(
                personFace(model, author, 'size-full text-[1.25rem]', h),
              ),
            h.span
              .class('w-full truncate text-center text-[12px]')
              .children(
                ...emojiText(
                  isOwn(author) ? t('Your stories') : author.person.name,
                  h,
                ),
              ),
          )
      }),
    )
}

/** What the viewer's stage reports: a tap, a hold, a swipe. */
export type StoryGesture =
  | { readonly kind: 'tap'; readonly step: number }
  | { readonly kind: 'hold'; readonly held: boolean }
  | { readonly kind: 'swipe'; readonly step: number }

// A press this long is a hold; a move this far across, a swipe.
const HOLD_MS = 250
const SWIPE_PX = 60

/**
 * The story's stage: a tap on the right third goes on, elsewhere back; a
 * press held pauses until let go; a swipe goes to another person. A video
 * in it plays or pauses with `paused`.
 */
export const StoryGestures = Mount.makeStream(
  'StoryGestures',
  { args: { paused: Schema.Boolean } },
  (node: HTMLElement, first, changes) =>
    Stream.callback<StoryGesture>(
      Effect.fnUntraced(function* (queue) {
        let args = first
        let start: { x: number; y: number } | undefined
        let held = false
        let timer: number | undefined
        const videos = () => [...node.querySelectorAll('video')]
        const apply = () => {
          for (const video of videos()) {
            if (args.paused && !video.paused) {
              video.pause()
            } else if (!args.paused && video.paused && !video.ended) {
              video.play().catch(() => undefined)
            }
          }
        }
        const down = (event: PointerEvent) => {
          if (
            event.button !== 0 ||
            // "Tap to load again" is a tap of its own.
            (event.target instanceof Element &&
              event.target.closest('button') !== null)
          ) {
            return
          }
          start = { x: event.clientX, y: event.clientY }
          held = false
          timer = window.setTimeout(() => {
            held = true
            Queue.offerUnsafe(queue, { kind: 'hold', held: true })
          }, HOLD_MS)
        }
        const up = (event: PointerEvent) => {
          window.clearTimeout(timer)
          const from = start
          start = undefined
          if (from === undefined) {
            return
          }
          if (held) {
            held = false
            Queue.offerUnsafe(queue, { kind: 'hold', held: false })
            return
          }
          if (event.type === 'pointercancel') {
            return
          }
          const dx = event.clientX - from.x
          const dy = event.clientY - from.y
          if (Math.abs(dx) > SWIPE_PX && Math.abs(dx) > Math.abs(dy)) {
            Queue.offerUnsafe(queue, { kind: 'swipe', step: dx < 0 ? 1 : -1 })
            return
          }
          const box = node.getBoundingClientRect()
          Queue.offerUnsafe(queue, {
            kind: 'tap',
            step: event.clientX - box.left < box.width / 3 ? -1 : 1,
          })
        }
        yield* Effect.acquireRelease(
          Effect.sync(() => {
            node.addEventListener('pointerdown', down)
            node.addEventListener('pointerup', up)
            node.addEventListener('pointercancel', up)
          }),
          () =>
            Effect.sync(() => {
              window.clearTimeout(timer)
              node.removeEventListener('pointerdown', down)
              node.removeEventListener('pointerup', up)
              node.removeEventListener('pointercancel', up)
            }),
        )
        apply()
        yield* Stream.runForEach(changes, next =>
          Effect.sync(() => {
            args = next
            apply()
            requestAnimationFrame(apply)
          }),
        ).pipe(Effect.forkScoped)
      }),
    ),
)

const roundButton = (
  label: string,
  icon: View.Input<Message>,
  message: Message,
  h: Html.H<Message>,
) =>
  h.button
    .key(label)
    .class(
      'flex size-10 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-[22px] text-white hover:bg-[rgba(255,255,255,0.14)]',
    )
    .attrs({ type: 'button', 'aria-label': label, title: label })
    .on('click', message)
    .children(icon)

/** The story itself: its photo, video or words. */
const storyContent = (
  model: Model,
  accountId: string,
  story: StoryItem,
  h: Html.H<Message>,
) => {
  const media = story.line.media
  const text = story.line.text
  if (media === undefined) {
    return h.div
      .class(
        'tg-story-text flex size-full items-center justify-center bg-[linear-gradient(135deg,#3a7bd5,#7b4fd6)] p-8 text-center text-[22px] font-medium text-white',
      )
      .children(...emojiText(text, h))
  }
  const full = fileUrl(model, accountId, media.fileId)
  const still =
    fileUrl(model, accountId, media.thumbFileId) ?? miniUrl(media.mini)
  return media.kind === 'video' && full !== undefined
    ? h.video
        .key(`story:${story.line.id ?? ''}:${full}`)
        .class('tg-story-media block max-h-full max-w-full object-contain')
        .attrs({ src: full, autoplay: '', playsinline: '' })
    : (media.kind === 'photo' ? full : still) === undefined
      ? isGivenUp(model, accountId, media.fileId)
        ? h.span
            .key('load-again')
            .class('flex')
            .onMount(watchFailed(accountId, media.fileId))
            .children(
              loadAgain(
                t('Tap to load again'),
                Message.ClickedLoadAgain({
                  accountId,
                  fileId: media.fileId,
                  mime: media.mime,
                }),
                h,
              ),
            )
        : h.span.class('text-[14px] opacity-70').children(t('Loading…'))
      : h.img
          .class('tg-story-media block max-h-full max-w-full object-contain')
          .attrs({
            src: (media.kind === 'photo' ? full : still) ?? '',
            alt: text === '' ? t('Story') : text,
            draggable: 'false',
          })
}

/** One reaction to a story; the one given is lit. */
const reactionButton = (
  story: StoryItem,
  emoji: string,
  h: Html.H<Message>,
) => {
  const given = sameEmoji(story.reaction, emoji)
  return h.button
    .key(emoji)
    .class(
      `flex size-10 shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 text-[20px] ${
        given
          ? 'bg-white/30 outline-2 -outline-offset-2 outline-white/80'
          : 'bg-transparent hover:bg-white/15'
      }`,
    )
    .attrs({
      type: 'button',
      'aria-label': t('React {emoji}', { emoji }),
      'aria-pressed': given ? 'true' : 'false',
    })
    .on('click', Message.ClickedStoryReaction({ emoji }))
    .children(...emojiText(emoji, h))
}

/** Under a story of one's own: who saw it, and taking it down. */
const ownBar = (
  accountId: string,
  story: StoryItem,
  busy: boolean,
  h: Html.H<Message>,
) => {
  const seen = story.viewers
  const people = seen?.people ?? []
  // "Ann 💚": with what they gave it.
  const names = people.map(({ name, reaction }) =>
    reaction === '' ? name : `${name} ${reaction}`,
  )
  return h.div
    .class('z-2 flex shrink-0 items-center gap-2 px-4 py-2 text-[14px]')
    .children(
      h.span
        .class(
          'tg-story-viewers max-h-[4.5rem] min-w-0 flex-1 overflow-y-auto wrap-anywhere',
        )
        .children(
          ...whoIn(
            seen === undefined
              ? ''
              : seen.refusal !== ''
                ? seen.refusal
                : names.length === 0
                  ? t('Nobody saw it yet')
                  : t('Seen by {count}: {names}', {
                      count: names.length,
                      names: names.join(', '),
                    }),
            people,
            h,
            undefined,
            accountId,
          ),
        ),
      story.canDelete === true
        ? h.button
            .class(
              'cursor-pointer rounded-tg-pill border-0 bg-white/15 px-4 py-2 text-[14px] font-medium text-white disabled:opacity-50',
            )
            .attrs({ type: 'button', 'aria-label': t('Delete story') })
            .disabled(busy)
            .on('click', Message.ClickedDeleteStory())
            .children(t('Delete'))
        : null,
    )
}

/** The full-screen story viewer, while it is open. */
export const storyViewer = (model: Model, h: Html.H<Message>) => {
  const viewer = Option.getOrUndefined(model.stories.viewer)
  if (viewer === undefined) {
    return null
  }
  const place = viewer.order[viewer.at]
  const author =
    model.stories.authors.find(
      known =>
        known.accountId === place?.accountId &&
        known.person.user === place.user,
    ) ??
    (viewer.person === undefined || place === undefined
      ? undefined
      : {
          accountId: place.accountId,
          person: viewer.person,
          count: viewer.stories.length,
          newest: 0,
        })
  const story = viewer.stories[viewer.index]
  const { quick, every } =
    story === undefined ? { quick: [], every: [] } : storyReactions(story)
  const picking = viewer.picking === true && every.length > quick.length
  const name =
    author === undefined
      ? ''
      : isOwn(author)
        ? t('Your stories')
        : author.person.name
  return h.div
    .class(
      'tg-story-viewer fixed inset-0 z-100 flex items-center justify-center bg-[rgba(0,0,0,0.94)] text-white',
    )
    .attrs({
      role: 'dialog',
      'aria-modal': 'true',
      'aria-label': t('Stories'),
      'data-paused': viewer.paused ? 'true' : 'false',
      'data-story': story?.line.id ?? '',
      'data-no-swipe': '',
    })
    .children(
      viewer.at > 0
        ? h.div
            .class('absolute top-1/2 left-2 z-2 -translate-y-1/2')
            .children(
              roundButton(
                t('Previous person'),
                previousIcon(h, 'size-6'),
                Message.SteppedStoryPerson({ step: -1 }),
                h,
              ),
            )
        : null,
      viewer.at < viewer.order.length - 1
        ? h.div
            .class('absolute top-1/2 right-2 z-2 -translate-y-1/2')
            .children(
              roundButton(
                t('Next person'),
                nextIcon(h, 'size-6'),
                Message.SteppedStoryPerson({ step: 1 }),
                h,
              ),
            )
        : null,
      h.div
        .class(
          'relative flex h-full max-h-[100dvh] w-full max-w-[28rem] flex-col overflow-hidden bg-black md:h-[92dvh] md:rounded-[14px]',
        )
        .children(
          // One bar for each story: the ones before full, this one lit.
          h.div
            .class('absolute inset-x-0 top-0 z-2 flex gap-1 px-2 pt-2')
            .children(
              ...viewer.stories.map((_, index) =>
                h.span
                  .key(`bar${index}`)
                  .class(
                    `h-[3px] flex-1 rounded-full ${
                      index <= viewer.index ? 'bg-white' : 'bg-white/35'
                    }`,
                  ),
              ),
            ),
          h.div
            .class(
              'absolute inset-x-0 top-0 z-2 flex items-center gap-2 bg-[linear-gradient(rgba(0,0,0,0.55),transparent)] px-3 pt-5 pb-6',
            )
            .children(
              author === undefined
                ? h.span.class('flex-1')
                : whoButton(
                    {
                      accountId: author.accountId,
                      id: author.person.user,
                      name: author.person.name,
                      ...(author.person.chatId === undefined
                        ? {}
                        : { chatId: author.person.chatId }),
                    },
                    'flex min-w-0 flex-1 items-center gap-2 border-0 bg-transparent p-0 text-left text-inherit',
                    h,
                  ).children(
                    personFace(model, author, 'size-9 text-[15px]', h),
                    h.span
                      .class('flex min-w-0 flex-1 flex-col')
                      .children(
                        h.span
                          .class(
                            'tg-story-name truncate text-[15px] font-semibold',
                          )
                          .children(...emojiText(name, h)),
                        h.span
                          .class('text-[12px] opacity-75')
                          .children(story?.line.time ?? ''),
                      ),
                  ),
              roundButton(
                viewer.paused ? t('Play') : t('Pause'),
                viewer.paused ? playIcon(h) : pauseIcon(h),
                Message.HeldStory({ held: !viewer.paused }),
                h,
              ),
              roundButton(
                t('Close stories'),
                closeIcon(h),
                Message.ClosedStories(),
                h,
              ),
            ),
          h.div
            .key(`stage:${story?.line.id ?? viewer.status}`)
            .class(
              'tg-story-stage relative flex min-h-0 flex-1 touch-none items-center justify-center select-none',
            )
            .onMount(
              StoryGestures({ paused: viewer.paused || picking }).pipe(
                Mount.map((gesture: StoryGesture) =>
                  gesture.kind === 'hold'
                    ? Message.HeldStory({ held: gesture.held })
                    : gesture.kind === 'tap'
                      ? Message.SteppedStory({ step: gesture.step })
                      : Message.SteppedStoryPerson({ step: gesture.step }),
                ),
              ),
            )
            .children(
              story === undefined || place === undefined
                ? h.span
                    .class('text-[14px] opacity-75')
                    .attr('role', 'status')
                    .children(
                      viewer.status === 'Failed'
                        ? viewer.note || t('Could not load the stories')
                        : t('Loading…'),
                    )
                : storyContent(model, place.accountId, story, h),
              story === undefined ||
                story.line.media === undefined ||
                story.line.text === ''
                ? null
                : h.div
                    .class(
                      'absolute inset-x-3 bottom-3 rounded-[10px] bg-black/50 px-3 py-2 text-center text-[15px]',
                    )
                    .children(...emojiText(story.line.text, h)),
            ),
          h.div
            .class('absolute top-1/2 left-1 z-2 -translate-y-1/2')
            .children(
              roundButton(
                t('Previous story'),
                previousIcon(h, 'size-6'),
                Message.SteppedStory({ step: -1 }),
                h,
              ),
            ),
          h.div
            .class('absolute top-1/2 right-1 z-2 -translate-y-1/2')
            .children(
              roundButton(
                t('Next story'),
                nextIcon(h, 'size-6'),
                Message.SteppedStory({ step: 1 }),
                h,
              ),
            ),
          viewer.note === ''
            ? null
            : h.div
                .class(
                  'absolute inset-x-0 bottom-16 z-2 text-center text-[13px] opacity-90',
                )
                .attr('role', 'status')
                .children(viewer.note),
          story?.line.mine === true
            ? ownBar(place?.accountId ?? '', story, viewer.sending, h)
            : null,
          story?.canReact === true && picking
            ? h.div
                .class(
                  'z-2 flex max-h-[11rem] shrink-0 flex-wrap justify-center gap-1 overflow-y-auto px-2 pt-2',
                )
                .attrs({ role: 'group', 'aria-label': t('React') })
                .children(
                  ...every.map(emoji => reactionButton(story, emoji, h)),
                )
            : null,
          story === undefined || (!story.canReply && !story.canReact)
            ? null
            : h.form
                .class('z-2 flex shrink-0 items-center gap-1 px-2 py-2')
                .on('submit', Message.SubmittedStoryReply())
                .children(
                  story.canReply
                    ? h.input
                        .class(
                          'min-w-0 flex-1 truncate rounded-full border border-white/40 bg-transparent px-3 py-2 text-[15px] text-white outline-none placeholder:text-white/60 focus:border-white',
                        )
                        .attrs({
                          type: 'text',
                          placeholder: t('Reply…'),
                          'aria-label': t('Reply to story'),
                          enterkeyhint: 'send',
                        })
                        .value(viewer.reply)
                        .on('input', ({ value }) =>
                          Message.UpdatedStoryReply({ value }),
                        )
                    : h.span.class('flex-1'),
                  story.canReply && viewer.reply.trim() !== ''
                    ? h.button
                        .class(
                          'cursor-pointer rounded-tg-pill border-0 bg-tg-primary px-4 py-2 text-[14px] font-medium text-tg-primary-text',
                        )
                        .attrs({
                          type: 'submit',
                          'aria-label': t('Send reply'),
                          ...(viewer.sending ? { disabled: '' } : {}),
                        })
                        .children(t('Send'))
                    : null,
                  // A reply being written has the room to itself.
                  ...(story.canReact && viewer.reply.trim() === ''
                    ? [
                        ...(picking
                          ? []
                          : quick.map(emoji =>
                              reactionButton(story, emoji, h),
                            )),
                        every.length > quick.length
                          ? roundButton(
                              picking
                                ? t('Fewer reactions')
                                : t('More reactions'),
                              picking ? downIcon(h) : upIcon(h),
                              Message.ToggledStoryReactions(),
                              h,
                            )
                          : null,
                      ]
                    : []),
                ),
        ),
    )
}

/** A post's cell: its first photo or still, an album's or video's mark. */
const postCell = (
  model: Model,
  accountId: string,
  index: number,
  lines: ReadonlyArray<ChatLine>,
  h: Html.H<Message>,
) => {
  const first = lines[0]
  if (first === undefined) {
    return null
  }
  const media = first.media
  const image =
    media === undefined
      ? undefined
      : media.kind === 'photo'
        ? fileUrl(model, accountId, media.fileId)
        : (fileUrl(model, accountId, media.thumbFileId) ?? miniUrl(media.mini))
  const words = lines.find(line => line.text !== '')?.text ?? ''
  const what =
    lines.length > 1
      ? t('Album of {count}', { count: lines.length })
      : media?.kind === 'video'
        ? t('Video {duration}', { duration: durationLabel(media.duration) })
        : media === undefined
          ? t('Text')
          : t('Photo')
  return h.button
    .key(first.id ?? String(index))
    .class(
      `tg-post-cell relative aspect-square cursor-pointer overflow-hidden border-0 bg-tg-hover p-0 text-left text-tg-text ${PRESS_WHOLE}`,
    )
    .attrs({
      type: 'button',
      'aria-label': t('Post: {post}', { post: words === '' ? what : words }),
      'data-kind': what,
    })
    .on('click', Message.ClickedPost({ index }))
    .children(
      image === undefined
        ? h.span
            .class(
              'line-clamp-5 block size-full p-2 text-[12.5px] leading-snug',
            )
            .children(...emojiText(words, h))
        : h.img.class('size-full object-cover').attrs({
            src: image,
            alt: '',
            draggable: 'false',
            loading: 'lazy',
          }),
      lines.length > 1
        ? h.span
            .class(
              'absolute top-1 right-1 rounded-tg-pill bg-black/50 px-1.5 text-[11px] text-white',
            )
            .children(`1/${lines.length}`)
        : media?.kind === 'video'
          ? h.span
              .class(
                'absolute right-1 bottom-1 rounded-tg-pill bg-black/50 px-1.5 text-[11px] text-white',
              )
              .children(durationLabel(media.duration))
          : null,
    )
}

/** The Posts tab of a profile: a grid; a post opens in the viewer. */
export const postsGrid = (
  model: Model,
  accountId: string,
  h: Html.H<Message>,
) => {
  const shown = Option.getOrUndefined(model.stories.posts)
  if (shown === undefined || shown.posts.length === 0) {
    return h.p
      .class('m-0 px-4 py-8 text-center text-[14px] text-tg-muted')
      .children(
        shown === undefined || shown.status === 'Loading'
          ? t('Loading…')
          : shown.status === 'Failed'
            ? t('Could not load the posts')
            : t('No posts yet'),
      )
  }
  return h.div
    .class('grid grid-cols-3 gap-[2px]')
    .attrs({ role: 'list', 'aria-label': t('Posts') })
    .children(
      ...shown.posts.map((post, index) =>
        postCell(model, accountId, index, post.lines, h),
      ),
    )
}
