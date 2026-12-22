/**
 * Where the keyboard's keys go, for the whole page, as in Telegram Desktop:
 * a dialog takes the focus when it opens and gives it back when it closes,
 * and typing with no field focused writes in the open chat's message field.
 * Started once, with the page (start.ts), so no dialog needs its own.
 */

/** What Tab stops at. */
const STOPS =
  'button, input, select, textarea, a[href], [contenteditable], [tabindex]'
const FIELDS =
  'input:not([type]), input[type="text"], input[type="search"], input[type="tel"], input[type="url"], input[type="number"], textarea, [contenteditable="plaintext-only"]'
/** What typing goes to: the chat's search while it is open, or the message. */
const TYPED = '.tg-chat-search input, .tg-composer-field'

const shows = (node: HTMLElement) => node.getClientRects().length > 0

const stopsIn = (dialog: HTMLElement) =>
  [...dialog.querySelectorAll<HTMLElement>(STOPS)].filter(
    node => node.tabIndex >= 0 && !node.matches(':disabled') && shows(node),
  )

/** The dialog on top, if one is open. */
const topDialog = (page: Document) =>
  [
    ...page.querySelectorAll<HTMLElement>('[role="dialog"][aria-modal="true"]'),
  ].at(-1)

const writes = (node: Element | null) =>
  node instanceof HTMLElement && node.matches(`${FIELDS}, select`)

/** Whether the person types on a keyboard: a phone's would come up over the
 *  dialog it was asked for. */
const hasKeyboard = (page: Document) =>
  page.defaultView?.matchMedia('(pointer: coarse)').matches === false

const enter = (dialog: HTMLElement) => {
  if (dialog.contains(dialog.ownerDocument.activeElement)) {
    return
  }
  const field = hasKeyboard(dialog.ownerDocument)
    ? [...dialog.querySelectorAll<HTMLElement>(FIELDS)].find(
        node => !node.matches(':disabled') && shows(node),
      )
    : undefined
  if (field === undefined && !dialog.hasAttribute('tabindex')) {
    dialog.tabIndex = -1
    dialog.style.outline = 'none'
  }
  const target = field ?? dialog
  target.focus({ preventScroll: true })
}

/** Keeps Tab inside the dialog on top. */
const onTab = (event: KeyboardEvent, dialog: HTMLElement) => {
  const stops = stopsIn(dialog)
  const { activeElement } = dialog.ownerDocument
  const first = stops.at(0)
  const last = stops.at(-1)
  if (first === undefined || last === undefined) {
    event.preventDefault()
    return
  }
  const inside =
    activeElement !== dialog && dialog.contains(activeElement ?? null)
  if (event.shiftKey ? !inside || activeElement === first : false) {
    event.preventDefault()
    last.focus()
  } else if (!event.shiftKey && (!inside || activeElement === last)) {
    event.preventDefault()
    first.focus()
  }
}

/** Up and Down go from chat to chat once a row of the list has the focus. */
const onArrow = (event: KeyboardEvent, row: Element) => {
  const next =
    event.key === 'ArrowDown'
      ? row.nextElementSibling
      : row.previousElementSibling
  if (next instanceof HTMLElement && next.matches('.chat-row')) {
    event.preventDefault()
    next.focus()
  }
}

/** A key that writes, or a paste. */
const typed = (event: KeyboardEvent) =>
  (event.key.length === 1 &&
    !event.altKey &&
    !event.ctrlKey &&
    !event.metaKey) ||
  ((event.ctrlKey || event.metaKey) &&
    !event.altKey &&
    event.key.toLowerCase() === 'v')

/** Focuses the end of a field, so the key being pressed is written there. */
const writeIn = (field: HTMLElement) => {
  field.focus({ preventScroll: true })
  if (field.matches('[contenteditable]')) {
    const selection = field.ownerDocument.getSelection()
    selection?.selectAllChildren(field)
    selection?.collapseToEnd()
  }
}

const onKey = (page: Document, event: KeyboardEvent) => {
  if (event.defaultPrevented) {
    return
  }
  const dialog = topDialog(page)
  if (dialog !== undefined) {
    if (event.key === 'Tab') {
      onTab(event, dialog)
    }
    return
  }
  const { activeElement } = page
  if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
    if (activeElement?.matches('.chat-row') === true) {
      onArrow(event, activeElement)
    }
    return
  }
  if (
    !typed(event) ||
    writes(activeElement) ||
    // Space presses the button, opens the menu or scrolls.
    (event.key === ' ' && activeElement !== page.body) ||
    page.querySelector('[role="menu"]') !== null
  ) {
    return
  }
  const field = page.querySelector<HTMLElement>(TYPED)
  if (field !== null && shows(field)) {
    writeIn(field)
  }
}

/** Starts it on the page. */
export const watchFocus = (page: Document): MutationObserver => {
  let open: HTMLElement | undefined
  // What had the focus before each dialog, to give it back to.
  const before = new Map<HTMLElement, Element | null>()
  const observer = new MutationObserver(() => {
    // A login's field: the code after the number, and again once a wrong one
    // was refused (it is disabled while Telegram looks, which takes its focus).
    const field = page.querySelector<HTMLElement>(
      '[data-first-field]:not(:disabled)',
    )
    if (
      field !== null &&
      (page.activeElement === null || page.activeElement === page.body) &&
      hasKeyboard(page)
    ) {
      field.focus({ preventScroll: true })
    }
    const top = topDialog(page)
    if (top === open) {
      return
    }
    const closed = open
    open = top
    if (top !== undefined && !before.has(top)) {
      before.set(top, page.activeElement)
      enter(top)
    }
    if (closed !== undefined && !closed.isConnected) {
      const opener = before.get(closed)
      before.delete(closed)
      const lost =
        page.activeElement === null || page.activeElement === page.body
      if (lost && opener instanceof HTMLElement && opener.isConnected) {
        opener.focus({ preventScroll: true })
      }
      if (top !== undefined) {
        enter(top)
      }
    }
  })
  observer.observe(page.body, { childList: true, subtree: true })
  page.addEventListener('keydown', event => onKey(page, event))
  return observer
}
