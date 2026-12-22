#!/usr/bin/env node
// Does the desktop app stop answering in chats full of GIFs? Opens the heavy
// account's media channels (perf.mjs) one after another and scrolls each up
// and down, for a while, and says when the page gives no answer or its
// process is gone: then what each of its threads does, CPU over ten seconds
// (busy: slow; none: stuck), whether it answers again within ten minutes,
// and if not, its stacks.
//
// Environment, beside perf.mjs's (CRM_CHAT_DESKTOP_APP, CRM_CHAT_MOCK_HOST,
// CRM_CHAT_WEBDRIVER, CRM_CHAT_XVFB, CRM_CHAT_PULSEAUDIO, CRM_CHAT_MOCK_SITE,
// CRM_CHAT_MESA for software GL, CRM_CHAT_WAYLAND for a compositor's socket
// and so the real GPU):
//   CRM_CHAT_SOAK_S       how long, in seconds (default 900)
//   CRM_CHAT_SOAK_STACKS  a shell command that prints the stacks of process
//                         $PID. It may end the process: `kill -ABRT $PID`,
//                         then gdb on the core that `coredumpctl dump $PID`
//                         gives, needs no right to trace it.
//   CRM_CHAT_SOAK_OUT     where the stacks go (default soak-<time>.stacks here)
//
// One line a round tells its length: compare a stop with it. Exits 1 when the
// page stopped answering or its process went.
import { execSync } from 'node:child_process'
import { writeFileSync } from 'node:fs'
import { mkdtemp, readFile, readdir, rm } from 'node:fs/promises'
import { createServer } from 'node:net'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { setTimeout as delay } from 'node:timers/promises'
import { fileURLToPath } from 'node:url'

import { World } from './world.mjs'

const need = name => {
  const value = process.env[name] ?? ''
  if (value === '') throw new Error(`${name} is missing`)
  return value
}
const SECONDS = Number(process.env.CRM_CHAT_SOAK_S ?? 900)
/** No answer for this long is a stop: a round takes some 15 s. */
const STOPPED = 120_000
/** How long a stopped page may take to answer again. */
const RECOVERY = 600_000
process.env.CRM_CHAT_DESKTOP_LOAD_S ??= '60'
process.env.CRM_CHAT_MOCK_SCRIPT = join(dirname(fileURLToPath(import.meta.url)), 'perf-page.js')

const freePort = () =>
  new Promise((done, fail) => {
    const probe = createServer()
    probe.once('error', fail)
    probe.listen(0, '127.0.0.1', () => {
      const { port } = probe.address()
      probe.close(() => done(port))
    })
  })

const read = path => readFile(path, 'utf8').catch(() => '')
const fields = status => status.slice(status.lastIndexOf(')') + 2).split(' ')

/** The app's web process, or undefined once it is gone. */
const webOf = async app => {
  const parents = new Map()
  for (const entry of await readdir('/proc')) {
    if (!/^\d+$/.test(entry)) continue
    const status = await read(`/proc/${entry}/stat`)
    if (status !== '') parents.set(Number(entry), { ppid: Number(fields(status)[1]), name: status.slice(status.indexOf('(') + 1, status.lastIndexOf(')')), state: fields(status)[0] })
  }
  const under = pid => {
    for (let at = pid; at > 1; at = parents.get(at)?.ppid ?? 0) if (at === app) return true
    return false
  }
  return [...parents].find(([pid, { name, state }]) => name.includes('WebKitWeb') && state !== 'Z' && under(pid))?.[0]
}

/** Each thread: its name, state, where it waits in the kernel, CPU ticks. */
const threadsOf = async pid => {
  const all = new Map()
  for (const thread of await readdir(`/proc/${pid}/task`).catch(() => [])) {
    const status = await read(`/proc/${pid}/task/${thread}/stat`)
    if (status === '') continue
    const at = fields(status)
    all.set(thread, { name: (await read(`/proc/${pid}/task/${thread}/comm`)).trim(), state: at[0], waits: await read(`/proc/${pid}/task/${thread}/wchan`), ticks: Number(at[11]) + Number(at[12]) })
  }
  return all
}

const within = (work, ms) =>
  Promise.race([
    work,
    delay(ms, undefined, { ref: false }).then(() => {
      throw new Error(`no answer in ${ms / 1000} s`)
    }),
  ])

/** What each thread of a stopped page's process does. */
const examine = async pid => {
  const before = await threadsOf(pid)
  await delay(10_000)
  console.log(`load ${(await read('/proc/loadavg')).trim()}; threads of ${pid}, with their CPU over 10 s:`)
  for (const [thread, { name, state, waits, ticks }] of await threadsOf(pid)) {
    const used = (ticks - (before.get(thread)?.ticks ?? 0)) / 100
    console.log(`  ${thread === String(pid) ? 'MAIN' : thread} ${name} ${state} ${waits} ${used} s`)
  }
}

/** The process's stacks, in a file; it may not outlive this. */
const stacks = pid => {
  const command = process.env.CRM_CHAT_SOAK_STACKS ?? ''
  if (command === '') return
  const path = process.env.CRM_CHAT_SOAK_OUT ?? `soak-${Date.now()}.stacks`
  try {
    writeFileSync(path, execSync(command, { env: { ...process.env, PID: String(pid) }, maxBuffer: 1 << 28, timeout: 300_000, stdio: ['ignore', 'pipe', 'pipe'] }))
    console.log(`stacks: ${path}`)
  } catch (error) {
    console.log(`no stacks: ${String(error.message).slice(0, 300)}`)
  }
}

/** Opens a media channel and scrolls it; the most videos it held at once. */
const round = (page, title) =>
  page.evaluate(async wanted => {
    const { frame, frames, scroller } = globalThis.crmPerf
    scroller('.chat-row').scrollTop = 0
    const find = () => [...document.querySelectorAll('.chat-row')].find(row => row.querySelector('.truncate')?.textContent === wanted)
    for (let n = 0; n < 60 && find() === undefined; n += 1) await frame()
    const row = find()
    if (row === undefined) throw new Error(`no row ${wanted}`)
    row.click()
    const shown = () => document.querySelector('.tg-open-chat header .tg-chat-info .truncate')?.textContent === wanted && document.querySelector('.tg-open-chat .tg-message[data-message-id]') !== null
    for (let n = 0; n < 600 && !shown(); n += 1) await frame()
    let videos = 0
    for (const by of [-160, 160, -240]) {
      const thread = scroller('.tg-open-chat .tg-message')
      await frames(50, () => {
        thread.scrollTop += by
      })
      videos = Math.max(videos, document.querySelectorAll('video').length)
    }
    return videos
  }, title)

const profile = await mkdtemp(join(process.env.CRM_CHAT_UI_WORK ?? tmpdir(), 'crm-soak-'))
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
let end = 'ok'
try {
  await world.begin()
  await world.control.world('seed_heavy', {})
  await world.ensureShell()
  await world.chatList(120_000)
  const [app] = await world.shell.appPids()
  const web = await webOf(app)
  const set = (await read(`/proc/${web}/environ`)).split('\0').filter(one => /^WEBKIT_(DISABLE|FORCE|GST|SKIA)|^LIBGL_ALWAYS/.test(one))
  const composits = [...(await threadsOf(web)).values()].some(({ name }) => /composit/i.test(name))
  console.log(`web process ${web}; compositing ${composits ? 'on' : 'off'}; ${set.sort().join(' ')}`)
  const started = Date.now()
  let rounds = 0
  while (end === 'ok' && Date.now() - started < SECONDS * 1000) {
    const from = Date.now()
    try {
      const videos = await within(round(world.page, `Media ${(rounds % 3) + 1}`), STOPPED)
      rounds += 1
      console.log(`round ${rounds}: ${((Date.now() - from) / 1000).toFixed(1)} s, ${videos} videos; ${Math.round((Date.now() - started) / 1000)} s in all`)
    } catch (error) {
      end = String(error.message).slice(0, 300)
    }
    const now = await webOf(app)
    if (now !== web) end = `the web process is gone (${end})`
    else if (end !== 'ok') {
      console.log(`STOPPED in round ${rounds + 1}, ${Math.round((Date.now() - started) / 1000)} s after the start: ${end}`)
      await examine(web)
      const again = Date.now()
      const recovered = await within(world.page.evaluate(() => 1), RECOVERY).then(
        () => true,
        () => false,
      )
      if (recovered) end += `; it answered again ${Math.round((Date.now() - again) / 1000)} s later`
      else {
        end += `; nothing for ${RECOVERY / 60_000} minutes more`
        await examine(web)
        stacks(web)
      }
    }
  }
  console.log(`soak: ${end}; ${rounds} rounds in ${Math.round((Date.now() - started) / 1000)} s`)
} finally {
  await world.end()
  await rm(profile, { recursive: true, force: true })
}
process.exit(end === 'ok' ? 0 : 1)
