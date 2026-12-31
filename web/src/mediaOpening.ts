import { onWebKitGtk } from './webKitGtk'
import { fileOfStream } from './webStream'
import { t } from './words'

/*
 * Opening, playing and closing media files in the Linux app. WebKitGTK
 * 2.54.1 has three faults there.
 *
 * - A file of the page's own (a `blob:` address) past 2 MiB now and then
 *   does not open: the player reads it through a 2 MiB ring, whose start is
 *   written over while the player still counts on it. It fails, or never
 *   loads, and opens when tried again. What the network sends is served to
 *   the page instead (`servedMediaUrl` in telegram.ts); a file being sent is
 *   not.
 * - A file can stop for good while it plays, mostly at its start: the player
 *   pauses to buffer and never plays on. It says it plays, and all its data
 *   is there. Two threads of GStreamer's download buffer say how full it is,
 *   and what one says can come late: "16 %" after "100 %". When the download
 *   ends right then, nothing puts that right (`GstCacheDownloadComplete` in
 *   `MediaPlayerPrivateGStreamer::handleMessage`), and that player pauses
 *   again each time it is played, or sought. Only another player helps: the
 *   file is opened again where it was (`openAgain`). A pause that only came
 *   at a bad moment is over once it is played again (`playAgain`).
 * - Closing a file while its first data comes in, at the start or after a
 *   seek, freezes the whole page: the page waits for the player's thread,
 *   which holds a pad while it tells the page of the file's tracks
 *   (`handleStreamCollectionMessage`) and waits for the page. No clock tells
 *   when that is over: on a busy machine it takes many seconds. So a file
 *   that has not shown its first data is never closed for having taken long.
 *   It is kept aside, unseen and unheard, until its data comes (`letGo`), and
 *   what needs it sooner opens it a second time beside it. An error is no
 *   end either: the player's thread can tell of the tracks right after it,
 *   and closing a file 10 ms after its error froze the page. So one that
 *   failed is kept aside too, and is not loaded again. What waits aside is
 *   closed only past `ASIDE_LIMIT`. Nothing else ends a player: every way a
 *   page has makes WebKit take it down on the page's own thread, the garbage
 *   collector's too, so those aside are held on to.
 */

/** How long a file may take to open before it is opened a second time, in
 *  another player beside the first. */
export const STUCK_AFTER_MS = 10_000
/** How many files that are done with, and never showed anything, are kept.
 *  Past that, those kept for `ASIDE_FOR_MS` are closed, the oldest first: a
 *  player that has had so long is stuck or done, not busy. Younger ones stay,
 *  however many: closing those is what freezes the page. */
export const ASIDE_LIMIT = 8
export const ASIDE_FOR_MS = 300_000
/** How long a file that plays may stand still before it is nudged: played
 *  again, or opened again. Longer when that did not help twice, up to `NUDGE_SLOWED` times. */
export const NUDGE_AFTER_MS = 1_500
const NUDGE_SLOWED = 4
/** The same for a file from the network that has not moved since its start
 *  or a seek: it may be decoding all from its last whole picture on, seconds
 *  for a big video on a slow machine. */
export const NUDGE_AFTER_SEEK_MS = 3_000
/** The same for a file still coming from the network (`isStream`) with
 *  nothing more to play: it waits for that. */
export const NUDGE_STREAM_AFTER_MS = 20_000
/** A jump of at least this, in seconds, between two looks is a seek. */
const JUMPED_BY = 2
/** How near its ends, in seconds, what is there of a file must come for it to
 *  be all there. */
const WHOLE_WITHIN = 0.1
/** What counts as moving on, in seconds. */
const MOVED_BY = 0.5
const LOOK_EVERY_MS = 500
/** How long a file is paused to be played again: the player takes a moment
 *  to pause, and played again at once it may not notice. */
export const PAUSED_FOR_MS = 300
/** How often a file is opened before giving up. */
const OPENINGS = 3

// HTMLMediaElement's NETWORK_LOADING, NETWORK_NO_SOURCE and HAVE_FUTURE_DATA.
const LOADING = 2
const NO_SOURCE = 3
const FUTURE_DATA = 3

/** Whether a file plays while it downloads (`playableUrl`). */
export const isStream = (src: string): boolean =>
  /^http:\/\/(?:127\.0\.0\.1:\d+\/[^/]+|tdfile\.localhost)\/play\//.test(src) ||
  fileOfStream(src) !== undefined

/** Whether nothing of the file has come in yet. */
const isOpening = (media: HTMLMediaElement) =>
  media.readyState === 0 && media.networkState === LOADING

/** Whether the file's first data is still to come: it is opening, or seeking.
 *  One whose address was set just now has no source yet, and no error. */
export const isUnsettled = (media: HTMLMediaElement): boolean =>
  media.hasAttribute('src') &&
  (media.seeking ||
    (media.readyState < 2 &&
      (media.networkState === LOADING ||
        (media.networkState === NO_SOURCE && media.error === null))))

/** Whether the file failed before its first data: its player may still be at
 *  work. */
const hasFailed = (media: HTMLMediaElement) =>
  media.error !== null && media.readyState < 2

/** Whether taking the element's file away now can freeze WebKitGTK. */
export const isBusy = (media: HTMLMediaElement): boolean =>
  isUnsettled(media) || hasFailed(media)

// What is being let go of, once its file is open, and since when. The oldest
// comes first.
const leaving = new Map<HTMLMediaElement, number>()

// What plays or is measured outside the document, until it is let go of.
const apart = new Set<HTMLMediaElement>()

/** Marks a media element that is never put in the document, where
 *  `letGoOfAll` would not find it. `letGo` ends it. */
export const apartFromPage = <M extends HTMLMediaElement>(media: M): M => {
  apart.add(media)
  return media
}

/** Resolves once the file set as the element's `src` is open: its metadata
 *  read, or its first frame there. Rejects when it cannot be opened. One that
 *  neither opens nor fails is waited for: see `firstOf` in mediaFacts.ts. */
export const opened = (
  media: HTMLMediaElement,
  until: 'loadedmetadata' | 'loadeddata',
): Promise<void> =>
  new Promise((resolve, reject) => {
    const settle = (finish: () => void) => {
      media.removeEventListener(until, onOpen)
      media.removeEventListener('error', onError)
      finish()
    }
    const onOpen = () => settle(resolve)
    const onError = () =>
      settle(() => reject(new Error(t('The file did not open.'))))
    media.addEventListener(until, onOpen)
    media.addEventListener('error', onError)
  })

/** Runs `then` once a file that is opening or seeking has settled, and tells
 *  whether it failed. Gives what stops the wait. */
const onceSettled = (
  media: HTMLMediaElement,
  then: (failed: boolean) => void,
): (() => void) => {
  const events = ['loadeddata', 'seeked', 'error']
  const stop = () => {
    for (const event of events) {
      media.removeEventListener(event, look)
    }
  }
  const look = (event: Event) => {
    if (event.type === 'error' || !isUnsettled(media)) {
      stop()
      then(event.type === 'error')
    }
  }
  for (const event of events) {
    media.addEventListener(event, look)
  }
  return stop
}

/** Pauses a file that plays and plays it again, and runs `then` after. The
 *  page is not told of the pause: it would take it for the user's. */
const playAgain = (media: HTMLMediaElement, then: () => void) => {
  const { src } = media
  const untold = (event: Event) => event.stopImmediatePropagation()
  media.addEventListener('pause', untold, true)
  media.pause()
  setTimeout(() => {
    media.removeEventListener('pause', untold, true)
    // It may have been closed, or given another file.
    if (media.src === src && media.hasAttribute('src') && !leaving.has(media)) {
      media.play().catch(() => undefined)
    }
    then()
  }, PAUSED_FOR_MS)
}

/** Opens a file anew in the same element, where it was, and plays it on. Only
 *  for one that is settled: see the last fault above. */
const openAgain = (media: HTMLMediaElement) => {
  const { currentTime, playbackRate } = media
  media.load()
  // It goes there once it is open.
  media.currentTime = currentTime
  media.playbackRate = playbackRate
  media.play().catch(() => undefined)
}

/** Whether all of a file is there. */
const isWhole = ({ buffered, duration }: HTMLMediaElement) =>
  buffered.length === 1 &&
  buffered.start(0) <= WHOLE_WITHIN &&
  buffered.end(0) >= duration - WHOLE_WITHIN

/** Whether a file that stands still waits for data though it has all of it:
 *  its player is past helping. */
const isSpoiled = (media: HTMLMediaElement) =>
  media.readyState === FUTURE_DATA &&
  media.networkState === LOADING &&
  isWhole(media)

const moving = new WeakSet<HTMLMediaElement>()

/** Plays a file again, or opens it again, each time it stands still while it
 *  plays, until it is paused or ends. */
export const keepMoving = (
  media: HTMLMediaElement,
  webKitGtk = onWebKitGtk(),
): void => {
  if (!webKitGtk || moving.has(media)) {
    return
  }
  moving.add(media)
  let at = media.currentTime
  let since = performance.now()
  // Where it started or was sought to, until it has moved on from there.
  let from: number | undefined = at
  let nudges = 0
  let nudgedAt = 0
  let again = false
  const wait = () =>
    (isStream(media.src) && media.readyState < FUTURE_DATA
      ? NUDGE_STREAM_AFTER_MS
      : from === undefined || media.src.startsWith('blob:') || isSpoiled(media)
        ? NUDGE_AFTER_MS
        : NUDGE_AFTER_SEEK_MS) *
    Math.min(2 ** Math.floor(nudges / 2), NUDGE_SLOWED)
  const timer = setInterval(() => {
    if (again) {
      return
    }
    if (media.paused || media.ended) {
      clearInterval(timer)
      moving.delete(media)
      return
    }
    const now = performance.now()
    if (
      media.currentTime !== at ||
      media.seeking ||
      media.readyState === 0 ||
      leaving.has(media)
    ) {
      const was = at
      at = media.currentTime
      since = now
      if (Math.abs(at - nudgedAt) >= MOVED_BY) {
        nudges = 0
      }
      if (at < was || at - was >= JUMPED_BY) {
        from = at
      } else if (from !== undefined && at - from >= MOVED_BY) {
        from = undefined
      }
    } else if (now - since >= wait()) {
      since = now
      nudges += 1
      nudgedAt = at
      if (
        isSpoiled(media) ||
        (nudges % 2 === 0 && media.readyState >= FUTURE_DATA)
      ) {
        openAgain(media)
        return
      }
      again = true
      playAgain(media, () => {
        again = false
      })
    }
  }, LOOK_EVERY_MS)
}

/**
 * Changes to a media element that plays one file after another: in the Linux
 * app one asked for while a file is still opening or seeking waits until it
 * has settled, as taking the file away before that is closing it. Only the
 * last one asked for is made, and there is no sound until then. A file that
 * takes too long or fails is let go of (`letGo`), and the change is made to
 * the new element `renew` gives.
 */
export const changesOf = (
  first: HTMLMediaElement,
  renew: () => HTMLMediaElement,
  webKitGtk = onWebKitGtk(),
) => {
  let media = first
  let next: (() => void) | undefined
  let stop: () => void = () => undefined
  return {
    /** Whether a change waits. */
    waits: () => next !== undefined,
    make: (change: () => void): void => {
      if (next !== undefined) {
        next = change
        return
      }
      if (!webKitGtk || !isBusy(media)) {
        change()
        return
      }
      const { volume } = media
      media.volume = 0
      next = change
      const run = () => {
        stop()
        const last = next
        next = undefined
        media.volume = volume
        last?.()
      }
      const runAnew = () => {
        const old = media
        media = renew()
        letGo(old, webKitGtk)
        run()
      }
      if (hasFailed(media)) {
        runAnew()
        return
      }
      const settled = onceSettled(media, failed => (failed ? runAnew() : run()))
      const timer = setTimeout(runAnew, STUCK_AFTER_MS)
      stop = () => {
        settled()
        clearTimeout(timer)
      }
    },
    /** Drops the change that waits: the element is done with. */
    drop: () => {
      stop()
      next = undefined
    },
  }
}

const close = (media: HTMLMediaElement) => {
  leaving.delete(media)
  apart.delete(media)
  media.pause()
  media.removeAttribute('src')
  media.load()
}

/** Closes what has waited aside longest, when too much does. */
const thinOut = () => {
  const now = performance.now()
  for (const [media, since] of leaving) {
    if (leaving.size <= ASIDE_LIMIT || now - since < ASIDE_FOR_MS) {
      return
    }
    close(media)
  }
}

/** Stops a media element that is done with, and lets go of its file: at once,
 *  or in WebKitGTK once it has settled. One that fails or never shows
 *  anything is kept (`ASIDE_LIMIT`). It must not be used again. */
export const letGo = (
  media: HTMLMediaElement,
  webKitGtk = onWebKitGtk(),
): void => {
  if (!webKitGtk || !isBusy(media)) {
    close(media)
    return
  }
  if (leaving.has(media)) {
    return
  }
  // Not a sound until then. It is not paused: that is an order to the player
  // too, and a file that opens is closed before it plays.
  leaving.set(media, performance.now())
  media.volume = 0
  if (!hasFailed(media)) {
    onceSettled(media, failed => {
      // Asked for again meanwhile, it may be closed already.
      if (!failed && leaving.has(media)) {
        close(media)
      }
    })
  }
  thinOut()
}

/** On an element that is in the page but not to be seen (styles.css). */
export const ASIDE = 'data-aside'
/** Said by a video in the page when another took its place: `detail`. */
export const STANDS_IN = 'crmstandsin'

// The other tries of a video in the page that takes long to open.
const beside = new WeakMap<HTMLMediaElement, () => void>()
// What is in the page and sees to its own opening.
const minding = new WeakSet<HTMLMediaElement>()

/** Marks a video that is made anew by its owner when it does not open, so
 *  none stands in for it. */
export const mindsItself = (media: HTMLMediaElement): void => {
  minding.add(media)
}

/**
 * Opens a video of the page a second time beside it when it takes long or
 * fails, and a third. The first to open is the one to be seen; the others are
 * let go of.
 * The page's own element stays where it was, unseen, as the page's renderer
 * counts on it.
 */
const standIn = (media: HTMLVideoElement, webKitGtk: boolean) => {
  const { src } = media
  const tries: Array<HTMLVideoElement> = []
  let timer: ReturnType<typeof setTimeout> | undefined
  let ended = false
  const end = (shown: HTMLVideoElement | undefined) => {
    ended = true
    clearTimeout(timer)
    media.removeEventListener('loadedmetadata', onOwn)
    media.removeEventListener('error', look)
    beside.delete(media)
    for (const other of tries) {
      if (other !== shown) {
        other.remove()
        letGo(other, webKitGtk)
      }
    }
  }
  const onOwn = () => end(undefined)
  const take = (shown: HTMLVideoElement) => {
    end(shown)
    // Its place in the page went meanwhile.
    if (!media.isConnected || media.src !== src) {
      shown.remove()
      letGo(shown, webKitGtk)
      return
    }
    const { volume, playbackRate } = media
    const plays = !media.paused || media.autoplay
    media.setAttribute(ASIDE, '')
    shown.removeAttribute(ASIDE)
    shown.volume = volume
    shown.playbackRate = playbackRate
    letGo(media, webKitGtk)
    if (plays) {
      shown.play().catch(() => undefined)
    }
    // Gone with the page's own element.
    beside.set(media, () => {
      beside.delete(media)
      shown.remove()
      letGo(shown, webKitGtk)
    })
    media.dispatchEvent(
      new CustomEvent(STANDS_IN, { bubbles: true, detail: shown }),
    )
  }
  const look = () => {
    clearTimeout(timer)
    if (
      !media.isConnected ||
      media.src !== src ||
      (media.error === null && !isOpening(media))
    ) {
      end(undefined)
      return
    }
    // They may still open.
    if (tries.length >= OPENINGS - 1) {
      return
    }
    const other = media.cloneNode(false)
    if (!(other instanceof HTMLVideoElement)) {
      return
    }
    tries.push(other)
    minding.add(other)
    other.removeAttribute('autoplay')
    other.preload = 'auto'
    other.setAttribute(ASIDE, '')
    other.volume = 0
    other.addEventListener('loadedmetadata', () => {
      if (!ended) {
        take(other)
      }
    })
    other.addEventListener('error', () => {
      if (!ended) {
        other.remove()
        letGo(other, webKitGtk)
        look()
      }
    })
    media.after(other)
    timer = setTimeout(look, STUCK_AFTER_MS)
  }
  beside.set(media, () => end(undefined))
  media.addEventListener('loadedmetadata', onOwn)
  media.addEventListener('error', look)
  timer = setTimeout(look, STUCK_AFTER_MS)
}

/** Ends what was opened beside a video that has left the page. */
export const endBeside = (media: HTMLMediaElement): void => {
  beside.get(media)?.()
}

/**
 * Lets go of every video and sound in the page, which is about to close, and
 * tells how many still have to settle first: the page closing with one of
 * those in it never ends (as a file closed too soon, above). Asked again
 * until none is left (`leaving` in desktop/src/background.rs). One that
 * failed is not counted: nothing more comes of it.
 */
export const letGoOfAll = (
  root: ParentNode,
  webKitGtk = onWebKitGtk(),
): number => {
  const inPage = root.querySelectorAll<HTMLMediaElement>('video, audio')
  for (const media of [...inPage, ...apart]) {
    if (media.hasAttribute('src')) {
      letGo(media, webKitGtk)
    }
  }
  return [...leaving.keys()].filter(isUnsettled).length
}

/** Opens beside itself what does not open in the page (`standIn`), and
 *  nudges what stands still (`keepMoving`). */
export const watchOpenings = (
  root: Document,
  webKitGtk = onWebKitGtk(),
): void => {
  if (!webKitGtk) {
    return
  }
  // Media events do not bubble.
  root.addEventListener(
    'play',
    ({ target }) => {
      if (target instanceof HTMLMediaElement) {
        keepMoving(target, webKitGtk)
      }
    },
    true,
  )
  root.addEventListener(
    'loadstart',
    ({ target }) => {
      if (
        target instanceof HTMLVideoElement &&
        target.src.startsWith('blob:') &&
        !minding.has(target) &&
        !beside.has(target) &&
        !leaving.has(target)
      ) {
        standIn(target, webKitGtk)
      }
    },
    true,
  )
}
