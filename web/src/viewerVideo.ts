import * as Effect from 'effect/Effect'
import * as Queue from 'effect/Queue'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Mount } from 'effect/ui'

import {
  STUCK_AFTER_MS as OPENS_WITHIN_MS,
  isBusy,
  isStream,
  isUnsettled,
  letGo,
  mindsItself,
} from './mediaOpening'
import {
  fullScreenOf,
  setVolume,
  shownVolume,
  smallWindowOf,
  storeVolume,
  storedVolume,
} from './viewerWindow'
import { isSilent, onWebKitGtk, setSilent } from './webKitGtk'
import { english, t } from './words'

/**
 * What the viewer's video tells the page, each only when it changes: it
 * started playing (so the page pauses voice and round video messages: one
 * thing plays at a time), it played to its end, or the person wants it saved
 * as it does not play here.
 */
export type ViewerVideoEvent =
  | { readonly kind: 'playing' }
  | { readonly kind: 'ended' }
  // It does not play. The page may have another way to give it the file.
  | { readonly kind: 'failed' }
  | { readonly kind: 'save' }
  // Another app of the device's is to play it.
  | { readonly kind: 'open' }

/** The page's args: the video file, and the speed it starts at (1 if unset). */
export type ViewerVideoArgs = {
  readonly src: string
  readonly rate?: number | undefined
  /** Where it starts, in seconds: another size of one that played. */
  readonly from?: number | undefined
  /** The app is making the file playable: how far it is, in percent. */
  readonly making?: number | undefined
  /** Another app can be asked to play it. */
  readonly opens?: boolean | undefined
}

// The seek bar holds where the video is as a share of it, in this many
// steps, so it needs no length before the video has one.
export const SEEK_STEPS = 1000
// The arrow keys skip this far, in seconds.
export const SKIP_SECONDS = 5
// The controls fade this long after the last tap, click, move or key while
// the video plays.
export const HIDE_AFTER_MS = 2500
// A video that failed is opened again at once by the page now and then
// (`watchOpenings`): it is said to have failed only if it still has.
export const FAILED_AFTER_MS = 500
// A video that should play and has not moved for this long is said not to.
export const STUCK_AFTER_MS = 10_000
// One that plays while it downloads may wait this long for the network.
export const STREAM_STUCK_AFTER_MS = 40_000
// Less than this, in seconds, is not moving: the page nudges a video that
// stands still (`keepMoving`).
const MOVES_BY = 0.5
const WATCH_EVERY_MS = 1000
// A video that has played this long, in seconds, has shown a picture.
const BLIND_AFTER = 1
// The speed button's steps, as in Telegram.
export const RATES: ReadonlyArray<number> = [1, 1.5, 2]

const clamp = (value: number, low: number, high: number) =>
  Number.isFinite(value) ? Math.min(high, Math.max(low, value)) : low

// A length or time the maths can use: unknown (NaN), endless or negative
// counts as 0.
const known = (seconds: number) =>
  Number.isFinite(seconds) && seconds > 0 ? seconds : 0

const pad = (value: number) => value.toString().padStart(2, '0')

/**
 * A time as a player shows it: "0:07", "1:23", or "1:02:03" from an hour.
 * `longest` (the video's length) picks the form, so the time and the length
 * beside it read alike ("0:00:07 / 1:02:03"). Seconds are cut, not rounded,
 * so the time reaches the length only at the end.
 */
export const clockLabel = (seconds: number, longest = seconds): string => {
  const whole = Math.floor(known(seconds))
  const minutes = Math.floor(whole / 60)
  return Math.floor(known(longest)) < 3600 && whole < 3600
    ? `${minutes}:${pad(whole % 60)}`
    : `${Math.floor(whole / 3600)}:${pad(minutes % 60)}:${pad(whole % 60)}`
}

/** Where `time` is in a video `duration` long, from 0 to 1; 0 while its length is unknown. */
export const fractionOf = (time: number, duration: number): number => {
  const length = known(duration)
  return length === 0 ? 0 : clamp(time / length, 0, 1)
}

/** The time `fraction` of the way through a video `duration` long. */
export const timeAt = (fraction: number, duration: number): number =>
  known(duration) * clamp(fraction, 0, 1)

/** `time` moved by `delta` seconds, kept within the video. */
export const skipTo = (
  time: number,
  delta: number,
  duration: number,
): number => {
  const next = Math.max(0, known(time) + delta)
  const length = known(duration)
  return length === 0 ? next : Math.min(length, next)
}

/**
 * A seek to make now (`apply`, for `currentTime`), and the one waiting for
 * the seek in progress to end (`pending`).
 */
export type SeekStep = {
  readonly apply: number | undefined
  readonly pending: number | undefined
}

/**
 * A drag asks for a seek on every move. A video that is still seeking gets
 * the new target when that seek ends, and a later target replaces it, so
 * only the latest waits: the picture follows the finger as fast as the
 * video can seek, without a queue of stale seeks behind it.
 */
export const requestSeek = (seeking: boolean, target: number): SeekStep =>
  seeking
    ? { apply: undefined, pending: target }
    : { apply: target, pending: undefined }

/** A seek ended (`seeked`): make the waiting one, if any. */
export const finishSeek = (pending: number | undefined): SeekStep => ({
  apply: pending,
  pending: undefined,
})

/** The speed after `rate` on the speed button: 1×, 1.5×, 2×, then 1× again. */
export const nextRate = (rate: number): number =>
  RATES.find(step => step > rate) ?? RATES[0] ?? 1

/** "1×", "1.5×". */
export const rateLabel = (rate: number): string => `${rate}×`

/** What `bufferedUntil` reads of a media element's `buffered`. */
export interface Ranges {
  readonly length: number
  readonly start: (index: number) => number
  readonly end: (index: number) => number
}

/** How far the video is loaded from `time` on: the end of the loaded range holding it, or `time`. */
export const bufferedUntil = (ranges: Ranges, time: number): number => {
  for (let index = 0; index < ranges.length; index++) {
    if (ranges.start(index) <= time && time <= ranges.end(index)) {
      return ranges.end(index)
    }
  }
  return time
}

const percent = (fraction: number) =>
  `${(clamp(fraction, 0, 1) * 100).toFixed(2)}%`

/** The seek bar's track: white up to where the video is, then lighter as far as it is loaded, then faint. */
export const seekTrack = (played: number, loaded: number): string => {
  const at = percent(played)
  const until = percent(Math.max(played, loaded))
  return `linear-gradient(to right, #fff ${at}, rgba(255,255,255,0.5) ${at}, rgba(255,255,255,0.5) ${until}, rgba(255,255,255,0.22) ${until})`
}

// Icons, as in icons.ts: play and pause filled, the speaker drawn.
const PLAY_PATH =
  'M8 5.5v13a1 1 0 0 0 1.5.86l10.5-6.5a1 1 0 0 0 0-1.72L9.5 4.64A1 1 0 0 0 8 5.5z'
const PAUSE_PATH = 'M7 5h3.5v14H7zM13.5 5H17v14h-3.5z'
const SOUND_PATH =
  'M4 9.5h3.5L12 5.5v13l-4.5-4H4zM15.5 9.5a3.5 3.5 0 0 1 0 5M18 7a7 7 0 0 1 0 10'
const MUTED_PATH = 'M4 9.5h3.5L12 5.5v13l-4.5-4H4zM16 9.5l5 5M21 9.5l-5 5'

// The player fits the viewer's box (its `--tg-viewer-*`, or the screen),
// and is never smaller than its controls need: a very small video has them
// under it, not squeezed over its picture. With a mouse there is the volume
// bar too.
const ROOT =
  'tg-viewer-video relative flex w-fit min-h-[min(15rem,var(--tg-viewer-h,100dvh))] min-w-[min(22rem,var(--tg-viewer-w,100vw))] [@media(hover:hover)]:min-w-[min(29rem,var(--tg-viewer-w,100vw))] max-h-[var(--tg-viewer-h,100dvh)] max-w-[var(--tg-viewer-w,100vw)] items-center justify-center outline-none select-none [-webkit-tap-highlight-color:transparent]'
const VIDEO =
  'tg-viewer-media block max-h-[var(--tg-viewer-h,100dvh)] max-w-[var(--tg-viewer-w,100vw)] object-contain'
const BIG_PLAY =
  'pointer-events-none absolute top-1/2 left-1/2 flex size-16 -translate-x-1/2 -translate-y-1/2 items-center justify-center rounded-tg-round bg-black/45 text-white transition-opacity duration-200'
// The shade under the controls, so white reads on a light picture.
const SHADE =
  'pointer-events-none absolute inset-x-0 bottom-0 h-28 max-h-full bg-[linear-gradient(transparent,rgba(0,0,0,0.6))] transition-opacity duration-300'
const BAR =
  'tg-viewer-video-controls absolute inset-x-0 bottom-0 flex touch-none flex-col px-3 pb-1 text-white transition-opacity duration-300'
// A thin track with a round handle, in Chrome (and Android's WebView) and
// Firefox; the track's colours come from `--tg-seek` (`seekTrack`).
const SEEK = [
  'tg-viewer-video-seek block h-6 w-full cursor-pointer touch-none appearance-none rounded bg-transparent focus-visible:outline-2 focus-visible:outline-white/50',
  '[&::-webkit-slider-runnable-track]:h-1 [&::-webkit-slider-runnable-track]:rounded-full [&::-webkit-slider-runnable-track]:[background:var(--tg-seek,rgba(255,255,255,0.22))]',
  '[&::-webkit-slider-thumb]:-mt-[5px] [&::-webkit-slider-thumb]:size-3.5 [&::-webkit-slider-thumb]:appearance-none [&::-webkit-slider-thumb]:rounded-full [&::-webkit-slider-thumb]:bg-white',
  '[&::-moz-range-track]:h-1 [&::-moz-range-track]:rounded-full [&::-moz-range-track]:[background:var(--tg-seek,rgba(255,255,255,0.22))]',
  '[&::-moz-range-thumb]:size-3.5 [&::-moz-range-thumb]:rounded-full [&::-moz-range-thumb]:border-0 [&::-moz-range-thumb]:bg-white',
].join(' ')
const ROW = 'flex items-center gap-1 max-[350px]:gap-0'
const BUTTON =
  'flex size-10 shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent p-0 text-white hover:bg-white/15'
const TIME =
  'shrink-0 px-1 text-[13px] whitespace-nowrap tabular-nums opacity-90'
const SPEED =
  'h-8 min-w-11 shrink-0 cursor-pointer rounded-tg-pill border-0 bg-transparent px-2 text-[13px] font-semibold text-white tabular-nums hover:bg-white/15'
// Over the picture, and wider than a video of unknown size.
export const NOTE =
  'tg-viewer-video-note absolute top-1/2 left-1/2 flex w-max max-w-[80vw] -translate-x-1/2 -translate-y-1/2 flex-col items-center gap-2 rounded-tg-card bg-black/75 px-5 py-4 text-center text-[15px] text-white'
export const NOTE_BUTTON =
  'h-9 cursor-pointer rounded-tg-pill border-0 bg-white/20 px-4 text-[14px] font-semibold text-white hover:bg-white/30'
export const NOTE_WORDS = english("This video doesn't play here.")
// Its sound plays, and its picture is in a format this browser has not.
export const NOTE_BLIND = english('Only the sound plays here.')
export const NOTE_MAKING = english('Getting it ready to play… {percent}%')
export const NOTE_OPEN = english('Open in another app')
export const NOTE_SAVE = english('Save video')
// The controls while hidden.
const FADED = 'opacity-0'
const INERT = 'pointer-events-none'
const NO_CURSOR = 'cursor-none'

// Events that stay in the controls: the viewer behind them must not take a
// drag on the seek bar for a swipe, or a tap for a click on its backdrop.
const CONTROL_EVENTS = [
  'pointerdown',
  'pointermove',
  'pointerup',
  'pointercancel',
  'touchstart',
  'touchmove',
  'touchend',
  'touchcancel',
  'mousedown',
  'mouseup',
  'dblclick',
] as const

const FULL_PATH = 'M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5'
const LEAVE_FULL_PATH = 'M9 4v5H4M20 9h-5V4M15 20v-5h5M4 15h5v5'
const SMALL_PATH = 'M3.5 5.5h17v13h-17zM12.5 12.5h5.5v3.5h-5.5z'
// With a mouse only: a phone has keys for it.
const VOLUME =
  'tg-viewer-video-volume hidden h-6 w-20 min-w-0 cursor-pointer accent-white [@media(hover:hover)]:block'

const SVG = 'http://www.w3.org/2000/svg'

const icon = (
  doc: Document,
  d: string,
  filled: boolean,
  size = 'size-6',
): SVGSVGElement => {
  const svg = doc.createElementNS(SVG, 'svg')
  const attrs: Record<string, string> = filled
    ? { fill: 'currentColor' }
    : {
        fill: 'none',
        stroke: 'currentColor',
        'stroke-width': '1.8',
        'stroke-linecap': 'round',
        'stroke-linejoin': 'round',
      }
  for (const [name, value] of Object.entries({
    viewBox: '0 0 24 24',
    class: size,
    'aria-hidden': 'true',
    ...attrs,
  })) {
    svg.setAttribute(name, value)
  }
  const path = doc.createElementNS(SVG, 'path')
  path.setAttribute('d', d)
  svg.append(path)
  return svg
}

const element = <K extends keyof HTMLElementTagNameMap>(
  doc: Document,
  tag: K,
  className: string,
  attrs: Record<string, string> = {},
): HTMLElementTagNameMap[K] => {
  const made = doc.createElement(tag)
  made.className = className
  for (const [name, value] of Object.entries(attrs)) {
    made.setAttribute(name, value)
  }
  return made
}

const stop = (event: Event) => event.stopPropagation()

/** A player built in an element: `update` takes the page's new args, `dispose` takes it all away. */
export interface ViewerVideoPlayer {
  readonly update: (args: ViewerVideoArgs) => void
  readonly dispose: () => void
}

/** How often a file of the page's own is opened, in WebKitGTK. */
const OPENINGS = 3

/**
 * The viewer's video player in `node` (`playerIn`). In WebKitGTK it is built
 * anew when its file is to change while it still opens or seeks, or does not
 * open: that one may not be closed yet (`letGo` in mediaOpening.ts).
 */
export const attachViewerVideo = (
  node: HTMLElement,
  first: ViewerVideoArgs,
  emit: (event: ViewerVideoEvent) => void,
  webKitGtk = onWebKitGtk(),
): ViewerVideoPlayer => {
  let args = first
  let timer: ReturnType<typeof setTimeout> | undefined
  const build = () => {
    const made = playerIn(node, args, emit, webKitGtk)
    if (webKitGtk) {
      mindsItself(made.video)
    }
    return made
  }
  let player = build()
  const anew = () => {
    player.dispose()
    player = build()
  }
  const watch = (openings: number) => {
    clearTimeout(timer)
    if (!webKitGtk || !args.src.startsWith('blob:') || openings >= OPENINGS) {
      return
    }
    const { video } = player
    const again = () => {
      if (video === player.video && video.readyState === 0) {
        anew()
        watch(openings + 1)
      }
    }
    video.addEventListener('error', again, { once: true })
    timer = setTimeout(() => {
      if (isUnsettled(video)) {
        again()
      }
    }, OPENS_WITHIN_MS)
  }
  watch(1)
  return {
    update: next => {
      const changes = next.src !== args.src
      args = next
      if (webKitGtk && changes && isBusy(player.video)) {
        anew()
      } else {
        player.update(next)
      }
      if (changes) {
        watch(1)
      }
    },
    dispose: () => {
      clearTimeout(timer)
      player.dispose()
    },
  }
}

/**
 * Builds the viewer's video player in `node`: the `<video>`, and over its
 * bottom Telegram's controls (play or pause, the time, a seek bar, speed and
 * sound), which fade while it plays untouched. Dragging the seek bar shows
 * the picture under the handle as it goes. `emit` hears `ViewerVideoEvent`s.
 * `ViewerVideo` is the same as a mount; this is it without Effect, for tests.
 */
const playerIn = (
  node: HTMLElement,
  first: ViewerVideoArgs,
  emit: (event: ViewerVideoEvent) => void,
  webKitGtk: boolean,
): ViewerVideoPlayer & { readonly video: HTMLVideoElement } => {
  const doc = node.ownerDocument
  const view = doc.defaultView ?? window
  const root = element(doc, 'div', ROOT, {
    tabindex: '0',
    role: 'group',
    'aria-label': t('Video player'),
  })
  const video = element(doc, 'video', VIDEO, {
    playsinline: '',
    autoplay: '',
    preload: 'auto',
  })
  const big = element(doc, 'div', `${BIG_PLAY} ${FADED}`, {
    'aria-hidden': 'true',
  })
  big.append(icon(doc, PLAY_PATH, true, 'size-8 translate-x-[2px]'))
  const shade = element(doc, 'div', SHADE)
  const bar = element(doc, 'div', BAR, {
    role: 'group',
    'aria-label': t('Video controls'),
    'data-no-swipe': '',
  })
  const seek = element(doc, 'input', SEEK, {
    type: 'range',
    min: '0',
    max: String(SEEK_STEPS),
    step: 'any',
    'aria-label': t('Seek'),
  })
  seek.value = '0'
  const playButton = element(doc, 'button', BUTTON, { type: 'button' })
  const time = element(doc, 'span', TIME)
  const speed = element(doc, 'button', SPEED, { type: 'button' })
  const mute = element(doc, 'button', BUTTON, { type: 'button' })
  const volume = element(doc, 'input', VOLUME, {
    type: 'range',
    min: '0',
    max: '1',
    step: '0.05',
    'aria-label': t('Volume'),
  })
  const small = smallWindowOf(video)
  const smallButton = element(doc, 'button', BUTTON, {
    type: 'button',
    'aria-label': t('Picture in picture'),
  })
  smallButton.append(icon(doc, SMALL_PATH, false))
  const fullButton = element(doc, 'button', BUTTON, { type: 'button' })
  const showFull = (isFull: boolean) => {
    fullButton.setAttribute(
      'aria-label',
      isFull ? t('Leave full screen') : t('Full screen'),
    )
    fullButton.replaceChildren(
      icon(doc, isFull ? LEAVE_FULL_PATH : FULL_PATH, false),
    )
    // The viewer's box leaves room for its own bars.
    for (const [name, size] of [
      ['--tg-viewer-h', '100dvh'],
      ['--tg-viewer-w', '100vw'],
    ] as const) {
      if (isFull) {
        root.style.setProperty(name, size)
      } else {
        root.style.removeProperty(name)
      }
    }
  }
  const full = fullScreenOf(root, showFull)
  showFull(false)
  const row = element(doc, 'div', ROW)
  row.append(
    playButton,
    time,
    element(doc, 'span', 'flex-1'),
    speed,
    mute,
    volume,
    ...(small === undefined ? [] : [smallButton]),
    ...(full === undefined ? [] : [fullButton]),
  )
  bar.append(seek, row)
  const saveButton = element(doc, 'button', NOTE_BUTTON, { type: 'button' })
  saveButton.textContent = t(NOTE_SAVE)
  const openButton = element(doc, 'button', NOTE_BUTTON, { type: 'button' })
  openButton.textContent = t(NOTE_OPEN)
  const note = element(doc, 'div', NOTE, { role: 'alert' })
  const words = element(doc, 'span', '')
  words.textContent = t(NOTE_WORDS)
  note.append(words, ...(first.opens === true ? [openButton] : []), saveButton)
  root.append(video, big, shade, bar)
  node.append(root)

  let args = first
  let disposed = false
  // A drag on the seek bar: the video pauses under it, and plays on after
  // if it played before (`resume`), once its last seek is done.
  let dragging = false
  let resume = false
  let resumeOnSeeked = false
  // The pause of a drag, which the page is not told of.
  let quietPause = false
  // Where the bar shows while a drag or a waiting seek leads the video.
  let target = 0
  let pending: number | undefined
  // What the page was told last.
  let announced = false
  let finished = false
  // Paused by a tap, its end, or a browser that would not play it: the big
  // play button shows. Not while it starts.
  let idle = false
  let shown = true
  let overControls = false
  let byKeyboard = false
  // A touch on the hidden controls only shows them.
  let revealOnly = false
  let hideTimer: number | undefined
  // It does not play, and the page says so.
  let failed = false
  // Only its sound does.
  let blind = false
  let failTimer: number | undefined
  let watchTimer: number | undefined
  // When it last moved, and where to.
  let movedAt = 0
  let movedTo = 0
  let frame: number | undefined
  let lastLabel = ''
  let lastPaused: boolean | undefined
  let lastMuted: boolean | undefined

  const send = (event: ViewerVideoEvent) => {
    if (!disposed) {
      emit(event)
    }
  }
  const playing = () => !video.paused && !video.ended
  const shownTime = () =>
    dragging || pending !== undefined ? target : video.currentTime

  const render = () => {
    const length = video.duration
    const now = shownTime()
    const played = fractionOf(now, length)
    if (!dragging) {
      seek.value = String(played * SEEK_STEPS)
    }
    seek.style.setProperty(
      '--tg-seek',
      seekTrack(played, fractionOf(bufferedUntil(video.buffered, now), length)),
    )
    const label = `${clockLabel(now, length)} / ${clockLabel(length)}`
    if (label !== lastLabel) {
      lastLabel = label
      time.textContent = label
      seek.setAttribute(
        'aria-valuetext',
        t('{at} of {length}', {
          at: clockLabel(now, length),
          length: clockLabel(length),
        }),
      )
    }
    // A drag's own pause shows as playing.
    const paused = dragging
      ? !resume
      : (video.paused || video.ended) && !resumeOnSeeked
    if (paused !== lastPaused) {
      lastPaused = paused
      playButton.setAttribute('aria-label', paused ? t('Play') : t('Pause'))
      playButton.replaceChildren(
        icon(doc, paused ? PLAY_PATH : PAUSE_PATH, true),
      )
    }
    big.classList.toggle(FADED, !(idle && paused) || failed)
    const silenced = isSilent(video)
    if (silenced !== lastMuted) {
      lastMuted = silenced
      mute.setAttribute(
        'aria-label',
        silenced ? t('Unmute##sound') : t('Mute##sound'),
      )
      mute.replaceChildren(icon(doc, silenced ? MUTED_PATH : SOUND_PATH, false))
    }
    volume.value = String(shownVolume(video))
  }

  const sayNote = () => {
    const { making } = args
    words.textContent =
      making === undefined
        ? t(blind ? NOTE_BLIND : NOTE_WORDS)
        : t(NOTE_MAKING, { percent: making })
    saveButton.hidden = making !== undefined
    openButton.hidden = making !== undefined
  }
  const setBlind = (value: boolean) => {
    if (blind === value) {
      return
    }
    blind = value
    sayNote()
    if (value) {
      // Under the controls: the sound can be paused and sought.
      root.insertBefore(note, shade)
      send({ kind: 'failed' })
    } else {
      note.remove()
    }
  }
  const setFailed = (value: boolean) => {
    if (failed === value) {
      return
    }
    failed = value
    setBlind(false)
    if (value) {
      // There is nothing to play or seek: its controls would lie over the
      // note, and its button.
      shade.remove()
      bar.remove()
      // Gone from under the pointer, which it is not told of.
      overControls = false
      root.append(note)
      send({ kind: 'failed' })
    } else {
      note.remove()
      root.append(shade, bar)
    }
    reveal()
    render()
  }
  // Playing, or about to, it moves on. One that does not is not left to
  // look as if it were still starting.
  const watch = () => {
    const now = view.performance.now()
    if (
      video.paused ||
      video.ended ||
      dragging ||
      Math.abs(video.currentTime - movedTo) >= MOVES_BY
    ) {
      movedAt = now
      movedTo = video.currentTime
      if (video.error === null) {
        setFailed(false)
        if (video.currentTime >= BLIND_AFTER && !video.seeking) {
          setBlind(video.videoWidth === 0)
        }
      }
    } else if (
      now - movedAt >=
      (isStream(args.src) ? STREAM_STUCK_AFTER_MS : STUCK_AFTER_MS)
    ) {
      setFailed(true)
    }
  }
  const onError = () => {
    view.clearTimeout(failTimer)
    failTimer = view.setTimeout(() => {
      if (video.error !== null) {
        setFailed(true)
      }
    }, FAILED_AFTER_MS)
  }

  const renderRate = () => {
    const label = rateLabel(video.playbackRate)
    speed.textContent = label
    speed.setAttribute(
      'aria-label',
      t('Playback speed {rate}', { rate: label }),
    )
  }

  // While it plays the bar moves every frame, not only at `timeupdate`
  // (four times a second).
  const tick = () => {
    frame = undefined
    render()
    if (playing()) {
      frame = view.requestAnimationFrame(tick)
    }
  }
  const ticking = () => {
    if (frame === undefined) {
      frame = view.requestAnimationFrame(tick)
    }
  }

  const setShown = (value: boolean) => {
    if (shown === value) {
      return
    }
    shown = value
    shade.classList.toggle(FADED, !value)
    bar.classList.toggle(FADED, !value)
    bar.classList.toggle(INERT, !value)
    root.classList.toggle(NO_CURSOR, !value)
  }
  const hideIfIdle = () => {
    hideTimer = undefined
    const focused = doc.activeElement
    if (
      playing() &&
      !failed &&
      !dragging &&
      !overControls &&
      !(byKeyboard && focused !== null && bar.contains(focused))
    ) {
      setShown(false)
    }
  }
  const scheduleHide = () => {
    if (hideTimer !== undefined) {
      view.clearTimeout(hideTimer)
      hideTimer = undefined
    }
    if (playing() && !dragging) {
      hideTimer = view.setTimeout(hideIfIdle, HIDE_AFTER_MS)
    }
  }
  const reveal = () => {
    setShown(true)
    scheduleHide()
  }

  const play = () => {
    video.play().catch(() => {
      // Not allowed to play with sound yet (or paused before it began):
      // the big play button asks for a tap.
      idle = video.paused
      reveal()
      render()
    })
  }
  const toggle = () => {
    if (resumeOnSeeked) {
      // Paused for a seek, but it shows as playing: it stays paused.
      resumeOnSeeked = false
      idle = true
      render()
    } else if (video.paused || video.ended) {
      play()
    } else {
      video.pause()
    }
  }
  const applySeek = (step: SeekStep) => {
    pending = step.pending
    if (step.apply !== undefined) {
      video.currentTime = step.apply
    }
  }
  const seekTo = (to: number) => {
    target = to
    applySeek(requestSeek(video.seeking, to))
    render()
  }
  const playOn = () => {
    if (pending === undefined && !video.seeking) {
      if (!video.ended) {
        play()
      }
    } else {
      resumeOnSeeked = true
    }
  }

  const endDrag = () => {
    if (!dragging) {
      return
    }
    dragging = false
    view.removeEventListener('pointerup', endDrag, true)
    view.removeEventListener('pointercancel', endDrag, true)
    // A target whose seek never ended (the browser dropped it) goes now.
    if (pending !== undefined && !video.seeking) {
      applySeek(finishSeek(pending))
    }
    if (resume) {
      resume = false
      playOn()
    }
    render()
    scheduleHide()
  }
  const startDrag = (event: PointerEvent) => {
    // A right click is no drag.
    if (dragging || event.button > 0) {
      return
    }
    target = shownTime()
    resume = playing() || resumeOnSeeked
    resumeOnSeeked = false
    dragging = true
    if (playing()) {
      quietPause = true
      video.pause()
    }
    // Captured on the window: the controls keep their events to themselves.
    view.addEventListener('pointerup', endDrag, true)
    view.addEventListener('pointercancel', endDrag, true)
    reveal()
    render()
  }

  const onInput = () => {
    if (known(video.duration) === 0) {
      render()
      return
    }
    seekTo(timeAt(Number(seek.value) / SEEK_STEPS, video.duration))
  }
  const onSeeked = () => {
    applySeek(finishSeek(pending))
    if (
      pending === undefined &&
      !video.seeking &&
      resumeOnSeeked &&
      !dragging
    ) {
      resumeOnSeeked = false
      if (!video.ended) {
        play()
      }
    }
    render()
  }
  const onPlay = () => {
    idle = false
    finished = false
    if (!announced) {
      announced = true
      send({ kind: 'playing' })
    }
    ticking()
    render()
    scheduleHide()
  }
  const onPause = () => {
    if (quietPause) {
      quietPause = false
      render()
      return
    }
    announced = false
    idle = true
    reveal()
    render()
  }
  const onEnded = () => {
    announced = false
    idle = true
    if (!finished) {
      finished = true
      send({ kind: 'ended' })
    }
    reveal()
    render()
  }
  const onKey = (event: KeyboardEvent) => {
    // One that does not play leaves its keys to the viewer.
    if (failed || event.ctrlKey || event.metaKey || event.altKey) {
      return
    }
    byKeyboard = true
    if (event.key === ' ') {
      // A focused button takes Space itself.
      if (
        event.target instanceof Element &&
        event.target.closest('button') !== null
      ) {
        reveal()
        return
      }
      if (!event.repeat) {
        toggle()
      }
    } else if (event.key === 'f' && full !== undefined) {
      full.toggle()
    } else if (
      event.target === volume &&
      (event.key === 'ArrowLeft' || event.key === 'ArrowRight')
    ) {
      // The volume bar moves by its own keys; the viewer has none of them.
      event.stopPropagation()
      reveal()
      return
    } else if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
      // Paused for the seek, as a drag is: WebKitGTK takes seconds to seek
      // a video that plays, and a moment one that is paused.
      if (playing() && !dragging) {
        quietPause = true
        resumeOnSeeked = true
        video.pause()
      }
      seekTo(
        skipTo(
          shownTime(),
          event.key === 'ArrowLeft' ? -SKIP_SECONDS : SKIP_SECONDS,
          video.duration,
        ),
      )
    } else {
      reveal()
      return
    }
    // The viewer's own keys (the arrows step through its media) stay out.
    event.preventDefault()
    event.stopPropagation()
    reveal()
  }
  const onRootPointerDown = (event: PointerEvent) => {
    byKeyboard = false
    revealOnly = event.pointerType !== 'mouse' && !shown
    reveal()
  }
  const onVideoClick = () => {
    if (revealOnly) {
      revealOnly = false
      return
    }
    if (!failed) {
      toggle()
    }
  }
  const onOverControls = (event: PointerEvent) => {
    if (event.pointerType === 'mouse') {
      overControls = event.type === 'pointerenter'
      if (!overControls) {
        scheduleHide()
      }
    }
  }
  const applyRate = (rate: number) => {
    // Loading a file resets `playbackRate` to `defaultPlaybackRate`.
    video.defaultPlaybackRate = rate
    video.playbackRate = rate
    renderRate()
  }
  // Where a file just opened goes to once its length is known.
  let startAt = 0
  const load = (src: string, from = 0) => {
    startAt = from
    pending = undefined
    resumeOnSeeked = false
    target = 0
    announced = false
    finished = false
    idle = false
    view.clearTimeout(failTimer)
    movedAt = view.performance.now()
    movedTo = 0
    setFailed(false)
    if (src === '') {
      video.removeAttribute('src')
      video.load()
    } else {
      video.src = src
      play()
    }
    render()
  }

  // Paused for the seek, as for the arrow keys.
  const onLength = () => {
    const from = startAt
    startAt = 0
    if (from <= 0) {
      return
    }
    if (playing()) {
      quietPause = true
      resumeOnSeeked = true
      video.pause()
    }
    seekTo(clamp(from, 0, known(video.duration)))
  }

  video.addEventListener('loadedmetadata', onLength)
  video.addEventListener('play', onPlay)
  video.addEventListener('pause', onPause)
  video.addEventListener('ended', onEnded)
  video.addEventListener('seeked', onSeeked)
  video.addEventListener('error', onError)
  video.addEventListener('ratechange', renderRate)
  for (const type of [
    'timeupdate',
    'durationchange',
    'loadedmetadata',
    'progress',
    'volumechange',
  ]) {
    video.addEventListener(type, render)
  }
  video.addEventListener('click', onVideoClick)
  seek.addEventListener('pointerdown', startDrag)
  seek.addEventListener('input', onInput)
  seek.addEventListener('change', endDrag)
  playButton.addEventListener('click', toggle)
  speed.addEventListener('click', () => applyRate(nextRate(video.playbackRate)))
  mute.addEventListener('click', () => {
    const sounds = isSilent(video)
    setSilent(video, !sounds)
    if (sounds) {
      setVolume(video, storedVolume())
    }
    render()
  })
  volume.addEventListener('input', () => {
    setVolume(video, Number(volume.value))
    storeVolume(video.volume)
    render()
  })
  smallButton.addEventListener('click', () => small?.toggle())
  fullButton.addEventListener('click', () => full?.toggle())
  saveButton.addEventListener('click', () => send({ kind: 'save' }))
  openButton.addEventListener('click', () => send({ kind: 'open' }))
  bar.addEventListener('pointerenter', onOverControls)
  bar.addEventListener('pointerleave', onOverControls)
  for (const type of CONTROL_EVENTS) {
    bar.addEventListener(type, stop)
  }
  // In the capture phase: the controls stop their pointer events on the way up.
  root.addEventListener('pointerdown', onRootPointerDown, true)
  root.addEventListener('pointermove', reveal, true)
  root.addEventListener('keydown', onKey)
  root.addEventListener('focusin', reveal)
  // A click anywhere on the player is the player's, not the viewer's
  // backdrop's.
  root.addEventListener('click', stop)

  setVolume(video, storedVolume())
  applyRate(first.rate ?? 1)
  load(first.src, first.from)
  watchTimer = view.setInterval(watch, WATCH_EVERY_MS)

  return {
    video,
    update: next => {
      if (next.src !== args.src) {
        load(next.src, next.from)
      }
      if (next.rate !== undefined && next.rate !== args.rate) {
        applyRate(next.rate)
      }
      const said = next.making !== args.making
      args = next
      if (said) {
        sayNote()
      }
    },
    dispose: () => {
      disposed = true
      view.clearTimeout(failTimer)
      view.clearInterval(watchTimer)
      if (hideTimer !== undefined) {
        view.clearTimeout(hideTimer)
      }
      if (frame !== undefined) {
        view.cancelAnimationFrame(frame)
      }
      view.removeEventListener('pointerup', endDrag, true)
      view.removeEventListener('pointercancel', endDrag, true)
      small?.dispose()
      full?.dispose()
      letGo(video, webKitGtk)
      root.remove()
    },
  }
}

/**
 * The media viewer's video player, as in Telegram: the element it is on
 * (which the view leaves empty) gets the `<video>` and its controls.
 * Dragging the seek bar moves the picture with the handle. It plays from
 * `src` at `rate` (1, 1.5 or 2; its speed button changes it from there),
 * and reports `ViewerVideoEvent`s. Removing the element stops it.
 */
export const ViewerVideo = Mount.makeStream(
  'ViewerVideo',
  {
    args: {
      src: Schema.String,
      rate: Schema.optional(Schema.Number),
      from: Schema.optional(Schema.Number),
      making: Schema.optional(Schema.Number),
      opens: Schema.optional(Schema.Boolean),
    },
  },
  (node: HTMLElement, first, changes) =>
    Stream.callback<ViewerVideoEvent>(
      Effect.fnUntraced(function* (queue) {
        const player = yield* Effect.acquireRelease(
          Effect.sync(() =>
            attachViewerVideo(node, first, event => {
              Queue.offerUnsafe(queue, event)
            }),
          ),
          player => Effect.sync(() => player.dispose()),
        )
        yield* Stream.runForEach(changes, next =>
          Effect.sync(() => player.update(next)),
        ).pipe(Effect.forkScoped)
      }),
    ),
)
