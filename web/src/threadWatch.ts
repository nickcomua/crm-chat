import * as Effect from 'effect/Effect'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Mount } from 'effect/ui'

const ROW = '[data-virtual-list-item]'

/**
 * Whether the screen stands on a part of the thread its list has not drawn:
 * above the first drawn row while rows come before it, or below the last one
 * while rows come after it.
 */
export const standsUndrawn = (scroller: HTMLElement): boolean => {
  const rows = scroller.querySelectorAll<HTMLElement>(ROW)
  const first = rows[0]
  const last = rows[rows.length - 1]
  const view = scroller.getBoundingClientRect()
  if (first === undefined || last === undefined || view.height === 0) {
    return false
  }
  return (
    (Number(first.dataset['index']) > 0 &&
      first.getBoundingClientRect().top > view.top + 1) ||
    (Number(last.getAttribute('aria-posinset')) <
      Number(last.getAttribute('aria-setsize')) &&
      last.getBoundingClientRect().bottom < view.bottom - 1)
  )
}

/** How often one place is told of again before it is let be. */
const TRIES = 3
/** How long after the last scroll the thread has come to rest, in ms. */
const REST = 200

/** The first row on the screen, how far its top is from the screen's, and the scroll there. */
const topRow = (
  scroller: HTMLElement,
):
  | { readonly key: string; readonly top: number; readonly scroll: number }
  | undefined => {
  const view = scroller.getBoundingClientRect().top
  for (const row of scroller.querySelectorAll<HTMLElement>(ROW)) {
    const box = row.getBoundingClientRect()
    if (box.bottom > view + 0.5) {
      const key = row.dataset['key']
      return key === undefined
        ? undefined
        : { key, top: box.top - view, scroll: scroller.scrollTop }
    }
  }
  return undefined
}

/**
 * Keeps the thread drawn where it stands. Effect's virtual list keeps what is
 * on the screen in place as a page lands above it, but not where a scroll it
 * has not heard of yet came just before: it then draws the rows that were on
 * the screen, leaves the scroll where it was, above them, and says nothing. The
 * screen is blank, and no older page is asked for until the next scroll. A
 * scroll to the very place it last told of goes unheard too (web/AGENTS.md).
 *
 * So once a page has landed, and for two frames after, this looks where the
 * thread really is, and where that is not drawn puts back what was on the
 * screen. Once a scroll has come to rest it looks again, and tells the list
 * by a scroll of one pixel. It does nothing between those times.
 */
export const watchThread = (scroller: HTMLElement) => {
  let frame = 0
  let rest: ReturnType<typeof setTimeout> | undefined
  let tries = 0
  let seen = topRow(scroller)
  // How far the row last seen at the top is from where it should be: where it
  // was, moved by what has been scrolled since without an event yet.
  const strayed = (): number => {
    const row =
      seen === undefined
        ? undefined
        : [...scroller.querySelectorAll<HTMLElement>(ROW)].find(
            ({ dataset }) => dataset['key'] === seen?.key,
          )
    return row === undefined || seen === undefined
      ? 0
      : row.getBoundingClientRect().top -
          scroller.getBoundingClientRect().top -
          (seen.top + seen.scroll - scroller.scrollTop)
  }
  // The list tells of a place only when it is another one: a pixel makes it so.
  const tell = () => {
    scroller.scrollTop += scroller.scrollTop >= 1 ? -1 : 1
  }
  const mend = () => {
    if (tries >= TRIES) {
      return
    }
    tries += 1
    const by = strayed()
    if (Math.abs(by) > 1) {
      scroller.scrollTop += by
    } else {
      tell()
    }
  }
  const look = () => {
    if (standsUndrawn(scroller)) {
      mend()
    } else {
      tries = 0
      seen = topRow(scroller)
    }
  }
  const scrolled = () => {
    // A blank screen says nothing of what was being read.
    if (!standsUndrawn(scroller)) {
      seen = topRow(scroller)
    }
    clearTimeout(rest)
    rest = setTimeout(look, REST)
  }
  // At the very top a frame after a page has landed: someone scrolled there
  // again meanwhile. Its rows may be drawn, and the list still not know.
  const lookAgain = () => {
    if (scroller.scrollTop < 1 && !standsUndrawn(scroller)) {
      tell()
    } else {
      look()
    }
  }
  scroller.addEventListener('scroll', scrolled, { passive: true })
  return {
    /** A page of messages is in the thread now. */
    landed: () => {
      cancelAnimationFrame(frame)
      tries = 0
      look()
      frame = requestAnimationFrame(() => {
        lookAgain()
        frame = requestAnimationFrame(lookAgain)
      })
    },
    stop: () => {
      cancelAnimationFrame(frame)
      clearTimeout(rest)
      scroller.removeEventListener('scroll', scrolled)
    },
  }
}

/** `watchThread` on the thread's scroller; `first` is its first row's key. */
export const WatchThread = Mount.makeStream(
  'WatchThread',
  { args: { first: Schema.String } },
  (node: HTMLElement, _first, changes) =>
    Stream.unwrap(
      Effect.map(
        Effect.acquireRelease(
          Effect.sync(() => watchThread(node)),
          watch => Effect.sync(watch.stop),
        ),
        watch =>
          changes.pipe(
            // The first is the thread as it opens.
            Stream.drop(1),
            Stream.tap(() => Effect.sync(watch.landed)),
            Stream.drain,
          ),
      ),
    ),
)
