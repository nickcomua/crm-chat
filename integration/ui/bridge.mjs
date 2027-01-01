// The mock network for the website: the browser shells of the UI half.
//
// The mock lives in the desktop app built with it (`.#desktop-mock`), and the
// website's own networks run in the page, so the website alone has nothing to
// be tested against. But the page is the same in every shell, and in the apps
// it reaches its networks only through `__TAURI_INTERNALS__.invoke(command,
// args)`, JSON both ways. So the page in the browser gets that object, and its
// calls are handed to the app, which runs beside it with no page of its own:
//
//   page in Chromium --DevTools--> here --WebDriver--> the app --> the mock
//
// The page therefore behaves as in the apps ("in the app" is what it asks
// that object); what is tested is the page in this browser engine, at this
// size, with this input. No port is opened for it.
import { open } from 'node:fs/promises'

import { openShell } from '../driver.mjs'

/** Where the page plays a big file from, as in the Android app (desktop/src/files.rs). */
const FILES = 'http://tdfile.localhost/'
/** At most this much of a file in one answer; a player asks for the rest. */
const PIECE = 4 * 1024 * 1024
/** And of one that is still to come. */
const COMING = 512 * 1024

const INTERNALS = String.raw`
(() => {
  const calls = new Map()
  // Calls of this document: a reloaded page must not get the last one's answers.
  const page = Math.random().toString(36).slice(2)
  let next = 0
  globalThis.__TAURI_INTERNALS__ = {
    // The Linux app's addresses for media are that app's, not this
    // browser's: it plays as the Android app does.
    invoke: (command, args = {}) => command === 'media_server' ? Promise.resolve(null) :
      command === 'media_stream' ? globalThis.__TAURI_INTERNALS__.invoke('streams', args) :
      new Promise((resolve, reject) => {
        const id = page + ':' + (next += 1)
        calls.set(id, { resolve, reject })
        globalThis.__crmInvoke(JSON.stringify({ id, command, args }))
      }),
    convertFileSrc: (path, protocol) => 'http://' + protocol + '.localhost/' + encodeURIComponent(path),
  }
  globalThis.__crmAnswer = (id, ok, value) => {
    const call = calls.get(id)
    calls.delete(id)
    if (ok) call?.resolve(value)
    else call?.reject(value)
  }
})()`

/** The app without its page: `invoke` runs one of its commands. */
class Backend {
  constructor(app) {
    this.app = app
    this.next = 0
    this.queue = []
    this.waiting = new Map()
    // Each account's network, as the page's commands for it name it.
    this.networks = new Map()
  }

  /** The app shows a file of its own that runs nothing. */
  async ready() {
    await this.app.call('POST', '/url', { url: 'tauri://localhost/build.js' })
    this.open = true
  }

  invoke(command, args) {
    return new Promise((resolve, reject) => {
      this.next += 1
      this.waiting.set(this.next, { resolve, reject })
      this.queue.push([this.next, command, args])
      void this.pump()
    })
  }

  /**
   * WebDriver runs one script at a time, and a call may take long (the page
   * waits 25 s for updates). So a script only starts the new calls, and
   * returns what has finished, at the latest after a moment.
   */
  async pump() {
    if (this.pumping) return
    this.pumping = true
    try {
      while (this.open && this.waiting.size > 0) {
        const finished = await this.app.call('POST', '/execute/async', {
          script: `const [calls, reply] = arguments
            const done = (globalThis.__crmDone ??= [])
            for (const [id, command, args] of calls) {
              __TAURI_INTERNALS__.invoke(command, args).then(
                value => done.push([id, true, value ?? null]),
                error => done.push([id, false, typeof error === 'string' ? error : String(error?.message ?? error)]),
              ).then(() => globalThis.__crmWake?.())
            }
            const answer = () => {
              globalThis.__crmWake = undefined
              clearTimeout(timer)
              reply(done.splice(0))
            }
            const timer = setTimeout(answer, 40)
            if (done.length > 0) answer()
            else globalThis.__crmWake = answer`,
          args: [this.queue.splice(0)],
        })
        for (const [id, ok, value] of finished) {
          const call = this.waiting.get(id)
          this.waiting.delete(id)
          if (ok) call?.resolve(value)
          else call?.reject(value)
        }
      }
    } catch (error) {
      this.stop(error)
    } finally {
      this.pumping = false
    }
  }

  /** The app is gone, and its calls with it. */
  stop(error = new Error('the app was closed')) {
    this.open = false
    this.queue = []
    for (const call of this.waiting.values()) call.reject(error.message)
    this.waiting.clear()
  }

  /** Gives a page (cdp.mjs) the app's commands and files. */
  async serve(page) {
    await page.expose('__crmInvoke', text => {
      const { id, command, args } = JSON.parse(text)
      if (typeof args.id === 'string' && command.includes('_')) this.networks.set(args.id, command.slice(0, command.indexOf('_')))
      const answer = (ok, value) =>
        page.send('Runtime.evaluate', { expression: `globalThis.__crmAnswer?.(${JSON.stringify(id)}, ${ok}, ${JSON.stringify(value ?? null)})` }).catch(() => undefined)
      const asked = command === 'streams'
        ? this.invoke('media_stream', args).then(address => (typeof address === 'string' ? `${FILES}play` : null))
        : this.invoke(command, args)
      asked.then(
        value => answer(true, value),
        error => answer(false, error),
      )
    })
    await page.addInitScript(INTERNALS)
    await page.route(FILES, request => this.file(request))
  }

  /** A part of a file that is still to come, as files.rs `coming` answers. */
  async coming(name, range) {
    const [account, file, ...type] = decodeURIComponent(name).split('/')
    const [, start, end] = /^bytes=(\d+)-(\d*)$/u.exec(range) ?? []
    const offset = Number(start)
    const length = Math.min(COMING, end === '' ? COMING : Number(end) - offset + 1)
    const { data, total } = await this.invoke(`${this.networks.get(account) ?? 'telegram'}_file_piece`, { id: account, fileId: Number(file), offset, length })
    const body = Buffer.from(data, 'base64')
    if (body.length === 0) return { status: 416, headers: { 'content-range': `bytes */${total}` }, body }
    return {
      status: 206,
      headers: {
        'content-type': type.join('/'),
        'accept-ranges': 'bytes',
        'content-length': body.length,
        'content-range': `bytes ${offset}-${offset + body.length - 1}/${total}`,
      },
      body,
    }
  }

  /** A file the page plays by address: its `<account>/<file>/<type>`. */
  async file({ url, headers }) {
    const name = url.slice(FILES.length)
    const range = headers.Range ?? headers.range
    if (name.startsWith('play/') && range !== undefined) return this.coming(name.slice('play/'.length), range)
    const [account, file, ...type] = decodeURIComponent(name.replace(/^play\//u, '')).split('/')
    // The app finds the account's network itself (lib.rs `file_on_disk`); a
    // command names it, and any other network's turns the account away.
    const path = await this.invoke(`${this.networks.get(account) ?? 'telegram'}_file_path`, { id: account, fileId: Number(file) })
    const handle = await open(path)
    try {
      const { size } = await handle.stat()
      const range = /^bytes=(\d+)-(\d*)$/.exec(headers.Range ?? headers.range ?? '')
      const first = range === null ? 0 : Number(range[1])
      if (first >= size) return { status: 416, headers: { 'content-range': `bytes */${size}` }, body: Buffer.alloc(0) }
      const wanted = range === null || range[2] === '' ? size - 1 : Math.min(size - 1, Number(range[2]))
      const last = range === null ? wanted : Math.min(wanted, first + PIECE - 1)
      const body = Buffer.alloc(last - first + 1)
      await handle.read(body, 0, body.length, first)
      return {
        status: range === null ? 200 : 206,
        headers: {
          'content-type': type.join('/'),
          'accept-ranges': 'bytes',
          'content-length': body.length,
          ...(range === null ? {} : { 'content-range': `bytes ${first}-${last}/${size}` }),
        },
        body,
      }
    } finally {
      await handle.close()
    }
  }
}

/**
 * Opens a browser shell (driver.mjs's `target` and `options`) whose page has
 * the mock's app behind it: `app` are the desktop shell's options. Starting,
 * quitting and closing it do the same to the app, as one program.
 */
export const openBridged = async (target, options, app) => {
  // The app's own page never runs (desktop/src/mock.rs): it would begin a
  // login of its own, and take updates meant for the browser's.
  process.env.CRM_CHAT_MOCK_PAGE = 'build.js'
  const desktop = await openShell('desktop', app)
  const backend = new Backend(desktop)
  try {
    await backend.ready()
    const shell = await openShell(target, { ...options, prepare: page => backend.serve(page) })
    const { launch, quit, close } = shell
    return Object.assign(shell, {
      // Where the app saves files (its Downloads).
      dirs: desktop.dirs,
      launch: async () => {
        await desktop.launch()
        await backend.ready()
        await launch.call(shell)
      },
      quit: async () => {
        await quit.call(shell)
        backend.stop()
        await desktop.quit()
      },
      close: async () => {
        await close.call(shell)
        backend.stop()
        await desktop.close()
      },
    })
  } catch (error) {
    backend.stop()
    await desktop.close()
    throw error
  }
}
