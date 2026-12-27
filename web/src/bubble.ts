/*
 * A message bubble's look, shared by text messages (shellView) and media
 * messages (mediaView). Tailwind utilities; the plain classes `tg-bubble`,
 * `tg-bubble-visual`, `tg-bare` and `bubble-out` carry no style: tests find
 * bubbles by them, and `bubble-out` with `group/bubble` lets what is inside
 * a bubble look different in this account's own messages
 * (`group-[.bubble-out]/bubble:…`).
 */

/**
 * How a bubble holds its message: text (with a tail when it ends a run),
 * media filling it edge to edge (`visual`, framed only by its own shadow
 * when there is no text), a player or file row (`row`), or no bubble at all
 * (`bare`: round video messages and stickers).
 */
export type BubbleLayout = 'text' | 'visual' | 'visual-only' | 'row' | 'bare'

const base =
  'tg-bubble tg-shape group/bubble relative z-0 w-fit max-w-[min(85%,30rem)] rounded-tg-bubble text-[length:var(--tg-text-size,16px)] leading-[1.3125] text-tg-bubble-text [overflow-wrap:anywhere]'

const padded = 'py-(--tg-bubble-y) pr-(--tg-bubble-end) pl-(--tg-bubble-start)'

const side = (mine: boolean): string =>
  mine
    ? 'bubble-out bg-tg-bubble-out [background-image:var(--tg-bubble-out-paint)] text-[color:var(--tg-bubble-out-text,var(--tg-bubble-text))]'
    : 'bg-tg-bubble-in'

const tailCorner = (mine: boolean): string =>
  mine ? 'rounded-br-tg-tail' : 'rounded-bl-tg-tail'

export const bubbleClass = (
  mine: boolean,
  tail: boolean,
  layout: BubbleLayout,
  // Whether it begins and ends a run of one person's messages.
  place: { readonly first?: boolean; readonly last?: boolean } = {},
): string => {
  // Where a bubble stands in its run: a style may join their corners.
  const frame = `${base}${place.first === true ? ' bubble-first' : ''}${place.last === true ? ' bubble-last' : ''}`
  switch (layout) {
    case 'bare':
      return `tg-bare group/bubble relative w-fit${mine ? ' bubble-out' : ''}`
    case 'visual':
    case 'visual-only':
      // Media is clipped to the bubble's rounded corners, so it has no tail.
      return `${frame} ${side(mine)} tg-bubble-visual overflow-hidden p-0 shadow-tg-bubble`
    case 'row':
      return `${frame} ${side(mine)} ${padded} min-w-[15rem] shadow-tg-bubble${tail ? ` ${tailCorner(mine)}` : ''}`
    case 'text':
      return `${frame} ${side(mine)} ${padded} shadow-tg-bubble${tail ? ` ${tailCorner(mine)}` : ''}`
  }
}

/** The tail under the last bubble of a run, Telegram's curved corner. */
export const tailClass = (mine: boolean): string =>
  mine
    ? "tg-tail pointer-events-none absolute -right-2 -bottom-px [display:var(--tg-tail)] -z-1 h-5 w-[11px] bg-tg-bubble-out [clip-path:path('M8_19H2V2c.193_2.84.876_5.767_2.05_8.782.904_2.325_2.446_4.485_4.625_6.48A1_1_0_0_1_8_19z')]"
    : "tg-tail pointer-events-none absolute bottom-0 -left-2 -z-1 [display:var(--tg-tail)] h-5 w-[11px] translate-y-px bg-tg-bubble-in [clip-path:path('M3_19h6V2c-.193_2.84-.876_5.767-2.05_8.782-.904_2.325-2.446_4.485-4.625_6.48A1_1_0_0_0_3_19z')]"
