// Whether the controls at the right edge of a panel that scrolls take a
// click. The desktop app's web view (WebKitGTK) lays its own scrollbar, seen
// or not, over a panel's right edge, and it takes the clicks there
// (web/src/webKitGtk.ts). So this clicks with the mouse, at a place, and
// listens in the page for what the click reached; the click goes no further,
// so nothing is switched.
import { settingsPage } from '../../settings-pages.mjs'
import { DEFAULT, eventually } from '../world.mjs'

/** The page beside the list: what of it scrolls. */
const PANE = '[role="dialog"][aria-label="Settings"] [data-settings-pane]'
const PANEL = `${PANE} > :last-child`

/** The panel's controls within a scrollbar's reach of the content's right edge:
 *  GTK's took the clicks on the last 20 px (measured, WebKitGTK 2.54.1). */
const find = selector => {
  const panel = document.querySelector(selector)
  // A page that fits is made too short for what it holds. A panel says its own
  // height where that is more than its content's, so it says the content's only
  // while it has none.
  if (panel.scrollHeight <= panel.clientHeight + 1) {
    panel.style.maxHeight = '0px'
    panel.style.maxHeight = `${Math.round(panel.scrollHeight * 0.7)}px`
  }
  // Where the content ends: before a scrollbar that has room of its own.
  const edge = panel.getBoundingClientRect().left + panel.clientLeft + panel.clientWidth
  const controls = [...panel.querySelectorAll('button, a[href], input, select, textarea, label')]
    .filter(control => !control.disabled && control.getClientRects().length > 0)
    .filter(control => control.getBoundingClientRect().right > edge - 20)
  window.edgeCheck?.stop()
  const reached = []
  const hear = event => {
    event.preventDefault()
    event.stopImmediatePropagation()
    if (event.type === 'click') reached.push(event.target)
  }
  const types = ['pointerdown', 'mousedown', 'pointerup', 'mouseup', 'click']
  for (const type of types) window.addEventListener(type, hear, true)
  window.edgeCheck = {
    controls,
    reached,
    stop: () => {
      for (const type of types) window.removeEventListener(type, hear, true)
      panel.style.maxHeight = ''
      delete window.edgeCheck
    },
  }
  return { controls: controls.length, scrolls: panel.scrollHeight > panel.clientHeight + 1 }
}

/** Brings a control into view: where its right end is, and what it is called. */
const show = at => {
  const control = window.edgeCheck.controls[at]
  control.scrollIntoView({ block: 'center' })
  window.edgeCheck.reached.length = 0
  const box = control.getBoundingClientRect()
  const name = control.getAttribute('aria-label') ?? control.closest('label')?.textContent ?? control.textContent
  return { x: box.right - Math.min(3, box.width / 2), y: box.top + box.height / 2, name: `${control.tagName.toLowerCase()} "${name.trim().slice(0, 50)}"` }
}

const took = at => {
  const control = window.edgeCheck.controls[at]
  return window.edgeCheck.reached.some(target => control.contains(target) || target.contains(control))
}

export const edgeSteps = [
  [/^every control at the right edge of Settings' (.+) page takes a click$/u, async (w, a) => {
    const settings = w.page.getByRole('dialog', { name: 'Settings', exact: true })
    if ((await settings.count()) === 0) {
      await w.back()
      await w.page.getByRole('button', { name: 'Menu', exact: true }).click()
      await w.entry('Settings').click()
    }
    await settingsPage(settings, a.text(0))
    await w.page.locator(PANEL).waitFor({ timeout: DEFAULT })
    const { controls, scrolls } = await w.page.evaluate(find, PANEL)
    if (!scrolls || controls === 0) throw new Error(`nothing to check: ${controls} controls at the edge; the page ${scrolls ? 'scrolls' : 'fits'}`)
    const dead = []
    for (let at = 0; at < controls; at += 1) {
      const { x, y, name } = await w.page.evaluate(show, at)
      await w.page.clickAt(x, y)
      const heard = await eventually(1000, async () => w.page.evaluate(took, at), 'the click').then(() => true, () => false)
      if (!heard) dead.push(name)
    }
    await w.page.evaluate(() => window.edgeCheck.stop())
    if (dead.length > 0) throw new Error(`${dead.length} of ${controls} take no click: ${dead.join('; ')}`)
  }],
]
