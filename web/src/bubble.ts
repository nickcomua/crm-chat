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

const frame =
  'tg-bubble group/bubble relative z-0 w-fit max-w-[min(85%,30rem)] rounded-[0.9375rem] text-[16px] leading-[1.3125rem] text-tg-bubble-text [overflow-wrap:anywhere]'

const padded = 'py-[0.375rem] pr-2 pl-[0.625rem]'

const side = (mine: boolean): string =>
  mine ? 'bubble-out bg-tg-bubble-out' : 'bg-tg-bubble-in'

const tailCorner = (mine: boolean): string =>
  mine ? 'rounded-br-none' : 'rounded-bl-none'

export const bubbleClass = (
  mine: boolean,
  tail: boolean,
  layout: BubbleLayout,
): string => {
  switch (layout) {
    case 'bare':
      return `tg-bare group/bubble relative w-fit${mine ? ' bubble-out' : ''}`
    case 'visual':
    case 'visual-only':
      // Media is clipped to the bubble's rounded corners, so it has no tail.
      return `${frame} ${side(mine)} tg-bubble-visual overflow-hidden p-0 ${
        layout === 'visual-only'
          ? 'shadow-[0_1px_2px_rgba(0,0,0,0.18)]'
          : 'shadow-[0_1px_2px_rgba(0,0,0,0.12)]'
      }`
    case 'row':
      return `${frame} ${side(mine)} ${padded} min-w-[15rem] shadow-[0_1px_2px_rgba(0,0,0,0.12)]${tail ? ` ${tailCorner(mine)}` : ''}`
    case 'text':
      return `${frame} ${side(mine)} ${padded} shadow-[0_1px_2px_rgba(0,0,0,0.12)]${tail ? ` ${tailCorner(mine)}` : ''}`
  }
}

/** The tail under the last bubble of a run, Telegram's curved corner. */
export const tailClass = (mine: boolean): string =>
  mine
    ? "pointer-events-none absolute -right-2 -bottom-px -z-1 h-5 w-[11px] bg-tg-bubble-out [clip-path:path('M8_19H2V2c.193_2.84.876_5.767_2.05_8.782.904_2.325_2.446_4.485_4.625_6.48A1_1_0_0_1_8_19z')]"
    : "pointer-events-none absolute bottom-0 -left-2 -z-1 h-5 w-[11px] translate-y-px bg-tg-bubble-in [clip-path:path('M3_19h6V2c-.193_2.84-.876_5.767-2.05_8.782-.904_2.325-2.446_4.485-4.625_6.48A1_1_0_0_0_3_19z')]"
