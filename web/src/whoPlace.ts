/*
 * Where one was in what a profile opened over (who.ts), so that Back leads
 * to the same line of it: how far its lists were scrolled, and the name that
 * was pressed. The page's DOM has both, not its Model.
 */
import * as Effect from 'effect/Effect'
import * as Schema from 'effect/Schema'
import { Command } from 'effect/ui'

import { Message } from './message'

/** The dialog or the profile a name is in; the page elsewhere. */
const HOLDERS = '[role="dialog"], .tg-profile'

type Path = ReadonlyArray<number>
type Place = {
  readonly inHolder: boolean
  readonly opener: HTMLElement
  readonly focus: Path
  readonly scrolls: ReadonlyArray<{ readonly at: Path; readonly top: number }>
}

const pathTo = (root: Element, node: Element): Path => {
  const path: Array<number> = []
  let at: Element = node
  while (at !== root) {
    const parent = at.parentElement
    if (parent === null) {
      return []
    }
    path.unshift([...parent.children].indexOf(at))
    at = parent
  }
  return path
}

const nodeAt = (root: Element, path: Path): Element | undefined => {
  let at: Element | undefined = root
  for (const index of path) {
    at = at?.children[index]
  }
  return at
}

let pressed: Place | undefined
const kept = new Map<number, Place>()

const placeOf = (opener: HTMLElement): Place => {
  const holder = opener.closest(HOLDERS)
  const scrolls: Array<{ at: Path; top: number }> = []
  if (holder !== null) {
    for (const node of [holder, ...holder.querySelectorAll('*')]) {
      if (node.scrollTop > 0) {
        scrolls.push({ at: pathTo(holder, node), top: node.scrollTop })
      }
    }
  }
  return {
    inHolder: holder !== null,
    opener,
    focus: holder === null ? [] : pathTo(holder, opener),
    scrolls,
  }
}

/**
 * Notes the place at each press of a name, before the page draws what the
 * press opens. Started once, with the page (start.ts).
 */
export const watchNames = (page: Document): void => {
  page.addEventListener(
    'click',
    event => {
      const node =
        event.target instanceof Element
          ? event.target.closest<HTMLElement>('[data-who]')
          : null
      if (node !== null) {
        pressed = placeOf(node)
      }
    },
    true,
  )
}

const frame = Effect.callback<void>(resume => {
  requestAnimationFrame(() => {
    resume(Effect.void)
  })
})

const focus = (node: Element | null | undefined) => {
  if (node instanceof HTMLElement) {
    node.focus({ preventScroll: true })
  }
}

/**
 * Keeps the place left under a number, and gives the profile the focus: its
 * first button closes it, or goes back.
 */
export const LeavePlace = Command.make(
  'LeavePlace',
  { args: { id: Schema.Number } },
  ({ id }) =>
    Effect.gen(function* () {
      if (pressed !== undefined) {
        kept.set(id, pressed)
        pressed = undefined
      }
      yield* frame
      focus(document.querySelector('.tg-profile button'))
      return Message.CompletedQuietly()
    }),
)

/** Scrolls what is back to where it was, and focuses the name pressed. */
export const ReturnToPlace = Command.make(
  'ReturnToPlace',
  { args: { id: Schema.Number } },
  ({ id }) =>
    Effect.gen(function* () {
      const place = kept.get(id)
      kept.delete(id)
      if (place === undefined) {
        return Message.CompletedQuietly()
      }
      yield* frame
      if (place.opener.isConnected) {
        focus(place.opener)
        return Message.CompletedQuietly()
      }
      const holder = [
        ...document.querySelectorAll('[role="dialog"]'),
        ...(document.querySelector('[role="dialog"]') === null
          ? document.querySelectorAll('.tg-profile')
          : []),
      ].at(-1)
      if (place.inHolder && holder !== undefined) {
        for (const { at, top } of place.scrolls) {
          const node = nodeAt(holder, at)
          if (node !== undefined) {
            node.scrollTop = top
          }
        }
        focus(nodeAt(holder, place.focus))
      }
      return Message.CompletedQuietly()
    }),
)
