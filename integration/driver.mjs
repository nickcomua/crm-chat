// One page API for the integration scenarios, over every shell:
//
//   web      the website in Chromium, driven over the DevTools Protocol
//            (cdp.mjs);
//   desktop  the Tauri app (.#desktop) in WebKitGTK, driven by WebDriver
//            (WebKitWebDriver) in a private Xvfb display;
//   android  the Android app's test build on a device or Waydroid, driven the
//            same way over the WebView's DevTools socket through adb.
//
// Element queries run in the page (ENGINE below), the same code in both
// shells, so a locator matches the same elements in both. Clicks, typing,
// keys, file uploads and screenshots go through each shell's automation, as
// a user's input would. The locators are named as Playwright's are, and are as
// strict: an action on a locator that matches two elements fails.
import { spawn } from 'node:child_process'
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { access, mkdir, mkdtemp, readdir, readFile, rm, stat, writeFile } from 'node:fs/promises'
import { createServer } from 'node:net'
import { join, resolve as resolvePath } from 'node:path'
import { tmpdir } from 'node:os'
import { setTimeout as delay } from 'node:timers/promises'

import { connectSocket, Downloads, launchChromium, Page } from './cdp.mjs'

/**
 * The processes that run now, each parent with its children. Read at one go:
 * file by file through Node's thread pool, 700 processes take 7 to 20 s on a
 * busy machine, and at one go well under one.
 */
export const processTree = () => {
  const children = new Map()
  for (const entry of readdirSync('/proc')) {
    if (!/^\d+$/.test(entry)) continue
    let stat
    try {
      stat = readFileSync(`/proc/${entry}/stat`, 'utf8')
    } catch {
      // Gone already.
      continue
    }
    // pid (comm) state ppid …: comm may hold spaces, so read after it.
    const [state, parent] = stat.slice(stat.lastIndexOf(')') + 2).split(' ')
    if (state !== 'Z') children.set(Number(parent), [...(children.get(Number(parent)) ?? []), Number(entry)])
  }
  return children
}

const DEFAULT_TIMEOUT = 30_000
// What the browser's window shows: a computer's screen, or a phone's.
const SCREEN = { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false }
const PHONE = { width: 412, height: 915, deviceScaleFactor: 2.625, mobile: true }
// The protocol's names of the permissions a scenario grants.
const PERMISSIONS = { microphone: 'audioCapture', camera: 'videoCapture' }

// Runs in the page. Defines globalThis.__crmq once per document.
const ENGINE = String.raw`
globalThis.__crmq ??= (() => {
  const norm = value => String(value ?? '').replace(/\s+/g, ' ').trim()
  const match = (m, text) =>
    m.regex !== undefined
      ? new RegExp(m.regex, m.flags).test(text)
      : m.exact
        ? text === norm(m.text)
        : text.toLowerCase().includes(norm(m.text).toLowerCase())
  const displayNone = el => {
    for (let node = el; node instanceof Element; node = node.parentElement) {
      if (getComputedStyle(node).display === 'none') return true
    }
    return false
  }
  const hiddenForAria = el => {
    if (!el.isConnected) return true
    for (let node = el; node instanceof Element; node = node.parentElement) {
      if (node.getAttribute('aria-hidden') === 'true') return true
    }
    const style = getComputedStyle(el)
    if (style.visibility === 'hidden' || style.visibility === 'collapse') return true
    return displayNone(el)
  }
  const implicitRole = el => {
    const tag = el.localName
    if (tag === 'button') return 'button'
    if (tag === 'a') return el.hasAttribute('href') ? 'link' : null
    if (tag === 'input') {
      const type = (el.getAttribute('type') ?? 'text').toLowerCase()
      if (['button', 'submit', 'reset', 'image'].includes(type)) return 'button'
      if (type === 'checkbox' || type === 'radio') return type
      if (type === 'range') return 'slider'
      if (type === 'search') return 'searchbox'
      if (type === 'hidden' || type === 'file' || type === 'color') return null
      return 'textbox'
    }
    if (tag === 'textarea') return 'textbox'
    if (tag === 'select') return el.multiple || el.size > 1 ? 'listbox' : 'combobox'
    if (tag === 'dialog') return 'dialog'
    if (tag === 'progress') return 'progressbar'
    if (tag === 'output') return 'status'
    if (tag === 'img') return el.getAttribute('alt') === '' ? 'presentation' : 'img'
    if (tag === 'ul' || tag === 'ol') return 'list'
    if (tag === 'li') return 'listitem'
    if (tag === 'nav') return 'navigation'
    if (tag === 'main') return 'main'
    // A section is a region only once it has a name.
    if (tag === 'section') return labelText(el) === '' ? null : 'region'
    if (/^h[1-6]$/.test(tag)) return 'heading'
    return null
  }
  const roleOf = el => (el.getAttribute('role') ?? '').trim().split(/\s+/)[0] || implicitRole(el)
  // Roles whose accessible name comes from their content (WAI-ARIA).
  const nameFromContent = new Set([
    'button', 'link', 'heading', 'menuitem', 'menuitemcheckbox', 'menuitemradio',
    'option', 'tab', 'cell', 'checkbox', 'radio', 'switch', 'tooltip', 'treeitem',
    'row', 'columnheader', 'rowheader', 'listitem',
  ])
  const contentName = el => {
    const parts = []
    const walk = node => {
      for (const child of node.childNodes) {
        if (child.nodeType === Node.TEXT_NODE) {
          parts.push(child.data)
          continue
        }
        if (!(child instanceof Element) || child.getAttribute('aria-hidden') === 'true') continue
        const style = getComputedStyle(child)
        if (style.display === 'none') continue
        const pad = style.display.startsWith('inline') ? '' : ' '
        const label = child.getAttribute('aria-label')
        if (label !== null && norm(label) !== '') {
          parts.push(pad + label + pad)
        } else if (child.localName === 'img') {
          parts.push(pad + (child.getAttribute('alt') ?? '') + pad)
        } else {
          parts.push(pad)
          walk(child)
          parts.push(pad)
        }
      }
    }
    walk(el)
    return norm(parts.join(''))
  }
  const labelledBy = el => {
    const ids = el.getAttribute('aria-labelledby')
    if (ids === null) return ''
    return norm(ids.split(/\s+/).map(id => document.getElementById(id)?.textContent ?? '').join(' '))
  }
  const labelText = el => {
    const by = labelledBy(el)
    if (by !== '') return by
    const aria = norm(el.getAttribute('aria-label'))
    if (aria !== '') return aria
    return el.labels ? norm([...el.labels].map(label => label.textContent).join(' ')) : ''
  }
  const nameOf = el => {
    const label = labelText(el)
    if (label !== '') return label
    if (['input', 'textarea', 'select'].includes(el.localName)) {
      if (el.localName === 'input' && ['button', 'submit', 'reset'].includes(el.type)) return norm(el.value)
      return norm(el.getAttribute('title') ?? el.getAttribute('placeholder'))
    }
    if (el.localName === 'img') return norm(el.getAttribute('alt') ?? el.getAttribute('title'))
    if (nameFromContent.has(roleOf(el))) {
      const text = contentName(el)
      if (text !== '') return text
    }
    return norm(el.getAttribute('title'))
  }
  const ordered = list => {
    const unique = [...new Set(list)]
    return unique.sort((a, b) =>
      a === b ? 0 : a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING ? -1 : 1,
    )
  }
  const all = roots => ordered(roots.flatMap(root => [...root.querySelectorAll('*')]))
  const skipText = new Set(['script', 'style', 'noscript', 'template', 'head', 'title'])
  const step = (roots, s) => {
    switch (s.k) {
      case 'css':
        return ordered(roots.flatMap(root => [...root.querySelectorAll(s.sel)]))
      case 'role':
        return all(roots).filter(
          el => roleOf(el) === s.role && !hiddenForAria(el) && (s.name === undefined || match(s.name, nameOf(el))),
        )
      case 'text':
        // The innermost elements whose text matches.
        return all(roots).filter(
          el =>
            !skipText.has(el.localName) &&
            match(s.m, norm(el.textContent)) &&
            ![...el.children].some(child => !skipText.has(child.localName) && match(s.m, norm(child.textContent))),
        )
      case 'label':
        return all(roots).filter(el => {
          const label = labelText(el)
          return label !== '' && match(s.m, label)
        })
      case 'filter':
        return roots.filter(
          el =>
            (s.hasText === undefined || match(s.hasText, norm(el.textContent))) &&
            (s.has === undefined || resolve(s.has, [el]).length > 0),
        )
      case 'nth': {
        const index = s.i < 0 ? roots.length + s.i : s.i
        return roots[index] === undefined ? [] : [roots[index]]
      }
      case 'or':
        return ordered([...resolve(s.a), ...resolve(s.b)])
      default:
        throw new Error('unknown locator step ' + s.k)
    }
  }
  const resolve = (chain, roots = [document]) => chain.reduce(step, roots)
  const visible = el => {
    const rect = el.getBoundingClientRect()
    if (rect.width <= 0 || rect.height <= 0) return false
    const style = getComputedStyle(el)
    return style.visibility !== 'hidden' && style.visibility !== 'collapse' && !displayNone(el)
  }
  const enabled = el => !(el.disabled === true || el.closest('[aria-disabled="true"]') !== null)
  const describe = chain => chain.map(s => s.k + ':' + JSON.stringify(s.sel ?? s.role ?? s.m ?? s.i ?? '')).join(' > ')
  // The only element, or a reason why not: { el } or { wait } or { error }.
  const single = (chain, state) => {
    const found = resolve(chain)
    if (found.length === 0) return { wait: 'no element matches ' + describe(chain) }
    if (found.length > 1) return { error: 'strict mode violation: ' + found.length + ' elements match ' + describe(chain) }
    const el = found[0]
    if (state === 'visible' && !visible(el)) return { wait: 'element is not visible: ' + describe(chain) }
    if (state === 'enabled' && !(visible(el) && enabled(el))) return { wait: 'element is not visible and enabled: ' + describe(chain) }
    if (state === 'enabled') el.scrollIntoView({ block: 'center', inline: 'center' })
    return { el }
  }
  return { resolve, single, visible, enabled, norm }
})();
`

// Records revoked object URLs in __revoked, which the media scenario reads to
// explain a dead blob: URL. Both shells install it, as an init script in the
// browser.
const REVOKED = String.raw`
if (globalThis.__revoked === undefined) {
  const revoke = URL.revokeObjectURL.bind(URL)
  globalThis.__revoked = []
  URL.revokeObjectURL = url => {
    globalThis.__revoked.push(url + ' ' + new Error().stack?.split('\n').slice(2, 6).join(' <- '))
    return revoke(url)
  }
}
`

// The desktop shell's stand-in for the page events of Chromium's DevTools:
// errors, unhandled rejections and console output collect in __crmEvents. The
// browser does not get it; DevTools reports those itself.
const INSTRUMENT = String.raw`
${REVOKED}
if (globalThis.__crmEvents === undefined) {
  globalThis.__crmEvents = []
  const push = (kind, type, text) => globalThis.__crmEvents.push({ kind, type, text: String(text).slice(0, 2000) })
  addEventListener('error', event => {
    // The HTML spec's benign notice that a ResizeObserver callback resized
    // something again. It is an error event but no exception, so DevTools
    // never reports it; skip it here too.
    if (event.error == null && /^ResizeObserver loop/.test(event.message)) return
    push('pageerror', 'error', [event.error?.name, event.message, event.error?.stack].filter(Boolean).join(' | '))
  })
  addEventListener('unhandledrejection', event => push('pageerror', 'error', event.reason?.stack ?? event.reason?.message ?? String(event.reason)))
  for (const type of ['error', 'warn', 'log', 'info']) {
    const original = console[type].bind(console)
    console[type] = (...args) => {
      push('console', type === 'warn' ? 'warning' : type, args.map(arg => (arg instanceof Error ? arg.stack ?? arg.message : String(arg))).join(' '))
      return original(...args)
    }
  }
}
`

const matcher = (value, exact = false) =>
  value instanceof RegExp
    ? { regex: value.source, flags: value.flags }
    : { text: String(value), exact }

const json = value => JSON.stringify(value === undefined ? null : value)

/** An expression that runs `fn(arg, __crmq)` in the page. */
const pageCall = (fn, arg) =>
  `(() => { ${ENGINE}; return (${fn.toString()})(${json(arg)}, globalThis.__crmq) })()`

/**
 * An expression that runs `fn(element, arg)` on the only element `chain`
 * matches (or `fn(elements, arg)` on all of them), resolving to
 * `{ value }`, or `{ wait }` while there is no such element, or `{ error }`.
 */
const elementCall = (chain, fn, arg, all = false) => `(async () => { ${ENGINE};
  const q = globalThis.__crmq
  const steps = ${json(chain)}
  const fn = ${fn.toString()}
  if (${all}) return { value: await fn(q.resolve(steps), ${json(arg)}) }
  const found = q.single(steps)
  if (found.el === undefined) return found
  return { value: await fn(found.el, ${json(arg)}) }
})()`

/** A look at an element (two or three frames) that took longer is told of. */
const SLOW_LOOK = Number(process.env.CRM_CHAT_SLOW_LOOK_MS ?? 3000)

const until = async (timeout, probe) => {
  const deadline = Date.now() + timeout
  // An element moves between two frames of a look. Where a frame takes
  // seconds (software GL compiling its shaders, a machine under load), one
  // look can take the whole time and has seen a dialog's first moment: it is
  // looked at again.
  let moving = 0
  for (;;) {
    const began = Date.now()
    const result = await probe()
    const took = Date.now() - began
    if (took > SLOW_LOOK) console.error(`note: the page took ${(took / 1000).toFixed(1)} s to draw the frames of one look`)
    if (result.moving === true) moving += 1
    if (result.error !== undefined) {
      throw new Error(result.error)
    }
    if (result.wait === undefined) {
      return result
    }
    if (Date.now() >= deadline && !(result.moving === true && moving < 3)) {
      throw new Error(`timed out after ${timeout}ms: ${result.wait}${result.moving === true ? ` (${moving} looks, the last took ${took} ms)` : ''}`)
    }
    await delay(100)
  }
}

export class Locator {
  constructor(driver, chain) {
    this.driver = driver
    this.chain = chain
  }

  with(...steps) {
    return new Locator(this.driver, [...this.chain, ...steps])
  }

  locator(selector, options = {}) {
    const next = this.with({ k: 'css', sel: selector })
    return options.hasText === undefined && options.has === undefined ? next : next.filter(options)
  }

  getByRole(role, options = {}) {
    return this.with({
      k: 'role',
      role,
      ...(options.name === undefined ? {} : { name: matcher(options.name, options.exact) }),
    })
  }

  getByText(text, options = {}) {
    return this.with({ k: 'text', m: matcher(text, options.exact) })
  }

  getByLabel(text, options = {}) {
    return this.with({ k: 'label', m: matcher(text, options.exact) })
  }

  filter({ hasText, has } = {}) {
    return this.with({
      k: 'filter',
      ...(hasText === undefined ? {} : { hasText: matcher(hasText) }),
      ...(has === undefined ? {} : { has: has.chain }),
    })
  }

  or(other) {
    return new Locator(this.driver, [{ k: 'or', a: this.chain, b: other.chain }])
  }

  first() {
    return this.with({ k: 'nth', i: 0 })
  }

  last() {
    return this.with({ k: 'nth', i: -1 })
  }

  nth(index) {
    return this.with({ k: 'nth', i: index })
  }

  count() {
    return this.driver.evaluate((chain, q) => q.resolve(chain).length, this.chain)
  }

  /** Whether the first match is visible; false when nothing matches. */
  isVisible() {
    return this.driver.evaluate((chain, q) => {
      const found = q.resolve(chain)
      return found.length > 0 && q.visible(found[0])
    }, this.chain)
  }

  isEnabled(options = {}) {
    return this.evaluate(el => !(el.disabled === true || el.closest('[aria-disabled="true"]') !== null), undefined, options)
  }

  /** Waits for the only matching element, then returns `fn(element, arg)`. */
  async evaluate(fn, arg, options = {}) {
    const result = await until(options.timeout ?? DEFAULT_TIMEOUT, () =>
      this.driver.run(elementCall(this.chain, fn, arg)),
    )
    return result.value
  }

  async evaluateAll(fn, arg) {
    return (await this.driver.run(elementCall(this.chain, fn, arg, true))).value
  }

  getAttribute(name, options = {}) {
    return this.evaluate((el, attribute) => el.getAttribute(attribute), name, options)
  }

  innerText(options = {}) {
    return this.evaluate(el => el.innerText, undefined, options)
  }

  textContent(options = {}) {
    return this.evaluate(el => el.textContent, undefined, options)
  }

  allTextContents() {
    return this.evaluateAll(els => els.map(el => el.textContent ?? ''))
  }

  boundingBox(options = {}) {
    return this.evaluate(el => {
      const rect = el.getBoundingClientRect()
      return { x: rect.x, y: rect.y, width: rect.width, height: rect.height }
    }, undefined, options)
  }

  async waitFor({ state = 'visible', timeout = DEFAULT_TIMEOUT } = {}) {
    await until(timeout, () =>
      this.driver.evaluate(
        ([chain, wanted], q) => {
          const found = q.resolve(chain)
          if (found.length > 1 && (wanted === 'visible' || wanted === 'attached')) {
            return { error: `strict mode violation: ${found.length} elements match` }
          }
          const shown = found.length === 1 && q.visible(found[0])
          const ok =
            wanted === 'attached' ? found.length === 1
            : wanted === 'detached' ? found.length === 0
            : wanted === 'hidden' ? !shown
            : shown
          return ok ? {} : { wait: `waiting for the element to be ${wanted}` }
        },
        [this.chain, state],
      ),
    )
  }

  click(options = {}) {
    return this.driver.act(this.chain, 'click', undefined, options.timeout ?? DEFAULT_TIMEOUT)
  }

  /** Ticks a checkbox that is not ticked yet. */
  async check(options = {}) {
    if (!(await this.evaluate(el => el.checked, undefined, options))) await this.click(options)
  }

  /** A right click: the page's context menu (a long press on a phone). */
  rightClick(options = {}) {
    return this.driver.act(this.chain, 'rightClick', undefined, options.timeout ?? DEFAULT_TIMEOUT)
  }

  fill(text, options = {}) {
    return this.driver.act(this.chain, 'fill', text, options.timeout ?? DEFAULT_TIMEOUT)
  }

  /** What a field or a list holds. */
  inputValue(options = {}) {
    return this.evaluate(el => el.value, undefined, options)
  }

  /**
   * Chooses in a drop-down list, by an option's value or `{ label }`. The
   * system draws the open list, where no click of the driver's lands.
   */
  selectOption(wanted, options = {}) {
    return this.evaluate(
      (el, want) => {
        const option = [...el.options].find(one => (typeof want === 'string' ? one.value === want : one.textContent.trim() === want.label))
        if (option === undefined) throw new Error('no such option: ' + JSON.stringify(want) + ' in ' + [...el.options].map(one => one.textContent).join(', '))
        if (el.disabled) throw new Error('the list is disabled')
        el.value = option.value
        el.dispatchEvent(new Event('input', { bubbles: true }))
        el.dispatchEvent(new Event('change', { bubbles: true }))
      },
      wanted,
      options,
    )
  }

  setInputFiles(path, options = {}) {
    return this.driver.act(this.chain, 'files', path, options.timeout ?? DEFAULT_TIMEOUT)
  }

  screenshot({ path, timeout = DEFAULT_TIMEOUT }) {
    return this.driver.act(this.chain, 'screenshot', path, timeout)
  }
}

// Clicks and typing need a visible, enabled element; file inputs and
// screenshots only one that exists.
const actionState = action => (action === 'files' || action === 'screenshot' ? 'attached' : 'enabled')

const freePort = () =>
  new Promise((resolve, reject) => {
    const probe = createServer()
    probe.once('error', reject)
    probe.listen(0, '127.0.0.1', () => {
      const { port } = probe.address()
      probe.close(() => resolve(port))
    })
  })

class Driver {
  constructor(target) {
    this.target = target
    this.touch = false
    this.events = []
  }

  locator(selector, options) {
    return new Locator(this, []).locator(selector, options)
  }

  getByRole(role, options) {
    return new Locator(this, []).getByRole(role, options)
  }

  getByText(text, options) {
    return new Locator(this, []).getByText(text, options)
  }

  getByLabel(text, options) {
    return new Locator(this, []).getByLabel(text, options)
  }

  /** Runs `fn(arg)` in the page and returns its (JSON) result. */
  evaluate(fn, arg) {
    return this.run(pageCall(fn, arg))
  }

  viewport() {
    return this.evaluate(() => ({ width: innerWidth, height: innerHeight }))
  }

  /** Page errors and console output since the shell opened. */
  async problems() {
    return this.events
  }

  /**
   * One of the inspector's tools (Effect UI's devtools; its README lists
   * them), in a page built with it (web/src/entry.inspect.ts). It reads the
   * app's Model and its log of messages and Commands. It is for waiting,
   * for checks of state and for telling why something failed; what a person
   * does and sees goes through the page's elements.
   */
  async inspect(tool, input = {}) {
    const answer = await this.evaluate(([name, given]) => globalThis.crmChatInspector.call(name, given), [tool, input])
    if (answer?.isError === true) throw new Error(`inspector ${tool}: ${answer.error}`)
    return answer
  }

  /** Whether the page was built with the inspector. */
  inspected() {
    return this.evaluate(() => globalThis.crmChatInspector !== undefined)
  }

  /** The part of the app's Model at `path` (keys from its root). */
  model(...path) {
    return this.inspect('get_state', { instance: 0, path: ['model', ...path] })
  }

  /**
   * The names of the Commands the app is running now. What the page hears
   * from the network all the time is a Subscription, no Command. What it asks
   * for again and again (the message requests, the friend requests) is a
   * Command that first waits, its `wait` in ms: one is always there, and
   * nothing A did is under way in it.
   */
  async pending() {
    const { rows } = await this.inspect('list_entries', { filter: 'commands', limit: 500 })
    return rows.filter(row => row.tag === 'CommandStarted' && row.label.endsWith(' running') && !(row.fields?.wait > 0)).map(row => row.label.slice(0, -' running'.length))
  }
}

// Runs in the page: the only element `chain` matches, once it is ready for
// `action`, as { x, y } to press or { clip } to photograph, or { wait } or
// { error }. The checks are those a person's eye makes: the element is shown,
// enabled, keeps still for two frames, and nothing lies over the point that
// is pressed.
const aim = (chain, action) => `(async () => { ${ENGINE};
  const q = globalThis.__crmq
  const found = q.single(${json(chain)}, 'enabled')
  if (found.el === undefined) return found
  const el = found.el
  const frame = () => new Promise(resolve => requestAnimationFrame(() => resolve()))
  const box = () => {
    const r = el.getBoundingClientRect()
    return [r.x, r.y, r.width, r.height].join(',')
  }
  await frame()
  const before = box()
  await frame()
  // An animation that waits for its first picture has not moved anything yet.
  const starting = document.getAnimations().some(move => move.pending && move.effect?.target?.contains(el))
  if (!el.isConnected || starting || box() !== before) return { wait: 'the element is still moving', moving: true }
  // A link over two lines is two boxes, with a gap between them: the first
  // box in view is pressed, in its middle.
  const shown = [...el.getClientRects()]
    .map(r => ({ x: Math.max(0, r.left), y: Math.max(0, r.top), right: Math.min(innerWidth, r.right), bottom: Math.min(innerHeight, r.bottom) }))
    .find(r => r.right - r.x > 0 && r.bottom - r.y > 0 && (r.right - r.x) * (r.bottom - r.y) > 0.99)
  if (shown === undefined) return { wait: 'the element is outside the view' }
  const x = (shown.x + shown.right) / 2
  const y = (shown.y + shown.bottom) / 2
  const hit = document.elementFromPoint(x, y)
  if (hit === null || !el.contains(hit)) {
    return { wait: 'another element would receive the ${action}: ' + (hit?.outerHTML ?? 'nothing').slice(0, 120) }
  }
  // The page can still move between this check and the press. One press
  // (down to its click) is watched: its first event decides, and a press
  // that lands on another element is stopped before the page sees it.
  globalThis.__crmPress?.end()
  const press = { hit: undefined }
  press.done = new Promise(resolve => { press.finish = resolve })
  const guard = event => {
    // A row may be another chat's by the time it is pressed: the element has
    // to be what was asked for still.
    if (press.hit === undefined) press.hit = event.composedPath().includes(el) && q.single(${json(chain)}, 'enabled').el === el
    // The click goes where the pointer is let go, and a finger's is aimed
    // afresh after that: an element that moved meanwhile has not had it. (One
    // that is gone, or covered, was so by what its press did.)
    else if (event.type === 'click' && el.isConnected && box() !== before && !event.composedPath().includes(el)) press.hit = false
    if (!press.hit) {
      event.preventDefault()
      event.stopImmediatePropagation()
    }
    if (event.type === 'click' || event.type === 'contextmenu') press.finish()
  }
  const types = ['pointerdown', 'mousedown', 'touchstart', 'pointerup', 'mouseup', 'touchend', 'click', 'auxclick', 'contextmenu']
  for (const type of types) addEventListener(type, guard, { capture: true, passive: false })
  press.end = () => {
    for (const type of types) removeEventListener(type, guard, { capture: true })
    globalThis.__crmPress = undefined
  }
  globalThis.__crmPress = press
  return { x, y }
})()`

// Runs in the page: whether the press `aim` watched missed its element. A
// finger's click comes a moment after it lifts, so that is waited for.
const landed = finger => `(async () => {
  const press = globalThis.__crmPress
  if (press === undefined) return true
  if (${finger}) await Promise.race([press.done, new Promise(resolve => setTimeout(resolve, 500))])
  press.end()
  return press.hit !== false
})()`

/** The website in Chromium, over the DevTools Protocol (cdp.mjs). */
class WebShell extends Driver {
  constructor(options) {
    super('web')
    this.options = options
    // Whether the screen takes fingers, and clicks are taps.
    this.touch = options.phone === true
    this.taps = this.touch
  }

  async launch() {
    const { url, executable, profile, args = [], permissions = [] } = this.options
    this.browser = await launchChromium({ executable, profile, args, headless: process.env.CRM_CHAT_HEADED !== '1' })
    const { connection, targetId } = this.browser
    this.downloads = await Downloads.start(connection)
    if (permissions.length > 0) {
      await connection.send('Browser.grantPermissions', { permissions: permissions.map(name => PERMISSIONS[name]) })
    }
    const { sessionId } = await connection.send('Target.attachToTarget', { targetId, flatten: true })
    await this.attach(connection, sessionId)
    await this.page.send('Emulation.setDeviceMetricsOverride', this.touch ? PHONE : SCREEN)
    if (this.touch) {
      await this.page.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 })
    }
    await this.page.goto(url)
  }

  /** Takes over a tab, before it loads the page. */
  async attach(connection, sessionId) {
    this.page = new Page(connection, sessionId, event => this.events.push(event))
    await this.page.start()
    await this.page.addInitScript(REVOKED)
    await this.options.prepare?.(this.page)
  }

  run(expression) {
    return this.page.evaluate(expression)
  }

  async act(chain, action, value, timeout) {
    if (action === 'click' || action === 'rightClick') return this.click(chain, action, timeout)
    if (action === 'fill') return this.fill(chain, value, timeout)
    if (action === 'files') return this.files(chain, value, timeout)
    if (action === 'screenshot') return this.photograph(chain, value, timeout)
    throw new Error(`no action ${action}`)
  }

  async click(chain, action, timeout) {
    const deadline = Date.now() + timeout
    for (;;) {
      const { x, y } = await until(Math.max(0, deadline - Date.now()), () =>
        this.run(aim(chain, action === 'click' ? 'click' : 'right click')),
      )
      // A long press sent through DevTools comes out as a tap: the browser
      // does not time it. The mouse's right button opens the same menu.
      if (this.taps && action === 'click') await this.tap(x, y)
      else await this.clickAt(x, y, action === 'click' ? 'left' : 'right')
      // A click that left the page took its watch with it.
      if (await this.run(landed(this.taps)).catch(() => true)) return
      if (Date.now() >= deadline) {
        throw new Error(`timed out after ${timeout}ms: the element moved away as it was clicked: ${JSON.stringify(chain).slice(0, 200)}`)
      }
      await delay(100)
    }
  }

  /** One finger down and up again at (x, y). */
  async tap(x, y) {
    await this.page.touch('touchStart', [{ x, y }])
    await this.page.touch('touchEnd', [])
  }

  /**
   * Puts `text` in a field in place of what it holds: the field focused and
   * its content selected, then typed over, as a paste would.
   */
  async fill(chain, text, timeout) {
    const { value } = await until(timeout, () =>
      this.evaluate(
        ([steps, text], q) => {
          const found = q.single(steps, 'enabled')
          if (found.el === undefined) return found
          const el = found.el
          if (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement) {
            if (el.readOnly) return { wait: 'the field is read-only' }
            // A date's or a time's parts take keys, never a whole text put
            // in: it is set as the field's own picker sets it.
            if (el.type === 'date' || el.type === 'time') {
              el.focus()
              Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(el, text)
              if (el.value !== text) return { error: `"${text}" is no ${el.type}` }
              el.dispatchEvent(new Event('input', { bubbles: true }))
              el.dispatchEvent(new Event('change', { bubbles: true }))
              return { value: 'set' }
            }
            el.focus()
            el.select()
          } else if (el.isContentEditable) {
            el.focus()
            getSelection().selectAllChildren(el)
          } else {
            return { error: 'the element is no field: ' + el.outerHTML.slice(0, 120) }
          }
          return el.contains(document.activeElement) ? {} : { wait: 'the field does not take the focus' }
        },
        [chain, String(text)],
      ),
    )
    if (value === 'set') return
    if (text === '') await this.page.press('Delete')
    else await this.page.insertText(String(text))
  }

  /** The file input `chain` names (or labels), as an object of the page. */
  async fileInput(chain, count, timeout) {
    await until(timeout, () =>
      this.evaluate(
        ([steps, files], q) => {
          const found = q.single(steps)
          if (found.el === undefined) return found
          const input = found.el instanceof HTMLInputElement ? found.el : (found.el.control ?? found.el.querySelector('input[type=file]'))
          if (!(input instanceof HTMLInputElement) || input.type !== 'file') return { error: 'the element is no file input' }
          if (files > 1 && !input.multiple) return { error: 'the file input takes one file' }
          globalThis.__crmInput = input
          return {}
        },
        [chain, count],
      ),
    )
    return this.page.object('globalThis.__crmInput')
  }

  /** Picks files, as the browser's file dialog does. */
  async files(chain, value, timeout) {
    const files = (Array.isArray(value) ? value : [value]).map(path => resolvePath(path))
    // The browser takes a path to nothing without a word.
    await Promise.all(files.map(path => access(path)))
    const objectId = await this.fileInput(chain, files.length, timeout)
    await this.page.send('DOM.setFileInputFiles', { files, objectId })
  }

  /**
   * Picks files for a page on another machine, where their paths name
   * nothing: the bytes go into the page in pieces, and the page sets the
   * files on the input as a file picker would.
   */
  async sendFiles(chain, value, timeout) {
    const paths = Array.isArray(value) ? value : [value]
    await this.evaluate(() => {
      globalThis.__crmFiles = []
    })
    for (const path of paths) {
      const bytes = await readFile(path)
      await this.evaluate(() => {
        globalThis.__crmFiles.push([])
      })
      for (let at = 0; at < bytes.length; at += FILE_PIECE) {
        await this.evaluate(piece => {
          const text = atob(piece)
          const part = new Uint8Array(text.length)
          for (let index = 0; index < text.length; index += 1) {
            part[index] = text.charCodeAt(index)
          }
          globalThis.__crmFiles.at(-1).push(part)
        }, bytes.subarray(at, at + FILE_PIECE).toString('base64'))
      }
    }
    await this.fileInput(chain, paths.length, timeout)
    await this.evaluate(
      files => {
        const input = globalThis.__crmInput
        const transfer = new DataTransfer()
        files.forEach(({ name, type }, index) =>
          transfer.items.add(new File(globalThis.__crmFiles[index], name, { type })),
        )
        delete globalThis.__crmFiles
        input.files = transfer.files
        input.dispatchEvent(new Event('input', { bubbles: true }))
        input.dispatchEvent(new Event('change', { bubbles: true }))
      },
      paths.map(path => ({ name: path.split('/').pop(), type: mimeOf(path) })),
    )
  }

  async photograph(chain, path, timeout) {
    const { clip } = await until(timeout, () =>
      this.run(`(async () => { ${ENGINE};
        const found = globalThis.__crmq.single(${json(chain)}, 'visible')
        if (found.el === undefined) return found
        found.el.scrollIntoView({ block: 'center', inline: 'center' })
        const frame = () => new Promise(resolve => requestAnimationFrame(() => resolve()))
        await frame()
        const before = found.el.getBoundingClientRect()
        await frame()
        const r = found.el.getBoundingClientRect()
        if (r.x !== before.x || r.y !== before.y || r.width !== before.width || r.height !== before.height) {
          return { wait: 'the element is still moving' }
        }
        const x = Math.floor(r.x)
        const y = Math.floor(r.y)
        return { clip: { x: x + scrollX, y: y + scrollY, width: Math.ceil(r.right) - x, height: Math.ceil(r.bottom) - y } }
      })()`),
    )
    await this.page.screenshot(path, clip)
  }

  async press(key) {
    await this.page.press(key)
  }

  async clickAt(x, y, button = 'left') {
    await this.page.mouseMove(x, y)
    await this.page.mouseDown(button)
    await this.page.mouseUp(button)
  }

  /**
   * A one-finger swipe from (x1, y1) to (x2, y2), in page pixels, as touch
   * events through DevTools: what a phone sends.
   */
  async swipe(x1, y1, x2, y2, steps = 10) {
    const finger = await this.pointer('touch')
    try {
      await finger.down(x1, y1)
      await finger.move(x2, y2, steps)
      await finger.up()
    } finally {
      await finger.close()
    }
  }

  /**
   * A pointer pressed, moved and lifted step by step, in page pixels, so a
   * scenario can look at the page while it is held: the mouse ("mouse"), or
   * one finger as touch events through DevTools ("touch"). `move` without
   * `down` hovers the mouse. `close` lets go of anything still held.
   */
  async pointer(kind = 'mouse') {
    const page = this.page
    if (kind === 'mouse') {
      let held = false
      return {
        down: async (x, y) => {
          await page.mouseMove(x, y)
          await page.mouseDown()
          held = true
        },
        move: (x, y, steps = 1) => page.mouseMove(x, y, steps),
        up: async () => {
          held = false
          await page.mouseUp()
        },
        close: async () => {
          if (held) await page.mouseUp().catch(() => undefined)
        },
      }
    }
    if (kind !== 'touch') {
      throw new Error(`no pointer of kind ${kind}`)
    }
    let at
    return {
      down: async (x, y) => {
        await page.touch('touchStart', [{ x, y }])
        at = { x, y }
      },
      move: async (x, y, steps = 1) => {
        const from = at ?? { x, y }
        for (let step = 1; step <= steps; step += 1) {
          await page.touch('touchMove', [{ x: from.x + ((x - from.x) * step) / steps, y: from.y + ((y - from.y) * step) / steps }])
          await delay(16)
        }
        at = { x, y }
      },
      up: async () => {
        at = undefined
        await page.touch('touchEnd', [])
      },
      close: async () => {
        if (at !== undefined) await page.touch('touchEnd', []).catch(() => undefined)
      },
    }
  }

  /**
   * A two-finger pinch around (x, y), as touch events through DevTools: the
   * fingers go down side by side `from` pixels apart and move until they are
   * `to` apart, in `steps` moves. `hold` runs while they are still down.
   */
  async pinch(x, y, from, to, { steps = 12, hold } = {}) {
    const fingers = apart => [{ x: x - apart / 2, y }, { x: x + apart / 2, y }]
    try {
      await this.page.touch('touchStart', fingers(from))
      for (let step = 1; step <= steps; step += 1) {
        await this.page.touch('touchMove', fingers(from + ((to - from) * step) / steps))
        await delay(16)
      }
      if (hold !== undefined) await hold()
    } finally {
      await this.page.touch('touchEnd', []).catch(() => undefined)
    }
  }

  /** The mouse wheel turned at (x, y) by `deltaY` pixels (negative is up), with Ctrl held when `ctrl`. */
  async wheelAt(x, y, deltaY, { ctrl = false } = {}) {
    await this.page.mouseMove(x, y)
    if (ctrl) await this.page.keyDown('Control')
    try {
      await this.page.wheel(0, deltaY)
    } finally {
      if (ctrl) await this.page.keyUp('Control')
    }
  }

  /** A double click at (x, y). */
  async dblclickAt(x, y) {
    await this.page.mouseMove(x, y)
    for (const count of [1, 2]) {
      await this.page.mouseDown('left', count)
      await this.page.mouseUp('left', count)
    }
  }

  async screenshot(path) {
    await this.page.screenshot(path)
  }

  async reload() {
    await this.page.reload()
  }

  /** A new browser process on the same profile. */
  async restart() {
    await this.quit()
    await this.launch()
  }

  /** Closes the browser, keeping its profile: `launch()` starts it again. */
  async quit() {
    const { browser } = this
    this.browser = undefined
    if (browser === undefined) return
    // Closed, not killed: it writes its storage out first.
    await browser.connection.send('Browser.close').catch(() => undefined)
    await Promise.race([browser.exited, delay(10_000, undefined, { ref: false })])
    browser.kill()
    await this.downloads?.close()
  }

  /** Runs `action`, which starts a download; resolves to its size in bytes. */
  async download(action, timeout) {
    const finished = this.downloads.next(timeout)
    // `action` may fail first: its error is the one to report.
    finished.catch(() => undefined)
    await action()
    return (await stat(await finished)).size
  }

  /**
   * Account directories that hold a TDLib binlog in the Origin Private File
   * System, and whether the old IndexedDB copy (IDBFS) exists.
   */
  storedAccounts() {
    return this.evaluate(async () => {
      const root = await navigator.storage.getDirectory()
      const accounts = []
      for await (const [name, handle] of root.entries()) {
        if (handle.kind !== 'directory') continue
        for await (const [file, entry] of handle.entries()) {
          if (entry.kind === 'file' && file.endsWith('.binlog')) {
            accounts.push(name)
            break
          }
        }
      }
      const databases = await indexedDB.databases()
      return { accounts, legacy: databases.some(database => database.name === '/tdlib') }
    })
  }

  /**
   * What the client keeps of each chat's history download ("Go to first
   * message", the background download): every account's
   * `backfill/<chat>.json` in the Origin Private File System, as
   * [{ name, text }]. A file being written reads as "?".
   */
  backfillRecords() {
    return this.evaluate(async () => {
      const root = await navigator.storage.getDirectory()
      const records = []
      for await (const [account, handle] of root.entries()) {
        if (handle.kind !== 'directory') continue
        const dir = await handle.getDirectoryHandle('backfill').catch(() => null)
        if (dir === null) continue
        for await (const [file, entry] of dir.entries()) {
          if (entry.kind !== 'file') continue
          const text = await entry.getFile().then(
            blob => blob.text(),
            () => '?',
          )
          records.push({ name: `${account}/${file}`, text })
        }
      }
      return records
    })
  }

  async close() {
    await this.quit().catch(() => undefined)
  }
}

/** Runs adb; resolves to what it printed. */
const runAdb = (adb, args) =>
  new Promise((resolve, reject) => {
    const child = spawn(adb, args, { stdio: ['ignore', 'pipe', 'pipe'] })
    let out = ''
    let err = ''
    child.stdout.on('data', chunk => {
      out += chunk
    })
    child.stderr.on('data', chunk => {
      err += chunk
    })
    child.on('error', reject)
    child.on('close', code =>
      code === 0
        ? resolve(out)
        : reject(new Error(`adb ${args.slice(0, 5).join(' ')} exited ${code}: ${err.trim()}`)),
    )
  })

/**
 * The Android app's test build (.#android.debuggable) on the device adb
 * picks (ANDROID_SERIAL chooses one), driven over the WebView's DevTools
 * socket, which adb forwards. The test build is debuggable and
 * installed as <identifier>.test beside the app; only it turns on WebView
 * debugging (MainActivity.kt). Opening clears the test app's data, so a run
 * starts logged out, and closing clears it again. The release app and its
 * data are never touched.
 */
class AndroidShell extends WebShell {
  constructor(options) {
    super(options)
    this.target = 'android'
    // The scenarios' own gestures use a finger; clicks stay a mouse's here,
    // as they always were.
    this.touch = true
    this.taps = false
  }

  adb(...args) {
    return runAdb(this.options.adb, args)
  }

  async start() {
    await this.adb('shell', 'pm', 'clear', this.options.package)
    if (this.options.microphone) {
      // Otherwise Android asks the user when the page records.
      await this.adb('shell', 'pm', 'grant', this.options.package, 'android.permission.RECORD_AUDIO')
    }
    await this.launch()
  }

  async launch() {
    const { package: pkg, activity } = this.options
    await this.adb('shell', 'am', 'start', '-W', '-n', `${pkg}/${activity}`)
    // The WebView opens its DevTools socket, named after the app's process,
    // once it exists.
    const deadline = Date.now() + 30_000
    let socket
    while (socket === undefined) {
      const pid = (await this.adb('shell', 'pidof', pkg).catch(() => '')).trim()
      if (pid !== '') {
        const sockets = await this.adb('shell', 'cat', '/proc/net/unix')
        if (sockets.includes(`@webview_devtools_remote_${pid}`)) {
          socket = `webview_devtools_remote_${pid}`
        }
      }
      if (socket === undefined) {
        if (Date.now() > deadline) {
          throw new Error(`${pkg} opened no WebView DevTools socket`)
        }
        await delay(250)
      }
    }
    this.port = await freePort()
    await this.adb('forward', `tcp:${this.port}`, `localabstract:${socket}`)
    let url
    for (;;) {
      const targets = await fetch(`http://127.0.0.1:${this.port}/json/list`).then(
        reply => reply.json(),
        () => [],
      )
      url = targets.find(target => target.type === 'page' && target.url.startsWith('http://tauri.localhost'))?.webSocketDebuggerUrl
      if (url !== undefined) {
        break
      }
      if (Date.now() > deadline) {
        throw new Error(`${pkg} shows no page`)
      }
      await delay(250)
    }
    // The page loaded before this: the init script runs in later loads, and
    // now in this one. The page's own socket, not the browser's.
    this.connection = await connectSocket(url)
    await this.attach(this.connection, undefined)
    await this.run(`(() => { ${REVOKED} })()`)
  }

  files(chain, value, timeout) {
    return this.sendFiles(chain, value, timeout)
  }

  async disconnect() {
    this.connection?.close()
    this.connection = undefined
    if (this.port !== undefined) {
      await this.adb('forward', '--remove', `tcp:${this.port}`).catch(() => undefined)
      this.port = undefined
    }
  }

  /** The phone's Back key. */
  async systemBack() {
    await this.adb('shell', 'input', 'keyevent', 'KEYCODE_BACK')
  }

  /** Whether the app's activity left the foreground within `timeout` ms. */
  async leftApp(timeout) {
    const deadline = Date.now() + timeout
    for (;;) {
      const activities = await this.adb('shell', 'dumpsys', 'activity', 'activities')
      const resumed = activities.split('\n').filter(line => /ResumedActivity/.test(line))
      if (resumed.length > 0 && !resumed.some(line => line.includes(`${this.options.package}/`))) {
        return true
      }
      if (Date.now() > deadline) {
        return false
      }
      await delay(200)
    }
  }

  /**
   * Brings the app back to the front. A backgrounded app keeps its page; an
   * Android that finished the activity instead gets a new one, attached anew.
   */
  async resume() {
    await this.adb('shell', 'am', 'start', '-W', '-n', `${this.options.package}/${this.options.activity}`)
    const alive = await Promise.race([
      this.run('1').then(() => true, () => false),
      delay(3_000).then(() => false),
    ])
    if (!alive) {
      await this.disconnect()
      await this.launch()
    }
  }

  /** Ends the app's process, keeping its data: `launch()` starts it again. */
  async quit() {
    await this.disconnect()
    await this.adb('shell', 'am', 'force-stop', this.options.package)
  }

  /**
   * Account directories under the app's TDLib root (tdlib/ in its data
   * directory) that hold a binlog, read with run-as. Waydroid's container refuses run-as (it cannot change group
   * there) and has no su, so nothing can list the app's files: there this
   * waits for TDLib's first write and reports one unlisted account. The
   * scenario's reload and restart checks then show whether it was stored.
   */
  async storedAccounts() {
    let listing
    try {
      listing = await this.adb(
        'shell',
        'run-as',
        this.options.package,
        'sh',
        '-c',
        "'for f in tdlib/*/*.binlog; do [ -f \"$f\" ] && echo \"$f\"; done; true'",
      )
    } catch (error) {
      if (!/run-as: .*(not permitted|Permission denied)/.test(String(error.message))) {
        throw error
      }
      if (!this.runAsRefused) {
        this.runAsRefused = true
        console.log('android: run-as is refused on this device; the app files are not listed')
      }
      await delay(2_000)
      return { accounts: ['unlisted'], legacy: false }
    }
    const accounts = listing
      .split('\n')
      .map(line => line.trim().split('/')[1])
      .filter(name => name !== undefined && name !== '')
    return { accounts, legacy: false }
  }

  /**
   * The client's history download records (tdlib/<account>/backfill/), read
   * with run-as, as [{ name, text }]; null where run-as is refused
   * (Waydroid).
   */
  async backfillRecords() {
    let listing
    try {
      listing = await this.adb(
        'shell',
        'run-as',
        this.options.package,
        'sh',
        '-c',
        "'for f in tdlib/*/backfill/*.json; do [ -f \"$f\" ] && echo \"$f $(cat \"$f\" 2>/dev/null || echo ?)\"; done; true'",
      )
    } catch (error) {
      if (/run-as: .*(not permitted|Permission denied)/.test(String(error.message))) {
        return null
      }
      throw error
    }
    return listing
      .split('\n')
      .map(line => line.trim())
      .filter(line => line.includes(' '))
      .map(line => {
        const space = line.indexOf(' ')
        return { name: line.slice(0, space).split('/').slice(1).join('/'), text: line.slice(space + 1) }
      })
  }

  async close() {
    await this.disconnect()
    await this.adb('shell', 'am', 'force-stop', this.options.package).catch(() => undefined)
    await this.adb('shell', 'pm', 'clear', this.options.package).catch(() => undefined)
  }
}

/**
 * Chrome on an Android device, over its DevTools socket, which adb forwards.
 * It is a person's own browser: this opens one tab, uses that tab alone, and
 * closes it. It never asks Chrome what other tabs there are. The site is
 * served on this machine; `adb reverse` puts it on the phone's own
 * 127.0.0.1, which browsers trust as they do https, so the page has its
 * private file system, service worker and microphone.
 *
 * What it leaves behind: the page's address in Chrome's history. The page's
 * storage (its origin's, a port of its own) is cleared, and the forwards made
 * here are removed. Its microphone and camera are made up in the page.
 */
class ChromeShell extends WebShell {
  constructor(options) {
    super({ ...options, phone: true })
    this.target = 'chrome-android'
    this.forwards = []
  }

  adb(...args) {
    return runAdb(this.options.adb, ['-s', this.options.device, ...args])
  }

  async start() {
    const { adb, device, socket, app, url } = this.options
    if (/:\d+$/.test(device)) await runAdb(adb, ['connect', device])
    // A page on a sleeping phone draws nothing, so nothing would ever be
    // still. Waking or unlocking it is the owner's to do.
    const power = await this.adb('shell', 'dumpsys', 'power')
    if (!/mWakefulness=Awake/.test(power)) throw new Error('the phone is asleep; wake it and unlock it first')
    const windows = await this.adb('shell', 'dumpsys', 'window')
    if (/(mDreamingLockscreen|isKeyguardShowing|mShowingLockscreen|keyguardShowing)=true/i.test(windows)) {
      throw new Error('the phone is locked; unlock it first')
    }
    // Chrome in front, as it was: this opens no page.
    await this.adb('shell', 'am', 'start', '-W', '-a', 'android.intent.action.MAIN', '-c', 'android.intent.category.LAUNCHER', '-p', app)
    // Chrome adds its process id when the plain name is taken, also by a
    // dead browser's socket, which takes connections and never answers.
    const deadline = Date.now() + 20_000
    let name
    for (;;) {
      const pid = (await this.adb('shell', 'pidof', app).catch(() => '')).trim().split(/\s+/)[0]
      const open = (await this.adb('shell', 'cat', '/proc/net/unix')).split('\n').map(line => line.trim().split('@')[1])
      name = [`${socket}_${pid}`, socket].find(one => open.includes(one))
      if (name !== undefined) break
      if (Date.now() >= deadline) throw new Error(`${app} opened no DevTools socket (USB debugging lets it)`)
      await delay(250)
    }
    const { hostname, port } = new URL(url)
    if (['127.0.0.1', 'localhost'].includes(hostname)) {
      await this.adb('reverse', `tcp:${port}`, `tcp:${port}`)
      this.forwards.push(['reverse', '--remove', `tcp:${port}`])
    }
    const here = (await this.adb('forward', 'tcp:0', `localabstract:${name}`)).trim()
    this.forwards.push(['forward', '--remove', `tcp:${here}`])
    const { webSocketDebuggerUrl } = await fetch(`http://127.0.0.1:${here}/json/version`, { signal: AbortSignal.timeout(15_000) })
      .then(reply => reply.json())
      .catch(error => {
        throw new Error(`${app} does not answer on ${name}: ${error.message}`)
      })
    this.connection = await connectSocket(webSocketDebuggerUrl)
    await this.launch()
  }

  /** Our tab, opened on the page. */
  async launch() {
    const { url } = this.options
    this.tab = (await this.connection.send('Target.createTarget', { url: 'about:blank' })).targetId
    const { sessionId } = await this.connection.send('Target.attachToTarget', { targetId: this.tab, flatten: true })
    await this.attach(this.connection, sessionId)
    await this.page.addInitScript(MADE_UP_MEDIA)
    await this.page.goto(url)
  }

  files(chain, value, timeout) {
    return this.sendFiles(chain, value, timeout)
  }

  /** Closes our tab; the page's storage stays for the next `launch()`. */
  async quit() {
    const { tab } = this
    this.tab = undefined
    if (tab !== undefined) await this.connection.send('Target.closeTarget', { targetId: tab })
  }

  async download() {
    throw new Error("a download would land in the phone's own Downloads")
  }

  async close() {
    if (this.tab !== undefined) {
      const { origin } = new URL(this.options.url)
      await this.page.send('Storage.clearDataForOrigin', { origin, storageTypes: 'all' }).catch(() => undefined)
    }
    await this.quit().catch(() => undefined)
    this.connection?.close()
    for (const forward of this.forwards.splice(0)) await this.adb(...forward).catch(() => undefined)
  }
}

// A moving square for a camera, as Chromium's fake device gives the web shell.
const MADE_UP_CAMERA = String.raw`
const madeUpCamera = () => {
  const canvas = Object.assign(document.createElement('canvas'), { width: 480, height: 480 })
  const pen = canvas.getContext('2d')
  let step = 0
  const draw = () => {
    pen.fillStyle = '#246'
    pen.fillRect(0, 0, 480, 480)
    pen.fillStyle = '#fc4'
    pen.fillRect((step += 4) % 480, 200, 80, 80)
  }
  draw()
  setInterval(draw, 40)
  return canvas.captureStream(25).getVideoTracks()
}
`

/**
 * Gives the page on screen a camera, for a computer without one: the made-up
 * one beside whatever microphone the page gets by itself. Until it reloads.
 */
export const giveCamera = page =>
  page.evaluate(`() => {
    ${MADE_UP_CAMERA}
    // On the prototype: WebKit drops navigator.mediaDevices when it collects
    // garbage and makes a new one, without what a test put on it.
    const real = MediaDevices.prototype.getUserMedia
    MediaDevices.prototype.getUserMedia = async function ({ audio, video }) {
      return new MediaStream([
        ...(audio ? (await real.call(this, { audio })).getTracks() : []),
        ...(video ? madeUpCamera() : []),
      ])
    }
  }`)

// That, and a tone for a microphone: the phone's own are its owner's.
const MADE_UP_MEDIA = String.raw`
${MADE_UP_CAMERA}
if (navigator.mediaDevices !== undefined) {
  navigator.mediaDevices.getUserMedia = async ({ audio, video }) => {
    const tracks = []
    if (audio) {
      const context = new AudioContext()
      await context.resume()
      const tone = context.createOscillator()
      // One channel, as a phone's microphone: Android's encoder takes no other
      // number than the page asked for.
      const out = new MediaStreamAudioDestinationNode(context, { channelCount: 1 })
      tone.connect(out)
      tone.start()
      tracks.push(...out.stream.getAudioTracks())
    }
    if (video) tracks.push(...madeUpCamera())
    return new MediaStream(tracks)
  }
}
`

// Bytes per piece of a file sent into a page on a phone (8 MB, as base64).
const FILE_PIECE = 8 * 1024 * 1024

const MIME = {
  jpg: 'image/jpeg',
  jpeg: 'image/jpeg',
  png: 'image/png',
  gif: 'image/gif',
  webp: 'image/webp',
  mp4: 'video/mp4',
  webm: 'video/webm',
  ogg: 'audio/ogg',
  mp3: 'audio/mpeg',
  m4a: 'audio/mp4',
  pdf: 'application/pdf',
  txt: 'text/plain',
}
const mimeOf = path => MIME[path.split('.').pop()?.toLowerCase() ?? ''] ?? 'application/octet-stream'

const ELEMENT = 'element-6066-11e4-a52e-4f735466cecf'
// WebDriver key codes.
const KEYS = {
  Escape: '\uE00C',
  Enter: '\uE007',
  Tab: '\uE004',
  ArrowUp: '\uE013',
  ArrowDown: '\uE015',
  ArrowLeft: '\uE012',
  ArrowRight: '\uE014',
  End: '\uE010',
  Home: '\uE011',
  Shift: '\uE008',
  Control: '\uE009',
  Alt: '\uE00A',
}
// Element errors worth another try until the action's timeout.
const RETRY = new Set(['element click intercepted', 'element not interactable', 'stale element reference'])

/**
 * The desktop app under WebKitWebDriver, in its own Xvfb display. The app
 * keeps its data (TDLib databases, WebKit storage, downloads) under `home`,
 * never in the user's own directories.
 */
class DesktopShell extends Driver {
  constructor(options) {
    super('desktop')
    this.options = options
  }

  async start() {
    const { home } = this.options
    this.dirs = {
      data: join(home, 'data'),
      cache: join(home, 'cache'),
      config: join(home, 'config'),
      downloads: join(home, 'downloads'),
      pulse: join(home, 'pulse'),
    }
    for (const dir of Object.values(this.dirs)) {
      await mkdir(dir, { recursive: true, mode: 0o700 })
    }
    // Short, because PulseAudio's socket lives in it and a Unix socket path
    // has at most 107 bytes.
    this.dirs.runtime = await mkdtemp('/tmp/crm-rt-')
    // The app's sound stays here: a private PulseAudio with a silent output
    // and a 440 Hz tone for a microphone, as Chromium's fake device gives the
    // web shell. With its own runtime directory the app cannot reach the
    // desktop's PipeWire or PulseAudio, and GStreamer's ALSA device provider
    // is off, so no real microphone or speaker is used.
    const socket = join(this.dirs.runtime, 'pulse', 'native')
    this.pulse = spawn(
      this.options.pulseaudio,
      [
        '--daemonize=no',
        '--system=no',
        '--exit-idle-time=-1',
        '--use-pid-file=no',
        '--log-target=stderr',
        '-n',
        '-L', `module-native-protocol-unix socket=${socket} auth-anonymous=1`,
        '-L', 'module-null-sink sink_name=speakers',
        '-L', 'module-sine-source source_name=microphone frequency=440 rate=48000',
      ],
      {
        env: {
          PATH: process.env.PATH ?? '',
          HOME: this.dirs.pulse,
          XDG_CONFIG_HOME: this.dirs.pulse,
          XDG_RUNTIME_DIR: this.dirs.runtime,
        },
        stdio: ['ignore', 'ignore', process.env.CRM_CHAT_WEBDRIVER_LOG === '1' ? 'inherit' : 'ignore'],
      },
    )
    const soundBy = Date.now() + 10_000
    while (!existsSync(socket)) {
      if (this.pulse.exitCode !== null || Date.now() >= soundBy) {
        throw new Error('the private PulseAudio did not start')
      }
      await delay(50)
    }
    // GLib finds the download directory in user-dirs.dirs.
    await writeFile(join(this.dirs.config, 'user-dirs.dirs'), `XDG_DOWNLOAD_DIR="${this.dirs.downloads}"\n`)
    // 96 DPI, so WebKit draws one CSS pixel per screen pixel, as Chromium
    // does: WebDriver's pointer actions are in screen pixels.
    // A compositor given instead (`wayland`, its socket) shows the app on its
    // own graphics hardware: only the performance scenarios ask for it.
    const wayland = this.options.wayland || undefined
    // Else software GL, if given (CRM_CHAT_MESA, Mesa's package): with it
    // WebKit composites the page as it does on a person's screen. Without any
    // GL it does not, and its video player works another way.
    const mesa = wayland === undefined ? process.env.CRM_CHAT_MESA : undefined
    const gl = mesa
      ? {
          LIBGL_ALWAYS_SOFTWARE: '1',
          LIBGL_DRIVERS_PATH: join(mesa, 'lib/dri'),
          GBM_BACKENDS_PATH: join(mesa, 'lib/gbm'),
          __GLX_VENDOR_LIBRARY_NAME: 'mesa',
          __EGL_VENDOR_LIBRARY_DIRS: join(mesa, 'share/glvnd/egl_vendor.d'),
          LD_LIBRARY_PATH: join(mesa, 'lib'),
          // Compiling its shaders holds back the first frame of a menu or
          // dialog for 4 to 12 s, and every scenario has a cache directory
          // of its own: this one they share, as a person's app keeps its.
          MESA_SHADER_CACHE_DIR: process.env.MESA_SHADER_CACHE_DIR ?? join(tmpdir(), 'crm-chat-ui-shaders'),
        }
      : {}
    const display = wayland === undefined ? await this.startXvfb(gl) : undefined
    this.port = await freePort()
    // The app gets the session's environment, as when a user starts it,
    // without what the test runner adds to build the native helper, and on
    // the private X display instead of the desktop's Wayland one.
    const {
      WAYLAND_DISPLAY: _wayland,
      LD_LIBRARY_PATH: _libraries,
      PKG_CONFIG_PATH: _pkgConfig,
      PIPEWIRE_REMOTE: _pipewire,
      ...env
    } = process.env
    this.webdriver = spawn(this.options.webdriver, [`--port=${this.port}`, '--host=127.0.0.1'], {
      env: {
        ...env,
        ...gl,
        ...(display === undefined ? { WAYLAND_DISPLAY: wayland, GDK_BACKEND: 'wayland' } : { DISPLAY: display, GDK_BACKEND: 'x11' }),
        // Tauri lets WebKit's automation drive the window only with this.
        TAURI_WEBVIEW_AUTOMATION: 'true',
        // GTK's own input method, not the desktop's (an fcitx module built
        // against another GLib).
        GTK_IM_MODULE: 'gtk-im-context-simple',
        XDG_DATA_HOME: this.dirs.data,
        XDG_CACHE_HOME: this.dirs.cache,
        XDG_CONFIG_HOME: this.dirs.config,
        XDG_RUNTIME_DIR: this.dirs.runtime,
        PULSE_SERVER: `unix:${socket}`,
        // No real microphone or camera: ALSA's, PipeWire's and V4L2's
        // device providers are off (the microphone is PulseAudio's sine).
        GST_PLUGIN_FEATURE_RANK:
          'alsadeviceprovider:NONE,pipewiredeviceprovider:NONE,v4l2deviceprovider:NONE,libcameraprovider:NONE',
      },
      stdio: ['ignore', 'ignore', process.env.CRM_CHAT_WEBDRIVER_LOG === '1' ? 'inherit' : 'ignore'],
    })
    const deadline = Date.now() + 20_000
    for (;;) {
      const up = await fetch(`http://127.0.0.1:${this.port}/status`).then(r => r.ok, () => false)
      if (up) break
      if (Date.now() >= deadline) throw new Error('WebKitWebDriver did not start')
      await delay(100)
    }
    await this.launch()
  }

  /** The private X display's name; `gl` is what makes it draw with Mesa. */
  startXvfb(gl = {}) {
    // Without -noreset the server starts over when its last client leaves, as
    // the app does when it quits; an app that starts again meanwhile may never
    // get an answer, and hangs before its first line.
    this.xvfb = spawn(this.options.xvfb, ['-displayfd', '1', '-screen', '0', '1920x1080x24', '-dpi', '96', '-nolisten', 'tcp', '-noreset'], {
      stdio: ['ignore', 'pipe', 'ignore'],
      env: { ...process.env, ...gl },
    })
    return new Promise((resolve, reject) => {
      let out = ''
      this.xvfb.stdout.on('data', chunk => {
        out += String(chunk)
        if (out.includes('\n')) resolve(`:${out.trim()}`)
      })
      this.xvfb.once('exit', code => reject(new Error(`Xvfb exited ${code}`)))
      this.xvfb.once('error', reject)
    })
  }

  async call(method, path, body) {
    const prefix = path.startsWith('/session') ? '' : `/session/${this.session}`
    const response = await fetch(`http://127.0.0.1:${this.port}${prefix}${path}`, {
      method,
      headers: { 'content-type': 'application/json' },
      body: body === undefined ? undefined : JSON.stringify(body),
    }).catch(error => {
      // The driver closed, or gave no answer for 300 s (Node's limit).
      throw new Error(`webdriver ${method} ${path.replace(/[0-9a-f-]{20,}/g, ':id')}: ${error.message} (${error.cause?.code ?? error.cause?.message ?? 'no cause given'})`)
    })
    const reply = await response.json().catch(() => ({}))
    if (!response.ok) {
      const code = reply.value?.error ?? String(response.status)
      const error = new Error(`webdriver ${method} ${path.replace(/[0-9a-f-]{20,}/g, ':id')}: ${code} ${String(reply.value?.message ?? '').slice(0, 300)}`)
      error.code = code
      throw error
    }
    return reply.value
  }

  /**
   * Fails once the app has started and ended while `waiting()`:
   * WebKitWebDriver goes on waiting for such an app, for ever.
   */
  async endedAtStart(waiting) {
    let seen = false
    while (waiting()) {
      const running = this.appPids().length > 0
      // Looked at twice: the session may be on its way.
      if (seen && !running) {
        await delay(1_000)
        if (waiting() && this.appPids().length === 0) {
          throw new Error(`the app ended as it started: it failed, or another app has its data folder ${this.dirs.data} (desktop/src/bus.rs)`)
        }
      }
      seen ||= running
      await delay(500)
    }
  }

  async launch() {
    let waiting = true
    const ended = this.endedAtStart(() => waiting)
    const asked = this.call('POST', '/session', {
      capabilities: { alwaysMatch: { 'webkitgtk:browserOptions': { binary: this.options.app, args: [] } } },
    })
    // Whichever loses the race fails unheard.
    ended.catch(() => undefined)
    asked.catch(() => undefined)
    const created = await Promise.race([asked, ended.then(() => asked)]).finally(() => {
      waiting = false
    })
    this.session = created.sessionId
    await this.call('POST', '/timeouts', { script: 300_000, pageLoad: 60_000, implicit: 0 })
    // The app opens its page itself; wait until the page has a body
    // (CRM_CHAT_DESKTOP_LOAD_S, default 30 s: longer on a loaded machine).
    const deadline = Date.now() + Number(process.env.CRM_CHAT_DESKTOP_LOAD_S ?? 30) * 1000
    for (;;) {
      const ready = await this.raw('return document.readyState !== "loading" && document.body !== null').catch(error => error)
      if (ready === true) break
      // Now and then (more often in the build sandbox) the app closes
      // WebKit's automation connection as it starts: the app runs on, but
      // the session is gone, and no wait brings the page back.
      if (ready?.code === 'invalid session id') throw new Error('the desktop page did not load: the app closed its automation session')
      if (Date.now() >= deadline) throw new Error('the desktop page did not load')
      await delay(100)
    }
    const ratio = await this.raw('return devicePixelRatio')
    if (ratio !== 1) {
      throw new Error(`the desktop page has devicePixelRatio ${ratio}; pointer actions would miss`)
    }
    // The page gets 1440x900, as in Chromium: the window adds its frame.
    let size = { width: 1440, height: 900 }
    for (let tries = 0; tries < 4; tries += 1) {
      await this.call('POST', '/window/rect', size)
      await delay(200)
      const [width, height] = await this.raw('return [innerWidth, innerHeight]')
      if (width === 1440 && height === 900) break
      size = { width: size.width + 1440 - width, height: size.height + 900 - height }
    }
  }

  raw(script) {
    return this.call('POST', '/execute/sync', { script, args: [] })
  }

  /** Moves the page's instrumented events into this.events. */
  async drain() {
    const events = await this.raw(`${INSTRUMENT}; return globalThis.__crmEvents.splice(0)`).catch(() => [])
    this.events.push(...events)
  }

  async run(expression) {
    const reply = await this.call('POST', '/execute/async', {
      script: `${INSTRUMENT}; const done = arguments[arguments.length - 1];
        Promise.resolve().then(() => ${expression}).then(
          value => done({ ok: true, value: value === undefined ? null : value }),
          error => done({ ok: false, error: String(error?.message ?? error) }),
        )`,
      args: [],
    })
    if (!reply.ok) {
      throw new Error(reply.error)
    }
    return reply.value
  }

  /**
   * Clicks as the browser shells do: the element is scrolled to the middle of the
   * view, must keep still for two frames and be what the pointer hits, and
   * then gets a real mouse click there. WebDriver's own element click checks
   * the hit before scrolling the element to the bottom edge, so a list that
   * moves in between sends the click to whatever is there instead.
   *
   * The page can still move between that check and the click (a message
   * arriving pushes the thread up, a chat moves to the top of the list,
   * tabs close up once counted), more often on a loaded machine. So the
   * click is guarded, as theirs is: a press that
   * lands on another element is stopped before the page sees it, and the
   * click is tried again.
   */
  async click(chain, timeout, button = 0) {
    const deadline = Date.now() + timeout
    for (;;) {
      const result = await until(Math.max(0, deadline - Date.now()), () =>
        this.run(
          `(async () => { ${ENGINE};
            const q = globalThis.__crmq
            const found = q.single(${json(chain)}, 'enabled')
            if (found.el === undefined) return found
            const frame = () => new Promise(resolve => requestAnimationFrame(() => resolve()))
            const box = () => {
              const r = found.el.getBoundingClientRect()
              return [r.x, r.y, r.width, r.height].map(Math.round).join(',')
            }
            await frame()
            const before = box()
            await frame()
            await frame()
            if (box() !== before) return { wait: 'the element is still moving', moving: true }
            const r = found.el.getBoundingClientRect()
            const x = Math.round(r.x + r.width / 2)
            const y = Math.round(r.y + r.height / 2)
            const hit = document.elementFromPoint(x, y)
            if (hit === null || !(hit === found.el || found.el.contains(hit))) {
              return { wait: 'another element would receive the click: ' + (hit?.outerHTML ?? 'nothing').slice(0, 120) }
            }
            if (globalThis.__crmGuard === undefined) {
              // One press (down to its click) is checked: the first event
              // decides, and a miss stops every event of that press.
              const guard = event => {
                const target = globalThis.__crmTarget
                if (target === undefined) return
                const onIt = event.composedPath().includes(target.el)
                if (target.hit === undefined) target.hit = onIt
                // Let go elsewhere, the element having moved meanwhile: it
                // has not had the click. A right press has done its work
                // with the menu it opened: WebKit sends a click after it
                // too, onto that menu's backdrop.
                else if (target.left && event.type === 'click' && !onIt && target.moved()) target.hit = false
                if (event.type === 'click') target.clicked = true
                if (!target.hit) {
                  event.preventDefault()
                  event.stopImmediatePropagation()
                }
              }
              for (const type of ['pointerdown', 'mousedown', 'pointerup', 'mouseup', 'click', 'auxclick', 'contextmenu']) {
                window.addEventListener(type, guard, true)
              }
              globalThis.__crmGuard = guard
            }
            globalThis.__crmTarget = { el: found.el, left: ${button === 0}, hit: undefined, clicked: false, moved: () => found.el.isConnected && box() !== before }
            return { x, y }
          })()`,
        ),
      )
      try {
        await this.clickAt(result.x, result.y, button)
      } finally {
        // Missed: the press landed elsewhere and was stopped.
        result.missed = await this.raw(
          `const t = globalThis.__crmTarget; globalThis.__crmTarget = undefined; return t !== undefined && (t.hit === false || (${button === 0} && t.hit && !t.clicked && t.moved()))`,
        ).catch(() => false)
      }
      if (!result.missed) return
      if (Date.now() >= deadline) {
        throw new Error(`timed out after ${timeout}ms: the element moved away as it was clicked: ${JSON.stringify(chain).slice(0, 200)}`)
      }
      await delay(100)
    }
  }

  async act(chain, action, value, timeout) {
    if (action === 'click' || action === 'rightClick') {
      return this.click(chain, timeout, action === 'rightClick' ? 2 : 0)
    }
    const deadline = Date.now() + timeout
    for (;;) {
      const found = await this.raw(
        `return ${pageCall(([steps, state], q) => {
          const result = q.single(steps, state)
          return result.el === undefined ? result : { el: result.el }
        }, [chain, actionState(action)])}`,
      )
      if (found.error !== undefined) {
        throw new Error(found.error)
      }
      if (found.el !== undefined) {
        const id = found.el[ELEMENT]
        try {
          if (action === 'fill') {
            // An editable element (the composer) is filled as the browser
            // shells fill one: its text selected, then replaced through the
            // editing commands, with the input events typing fires.
            // WebKitWebDriver's keys there drop Shift (`*` comes out `8`).
            // An <input> or <textarea> gets its value set with the input
            // event typing fires, for the same reason.
            const edited = await this.call('POST', '/execute/sync', {
              script: `const [field, text] = arguments
                if (field instanceof HTMLInputElement || field instanceof HTMLTextAreaElement) {
                  field.focus()
                  const proto = field instanceof HTMLInputElement ? HTMLInputElement.prototype : HTMLTextAreaElement.prototype
                  Object.getOwnPropertyDescriptor(proto, 'value').set.call(field, text)
                  field.dispatchEvent(new Event('input', { bubbles: true }))
                  field.dispatchEvent(new Event('change', { bubbles: true }))
                  return true
                }
                if (!field.isContentEditable) return false
                field.focus()
                getSelection().selectAllChildren(field)
                document.execCommand(text === '' ? 'delete' : 'insertText', false, text)
                return true`,
              args: [{ [ELEMENT]: id }, value],
            })
            if (edited !== true) {
              await this.call('POST', `/element/${id}/clear`, {})
              await this.call('POST', `/element/${id}/value`, { text: value })
            }
          } else if (action === 'files') {
            await this.call('POST', `/element/${id}/value`, { text: Array.isArray(value) ? value.join("\n") : value })
          } else if (action === 'screenshot') {
            const png = await this.call('GET', `/element/${id}/screenshot`)
            await writeFile(value, Buffer.from(png, 'base64'))
          }
          return
        } catch (error) {
          if (!RETRY.has(error.code) || Date.now() >= deadline) {
            throw error
          }
        }
      } else if (Date.now() >= deadline) {
        throw new Error(`timed out after ${timeout}ms: ${found.wait}`)
      }
      await delay(100)
    }
  }

  /** Presses a key, or a chord such as `Control+a`. */
  async press(chord) {
    const values = (chord === '+' ? ['+'] : chord.split('+')).map(key => KEYS[key] ?? key)
    const down = values.map(value => ({ type: 'keyDown', value }))
    const up = values.toReversed().map(value => ({ type: 'keyUp', value }))
    await this.call('POST', '/actions', {
      actions: [{ type: 'key', id: 'keyboard', actions: [...down, ...up] }],
    })
    await this.call('DELETE', '/actions').catch(() => undefined)
  }

  async clickAt(x, y, button = 0) {
    await this.call('POST', '/actions', {
      actions: [
        {
          type: 'pointer',
          id: 'mouse',
          parameters: { pointerType: 'mouse' },
          actions: [
            { type: 'pointerMove', x: Math.round(x), y: Math.round(y), origin: 'viewport', duration: 0 },
            { type: 'pointerDown', button },
            { type: 'pointerUp', button },
          ],
        },
      ],
    })
    await this.call('DELETE', '/actions').catch(() => undefined)
  }

  /**
   * The mouse pressed, moved and lifted step by step (WebDriver keeps the
   * button down between calls), so a scenario can look at the page while
   * it is held. `move` without `down` hovers. The desktop shell has no
   * touch input.
   */
  async pointer(kind = 'mouse') {
    if (kind !== 'mouse') {
      throw new Error('the desktop shell has no touch input')
    }
    const perform = actions =>
      this.call('POST', '/actions', {
        actions: [{ type: 'pointer', id: 'mouse', parameters: { pointerType: 'mouse' }, actions }],
      })
    const to = (x, y, duration = 0) => ({
      type: 'pointerMove',
      x: Math.round(x),
      y: Math.round(y),
      origin: 'viewport',
      duration,
    })
    let at
    let held = false
    return {
      down: async (x, y) => {
        await perform([to(x, y), { type: 'pointerDown', button: 0 }])
        at = { x, y }
        held = true
      },
      move: async (x, y, steps = 1) => {
        const from = at ?? { x, y }
        const moves = []
        for (let step = 1; step <= steps; step += 1) {
          moves.push(to(from.x + ((x - from.x) * step) / steps, from.y + ((y - from.y) * step) / steps, 16))
        }
        await perform(moves)
        at = { x, y }
      },
      up: async () => {
        held = false
        await perform([{ type: 'pointerUp', button: 0 }])
        await this.call('DELETE', '/actions').catch(() => undefined)
      },
      close: async () => {
        if (held) await perform([{ type: 'pointerUp', button: 0 }]).catch(() => undefined)
        await this.call('DELETE', '/actions').catch(() => undefined)
      },
    }
  }

  /**
   * The mouse wheel turned at (x, y) by `deltaY` pixels (negative is up),
   * with Ctrl held when `ctrl`: WebDriver's key and wheel sources in one
   * action, Ctrl going down a tick before the wheel turns.
   */
  async wheelAt(x, y, deltaY, { ctrl = false } = {}) {
    const control = '\uE009'
    try {
      await this.call('POST', '/actions', {
        actions: [
          {
            type: 'key',
            id: 'keyboard',
            actions: ctrl
              ? [{ type: 'keyDown', value: control }, { type: 'pause' }, { type: 'keyUp', value: control }]
              : [{ type: 'pause' }, { type: 'pause' }, { type: 'pause' }],
          },
          {
            type: 'wheel',
            id: 'wheel',
            actions: [
              { type: 'pause' },
              { type: 'scroll', x: Math.round(x), y: Math.round(y), deltaX: 0, deltaY: Math.round(deltaY), origin: 'viewport', duration: 0 },
              { type: 'pause' },
            ],
          },
        ],
      })
    } finally {
      await this.call('DELETE', '/actions').catch(() => undefined)
    }
  }

  /**
   * A double click at (x, y): two presses in one WebDriver action. WebKit's
   * automation counts the second press as a double click only when it
   * comes within GTK's double-click time (400 ms) of the first, as its UI
   * process handles them; on a loaded machine (the build sandbox) the
   * first press's handling can take longer, and the page gets two single
   * clicks. So the page is watched for its `dblclick`, and the double
   * click is made again when none came. One that is only late is waited
   * for: made twice, it would take back what the first did.
   */
  async dblclickAt(x, y) {
    // What the page got is told each time: a repeat is a finding.
    await this.raw(`if (globalThis.__crmDoubleClicks === undefined) {
        globalThis.__crmPresses = []
        const rows = new Map()
        for (const type of ['mousedown', 'mouseup', 'click', 'dblclick']) addEventListener(type, event => {
          const row = event.target?.closest?.('[data-message-id]')
          if (row && !rows.has(row)) rows.set(row, rows.size + 1)
          globalThis.__crmPresses.push(type + ':' + event.detail + '@' + Math.round(event.timeStamp) + (row ? ' row' + rows.get(row) + '=' + row.dataset.messageId : ' ' + event.target?.nodeName))
          if (type === 'dblclick') globalThis.__crmDoubleClicks += 1
        }, true)
      }
      globalThis.__crmDoubleClicks = 0
      globalThis.__crmPresses.length = 0`)
    const got = async () => (await this.raw('return globalThis.__crmPresses.join(", ")').catch(() => undefined)) ?? 'the page is gone'
    const deadline = Date.now() + 30_000
    for (;;) {
      await this.call('POST', '/actions', {
        actions: [
          {
            type: 'pointer',
            id: 'mouse',
            parameters: { pointerType: 'mouse' },
            actions: [
              { type: 'pointerMove', x: Math.round(x), y: Math.round(y), origin: 'viewport', duration: 0 },
              { type: 'pointerDown', button: 0 },
              { type: 'pointerUp', button: 0 },
              { type: 'pointerDown', button: 0 },
              { type: 'pointerUp', button: 0 },
            ],
          },
        ],
      })
      await this.call('DELETE', '/actions').catch(() => undefined)
      // Past the double-click time too, or the next press would be this
      // one's third.
      for (let waited = 0; waited < 2_000; waited += 100) {
        if (await this.raw('return !(globalThis.__crmDoubleClicks === 0)').catch(() => true)) {
          console.error(`double click: ${await got()}`)
          return
        }
        await delay(100)
      }
      console.error(`the double click at ${Math.round(x)}, ${Math.round(y)} came as single ones; once more. The page got: ${await got()}`)
      if (Date.now() > deadline) throw new Error(`no double click came of those at ${Math.round(x)}, ${Math.round(y)}; the page got: ${await got()}`)
    }
  }

  async screenshot(path) {
    const png = await this.call('GET', '/screenshot')
    await writeFile(path, Buffer.from(png, 'base64'))
  }

  async reload() {
    await this.drain()
    await this.call('POST', '/refresh', {})
  }

  /** Quits the app and starts it again on the same data. */
  async restart() {
    await this.quit()
    await this.launch()
  }

  /**
   * Quits the app, keeping its display, sound and data: `launch()` starts
   * it again (the UI half's "A goes offline" and "A comes online").
   */
  async quit() {
    await this.drain().catch(() => undefined)
    const session = this.session
    this.session = undefined
    // The app must be gone before it starts again: a lingering one keeps
    // the mock's port and world. It is told to end as the system tells it
    // when the person logs out: WebKitWebDriver kills its app with the
    // session, before the app can hand over what it still has.
    for (const pid of this.appPids()) {
      try {
        process.kill(pid, 'SIGTERM')
      } catch {
        // Gone already.
      }
    }
    await this.gone(15_000)
    // Its app gone, the session may be too.
    await this.call('DELETE', `/session/${session}`).catch(() => undefined)
    await this.endApp(0)
  }

  /** Waits up to `grace` ms for the app to end; answers what is left of it. */
  async gone(grace) {
    const by = Date.now() + grace
    let pids = this.appPids()
    while (pids.length > 0 && Date.now() < by) {
      await delay(100)
      pids = this.appPids()
    }
    return pids
  }

  /**
   * The app lets go of its videos as it ends (`leaving` in
   * desktop/src/background.rs), but not where WebDriver destroys the window:
   * so the page does here, for at most as long. One still opening leaves a
   * stuck web process behind.
   */
  async letGoOfMedia() {
    const by = Date.now() + 2_000
    const left = () => this.raw('return globalThis.crmLetGoOfAll?.() ?? 0').catch(() => 0)
    while (Date.now() < by && (await Promise.race([left(), delay(2_000, 0, { ref: false })])) > 0) {
      await delay(50)
    }
  }

  /** The app processes WebKitWebDriver started (its children). */
  appPids() {
    return processTree().get(this.webdriver?.pid) ?? []
  }

  /** Waits for the app to exit, up to `grace` ms, then kills it. */
  async endApp(grace) {
    const pids = await this.gone(grace)
    for (const pid of pids) {
      try {
        process.kill(pid, 'SIGKILL')
      } catch {
        // Gone already.
      }
    }
    if (pids.length > 0) await this.gone(5_000)
  }

  /** Runs `action`, which starts a download; resolves to its size in bytes. */
  async download(action, timeout) {
    const before = new Set(await readdir(this.dirs.downloads))
    await action()
    const deadline = Date.now() + timeout
    let last = -1
    let steady = 0
    while (Date.now() < deadline) {
      const added = (await readdir(this.dirs.downloads)).filter(
        name => !before.has(name) && !name.endsWith('.wkdownload') && !name.endsWith('.part'),
      )
      if (added.length > 0) {
        const size = (await stat(join(this.dirs.downloads, added[0]))).size
        steady = size === last ? steady + 1 : 0
        last = size
        if (steady >= 5) return size
      }
      await delay(200)
    }
    throw new Error(`no download finished within ${timeout}ms`)
  }

  /** Account directories that hold a TDLib binlog, where the app saves them. */
  async storedAccounts() {
    const root = join(this.dirs.data, this.options.identifier, 'tdlib')
    const accounts = []
    for (const name of existsSync(root) ? await readdir(root) : []) {
      const files = await readdir(join(root, name)).catch(() => [])
      if (files.some(file => file.endsWith('.binlog'))) {
        accounts.push(name)
      }
    }
    return { accounts, legacy: false }
  }

  /**
   * The client's history download records (each account's backfill/ in the
   * app's TDLib root), as [{ name, text }].
   */
  async backfillRecords() {
    const root = join(this.dirs.data, this.options.identifier, 'tdlib')
    const records = []
    for (const account of existsSync(root) ? await readdir(root) : []) {
      const dir = join(root, account, 'backfill')
      for (const file of await readdir(dir).catch(() => [])) {
        records.push({ name: `${account}/${file}`, text: await readFile(join(dir, file), 'utf8').catch(() => '?') })
      }
    }
    return records
  }

  async problems() {
    await this.drain()
    return this.events
  }

  async close() {
    if (this.session !== undefined) {
      await this.letGoOfMedia()
      await this.call('DELETE', `/session/${this.session}`).catch(() => undefined)
    }
    await this.endApp(2_000)
    this.webdriver?.kill('SIGTERM')
    this.xvfb?.kill('SIGTERM')
    this.pulse?.kill('SIGTERM')
    if (this.dirs?.runtime !== undefined) {
      await rm(this.dirs.runtime, { recursive: true, force: true })
    }
  }
}

/**
 * Opens a shell: "web", "desktop", "android" (the app) or "chrome-android"
 * (the website in the phone's Chrome).
 *
 * web:     { url, profile, executable (Chromium), args?, permissions?,
 *            phone? (a phone's screen and finger), prepare?(page) (cdp.mjs's
 *            Page, before it loads the site) }
 * desktop: { home, app, webdriver, xvfb, pulseaudio, identifier }
 * android: { adb, package, activity, microphone? }
 * chrome-android: { adb, device (adb's name for it), app (Chrome's package),
 *            socket (its DevTools socket), url, prepare? }
 */
export const openShell = async (target, options) => {
  if (target === 'android' || target === 'chrome-android') {
    const shell = target === 'android' ? new AndroidShell(options) : new ChromeShell(options)
    try {
      await shell.start()
    } catch (error) {
      await shell.close()
      throw error
    }
    return shell
  }
  if (target === 'web') {
    const shell = new WebShell(options)
    await shell.launch()
    return shell
  }
  if (target === 'desktop') {
    const shell = new DesktopShell(options)
    try {
      await shell.start()
    } catch (error) {
      await shell.close()
      throw error
    }
    return shell
  }
  throw new Error(`unknown shell ${target}`)
}

const need = name => {
  const value = process.env[name] ?? ''
  if (value === '' || !existsSync(value)) {
    throw new Error(`${name} is missing`)
  }
  return value
}

/**
 * The phone whose Chrome runs the website, from the environment. It must be
 * named: adb's own choice may be somebody's phone that is not for tests.
 *
 *   CRM_CHAT_CHROME_DEVICE   adb's serial, or <host>:<port> to connect to
 *   CRM_CHAT_CHROME_APP      Chrome's package (com.android.chrome)
 *   CRM_CHAT_CHROME_SOCKET   its DevTools socket (chrome_devtools_remote)
 */
export const chromeFromEnv = () => {
  const device = process.env.CRM_CHAT_CHROME_DEVICE ?? ''
  if (device === '') throw new Error('CRM_CHAT_CHROME_DEVICE must name the phone')
  return {
    adb: process.env.CRM_CHAT_ADB ?? 'adb',
    device,
    app: process.env.CRM_CHAT_CHROME_APP ?? 'com.android.chrome',
    socket: process.env.CRM_CHAT_CHROME_SOCKET ?? 'chrome_devtools_remote',
  }
}

/**
 * Records with the composer's record button as Telegram's is used: held
 * (past its hold time) until it records, then dragged up to lock it
 * hands-free and let go, so the recording goes on until its Send. A finger
 * on a phone, the mouse elsewhere. `button` is the record button's locator.
 */
export const holdAndLock = async (page, button) => {
  const box = await button.boundingBox()
  if (box === null) throw new Error('the record button is not on screen')
  const x = box.x + box.width / 2
  const y = box.y + box.height / 2
  const pointer = await page.pointer(page.touch ? 'touch' : 'mouse')
  try {
    await pointer.down(x, y)
    // Recording: the lock shows above the button while it is held. Input
    // runs ahead of a page's overdue timer, so a fixed wait could drag
    // before the hold had begun.
    await page.locator('.tg-record-lock').waitFor({ timeout: 10_000 })
    await pointer.move(x, y - 140, 8)
    await pointer.up()
  } finally {
    await pointer.close()
  }
}

/**
 * An app with no account opens on the networks' list: picks Telegram there.
 * Nothing where the list does not show (the website logs in to Telegram only).
 */
export const chooseTelegram = page => chooseNetwork(page, 'Telegram')

/** Picks a network, by the name the page gives it, in that list. */
export const chooseNetwork = async (page, name) => {
  const row = page.locator(`section[aria-label="Add account"] button[aria-label="${name}"]`)
  // A short click: the list may go meanwhile, and the caller looks again.
  if ((await row.count()) > 0) await row.first().click({ timeout: 3_000 }).catch(() => undefined)
}

/**
 * Sends files through the composer's attach menu: the paper clip, then the
 * menu's File, whose input takes them, and Send in the preview they show in
 * (`send: false` leaves it open). A network that takes photos and videos but
 * no other files (X) has only Photo or video there.
 */
export const attachFiles = async (page, files, { send = true } = {}) => {
  const input = key => page.locator(`.tg-attach-menu input[data-attach="${key}"]`)
  if ((await page.locator('.tg-attach-menu').count()) === 0) {
    await page.locator('.tg-attach').click()
    await page.locator('.tg-attach-menu').waitFor()
  }
  const key = (await input('file').count()) > 0 ? 'file' : 'photo'
  await input(key).setInputFiles(files)
  // They show with a caption first (web/src/sendPreviewView.ts).
  if (send) {
    await page.locator('.tg-send-preview').getByRole('button', { name: 'Send', exact: true }).click()
  }
}

/**
 * Opens the shell named by CRM_CHAT_SHELL ("web", the default, "desktop",
 * "android" or "chrome-android") from the environment the flake apps set:
 *
 *   chrome-android  the site as for web, and chromeFromEnv's settings
 *   web      CRM_CHAT_WEB_URL (a running page), or CRM_CHAT_WEBSITE and
 *            CRM_CHAT_WEBSITE_SERVE (served here, under CRM_CHAT_WEBSITE_BASE);
 *            CHROMIUM; CRM_CHAT_CHROMIUM_NAME names it in the results
 *   desktop  CRM_CHAT_DESKTOP_APP (the .#desktop binary), CRM_CHAT_WEBDRIVER
 *            (WebKitWebDriver), CRM_CHAT_XVFB and CRM_CHAT_PULSEAUDIO
 *   android  CRM_CHAT_ADB and CRM_CHAT_ANDROID_PACKAGE (the installed test
 *            build); ANDROID_SERIAL picks the device, and
 *            CRM_CHAT_ANDROID_MIC=1 lets the page use its microphone
 *
 * `profile` holds the shell's data: the browser profile, or the app's data
 * directories. `web` adds Chromium `args` and `permissions`.
 * Resolves to { shell, label, close }.
 */
export const shellFromEnv = async ({ profile, web = {} }) => {
  const target = process.env.CRM_CHAT_SHELL ?? 'web'
  if (target === 'desktop') {
    const shell = await openShell('desktop', {
      home: profile,
      app: need('CRM_CHAT_DESKTOP_APP'),
      webdriver: need('CRM_CHAT_WEBDRIVER'),
      xvfb: need('CRM_CHAT_XVFB'),
      pulseaudio: need('CRM_CHAT_PULSEAUDIO'),
      identifier: 'app.crmchat.desktop',
    })
    return { shell, label: 'desktop', close: () => shell.close() }
  }
  if (target === 'android') {
    const shell = await openShell('android', {
      adb: need('CRM_CHAT_ADB'),
      package: process.env.CRM_CHAT_ANDROID_PACKAGE ?? '',
      activity: 'app.crmchat.android.MainActivity',
      // The device's real microphone: only when a run asks for it.
      microphone: process.env.CRM_CHAT_ANDROID_MIC === '1',
    })
    return { shell, label: 'android', close: () => shell.close() }
  }
  if (target !== 'web' && target !== 'chrome-android') {
    throw new Error(`CRM_CHAT_SHELL must be web, desktop, android or chrome-android, not ${target}`)
  }
  const browser = target === 'web' ? { executable: need('CHROMIUM'), ...web } : chromeFromEnv()
  let url = process.env.CRM_CHAT_WEB_URL ?? ''
  let server
  if (url === '') {
    const root = process.env.CRM_CHAT_WEBSITE ?? ''
    if (!existsSync(join(root, 'index.html'))) {
      throw new Error('CRM_CHAT_WEBSITE is not a website build')
    }
    const serve = need('CRM_CHAT_WEBSITE_SERVE')
    const port = await freePort()
    server = spawn(serve, [root, String(port)], { stdio: ['ignore', 'inherit', 'inherit'] })
    url = `http://127.0.0.1:${port}${process.env.CRM_CHAT_WEBSITE_BASE ?? '/'}`
    const exited = new Promise((_, reject) => {
      server.once('exit', code => reject(new Error(`website server exited ${code}`)))
      server.once('error', reject)
    })
    exited.catch(() => undefined)
    const up = (async () => {
      while (!(await fetch(url).then(response => response.ok, () => false))) {
        await delay(100)
      }
    })()
    await Promise.race([up, exited])
  }
  try {
    const shell = await openShell(target, { url, profile, ...browser })
    return {
      shell,
      label: process.env.CRM_CHAT_CHROMIUM_NAME ?? (target === 'web' ? 'chromium' : target),
      close: async () => {
        await shell.close()
        server?.kill('SIGTERM')
      },
    }
  } catch (error) {
    server?.kill('SIGTERM')
    throw error
  }
}
