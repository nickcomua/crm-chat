import * as Effect from 'effect/Effect'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Mount } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import type { Message } from './message'
import { looping, silent } from './webKitGtk'

/** How long a video is on the screen before it gets its file: one that a
 *  scroll takes past the screen is gone again by then. */
const STAYS_MS = 150

/**
 * Gives a video its file once it has been on the screen for a moment. A list
 * draws rows beyond the screen, and rows a scroll only passes; opening a
 * player for each stands in the way of all else in the page. In WebKitGTK on
 * a busy machine 14 GIFs took it 1 to 8 s, and the list, told of each scroll
 * that late, drew one place after another it had long left, with 14 more
 * GIFs each: a blank chat for a minute.
 *
 * It keeps its file when it leaves the screen, and lets go of it when it
 * leaves the page (videoTeardown.ts): taking it away early is not safe
 * (mediaOpening.ts).
 */
export const openOnScreen = (video: HTMLVideoElement, src: string) => {
  let timer: ReturnType<typeof setTimeout> | undefined
  const observer = new IntersectionObserver(entries => {
    clearTimeout(timer)
    // The last one tells where it is now.
    if (entries.at(-1)?.isIntersecting !== true) {
      return
    }
    timer = setTimeout(() => {
      observer.disconnect()
      video.src = src
    }, STAYS_MS)
  })
  observer.observe(video)
  return () => {
    clearTimeout(timer)
    observer.disconnect()
  }
}

/** `openOnScreen` on this video. */
const OpenOnScreen = Mount.makeStream(
  'OpenOnScreen',
  { args: { src: Schema.String } },
  (node: HTMLVideoElement, { src }) =>
    Stream.unwrap(
      Effect.as(
        Effect.acquireRelease(
          Effect.sync(() => openOnScreen(node, src)),
          stop => Effect.sync(stop),
        ),
        Stream.never,
      ),
    ),
)

/**
 * A video that plays by itself, again and again, without sound: a GIF, a
 * video sticker, an animated emoji. `key` holds its file: another file is
 * another element (mediaView.ts).
 */
export const silentLoop = (key: string, src: string, h: Html.H<Message>) =>
  h.video
    .key(key)
    .attrs({ autoplay: '', ...looping(), playsinline: '' })
    // The property, not the attribute, is what lets autoplay start.
    .prop('muted', silent().muted)
    .prop('volume', silent().volume)
    .onMount(OpenOnScreen({ src }))
