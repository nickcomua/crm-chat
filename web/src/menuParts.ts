/** What every menu is made of: the box, its entries, the line between two
 *  groups. An icon has a box of one width, so the words begin in one line. */
import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import type { Message } from './message'

type H = Html.H<Message>

/** The box; where it stands and how wide it is, the menu itself says. */
export const MENU =
  'rounded-tg-menu bg-tg-menu py-1.5 text-tg-text shadow-tg-menu'

/** An entry; 44 px high under a finger. */
export const MENU_ITEM =
  'mx-[0.3rem] flex w-[calc(100%-0.6rem)] cursor-pointer items-center gap-[1.1rem] rounded-tg-item border-0 bg-transparent px-3 py-[0.45rem] text-left text-[14px] font-medium hover:bg-tg-hover disabled:cursor-default disabled:opacity-50 pointer-coarse:min-h-11'

/**
 * A menu beside a point, whole on the screen however many entries it has:
 * what is above it gives way first, and only a menu higher than the screen
 * scrolls. `menu` takes `MENU_FITS` among its classes.
 */
export const menuAt = (
  at: { readonly x: number; readonly y: number; readonly width: string },
  menu: View.Input<Message>,
  h: H,
) =>
  h.div
    .class(
      'pointer-events-none fixed top-[max(0.5rem,env(safe-area-inset-top))] bottom-[max(0.5rem,env(safe-area-inset-bottom))] z-100 flex flex-col',
    )
    .style({
      left: `max(0.5rem, min(${Math.round(at.x)}px, calc(100vw - ${at.width} - 0.5rem)))`,
      width: at.width,
    })
    .children(
      h.span
        .class('min-h-0 shrink-[9999]')
        .style({ height: `${Math.max(0, Math.round(at.y) - 8)}px` })
        .attr('aria-hidden', 'true'),
      menu,
    )

export const MENU_FITS =
  'pointer-events-auto min-h-0 w-full overflow-y-auto overscroll-contain'

export const menuIcon = (icon: View.Input<Message>, h: H, danger = false) =>
  h.span
    .class(
      `flex size-5 shrink-0 items-center justify-center ${danger ? 'text-tg-danger' : 'text-tg-muted'}`,
    )
    .attr('aria-hidden', 'true')
    .children(icon)

/** An entry's icon and words. */
export const menuLabel = (
  icon: View.Input<Message>,
  label: string,
  h: H,
  danger = false,
) => [menuIcon(icon, h, danger), h.span.children(label)]

export const menuLine = (key: string, h: H) =>
  h.div
    .key(key)
    .class('my-[0.3rem] border-t border-tg-border')
    .attr('role', 'separator')
