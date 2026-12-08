#!/usr/bin/env node
// Production-website QR login. Serves the website with `vite preview`
// (CRM_CHAT_WEBSITE_SERVE ROOT PORT), approves the QR with a copy of a saved
// test-account session, and checks: the chat list appears without a reload,
// a real last-message preview, opened history, a page reload and a browser
// reopen that stay signed in. Never prints secrets.
//
// CRM_CHAT_WEBSITE_BASE is the path the site is served under (default /).
// The GitHub Pages run serves .#website-pages under /crm-chat/ from a static
// server, as GitHub Pages does. Every run checks that the page never asks for
// an API ID or hash: they are built in (web/src/telegramApp.ts).
//
// The page runs the Rust Telegram client (crates/telegram-web) with TDLib in
// one wasm module, the same client the desktop shell uses.
import { spawn } from 'node:child_process'
import { mkdtemp, mkdir, rm, writeFile } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { createServer } from 'node:net'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { setTimeout as delay } from 'node:timers/promises'

const root = process.env.CRM_CHAT_WEBSITE
const serveScript = process.env.CRM_CHAT_WEBSITE_SERVE ?? ''
const playwrightCore = process.env.PLAYWRIGHT_CORE
const chromium = process.env.CHROMIUM
const shots = process.env.CRM_CHAT_WEB_SHOTS ?? join(tmpdir(), 'crm-chat-web-shots')
const approver = process.env.CRM_CHAT_QR_APPROVER ?? ''
// QR approval can take a few seconds before TDLib reports Ready.
const qrBudgetMs = 60_000
const listBudgetMs = 15_000
const historyBudgetMs = 10_000
const storeBudgetMs = 15_000
const reloadBudgetMs = 15_000
// Scrolling back loads at most this many older pages (100 messages each).
const OLDER_PAGE_CAP = 30
const olderBudgetMs = 120_000
// A row without a last message shows its kind in the preview slot.
const kindPreview = new Set(['personal chat', 'group', 'channel'])

const redact = text =>
  String(text)
    .replace(/tg:\/\/\S+/gi, 'tg://[redacted]')
    .replace(/token=[^\s&'"]+/gi, 'token=[redacted]')
    .replace(/\b[a-f0-9]{32}\b/gi, '[redacted]')
    .replace(
      /\b[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\b/gi,
      '[redacted-id]',
    )

const logLines = []
const note = line => {
  const safe = redact(line)
  logLines.push(safe)
  console.log(safe)
}

const fail = message => {
  note(`FAIL ${message}`)
  return new Error(message)
}

if (!root || !existsSync(join(root, 'index.html'))) {
  console.error('integration-test-web: CRM_CHAT_WEBSITE is not a website build')
  process.exit(1)
}
if (serveScript === '' || !existsSync(serveScript)) {
  console.error('integration-test-web: website server is missing')
  process.exit(1)
}
if (!playwrightCore || !chromium || !existsSync(chromium)) {
  console.error('integration-test-web: PLAYWRIGHT_CORE or CHROMIUM is missing')
  process.exit(1)
}
if (approver === '' || !existsSync(approver)) {
  console.error('integration-test-web: CRM_CHAT_QR_APPROVER is missing')
  process.exit(1)
}

await mkdir(shots, { recursive: true })
const work = await mkdtemp(join(tmpdir(), 'crm-web-login-'))
const profile = join(work, 'profile')
const port = await new Promise((resolve, reject) => {
  const probe = createServer()
  probe.once('error', reject)
  probe.listen(0, '127.0.0.1', () => {
    const { port: free } = probe.address()
    probe.close(() => resolve(free))
  })
})
const server = spawn(serveScript, [root, String(port)], {
  env: process.env,
  stdio: ['ignore', 'inherit', 'inherit'],
})
const pageUrl = `http://127.0.0.1:${port}${process.env.CRM_CHAT_WEBSITE_BASE ?? '/'}`
const serverExit = new Promise((_, reject) => {
  server.once('exit', code => reject(new Error(`website server exited ${code}`)))
  server.once('error', reject)
})
serverExit.catch(() => undefined)
const serverUp = (async () => {
  for (;;) {
    const ok = await fetch(pageUrl).then(
      response => response.ok,
      () => false,
    )
    if (ok) {
      return
    }
    await delay(100)
  }
})()
await Promise.race([serverUp, serverExit])
note(`serving website on ${pageUrl}`)

const timingPath = join(shots, 'timing.log')
const browserName = process.env.CRM_CHAT_CHROMIUM_NAME ?? 'chromium'
const started = Date.now()
const timing = {
  browser: browserName,
  qr_visible_ms: '',
  approve_to_chats_ms: '',
  history_ms: '',
  older_ms: '',
  reload_ms: '',
  reopen_ms: '',
}
const writeTiming = async () => {
  const body = [
    ...Object.entries(timing).map(([key, value]) => `${key}=${value}`),
    ...logLines.map(line => `# ${line}`),
    '',
  ].join('\n')
  await writeFile(timingPath, body, { mode: 0o600 })
}

let browser
let failed = false
const faults = []
const runtimeFault = text =>
  /Aborted\(|RuntimeError|out of bounds|table index|PanicError|tdlib save failed/i.test(
    text,
  )
const watch = page => {
  page.on('console', message => {
    const text = message.text()
    if (runtimeFault(text)) {
      const line = redact(text).slice(0, 400)
      faults.push(line)
      note(`console ${message.type()} ${line}`)
    }
  })
  page.on('pageerror', error => {
    const line = redact(
      [error.name, error.message, error.stack].filter(Boolean).join(' | ') ||
        '(empty)',
    ).slice(0, 500)
    faults.push(line)
    note(`pageerror ${line}`)
  })
  page.on('crash', () => {
    faults.push('page crashed')
    note('page crashed')
  })
}
const assertNoFaults = () => {
  if (faults.length > 0) {
    throw fail(`page error: ${faults[0]}`)
  }
}
const shot = async (page, name) => {
  if (page !== undefined) {
    await page.screenshot({ path: join(shots, name), fullPage: true }).catch(() => undefined)
  }
}
const visible = async locator =>
  (await locator.count()) > 0 && (await locator.first().isVisible().catch(() => false))

// The first chat-list row with a last-message preview, or ''.
const visiblePreview = async page => {
  if (await visible(page.locator('img[alt="Telegram login QR code"]'))) {
    return ''
  }
  if ((await page.locator('[aria-label="Telegram chats"]').count()) === 0) {
    return ''
  }
  const previews = await page.locator('.chat-row .chat-row-meta.truncate').allTextContents()
  return (
    previews.map(text => text.trim()).find(text => text !== '' && !kindPreview.has(text)) ?? ''
  )
}

// TDLib writes its database straight to the Origin Private File System (WasmFS
// OPFS backend in the page's Telegram worker). Lists the account directories
// that hold a TDLib binlog, and whether the old IndexedDB copy (IDBFS) exists.
const storedAccounts = page =>
  page.evaluate(async () => {
    const root = await navigator.storage.getDirectory()
    const accounts = []
    for await (const [name, handle] of root.entries()) {
      if (handle.kind !== 'directory') {
        continue
      }
      for await (const [file, entry] of handle.entries()) {
        if (entry.kind === 'file' && file.endsWith('.binlog')) {
          accounts.push(name)
          break
        }
      }
    }
    const databases = await indexedDB.databases()
    return { accounts, idbfs: databases.some(database => database.name === '/tdlib') }
  })

const waitForStore = async (page, label) => {
  const deadline = Date.now() + storeBudgetMs
  while (Date.now() < deadline) {
    assertNoFaults()
    const stored = await storedAccounts(page)
    if (stored.idbfs) {
      throw fail(`${label}: the page still uses IndexedDB (IDBFS)`)
    }
    if (stored.accounts.length > 0) {
      note(`${label} stored in OPFS`)
      return
    }
    await delay(100)
  }
  throw fail(`${label} was not stored in OPFS within ${storeBudgetMs}ms`)
}

const stillLoggedIn = async (page, label, shotName) => {
  const deadline = Date.now() + reloadBudgetMs
  let preview = ''
  while (Date.now() < deadline && preview === '') {
    assertNoFaults()
    preview = await visiblePreview(page)
    if (preview === '') {
      await delay(100)
    }
  }
  assertNoFaults()
  await shot(page, shotName)
  if (preview === '') {
    const message = (await visible(page.locator('img[alt="Telegram login QR code"]')))
      ? `${label} returned to the QR screen`
      : `${label} did not show the chat list with a preview within ${reloadBudgetMs}ms`
    throw fail(message)
  }
  note(`${label} preview_chars=${preview.length}`)
}

const decodeQr = async file => {
  const out = await new Promise((resolve, reject) => {
    const child = spawn('zbarimg', ['-q', '--raw', file], {
      stdio: ['ignore', 'pipe', 'pipe'],
    })
    let text = ''
    child.stdout.on('data', chunk => {
      text += String(chunk)
    })
    child.on('error', reject)
    child.on('close', code =>
      code === 0 ? resolve(text) : reject(new Error(`zbarimg exited ${code}`)),
    )
  })
  const link = String(out)
    .split('\n')
    .map(line => line.trim())
    .find(line => line.startsWith('tg://login?token='))
  if (link === undefined || link.length < 'tg://login?token='.length + 8) {
    throw fail('QR did not decode to a login link')
  }
  return link
}

const approve = link =>
  new Promise((resolve, reject) => {
    const child = spawn(approver, ['approve'], {
      env: { ...process.env, CRM_CHAT_QR_LINK: link },
      stdio: ['ignore', 'pipe', 'pipe'],
    })
    let confirmed = false
    const take = chunk => {
      for (const line of String(chunk).split('\n')) {
        const trimmed = line.trim()
        if (trimmed === '') {
          continue
        }
        note(trimmed)
        if (trimmed === 'approve: pass') {
          confirmed = true
          resolve(Date.now())
        }
      }
    }
    child.stdout.on('data', take)
    child.stderr.on('data', take)
    child.on('error', reject)
    child.on('close', code => {
      if (!confirmed) {
        reject(fail(`approver exited ${code} before confirm`))
      }
    })
    setTimeout(() => {
      child.kill()
      if (!confirmed) {
        reject(fail('approver timed out before confirm'))
      }
    }, 60_000).unref()
  })

try {
  const { chromium: playwright } = await import(playwrightCore)
  const launch = () =>
    playwright.launchPersistentContext(profile, {
      executablePath: chromium,
      headless: process.env.CRM_CHAT_WEB_HEADED !== '1',
      viewport: { width: 1440, height: 900 },
      args: ['--disable-dev-shm-usage'],
    })
  browser = await launch()
  const page = browser.pages()[0] ?? (await browser.newPage())
  note(`browser ${browserName}`)
  watch(page)
  await page.goto(pageUrl, { waitUntil: 'domcontentloaded' })

  // 1. QR login, approved by the saved test account.
  const qr = page.locator('img[alt="Telegram login QR code"]')
  const qrButton = page.getByRole('button', { name: /log in (by|with) qr/i })
  const apiIdField = page.getByLabel('API ID', { exact: true })
  const qrDeadline = Date.now() + qrBudgetMs
  while (!(await visible(qr))) {
    assertNoFaults()
    if (Date.now() > qrDeadline) {
      await shot(page, '01-qr.png')
      throw fail(`QR was not visible within ${qrBudgetMs}ms`)
    }
    if (await visible(apiIdField)) {
      await shot(page, '01-credentials.png')
      throw fail('the page asked for an API ID and hash')
    }
    if ((await qrButton.count()) > 0 && (await qrButton.first().isEnabled().catch(() => false))) {
      await qrButton.first().click().catch(() => undefined)
    }
    await delay(200)
  }
  timing.qr_visible_ms = String(Date.now() - started)
  note(`qr visible at ${timing.qr_visible_ms}ms`)
  const qrFile = join(work, 'qr.png')
  await qr.first().screenshot({ path: qrFile })
  const link = await decodeQr(qrFile)
  await rm(qrFile, { force: true })
  await qr.first().evaluate(element => {
    element.style.filter = 'blur(18px)'
  })
  await shot(page, '01-qr-blurred.png')
  const approvedAt = await approve(link)

  // 2. The chat list replaces the QR in the same page, with a preview.
  let preview = ''
  while (Date.now() < approvedAt + listBudgetMs && preview === '') {
    assertNoFaults()
    if ((await page.getByRole('textbox', { name: '2FA password' }).count()) > 0) {
      throw fail('test account is waiting for a 2FA password and none is stored')
    }
    const alert = page.locator('[role="alert"]')
    const alertText = (await alert.count()) > 0 ? await alert.first().textContent({ timeout: 200 }) : ''
    if (String(alertText).includes('Could not load chats')) {
      throw fail('chat list failed to load')
    }
    preview = await visiblePreview(page)
    if (preview === '') {
      await delay(100)
    }
  }
  timing.approve_to_chats_ms = String(Date.now() - approvedAt)
  await shot(page, '02-chat-list.png')
  if (preview === '') {
    const rows = await page.locator('.chat-row').count()
    throw fail(
      `chat list with a last-message preview was not visible within ${listBudgetMs}ms (rows=${rows})`,
    )
  }
  note(`chat list at ${timing.approve_to_chats_ms}ms preview_chars=${preview.length}`)

  // 3. Opening the chat renders its history.
  await page.locator('.chat-row').filter({ hasText: preview }).first().click()
  const bubble = page.locator('.tg-bubble').first()
  const historyStart = Date.now()
  try {
    await bubble.waitFor({ state: 'visible', timeout: historyBudgetMs })
  } catch {
    await shot(page, '03-open-chat.png')
    throw fail(`opened chat did not render a message within ${historyBudgetMs}ms`)
  }
  const bubbleText = (await bubble.innerText()).replace(/\s+/g, ' ').trim()
  timing.history_ms = String(Date.now() - historyStart)
  await shot(page, '03-open-chat.png')
  if (bubbleText === '' || (await page.getByText('No messages yet').count()) > 0) {
    throw fail('opened chat has no message text')
  }
  note(`history at ${timing.history_ms}ms bubble_chars=${bubbleText.length}`)

  // 3b. Scrolling to the top loads older pages until the chat's start. The
  // thread rows carry `data-key`, the Telegram message id.
  // CRM_CHAT_WEB_LONG_CHAT (a title substring) picks a longer chat to page.
  const longChat = process.env.CRM_CHAT_WEB_LONG_CHAT ?? ''
  if (longChat !== '') {
    const row = page.locator('.chat-row').filter({ hasText: longChat }).first()
    if ((await row.count()) === 0) {
      throw fail('CRM_CHAT_WEB_LONG_CHAT matches no chat row')
    }
    await row.click()
    await page.locator('.tg-bubble').first().waitFor({ state: 'visible', timeout: historyBudgetMs })
  }
  const thread = page.locator('[aria-label="Open chat"] .tg-scroll').first()
  const oldestKey = () =>
    page.evaluate(() => {
      const keys = [...document.querySelectorAll('[aria-label="Open chat"] [data-key]')]
        .map(item => Number(item.getAttribute('data-key')))
        .filter(Number.isFinite)
      return keys.length === 0 ? null : Math.min(...keys)
    })
  const olderStart = Date.now()
  let oldest = await oldestKey()
  let pages = 0
  let unchanged = 0
  while (unchanged < 3 && pages < OLDER_PAGE_CAP && Date.now() - olderStart < olderBudgetMs) {
    assertNoFaults()
    await thread.evaluate(element => {
      element.scrollTop = 0
    })
    await delay(300)
    const loading = page.locator('[role="status"]', { hasText: 'Loading older messages' })
    while ((await loading.count()) > 0 && Date.now() - olderStart < olderBudgetMs) {
      await delay(100)
    }
    const next = await oldestKey()
    if (next !== null && oldest !== null && next < oldest) {
      oldest = next
      pages += 1
      unchanged = 0
    } else {
      unchanged += 1
    }
  }
  timing.older_ms = String(Date.now() - olderStart)
  assertNoFaults()
  await shot(page, '03b-oldest.png')
  note(`older pages=${pages} at ${timing.older_ms}ms`)

  // 4. A reload restores the session from OPFS.
  await waitForStore(page, 'session')
  const reloadStart = Date.now()
  await page.reload({ waitUntil: 'domcontentloaded' })
  await stillLoggedIn(page, 'reload', '04-after-reload.png')
  timing.reload_ms = String(Date.now() - reloadStart)
  note(`reload persisted at ${timing.reload_ms}ms`)

  // 5. So does a new browser process on the same profile.
  await waitForStore(page, 'reloaded session')
  await browser.close()
  const reopenStart = Date.now()
  browser = await launch()
  const reopened = browser.pages()[0] ?? (await browser.newPage())
  watch(reopened)
  await reopened.goto(pageUrl, { waitUntil: 'domcontentloaded' })
  await stillLoggedIn(reopened, 'reopen', '05-reopened.png')
  timing.reopen_ms = String(Date.now() - reopenStart)
  note(`reopen persisted at ${timing.reopen_ms}ms`)
  assertNoFaults()
  note('PASS')
} catch (error) {
  failed = true
  const message = error instanceof Error ? error.message : 'failed'
  if (!logLines.includes(`FAIL ${message}`)) {
    note(`FAIL ${message}`)
  }
  if (browser !== undefined) {
    await shot(browser.pages()[0], 'failure.png')
  }
} finally {
  await writeTiming()
  if (browser !== undefined) {
    await browser.close().catch(() => undefined)
  }
  server.kill('SIGTERM')
  await rm(work, { recursive: true, force: true })
}

process.exit(failed ? 1 : 0)
