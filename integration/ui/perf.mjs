#!/usr/bin/env node
// How fast the desktop app is with a heavy account: several accounts, a
// thousand chats, chats of thousands of messages, media-heavy channels and
// a stream of news (the mock's `seed_heavy` and `traffic`,
// crates/mock-network/src/heavy.rs), in the app the UI half runs
// (`.#desktop-mock`, a release build).
//
// Environment, beside run.mjs's CRM_CHAT_DESKTOP_APP, CRM_CHAT_MOCK_HOST,
// CRM_CHAT_WEBDRIVER, CRM_CHAT_XVFB and CRM_CHAT_PULSEAUDIO:
//   CRM_CHAT_PERF_HEAVY    JSON over the account's defaults (heavy.rs), such
//                          as {"chats":300}
//   CRM_CHAT_PERF_ONLY     comma-separated phases (PHASES below) to run
//   CRM_CHAT_PERF_OUT      where the JSON results go
//   CRM_CHAT_MOCK_SITE     a folder with a website build to show in place of
//                          the app's own: `.#perf-ui` names the released
//                          one, as the mock app's has the inspector, which
//                          keeps every Model there was. Also the way to
//                          compare two versions of the page with one app.
//   CRM_CHAT_WAYLAND       a compositor's socket to show the app on in place
//                          of Xvfb (driver.mjs): real hardware
//
// The counts (calls over the bridge, object URLs, DOM nodes) depend on the
// account alone; scenarios/ui-only/heavy-account.feature holds them to
// limits. The times and the CPU depend on the machine, and what is drawn on
// Xvfb is drawn by the CPU. On a busy machine compare CPU, not times:
// `waited` is how long the page's process wanted a CPU and got none, and
// `mainCpu` is its main thread's part of `webCpu`. Without a GPU, Mesa's
// software GL draws on threads of the same process, and counts in `webCpu`.
import { mkdtemp, readFile, readdir, rm, writeFile } from 'node:fs/promises'
import { createServer } from 'node:net'
import { cpus, tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { setTimeout as delay } from 'node:timers/promises'
import { fileURLToPath } from 'node:url'

import { World, eventually } from './world.mjs'

const here = dirname(fileURLToPath(import.meta.url))
const need = name => {
  const value = process.env[name] ?? ''
  if (value === '') throw new Error(`${name} is missing`)
  return value
}
const HEAVY = {
  accounts: 3,
  chats: 1200,
  long: 3000,
  media: 600,
  each: 3,
  short: 40,
  ...JSON.parse(process.env.CRM_CHAT_PERF_HEAVY ?? '{}'),
}
const only = (process.env.CRM_CHAT_PERF_ONLY ?? '').split(',').filter(Boolean)
process.env.CRM_CHAT_DESKTOP_LOAD_S ??= '60'
process.env.CRM_CHAT_MOCK_SCRIPT = join(here, 'perf-page.js')

const freePort = () =>
  new Promise((done, fail) => {
    const probe = createServer()
    probe.once('error', fail)
    probe.listen(0, '127.0.0.1', () => {
      const { port } = probe.address()
      probe.close(() => done(port))
    })
  })

// ---------------------------------------------------------------------------
// The app's processes, from /proc.

const TICKS = 100 // a second (USER_HZ)

/** The app and its WebKit processes: `{ app, web, net }`, pids. */
const processes = async shell => {
  const [app] = await shell.appPids()
  const parents = new Map()
  for (const entry of await readdir('/proc')) {
    if (!/^\d+$/.test(entry)) continue
    const status = await readFile(`/proc/${entry}/stat`, 'utf8').catch(() => '')
    const name = status.slice(status.indexOf('(') + 1, status.lastIndexOf(')'))
    const [, ppid] = status.slice(status.lastIndexOf(')') + 2).split(' ')
    parents.set(Number(entry), { ppid: Number(ppid), name })
  }
  const under = (pid, top) => {
    for (let at = pid; at > 1; at = parents.get(at)?.ppid ?? 0) if (at === top) return true
    return false
  }
  const named = part => [...parents].filter(([pid, { name }]) => name.includes(part) && under(pid, app)).map(([pid]) => pid)
  return { app: [app], web: named('WebKitWeb'), net: named('WebKitNet') }
}

/** CPU seconds a set of processes used so far; `main`: their main threads alone. */
const cpu = async (pids, main = false) => {
  let ticks = 0
  for (const pid of pids) {
    const status = await readFile(main ? `/proc/${pid}/task/${pid}/stat` : `/proc/${pid}/stat`, 'utf8').catch(() => '')
    const fields = status.slice(status.lastIndexOf(')') + 2).split(' ')
    ticks += Number(fields[11] ?? 0) + Number(fields[12] ?? 0)
  }
  return ticks / TICKS
}

/**
 * Seconds a set of processes' main threads wanted a CPU and got none: with
 * other work on the machine, times on the clock say little, and this says so.
 */
const starved = async pids => {
  let ns = 0
  for (const pid of pids) {
    const status = await readFile(`/proc/${pid}/schedstat`, 'utf8').catch(() => '')
    ns += Number(status.split(' ')[1] ?? 0)
  }
  return ns / 1e9
}

/** Their own memory (PSS), in MB. */
const memory = async pids => {
  let kb = 0
  for (const pid of pids) {
    const roll = await readFile(`/proc/${pid}/smaps_rollup`, 'utf8').catch(() => '')
    kb += Number(/^Pss:\s+(\d+)/m.exec(roll)?.[1] ?? 0)
  }
  return Math.round(kb / 1024)
}

/**
 * How the page is drawn, asked of its own process: the app's wrapper sets
 * the variables, so this script's say nothing. Compositing is on when
 * WebKit started its compositor's thread, whatever they say.
 */
const drawing = async ([pid]) => {
  const environment = (await readFile(`/proc/${pid}/environ`, 'utf8').catch(() => '')).split('\0')
  const threads = []
  for (const thread of await readdir(`/proc/${pid}/task`).catch(() => [])) threads.push(await readFile(`/proc/${pid}/task/${thread}/comm`, 'utf8').catch(() => ''))
  return {
    compositing: threads.some(name => /composit/i.test(name)),
    set: environment.filter(one => /^(WEBKIT_(DISABLE|FORCE|GST|SKIA)|LIBGL_|GALLIUM_|GSK_)/.test(one)).sort(),
  }
}

// ---------------------------------------------------------------------------

const round = (value, digits = 1) => Number(value.toFixed(digits))
/** Of a list of times: the middle one, the 95th in a hundred, the worst. */
const spread = times => {
  const sorted = [...times].sort((a, b) => a - b)
  const at = part => sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * part))] ?? 0
  return { median: round(at(0.5)), p95: round(at(0.95)), worst: round(at(1)) }
}
const frames = lengths => ({
  ...spread(lengths),
  // Frames a person sees stutter: over 1/30 s.
  slow: lengths.filter(ms => ms > 34).length,
  of: lengths.length,
})
const sum = record => Object.values(record).reduce((all, one) => all + one, 0)

class Perf {
  constructor(world) {
    this.world = world
    this.results = {}
  }

  get page() {
    return this.world.page
  }

  evaluate(fn, arg) {
    return this.page.evaluate(fn, arg)
  }

  /** What the page counted since the last call. */
  async counts() {
    return this.evaluate(() => {
      const perf = globalThis.crmPerf
      const taken = {
        calls: perf.calls,
        bytes: perf.bytes,
        urls: perf.urls,
        revoked: perf.revoked,
        urlBytes: perf.urlBytes,
        nodes: document.getElementsByTagName('*').length,
      }
      Object.assign(perf, { calls: {}, bytes: {}, urls: 0, revoked: 0, urlBytes: 0 })
      return taken
    })
  }

  /** CPU used while `work` runs, in seconds and as a share of one core. */
  async busy(work) {
    const { app, web } = this.pids
    const before = [await cpu(web), await cpu(app), await starved(web), await cpu(web, true)]
    const started = Date.now()
    const answer = await work()
    const seconds = (Date.now() - started) / 1000
    const used = [(await cpu(web)) - before[0], (await cpu(app)) - before[1], (await cpu(web, true)) - before[3]]
    return { answer, seconds, waited: round((await starved(web)) - before[2]), web: round(used[0], 2), main: round(used[2], 2), app: round(used[1], 2), webShare: round((100 * used[0]) / seconds), appShare: round((100 * used[1]) / seconds) }
  }

  /** Waits until the page has nothing to do: it neither runs nor waits to. */
  async calm(quiet = 1500, limit = 120_000) {
    const { web } = this.pids
    const deadline = Date.now() + limit
    while (Date.now() < deadline) {
      const wanted = async () => (await cpu(web)) + (await starved(web))
      const before = await wanted()
      await delay(quiet)
      if (((await wanted()) - before) / (quiet / 1000) < 0.12) return true
    }
    return false
  }

  /** Clicks the row titled `title`, wherever it is in the list; ms until its messages show. */
  async openChat(title) {
    return this.evaluate(async wanted => {
      const { frame, scroller } = globalThis.crmPerf
      const find = () => [...document.querySelectorAll('.chat-row')].find(one => one.querySelector('.truncate')?.textContent === wanted)
      const list = scroller('.chat-row')
      // Down the whole list; again with more time to draw, if it was missed.
      for (const wait of [2, 6]) {
        if (find() === undefined) list.scrollTop = 0
        for (let drawn = 0; drawn < 10 && find() === undefined; drawn += 1) await frame()
        for (let n = 0; n < 250 && find() === undefined; n += 1) {
          for (let drawn = 0; drawn < wait; drawn += 1) await frame()
          if (find() === undefined) list.scrollTop += 500
        }
      }
      const row = find()
      if (row === undefined) throw new Error(`no row ${wanted}`)
      const started = performance.now()
      row.click()
      for (;;) {
        await globalThis.crmPerf.frame()
        const open = document.querySelector('.tg-open-chat')
        const shown = open?.querySelector('header .tg-chat-info .truncate')?.textContent
        if (shown === wanted && open.querySelector('.tg-message[data-message-id]') !== null) return performance.now() - started
        if (performance.now() - started > 60_000) throw new Error(`${wanted} did not open; ${shown}`)
      }
    }, title)
  }

  titles() {
    return this.evaluate(() => [...document.querySelectorAll('.chat-row')].map(row => row.querySelector('.truncate')?.textContent ?? ''))
  }

  /** Types `text` a letter at a time; the page's work for each, and until it is drawn. */
  async typing(selector, text) {
    const times = await this.evaluate(
      async ([where, letters]) => {
        const field = document.querySelector(where)
        field.focus()
        const work = []
        const drawn = []
        for (const letter of letters) {
          const started = performance.now()
          document.execCommand('insertText', false, letter)
          await new Promise(done => setTimeout(done, 0))
          void document.body.offsetHeight
          work.push(performance.now() - started)
          await globalThis.crmPerf.frame()
          drawn.push(performance.now() - started)
          await new Promise(done => setTimeout(done, 60))
        }
        return { work, drawn }
      },
      [selector, [...text]],
    )
    return { work: spread(times.work), drawn: spread(times.drawn) }
  }
}

const LIST = '.chat-row'
const THREAD = '.tg-open-chat .tg-message'

/**
 * Scrolls what holds `inside` by `by` px before each of `count` frames. A
 * few at a time: one call into the page may take five minutes at most.
 */
const scroll = async (perf, inside, by, count) => {
  const lengths = []
  for (let left = count; left > 0; left -= 60) {
    lengths.push(
      ...(await perf.evaluate(
        async ([selector, step, times]) => {
          const area = globalThis.crmPerf.scroller(selector)
          return globalThis.crmPerf.frames(times, () => {
            area.scrollTop += step
          })
        },
        [inside, by, Math.min(60, left)],
      )),
    )
  }
  return lengths
}

/** What is measured, in order. Each answers its numbers. */
const PHASES = {
  // From the page's first script to a chat list that can be used.
  start: async perf => {
    await perf.world.chatList(120_000)
    const settled = await perf.calm()
    const told = await perf.evaluate(() => ({ marks: globalThis.crmPerf.marks, gaps: globalThis.crmPerf.unwatch() }))
    const counted = await perf.counts()
    return {
      rowsMs: round(told.marks.rows ?? -1),
      avatarsMs: round(told.marks.avatars ?? -1),
      // The page answered nothing for this long in all, and at worst.
      blockedMs: told.gaps.reduce((all, [, ms]) => all + ms, 0),
      longestMs: Math.max(0, ...told.gaps.map(([, ms]) => ms)),
      usableMs: told.gaps.length === 0 ? round(told.marks.rows) : Math.max(...told.gaps.map(([at, ms]) => at + ms)),
      settled,
      webCpu: round(await cpu(perf.pids.web), 2),
      mainCpu: round(await cpu(perf.pids.web, true), 2),
      waited: round(await starved(perf.pids.web)),
      appCpu: round(await cpu(perf.pids.app), 2),
      calls: sum(counted.calls),
      fileCalls: counted.calls.telegram_file ?? 0,
      bridgeKB: Math.round(sum(counted.bytes) / 1024),
      urls: counted.urls,
      nodes: counted.nodes,
      webMB: await memory(perf.pids.web),
      appMB: await memory(perf.pids.app),
    }
  },
  // Nothing happens.
  idle: async perf => {
    await perf.calm()
    const { waited, webShare, appShare } = await perf.busy(() => delay(15_000))
    return { webShare, appShare, waited }
  },
  // News from everywhere while no chat is open: a message and five people
  // coming or going every second.
  news: async perf => {
    await perf.counts()
    await perf.evaluate(() => globalThis.crmPerf.watch())
    const { web, main, app, waited, webShare, appShare } = await perf.busy(async () => {
      for (let n = 0; n < 50; n += 1) {
        const started = Date.now()
        await perf.world.control.world('traffic', n % 5 === 0 ? { messages: 1, statuses: 1 } : { statuses: 1 })
        await delay(Math.max(0, 200 - (Date.now() - started)))
      }
    })
    const gaps = await perf.evaluate(() => globalThis.crmPerf.unwatch())
    const counted = await perf.counts()
    return { webCpu: web, mainCpu: main, appCpu: app, webShare, appShare, waited, blockedMs: gaps.reduce((all, [, ms]) => all + ms, 0), calls: sum(counted.calls), urls: counted.urls }
  },
  // From the network having a message to its row being drawn.
  update: async perf => {
    const times = []
    for (let n = 0; n < 12; n += 1) {
      const text = `probe ${n} ${Date.now()}`
      const seen = perf.evaluate(async wanted => {
        const started = performance.now()
        for (;;) {
          // The newest chat's row is the first one.
          globalThis.crmPerf.scroller('.chat-row').scrollTop = 0
          await globalThis.crmPerf.frame()
          if ([...document.querySelectorAll('.chat-row')].some(row => row.textContent.includes(wanted))) return Date.now()
          if (performance.now() - started > 30_000) throw new Error(`no row says ${wanted}`)
        }
      }, text)
      await delay(150)
      const sent = Date.now()
      await perf.world.control.peer('b', 'send', { chat: { group: 'Test group' }, text })
      times.push((await seen) - sent)
      await delay(200)
    }
    return spread(times)
  },
  listScroll: async perf => {
    const { answer, web, main, app, waited } = await perf.busy(() => scroll(perf, LIST, 160, 240))
    await scroll(perf, LIST, -100_000, 2)
    return { ...frames(answer), webCpu: web, mainCpu: main, appCpu: app, waited }
  },
  open: async perf => {
    await perf.calm(600, 15_000)
    await perf.counts()
    const ms = round(await perf.openChat('Long 1'))
    await perf.calm(600, 15_000)
    const counted = await perf.counts()
    return { ms, calls: sum(counted.calls), KB: Math.round(sum(counted.bytes) / 1024) }
  },
  threadScroll: async perf => {
    await perf.openChat('Long 1')
    await perf.calm(600, 15_000)
    const { answer, web, main, app, waited } = await perf.busy(() => scroll(perf, THREAD, -160, 360))
    const messages = await perf.evaluate(() => document.querySelectorAll('.tg-message').length)
    const { nodes } = await perf.counts()
    return { ...frames(answer), webCpu: web, mainCpu: main, appCpu: app, waited, messages, nodes }
  },
  typing: async perf => {
    await perf.openChat('Long 2')
    await perf.calm(600, 15_000)
    const { answer, web, main, app, waited } = await perf.busy(() => perf.typing('[role=textbox][aria-label=Message]', 'The quick brown fox jumps over'))
    return { ...answer, webCpu: web, mainCpu: main, appCpu: app, waited }
  },
  search: async perf => {
    const { answer, web, main, app, waited } = await perf.busy(() => perf.typing('input[type=search], input[aria-label*="Search"]', 'meeting'))
    await delay(1500)
    await perf.evaluate(() => {
      const field = document.activeElement
      field.select()
      document.execCommand('delete')
    })
    await delay(500)
    return { ...answer, webCpu: web, mainCpu: main, appCpu: app, waited }
  },
  // From chat to chat, and what stays behind.
  switching: async perf => {
    const chats = (await perf.titles()).filter(title => title !== '' && title !== 'Test forum' && !title.startsWith('Media ')).slice(0, 12)
    const memoryNow = async () => ({ web: await memory(perf.pids.web), app: await memory(perf.pids.app) })
    for (const title of chats) await perf.openChat(title)
    await perf.calm(600, 15_000)
    const before = await memoryNow()
    await perf.counts()
    const times = []
    const { web, main, app, waited } = await perf.busy(async () => {
      for (let n = 0; n < 96; n += 1) times.push(await perf.openChat(chats[(n * 5) % chats.length]))
    })
    await perf.calm(600, 15_000)
    const after = await memoryNow()
    const counted = await perf.counts()
    return { ...spread(times), webCpu: web, mainCpu: main, appCpu: app, waited, calls: sum(counted.calls), urls: counted.urls - counted.revoked, webMB: after.web, webGrowthMB: after.web - before.web, appGrowthMB: after.app - before.app, nodes: counted.nodes }
  },
  // The media channels come last: a page playing videos can stop dead in
  // WebKitGTK's GStreamer, and nothing after that would be measured.
  mediaOpen: async perf => {
    const out = {}
    for (const [name, title] of [['first', 'Media 1'], ['again', 'Media 1']]) {
      if (name === 'again') await perf.openChat('Long 1')
      await perf.calm(600, 15_000)
      await perf.counts()
      out[`${name}Ms`] = round(await perf.openChat(title))
      await perf.calm(600, 15_000)
      const counted = await perf.counts()
      out[`${name}Calls`] = sum(counted.calls)
      out[`${name}KB`] = Math.round(sum(counted.bytes) / 1024)
    }
    return out
  },
  mediaScroll: async perf => {
    await perf.openChat('Media 2')
    await perf.calm(600, 15_000)
    const { answer, web, main, app, waited } = await perf.busy(() => scroll(perf, THREAD, -160, 240))
    return { ...frames(answer), webCpu: web, mainCpu: main, appCpu: app, waited }
  },
  // A media channel is open, its GIFs and stickers playing, and nothing else.
  mediaIdle: async perf => {
    await perf.openChat('Media 3')
    await delay(4000)
    const { waited, webShare, appShare } = await perf.busy(() => delay(10_000))
    return { webShare, appShare, waited }
  },
}

/** What the page is drawn with, once it draws. */
const seen = async perf => {
  await perf.world.chatList(120_000)
  const how = await drawing(perf.pids.web)
  console.log(`compositing ${how.compositing ? 'on' : 'off'}; ${how.set.join(' ') || 'nothing set'}`)
  return how
}

const run = async () => {
  const profile = await mkdtemp(join(process.env.CRM_CHAT_UI_WORK ?? tmpdir(), 'crm-perf-'))
  const world = new World({
    shell: 'desktop',
    profile,
    port: await freePort(),
    host: need('CRM_CHAT_MOCK_HOST'),
    shellOptions: {
      home: join(profile, 'shell'),
      app: need('CRM_CHAT_DESKTOP_APP'),
      webdriver: need('CRM_CHAT_WEBDRIVER'),
      xvfb: process.env.CRM_CHAT_XVFB ?? '',
      wayland: process.env.CRM_CHAT_WAYLAND ?? '',
      pulseaudio: need('CRM_CHAT_PULSEAUDIO'),
      identifier: 'app.crmchat.desktop',
    },
  })
  const perf = new Perf(world)
  try {
    await world.begin()
    await world.control.world('seed_heavy', HEAVY)
    await world.ensureShell()
    perf.pids = await processes(world.shell)
    perf.seen = await seen(perf)
    for (const [name, phase] of Object.entries(PHASES)) {
      if (only.length > 0 && name !== 'start' && !only.includes(name)) continue
      perf.results[name] = await phase(perf).catch(error => ({ error: String(error.message).slice(0, 300) }))
      console.log(`${name.padEnd(13)} ${JSON.stringify(perf.results[name])}`)
    }
  } finally {
    await world.end()
    await rm(profile, { recursive: true, force: true })
  }
  return { drawing: perf.seen, results: perf.results }
}

console.log(`performance: ${JSON.stringify(HEAVY)} on ${cpus()[0]?.model}, ${process.env.CRM_CHAT_WAYLAND ? 'Wayland' : 'Xvfb'}`)
const { drawing: how, results } = await run()
if (process.env.CRM_CHAT_PERF_OUT) await writeFile(process.env.CRM_CHAT_PERF_OUT, JSON.stringify({ heavy: HEAVY, drawing: how, results }, null, 1))
process.exit(Object.values(results).some(one => one.error !== undefined) ? 1 : 0)
