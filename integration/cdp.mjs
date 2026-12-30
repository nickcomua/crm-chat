// A small client of the Chrome DevTools Protocol: what integration/driver.mjs
// needs to drive one page in Chromium, Chrome on Android or Android's WebView,
// with Node alone.
//
//   launchChromium   starts a browser on a profile and talks to it over a pipe,
//                    so no port of it is open to other programs here;
//   connectSocket    talks to one that runs elsewhere, over the WebSocket that
//                    adb forwards;
//   Page             one tab: scripts, input, screenshots, console and errors.
//
// Input goes through the protocol's Input domain: the browser handles it as a
// person's mouse, finger and keyboard. Which element to act on, and whether it
// is ready, is the driver's part.
import { spawn } from 'node:child_process'
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { setTimeout as delay } from 'node:timers/promises'

const LOAD_TIMEOUT = 30_000

/** Commands and events of one connection, its sessions told apart by id. */
export class Connection {
  constructor(write, hangUp) {
    this.write = write
    this.hangUp = hangUp
    this.next = 1
    this.waiting = new Map()
    this.listeners = new Map()
    this.closed = false
  }

  /** One message from the browser. */
  take(text) {
    const message = JSON.parse(text)
    if (message.id === undefined) {
      for (const listener of this.listeners.get(message.sessionId ?? '') ?? []) {
        listener(message.method, message.params)
      }
      return
    }
    const call = this.waiting.get(message.id)
    if (call === undefined) return
    this.waiting.delete(message.id)
    if (message.error === undefined) call.resolve(message.result)
    else call.reject(new Error(`${call.method}: ${message.error.message}${message.error.data === undefined ? '' : ` (${message.error.data})`}`))
  }

  /** The browser is gone: every call still waiting fails. */
  end(why) {
    if (this.closed) return
    this.closed = true
    for (const call of this.waiting.values()) call.reject(new Error(`${call.method}: ${why}`))
    this.waiting.clear()
  }

  /** A crashed page answers nothing: its calls fail. */
  drop(sessionId, why) {
    for (const [id, call] of this.waiting) {
      if (call.sessionId !== sessionId) continue
      this.waiting.delete(id)
      call.reject(new Error(`${call.method}: ${why}`))
    }
  }

  send(method, params = {}, sessionId = undefined) {
    if (this.closed) return Promise.reject(new Error(`${method}: the browser is closed`))
    const id = this.next
    this.next += 1
    return new Promise((resolve, reject) => {
      this.waiting.set(id, { method, sessionId, resolve, reject })
      this.write(JSON.stringify({ id, method, params, ...(sessionId === undefined ? {} : { sessionId }) }))
    })
  }

  /** Calls `listener(method, params)` for a session's events. */
  listen(sessionId, listener) {
    const key = sessionId ?? ''
    if (!this.listeners.has(key)) this.listeners.set(key, new Set())
    this.listeners.get(key).add(listener)
    return () => this.listeners.get(key)?.delete(listener)
  }

  close() {
    this.hangUp()
    this.end('the connection was closed')
  }
}

/** A connection over a DevTools WebSocket. */
export const connectSocket = url =>
  new Promise((resolve, reject) => {
    const socket = new WebSocket(url)
    const connection = new Connection(
      text => socket.send(text),
      () => socket.close(),
    )
    socket.addEventListener('open', () => resolve(connection))
    socket.addEventListener('message', event => connection.take(event.data))
    socket.addEventListener('error', () => reject(new Error(`no DevTools at ${url}`)))
    socket.addEventListener('close', () => connection.end('the browser closed the connection'))
  })

// Nothing a test wants from a browser's own features: no first run, no
// updates or other traffic of its own, no throttling of a page that is not in
// front, and the same colours everywhere. A mouse that hovers, which a
// headless browser on a machine without one would not report.
const FLAGS = [
  '--no-first-run',
  '--no-default-browser-check',
  '--disable-background-networking',
  '--disable-component-update',
  '--disable-default-apps',
  '--disable-extensions',
  '--disable-sync',
  '--disable-breakpad',
  '--disable-field-trial-config',
  '--disable-client-side-phishing-detection',
  '--disable-features=Translate,MediaRouter,OptimizationHints,HttpsUpgrades,DestroyProfileOnBrowserClose,GlobalMediaControls',
  '--disable-background-timer-throttling',
  '--disable-backgrounding-occluded-windows',
  '--disable-renderer-backgrounding',
  '--disable-back-forward-cache',
  '--disable-hang-monitor',
  '--disable-ipc-flooding-protection',
  '--disable-popup-blocking',
  '--disable-prompt-on-repost',
  '--allow-pre-commit-input',
  '--force-color-profile=srgb',
  '--password-store=basic',
  '--use-mock-keychain',
  '--disable-dev-shm-usage',
]
const HEADLESS = [
  '--headless',
  '--hide-scrollbars',
  '--mute-audio',
  '--blink-settings=primaryHoverType=2,availableHoverTypes=2,primaryPointerType=4,availablePointerTypes=4',
]

/**
 * Starts Chromium on `profile`. Resolves to `{ connection, targetId, exited,
 * kill }`, `targetId` being its only tab, still blank.
 */
export const launchChromium = async ({ executable, profile, args = [], headless = true }) => {
  await mkdir(profile, { recursive: true, mode: 0o700 })
  const child = spawn(
    executable,
    [...FLAGS, ...(headless ? HEADLESS : []), ...args, `--user-data-dir=${profile}`, '--remote-debugging-pipe', 'about:blank'],
    // The browser reads commands on descriptor 3 and answers on 4.
    { stdio: ['ignore', 'ignore', 'pipe', 'pipe', 'pipe'], detached: true },
  )
  let log = ''
  child.stderr.on('data', chunk => {
    log = `${log}${chunk}`.slice(-4000)
  })
  const [, , , input, output] = child.stdio
  const connection = new Connection(
    text => input.write(`${text}\0`),
    () => input.end(),
  )
  input.on('error', () => connection.end('the browser closed the pipe'))
  let pending = []
  output.on('data', chunk => {
    let from = 0
    for (let end = chunk.indexOf(0); end !== -1; end = chunk.indexOf(0, from)) {
      pending.push(chunk.subarray(from, end))
      const text = Buffer.concat(pending).toString('utf8')
      pending = []
      from = end + 1
      connection.take(text)
    }
    if (from < chunk.length) pending.push(chunk.subarray(from))
  })
  const exited = new Promise(resolve => {
    child.once('error', error => {
      connection.end(error.message)
      resolve()
    })
    child.once('exit', code => {
      connection.end(`the browser exited (${code}): ${log.trim().split('\n').slice(-3).join(' | ')}`)
      resolve()
    })
  })
  // The whole group: Chromium's zygote and renderers are its children.
  const kill = () => {
    try {
      process.kill(-child.pid, 'SIGKILL')
    } catch {
      // Gone already.
    }
  }
  try {
    const deadline = Date.now() + LOAD_TIMEOUT
    for (;;) {
      const { targetInfos } = await connection.send('Target.getTargets')
      const tab = targetInfos.find(target => target.type === 'page')
      if (tab !== undefined) return { connection, targetId: tab.targetId, exited, kill }
      if (Date.now() >= deadline) throw new Error('Chromium opened no tab')
      await delay(50)
    }
  } catch (error) {
    kill()
    throw error
  }
}

// A value on its way out of the page. JSON alone would drop `undefined` and
// turn NaN and the infinities into null.
const PACK = String.raw`(value => {
  if (value === undefined) return undefined
  return JSON.stringify(value, (key, inner) =>
    inner === undefined ? { $crm: 'undefined' }
    : typeof inner === 'number' && !Number.isFinite(inner) ? { $crm: String(inner) }
    : inner)
})`
const unpack = text =>
  text === undefined
    ? undefined
    : restore(JSON.parse(text))
const restore = value => {
  if (value === null || typeof value !== 'object') return value
  if (Array.isArray(value)) return value.map(restore)
  if (value.$crm !== undefined) return value.$crm === 'undefined' ? undefined : Number(value.$crm)
  for (const key of Object.keys(value)) value[key] = restore(value[key])
  return value
}

const errorOf = details => {
  const thrown = details.exception
  const text = thrown?.description ?? (thrown?.value === undefined ? details.text : String(thrown.value))
  return { name: thrown?.className, message: text.split('\n    at ')[0], stack: text }
}

const printed = arg =>
  arg.value !== undefined
    ? typeof arg.value === 'object' ? JSON.stringify(arg.value) : String(arg.value)
    : arg.unserializableValue ?? arg.description ?? arg.type

const BUTTONS = { none: 0, left: 1, right: 2, middle: 4 }
const MODIFIERS = { Alt: 1, Control: 2, Meta: 4, Shift: 8 }
// Keys with a name: [code, key code, text they type].
const NAMED = {
  Enter: ['Enter', 13, '\r'],
  Escape: ['Escape', 27],
  Tab: ['Tab', 9],
  Backspace: ['Backspace', 8],
  Delete: ['Delete', 46],
  Home: ['Home', 36],
  End: ['End', 35],
  PageUp: ['PageUp', 33],
  PageDown: ['PageDown', 34],
  ArrowLeft: ['ArrowLeft', 37],
  ArrowUp: ['ArrowUp', 38],
  ArrowRight: ['ArrowRight', 39],
  ArrowDown: ['ArrowDown', 40],
  Space: ['Space', 32, ' '],
  Control: ['ControlLeft', 17],
  Shift: ['ShiftLeft', 16],
  Alt: ['AltLeft', 18],
  Meta: ['MetaLeft', 91],
}
const keyOf = name => {
  const named = NAMED[name]
  if (named !== undefined) return { key: name === 'Space' ? ' ' : name, code: named[0], keyCode: named[1], text: named[2] }
  if (/^[a-z]$/i.test(name)) return { key: name, code: `Key${name.toUpperCase()}`, keyCode: name.toUpperCase().charCodeAt(0), text: name }
  if (/^[0-9]$/.test(name)) return { key: name, code: `Digit${name}`, keyCode: name.charCodeAt(0), text: name }
  // Any other character: the page gets its text, with no key of its own.
  if ([...name].length === 1) return { key: name, code: '', keyCode: 0, text: name }
  throw new Error(`no key named ${name}`)
}

/** One tab, over its session (or its own socket, with no session id). */
export class Page {
  /** `onEvent({ kind, type, text })` hears console output, errors and a crash. */
  constructor(connection, sessionId, onEvent) {
    this.connection = connection
    this.sessionId = sessionId
    this.onEvent = onEvent
    this.at = { x: 0, y: 0 }
    this.held = 'none'
    this.modifiers = 0
    this.loads = new Set()
    this.bindings = new Map()
    this.routes = []
    connection.listen(sessionId, (method, params) => this.heard(method, params))
  }

  send(method, params) {
    return this.connection.send(method, params, this.sessionId)
  }

  async start() {
    await Promise.all([
      this.send('Page.enable'),
      this.send('Runtime.enable'),
      this.send('Log.enable'),
      this.send('Page.setLifecycleEventsEnabled', { enabled: true }),
      // Workers (Telegram's client runs in one) report here too.
      this.send('Target.setAutoAttach', { autoAttach: true, waitForDebuggerOnStart: true, flatten: true }),
      // The page is focused whatever window is in front.
      this.send('Emulation.setFocusEmulationEnabled', { enabled: true }),
    ])
    this.frame = (await this.send('Page.getFrameTree')).frameTree.frame.id
  }

  heard(method, params) {
    switch (method) {
      case 'Runtime.consoleAPICalled':
        // `console.warn` and `console.error` keep the names a page's own
        // console uses for the levels.
        this.onEvent({ kind: 'console', type: params.type, text: params.args.map(printed).join(' ') })
        break
      case 'Log.entryAdded':
        if (params.entry.source !== 'worker') {
          this.onEvent({ kind: 'console', type: params.entry.level, text: params.entry.text })
        }
        break
      case 'Runtime.exceptionThrown': {
        const { name, message, stack } = errorOf(params.exceptionDetails)
        this.onEvent({ kind: 'pageerror', type: 'error', text: [name, message, stack].filter(Boolean).join(' | ') || '(empty)' })
        break
      }
      case 'Inspector.targetCrashed':
        this.onEvent({ kind: 'crash', type: 'error', text: 'page crashed' })
        this.connection.drop(this.sessionId, 'the page crashed')
        break
      case 'Page.javascriptDialogOpening':
        // Nobody answers: a dialog is dismissed, and leaving the page allowed.
        this.send('Page.handleJavaScriptDialog', { accept: params.type === 'beforeunload' }).catch(() => undefined)
        break
      case 'Page.lifecycleEvent':
        if (params.frameId === this.frame) for (const load of this.loads) load(params)
        break
      case 'Runtime.bindingCalled':
        this.bindings.get(params.name)?.(params.payload)
        break
      case 'Fetch.requestPaused':
        this.answer(params).catch(() => undefined)
        break
      case 'Target.attachedToTarget':
        this.attached(params).catch(() => undefined)
        break
      default:
    }
  }

  /** A worker began: hear its console and errors, then let it run. */
  async attached({ sessionId }) {
    this.connection.listen(sessionId, (method, params) => {
      if (method === 'Runtime.consoleAPICalled' || method === 'Runtime.exceptionThrown') this.heard(method, params)
      // A worker's own workers.
      if (method === 'Target.attachedToTarget') this.attached(params).catch(() => undefined)
    })
    const send = (method, params) => this.connection.send(method, params, sessionId).catch(() => undefined)
    await Promise.all([
      send('Runtime.enable'),
      send('Target.setAutoAttach', { autoAttach: true, waitForDebuggerOnStart: true, flatten: true }),
      send('Runtime.runIfWaitingForDebugger'),
    ])
  }

  /** Runs `source` in every document from now on, before its own scripts. */
  addInitScript(source) {
    return this.send('Page.addScriptToEvaluateOnNewDocument', { source })
  }

  /** Gives the page a function `name(text)` that calls `hear(text)` here. */
  async expose(name, hear) {
    this.bindings.set(name, hear)
    await this.send('Runtime.addBinding', { name })
  }

  /**
   * Answers requests whose URL starts with `prefix` here: `reply({ url,
   * headers })` resolves to `{ status, headers, body }`, a Buffer.
   */
  async route(prefix, reply) {
    this.routes.push({ prefix, reply })
    await this.send('Fetch.enable', { patterns: this.routes.map(route => ({ urlPattern: `${route.prefix}*` })) })
  }

  async answer({ requestId, request }) {
    const route = this.routes.find(({ prefix }) => request.url.startsWith(prefix))
    if (route === undefined) {
      await this.send('Fetch.continueRequest', { requestId })
      return
    }
    try {
      const { status, headers, body } = await route.reply({ url: request.url, headers: request.headers })
      await this.send('Fetch.fulfillRequest', {
        requestId,
        responseCode: status,
        responseHeaders: Object.entries(headers).map(([name, value]) => ({ name, value: String(value) })),
        body: body.toString('base64'),
      })
    } catch {
      await this.send('Fetch.failRequest', { requestId, errorReason: 'Failed' })
    }
  }

  /** Runs `begin`, which loads a document, until that one's DOM is ready. */
  async loading(begin) {
    let stop
    const ready = new Promise(resolve => {
      const started = new Set()
      stop = ({ name, loaderId }) => {
        // `init` marks a new document; only its own DOMContentLoaded counts.
        if (name === 'init') started.add(loaderId)
        if (name === 'DOMContentLoaded' && started.has(loaderId)) resolve(true)
      }
      this.loads.add(stop)
    })
    try {
      const { errorText } = (await begin()) ?? {}
      if (errorText !== undefined) throw new Error(`the page did not load: ${errorText}`)
      const loaded = await Promise.race([ready, delay(LOAD_TIMEOUT, false, { ref: false })])
      if (!loaded) throw new Error(`the page did not load within ${LOAD_TIMEOUT} ms`)
    } finally {
      this.loads.delete(stop)
    }
  }

  goto(url) {
    return this.loading(() => this.send('Page.navigate', { url }))
  }

  reload() {
    return this.loading(() => this.send('Page.reload'))
  }

  /** The value of `expression` in the page, awaited, as JSON carries it. */
  async evaluate(expression) {
    const { result, exceptionDetails } = await this.send('Runtime.evaluate', {
      expression: `(async () => ${PACK}(await (${expression})))()`,
      awaitPromise: true,
      returnByValue: true,
      userGesture: true,
    })
    if (exceptionDetails !== undefined) throw new Error(errorOf(exceptionDetails).stack)
    return unpack(result.value)
  }

  /** The object `expression` is in the page, for the commands that take one; undefined for null. */
  async object(expression) {
    const { result, exceptionDetails } = await this.send('Runtime.evaluate', { expression })
    if (exceptionDetails !== undefined) throw new Error(errorOf(exceptionDetails).stack)
    return result.objectId
  }

  mouse(type, params = {}) {
    return this.send('Input.dispatchMouseEvent', { type, ...this.at, modifiers: this.modifiers, ...params })
  }

  async mouseMove(x, y, steps = 1) {
    const from = this.at
    for (let step = 1; step <= steps; step += 1) {
      this.at = { x: from.x + ((x - from.x) * step) / steps, y: from.y + ((y - from.y) * step) / steps }
      await this.mouse('mouseMoved', { button: this.held, buttons: BUTTONS[this.held] })
    }
  }

  async mouseDown(button = 'left', clickCount = 1) {
    this.held = button
    await this.mouse('mousePressed', { button, buttons: BUTTONS[button], clickCount })
  }

  async mouseUp(button = 'left', clickCount = 1) {
    this.held = 'none'
    await this.mouse('mouseReleased', { button, buttons: 0, clickCount })
  }

  async wheel(deltaX, deltaY) {
    await this.mouse('mouseWheel', { deltaX, deltaY })
  }

  /** Fingers down, moved or lifted: `points` are those still on the screen. */
  touch(type, points) {
    return this.send('Input.dispatchTouchEvent', {
      type,
      touchPoints: points.map(({ x, y }, id) => ({ x: Math.round(x), y: Math.round(y), id })),
      modifiers: this.modifiers,
    })
  }

  async keyDown(name) {
    const { key, code, keyCode, text } = keyOf(name)
    this.modifiers |= MODIFIERS[key] ?? 0
    // With Ctrl, Alt or Meta held a key is a shortcut and types nothing.
    const typed = (this.modifiers & ~MODIFIERS.Shift) === 0 ? text : undefined
    await this.send('Input.dispatchKeyEvent', {
      type: typed === undefined ? 'rawKeyDown' : 'keyDown',
      key,
      code,
      windowsVirtualKeyCode: keyCode,
      modifiers: this.modifiers,
      ...(typed === undefined ? {} : { text: typed, unmodifiedText: typed }),
    })
  }

  async keyUp(name) {
    const { key, code, keyCode } = keyOf(name)
    this.modifiers &= ~(MODIFIERS[key] ?? 0)
    await this.send('Input.dispatchKeyEvent', { type: 'keyUp', key, code, windowsVirtualKeyCode: keyCode, modifiers: this.modifiers })
  }

  /** Presses a key, or a chord such as `Control+a`. */
  async press(chord) {
    const names = chord === '+' ? ['+'] : chord.split('+')
    for (const name of names) await this.keyDown(name)
    for (const name of names.reverse()) await this.keyUp(name)
  }

  insertText(text) {
    return this.send('Input.insertText', { text })
  }

  /** A PNG of `clip` (in page pixels), or of the whole page. */
  async screenshot(path, clip) {
    let area = clip
    if (area === undefined) {
      const { cssContentSize } = await this.send('Page.getLayoutMetrics')
      area = { x: 0, y: 0, width: cssContentSize.width, height: cssContentSize.height }
    }
    const { data } = await this.send('Page.captureScreenshot', {
      format: 'png',
      clip: { ...area, scale: 1 },
      captureBeyondViewport: clip === undefined,
    })
    await writeFile(path, Buffer.from(data, 'base64'))
  }
}

/**
 * Downloads of a browser, kept in a directory of their own: `next(timeout)`
 * resolves to the path of the next one to finish.
 */
export class Downloads {
  static async start(connection) {
    const downloads = new Downloads()
    downloads.dir = await mkdtemp(join(tmpdir(), 'crm-downloads-'))
    downloads.waiting = []
    downloads.stop = connection.listen(undefined, (method, params) => {
      if (method === 'Browser.downloadProgress' && params.state !== 'inProgress') {
        for (const done of downloads.waiting.splice(0)) done(params)
      }
    })
    await connection.send('Browser.setDownloadBehavior', {
      behavior: 'allowAndName',
      downloadPath: downloads.dir,
      eventsEnabled: true,
    })
    return downloads
  }

  next(timeout) {
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error(`no download finished within ${timeout}ms`)), timeout)
      this.waiting.push(({ guid, state }) => {
        clearTimeout(timer)
        if (state === 'completed') resolve(join(this.dir, guid))
        else reject(new Error(`the download was ${state}`))
      })
    })
  }

  async close() {
    this.stop()
    await rm(this.dir, { recursive: true, force: true })
  }
}
