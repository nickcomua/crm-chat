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

/** The first drawn row, where it is on the screen: one that may be read. */
const readRow = (
  scroller: HTMLElement,
): { readonly key: string; readonly top: number } | undefined => {
  const row = topRow(scroller)
  return row === undefined || row.top >= scroller.getBoundingClientRect().height
    ? undefined
    : row
}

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
 *
 * A list that is only slow to draw looks the same as one that has not heard,
 * and a row may be read by then on the part that is drawn. The pixel moved it,
 * and where the list draws before it has heard of the pixel, it takes that
 * for a scroll and does not make up for the rows above being higher than it
 * had guessed. So once the thread is drawn, that row is put back.
 */
export const watchThread = (scroller: HTMLElement) => {
  let frame = 0
  let rest: ReturnType<typeof setTimeout> | undefined
  let tries = 0
  let seen = topRow(scroller)
  // The row that was read as the list was told, where it was, by how many
  // pixels it was told, and the scroll it was left with.
  let told:
    | {
        readonly key: string
        readonly top: number
        readonly pixels: number
        readonly scroll: number
      }
    | undefined
  /** How far the row is from the top of the screen now. */
  const topOf = (key: string): number | undefined => {
    const row = [...scroller.querySelectorAll<HTMLElement>(ROW)].find(
      ({ dataset }) => dataset['key'] === key,
    )
    return row === undefined
      ? undefined
      : row.getBoundingClientRect().top - scroller.getBoundingClientRect().top
  }
  // How far the row last seen at the top is from where it should be: where it
  // was, moved by what has been scrolled since without an event yet.
  const strayed = (): number => {
    const top = seen === undefined ? undefined : topOf(seen.key)
    return top === undefined || seen === undefined
      ? 0
      : top - (seen.top + seen.scroll - scroller.scrollTop)
  }
  // Puts back what the pixel moved, once the list has drawn.
  const putBack = () => {
    if (told === undefined || standsUndrawn(scroller)) {
      return
    }
    const top = topOf(told.key)
    const by = top === undefined ? 0 : top - told.top
    // Someone who has scrolled on since is where they want to be. The list's
    // own scrolls leave the row where it is, but for the pixels told, and less
    // than one that is lost as a scroll goes to a whole pixel.
    const kept =
      scroller.scrollTop === told.scroll || Math.abs(by) < told.pixels + 1
    told = undefined
    drawing.disconnect()
    if (kept) {
      scroller.scrollTop += by
    }
  }
  // As the rows change, after the list has seen to its own place (its
  // observer is the older one), and before the next frame shows them.
  const drawing = new MutationObserver(putBack)
  // The list tells of a place only when it is another one: a pixel makes it so.
  const tell = () => {
    const before =
      told !== undefined && told.scroll === scroller.scrollTop
        ? told
        : undefined
    const row = before ?? readRow(scroller)
    scroller.scrollTop += scroller.scrollTop >= 1 ? -1 : 1
    told = row && {
      key: row.key,
      top: row.top,
      pixels: (before?.pixels ?? 0) + 1,
      scroll: scroller.scrollTop,
    }
    if (told === undefined) {
      drawing.disconnect()
    } else {
      drawing.observe(scroller, {
        subtree: true,
        childList: true,
        attributeFilter: ['style'],
      })
    }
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
      putBack()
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
      drawing.disconnect()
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
