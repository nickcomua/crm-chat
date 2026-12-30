/**
 * Where the keyboard's keys go, for the whole page, as in Telegram Desktop:
 * a dialog takes the focus when it opens and gives it back when it closes,
 * and typing with no field focused writes in the open chat's message field.
 * A menu gives the focus back too, and Up and Down go through it. In the
 * settings, a page that takes another's place takes the focus with it.
 * Started once, with the page (start.ts), so no dialog needs its own.
 */

/** What Tab stops at. */
const STOPS =
  'button, input, select, textarea, a[href], [contenteditable], [tabindex]'
const FIELDS =
  'input:not([type]), input[type="text"], input[type="search"], input[type="tel"], input[type="url"], input[type="number"], textarea, [contenteditable="plaintext-only"]'
/** What typing goes to: the chat's search while it is open, or the message. */
const TYPED = '.tg-chat-search input, .tg-composer-field'

/** Whether it is on the page: not under a profile in the chat's place. */
const shows = (node: HTMLElement) =>
  node.getClientRects().length > 0 &&
  getComputedStyle(node).visibility !== 'hidden'

const stopsIn = (dialog: HTMLElement) =>
  [...dialog.querySelectorAll<HTMLElement>(STOPS)].filter(
    node => node.tabIndex >= 0 && !node.matches(':disabled') && shows(node),
  )

/** The dialog on top, if one is open. */
const topDialog = (page: Document) =>
  [
    ...page.querySelectorAll<HTMLElement>(
      '[role="dialog"][aria-modal="true"], [role="alertdialog"][aria-modal="true"]',
    ),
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

/** Up and Down go through the rows of contacts, or of countries, from the
 *  search and back to it. */
const onContactArrow = (event: KeyboardEvent, dialog: HTMLElement) => {
  const { activeElement } = dialog.ownerDocument
  const rows = [
    ...dialog.querySelectorAll<HTMLElement>('.contact-row, .tg-country-row'),
  ].filter(shows)
  const at = rows.findIndex(row => row === activeElement)
  const down = event.key === 'ArrowDown'
  if (
    event.altKey ||
    event.ctrlKey ||
    event.metaKey ||
    (at < 0 && !(down && activeElement?.matches('[type="search"]') === true))
  ) {
    return
  }
  const next =
    at === 0 && !down
      ? dialog.querySelector<HTMLElement>('[type="search"]')
      : rows[at + (down ? 1 : -1)]
  if (next instanceof HTMLElement) {
    event.preventDefault()
    next.focus()
  }
}

/** The menu on top, if one is open. */
const topMenu = (page: Document) =>
  [...page.querySelectorAll<HTMLElement>('[role="menu"]')].at(-1)

/** Up and Down go through an open menu, and round its ends. */
const onMenuArrow = (event: KeyboardEvent, menu: HTMLElement) => {
  const items = stopsIn(menu)
  const at = items.findIndex(item => item === menu.ownerDocument.activeElement)
  const down = event.key === 'ArrowDown'
  const next = at < 0 ? (down ? 0 : -1) : (at + (down ? 1 : -1)) % items.length
  event.preventDefault()
  items.at(next)?.focus()
}

const lostFocus = (page: Document) =>
  page.activeElement === null || page.activeElement === page.body

const giveBack = (page: Document, opener: Element | null | undefined) => {
  if (
    lostFocus(page) &&
    opener instanceof HTMLElement &&
    opener.isConnected &&
    opener !== page.body
  ) {
    opener.focus({ preventScroll: true })
  }
}

/**
 * The settings' page changed (settingsView.ts) and what was pressed went with
 * it: the focus goes to the row that leads to the page that was left, for who
 * went back, or to the name of the new page, which is read out.
 */
const turnPage = (window: HTMLElement, left: string) => {
  const { activeElement } = window.ownerDocument
  if (
    activeElement instanceof HTMLElement &&
    activeElement !== window &&
    window.contains(activeElement) &&
    shows(activeElement)
  ) {
    return
  }
  const pane = window.querySelector<HTMLElement>('[data-settings-pane]')
  const within = pane !== null && shows(pane) ? pane : window
  const target =
    [...within.querySelectorAll<HTMLElement>('[data-opens]')].find(
      row => row.dataset['opens'] === left && shows(row),
    ) ?? [...within.querySelectorAll<HTMLElement>('h2')].find(shows)
  target?.focus({ preventScroll: target.matches('h2') })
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
    } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      onContactArrow(event, dialog)
    }
    return
  }
  const { activeElement } = page
  const held = event.altKey || event.ctrlKey || event.metaKey
  // With a modifier they are the page's shortcuts (shortcuts.ts).
  if (!held && (event.key === 'ArrowDown' || event.key === 'ArrowUp')) {
    const menu = topMenu(page)
    if (menu !== undefined) {
      onMenuArrow(event, menu)
      return
    }
    // From the ring in a row (storyPlaces.ts) too.
    const row = activeElement?.closest('.chat-row')
    if (row !== undefined && row !== null) {
      onArrow(event, row)
    }
    return
  }
  if (
    !typed(event) ||
    writes(activeElement) ||
    // Space presses the button, opens the menu or scrolls.
    (event.key === ' ' && activeElement !== page.body) ||
    topMenu(page) !== undefined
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
  // The same for the open menu, while there is one.
  let menuOpener: Element | null | undefined
  // The settings' page that shows, while they are open.
  let settingsPage: string | undefined
  const observer = new MutationObserver(() => {
    const settings = page.querySelector<HTMLElement>('[data-settings-page]')
    const shown = settings?.dataset['settingsPage']
    if (shown !== settingsPage) {
      const left = settingsPage
      settingsPage = shown
      if (settings !== null && left !== undefined) {
        turnPage(settings, left)
      }
    }
    // A login's field: the code after the number, and again once a wrong one
    // was refused (it is disabled while Telegram looks, which takes its focus).
    const field = page.querySelector<HTMLElement>(
      '[data-first-field]:not(:disabled)',
    )
    if (field !== null && lostFocus(page) && hasKeyboard(page)) {
      field.focus({ preventScroll: true })
    }
    if (topMenu(page) === undefined) {
      giveBack(page, menuOpener)
      menuOpener = undefined
    } else if (menuOpener === undefined) {
      menuOpener = page.activeElement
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
      giveBack(page, opener)
      if (top !== undefined) {
        enter(top)
      }
    }
  })
  observer.observe(page.body, { childList: true, subtree: true })
  page.addEventListener('keydown', event => onKey(page, event))
  return observer
}
