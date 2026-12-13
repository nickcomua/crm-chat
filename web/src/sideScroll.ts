/**
 * Rows that scroll sideways (chat folders, the profile's tabs, sticker
 * packs, emoji sections, reactions) hide their scrollbar, as Telegram's do.
 * WebKitGTK (the desktop app) also lets a row's hidden overlay scrollbar
 * take clicks on the lower half of a short row, so a tab there missed. With
 * no scrollbar to drag, a mouse wheel turns such a row instead.
 */
export const SIDE_SCROLL = 'tg-side-scroll [scrollbar-width:none]'

const LINE_PX = 16

/**
 * An upright wheel over a sideways row scrolls it sideways while it can;
 * at either end the page scrolls as usual. For `wheel` on the document,
 * not passive.
 */
export const sideScrollOnWheel = (event: WheelEvent): void => {
  if (event.ctrlKey || Math.abs(event.deltaX) >= Math.abs(event.deltaY)) {
    return
  }
  const row =
    event.target instanceof Element
      ? event.target.closest<HTMLElement>('.tg-side-scroll')
      : null
  if (row === null) {
    return
  }
  const max = row.scrollWidth - row.clientWidth
  const step =
    event.deltaMode === 1
      ? event.deltaY * LINE_PX
      : event.deltaMode === 2
        ? event.deltaY * row.clientWidth
        : event.deltaY
  const next = Math.min(max, Math.max(0, row.scrollLeft + step))
  if (max <= 0 || next === row.scrollLeft) {
    return
  }
  row.scrollLeft = next
  event.preventDefault()
}
