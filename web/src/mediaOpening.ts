import { onWebKitGtk } from './webKitGtk'

/*
 * Opening and closing media files in the Linux app. WebKitGTK 2.54.1 has two
 * faults there. A big file of the page's own (a `blob:` address) now and
 * then does not open: it fails, or never loads, about once in ten times for
 * 48 MB, and opens when tried again. And closing a file while its first data
 * comes in freezes the whole page: the page waits for the player's thread,
 * and that thread for the page.
 */

/** How long a file may take to open before it is opened again. */
export const STUCK_AFTER_MS = 3_000
/** How often a file is opened before giving up. */
const OPENINGS = 3

// HTMLMediaElement's NETWORK_LOADING.
const LOADING = 2

/** Whether nothing of the file has come in yet. */
const isOpening = (media: HTMLMediaElement) =>
  media.readyState === 0 && media.networkState === LOADING

// What is being let go of, once its file is open.
const leaving = new WeakSet<HTMLMediaElement>()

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

/** Runs `then` once a file that is opening is open, or stuck. */
const onceOpen = (media: HTMLMediaElement, then: () => void) => {
  const events = ['loadedmetadata', 'error']
  const finish = () => {
    clearTimeout(timer)
    for (const event of events) {
      media.removeEventListener(event, finish)
    }
    then()
  }
  const timer = setTimeout(finish, STUCK_AFTER_MS)
  for (const event of events) {
    media.addEventListener(event, finish)
  }
}

/**
 * Changes to a media element that plays one file after another: in the Linux
 * app one asked for while a file is still opening waits until it is open, as
 * taking the file away before that is closing it. Only the last one asked
 * for is made, and there is no sound until then.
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
      if (!webKitGtk || !isOpening(media)) {
        change()
        return
      }
      const { volume } = media
      media.volume = 0
      next = change
      onceOpen(media, () => {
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
    media.pause()
    media.removeAttribute('src')
    media.load()
  }
  if (!webKitGtk || !isOpening(media)) {
    close()
    return
  }
  if (leaving.has(media)) {
    return
  }
  // Once it is open, or stuck; not a sound until then.
  leaving.add(media)
  media.volume = 0
  onceOpen(media, () => {
    leaving.delete(media)
    close()
  })
}

/** Opens again what does not open in the page (`opened`). */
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
