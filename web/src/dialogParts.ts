/**
 * What every dialog is made of: the dark ground, the box in one of three
 * widths, its head with the title and Close, and its buttons at the end. The
 * head and the buttons stay while what is between them scrolls.
 */
import type { Html } from 'effect/ui/html'

import { closeIcon } from './icons'
import type { Message } from './message'

type H = Html.H<Message>

const frame =
  'animate-menu-in flex w-full flex-col rounded-tg-panel bg-tg-panel text-tg-text shadow-tg-panel'
const box = `${frame} max-h-[calc(100dvh-2rem)] overflow-y-auto p-4`
const title = 'm-0 min-w-0 text-[18px] font-semibold break-words'
const button =
  'min-h-11 cursor-pointer rounded-tg-button border-0 bg-transparent px-3 py-2 text-[15px] font-semibold case-tg-action tracking-tg-action hover:bg-tg-hover disabled:cursor-default disabled:opacity-50'

export const DIALOG = {
  backdrop:
    'fixed inset-0 z-100 flex items-center justify-center bg-black/45 p-4',
  /** A question or a short choice. */
  ask: `${box} max-w-[24rem]`,
  /** A form or a list. */
  form: `${box} max-w-[28rem]`,
  /** Something to look at. */
  wide: `${box} max-w-[34rem]`,
  /** A list or a picture from edge to edge, scrolling by itself. */
  list: `${frame} max-h-[min(38rem,calc(100dvh-2rem))] max-w-[26rem] overflow-hidden`,
  map: `${frame} max-h-[calc(100dvh-2rem)] max-w-[34rem] overflow-hidden`,
  /** The head of those two. */
  listHead: 'flex shrink-0 items-center gap-2 px-4 pt-4 pb-2',
  listActions: 'flex shrink-0 flex-wrap justify-end gap-1 px-3 pt-1 pb-3',
  /** The row of the title and Close. */
  head: 'sticky -top-4 z-1 -mx-4 -mt-4 flex shrink-0 items-center gap-2 bg-tg-panel px-4 pt-4 pb-2',
  /** The title in that row; without Close, on its own. */
  title: `${title} flex-1`,
  titleAlone: `${title} mb-2 shrink-0`,
  actions:
    'sticky -bottom-4 z-1 -mx-4 -mb-4 flex shrink-0 flex-wrap justify-end gap-1 bg-tg-panel px-4 pt-3 pb-4',
  /** The buttons of a part in the middle of a dialog. */
  partActions: 'mt-1 flex flex-wrap justify-end gap-1',
  button: `${button} text-tg-primary`,
  danger: `${button} text-tg-danger`,
} as const

/** The round button of a head; `label` says what it closes. */
export const closeButton = (label: string, message: Message, h: H) =>
  h.button
    .class(
      '-my-1 -mr-1 flex size-9 shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-tg-muted hover:bg-tg-hover pointer-coarse:size-11',
    )
    .attrs({ type: 'button', 'aria-label': label })
    .on('click', message)
    .children(closeIcon(h))
