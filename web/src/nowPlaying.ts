/**
 * What plays, told to the system, and the system's buttons told to the page:
 * on Android a notification and the lock screen (`nowPlaying` in
 * MainActivity.kt, PlaybackService.kt), which also keeps the sound going
 * while the app is away; in the browser and on the desktop the Media Session
 * API, which the system shows its own controls for (MPRIS on Linux).
 */
import * as Effect from 'effect/Effect'
import * as Predicate from 'effect/Predicate'
import * as Queue from 'effect/Queue'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Mount } from 'effect/ui'

/** A button of the system's: `seek` with where to, in seconds. */
export type SystemButton =
  | { readonly action: 'play' | 'pause' | 'previous' | 'next' | 'stop' }
  | { readonly action: 'seek'; readonly to: number }

/** The event the Android app sends a button as. */
export const MEDIA_EVENT = 'crm:media'

const args = {
  title: Schema.String,
  artist: Schema.String,
  // A data: URL, or ''.
  cover: Schema.String,
  playing: Schema.Boolean,
  // Seconds.
  time: Schema.Number,
  duration: Schema.Number,
  rate: Schema.Number,
  previous: Schema.Boolean,
  next: Schema.Boolean,
}
const Playing = Schema.Struct(args)
type Playing = typeof Playing.Type

/** Whether the system needs telling: not for time passing as it should. */
export const worthTelling = (
  told: { readonly playing: Playing; readonly at: number } | undefined,
  now: Playing,
  at: number,
): boolean => {
  if (told === undefined) {
    return true
  }
  const { time, ...rest } = now
  const { time: before, ...known } = told.playing
  const expected =
    before + (told.playing.playing ? ((at - told.at) / 1000) * known.rate : 0)
  return (
    Object.entries(rest).some(
      ([key, value]) => Reflect.get(known, key) !== value,
    ) || Math.abs(time - expected) > 2
  )
}

/** A button from the Android app's event, or undefined. */
export const buttonFrom = (detail: unknown): SystemButton | undefined => {
  if (!Predicate.isObject(detail)) {
    return undefined
  }
  const action: unknown = Reflect.get(detail, 'action')
  const to: unknown = Reflect.get(detail, 'to')
  return action === 'seek'
    ? typeof to === 'number'
      ? { action, to }
      : undefined
    : action === 'play' ||
        action === 'pause' ||
        action === 'previous' ||
        action === 'next' ||
        action === 'stop'
      ? { action }
      : undefined
}

/** The Android app's side: undefined elsewhere. */
const androidCall = (name: string, ...values: ReadonlyArray<string>) => {
  const bridge: unknown = Reflect.get(globalThis, 'CrmAndroid')
  const call: unknown = Predicate.isObject(bridge)
    ? Reflect.get(bridge, name)
    : undefined
  if (typeof call !== 'function') {
    return false
  }
  Reflect.apply(call, bridge, values)
  return true
}

const session = (): MediaSession | undefined =>
  'mediaSession' in navigator ? navigator.mediaSession : undefined

const tell = (playing: Playing): void => {
  if (androidCall('nowPlaying', JSON.stringify(playing))) {
    return
  }
  const media = session()
  if (media === undefined) {
    return
  }
  if (
    media.metadata?.title !== playing.title ||
    media.metadata.artist !== playing.artist
  ) {
    media.metadata = new MediaMetadata({
      title: playing.title,
      artist: playing.artist,
      artwork: playing.cover === '' ? [] : [{ src: playing.cover }],
    })
  }
  media.playbackState = playing.playing ? 'playing' : 'paused'
  if (playing.duration > 0) {
    media.setPositionState?.({
      duration: playing.duration,
      playbackRate: playing.rate,
      position: Math.min(playing.time, playing.duration),
    })
  }
}

const ACTIONS = [
  ['play', 'play'],
  ['pause', 'pause'],
  ['previoustrack', 'previous'],
  ['nexttrack', 'next'],
  ['stop', 'stop'],
] as const

const handle = (
  action: MediaSessionAction,
  handler: MediaSessionActionHandler | null,
): void => {
  try {
    session()?.setActionHandler(action, handler)
  } catch {
    // An action this browser does not know.
  }
}

/** On the player's element while something is in it. */
export const NowPlaying = Mount.makeStream(
  'NowPlaying',
  { args },
  (node: HTMLElement, first, changes) =>
    Stream.callback<SystemButton>(
      Effect.fnUntraced(function* (queue) {
        const press = (button: SystemButton) => Queue.offerUnsafe(queue, button)
        const fromApp = (event: Event) => {
          const button =
            event instanceof CustomEvent ? buttonFrom(event.detail) : undefined
          if (button !== undefined) {
            press(button)
          }
        }
        yield* Effect.acquireRelease(
          Effect.sync(() => {
            node.ownerDocument.addEventListener(MEDIA_EVENT, fromApp)
            for (const [name, action] of ACTIONS) {
              handle(name, () => press({ action }))
            }
            handle('seekto', ({ seekTime }) => {
              if (typeof seekTime === 'number') {
                press({ action: 'seek', to: seekTime })
              }
            })
          }),
          () =>
            Effect.sync(() => {
              node.ownerDocument.removeEventListener(MEDIA_EVENT, fromApp)
              if (androidCall('nothingPlaying')) {
                return
              }
              for (const [name] of ACTIONS) {
                handle(name, null)
              }
              handle('seekto', null)
              const media = session()
              if (media !== undefined) {
                media.metadata = null
                media.playbackState = 'none'
              }
            }),
        )
        let told: { playing: Playing; at: number } | undefined
        const update = (playing: Playing) => {
          const at = Date.now()
          if (worthTelling(told, playing, at)) {
            told = { playing, at }
            tell(playing)
          }
        }
        update(first)
        yield* Stream.runForEach(changes, playing =>
          Effect.sync(() => update(playing)),
        ).pipe(Effect.forkScoped)
      }),
    ),
)
