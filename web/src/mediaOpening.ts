import { onWebKitGtk } from './webKitGtk'
import { fileOfStream } from './webStream'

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
 * - A file can stop for good while it plays: the player pauses to buffer,
 *   has its data back before that pause is done, and never plays on
 *   (`MediaPlayerPrivateGStreamer::updateStates`). A seek sets it going.
 * - Closing a file while its first data comes in, at the start or after a
 *   seek, freezes the whole page: the page waits for the player's thread,
 *   which holds a pad while it tells the page of the file's tracks
 *   (`handleStreamCollectionMessage`) and waits for the page.
 */

/** How long a file may take to open before it is opened again. That closes
 *  it, which must not hit one that is only slow: on a busy machine a chat's
 *  GIFs take seconds. */
export const STUCK_AFTER_MS = 10_000
/** How long a file that is done with may take to settle before it is closed
 *  anyway: closing it too soon freezes the page. */
export const SETTLED_AFTER_MS = 30_000
/** How long a file that plays may stand still before it is nudged; twice as
 *  long each time that did not help. */
export const NUDGE_AFTER_MS = 1_500
/** The same for a file from the network that has not moved since its start
 *  or a seek: it may be decoding all from its last whole picture on, seconds
 *  for a big video on a slow machine, and a nudge starts that over. */
export const NUDGE_AFTER_SEEK_MS = 6_000
/** The same for a file still coming from the network (`isStream`) with
 *  nothing more to play: it waits for that, and a nudge only starts the
 *  wait over. */
export const NUDGE_STREAM_AFTER_MS = 20_000
/** A jump of at least this, in seconds, between two looks is a seek. */
const JUMPED_BY = 2
/** What counts as moving on after a nudge, in seconds. */
const MOVED_BY = 0.5
/** How far a nudge moves it, in seconds: a seek to where it is does nothing. */
const NUDGE_SECONDS = 0.05
const LOOK_EVERY_MS = 500
/** How often a file is opened before giving up. */
const OPENINGS = 3

// HTMLMediaElement's NETWORK_LOADING and HAVE_FUTURE_DATA.
const LOADING = 2
const FUTURE_DATA = 3

/** Whether a file plays while it downloads (`playableUrl`). */
export const isStream = (src: string): boolean =>
  /^http:\/\/(?:127\.0\.0\.1:\d+\/[^/]+|tdfile\.localhost)\/play\//.test(src) ||
  fileOfStream(src) !== undefined

/** Whether nothing of the file has come in yet. */
const isOpening = (media: HTMLMediaElement) =>
  media.readyState === 0 && media.networkState === LOADING

/** Whether the file's first data is still to come: it is opening, or seeking. */
const isUnsettled = (media: HTMLMediaElement) =>
  media.seeking || (media.readyState < 2 && media.networkState === LOADING)

// What is being let go of, once its file is open.
const leaving = new Set<HTMLMediaElement>()

// What plays or is measured outside the document, until it is let go of.
const apart = new Set<HTMLMediaElement>()

/** Marks a media element that is never put in the document, where
 *  `letGoOfAll` would not find it. `letGo` ends it. */
export const apartFromPage = <M extends HTMLMediaElement>(media: M): M => {
  apart.add(media)
  return media
}

/** Resolves once the file set as the element's `src` is open: its metadata
 *  read, or its first frame there. Rejects when it cannot be opened. */
export const opened = (
  media: HTMLMediaElement,
  until: 'loadedmetadata' | 'loadeddata',
  webKitGtk = onWebKitGtk(),
): Promise<void> =>
  new Promise((resolve, reject) => {
    const { src } = media
    const retries = webKitGtk && src.startsWith('blob:')
    let openings = 1
    let timer: ReturnType<typeof setTimeout> | undefined
    const settle = (finish: () => void) => {
      clearTimeout(timer)
      media.removeEventListener(until, onOpen)
      media.removeEventListener('error', onError)
      finish()
    }
    const onOpen = () => settle(resolve)
    const fail = () => settle(() => reject(new Error('The file did not open.')))
    const again = () => {
      openings += 1
      const plays = !media.paused
      media.load()
      if (plays) {
        media.play().catch(() => undefined)
      }
      watch()
    }
    const onError = () => {
      if (retries && openings < OPENINGS && media.src === src) {
        again()
      } else {
        fail()
      }
    }
    const watch = () => {
      clearTimeout(timer)
      timer = setTimeout(() => {
        if (media.src !== src || leaving.has(media)) {
          fail()
        } else if (openings < OPENINGS && isOpening(media)) {
          again()
        }
      }, STUCK_AFTER_MS)
    }
    media.addEventListener(until, onOpen)
    media.addEventListener('error', onError)
    if (retries) {
      watch()
    }
  })

/** Runs `then` once a file that is opening or seeking has settled, or after
 *  `limit` anyway. */
const onceSettled = (
  media: HTMLMediaElement,
  limit: number,
  then: () => void,
) => {
  const events = ['loadeddata', 'seeked', 'error']
  const finish = () => {
    clearTimeout(timer)
    for (const event of events) {
      media.removeEventListener(event, look)
    }
    then()
  }
  const look = (event: Event) => {
    if (event.type === 'error' || !isUnsettled(media)) {
      finish()
    }
  }
  const timer = setTimeout(finish, limit)
  for (const event of events) {
    media.addEventListener(event, look)
  }
}

const moving = new WeakSet<HTMLMediaElement>()

/** Nudges a file each time it stands still while it plays, until it
 *  is paused or ends. */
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
  let nudgedTo: number | undefined
  const wait = () =>
    (isStream(media.src) && media.readyState < FUTURE_DATA
      ? NUDGE_STREAM_AFTER_MS
      : from === undefined || media.src.startsWith('blob:')
        ? NUDGE_AFTER_MS
        : NUDGE_AFTER_SEEK_MS) *
    2 ** nudges
  const timer = setInterval(() => {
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
      if (nudgedTo !== undefined && Math.abs(at - nudgedTo) >= MOVED_BY) {
        nudgedTo = undefined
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
      nudgedTo = at + NUDGE_SECONDS
      media.currentTime = nudgedTo
    }
  }, LOOK_EVERY_MS)
}

/**
 * Changes to a media element that plays one file after another: in the Linux
 * app one asked for while a file is still opening or seeking waits until it
 * has settled, as taking the file away before that is closing it. Only the
 * last one asked for is made, and there is no sound until then.
 */
export const changesOf = (
  media: HTMLMediaElement,
  webKitGtk = onWebKitGtk(),
) => {
  let next: (() => void) | undefined
  return {
    /** Whether a change waits. */
    waits: () => next !== undefined,
    make: (change: () => void): void => {
      if (next !== undefined) {
        next = change
        return
      }
      if (!webKitGtk || !isUnsettled(media)) {
        change()
        return
      }
      const { volume } = media
      media.volume = 0
      next = change
      onceSettled(media, STUCK_AFTER_MS, () => {
        const last = next
        next = undefined
        media.volume = volume
        last?.()
      })
    },
    /** Drops the change that waits: the element is done with. */
    drop: () => {
      if (next !== undefined) {
        next = () => undefined
      }
    },
  }
}

/** Stops a media element that is done with, and lets go of its file. */
export const letGo = (
  media: HTMLMediaElement,
  webKitGtk = onWebKitGtk(),
): void => {
  const close = () => {
    leaving.delete(media)
    apart.delete(media)
    media.pause()
    media.removeAttribute('src')
    media.load()
  }
  if (!webKitGtk || !isUnsettled(media)) {
    close()
    return
  }
  if (leaving.has(media)) {
    return
  }
  // Once it has settled; not a sound until then.
  leaving.add(media)
  media.volume = 0
  onceSettled(media, SETTLED_AFTER_MS, () => {
    // Asked for again meanwhile, it may be closed already.
    if (leaving.has(media)) {
      close()
    }
  })
}

/**
 * Lets go of every video and sound in the page, which is about to close, and
 * tells how many still have to settle first: the page closing with one of
 * those in it never ends (as a file closed too soon, above). Asked again
 * until none is left (`leaving` in desktop/src/background.rs).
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
  return leaving.size
}

/** Opens again what does not open in the page (`opened`), and nudges what
 *  stands still (`keepMoving`). */
export const watchOpenings = (
  root: Document,
  webKitGtk = onWebKitGtk(),
): void => {
  if (!webKitGtk) {
    return
  }
  const watched = new WeakSet<HTMLMediaElement>()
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
      if (target instanceof HTMLMediaElement && !watched.has(target)) {
        watched.add(target)
        void opened(target, 'loadedmetadata', webKitGtk)
          .catch(() => undefined)
          .then(() => watched.delete(target))
      }
    },
    true,
  )
}
