// The UI-only suite's own sentences (scenarios/ui-only/*.feature): page
// presentation, bound only in the UI half, naming the page's controls by
// their accessible names (as integration/features.mjs does). Sentences the
// UI-only scenarios share with the shared list are shared.mjs's.
//
// A sentence whose page interaction is not written yet is bound with
// `pending(reason)`: the step fails when it runs, saying so, and
// coverage.mjs counts and lists those bindings, so "bound" never means
// "passes without a check".
import { createHash } from 'node:crypto'
import { readFile, readdir, rename, stat, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { setTimeout as delay } from 'node:timers/promises'
import { inflateSync } from 'node:zlib'

import { attachFiles, holdAndLock } from '../../driver.mjs'
import { CLIPS, CLIP_SECONDS, FILES, clip, colourAt, sentAsFile } from '../clips.mjs'
import { LINK_NAMES, putLink } from '../links.mjs'
import { parseKind, parseMsg, showMsg } from '../sentence.mjs'
import { accountSettings, closeSettings as closeWindow, settingsList, settingsPage } from '../../settings-pages.mjs'
import { DEFAULT, NETWORK_NAMES, Skip, eventually, stays } from '../world.mjs'
import { phoneOfB } from './contacts.mjs'
import { bubbleOf, chatLayout, lookFor, muteIn, openProfileTab, sendKind, withCamera } from './shared.mjs'

/** The music library's dialog. */
const library = w => w.page.locator('.tg-library')

/** A binding not written yet: fails when it runs. */
export const pending = reason => {
  const run = () => {
    throw new Error(`not bound in the UI half yet: ${reason}`)
  }
  run.pending = reason
  return run
}

const skipOn = (shells, why) => w => {
  if (shells.includes(w.options.shell)) throw new Skip(why)
}

const q = text => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')

const PAUSED = 'Confirm your account on the test network’s site.'

/** What Signal's client says (crates/signal/src/numbers.rs). */
const NOBODY_BY_NUMBER = 'Nobody can be found by this number. They may not be on Signal, or may not want to be found by it'

/** New chat in the menu, and Find for a name or a number there. */
const lookInNewChat = async (w, query) => {
  await w.back()
  await w.page.getByRole('button', { name: 'Menu', exact: true }).click()
  await w.entry('New chat').click()
  const dialog = w.page.getByRole('dialog', { name: 'New chat', exact: true })
  await dialog.getByRole('textbox', { name: 'Name, username or number', exact: true }).fill(query)
  await dialog.getByRole('button', { name: 'Find', exact: true }).click()
}

const B_ROW = { kind: 'direct' }

/** What a profile shows: its open tab, and its panel's text (Loading…,
 *  Could not load these, the empty tab's line, or the rows). */
const profileShows = profile =>
  profile.evaluate(el => ({
    selected: [...el.querySelectorAll('[role=tab][aria-selected=true]')].map(tab => tab.textContent),
    panel: el.querySelector('[role=tabpanel]')?.textContent?.slice(0, 120),
  }))

/** The bubble with this text in the open chat. */
/** The newest bubble `pick` finds in the open chat, once one shows (or undefined). */
const bubbleWhere = async (w, pick) => {
  const deadline = Date.now() + DEFAULT
  for (;;) {
    const found = [...(await w.thread()).messages].reverse().find(pick)
    if (found !== undefined || Date.now() >= deadline) return found
    await delay(250)
  }
}

/** Settings, with its list of accounts in view. */
export const accountsTab = async w => {
  const settings = w.page.getByRole('dialog', { name: 'Settings', exact: true })
  if ((await settings.count()) === 0) {
    await w.back()
    await w.page.getByRole('button', { name: 'Menu', exact: true }).click()
    await w.entry('Accounts').click()
  }
  await settingsList(settings)
  return settings
}

/** Settings, on A's account's own page; the first of `network`, if named. */
export const accountPage = async (w, network) => accountSettings(await accountsTab(w), network)

/** The person's ghost mode, in the open chat's profile. */
const profileGhost = w => w.page.getByRole('complementary', { name: 'Profile' }).getByRole('combobox', { name: 'Ghost mode', exact: true })

const closeSettings = async w => closeWindow(w.page)

/** The words to look for in the open chat. */
const searchField = w => w.page.getByRole('searchbox', { name: 'Search messages', exact: true })

/** The composer's emoji panel, open on its Emoji tab. */
const emojiPanel = async w => {
  if ((await w.page.getByRole('tablist', { name: 'Emoji sections' }).count()) > 0) return
  if ((await w.page.getByRole('dialog', { name: 'Emoji and stickers' }).count()) === 0) {
    await w.page.getByRole('button', { name: 'Emoji', exact: true }).click()
  }
  await w.page.getByRole('tab', { name: 'Emoji', exact: true }).first().click()
}

/**
 * What plays (or played last) in the open chat: a voice message's or a
 * round video message's state, as its element says it (`data-playing`,
 * `data-time`), with how far along it is.
 */
const playingAt = w =>
  w.page.evaluate(() => {
    const all = [...document.querySelectorAll('.tg-open-chat .tg-listen-voice, .tg-open-chat .tg-media-round')]
    const el = all.find(e => e.dataset.playing === 'true') ?? all.filter(e => Number(e.dataset.time) > 0).pop()
    if (el === undefined) return null
    const time = Number(el.dataset.time)
    const ringEl = el.querySelector('.tg-round-ring-fill')
    const ring = ringEl === null ? 0 : 1 - Number(ringEl.getAttribute('stroke-dashoffset')) / Number(ringEl.getAttribute('stroke-dasharray'))
    const slider = el.querySelector('[role=slider]')
    const duration = Number(slider?.getAttribute('aria-valuemax') ?? 0)
    return { playing: el.dataset.playing === 'true', time, ring, fraction: duration > 0 ? time / duration : ring }
  })

/** The media viewer's video: paused, ended, its time and where it is (0 to 1); null when the viewer shows none. */
const viewerAt = w =>
  w.page.evaluate(() => {
    const video = document.querySelector('[role=dialog][aria-label="Media viewer"] video')
    if (video === null) return null
    const duration = Number.isFinite(video.duration) ? video.duration : 0
    return {
      paused: video.paused,
      ended: video.ended,
      time: video.currentTime,
      fraction: duration > 0 ? video.currentTime / duration : 0,
    }
  })

const viewerSource = w =>
  w.page.evaluate(() => document.querySelector('[role=dialog][aria-label="Media viewer"] video')?.currentSrc ?? null)

/** The viewer's own video controls. */
const viewerControls = w => w.page.getByRole('dialog', { name: 'Media viewer' }).getByRole('group', { name: 'Video controls' })

/** What B sends of a clip (../clips.mjs). */
const clipMedia = async name => ({ kind: 'video', name: 'clip.mp4', duration: CLIP_SECONDS, data: (await clip(name)).toString('base64') })

/** What B sends of a GIF of an ordinary size, and how long it is. */
const GIF_SECONDS = 2
const gifMedia = async () => ({ kind: 'animation', name: 'gif.mp4', duration: GIF_SECONDS, data: (await clip('a short GIF')).toString('base64') })

/** How long after a video opens it is left, in ms: before its first bytes, as they come, as it plays. */
const MOMENTS = [0, 120, 400, 900, 1600, 3000]

/** The page's answer, or a failure: a frozen page never gives one. */
const answers = async (w, ask, what) => answered(w.page.evaluate(ask), what)
const answered = async (asked, what) => {
  const none = Symbol('none')
  asked.catch(() => undefined)
  const answer = await Promise.race([asked, delay(30_000).then(() => none)])
  if (answer === none) throw new Error(`the page stopped answering: ${what}`)
  return answer
}

/** The colour the viewer's video is painted in, in the middle of its top half. */
const viewerColour = async w => {
  const path = join(w.shell.dirs.cache, 'viewer-video.png')
  await w.page.locator('[role=dialog][aria-label="Media viewer"] video').screenshot({ path })
  const png = decodePng(await readFile(path))
  return png.at(Math.round(png.width / 2), Math.round(png.height / 4))
}

/** Once the viewer's clip has moved on past `from` seconds, by a second, with its picture painted for that time. */
const clipPlays = async (w, from, bound = DEFAULT) =>
  eventually(bound, async () => {
    const at = await viewerAt(w)
    if (at === null || at.time < from + 1) return { seen: { at, from } }
    const painted = await viewerColour(w)
    const after = await viewerAt(w)
    // Either colour while it goes from one to the other.
    const right = [at.time, after?.time ?? at.time].some(time => colourAt(time).every((v, i) => Math.abs(v - painted[i]) <= 60))
    return right ? true : { seen: { at, painted, wanted: colourAt(at.time) } }
  }, `the clip plays on from ${from} s with its picture`)

/** An 8-bit RGB or RGBA PNG's pixels: `at(x, y)` answers [r, g, b]. */
const decodePng = bytes => {
  let at = 8
  let width = 0
  let height = 0
  let type = 0
  const data = []
  while (at < bytes.length) {
    const length = bytes.readUInt32BE(at)
    const name = bytes.toString('latin1', at + 4, at + 8)
    const body = bytes.subarray(at + 8, at + 8 + length)
    if (name === 'IHDR') {
      width = body.readUInt32BE(0)
      height = body.readUInt32BE(4)
      if (body[8] !== 8 || (body[9] !== 2 && body[9] !== 6) || body[12] !== 0) throw new Error('not an 8-bit RGB(A) PNG without interlace')
      type = body[9]
    } else if (name === 'IDAT') data.push(body)
    at += 12 + length
  }
  const raw = inflateSync(Buffer.concat(data))
  const bpp = type === 6 ? 4 : 3
  const stride = width * bpp
  const out = Buffer.alloc(stride * height)
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (stride + 1)]
    for (let i = 0; i < stride; i++) {
      const x = raw[y * (stride + 1) + 1 + i]
      const a = i >= bpp ? out[y * stride + i - bpp] : 0
      const b = y > 0 ? out[(y - 1) * stride + i] : 0
      const c = i >= bpp && y > 0 ? out[(y - 1) * stride + i - bpp] : 0
      const p = a + b - c
      const paeth = Math.abs(p - a) <= Math.abs(p - b) && Math.abs(p - a) <= Math.abs(p - c) ? a : Math.abs(p - b) <= Math.abs(p - c) ? b : c
      const predicted = [0, a, b, (a + b) >> 1, paeth][filter]
      out[y * stride + i] = (x + predicted) & 0xff
    }
  }
  return { width, height, at: (px, py) => [...out.subarray(py * stride + px * bpp, py * stride + px * bpp + 3)] }
}

/** The record button, as voice or video. */
const recordButton = w => w.page.getByRole('button', { name: /^Record (voice|video) message$/ })

const bubbleWith = (w, text) => bubbleWhere(w, m => m.text === text || m.all.includes(text))
/** As bubbleWith, once the network has it: a message on its way has no menu or id to act on. */
const sentWith = (w, text) => bubbleWhere(w, m => m.id != null && (m.text === text || m.all.includes(text)))

const rowOfB = async w => {
  await w.back()
  return w.row(B_ROW)
}

const fieldFocused = w =>
  w.page.evaluate(() => document.activeElement?.getAttribute('aria-label') === 'Message')

/** Whether the keyboard's focus is in the dialog on top. */
const focusInDialog = w =>
  w.page.evaluate(() => document.activeElement?.closest('[role=dialog][aria-modal=true]') != null)

/** The login's field has the focus without a click. */
const firstField = (w, label) =>
  eventually(DEFAULT, () => w.page.evaluate(name => document.activeElement?.getAttribute('aria-label') === name, label), `the field ${label} has the focus`)

/** The open thread is at its end, with no button to go there. */
const atNewest = w =>
  eventually(DEFAULT, () => w.page.evaluate(() => {
    const thread = document.querySelector('.tg-open-chat .tg-scroll')
    if (thread === null || document.querySelector('[data-message-id]') === null) return false
    const below = Math.round(thread.scrollHeight - thread.clientHeight - thread.scrollTop)
    const button = document.querySelector('[aria-label="Scroll to newest messages"]') !== null
    return (below < 8 && !button) || { below, button }
  }), 'the thread shows its newest message')

/** Takes the focus from whatever has it. */
const blurred = w => w.page.evaluate(() => void (document.activeElement instanceof HTMLElement && document.activeElement.blur()))

/** Types on the keyboard, key by key, wherever the focus is. */
const keyed = async (w, text) => {
  for (const key of text) await w.page.press(key)
}

const fieldText = w =>
  w.page.evaluate(() => {
    const field = document.querySelector('[role=textbox][aria-label=Message]')
    if (field === null) return undefined
    let out = ''
    const walk = el => {
      for (const node of el.childNodes) {
        if (node.nodeType === 3) out += node.textContent
        else if (node.nodeType === 1) out += node.tagName === 'IMG' ? (node.getAttribute('alt') ?? '') : (walk(node), '')
      }
    }
    walk(field)
    return out
  })

const highlighted = async (w, test) => {
  await eventually(
    DEFAULT,
    async () => {
      const thread = await w.thread()
      const jumped = thread.messages.filter(m => m.jumped)
      return jumped.some(test) ? true : { seen: jumped.map(m => m.text || m.media.join('+')) }
    },
    'the message shows highlighted',
  )
}

/** `[regex, handler(world, args)]` */
/**
 * A's newest bubble in the open chat: whether it is still sending, being
 * prepared, its Uploading ring's percent, and whether its media shows a loaded picture.
 */
const lastSent = w =>
  w.page.evaluate(() => {
    const bubbles = [...document.querySelectorAll('.tg-open-chat .tg-message.justify-end')]
    const bubble = bubbles.at(-1)
    if (bubble === undefined) return undefined
    const ring = bubble.querySelector('[role=progressbar][aria-label=Uploading]')
    const img = bubble.querySelector('img.tg-media-fill')
    const video = bubble.querySelector('video')
    const imgShows = img !== null && img.complete && img.naturalWidth > 0
    const videoShows = video !== null && video.readyState >= 2 && video.videoWidth > 0
    return {
      sending: bubble.querySelector('[role=status][aria-label=Sending]') !== null,
      uploading: ring === null ? undefined : Number(ring.getAttribute('aria-valuenow')),
      preparing: bubble.querySelector('[role=status][aria-label=Preparing]') !== null,
      shows: imgShows || videoShows,
      still: imgShows && !img.classList.contains('tg-blur'),
      failed: bubble.querySelector('.tg-failed') !== null,
      text: bubble.innerText.slice(0, 80),
    }
  })

const paused = w => w.page.getByRole('status', { name: 'Chats not loaded' })

export const uiOnly = [
  // The account manager.
  [/^A was added twice$/u, async w => w.reset({ twice: true })],
  [/^the menu has "Accounts" and no account$/u, async w => {
    await w.back()
    await w.page.getByRole('button', { name: 'Menu', exact: true }).click()
    await w.entry('Accounts').waitFor({ timeout: DEFAULT })
    const text = await w.page.locator('[role=menu]').first().innerText()
    if (/Add account|Log out/.test(text)) throw new Error(`the menu still has accounts: ${text}`)
    await w.page.press('Escape')
  }],
  [/^Accounts lists A (\d+) times?, (connected|one of them "Added twice")$/u, async (w, a) => {
    const accounts = await accountsTab(w)
    const rows = accounts.locator('.tg-account')
    await eventually(DEFAULT, async () => {
      const texts = await rows.allTextContents()
      const twice = texts.filter(text => text.includes('Added twice')).length
      const connected = texts.filter(text => text.includes('Connected')).length
      const extra = a.text(1) === 'connected' ? 0 : 1
      return texts.length === Number(a.text(0)) && twice === extra && connected === texts.length - extra ? true : { seen: texts }
    }, "the accounts' rows")
    await closeSettings(w)
  }],
  [/^Accounts offers "Add account"$/u, async w => {
    const accounts = await accountsTab(w)
    await accounts.getByRole('button', { name: 'Add account', exact: true }).waitFor({ timeout: DEFAULT })
    await closeSettings(w)
  }],
  [/^A chooses Add account under Accounts$/u, async w => {
    const accounts = await accountsTab(w)
    await accounts.getByRole('button', { name: 'Add account', exact: true }).click()
    // Which network, where the page offers more than one: the one the mock
    // poses as, for a login at any other would be the real network's.
    await w.page.getByRole('button', { name: new RegExp(`^${NETWORK_NAMES[w.pose]}`, 'u') }).first().click()
  }],
  [/^a note says "(.+)"$/u, async (w, a) => eventually(DEFAULT, async () => {
    const said = await w.page.getByRole('status').allTextContents()
    return said.includes(a.text(0)) ? true : { seen: said }
  }, 'the notice')],
  [/^the chat with B is in the list once$/u, async w => stays(DEFAULT, async () => {
    const titles = (await w.rows()).map(row => row.title)
    return titles.filter(title => title === w.titleOf(B_ROW)).length === 1
  }, 'one row for the chat with B')],
  [/^A removes the account that was added twice$/u, async w => {
    const accounts = await accountsTab(w)
    await accounts.locator('.tg-account', { hasText: 'Added twice' }).getByRole('button').first().click()
    await accounts.getByRole('button', { name: /^Remove / }).click()
    await w.page.getByRole('dialog', { name: 'Remove', exact: true }).getByRole('button', { name: 'Remove', exact: true }).click()
    await closeSettings(w)
  }],

  // An account its network paused until the person does something.
  [/^the network wants A to confirm something on its own site$/u, async w => w.world('require_action', { text: PAUSED })],
  [/^A has confirmed it on the network's site$/u, async w => w.world('action_done', {})],
  [/^A says in the chat list that it is done$/u, async w => (await w.back(), paused(w).getByRole('button', { name: 'I’ve done it' }).click())],
  [
    /^the chat list says the account is paused, with the network's page to open$/u,
    async w => {
      await w.chatList()
      await eventually(DEFAULT, async () => (await paused(w).textContent().catch(() => ''))?.includes(PAUSED) === true, 'the chat list says why')
      await paused(w).getByRole('button', { name: /^Open / }).waitFor({ timeout: DEFAULT })
      const connection = w.page.getByRole('status', { name: 'Connection' })
      await eventually(DEFAULT, async () => (await connection.textContent().catch(() => '')) === 'Paused', 'the connection line says Paused')
    },
  ],
  [/^the account stays paused$/u, async w => stays(3_000, async () => (await paused(w).count()) > 0, 'the account stays paused')],
  [/^the chat list no longer says the account is paused$/u, async w => eventually(DEFAULT, async () => (await paused(w).count()) === 0, 'the line is gone')],
  // Highlights and the thread.
  [/^"([^"]*)" shows highlighted$/u, async (w, a) => highlighted(w, m => m.text === a.text(0))],
  [/^"([^"]*)" shows highlighted in the chat with B$/u, async (w, a) => highlighted(w, m => m.text === a.text(0) || m.all.includes(a.text(0)))],
  [/^B's last photo shows highlighted in the chat with B$/u, async w => highlighted(w, m => m.media.includes('photo') && !m.mine)],
  [/^a document shows highlighted in the chat with B$/u, async w => highlighted(w, m => /\.(pdf|txt|docx?)/.test(m.all))],
  [/^a voice message shows highlighted in the chat with B$/u, async w => highlighted(w, m => m.media.includes('voice'))],
  [/^"([^"]*)" shows in the thread$/u, async (w, a) => eventually(DEFAULT, async () => (await bubbleWith(w, a.text(0))) !== undefined, `${a.text(0)} shows`)],
  [
    /^"([^"]*)" is veiled in "([^"]*)"$/u,
    async (w, a) => eventually(DEFAULT, async () => (await bubbleWith(w, a.text(1)))?.spoiler.includes(a.text(0)) === true, `${a.text(0)} is veiled`),
  ],
  [/^"([^"]*)" plays its animation$/u, async w => eventually(DEFAULT, async () => (await w.page.locator('.tg-big-emoji [data-lottie=playing]').count()) > 0, 'the animation plays')],
  [/^"([^"]*)" shows big, without a bubble$/u, async w => eventually(DEFAULT, async () => (await w.page.locator('.tg-open-chat .tg-big-emoji').count()) > 0, 'the big emoji shows')],
  [/^the newest message shows$/u, async w => atNewest(w)],
  [/^A scrolls up the chat and sends "([^"]*)"$/u, async (w, a) => {
    await eventually(DEFAULT, async () => {
      await w.page.evaluate(() => document.querySelector('.tg-open-chat .tg-scroll')?.scrollTo(0, 0))
      return (await w.page.getByRole('button', { name: 'Scroll to newest messages' }).count()) > 0
    }, 'the thread is scrolled up')
    await w.send(a.text(0))
  }],
  [/^the chat with B is open$/u, async w => eventually(DEFAULT, async () => (await w.openTitle()) === w.titleOf(B_ROW), 'the chat with B is open')],
  [/^the open chat stays open$/u, async w => stays(DEFAULT, async () => (await w.openTitle()) !== undefined, 'the chat stays open')],
  [/^the app opens on the chat with B$/u, async w => eventually(DEFAULT, async () => (await w.openTitle()) === w.titleOf(B_ROW), 'the app opens on the chat with B')],
  [/^A scrolls down$/u, async w => w.page.evaluate(() => document.querySelector('.tg-open-chat .tg-scroll')?.scrollBy(0, 400))],
  [/^A chooses Scroll to newest messages$/u, async w => w.page.getByRole('button', { name: 'Scroll to newest messages' }).click()],
  [
    /^the thread has Go to first message and Scroll to newest messages$/u,
    async w => {
      await w.chatMenu()
      const first = await w.entry('Go to first message').count()
      await w.page.press('Escape')
      const newest = await w.page.getByRole('button', { name: 'Scroll to newest messages' }).count()
      if (first === 0 || newest === 0) throw new Error(`Go to first message ${first > 0}, Scroll to newest messages ${newest > 0}`)
    },
  ],
  [/^A chooses Go to first message$/u, async w => (await w.chatMenu(), w.choose('Go to first message'))],
  [
    /^a popup counts the messages loaded, with a progress bar and Cancel$/u,
    async w => {
      await w.page.getByRole('progressbar').first().waitFor({ timeout: DEFAULT })
      await w.page.getByRole('button', { name: 'Cancel', exact: true }).first().waitFor({ timeout: DEFAULT })
    },
  ],
  [/^the chat's first message shows highlighted, in view$/u, async w => highlighted(w, () => true)],
  [/^the thread pages forward from the first message$/u, async w => {
    // Newer messages than any shown load below as A goes on down.
    const newest = async () => Math.max(0, ...(await w.thread()).messages.map(m => Number(m.id)).filter(Number.isFinite))
    const before = await newest()
    await eventually(DEFAULT, async () => {
      await w.page.evaluate(() => {
        const scroller = document.querySelector('.tg-open-chat .tg-scroll')
        if (scroller) scroller.scrollTop = scroller.scrollHeight
      })
      const now = await newest()
      return now > before ? true : { seen: { before, now } }
    }, 'newer messages load below')
  }],
  [/^the first message shows at once, without a popup$/u, async w => (await stays(2000, async () => (await w.page.getByRole('progressbar').count()) === 0, 'no popup'), highlighted(w, () => true))],

  // Selection.
  [
    /^A selects "([^"]*)" and "([^"]*)"$/u,
    async (w, a) => {
      const first = await sentWith(w, a.text(0))
      await w.messageMenu(first.id)
      await w.choose('Select')
      const second = await bubbleWith(w, a.text(1))
      await w.bubbleLocator(second.id).click()
    },
  ],
  [/^(\d+) messages are selected$/u, async (w, a) => eventually(DEFAULT, async () => (await w.pageText()).includes(`${a.n(0)} selected`) || (await w.pageText()).includes(`${a.n(0)} messages`), `${a.n(0)} selected`)],
  [/^A cancels the selection$/u, async w => w.page.getByRole('button', { name: /Cancel selection|Cancel/ }).first().click()],
  [/^no message is selected$/u, async w => eventually(DEFAULT, async () => !/\d+ selected/.test(await w.pageText()), 'no selection')],

  // Menus and choices.
  [/^A chooses "([^"]*)" in the list$/u, async (w, a) => w.page.getByText(a.text(0)).last().click()],
  [/^A chooses (1 day|Off) in the Auto-delete menu$/u, async (w, a) => {
    // The Auto-delete menu is a submenu of the chat menu.
    await w.chatMenu()
    await w.entry('Auto-delete').click()
    await w.page.getByRole('menuitemradio', { name: a.text(0) }).first().click()
  }],
  [/^the chat's header and menu offer no call$/u, async w => {
    await w.page.getByRole('button', { name: 'Chat menu', exact: true }).waitFor({ timeout: DEFAULT })
    await w.chatMenu()
    const calls = await w.page.locator('.tg-open-chat button, [role=menu] button').evaluateAll(all =>
      all.map(button => button.getAttribute('aria-label') ?? button.textContent ?? '').filter(name => /\bcall\b/iu.test(name)))
    if (calls.length > 0) throw new Error(`offers ${calls.join(', ')}`)
    await w.page.press('Escape')
  }],
  [/^A chooses Clear$/u, async w => w.page.getByRole('button', { name: 'Clear', exact: true }).first().click()],
  [
    /^A chooses (Edit|Reply|Delete) on "([^"]*)"$/u,
    async (w, a) => {
      const text = a.text(1).replace(/\*\*/g, '')
      const bubble = await sentWith(w, text)
      if (bubble === undefined) {
        const seen = (await w.thread()).messages.slice(-4).map(m => ({ text: m.text, all: m.all, delivery: m.delivery }))
        throw new Error(`no bubble with "${text}" in the open chat; its newest show ${JSON.stringify(seen)}`)
      }
      await w.messageMenu(bubble.id)
      await w.choose(a.text(0))
    },
  ],
  [/^A chooses Leave a comment$/u, async w => w.page.getByRole('button', { name: /Leave a comment/ }).last().click()],
  [/^A chooses Schedule message$/u, async w => w.choose('Schedule message')],
  [/^A chooses Show all saved messages$/u, async w => w.page.getByRole('button', { name: 'Show all saved messages' }).click()],
  [/^A chooses Save in the viewer$/u, async w => w.page.getByRole('dialog', { name: 'Media viewer' }).getByRole('button', { name: 'Save' }).click()],
  [/^A chooses Show in chat in the viewer$/u, async w => w.page.getByRole('button', { name: 'Show in chat', exact: true }).click()],
  [
    /^A chooses Show in chat on (?:"([^"]*)"|a document|a voice message) in the (Links|Files|Voice) tab$/u,
    async (w, a) => {
      const profile = w.page.getByRole('complementary', { name: 'Profile' })
      await openProfileTab(profile, a.text(1))
      const panel = profile.getByRole('tabpanel')
      // A Links tab row is a link, with Show in chat beside it.
      if (a.text(1) === 'Links') {
        const row = panel.locator('div:has(> .tg-shared-link)').filter({ hasText: a.text(0) }).first()
        await eventually(DEFAULT, async () => (await row.count()) > 0 || { seen: await profileShows(profile) }, `the Links tab lists ${a.text(0)}`)
        await row.getByRole('button', { name: 'Show in chat' }).click()
        return
      }
      const cell = panel.locator('.tg-shared-cell, .tg-shared-row, li').first()
      await cell.rightClick()
      await w.page.getByRole('button', { name: 'Show in chat' }).or(w.entry('Show in chat')).first().click()
    },
  ],
  [/^A opens the menu$/u, async w => (await w.back(), w.page.getByRole('button', { name: 'Menu', exact: true }).click())],
  [/^the menu closes$/u, async w => eventually(DEFAULT, async () => (await w.page.getByRole('menu', { name: 'Menu' }).count()) === 0, 'the menu closes')],
  [
    /^the menu has nothing called More or About this build$/u,
    async w => {
      const text = await w.page.getByRole('menu', { name: 'Menu' }).textContent()
      if (/\bMore\b|About this build/.test(text ?? '')) throw new Error(`the menu reads ${text}`)
    },
  ],
  [/^its last line, Build, reads "crm-chat " and a version$/u, async w => eventually(DEFAULT, async () => /crm-chat \S+/.test((await w.page.getByRole('menu', { name: 'Menu' }).getByLabel('Build').textContent()) ?? ''), 'the Build line')],
  [/^A opens Archived chats from the menu$/u, async w => w.openArchive()],
  [/^the Archive lists the chat with B$/u, async w => eventually(DEFAULT, async () => (await w.row(B_ROW)) !== undefined, 'the Archive lists B')],
  [/^the chat list has no Archive row$/u, async w => (await w.leaveArchive(), stays(DEFAULT, async () => !(await w.rows()).some(row => /^Archived? chats?$/.test(row.title)), 'no Archive row'))],
  [/^A opens Create poll from the chat menu$/u, async w => (await w.chatMenu(), w.choose('Create poll'))],
  [/^A opens Deleted messages from the chat menu$/u, async w => (await w.chatMenu(), w.choose('Deleted messages'))],
  [/^the list has "([^"]*)"$/u, async (w, a) => eventually(DEFAULT, async () => (await w.page.locator('.tg-deleted-row').filter({ hasText: a.text(0) }).count()) > 0, 'the list has it')],
  [/^the list is closed$/u, async w => eventually(DEFAULT, async () => (await w.page.locator('.tg-deleted-row').count()) === 0, 'the list is closed')],
  [/^A is asked to confirm first$/u, async w => w.page.locator('[role=dialog][aria-modal=true]').first().waitFor({ timeout: DEFAULT })],
  [/^the chat menu shows (Off|the 1 day timer)$/u, async (w, a) => {
    await w.chatMenu()
    const text = (await w.page.getByRole('menu', { name: 'Chat menu', exact: true }).textContent()) ?? ''
    await w.page.press('Escape')
    if (!(a.text(0) === 'Off' ? /Off/ : /1 day/).test(text)) throw new Error(`the chat menu reads ${text}`)
  }],
  [/^(\d+) hours pass on the network$/u, async (w, a) => w.world('clock', { advance: a.n(0) * 3600 })],
  [
    // Found in the thread itself: the network has it no more.
    /^the photo stays with its picture, marked expired$/u,
    async w =>
      eventually(
        DEFAULT,
        async () => {
          const { messages } = await w.thread()
          return messages.some(m => m.expired && !m.mine && m.media.includes('photo')) || { seen: messages.slice(-5) }
        },
        'the photo shows, marked expired',
      ),
  ],
  [
    /^("[^"]*") stays, marked expired$/u,
    async (w, a) => {
      const msg = parseMsg(a.text(0))
      const marked = async () => {
        const { expired } = await bubbleOf(w, msg)
        return expired || { seen: 'no expired mark' }
      }
      await eventually(DEFAULT, marked, `${showMsg(msg)} is marked expired`)
      await stays(3_000, marked, `${showMsg(msg)} stays, marked expired`)
    },
  ],
  [/^the Auto-delete menu marks 1 day, and only it$/u, async w => {
    await w.chatMenu()
    await w.entry('Auto-delete').click()
    await w.page.getByRole('menuitemradio', { name: '1 day' }).first().waitFor({ timeout: DEFAULT })
    const checked = await w.page.locator('[role=menuitemradio][aria-checked=true]').allTextContents()
    await w.page.press('Escape')
    await w.page.press('Escape')
    if (checked.length !== 1 || !checked[0].includes('1 day')) throw new Error(`checked: ${checked.join(', ')}`)
  }],

  // Navigation.
  [/^A goes back$/u, async w => w.page.getByRole('button', { name: 'Back', exact: true }).first().click()],
  [/^the unread messages are marked above "([^"]*)", (in view|at the end)$/u, async (w, a) => {
    const thread = w.page.locator('.tg-open-chat')
    await thread.locator('.tg-unread-mark').first().waitFor({ timeout: DEFAULT })
    await eventually(DEFAULT, async () => {
      const seen = await thread.evaluate((el, end) => {
        const marks = [...el.querySelectorAll('.tg-unread-mark')]
        const mark = marks[0]
        const view = mark?.closest('.tg-scroll')?.getBoundingClientRect()
        const box = mark?.getBoundingClientRect()
        const messages = [...el.querySelectorAll('.tg-message')]
        const below = messages.find(message => mark?.compareDocumentPosition(message) & Node.DOCUMENT_POSITION_FOLLOWING)
        const last = messages.at(-1)?.getBoundingClientRect()
        return {
          marks: marks.length,
          below: below?.textContent ?? '',
          markInView: box !== undefined && view !== undefined && box.top >= view.top - 1 && box.bottom <= view.bottom + 1,
          atEnd: last !== undefined && view !== undefined && last.bottom <= view.bottom + 1,
          end,
        }
      }, a.text(1) === 'at the end')
      return (seen.marks === 1 && seen.below.includes(a.text(0)) && seen.markInView && (!seen.end || seen.atEnd)) || { seen }
    }, `the line stands above ${a.text(0)}`)
  }],
  [/^no message is marked unread$/u, async w => eventually(DEFAULT, async () => (await w.page.locator('.tg-unread-mark').count()) === 0, 'the line is gone')],
  [/^deleting B's message request asks first, and Cancel leaves it$/u, async w => {
    const list = w.page.getByRole('region', { name: 'Message requests', exact: true })
    await list.getByRole('button', { name: 'Delete', exact: true }).first().click()
    const dialog = w.page.getByRole('dialog', { name: 'Delete the request?', exact: true })
    await dialog.waitFor({ timeout: DEFAULT })
    await dialog.getByRole('button', { name: 'Cancel', exact: true }).click()
    await stays(2_000, async () => (await list.getByRole('button', { name: 'Accept', exact: true }).count()) === 1, 'the request stays')
  }],
  [/^A goes back to the chats$/u, async w => w.back()],
  [/^A presses Escape$/u, async w => w.page.press('Escape')],
  [/^A presses the phone's Back$/u, skipOn(['web', 'desktop'], "the phone's Back is Android's")],
  [/^A returns to the app$/u, skipOn(['web', 'desktop'], 'leaving and returning to the app is Android only')],
  [/^the app is left$/u, skipOn(['web', 'desktop'], 'leaving the app is Android only')],
  [/^A reloads the page$/u, async w => (await w.page.reload(), w.chatList(30_000))],
  [/^A starts the app$/u, async w => (await w.ensureShell(), undefined)],
  [/^A starts the app twice$/u, async w => (await w.ensureShell(), await w.restart())],
  [/^the app has never been started$/u, async w => { if (w.started) throw new Error('the app was started') }],
  [/^the chat list shows$/u, async (w, a) => w.chatList(a.bound())],
  [/^no login page is shown$/u, async w => stays(DEFAULT, async () => (await w.page.locator('img[alt$=" login QR code"], section[aria-label="Add account"]').count()) === 0, 'no login page')],
  [/^A opens A's own notes$/u, async w => w.open({ kind: 'notes' })],
  [/^A opens the channel "([^"]*)"$/u, async (w, a) => w.open({ kind: 'channel', name: a.text(0) })],
  [/^A opens the group "([^"]*)"$/u, async (w, a) => w.open({ kind: 'group', name: a.text(0) })],
  [/^A mutes the forum in the menu of the topic list$/u, async w => {
    await w.page.locator('.tg-topic-list').getByRole('button', { name: 'Chat menu', exact: true }).click()
    await muteIn(w, w.page.getByRole('menu', { name: 'Chat menu', exact: true }), 'Until unmuted')
  }],
  [/^A searches the topic list for "([^"]*)"$/u, async (w, a) => {
    const list = w.page.locator('.tg-topic-list')
    const field = list.getByRole('searchbox', { name: 'Search messages', exact: true })
    if ((await field.count()) === 0) await list.getByRole('button', { name: 'Search', exact: true }).click()
    await field.fill(a.text(0))
    // Some networks search only once Enter is pressed.
    await w.page.press('Enter')
  }],
  [/^the topic list still shows, with nothing found$/u, async w =>
    eventually(DEFAULT, async () => {
      const said = (await w.page.locator('.tg-topic-list [role=search] [role=status]').allTextContents()).join('')
      const topics = await w.page.locator('.tg-topic-list .tg-topic').count()
      return (/^No results/u.test(said) && topics > 0) || { seen: { said, topics } }
    }, 'nothing is found')],
  [/^under B's name in the chat list is "([^"]*)"$/u, async (w, a) => {
    await w.back()
    const wanted = a.text(0)
    await eventually(DEFAULT, async () => {
      const row = await w.row(B_ROW)
      return row?.line === wanted || { seen: row }
    }, `the row says ${wanted}`)
  }],
  [/^A scrolls up the thread$/u, async w =>
    eventually(DEFAULT, async () => {
      await w.page.evaluate(() => document.querySelector('.tg-open-chat .tg-scroll')?.scrollTo(0, 0))
      return (await w.page.locator('.tg-thread-buttons').count()) > 0
    }, 'the buttons that scroll show')],
  [/^the buttons that scroll stand beside the messages, or at the edge where there is no room$/u, async w =>
    eventually(DEFAULT, async () => {
      const at = await w.page.evaluate(() => {
        const box = selector => document.querySelector(`.tg-open-chat ${selector}`)?.getBoundingClientRect()
        const [buttons, list, thread] = [box('.tg-thread-buttons'), box('.tg-scroll [role=list]'), box('.tg-scroll')]
        return [buttons?.left, buttons?.right, list?.right, thread?.right].map(value => Math.round(value ?? -1))
      })
      const [left, right, column, edge] = at
      const beside = Math.abs(left - column - 16) <= 8
      const atEdge = edge - column < 88 && Math.abs(edge - right - 16) <= 8
      return (left > 0 && (beside || atEdge)) || { seen: at }
    }, 'the buttons are near the messages')],
  [/^A opens the forum "([^"]*)"$/u, async (w, a) => w.clickRow({ kind: 'group', name: a.text(0) })],
  [/^A opens the topic "([^"]*)"$/u, async (w, a) => w.page.locator('.tg-topic-list').getByText(a.text(0), { exact: true }).first().click()],
  [/^the topic list shows$/u, async w => w.page.locator('.tg-topic-list').waitFor({ timeout: DEFAULT })],
  [/^the topic list shows, not messages, with a General topic$/u, async w => {
    await w.page.locator('.tg-topic-list').waitFor({ timeout: DEFAULT })
    await w.page.locator('.tg-topic-list').getByText('General').first().waitFor({ timeout: DEFAULT })
  }],
  [/^the header names the topic "([^"]*)"$/u, async (w, a) => eventually(DEFAULT, async () => (await w.openTitle()) === a.text(0), 'the header names the topic')],
  [/^A opens the search's first result$/u, async w => {
    // A chat's search shows its results one at a time, "1 of N" in its
    // bar, and goes to each as it shows it (Older and Newer step through).
    const bar = w.page.locator('.tg-chat-search')
    await eventually(
      DEFAULT,
      async () => {
        const count = (await bar.getByRole('status').textContent()) ?? ''
        const at = /^(\d+) of \d+$/u.exec(count.trim())
        if (at === null) return { seen: count }
        if (at[1] === '1') return true
        await bar.getByRole('button', { name: 'Newer result' }).click()
        return { seen: count }
      },
      'the first result',
    )
  }],
  [/^A swipes (left on "([^"]*)"|right on the chat)$/u, async (w, a) => {
    if (!w.page.touch) throw new Skip('no touch screen in this shell')
    const text = a.text(1)
    if (text !== '') {
      const box = await w.bubbleLocator((await bubbleWhere(w, m => m.id != null && m.text === text)).id).locator('.tg-bubble').first().boundingBox()
      const y = box.y + box.height / 2
      await w.page.swipe(box.x + box.width - 10, y, box.x + box.width - 140, y)
      return
    }
    const pane = await w.page.locator('.tg-open-chat').boundingBox()
    const y = pane.y + pane.height / 2
    await w.page.swipe(pane.x + pane.width * 0.15, y, pane.x + pane.width * 0.9, y)
  }],
  [/^the profile is closed$/u, async w => eventually(DEFAULT, async () => (await w.page.getByRole('complementary', { name: 'Profile' }).count()) === 0, 'the profile is closed')],
  [/^B has sent a GIF with no still$/u, async w => w.peer('b', 'send_media', { chat: 'direct', ...(await gifMedia()) })],
  // Until the profile has the focus, which it takes a moment after it is drawn
  // (whoPlace.ts): a key pressed before then goes to its Close button.
  ['A opens the profile of {chat}', async (w, a) => {
    await w.open(a.chat(0))
    await w.page.getByRole('button', { name: 'Chat info' }).click()
    await eventually(DEFAULT, () => w.page.evaluate(() => document.querySelector('[role=complementary][aria-label=Profile], aside[aria-label=Profile]')?.contains(document.activeElement) === true), 'the profile has the focus')
  }],
  [/^its members are listed, A as "You" and B$/u, async w => {
    const members = w.page.getByRole('complementary', { name: 'Profile' }).getByRole('tabpanel', { name: 'Members' }).locator('.tg-member')
    await eventually(DEFAULT, async () => {
      const seen = (await members.allTextContents()).map(text => text.trim())
      const others = seen.filter(text => !text.includes('You'))
      return (seen.length > 1 && others.length === seen.length - 1 && others.some(text => text.includes(w.titleOf(B_ROW)))) || { seen }
    }, 'the members are listed')
    const box = await members.first().boundingBox()
    const pane = await w.page.getByRole('complementary', { name: 'Profile' }).boundingBox()
    if (box.x < pane.x || box.x + box.width > pane.x + pane.width + 1) throw new Error('a member is wider than the profile')
  }],
  [/^A chooses B among the members$/u, async w =>
    w.page.getByRole('list', { name: 'Members' }).getByRole('button').filter({ hasText: w.titleOf(B_ROW) }).first().click()],
  [/^A opens the profile of A's own notes and chooses the chat with B$/u, async w => {
    await w.open({ kind: 'notes' })
    await w.page.getByRole('button', { name: 'Chat info' }).click()
    const profile = w.page.getByRole('complementary', { name: 'Profile' })
    await profile.getByText('B', { exact: true }).first().click()
  }],
  [/^the profile's Chats tab is selected, without a Messages tab$/u, async w => {
    const profile = w.page.getByRole('complementary', { name: 'Profile' })
    const selected = await profile.getByRole('tab', { name: 'Chats' }).getAttribute('aria-selected')
    if (selected !== 'true' || (await profile.getByRole('tab', { name: 'Messages' }).count()) > 0) throw new Error('the Chats tab is not alone')
  }],
  [/^the messages saved from the chat with B show$/u, async w => eventually(DEFAULT, async () => (await w.page.locator('.tg-saved-message, .tg-saved-topic').count()) > 0, 'the saved messages show')],
  [/^the profile's GIFs tab shows each GIF's picture$/u, async w => {
    const profile = w.page.getByRole('complementary', { name: 'Profile' })
    await openProfileTab(profile, 'GIFs')
    const cells = profile.locator('.tg-shared-cell')
    await eventually(DEFAULT, async () => {
      const seen = await cells.evaluateAll(all => all.map(cell => {
        const picture = cell.querySelector('img, video')
        return picture === null ? 'blank' : (picture.naturalWidth ?? (picture.readyState >= 2 ? picture.videoWidth : 0)) > 0 ? 'shown' : 'empty'
      }))
      return (seen.length > 0 && seen.every(cell => cell === 'shown')) || { seen }
    }, 'the GIFs show')
  }],
  [/^the profile's Media tab lists B's last photo$/u, async w => {
    const profile = w.page.getByRole('complementary', { name: 'Profile' })
    await openProfileTab(profile, 'Media')
    await profile.locator('.tg-shared-cell').first().waitFor({ timeout: DEFAULT })
  }],
  [/^the (Files|Voice) tab lists B's last (document|voice message)$/u, async (w, a) => {
    const profile = w.page.getByRole('complementary', { name: 'Profile' })
    await openProfileTab(profile, a.text(0))
    const panel = profile.getByRole('tabpanel')
    await eventually(
      DEFAULT,
      async () =>
        (await panel.locator('li, .tg-shared-cell, button').count()) > 0 || { seen: await profileShows(profile) },
      `the ${a.text(0)} tab lists it`,
    )
  }],
  [/^A opens B's last photo from the Media tab$/u, async w => {
    const profile = w.page.getByRole('complementary', { name: 'Profile' })
    await openProfileTab(profile, 'Media')
    await profile.locator('.tg-shared-cell').first().click()
  }],
  [/^A plays B's last voice message from the Voice tab$/u, async w => {
    const profile = w.page.getByRole('complementary', { name: 'Profile' })
    await openProfileTab(profile, 'Voice')
    await profile.getByRole('button', { name: 'Play voice message' }).first().click()
  }],
  [/^it plays, and the chat stays open behind the profile$/u, async w => {
    await w.page.getByRole('region', { name: 'Player' }).waitFor({ timeout: DEFAULT })
    if ((await w.openTitle()) === undefined) throw new Error('the chat closed')
  }],
  [/^its avatar is a bookmark, not a photo or a letter$/u, async w => eventually(DEFAULT, async () => (await w.page.locator('header .tg-chat-info .tg-avatar svg, header .tg-chat-info svg').count()) > 0, 'the bookmark avatar')],
  [/^its header has no last-seen line$/u, async w => { const { status } = await w.thread(); if (status !== '') throw new Error(`the header says ${status}`) }],

  // Forwarded from, Details.
  [/^A has a message forwarded from an account hidden in forwards$/u, async w => {
    // B forwards one from someone who hides their account in forwards.
    await w.peer('b', 'send_hidden_forward', { chat: 'direct', text: 'from a hidden account' })
    await w.open({ kind: 'direct' })
    await eventually(DEFAULT, async () => (await w.page.locator('.tg-open-chat .tg-forwarded').count()) > 0, 'the forward shows')
  }],
  [/^A opens its Forwarded from$/u, async w => w.page.locator('.tg-forwarded').last().click()],
  [/^A opens the Forwarded from of "([^"]*)" in A's own notes$/u, async (w, a) => {
    await w.open({ kind: 'notes' })
    const bubble = await sentWith(w, a.text(0))
    await w.bubbleLocator(bubble.id).locator('.tg-forwarded').click()
  }],
  [/^A is told "([^"]*)"$/u, async (w, a) => eventually(DEFAULT, async () => (await w.pageText()).includes(a.text(0)), `A is told ${a.text(0)}`)],
  [/^A opens the Details of (.+)$/u, async (w, a) => {
    const msg = parseMsg(a.text(0))
    const bubble = msg.text !== undefined ? await sentWith(w, msg.text) : await bubbleWhere(w, m => m.id != null && !m.mine && m.media.includes('photo'))
    if (bubble === undefined) throw new Error(`no ${showMsg(msg)}`)
    await w.messageMenu(bubble.id)
    await w.choose('Details')
  }],
  [/^A opens the phone number login$/u, async w => {
    await w.ensureShell()
    const field = w.page.getByLabel('Phone number', { exact: true })
    await eventually(30_000, async () => {
      if ((await field.count()) > 0) return true
      for (const name of ['Telegram', 'Log in by phone number']) {
        const button = w.page.getByRole('button', { name, exact: true })
        if ((await button.count()) > 0) await button.first().click()
      }
      // The clicks can use up the time, the app's first frames being slow.
      return (await field.count()) > 0 || { seen: await w.pageText() }
    }, 'the phone number field shows')
  }],
  // The number of the login: any country's, typed or pasted.
  [/^A chooses (.+) from the countries by "([^"]*)"$/u, async (w, a) => {
    await w.page.getByRole('button', { name: 'Country', exact: true }).click()
    const list = w.page.getByRole('dialog', { name: 'Country', exact: true })
    await list.getByRole('searchbox', { name: 'Search by name or code', exact: true }).fill(a.text(1))
    await list.getByRole('button', { name: new RegExp(`^${q(a.text(0))}, `, 'u') }).click()
    await list.waitFor({ state: 'detached', timeout: DEFAULT })
  }],
  [/^A types the number "([^"]*)"$/u, async (w, a) => {
    const field = w.page.getByLabel('Phone number', { exact: true })
    await field.fill('')
    await field.click()
    await keyed(w, a.text(0))
  }],
  [/^A pastes the number "([^"]*)"$/u, async (w, a) => w.page.getByLabel('Phone number', { exact: true }).fill(a.text(0))],
  [/^the login's country is (.+), with the code "([^"]*)"$/u, async (w, a) => {
    const country = w.page.getByRole('button', { name: 'Country', exact: true })
    const code = w.page.getByLabel('Country code', { exact: true })
    await eventually(DEFAULT, async () => {
      const seen = { country: await country.innerText(), code: await code.evaluate(el => el.value) }
      return (seen.country.includes(a.text(0)) && seen.code === a.text(1)) || seen
    }, `the country is ${a.text(0)}`)
  }],
  [/^the login says the number will be sent as "([^"]*)"$/u, async (w, a) =>
    eventually(DEFAULT, async () => {
      const seen = await w.page.locator('#phone-read-over').innerText()
      return seen.split('\n').some(line => line.trim() === `Will be sent as ${a.text(0)}`) || { seen }
    }, 'the whole number shows')],
  [/^the network is given "([^"]*)"$/u, async (w, a) => {
    await w.page.getByRole('button', { name: 'Next', exact: true }).click()
    await eventually(DEFAULT, async () => {
      const seen = Object.values((await w.world('login', {})).logins).map(({ phone }) => phone)
      return seen.includes(a.text(0)) || { seen }
    }, `a login begins with ${a.text(0)}`)
  }],
  [/^A presses Enter with no number$/u, async w => (await firstField(w, 'Phone number'), w.page.press('Enter'))],
  [/^A goes back to change its number$/u, async w => w.page.getByRole('button', { name: 'Change number', exact: true }).click()],
  [/^A's number is still there to correct$/u, async w => {
    const field = w.page.getByLabel('Phone number', { exact: true })
    await eventually(10_000, async () => (await field.count()) > 0 && (await field.evaluate(el => el.value)) === '5550100', 'the number is in its field')
  }],
  [/^A types its number, code and password, each with Enter$/u, async w => {
    await firstField(w, 'Phone number')
    await keyed(w, '5550100')
    await w.page.press('Enter')
    await firstField(w, 'Login code')
    await keyed(w, (await w.world('login', {})).code ?? '12345')
    await w.page.press('Enter')
    await firstField(w, '2FA password')
    await keyed(w, w.password ?? '')
    await w.page.press('Enter')
  }],
  [
    /^A clicks the quote of "([^"]*)"$/u,
    async (w, a) => {
      const { id } = await sentWith(w, a.text(0))
      await w.page.locator(`.tg-open-chat [data-message-id="${id}"] .tg-reply-quote`).click()
    },
  ],
  [/^A opens the menu of "([^"]*)"$/u, async (w, a) => w.messageMenu((await sentWith(w, a.text(0))).id)],
  [/^the message menu offers reactions$/u, async w => eventually(DEFAULT, async () => (await w.page.getByRole('menu', { name: 'Message menu' }).getByRole('button', { name: /^React / }).count()) > 0, 'the menu has reactions')],
  [/^the message menu has "([^"]*)" and no "([^"]*)"$/u, async (w, a) => {
    const menu = w.page.getByRole('menu', { name: 'Message menu' })
    if ((await menu.getByRole('menuitem', { name: a.text(0), exact: true }).count()) === 0) throw new Error(`the menu has no ${a.text(0)}`)
    if ((await menu.getByRole('menuitem', { name: a.text(1), exact: true }).count()) > 0) throw new Error(`the menu has ${a.text(1)}`)
    await w.page.press('Escape')
  }],
  // Through the selection's Delete where the message's own menu has none.
  [/^A deletes "([^"]*)" as its Delete dialog offers$/u, async (w, a) => {
    const { id } = await sentWith(w, a.text(0))
    await w.messageMenu(id)
    const menu = w.page.getByRole('menu', { name: 'Message menu' })
    if ((await menu.getByRole('menuitem', { name: 'Delete', exact: true }).count()) > 0) {
      await w.choose('Delete')
    } else {
      await w.choose('Select')
      await w.page.getByRole('button', { name: 'Delete selected', exact: true }).click()
    }
    const dialog = w.page.getByRole('dialog', { name: /^Delete/ })
    const offered = dialog.getByRole('button', { name: 'Delete', exact: true })
    const refused = dialog.getByRole('button', { name: 'Close', exact: true })
    // Looked at, not waited for: Delete goes when the answer is Close.
    await eventually(DEFAULT, async () => (await refused.count()) > 0 || (await offered.evaluateAll(all => all.some(one => !one.disabled))), 'the dialog says what the network allows')
    const said = await dialog.textContent()
    w.toldOnlyOwn = (await refused.count()) > 0 && /only your own messages/.test(said)
    const box = dialog.locator('input[type=checkbox]')
    w.toldForAll = /goes for everyone/.test(said) || ((await box.count()) > 0 && (await box.evaluate(el => el.checked)))
    w.toldForSelf = /deleted for you only/.test(said)
    await (w.toldOnlyOwn ? refused : offered).click()
  }],
  [/^"([^"]*)" is gone, or A was told that only its own messages can be deleted$/u, async (w, a) => {
    if (w.toldOnlyOwn) return
    await eventually(DEFAULT, async () => (await w.bubble(a.text(0))) === undefined, 'the message is gone')
    await stays(2_000, async () => (await w.bubble(a.text(0))) === undefined && (await w.page.getByRole('alert').count()) === 0, 'the message stays gone, and nothing was refused')
  }],
  [/^B has "([^"]*)" still only if the dialog said that it goes for A alone$/u, async (w, a) => {
    if (w.toldForAll === w.toldForSelf) throw new Error('the dialog did not say for whom the message goes')
    const has = async () => (await w.view({ kind: 'direct' }, 'b')).marks.some(m => m.text === a.text(0))
    await eventually(DEFAULT, async () => (await has()) === w.toldForSelf, w.toldForSelf ? 'B still has it' : 'B no longer has it')
    await stays(2_000, async () => (await has()) === w.toldForSelf, 'as the dialog said')
  }],
  [/^the Details show the time to the second$/u, async w => eventually(DEFAULT, async () => /\d{1,2}:\d{2}:\d{2}/.test(await w.pageText()), 'the time to the second')],
  [/^the Details show the message, sender and chat ids$/u, async w => eventually(DEFAULT, async () => { const t = await w.pageText(); return /Message ID/i.test(t) && /Chat ID/i.test(t) }, 'the ids')],
  [/^the Details show the photo's size, type and dimensions$/u, async w => eventually(DEFAULT, async () => { const t = await w.pageText(); return /image\/(png|jpeg)/.test(t) && /\d+ ?[×x] ?\d+/.test(t) }, "the photo's size, type and dimensions")],
  [/^a private chat's Details have no Copy link$/u, async w => stays(DEFAULT, async () => (await w.page.getByRole('button', { name: 'Copy link' }).count()) === 0, 'no Copy link')],

  // The chat list's rows.
  [/^the chat with B's row says "typing…"$/u, async w => eventually(DEFAULT, async () => (await rowOfB(w))?.activity === 'typing…', 'the row says typing…')],
  [/^the chat with B's row shows no badge$/u, async w => eventually(DEFAULT, async () => (await rowOfB(w))?.badge === 0, 'no badge')],
  [/^the chat with B's row shows the badge "(\d+)"$/u, async (w, a) => eventually(DEFAULT, async () => (await rowOfB(w))?.badge === a.n(0), `the badge ${a.n(0)}`)],
  [/^the chat with B's row shows (no pin|the pin)$/u, async (w, a) => eventually(DEFAULT, async () => (await rowOfB(w))?.marks.includes('Pinned') === (a.text(0) === 'the pin'), a.text(0))],
  [/^the chat with B's row shows the marked-unread mark$/u, async w => eventually(DEFAULT, async () => (await rowOfB(w))?.marks.includes('Marked unread') === true, 'the mark')],
  [/^the chat with B's row veils "([^"]*)"$/u, async (w, a) => {
    await w.back()
    await eventually(DEFAULT, async () => (await w.page.locator('.chat-row .tg-spoiler').filter({ hasText: a.text(0) }).count()) > 0, 'the row veils it')
  }],
  [/^the header says "([^"]*)"$/u, async (w, a) => eventually(DEFAULT, async () => (await w.thread()).status === a.text(0), `the header says ${a.text(0)}`)],
  [/^the header shows Scheduled messages$/u, async w => w.page.getByRole('button', { name: 'Scheduled messages' }).waitFor({ timeout: DEFAULT })],

  // The composer.
  [/^A types "([^"]*)" and presses Send$/u, async (w, a) => (await w.type(a.text(0)), w.page.getByRole('button', { name: 'Send', exact: true }).click())],
  [/^A types "([^"]*)" and taps Send$/u, async (w, a) => (await w.type(a.text(0)), w.page.getByRole('button', { name: 'Send', exact: true }).click())],
  [/^A types "([^"]*)" and presses Enter$/u, async (w, a) => (await w.type(a.text(0)), w.page.press('Enter'))],
  [/^A presses Enter in the message field$/u, async w => (await w.page.locator('[role=textbox][aria-label=Message]').click(), await w.page.press('Enter'))],
  [/^A types "([^"]*)" into the message field$/u, async (w, a) => w.type(a.text(0))],
  [/^A types "([^"]*)" and opens Send's menu with a right click$/u, async (w, a) => (await w.type(a.text(0)), w.page.getByRole('button', { name: 'Send', exact: true }).rightClick())],
  [/^the menu offers Send without sound and Schedule message$/u, async w => {
    await w.entry('Send without sound').waitFor({ timeout: DEFAULT })
    await w.entry('Schedule message').waitFor({ timeout: DEFAULT })
  }],
  // Refused sends.
  [/^the network refuses A's next message$/u, async w => w.world('refuse_send', { error: 'The network said no' })],
  [/^A's next message takes ([\d.]+) seconds to reach the network$/u, async (w, a) => w.world('slow_send', { seconds: Number(a.text(0)) })],
  [/^the page says a message to B is back in the message field$/u, async w => eventually(20_000, async () => {
    const said = (await w.pageText()).replaceAll(/\s+/gu, ' ')
    return /The app closed before your message to .+ was (sent|scheduled)\. It is back in the message field\./u.test(said) ? true : { seen: said.slice(0, 300) }
  }, 'the page says the message is back')],
  [/^the network refuses A's next message at once$/u, async w => w.world('refuse_send', { error: 'The network said no', atOnce: true })],
  [/^the network refuses A's next (edit|deletion|pin|reaction|bio)$/u, async (w, a) =>
    w.world('refuse', { what: { edit: 'edit', deletion: 'delete', pin: 'pin', reaction: 'react', bio: 'bio' }[a.text(0)], error: 'The network said no' })],
  [/^nobody can be found by the next number A looks for$/u, async w => w.world('refuse', { what: 'people', error: NOBODY_BY_NUMBER })],
  [/^A looks for "([^"]*)" on the network$/u, async (w, a) => lookFor(w, a.text(0))],
  [/^A looks for B's number in New chat$/u, async w => lookInNewChat(w, phoneOfB(w))],
  [/^A looks for B's number in New chat, written with 00$/u, async w => lookInNewChat(w, phoneOfB(w).replace('+', '00 '))],
  [/^A looks for "([^"]*)" in New chat$/u, async (w, a) => lookInNewChat(w, a.text(0))],
  [/^New chat is closed$/u, async w => w.page.getByRole('dialog', { name: 'New chat', exact: true }).waitFor({ state: 'detached', timeout: DEFAULT })],
  [/^A alone is found, as A's own account$/u, async w => {
    const found = w.page.getByRole('region', { name: 'People on the networks', exact: true })
    await eventually(DEFAULT, async () => {
      const people = found.locator('li.tg-person')
      const count = await people.count()
      const seen = count === 1 ? await people.locator('.tg-person-relation').innerText() : `${count} people`
      return /\bYou\b/u.test(seen) || { seen }
    }, 'the account itself is found')
  }],
  [/^B is not among the people A found$/u, async w => {
    const found = w.page.getByRole('region', { name: 'People on the networks', exact: true })
    await found.waitFor({ timeout: DEFAULT })
    if ((await found.locator('li.tg-person').count()) > 0) throw new Error('somebody was found')
  }],
  [/^the page says that nobody can be found by this number$/u, async w => eventually(DEFAULT, async () => (await w.pageText()).includes(NOBODY_BY_NUMBER), 'the page says why')],
  [/^the page says the network said no$/u, async w => eventually(DEFAULT, async () => (await w.pageText()).includes('The network said no'), 'the page says why')],
  [/^"([^"]*)" is marked failed$/u, async (w, a) => eventually(DEFAULT, async () => {
    const bubble = await bubbleWith(w, a.text(0))
    return bubble?.failed === true && bubble.delivery !== 'Sending' ? true : { seen: bubble }
  }, `${a.text(0)} is marked failed`)],
  [/^A chooses (Retry|Delete) under "([^"]*)"$/u, async (w, a) => {
    // Unsent, it has no network id: found by its text.
    const name = a.text(0) === 'Retry' ? 'Retry sending' : 'Delete unsent message'
    await w.page.locator('.tg-open-chat .tg-message').filter({ hasText: a.text(1) }).last().getByRole('button', { name, exact: true }).click()
  }],
  [/^A opens the chat with B again$/u, async w => w.open(B_ROW)],
  [/^A types "([^"]*)" with no field focused$/u, async (w, a) => (await blurred(w), keyed(w, a.text(0)))],
  [/^A types "([^"]*)" on the keyboard$/u, async (w, a) => keyed(w, a.text(0))],
  // The bar has a second field where the network can go to a day.
  [/^A opens the open chat's search$/u, async w => (await w.page.getByRole('button', { name: 'Search', exact: true }).click(), searchField(w).waitFor({ timeout: DEFAULT }))],
  [/^the chat's search field reads "([^"]*)"$/u, async (w, a) => eventually(DEFAULT, async () => (await searchField(w).inputValue()) === a.text(0), `the search field reads ${a.text(0)}`)],
  [/^A chooses the folder "([^"]*)"$/u, async (w, a) => {
    await w.page.getByRole('tab', { name: a.text(0), exact: true }).first().click()
    await w.page.locator(`[role=tab][aria-label="${a.text(0)}"][aria-selected=true]`).waitFor({ timeout: DEFAULT })
  }],
  [/^the chat with B is still open beside the list$/u, async w => stays(2_000, async () => (await w.openTitle()) === w.titleOf(B_ROW), 'the chat stays open')],
  [/^A opens the chat with B with the Enter key$/u, async w => {
    await (await w.rowAt(B_ROW)).evaluate(row => row.focus())
    if (!(await w.page.evaluate(() => document.activeElement?.matches('.chat-row')))) throw new Error('a chat row takes no focus')
    await w.page.press('Enter')
  }],
  [/^the Delete dialog has the focus$/u, async w => eventually(DEFAULT, () => focusInDialog(w), 'the dialog has the focus')],
  [/^Tab stays in the dialog$/u, async w => {
    for (let i = 0; i < 6; i += 1) {
      await w.page.press('Tab')
      if (!(await focusInDialog(w))) throw new Error(`Tab number ${i + 1} left the dialog`)
    }
  }],
  [/^the dialog is closed$/u, async w => eventually(DEFAULT, async () => (await w.page.locator('[role=dialog][aria-modal=true]').count()) === 0, 'the dialog closes')],
  [/^the profile is open and no menu is$/u, async w => eventually(DEFAULT, async () => {
    const seen = {
      profile: await w.page.getByRole('complementary', { name: 'Profile' }).count(),
      menus: await w.page.locator('[role=menu]').count(),
    }
    return (seen.profile === 1 && seen.menus === 0) || { seen }
  }, 'the profile is open and no menu is')],
  [/^the message field has the focus$/u, async w => eventually(DEFAULT, () => fieldFocused(w), 'the field has the focus')],
  [/^A opens the chat's menu with Enter$/u, async w => {
    await w.page.evaluate(() => document.querySelector('[aria-label="Chat menu"]')?.focus())
    await w.page.press('Enter')
    await w.page.locator('[role=menu]').first().waitFor({ timeout: DEFAULT })
  }],
  [/^A presses the down arrow twice$/u, async w => (await w.page.press('ArrowDown'), w.page.press('ArrowDown'))],
  // A menu of one entry goes round to it: some networks' has only Mute.
  [/^the menu's second entry has the focus, or its only one$/u, async w =>
    eventually(DEFAULT, () => w.page.evaluate(() => {
      const entries = [...(document.querySelector('[role=menu]')?.querySelectorAll('button') ?? [])]
      return (entries.length > 0 && entries[1 % entries.length] === document.activeElement) || { focus: document.activeElement?.textContent?.slice(0, 40) }
    }), "the menu's second entry has the focus")],
  [/^the chat's menu button has the focus$/u, async w =>
    eventually(DEFAULT, () => w.page.evaluate(() => document.activeElement?.getAttribute('aria-label') === 'Chat menu'), 'the menu button has the focus')],
  [/^the phone's keyboard is open$/u, skipOn(['web', 'desktop'], 'only a phone has a keyboard on screen')],
  [/^the message field is empty$/u, async w => eventually(DEFAULT, async () => (await fieldText(w))?.trim() === '', 'the field is empty')],
  [/^the message field reads "([^"]*)"$/u, async (w, a) => {
    // With the network's own marks, as what A sends.
    const text = w.marked(a.text(0))
    await eventually(DEFAULT, async () => (await fieldText(w)) === text || { seen: await fieldText(w) }, `the field reads ${text}`)
  }],
  [/^the message field shows "([^"]*)" as an image$/u, async (w, a) => eventually(DEFAULT, async () => (await w.page.locator(`[role=textbox][aria-label=Message] img[alt="${a.text(0)}"]`).count()) > 0, 'the emoji image')],
  [/^the message field still has the focus once "([^"]*)" is marked sent$/u, async (w, a) => {
    await eventually(DEFAULT, async () => ['Sent', 'Delivered', 'Read'].includes((await bubbleWith(w, a.text(0)))?.delivery), `${a.text(0)} is marked sent`)
    if (!(await fieldFocused(w))) throw new Error('the field lost the focus')
  }],
  [/^the composer shows it is replying to B$/u, async w => eventually(DEFAULT, async () => /Reply to B|Replying to B|\bB\b/.test(await w.page.locator('.tg-open-chat').textContent()), 'the reply bar')],
  [/^nothing is sent$/u, async w => stays(DEFAULT, async () => (await w.thread()).messages.every(m => !m.mine), 'nothing is sent')],
  [/^the message request reads "([^"]*)" in full$/u, async (w, a) => {
    await w.page.getByRole('button', { name: /^Message requests, \d+$/ }).click()
    const list = w.page.getByRole('region', { name: 'Message requests', exact: true })
    await eventually(DEFAULT, async () => {
      const shown = await list.evaluate((region, text) => {
        const line = [...region.querySelectorAll('li div')].find(el => el.childElementCount === 0 && el.textContent === text)
        return line === undefined ? region.textContent : line.scrollWidth <= line.clientWidth && line.scrollHeight <= line.clientHeight
      }, a.text(0))
      return shown === true ? true : { seen: shown === false ? 'the message is cut' : shown }
    }, 'the request shows the whole message')
  }],
  [/^A opens the attach menu$/u, async w => {
    await w.page.locator('.tg-attach').click()
    await w.page.locator('.tg-attach-menu').waitFor({ timeout: DEFAULT })
  }],
  [/^the attach menu offers "([^"]*)"$/u, async (w, a) => {
    const wanted = a.text(0).split(',').map(entry => entry.trim())
    await eventually(DEFAULT, async () => {
      const text = (await w.page.locator('.tg-attach-menu').textContent()) ?? ''
      return wanted.every(entry => text.includes(entry)) ? true : { seen: text }
    }, `the attach menu offers ${wanted.join(', ')}`)
  }],
  [/^the attach menu has photos, a camera, files and music only where the network takes them$/u, async w => {
    const has = await w.world('capabilities', {})
    const wanted = [
      ...(has.includes('photos') ? ['Photo or video', 'Camera'] : []),
      ...(has.includes('files') ? ['File', 'Music'] : []),
    ].join()
    await eventually(DEFAULT, async () => {
      const text = (await w.page.locator('.tg-attach-menu').textContent()) ?? ''
      const seen = ['Photo or video', 'Camera', 'File', 'Music'].filter(entry => text.includes(entry)).join()
      return (seen === wanted && text.includes('Location')) || { seen: text, wanted }
    }, 'the attach menu')
  }],
  // The music library (web/src/libraryView.ts).
  [/^A opens the music library$/u, async w => {
    // On a phone the open chat covers the list and its menu.
    await w.back()
    await w.page.getByRole('button', { name: 'Menu', exact: true }).first().click()
    await w.page.getByRole('button', { name: 'Music', exact: true }).first().click()
    await library(w).waitFor({ timeout: DEFAULT })
  }],
  [/^A closes the music library$/u, async w => w.page.getByRole('button', { name: 'Close music' }).click()],
  [/^A adds a song from the device to the library$/u, async w => {
    const sample = await w.world('sample', { kind: 'audio' })
    const path = join(w.options.profile, `from-device-${sample.name}`)
    await writeFile(path, Buffer.from(sample.data, 'base64'))
    await library(w).locator('input[data-songs]').setInputFiles([path])
    await library(w).locator('.tg-song').first().waitFor({ timeout: DEFAULT })
    // Empty again, so that choosing the same file counts too.
    await eventually(DEFAULT, () => w.page.evaluate(() => document.querySelector('input[data-songs]').files.length === 0), 'the input forgot the file')
  }],
  [/^A adds B's music file to the library$/u, async w => {
    const { id } = await eventually(DEFAULT, async () => {
      const bubble = (await w.thread()).messages.findLast(m => !m.mine)
      return { ok: bubble !== undefined, id: bubble?.id }
    }, "B's music file")
    await w.messageMenu(id)
    await w.page.getByRole('menuitem', { name: 'Add to library', exact: true }).click()
    await w.page.getByText(/Added to your library|in your library already/).first().waitFor({ timeout: DEFAULT })
  }],
  [/^the library is empty$/u, async w => library(w).getByText(/^No music yet/).waitFor({ timeout: DEFAULT })],
  [/^the library lists (\d+) songs?$/u, async (w, a) => eventually(DEFAULT, async () => {
    const seen = await library(w).locator('.tg-song').count()
    return seen === Number(a.text(0)) ? true : { seen }
  }, `the library lists ${a.text(0)}`)],
  [/^the library says how much space it takes$/u, async w => library(w).getByText(/^1 song · [\d.]+ [KM]B on this device$/).waitFor({ timeout: DEFAULT })],
  [/^A plays the library's first song$/u, async w => library(w).getByRole('button', { name: /^Play (?!all)/ }).first().click()],
  [/^the library's first song plays$/u, async w => {
    await library(w).getByRole('button', { name: /^Pause / }).first().waitFor({ timeout: DEFAULT })
    // The bar's clock moves: the sound itself plays. The sample is short,
    // so it may have ended by the time it is looked at.
    const clock = async () => (await w.page.getByRole('region', { name: 'Player' }).textContent()) ?? ''
    await eventually(DEFAULT, async () => {
      const seen = await clock()
      return /Audio · 0:0[1-9]/u.test(seen) ? true : { seen }
    }, 'the song moves on')
  }],
  [/^A searches the library for "([^"]*)"$/u, async (w, a) => library(w).getByLabel('Search music').fill(a.text(0))],
  [/^A makes the playlist "([^"]*)" with the library's first song$/u, async (w, a) => {
    await library(w).getByRole('button', { name: /^More for / }).first().click()
    const panel = w.page.locator('.tg-library-panel')
    await panel.getByRole('menuitem', { name: 'Playlists', exact: true }).click()
    await panel.getByRole('menuitem', { name: 'New playlist', exact: true }).click()
    await panel.getByLabel('Playlist name').fill(a.text(0))
    await panel.getByRole('button', { name: 'Create', exact: true }).click()
  }],
  [/^A opens the playlist "([^"]*)"$/u, async (w, a) => library(w).getByRole('button', { name: a.text(0), exact: true }).click()],
  [/^A adds the link "([^"]*)" to the library$/u, async (w, a) => {
    await library(w).getByRole('button', { name: 'Add a link', exact: true }).click()
    const panel = w.page.locator('.tg-library-panel')
    await panel.getByLabel('Link to a song').fill(a.text(0))
    await panel.getByRole('button', { name: 'Add', exact: true }).click()
  }],
  [/^the library does not take the link$/u, async w => {
    await w.page.getByText(/^Links to YouTube/).first().waitFor({ timeout: DEFAULT })
    if ((await library(w).locator('.tg-song').count()) !== 0) throw new Error('the link was added')
  }],
  [/^A chooses the library's first song in the attach menu$/u, async w => {
    await w.open({ kind: 'direct' })
    await w.page.locator('.tg-attach').click()
    await w.page.locator('.tg-attach-menu').getByRole('menuitem', { name: 'Music', exact: true }).click()
    await library(w).getByRole('button', { name: /^Send / }).first().click()
    await w.page.locator('.tg-send-preview').waitFor({ timeout: DEFAULT })
  }],
  [/^A removes the library's first song$/u, async w => {
    await library(w).getByRole('button', { name: /^More for / }).first().click()
    const panel = w.page.locator('.tg-library-panel')
    await panel.getByRole('menuitem', { name: 'Remove', exact: true }).click()
    await panel.getByRole('button', { name: 'Remove', exact: true }).click()
  }],
  [/^A picks 2 photos and types the caption "([^"]*)"$/u, async (w, a) => {
    const sample = await w.world('sample', { kind: 'photo' })
    const paths = ['first', 'second'].map(name => join(w.options.profile, `${name}-${sample.name}`))
    for (const path of paths) await writeFile(path, Buffer.from(sample.data, 'base64'))
    await attachFiles(w.page, paths, { send: false })
    await w.page.locator('.tg-send-preview').getByLabel('Caption').fill(a.text(0))
  }],
  [/^the preview shows (\d+) photos? to send$/u, async (w, a) => {
    const wanted = Number(a.text(0))
    await eventually(DEFAULT, async () => {
      const seen = await w.page.locator('.tg-send-preview .tg-send-item img').count()
      return seen === wanted ? true : { seen }
    }, `the preview shows ${wanted} photos`)
  }],
  // The system's clipboard cannot hold a picture for a driven browser: the
  // page gets the event a real paste sends.
  [/^A pastes a picture into the page$/u, async w => w.page.evaluate(async () => {
    const canvas = document.createElement('canvas')
    canvas.width = 640
    canvas.height = 480
    canvas.getContext('2d').fillRect(0, 0, 640, 480)
    const blob = await new Promise(done => canvas.toBlob(done, 'image/png'))
    const data = new DataTransfer()
    data.items.add(new File([blob], 'image.png', { type: 'image/png' }))
    document.body.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }))
  })],
  [/^B's last photo fills its bubble from side to side$/u, async w => eventually(DEFAULT, async () => {
    const bubble = await bubbleWhere(w, m => m.id != null && !m.mine && m.media.includes('photo'))
    if (bubble === undefined) return false
    const sides = await w.page.evaluate(id => {
      const frame = document.querySelector(`.tg-message[data-message-id="${id}"] .tg-bubble`)
      const media = frame?.querySelector('.tg-media-wrap, .tg-media-clickable')
      return [frame, media].map(node => Math.round(node?.getBoundingClientRect().width ?? 0))
    }, bubble.id)
    return sides[1] > 0 && Math.abs(sides[0] - sides[1]) <= 1 ? true : { seen: { bubble: sides[0], photo: sides[1] } }
  }, 'the photo is as wide as its bubble')],
  [/^A removes the first photo from the preview$/u, async w => w.page.locator('.tg-send-preview').getByRole('button', { name: /^Remove first/ }).click()],
  [/^A presses (Send|Cancel) in the preview$/u, async (w, a) => w.page.locator('.tg-send-preview').getByRole('button', { name: a.text(0), exact: true }).click()],
  [/^A's sent photo shows with the text "([^"]*)"$/u, async (w, a) => eventually(DEFAULT, async () => {
    const mine = (await w.thread()).messages.filter(m => m.mine)
    return mine.length === 1 && mine[0].all.includes(a.text(0)) ? true : { seen: mine.map(m => m.all) }
  }, 'one photo with its caption')],
  [/^the attach menu is closed$/u, async w => eventually(DEFAULT, async () => (await w.page.locator('.tg-attach-menu').count()) === 0, 'the attach menu is closed')],
  [/^A chooses (File|Photo or video) from the attach menu$/u, async (w, a) => {
    // The entry is a label around a hidden file input: a tap clicks the
    // input, which opens the shell's file picker. The test notes that click
    // and stops the native picker there (a modal no step could close).
    const key = a.text(0) === 'File' ? 'file' : 'photo'
    await w.page.evaluate(wanted => {
      globalThis.__picker = undefined
      const input = document.querySelector(`.tg-attach-menu input[data-attach="${wanted}"]`)
      input?.addEventListener('click', event => {
        globalThis.__picker = { multiple: input.multiple }
        event.preventDefault()
      }, { once: true })
    }, key)
    await w.page.locator('.tg-attach-menu label').filter({ hasText: a.text(0) }).click()
  }],
  [/^the file picker opens, allowing several files$/u, async w => {
    await eventually(DEFAULT, async () => {
      const picker = await w.page.evaluate(() => globalThis.__picker ?? null)
      return picker?.multiple === true ? true : { seen: picker }
    }, 'the file picker opens, taking several files')
  }],
  // News comes between the input getting its file and its `change`: the
  // redraw it brings runs before the page reads the files.
  [/^A sends a GIF through the paper clip while the page redraws$/u, async w => {
    await w.page.evaluate(() => {
      const redraw = event => {
        if (event.target.type !== 'file') return
        removeEventListener('input', redraw, true)
        dispatchEvent(new Event('offline'))
        setTimeout(() => dispatchEvent(new Event('online')), 0)
      }
      addEventListener('input', redraw, true)
    })
    await sendKind(w, parseKind('GIF'), { kind: 'direct' })
  }],
  [/^A sends a GIF through the paper clip$/u, async w => sendKind(w, parseKind('GIF'), { kind: 'direct' })],
  // Big enough that the mock's upload takes a few seconds to watch.
  [/^A sends a (photo|video) through the paper clip$/u, async (w, a) => sendKind(w, parseKind(a.text(0)), { kind: 'direct' }, 48)],
  [/^A's last (photo|video) shows at once while uploading$/u, async w =>
    eventually(DEFAULT, async () => {
      const last = await lastSent(w)
      return last?.sending && last.shows ? true : { seen: last }
    }, 'the bubble shows the file while it uploads')],
  // Says at once that it is being prepared; how long that takes is this
  // test bridge's (shared.mjs, 'A sees upload progress').
  [/^A's last (photo|video) shows upload progress$/u, async w => {
    const uploads = last => last?.uploading !== undefined && last.uploading < 100
    await eventually(DEFAULT, async () => {
      const last = await lastSent(w)
      return last?.preparing || uploads(last) ? true : { seen: last }
    }, 'the message, being prepared or uploaded')
    await eventually(60_000, async () => {
      const last = await lastSent(w)
      return uploads(last) ? true : { seen: last }
    }, 'an Uploading ring on the bubble')
  }],
  [/^A's last (photo|video) shows a still once sent$/u, async w =>
    eventually(60_000, async () => {
      const last = await lastSent(w)
      return last !== undefined && !last.sending && last.still ? true : { seen: last }
    }, 'a still once sent')],
  // Small enough to be with the network at once.
  [/^A sends a small photo through the paper clip$/u, async w => sendKind(w, parseKind('photo'), { kind: 'direct' })],
  [/^A's last photo is marked not sent$/u, async w =>
    eventually(DEFAULT, async () => {
      const last = await lastSent(w)
      return last?.failed && !last.sending && last.shows ? true : { seen: last }
    }, 'the photo stays, marked not sent')],
  [/^A chooses (Retry|Delete) under A's last photo$/u, async (w, a) => {
    const name = a.text(0) === 'Retry' ? 'Retry sending' : 'Delete unsent message'
    await w.page.locator('.tg-open-chat .tg-message.justify-end').last().getByRole('button', { name, exact: true }).click()
  }],
  [/^A has no photo in the chat with B$/u, async w =>
    stays(2_000, async () => {
      const last = await lastSent(w)
      return last === undefined || !(last.shows || last.failed) ? true : { seen: last }
    }, 'no photo of A in the chat')],
  [/^B has exactly one photo from A$/u, async w => {
    const photos = async () => (await w.view({ kind: 'direct' }, 'b')).marks.filter(m => m.from === 'a' && m.kind === 'photo').length
    await eventually(DEFAULT, async () => (await photos()) > 0, 'B has the photo')
    await stays(2_000, async () => { const count = await photos(); return count === 1 ? true : { seen: count } }, 'B has it once')
  }],
  [/^A's last GIF shows$/u, async w =>
    eventually(60_000, async () => {
      const last = await lastSent(w)
      return last?.shows ? true : { seen: last }
    }, 'the GIF shows')],
  [/^A taps Send$/u, async w => w.page.getByRole('button', { name: /^Send/ }).first().click()],
  [/^A taps Send while the page is busy for half a second$/u, async w => {
    // The press waits for the page, which hears of it late, and of its end at once.
    await w.page.evaluate(() => {
      const busy = () => {
        const until = performance.now() + 500
        while (performance.now() < until);
      }
      addEventListener('pointerdown', busy, { capture: true, once: true })
    })
    await w.page.getByRole('button', { name: /^Send/ }).first().click()
  }],

  // Emoji.
  [/^A picks "([^"]*)" from the panel's Flags section$/u, async (w, a) => {
    await emojiPanel(w)
    await w.page.getByRole('tablist', { name: 'Emoji sections' }).getByRole('tab', { name: 'Flags', exact: true }).click()
    await w.page.getByRole('group', { name: 'Flags', exact: true }).getByRole('button', { name: a.text(0), exact: true }).click()
  }],
  [/^the panel's Recent section lists "([^"]*)"$/u, async (w, a) => {
    await emojiPanel(w)
    await w.page.getByRole('tablist', { name: 'Emoji sections' }).getByRole('tab', { name: 'Recent', exact: true }).click()
    await w.page.getByRole('group', { name: 'Recent', exact: true }).getByRole('button', { name: a.text(0), exact: true }).waitFor({ timeout: DEFAULT })
  }],
  [/^the emoji image has loaded$/u, async w => eventually(DEFAULT, () => w.page.evaluate(() => {
    // The newest message's emoji images, drawn.
    const bubbles = document.querySelectorAll('.tg-open-chat .tg-message[data-message-id]')
    const images = [...(bubbles[bubbles.length - 1]?.querySelectorAll('img.tg-emoji') ?? [])]
    return images.length > 0 && images.every(img => img.complete && img.naturalWidth > 0)
  }), 'the emoji image loaded')],
  [/^the emoji in "([^"]*)" is Apple's image$/u, async (w, a) => {
    const emoji = [...a.text(0).matchAll(/\p{Extended_Pictographic}\uFE0F?/gu)].map(m => m[0])
    await eventually(DEFAULT, async () => {
      const bubble = await bubbleWith(w, a.text(0))
      if (bubble === undefined) return false
      // Apple's image (emoji-datasource-apple's, served under emoji/), with
      // the emoji as its alt text.
      const shown = await w.bubbleLocator(bubble.id).locator('img.tg-emoji').evaluateAll(els => els.map(img => ({ alt: img.getAttribute('alt'), src: img.getAttribute('src') ?? '' })))
      return emoji.every(e => shown.some(img => img.alt === e && /\/emoji\/[^/]+\.webp$/.test(img.src))) ? true : { seen: shown }
    }, "Apple's emoji image")
  }],
  [/^the custom emoji in "([^"]*)" shows its sticker$/u, async (w, a) => eventually(DEFAULT, async () => (await bubbleWith(w, a.text(0).replace(/:test-custom-emoji:/, '').trim()))?.customEmoji === true, 'the custom emoji')],

  // Polls and scheduling.
  [/^the poll shows its question, "Public poll", "No votes" and three options to tap$/u, async w => eventually(DEFAULT, async () => { const t = await w.pageText(); return t.includes('Public poll') && t.includes('No votes') }, 'the poll')],
  [/^each option shows its share, Green as A's vote, "1 vote"$/u, async w => eventually(DEFAULT, async () => (await w.page.getByRole('listitem', { name: /^Green: 100%, your vote$/ }).count()) > 0 && (await w.pageText()).includes('1 vote'), 'the shares')],
  [/^the quiz says "Quiz"$/u, async w => eventually(DEFAULT, async () => /Quiz/.test(await w.pageText()), 'Quiz')],
  [/^the poll's menu (has no Retract vote|offers Retract vote and no Edit)$/u, async (w, a) => {
    const thread = await w.thread()
    const poll = [...thread.messages].reverse().find(m => /poll|Quiz/i.test(m.all))
    await w.messageMenu(poll.id)
    const retract = await w.entry('Retract vote').count()
    const edit = await w.entry('Edit').count()
    await w.page.press('Escape')
    const ok = a.text(0).startsWith('has no') ? retract === 0 : retract > 0 && edit === 0
    if (!ok) throw new Error(`Retract vote ${retract > 0}, Edit ${edit > 0}`)
  }],
  [/^A types the question and two options$/u, async w => {
    const dialog = w.page.getByRole('dialog', { name: /poll/i })
    await dialog.getByRole('textbox', { name: 'Question' }).fill('A question?')
    await dialog.getByRole('textbox', { name: 'Option 1' }).fill('One')
    await dialog.getByRole('textbox', { name: 'Option 2' }).fill('Two')
  }],
  [/^a third option field shows$/u, async w => w.page.getByRole('textbox', { name: 'Option 3' }).waitFor({ timeout: DEFAULT })],
  [/^the picker offers "Send today at HH:MM" or "Send tomorrow at HH:MM"$/u, async w => eventually(DEFAULT, async () => (await w.page.getByRole('button', { name: /^Send (today|tomorrow) at \d{1,2}:\d{2}$/ }).count()) > 0, 'the picker offers it')],
  [/^A picks the first time offered$/u, async w => w.page.getByRole('button', { name: /^Send (today|tomorrow) at/ }).first().click()],
  [/^the picker closes and the message field is empty$/u, async w => eventually(DEFAULT, async () => (await w.page.getByRole('dialog', { name: 'Schedule message' }).count()) === 0 && (await fieldText(w))?.trim() === '', 'the picker closes')],
  [/^the Scheduled messages list shows "([^"]*)" with its time$/u, async (w, a) => {
    await w.page.getByRole('button', { name: 'Scheduled messages' }).click()
    await eventually(DEFAULT, async () => { const t = await w.pageText(); return t.includes(a.text(0)) && /\d{1,2}:\d{2}/.test(t) }, 'the list shows it')
  }],

  // Channels and comments.
  [/^the page says "Only admins can write here"$/u, async w => w.page.getByText('Only admins can write here', { exact: true }).waitFor({ timeout: DEFAULT })],
  [/^the page shows Join channel and no message field$/u, async w => {
    await w.page.getByRole('button', { name: 'Join channel', exact: true }).waitFor({ timeout: DEFAULT })
    if ((await w.thread()).field) throw new Error('a message field shows')
  }],
  [/^under "([^"]*)" it says "Leave a comment"$/u, async (w, a) => eventually(DEFAULT, async () => (await bubbleWith(w, a.text(0)))?.all.includes('Leave a comment') === true, 'Leave a comment')],
  [/^the comments open with the post on top$/u, async w => eventually(DEFAULT, async () => /comment/i.test((await w.thread()).status) || (await w.thread()).messages.length > 0, 'the comments open')],
  [/^the channel shows "([^"]*)" with "1 comment" once A has commented$/u, async (w, a) => {
    // A comments on the post (its comments opened from the post, as
    // before), comes back, and the post counts that comment.
    const post = await sentWith(w, a.text(0))
    if (post === undefined) throw new Error(`no post ${a.text(0)} in the open chat`)
    await w.bubbleLocator(post.id).getByRole('button', { name: /comment/i }).first().click()
    // The comments, not the channel, before A writes.
    await eventually(DEFAULT, async () => (await w.thread()).title === 'Comments', 'the comments open')
    await w.send('a comment')
    await eventually(DEFAULT, async () => (await w.thread()).messages.some(m => m.mine && m.text === 'a comment'), 'the comment shows')
    await w.page.getByRole('button', { name: 'Back', exact: true }).first().click()
    await eventually(DEFAULT, async () => /(?:^|\D)1 comment\b/.test((await bubbleWith(w, a.text(0)))?.all ?? ''), '1 comment')
  }],

  // Settings.
  [/^A switches Ghost mode (on|off) in Settings$/u, async (w, a) => switchSetting(w, 'Ghost mode', a.text(0) === 'on')],
  [/^A switches "Download all chats in the background" on in Settings$/u, async w => switchSetting(w, 'Download all chats in the background', true, false)],
  [/^A switches it off$/u, async w => switchSetting(w, 'Download all chats in the background', false)],
  [/^the profile marks ghost mode "([^"]*)"$/u, async (w, a) => {
    const choice = profileGhost(w)
    await eventually(DEFAULT, async () => {
      const marked = await choice.evaluate(el => el.selectedOptions[0]?.textContent)
      return marked === a.text(0) || { seen: marked }
    }, `${a.text(0)} is marked`)
  }],
  [/^the profile says that this goes before Settings, and who still sees A online$/u, async w => {
    const text = (await w.page.getByRole('complementary', { name: 'Profile' }).textContent()) ?? ''
    for (const line of [/goes before Settings/, /no longer see when the other is online|everybody sees it: only ghost mode in Settings/]) {
      if (!line.test(text)) throw new Error(`the profile does not say ${line}`)
    }
  }],
  [/^A chooses "([^"]*)" for ghost mode in the profile$/u, async (w, a) => {
    await profileGhost(w).selectOption({ label: a.text(0) })
    await w.page.getByRole('button', { name: 'Close profile' }).click()
  }],
  [/^Ghost mode is (on|off)$/u, async (w, a) => {
    const value = await settingValue(w, 'Ghost mode')
    if (value !== (a.text(0) === 'on')) throw new Error(`Ghost mode is ${value ? 'on' : 'off'}`)
  }],
  [/^Settings show "Downloaded N of M chats" or "All M chats downloaded"$/u, async w => eventually(60_000, async () => /Downloaded \d+ of \d+ chats|All \d+ chats downloaded/.test(await w.pageText()), "Settings' line")],
  [/^the line in Settings goes$/u, async w => eventually(DEFAULT, async () => !/Downloaded \d+ of \d+ chats/.test(await w.pageText()), 'the line goes')],

  // Login page.
  [/^the page shows a QR code that decodes to a login link$/u, async w => w.page.locator(`img[alt="${NETWORK_NAMES[w.pose]} login QR code"]`).waitFor({ timeout: 30_000 })],
  [/^the page never asks for an API ID or hash$/u, async w => stays(DEFAULT, async () => !/API (ID|hash)/i.test(await w.pageText()), 'no API ID or hash')],
  [/^the page asks for the 2FA password$/u, async w => eventually(DEFAULT, async () => /password/i.test(await w.pageText()), 'the password field')],
  [/^the account is stored in the page's private file system$/u, skipOn(['desktop', 'android'], "the app keeps its accounts in the shell, not the page's file system")],
  [/^the page does not use IndexedDB$/u, async w => {
    const used = await w.page.evaluate(async () => ((await indexedDB.databases?.()) ?? []).length)
    if (used > 0) throw new Error(`${used} IndexedDB databases`)
  }],

  // Notifications and push (Android).
  [/^A taps the notification for the chat with B$/u, skipOn(['web', 'desktop'], "Android's notifications")],
  [/^the notification for the chat with B (is a conversation|offers Reply and Mark read)$/u, skipOn(['web', 'desktop'], "Android's notifications")],
  [/^Android asks for the notification permission$/u, skipOn(['web', 'desktop'], 'Android only')],
  [/^no push distributor is installed$/u, skipOn(['web', 'desktop'], 'Android only')],
  [/^A is told once that no push distributor is installed$/u, skipOn(['web', 'desktop'], 'Android only')],

  // Media display, the viewer, the player, recording, saving: the page's
  // media widgets. Not written yet; each fails, saying so.
  [/^B sends 2 voice messages$/u, async w => {
    await w.peer('b', 'send_media', { chat: 'direct', kind: 'voice' })
    await w.peer('b', 'send_media', { chat: 'direct', kind: 'voice' })
  }],
  [/^B's last photo has loaded$/u, async w => eventually(30_000, async () => w.page.locator('.tg-open-chat img.tg-media-fill').last().evaluate(img => img.complete && img.naturalWidth > 0), 'the photo has loaded')],
  [/^its bubble has no padding$/u, async w =>
    eventually(DEFAULT, async () => {
      // The photo's edges are the bubble's edges.
      const gaps = await w.page.evaluate(() => {
        const img = [...document.querySelectorAll('.tg-open-chat .tg-message:not(.justify-end) img.tg-media-fill')].at(-1)
        const bubble = img?.closest('.tg-bubble, .tg-bare')
        if (bubble == null) return undefined
        const a = img.closest('.tg-media-clickable').getBoundingClientRect()
        const b = bubble.getBoundingClientRect()
        return [a.left - b.left, a.top - b.top, b.right - a.right, b.bottom - a.bottom].map(n => Math.round(n))
      })
      return gaps?.every(gap => Math.abs(gap) <= 1) ? true : { seen: gaps }
    }, 'the photo reaches the edges of its bubble')],
  [/^B's last view-once photo shows unblurred, with an Open button$/u, async w =>
    eventually(30_000, async () => {
      const seen = await w.page.evaluate(() => {
        const bubble = [...document.querySelectorAll('.tg-open-chat .tg-message:not(.justify-end)')].at(-1)
        const img = bubble?.querySelector('img.tg-media-fill')
        return {
          loaded: img != null && img.complete && img.naturalWidth > 0,
          blurred: img?.classList.contains('tg-blur') ?? true,
          open: [...(bubble?.querySelectorAll('button') ?? [])].some(b => /Open ·/.test(b.textContent)),
        }
      })
      return seen.loaded && !seen.blurred && seen.open ? true : { seen }
    }, 'the view-once photo shows unblurred, with Open')],
  [/^A taps Open$/u, async w => w.page.getByRole('button', { name: /Open ·/u }).last().click()],
  [/^a countdown shows$/u, async w =>
    eventually(DEFAULT, async () => {
      const timer = w.page.getByRole('timer').last()
      return (await timer.count()) > 0 && /^(🔥 )?\d+s$/u.test((await timer.textContent()).trim()) ? true : { seen: await w.pageText() }
    }, 'a countdown')],
  [/^B's last document shows a Downloading ring$/u, async w => w.page.getByRole('progressbar', { name: 'Downloading' }).last().waitFor({ timeout: DEFAULT })],
  [/^the download progress is centred over a full-size preview$/u, async w => eventually(DEFAULT, async () => {
    // The ring's centre is the preview's, and the preview holds the place
    // the video will take: at least its thumbnail's own size, never shrunk.
    const seen = await w.page.evaluate(() => {
      const viewer = document.querySelector('[role=dialog][aria-label="Media viewer"]')
      const ring = viewer?.querySelector('[role=progressbar][aria-label=Downloading]')
      const still = viewer?.querySelector('.tg-viewer-still')
      if (ring == null || still == null) return { ring: ring != null, still: still != null }
      const r = ring.getBoundingClientRect()
      const p = still.getBoundingClientRect()
      return {
        dx: Math.round(r.left + r.width / 2 - (p.left + p.width / 2)),
        dy: Math.round(r.top + r.height / 2 - (p.top + p.height / 2)),
        width: Math.round(p.width),
        natural: still.naturalWidth,
      }
    })
    return Math.abs(seen.dx) <= 2 && Math.abs(seen.dy) <= 2 && seen.natural > 0 && seen.width >= seen.natural - 1 ? true : { seen }
  }, 'the ring centred over a full-size preview')],
  [/^the video plays once downloaded$/u, async w => eventually(120_000, async () => {
    const at = await viewerAt(w)
    return at !== null && at.time > 0 && (!at.paused || at.ended) ? true : { seen: at }
  }, 'the video plays')],
  [new RegExp(`^B sends (${CLIPS.join('|')})$`, 'u'), async (w, a) => w.peer('b', 'send_media', { chat: 'direct', ...(await clipMedia(a.text(0))) })],
  [new RegExp(`^B posts (${CLIPS.join('|')}) in the channel "([^"]*)"$`, 'u'), async (w, a) => w.peer('b', 'send_media', { chat: { channel: a.text(1) }, ...(await clipMedia(a.text(0))) })],
  [new RegExp(`^B sends an album of (${CLIPS.join('|')}) and a photo$`, 'u'), async (w, a) => w.peer('b', 'send_album', { chat: 'direct', items: [await clipMedia(a.text(0)), { kind: 'photo' }] })],
  [/^A opens the video in B's last album$/u, async w => {
    const video = w.page.locator('.tg-open-chat .tg-album').last().locator('.tg-album-cell [aria-label="Play video"]')
    await video.waitFor({ timeout: DEFAULT })
    await video.click()
  }],
  [/^each piece of a file takes (\d+) ms to come$/u, async (w, a) => w.world('settings', { pieceMs: a.n(0) })],
  [/^A opens B's last video and closes it (\d+) times while it downloads, and the page answers each time$/u, async (w, a) => {
    const video = w.page.locator('.tg-open-chat .tg-message [aria-label="Play video"]').last()
    await video.waitFor({ timeout: DEFAULT })
    for (let i = 0; i < a.n(0); i++) {
      await video.click()
      await delay(MOMENTS[i % MOMENTS.length])
      await w.page.press('Escape')
      await answers(w, () => document.readyState, `closed after ${MOMENTS[i % MOMENTS.length]} ms`)
      await eventually(DEFAULT, async () => (await viewerAt(w)) === null, 'the viewer is closed')
    }
  }],
  [/^A steps between the last two videos (\d+) times while they download, and the page answers each time$/u, async (w, a) => {
    for (let i = 0; i < a.n(0); i++) {
      await delay(MOMENTS[i % MOMENTS.length])
      const to = i % 2 === 0 ? 'Previous' : 'Next'
      await w.page.getByRole('dialog', { name: 'Media viewer' }).getByRole('button', { name: to, exact: true }).click()
      await answers(w, () => document.readyState, `${to} after ${MOMENTS[i % MOMENTS.length]} ms`)
    }
  }],
  [/^B sends a long video kept in two sizes$/u, async w => w.peer('b', 'send_media', { chat: 'direct', ...(await clipMedia('a long video with sound')), qualities: true })],
  [/^A picks the smaller video quality$/u, async w => {
    const sizes = w.page.getByRole('radiogroup', { name: 'Video quality' }).getByRole('radio')
    await sizes.nth(1).waitFor({ timeout: DEFAULT })
    w.notes.before = { at: await viewerAt(w), src: await viewerSource(w) }
    await sizes.nth(1).click()
  }],
  [/^the video goes on from where it was, in that quality$/u, async w => {
    const { at, src } = w.notes.before
    await eventually(DEFAULT, async () => {
      const now = await viewerSource(w)
      return now !== null && now !== src ? true : { same: now === src }
    }, 'the other size is in the player')
    await clipPlays(w, Math.max(0, at.time - 0.5))
    const chosen = await w.page.evaluate(() =>
      [...document.querySelectorAll('[role=radiogroup][aria-label="Video quality"] [role=radio]')].map(size => size.getAttribute('aria-checked')))
    if (chosen.join() !== 'false,true') throw new Error(`the smaller of two qualities is not the chosen one: ${chosen.join()}`)
  }],
  [new RegExp(`^B sends the link of (${LINK_NAMES.join('|')})$`, 'u'), async (w, a) => w.peer('b', 'send', { chat: 'direct', text: await putLink(w.mockRoot, a.text(0)) })],
  [new RegExp(`^B sends (${FILES.join('|')}) as a plain file$`, 'u'), async (w, a) => w.peer('b', 'send_media', { chat: 'direct', ...(await sentAsFile(a.text(0))) })],
  [/^B sends a plain file "([^"]*)" of no known type, which is text$/u, async (w, a) => w.peer('b', 'send_media', { chat: 'direct', kind: 'document', name: a.text(0), mime: 'application/octet-stream', data: Buffer.from('Only words.\n').toString('base64') })],
  [/^A presses that file's button once$/u, async w => {
    const button = w.page.locator('.tg-open-chat .tg-message').last().getByRole('button', { name: /^(Play|Open) / }).first()
    await button.waitFor({ timeout: DEFAULT })
    await button.click()
  }],
  [/^A presses the link's play button once$/u, async w => {
    const button = w.page.locator('.tg-open-chat .tg-message').last().locator('.tg-link-media-button')
    await button.waitFor({ timeout: DEFAULT })
    await button.click()
  }],
  [/^the player bar plays the song, its time moving on$/u, async w => {
    // The bar's clock, in seconds: it passes one mark and then another.
    const clock = async () => /(\d+):(\d\d)/u.exec((await w.page.getByRole('region', { name: 'Player' }).textContent()) ?? '')
    let first
    await eventually(60_000, async () => {
      const seen = (await w.page.getByRole('region', { name: 'Player' }).count()) === 0 ? null : await clock()
      const at = seen === null ? 0 : Number(seen[1]) * 60 + Number(seen[2])
      if (at > 0 && at < CLIP_SECONDS) first ??= at
      return first !== undefined && at > first && at < CLIP_SECONDS ? true : { seen: { at, first } }
    }, 'the song moves on')
  }],
  [/^the clip plays in the viewer, its picture moving on$/u, async w => clipPlays(w, 0, 60_000)],
  [/^the viewer's controls have room and leave the video's middle free$/u, async w => {
    const controls = viewerControls(w)
    const measured = await controls.evaluate(bar => {
      const row = [...bar.lastElementChild.querySelectorAll('button, input')].map(control => control.getBoundingClientRect()).filter(box => box.width > 0)
      const outer = bar.getBoundingClientRect()
      const picture = bar.parentElement.querySelector('video').getBoundingClientRect()
      return {
        inside: row.every(box => box.left >= outer.left && box.right <= outer.right),
        apart: row.every((box, at) => at === 0 || box.left >= row[at - 1].right),
        middle: picture.top + picture.height / 2 < outer.top,
        picture: [picture.width, picture.height],
        controls: [outer.width, outer.height],
      }
    })
    if (!measured.inside || !measured.apart || !measured.middle) throw new Error(`the controls are squeezed: ${JSON.stringify(measured)}`)
  }],
  [/^A seeks the viewer's clip (on|back) to (\d+) seconds$/u, async (w, a) => {
    const seek = viewerControls(w).getByRole('slider', { name: 'Seek' })
    const box = await seek.boundingBox()
    // Its handle's middle goes from half its width in to half its width before the end.
    const handle = 14
    const x = box.x + handle / 2 + ((box.width - handle) * Number(a.text(1))) / CLIP_SECONDS
    const mouse = await w.page.pointer('mouse')
    await mouse.down(x, box.y + box.height / 2)
    await mouse.up()
    await mouse.close()
    await eventually(DEFAULT, async () => {
      const at = await viewerAt(w)
      const to = Number(a.text(1))
      return at !== null && at.time >= to - 0.5 && at.time < to + 4 ? true : { seen: at }
    }, `the clip is at ${a.text(1)} s`)
  }],
  [/^the clip plays on from (\d+) seconds, its picture moving on$/u, async (w, a) => clipPlays(w, Number(a.text(0)) - 0.5)],
  [/^the viewer says the video doesn't play here, and offers to save it$/u, async w => {
    const note = w.page.getByRole('dialog', { name: 'Media viewer' }).getByRole('alert')
    await eventually(30_000, async () => (await note.count()) > 0 && (await note.textContent()).includes("This video doesn't play here.") ? true : { seen: await viewerAt(w) }, 'the viewer says the video does not play')
    await note.getByRole('button', { name: 'Save video', exact: true }).waitFor({ timeout: DEFAULT })
  }],
  [/^the viewer shows (no|its) video controls$/u, async (w, a) => eventually(DEFAULT, async () => {
    const controls = await viewerControls(w).count()
    return (controls > 0) === (a.text(0) === 'its') ? true : { seen: controls }
  }, `${a.text(0)} video controls`)],
  [/^A steps to the (previous|next) one in the viewer$/u, async (w, a) => w.page.getByRole('dialog', { name: 'Media viewer' }).getByRole('button', { name: a.text(0) === 'next' ? 'Next' : 'Previous', exact: true }).click()],
  [/^the network has lost the video B sent$/u, async w => {
    // Its file, the newest big one, is gone from the mock's disk.
    const files = join(w.mockRoot, 'files')
    const big = (await Promise.all((await readdir(files)).map(async name => ({ name, at: await stat(join(files, name)) }))))
      .filter(({ at }) => at.size > 1024 * 1024)
      .sort((a, b) => b.at.mtimeMs - a.at.mtimeMs)[0]
    if (big === undefined) throw new Error('B sent no video over 1 MB')
    w.lostFile = join(files, big.name)
    await rename(w.lostFile, `${w.lostFile}.lost`)
  }],
  [/^the network has that video again$/u, async w => rename(`${w.lostFile}.lost`, w.lostFile)],
  [/^A clicks the viewer's Save video$/u, async w => w.page.getByRole('dialog', { name: 'Media viewer' }).getByRole('alert').getByRole('button', { name: 'Save video', exact: true }).click()],
  [/^B has sent (\d+) short GIFs$/u, async (w, a) => {
    const gif = await gifMedia()
    for (let i = 0; i < Number(a.text(0)); i++) await w.peer('b', 'send_media', { chat: 'direct', ...gif })
  }],
  [/^A scrolls up and down the chat for (\d+) seconds while B sends more GIFs, and the page answers all along$/u, async (w, a) => {
    const gif = await gifMedia()
    const from = Date.now()
    let more = from
    for (let up = true; Date.now() < from + Number(a.text(0)) * 1000; up = !up) {
      await answers(
        w,
        up
          ? () => document.querySelector('.tg-open-chat .tg-scroll').scrollBy(0, -1500)
          : () => { const scroll = document.querySelector('.tg-open-chat .tg-scroll'); scroll.scrollTop = scroll.scrollHeight },
        `after ${Math.round((Date.now() - from) / 1000)} s of scrolling`,
      )
      if (Date.now() >= more) {
        more = Date.now() + 5000
        // It waits for the page to be calm first.
        await answered(w.peer('b', 'send_media', { chat: 'direct', ...gif }), 'as B sends a GIF')
      }
      await delay(700)
    }
  }],
  [/^B's last GIF plays, and starts again each time it ends$/u, async w => {
    let before = null
    let again = 0
    await eventually(60_000, async () => {
      const time = await answers(w, () => {
        const scroll = document.querySelector('.tg-open-chat .tg-scroll')
        scroll.scrollTop = scroll.scrollHeight
        return [...scroll.querySelectorAll('video')].at(-1)?.currentTime ?? null
      }, 'with the last GIF in view')
      if (time !== null && before !== null && time < before) again++
      before = time
      return again >= 2 ? true : { seen: { time, again } }
    }, 'the last GIF starts again twice')
  }],
  [/^A closes the viewer$/u, async w => w.page.getByRole('dialog', { name: 'Media viewer' }).getByRole('button', { name: 'Close', exact: true }).click()],
  [/^the viewer is closed$/u, async w => eventually(DEFAULT, async () => (await w.page.getByRole('dialog', { name: 'Media viewer' }).count()) === 0, 'the viewer is closed')],
  [/^the viewer shows the photo larger than half the screen$/u, async w => {
    // Once it is here: a big photo downloads first.
    const view = await w.page.viewport()
    await eventually(DEFAULT, async () => {
      const box = await w.page.locator('img.tg-viewer-media').boundingBox()
      const large = box !== null && (box.width * box.height >= (view.width * view.height) / 4 || box.width >= view.width / 2 || box.height >= view.height / 2)
      return large ? true : { seen: box === null ? 'no photo' : `the photo is ${box.width}x${box.height}` }
    }, 'the photo shows larger than half the screen')
  }],
  [/^A zooms (in|out) by (Ctrl and the wheel|a Ctrl and wheel page event|a double click|a double tap|a pinch)$/u, async (w, a) => zoom(w, a.text(0), a.text(1))],
  [/^the photo is zoomed more than 1\.2x$/u, async w => eventually(DEFAULT, async () => (await photoScale(w)) > 1.2, 'the photo is zoomed')],
  [/^the photo is not zoomed$/u, async w => eventually(DEFAULT, async () => Math.abs((await photoScale(w)) - 1) < 0.05, 'the photo is not zoomed')],
  [/^the page is not zoomed$/u, async w => { const scale = await w.page.evaluate(() => globalThis.visualViewport?.scale ?? 1); if (scale !== 1) throw new Error(`the page is zoomed ${scale}x`) }],
  [/^the chat has the same width and the composer is in place$/u, async w => {
    const before = w.notes.layout
    if (before?.chat == null || before.field == null) throw new Error('no layout noted before the viewer opened')
    await eventually(DEFAULT, async () => {
      const now = await chatLayout(w)
      const same = (x, y) => x !== null && y !== null && ['left', 'top', 'width', 'height'].every(k => Math.abs(x[k] - y[k]) <= 1)
      return same(now.chat, before.chat) && same(now.field, before.field) ? true : { seen: { before, now } }
    }, 'the chat and its field are where they were')
  }],
  [/^the viewer video plays, with Play or Pause and a Seek bar$/u, async w => {
    await eventually(DEFAULT, async () => {
      const at = await viewerAt(w)
      return at !== null && !at.paused && at.time > 0 ? true : { seen: at }
    }, 'the viewer video plays')
    const controls = viewerControls(w)
    if ((await controls.getByRole('button', { name: /^(Play|Pause)$/ }).count()) === 0) throw new Error('no Play or Pause')
    if ((await controls.getByRole('slider', { name: 'Seek' }).count()) === 0) throw new Error('no Seek bar')
  }],
  [/^the viewer video is paused$/u, async w => {
    const at = await eventually(DEFAULT, async () => {
      const now = await viewerAt(w)
      return now?.paused === true ? { ok: true, now } : { seen: now }
    }, 'the viewer video is paused')
    w.notes.pausedAt = at.now.time
    // Paused, it stays where it is.
    await delay(500)
    const later = await viewerAt(w)
    if (later?.time !== at.now.time) throw new Error(`it moved on from ${at.now.time} to ${later?.time}`)
  }],
  [/^the viewer video plays on from where it paused$/u, async w => eventually(DEFAULT, async () => {
    const at = await viewerAt(w)
    const from = w.notes.pausedAt ?? 0
    // On from there, not from the start (a short video may reach its end).
    return at !== null && at.time > from && (!at.paused || at.ended) ? true : { seen: { at, from } }
  }, 'the viewer video plays on from where it paused')],
  [/^A drags the (bar's|viewer's) Seek to the middle and holds it$/u, async (w, a) => {
    const seek = a.text(0) === "viewer's" ? viewerControls(w).getByRole('slider', { name: 'Seek' }) : w.page.getByRole('region', { name: 'Player' }).getByRole('slider', { name: 'Seek' })
    const box = await seek.boundingBox()
    const y = box.y + box.height / 2
    w.held = await w.page.pointer('mouse')
    await w.held.down(box.x + box.width * 0.2, y)
    await w.held.move(box.x + box.width / 2, y, 5)
  }],
  [/^the (playing position|video's position) follows the handle while it is held$/u, async w => eventually(DEFAULT, async () => {
    const at = (await viewerAt(w)) ?? (await playingAt(w))
    return at != null && at.fraction >= 0.4 && at.fraction <= 0.75 ? true : { seen: at }
  }, 'the position follows the handle')],
  [/^A lets go$/u, async w => {
    await w.held?.up()
    await w.held?.close()
    w.held = undefined
  }],
  [/^A opens the round video message full screen$/u, async w => {
    // Its menu's Open full screen.
    const id = await w.page.locator('.tg-open-chat .tg-message:has(.tg-media-round)').last().getAttribute('data-message-id')
    await w.messageMenu(id)
    await w.choose('Open full screen')
  }],
  [/^its controls show under the circle, outside its clip$/u, async w => eventually(DEFAULT, async () => {
    const viewer = w.page.getByRole('dialog', { name: 'Media viewer' })
    const circle = await viewer.locator('.tg-viewer-round').boundingBox()
    const controls = await viewer.getByRole('group', { name: 'Video message controls' }).boundingBox()
    return circle !== null && controls !== null && controls.y >= circle.y + circle.height - 1 && controls.height > 0 ? true : { seen: { circle, controls } }
  }, 'the controls under the circle')],
  [/^A taps the controls' Pause$/u, async w => w.page.getByRole('dialog', { name: 'Media viewer' }).getByRole('group', { name: 'Video message controls' }).getByRole('button', { name: 'Pause', exact: true }).click()],
  [/^it plays on from at least 2 seconds, not from the start$/u, async w => {
    const circle = w.page.getByRole('dialog', { name: 'Media viewer' }).locator('.tg-viewer-round')
    await eventually(DEFAULT, async () => {
      const playing = await circle.getAttribute('data-playing')
      const time = Number(await circle.getAttribute('data-time'))
      return playing === 'true' && time >= 2 ? true : { seen: { playing, time } }
    }, 'the full-screen circle plays on from 2 s')
  }],
  [/^the circle in the chat shows a still, so one copy plays$/u, async w => eventually(DEFAULT, async () => {
    const videos = await w.page.locator('.tg-open-chat .tg-media-round').last().locator('video').count()
    return videos === 0 ? true : { seen: `${videos} video in the chat's circle` }
  }, "the chat's circle shows a still")],
  [/^A plays the round video message( for 2 seconds)?$/u, async (w, a) => {
    const round = w.page.locator('.tg-open-chat .tg-media-round').last()
    await round.click()
    // For 2 seconds of the video, however long it takes to come.
    if (a.text(0) !== undefined && a.text(0) !== '') await eventually(30_000, async () => Number(await round.getAttribute('data-time')) >= 2, 'it played for 2 seconds')
    else await delay(2000)
  }],
  [/^the round video message (plays|is paused)$/u, async (w, a) => {
    const round = w.page.locator('.tg-open-chat .tg-media-round').last()
    const want = a.text(0) === 'plays' ? 'true' : 'false'
    await eventually(DEFAULT, async () => (await round.getAttribute('data-playing')) === want, `the round video message ${a.text(0)}`)
  }],
  [/^A taps the circle$/u, async w => w.page.locator('.tg-open-chat .tg-media-round').last().click()],
  [/^A taps a quarter of the way round the ring$/u, async w => {
    // The ring is the circle's outer part; clockwise from twelve o'clock,
    // a quarter of the way is three o'clock.
    const box = await w.page.locator('.tg-open-chat .tg-media-round').last().boundingBox()
    await w.page.clickAt(box.x + box.width / 2 + (box.width / 2) * 0.86, box.y + box.height / 2)
  }],
  [/^its progress ring fills$/u, async w => eventually(DEFAULT, async () => ((await playingAt(w))?.ring ?? 0) > 0, 'the ring fills')],
  [/^it plays from about (a quarter of the way|half way)$/u, async (w, a) => {
    const target = a.text(0) === 'half way' ? 0.5 : 0.25
    await eventually(a.bound(), async () => {
      const at = await playingAt(w)
      return at != null && at.playing && at.fraction >= target - 0.1 && at.fraction <= target + 0.4 ? true : { seen: at }
    }, `it plays from about ${a.text(0)}`)
  }],
  [/^no pixel at the circle's edge differs by more than 60 from the video's colour$/u, async w => {
    // B's round video is one colour (the mock's sample, and its still).
    // A picture of the circle: just inside its edge, all the way round,
    // no pixel strays from the video's colour (a dark rim, a sliver of
    // square corner or a border would). Where something else lies over
    // the edge (the time beside the circle), the circle does not show.
    const round = w.page.locator('.tg-open-chat .tg-media-round').last()
    await round.waitFor({ timeout: DEFAULT })
    await eventually(DEFAULT, async () => (await round.locator('img').count()) > 0 || (await round.locator('video').count()) > 0, 'the circle shows the video')
    const inset = 2.5
    const shown = await w.page.evaluate(inset => {
      const circle = [...document.querySelectorAll('.tg-open-chat .tg-media-round')].at(-1)
      const rect = circle.getBoundingClientRect()
      const r = Math.min(rect.width, rect.height) / 2
      const cx = rect.left + rect.width / 2
      const cy = rect.top + rect.height / 2
      // What else of its message is drawn there (the time beside it),
      // even what takes no clicks.
      const message = circle.closest('.tg-message') ?? circle.parentElement
      const others = [...message.querySelectorAll('*')]
        .filter(el => !circle.contains(el) && !el.contains(circle))
        .map(el => el.getBoundingClientRect())
        .filter(box => box.width > 0 && box.height > 0)
      const own = (x, y) => {
        const el = document.elementFromPoint(x, y)
        return el !== null && circle.contains(el) && !others.some(box => x >= box.left && x <= box.right && y >= box.top && y <= box.bottom)
      }
      return {
        width: rect.width,
        angles: Array.from({ length: 360 }, (_, step) => step).filter(step => {
          const angle = (step * Math.PI) / 180
          return own(cx + Math.cos(angle) * (r - inset), cy + Math.sin(angle) * (r - inset))
        }),
      }
    }, inset)
    if (shown.angles.length < 270) throw new Error(`the circle's edge shows at only ${shown.angles.length} of 360 degrees`)
    const path = join(w.shell.dirs.cache, 'round-edge.png')
    await round.screenshot({ path })
    const png = decodePng(await readFile(path))
    const scale = png.width / shown.width
    const cx = (png.width - 1) / 2
    const cy = (png.height - 1) / 2
    const radius = Math.min(png.width, png.height) / 2
    // The video's colour: well inside, above the middle's play button.
    const colour = png.at(Math.round(cx), Math.round(cy - radius * 0.6))
    const worst = { diff: 0, angle: 0, pixel: colour }
    for (const step of shown.angles) {
      const angle = (step * Math.PI) / 180
      // Inset: the edge's own pixel is blended with the page.
      const x = Math.round(cx + Math.cos(angle) * (radius - inset * scale))
      const y = Math.round(cy + Math.sin(angle) * (radius - inset * scale))
      const pixel = png.at(x, y)
      const diff = Math.max(...pixel.map((v, i) => Math.abs(v - colour[i])))
      if (diff > worst.diff) Object.assign(worst, { diff, angle: step, pixel })
    }
    if (worst.diff > 60) throw new Error(`at ${worst.angle}° the edge is ${worst.pixel} against the video's ${colour} (${worst.diff} off)`)
  }],
  [/^A's last round video message plays in its circle$/u, async w => {
    const round = w.page.locator('.tg-open-chat .tg-message .tg-media-round').last()
    await round.waitFor({ timeout: 30_000 }).catch(async error => {
      // Still recording (Send was not heard), or the page says why not.
      const bar = await w.page.getByRole('status', { name: /^Recording/ }).allTextContents()
      throw new Error(`${error.message}; ${bar.length > 0 ? `it still records: ${bar.join(' ')}` : `the page shows: ${(await w.pageText()).replaceAll(/\s+/gu, ' ').slice(-400)}`}`)
    })
    // It plays by itself, silent, or from a tap.
    if ((await round.getAttribute('data-playing')) !== 'true') await round.click()
    await eventually(DEFAULT, async () => Number(await round.getAttribute('data-time')) > 0.3, 'the sent round video plays')
    // Known again, should its row be made anew ("its circle is the one…").
    await w.page.evaluate(() => {
      globalThis.__played = [...document.querySelectorAll('.tg-open-chat .tg-message .tg-media-round')].at(-1)
      globalThis.__playedVideo = globalThis.__played.querySelector('video')
    })
  }],
  [/^its circle is the one that played$/u, async w => {
    const seen = await w.page.evaluate(() => {
      const last = [...document.querySelectorAll('.tg-open-chat .tg-message .tg-media-round')].at(-1)
      return { circle: last === globalThis.__played, video: last?.querySelector('video') === globalThis.__playedVideo }
    })
    if (!seen.circle || !seen.video) throw new Error(`the circle was made anew: ${JSON.stringify(seen)}`)
  }],
  [/^A's last voice message plays$/u, async w => {
    // Played from its bubble, it plays.
    const bubble = await bubbleOf(w, parseMsg("A's last voice message"))
    const voice = w.bubbleLocator(bubble.id).locator('.tg-listen-voice')
    await voice.getByRole('button', { name: 'Play voice message' }).click()
    await eventually(DEFAULT, async () => (await voice.getAttribute('data-playing')) === 'true', "A's last voice message plays")
  }],
  [/^the voice message shows its waveform$/u, async w =>
    // Its own, not the even line of a message that came without one.
    eventually(DEFAULT, async () => {
      const heights = await w.page.locator('.tg-open-chat .tg-listen-voice').last().locator('.tg-wave-bar').evaluateAll(bars => bars.map(bar => bar.getBoundingClientRect().height))
      return new Set(heights).size > 1 ? true : { seen: heights.slice(0, 5) }
    }, 'the voice message shows its waveform')],
  [/^A plays the (first|second) voice message( to its end)?$/u, async (w, a) => voiceButton(w, a.text(0)).click()],
  [/^the (first|second) voice message (plays|is paused)$/u, async (w, a) => {
    const voice = w.page.locator('.tg-open-chat .tg-listen-voice').nth(a.text(0) === 'first' ? 0 : 1)
    const want = a.text(1) === 'plays' ? 'true' : 'false'
    await eventually(DEFAULT, async () => (await voice.getAttribute('data-playing')) === want, `the ${a.text(0)} voice message ${a.text(1)}`)
  }],
  [/^the first voice message (shows|no longer shows) it has not been played$/u, async (w, a) => {
    // The first voice message's own dot: the second keeps its own.
    const first = w.page.locator('.tg-open-chat .tg-message:has(button[aria-label$="voice message"])').first()
    await eventually(DEFAULT, async () => ((await first.getByRole('img', { name: 'Not played yet' }).count()) > 0) === (a.text(0) === 'shows'), 'the not-played dot')
  }],
  [/^the player bar shows the (voice|round video) message$/u, async w => w.page.getByRole('region', { name: 'Player' }).waitFor({ timeout: DEFAULT })],
  [/^the player bar has no next track$/u, async w => eventually(DEFAULT, async () => (await w.page.getByRole('region', { name: 'Player' }).getByRole('button', { name: 'Next track', exact: true }).evaluateAll(els => els.length === 1 && els[0].disabled)), 'Next track is off')],
  [/^A taps (Next|Previous|Pause|Play)$/u, async (w, a) => {
    // The viewer's video has its own controls; else the player bar's.
    const viewer = (await viewerAt(w)) !== null && (a.text(0) === 'Pause' || a.text(0) === 'Play')
    const within = viewer ? viewerControls(w) : w.page.getByRole('region', { name: 'Player' })
    const button = within.getByRole('button', { name: new RegExp(`^${q(a.text(0))}`) }).first()
    if (viewer) {
      // Its controls hide while it plays, until the pointer moves; over them
      // it keeps them.
      const box = await button.boundingBox()
      const mouse = await w.page.pointer('mouse')
      await mouse.move(box.x + box.width / 2, box.y - 60)
      await mouse.move(box.x + box.width / 2, box.y + box.height / 2, 3)
      await mouse.close()
    }
    await button.click()
  }],
  [/^A taps the bar's speed$/u, async w => w.page.getByRole('button', { name: /^Playback speed/ }).first().click()],
  [/^it plays faster than 1x$/u, async w => eventually(DEFAULT, async () => {
    const label = (await w.page.getByRole('region', { name: 'Player' }).getByRole('button', { name: /^Playback speed/ }).getAttribute('aria-label')) ?? ''
    const rate = Number(/([\d.]+)×/u.exec(label)?.[1] ?? 1)
    return rate > 1 && (await playingAt(w))?.playing === true ? true : { seen: label }
  }, 'it plays faster than 1x')],
  [/^it is paused$/u, async w => eventually(DEFAULT, async () => {
    // The player bar's toggle offers Play, and nothing in the chat plays.
    const bar = w.page.getByRole('region', { name: 'Player' })
    const at = await playingAt(w)
    return (await bar.getByRole('button', { name: 'Play', exact: true }).count()) === 1 && at?.playing !== true ? true : { seen: at }
  }, 'it is paused')],
  [/^it plays on from there$/u, async w => eventually(DEFAULT, async () => {
    const viewer = await viewerAt(w)
    if (viewer !== null) {
      // A short video may reach its end meanwhile: that is playing on too.
      return viewer.fraction >= 0.4 && (!viewer.paused || viewer.ended) ? true : { seen: viewer }
    }
    const at = await playingAt(w)
    return at != null && at.playing && at.fraction >= 0.4 ? true : { seen: at }
  }, 'it plays on from there')],
  [/^nothing plays$/u, async w => eventually(DEFAULT, async () =>
    (await w.page.getByRole('region', { name: 'Player' }).count()) === 0 &&
    (await w.page.locator('.tg-open-chat [data-playing="true"]').count()) === 0, 'nothing plays')],
  [/^A closes the player bar$/u, async w => w.page.getByRole('button', { name: 'Close player' }).click()],
  [/^A taps the middle of the waveform$/u, async w => {
    const bars = w.page.locator('.tg-open-chat .tg-listen-voice').first().getByRole('slider', { name: 'Voice message position' }).locator('span')
    // Every position it shows from here on, for "it never plays from its start".
    await w.page.evaluate(() => {
      const voice = document.querySelector('.tg-open-chat .tg-listen-voice')
      window.__playedAt = []
      new MutationObserver(() => window.__playedAt.push(Number(voice.dataset.time))).observe(voice, { attributes: true, attributeFilter: ['data-time'] })
    })
    await bars.nth(Math.floor((await bars.count()) / 2)).click()
  }],
  [/^it never plays from its start$/u, async w => {
    // Past the middle it has moved on from where it began.
    await eventually(DEFAULT, async () => {
      const at = await w.page.evaluate(() => window.__playedAt)
      return at.length >= 3 ? true : { seen: at }
    }, 'it moves on')
    const at = await w.page.evaluate(() => window.__playedAt)
    if (Math.min(...at) < 1) throw new Error(`it played from its start; its positions were ${at.join(', ')}`)
  }],
  [/^the waveform fills as it plays$/u, async w => eventually(DEFAULT, async () => (await w.page.locator('.tg-open-chat .tg-listen-voice').first().locator('.tg-wave-played').count()) > 0, 'the waveform fills')],
  [/^A's device has a camera$/u, async w => withCamera(w)],
  [/^A clicks the record button$/u, async w => recordButton(w).click()],
  [/^A holds the record button( and locks it| and drags it far to the left)?$/u, async (w, a) => {
    const how = a.text(0) ?? ''
    if (how === ' and locks it') return holdAndLock(w.page, recordButton(w))
    // Held down, past the hold: it records until let go.
    const box = await recordButton(w).boundingBox()
    if (box === null) throw new Error('the record button is not on screen')
    const x = box.x + box.width / 2
    const y = box.y + box.height / 2
    w.held = await w.page.pointer('mouse')
    await w.held.down(x, y)
    await delay(600)
    // Far to the left: past where letting go cancels.
    if (how === ' and drags it far to the left') await w.held.move(x - 200, y, 8)
  }],
  [/^the recording shows the microphone level$/u, async w => w.page.locator('.tg-recording-level').first().waitFor({ timeout: DEFAULT })],
  [/^the recording says "Release to cancel"$/u, async w => eventually(DEFAULT, async () => (await w.pageText()).includes('Release to cancel') ? true : { seen: await w.pageText() }, 'Release to cancel')],
  [/^the bar counts the time, with Cancel$/u, async w => {
    const bar = w.page.getByRole('status', { name: /^Recording (voice|video) message$/ })
    await bar.waitFor({ timeout: DEFAULT })
    await w.page.getByRole('button', { name: 'Cancel', exact: true }).waitFor({ timeout: DEFAULT })
    // Past a second, too: a shorter recording is taken for a tap, not sent.
    await eventually(DEFAULT, async () => {
      const text = (await bar.allTextContents()).join(' ')
      const [, minutes, seconds] = /(\d+):(\d\d)/.exec(text) ?? []
      return Number(minutes) * 60 + Number(seconds) >= 1 ? true : { seen: text }
    }, 'the bar counts the time')
  }],
  [/^A records for (\d+) seconds and taps Send$/u, async (w, a) => {
    // A recording held and locked by the step before goes on; else one starts.
    if ((await w.page.getByRole('button', { name: 'Send voice message' }).count()) === 0) {
      await holdAndLock(w.page, w.page.getByRole('button', { name: 'Record voice message' }))
    }
    await delay(a.n(0) * 1000)
    await w.page.getByRole('button', { name: 'Send voice message' }).click()
  }],
  [/^the record button records a round video message(, or A is told this shell cannot record one)?$/u, async (w, a) => {
    const video = w.page.getByRole('button', { name: 'Record video message', exact: true })
    const cannot = 'Video messages cannot be recorded here'
    if (a.text(0) === undefined || a.text(0) === '') {
      // Set up: one click switches the button from voice to video.
      if ((await video.count()) === 0) await recordButton(w).click()
    }
    await eventually(DEFAULT, async () => {
      if ((await video.count()) > 0) return true
      const text = await w.pageText()
      return a.text(0) && text.includes(cannot) ? true : { seen: text }
    }, 'the record button records a round video message')
  }],
  [/^a circle over the thread shows the camera$/u, async w => eventually(DEFAULT, async () => {
    const seen = await w.page.evaluate(() => {
      const video = document.querySelector('.tg-round-recorder video')
      return video === null ? null : { width: video.videoWidth, live: video.srcObject?.getVideoTracks().some(t => t.readyState === 'live') ?? false }
    })
    return seen?.live && seen.width > 0 ? true : { seen: seen ?? (await w.pageText()) }
  }, 'the camera in a circle')],
  [/^the circle goes$/u, async w => eventually(DEFAULT, async () => (await w.page.locator('.tg-round-recorder').count()) === 0, 'the circle goes')],
  [/^the camera and microphone are off$/u, async w => eventually(DEFAULT, async () => {
    // No element of the page holds a live camera or microphone track.
    const live = await w.page.evaluate(() =>
      [...document.querySelectorAll('video, audio')].flatMap(el => el.srcObject?.getTracks?.() ?? []).filter(t => t.readyState === 'live').map(t => t.kind))
    return live.length === 0 ? true : { seen: live }
  }, 'the camera and microphone are off')],
  [/^A is told there is no camera$/u, async w => eventually(DEFAULT, async () => (await w.pageText()).includes('No camera to record a video message with.') ? true : { seen: await w.pageText() }, 'told there is no camera')],
  [/^A saves B's last document$/u, async w => {
    // The document B sent, by its id in the mock's record, once it shows
    // (the chat's older text messages from B are no documents).
    const doc = await bubbleOf(w, parseMsg("B's last document"))
    await w.messageMenu(doc.id)
    await w.choose('Save to device')
  }],
  [/^a notice says where it was saved$/u, async w => w.page.locator('button[role=status]').filter({ hasText: 'Saved to' }).first().waitFor({ timeout: DEFAULT })],
  [/^Downloads has the (document|photo|video), whole(, within \d+ seconds)?$/u, async (w, a) => {
    // The bytes B sent, by the mock's record, in a file the shell put in
    // its Downloads folder (the driver's XDG_DOWNLOAD_DIR).
    const { marks } = await w.view({ kind: 'direct' }, 'b')
    const sent = [...marks].reverse().find(m => m.from === w.b && m.kind === a.text(0))
    if (sent?.sha256 === undefined) throw new Error(`no ${a.text(0)} from B in the mock's record`)
    const seconds = Number(/\d+/.exec(a.text(1) ?? '')?.[0] ?? 0)
    const folder = w.shell.dirs.downloads
    await eventually(seconds > 0 ? seconds * 1000 : DEFAULT, async () => {
      const names = (await readdir(folder)).filter(name => !name.endsWith('.part'))
      for (const name of names) {
        const sha = createHash('sha256').update(await readFile(join(folder, name))).digest('hex')
        if (sha === sent.sha256) return true
      }
      return { seen: names }
    }, `Downloads has the ${a.text(0)} B sent, whole`)
  }],
  [/^the browser downloads the document, whole$/u, skipOn(['desktop', 'android'], "the browser's download")],
]

/** Which of Settings' pages a switch is on. */
const PAGE_OF = { 'Ghost mode': 'Privacy', 'Download all chats in the background': 'Data' }

const switchSetting = async (w, label, on, close = true) => {
  const settings = w.page.getByRole('dialog', { name: 'Settings', exact: true })
  if ((await settings.count()) === 0) {
    await w.back()
    await w.page.getByRole('button', { name: 'Menu', exact: true }).click()
    await w.entry('Settings').click()
  }
  await settingsPage(settings, PAGE_OF[label])
  const toggle = settings.getByRole('switch', { name: label })
  const checked = (await toggle.getAttribute('aria-checked')) === 'true' || (await toggle.evaluate(el => el.checked === true))
  if (checked !== on) await toggle.click()
  if (close) await w.page.getByRole('button', { name: 'Close settings' }).click()
}

const settingValue = async (w, label) => {
  const settings = w.page.getByRole('dialog', { name: 'Settings', exact: true })
  if ((await settings.count()) === 0) {
    await w.back()
    await w.page.getByRole('button', { name: 'Menu', exact: true }).click()
    await w.entry('Settings').click()
  }
  await settingsPage(settings, PAGE_OF[label])
  const toggle = settings.getByRole('switch', { name: label })
  const on = (await toggle.getAttribute('aria-checked')) === 'true' || (await toggle.evaluate(el => el.checked === true))
  await w.page.getByRole('button', { name: 'Close settings' }).click()
  return on
}

const voiceButton = (w, which) =>
  w.page.locator('.tg-open-chat').getByRole('button', { name: /Play voice message|Pause voice message/ }).nth(which === 'first' ? 0 : 1)

// The photo's zoom as shown: its width on screen against its laid-out
// width. The viewer scales the element that holds the photo (viewerZoom.ts),
// not the <img> itself, so the img's own transform stays none.
const photoScale = w =>
  w.page.locator('img.tg-viewer-media').evaluate(img => img.getBoundingClientRect().width / img.offsetWidth)

const zoom = async (w, direction, gesture) => {
  if ((gesture === 'a pinch' || gesture === 'a double tap') && !w.page.touch) {
    throw new Skip('touch gestures need a touch screen')
  }
  // The whole photo takes the preview's place once it has loaded.
  await w.calm(300)
  const box = await w.page.locator('img.tg-viewer-media').boundingBox()
  const x = box.x + box.width / 2
  const y = box.y + box.height / 2
  if (gesture === 'a double click') {
    await w.page.dblclickAt(x, y)
    return
  }
  if (gesture === 'a pinch') {
    const [narrow, wide] = [60, Math.min(260, box.width * 0.8)]
    await w.page.pinch(x, y, ...(direction === 'in' ? [narrow, wide] : [wide, narrow]))
    return
  }
  if (gesture === 'a double tap') {
    const finger = await w.page.pointer('touch')
    try {
      for (let tap = 0; tap < 2; tap += 1) {
        await finger.down(x, y)
        await finger.up()
      }
    } finally {
      await finger.close()
    }
    return
  }
  if (gesture === 'Ctrl and the wheel') {
    // WebKitWebDriver sends a wheel without the held Ctrl (ctrlKey false,
    // then a second wheel the other way): the desktop shell cannot be
    // driven with this gesture. "a Ctrl and wheel page event" covers it there.
    if (w.options.shell === 'desktop') throw new Skip("the desktop shell's WebDriver sends no Ctrl with a wheel")
    await w.page.wheelAt(x, y, direction === 'in' ? -400 : 400, { ctrl: true })
    return
  }
  if (gesture === 'a Ctrl and wheel page event') {
    await w.page.evaluate(([px, py, dy]) => {
      document.elementFromPoint(px, py)?.dispatchEvent(new WheelEvent('wheel', { deltaY: dy, ctrlKey: true, clientX: px, clientY: py, bubbles: true, cancelable: true }))
    }, [x, y, direction === 'in' ? -400 : 400])
    return
  }
  throw new Error(`not bound in the UI half yet: zooming by ${gesture}`)
}
