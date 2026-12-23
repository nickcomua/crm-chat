import * as Effect from 'effect/Effect'
import * as Queue from 'effect/Queue'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Mount } from 'effect/ui'

/** Whether a sticker is a Lottie animation: Telegram's TGS, or Discord's. */
export const isLottie = (mime: string): boolean =>
  mime === 'application/x-tgsticker' || mime === 'application/json'

/** A Lottie animation's data, parsed once per sticker file. */
const parsed = new Map<string, Promise<unknown>>()

/**
 * An animation with nothing to fetch: Lottie would load a sticker's fonts
 * (a stylesheet link), images and footage from any URL in it, so those go,
 * and only images embedded as `data:` URLs stay. Telegram's TGS stickers
 * carry neither.
 */
export const selfContained = (data: unknown): unknown => {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return data
  }
  const kept = Object.entries(data).flatMap(
    ([key, value]): Array<[string, unknown]> =>
      key === 'fonts'
        ? []
        : key === 'assets' && Array.isArray(value)
          ? [[key, value.filter(embedded)]]
          : [[key, value]],
  )
  return Object.fromEntries(kept)
}

/** An asset Lottie need not fetch: a precomposition, or a `data:` image. */
const embedded = (asset: unknown): boolean => {
  if (typeof asset !== 'object' || asset === null) {
    return true
  }
  const path: unknown = Reflect.get(asset, 'p')
  return (
    path === undefined || (typeof path === 'string' && path.startsWith('data:'))
  )
}

/**
 * A Telegram animated sticker (TGS) is a gzipped Lottie JSON file,
 * Discord's is the JSON itself. This reads one from its object URL. Each use gets its own copy: Lottie may
 * change the data it plays.
 */
const animationData = (src: string): Promise<unknown> => {
  let data = parsed.get(src)
  if (data === undefined) {
    data = fetch(src)
      .then(async response => {
        const file = await response.blob()
        const start = new Uint8Array(await file.slice(0, 2).arrayBuffer())
        const zipped = start[0] === 0x1f && start[1] === 0x8b
        return new Response(
          zipped
            ? file.stream().pipeThrough(new DecompressionStream('gzip'))
            : file,
        ).json()
      })
      .then(selfContained)
      .catch((error: unknown) => {
        parsed.delete(src)
        throw error
      })
    parsed.set(src, data)
  }
  return data.then(value => structuredClone(value))
}

/**
 * Plays an animated sticker in this element, looping, as Telegram does;
 * paused while it is off screen. The light SVG player loads the first time
 * one plays. The element keeps its still picture until the animation draws.
 */
export const PlayLottie = Mount.makeStream(
  'PlayLottie',
  // `once`: it stops on its last picture, and says so.
  { args: { src: Schema.String, once: Schema.optional(Schema.Boolean) } },
  (node: HTMLElement, { src, once }) =>
    Stream.callback<'ended'>(
      Effect.fnUntraced(function* (queue) {
        let stopped = false
        let animation:
          | {
              readonly play: () => void
              readonly pause: () => void
              readonly destroy: () => void
            }
          | undefined
        let observer: IntersectionObserver | undefined
        const start = async () => {
          const [{ default: lottie }, data] = await Promise.all([
            import('lottie-web/build/player/lottie_light'),
            animationData(src),
          ])
          if (stopped || typeof data !== 'object' || data === null) {
            return
          }
          const item = lottie.loadAnimation({
            container: node,
            renderer: 'svg',
            loop: once !== true,
            autoplay: true,
            animationData: data,
            rendererSettings: { className: 'tg-lottie' },
          })
          animation = item
          item.addEventListener('complete', () => {
            Queue.offerUnsafe(queue, 'ended')
          })
          node.dataset['lottie'] = 'playing'
          observer = new IntersectionObserver(entries => {
            for (const entry of entries) {
              if (entry.isIntersecting) {
                item.play()
              } else {
                item.pause()
              }
            }
          })
          observer.observe(node)
        }
        yield* Effect.acquireRelease(
          Effect.sync(() => {
            start().catch(() => {
              // The still picture stays; nothing is waited for.
              Queue.offerUnsafe(queue, 'ended')
            })
          }),
          () =>
            Effect.sync(() => {
              stopped = true
              observer?.disconnect()
              animation?.destroy()
              delete node.dataset['lottie']
            }),
        )
      }),
    ),
)
