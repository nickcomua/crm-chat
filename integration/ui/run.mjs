#!/usr/bin/env node
// The UI half of the integration test (docs/plans/network-contract.md,
// decisions 3, 4, 7 and 10; "The UI half"): the shared scenarios
// (scenarios/*.feature) and the UI-only suite (scenarios/ui-only/*.feature)
// on a shell from integration/driver.mjs, with the mock network behind the
// trait (the desktop app built with `--features mock-network`), B, "A
// elsewhere" and the third account driven over the mock's control port.
//
// Environment:
//   CRM_CHAT_SHELL         desktop (default); android; or the website in a
//                          browser, the mock's app behind it (bridge.mjs):
//                          web, web-phone (a phone's screen and finger) or
//                          chrome-android (Chrome on a phone)
//   CRM_CHAT_WEBSITE, CHROMIUM
//                          the browser shells' site and browser; the phone's
//                          settings are chromeFromEnv's (driver.mjs)
//   CRM_CHAT_DESKTOP_APP, CRM_CHAT_WEBDRIVER, CRM_CHAT_XVFB,
//   CRM_CHAT_PULSEAUDIO    the desktop shell (driver.mjs)
//   CRM_CHAT_FFMPEG        makes the player's test clips (clips.mjs)
//   CRM_CHAT_MOCK_HOST     the mock's standalone host (crm-chat-mock-network)
//   CRM_CHAT_MOCK_AS       the network the mock poses as (default telegram)
//   CRM_CHAT_UI_JOBS       scenarios run side by side (default 3)
//   CRM_CHAT_UI_ONLY       only scenarios whose "<file>: <name>" contains one
//                          of these comma-separated parts
//   CRM_CHAT_UI_RESULTS    where the JSON results go
//   CRM_CHAT_UI_SHOTS      where failure screenshots go ('' for none)
//   CRM_CHAT_UI_WORK       the scenarios' profiles (default a temp dir)
//
// Arguments: [scenarios root] (default: the repository's). Exits 1 when a
// scenario fails that integration/ui/known-gaps.json does not list, or a
// listed one passes (so the list only shrinks; a reason starting "flaky:"
// accepts either), or the coverage check
// (coverage.mjs) finds a problem.
import { spawn } from 'node:child_process'
import { existsSync, readFileSync } from 'node:fs'
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

import { check, loadFeatures, report } from './coverage.mjs'
import { Control, Host } from './mock.mjs'
import { killBelow } from './processes.mjs'
import { NAMES_NO_ORIGIN } from './world.mjs'

const here = dirname(fileURLToPath(import.meta.url))
const root = resolve(process.argv[2] ?? join(here, '../..'))
const shell = process.env.CRM_CHAT_SHELL ?? 'desktop'
const pose = process.env.CRM_CHAT_MOCK_AS ?? 'telegram'
// A phone shows one tab at a time.
const jobs = shell === 'chrome-android' ? 1 : Math.max(1, Number(process.env.CRM_CHAT_UI_JOBS ?? 3))
// What the scenarios' tags and the steps call the website in any browser.
const family = ['web-phone', 'chrome-android'].includes(shell) ? 'web' : shell
const only = (process.env.CRM_CHAT_UI_ONLY ?? '').split(',').map(s => s.trim()).filter(Boolean)
const work = process.env.CRM_CHAT_UI_WORK ?? (await mkdtemp(join(tmpdir(), 'crm-ui-')))
const shots = process.env.CRM_CHAT_UI_SHOTS ?? join(work, 'shots')
const resultsPath = process.env.CRM_CHAT_UI_RESULTS ?? join(work, 'results.json')
// Three apps starting at once on a busy machine (or in the build sandbox)
// take longer than the driver's 30 s to load their page.
process.env.CRM_CHAT_DESKTOP_LOAD_S ??= '60'

// 1. Coverage: every step bound once, the shared set the network half's.
const coverage = check(root)
console.log(report(coverage))
if (coverage.problems.length > 0) process.exit(1)

// 2. What this run has: the mock's capabilities (those of the network it
// poses as, crates/mock-network/poses.json; all as Telegram), the test
// environment's (the mock has a second session and a third account),
// less what the shell or the pose cannot show.
const mockCapabilities = async () => {
  const dir = await mkdtemp(join(tmpdir(), 'crm-ui-caps-'))
  const { createServer } = await import('node:net')
  const port = await new Promise((done, fail) => {
    const probe = createServer()
    probe.once('error', fail)
    probe.listen(0, '127.0.0.1', () => {
      const { port: free } = probe.address()
      probe.close(() => done(free))
    })
  })
  const host = new Host(process.env.CRM_CHAT_MOCK_HOST ?? '', dir, port)
  try {
    await host.start()
    return await new Control(port).world('capabilities', {})
  } finally {
    await host.stop()
    await rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 })
  }
}
if (!existsSync(process.env.CRM_CHAT_MOCK_HOST ?? '')) {
  console.error('integration-test-ui: CRM_CHAT_MOCK_HOST is missing (the crm-chat-mock-network binary)')
  process.exit(1)
}
const mock = await mockCapabilities()
const names = Array.isArray(mock) ? mock : (mock.names ?? mock.capabilities ?? [])
const has = new Set([...names, 'secondSession', 'thirdAccount', 'peerOffline', 'deleteForBoth', 'spareLogin', 'loginPhone', 'loginEmail', 'mediaCaptions', 'chatTimer', 'albumMessages', 'mixedFiles'])
/** Why a capability is missing in this run, by name. */
const missing = new Map()
// No push service but Android's (decision 7): the desktop and web shells
// cannot be woken by a push.
if (shell !== 'android') {
  for (const name of ['push', 'nativePush', 'pushContent', 'readPush']) missing.set(name, `the ${shell} shell has no push service`)
}
// Only Android's app stays connected with no page (StayConnected.kt), and
// only the network half asks what its service asks.
missing.set('news', 'the closed app is checked in the network half')
// The page logs into the network the mock poses as the way that network
// does: Telegram's page has no login window.
if (pose === 'telegram') missing.set('loginWindow', "the page's Telegram login has no login window (the mock poses as Telegram)")
// These networks' logins are the shell's own modules' (desktop/src/networks.rs)
// and open the network's page: no scenario starts one, whatever the pose.
// Telegram, WhatsApp and Signal cover the login.
if (['messenger', 'instagram', 'tiktok'].includes(pose)) {
  for (const name of [...names].filter(name => name.startsWith('login') || name === 'cloneLogin' || name === 'approveLogin')) {
    missing.set(name, `no scenario starts a ${pose} login: it is a real network's`)
  }
}
// Whose a forwarded message was: these say only that it was forwarded
// (`Forwards::names_origin`, NAMES_NO_ORIGIN in world.mjs).
if (NAMES_NO_ORIGIN.includes(pose)) {
  missing.set('forwardOrigin', `${pose} does not say whose a forwarded message was`)
} else {
  has.add('forwardOrigin')
}
// What a refused send becomes is the posed network's (crates/mock-network
// manners.rs): an error of the send where its client says so at once, a
// message marked failed elsewhere, which only some (`resend`) can send again.
if (['messenger', 'instagram', 'discord'].includes(pose)) {
  missing.set('failedSends', `${pose} refuses a send as an error of the send: no message is left marked failed`)
} else {
  has.add('failedSends')
}
// Its client sends again only what never reached the phone; the scenarios'
// message is one the phone refused (crates/gmessages convert.rs).
if (pose === 'googlemessages') missing.set('resend', 'what the phone refused is not sent again')
// The second mock network is Google Messages; one network has one mock.
if (pose === 'googlemessages') {
  missing.set('besideGoogleMessages', 'the mock poses as Google Messages itself: there is no second one beside it')
} else {
  has.add('besideGoogleMessages')
}
// A second own account of the same network (`Setup::b_is_mine`) is in the same
// chats; Google's chats have no id that both accounts know them by.
if (pose === 'googlemessages') {
  missing.set('ownAccounts', "Google Messages' chats have no id two accounts share")
} else {
  has.add('ownAccounts')
}
// "Send later" (web/src/later.ts) is for the networks that schedule nothing,
// in the apps: a browser's page sends nothing once it is closed.
if (has.has('scheduled') || shell.startsWith('web') || shell.startsWith('chrome')) {
  missing.set('noSchedule', 'the network schedules messages itself, or the shell is a browser')
} else {
  has.add('noSchedule')
}
// A video of a network that gives its files whole shows its download first;
// one of a network with `streaming` plays at once.
if (has.has('streaming')) {
  missing.set('noStreaming', 'the network gives a file by pieces: a video plays while it downloads')
} else {
  has.add('noStreaming')
}
// A phone shows the chat list or a chat, and its login does not bring up the
// keyboard by itself (web/src/pageFocus.ts).
if (['web-phone', 'chrome-android', 'android'].includes(shell)) {
  missing.set('wideScreen', 'a phone shows the chat list or a chat, not both')
  missing.set('keyboard', 'a phone has no keyboard of its own')
} else {
  has.add('wideScreen')
  has.add('keyboard')
}
// Steps that stand in for Android's app give the page its bridge before the
// page's own scripts run (steps/share-in.mjs): the test's own browser only.
if (['web', 'web-phone'].includes(shell)) {
  has.add('scriptedPage')
} else {
  missing.set('scriptedPage', `the ${shell} shell takes no script ahead of its page`)
}
for (const name of missing.keys()) has.delete(name)

// 3. The scenarios, with why each is skipped, if it is.
const scenarios = []
for (const { name: file, feature } of loadFeatures(root)) {
  for (const scenario of feature.scenarios) {
    const id = `${file}: ${scenario.name}`
    if (only.length > 0 && !only.some(part => id.includes(part))) continue
    const needs = scenario.tags.filter(tag => tag.startsWith('needs:')).map(tag => tag.slice('needs:'.length))
    const shells = scenario.tags.filter(tag => tag.startsWith('shell:')).map(tag => tag.slice('shell:'.length))
    // As in the network half (run.rs): one of a network's own ways.
    const networks = scenario.tags.filter(tag => tag.startsWith('only:')).map(tag => tag.slice('only:'.length))
    const lacking = needs.filter(need => !has.has(need))
    const skip =
      // The website's own client, its storage and its downloads: the mock
      // stands behind the page in the app's place, so they are not there.
      family === 'web' && shells.length === 1 && shells[0] === 'web'
        ? "the website's own client is not used with the mock (bridge.mjs); the live scenarios cover it"
        : shells.length > 0 && !shells.includes(family)
          ? `runs on ${shells.join(', ')} only`
          : networks.length > 0 && !networks.includes(pose)
            ? `runs as ${networks.join(', ')} only (the mock poses as ${pose})`
            : lacking.length > 0
              ? lacking.map(need => `@needs:${need}: ${missing.get(need) ?? 'the mock lacks it'}`).join('; ')
              : undefined
    scenarios.push({ id, file, name: scenario.name, line: scenario.line, background: scenario.background, steps: scenario.steps, skip })
  }
}

// Results are keyed by "<file>: <name>", so no two may share one.
const ids = scenarios.map(s => s.id)
const twice = ids.filter((id, i) => ids.indexOf(id) !== i)
if (twice.length > 0) {
  console.error(`integration-test-ui: scenarios share a name: ${[...new Set(twice)].join('; ')}`)
  process.exit(1)
}

// 4. Run: `jobs` workers, each its own process, taking scenarios in turn.
await mkdir(work, { recursive: true })
const results = new Map()
for (const scenario of scenarios.filter(s => s.skip !== undefined)) {
  results.set(scenario.id, { id: scenario.id, status: 'skip', reason: scenario.skip, ms: 0 })
}
// Stopped halfway, it leaves nothing running (processes.mjs).
for (const signal of ['SIGINT', 'SIGTERM', 'SIGHUP']) {
  process.once(signal, () => {
    killBelow()
    process.exit(1)
  })
}

const queue = scenarios.filter(s => s.skip === undefined)
const total = queue.length
console.log(`integration-test-ui: ${scenarios.length} scenarios on ${shell} (the mock as ${pose}); ${total} to run, ${scenarios.length - total} skipped; ${jobs} at a time`)

let begun = 0
const runWorker = async worker => {
  for (;;) {
    const scenario = queue.shift()
    if (scenario === undefined) return
    const assignmentPath = join(work, `assignment-${worker}.json`)
    await writeFile(assignmentPath, JSON.stringify({ worker, first: begun++, shell, work, shots, scenarios: [scenario] }))
    const child = spawn(process.execPath, [join(here, 'worker.mjs'), assignmentPath], {
      stdio: ['ignore', 'pipe', 'inherit'],
      env: { ...process.env, CRM_CHAT_MOCK_AS: pose },
    })
    let out = ''
    child.stdout.on('data', chunk => {
      out += String(chunk)
    })
    const code = await new Promise(done => child.once('exit', done))
    const line = out.split('\n').find(l => l.startsWith('{'))
    const result = line === undefined ? { id: scenario.id, status: 'fail', error: `the worker exited ${code} without a result`, ms: 0 } : JSON.parse(line)
    results.set(scenario.id, result)
    const done = [...results.values()].filter(r => r.status !== 'skip' || r.ms > 0).length
    console.log(`${result.status.toUpperCase().padEnd(4)} [${done}/${total}] ${scenario.id} (${Math.round(result.ms / 1000)} s)${result.status === 'fail' ? `\n     at: ${result.step}\n     ${result.error}` : result.status === 'skip' ? ` — ${result.reason}` : ''}`)
  }
}
await Promise.all(Array.from({ length: jobs }, (_, worker) => runWorker(worker)))

// 5. Report, per feature file, then against the known gaps.
const ordered = scenarios.map(s => results.get(s.id))
const byFile = new Map()
for (const [i, scenario] of scenarios.entries()) {
  const counts = byFile.get(scenario.file) ?? { pass: 0, fail: 0, skip: 0 }
  counts[ordered[i].status] += 1
  byFile.set(scenario.file, counts)
}
console.log('\nintegration-test-ui: by feature file (pass / fail / skip)')
for (const [file, c] of byFile) console.log(`  ${file.padEnd(40)} ${String(c.pass).padStart(3)} ${String(c.fail).padStart(3)} ${String(c.skip).padStart(3)}`)
const sum = status => ordered.filter(r => r.status === status).length
console.log(`  ${'total'.padEnd(40)} ${String(sum('pass')).padStart(3)} ${String(sum('fail')).padStart(3)} ${String(sum('skip')).padStart(3)}`)

const gapsPath = join(here, 'known-gaps.json')
const gaps = existsSync(gapsPath) ? JSON.parse(readFileSync(gapsPath, 'utf8')) : {}
const known = gaps[shell] ?? {}
const unexpected = ordered.filter(r => r.status === 'fail' && known[r.id] === undefined)
// A gap whose reason starts "flaky:" passes or fails by timing; either
// outcome is accepted, so it stays listed until made steady.
const fixed = ordered.filter(r => r.status === 'pass' && known[r.id] !== undefined && !String(known[r.id]).startsWith('flaky:'))
await writeFile(resultsPath, JSON.stringify({ shell, pose, coverage: { ...coverage, problems: coverage.problems.length }, results: ordered }, null, 2))
console.log(`\nresults: ${resultsPath}`)
if (unexpected.length > 0) {
  console.log(`\n${unexpected.length} failures not in integration/ui/known-gaps.json (${shell}):`)
  for (const r of unexpected) console.log(`  ${r.id}\n    at: ${r.step}\n    ${r.error}`)
}
if (fixed.length > 0) {
  console.log(`\n${fixed.length} known gaps now pass; take them off integration/ui/known-gaps.json (${shell}):`)
  for (const r of fixed) console.log(`  ${r.id}`)
}
if (process.env.CRM_CHAT_UI_WORK === undefined && process.env.CRM_CHAT_UI_KEEP !== '1') {
  await rm(join(work, 'assignment-0.json'), { force: true })
}
process.exit(unexpected.length > 0 || fixed.length > 0 ? 1 : 0)
