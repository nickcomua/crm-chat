// One worker of the UI half's runner (run.mjs): runs the scenarios it is
// given, one after another, each in a fresh World, and prints one JSON line
// per scenario: `{ id, status: 'pass' | 'fail' | 'skip', step?, error?, ms }`.
//
// A worker is its own process, so the app's environment (the mock's port
// and root, which the driver hands the app) is its own.
import { spawn } from 'node:child_process'
import { mkdir, readFile, rm, writeFile } from 'node:fs/promises'
import { createServer } from 'node:net'
import { join } from 'node:path'
import { setTimeout as delay } from 'node:timers/promises'
import { fileURLToPath } from 'node:url'

import { chromeFromEnv } from '../driver.mjs'
import { parseChat, parseMsg } from './sentence.mjs'
import { killBelow } from './processes.mjs'
import { bind } from './steps/index.mjs'
import { Skip, World } from './world.mjs'

const [assignmentPath] = process.argv.slice(2)
const assignment = JSON.parse(await readFile(assignmentPath, 'utf8'))

const freeAt = wanted =>
  new Promise((resolve, reject) => {
    const probe = createServer()
    probe.once('error', reject)
    probe.listen(wanted, '127.0.0.1', () => {
      const { port } = probe.address()
      probe.close(() => resolve(port))
    })
  })

/** A free port whose next one is free too: a second mock's (`World.also`). */
const freePort = async () => {
  for (;;) {
    const port = await freeAt(0)
    if (port < 65535 && (await freeAt(port + 1).then(() => true, () => false))) return port
  }
}

const need = name => {
  const value = process.env[name] ?? ''
  if (value === '') throw new Error(`${name} is missing`)
  return value
}

const shellOptions = (shell, home) => {
  if (shell !== 'android') {
    return {
      home,
      app: need('CRM_CHAT_DESKTOP_APP'),
      webdriver: need('CRM_CHAT_WEBDRIVER'),
      xvfb: need('CRM_CHAT_XVFB'),
      pulseaudio: need('CRM_CHAT_PULSEAUDIO'),
      identifier: 'app.crmchat.desktop',
    }
  }
  return {
    adb: need('CRM_CHAT_ADB'),
    package: process.env.CRM_CHAT_ANDROID_PACKAGE ?? '',
    activity: 'app.crmchat.android.MainActivity',
  }
}

// The media the browser shells' page records is made up, and allowed.
const MEDIA = {
  args: ['--use-fake-ui-for-media-stream', '--use-fake-device-for-media-stream'],
  permissions: ['microphone', 'camera'],
}

/**
 * The browser in front of the mock's app, for the browser shells: the site
 * served for this scenario alone, on a port of its own, so that nothing the
 * page keeps is another scenario's.
 */
const browserFor = async (shell, profile) => {
  if (!['web', 'web-phone', 'chrome-android'].includes(shell)) return { stop: () => undefined }
  const port = await freePort()
  const server = spawn(process.execPath, [fileURLToPath(new URL('../static-serve.mjs', import.meta.url)), need('CRM_CHAT_WEBSITE'), String(port), '/'], {
    stdio: ['ignore', 'ignore', 'inherit'],
  })
  const url = `http://127.0.0.1:${port}/`
  const deadline = Date.now() + 20_000
  while (!(await fetch(url).then(reply => reply.ok, () => false))) {
    if (Date.now() >= deadline) throw new Error('the site is not served')
    await delay(50)
  }
  return {
    browser:
      shell === 'chrome-android'
        ? { target: shell, options: { url, ...chromeFromEnv() } }
        : { target: 'web', options: { url, profile: join(profile, 'browser'), executable: need('CHROMIUM'), phone: shell === 'web-phone', ...MEDIA } },
    stop: () => server.kill('SIGKILL'),
  }
}

/**
 * The app's Model and its last messages and Commands, each with the one that
 * caused it, from the inspector, and the page's console.
 */
const inspection = async page => {
  if (!(await page.inspected())) return undefined
  const entries = await page.inspect('list_entries', { limit: 150 })
  return { model: await page.model(), entries, console: (await page.problems()).slice(-60) }
}

const LIMIT = Number(process.env.CRM_CHAT_UI_SCENARIO_LIMIT_S ?? 600) * 1000

const runScenario = async (scenario, index) => {
  // A folder no scenario of the run had before: an app that is still ending
  // keeps its own (processes.mjs).
  const profile = join(assignment.work, `w${assignment.worker}-${assignment.first + index}`)
  const served = await browserFor(assignment.shell, profile)
  const world = new World({
    shell: served.browser === undefined ? assignment.shell : 'web',
    browser: served.browser,
    profile,
    port: await freePort(),
    host: need('CRM_CHAT_MOCK_HOST'),
    shellOptions: shellOptions(assignment.shell, join(profile, 'shell')),
  })
  const started = Date.now()
  let current
  const steps = [...scenario.background, ...scenario.steps]
  const work = (async () => {
    await world.begin()
    for (const step of steps) {
      current = step
      const { binding, args } = bind(step)
      await binding.run(world, args)
      // A message named without its chat is in the chat an earlier step last named.
      for (const cap of args.caps) {
        try {
          world.lastChat = parseChat(cap)
        } catch {
          const named = (() => {
            try {
              return parseMsg(cap).chat
            } catch {
              return undefined
            }
          })()
          if (named !== undefined) world.lastChat = named
        }
      }
    }
  })()
  let timer
  const limit = new Promise((_, reject) => {
    timer = setTimeout(() => reject(new Error(`the scenario took longer than ${LIMIT / 1000} s`)), LIMIT)
  })
  let result
  try {
    await Promise.race([work, limit])
    result = { status: 'pass' }
  } catch (error) {
    if (error instanceof Skip) {
      result = { status: 'skip', step: current?.text, reason: error.message }
    } else {
      result = { status: 'fail', step: current?.text, line: current?.line, error: String(error?.message ?? error).slice(0, 1200) }
      if (world.running && assignment.shots !== '') {
        const shot = join(assignment.shots, `${scenario.id.replace(/[^A-Za-z0-9._-]+/g, '_').slice(0, 120)}.png`)
        await mkdir(assignment.shots, { recursive: true }).catch(() => undefined)
        await Promise.race([world.shell.screenshot(shot), new Promise(r => setTimeout(r, 5000))]).then(
          () => (result.shot = shot),
          () => undefined,
        )
        // The page as it was, to read the failure against.
        await Promise.race([
          world.page.evaluate(() => document.body.outerHTML).then(html => writeFile(shot.replace(/\.png$/, '.html'), html)),
          new Promise(r => setTimeout(r, 5000)),
        ]).catch(() => undefined)
        // And the app: its Model and what led to it (no inspector, no file).
        await Promise.race([
          inspection(world.page).then(told => told && writeFile(shot.replace(/\.png$/, '.app.json'), JSON.stringify(told, null, 1))),
          new Promise(r => setTimeout(r, 5000)),
        ]).catch(() => undefined)
      }
    }
  } finally {
    clearTimeout(timer)
    work.catch(() => undefined)
    await Promise.race([world.end(), new Promise(r => setTimeout(r, 20_000))])
    served.stop()
    // What did not end in its time.
    killBelow()
    if (process.env.CRM_CHAT_UI_KEEP !== '1') await rm(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 }).catch(() => undefined)
  }
  return { id: scenario.id, ...result, ms: Date.now() - started }
}

for (const [index, scenario] of assignment.scenarios.entries()) {
  const result = await runScenario(scenario, index)
  process.stdout.write(`${JSON.stringify(result)}\n`)
}
process.exit(0)
