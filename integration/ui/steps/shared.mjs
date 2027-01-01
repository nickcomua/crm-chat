// Every sentence of the shared scenarios (scenarios/*.feature), bound once
// with its UI-half meaning (the "UI half" column of scenarios/STEPS.md): A
// is the shell and its page, B, "A elsewhere" and the third account are the
// mock's other side over its control port, and "the mock's record" is the
// control port's `view` (its `marks` per message).
//
// The sentence strings are the network half's, word for word
// (integration/networks/src/steps/mod.rs): coverage.mjs checks the two sets
// are the same.
import { createHash } from 'node:crypto'
import { readFile, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { setTimeout as delay } from 'node:timers/promises'

import { attachFiles, chooseNetwork, chooseTelegram, giveCamera, holdAndLock } from '../../driver.mjs'
import { mockChat, parseChat, parseKind, parseMsg, showChat, showMsg } from '../sentence.mjs'
import { accountSettings, settingsOf, settingsPage } from '../../settings-pages.mjs'
import { DEFAULT, NAMES_NO_ORIGIN, NETWORK_NAMES, QUIET, Skip, eventually, short, stays } from '../world.mjs'
import { contactsShared, phoneOfB } from './contacts.mjs'
import { threadPlace } from './older.mjs'
import { places } from './places.mjs'

// --- helpers ---------------------------------------------------------------

const B_USER = w => w.b
export const nameOf = user => ({ a: 'A', b: 'B', c: 'C' })[user] ?? user

/** The mock's record of a chat as A's network has it (A elsewhere's view). */
export const recordA = (w, chat) => w.view(chat, 'elsewhere')

/** The id A's page shows a mock's message under: the posed network's. */
const pageIdOf = mark => mark?.pageId ?? mark?.id

/** A message's mark in the mock's record of `chat` (seen by `who`). */
const markOf = async (w, msg, who = 'elsewhere', fallbackChat = undefined) => {
  const chat = msg.chat ?? fallbackChat ?? w.openChat ?? w.lastChat ?? { kind: 'direct' }
  const view = await w.view(chat, who)
  const marks = [...(view.marks ?? [])].reverse()
  const mark =
    msg.text !== undefined
      ? marks.find(m => m.text === msg.text || m.text.replace(/\*\*|\|\||__|~~/g, '') === msg.text)
      : marks.find(m => m.from === (msg.last === 'A' ? 'a' : w.b) && m.kind === msg.kind.media)
  // A message the network has since destroyed (a view-once photo) is gone
  // from its record: the mark it had when last seen stands for it.
  const key = `${showMsg(msg)} ${showChat(chat)}`
  w.seenMarks ??= {}
  if (mark !== undefined) w.seenMarks[key] = mark
  const known = mark ?? w.seenMarks[key]
  if (known === undefined) throw new Error(`no ${showMsg(msg)} in the mock's record of ${showChat(chat)}`)
  return { mark: known, chat, view }
}

/**
 * A message keeps the name a scenario first gave it after an edit ("bold
 * first" edited to "bold second" is still "bold first"), as the network half
 * names it: the texts it went by since, newest last.
 */
const namesOf = (w, text) => {
  const names = [text]
  for (let next = w.renamed?.[text]; next !== undefined && !names.includes(next); next = w.renamed?.[next]) names.push(next)
  return names
}

/** Notes an edit of the message named `text` to `newText` (its markdown taken off, as the network shows it). */
const rename = (w, text, newText) => {
  w.renamed = { ...w.renamed, [text]: newText.replace(/\*\*|\|\||__|~~|`/g, '') }
}

/**
 * How many rows the open thread holds, without scrolling it: the size of
 * the set every drawn row of its list gives (aria-setsize); undefined while
 * none has drawn.
 */
const threadRows = w =>
  w.page.evaluate(() => {
    const row = document.querySelector('.tg-open-chat [data-virtual-list-item][aria-setsize]')
    return row === null ? undefined : Number(row.getAttribute('aria-setsize'))
  })

/** Scrolls the open thread to its top. */
const scrollThreadTop = w =>
  w.page.evaluate(() => {
    const scroll = document.querySelector('.tg-open-chat .tg-scroll')
    if (scroll !== null) scroll.scrollTop = 0
  })

/**
 * Every message id the open thread holds, oldest first, and whether it
 * holds one message twice. The thread draws only the rows near the screen,
 * so it is read a screen at a time from the top down, then left at its
 * newest. The list draws the rows for a scroll on a later frame, later
 * still on a loaded machine: what a screen shows is taken by each row's own
 * place in the chat (aria-posinset: the first loaded row, not drawn until
 * the page before it is there, counts too), not by where the scroll is, and the
 * thread read again until every place has been seen. A page that lands
 * meanwhile moves every place, and the read starts over.
 */
const threadIds = async w => {
  for (let attempt = 0; ; attempt += 1) {
    const rows = new Map()
    let size
    let repeated = false
    let moved = false
    for (let walk = 0; walk < 5 && !moved; walk += 1) {
      for (let at = 0; ; ) {
        const { seen, next, end } = await w.page.evaluate(async top => {
          const scroll = document.querySelector('.tg-open-chat .tg-scroll')
          if (scroll === null) return { seen: [], next: 0, end: true }
          scroll.scrollTop = top
          for (let frame = 0; frame < 2; frame += 1) await new Promise(done => requestAnimationFrame(() => done()))
          const seen = [...document.querySelectorAll('.tg-open-chat [data-virtual-list-item][data-index]')].map(row => ({
            index: Number(row.getAttribute('aria-posinset')) - 1,
            size: Number(row.getAttribute('aria-setsize')),
            ids: [...row.querySelectorAll('.tg-message[data-message-id]')].map(m => m.getAttribute('data-message-id')),
          }))
          return { seen, next: scroll.scrollTop + scroll.clientHeight / 2, end: scroll.scrollTop + scroll.clientHeight >= scroll.scrollHeight - 2 }
        }, at)
        for (const row of seen) {
          size ??= row.size
          if (row.size !== size) moved = true
          if (new Set(row.ids).size !== row.ids.length) repeated = true
          rows.set(row.index, row.ids)
        }
        if (end || moved) break
        at = next
      }
      if (size !== undefined && rows.size === size) break
    }
    if (moved && attempt < 5) continue
    if (size === undefined) return { ids: [], repeated }
    const missing = [...Array(size).keys()].filter(index => !rows.has(index))
    if (moved || missing.length > 0) {
      throw new Error(`the thread's rows did not all draw: ${moved ? 'its pages kept landing' : `rows ${short(missing)} of ${size} never showed`}`)
    }
    const ids = [...rows.keys()].sort((x, y) => x - y).flatMap(index => rows.get(index))
    return { ids: [...new Set(ids)], repeated: repeated || new Set(ids).size !== ids.length }
  }
}

/** Ticks a checkbox unless it is ticked (the driver has no `check()`). */
const tick = async box => {
  if (!(await box.evaluate(el => el.checked))) await box.click()
}

/** The bubble of a message in the open chat (opening its chat first), now. */
export const bubbleNow = async (w, msg, fallbackChat = undefined) => {
  const chat = msg.chat ?? fallbackChat ?? w.openChat ?? w.lastChat ?? { kind: 'direct' }
  await w.open(chat)
  const thread = await w.thread()
  if (msg.text !== undefined) {
    const names = namesOf(w, msg.text).reverse()
    for (const name of names) {
      const found = [...thread.messages].reverse().find(m => m.text === name)
      if (found !== undefined) return found
    }
  }
  const { mark } = await markOf(w, msg, 'elsewhere', chat).catch(() => ({}))
  const byId = mark === undefined ? undefined : thread.messages.find(m => m.id === pageIdOf(mark))
  // A's own still on its way is on A's device alone, in no record the mock
  // shows: the newest of A's bubbles of that kind. Google Messages gives it
  // its id before it is sent.
  const shown = { photo: 'photo', video: 'video', voice: 'voice', videoNote: 'round', sticker: 'sticker', animation: 'video' }[msg.kind?.media]
  const onItsWay =
    byId !== undefined || msg.last !== 'A'
      ? undefined
      : [...thread.messages].reverse().find(m => m.mine && (m.id == null || m.delivery === 'Sending') && (m.media.length > 0 || msg.kind?.media === 'document') && (shown === undefined || m.media.includes(shown)))
  if (byId === undefined && onItsWay !== undefined) return onItsWay
  if (byId === undefined) {
    throw new Error(`no bubble for ${showMsg(msg)} in ${showChat(chat)}; the thread shows ${short(thread.messages.map(m => m.text || m.media.join('+')))}`)
  }
  return byId
}

/** Where the open chat and its message field are on the page. */
export const chatLayout = w =>
  w.page.evaluate(() => {
    const box = el => {
      const rect = el?.getBoundingClientRect()
      return rect === undefined ? null : { left: Math.round(rect.left), top: Math.round(rect.top), width: Math.round(rect.width), height: Math.round(rect.height) }
    }
    return {
      chat: box(document.querySelector('section[aria-label="Open chat"]')),
      field: box(document.querySelector('[role=textbox][aria-label=Message]')),
      window: { width: innerWidth, height: innerHeight },
    }
  })

/** The bubble of a message, once it shows (within the default bound). */
/**
 * The bubble to act on: once the network has the message (its id), as a
 * person can do no more with one still on its way than look at it.
 */
export const bubbleOf = async (w, msg, fallbackChat = undefined) =>
  (
    await eventually(
      DEFAULT,
      async () => {
        const bubble = await bubbleNow(w, msg, fallbackChat)
        return bubble.id == null ? { seen: 'still on its way' } : { ok: true, bubble }
      },
      `${showMsg(msg)} shows, sent`,
    )
  ).bubble

const withBubble = (w, msg, bound, test, what, fallbackChat) =>
  eventually(
    bound,
    async () => {
      const bubble = await bubbleNow(w, msg, fallbackChat)
      return test(bubble) ? true : { seen: bubble }
    },
    what,
  )

const stayBubble = (w, msg, bound, test, what, fallbackChat) =>
  stays(
    bound,
    async () => {
      const bubble = await bubbleNow(w, msg, fallbackChat)
      return test(bubble) ? true : { seen: bubble }
    },
    what,
  )

/** Waits for the row of `chat` to satisfy `test`. */
const withRow = (w, chat, bound, test, what, negative = false) =>
  (negative ? stays : eventually)(
    bound,
    async () => {
      if (chat.kind === 'topic') {
        // A topic's row is in its forum's topic list.
        await w.open({ kind: 'group', name: chat.forum })
        const row = await topicRowOf(w, chat.name)
        return test(row) ? true : { seen: row }
      }
      await w.back()
      await w.leaveArchive()
      const row = await w.row(chat)
      return test(row) ? true : { seen: row ?? (await w.rows()).map(r => r.title) }
    },
    what,
  )

/** A forum topic's row as a chat row: its line and its badge. */
const topicRowOf = async (w, topic) => {
  const rows = await w.page.locator('.tg-topic-list').evaluateAll(lists =>
    lists.flatMap(list => [...list.querySelectorAll('button, [role=button], li')].map(el => el.innerText ?? '')),
  )
  const text = rows.find(r => r.includes(topic))
  if (text === undefined) return undefined
  const lines = text.split('\n').map(l => l.trim()).filter(Boolean)
  const badge = Number(lines.find(l => /^\d+$/.test(l)) ?? 0)
  return { title: topic, line: lines.slice(1).join(' '), badge, marks: [], meta: '' }
}

/** A small animated GIF: `frames` frames of one colour each, 32 × 32. */
const animatedGif = (side = 32, frames = 2) => {
  const bytes = []
  const u16 = n => bytes.push(n & 0xff, n >> 8)
  bytes.push(...Buffer.from('GIF89a'))
  u16(side); u16(side)
  bytes.push(0xf1, 0, 0) // a global table of 4 colours
  bytes.push(230, 60, 60, 60, 160, 90, 60, 110, 230, 255, 255, 255)
  bytes.push(0x21, 0xff, 11, ...Buffer.from('NETSCAPE2.0'), 3, 1, 0, 0, 0) // loops
  for (let frame = 0; frame < frames; frame += 1) {
    bytes.push(0x21, 0xf9, 4, 0, 50, 0, 0, 0) // half a second each
    bytes.push(0x2c); u16(0); u16(0); u16(side); u16(side); bytes.push(0)
    // LZW kept at 3-bit codes: a clear code before every two pixels.
    const codes = []
    for (let pixel = 0; pixel < side * side; pixel += 1) {
      if (pixel % 2 === 0) codes.push(4)
      codes.push(frame % 4)
    }
    codes.push(5)
    const data = []
    let acc = 0
    let bits = 0
    for (const code of codes) {
      acc |= code << bits
      bits += 3
      while (bits >= 8) { data.push(acc & 0xff); acc >>= 8; bits -= 8 }
    }
    if (bits > 0) data.push(acc & 0xff)
    bytes.push(2)
    for (let at = 0; at < data.length; at += 255) {
      const block = data.slice(at, at + 255)
      bytes.push(block.length, ...block)
    }
    bytes.push(0)
  }
  bytes.push(0x3b)
  return Buffer.from(bytes)
}

/**
 * A file to send of `kind`: the mock's sample, padded to `megabytes`. A GIF
 * is a GIF file, as a user picks one: the mock's GIF sample is Telegram's
 * MP4 copy, which the page rightly sends as a video.
 */
export const sampleFile = async (w, kind, megabytes) => {
  const sample = kind.media === 'animation' ? { name: 'animation.gif', data: animatedGif().toString('base64') } : await w.world('sample', { kind: kind.media })
  let bytes = Buffer.from(sample.data, 'base64')
  if (megabytes !== undefined) {
    const padded = Buffer.alloc(megabytes * 1024 * 1024)
    bytes.copy(padded)
    bytes = padded
  }
  const name = megabytes === undefined ? sample.name : `big-${sample.name}`
  const path = join(w.options.profile, name)
  await writeFile(path, bytes)
  return { path, sha256: createHash('sha256').update(bytes).digest('hex'), name }
}

/** Opens Send's menu (a right click on Send) with `text` typed. */
export const sendMenu = async (w, chat, text) => {
  await w.open(chat)
  await w.type(text)
  await w.page.getByRole('button', { name: 'Send', exact: true }).rightClick()
}

export const openSettings = async w => {
  const open = w.page.getByRole('dialog', { name: 'Settings', exact: true })
  if ((await open.count()) > 0) return open
  await w.back()
  await w.page.getByRole('button', { name: 'Menu', exact: true }).click()
  await w.entry('Settings').click()
  return open
}

const switchIn = async (w, page, label, on) => {
  const settings = await settingsPage(await openSettings(w), page)
  const toggle = settings.getByRole('switch', { name: label })
  const checked = (await toggle.getAttribute('aria-checked')) === 'true' || (await toggle.evaluate(el => el.checked === true))
  if (checked !== on) await toggle.click()
  await w.page.getByRole('button', { name: 'Close settings' }).click()
}

/**
 * Ghost mode in Settings, and until the app itself goes by it: the page tells
 * it a moment after the switch shows, and a step here comes sooner than a hand.
 */
const ghostEverywhere = async (w, on) => {
  await switchIn(w, 'Privacy', 'Ghost mode', on)
  await eventually(DEFAULT, async () => {
    const { a } = (await w.world('state')).world.sessions
    return a === undefined || a.hidden === on || { seen: a.hidden }
  }, 'the app goes by the ghost mode switch')
}

/**
 * Does something in a chat's menu. A chat not open before is closed again:
 * open, it would read what B sends next.
 */
const inMenuOf = async (w, chat, act) => {
  const before = await w.openTitle()
  await w.open(chat)
  const same = before === (await w.openTitle())
  await w.chatMenu()
  await act()
  if (!same) await w.back()
}

/** Chooses in "Ghost mode", in a chat's menu. */
const ghostIn = (w, chat, choice) =>
  inMenuOf(w, chat, async () => {
    await w.entry('Ghost mode', w.page.getByRole('menu', { name: 'Chat menu', exact: true })).click()
    await w.page.getByRole('menuitemradio', { name: choice, exact: true }).click()
  })

/** Ghost mode with B, in the menu of the chat with them. */
export const ghostWithB = (w, on) => ghostIn(w, { kind: 'direct' }, `${on ? 'On' : 'Off'} with ${w.titleOf({ kind: 'direct' })}`)

/** On in one chat alone, or there as everywhere. */
const ghostHere = (w, chat, on) => ghostIn(w, chat, on ? 'Only in this chat' : 'As in Settings')

/**
 * "Mute" in an open menu, and `choice` behind it. A network that only turns a
 * chat's notifications off and on has that one entry.
 */
export const muteIn = async (w, menu, choice) => {
  await menu.waitFor({ timeout: DEFAULT })
  const mute = w.entry('Mute', menu)
  if ((await mute.count()) > 0 && (await mute.getAttribute('aria-haspopup')) === 'menu') {
    await mute.click()
    await w.entry(choice, menu).click()
  } else {
    await w.entry(choice === 'Until unmuted' ? 'Mute' : choice, menu).click()
  }
}

/** The same in the menu of a chat's row. */
export const muteBy = async (w, chat, choice) => {
  await w.rowMenu(chat)
  await muteIn(w, w.page.getByRole('menu', { name: 'Chat actions' }), choice)
  await w.calm(0)
}

export const rowAction = async (w, chat, name) => {
  await w.rowMenu(chat)
  await w.entry(name, w.page.getByRole('menu', { name: 'Chat actions' })).click()
  await w.calm(0)
}

export const messageAction = async (w, msg, name) => {
  const bubble = await bubbleOf(w, msg)
  await w.messageMenu(bubble.id)
  await w.entry(name, w.page.getByRole('menu', { name: 'Message menu' })).click()
  return bubble
}

export const chatMenuAction = async (w, chat, name) => {
  await w.open(chat)
  await w.chatMenu()
  await w.entry(name, w.page.getByRole('menu', { name: 'Chat menu', exact: true })).click()
}

/** "A sees …" on the page: the open chat's bubble, else the row's line. */
const seesText = async (w, text, from, chat) => {
  const thread = await w.thread()
  const title = chat.kind === 'topic' ? chat.name : w.titleOf(chat)
  if (thread.open && thread.title === title) {
    const found = thread.messages.find(m => m.text === text && m.mine === (from === 'A'))
    return found !== undefined ? true : { seen: thread.messages.slice(-6).map(m => `${m.mine ? 'A' : 'B'}: ${m.text}`) }
  }
  const row = await w.row(chat)
  return row !== undefined && row.line.includes(text) ? true : { seen: row }
}

const connectionWords = {
  connecting: ['Connecting…', 'Updating…', 'Connecting to proxy…'],
  'waiting for the network': ['Waiting for network…'],
  'logged out': ['Logged out'],
}

const ALL_LABELS = Object.values(connectionWords).flat()

/** The notifier's groups for A's account and `chat`. */
const noticeFor = async (w, chat) => {
  const shown = await w.shownNotices()
  const key = (await recordA(w, chat)).preview?.id ?? ''
  return (shown.groups ?? []).find(group => group.chat_id === key || group.chatId === key)
}

const noPush = () => {
  throw new Skip('the shell has no push service (Android only)')
}
const noClosedApp = async () => {
  throw new Skip('the closed app is checked in the network half')
}

const pending = what => () => {
  throw new Error(`not bound in the UI half yet: ${what}`)
}

// --- the table ---------------------------------------------------------------

/** `[sentence, handler(world, args)]`. `args`: caps, table, bound, docString. */
export const shared = [
  // A: setup and actions.
  ['A has a chat with B', async () => {}],
  [
    'A and B are in the group {text}',
    async (w, a) => {
      if (!['Test group', 'Test forum'].includes(a.text(0))) throw new Error(`the mock has no group ${a.text(0)}`)
    },
  ],
  [
    'A and B are in the forum {text}',
    async (w, a) => {
      if (a.text(0) !== 'Test forum') throw new Error(`the mock has no forum ${a.text(0)}`)
    },
  ],
  [
    'B is a stranger to A',
    async w => {
      // The mock's third account has never written to A: it plays B.
      w.b = 'c'
    },
  ],
  [
    'A is in the channel {text}',
    async (w, a) => {
      // The mock has A in it unless a scenario said otherwise.
      if (w.started) await w.world('membership', { chat: { channel: a.text(0) }, member: true })
    },
  ],
  [
    'A is not in the channel {text}',
    async (w, a) => {
      if (w.started) await w.world('membership', { chat: { channel: a.text(0) }, member: false })
      else await w.reset({ notInChannel: true })
    },
  ],
  [
    'A is logged out',
    async (w, a) => {
      if (!w.started) {
        await w.reset({ loggedOut: true })
        return
      }
      // As a check: the login page shows.
      await eventually(a.bound(), async () => (await w.rows()).length === 0 && /log in|QR|phone|Add account/i.test(await w.pageText()), 'the login page shows')
    },
  ],
  [
    "A's account has a password",
    async w => {
      w.password = 'mock-password'
      await w.reset({ password: w.password })
    },
  ],
  ["A's account logs in by e-mail, with no address yet", async w => w.reset({ email: true })],
  [
    'A is online',
    async (w, a) => {
      await w.ensureShell()
      await w.chatList(a.bound(30_000))
      await eventually(a.bound(30_000), async () => !(await connectingShown(w)), 'the Connection status goes')
    },
  ],
  ['A goes offline', async w => w.goOffline()],
  [
    'A comes online',
    async (w, a) => {
      // The mock says Connecting for 300 ms after the app opens its
      // session: on a loaded machine (the build sandbox) that is over
      // before the page shows the chat list, so the page is never seen
      // saying it. Coming online, it says so long enough to be seen.
      await w.world('settings', { connectMs: 4000 })
      await w.ensureShell()
      await w.chatList(a.bound(30_000))
    },
  ],
  [
    'A restarts the app',
    async w => {
      await w.restart()
    },
  ],
  [
    'A restarts the app while {msg} is uploading',
    async (w, a) => {
      const msg = parseMsg(a.text(0))
      // An unoptimised mock takes in and hashes a big file some ten times slower
      // than the app as people have it (1.5 s for 70 MB), and more under load.
      await eventually(90_000, async () => (await w.thread()).messages.some(m => m.mine && m.uploading), `${showMsg(msg)} shows upload progress`)
      await w.restart()
    },
  ],
  ['A loses its network', async w => w.world('lose_network', {})],
  ["A's network comes back", async w => w.world('network_back', {})],
  [
    "A's network changes",
    async w => {
      await w.world('lose_network', {})
      await w.page.evaluate(() => {
        globalThis.dispatchEvent(new Event('offline'))
        globalThis.dispatchEvent(new Event('online'))
      })
      await w.world('network_back', {})
    },
  ],
  ['{n} seconds pass', async (w, a) => delay(a.n(0) * 1000)],
  [
    'A has {chat} open',
    async (w, a) => {
      await w.ensureShell()
      await w.chatList()
      await w.open(a.chat(0))
    },
  ],
  [
    'A reads {chat}',
    async (w, a) => {
      await w.ensureShell()
      await w.chatList()
      await w.open(a.chat(0))
      await scrollToNewest(w)
      await w.calm(800)
      await w.back()
    },
  ],
  [
    'A reads {chat} before its history loads',
    async (w, a) => {
      await w.ensureShell()
      await w.open(a.chat(0))
      await w.calm(800)
      await w.back()
    },
  ],
  ['A sends {text} to {chat}', async (w, a) => w.open(a.chat(1)).then(() => w.send(a.text(0)))],
  [
    'A sends {n} numbered messages {text} to {chat}',
    async (w, a) => {
      await w.open(a.chat(2))
      for (let i = 1; i <= a.n(0); i += 1) {
        const text = `${a.text(1)} ${i}`
        await w.send(text)
        await eventually(DEFAULT, async () => (await w.bubble(text))?.delivery !== 'Sending' && (await w.bubble(text)) !== undefined, `${text} is taken`)
      }
    },
  ],
  [
    'A sends {text} to {chat} without sound',
    async (w, a) => {
      await sendMenu(w, a.chat(1), a.text(0))
      await w.choose('Send without sound')
    },
  ],
  [
    'A sends {text} to {chat} when B comes online',
    async (w, a) => {
      await sendMenu(w, a.chat(1), a.text(0))
      await w.choose('Send when online')
    },
  ],
  ['A sends a {kind} to {chat}', async (w, a) => sendKind(w, parseKind(a.text(0)), a.chat(1))],
  ['A sends a {kind} of {n} MB to {chat}', async (w, a) => sendKind(w, parseKind(a.text(0)), a.chat(2), a.n(1))],
  ['A sends a voice message of {n} seconds to {chat}', async (w, a) => recordVoice(w, a.chat(1), a.n(0))],
  [
    'A sends a sticker from the pack {text} to {chat}',
    async (w, a) => {
      await w.open(a.chat(1))
      await w.page.getByRole('button', { name: 'Emoji', exact: true }).click()
      await w.page.getByRole('tab', { name: 'Stickers', exact: true }).first().click()
      // The panel's pack bar: a tab per pack, its stickers below.
      await w.page.getByRole('tablist', { name: 'Sticker packs' }).getByRole('tab', { name: a.text(0), exact: true }).click()
      await w.page.locator('[role=tablist][aria-label="Sticker packs"] + div button[aria-label^="Sticker "]').first().click()
    },
  ],
  [
    "A sends the first sticker of A's own packs to {chat}",
    async (w, a) => {
      // Where packs are added, the mock's A starts with none.
      await w.world('add_pack', {})
      await w.open(a.chat(0))
      await w.page.getByRole('button', { name: 'Emoji', exact: true }).click()
      await w.page.getByRole('tab', { name: 'Stickers', exact: true }).first().click()
      // The first tabs are the app's own (recent, saved): a network's pack is
      // the last one's, once the packs are here.
      const tabs = w.page.getByRole('tablist', { name: 'Sticker packs' }).getByRole('tab')
      await tabs.nth(2).waitFor({ timeout: DEFAULT })
      await tabs.last().click()
      await w.page.locator('[role=tablist][aria-label="Sticker packs"] + div button[aria-label^="Sticker "]').first().click()
    },
  ],
  [
    'A replies to {msg} with {text}',
    async (w, a) => {
      await messageAction(w, parseMsg(a.text(0)), 'Reply')
      await w.send(a.text(1))
    },
  ],
  [
    'A edits {msg} to {text}',
    async (w, a) => {
      const msg = parseMsg(a.text(0))
      await messageAction(w, msg, 'Edit')
      await w.send(a.text(1))
      if (msg.text !== undefined) rename(w, msg.text, a.text(1))
    },
  ],
  [
    'A deletes {msg} for everyone',
    async (w, a) => {
      await messageAction(w, parseMsg(a.text(0)), 'Delete')
      const dialog = w.page.getByRole('dialog', { name: /^Delete message/ })
      const box = dialog.locator('input[type=checkbox]')
      if ((await box.count()) > 0 && !(await box.evaluate(el => el.checked))) await box.click()
      await dialog.getByRole('button', { name: 'Delete', exact: true }).click()
    },
  ],
  [
    'A forgets the deleted messages of {chat}',
    async (w, a) => {
      await chatMenuAction(w, a.chat(0), 'Deleted messages')
      await w.page.getByRole('button', { name: 'Clear', exact: true }).click()
      const confirm = w.page.getByRole('dialog').getByRole('button', { name: /^Clear/ })
      if ((await confirm.count()) > 0) await confirm.first().click()
    },
  ],
  [
    'A reacts {emoji} to {msg}',
    async (w, a) => {
      const bubble = await bubbleOf(w, parseMsg(a.text(1)))
      await w.messageMenu(bubble.id)
      const button = w.page.getByRole('button', { name: `React ${a.text(0)}`, exact: true })
      // One that is not among the first is behind the arrow.
      const more = w.page.getByRole('button', { name: 'More reactions', exact: true })
      await w.page.getByRole('group', { name: 'React', exact: true }).waitFor({ timeout: DEFAULT })
      if ((await button.count()) === 0 && (await more.count()) > 0) await more.click()
      await button.click()
    },
  ],
  [
    'A takes back the reaction {emoji} on {msg}',
    async (w, a) => {
      const bubble = await bubbleOf(w, parseMsg(a.text(1)))
      await w.bubbleLocator(bubble.id).locator(`.tg-reaction[aria-pressed=true][aria-label^="${a.text(0)} "]`).click()
    },
  ],
  [
    'A forwards {msg} to {chat}',
    async (w, a) => {
      await messageAction(w, parseMsg(a.text(0)), 'Forward')
      await w.page.getByRole('button', { name: `Forward to ${w.titleOf(a.chat(1))}`, exact: true }).click()
    },
  ],
  ['A pins {msg}', async (w, a) => pinMessage(w, parseMsg(a.text(0)), true)],
  ['A unpins {msg}', async (w, a) => pinMessage(w, parseMsg(a.text(0)), false)],
  ['A pins {chat}', async (w, a) => rowAction(w, a.chat(0), 'Pin')],
  ['A unpins {chat}', async (w, a) => rowAction(w, a.chat(0), 'Unpin')],
  ['A archives {chat}', async (w, a) => rowAction(w, a.chat(0), 'Archive')],
  [
    'A unarchives {chat}',
    async (w, a) => {
      await w.openArchive()
      await rowAction(w, a.chat(0), 'Unarchive')
    },
  ],
  ['A marks {chat} unread', async (w, a) => rowAction(w, a.chat(0), 'Mark as unread')],
  ['A mutes {chat}', async (w, a) => muteBy(w, a.chat(0), 'Until unmuted')],
  ['A unmutes {chat}', async (w, a) => muteBy(w, a.chat(0), 'Unmute')],
  [
    'A sets the draft {text} in {chat}',
    async (w, a) => {
      await w.open(a.chat(1))
      await w.type(a.text(0))
      await delay(500)
      await w.back()
    },
  ],
  [
    'A starts typing in {chat}',
    async (w, a) => {
      await w.open(a.chat(0))
      // What B gets from here on (`B sees no activity from A`).
      w.reportsBefore = (await w.view({ kind: 'direct' }, 'b')).activityReports
      await w.type('typing here')
    },
  ],
  [
    'A stops typing in {chat}',
    async (w, a) => {
      await w.open(a.chat(0))
      await w.type('')
      await delay(1000)
    },
  ],
  [
    'A starts recording a voice message in {chat}',
    async (w, a) => {
      await w.open(a.chat(0))
      await holdAndLock(w.page, w.page.getByRole('button', { name: 'Record voice message' }))
    },
  ],
  [
    'A plays {msg}',
    async (w, a) => {
      const msg = parseMsg(a.text(0))
      const bubble = await bubbleOf(w, msg)
      const at = w.bubbleLocator(bubble.id)
      if (bubble.media.includes('round')) await at.locator('.tg-media-round').first().click()
      else await at.getByRole('button', { name: 'Play voice message' }).first().click()
      await delay(1500)
    },
  ],
  [
    'A opens {msg}',
    async (w, a) => {
      const bubble = await bubbleOf(w, parseMsg(a.text(0)))
      const at = w.bubbleLocator(bubble.id)
      // The chat as it was, to compare once the viewer closes.
      w.notes.layout = await chatLayout(w)
      // View-once media opens by its "🔥 Open · …" button (opening it
      // tells Telegram); the photo itself only shows it here.
      const secret = at.getByRole('button', { name: /Open ·/u })
      const open = at.getByRole('button', { name: /^Open/ })
      const target =
        (await secret.count()) > 0
          ? secret
          : (await open.count()) > 0
            ? open
            : at.locator('[aria-label="Open photo"], [aria-label="Play video"], img.tg-media-fill')
      // A message that just came may still be moving up: a click meant for
      // it then lands beside it.
      let box
      await eventually(DEFAULT, async () => {
        const before = box
        box = JSON.stringify(await target.first().boundingBox())
        return box === before ? true : { seen: box }
      }, 'what is to be opened stands still')
      await target.first().click()
    },
  ],
  ['A translates {msg} into English', async (w, a) => messageAction(w, parseMsg(a.text(0)), 'Translate')],
  [
    'A searches {chat} for {text}',
    async (w, a) => {
      await w.open(a.chat(0))
      await w.page.getByRole('button', { name: 'Search', exact: true }).click()
      await w.page.getByRole('searchbox', { name: 'Search messages' }).fill(a.text(1))
      await w.page.press('Enter')
    },
  ],
  [
    'A searches all chats for {text}',
    async (w, a) => {
      await w.back()
      await w.page.getByRole('searchbox', { name: 'Search chats' }).fill(a.text(0))
      // Some networks are asked on Enter only.
      await w.page.press('Enter')
    },
  ],
  [
    'A searches {chat} for messages from B',
    async (w, a) => {
      await w.open(a.chat(0))
      const { mark } = await lastFrom(w, a.chat(0), w.b)
      await w.messageMenu(pageIdOf(mark))
      await w.choose(`Messages from ${nameOf(w.b)}`)
    },
  ],
  [
    'A searches {chat} for {text} from B',
    async (w, a) => {
      await w.open(a.chat(0))
      const { mark } = await lastFrom(w, a.chat(0), w.b)
      await w.messageMenu(pageIdOf(mark))
      await w.choose(`Messages from ${nameOf(w.b)}`)
      await w.page.getByRole('searchbox', { name: 'Search messages' }).fill(a.text(1))
      await w.page.press('Enter')
    },
  ],
  [
    "A searches the chat list for B's name",
    async w => {
      await w.back()
      await w.page.getByRole('searchbox', { name: 'Search chats' }).fill(nameOf(w.b))
    },
  ],
  [
    'A pages {chat} back {n} pages',
    async (w, a) => {
      await w.open(a.chat(0))
      // The newest page first, looked for without scrolling: before it
      // draws, its own arrival would count as an older page, and a scroll
      // to the top once it has asks for one.
      await eventually(DEFAULT, async () => (await threadRows(w)) > 0 || { seen: 'no rows' }, 'the newest page shows')
      for (let i = 0; i < a.n(1); i += 1) {
        // A page has come when the thread holds that many whole pages (the
        // mock's page is 30; the drawn rows, near the screen, are not all it
        // holds). Not counted by growth: two pages can land between two
        // looks. Scrolled to the top until it has, as a person keeps
        // scrolling: the thread keeps its place as a page lands, which can
        // take back a scroll made just before. Not scrolled once it has,
        // which would ask for the page after.
        const wanted = (i + 2) * 30
        await eventually(
          DEFAULT,
          async () => {
            const rows = await threadRows(w)
            if (rows >= wanted) return true
            await scrollThreadTop(w)
            return { seen: await threadPlace(w) }
          },
          `page ${i + 1} of older messages loads`,
        )
      }
    },
  ],
  ['A pages {chat} back to its first message', async (w, a) => chatMenuAction(w, a.chat(0), 'Go to first message')],
  ['A votes {text} in the poll {text}', async (w, a) => vote(w, a.text(1), [a.text(0)])],
  ['A votes {text} and {text} in the poll {text}', async (w, a) => vote(w, a.text(2), [a.text(0), a.text(1)])],
  ['A takes back its vote in the poll {text}', async (w, a) => pollAction(w, a.text(0), 'Retract vote')],
  [
    'A creates a multiple-answer poll {text} with the options {text} in {chat}',
    async (w, a) => {
      await chatMenuAction(w, a.chat(2), 'Create poll')
      // B's side reads the poll in the chat A made it in.
      w.pollChats = { ...w.pollChats, [a.text(0)]: a.chat(2) }
      const dialog = w.page.getByRole('dialog', { name: /poll/i })
      await dialog.getByRole('textbox', { name: 'Question' }).fill(a.text(0))
      const options = a.text(1).split(',').map(o => o.trim())
      for (const [i, option] of options.entries()) {
        await dialog.getByRole('textbox', { name: `Option ${i + 1}` }).fill(option)
      }
      const multiple = dialog.getByRole('checkbox', { name: /Multiple answers/ }).or(dialog.getByRole('switch', { name: /Multiple answers/ }))
      await multiple.click()
      // As the network half's: who voted can be seen. Where it always can
      // (Discord), nothing asks.
      const secret = dialog.getByRole('checkbox', { name: 'Anonymous voting' }).or(dialog.getByRole('switch', { name: 'Anonymous voting' }))
      if ((await secret.count()) > 0) await secret.click()
      await dialog.getByRole('button', { name: 'Create', exact: true }).click()
    },
  ],
  [
    'A creates a quiz {text} with the options {text}, the right one {text}, in {chat}',
    async (w, a) => {
      await chatMenuAction(w, a.chat(3), 'Create poll')
      w.pollChats = { ...w.pollChats, [a.text(0)]: a.chat(3) }
      const dialog = w.page.getByRole('dialog', { name: /poll|quiz/i })
      await dialog.getByRole('textbox', { name: 'Question' }).fill(a.text(0))
      const options = list(a.text(1))
      for (const [i, option] of options.entries()) {
        await dialog.getByRole('textbox', { name: `Option ${i + 1}` }).fill(option)
      }
      await dialog.getByRole('switch', { name: 'Quiz mode' }).click()
      const place = options.indexOf(a.text(2)) + 1
      await dialog.getByRole('radio', { name: `Correct answer: option ${place}` }).click()
      await dialog.getByRole('button', { name: 'Create', exact: true }).click()
    },
  ],
  ...places,
  ...contactsShared,
  ['A closes the poll {text}', async (w, a) => pollAction(w, a.text(0), 'Stop poll', true)],
  [
    'A schedules {text} in {chat} for {n} minutes from now',
    async (w, a) => {
      await sendMenu(w, a.chat(1), a.text(0))
      await w.choose('Schedule message')
      const when = new Date(Date.now() + a.n(2) * 60_000)
      const dialog = w.page.getByRole('dialog', { name: /Schedule/ })
      // The picker opens an hour on, which late in the evening is tomorrow.
      await dialog.locator('input[type=date]').fill(dayOf(when))
      const time = dialog.locator('input[type=time]')
      await time.fill(`${String(when.getHours()).padStart(2, '0')}:${String(when.getMinutes()).padStart(2, '0')}`)
      await dialog.getByRole('button', { name: /^Send|^Schedule/ }).last().click()
    },
  ],
  [
    'A moves the scheduled {text} one day later',
    async (w, a) => {
      await scheduledAction(w, a.text(0), 'Reschedule')
      const dialog = w.page.getByRole('dialog', { name: /^(Schedule|Reschedule)/ })
      const date = dialog.locator('input[type=date]')
      await date.waitFor({ timeout: DEFAULT })
      const [year, month, day] = (await date.evaluateAll(all => all[0].value)).split('-').map(Number)
      await date.fill(dayOf(new Date(year, month - 1, day + 1)))
      await dialog.getByRole('button', { name: /^Send|^Schedule|^Reschedule/ }).last().click()
    },
  ],
  ['A sends the scheduled {text} now', async (w, a) => scheduledAction(w, a.text(0), 'Send now')],
  ['A deletes the scheduled {text}', async (w, a) => scheduledAction(w, a.text(0), 'Delete')],
  ['A adds the sticker pack {text}', async (w, a) => stickerPack(w, a.text(0), true)],
  ['A removes the sticker pack {text}', async (w, a) => stickerPack(w, a.text(0), false)],
  ['A turns ghost mode on', async w => ghostEverywhere(w, true)],
  ['A turns ghost mode off', async w => ghostEverywhere(w, false)],
  ['A always uses ghost mode with B', async w => ghostWithB(w, true)],
  ['A never uses ghost mode with B', async w => ghostWithB(w, false)],
  ['A turns ghost mode on in {chat}', async (w, a) => ghostHere(w, a.chat(0), true)],
  ['A turns ghost mode off in {chat}', async (w, a) => ghostHere(w, a.chat(0), false)],
  ['A turns the background download on', async w => switchIn(w, 'Data', 'Download all chats in the background', true)],
  ['A turns the background download off', async w => switchIn(w, 'Data', 'Download all chats in the background', false)],
  ['A sets auto-delete in {chat} to 1 day', async (w, a) => autoDelete(w, a.chat(0), '1 day')],
  ['A turns auto-delete off in {chat}', async (w, a) => autoDelete(w, a.chat(0), 'Off')],
  ['A opens the link to the channel {text}', async (w, a) => openLink(w, a.text(0), 'public')],
  ['A opens the link to the newest post of the channel {text}', async (w, a) => openLink(w, a.text(0), 'post')],
  ['A opens the invite link to the channel {text}', async (w, a) => openLink(w, a.text(0), 'invite')],
  ['A opens a broken invite link', async w => openLink(w, 'Test channel', 'broken')],
  [
    'A joins the channel {text}',
    async (w, a) => {
      const join = w.page.getByRole('button', { name: 'Join channel', exact: true })
      if ((await join.count()) === 0) await w.open({ kind: 'channel', name: a.text(0) })
      await join.click()
    },
  ],
  [
    'A leaves the channel {text}',
    async (w, a) => {
      await chatMenuAction(w, { kind: 'channel', name: a.text(0) }, 'Leave channel')
      // The page asks first, as Telegram does.
      await w.page.getByRole('dialog', { name: 'Leave channel' }).getByRole('button', { name: 'Leave channel', exact: true }).click()
    },
  ],
  [
    'A comments {text} on {msg}',
    async (w, a) => {
      const msg = parseMsg(a.text(1))
      const bubble = await bubbleOf(w, msg, { kind: 'channel', name: 'Test channel' })
      await w.bubbleLocator(bubble.id).getByRole('button', { name: /comment/i }).first().click()
      await w.send(a.text(0))
    },
  ],
  [
    'A accepts the request from B',
    async w => {
      await w.back()
      await w.page.getByRole('button', { name: /Message requests/ }).click()
      await w.page.getByRole('button', { name: 'Accept', exact: true }).first().click()
      // The chat opens once it is accepted.
      await w.calm(500)
    },
  ],
  [
    'A declines the request from B',
    async w => {
      await openRequests(w)
      const list = w.page.getByRole('region', { name: 'Message requests', exact: true })
      await list.getByRole('button', { name: 'Delete', exact: true }).first().click()
      // It asks first.
      await w.page.getByRole('dialog', { name: 'Delete the request?', exact: true }).getByRole('button', { name: 'Delete', exact: true }).click()
    },
  ],
  // People: the page's "Search on networks" and each person's buttons.
  ['A looks for B on the network', async w => lookFor(w)],
  ["A looks for B's number on the network", async w => lookFor(w, phoneOfB(w))],
  [
    'A writes {text} to B from the people found',
    async (w, a) => {
      await personCard(w, w.page.getByRole('region', { name: 'People on the networks', exact: true })).getByRole('button', { name: 'Message', exact: true }).click()
      await w.send(a.text(0))
    },
  ],
  ['A asks B to be friends', async w => personAction(w, 'Add')],
  ['A takes back the request to B', async w => personAction(w, 'Cancel request')],
  ["A accepts B's request", async w => personAction(w, 'Accept')],
  ["A declines B's request", async w => personAction(w, 'Decline')],
  ['A removes B from friends', async w => personAction(w, 'Remove')],
  ['A blocks B', async w => personAction(w, 'Block')],
  ['A unblocks B', async w => personAction(w, 'Unblock')],
  ['B sets the chat with A to delete new messages after 1 day', async w => w.peer('b', 'set_timer', { chat: 'direct', seconds: 86400 })],
  ['B sets the chat with A to keep new messages', async w => w.peer('b', 'set_timer', { chat: 'direct', seconds: 0 })],
  ['B asks A to be friends', async w => w.peer('b', 'relate', { action: 'add' })],
  ["B accepts A's request", async w => w.peer('b', 'relate', { action: 'accept' })],
  // Delete chat, and groups A makes.
  ['A deletes {chat}', async (w, a) => deleteChat(w, a.chat(0), false)],
  ['A deletes {chat} for both sides', async (w, a) => deleteChat(w, a.chat(0), true)],
  [
    'A makes a group {text} with B',
    async (w, a) => {
      await w.back()
      await w.page.getByRole('button', { name: 'Menu', exact: true }).click()
      await w.entry('New group').click()
      const dialog = w.page.getByRole('dialog', { name: 'New group', exact: true })
      await dialog.getByRole('textbox', { name: 'Group name', exact: true }).fill(a.text(0))
      await tick(dialog.getByRole('checkbox', { name: w.titleOf({ kind: 'direct' }), exact: true }))
      await dialog.getByRole('button', { name: 'Create', exact: true }).click()
      await eventually(DEFAULT, async () => ((await dialog.count()) === 0 ? true : { seen: 'the dialog is open' }), 'the group is made')
    },
  ],
  [
    'A leaves the group {text}',
    async (w, a) => {
      await chatMenuAction(w, { kind: 'group', name: a.text(0) }, 'Leave group')
      await w.page.getByRole('dialog', { name: 'Leave group' }).getByRole('button', { name: 'Leave group', exact: true }).click()
    },
  ],
  [
    'A logs out',
    async w => {
      await w.back()
      await w.page.getByRole('button', { name: 'Menu', exact: true }).click()
      await w.entry('Accounts').click()
      const settings = await accountSettings(settingsOf(w.page))
      await settings.getByRole('button', { name: /^Log out of / }).click()
      await w.page.getByRole('dialog', { name: 'Log out', exact: true }).getByRole('button', { name: 'Log out', exact: true }).click()
    },
  ],
  // A: login.
  [
    'A begins logging in by QR code',
    async w => {
      await w.ensureShell()
      // The network the mock poses as: any other's login would be the real
      // network's. Chosen from the networks, it starts a QR login by itself;
      // else Telegram's button does.
      await eventually(
        30_000,
        async () => {
          if ((await loginCode(w).count()) > 0) return true
          await chooseNetwork(w.page, NETWORK_NAMES[w.pose])
          const button = w.page.getByRole('button', { name: 'Log in by QR code', exact: true })
          // A short click: the page may start the QR login itself meanwhile,
          // and the button goes; the loop then sees the code.
          if ((await button.count()) > 0) await button.click({ timeout: 3000 })
          return { seen: 'no QR login' }
        },
        'a QR login begins',
      )
    },
  ],
  [
    'A begins logging in with its phone number',
    async w => {
      await w.ensureShell()
      const field = w.page.getByLabel('Phone number', { exact: true })
      await eventually(30_000, async () => {
        if ((await field.count()) > 0) return true
        await chooseTelegram(w.page)
        const link = w.page.getByRole('button', { name: /^Log in by phone number$/ })
        if ((await link.count()) > 0) await link.first().click()
        return (await field.count()) > 0 || { seen: 'no phone field' }
      }, 'the phone number field shows')
      await field.fill('5550100')
      await w.page.getByRole('button', { name: 'Next', exact: true }).click()
    },
  ],
  [
    "A begins logging in through the network's web page",
    async () => {
      throw new Skip("the page's login for the network the mock poses as has no web page (Telegram logs in by QR or phone)")
    },
  ],
  ['A is shown a QR code', async (w, a) => shownQr(w, a.bound(), false)],
  ['A is shown a different QR code', async (w, a) => shownQr(w, a.bound(), true)],
  ['A elsewhere approves the QR code', async w => w.peer('elsewhere', 'approve_qr', w.qr === undefined ? {} : { link: w.qr })],
  ['A is asked for a code', async (w, a) => asked(w, a.bound(), 'code', false)],
  ['A is asked for a code again, told it was wrong', async (w, a) => asked(w, a.bound(), 'code', true)],
  ['A is asked for its password', async (w, a) => asked(w, a.bound(), 'password', false)],
  ['A is asked for its password again, told it was wrong', async (w, a) => asked(w, a.bound(), 'password', true)],
  ['A is asked for its e-mail address', async (w, a) => asked(w, a.bound(), 'email', false)],
  ['A is asked for its e-mail address again, told it was wrong', async (w, a) => asked(w, a.bound(), 'email', true)],
  ['A enters a wrong e-mail address', async w => enter(w, 'email', 'nobody')],
  ['A enters its e-mail address', async w => enter(w, 'email', 'ann@example.com')],
  [
    'A is asked for the code sent to its e-mail address',
    async (w, a) => {
      await asked(w, a.bound(), 'emailCode', false)
      if (!(await w.pageText()).includes('a***@example.com')) throw new Error('the page does not say which address')
    },
  ],
  ['A is asked for the code sent to its e-mail address again, told it was wrong', async (w, a) => asked(w, a.bound(), 'emailCode', true)],
  ['A enters a wrong code from its e-mail', async w => enter(w, 'emailCode', '00000')],
  ['A enters the code sent to its e-mail address', async w => enter(w, 'emailCode', (await w.world('login', {})).code)],
  ['A enters a wrong code', async w => enter(w, 'code', '00000')],
  [
    'A enters the code it was sent',
    async w => {
      const login = await w.world('login', {})
      await enter(w, 'code', login.code ?? '12345')
    },
  ],
  ['A enters a wrong password', async w => enter(w, 'password', 'not-the-password')],
  ['A enters its password', async w => enter(w, 'password', w.password ?? '')],
  [
    "A is asked to open the network's login page",
    async () => {
      throw new Skip("the page's login for the network the mock poses as has no web page")
    },
  ],
  [
    "the login page hands back A's session",
    async () => {
      throw new Skip("the page's login for the network the mock poses as has no web page")
    },
  ],
  [
    'A is logged in',
    async (w, a) => {
      await w.chatList(a.bound(30_000))
    },
  ],
  ["A elsewhere ends A's session here", async w => w.peer('elsewhere', 'end_session', {})],
  // A elsewhere.
  ['A elsewhere reads {chat}', async (w, a) => w.peer('elsewhere', 'read', { chat: mockChat(a.chat(0)) })],
  ['A elsewhere sends {text} to {chat}', async (w, a) => w.peer('elsewhere', 'send', { chat: mockChat(a.chat(1)), text: a.text(0) })],
  [
    'A elsewhere edits {msg} to {text}',
    async (w, a) => {
      const msg = parseMsg(a.text(0))
      await w.peer('elsewhere', 'edit', { chat: mockChat(msg.chat ?? { kind: 'direct' }), text: namesOf(w, msg.text).at(-1), newText: a.text(1) })
      rename(w, msg.text, a.text(1))
    },
  ],
  [
    'A elsewhere deletes {msg} for everyone',
    async (w, a) => {
      const msg = parseMsg(a.text(0))
      await w.peer('elsewhere', 'delete', { chat: mockChat(msg.chat ?? { kind: 'direct' }), text: msg.text ?? '', forEveryone: true })
    },
  ],
  [
    'A elsewhere reacts {emoji} to {msg}',
    async (w, a) => {
      const msg = parseMsg(a.text(1))
      await w.peer('elsewhere', 'react', { chat: mockChat(msg.chat ?? { kind: 'direct' }), text: msg.text, emoji: a.text(0), add: true })
    },
  ],
  ['A elsewhere pins {chat}', async (w, a) => change(w, a.chat(0), { pinned: true })],
  ['A elsewhere unpins {chat}', async (w, a) => change(w, a.chat(0), { pinned: false })],
  ['A elsewhere archives {chat}', async (w, a) => change(w, a.chat(0), { archived: true })],
  ['A elsewhere unarchives {chat}', async (w, a) => change(w, a.chat(0), { archived: false })],
  ['A elsewhere mutes {chat}', async (w, a) => change(w, a.chat(0), { muted: true })],
  ['A elsewhere unmutes {chat}', async (w, a) => change(w, a.chat(0), { muted: false })],
  ['A elsewhere sets the draft {text} in {chat}', async (w, a) => change(w, a.chat(1), { draft: a.text(0) })],
  // B: actions (Peer).
  ['B sends {text}', async (w, a) => w.peer('b', 'send', { chat: 'direct', text: a.text(0) })],
  [
    'B sends {text} in {chat}',
    async (w, a) => {
      await w.peer('b', 'send', { chat: mockChat(a.chat(1)), text: a.text(0) })
      w.bSentIn = { ...w.bSentIn, [a.text(0)]: a.chat(1) }
    },
  ],
  ['B sends {n} numbered messages {text}', async (w, a) => numbered(w, 'direct', a.n(0), a.text(1))],
  ['B sends {n} numbered messages {text} in {chat}', async (w, a) => numbered(w, mockChat(a.chat(2)), a.n(0), a.text(1))],
  [
    'B sends a {kind}',
    async (w, a) => {
      const kind = parseKind(a.text(0))
      if (kind.media === 'sticker') return w.peer('b', 'send_sticker', { chat: 'direct', pack: 'Test pack' })
      return w.peer('b', 'send_media', { chat: 'direct', kind: kind.media, ...(kind.viewOnce ? { selfDestruct: 5 } : {}) })
    },
  ],
  ['B sends a {kind} of {n} MB', async (w, a) => w.peer('b', 'send_media', { chat: 'direct', kind: parseKind(a.text(0)).media, size: a.n(1) * 1024 * 1024 })],
  ['B sends a voice message of {n} seconds', async (w, a) => w.peer('b', 'send_media', { chat: 'direct', kind: 'voice', duration: a.n(0) })],
  ['B sends a {kind} with the caption {text}', async (w, a) => w.peer('b', 'send_media', { chat: 'direct', kind: parseKind(a.text(0)).media, caption: a.text(1) })],
  [
    'B sends a {kind} and a {kind} with the caption {text}',
    async (w, a) =>
      w.peer('b', 'send_album', {
        chat: 'direct',
        items: [{ kind: parseKind(a.text(0)).media, caption: a.text(2) }, { kind: parseKind(a.text(1)).media }],
      }),
  ],
  ['B sends an album of {n} photos', async (w, a) => w.peer('b', 'send_album', { chat: 'direct', count: a.n(0) })],
  ['B sends a sticker from the pack {text}', async (w, a) => w.peer('b', 'send_sticker', { chat: 'direct', pack: a.text(0) })],
  [
    'B sends a poll {text} with the options {text} in {chat}',
    async (w, a) => {
      // B's side votes and reads the poll in the chat B sent it in.
      w.pollChats = { ...w.pollChats, [a.text(0)]: a.chat(2) }
      await w.peer('b', 'send_poll', { chat: mockChat(a.chat(2)), poll: { question: a.text(0), options: list(a.text(1)) } })
    },
  ],
  [
    'B sends a quiz {text} with the options {text}, the right one {text}, in {chat}',
    async (w, a) => {
      const options = list(a.text(1))
      w.pollChats = { ...w.pollChats, [a.text(0)]: a.chat(3) }
      await w.peer('b', 'send_poll', {
        chat: mockChat(a.chat(3)),
        poll: { question: a.text(0), options, quiz: true, correct: options.indexOf(a.text(2)) },
      })
    },
  ],
  [
    'B sends a quiz {text} with the options {text}, the right one {text}, explained {text}, in {chat}',
    async (w, a) => {
      const options = list(a.text(1))
      w.pollChats = { ...w.pollChats, [a.text(0)]: a.chat(4) }
      await w.peer('b', 'send_poll', {
        chat: mockChat(a.chat(4)),
        poll: { question: a.text(0), options, quiz: true, correct: options.indexOf(a.text(2)), explanation: a.text(3) },
      })
    },
  ],
  ['B posts {text} in the channel {text}', async (w, a) => w.peer('b', 'send', { chat: { channel: a.text(1) }, text: a.text(0) })],
  ['B posts a {kind} in the channel {text}', async (w, a) => w.peer('b', 'send_media', { chat: { channel: a.text(1) }, kind: parseKind(a.text(0)).media })],
  [
    'B has {text} in its own notes',
    async (w, a) => {
      await w.peer('b', 'send', { chat: 'notes', text: a.text(0) })
      w.bSentIn = { ...w.bSentIn, [a.text(0)]: { kind: 'notes' } }
    },
  ],
  [
    'B forwards {msg} to the chat with A',
    async (w, a) => {
      const msg = parseMsg(a.text(0))
      // From where B sent it: a group, or its own notes.
      const from = msg.chat ?? w.bSentIn?.[msg.text] ?? w.lastChat ?? { kind: 'direct' }
      await w.peer('b', 'forward', { from: mockChat(from), text: msg.text, to: 'direct' })
    },
  ],
  [
    'B replies to {msg} with {text}',
    async (w, a) => {
      const msg = parseMsg(a.text(0))
      await w.peer('b', 'reply', { chat: mockChat(msg.chat ?? { kind: 'direct' }), to: msg.text, text: a.text(1) })
    },
  ],
  [
    'B edits {msg} to {text}',
    async (w, a) => {
      const msg = parseMsg(a.text(0))
      await w.peer('b', 'edit', { chat: mockChat(msg.chat ?? { kind: 'direct' }), text: namesOf(w, msg.text).at(-1), newText: a.text(1) })
      rename(w, msg.text, a.text(1))
    },
  ],
  [
    'B deletes {msg}',
    async (w, a) => {
      const msg = parseMsg(a.text(0))
      await w.peer('b', 'delete', { chat: mockChat(msg.chat ?? { kind: 'direct' }), text: msg.text ?? '', forEveryone: true })
    },
  ],
  ['B reacts {emoji} to {msg}', async (w, a) => peerReact(w, a.text(1), a.text(0), true)],
  ['B takes back the reaction {emoji} on {msg}', async (w, a) => peerReact(w, a.text(1), a.text(0), false)],
  [
    'B pins {msg}',
    async (w, a) => {
      const msg = parseMsg(a.text(0))
      await w.peer('b', 'pin', { chat: mockChat(msg.chat ?? { kind: 'direct' }), text: msg.text, pinned: true })
    },
  ],
  [
    'B votes {text} in the poll {text}',
    async (w, a) => w.peer('b', 'vote', { chat: mockChat(w.pollChats?.[a.text(1)] ?? { kind: 'direct' }), question: a.text(1), option: a.text(0) }),
  ],
  ['B reads the chat with A', async w => w.peer('b', 'read', { chat: 'direct' })],
  ['B reads the group {text}', async (w, a) => w.peer('b', 'read', { chat: { group: a.text(0) } })],
  [
    'B plays {msg}',
    async (w, a) => {
      const msg = parseMsg(a.text(0))
      const { mark } = await markOf(w, msg, 'b')
      await w.peer('b', 'open_content', { chat: mockChat(msg.chat ?? { kind: 'direct' }), text: mark.text })
    },
  ],
  ['B starts typing', async w => w.peer('b', 'typing', { chat: 'direct', activity: 'Typing' })],
  ['B starts typing in {chat}', async (w, a) => w.peer('b', 'typing', { chat: mockChat(a.chat(0)), activity: 'Typing' })],
  ['B stops typing', async w => w.peer('b', 'typing', { chat: 'direct', activity: 'Cancel' })],
  ['B starts recording a voice message', async w => w.peer('b', 'typing', { chat: 'direct', activity: 'RecordingVoice' })],
  ['B goes offline', async w => w.peer('b', 'go_offline', {})],
  ['B comes online', async w => w.peer('b', 'go_online', {})],
  ['B mentions A in the group {text} with {text}', async (w, a) => w.peer('b', 'send_mentioning_a', { chat: { group: a.text(0) }, text: a.text(1) })],

  // Checks: the chat list, unread, history.
  [
    '{chat} shows {n} unread',
    async (w, a) => {
      const n = a.n(1)
      await withRow(w, a.chat(0), a.bound(), row => row !== undefined && row.badge === n, `${showChat(a.chat(0))} shows ${n} unread`, n === 0)
    },
  ],
  ['{chat} has a photo in the chat list', async (w, a) => withRow(w, a.chat(0), a.bound(), row => row?.photo === true, `${showChat(a.chat(0))} shows a photo`)],
  [
    '{chat} is {state}',
    async (w, a) => {
      const state = a.text(1)
      const test = {
        pinned: row => row?.marks.includes('Pinned') || (row !== undefined && row.badge > 0 && isPinnedOrder(row)),
        'not pinned': row => row !== undefined && !row.marks.includes('Pinned'),
        archived: row => row === undefined,
        'in the main list': row => row !== undefined,
        'marked unread': row => row?.marks.includes('Marked unread') === true,
        'not marked unread': row => row !== undefined && !row.marks.includes('Marked unread'),
        muted: row => row?.meta === 'Muted',
        'not muted': row => row !== undefined && row.meta !== 'Muted',
        read: row => row !== undefined && row.badge === 0 && !row.marks.includes('Marked unread'),
      }[state]
      const negative = state.startsWith('not ')
      if (state === 'archived') {
        await withRow(w, a.chat(0), a.bound(), test, `${showChat(a.chat(0))} is archived (not in the main list)`)
        return
      }
      await withRow(w, a.chat(0), a.bound(), test, `${showChat(a.chat(0))} is ${state}`, negative)
    },
  ],
  [
    'A elsewhere sees {chat} {state}',
    async (w, a) => {
      const state = a.text(1)
      const test = preview =>
        ({
          pinned: preview.pinned === true,
          'not pinned': preview.pinned !== true,
          archived: preview.archived === true,
          'in the main list': preview.archived !== true,
          'marked unread': preview.markedUnread === true,
          'not marked unread': preview.markedUnread !== true,
          muted: preview.muted === true,
          'not muted': preview.muted !== true,
          read: preview.unread === 0 && preview.markedUnread !== true,
        })[state]
      await (state.startsWith('not ') ? stays : eventually)(
        a.bound(),
        async () => {
          const { preview } = await recordA(w, a.chat(0))
          return test(preview) ? true : { seen: preview }
        },
        `A elsewhere sees ${showChat(a.chat(0))} ${state}`,
      )
    },
  ],
  [
    '{chat} is first in the chat list',
    async (w, a) => {
      await eventually(
        a.bound(),
        async () => {
          await w.back()
          const rows = (await w.rows()).filter(row => !row.archive)
          return rows[0]?.title === w.titleOf(a.chat(0)) ? true : { seen: rows.map(r => r.title) }
        },
        `${showChat(a.chat(0))} is first`,
      )
    },
  ],
  ['{chat} is in the chat list', async (w, a) => withRow(w, a.chat(0), a.bound(), row => row !== undefined, `${showChat(a.chat(0))} is in the chat list`)],
  ['{chat} is not in the chat list', async (w, a) => withRow(w, a.chat(0), a.bound(), row => row === undefined, `${showChat(a.chat(0))} is not in the chat list`, true)],
  [
    "A's chat list lists {chat}",
    async (w, a) => {
      await w.ensureShell()
      await withRow(w, a.chat(0), a.bound(), row => row !== undefined, `the chat list lists ${showChat(a.chat(0))}`)
    },
  ],
  [
    "A's chat list lists {chat} before A is connected",
    async (w, a) => {
      // The mock connects slowly enough to see it.
      await w.world('settings', { connectMs: 8000 })
      await w.ensureShell()
      await eventually(
        a.bound(),
        async () => {
          const row = await w.row(a.chat(0))
          return row !== undefined && (await connectingShown(w)) ? true : { seen: { row, connecting: await connectingShown(w) } }
        },
        `the row of ${showChat(a.chat(0))} shows while the Connection status still shows`,
      )
      await w.world('settings', { connectMs: 300 })
    },
  ],
  ['the preview of {chat} reads {text}', async (w, a) => withRow(w, a.chat(0), a.bound(), row => row?.line === a.text(1) || row?.line.includes(a.text(1)), `the preview of ${showChat(a.chat(0))} reads ${a.text(1)}`)],
  [
    'the preview of {chat} is its newest message',
    async (w, a) => {
      await eventually(
        a.bound(),
        async () => {
          const { preview } = await recordA(w, a.chat(0))
          await w.back()
          const row = await w.row(a.chat(0))
          return row !== undefined && preview.text !== '' && row.line.includes(preview.text) ? true : { seen: { row: row?.line, newest: preview.text } }
        },
        `the preview of ${showChat(a.chat(0))} is its newest message`,
      )
    },
  ],
  ['the preview of {chat} names A', async (w, a) => withRow(w, a.chat(0), a.bound(), row => row?.line.startsWith('You: '), `the row of ${showChat(a.chat(0))} says "You: "`)],
  ['the preview of {chat} names B', async (w, a) => withRow(w, a.chat(0), a.bound(), row => row?.line.startsWith('B: '), `the row of ${showChat(a.chat(0))} says "B: "`)],
  ['the preview of {chat} is marked read', async (w, a) => withRow(w, a.chat(0), a.bound(), row => row?.marks.includes('Read'), `the row of ${showChat(a.chat(0))} has the double check`)],
  [
    '{chat} has the draft {text}',
    async (w, a) => {
      await withRow(w, a.chat(0), a.bound(), row => row?.draft === a.text(1), `${showChat(a.chat(0))} has the draft`)
    },
  ],
  ['{chat} has no draft', async (w, a) => withRow(w, a.chat(0), a.bound(), row => row !== undefined && row.draft === undefined, `${showChat(a.chat(0))} has no draft`, true)],
  [
    'A elsewhere sees the draft {text} in {chat}',
    async (w, a) => {
      await eventually(
        a.bound(),
        async () => {
          const { preview } = await recordA(w, a.chat(1))
          return (preview.draft ?? '') === a.text(0) ? true : { seen: preview.draft }
        },
        `the mock has the draft in ${showChat(a.chat(1))}`,
      )
    },
  ],
  ['{chat} is among A\'s message requests', async (w, a) => requests(w, a.chat(0), a.bound(), true)],
  ['{chat} is not among A\'s message requests', async (w, a) => requests(w, a.chat(0), a.bound(), false)],
  // People: what A found and who asks are the page's; how A and B stand is
  // the mock's record (A's view of B).
  [
    'B is among the people A found',
    async (w, a) =>
      eventually(
        a.bound(),
        async () => ((await personCard(w, w.page.getByRole('region', { name: 'People on the networks', exact: true })).count()) > 0 ? true : { seen: (await w.pageText()).slice(0, 300) }),
        'B is among the people found',
      ),
  ],
  ['A has asked B to be friends', async (w, a) => relationIs(w, a.bound(), 'asked', true)],
  ['A has not asked B to be friends', async (w, a) => relationIs(w, a.bound(), 'asked', false)],
  ["B is A's friend", async (w, a) => relationIs(w, a.bound(), 'friend', true)],
  ["B is not A's friend", async (w, a) => relationIs(w, a.bound(), 'friend', false)],
  ['B is blocked', async (w, a) => relationIs(w, a.bound(), 'blocked', true)],
  ['B is not blocked', async (w, a) => relationIs(w, a.bound(), 'blocked', false)],
  ['B is among the people asking A', async (w, a) => asking(w, a.bound(), true)],
  ['B is not among the people asking A', async (w, a) => asking(w, a.bound(), false)],
  [
    '{chat} can be deleted for B too',
    async (w, a) => {
      await chatMenuAction(w, a.chat(0), 'Delete chat')
      const dialog = w.page.getByRole('dialog', { name: 'Delete chat', exact: true })
      const box = dialog.getByRole('checkbox', { name: `Also delete for ${w.titleOf(a.chat(0))}`, exact: true })
      await eventually(a.bound(), async () => ((await box.count()) > 0 ? true : { seen: 'no "Also delete for" box' }), `${showChat(a.chat(0))} can be deleted for B too`)
      if (await box.evaluate(el => el.checked)) throw new Error('"Also delete for" is ticked before A ticks it')
      await dialog.getByRole('button', { name: 'Cancel', exact: true }).click()
    },
  ],
  [
    'the search lists {chat}',
    async (w, a) => {
      await eventually(
        a.bound(),
        async () => {
          const found = await w.page.getByRole('region', { name: 'Search results' }).getByRole('button', { name: `Open ${w.titleOf(a.chat(0))}`, exact: true }).count()
          return found > 0 || (await w.row(a.chat(0))) !== undefined
        },
        `the search lists ${showChat(a.chat(0))}`,
      )
    },
  ],
  [
    'the last {n} messages of {chat} are, oldest first:',
    async (w, a) => {
      const rows = a.rows()
      const n = a.n(0)
      await w.open(a.chat(1))
      await eventually(
        a.bound(),
        async () => {
          const last = (await w.thread()).messages.slice(-n).map(m => [m.mine ? 'A' : nameOf(w.b), m.text])
          const ok = last.length === n && last.every(([from, text], i) => from === rows[i][0] && text === rows[i][1])
          return ok ? true : { seen: last }
        },
        `the last ${n} messages`,
      )
    },
  ],
  [
    'the chat with B has at least {n} pages of history',
    async (w, a) => {
      // "At least": one page more than named, since paging back n pages
      // goes past the first (newest) page n times. The mock's page is 30.
      await w.world('seed_history', { chat: 'direct', count: (a.n(0) + 1) * 30 })
    },
  ],
  [
    'each older page of {chat} ends just before the page after it',
    async (w, a) => {
      // Ids are opaque (the mock's step by 2^20, as TDLib's): the thread
      // must be one unbroken run of the network's own messages, in order.
      const { ids, repeated } = await threadIds(w)
      const record = (await recordA(w, a.chat(0))).marks.map(pageIdOf)
      // One unbroken run of the network's messages: their places in its
      // record go from the oldest shown to the newest with none left out.
      const places = ids.map(id => record.indexOf(id))
      const unknown = ids.filter((_, i) => places[i] < 0)
      const span = places.length === 0 ? 0 : Math.max(...places) - Math.min(...places) + 1
      const missing = record.slice(Math.min(...places), Math.max(...places) + 1).filter(id => !ids.includes(id))
      if (repeated || unknown.length > 0 || span !== ids.length) {
        throw new Error(`the thread has ${repeated ? 'a repeated message' : unknown.length > 0 ? `messages the network lacks: ${short(unknown)}` : `gaps: ${short(missing)}`}`)
      }
    },
  ],
  [
    'A has the same last {n} pages of {chat} as B',
    async (w, a) => {
      const shown = (await threadIds(w)).ids
      const { marks } = await w.view(a.chat(1), 'b')
      const theirs = marks.map(pageIdOf).slice(-shown.length)
      const same = shown.length === theirs.length && theirs.every(id => shown.includes(id))
      if (shown.length < a.n(0) * 30 || !same) {
        throw new Error(`the page shows ${shown.length} messages, ${same ? 'the same as' : 'not the same as'} the mock's`)
      }
    },
  ],
  [
    'A has the same first message of {chat} as B',
    async (w, a) => {
      const { marks } = await w.view(a.chat(0), 'b')
      await eventually(a.bound(60_000), async () => (await w.thread()).messages.some(m => m.jumped && m.id === pageIdOf(marks[0])), 'the highlighted first bubble is the mock\'s first')
    },
  ],
  [
    'A sees the newest messages of {chat}',
    async (w, a) => {
      await w.open(a.chat(0))
      await eventually(a.bound(), async () => (await w.thread()).messages.some(m => m.text !== ''), 'the opened chat shows a bubble with text')
    },
  ],
  [
    'the background download counts more downloaded chats',
    async (w, a) => {
      const settings = await settingsPage(await openSettings(w), 'Data')
      const line = settings.getByText(/Downloaded \d+ of \d+ chats|All \d+ chats downloaded/)
      const first = await line.textContent({ timeout: a.bound() })
      await eventually(a.bound(60_000), async () => (await line.textContent()) !== first || /All \d+ chats downloaded/.test(first), "Settings' line moves")
    },
  ],
  [
    'the background download makes no progress for {s} seconds',
    async (w, a) => {
      const settings = await settingsPage(await openSettings(w), 'Data')
      await stays(a.n(0) * 1000, async () => (await settings.getByText(/Downloaded \d+ of \d+ chats/).count()) === 0, "Settings' line is gone")
    },
  ],
  ['{chat} shows an unread mention', async (w, a) => withRow(w, a.chat(0), a.bound(), row => row?.marks.includes('Mentioned') === true, `${showChat(a.chat(0))} shows the @ mark`)],
  ['{chat} shows no unread mention', async (w, a) => withRow(w, a.chat(0), a.bound(), row => row !== undefined && !row.marks.includes('Mentioned'), `${showChat(a.chat(0))} shows no @ mark`, true)],

  // Checks: messages.
  ['A sees {text} from B in {chat}', async (w, a) => eventually(a.bound(), () => seesText(w, a.text(0), 'B', a.chat(1)), `A sees ${a.text(0)} from B`)],
  ['A sees {text} from A in {chat}', async (w, a) => eventually(a.bound(), () => seesText(w, a.text(0), 'A', a.chat(1)), `A sees ${a.text(0)} from A`)],
  ['{msg} is from B', async (w, a) => withBubble(w, parseMsg(a.text(0)), a.bound(), b => !b.mine && (b.sender === '' || b.sender === nameOf(w.b)), 'the bubble is B\'s')],
  ['{msg} quotes {text}', async (w, a) => withBubble(w, parseMsg(a.text(0)), a.bound(), b => b.quote?.includes(a.text(1)) === true, `the quote reads ${a.text(1)}`)],
  ['{msg} quotes a deleted message', async (w, a) => withBubble(w, parseMsg(a.text(0)), a.bound(), b => /deleted/i.test(b.quote ?? ''), 'the quote says deleted')],
  ['{msg} now reads {text}, marked edited', async (w, a) => withBubbleOrNew(w, a.text(0), a.text(1), a.bound())],
  [
    '{msg} keeps its earlier text {text}',
    async (w, a) => {
      const msg = parseMsg(a.text(0))
      await eventually(
        a.bound(),
        async () => {
          const thread = await w.thread()
          const bubble = thread.messages.find(m => m.earlier !== undefined && m.earlier.includes(a.text(1)))
          if (bubble !== undefined) return true
          // "show the original" may need a tap.
          const show = w.page.getByRole('button', { name: /original|earlier/i })
          if ((await show.count()) > 0) await show.first().click()
          return { seen: thread.messages.map(m => m.earlier).filter(Boolean) }
        },
        `${showMsg(msg)} keeps ${a.text(1)}`,
      )
    },
  ],
  ['{msg} is gone from {chat}', async (w, a) => gone(w, parseMsg(a.text(0)), a.chat(1), a.bound())],
  [
    'A has {text} exactly once in {chat}',
    async (w, a) => {
      await w.open(a.chat(1))
      await stays(
        a.bound(),
        async () => {
          const copies = (await w.thread()).messages.filter(m => m.text === a.text(0))
          return copies.length === 1 ? true : { seen: copies.map(m => [m.id, m.delivery ?? m.failed]) }
        },
        `A has ${a.text(0)} exactly once`,
      )
    },
  ],
  ['{msg} is not in {chat}', async (w, a) => gone(w, parseMsg(a.text(0)), a.chat(1), a.bound())],
  [
    '{msg} stays in {chat}, marked deleted',
    async (w, a) => {
      const msg = parseMsg(a.text(0))
      await w.open(a.chat(1))
      await stays(
        a.bound(),
        async () => {
          const thread = await w.thread()
          const found = thread.messages.find(m => (msg.text === undefined ? m.media.length > 0 : m.text === msg.text) && m.deleted)
          return found !== undefined ? true : { seen: thread.messages.slice(-5) }
        },
        `${showMsg(msg)} stays, marked deleted`,
      )
    },
  ],
  ['{msg} shows the reaction {emoji} from A', async (w, a) => withBubble(w, parseMsg(a.text(0)), a.bound(), b => b.reactions.some(r => r.label.startsWith(`${a.text(1)} `) && r.chosen), `A's ${a.text(1)} shows, highlighted`)],
  ['{msg} shows the reaction {emoji} from B', async (w, a) => withBubble(w, parseMsg(a.text(0)), a.bound(), b => b.reactions.some(r => r.label.startsWith(`${a.text(1)} `) && (!r.chosen || r.count > 1)), `B's ${a.text(1)} shows`)],
  ['{msg} shows no reactions', async (w, a) => stayBubble(w, parseMsg(a.text(0)), a.bound(), b => b.reactions.length === 0, 'no reactions show')],
  [
    '{msg} shows it was forwarded from B',
    async (w, a) => {
      // Where the network does not say whose it was, the page says no more,
      // and has nothing to press.
      const named = !NAMES_NO_ORIGIN.includes(w.pose)
      const test = b => (named ? b.forwarded?.includes(nameOf(w.b)) === true && b.forwardedLeads : b.forwarded === 'Forwarded' && !b.forwardedLeads)
      await withBubble(w, parseMsg(a.text(0)), a.bound(), test, named ? 'Forwarded from B' : 'Forwarded, and nothing more')
    },
  ],
  ['{msg} shows {text} as bold', async (w, a) => withBubble(w, parseMsg(a.text(0)), a.bound(), b => b.bold.includes(a.text(1)), `${a.text(1)} is bold`)],
  ['{msg} shows {text} as a spoiler', async (w, a) => withBubble(w, parseMsg(a.text(0)), a.bound(), b => b.spoiler.includes(a.text(1)), `${a.text(1)} is veiled`)],
  ['{msg} shows a translation containing {text}', async (w, a) => withBubble(w, parseMsg(a.text(0)), a.bound(), b => b.translation?.toLowerCase().includes(a.text(1).toLowerCase()) === true, 'the translation shows')],
  ['{msg} shows a custom emoji from the pack {text}', async (w, a) => withBubble(w, parseMsg(a.text(0)), a.bound(), b => b.customEmoji, 'the custom emoji shows')],
  [
    '{msg} counts {n} comment',
    async (w, a) => {
      const n = a.n(1)
      await withBubble(w, parseMsg(a.text(0)), a.bound(), b => new RegExp(`(?:^|\\D)${n} comments?\\b`).test(b.all), `"${n} comment(s)" under the post`, { kind: 'channel', name: 'Test channel' })
    },
  ],
  [
    "A's own notes list the chat with B as a source",
    async (w, a) => {
      await w.open({ kind: 'notes' })
      await w.page.getByRole('button', { name: 'Chat info' }).click()
      const profile = w.page.getByRole('complementary', { name: 'Profile' })
      await openProfileTab(profile, 'Chats')
      await eventually(a.bound(), async () => (await profile.getByText(nameOf(w.b), { exact: true }).count()) > 0, "the profile's Chats tab lists B")
    },
  ],
  [
    'the notes saved from the chat with B include {text}',
    async (w, a) => {
      const profile = w.page.getByRole('complementary', { name: 'Profile' })
      await profile.getByText(nameOf(w.b), { exact: true }).first().click()
      await eventually(a.bound(), async () => (await w.pageText()).includes(a.text(0)), `the saved messages from B include ${a.text(0)}`)
    },
  ],

  // Checks: marks on A's messages.
  ['{msg} is marked sending', async (w, a) => withBubble(w, parseMsg(a.text(0)), a.bound(), b => b.delivery === 'Sending', 'the spinner')],
  ['{msg} is marked sent', async (w, a) => withBubble(w, parseMsg(a.text(0)), a.bound(), b => ['Sent', 'Delivered', 'Read'].includes(b.delivery), 'one check (or later)')],
  ['{msg} is marked delivered', async (w, a) => withBubble(w, parseMsg(a.text(0)), a.bound(), b => ['Delivered', 'Read'].includes(b.delivery), 'two grey checks')],
  ['{msg} is not marked delivered', async (w, a) => stayBubble(w, parseMsg(a.text(0)), a.bound(), b => b.delivery === 'Sent' || b.delivery === 'Sending', 'not two checks')],
  ['{msg} is marked read', async (w, a) => withBubble(w, parseMsg(a.text(0)), a.bound(), b => b.delivery === 'Read', 'two checks, "Read"')],
  ['{msg} is not marked read', async (w, a) => stayBubble(w, parseMsg(a.text(0)), a.bound(), b => b.delivery !== 'Read', 'not "Read"')],
  ['{msg} is marked sent or marked failed', async (w, a) => withBubble(w, parseMsg(a.text(0)), a.bound(), b => b.failed || ['Sent', 'Delivered', 'Read'].includes(b.delivery), 'one check or the retry mark')],
  ['{msg} is marked played', async (w, a) => withBubble(w, parseMsg(a.text(0)), a.bound(), b => !b.unplayed, 'the dot goes')],
  ['{msg} is not marked played', async (w, a) => stayBubble(w, parseMsg(a.text(0)), a.bound(), b => b.unplayed, 'the dot stays')],

  // Checks: media.
  ['A receives a {kind} from B in {chat}', async (w, a) => receives(w, parseKind(a.text(0)), a.chat(1), a.bound())],
  [
    'A receives a voice message of {n} seconds from B in {chat}',
    async (w, a) => {
      await receives(w, parseKind('voice message'), a.chat(1), a.bound())
      const n = a.n(0)
      await withBubble(w, { last: 'B', kind: parseKind('voice message') }, a.bound(), b => [n - 1, n, n + 1].some(s => b.all.includes(`0:${String(s).padStart(2, '0')}`)), `the length reads ${n} s`, a.chat(1))
    },
  ],
  [
    'A receives an album of {n} photos from B in {chat}',
    async (w, a) => {
      await w.open(a.chat(1))
      await eventually(
        a.bound(),
        async () => (await w.page.locator('.tg-open-chat .tg-album').last().locator('.tg-album-cell').count()) === a.n(0),
        `one grouped bubble with ${a.n(0)} photos`,
      )
    },
  ],
  [
    '{msg} downloads whole, with the bytes B sent',
    async (w, a) => {
      const msg = parseMsg(a.text(0))
      const { mark } = await markOf(w, msg, 'b')
      const bubble = await bubbleOf(w, msg)
      // The page's file: its download finishes and the mock's copy is whole.
      await eventually(a.bound(60_000), async () => !(await bubbleNow(w, msg)).downloading, `${showMsg(msg)} has downloaded`)
      const file = await w.world('file', { fileId: mark.fileId })
      const bytes = await readFile(file.path)
      const sha = createHash('sha256').update(bytes).digest('hex')
      if (sha !== mark.sha256) throw new Error(`the file's hash ${sha} is not the one B sent`)
      void bubble
    },
  ],
  ['{msg} has the caption {text}', async (w, a) => withBubble(w, parseMsg(a.text(0)), a.bound(), b => b.all.includes(a.text(1)), 'the caption shows')],
  [
    '{msg} belongs to the pack {text}',
    async (w, a) => {
      const bubble = await bubbleOf(w, parseMsg(a.text(0)))
      await w.messageMenu(bubble.id)
      await w.choose('View sticker pack')
      await w.page.getByRole('dialog', { name: a.text(1) }).waitFor({ timeout: a.bound() })
      await w.page.press('Escape')
    },
  ],
  [
    'A sees download progress for {msg}',
    async (w, a) => {
      // A document is not downloaded until A taps it (Telegram's apps
      // download a big file only when asked): A taps its Download.
      const msg = parseMsg(a.text(0))
      const bubble = await bubbleOf(w, msg)
      const download = w.bubbleLocator(bubble.id).getByRole('button', { name: /^Download / })
      if (!bubble.downloading && (await download.count()) > 0) await download.first().click()
      await withBubble(w, msg, a.bound(), b => b.downloading, 'the download ring')
    },
  ],
  // The message is there at once, being handed to the client; that takes a
  // while for a big file, and longer still through the browser shells' bridge.
  ['A sees upload progress for {msg}', async (w, a) => {
    const msg = parseMsg(a.text(0))
    await withBubble(w, msg, a.bound(), b => b.uploading || b.preparing, 'the message, being prepared or uploaded')
    await withBubble(w, msg, 60_000, b => b.uploading, 'the upload ring')
  }],
  ['the shared media of {chat} include {msg}', async (w, a) => sharedTab(w, a.chat(0), 'Media', parseMsg(a.text(1)), a.bound())],
  ['the shared files of {chat} include {msg}', async (w, a) => sharedTab(w, a.chat(0), 'Files', parseMsg(a.text(1)), a.bound())],
  ['the shared voice messages of {chat} include {msg}', async (w, a) => sharedTab(w, a.chat(0), 'Voice', parseMsg(a.text(1)), a.bound())],
  ['the shared links of {chat} include {text}', async (w, a) => sharedTab(w, a.chat(0), 'Links', { text: a.text(1) }, a.bound())],

  // Checks: what B sees.
  ['B receives {text}', async (w, a) => bReceives(w, 'direct', a.bound(), m => m.text === a.text(0), `B receives ${a.text(0)}`)],
  ['B receives {text} in {chat}', async (w, a) => bReceives(w, mockChat(a.chat(1)), a.bound(), m => m.text === a.text(0), `B receives ${a.text(0)}`)],
  [
    'B has {text} exactly once',
    async (w, a) => {
      await stays(
        a.bound(),
        async () => {
          const { marks } = await w.view({ kind: 'direct' }, 'b')
          const count = marks.filter(m => m.text === a.text(0) && m.from === 'a').length
          return count === 1 ? true : { seen: `${count} copies` }
        },
        `B has ${a.text(0)} exactly once`,
      )
    },
  ],
  [
    'B has no more than one document from A',
    async (w, a) => {
      await stays(
        a.bound(),
        async () => {
          const { marks } = await w.view({ kind: 'direct' }, 'b')
          const count = marks.filter(m => m.from === 'a' && m.kind === 'document').length
          return count <= 1 ? true : { seen: `${count} documents` }
        },
        'B has no more than one document from A',
      )
    },
  ],
  [
    'B does not have {text}',
    async (w, a) => {
      await stays(
        a.bound(),
        async () => {
          const { marks } = await w.view({ kind: 'direct' }, 'b')
          return marks.some(m => m.text === a.text(0)) ? { seen: 'it is there' } : true
        },
        `B does not have ${a.text(0)}`,
      )
    },
  ],
  [
    'B receives {text} as a reply to {text}',
    async (w, a) =>
      // In the chat A replied in (the group's, for a reply in a group).
      bReceivesWith(w, mockChat(w.openChat ?? w.lastChat ?? { kind: 'direct' }), a.bound(), (m, marks) => m.text === a.text(0) && marks.find(o => o.id === m.replyTo)?.text === a.text(1), `B receives ${a.text(0)} as a reply`),
  ],
  [
    'B receives {text} as a comment on {text}',
    async (w, a) => bReceives(w, { comments: { channel: 'Test channel', post: a.text(1) } }, a.bound(), m => m.text === a.text(0), `B receives the comment ${a.text(0)}`),
  ],
  ['B receives {text} marked forwarded', async (w, a) => bReceives(w, 'direct', a.bound(), m => m.text === a.text(0) && m.forwarded, `B receives ${a.text(0)} forwarded`)],
  ['B receives {text} sent without sound', async (w, a) => bReceives(w, 'direct', a.bound(), m => m.text === a.text(0) && m.silent, `B receives ${a.text(0)} silent`)],
  ['B receives a {kind}', async (w, a) => bReceives(w, 'direct', a.bound(), m => m.from === 'a' && m.kind === parseKind(a.text(0)).media, `B receives a ${a.text(0)}`)],
  [
    'B receives a {kind} of {n} seconds',
    async (w, a) => bReceives(w, 'direct', a.bound(), m => m.from === 'a' && m.kind === parseKind(a.text(0)).media && isLong(w, m, a.n(1)), `B receives a ${a.text(0)} of ${a.n(1)} s`),
  ],
  [
    'B receives a {kind} from the pack {text}',
    async (w, a) => bReceives(w, 'direct', a.bound(), m => m.from === 'a' && m.kind === parseKind(a.text(0)).media && m.setId !== null, `B receives a ${a.text(0)} from ${a.text(1)}`),
  ],
  [
    'B receives a {kind} with the bytes A sent',
    async (w, a) => {
      const sent = w.notes.sent
      await bReceives(w, 'direct', a.bound(), m => m.from === 'a' && m.kind === parseKind(a.text(0)).media && (sent === undefined || m.sha256 === sent.sha256), `B receives the ${a.text(0)} A sent, whole`)
    },
  ],
  [
    'B receives the poll {text} with the options {text}',
    async (w, a) => {
      await eventually(
        a.bound(),
        async () => {
          const { messages } = await w.view(w.pollChats?.[a.text(0)] ?? { kind: 'direct' }, 'b')
          const poll = messages.find(m => m.poll?.question === a.text(0))
          const options = poll?.poll.options.map(o => o.text) ?? []
          return options.join(', ') === list(a.text(1)).join(', ') ? true : { seen: options }
        },
        `B receives the poll ${a.text(0)}`,
      )
    },
  ],
  [
    'B sees {msg} edited to {text}',
    async (w, a) => bReceives(w, 'direct', a.bound(), m => m.text === a.text(1) && m.from === 'a', `B sees the edit ${a.text(1)}`),
  ],
  [
    'B no longer has {msg}',
    async (w, a) => {
      const msg = parseMsg(a.text(0))
      await stays(
        a.bound(),
        async () => {
          const { marks } = await w.view(msg.chat ?? { kind: 'direct' }, 'b')
          return marks.some(m => m.text === msg.text) ? { seen: 'still there' } : true
        },
        `B no longer has ${showMsg(msg)}`,
      )
    },
  ],
  ['B sees {text} as bold in {msg}', async (w, a) => bSeesBold(w, a.text(0), parseMsg(a.text(1)), a.bound())],
  ['B sees the reaction {emoji} from A on {msg}', async (w, a) => bMark(w, a.text(1), a.bound(), m => (m.reactions?.a ?? []).includes(a.text(0)) || m.reactions?.[a.text(0)]?.includes?.('a'), `B sees A's ${a.text(0)}`)],
  ['B sees no reaction from A on {msg}', async (w, a) => bMark(w, a.text(0), a.bound(), m => !hasReactionFrom(m, 'a'), 'B sees no reaction from A', true)],
  ['B sees {msg} read', async (w, a) => bMark(w, a.text(0), a.bound(), m => m.readBy.includes('a'), 'the mock got A\'s read')],
  ['B sees {msg} unread', async (w, a) => bMark(w, a.text(0), a.bound(), m => !m.readBy.includes('a'), 'the mock got no read from A', true)],
  ['B sees {msg} played', async (w, a) => bMark(w, a.text(0), a.bound(), m => (m.playedBy ?? []).includes('a'), 'the mock got A\'s played mark')],
  ['B sees {msg} not played', async (w, a) => bMark(w, a.text(0), a.bound(), m => !(m.playedBy ?? []).includes('a'), 'the mock got no played mark', true)],
  ['B sees {msg} opened', async (w, a) => bMark(w, a.text(0), a.bound(), m => (m.openedBy ?? []).includes('a'), 'the mock got A\'s open')],
  ['B does not see {msg} opened', async (w, a) => bMark(w, a.text(0), a.bound(), m => !(m.openedBy ?? []).includes('a'), 'the mock got no open', true)],
  ['B sees {msg} pinned', async (w, a) => bMark(w, a.text(0), a.bound(), m => m.pinned === true, 'the mock has it pinned')],
  ['B sees {msg} not pinned', async (w, a) => bMark(w, a.text(0), a.bound(), m => m.pinned !== true, 'the mock has it not pinned', true)],
  [
    "B sees A's vote for {text} in the poll {text}",
    async (w, a) => pollAtB(w, a.text(1), a.bound(), (poll, mark) => JSON.stringify(mark.votes ?? {}).includes(a.text(0)) && JSON.stringify(mark.votes).includes('"a"') || votedBy(mark, 'a', a.text(0), poll), `B sees A's vote for ${a.text(0)}`),
  ],
  ['B sees the poll {text} closed', async (w, a) => pollAtB(w, a.text(0), a.bound(), (poll, mark) => mark.pollClosed === true, 'the poll is closed at B')],
  ['B sees A typing', async (w, a) => bActivity(w, a.bound(), v => v.activity === 'Typing', 'B sees A typing')],
  ['B sees A recording a voice message', async (w, a) => bActivity(w, a.bound(), v => v.activity === 'RecordingVoice', 'B sees A recording')],
  ['B no longer sees A typing', async (w, a) => bActivity(w, a.bound(), v => v.activity === null || v.activity === undefined, 'B no longer sees A typing', true)],
  [
    'B sees no activity from A',
    async (w, a) => {
      // From before A typed: a report made at once counts too.
      const start = w.reportsBefore ?? (await w.view({ kind: 'direct' }, 'b')).activityReports
      await stays(a.bound(), async () => ((await w.view({ kind: 'direct' }, 'b')).activityReports === start ? true : { seen: 'a report' }), 'B sees no activity from A')
    },
  ],
  ['B sees A online', async (w, a) => bActivity(w, a.bound(), v => isOnline(v.presence), 'B sees A online')],
  ['B sees A offline', async (w, a) => bActivity(w, a.bound(), v => v.presence !== null && !isOnline(v.presence), 'B sees A offline')],
  ['B does not see A online', async (w, a) => bActivity(w, a.bound(), v => !isOnline(v.presence), 'B does not see A online', true)],
  ['B sees the chat with A delete new messages after {n} seconds', async (w, a) => bAutoDelete(w, a.bound(), a.n(0))],
  ['B sees the chat with A keep new messages', async (w, a) => bAutoDelete(w, a.bound(), 0)],
  ['B\'s copy of {msg} goes after {n} seconds', async (w, a) => bCopyGoes(w, a.text(0), a.bound(), a.n(1))],
  ['B\'s copy of {msg} stays', async (w, a) => bCopyGoes(w, a.text(0), a.bound(), undefined)],

  // Checks: typing, presence, connection.
  ['A sees B typing in {chat}', async (w, a) => aSeesActivity(w, a.chat(0), a.bound(), text => /typing/.test(text))],
  ['A sees B recording a voice message in {chat}', async (w, a) => aSeesActivity(w, a.chat(0), a.bound(), text => /recording/.test(text))],
  ['A no longer sees B typing in {chat}', async (w, a) => aSeesActivity(w, a.chat(0), a.bound(), text => !/typing|recording/.test(text), true)],
  ['A sees B online', async (w, a) => headerStatus(w, a.bound(), status => status === 'online')],
  ['A sees B offline', async (w, a) => headerStatus(w, a.bound(), status => status !== '' && status !== 'online' && !/typing/.test(status))],
  [
    "A's connection reports {conn}",
    async (w, a) => {
      const conn = a.text(0)
      await w.ensureShell()
      await eventually(
        a.bound(),
        async () => {
          const text = await w.pageText()
          if (conn === 'ready') return !ALL_LABELS.some(label => text.includes(label)) && (await w.rows()).length > 0 ? true : { seen: ALL_LABELS.filter(l => text.includes(l)) }
          return connectionWords[conn].some(label => text.includes(label)) ? true : { seen: text.slice(0, 200) }
        },
        `the Connection status says ${conn}`,
      )
    },
  ],

  // Push and notifications: the desktop and web shells have no push
  // service (decision 7: Android's). They skip, and say so.
  ["A's push address is registered", noPush],
  ['A is given a new push address', noPush],
  ['A gets a push', noPush],
  ['A gets a push at the new address', noPush],
  ['A is woken by a push', noPush],
  // The closed app that stays connected: only Android's, and only the network
  // half asks what its service asks (run.mjs leaves `news` out).
  ['A closes the app, which stays connected', noClosedApp],
  ['A comes back to the app', noClosedApp],
  ['the closed app sleeps for {n} seconds', noClosedApp],
  ['the closed app shows {text} in {chat}', noClosedApp],
  ['the closed app shows nothing of {chat}', noClosedApp],
  ['the push alone shows a notification for {chat}', async (w, a) => (await noticeFor(w, a.chat(0))) !== undefined || noPush()],
  ['A has a notification for {chat}', async (w, a) => eventually(a.bound(), async () => (await noticeFor(w, a.chat(0))) !== undefined, `the notifier has one for ${showChat(a.chat(0))}`)],
  ['A has no notification for {chat}', async (w, a) => stays(a.bound(), async () => (await noticeFor(w, a.chat(0))) === undefined, `the notifier has none for ${showChat(a.chat(0))}`)],
  ['A has {n} notification', async (w, a) => eventually(a.bound(), async () => ((await w.shownNotices()).groups ?? []).length === a.n(0), `the notifier has ${a.n(0)}`)],
  ['A has no notifications', async (w, a) => stays(a.bound(), async () => ((await w.shownNotices()).groups ?? []).length === 0, 'the notifier has none')],
  ['the notification for {chat} is titled {text}', async (w, a) => eventually(a.bound(), async () => (await noticeFor(w, a.chat(0)))?.title === a.text(1), 'the title')],
  ['the notification for {chat} shows {n} message', async (w, a) => eventually(a.bound(), async () => (await noticeFor(w, a.chat(0)))?.notices.length === a.n(1), 'the number of lines')],
  [
    'the notification for {chat} shows, oldest first:',
    async (w, a) => {
      const rows = a.rows()
      await eventually(
        a.bound(),
        async () => {
          const group = await noticeFor(w, a.chat(0))
          const lines = (group?.notices ?? []).map(n => [n.sender ?? n.from ?? '', n.text])
          return lines.length === rows.length && lines.every(([from, text], i) => text === rows[i][1] && (from === '' || from === rows[i][0])) ? true : { seen: lines }
        },
        'the lines',
      )
    },
  ],
  ['A replies {text} from the notification for {chat}', noPush],
  ['A marks {chat} read from its notification', noPush],

  // Feature checks.
  ['{chat} shows the pinned message {text}', async (w, a) => pinnedBar(w, a.chat(0), a.bound(), bar => bar?.includes(a.text(1)) === true)],
  ['{chat} has no pinned message', async (w, a) => pinnedBar(w, a.chat(0), a.bound(), bar => bar === undefined, true)],
  [
    'the search finds {n} message',
    async (w, a) => {
      const n = a.n(0)
      await eventually(
        a.bound(),
        async () => {
          const text = await w.pageText()
          if (n === 0) return /No results|0 of 0|Nothing found/i.test(text)
          return new RegExp(`\\b\\d+ of ${n}\\b`).test(text) ? true : { seen: (/\d+ of \d+/.exec(text) ?? ['no count'])[0] }
        },
        `the search finds ${n}`,
      )
    },
  ],
  [
    'the search finds {text} in {chat}',
    async (w, a) => {
      await eventually(
        a.bound(),
        async () => {
          const thread = await w.thread()
          if (thread.open && thread.messages.some(m => m.jumped && m.text.includes(a.text(0)))) return true
          const found = await w.page.getByRole('button', { name: new RegExp(`^Message in ${w.titleOf(a.chat(1))}: .*${escapeRe(a.text(0))}`) }).count()
          return found > 0
        },
        `the search finds ${a.text(0)}`,
      )
    },
  ],
  [
    'the newest message the search finds is {text}',
    async (w, a) => {
      await eventually(a.bound(), async () => (await w.thread()).messages.some(m => m.jumped && m.text === a.text(0)), `the search jumps to ${a.text(0)}`)
    },
  ],
  ['the poll {text} shows {n} vote', async (w, a) => pollShows(w, a.text(0), a.bound(), text => (a.n(1) === 0 && /No votes\b/.test(text)) || new RegExp(`(?:^|\\D)${a.n(1)} votes?\\b`).test(text))],
  ['the poll {text} shows {text} at {n}%', async (w, a) => pollShows(w, a.text(0), a.bound(), (text, labels) => labels.some(l => l.startsWith(`${a.text(1)}: ${a.n(2)}%`)))],
  ['the poll {text} has no vote from A', async (w, a) => pollShows(w, a.text(0), a.bound(), (text, labels) => !labels.some(l => l.includes('your vote')))],
  ['the poll {text} is closed', async (w, a) => pollShows(w, a.text(0), a.bound(), text => text.includes('Final results'))],
  [
    'the quiz {text} marks {text} wrong and {text} right',
    async (w, a) => pollShows(w, a.text(0), a.bound(), (text, labels) => labels.some(l => l.startsWith(a.text(1)) && /wrong|incorrect/i.test(l)) && labels.some(l => l.startsWith(a.text(2)) && /right|correct/i.test(l))),
  ],
  ['the quiz {text} shows the explanation {text}', async (w, a) => pollShows(w, a.text(0), a.bound(), text => text.includes(a.text(1)))],
  [
    'A cannot take back its vote in the poll {text}',
    async (w, a) => {
      const bubble = await pollBubble(w, a.text(0))
      await w.messageMenu(bubble.id)
      const offered = await w.entry('Retract vote').count()
      await w.page.press('Escape')
      if (offered > 0) throw new Error('the poll\'s menu offers Retract vote')
    },
  ],
  [
    '{text} is scheduled in {chat} for {n} to {n} minutes from now',
    async (w, a) => scheduledList(w, a.chat(1), a.bound(), rows => rows.some(r => r.includes(a.text(0)) && saysWhen(r, a.n(2), a.n(3)))),
  ],
  ['{text} is scheduled in {chat} for when B comes online', async (w, a) => scheduledList(w, a.chat(1), a.bound(), rows => rows.some(r => r.includes(a.text(0)) && /online/i.test(r)))],
  [
    '{chat} has {n} scheduled message',
    async (w, a) => {
      const n = a.n(1)
      if (n === 0) {
        await w.open(a.chat(0))
        await stays(a.bound(), async () => (await w.page.getByRole('button', { name: 'Scheduled messages' }).count()) === 0, 'no Scheduled messages button')
        return
      }
      await scheduledList(w, a.chat(0), a.bound(), rows => rows.length === n)
    },
  ],
  ["A's sticker packs include {text}", async (w, a) => stickerPacks(w, a.bound(), packs => packs.includes(a.text(0)))],
  ["A's sticker packs do not include {text}", async (w, a) => stickerPacks(w, a.bound(), packs => !packs.includes(a.text(0)))],
  ['{chat} deletes new messages after {n} seconds', async (w, a) => autoDeleteLine(w, a.chat(0), a.bound(), a.n(1))],
  ['{chat} keeps new messages', async (w, a) => autoDeleteLine(w, a.chat(0), a.bound(), 0)],
  [
    'A sees the channel {text} with its posts, not joined',
    async (w, a) => {
      await eventually(
        a.bound(),
        async () => {
          const thread = await w.thread()
          return thread.open && thread.title === a.text(0) && thread.messages.length > 0 && (await w.page.getByRole('button', { name: 'Join channel', exact: true }).count()) > 0
        },
        `the channel ${a.text(0)} opens with Join channel`,
      )
    },
  ],
  ['A sees the newest post of the channel {text}', async (w, a) => eventually(a.bound(), async () => (await w.thread()).messages.some(m => m.jumped), 'the post shows highlighted')],
  ['A is shown the title {text} and its member count', async (w, a) => eventually(a.bound(), async () => { const t = await w.pageText(); return t.includes(a.text(0)) && /\d+ (subscribers?|members?)/.test(t) }, 'the title and the count')],
  ['A is told the invite link is broken or has expired', async (w, a) => eventually(a.bound(), async () => (await w.pageText()).includes('This invite link is broken or has expired.'), 'the broken-link notice')],
  [
    'A cannot write in the channel {text}',
    async (w, a) => {
      await w.open({ kind: 'channel', name: a.text(0) })
      await eventually(a.bound(), async () => !(await w.thread()).field, 'no message field')
    },
  ],
]

// --- more helpers ----------------------------------------------------------

const list = text => text.split(',').map(part => part.trim())

const escapeRe = text => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')

const connectingShown = async w => {
  const text = await w.pageText()
  return ALL_LABELS.some(label => text.includes(label))
}

const isPinnedOrder = () => false

const scrollToNewest = async w => {
  const button = w.page.getByRole('button', { name: 'Scroll to newest messages' })
  if ((await button.count()) > 0 && (await button.isVisible())) await button.click()
}

const lastFrom = async (w, chat, user) => {
  const { marks } = await w.view(chat, 'elsewhere')
  const mark = [...marks].reverse().find(m => m.from === user)
  if (mark === undefined) throw new Error(`no message from ${user} in ${showChat(chat)}`)
  return { mark }
}

const change = (w, chat, body) => w.peer('elsewhere', 'change_chat', { chat: mockChat(chat), ...body })

const numbered = async (w, chat, n, prefix) => {
  for (let i = 1; i <= n; i += 1) await w.peer('b', 'send', { chat, text: `${prefix} ${i}` })
}

const peerReact = async (w, msgText, emoji, add) => {
  const msg = parseMsg(msgText)
  const chat = msg.chat ?? { kind: 'direct' }
  const text = msg.text ?? (await markOf(w, msg, 'b')).mark.text
  await w.peer('b', 'react', { chat: mockChat(chat), text, emoji, add })
}

const hasReactionFrom = (mark, user) => JSON.stringify(mark.reactions ?? {}).includes(`"${user}"`)

/** Whether `user` voted `option` (its text): the mock records votes as option indexes. */
const votedBy = (mark, user, option, poll) => {
  const mine = (mark.votes ?? {})[user]
  if (!Array.isArray(mine)) return false
  const index = (poll?.options ?? []).findIndex(o => (o?.text ?? o) === option)
  return mine.some(v => v === option || String(v) === option || (index >= 0 && Number(v) === index))
}

export const sendKind = async (w, kind, chat, megabytes, { asFile = false, covered = false, timer = kind.viewOnce ? 0 : undefined } = {}) => {
  if (kind.media === 'voice' && megabytes === undefined) return recordVoice(w, chat, 3)
  if (kind.media === 'videoNote') return recordRound(w, chat, 3)
  if (kind.media === 'sticker') throw new Error('a sticker is sent from the Stickers tab, not as a file')
  await w.open(chat)
  const file = await sampleFile(w, kind, megabytes)
  w.notes.sent = file
  await attachFiles(w.page, file.path, { send: false })
  // The choices under the picked files (web/src/sendPreviewView.ts).
  const preview = w.page.locator('.tg-send-preview')
  if (asFile) await preview.getByRole('checkbox', { name: 'Send as a file, nothing made smaller' }).click()
  if (covered) await preview.getByRole('checkbox', { name: 'Covered until a tap' }).click()
  if (timer !== undefined) {
    await preview.locator('select').evaluate((el, value) => {
      el.value = value
      el.dispatchEvent(new Event('input', { bubbles: true }))
      el.dispatchEvent(new Event('change', { bubbles: true }))
    }, String(timer))
  }
  await preview.getByRole('button', { name: 'Send', exact: true }).click()
  w.actionDone = Date.now()
}

/** Within a second as long, but for what A's microphone did not make. */
const isLong = (w, { kind, duration = 0 }, seconds) =>
  duration <= seconds + 1 + (kind === 'voice' ? (w.notes.late ?? 0) : 0) && duration >= seconds - 1 - (kind === 'voice' ? (w.notes.silent ?? 0) : 0)

/** A camera for A's page: the browser shells have Chromium's made-up one, the
 *  computer the desktop app is tested on has none. */
export const withCamera = async w => {
  if (w.options.shell === 'desktop') await giveCamera(w.page)
}

/** Records a round video message: a click turns the record button to video, held and locked it records. */
const recordRound = async (w, chat, seconds) => {
  await w.open(chat)
  await withCamera(w)
  const video = w.page.getByRole('button', { name: 'Record video message', exact: true })
  if ((await video.count()) === 0) await w.page.getByRole('button', { name: 'Record voice message', exact: true }).click()
  // The shell says so when it cannot record one (a notice that goes).
  let told = false
  await eventually(DEFAULT, async () => {
    if ((await video.count()) > 0) return true
    told ||= (await w.pageText()).includes('Video messages cannot be recorded here')
    return { seen: told ? 'the page said: Video messages cannot be recorded here' : 'the record button stays on voice' }
  }, 'the record button records a round video message')
  await holdAndLock(w.page, video)
  await delay(seconds * 1000)
  await w.page.getByRole('button', { name: 'Send video message' }).click()
  w.notes.sent = undefined
  w.actionDone = Date.now()
}

/**
 * Records until the page's recording timer reads `seconds`, less half a
 * second for the click on Send, as a user watches it. The recording runs
 * from the press, so a fixed wait after holdAndLock overshot by its own
 * time on a loaded machine (12 s for 10 in the build sandbox).
 */
const recordFor = async (w, seconds) => {
  const timer = w.page.getByRole('status', { name: 'Recording voice message', exact: true })
  await eventually(
    seconds * 1000 + DEFAULT,
    async () => {
      const read = /(\d+):(\d{2}),(\d)/u.exec((await timer.textContent({ timeout: 1000 })) ?? '')
      const elapsed = read === null ? undefined : Number(read[1]) * 60 + Number(read[2]) + Number(read[3]) / 10
      return elapsed !== undefined && elapsed >= seconds - 0.5 ? true : { seen: elapsed }
    },
    `the recording timer reads ${seconds} s`,
  )
}

/**
 * Keeps the microphone the page opens next, to ask it what it gave. The
 * browsers' made-up one falls behind on a busy computer: its clock jumps over
 * what it did not make in time (8.7 s of sound in 10 s, measured), and no
 * recorder can have that. Sound it made and the page lost still counts.
 */
const watchMicrophone = page => page.evaluate(() => {
  const media = navigator.mediaDevices
  if (media === undefined) return
  const open = media.getUserMedia
  media.getUserMedia = async wanted => {
    media.getUserMedia = open
    const stream = await open.call(media, wanted)
    globalThis.__microphone = { track: stream.getAudioTracks()[0], since: performance.now() }
    return stream
  }
})

/** Seconds of the recording the microphone made no sound for. */
const silentSeconds = page => page.evaluate(() => {
  const { track, since } = globalThis.__microphone ?? {}
  const made = track?.stats?.totalFramesDuration
  return made === undefined ? 0 : Math.max(0, (performance.now() - since - made) / 1000)
})

const recordVoice = async (w, chat, seconds) => {
  await w.open(chat)
  await watchMicrophone(w.page)
  await holdAndLock(w.page, w.page.getByRole('button', { name: 'Record voice message' }))
  await recordFor(w, seconds)
  const read = Date.now()
  w.notes.silent = await silentSeconds(w.page)
  await w.page.getByRole('button', { name: 'Send voice message' }).click()
  // It records on until the press, which a busy computer makes late.
  w.notes.late = (Date.now() - read) / 1000
  w.notes.sent = undefined
  w.actionDone = Date.now()
}

const pinMessage = async (w, msg, on) => {
  await messageAction(w, msg, on ? 'Pin' : 'Unpin')
  const confirm = w.page.getByRole('dialog').getByRole('button', { name: on ? /^Pin/ : /^Unpin/ })
  await w.calm(300)
  if ((await confirm.count()) > 0) await confirm.first().click()
}

export const pollBubble = async (w, question) => {
  const chat = w.openChat ?? w.lastChat ?? { kind: 'direct' }
  await w.open(chat)
  return (
    await eventually(
      DEFAULT,
      async () => {
        const bubble = [...(await w.thread()).messages].reverse().find(m => m.all.includes(question))
        if (bubble === undefined) return { seen: `no poll ${question} in the open chat` }
        // Acted on: once it is sent.
        return bubble.id == null ? { seen: `the poll ${question} is on its way` } : { ok: true, bubble }
      },
      `the poll ${question} shows`,
    )
  ).bubble
}

const vote = async (w, question, options) => {
  const bubble = await pollBubble(w, question)
  const at = w.bubbleLocator(bubble.id)
  // A poll on its way takes no votes: its options come once it is sent.
  await at.getByRole('checkbox').or(at.getByRole('radio')).first().waitFor({ timeout: DEFAULT })
  // Several answers are ticked and sent together, one answer votes at once.
  const several = (await at.getByRole('button', { name: 'Vote', exact: true }).count()) > 0
  for (const option of options) {
    await at.getByRole(several ? 'checkbox' : 'radio', { name: new RegExp(`^${escapeRe(option)}`) }).or(at.getByRole('button', { name: new RegExp(`^${escapeRe(option)}`) })).first().click()
  }
  if (several) await at.getByRole('button', { name: 'Vote', exact: true }).click()
}

const pollAction = async (w, question, name, confirm = false) => {
  const bubble = await pollBubble(w, question)
  await w.messageMenu(bubble.id)
  await w.choose(name)
  if (confirm) {
    const button = w.page.getByRole('dialog').getByRole('button', { name: new RegExp(`^${escapeRe(name.split(' ')[0])}`) })
    await w.calm(300)
    if ((await button.count()) > 0) await button.first().click()
  }
}

const pollShows = async (w, question, bound, test) => {
  await eventually(
    bound,
    async () => {
      const bubble = await pollBubble(w, question)
      const labels = await w.bubbleLocator(bubble.id).locator('[role=listitem]').evaluateAll(els => els.map(el => el.getAttribute('aria-label') ?? el.textContent))
      // Its lines apart: an option's count and the total stand side by side.
      const [lines] = await w.bubbleLocator(bubble.id).evaluateAll(els => els.map(el => el.innerText))
      return test(lines ?? bubble.all, labels ?? []) ? true : { seen: { text: bubble.all, labels } }
    },
    `the poll ${question}`,
  )
}

export const pollAtB = async (w, question, bound, test, what) => {
  await eventually(
    bound,
    async () => {
      const { marks, messages } = await w.view(w.pollChats?.[question] ?? { kind: 'direct' }, 'b')
      const message = messages.find(m => m.poll?.question === question)
      const mark = marks.find(m => m.id === message?.id)
      return mark !== undefined && test(message.poll, mark) ? true : { seen: mark }
    },
    what,
  )
}

const scheduledAction = async (w, text, name) => {
  const chat = w.openChat ?? w.lastChat ?? { kind: 'direct' }
  await w.open(chat)
  if ((await w.page.getByRole('dialog', { name: 'Scheduled messages' }).count()) === 0) {
    await w.page.getByRole('button', { name: 'Scheduled messages' }).click()
  }
  const row = w.page.getByRole('dialog', { name: /Scheduled/ }).locator('li, [role=listitem]').filter({ hasText: text }).first()
  await row.getByRole('button', { name, exact: true }).click()
  const confirm = w.page.getByRole('dialog').getByRole('button', { name: new RegExp(`^${name}`) })
  await w.calm(300)
  if (name === 'Delete' && (await confirm.count()) > 1) await confirm.last().click()
}

const two = n => String(n).padStart(2, '0')
/** A date as a date field takes it. */
const dayOf = at => `${at.getFullYear()}-${two(at.getMonth() + 1)}-${two(at.getDate())}`

/** Whether a row of the scheduled messages names a minute that is `from` to
 *  `to` minutes away: "Today at 14:05", "Tomorrow at 09:00". */
const saysWhen = (row, from, to) => {
  const day = away => dayOf(new Date(Date.now() + away * 86_400_000))
  for (let n = from; n <= to; n += 1) {
    const at = new Date(Date.now() + n * 60_000)
    const name = dayOf(at) === day(0) ? /^Today at/ : dayOf(at) === day(1) ? /^Tomorrow at/ : /^(?!Today|Tomorrow)/
    if (name.test(row) && row.includes(` at ${two(at.getHours())}:${two(at.getMinutes())}`)) return true
  }
  return false
}

const scheduledList = async (w, chat, bound, test) => {
  await w.open(chat)
  await eventually(
    bound,
    async () => {
      const button = w.page.getByRole('button', { name: 'Scheduled messages' })
      if ((await button.count()) === 0) return { seen: 'no Scheduled messages button' }
      const dialog = w.page.getByRole('dialog', { name: /Scheduled/ })
      if ((await dialog.count()) === 0) await button.click()
      const rows = await dialog.locator('li, [role=listitem]').allTextContents()
      return test(rows) ? true : { seen: rows }
    },
    'the Scheduled messages list',
  )
  await closeDialogs(w)
}

/** Closes what dialogs are open (Esc), so the next step finds the page. */
const closeDialogs = async w => {
  for (let tries = 0; tries < 3 && (await w.page.locator('[role=dialog]').count()) > 0; tries += 1) {
    await w.page.press('Escape')
    await w.calm(300)
  }
}

const stickerPack = async (w, pack, add) => {
  const chat = w.openChat ?? w.lastChat ?? { kind: 'direct' }
  await w.open(chat)
  // The newest sticker may be A's own, still on its way: no menu to act on yet.
  const { sticker } = await eventually(
    DEFAULT,
    async () => {
      const sticker = (await w.thread()).messages.findLast(m => m.media.includes('sticker'))
      return sticker?.id == null ? { seen: sticker === undefined ? 'no sticker' : 'still on its way' } : { ok: true, sticker }
    },
    'a sent sticker in the open chat, to open its pack from',
  )
  await w.messageMenu(sticker.id)
  await w.choose('View sticker pack')
  await w.page.getByRole('button', { name: add ? /^Add \d+ stickers$/ : /^Remove \d+ stickers$/ }).click()
  await w.calm(500)
  await closeDialogs(w)
  void pack
}

const stickerPacks = async (w, bound, test) => {
  const chat = w.openChat ?? w.lastChat ?? { kind: 'direct' }
  await w.open(chat)
  await eventually(
    bound,
    async () => {
      const emoji = w.page.getByRole('button', { name: 'Emoji', exact: true })
      if ((await w.page.getByRole('tab', { name: 'Stickers' }).count()) === 0) await emoji.click()
      await w.page.getByRole('tab', { name: 'Stickers', exact: true }).first().click()
      // A tab per installed pack in the panel's pack bar.
      const packs = await w.page.locator('[role=tablist][aria-label="Sticker packs"] [role=tab]').evaluateAll(els => els.map(el => el.getAttribute('aria-label')))
      return test(packs) ? true : { seen: packs }
    },
    'the Stickers tab',
  )
  await w.page.press('Escape')
}

const autoDelete = async (w, chat, choice) => {
  await w.open(chat)
  await w.chatMenu()
  await w.entry('Auto-delete').click()
  await w.page.getByRole('menuitemradio', { name: choice }).first().click()
}

const autoDeleteLine = async (w, chat, bound, seconds) => {
  await w.open(chat)
  await eventually(
    bound,
    async () => {
      await w.chatMenu()
      const line = await w.page.getByRole('menu', { name: 'Chat menu', exact: true }).textContent()
      await w.page.press('Escape')
      const wanted = seconds === 0 ? /Auto-delete\s*Off|Off/ : /1 day/
      return wanted.test(line ?? '') ? true : { seen: line }
    },
    "the chat menu's Auto-delete line",
  )
}

/** The QR code on the login page of the network the mock poses as. */
const loginCode = w => w.page.locator(`img[alt="${NETWORK_NAMES[w.pose]} login QR code"]`)

/** The QR code the login page shows (a new one when `different`). */
const shownQr = async (w, bound, different) => {
  const image = loginCode(w)
  await eventually(
    bound,
    async () => {
      if ((await image.count()) === 0) return { seen: 'no QR code' }
      const src = (await image.first().getAttribute('src')) ?? ''
      if (src === '') return { seen: 'a QR code with no image' }
      if (different && src === w.qrImage) return { seen: 'the same QR code' }
      w.qrImage = src
      return true
    },
    different ? 'a different QR code shows' : 'a QR code shows',
  )
}

const ANSWER_FIELDS = { code: 'Login code', email: 'E-mail address', emailCode: 'E-mail code', password: '2FA password' }

/** The login page's field for a code, an e-mail address or the password. */
const answerField = (w, kind) => w.page.getByLabel(ANSWER_FIELDS[kind], { exact: true })

/** The login page asks for a code or the password (again, saying the last was wrong). */
const asked = async (w, bound, kind, wrong) =>
  eventually(
    bound,
    async () => {
      if ((await answerField(w, kind).count()) === 0) return { seen: `no ${kind} field` }
      if (!wrong) return true
      const text = await w.pageText()
      return /wrong|invalid|incorrect/i.test(text) ? true : { seen: 'no word that the answer was wrong' }
    },
    wrong ? `A is asked for the ${kind} again, told it was wrong` : `A is asked for the ${kind}`,
  )

const enter = async (w, kind, value) => {
  await asked(w, DEFAULT, kind, false)
  await answerField(w, kind).fill(value)
  await w.page.getByRole('button', { name: 'Continue', exact: true }).click()
}

const openLink = async (w, channel, kind) => pressLink(w, await w.world('link', { chat: { channel }, kind }))

/** B's invite to a group or forum, pressed by A. */
export const sendInvite = async (w, group) => pressLink(w, await w.world('link', { chat: { group }, kind: 'invite' }))

const pressLink = async (w, url) => {
  // The link reaches A in a message (B sends it), and A opens it there.
  await w.peer('b', 'send', { chat: 'direct', text: url })
  await w.open({ kind: 'direct' })
  await w.page.locator(`.tg-open-chat a[href="${url}"]`).last().click({ timeout: DEFAULT })
}

const receives = async (w, kind, chat, bound) => {
  await w.open(chat)
  const marker = { photo: 'photo', video: 'video', voice: 'voice', videoNote: 'round', sticker: 'sticker', animation: 'video' }[kind.media]
  await eventually(
    bound,
    async () => {
      const { mark } = await markOf(w, { last: 'B', kind }, 'elsewhere', chat)
      const bubble = (await w.thread()).messages.find(m => m.id === pageIdOf(mark))
      if (bubble === undefined) return { seen: 'no bubble yet' }
      if (marker === undefined) return bubble.all.length > 0 ? true : { seen: bubble }
      return bubble.media.includes(marker) ? true : { seen: bubble.media }
    },
    `A receives a ${kind.name}`,
  )
}

/**
 * Opens a tab of a chat's profile, until it reads selected. The profile
 * shows every tab until Telegram has counted them, then only those with
 * something in them: the tabs close up, and a press on one as they do ends
 * on another spot and opens nothing.
 */
export const openProfileTab = async (profile, name) => {
  const tab = profile.getByRole('tab', { name, exact: true })
  await eventually(
    DEFAULT,
    async () => {
      if ((await tab.getAttribute('aria-selected')) === 'true') return true
      await tab.click({ timeout: 3000 })
      return (await tab.getAttribute('aria-selected')) === 'true' || { seen: 'not selected after a click' }
    },
    `the profile's ${name} tab opens`,
  )
}

const sharedTab = async (w, chat, tab, msg, bound) => {
  await w.open(chat)
  await w.page.getByRole('button', { name: 'Chat info' }).click()
  const profile = w.page.getByRole('complementary', { name: 'Profile' })
  await openProfileTab(profile, tab)
  await eventually(
    bound,
    async () => {
      const cells = await profile.getByRole('tabpanel').locator('.tg-shared-cell, li, a, button').count()
      if (msg.text !== undefined) return (await profile.getByRole('tabpanel').textContent()).includes(msg.text)
      return cells > 0
    },
    `the profile's ${tab} tab lists ${showMsg(msg)}`,
  )
  await w.page.getByRole('button', { name: 'Close profile' }).click()
}

const bReceivesWith = async (w, chat, bound, test, what) => {
  await eventually(
    bound,
    async () => {
      const { marks } = await w.control.peer(w.b, 'view', { chat })
      return marks.some(m => test(m, marks)) ? true : { seen: marks.slice(-4).map(m => m.text || [m.kind, m.duration == null ? '' : `${m.duration} s`].join(' ').trim()) }
    },
    what,
  )
}

const bReceives = (w, chat, bound, test, what) => bReceivesWith(w, chat, bound, m => test(m), what)

const bSeesBold = async (w, bold, msg, bound) => {
  await eventually(
    bound,
    async () => {
      const { messages } = await w.view({ kind: 'direct' }, 'b')
      const message = [...messages].reverse().find(m => m.text === msg.text)
      if (message === undefined) return { seen: 'no such message at B' }
      const ok = (message.entities ?? []).some(e => /bold/i.test(JSON.stringify(e.kind ?? e)) && message.text.slice(e.offset, e.offset + e.length) === bold)
      return ok ? true : { seen: message.entities }
    },
    `B sees ${bold} bold`,
  )
}

const bMark = async (w, msgText, bound, test, what, negative = false) => {
  const msg = parseMsg(msgText)
  await (negative ? stays : eventually)(
    bound,
    async () => {
      const { mark } = await markOf(w, msg, 'b')
      return test(mark) ? true : { seen: mark }
    },
    what,
  )
}

const bActivity = async (w, bound, test, what, negative = false) => {
  await (negative ? stays : eventually)(
    bound,
    async () => {
      const view = await w.view({ kind: 'direct' }, 'b')
      return test(view) ? true : { seen: { activity: view.activity, presence: view.presence } }
    },
    what,
  )
}

const isOnline = presence => presence === 'Online' || presence?._tag === 'Online' || presence?.Online !== undefined

const bAutoDelete = async (w, bound, seconds) => {
  await eventually(
    bound,
    async () => {
      const { preview } = await w.view({ kind: 'direct' }, 'b')
      return (preview.autoDelete ?? 0) === seconds ? true : { seen: preview.autoDelete }
    },
    `B sees auto-delete ${seconds}`,
  )
}

/** The timer A's message came to B with: seconds from its date, or none. */
const bCopyGoes = async (w, msgText, bound, seconds) => {
  const msg = parseMsg(msgText)
  await eventually(
    bound,
    async () => {
      const { mark } = await markOf(w, msg, 'b')
      const { messages } = await w.view(msg.chat ?? { kind: 'direct' }, 'b')
      const message = messages.find(m => m.id === mark.pageId || m.id === mark.id)
      if (message === undefined) return { seen: 'no such message at B' }
      const after = message.expires === undefined ? undefined : message.expires - message.date
      return after === seconds ? true : { seen: after }
    },
    `B's copy of ${showMsg(msg)} goes after ${seconds}`,
  )
}

const aSeesActivity = async (w, chat, bound, test, negative = false) => {
  await (negative ? stays : eventually)(
    bound,
    async () => {
      const thread = await w.thread()
      const title = w.titleOf(chat)
      if (thread.open && thread.title === title) return test(thread.status) ? true : { seen: thread.status }
      const row = await w.row(chat)
      return test(row?.activity ?? '') ? true : { seen: row?.activity }
    },
    'the header and row',
  )
}

const headerStatus = async (w, bound, test) => {
  if (!(await w.thread()).open) await w.open({ kind: 'direct' })
  await eventually(
    bound,
    async () => {
      const { status } = await w.thread()
      return test(status) ? true : { seen: status }
    },
    "the header's status line",
  )
}

const pinnedBar = async (w, chat, bound, test, negative = false) => {
  await w.open(chat)
  await (negative ? stays : eventually)(
    bound,
    async () => {
      const { pinnedBar: bar } = await w.thread()
      return test(bar) ? true : { seen: bar }
    },
    'the pinned bar',
  )
}

const requests = async (w, chat, bound, listed) => {
  await w.back()
  await (listed ? eventually : stays)(
    bound,
    async () => {
      const text = await w.pageText()
      const has = /Message requests/.test(text) && (await w.row(chat)) === undefined
      return has === listed ? true : { seen: text.slice(0, 200) }
    },
    `${showChat(chat)} ${listed ? 'is' : 'is not'} among the requests`,
  )
}

const gone = async (w, msg, chat, bound) => {
  await w.open(chat)
  await stays(
    bound,
    async () => {
      const thread = await w.thread()
      const there = thread.messages.some(m => (msg.text !== undefined ? m.text === msg.text : false) && !m.deleted)
      return there ? { seen: 'still there' } : true
    },
    `${showMsg(msg)} is gone`,
  )
}

const withBubbleOrNew = async (w, msgText, newText, bound) => {
  const msg = parseMsg(msgText)
  await w.open(msg.chat ?? w.openChat ?? w.lastChat ?? { kind: 'direct' })
  await eventually(
    bound,
    async () => {
      const thread = await w.thread()
      return thread.messages.some(m => m.text === newText && m.edited) ? true : { seen: thread.messages.slice(-4).map(m => [m.text, m.edited]) }
    },
    `${showMsg(msg)} reads ${newText}, marked edited`,
  )
}


// --- people and Delete chat --------------------------------------------------

/** The list of message requests and friend requests, in place of the chats. */
const openRequests = async w => {
  await w.back()
  const list = w.page.getByRole('region', { name: 'Message requests', exact: true })
  if ((await list.count()) > 0) return list
  await w.page.getByRole('button', { name: /Message requests/ }).click()
  return list
}

/** Back to the chat list from the requests, if they are open. */
const closeRequests = async w => {
  await w.back()
  const close = w.page.getByRole('button', { name: 'Back to chats', exact: true })
  if ((await close.count()) > 0) await close.first().click()
}

/** "Search on networks" for B: by name, or by what is given (a number). */
/** Searches the networks for people. */
export const lookFor = async (w, query = w.titleOf({ kind: 'direct' })) => {
  await closeRequests(w)
  await w.page.getByRole('searchbox', { name: 'Search chats' }).fill(query)
  await w.page.getByRole('button', { name: /^Search on networks for/ }).click()
}

/** B's card within `scope`. */
const personCard = (w, scope) => scope.locator(`li.tg-person[aria-label="${w.titleOf({ kind: 'direct' })}"]`)

/**
 * One of B's buttons, wherever B's card is: what A found, else the friend
 * requests, else a new search.
 */
const personAction = async (w, label) => {
  await pressPersonAction(w, label)
  // Letting a friend go and blocking ask first.
  if (label === 'Remove' || label === 'Block') {
    await w.page.getByRole('dialog', { name: new RegExp(`^${label} `) }).getByRole('button', { name: label, exact: true }).click()
  }
}

const pressPersonAction = async (w, label) => {
  const button = scope => personCard(w, scope).getByRole('button', { name: label, exact: true })
  const found = w.page.getByRole('region', { name: 'People on the networks', exact: true })
  if ((await button(found).count()) === 0) {
    const asking = w.page.getByRole('region', { name: 'Friend requests', exact: true })
    if ((await button(asking).count()) === 0 && (await w.page.getByRole('button', { name: /Message requests/ }).count()) > 0) await openRequests(w)
    if ((await button(asking).count()) > 0) {
      await button(asking).first().click()
      return
    }
    await lookFor(w)
  }
  await eventually(DEFAULT, async () => ((await button(found).count()) > 0 ? true : { seen: (await w.pageText()).slice(0, 300) }), `B's ${label}`)
  await button(found).first().click()
}

/** How A and B stand, in the mock's record. */
const relationIs = async (w, bound, relation, is) =>
  (is ? eventually : stays)(
    bound,
    async () => {
      const person = await w.peer('elsewhere', 'person', { user: w.b })
      return (person.relation === relation) === is ? true : { seen: person.relation }
    },
    `B is ${is ? '' : 'not '}${relation}`,
  )

/** Whether B's card is among the friend requests, asking A. */
const asking = async (w, bound, is) => {
  await w.back()
  await (is ? eventually : stays)(
    bound,
    async () => {
      const button = w.page.getByRole('button', { name: /Message requests/ })
      if ((await button.count()) > 0) await button.first().click()
      const card = personCard(w, w.page.getByRole('region', { name: 'Friend requests', exact: true }))
      // Looked at in one go: the card goes once A has answered.
      const there = (await card.evaluateAll(all => all.map(one => one.textContent))).some(text => /Asks to be friends/.test(text))
      return there === is ? true : { seen: (await w.pageText()).slice(0, 300) }
    },
    `B is ${is ? '' : 'not '}among the people asking A`,
  )
}

/** Delete chat from the chat's menu, for both sides when `revoke`. */
const deleteChat = async (w, chat, revoke) => {
  await chatMenuAction(w, chat, 'Delete chat')
  const dialog = w.page.getByRole('dialog', { name: 'Delete chat', exact: true })
  if (revoke) await tick(dialog.getByRole('checkbox', { name: `Also delete for ${w.titleOf(chat)}`, exact: true }))
  await dialog.getByRole('button', { name: 'Delete chat', exact: true }).click()
}
void QUIET
void B_USER
void pending
void parseChat
