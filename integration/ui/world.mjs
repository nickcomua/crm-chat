// One scenario's world in the UI half: the shell (integration/driver.mjs)
// with the mock network behind the trait, the mock's control port for B,
// "A elsewhere" and the third account, and what the page shows, read from
// its DOM.
//
// Each scenario starts from a fresh profile: the mock's world on disk
// (reset as the scenario's setup steps ask) and the shell's data. The shell
// starts at the first step that needs A (`ensureShell`), so setup steps
// ("A is logged out", "A's account has a password") shape the world first.
// While the shell is closed the mock's standalone host keeps the world and
// its control port (crates/mock-network, "When the shell is closed").
import { mkdir, rm } from 'node:fs/promises'
import { join } from 'node:path'
import { setTimeout as delay } from 'node:timers/promises'

import { openShell } from '../driver.mjs'
import { openBridged } from './bridge.mjs'
import { Control, Host } from './mock.mjs'
import { mockChat } from './sentence.mjs'

/** A check's bound when the sentence names none. */
export const DEFAULT = 15_000
/** How long a negative check must stay true. */
export const QUIET = Number(process.env.CRM_CHAT_UI_QUIET_MS ?? 10_000)

/** A step whose UI binding cannot run on this shell: the scenario is skipped. */
export class Skip extends Error {}

/**
 * Waits until `probe()` answers `true` (or `{ ok: true }`), up to `bound`
 * ms; fails with what it last saw. `probe` may throw: that is a miss too.
 */
export const eventually = async (bound, probe, what) => {
  const deadline = Date.now() + bound
  let last
  for (;;) {
    try {
      const result = await probe()
      if (result === true || result?.ok === true) return result
      last = result?.seen ?? result
    } catch (error) {
      if (error instanceof Skip) throw error
      last = error.message
    }
    if (Date.now() >= deadline) {
      throw new Error(`${what}: not within ${Math.round(bound / 1000)} s${last === undefined ? '' : `; last saw ${short(last)}`}`)
    }
    await delay(250)
  }
}

/** A negative check: true within `bound`, then for the quiet period. */
export const stays = async (bound, probe, what) => {
  await eventually(bound, probe, what)
  const until = Date.now() + QUIET
  while (Date.now() < until) {
    const result = await probe().catch(error => ({ seen: error.message }))
    if (!(result === true || result?.ok === true)) {
      throw new Error(`${what}: held, then stopped within the quiet period; saw ${short(result?.seen ?? result)}`)
    }
    await delay(500)
  }
}

export const short = value => {
  const text = typeof value === 'string' ? value : JSON.stringify(value)
  return text === undefined ? 'nothing' : text.length > 400 ? `${text.slice(0, 400)}…` : text
}

// ---------------------------------------------------------------------------
// Page readers. Each runs in the page (driver.evaluate) and must be
// self-contained.

/** The chat list's rows. */
const readRows = () => {
  const skip = el => el.matches?.('.tg-name-badge, .bubble-time, [aria-hidden=true]:not(img)')
  const textOf = el => {
    let out = ''
    for (const node of el.childNodes) {
      if (node.nodeType === 3) out += node.textContent
      else if (node.nodeType === 1 && !skip(node)) out += node.tagName === 'IMG' ? (node.getAttribute('alt') ?? '') : textOf(node)
    }
    return out
  }
  // The bars shown while the accounts are read look like rows and are none
  // (`loadingShell`, web/src/shellView.ts).
  const rows = [...document.querySelectorAll('.chat-row')].filter(row => row.closest('[aria-busy=true]') === null)
  return rows.map((row, index) => {
    const body = row.querySelector('.min-w-0.flex-1')
    const [top, bottom] = body === null ? [] : body.children
    const marks = [...(bottom?.querySelectorAll('[role=img]') ?? [])].map(el => el.getAttribute('aria-label'))
    const badgeEl = bottom?.children[1] === undefined ? null : [...bottom.children[1].children].find(el => el.tagName === 'DIV' && /^\d+$/.test(el.textContent.trim()))
    const line = bottom?.children[0] === undefined ? '' : textOf(bottom.children[0]).trim()
    return {
      index,
      // Said only when the accounts are on more than one network.
      network: row.querySelector('.tg-network-badge')?.getAttribute('aria-label') ?? '',
      title: top?.children[0] === undefined ? '' : textOf(top.children[0]).trim(),
      meta: top?.children[1]?.textContent.trim() ?? '',
      line,
      draft: line.startsWith('Draft: ') ? line.slice('Draft: '.length) : undefined,
      activity: row.querySelector('.tg-activity')?.textContent.trim() ?? '',
      badge: badgeEl === undefined || badgeEl === null ? 0 : Number(badgeEl.textContent.trim()),
      marks,
      selected: row.classList.contains('chat-row-selected'),
      archive: row.classList.contains('tg-archive-row'),
      photo: (row.querySelector('.tg-avatar img')?.naturalWidth ?? 0) > 0,
    }
  })
}

/** The open chat: its header and its messages. */
// The driver hands back an undefined field as null; the readers mean absent.
const absent = value =>
  value === null
    ? undefined
    : Array.isArray(value)
      ? value.map(absent)
      : typeof value === 'object'
        ? Object.fromEntries(Object.entries(value).map(([key, field]) => [key, absent(field)]))
        : value

const readThread = () => {
  const skip = el => el.matches?.('.tg-name-badge, .tg-views, .bubble-time, .tg-delivery, .tg-edited-mark, [aria-hidden=true]:not(img)')
  const textOf = el => {
    let out = ''
    for (const node of el.childNodes) {
      if (node.nodeType === 3) out += node.textContent
      else if (node.nodeType === 1 && !skip(node)) out += node.tagName === 'IMG' ? (node.getAttribute('alt') ?? '') : textOf(node)
    }
    return out
  }
  // A chat's thread, or a forum's topic list (its own header, no messages).
  const open = document.querySelector('.tg-open-chat') ?? document.querySelector('.tg-topic-list')
  if (open === null) return { open: false, messages: [] }
  const info = open.querySelector('header .tg-chat-info')
  const lines = info === null ? [] : [...(info.querySelector(':scope > div.min-w-0.flex-1')?.children ?? [])]
  // A message on its way, or refused, has no network id yet, and no
  // `data-message-id`: its `id` is missing.
  const messages = [...open.querySelectorAll('.tg-message')].map(m => {
    const text = m.querySelector('.tg-text')
    const media = []
    if (m.querySelector('img.tg-media-fill, [aria-label="Open photo"]') !== null) media.push('photo')
    if (m.querySelector('[aria-label="Play video"], video') !== null) media.push('video')
    if (m.querySelector('.tg-media-round') !== null) media.push('round')
    if (m.querySelector('.tg-listen-voice, [aria-label="Play voice message"], [aria-label="Pause voice message"], .tg-wave-bar') !== null) media.push('voice')
    if (m.querySelector('.tg-sticker') !== null) media.push('sticker')
    if (m.querySelector('.tg-album') !== null) media.push('album')
    return {
      id: m.getAttribute('data-message-id'),
      mine: m.classList.contains('justify-end'),
      text: text === null ? '' : textOf(text).trim(),
      all: textOf(m).trim(),
      sender: m.querySelector('.tg-sender')?.textContent.trim() ?? '',
      quote: m.querySelector('.tg-reply-quote') === null ? undefined : textOf(m.querySelector('.tg-reply-quote')).trim(),
      forwarded: m.querySelector('.tg-forwarded') === null ? undefined : textOf(m.querySelector('.tg-forwarded')).trim(),
      forwardedLeads: m.querySelector('button.tg-forwarded') !== null,
      edited: m.querySelector('.tg-edited-mark') !== null,
      // Deleted, or view-once media Telegram destroyed, kept here.
      deleted: m.classList.contains('tg-deleted') || m.querySelector('.tg-deleted-mark, .tg-destroyed') !== null,
      // Kept after its disappearing timer ran out.
      expired: m.querySelector('.tg-expired-mark') !== null,
      delivery: m.querySelector('.tg-delivery')?.getAttribute('aria-label') ?? undefined,
      failed: m.querySelector('.tg-failed') !== null,
      preparing: m.querySelector('[role=status][aria-label=Preparing]') !== null,
      reactions: [...m.querySelectorAll('.tg-reaction')].map(r => ({
        label: r.getAttribute('aria-label') ?? '',
        emoji: [...r.querySelectorAll('img')].map(i => i.getAttribute('alt')).join('') || r.textContent.replace(/\d+$/, '').trim(),
        chosen: r.getAttribute('aria-pressed') === 'true',
        count: Number((r.getAttribute('aria-label') ?? '').split(' ').pop()),
      })),
      earlier: m.querySelector('.tg-earlier') === null ? undefined : textOf(m.querySelector('.tg-earlier')).trim(),
      translation: m.querySelector('.tg-translation') === null ? undefined : textOf(m.querySelector('.tg-translation')).trim(),
      bold: [...m.querySelectorAll('.tg-text strong, .tg-text b')].map(b => textOf(b).trim()),
      spoiler: [...m.querySelectorAll('.tg-spoiler')].map(b => textOf(b).trim()),
      customEmoji: m.querySelector('.tg-custom-emoji') !== null,
      jumped: m.classList.contains('tg-jumped'),
      pinned: m.querySelector('.tg-pinned-mark') !== null,
      uploading: m.querySelector('[role=progressbar][aria-label=Uploading]') !== null,
      downloading: m.querySelector('[role=progressbar][aria-label=Downloading]') !== null,
      unplayed: m.querySelector('[role=img][aria-label="Not played yet"]') !== null,
      media,
    }
  })
  return {
    open: true,
    title: lines[0] === undefined ? '' : textOf(lines[0]).trim(),
    status: lines[1]?.textContent.trim() ?? '',
    pinnedBar: open.querySelector('.tg-pinned-bar') === null ? undefined : textOf(open.querySelector('.tg-pinned-bar')).trim(),
    field: document.querySelector('[role=textbox][aria-label=Message]') !== null,
    messages,
  }
}

/** Visible text of the whole page, for status lines. */
const readPageText = () => document.body.innerText

// ---------------------------------------------------------------------------

/** The networks' names as a chat's badge says them. */
export const NETWORK_NAMES = {
  telegram: 'Telegram',
  whatsapp: 'WhatsApp',
  discord: 'Discord',
  messenger: 'Messenger',
  instagram: 'Instagram',
  tiktok: 'TikTok',
  signal: 'Signal',
  googlemessages: 'Google Messages',
  googlechat: 'Google Chat',
  slack: 'Slack',
  linkedin: 'LinkedIn',
  x: 'X',
}

/** The networks that say a message was forwarded, and not whose it was. */
export const NAMES_NO_ORIGIN = ['whatsapp', 'discord', 'instagram', 'signal']

/** The networks whose groups are listed (`members`) and not counted in the
 *  chat's header: that is a chat's `profile`, which these do not have. */
export const COUNTS_NO_MEMBERS = ['instagram', 'discord']

/** The chat rows of one network, when the accounts are on several. */
const rowsOf = network => `.chat-row:has(.tg-network-badge[aria-label="${NETWORK_NAMES[network]}"])`

export class World {
  /**
   * `options`: `{ shell: 'desktop' | 'web' | 'android', profile, port,
   * host (the mock host binary), shellOptions (driver.openShell's), browser
   * (for 'web': `{ target, options }`, the browser shell in front of the
   * app that shellOptions start, bridge.mjs) }`.
   */
  constructor(options) {
    this.options = options
    this.control = new Control(options.port)
    // The network the mock poses as, and the one a second mock beside it
    // does, if a step asks for one (steps/sharing.mjs): its port is the next.
    this.pose = process.env.CRM_CHAT_MOCK_AS || 'telegram'
    this.also = undefined
    this.second = new Control(options.port + 1)
    this.mockRoot = join(options.profile, 'mock')
    this.host = new Host(options.host, this.mockRoot, options.port)
    // The world's setup (`/world/reset`'s body), changed by setup steps
    // until the shell starts.
    this.setup = {}
    // B as the steps name it: the third account when B is a stranger.
    this.b = 'b'
    // What the last action of each kind left behind.
    this.notes = {}
    this.started = false
    this.actionDone = Date.now()
  }

  async begin() {
    await rm(this.options.profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 })
    await mkdir(this.mockRoot, { recursive: true })
    await this.host.start()
    await this.control.world('reset', this.setup)
  }

  /** Changes the world's setup; only before the shell started. */
  async reset(patch) {
    if (this.started) throw new Error('the world is set up before A starts the app')
    this.setup = { ...this.setup, ...patch }
    await this.control.world('reset', this.setup)
  }

  /** The shell, started (or started again) when it is not running. */
  async ensureShell() {
    if (this.shell !== undefined && this.running) return this.shell
    await this.host.stop()
    // The app gets the mock's port and world from its environment
    // (desktop/src/mock.rs); the driver hands the app its own environment.
    process.env.CRM_CHAT_MOCK_PORT = String(this.options.port)
    process.env.CRM_CHAT_MOCK_ROOT = this.mockRoot
    process.env.CRM_CHAT_MOCK_ALSO = this.also ?? ''
    // Where "Save chat to files" goes, in place of the system's dialog
    // (desktop/src/export.rs).
    process.env.CRM_CHAT_EXPORT_FOLDER = join(this.options.profile, 'exports')
    // A folder a person picks is there.
    await mkdir(process.env.CRM_CHAT_EXPORT_FOLDER, { recursive: true })
    // A scenario may have the mock pose as another network than the run's
    // (steps/first-login.mjs); each scenario has a process of its own.
    process.env.CRM_CHAT_MOCK_AS = this.pose
    // Now and then (about one start in ten in the build sandbox) the app
    // closes WebKit's automation connection as it starts, which the driver
    // sees at once; more rarely its page never loads. The app is started
    // again: four times at most for a lost session, which costs seconds,
    // twice for a page that never loaded, which costs a minute each.
    let slow = 0
    for (let attempt = 1; ; attempt += 1) {
      try {
        if (this.shell === undefined) {
          const { shell, shellOptions, browser } = this.options
          this.shell = browser === undefined ? await openShell(shell, shellOptions) : await openBridged(browser.target, browser.options, shellOptions)
        } else {
          await this.shell.launch()
        }
        break
      } catch (error) {
        const message = String(error?.message)
        if (!/did not load/.test(message)) throw error
        if (!/automation session/.test(message)) slow += 1
        if (attempt >= 5 || slow >= 3) throw error
        console.error(`integration-test-ui: the app's page did not load; starting it again (${attempt})`)
        if (this.shell !== undefined) await this.shell.quit().catch(() => undefined)
      }
    }
    this.running = true
    this.started = true
    // The mock's port is the app's now.
    await eventually(20_000, () => this.control.up(), 'the app opens the mock control port')
    if (this.also !== undefined) await eventually(20_000, () => this.second.up(), "the app opens the second mock's control port")
    return this.shell
  }

  get page() {
    if (this.shell === undefined || !this.running) throw new Error('A has not started the app')
    return this.shell
  }

  /** A goes offline: the app quits; the host keeps the world. */
  async goOffline() {
    if (this.running) {
      await this.shell.quit()
      this.running = false
    }
    await this.host.start()
  }

  async restart() {
    await this.goOffline()
    await this.ensureShell()
  }

  async end() {
    await this.shell?.close().catch(() => undefined)
    await this.host.stop().catch(() => undefined)
  }

  // --- The mock ------------------------------------------------------------

  world(op, body = {}) {
    return this.control.world(op, body)
  }

  async peer(who, op, given = {}) {
    const body = { ...given }
    for (const key of ['text', 'newText', 'caption']) {
      // A message to look for is named by its plain text; one written has
      // the network's marks.
      if (typeof body[key] === 'string') body[key] = this.marked(body[key])
    }
    // Others act after what A has just done has left A's page: a sentence
    // says what happened, in order. Looking at their side waits for nothing.
    if (op !== 'view' && this.running) await this.calm(0)
    return this.control.peer(who === 'b' ? this.b : who, op, body)
  }

  /** B's (or another peer's) view of a chat, with its marks per message. */
  view(chat, who = 'b') {
    return this.peer(who, 'view', { chat: mockChat(chat) })
  }

  // --- The page --------------------------------------------------------------

  async rows() {
    return absent(await this.page.evaluate(readRows))
  }

  async thread() {
    return absent(await this.page.evaluate(readThread))
  }

  pageText() {
    return this.page.evaluate(readPageText)
  }

  /** The title a chat's row shows. */
  titleOf(chat) {
    switch (chat.kind) {
      case 'direct':
        return this.b === 'c' ? 'C' : 'B'
      case 'notes':
        return 'Saved Messages'
      case 'topic':
        return chat.forum
      default:
        return chat.name
    }
  }

  /** Whether a row is the first network's: B is on both, by one name. */
  ours(row) {
    return this.also === undefined || row.network === NETWORK_NAMES[this.pose]
  }

  async row(chat) {
    const title = this.titleOf(chat)
    return (await this.rows()).find(row => row.title === title && this.ours(row))
  }

  /** Waits for the chat list (no login page): as long as a page may take to start. */
  async chatList(bound = 30_000) {
    await eventually(
      bound,
      async () => {
        await this.leaveArchive()
        return (await this.rows()).length > 0
      },
      'the chat list shows',
    )
  }

  /** The open chat's title, or undefined. */
  async openTitle() {
    const thread = await this.thread()
    return thread.open ? thread.title : undefined
  }

  /** Opens `chat` (scrolled to its newest message) unless it is open. */
  async open(chat) {
    const title = chat.kind === 'topic' ? chat.name : this.titleOf(chat)
    if ((await this.openTitle()) === title) return
    if ((await this.openTitle()) !== undefined) await this.back()
    if (chat.kind === 'topic') {
      await this.open({ kind: 'group', name: chat.forum })
      // The topic's row in the forum's topic list (the chat list's row
      // names the newest message's topic too).
      await this.page.getByRole('button', { name: `Topic ${chat.name}`, exact: true }).first().click()
    } else if (chat.kind === 'notes' && (await this.row(chat)) === undefined) {
      // Unused notes have no row; the menu's Saved messages opens them.
      await this.page.getByRole('button', { name: 'Menu', exact: true }).click()
      await this.choose('Saved messages')
    } else {
      const at = await this.rowIndex(chat)
      await this.clickRow(chat)
      // A message that comes between the press and the release moves the row
      // from under the pointer, and nothing is clicked. Only then again.
      const opened = await eventually(3_000, async () => (await this.openTitle()) === title, 'opens').then(() => true, () => false)
      if (!opened && (await this.openTitle()) === undefined && (await this.row(chat)) !== undefined && (await this.rowIndex(chat)) !== at) await this.clickRow(chat)
    }
    await eventually(DEFAULT, async () => (await this.openTitle()) === title, `${title} opens`)
    this.openChat = chat
  }

  /** Whether the Archive is open (the list of archived chats). */
  async inArchive() {
    return (await this.page.getByRole('button', { name: 'Back to chats', exact: true }).count()) > 0
  }

  /** Opens the Archive from the menu, as the page offers it. */
  async openArchive() {
    await this.back()
    if (await this.inArchive()) return
    await this.page.getByRole('button', { name: 'Menu', exact: true }).click()
    await this.choose('Archived chats')
    await eventually(DEFAULT, () => this.inArchive(), 'the Archive opens')
  }

  /** Back from the Archive to the main list. */
  async leaveArchive() {
    if (await this.inArchive()) await this.page.getByRole('button', { name: 'Back to chats', exact: true }).click()
  }

  /**
   * The index of `chat`'s row, in the main list or else in the Archive,
   * whichever lists it (the Archive opened or left to find it).
   */
  async rowIndex(chat) {
    await this.back()
    const title = this.titleOf(chat)
    const index = async () => (await this.rows()).findIndex(row => row.title === title && this.ours(row))
    if ((await index()) < 0) {
      // A page that has just started draws its list a while later on a busy
      // machine. Until a row is there, B's is not missing from the list, and
      // is not to be looked for in the Archive.
      // As long as the press on Menu would wait for the page to start.
      if (!(await this.inArchive())) await eventually(30_000, async () => (await this.rows()).length > 0, 'the list has rows').catch(() => undefined)
      await this.calm(1000)
      if ((await index()) < 0) {
        if (await this.inArchive()) await this.leaveArchive()
        else await this.openArchive()
      }
    }
    await eventually(DEFAULT, async () => (await index()) >= 0, `the row of ${title} shows`)
    return index()
  }

  /**
   * Clicks the chat's row, found by its title when clicked: rows move (a
   * chat with a new message goes to the top), so the row at an index read
   * a moment before may be another chat's by then.
   */
  async clickRow(chat) {
    await (await this.rowAt(chat)).click()
  }

  /** A chat's row, once it shows, found by its title at each use: a message that comes meanwhile moves it. */
  async rowAt(chat) {
    await this.rowIndex(chat)
    const title = this.titleOf(chat).replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
    const titled = this.page.locator('.min-w-0.flex-1 > :first-child > :first-child').filter({ hasText: new RegExp(`^${title}$`, 'u') })
    const row = this.also === undefined ? '.chat-row' : rowsOf(this.pose)
    return this.page.locator(row).filter({ has: titled }).first()
  }

  /** Opens the chat with B on the second network. */
  async openAlso() {
    await this.back()
    const titled = this.page.locator('.min-w-0.flex-1 > :first-child > :first-child').filter({ hasText: /^B$/u })
    await this.page.locator(rowsOf(this.also)).filter({ has: titled }).first().click()
    await eventually(DEFAULT, async () => (await this.openTitle()) === 'B', 'B opens on the other network')
  }

  /**
   * Waits until what was just done to the page is over and shown: the
   * Commands the app issued for it, and the next frames. A page built
   * without the inspector cannot say, and gets `ms`.
   */
  async calm(ms) {
    this.inspected ??= await this.page.inspected()
    if (!this.inspected) return delay(ms)
    const deadline = Date.now() + 3_000
    while ((await this.page.pending()).length > 0 && Date.now() < deadline) await delay(50)
    await this.page.evaluate(
      () =>
        new Promise(resolve => {
          setTimeout(resolve, 500)
          requestAnimationFrame(() => requestAnimationFrame(resolve))
        }),
    )
  }

  /** Back to the chat list. */
  async back() {
    // On a phone the profile covers the chat and its Back button.
    const profile = this.page.getByRole('button', { name: 'Close profile', exact: true })
    if ((await profile.count()) > 0 && (await this.page.evaluate(() => innerWidth < 768))) {
      await profile.click()
      await this.calm(300)
    }
    for (let tries = 0; tries < 4 && (await this.openTitle()) !== undefined; tries += 1) {
      const back = this.page.getByRole('button', { name: 'Back', exact: true })
      if ((await back.count()) > 0 && (await back.first().isVisible())) {
        // A chat that was left or deleted closes by itself meanwhile.
        await back.first().click({ timeout: 2_000 }).catch(error => {
          if (!/no element matches/.test(error.message)) throw error
        })
      } else if (await this.page.evaluate(() => {
        const hidden = document.querySelector('.tg-open-chat header button[aria-label="Back"]')
        hidden?.click()
        return hidden !== null
      })) {
        // A wide window keeps the open chat beside the list and hides its
        // Back (shown on a narrow one); Esc never closes the chat. Going back
        // to the list is that same Back, pressed where it is hidden.
      } else {
        await this.page.press('Escape')
      }
      await this.calm(300)
    }
    // The list as it is without a search, which outlives a message found.
    const search = this.page.getByRole('searchbox', { name: 'Search chats' })
    if ((await search.count()) > 0 && (await search.inputValue()) !== '') await search.fill('')
    this.openChat = undefined
  }

  /** A scenario's text with its markers (`**bold**`) as the network's own: `*bold*` on WhatsApp. */
  marked(text) {
    return this.pose === 'whatsapp' ? text.replace(/\*\*(.+?)\*\*/gu, '*$1*').replace(/__(.+?)__/gu, '_$1_').replace(/~~(.+?)~~/gu, '~$1~') : text
  }

  /** The message field of the open chat. */
  field() {
    return this.page.getByRole('textbox', { name: 'Message' })
  }

  /** Types `text` in the open chat's field and sends it with Send. */
  async type(text) {
    await this.field().fill(text)
  }

  async send(text) {
    await this.type(this.marked(text))
    await this.page.getByRole('button', { name: 'Send', exact: true }).click()
    this.actionDone = Date.now()
  }

  /** The newest message of the open chat whose text is `text`. */
  async bubble(text) {
    const thread = await this.thread()
    return [...thread.messages].reverse().find(m => m.text === text || m.all.startsWith(text))
  }

  /** A locator for the newest bubble with this message id. */
  bubbleLocator(id) {
    if (id === null || id === undefined) throw new Error('a message still on its way has no bubble to act on')
    return this.page.locator(`.tg-message[data-message-id="${id}"]`)
  }

  /**
   * Opens a message's context menu (a right click on its bubble), and waits
   * until Telegram has said what the message allows: until then the menu
   * shows a guess, and the entries move when the answer comes, so a click
   * aimed at Delete could land on Details.
   */
  async messageMenu(id) {
    await this.bubbleLocator(id).locator('.tg-bubble, .tg-bare').first().rightClick()
    const settled = this.page.locator('[role=menu][aria-label="Message menu"][aria-busy=false]')
    await eventually(DEFAULT, async () => (await settled.count()) > 0, "the message menu says what the message allows")
  }

  /** Picks `name` from the open menu. */
  /**
   * An entry of an open menu by its name: the page marks some entries
   * menuitem (the message menu), some menuitemradio, and others are plain
   * buttons inside role=menu (the main menu, the chat menu).
   */
  entry(name, within = this.page.locator('[role=menu]')) {
    const by = role => within.getByRole(role, { name, exact: true })
    return by('menuitem').or(by('button')).or(by('menuitemradio')).or(by('menuitemcheckbox')).first()
  }

  async choose(name) {
    await this.entry(name).click()
  }

  /** The chat menu (the header's ⋮) of the open chat. */
  async chatMenu() {
    await this.page.getByRole('button', { name: 'Chat menu', exact: true }).click()
  }

  /** A chat row's context menu. */
  async rowMenu(chat) {
    await (await this.rowAt(chat)).rightClick()
  }

  /** The notifications the shell shows (desktop/src/mock.rs). */
  shownNotices() {
    return this.page.evaluate(() => globalThis.__TAURI_INTERNALS__.invoke('test_shown_notices'))
  }
}
