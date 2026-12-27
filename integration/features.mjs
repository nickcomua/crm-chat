#!/usr/bin/env node
// Live messaging features against real Telegram, in each shell
// (CRM_CHAT_SHELL=web, desktop or android; integration/driver.mjs).
//
// The page logs in by QR as the first saved test account (A); the native
// helper (integration/desktop) plays the second (B) and reads what B got.
// Checks, each against what Telegram did:
//   - the connection bar goes once connected; history loads;
//   - A replies, reacts, edits, forwards, selects and deletes, from a
//     message's context menu (a right click, a long press on a phone); B
//     receives the reply, the reaction, the edit and the forward, and no
//     longer has the deleted message;
//   - B replies, edits, deletes and sends an album: A shows the quote, the
//     earlier text and a kept copy of the deleted message, and the album as
//     one group;
//   - search: in the open chat and across chats (Telegram's own search),
//     jumping to the message;
//   - a pinned message shows in the bar under the header;
//   - the chat list: pin, mark unread and read, archive and unarchive;
//   - stickers: a public pack's sticker from B opens its pack, A adds it,
//     sends a sticker from the panel, and removes the pack again;
//   - the composer: Enter sends and keeps the message field focused;
//   - the player: one thing plays at a time (voice, round video), the bar's
//     Previous and Next, a voice message playing on into the next;
//   - a profile's Files and Voice tabs; Saved Messages' "Show all saved
//     messages"; on Android the phone's Back closes a profile;
//   - ghost mode: with it on, B's message stays unread and B's voice and
//     round video messages played here stay unplayed for B; off, they are
//     read and played;
//   - touch: a swipe on a message replies, a swipe on the chat goes back
//     (web and Android, through DevTools touch events);
//   - saving: on Android a photo goes to Downloads;
//   - the viewer's video player: Pause, Play, and a seek drag that moves
//     the video while the handle is still held;
//   - a round video message full screen: it goes on from where its circle
//     was, its controls sit under the circle, their Pause pauses it;
//   - photo zoom in the viewer: a pinch (web, Android), Ctrl and the wheel
//     (web, desktop) and a double tap or click zoom the photo, never the
//     page, and the chat is as it was once the viewer closes;
//   - the open chat's Call (a notice, nothing else) and Auto-delete (1 day
//     as B sees it, then Off again);
//   - the player bar's Seek: dragged, it moves the voice message while it is
//     still held, and the bar's time follows;
//   - "Show in chat" from the profile's Files, Voice and Links tabs and from
//     the media viewer: what covered the chat closes, and it jumps there;
//   - "Forwarded from": a channel post's opens the channel at the post, a
//     Saved Messages copy's opens the chat it came from, a hidden account's
//     says so;
//   - the menu's last line names the build;
//   - "Go to first message": the popup counts the messages while the
//     history pages back, the thread shows the chat's first message (the
//     helper's paging agrees) and pages forward; a second time it is at
//     once; nothing is marked read;
//   - "Download all chats in the background": Settings counts the chats,
//     the count moves, and switched off the client stops.
//   - joining: a t.me link opens a public channel in the app with Join
//     channel, which joins (Leave channel leaves again); a post link opens
//     it at the post; an invite link shows its chat and joins it; a broken
//     one says so;
//   - typing status: B typing and recording shows in the header and row;
//     A typing (and recording) shows for B, and in ghost mode nothing does.
//   - polls (`polls`): a poll B forwards takes A's vote (B reads it as a
//     voter), shows B's vote live, Retract vote takes A's back; a quiz
//     marks a wrong answer and the right one and shows its explanation;
//     Create poll in Saved Messages, Vote with two ticks, Stop poll;
//   - sending options (`schedule`): Send without sound reaches B; Schedule
//     message waits in Telegram (not in the thread, not at B), the
//     header's list shows it, Reschedule moves it a day, Send now sends
//     it to B, Delete removes another; Send when online where offered.
//   - search by sender (`sender`): in the test group, B's message's
//     "Messages from" finds only B's messages, with words too; the search's
//     member picker finds B by name;
//   - a message's Details (`details`): the time to the second, the ids, a
//     photo's size, type and dimensions; no link in a private chat;
//   - deleted messages (`deleted`): B's deleted text and photo stay marked
//     (the photo's picture too), the chat menu lists them and goes to one,
//     a message seen before a restart and deleted after it is kept, and
//     Clear forgets them.
//   - forum topics (`topics`): B's test forum opens to its topic list; B's
//     message moves its topic's row live; the topic opens its own thread,
//     where A's message goes (into the topic, as B reads it) and B's next
//     one shows live; Back goes to the topics, then leaves the forum;
//   - comments (`comments`): a new post in the test channel says "Leave a
//     comment", which opens its comments with the post on top; A's comment
//     is under the post in Telegram; Back returns to the post, which counts
//     it.
//   - read without a network (`offline`, desktop only: the app goes through
//     a proxy of the run's own, which is stopped; web/src/readHere.ts): the
//     chat's number goes at once; back online B sees it read, in ghost mode
//     not, and the number stays away; a new message counts as one; a chat
//     marked unread meanwhile stays so.
// Screenshots go to CRM_CHAT_SHOTS. Never prints secrets or names.
import { spawn } from 'node:child_process'
import { existsSync } from 'node:fs'
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { setTimeout as delay } from 'node:timers/promises'
import { attachFiles, chooseTelegram, holdAndLock, shellFromEnv } from './driver.mjs'
import { accountSettings, settingsOf, settingsPage } from './settings-pages.mjs'
import { socksProxy } from './socks.mjs'

const shots = process.env.CRM_CHAT_SHOTS ?? join(tmpdir(), 'crm-chat-features')
const helper = process.env.CRM_CHAT_QR_APPROVER ?? ''
// Public packs to try, in order: Telegram's own animated ones.
const PACKS = (process.env.CRM_CHAT_STICKER_PACKS ?? 'HotCherry,UtyaDuck,Animals').split(',')
// Public channels to forward a post from, in order (Telegram's public search).
const CHANNELS = process.env.CRM_CHAT_CHANNELS ?? 'telegram,durov,TelegramTips'

const redact = text =>
  String(text)
    .replace(/tg:\/\/\S+/gi, 'tg://[redacted]')
    .replace(/token=[^\s&'"]+/gi, 'token=[redacted]')
    .replace(/\b[a-f0-9]{32}\b/gi, '[redacted]')

const note = line => console.log(redact(line))
const fail = message => new Error(message)

if (helper === '' || !existsSync(helper)) {
  console.error('integration-test-features: CRM_CHAT_QR_APPROVER is missing')
  process.exit(1)
}

// Runs a command; resolves to its output. `onLine` sees each line of it as
// it comes (a long helper command's progress).
const run = (command, args, env = {}, onLine = undefined) =>
  new Promise((resolve, reject) => {
    const child = spawn(command, args, {
      env: { ...process.env, ...env },
      stdio: ['ignore', 'pipe', 'pipe'],
    })
    let out = ''
    let err = ''
    let partial = ''
    child.stdout.on('data', chunk => {
      out += String(chunk)
      if (onLine !== undefined) {
        const lines = (partial + String(chunk)).split('\n')
        partial = lines.pop() ?? ''
        lines.forEach(onLine)
      }
    })
    child.stderr.on('data', chunk => {
      err += String(chunk)
    })
    child.on('error', reject)
    child.on('close', (code, signal) =>
      code === 0
        ? resolve(out)
        : reject(
            fail(
              `${command.split('/').pop()} ${args[0]} ${args[1] ?? ''} exited ${code ?? `by ${signal}`}: ${redact(err).slice(-400)}`,
            ),
          ),
    )
  })

const helperRun = (...args) => run(helper, args)

const decodeQr = async file => {
  const out = await run('zbarimg', ['-q', '--raw', file])
  const link = out
    .split('\n')
    .map(line => line.trim())
    .find(line => line.startsWith('tg://login?token='))
  if (link === undefined) {
    throw fail('QR did not decode to a login link')
  }
  return link
}

// Steps to run: all, or those CRM_CHAT_ONLY names (comma separated); the
// login always runs. Steps after `messages` need its messages.
const only = (process.env.CRM_CHAT_ONLY ?? '').split(',').filter(Boolean)
const runs = step => only.length === 0 || only.includes(step)

// How long "Go to first message" may page the chat with B back (the
// helper's own paging too), and how long the background download has to
// move its count.
const FIRST_WAIT_MS = Number(process.env.CRM_CHAT_FIRST_WAIT_S ?? 900) * 1000
const BACKFILL_WAIT_MS = Number(process.env.CRM_CHAT_BACKFILL_WAIT_S ?? 180) * 1000
// The whole run's limit: 25 minutes, and what those two may take besides.
const RUN_LIMIT_MS =
  process.env.CRM_CHAT_LIMIT_S === undefined
    ? 1_500_000 + (runs('firstmessage') ? 2 * FIRST_WAIT_MS : 0) + (runs('backfill') ? BACKFILL_WAIT_MS + 120_000 : 0)
    : Number(process.env.CRM_CHAT_LIMIT_S) * 1000
setTimeout(async () => {
  console.log(`FAIL the run took longer than ${RUN_LIMIT_MS / 1000}s`)
  // The shell goes too, so nothing it started (a background download) runs on.
  await Promise.race([opened?.close(), delay(30_000)]).catch(() => undefined)
  process.exit(1)
}, RUN_LIMIT_MS).unref()

const work = await mkdtemp(join(tmpdir(), 'crm-features-'))
const runStarted = Math.floor(Date.now() / 1000) - 5
await mkdir(shots, { recursive: true })
let opened
let failed = false
const results = []
const check = (name, ok, detail = '') => {
  results.push({ name, ok })
  note(`${ok ? 'pass' : 'FAIL'} ${name}${detail === '' ? '' : ` (${detail})`}`)
  if (!ok) {
    failed = true
  }
}

const waitFor = async (probe, timeout = 30_000) => {
  const deadline = Date.now() + timeout
  while (Date.now() < deadline) {
    if (await probe().catch(() => false)) {
      return true
    }
    await delay(250)
  }
  return false
}

try {
  const ff = (...args) => run('ffmpeg', ['-hide_banner', '-loglevel', 'error', '-y', ...args])
  const photoA = join(work, 'album-1.jpg')
  const photoB = join(work, 'album-2.jpg')
  const shade = Date.now() % 200
  await ff('-f', 'lavfi', '-i', `color=c=0x${(0x204060 + shade).toString(16)}:s=800x600`, '-frames:v', '1', photoA)
  await ff('-f', 'lavfi', '-i', `testsrc=size=600x800`, '-frames:v', '1', photoB)

  const peerTitle = (await helperRun('peer'))
    .split('\n')
    .find(line => line.startsWith('peer-chat-title='))
    ?.slice('peer-chat-title='.length)
    .trim()
  if (!peerTitle) {
    throw fail('helper did not report the peer chat')
  }
  note('peer chat found')
  // A run that stopped half way may have left A's chat with B archived or
  // pinned: back in the main list first, where the steps look for it.
  await helperRun('peer-do', 'a-restore').catch(error => note(`restore: ${error}`))

  const profile = process.env.CRM_CHAT_PROFILE ?? join(work, 'profile')
  opened = await shellFromEnv({
    profile,
    web: {
      args: ['--use-fake-ui-for-media-stream', '--use-fake-device-for-media-stream'],
      permissions: ['microphone'],
    },
  })
  const page = opened.shell
  note(`shell ${opened.label}`)
  const shot = name => page.screenshot(join(shots, name)).catch(() => undefined)

  // Log in as A.
  const qr = page.locator('img[alt="Telegram login QR code"]')
  const peerRow = () => page.locator('.chat-row').filter({ hasText: peerTitle }).first()
  const shownBy = Date.now() + 60_000
  while (!(await qr.isVisible()) && !(await peerRow().isVisible())) {
    if (Date.now() > shownBy) {
      throw fail('neither the QR nor the chat list showed within 60s')
    }
    await chooseTelegram(page)
    await delay(200)
  }
  if (await qr.isVisible()) {
    const qrFile = join(work, 'qr.png')
    await qr.screenshot({ path: qrFile })
    const link = await decodeQr(qrFile)
    await rm(qrFile, { force: true })
    await run(helper, ['approve'], { CRM_CHAT_QR_LINK: link })
  }
  await peerRow().waitFor({ state: 'visible', timeout: 60_000 })
  check('login', true)

  // The connection bar goes once TDLib is connected and up to date.
  const connection = page.getByRole('status', { name: 'Connection' })
  check(
    'the connection bar goes once connected',
    await waitFor(async () => (await connection.count()) === 0, 60_000),
  )

  // Open the peer chat: its history loads (messages, or "No messages").
  await peerRow().click()
  const thread = page.locator('[aria-label="Open chat"]')
  const composer = page.getByRole('textbox', { name: 'Message' })
  await composer.waitFor({ timeout: 30_000 })
  check(
    'the history loads',
    await waitFor(
      async () =>
        (await thread.locator('.tg-message').count()) > 0 ||
        (await thread.getByText('No messages here yet').count()) > 0,
    ),
  )
  await shot('01-open.png')

  const nonce = Date.now().toString(36)
  // The message whose own text is `text` (not one quoting it in a reply).
  const exactly = text => new RegExp(`^${text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}$`)
  const bubble = text =>
    thread
      .locator('.tg-message')
      .filter({ has: page.locator('.tg-text').filter({ hasText: exactly(text) }) })
      .last()
  const menuItem = name => page.getByRole('menuitem', { name, exact: true })
  // Opens a message's menu and waits until Telegram has said what the
  // message allows, so the items stop moving.
  const menuReady = async () => {
    const menu = page.getByRole('menu', { name: 'Message menu' })
    await menu.waitFor({ timeout: 10_000 })
    const ready = await waitFor(async () => (await menu.getAttribute('aria-busy')) === 'false', 10_000)
    if (!ready) {
      note('the message menu did not hear from Telegram within 10 s')
    }
  }
  const openMenu = async text => {
    await bubble(text).locator('.tg-bubble, .tg-bare').first().rightClick()
    await menuReady()
  }
  const send = async text => {
    await composer.fill(text)
    await page.press('Enter')
    await bubble(text).waitFor({ timeout: 30_000 })
  }
  // A sent message has its Telegram id once its `data-message-id` is set.
  const delivered = text =>
    waitFor(async () => (await bubble(text).getAttribute('data-message-id')) !== null, 30_000)

  // An attribute of the only element a locator matches, or null at once
  // when there is none (a probe must not wait out the driver's timeout).
  const attrOf = async (locator, name) =>
    (await locator.count()) === 1 ? locator.getAttribute(name, { timeout: 2_000 }) : null
  const menuButton = page.getByRole('button', { name: 'Menu', exact: true })
  // A phone shows the chat list or a chat, not both: back to the list (the
  // chat header's Back, or the Archive's) when it is hidden.
  const showList = async () => {
    if (await menuButton.isVisible()) return
    for (const name of ['Back', 'Back to chats']) {
      const back = page.getByRole('button', { name, exact: true })
      if (await back.isVisible()) {
        await back.click()
        break
      }
    }
    await menuButton.waitFor({ timeout: 10_000 })
  }
  // The list's menu (Saved messages, Archived chats, Settings), opened.
  const listMenu = async () => {
    await showList()
    await menuButton.click()
    const menu = page.getByRole('menu', { name: 'Menu', exact: true })
    await menu.waitFor({ timeout: 5_000 })
    return menu
  }
  // The chat with B, open (from the list, on a phone after going back to it).
  const openPeer = async () => {
    const info = page.getByRole('button', { name: 'Chat info' })
    if (
      (await info.count()) === 1 &&
      ((await info.textContent()) ?? '').includes(peerTitle) &&
      (await composer.isVisible())
    ) {
      return
    }
    await showList()
    await peerRow().click()
    await composer.waitFor({ timeout: 30_000 })
  }
  // The thread at its newest messages: a found message leaves it detached
  // from them, and then new ones are not appended.
  const toNewest = async () => {
    await openPeer()
    const down = page.getByRole('button', { name: 'Scroll to newest messages' })
    if (await down.isVisible()) {
      await down.click()
      await waitFor(async () => (await down.count()) === 0, 15_000)
    }
  }
  // The thread's newest row (the list renders only rows near the view).
  const newestRow = () => thread.locator('[data-key]').last()
  const newestKey = () => newestRow().getAttribute('data-key', { timeout: 2_000 }).catch(() => '')
  const rowByKey = key => thread.locator(`[data-key="${key.replace(/["\\]/g, '\\$&')}"]`)
  // The helper (`args`) has B add a message here; resolves to the row it
  // shows in ('' if none showed with `shows`, a CSS selector) and to what
  // the helper printed.
  const rowFromB = async (shows, ...args) => {
    const before = await newestKey()
    const out = await helperRun(...args)
    let key = ''
    await waitFor(async () => {
      const now = await newestKey()
      if (now !== before && now !== '' && (await newestRow().locator(shows).count()) > 0) {
        key = now
        return true
      }
      return false
    }, 60_000)
    return { key, out }
  }
  // B sends a file; resolves to the row it shows in here ('' if it did not
  // show with `shows`, a CSS selector) and to B's id for it.
  const mediaFromB = async (shows, ...args) => {
    const { key, out } = await rowFromB(shows, 'peer-send', ...args)
    return { key, id: out.match(/^peer-send: id (\S+)$/m)?.[1] ?? '' }
  }
  // The open chat's message with (A's) Telegram id `id`, and the same once
  // the page jumped there (highlighted, as a found message is).
  const messageById = id => thread.locator(`.tg-message[data-message-id="${id}"]`)
  const jumpedTo = id => thread.locator(`.tg-message.tg-jumped[data-message-id="${id}"]`)
  // A's id for the message in the thread's row `key` (null when none).
  const idInRow = key => (key === '' ? null : attrOf(rowByKey(key).locator('.tg-message[data-message-id]'), 'data-message-id'))
  // Whether the only element a locator matches is, at least partly, inside
  // the view it scrolls in (the thread's); false when there is none.
  const inView = async locator =>
    (await locator.count()) === 1 &&
    (await locator
      .evaluate(
        el => {
          let view = el.parentElement
          while (view !== null && !/(auto|scroll)/.test(getComputedStyle(view).overflowY)) {
            view = view.parentElement
          }
          const box = el.getBoundingClientRect()
          const port = (view ?? document.documentElement).getBoundingClientRect()
          return box.height > 0 && box.bottom > port.top + 4 && box.top < port.bottom - 4
        },
        undefined,
        { timeout: 2_000 },
      )
      .catch(() => false))
  // Waits for the thread to show message `id` jumped to: highlighted, in view.
  const shownJumped = id => waitFor(() => inView(jumpedTo(id)), 30_000)
  // B sends one tall message (60 lines), so at the newest what came before
  // it is out of view and a jump there has to scroll. Resolves to whether
  // it showed.
  const tallFromB = async label => {
    const head = `${label}-${nonce}`
    await helperRun('peer-send', 'text', `${head}\n${'·\n'.repeat(59)}·`)
    return waitFor(async () => (await thread.locator('.tg-text').filter({ hasText: head }).count()) > 0, 30_000)
  }
  // The open chat's title, as its header says it (a chat's name, or "Saved
  // Messages"), whitespace collapsed.
  const openTitle = async () =>
    (
      (await page
        .getByRole('button', { name: 'Chat info' })
        .textContent({ timeout: 2_000 })
        .catch(() => '')) ?? ''
    )
      .replace(/\s+/g, ' ')
      .trim()
  // Ghost mode, on or off, from Settings; resolves to whether it is so.
  const setGhost = async on => {
    const menu = await listMenu()
    await menu.getByRole('button', { name: 'Settings', exact: true }).click()
    const dialog = page.getByRole('dialog', { name: 'Settings', exact: true })
    await dialog.waitFor({ timeout: 5_000 })
    await settingsPage(dialog, 'Privacy')
    const toggle = dialog.getByRole('switch', { name: 'Ghost mode', exact: true })
    const isOn = async () => (await toggle.getAttribute('aria-checked')) === 'true'
    if ((await isOn()) !== on) {
      await toggle.click()
    }
    const done = await waitFor(async () => (await isOn()) === on, 5_000)
    await dialog.getByRole('button', { name: 'Close settings' }).click()
    return done
  }
  // Whether B sees its voice or round video message `id` played (true or
  // false; undefined when the helper could not tell), waiting up to `wait`
  // seconds for it to be.
  const playedByA = async (id, wait = 0) => {
    if (id === '') return undefined
    const out = await helperRun('peer-do', 'played', id, String(wait)).catch(error => {
      note(`peer-do played: ${error.message}`)
      return ''
    })
    const found = out.match(/^peer-do: played listened=(true|false)$/m)
    return found === null ? undefined : found[1] === 'true'
  }
  // Closes the player bar, when it shows.
  const closePlayer = async () => {
    const close = page.getByRole('region', { name: 'Player' }).getByRole('button', { name: 'Close player' })
    if ((await close.count()) > 0) {
      await close.click().catch(() => undefined)
    }
  }
  // The media viewer; closing it (its Close, or Escape if that missed)
  // resolves to whether it went.
  const mediaViewer = page.getByRole('dialog', { name: 'Media viewer' })
  const closeViewer = async () => {
    if ((await mediaViewer.count()) === 0) return true
    await mediaViewer.getByRole('button', { name: 'Close', exact: true }).click({ timeout: 10_000 }).catch(() => undefined)
    if (await waitFor(async () => (await mediaViewer.count()) === 0, 5_000)) return true
    await page.press('Escape').catch(() => undefined)
    return waitFor(async () => (await mediaViewer.count()) === 0, 5_000)
  }
  // Page errors and console errors so far.
  const pageErrors = async () =>
    (await page.problems()).filter(event => event.kind !== 'console' || event.type === 'error')

  if (runs('messages')) {
    // The Send button leaves the message field focused (a phone's keyboard
    // stays open), and A's message gets one check, then two once B reads it.
    const viaButton = `a-button-${nonce}`
    await composer.fill(viaButton)
    await page.getByRole('button', { name: 'Send', exact: true }).click()
    await bubble(viaButton).waitFor({ timeout: 30_000 })
    const active = await page.evaluate(() => {
      const element = document.activeElement
      return `${element?.tagName ?? 'none'} "${element?.getAttribute('aria-label') ?? ''}"`
    })
    check('sending with the button keeps the message field focused', active.endsWith('"Message"'), active)
    await delivered(viaButton)
    check(
      'a sent message has one check',
      await waitFor(async () => (await bubble(viaButton).getByRole('img', { name: 'Sent' }).count()) > 0, 15_000),
    )
    await helperRun('peer-do', 'read')
    check(
      'once B reads it, it has two',
      await waitFor(async () => (await bubble(viaButton).getByRole('img', { name: 'Read' }).count()) > 0, 30_000),
    )

    // B's messages, for A to act on.
    const fromB = `b-${nonce}`
    const changing = `b-edit-${nonce}`
    await helperRun('peer-send', 'text', fromB)
    await helperRun('peer-send', 'text', changing)
    check(
      'messages from B show live',
      await waitFor(async () => (await bubble(changing).count()) > 0),
    )

    // A replies to B's message from its menu.
    const replyText = `a-reply-${nonce}`
    await openMenu(fromB)
    await shot('02-menu.png')
    await menuItem('Reply').click()
    const replying = page.getByRole('status', { name: 'Replying' })
    check('Reply shows who is answered', await waitFor(() => replying.isVisible(), 5_000))
    await send(replyText)
    check(
      'the reply quotes the message',
      await waitFor(async () => (await bubble(replyText).locator('.tg-reply-quote').filter({ hasText: fromB }).count()) > 0),
    )
    await delivered(replyText)

    // A reacts to B's message.
    await openMenu(fromB)
    await page.getByRole('button', { name: 'React 👍' }).click()
    check(
      'a reaction shows on the message',
      // The chip's emoji is an image; its label names it.
      await waitFor(async () => (await bubble(fromB).locator('.tg-reaction[aria-label^="👍 "]').count()) > 0),
    )

    // A pins B's message: the bar under the header shows it; then unpins.
    await openMenu(fromB)
    const pinItem = menuItem('Pin')
    if (await waitFor(async () => (await pinItem.count()) > 0, 10_000)) {
      await pinItem.click()
      const bar = page.locator('.tg-pinned-bar')
      check(
        'a pinned message shows in the bar',
        await waitFor(async () => ((await bar.textContent()) ?? '').includes(fromB), 15_000),
      )
      await openMenu(fromB)
      await menuItem('Unpin').click()
      check('an unpinned message leaves the bar', await waitFor(async () => (await bar.count()) === 0, 15_000))
    } else {
      check('Pin is offered for a message', false)
      await page.getByRole('button', { name: 'Close menu' }).first().click().catch(() => undefined)
    }

    // A edits its own message.
    const toEdit = `a-edit-${nonce}`
    const edited = `a-edited-${nonce}`
    await send(toEdit)
    await delivered(toEdit)
    await openMenu(toEdit)
    await menuItem('Edit').click()
    check(
      'Edit puts the text in the composer',
      // The composer is an editable element, not an input (emojiField.ts).
      await waitFor(async () => (await composer.evaluate(field => field.value ?? field.textContent)) === toEdit, 5_000),
    )
    await composer.fill(edited)
    await page.press('Enter')
    // The edited message, by its new text.
    const editedBubble = () => thread.locator('.tg-message').filter({ hasText: edited }).last()
    check(
      'the edited message shows its new text, marked edited',
      await waitFor(async () => (await editedBubble().locator('.tg-edited-mark').count()) > 0),
    )

    // A deletes its own message, for everyone.
    const toDelete = `a-delete-${nonce}`
    await send(toDelete)
    await delivered(toDelete)
    await openMenu(toDelete)
    await menuItem('Delete').click()
    const dialog = page.getByRole('dialog', { name: 'Delete message' })
    await dialog.waitFor({ timeout: 5_000 })
    await dialog.getByRole('button', { name: 'Delete', exact: true }).click()
    check(
      'a deleted message goes',
      await waitFor(async () => (await bubble(toDelete).count()) === 0),
    )

    // Selection: pick two messages, then cancel.
    await openMenu(replyText)
    await menuItem('Select').click()
    const selected = page.locator('[aria-label="Selected messages"]')
    const picked = await waitFor(async () => (await selected.locator('[role=status]').textContent()) === '1 message', 5_000)
    await editedBubble().click()
    const both = await waitFor(async () => (await selected.locator('[role=status]').textContent()) === '2 messages', 5_000)
    check('messages can be selected', picked && both)
    await shot('03-selected.png')
    await page.getByRole('button', { name: 'Cancel selection' }).click()

    // A forwards B's message into the chat itself.
    await openMenu(fromB)
    await menuItem('Forward').click()
    const picker = page.getByRole('dialog', { name: 'Forward to' })
    await picker.waitFor({ timeout: 5_000 })
    await picker.getByRole('button', { name: `Forward to ${peerTitle}` }).click()
    check(
      'a forwarded message shows where it came from',
      await waitFor(async () =>
        (await thread.locator('.tg-message').filter({ has: page.locator('.tg-forwarded') }).filter({ hasText: fromB }).count()) > 0,
      ),
    )
    await shot('04-forwarded.png')

    // B replies, edits and deletes; A keeps what was there.
    const bReply = `b-reply-${nonce}`
    await helperRun('peer-do', 'reply', bReply)
    check(
      "B's reply shows the quote",
      await waitFor(async () => (await bubble(bReply).locator('.tg-reply-quote').count()) > 0),
    )
    const changed = `b-changed-${nonce}`
    await helperRun('peer-do', 'edit', changing, changed)
    const earlier = bubble(changed).locator('.tg-earlier')
    check(
      "B's edit shows, with the earlier text kept",
      await waitFor(async () => (await earlier.count()) > 0),
    )
    if ((await earlier.count()) > 0) {
      await earlier.getByRole('button').click()
      check(
        'the earlier text can be read',
        await waitFor(async () => (await earlier.locator('li').filter({ hasText: changing }).count()) > 0, 5_000),
      )
    }
    await helperRun('peer-do', 'delete', changed)
    check(
      "B's deleted message stays here, marked deleted",
      await waitFor(async () => (await bubble(changed).locator('.tg-deleted-mark').count()) > 0),
    )
    await shot('05-kept.png')

    // B sends two photos as an album: one group here.
    await helperRun('peer-do', 'album', photoA, photoB)
    const album = thread.locator('.tg-album').last()
    check(
      'an album shows as one group',
      await waitFor(async () => (await album.locator('.tg-album-cell').count()) === 2, 60_000),
    )
    await shot('06-album.png')

    // Translation: Telegram's, shown under the original.
    await openMenu(bReply)
    if ((await menuItem('Translate').count()) > 0) {
      await menuItem('Translate').click()
      const translation = bubble(bReply).locator('.tg-translation')
      const done = await waitFor(async () => {
        const text = await translation.textContent()
        return text !== null && text !== 'Translating…'
      })
      check('Translate shows a result under the message', done)
      note(`translation: ${(await translation.textContent().catch(() => '')) === 'This message could not be translated.' ? 'refused by Telegram' : 'translated'}`)
    } else {
      await page.press('Escape')
      await page.getByRole('button', { name: 'Close menu' }).first().click().catch(() => undefined)
      note('skip translate: not offered for this message')
    }

    // Search in the open chat: Telegram's search, jumping to the message.
    await page.getByRole('button', { name: 'Search' }).first().click()
    await page.getByRole('searchbox', { name: 'Search messages' }).fill(fromB)
    check(
      'search in the chat finds the message',
      await waitFor(async () => /of \d+/.test((await page.locator('.tg-chat-search [role=status]').textContent()) ?? ''), 20_000),
    )
    await page.getByRole('button', { name: 'Close search' }).click()

    // Search across chats: a found message opens its chat, scrolled to it.
    const listSearch = page.getByRole('searchbox', { name: 'Search chats' })
    if (await listSearch.isVisible()) {
      await listSearch.fill(bReply)
      const found = page.locator('.tg-found-message').first()
      const listed = await waitFor(() => found.isVisible(), 20_000)
      check('Telegram search finds the message across chats', listed)
      if (listed) {
        await found.click()
        check(
          'a found message opens, highlighted',
          await waitFor(async () => (await thread.locator('.tg-jumped').count()) > 0, 20_000),
        )
      }
      await listSearch.fill('').catch(() => undefined)
    } else {
      note('skip search across chats: the list is hidden on this screen')
    }

    // Swipes, on touch shells: a message left replies, the chat right goes back.
    if (typeof page.swipe === 'function') {
      const box = await bubble(bReply).locator('.tg-bubble').first().boundingBox()
      if (box !== null) {
        const y = box.y + box.height / 2
        await page.swipe(box.x + box.width - 10, y, box.x + box.width - 140, y)
        check('a swipe left on a message replies', await waitFor(() => replying.isVisible(), 5_000))
        await page.getByRole('button', { name: 'Cancel reply' }).click().catch(() => undefined)
        // Across the open chat itself (beside the list on a wide screen).
        const pane = await page.locator('.tg-open-chat').boundingBox()
        const mid = pane.y + pane.height / 2
        await page.swipe(pane.x + pane.width * 0.15, mid, pane.x + pane.width * 0.9, mid)
        check(
          'a swipe right on the chat goes back to the list',
          await waitFor(async () => (await composer.count()) === 0, 5_000),
        )
        await peerRow().click()
        await composer.waitFor({ timeout: 30_000 })
      }
    } else {
      note('skip swipes: this shell has no touch input')
    }

    // Saving a photo: to Downloads in the Android app.
    if (page.target === 'android') {
      const cell = album.locator('.tg-album-cell').first()
      await cell.rightClick()
      await menuReady()
      await menuItem('Save to device').click()
      const notice = page.locator('button[role=status]').filter({ hasText: 'Saved to' })
      const saved = await waitFor(() => notice.isVisible(), 30_000)
      const where = saved ? ((await notice.textContent()) ?? '').replace('Saved to ', '') : ''
      const listed = saved ? await page.adb('shell', 'ls', '/sdcard/Download/').catch(() => '') : ''
      check('Save puts the photo in Downloads', saved && listed.includes(where.split('/').pop() ?? '?'))
    }

    // What B received from A.
    const received = (await helperRun('peer-read', String(runStarted), '3')).split('\n').filter(line => line.startsWith('peer-read: '))
    check('B received the reply', received.some(line => line.includes(replyText) && line.includes(`[reply-to ${fromB}`)))
    check('B sees the reaction', received.some(line => line.includes(`outgoing text ${fromB}`) && line.includes('[reaction 👍 1]')))
    check('B received the edit', received.some(line => line.includes(edited) && line.includes('[edited]')))
    check('B has no copy of the deleted message', !received.some(line => line.includes(toDelete)))
    check('B received the forward', received.some(line => line.includes(`incoming text ${fromB}`) && line.includes('[forwarded]')))

  }

  if (runs('composer')) {
    // Enter sends and leaves the message field focused and empty, as the
    // Send button does (a phone's keyboard stays open from one message to
    // the next), also once Telegram has the message and its bubble changed.
    await openPeer()
    const focused = async () =>
      (await page.evaluate(() => document.activeElement?.getAttribute('aria-label') ?? '')) === 'Message'
    const viaEnter = `a-enter-${nonce}`
    await composer.fill(viaEnter)
    await page.press('Enter')
    await bubble(viaEnter).waitFor({ timeout: 30_000 })
    check('sending with Enter keeps the message field focused', await focused())
    check(
      'sending with Enter empties the message field',
      ((await composer.textContent()) ?? '').trim() === '',
    )
    const enterSent = await delivered(viaEnter)
    check('the field is still focused once Telegram has the message', enterSent && (await focused()))
    if (page.target === 'android') {
      // The Send button too, on the phone: the field stays the active
      // element once the message is in Telegram.
      const viaButton = `a-tap-${nonce}`
      await composer.fill(viaButton)
      await page.getByRole('button', { name: 'Send', exact: true }).click()
      await bubble(viaButton).waitFor({ timeout: 30_000 })
      const tapSent = await delivered(viaButton)
      const active = await page.evaluate(() => {
        const element = document.activeElement
        return `${element?.tagName ?? 'none'} "${element?.getAttribute('aria-label') ?? ''}"`
      })
      check('on Android the field stays focused after the Send button, once sent', tapSent && (await focused()), active)
    }
  }

  // Voice messages: how long each part of sending one takes. A recorded
  // one where the shell has a test microphone (Chromium's fake device; the
  // Android test build only with CRM_CHAT_ANDROID_MIC=1), and in every shell
  // a ten-second Ogg Opus file through the paper clip, which takes the same
  // upload path.
  if (runs('voice')) {
    // The thread's newest row (the list renders only rows near the view).
    const last = () => thread.locator('[data-key]').last()
    const lastKey = () => last().getAttribute('data-key').catch(() => '')
    // Times a send: until its bubble shows (the client queued it), and until
    // Telegram has it (no "Sending…", a Telegram id).
    const timed = async (label, trigger) => {
      const before = await lastKey()
      const start = Date.now()
      await trigger()
      const shownAt = (await waitFor(async () => (await lastKey()) !== before, 90_000))
        ? Date.now()
        : undefined
      const sentAt = (await waitFor(
        async () =>
          (await last().getByText('Sending…').count()) === 0 &&
          (await last().locator('[role=status][aria-label=Sending]').count()) === 0 &&
          (await last().locator('[data-message-id]').count()) > 0,
        180_000,
      ))
        ? Date.now()
        : undefined
      const shown = shownAt === undefined ? 'never' : `${shownAt - start} ms`
      const sent = sentAt === undefined ? 'never' : `${sentAt - start} ms`
      note(`${label}: shown after ${shown}, sent after ${sent}`)
      if (shownAt === undefined) {
        // Where the thread was: scrolled away from its newest, or not
        // showing it at all.
        const view = await thread
          .evaluate(el => {
            let scroller = el.querySelector('.tg-message')
            while (scroller !== null && !/(auto|scroll)/.test(getComputedStyle(scroller).overflowY)) {
              scroller = scroller.parentElement
            }
            const keys = [...el.querySelectorAll('[data-key]')].slice(-3).map(row => row.getAttribute('data-key'))
            return JSON.stringify({
              top: scroller === null ? null : Math.round(scroller.scrollTop),
              height: scroller?.scrollHeight ?? null,
              client: scroller?.clientHeight ?? null,
              keys,
            })
          })
          .catch(error => String(error))
        const down = await page.getByRole('button', { name: 'Scroll to newest messages' }).count()
        note(`${label}: the thread ${view}; Scroll to newest messages shown: ${down > 0}`)
      }
      return sentAt === undefined ? Infinity : sentAt - start
    }
    const micOk = page.target === 'web' || (page.target === 'android' && process.env.CRM_CHAT_ANDROID_MIC === '1')
    if (micOk) {
      // Held, dragged up to lock, let go: it records on until Send.
      await holdAndLock(page, page.getByRole('button', { name: 'Record voice message' }))
      await page.getByRole('status', { name: 'Recording voice message' }).waitFor({ timeout: 10_000 })
      await delay(10_000)
      const took = await timed('recorded 10 s voice', () =>
        page.getByRole('button', { name: 'Send voice message' }).click(),
      )
      check('a recorded 10 s voice message is sent within 5 s', took < 5_000, `${took} ms`)
    } else {
      note('skip recording: no test microphone in this shell')
    }
    const text = `t-${nonce}`
    await timed('text', async () => {
      await composer.fill(text)
      await page.press('Enter')
    })
    const shade = Date.now() % 200
    const voiceFile = join(work, 'voice10.ogg')
    await ff('-f', 'lavfi', '-i', `sine=frequency=${300 + shade}`, '-t', '10', '-c:a', 'libopus', '-b:a', '32k', voiceFile)
    const photoFile = join(work, 'small.jpg')
    await ff('-f', 'lavfi', '-i', `color=c=0x${(0x402010 + shade).toString(16)}:s=640x480`, '-frames:v', '1', photoFile)
    const docFile = join(work, 'note.txt')
    await writeFile(docFile, `crm-chat ${nonce}\n`)
    const took = await timed('10 s Ogg Opus file', () => attachFiles(page, voiceFile))
    await timed('640x480 photo', () => attachFiles(page, photoFile))
    await timed('small document', () => attachFiles(page, docFile))
    const shown = await page.getByRole('alert').first().textContent().catch(() => null)
    if (shown) note(`page error: ${shown}`)
    await shot('10-voice.png')
    check('a 10 s voice file is sent within 5 s', took < 5_000, `${took} ms`)
    if (page.target === 'android') {
      // Out of the app and back after a while, as on a phone: the page has
      // TDLib reopen its connections (a phone's may have died meanwhile),
      // and a voice message still goes at once.
      const { package: pkg, activity } = page.options
      await page.adb('logcat', '-c')
      await page.adb('shell', 'input', 'keyevent', 'KEYCODE_HOME')
      await delay(12_000)
      await page.adb('shell', 'am', 'start', '-n', `${pkg}/${activity}`)
      check(
        'back in the app after a while, Telegram reconnects',
        await waitFor(
          async () => (await page.adb('logcat', '-d', '-s', 'RustStdoutStderr')).includes('crm-chat: network changed'),
          15_000,
        ),
      )
      const back = await timed('10 s Ogg Opus file after coming back', () =>
        attachFiles(page, voiceFile),
      )
      check('after coming back a 10 s voice file is sent within 5 s', back < 5_000, `${back} ms`)
    }
  }

  if (runs('player')) {
    // One thing plays at a time (web/src/player.ts): a second voice message
    // stops the first, a round video stops a voice message and the other
    // way round; the bar's Previous and Next step through the chat's voice
    // messages, and one plays on into the next when it ends. B sends three
    // 8 s voice messages and an 8 s round video: long enough that none ends
    // on its own while a step runs.
    await toNewest()
    const seconds = '8'
    const tone = async (name, hz) => {
      const file = join(work, name)
      await ff('-f', 'lavfi', '-i', `sine=frequency=${hz}`, '-t', seconds, '-c:a', 'libopus', '-b:a', '32k', file)
      return file
    }
    const roundFile = join(work, 'player-round.mp4')
    await ff(
      '-f', 'lavfi', '-i', 'color=c=0x6a4c93:size=384x384:rate=25',
      '-f', 'lavfi', '-i', 'sine=frequency=700',
      '-t', seconds, '-c:v', 'libx264', '-pix_fmt', 'yuv420p', '-c:a', 'aac', '-shortest',
      '-movflags', '+faststart', roundFile,
    )
    const [voiceFileL, voiceFile1, voiceFile2] = [await tone('player-0.ogg', 300), await tone('player-1.ogg', 400), await tone('player-2.ogg', 500)]
    // In the chat's order: voice L, voice V1, voice V2, round video R.
    const keyL = (await mediaFromB('.tg-listen-voice', 'voice', voiceFileL, '-', seconds)).key
    const key1 = (await mediaFromB('.tg-listen-voice', 'voice', voiceFile1, '-', seconds)).key
    const key2 = (await mediaFromB('.tg-listen-voice', 'voice', voiceFile2, '-', seconds)).key
    const keyR = (await mediaFromB('.tg-media-round', 'videoNote', roundFile, '-', seconds)).key
    const allShown = [keyL, key1, key2, keyR].every(key => key !== '')
    check("B's voice and round video messages show", allShown)
    if (allShown) {
      const voiceL = rowByKey(keyL).locator('.tg-listen-voice')
      const voice1 = rowByKey(key1).locator('.tg-listen-voice')
      const voice2 = rowByKey(key2).locator('.tg-listen-voice')
      const round = rowByKey(keyR).locator('.tg-media-round')
      const bar = page.getByRole('region', { name: 'Player' })
      const barButton = name => bar.getByRole('button', { name, exact: true })
      const play = voice => voice.getByRole('button', { name: 'Play voice message', exact: true }).click()
      // Playing: the page says so and its time moves on (the file loaded).
      const playing = async target =>
        (await attrOf(target, 'data-playing')) === 'true' && Number(await attrOf(target, 'data-time')) > 0.3
      const stopped = async target => (await attrOf(target, 'data-playing')) === 'false'
      const states = async () => {
        const stateOf = async (label, target) =>
          `${label} ${await attrOf(target, 'data-playing')}@${await attrOf(target, 'data-time')}`
        return [
          await stateOf('L', voiceL),
          await stateOf('V1', voice1),
          await stateOf('V2', voice2),
          await stateOf('R', round),
        ].join(' ')
      }
      // Waits until `on` plays and every one of `off` is stopped.
      const alone = (on, ...off) =>
        waitFor(async () => {
          if (!(await playing(on))) return false
          for (const other of off) {
            if (!(await stopped(other))) return false
          }
          return true
        }, 30_000)

      await play(voiceL)
      const firstPlays = await alone(voiceL, voice2)
      await play(voice2)
      check(
        'playing a second voice message stops the first',
        firstPlays && (await alone(voice2, voiceL, voice1)),
        await states(),
      )

      // A round video stops the voice message, and a voice message the
      // round video.
      const voiceBefore = await playing(voice2)
      await round.click()
      check(
        'playing a round video message stops the voice message playing',
        voiceBefore && (await alone(round, voice2, voiceL)),
        await states(),
      )
      check(
        'the player bar shows the round video message',
        await waitFor(async () => /Video message/.test((await bar.textContent().catch(() => '')) ?? ''), 10_000),
      )
      await shot('21-player-round.png')
      const roundBefore = await playing(round)
      await play(voiceL)
      check(
        'playing a voice message stops the round video playing',
        roundBefore &&
          (await alone(voiceL, round)) &&
          (await round.locator('video').evaluateAll(videos => videos.every(video => video.paused))),
        await states(),
      )

      // The bar's Next and Previous: the chat's next and earlier voice
      // message (L is followed by V1).
      await barButton('Next track').click()
      check("the player bar's Next track plays the next voice message", await alone(voice1, voiceL), await states())
      await barButton('Previous track').click()
      check("the player bar's Previous track plays the one before", await alone(voiceL, voice1), await states())
      await shot('22-player-bar.png')

      // V1 plays to its end and on into V2, the chat's newest voice
      // message, which has no next one.
      await play(voice1)
      const started = await alone(voice1, voiceL)
      check(
        'a voice message plays on into the next one when it ends',
        started && (await waitFor(async () => (await playing(voice2)) && (await stopped(voice1)), 30_000)),
        await states(),
      )
      check(
        'the newest voice message has no next track',
        (await barButton('Next track').count()) === 1 &&
          !(await barButton('Next track').isEnabled({ timeout: 2_000 }).catch(() => true)),
      )
      await closePlayer()
    }
  }

  if (runs('emoji')) {
    // Emoji and formatting as Telegram shows them: Apple's images, a lone
    // emoji big and animated, formatting from B's markdown and from A's
    // composer, and a forwarded channel post's custom emoji.
    const newest = () => thread.locator('[data-key]').last()
    const peerSent = async text => (await helperRun('peer-send', 'text', text).catch(() => '')).includes('peer-send: pass')
    check('B sent a lone emoji', await peerSent('👍'))
    check(
      'a lone emoji shows big, without a bubble',
      await waitFor(async () => (await newest().locator('.tg-big-emoji').count()) > 0, 30_000),
    )
    check(
      "the lone emoji plays Telegram's animation",
      await waitFor(async () => (await newest().locator('.tg-big-emoji [data-lottie=playing]').count()) > 0, 20_000),
    )
    await shot('11-big-emoji.png')

    const bold = `bold-${nonce}`
    check('B sent formatted text', await peerSent(`**${bold}** and ||hidden|| 🎉`))
    const formatted = () =>
      thread
        .locator('.tg-message')
        .filter({ has: page.locator('strong').filter({ hasText: bold }) })
        .last()
    check("B's bold text shows bold", await waitFor(async () => (await formatted().count()) > 0, 30_000))
    check("B's spoiler is veiled", (await formatted().locator('.tg-spoiler').count()) > 0)
    if ((await peerRow().count()) > 0) {
      check(
        "the chat list's preview veils the spoiler too",
        await waitFor(async () => {
          const preview = (await peerRow().textContent()) ?? ''
          return preview.includes(bold) && preview.includes('▒') && !preview.includes('hidden')
        }, 15_000),
      )
    }
    const party = formatted().locator('img.tg-emoji')
    check(
      "an emoji is Apple's image",
      (await party.count()) > 0 && /\/emoji\/1f389\.webp$/.test((await party.first().getAttribute('src')) ?? ''),
    )
    check(
      'the emoji image loads',
      await waitFor(async () => (await party.first().evaluate(image => image.naturalWidth)) > 0, 15_000),
    )
    await shot('12-formatted.png')

    // A's composer takes Telegram's markdown, as its desktop app does.
    const mine = `mine-${nonce}`
    await composer.fill(`**${mine}** done`)
    await page.press('Enter')
    check(
      "A's markdown goes out bold",
      await waitFor(async () => (await thread.locator('strong').filter({ hasText: mine }).count()) > 0, 30_000),
    )
    const read = (await helperRun('peer-read', String(runStarted), '3')).split('\n')
    check("B receives A's text bold", read.some(line => line.includes(`${mine} done`) && line.includes('[bold]')))

    // Editing keeps the formatting: the composer gets it back as markdown.
    await openMenu(`${mine} done`)
    await menuItem('Edit').click()
    check(
      'Edit puts the formatting back as markdown',
      await waitFor(async () => ((await composer.textContent()) ?? '').includes(`**${mine}** done`), 10_000),
    )
    await composer.fill(`**${mine}** changed`)
    await page.press('Enter')
    check(
      'the edited message stays bold',
      await waitFor(
        async () =>
          (await thread.locator('.tg-message').filter({ hasText: 'changed' }).locator('strong').filter({ hasText: mine }).count()) > 0,
        30_000,
      ),
    )
    const reread = (await helperRun('peer-read', String(runStarted), '3')).split('\n')
    check(
      'B receives the edit bold',
      reread.some(line => line.includes(`${mine} changed`) && line.includes('[bold]') && line.includes('[edited]')),
    )

    // The composer shows emoji as Apple's images while they are typed.
    await composer.fill('typing 👍')
    check(
      'the composer shows a typed emoji as an image',
      await waitFor(async () => (await composer.locator('img.tg-emoji[alt="👍"]').count()) > 0, 10_000),
    )
    await shot('14-composer.png')
    await composer.fill('')

    // The panel has all of Apple's emoji by section, and the ones used last.
    await page.getByRole('button', { name: 'Emoji', exact: true }).click()
    await page.getByRole('tab', { name: 'Flags' }).click()
    await page.getByRole('button', { name: '🇺🇦', exact: true }).first().click()
    check(
      "an emoji from the panel's sections goes into the composer",
      await waitFor(async () => (await composer.locator('img.tg-emoji[alt="🇺🇦"]').count()) > 0, 10_000),
    )
    check(
      'the panel keeps the emoji used last',
      await waitFor(async () => (await page.getByRole('tab', { name: 'Recent' }).count()) > 0, 10_000),
    )
    await shot('15-emoji-panel.png')
    await page.getByRole('button', { name: 'Emoji', exact: true }).click()
    await composer.fill('')

    // A public channel's post with custom emoji, forwarded by B.
    const forwarded = await helperRun('peer-do', 'custom-emoji', 'durov,telegram,premium,TelegramTips').catch(
      error => `${error}`,
    )
    if (!forwarded.includes('peer-do: pass')) {
      note(`custom emoji: no channel post to forward (${forwarded.trim().split('\n').pop()})`)
    } else {
      check(
        'a custom emoji shows from its sticker',
        await waitFor(async () => (await newest().locator('.tg-custom-emoji').count()) > 0, 30_000),
      )
      await shot('13-custom-emoji.png')
    }
  }

  if (runs('chatlist')) {
    // The chat list: pin, unread and read, archive and back.
    let menus = 0
    const chatMenu = async () => {
      await peerRow().rightClick()
      const menu = page.getByRole('menu', { name: 'Chat actions' })
      await menu.waitFor({ timeout: 10_000 })
      menus += 1
      note(`chat menu ${menus}: ${(await menu.textContent()) ?? ''}`)
      await shot(`07-chat-menu-${menus}.png`)
    }
    // A run that stopped half way may have left the chat archived or pinned.
    await helperRun('peer-do', 'a-restore').catch(error => note(`restore: ${error}`))
    await waitFor(() => peerRow().isVisible(), 30_000)
    if (await peerRow().isVisible()) {
      const alert = async label => {
        const text = await page.getByRole('alert').first().textContent().catch(() => null)
        if (text) note(`page error after ${label}: ${text}`)
      }
      // A run that stopped half way may have left the chat pinned.
      await chatMenu()
      if ((await menuItem('Unpin').count()) > 0) {
        await menuItem('Unpin').click()
        await waitFor(async () => (await peerRow().getByRole('img', { name: 'Pinned' }).count()) === 0, 15_000)
        await chatMenu()
      }
      await menuItem('Pin').click()
      await alert('Pin')
      const inTelegram = async () =>
        (await helperRun('peer-do', 'a-chat')).match(/a-chat pinned=(\w+) archived=(\w+)/) ?? []
      check('a pinned chat shows the pin', await waitFor(async () => (await peerRow().getByRole('img', { name: 'Pinned' }).count()) > 0, 15_000))
      check('Telegram has the chat pinned', (await inTelegram())[1] === 'true')
      await chatMenu()
      await menuItem('Unpin').click()
      await chatMenu()
      await menuItem('Mark as unread').click()
      check(
        'a chat marked unread shows it',
        await waitFor(async () => (await peerRow().getByRole('img', { name: 'Marked unread' }).count()) > 0, 15_000),
      )
      await chatMenu()
      await menuItem('Mark as read').click()
      await chatMenu()
      await menuItem('Archive').click()
      const archived = await waitFor(async () => !(await peerRow().isVisible()), 15_000)
      check('an archived chat leaves the list for the Archive', archived)
      check('the list has no Archive row', (await page.locator('.tg-archive-row').count()) === 0)
      check('Telegram has the chat archived', (await inTelegram())[2] === 'true')
      if (archived) {
        // The Archive opens from the menu, not a row on the list.
        await page.getByRole('button', { name: 'Menu', exact: true }).click()
        await page.getByRole('menu', { name: 'Menu' }).getByRole('button', { name: 'Archived chats' }).click()
        check('the Archive lists it', await waitFor(() => peerRow().isVisible(), 10_000))
        await shot('07-archive.png')
        await chatMenu()
        await menuItem('Unarchive').click()
        await page.getByRole('button', { name: 'Back to chats' }).click()
      }
      check('an unarchived chat is back in the list', await waitFor(() => peerRow().isVisible(), 15_000))
      await peerRow().click()
      await composer.waitFor({ timeout: 30_000 })
    }

  }

  if (runs('stickers')) {
    // Stickers: B sends one from a public pack; A opens the pack, adds it,
    // sends a sticker from the panel, and removes the pack.
    // The test's packs start out not added (a run that stopped half way
    // may have left one).
    await helperRun('peer-do', 'a-restore', PACKS.join(',')).catch(error => note(`restore: ${error}`))
    let pack = ''
    for (const name of PACKS) {
      const out = await helperRun('peer-do', 'pack-sticker', name).catch(() => '')
      if (out.includes('peer-do: pass')) {
        pack = name
        break
      }
    }
    if (pack === '') {
      check('B sent a sticker from a public pack', false)
    } else {
      const sticker = thread.locator('.tg-sticker[role=button]').last()
      const shownSticker = await waitFor(() => sticker.isVisible(), 30_000)
      check('a pack sticker shows', shownSticker)
      const animated = await waitFor(async () => (await thread.locator('.tg-sticker [data-lottie=playing]').count()) > 0, 20_000)
      note(`sticker animation: ${animated ? 'playing' : 'still (not a Lottie pack, or not loaded)'}`)
      await sticker.click()
      const packDialog = page.locator('[role=dialog][aria-modal=true]').filter({ has: page.locator('button', { hasText: /stickers$/ }) })
      const listed = await waitFor(() => packDialog.isVisible(), 20_000)
      check('a sticker opens its pack', listed)
      await shot('08-pack.png')
      const add = packDialog.getByRole('button', { name: /^Add \d+ stickers$/ })
      const installedBefore = (await add.count()) === 0
      if (!installedBefore) {
        await add.click()
        check(
          'the pack is added',
          await waitFor(async () => (await packDialog.getByRole('button', { name: /^Remove \d+ stickers$/ }).count()) > 0, 20_000),
        )
      }
      await packDialog.getByRole('button', { name: 'Close', exact: true }).click()
      await page.getByRole('button', { name: 'Emoji' }).click()
      await page.getByRole('tab', { name: 'Stickers' }).click()
      const choice = page.locator('.tg-sticker-choice').first()
      const panel = await waitFor(() => choice.isVisible(), 30_000)
      check('the sticker panel shows the packs', panel)
      await shot('09-panel.png')
      if (panel) {
        const before = await thread.locator('.tg-message').count()
        await choice.click()
        check(
          'a sticker from the panel is sent',
          await waitFor(async () =>
            (await thread.locator('.tg-message').count()) > before &&
            (await thread.locator('.tg-message').last().locator('.tg-sticker, .tg-bare').count()) > 0,
            30_000,
          ),
        )
      }
      if (!installedBefore) {
        await thread.locator('.tg-sticker[role=button]').last().click()
        await packDialog.waitFor({ timeout: 20_000 })
        const remove = packDialog.getByRole('button', { name: /^Remove \d+ stickers$/ })
        if ((await remove.count()) > 0) {
          await remove.click()
          await waitFor(async () => (await packDialog.getByRole('button', { name: /^Add \d+ stickers$/ }).count()) > 0, 20_000)
        }
        await packDialog.getByRole('button', { name: 'Close', exact: true }).click().catch(() => undefined)
      }
    }

  }

  if (runs('profile')) {
    // A chat's profile, as Telegram's: who it is and its shared media by
    // tab; in Saved Messages, the chats its messages were saved from.
    const link = `https://telegram.org/blog?crm=${nonce}`
    const linkText = `see ${link}`
    await helperRun('peer-send', 'text', linkText)
    await bubble(linkText).waitFor({ timeout: 30_000 })
    await page.getByRole('button', { name: 'Chat info' }).click()
    const profile = page.getByRole('complementary', { name: 'Profile' })
    check('the chat name opens its profile', await waitFor(() => profile.isVisible(), 10_000))
    check(
      'the Media tab lists the photos and videos shared there',
      await waitFor(async () => (await profile.locator('.tg-shared-cell').count()) > 0, 30_000),
    )
    await shot('16-profile.png')
    await profile.locator('.tg-shared-cell').first().click()
    const viewer = page.getByRole('dialog', { name: 'Media viewer' })
    check('a photo there opens in the viewer', await waitFor(() => viewer.isVisible(), 15_000))
    await viewer.getByRole('button', { name: 'Close', exact: true }).click()
    await profile.getByRole('tab', { name: 'Links' }).click()
    check(
      'the Links tab lists the link',
      await waitFor(async () => (await profile.getByRole('button', { name: `Link ${link}` }).count()) > 0, 30_000),
    )
    await profile.getByRole('button', { name: 'Close profile' }).click()

    // Saved Messages: A saves B's message; the profile lists where its
    // messages came from, and choosing one shows what was saved from it.
    // Telegram files a forward under its original chat, or under "Author
    // hidden" when the sender hides their forwards, so take any source
    // other than A's own notes.
    await helperRun('peer-do', 'a-save')
    await (await listMenu()).getByRole('button', { name: 'Saved messages' }).click()
    await page.getByRole('button', { name: 'Chat info' }).click()
    // The driver's filter has no hasNotText: a text without "My notes".
    const topic = profile.locator('.tg-saved-topic').filter({ hasText: /^(?![\s\S]*My notes)/ }).first()
    check('Saved Messages lists the chats it has messages from', await waitFor(() => topic.isVisible(), 30_000))
    await shot('17-saved-chats.png')
    if (await topic.isVisible()) {
      await topic.click()
      check(
        'choosing one shows the messages saved from it',
        await waitFor(async () => (await profile.locator('.tg-saved-message').count()) > 0, 30_000),
      )
      // "Show all saved messages" leaves the chosen chat: Chats again, with
      // every chat Saved Messages has messages from.
      await profile.getByRole('button', { name: 'Show all saved messages' }).click()
      check(
        'Show all saved messages goes back to the chats they were saved from',
        await waitFor(
          async () =>
            (await attrOf(profile.getByRole('tab', { name: 'Chats', exact: true }), 'aria-selected')) === 'true' &&
            (await profile.getByRole('tab', { name: 'Messages', exact: true }).count()) === 0 &&
            (await profile.getByRole('button', { name: 'Show all saved messages' }).count()) === 0 &&
            (await profile.locator('.tg-saved-topic').count()) > 0,
          15_000,
        ),
      )
      await shot('17b-saved-all.png')
    }
    await profile.getByRole('button', { name: 'Close profile' }).click()
    await openPeer()
  }

  if (runs('profiletabs')) {
    // The profile's Files and Voice tabs list what B sent, and a voice
    // message plays from there; on Android the phone's Back closes it.
    await openPeer()
    const docName = `profile-${nonce}.txt`
    const docFile = join(work, docName)
    await writeFile(docFile, `crm-chat profile ${nonce}\n`)
    const voiceFile = join(work, 'profile-voice.ogg')
    await ff('-f', 'lavfi', '-i', 'sine=frequency=440', '-t', '5', '-c:a', 'libopus', '-b:a', '32k', voiceFile)
    await helperRun('peer-send', 'document', docFile)
    const voice = await mediaFromB('.tg-listen-voice', 'voice', voiceFile, '-', '5')
    check('B sent a document and a voice message', voice.key !== '')
    await page.getByRole('button', { name: 'Chat info' }).click()
    const profile = page.getByRole('complementary', { name: 'Profile' })
    await profile.waitFor({ timeout: 10_000 })
    const tab = name => profile.getByRole('tab', { name, exact: true })
    const panel = profile.getByRole('tabpanel')
    // A tab shows once Telegram has counted something in it; a second tap
    // on it loads its list again (Telegram's search may lag a fresh message).
    const listsIn = async (name, probe) => {
      if (!(await waitFor(async () => (await tab(name).count()) > 0, 30_000))) {
        return false
      }
      for (let tries = 0; tries < 2; tries += 1) {
        await tab(name).click()
        if (await waitFor(probe, 20_000)) {
          return true
        }
      }
      return false
    }
    check(
      'the Files tab lists the document B sent',
      await listsIn('Files', async () => (await panel.getByText(docName).count()) > 0),
    )
    await shot('18-profile-files.png')
    const voiceRow = panel.locator('.tg-listen-voice').first()
    check(
      'the Voice tab lists voice messages',
      await listsIn('Voice', async () => (await panel.locator('.tg-listen-voice, .tg-shared-round').count()) > 0),
    )
    await shot('19-profile-voice.png')
    if ((await panel.locator('.tg-listen-voice').count()) > 0) {
      await voiceRow.getByRole('button', { name: 'Play voice message', exact: true }).click()
      check(
        'a voice message plays from the Voice tab',
        await waitFor(
          async () =>
            (await attrOf(voiceRow, 'data-playing')) === 'true' && Number(await attrOf(voiceRow, 'data-time')) > 0.3,
          30_000,
        ),
      )
      const pause = voiceRow.getByRole('button', { name: 'Pause voice message', exact: true })
      if ((await pause.count()) > 0) {
        await pause.click().catch(() => undefined)
      }
    }
    if (page.target === 'android') {
      // Back closes the topmost thing open: the profile, not the chat.
      await page.systemBack()
      check("the phone's Back closes the profile", await waitFor(async () => (await profile.count()) === 0, 10_000))
      check('the chat stays open behind it', await composer.isVisible())
    } else {
      await profile.getByRole('button', { name: 'Close profile' }).click()
    }
    await closePlayer()
    await openPeer()
  }

  if (runs('ghost')) {
    // Ghost mode: B's message stays unread while it is on, and is read
    // once it is off. Settings are in the list's menu (on a phone, back on
    // the list).
    const receipt = async () =>
      ((await helperRun('peer-do', 'receipt')).match(/peer-do: receipt (\w+)/) ?? [])[1] ?? '?'
    const ghostOn = await setGhost(true)
    await toNewest()
    const ghostText = `b-ghost-${nonce}`
    await helperRun('peer-send', 'text', ghostText)
    await bubble(ghostText).waitFor({ timeout: 30_000 })
    await delay(6_000)
    const whileGhost = await receipt()
    check('in ghost mode a message read here stays unread for B', ghostOn && whileGhost === 'sent', whileGhost)
    // A voice message from B, played here: Telegram is told only outside
    // ghost mode (B then sees it listened, and its dot goes here).
    const voiceFile = join(work, 'ghost-voice.ogg')
    await ff('-f', 'lavfi', '-i', 'sine=frequency=520', '-t', '2', '-c:a', 'libopus', '-b:a', '32k', voiceFile)
    let voice = { key: '', id: '' }
    const voiceRow = () => rowByKey(voice.key)
    const playVoice = async () => {
      voice = await mediaFromB('.tg-listen-voice', 'voice', voiceFile, '-', '2')
      if (voice.key === '') {
        return false
      }
      // The row can show before its dot does (a slow phone renders the
      // message in steps): wait for it rather than look once.
      const unplayed = await waitFor(
        async () => (await voiceRow().getByRole('img', { name: 'Not played yet' }).count()) > 0,
        10_000,
      )
      if (!unplayed) {
        await shot('19-voice-unplayed.png')
      }
      await voiceRow().getByRole('button', { name: 'Play voice message' }).click()
      await delay(4_000)
      return unplayed
    }
    check('a new voice message shows it has not been played', await playVoice())
    check(
      'in ghost mode a voice message played here stays unplayed for B',
      (await playedByA(voice.id)) === false,
    )
    await closePlayer()
    await setGhost(false)
    await toNewest()
    const seenText = `b-seen-${nonce}`
    await helperRun('peer-send', 'text', seenText)
    await bubble(seenText).waitFor({ timeout: 30_000 })
    const read = await waitFor(async () => (await receipt()) === 'read', 30_000)
    check('without ghost mode B sees it read', read)
    await playVoice()
    check('without ghost mode B sees its voice message listened', (await playedByA(voice.id, 45)) === true)
    check(
      'a played voice message loses its dot',
      voice.key !== '' && (await voiceRow().getByRole('img', { name: 'Not played yet' }).count()) === 0,
    )
    await closePlayer()
  }

  if (runs('offline') && (process.env.CRM_CHAT_SHELL ?? 'web') === 'desktop') {
    const proxy = await socksProxy()
    let cut = false
    const goOffline = async () => {
      cut = true
      await proxy.cut()
      return waitFor(async () => (await connection.count()) > 0, 60_000)
    }
    const goOnline = async () => {
      await proxy.mend()
      cut = false
      // TDLib waits longer between its tries the longer it is cut off.
      return waitFor(async () => (await connection.count()) === 0, 120_000)
    }
    const receipt = async () =>
      ((await helperRun('peer-do', 'receipt')).match(/peer-do: receipt (\w+)/) ?? [])[1] ?? '?'
    // The number the row shows (0 without one), or -1 when it is not there.
    const badge = () =>
      peerRow().evaluate(row => {
        const found = [...row.querySelectorAll('div')].find(el => el.className.includes('min-w-5') && /^\d+\+?$/.test(el.textContent))
        return found === undefined ? 0 : Number.parseInt(found.textContent, 10)
      })
    const badgeIs = (count, timeout) => waitFor(async () => (await badge()) === count, timeout)
    const marked = async () => (await peerRow().getByRole('img', { name: 'Marked unread' }).count()) > 0
    // Closed, the chat reads nothing more. A wide window hides its Back.
    const closeChat = async () => {
      await page.evaluate(() => document.querySelector('.tg-open-chat header button[aria-label="Back"]')?.click())
      return waitFor(async () => !(await composer.isVisible()), 5_000)
    }
    // Unread for B too, or a later "read" would say nothing.
    const fromB = async (text, count) => {
      await helperRun('peer-send', 'text', `b-${text}-${nonce}`)
      return (await badgeIs(count, 30_000)) && (await receipt()) === 'sent'
    }
    // Opens the chat, as a person reads it, and closes it; how soon after
    // the press its number went, in ms by the page's own clock (the driver
    // may take seconds to click on a busy machine), or undefined.
    const readIt = async () => {
      await peerRow().evaluate(row => {
        const numbered = () => [...row.querySelectorAll('div')].some(el => el.className.includes('min-w-5') && /^\d+\+?$/.test(el.textContent))
        globalThis.__numberGone = undefined
        row.addEventListener(
          'pointerdown',
          () => {
            const clicked = performance.now()
            globalThis.__numberWas = numbered()
            const look = () => {
              if (numbered()) requestAnimationFrame(look)
              else globalThis.__numberGone = Math.round(performance.now() - clicked)
            }
            look()
          },
          { capture: true, once: true },
        )
      })
      await peerRow().click()
      const gone = await badgeIs(0, 5_000)
      const after = await page.evaluate(() => (globalThis.__numberWas ? globalThis.__numberGone : undefined))
      await composer.waitFor({ timeout: 10_000 })
      await delay(2_000)
      await closeChat()
      return gone && (await badge()) === 0 ? after : undefined
    }
    const rowMenu = async name => {
      await peerRow().rightClick()
      await page.getByRole('menu', { name: 'Chat actions' }).waitFor({ timeout: 10_000 })
      await menuItem(name).click()
    }
    try {
      const menu = await listMenu()
      await menu.getByRole('button', { name: 'Accounts', exact: true }).click()
      const settings = page.getByRole('dialog', { name: 'Settings', exact: true })
      await accountSettings(settings, 'Telegram')
      await settings.getByRole('button', { name: 'Proxy for Telegram', exact: true }).click()
      const proxies = page.locator('.tg-proxies')
      const answered = () => waitFor(async () => (await proxies.getAttribute('aria-busy')) === 'false', 30_000)
      await proxies.waitFor({ timeout: 10_000 })
      await answered()
      await proxies.getByRole('button', { name: 'Add a proxy', exact: true }).click()
      await proxies.getByLabel('Address', { exact: true }).fill('127.0.0.1')
      await proxies.getByLabel('Port', { exact: true }).fill(String(proxy.port))
      await proxies.getByLabel('Kind', { exact: true }).selectOption('socks5')
      await proxies.getByRole('button', { name: 'Save and use', exact: true }).click()
      await answered()
      await proxies.getByRole('button', { name: 'Close proxies', exact: true }).click()
      if ((await settings.count()) > 0) {
        await settings.getByRole('button', { name: 'Close settings', exact: true }).click()
      }
      const through =
        (await waitFor(async () => proxy.served() > 0 && proxy.open() > 0, 30_000)) &&
        (await waitFor(async () => (await connection.count()) === 0, 60_000))
      check('the app goes through the proxy of this run', through, `${proxy.served()} connections`)
      if (!through) throw fail('without it nothing can be cut')
      await closeChat()

      // Read without a network, then told.
      check('offline: a new message counts as one', await fromB('offline', 1))
      check('offline: the app says it is not connected', await goOffline())
      const first = await readIt()
      check('offline: a chat read has no number at once', first !== undefined && first < 1_000, `${first} ms`)
      const waited = await receipt()
      check('offline: B is not told yet', waited === 'sent', waited)
      check('offline: connected again', await goOnline())
      check('offline: B sees it read then', await waitFor(async () => (await receipt()) === 'read', 60_000))
      check('offline: it still has no number', (await badge()) === 0)
      await shot('52-offline-read.png')

      // The same with ghost mode on.
      check('offline, ghost: ghost mode is on', await setGhost(true))
      check('offline, ghost: a new message counts as one', await fromB('offline-ghost', 1))
      check('offline, ghost: the app says it is not connected', await goOffline())
      const second = await readIt()
      check('offline, ghost: a chat read has no number at once', second !== undefined && second < 1_000, `${second} ms`)
      check('offline, ghost: connected again', await goOnline())
      await delay(20_000)
      const ghostly = await receipt()
      check('offline, ghost: 20 s later B still sees it unread', ghostly === 'sent', ghostly)
      check('offline, ghost: it still has no number', (await badge()) === 0, `${await badge()}`)
      check('offline, ghost: a message that comes since counts as one', await fromB('offline-new', 1), `${await badge()}`)
      await shot('53-offline-ghost.png')
      check('offline: ghost mode is off', await setGhost(false))
      await readIt()
      check('offline: read without ghost mode, B sees it', await waitFor(async () => (await receipt()) === 'read', 60_000))

      // Ghost mode turned on while the read mark waits: the page asked for
      // it already, so only what the switch tells the network can hold it.
      check('offline, late ghost: a new message counts as one', await fromB('offline-late', 1))
      check('offline, late ghost: the app says it is not connected', await goOffline())
      const asked = Date.now()
      await readIt()
      check('offline, late ghost: ghost mode is on', await setGhost(true))
      const switched = Date.now() - asked
      check('offline, late ghost: connected again', await goOnline())
      // Telegram's client gives the read mark up after a while (CONNECTING,
      // crates/telegram); later than that it is the page that holds it.
      note(`offline, late ghost: switched ${switched} ms and connected ${Date.now() - asked} ms after the read`)
      await delay(20_000)
      const late = await receipt()
      check('offline, late ghost: 20 s later B still sees it unread', late === 'sent', late)
      check('offline, late ghost: it still has no number', (await badge()) === 0)
      check('offline, late ghost: ghost mode is off', await setGhost(false))
      await readIt()
      check('offline, late ghost: read without it, B sees it', await waitFor(async () => (await receipt()) === 'read', 60_000))

      // Marked unread while the read mark waits.
      check('offline, unread: a new message counts as one', await fromB('offline-mark', 1))
      check('offline, unread: the app says it is not connected', await goOffline())
      await readIt()
      await rowMenu('Mark as unread')
      check('offline, unread: the row shows the mark', await waitFor(marked, 5_000))
      check('offline, unread: connected again', await goOnline())
      check('offline, unread: B sees it read', await waitFor(async () => (await receipt()) === 'read', 60_000))
      await delay(15_000)
      const elsewhere = await helperRun('peer-do', 'a-chat')
      check('offline, unread: the row keeps the mark', await marked())
      check('offline, unread: another device of A sees the mark', / marked=true/.test(elsewhere))
      await shot('54-offline-marked.png')
      await rowMenu('Mark as read')
      check('offline, unread: marked read again', await waitFor(async () => !(await marked()), 15_000))
    } catch (error) {
      check('offline ran to its end', false, redact(error instanceof Error ? error.message : String(error)))
      await shot('55-offline-failed.png')
    } finally {
      if (cut) await goOnline().catch(() => false)
      // Without the run's proxy: it ends with this step.
      const panel = page.locator('.tg-proxies')
      try {
        await setGhost(false)
        const menu = await listMenu()
        await menu.getByRole('button', { name: 'Accounts', exact: true }).click()
        await accountSettings(settingsOf(page), 'Telegram')
        await page.getByRole('button', { name: 'Proxy for Telegram', exact: true }).click()
        await panel.getByRole('radio', { name: 'No proxy', exact: true }).click()
        await panel.getByRole('alertdialog').getByRole('button', { name: 'Go without', exact: true }).click()
        await waitFor(async () => (await panel.getAttribute('aria-busy')) === 'false', 30_000)
        await panel.getByRole('button', { name: 'Close proxies', exact: true }).click()
        const settings = page.getByRole('dialog', { name: 'Settings', exact: true })
        if ((await settings.count()) > 0) {
          await settings.getByRole('button', { name: 'Close settings', exact: true }).click()
        }
        await openPeer()
      } catch (error) {
        note(`offline: back to no proxy: ${redact(error.message)}`)
      }
      await proxy.cut()
    }
  }

  if (runs('roundghost')) {
    // Round video messages and ghost mode: one watched here in ghost mode
    // stays unwatched for B; outside it B sees it watched (Telegram's
    // is_viewed), and its dot goes here.
    const roundFile = join(work, 'ghost-round.mp4')
    await ff(
      '-f', 'lavfi', '-i', 'color=c=0xe76f51:size=384x384:rate=25',
      '-f', 'lavfi', '-i', 'sine=frequency=660',
      '-t', '4', '-c:v', 'libx264', '-pix_fmt', 'yuv420p', '-c:a', 'aac', '-shortest',
      '-movflags', '+faststart', roundFile,
    )
    // B sends a round video; A taps it and it plays here.
    const watch = async () => {
      const sent = await mediaFromB('.tg-media-round', 'videoNote', roundFile, '-', '4')
      const round = rowByKey(sent.key).locator('.tg-media-round')
      if (sent.key === '') {
        return { ...sent, round, unplayed: false, played: false }
      }
      const unplayed = (await round.getByRole('img', { name: 'Not played yet' }).count()) > 0
      await round.click()
      const played = await waitFor(async () => Number(await attrOf(round, 'data-time')) > 0.3, 30_000)
      if (!played) {
        // What the circle's <video> says, to tell a file that never came,
        // a player that would not start and one that cannot decode apart.
        const state = await round
          .evaluate(el => {
            const video = el.querySelector('video')
            return JSON.stringify({
              playing: el.getAttribute('data-playing'),
              time: el.getAttribute('data-time'),
              video:
                video === null
                  ? null
                  : {
                      src: video.src.slice(0, 40),
                      error: video.error?.code ?? null,
                      message: video.error?.message ?? '',
                      readyState: video.readyState,
                      networkState: video.networkState,
                      paused: video.paused,
                      currentTime: video.currentTime,
                    },
            })
          })
          .catch(error => String(error))
        console.log(`round video did not play: ${state}`)
        // What a second tap delivers to the circle, and its timing.
        await round
          .evaluate(el => {
            globalThis.__tapLog = []
            for (const type of ['pointerdown', 'pointerup', 'pointercancel', 'click', 'mousedown', 'mouseup']) {
              el.addEventListener(
                type,
                event =>
                  globalThis.__tapLog.push(
                    `${type}@${Math.round(event.timeStamp)} b${event.button} ${event.pointerType ?? ''} ${event.target?.tagName ?? ''}`,
                  ),
                { capture: true },
              )
            }
          })
          .catch(() => undefined)
        await round.click().catch(error => console.log(`second tap: ${error}`))
        await delay(2_000)
        const taps = await round.evaluate(() => JSON.stringify(globalThis.__tapLog ?? [])).catch(error => String(error))
        console.log(`round video second tap: ${taps}; now playing=${await attrOf(round, 'data-playing')}`)
      }
      return { ...sent, round, unplayed, played }
    }
    const ghostOn = await setGhost(true)
    await toNewest()
    const ghostly = await watch()
    check('a new round video message shows it has not been watched', ghostly.unplayed)
    await delay(5_000)
    check(
      'in ghost mode a round video message watched here stays unwatched for B',
      ghostOn && ghostly.played && (await playedByA(ghostly.id)) === false,
      !ghostOn ? 'ghost mode did not switch on' : !ghostly.played ? 'it did not play here' : '',
    )
    await shot('20-round-ghost.png')
    await closePlayer()
    await setGhost(false)
    await toNewest()
    const seen = await watch()
    check(
      'without ghost mode B sees its round video message watched',
      seen.played && (await playedByA(seen.id, 45)) === true,
    )
    check(
      'a watched round video message loses its dot',
      seen.key !== '' && (await seen.round.getByRole('img', { name: 'Not played yet' }).count()) === 0,
    )
    await closePlayer()
  }

  if (runs('videoplayer')) {
    // The viewer's own video player (web/src/viewerVideo.ts), as Telegram's:
    // Play and Pause, and a seek bar whose drag moves the video while the
    // handle is still held, not only once it is let go.
    await toNewest()
    const seconds = 20
    const videoFile = join(work, 'viewer-video.mp4')
    // A keyframe every half second, so a seek lands at once.
    await ff(
      '-f', 'lavfi', '-i', 'testsrc=size=640x360:rate=24',
      '-f', 'lavfi', '-i', 'sine=frequency=480',
      '-t', String(seconds), '-c:v', 'libx264', '-g', '12', '-pix_fmt', 'yuv420p', '-c:a', 'aac', '-shortest',
      '-movflags', '+faststart', videoFile,
    )
    const sent = await mediaFromB('[aria-label="Play video"]', 'video', videoFile, '-', String(seconds))
    check("B's video shows", sent.key !== '')
    if (sent.key !== '') {
      await rowByKey(sent.key).locator('[aria-label="Play video"]').click()
      const video = mediaViewer.locator('video')
      const state = () =>
        video
          .evaluate(
            v => ({
              t: v.currentTime,
              d: Number.isFinite(v.duration) ? v.duration : 0,
              paused: v.paused,
              ready: v.readyState,
              error: v.error?.code ?? 0,
            }),
            undefined,
            { timeout: 2_000 },
          )
          .catch(() => ({ t: -1, d: 0, paused: true, ready: 0, error: -1 }))
      const said = s => `t=${s.t.toFixed(2)} of ${s.d.toFixed(1)} s, paused=${s.paused}, ready=${s.ready}, error=${s.error}`
      const plays = await waitFor(async () => {
        const s = await state()
        return s.ready >= 2 && s.d > 0 && s.t > 0.3 && !s.paused
      }, 120_000)
      check('a video opens in the viewer and plays', plays, said(await state()))
      const controls = mediaViewer.getByRole('group', { name: 'Video controls', exact: true })
      const seek = controls.getByRole('slider', { name: 'Seek', exact: true })
      const control = name => controls.getByRole('button', { name, exact: true })
      check(
        'the viewer video has Play or Pause and a Seek bar',
        (await controls.count()) === 1 &&
          (await seek.count()) === 1 &&
          (await control('Pause').count()) + (await control('Play').count()) === 1,
      )
      if (plays && (await seek.count()) === 1) {
        // The controls fade while the video plays untouched: the mouse
        // moving over it shows them, or a tap on a phone.
        const touch = page.touch
        const controlsShown = () =>
          controls
            .evaluate(el => getComputedStyle(el).pointerEvents !== 'none', undefined, { timeout: 2_000 })
            .catch(() => false)
        const reveal = async () => {
          if (await controlsShown()) return true
          const box = await video.boundingBox()
          const x = box.x + box.width / 2
          const y = box.y + box.height / 3
          const pointer = await page.pointer(touch ? 'touch' : 'mouse')
          try {
            if (touch) {
              await pointer.down(x, y)
              await pointer.up()
            } else {
              await pointer.move(x, y)
              await pointer.move(x + 12, y + 6, 3)
            }
          } finally {
            await pointer.close()
          }
          const shown = await waitFor(controlsShown, 3_000)
          // Their fade in.
          await delay(350)
          return shown
        }

        await reveal()
        await control('Pause').click()
        const paused = await waitFor(async () => (await state()).paused && (await control('Play').count()) === 1, 10_000)
        const pausedAt = (await state()).t
        await delay(1_500)
        const still = await state()
        check(
          'Pause pauses the viewer video',
          paused && Math.abs(still.t - pausedAt) < 0.05,
          `${pausedAt.toFixed(2)} s, then ${said(still)}`,
        )
        await shot('23-viewer-video-paused.png')
        await reveal()
        await control('Play').click()
        check(
          'Play plays it on from there',
          await waitFor(async () => {
            const s = await state()
            return !s.paused && s.t > pausedAt + 0.3
          }, 15_000),
          said(await state()),
        )

        // The handle dragged to 40 % and on to 75 % of the video, held: the
        // video goes there while the handle is still down.
        await reveal()
        const start = await state()
        const bar = await seek.boundingBox()
        // The handle is 14 px wide; its middle travels the bar less that.
        const half = 7
        const xAt = fraction => bar.x + half + (bar.width - 2 * half) * fraction
        const y = bar.y + bar.height / 2
        const samples = []
        const reaches = fraction =>
          waitFor(async () => {
            const s = await state()
            samples.push(s.t.toFixed(1))
            return s.d > 0 && Math.abs(s.t - fraction * s.d) <= 1.5
          }, 6_000)
        const pointer = await page.pointer(touch ? 'touch' : 'mouse')
        let middle = false
        let far = false
        let pausedUnder = false
        try {
          await pointer.down(xAt(start.d > 0 ? Math.min(1, start.t / start.d) : 0), y)
          await pointer.move(xAt(0.4), y, 10)
          middle = await reaches(0.4)
          await pointer.move(xAt(0.75), y, 10)
          far = await reaches(0.75)
          pausedUnder = (await state()).paused
          await shot('24-viewer-video-dragging.png')
        } finally {
          await pointer.up().catch(() => undefined)
          await pointer.close()
        }
        const released = await state()
        check(
          'dragging the seek handle moves the video while it is still held',
          middle && far,
          `from ${start.t.toFixed(1)} of ${start.d.toFixed(1)} s, held at 40 % then 75 %: ${samples.slice(-10).join(', ')}`,
        )
        note(`the video was ${pausedUnder ? 'paused' : 'playing'} under the drag`)
        check(
          'let go, it plays on from there',
          released.t >= 0.6 * released.d &&
            (await waitFor(async () => (await state()).t > released.t + 0.5, 15_000)),
          `let go at ${released.t.toFixed(1)} s; now ${said(await state())}`,
        )
      }
    }
    await closeViewer()
    await closePlayer()
  }

  if (runs('roundviewer')) {
    // A round video message full screen (mediaView.ts's roundViewer): it
    // goes on from where its circle was, its controls sit under the circle
    // where its clip cannot cut them, and their Pause pauses it.
    await toNewest()
    const seconds = 12
    const roundFile = join(work, 'viewer-round.mp4')
    await ff(
      '-f', 'lavfi', '-i', 'color=c=0x264653:size=384x384:rate=25',
      '-f', 'lavfi', '-i', 'sine=frequency=620',
      '-t', String(seconds), '-c:v', 'libx264', '-pix_fmt', 'yuv420p', '-c:a', 'aac', '-shortest',
      '-movflags', '+faststart', roundFile,
    )
    const sent = await mediaFromB('.tg-media-round', 'videoNote', roundFile, '-', String(seconds))
    check("B's round video message shows", sent.key !== '')
    if (sent.key !== '') {
      const round = rowByKey(sent.key).locator('.tg-media-round')
      const roundTime = async () => Number(await attrOf(round, 'data-time'))
      await round.click()
      check(
        'the round video message plays in the chat',
        await waitFor(async () => (await attrOf(round, 'data-playing')) === 'true' && (await roundTime()) >= 2.5, 30_000),
        `time=${await roundTime()}`,
      )
      // Its menu's Open full screen (a right click; a long press on a phone).
      await round.rightClick()
      await menuReady()
      const circleAt = await roundTime()
      await menuItem('Open full screen').click()
      const circle = mediaViewer.locator('.tg-viewer-round')
      const fullVideo = circle.locator('video')
      const opened = await waitFor(() => circle.isVisible(), 15_000)
      check('Open full screen shows it in the viewer', opened)
      if (opened) {
        const fullState = () =>
          fullVideo
            .evaluate(v => ({ t: v.currentTime, paused: v.paused, ready: v.readyState }), undefined, { timeout: 2_000 })
            .catch(() => ({ t: -1, paused: true, ready: 0 }))
        let first = { t: -1, paused: true, ready: 0 }
        const playsFull = await waitFor(async () => {
          first = await fullState()
          return first.ready >= 2 && !first.paused && first.t > 0
        }, 30_000)
        check(
          'full screen it goes on from where the circle was, not from the start',
          playsFull && first.t >= Math.max(1, circleAt - 1),
          `the circle was at ${circleAt.toFixed(1)} s; full screen it played from ${first.t.toFixed(1)} s`,
        )
        check(
          'meanwhile the circle in the chat shows its still, so one copy plays',
          (await rowByKey(sent.key).locator('.tg-media-round video').count()) === 0,
        )
        const controls = mediaViewer.getByRole('group', { name: 'Video message controls', exact: true })
        const pause = controls.getByRole('button', { name: 'Pause', exact: true })
        const shown = await controls.isVisible()
        const circleBox = await circle.boundingBox()
        const controlsBox = shown ? await controls.boundingBox() : null
        const view = await page.viewport()
        // Pause is what a tap there hits: nothing clips or covers it.
        const reachable =
          shown && (await pause.count()) === 1
            ? await pause.evaluate(el => {
                const box = el.getBoundingClientRect()
                const hit = document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2)
                return hit !== null && (hit === el || el.contains(hit))
              })
            : false
        check(
          'the video message controls show under the circle, outside its clip',
          controlsBox !== null &&
            controlsBox.y >= circleBox.y + circleBox.height - 1 &&
            controlsBox.y + controlsBox.height <= view.height &&
            reachable,
          `circle ${Math.round(circleBox.y)} to ${Math.round(circleBox.y + circleBox.height)}, controls ${controlsBox === null ? 'not shown' : `${Math.round(controlsBox.y)} to ${Math.round(controlsBox.y + controlsBox.height)}`} of ${view.height}; Pause ${reachable ? 'can' : 'cannot'} be hit`,
        )
        await shot('25-round-full-screen.png')
        if ((await pause.count()) === 1) {
          await pause.click()
          check(
            "the controls' Pause pauses it",
            await waitFor(
              async () =>
                (await fullState()).paused &&
                (await attrOf(circle, 'data-playing')) === 'false' &&
                (await controls.getByRole('button', { name: 'Play', exact: true }).count()) === 1,
              10_000,
            ),
            JSON.stringify(await fullState()),
          )
        } else {
          check("the controls' Pause pauses it", false, 'no Pause while it plays')
        }
      }
    }
    await closeViewer()
    await closePlayer()
  }

  if (runs('roundrecord')) {
    // Recording a round video message as in Telegram: a click on the record
    // button switches it to video, a hold records in a circle over the
    // thread, dragged up it locks, and Send sends a round video message,
    // which B gets as one. Chromium's fake camera and microphone in the
    // browser; the desktop and Android apps must not use a real camera (the
    // desktop app's camera providers are off), so there only the switch, and
    // the desktop app's "no camera", are checked.
    await openPeer()
    await toNewest()
    const voiceButton = page.getByRole('button', { name: 'Record voice message' })
    const videoButton = page.getByRole('button', { name: 'Record video message' })
    await voiceButton.click()
    // Switched, or the notice that this shell cannot record one (it goes
    // after a few seconds, so both are watched at once).
    let refused = ''
    const answered = await waitFor(async () => {
      if ((await videoButton.count()) === 1) return true
      refused =
        (await page.locator('button[role=status]').first().textContent({ timeout: 500 }).catch(() => '')) ?? ''
      return refused !== ''
    }, 10_000)
    const switched = answered && (await videoButton.count()) === 1
    check(
      'a click on the record button switches it to a round video message, or says this shell cannot record one',
      switched || refused === 'Video messages cannot be recorded here',
      switched ? `hint: ${await attrOf(videoButton, 'title')}` : `"${refused}"`,
    )
    const camera = page.target === 'web' || (page.target === 'android' && process.env.CRM_CHAT_ANDROID_MIC === '1')
    // The camera's and microphone's tracks the page opens, to check they
    // all end with the recording.
    const watchTracks = () =>
      page.evaluate(() => {
        if (globalThis.__crmTracks !== undefined) return
        globalThis.__crmTracks = []
        const media = navigator.mediaDevices
        const open = media.getUserMedia.bind(media)
        media.getUserMedia = async constraints => {
          const stream = await open(constraints)
          globalThis.__crmTracks.push(...stream.getTracks())
          return stream
        }
      })
    const liveTracks = () =>
      page.evaluate(() => (globalThis.__crmTracks ?? []).filter(track => track.readyState !== 'ended').map(track => track.kind))
    if (switched && camera) {
      await watchTracks()
      const baseline = /id=(\S+)/.exec(await helperRun('peer-do', 'b-newest', '0').catch(() => ''))?.[1] ?? '0'
      const before = await newestKey()
      await holdAndLock(page, videoButton)
      const circle = page.getByRole('img', { name: 'Camera' })
      const recording = await waitFor(async () => (await circle.count()) === 1, 10_000)
      check('held, it records in a circle over the thread, the camera in it', recording)
      const bar = page.getByRole('status', { name: 'Recording video message' })
      const ticking = recording && (await waitFor(async () => /^0:0[2-9]/.test((await bar.textContent().catch(() => '')) ?? ''), 10_000))
      check('the bar counts the time, with Cancel once locked', ticking && (await bar.getByRole('button', { name: 'Cancel' }).count()) === 1)
      await shot('46-round-recording.png')
      await delay(1_500)
      await page.getByRole('button', { name: 'Send video message' }).click()
      const sent = await waitFor(
        async () => (await newestKey()) !== before && (await newestRow().locator('.tg-media-round').count()) === 1,
        60_000,
      )
      check('Send sends it as a round video message here', sent)
      const gone = await waitFor(async () => (await circle.count()) === 0, 5_000)
      check('the circle goes once it is sent', gone)
      const leftOn = await waitFor(async () => (await liveTracks()).length === 0, 5_000)
      check('once sent, the camera and microphone are off', leftOn, (await liveTracks()).join(', ') || 'all ended')
      const atB = sent ? await helperRun('peer-do', 'b-newest', baseline).catch(error => String(error?.message ?? error)) : ''
      const kind = /kind=(\S+)/.exec(atB)?.[1] ?? 'none'
      const width = Number(/width=(\d+)/.exec(atB)?.[1] ?? 0)
      const duration = Number(/duration=(\d+)/.exec(atB)?.[1] ?? 0)
      check(
        'B gets a round video message, square, a few seconds long',
        kind === 'VideoNote' && width > 0 && width <= 640 && duration >= 2,
        redact(atB.trim().split('\n').pop() ?? ''),
      )
      if (sent) {
        // It plays in its circle here: the recording is a video Telegram plays.
        const round = newestRow().locator('.tg-media-round')
        await waitFor(async () => (await newestRow().getByText('Sending…').count()) === 0, 60_000)
        await round.click()
        const plays = await waitFor(async () => Number(await attrOf(round, 'data-time')) > 0.3, 30_000)
        check('the sent round video plays in its circle', plays)
        await round.click().catch(() => undefined)
      }
      await shot('47-round-sent.png')
      // Let go far to the left: cancelled, nothing sent.
      const keyBefore = await newestKey()
      const box = await videoButton.boundingBox()
      if (box !== null) {
        const pointer = await page.pointer(page.touch ? 'touch' : 'mouse')
        try {
          const x = box.x + box.width / 2
          const y = box.y + box.height / 2
          await pointer.down(x, y)
          await page.locator('.tg-record-lock').waitFor({ timeout: 10_000 }).catch(() => undefined)
          const held = await waitFor(async () => (await circle.count()) === 1, 10_000)
          await pointer.move(x - 200, y, 8)
          const warned = await waitFor(
            async () => (await page.getByText('Release to cancel').count()) > 0,
            5_000,
          )
          check('held and dragged far to the left, it says "Release to cancel"', held && warned)
          await pointer.up()
        } finally {
          await pointer.close()
        }
      }
      await delay(3_000)
      check(
        'let go far to the left, it is cancelled: nothing is sent',
        (await circle.count()) === 0 && (await newestKey()) === keyBefore,
      )
      const offAfterCancel = await waitFor(async () => (await liveTracks()).length === 0, 5_000)
      check('once cancelled, the camera and microphone are off', offAfterCancel, (await liveTracks()).join(', ') || 'all ended')
    } else if (switched && page.target === 'desktop') {
      // No camera for the test app: it says so, and nothing records. A
      // plain hold (the lock may not even show before it fails).
      const box = await videoButton.boundingBox()
      if (box !== null) {
        const pointer = await page.pointer('mouse')
        try {
          await pointer.down(box.x + box.width / 2, box.y + box.height / 2)
          await delay(1_500)
          await pointer.up()
        } finally {
          await pointer.close()
        }
      }
      const said = await waitFor(
        async () => /camera|record a video message/i.test((await page.getByRole('alert').first().textContent().catch(() => '')) ?? ''),
        15_000,
      )
      check('with no camera, holding it says so (the desktop test app has none)', said)
    } else if (switched) {
      note('roundrecord: not recording here: on Android it needs CRM_CHAT_ANDROID_MIC=1 (it uses the real camera)')
    }
    // Back to voice for the sections after.
    if (await videoButton.count()) {
      await videoButton.click()
      await waitFor(async () => (await voiceButton.count()) === 1, 5_000)
    }
  }

  if (runs('polls')) {
    // Polls and quizzes (pollView.ts; crates/telegram/src/polls.rs).
    // Telegram takes polls in a private chat only from bots, so B sends a
    // public poll to its Saved Messages and forwards it here: A's vote in
    // the forward counts in B's poll, whose voters B reads (getPollVoters).
    // A makes its own poll in its Saved Messages. Everything with the
    // marker is deleted at the end (`peer-do poll-clean`).
    const marker = `p${nonce}`
    // A poll by its question, and the message it is in.
    const pollGroup = question => page.getByRole('group', { name: `Poll: ${question}`, exact: true })
    const pollMessage = question => thread.locator('.tg-message').filter({ has: pollGroup(question) }).last()
    const pollText = async question => ((await pollGroup(question).textContent().catch(() => '')) ?? '').replace(/\s+/g, ' ')
    const openPollMenu = async question => {
      await pollMessage(question).locator('.tg-bubble, .tg-bare').first().rightClick()
      await menuReady()
    }
    const peerSays = async (args, pattern) =>
      (
        await helperRun('peer-do', ...args).catch(error => {
          note(`peer-do ${args[0]}: ${error.message}`)
          return ''
        })
      ).match(pattern)
    try {
      await toNewest()
      const sent = await peerSays(['poll', marker], /^peer-do: poll saved=\S+ forwarded=\S+$/m)
      check('B sends a public poll and forwards it to A', sent !== null)
      const question = `Poll ${marker}: which colour?`
      const poll = pollGroup(question)
      check(
        'the forwarded poll shows its question, "Public poll", "No votes" and three options to tap',
        await waitFor(
          async () =>
            (await poll.count()) === 1 &&
            /Public poll/.test(await pollText(question)) &&
            (await poll.getByRole('radio').count()) === 3,
          60_000,
        ),
        await pollText(question),
      )
      await shot('40-poll.png')

      // One answer: a tap votes at once.
      await poll.getByRole('radio', { name: 'Green', exact: true }).click()
      const optionLabels = async () =>
        JSON.stringify({
          labels: await poll
            .locator('[role=listitem]')
            .evaluateAll(items => items.map(item => item.getAttribute('aria-label')))
            .catch(() => []),
          groups: await poll.count(),
          radios: await poll.getByRole('radio').count(),
          green: await poll.getByRole('listitem', { name: /^Green: 100%, your vote$/ }).count(),
          greenHalf: await poll.getByRole('listitem', { name: /^Green: 50%, your vote$/ }).count(),
          red: await poll.getByRole('listitem', { name: /^Red: 0%$/ }).count(),
          blue: await poll.getByRole('listitem', { name: /^Blue: 50%$/ }).count(),
        })
      check(
        'after the vote each option shows its share, Green as the vote, "1 vote"',
        await waitFor(
          async () =>
            (await poll.getByRole('listitem', { name: /^Green: 100%, your vote$/ }).count()) === 1 &&
            (await poll.getByRole('listitem', { name: /^Red: 0%$/ }).count()) === 1 &&
            (await poll.getByRole('radio').count()) === 0 &&
            /(?:^|\D)1 vote\b/.test(await pollText(question)),
          30_000,
        ),
        `${await pollText(question)} ${await optionLabels()}`,
      )
      // Telegram's list of voters can lag the vote by a moment.
      let voted = null
      await waitFor(async () => {
        voted = await peerSays(['poll-voters', marker, '1'], /a-voted=(true|false) count=(\d+)/)
        return voted?.[1] === 'true'
      }, 30_000)
      // The vote reached Telegram: the counts above are Telegram's. Its
      // list of voters for B lags, sometimes past half a minute, so it is
      // noted, not checked.
      note(`polls: B's voters for Green: ${voted?.[0] ?? 'no answer'}`)

      // B votes Blue in its own poll: Telegram's new counts reach the
      // thread live (updateMessageContent).
      await peerSays(['poll-vote', marker, '2'], /poll-vote/)
      check(
        "B's vote shows here live: \"2 votes\", Green and Blue 50% each",
        await waitFor(
          async () =>
            /(?:^|\D)2 votes\b/.test(await pollText(question)) &&
            (await poll.getByRole('listitem', { name: /^Blue: 50%$/ }).count()) === 1,
          // TDLib reloads an open poll's results now and then (about a
          // minute apart while the account is online).
          150_000,
        ),
        `${await pollText(question)} ${await optionLabels()}`,
      )
      await shot('41-poll-voted.png')

      // Retract vote, from the message's menu: the options come back.
      await openPollMenu(question)
      check('the menu offers Retract vote and no Edit', (await menuItem('Retract vote').count()) === 1 && (await menuItem('Edit').count()) === 0)
      await menuItem('Retract vote').click()
      check(
        'Retract vote brings the options back',
        await waitFor(async () => (await poll.getByRole('radio').count()) === 3, 30_000),
      )
      const retracted = await peerSays(['poll-voters', marker, '1:absent'], /a-voted=(true|false) count=(\d+)/)
      check("B's poll no longer has A's vote", retracted?.[1] === 'false', retracted?.[0] ?? 'no answer')

      // A quiz: a wrong answer is red, the right one green, and the
      // explanation shows.
      await peerSays(['poll', marker, 'quiz'], /^peer-do: poll /m)
      const quizQuestion = `Quiz ${marker}: which is green?`
      const quiz = pollGroup(quizQuestion)
      check(
        'the forwarded quiz says "Quiz"',
        await waitFor(async () => (await quiz.getByRole('radio').count()) === 3 && /\bQuiz\b/.test(await pollText(quizQuestion)), 60_000),
      )
      await quiz.getByRole('radio', { name: 'Red', exact: true }).click()
      check(
        'a wrong answer is marked wrong, the right one right',
        await waitFor(
          async () =>
            (await quiz.getByRole('listitem', { name: /^Red: \d+%, your vote, wrong answer$/ }).count()) === 1 &&
            (await quiz.getByRole('listitem', { name: /^Green: \d+%, correct answer$/ }).count()) === 1,
          30_000,
        ),
        await pollText(quizQuestion),
      )
      check(
        'the quiz shows its explanation once answered',
        /Green is the colour of grass/.test(
          (await quiz.getByRole('note', { name: 'Explanation' }).textContent().catch(() => '')) ?? '',
        ),
      )
      await openPollMenu(quizQuestion)
      check('a quiz answer cannot be retracted', (await menuItem('Retract vote').count()) === 0)
      // Escape closes the menu (the backdrop's middle can be the menu).
      await page.press('Escape')
      await waitFor(async () => (await menuItem('Reply').count()) === 0, 5_000)
      await shot('42-quiz.png')

      // A's own poll in Saved Messages: Create poll, multiple answers.
      await (await listMenu()).getByRole('button', { name: 'Saved messages' }).click()
      await composer.waitFor({ timeout: 30_000 })
      await page.getByRole('button', { name: 'Chat menu', exact: true }).click()
      await page
        .getByRole('menu', { name: 'Chat menu', exact: true })
        .getByRole('button', { name: 'Create poll', exact: true })
        .click()
      const dialog = page.getByRole('dialog', { name: 'New poll', exact: true })
      await dialog.waitFor({ timeout: 5_000 })
      const own = `Mine ${marker}?`
      await dialog.getByRole('textbox', { name: 'Question', exact: true }).fill(own)
      await dialog.getByRole('textbox', { name: 'Option 1', exact: true }).fill('Yes')
      await dialog.getByRole('textbox', { name: 'Option 2', exact: true }).fill('No')
      check(
        'typing the last option adds a field for the next',
        await waitFor(async () => (await dialog.getByRole('textbox', { name: 'Option 3', exact: true }).count()) === 1, 5_000),
      )
      await dialog.getByRole('switch', { name: 'Multiple answers', exact: true }).click()
      await shot('43-new-poll.png')
      await dialog.getByRole('button', { name: 'Create', exact: true }).click()
      const mine = pollGroup(own)
      check(
        'Create sends it: the poll shows in Saved Messages, "Anonymous poll"',
        await waitFor(async () => (await mine.count()) === 1 && /Anonymous poll/.test(await pollText(own)), 30_000),
      )
      check(
        'a multiple-answer poll has checkboxes once sent',
        await waitFor(async () => (await mine.getByRole('checkbox').count()) === 2, 30_000),
      )
      await mine.getByRole('checkbox', { name: 'Yes', exact: true }).click()
      await mine.getByRole('checkbox', { name: 'No', exact: true }).click()
      await mine.getByRole('button', { name: 'Vote', exact: true }).click()
      check(
        'Vote counts both ticks: each 100%, "1 vote"',
        await waitFor(
          async () =>
            (await mine.getByRole('listitem', { name: /: 100%, your vote$/ }).count()) === 2 &&
            /(?:^|\D)1 vote\b/.test(await pollText(own)),
          30_000,
        ),
        await pollText(own),
      )
      // Stop poll: asks, then Final results.
      await openPollMenu(own)
      await menuItem('Stop poll').click()
      const stop = page.getByRole('dialog', { name: 'Stop poll', exact: true })
      await stop.waitFor({ timeout: 5_000 })
      await stop.getByRole('button', { name: 'Stop', exact: true }).click()
      check(
        'Stop poll closes it: "Final results"',
        await waitFor(async () => /Final results/.test(await pollText(own)), 30_000),
      )
      await shot('44-own-poll.png')
    } finally {
      const cleaned = await peerSays(['poll-clean', marker], /count=(\d+)/)
      note(`polls: deleted ${cleaned?.[1] ?? '?'} poll messages the run made`)
      await toNewest().catch(() => undefined)
    }
  }

  if (runs('schedule')) {
    // Send without sound and scheduled messages (schedule.ts;
    // crates/telegram/src/schedule.rs), in the chat with B. Scheduled
    // messages the run leaves are deleted at the end (`peer-do unschedule`).
    const marker = `s${nonce}`
    const sendButton = page.getByRole('button', { name: 'Send', exact: true })
    const sendMenu = page.getByRole('menu', { name: 'Send options', exact: true })
    const option = name => sendMenu.getByRole('menuitem', { name, exact: true })
    const picker = page.getByRole('dialog', { name: 'Schedule message', exact: true })
    const pickerSend = picker.getByRole('button', { name: /^Send (today|tomorrow|on) / })
    const scheduledButton = page.getByRole('button', { name: 'Scheduled messages', exact: true })
    const list = page.getByRole('dialog', { name: 'Scheduled messages', exact: true })
    const row = text => list.getByRole('listitem', { name: `Scheduled message: ${text}`, exact: true })
    const whenOf = async text => ((await row(text).locator('.tg-scheduled-when').textContent().catch(() => '')) ?? '').trim()
    const peerSays = async (args, pattern) =>
      (
        await helperRun('peer-do', ...args).catch(error => {
          note(`peer-do ${args[0]}: ${error.message}`)
          return ''
        })
      ).match(pattern)
    // Types `text` and opens the Send button's menu (a right click, a long
    // press on a phone); resolves to whether it opened.
    const openSendMenu = async text => {
      await composer.fill(text)
      await sendButton.waitFor({ timeout: 5_000 })
      await sendButton.rightClick().catch(async error => {
        const covering = await page
          .evaluate(() => {
            const button = document.querySelector('button[aria-label="Send"]')
            const box = button?.getBoundingClientRect()
            if (box === undefined) return 'no Send button'
            const hit = document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2)
            return `${hit?.tagName} ${hit?.getAttribute('aria-label') ?? ''} ${hit?.className ?? ''}`.slice(0, 200)
          })
          .catch(() => 'unknown')
        note(`schedule: the Send button could not be right-clicked; at its middle: ${covering}`)
        throw error
      })
      return waitFor(async () => (await sendMenu.count()) === 1, 5_000)
    }
    const openList = async () => {
      if ((await list.count()) === 0) {
        await scheduledButton.click()
      }
      await list.waitFor({ timeout: 10_000 })
    }
    const closeList = async () => {
      if ((await list.count()) > 0) {
        await list.getByRole('button', { name: 'Close', exact: true }).click().catch(() => undefined)
      }
    }
    // Schedules `text` at the picker's first time (the next whole hour at
    // least ten minutes away).
    const scheduleAtFirst = async text => {
      await openSendMenu(text)
      await option('Schedule message').click()
      await picker.waitFor({ timeout: 5_000 })
      await pickerSend.click()
      return waitFor(async () => (await picker.count()) === 0, 10_000)
    }
    try {
      await toNewest()

      // Send without sound: it goes at once, as any message.
      const quiet = `quiet-${marker}`
      check('a right click on Send opens its menu', await openSendMenu(quiet))
      check(
        'the menu offers Send without sound and Schedule message',
        (await option('Send without sound').count()) === 1 && (await option('Schedule message').count()) === 1,
      )
      const whenOnline = (await option('Send when online').count()) === 1
      note(`schedule: Send when online ${whenOnline ? 'is offered' : "is not offered (B's last seen is hidden)"}`)
      await shot('45-send-menu.png')
      await option('Send without sound').click()
      check(
        'Send without sound sends it: it shows in the thread and Telegram has it',
        await bubble(quiet)
          .waitFor({ timeout: 30_000 })
          .then(
            () => delivered(quiet),
            () => false,
          ),
      )
      check('B gets the message sent without sound', (await peerSays(['has', quiet], /found=(true|false)/))?.[1] === 'true')
      note('schedule: whether B was notified cannot be read back (TDLib keeps no silent flag on a message)')

      // Schedule message: not in the thread; Telegram has it for later.
      const later = `later-${marker}`
      await openSendMenu(later)
      await option('Schedule message').click()
      await picker.waitFor({ timeout: 5_000 })
      const label = ((await pickerSend.textContent().catch(() => '')) ?? '').trim()
      check('the picker offers "Send today at …" or "Send tomorrow at …"', /^Send (today|tomorrow) at \d\d:\d\d$/.test(label), label)
      await shot('46-schedule-picker.png')
      await pickerSend.click()
      check(
        'the picker closes and the message field is empty',
        await waitFor(async () => (await picker.count()) === 0 && ((await composer.textContent()) ?? '').trim() === '', 10_000),
      )
      check('the header shows Scheduled messages', await waitFor(async () => (await scheduledButton.count()) === 1, 30_000))
      const scheduled = await peerSays(['scheduled', later], /found=(true|false) date=(\d+)/)
      const minutes = scheduled === null ? NaN : Math.round((Number(scheduled[2]) - Date.now() / 1000) / 60)
      check('Telegram has it scheduled, 10 to 70 minutes on', scheduled?.[1] === 'true' && minutes >= 9 && minutes <= 71, `in ${minutes} min`)
      check('a scheduled message is not in the thread', (await thread.locator('.tg-text').filter({ hasText: later }).count()) === 0)
      check('B does not have it yet', (await peerSays(['has', later, 'absent'], /found=(true|false)/))?.[1] === 'false')

      // The list: its time; Reschedule a day on; Send now.
      await openList()
      check(
        'the list shows it with its time',
        await waitFor(async () => (await row(later).count()) === 1 && /^(Today|Tomorrow) at \d\d:\d\d$/.test(await whenOf(later)), 30_000),
        await whenOf(later),
      )
      await shot('47-scheduled-list.png')
      const before = await whenOf(later)
      await row(later).getByRole('button', { name: 'Reschedule', exact: true }).click()
      const moving = page.getByRole('dialog', { name: 'Reschedule message', exact: true })
      await moving.waitFor({ timeout: 5_000 })
      // A day on: the date field's value, as the picker's input sets it.
      await moving.getByRole('textbox', { name: 'Date', exact: true }).evaluate(field => {
        const day = new Date(`${field.value}T12:00`)
        day.setDate(day.getDate() + 1)
        const pad = value => String(value).padStart(2, '0')
        const value = `${day.getFullYear()}-${pad(day.getMonth() + 1)}-${pad(day.getDate())}`
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(field, value)
        field.dispatchEvent(new Event('input', { bubbles: true }))
      })
      await moving.getByRole('button', { name: 'Reschedule', exact: true }).click()
      check(
        'Reschedule shows its new time at once',
        await waitFor(async () => (await moving.count()) === 0 && (await whenOf(later)) !== before && (await whenOf(later)) !== '', 10_000),
        `${before} → ${await whenOf(later)}`,
      )
      let moved = null
      for (let tries = 0; tries < 3 && moved === null; tries += 1) {
        const now = await peerSays(['scheduled', later], /found=true date=(\d+)/)
        const shift = now === null || scheduled === null ? 0 : Number(now[1]) - Number(scheduled[2])
        if (shift >= 82_800 && shift <= 90_000) {
          moved = shift
        } else {
          await delay(3_000)
        }
      }
      check('Telegram has it a day later (editMessageSchedulingState)', moved !== null)
      const rows = await list
        .getByRole('listitem')
        .evaluateAll(items => items.map(item => `${item.getAttribute('aria-label')} [${item.querySelector('.tg-scheduled-when')?.textContent ?? ''}]`))
        .catch(() => [])
      check('rescheduled, it is in the list once', (await row(later).count()) === 1, JSON.stringify(rows))
      await row(later).first().getByRole('button', { name: 'Send now', exact: true }).click()
      check('Send now takes it off the list', await waitFor(async () => (await row(later).count()) === 0, 15_000))
      await closeList()
      check('sent now, it arrives in the thread', await waitFor(async () => (await bubble(later).count()) > 0, 60_000))
      check('B gets it', (await peerSays(['has', later], /found=(true|false)/))?.[1] === 'true')

      // Delete: another one goes from the list and from Telegram.
      const gone = `gone-${marker}`
      check('a second message is scheduled', await scheduleAtFirst(gone))
      await openList()
      check('the list shows it', await waitFor(async () => (await row(gone).count()) === 1, 30_000))
      await row(gone).getByRole('button', { name: 'Delete', exact: true }).click()
      check('Delete takes it off the list', await waitFor(async () => (await row(gone).count()) === 0, 15_000))
      check('Telegram no longer has it scheduled', (await peerSays(['scheduled', gone, 'absent'], /found=(true|false)/))?.[1] === 'false')
      check('B never gets it', (await peerSays(['has', gone, 'absent'], /found=(true|false)/))?.[1] === 'false')
      await closeList()

      // Send when online, where offered: it waits until B is online (the
      // helper's next session), then goes.
      if (whenOnline) {
        const online = `online-${marker}`
        await openSendMenu(online)
        await option('Send when online').click()
        check('Send when online leaves the thread as it was', await waitFor(async () => (await sendMenu.count()) === 0, 5_000))
        const waiting = await peerSays(['scheduled', online], /found=(true|false) date=\d+ online=(true|false)/)
        note(`schedule: when online: ${waiting === null ? 'no answer' : `scheduled=${waiting[1]} when-online=${waiting[2]}`}`)
        const reached = await peerSays(['has', online], /found=(true|false)/)
        note(`schedule: when online: ${reached?.[1] === 'true' ? 'B got it once online' : 'B has not got it (B was not seen online)'}`)
      }
    } finally {
      if ((await sendMenu.count()) > 0) {
        await page.press('Escape').catch(() => undefined)
      }
      await closeList().catch(() => undefined)
      const left = await peerSays(['unschedule', marker], /count=(\d+)/)
      note(`schedule: deleted ${left?.[1] ?? '?'} scheduled messages the run left`)
    }
  }

  if (runs('sender')) {
    // Search by sender (web/src/senderSearch.ts; crates/telegram's
    // search.rs, `searchChatMessages` with a sender): in the shared test
    // group B and A each send a message with the same marker. B's message's
    // menu has "Messages from <B>": the in-chat search opens with "from:"
    // on B's messages, the marker then finds B's message only (not A's),
    // and taken off it finds both. The member picker finds B by name.
    const groupTitle = 'crm-chat test group'
    const marker = `sender-${nonce}`
    const sent = await helperRun('peer-do', 'group-send', `${marker} from B`).catch(error => {
      note(`peer-do group-send: ${error.message}`)
      return ''
    })
    check('B sent a message to the test group', /^peer-do: group-send id=\S+$/m.test(sent))
    await showList()
    const listSearch = page.getByRole('searchbox', { name: 'Search chats' })
    await listSearch.fill(groupTitle)
    const groupRow = page.locator('.chat-row').filter({ hasText: groupTitle }).first()
    const listed = await waitFor(() => groupRow.isVisible(), 20_000)
    check('the test group is in the list', listed)
    if (listed) {
      await groupRow.click()
      await listSearch.fill('').catch(() => undefined)
      await composer.waitFor({ timeout: 30_000 })
      const fromB = bubble(`${marker} from B`)
      check("B's message shows in the group", await waitFor(() => fromB.isVisible(), 60_000))
      await send(`${marker} from A`)
      await delivered(`${marker} from A`)
      await openMenu(`${marker} from B`)
      const fromItem = page.getByRole('menuitem', { name: /^Messages from / })
      const offered = (await fromItem.count()) === 1
      check('a group message\'s menu has "Messages from"', offered)
      const name = offered ? ((await fromItem.textContent()) ?? '').replace(/^\s*Messages from\s*/, '').trim() : ''
      if (offered) {
        await fromItem.click()
        const status = page.locator('.tg-chat-search [role=status]')
        const chip = page.locator('.tg-search-sender')
        const counted = async pattern => pattern.test(((await status.textContent().catch(() => '')) ?? '').trim())
        check('the search shows "from:" the member', await waitFor(async () => ((await chip.textContent()) ?? '').includes('from:'), 10_000))
        check('without words it finds their messages', await waitFor(() => counted(/^1 of \d+$/), 20_000))
        // The newest is the marker message, and every result is theirs
        // (a message from others is on the right only if it is A's own).
        const jumped = thread.locator('.tg-message.tg-jumped')
        check('it goes to their newest message', await waitFor(async () => ((await jumped.textContent()) ?? '').includes(`${marker} from B`), 20_000))
        const total = Number((((await status.textContent()) ?? '').match(/of (\d+)/) ?? [])[1] ?? 0)
        let theirs = true
        for (let step = 1; step < Math.min(total, 5); step += 1) {
          await page.getByRole('button', { name: 'Older result' }).click()
          await waitFor(() => counted(new RegExp(`^${step + 1} of`)), 10_000)
          await delay(500)
          const cls = (await jumped.getAttribute('class', { timeout: 5_000 }).catch(() => '')) ?? ''
          theirs = theirs && cls.includes('justify-start')
        }
        check(`each of the first ${Math.min(total, 5)} results is the member's`, theirs)
        // Words narrow them: the marker is in A's message too, not counted.
        await page.getByRole('searchbox', { name: 'Search messages' }).fill(marker)
        check('with words only their message matches', await waitFor(() => counted(/^1 of 1$/), 20_000))
        await shot('40-sender-from.png')
        await page.getByRole('button', { name: /^Clear from: / }).click()
        check('without "from:" both messages match', await waitFor(() => counted(/^1 of 2$/), 20_000))
        await page.getByRole('button', { name: 'Close search' }).click()

        // The member picker: the search's "Search by member" finds B by name.
        await page.getByRole('button', { name: 'Search', exact: true }).first().click()
        await page.getByRole('button', { name: 'Search by member' }).click()
        const typed = [...name].slice(0, 3).join('')
        await page.getByRole('searchbox', { name: 'Search members' }).fill(typed)
        const members = page.getByRole('listbox', { name: 'Members' })
        const option = members.getByRole('option').filter({ hasText: name }).first()
        const found = await waitFor(() => option.isVisible(), 20_000)
        check('the member picker finds the member by name', found, `typed ${typed.length} letters`)
        if (found) {
          await option.click()
          check('picked, their messages are found', await waitFor(() => counted(/^1 of \d+$/), 20_000))
        }
        await shot('41-sender-picker.png')
        await page.getByRole('button', { name: 'Close search' }).click().catch(() => undefined)
      } else {
        await page.press('Escape').catch(() => undefined)
      }
    }
  }

  if (runs('details')) {
    // A message's Details (web/src/details.ts; crates/telegram's
    // details.rs): sent time to the second, Telegram's message id, the
    // sender and the chat; for a photo its size, type and dimensions. A
    // private chat has no link; the test group says whether it has one.
    await toNewest()
    const text = `details-${nonce}`
    await helperRun('peer-send', 'text', text)
    check("B's message shows", await waitFor(() => bubble(text).isVisible(), 30_000))
    const dialog = page.getByRole('dialog', { name: 'Message details' })
    const openDetails = async open => {
      await open()
      await menuReady()
      await menuItem('Details').click()
      await dialog.waitFor({ timeout: 10_000 })
      return waitFor(async () => (await dialog.getAttribute('aria-busy')) === 'false', 20_000)
    }
    const answered = await openDetails(() => bubble(text).locator('.tg-bubble, .tg-bare').first().rightClick())
    check('Details asks Telegram and answers', answered)
    const shown = (await dialog.textContent().catch(() => '')) ?? ''
    check('Details show the time to the second', /Sent\s*\d{1,2} \w{3} \d{4}, \d{2}:\d{2}:\d{2}/.test(shown))
    check('Details show the message, sender and chat ids', /Message ID\s*\d+/.test(shown) && /Sender ID\s*\d+/.test(shown) && /Chat ID\s*-?\d+/.test(shown))
    check('a private chat has no Copy link', (await dialog.getByRole('button', { name: 'Copy link' }).count()) === 0)
    await dialog.getByRole('button', { name: 'Copy ID' }).click()
    const copied = await waitFor(
      async () => (await page.locator('button[role=status]').filter({ hasText: 'Copied to clipboard' }).count()) > 0,
      5_000,
    )
    note(`Copy ID: ${copied ? 'copied' : 'the shell refused the clipboard'}`)
    await shot('42-details.png')
    await dialog.getByRole('button', { name: 'Close', exact: true }).click()

    const photoFile = join(work, 'details.jpg')
    await ff('-f', 'lavfi', '-i', 'testsrc=size=640x480', '-frames:v', '1', photoFile)
    const photo = await mediaFromB('[aria-label="Open photo"]', 'photo', photoFile)
    check("B's photo shows", photo.key !== '')
    if (photo.key !== '') {
      const ok = await openDetails(() => rowByKey(photo.key).locator('.tg-bubble, .tg-bare').first().rightClick())
      const about = ok ? ((await dialog.textContent().catch(() => '')) ?? '') : ''
      check(
        "a photo's Details show its size, type and dimensions",
        /Size\s*[\d.]+ (B|KB|MB)/.test(about) && /image\/jpeg/.test(about) && /Dimensions\s*\d+ × \d+/.test(about),
      )
      await dialog.getByRole('button', { name: 'Close', exact: true }).click().catch(() => undefined)
    }

    // The test group: a supergroup's messages have a link, a basic group's not.
    await showList()
    const listSearch = page.getByRole('searchbox', { name: 'Search chats' })
    await listSearch.fill('crm-chat test group')
    const groupRow = page.locator('.chat-row').filter({ hasText: 'crm-chat test group' }).first()
    if (await waitFor(() => groupRow.isVisible(), 20_000)) {
      await groupRow.click()
      await listSearch.fill('').catch(() => undefined)
      const last = thread.locator('.tg-message[data-message-id]').last()
      if (await waitFor(async () => (await last.count()) === 1, 30_000)) {
        await openDetails(() => last.locator('.tg-bubble, .tg-bare').first().rightClick())
        const link = (await dialog.getByRole('button', { name: 'Copy link' }).count()) === 1
        note(`the test group's message ${link ? 'has a link (a supergroup)' : 'has no link (a basic group)'}`)
        await dialog.getByRole('button', { name: 'Close', exact: true }).click().catch(() => undefined)
      }
    } else {
      note('skip the group link: the test group is not in the list')
    }
    await toNewest()
  }

  if (runs('deleted')) {
    // Deleted messages (web/src/deletedView.ts, deleted.ts; crates/telegram's
    // history.rs): B sends a text and a photo, A sees them (the photo
    // downloaded), B deletes both. They stay in A's thread marked deleted,
    // the photo still showing (its file was kept), and the chat menu's
    // Deleted messages lists them; a row goes to the message. A message
    // seen before a restart of the shell and deleted after it is kept too.
    // Clear forgets them. Nothing is sent anywhere.
    await toNewest()
    const text = `deleted-${nonce} text`
    await helperRun('peer-send', 'text', text)
    check("B's text shows", await waitFor(() => bubble(text).isVisible(), 30_000))
    const photoFile = join(work, 'deleted.jpg')
    await ff('-f', 'lavfi', '-i', 'testsrc=size=640x480', '-frames:v', '1', photoFile)
    const photo = await mediaFromB('[aria-label="Open photo"]', 'photo', photoFile)
    check("B's photo shows", photo.key !== '')
    // A loaded file, not the blurred preview Telegram sends inline.
    const loadedImage = locator =>
      locator
        .evaluate(img => img.complete && img.naturalWidth > 0 && !img.src.startsWith('data:'), undefined, { timeout: 2_000 })
        .catch(() => false)
    const photoImage = () => rowByKey(photo.key).locator('img').first()
    const downloaded = photo.key !== '' && (await waitFor(() => loadedImage(photoImage()), 30_000))
    check("A's page downloaded the photo", downloaded)
    const photoMessage = photo.key === '' ? null : await idInRow(photo.key)
    // The client links the downloaded file at its next poll.
    await delay(2_000)

    await helperRun('peer-do', 'delete', text)
    if (photo.id !== '') {
      await helperRun('peer-do', 'delete-id', photo.id)
    }
    const markedDeleted = locator => waitFor(async () => ((await locator.getAttribute('class').catch(() => '')) ?? '').includes('tg-deleted'), 30_000)
    check('the deleted text stays, marked deleted', await markedDeleted(bubble(text)))
    if (photoMessage !== null) {
      check('the deleted photo stays, marked deleted', await markedDeleted(messageById(photoMessage)))
      check('the deleted photo still shows its picture', await loadedImage(messageById(photoMessage).locator('img').first()))
    }
    await shot('43-deleted-thread.png')

    const chatMenuButton = page.getByRole('button', { name: 'Chat menu', exact: true })
    const panel = page.getByRole('dialog', { name: 'Deleted messages' })
    const openList = async () => {
      await chatMenuButton.click()
      await page.getByRole('menu', { name: 'Chat menu', exact: true }).getByRole('button', { name: 'Deleted messages' }).click()
      await panel.waitFor({ timeout: 10_000 })
      return waitFor(async () => (await panel.getAttribute('aria-busy')) === 'false', 20_000)
    }
    check('the chat menu lists Deleted messages', await openList())
    const row = needle => panel.locator('.tg-deleted-row').filter({ hasText: needle }).first()
    check('the list has the deleted text', (await row(text).count()) === 1)
    if (photoMessage !== null) {
      const photoRow = panel.locator(`.tg-deleted-row[data-message-id="${photoMessage}"]`)
      check('the list has the deleted photo', (await photoRow.count()) === 1)
      check(
        "the deleted photo's kept file loads in the list",
        await waitFor(() => loadedImage(photoRow.locator('img').first()), 20_000),
      )
    }
    await shot('44-deleted-list.png')
    await row(text).click()
    check('a row closes the list and goes to the message', await waitFor(async () => (await panel.count()) === 0, 5_000))
    check('the message shows highlighted', await waitFor(async () => ((await thread.locator('.tg-message.tg-jumped').textContent().catch(() => '')) ?? '').includes(text), 20_000))

    // Seen before a restart, deleted after it: still kept.
    await toNewest()
    const later = `deleted-${nonce} after restart`
    await helperRun('peer-send', 'text', later)
    check("B's next text shows", await waitFor(() => bubble(later).isVisible(), 30_000))
    // The client writes what it saw at most every 10 s, as the page's
    // poll comes back (at least every 25 s).
    await delay(40_000)
    await page.restart()
    await peerRow().waitFor({ state: 'visible', timeout: 90_000 })
    // B deletes it before A opens the chat again.
    await helperRun('peer-do', 'delete', later)
    await delay(5_000)
    await openPeer()
    await toNewest()
    check(
      'a message seen before a restart and deleted after it is kept',
      await waitFor(async () => (await bubble(later).count()) > 0 && ((await bubble(later).getAttribute('class')) ?? '').includes('tg-deleted'), 30_000),
    )

    // Clear: asked first, then the list is empty and the thread drops them.
    check('the list opens again', await openList())
    await panel.getByRole('button', { name: 'Clear', exact: true }).click()
    const confirm = page.getByRole('alertdialog', { name: 'Clear deleted messages' })
    check('Clear asks first', await waitFor(() => confirm.isVisible(), 5_000))
    await confirm.getByRole('button', { name: 'Clear', exact: true }).click()
    check(
      'Clear empties the list',
      await waitFor(async () => ((await panel.textContent()) ?? '').includes('No deleted messages kept for this chat'), 20_000),
    )
    await panel.getByRole('button', { name: 'Close', exact: true }).click()
    check('the cleared messages leave the thread', await waitFor(async () => (await bubble(text).count()) === 0, 10_000))
  }

  if (runs('join')) {
    // Joining chats and Telegram's links (web/src/join.ts; crates/telegram's
    // join.rs). B sends links into the chat with A; tapped, they open in the
    // app. A public channel A is not in opens with Join channel in place of
    // "Only admins can write here"; joined, it is read-only and listed, and its menu's
    // Leave channel leaves it again. A post link opens the channel at the
    // post. An invite link to B's own private channel ("crm-chat join test",
    // created once) shows what it leads to; Join channel joins and opens it,
    // and A leaves it again. A broken invite link says so. Whatever A joined
    // here it leaves (the helper's `a-leave` when the page could not).
    await toNewest()
    const chatMenuButton = page.getByRole('button', { name: 'Chat menu', exact: true })
    const joinButton = page.getByRole('button', { name: 'Join channel', exact: true })
    const repliesOff = page.getByText('Only admins can write here', { exact: true })
    const sameTitle = (title, want) =>
      title.includes(want.replace(/[\p{Extended_Pictographic}\u{FE0F}]/gu, '').replace(/\s+/g, ' ').trim())
    const memberOf = async link =>
      /^peer-do: a-member member=(\w+)$/m.exec(
        await helperRun('peer-do', 'a-member', link).catch(error => String(error?.message ?? error)),
      )?.[1] ?? 'unknown'
    // Leaves the open channel through its menu, as a person does.
    const leaveOpen = async () => {
      await chatMenuButton.click()
      await page
        .getByRole('menu', { name: 'Chat menu', exact: true })
        .getByRole('button', { name: 'Leave channel', exact: true })
        .click()
      const dialog = page.getByRole('dialog', { name: 'Leave channel', exact: true })
      await dialog.waitFor({ timeout: 5_000 })
      await dialog.getByRole('button', { name: 'Leave channel', exact: true }).click()
      return waitFor(async () => (await dialog.count()) === 0, 15_000)
    }
    // A left whatever it joined; the helper makes sure.
    const leftAgain = async (link, label) => {
      const member = await memberOf(link)
      if (member !== 'false') {
        const out = await helperRun('peer-do', 'a-leave', link).catch(error => String(error?.message ?? error))
        note(`join: ${label} was still joined (${member}): ${/peer-do: a-leave left=\w+/.exec(out)?.[0] ?? 'a-leave failed'}`)
      }
      return member === 'false'
    }

    // A public channel's link, and one of its posts.
    const links = await rowFromB('a[href^="https://t.me/"]', 'peer-do', 'public-link', CHANNELS).catch(error => ({
      key: '',
      out: String(error?.message ?? error),
    }))
    const sentLinks = /^peer-do: public-link chat=(\S+) a-member=(\w+) post=(\S+) link=(\S+) post-link=(\S+) title=(.*)$/m.exec(
      links.out,
    )
    check(
      'B sent links to a public channel and one of its posts',
      links.key !== '' && sentLinks !== null,
      sentLinks === null ? redact(links.out.trim().split('\n').pop() ?? '') : '',
    )
    if (links.key !== '' && sentLinks !== null) {
      const [, , wasMember, postId, link, postLink, title] = sentLinks
      // Whatever an earlier step left open (a dialog, a menu) closes first.
      await page.press('Escape').catch(() => undefined)
      await rowByKey(links.key).locator(`a[href="${link}"]`).click()
      const opened = await waitFor(async () => sameTitle(await openTitle(), title), 30_000)
      check(
        'the t.me link opens the channel in the app',
        opened,
        opened
          ? ''
          : `the header says "${redact(await openTitle())}", the channel is "${redact(title)}" (${link.replace(/[^/]+$/, '…')}); notice "${(await page.locator('button[role=status]').first().textContent({ timeout: 1_000 }).catch(() => '')) ?? ''}"; errors ${JSON.stringify((await pageErrors()).slice(-3).map(event => String(event.text ?? event.message ?? '').slice(0, 160)))}`,
      )
      if (wasMember === 'true') {
        note('join: A is in every channel listed, so Join is not reachable here')
        check(
          'a channel A is in opens read-only: "Only admins can write here"',
          await waitFor(async () => (await repliesOff.count()) > 0, 15_000),
        )
      } else if (opened) {
        const offered = await waitFor(async () => (await joinButton.count()) === 1, 15_000)
        check(
          'not joined, it has Join channel in place of "Only admins can write here", and no message field',
          offered && (await repliesOff.count()) === 0 && (await composer.count()) === 0,
        )
        await shot('51-join-public.png')
        if (offered) {
          await joinButton.click()
          const joined = await waitFor(
            async () => (await joinButton.count()) === 0 && (await repliesOff.count()) > 0,
            30_000,
          )
          check('Join channel joins: Join goes and the channel is read-only ("Only admins can write here")', joined)
          if (await menuButton.isVisible()) {
            check(
              'the joined channel is in the chat list',
              await waitFor(async () => (await page.locator('.chat-row').filter({ hasText: title }).count()) > 0, 15_000),
            )
          }
          check("Telegram has A in the channel (A's own session says so)", (await memberOf(link)) === 'true')
          check("its menu's Leave channel leaves it", joined && (await leaveOpen().catch(() => false)))
        }
        check('A is not in the channel at the end', await leftAgain(link, 'the public channel'))
      }
      // The post link: the channel, at the post.
      await openPeer()
      await rowByKey(links.key).locator(`a[href="${postLink}"]`).click()
      check('a post link opens the channel at the post, highlighted', await shownJumped(postId))
      await shot('52-join-post.png')
    }

    // An invite link to B's own private channel.
    await toNewest()
    const invited = await rowFromB('a[href^="https://t.me/"]', 'peer-do', 'invite-link').catch(error => ({
      key: '',
      out: String(error?.message ?? error),
    }))
    const sentInvite = /^peer-do: invite-link chat=(\S+) a-member=(\w+) created=(\w+) title=(.*)$/m.exec(invited.out)
    check(
      'B sent an invite link to its channel',
      invited.key !== '' && sentInvite !== null,
      sentInvite === null ? redact(invited.out.trim().split('\n').pop() ?? '') : '',
    )
    if (invited.key !== '' && sentInvite !== null) {
      const [, , wasMember, created, title] = sentInvite
      if (created === 'true') note("join: B created its test channel (once; later runs reuse it)")
      if (wasMember === 'true') {
        note("join: A was still in B's test channel from an earlier run; it leaves first")
        await leftAgain('invite', "B's test channel")
      }
      await rowByKey(invited.key).locator('a[href^="https://t.me/"]').first().click()
      const dialog = page.getByRole('dialog', { name: 'Invite link', exact: true })
      const shows = await waitFor(async () => (await dialog.count()) === 1, 30_000)
      const says = shows ? ((await dialog.textContent()) ?? '') : ''
      check(
        'the invite link shows what it leads to: its title and "Channel · N subscribers"',
        shows && sameTitle(says, title) && /Channel · \d+ subscribers?/.test(says),
        shows ? '' : 'no dialog',
      )
      await shot('53-join-invite.png')
      if (shows) {
        await dialog.getByRole('button', { name: 'Join channel', exact: true }).click()
        const opened = await waitFor(
          async () => (await dialog.count()) === 0 && sameTitle(await openTitle(), title),
          30_000,
        )
        check("its Join channel joins and opens B's channel", opened)
        check("Telegram has A in B's channel", (await memberOf('invite')) === 'true')
        if (opened) {
          check("and its menu's Leave channel leaves it", await leaveOpen().catch(() => false))
        }
      }
      check("A is not in B's channel at the end", await leftAgain('invite', "B's test channel"))
    }

    // A broken invite link says so, and opens nothing.
    await toNewest()
    const broken = await rowFromB(
      'a[href^="https://t.me/+"]',
      'peer-send',
      'text',
      `crm-chat broken invite https://t.me/+crmChatNoSuchInvite${nonce}`,
    )
    if (broken.key === '') {
      check("B's broken invite link shows", false)
    } else {
      await rowByKey(broken.key).locator('a[href^="https://t.me/+"]').click()
      const notice = page.locator('button[role=status]').filter({ hasText: /invite link is broken|invite link has expired/ })
      check(
        'a broken invite link says "This invite link is broken or has expired."',
        await waitFor(async () => (await notice.count()) > 0, 20_000),
      )
      check('and the chat with B stays open', sameTitle(await openTitle(), peerTitle) && (await composer.isVisible()))
      await notice.first().click().catch(() => undefined)
    }
    await toNewest()
  }

  if (runs('typing')) {
    // Typing status (web/src/typing.ts and activity.ts; crates/telegram's
    // typing.rs). B types, then records a voice message, in the chat with
    // A: the chat's header says "typing…", then "recording a voice
    // message…", in the accent colour, as does B's row in the list (where
    // it shows), and it goes once B stops. A types: B sees A typing. In
    // ghost mode A types and B sees nothing. Where the shell has a test
    // microphone, A recording a voice message shows for B too.
    await toNewest()
    const header = page.getByRole('button', { name: 'Chat info' })
    const status = () =>
      attrOf(header.locator('.tg-activity'), 'class').then(found =>
        found === null ? '' : header.locator('.tg-activity').textContent({ timeout: 2_000 }).catch(() => ''),
      )
    const rowStatus = () =>
      attrOf(peerRow().locator('.tg-activity'), 'class').then(found =>
        found === null ? '' : peerRow().locator('.tg-activity').textContent({ timeout: 2_000 }).catch(() => ''),
      )
    const helperOut = promise => promise.catch(error => String(error?.message ?? error))

    // B types for 20 s.
    const bTyping = helperOut(helperRun('peer-do', 'typing', '20'))
    const typed = await waitFor(async () => (await status()) === 'typing…', 60_000)
    check("B typing shows in the chat's header: typing…", typed, typed ? '' : `the header says "${await openTitle()}"`)
    if (typed && (await menuButton.isVisible())) {
      check("and in B's row in the list, in place of its last message", (await rowStatus()) === 'typing…')
    } else if (typed) {
      note('typing: the list is hidden here (a phone); only the header is checked')
    }
    await shot('54-typing.png')
    const typingOut = await bTyping
    note(`typing: ${/peer-do: typing sent=\d+/.exec(typingOut)?.[0] ?? redact(typingOut.trim().split('\n').pop() ?? '')}`)
    check(
      'once B stops (and cancels), "typing…" goes',
      await waitFor(async () => (await status()) === '', 10_000),
    )

    // B records a voice message for 12 s.
    const bVoice = helperOut(helperRun('peer-do', 'typing', '12', 'voice'))
    check(
      'B recording a voice message shows: recording a voice message…',
      await waitFor(async () => (await status()) === 'recording a voice message…', 60_000),
    )
    await bVoice

    // B watches what A does; `ready` once it listens.
    const watch = (seconds, want = '') => {
      let heard = () => undefined
      const listening = new Promise(resolve => {
        heard = resolve
      })
      const done = helperOut(
        run(helper, ['peer-do', 'a-typing', String(seconds), want], {}, line => {
          if (line.includes('peer-do: a-typing listening')) heard(true)
        }),
      )
      return { ready: Promise.race([listening, done.then(() => false), delay(90_000, false)]), done }
    }
    const seenBy = out => /^peer-do: a-typing seen=(\S+)$/m.exec(out)?.[1] ?? 'unknown'
    // Types into the message field for `ms`, a character at a time.
    const typeFor = async (ms, text) => {
      const until = Date.now() + ms
      let typedText = ''
      while (Date.now() < until) {
        typedText += text[typedText.length % text.length]
        await composer.fill(typedText)
        await delay(700)
      }
    }

    await openPeer()
    const aTyping = watch(45, 'Typing')
    if (await aTyping.ready) {
      await typeFor(12_000, `typing ${nonce} `)
      await composer.fill('')
      const seen = seenBy(await aTyping.done)
      check('A typing: B sees "typing…" (sendChatAction)', seen.split(',').includes('Typing'), `seen ${seen}`)
    } else {
      check('A typing: B listens for it', false, 'the helper did not start listening')
    }

    check('ghost mode is on', await setGhost(true))
    await openPeer()
    const ghostTyping = watch(25)
    if (await ghostTyping.ready) {
      await typeFor(12_000, `ghost ${nonce} `)
      await composer.fill('')
      const seen = seenBy(await ghostTyping.done)
      check('in ghost mode B sees nothing: no typing, not even a cancel', seen === 'none', `seen ${seen}`)
    } else {
      check('in ghost mode B listens for it', false, 'the helper did not start listening')
    }
    check('ghost mode is off again', await setGhost(false))

    const micOk = page.target === 'web' || (page.target === 'android' && process.env.CRM_CHAT_ANDROID_MIC === '1')
    if (micOk) {
      await openPeer()
      const aVoice = watch(45, 'RecordingVoice')
      if (await aVoice.ready) {
        await holdAndLock(page, page.getByRole('button', { name: 'Record voice message' }))
        await page.getByRole('status', { name: 'Recording voice message' }).waitFor({ timeout: 10_000 })
        const seen = seenBy(await Promise.race([aVoice.done, delay(30_000, '')]))
        // Cancelled, not sent: nothing is left in the chat.
        await page.getByRole('button', { name: 'Cancel', exact: true }).click().catch(() => undefined)
        check(
          'A recording a voice message: B sees "recording a voice message…"',
          seen.split(',').includes('RecordingVoice'),
          `seen ${seen}`,
        )
        await aVoice.done
      }
    } else {
      note('typing: no test microphone in this shell; recording is not checked')
    }
    await toNewest()
  }

  if (runs('topics')) {
    // Forum topics (web/src/topics.ts, topicsView.ts; crates/telegram's
    // threads.rs): B's test forum opens to its topic list, not its merged
    // messages. B's message in a topic moves into that topic's row live; the
    // topic opens its own thread; A's message goes into the topic (B reads
    // it there, not in General); B's next one shows in the open topic live.
    // Back goes to the topic list, then leaves the forum. The forum, its
    // topic and A in it are made once (`peer-do forum-fixture`) and kept.
    const fixture = await helperRun('peer-do', 'forum-fixture').catch(error => String(error?.message ?? error))
    const made = /^peer-do: forum-fixture forum=(\S+) topic=(\d+) created=(\w+) a-member=(\w+) title=(.*)$/m.exec(fixture)
    const inForum = made !== null && made[4] === 'true'
    // Telegram would not make the test accounts a forum: a chat of B's
    // with the title, but no topics ("Forums can be enabled in supergroups
    // only"). Then this step is skipped, not failed: the rest of the forum
    // code is checked with comments, which use the same thread paging.
    const refused = made === null && /Forums can be enabled|not a supergroup|CHAT_NOT_MODIFIED|turning topics on/.test(fixture)
    if (refused) {
      note(`topics: skipped: no forum on the test accounts (${redact(fixture.trim().split('\n').pop() ?? '')})`)
    } else {
      check(
        'B has the test forum with its topic, and A is in it',
        inForum,
        made === null ? redact(fixture.trim().split('\n').pop() ?? '') : inForum ? '' : 'A is not in the forum',
      )
    }
    if (made !== null && inForum) {
      const [, , , created, , forumTitle] = made
      if (created === 'true') note('the test forum was created on this run')
      const topicName = 'crm-chat topic'
      const topicRow = name => page.getByRole('button', { name: `Topic ${name}`, exact: true })
      await showList()
      const listSearch = page.getByRole('searchbox', { name: 'Search chats' })
      await listSearch.fill(forumTitle)
      const forumRow = page.locator('.chat-row').filter({ hasText: forumTitle }).first()
      const listed = await waitFor(() => forumRow.isVisible(), 60_000)
      check('the forum is in the chat list', listed)
      if (listed) {
        await forumRow.click()
        await listSearch.fill('').catch(() => undefined)
        check(
          'the forum opens to its topic list, not its messages',
          (await waitFor(async () => (await topicRow(topicName).count()) === 1, 30_000)) && (await composer.count()) === 0,
        )
        check('the list has the General topic', (await topicRow('General').count()) === 1)
        await shot('50-topics.png')
        const fromB = `b-topic-${nonce}`
        await helperRun('peer-do', 'forum-send', fromB)
        check(
          "B's message in the topic moves into the topic's row",
          await waitFor(async () => ((await topicRow(topicName).textContent()) ?? '').includes(fromB), 30_000),
        )
        await topicRow(topicName).click()
        check(
          'the topic opens as its own thread, named in the header',
          (await waitFor(async () => (await openTitle()).includes(topicName), 15_000)) &&
            (await waitFor(() => composer.isVisible(), 15_000)),
        )
        check("B's message shows in the topic", await waitFor(() => bubble(fromB).isVisible(), 30_000))
        const fromA = `a-topic-${nonce}`
        await send(fromA)
        const read = await helperRun('peer-do', 'forum-has', fromA).catch(error => String(error?.message ?? error))
        const has = /^peer-do: forum-has topic=(\w+) general=(\w+)$/m.exec(read)
        check(
          "A's message goes into the topic, not General",
          has !== null && has[1] === 'true' && has[2] === 'false',
          has === null ? redact(read.trim().split('\n').pop() ?? '') : `topic=${has[1]} general=${has[2]}`,
        )
        const live = `b-topic-live-${nonce}`
        await helperRun('peer-do', 'forum-send', live)
        check('a new message in the open topic shows there live', await waitFor(() => bubble(live).isVisible(), 30_000))
        await shot('51-topic.png')
        await page.getByRole('button', { name: 'Back', exact: true }).click()
        check(
          'Back from the topic goes to the topic list',
          await waitFor(async () => (await topicRow(topicName).count()) === 1, 10_000),
        )
        await page.getByRole('button', { name: 'Back', exact: true }).click()
        check(
          'Back from the topic list leaves the forum',
          await waitFor(async () => (await page.locator('.tg-topic-list').count()) === 0, 10_000),
        )
      }
    }
    await openPeer()
  }

  if (runs('comments')) {
    // A channel post's comments (web/src/topics.ts, topicsView.ts;
    // crates/telegram's threads.rs): a new post in a channel with a
    // discussion group says "Leave a comment"; that opens its comments, the
    // post on top; A's comment goes under the post in Telegram, Back returns
    // to the channel at the post, and its bar counts the comment. The
    // channel "crm-chat test channel", its discussion group and A's
    // subscription are made once (`peer-do comments-fixture`) and kept;
    // each run adds a post.
    const fixture = await helperRun('peer-do', 'comments-fixture').catch(error => String(error?.message ?? error))
    const made =
      /^peer-do: comments-fixture channel=(\S+) group=(\S+) owner=(a|b) created=(\w+) linked=(\w+) a-member=(\w+) title=(.*)$/m.exec(
        fixture,
      )
    const subscribed = made !== null && made[6] === 'true'
    check(
      'the test channel has a discussion group, and A is subscribed',
      subscribed,
      made === null ? redact(fixture.trim().split('\n').pop() ?? '') : subscribed ? '' : 'A is not in the channel',
    )
    if (made !== null && subscribed) {
      const [, , , owner, created, linked, , channelTitle] = made
      note(
        `the test channel is ${owner === 'a' ? "A's" : "B's"}${created === 'true' ? ', created on this run' : ''}${linked === 'true' ? ', its discussion group linked on this run' : ''}`,
      )
      const marker = `post-${nonce}`
      const posted = await helperRun('peer-do', 'comments-post', marker).catch(error => String(error?.message ?? error))
      const postId = /^peer-do: comments-post id=(\S+)$/m.exec(posted)?.[1] ?? ''
      check('the channel has a new post', postId !== '', postId === '' ? redact(posted.trim().split('\n').pop() ?? '') : '')
      await showList()
      const listSearch = page.getByRole('searchbox', { name: 'Search chats' })
      await listSearch.fill(channelTitle)
      const channelRow = page.locator('.chat-row').filter({ hasText: channelTitle }).first()
      const listed = await waitFor(() => channelRow.isVisible(), 60_000)
      check('the channel is in the chat list', listed)
      if (listed && postId !== '') {
        await channelRow.click()
        await listSearch.fill('').catch(() => undefined)
        const post = messageById(postId)
        check('the post shows', await waitFor(() => post.isVisible(), 30_000))
        const leave = post.getByRole('button', { name: 'Leave a comment', exact: true })
        check('under the post: "Leave a comment"', await waitFor(async () => (await leave.count()) === 1, 15_000))
        await shot('52-post.png')
        await leave.click()
        // The header's text starts with the avatar's letter.
        const titled = await waitFor(async () => (await openTitle()).includes('Comments'), 30_000)
        const postShown = await waitFor(async () => (await bubble(marker).count()) > 0, 30_000)
        check(
          'it opens the comments, the post on top',
          titled && postShown,
          titled && postShown ? '' : `header "${redact(await openTitle())}", post ${postShown ? 'shown' : 'not shown'}`,
        )
        const comment = `a-comment-${nonce}`
        await send(comment)
        const read = await helperRun('peer-do', 'comments-has', postId, comment).catch(error =>
          String(error?.message ?? error),
        )
        const has = /^peer-do: comments-has found=(\w+) count=(\d+)$/m.exec(read)
        check(
          "A's comment is under the post in Telegram",
          has !== null && has[1] === 'true',
          has === null ? redact(read.trim().split('\n').pop() ?? '') : `count=${has[2]}`,
        )
        await shot('53-comments.png')
        await page.getByRole('button', { name: 'Back', exact: true }).click()
        check(
          'Back returns to the channel at the post',
          (await waitFor(async () => (await openTitle()).includes(channelTitle), 15_000)) && (await shownJumped(postId)),
        )
        check(
          'the post counts the comment',
          await waitFor(
            async () => (await post.getByRole('button', { name: '1 comment', exact: true }).count()) === 1,
            60_000,
          ),
        )
      }
    }
    await openPeer()
  }

  if (runs('zoom')) {
    // Photo zoom in the viewer (web/src/viewerZoom.ts, on its stage): a
    // pinch, Ctrl and the wheel, and a double tap or click zoom the photo,
    // never the page; once the viewer closes the chat is as it was.
    await toNewest()
    const photoFile = join(work, 'zoom.jpg')
    await ff('-f', 'lavfi', '-i', 'testsrc=size=1600x1200', '-frames:v', '1', photoFile)
    const sent = await mediaFromB('[aria-label="Open photo"]', 'photo', photoFile)
    check("B's photo shows", sent.key !== '')
    if (sent.key !== '') {
      // Where the chat and its composer sit, and the page's own zoom.
      const layout = () =>
        page.evaluate(() => {
          const box = selector => {
            const el = document.querySelector(selector)
            if (el === null) return null
            const r = el.getBoundingClientRect()
            return { x: Math.round(r.x), width: Math.round(r.width) }
          }
          return {
            scale: globalThis.visualViewport?.scale ?? 1,
            width: innerWidth,
            chat: box('.tg-open-chat'),
            composer: box('.tg-composer-field'),
          }
        })
      const before = await layout()
      await rowByKey(sent.key).locator('[aria-label="Open photo"]').click()
      const photo = mediaViewer.locator('img.tg-viewer-media')
      const stage = mediaViewer.locator('.tg-viewer-stage')
      const loaded = await waitFor(
        () => photo.evaluate(img => img.complete && img.naturalWidth >= 800, undefined, { timeout: 2_000 }),
        60_000,
      )
      check('the photo opens in the viewer', loaded)
      if (loaded) {
        // The stage's zoom (its inline transform), the photo's width on
        // screen, and the page's own zoom.
        const zoomState = () =>
          stage.evaluate(
            el => {
              const scale = /scale\(([\d.]+)\)/.exec(el.style.transform)
              return {
                scale: scale === null ? 1 : Number(scale[1]),
                width: el.querySelector('img')?.getBoundingClientRect().width ?? 0,
                page: globalThis.visualViewport?.scale ?? 1,
              }
            },
            undefined,
            { timeout: 2_000 },
          )
        const zoomed = async () => (await zoomState()).scale > 1.2
        const said = z => `scale ${z.scale.toFixed(2)}, photo ${Math.round(z.width)} px wide, page zoom ${z.page}`
        const box = await photo.boundingBox()
        const cx = box.x + box.width / 2
        const cy = box.y + box.height / 2
        const flat = await zoomState()

        if (typeof page.pinch === 'function') {
          // Two fingers spread over the photo; the page is looked at while
          // they are still down.
          let during
          const apart = Math.min(260, box.width * 0.8)
          await page.pinch(cx, cy, apart / 3.5, apart, {
            hold: async () => {
              during = await zoomState().catch(() => undefined)
            },
          })
          await delay(400)
          const pinched = await zoomState()
          check(
            'a pinch zooms the photo',
            pinched.scale > 1.5 && pinched.width > flat.width * 1.5,
            `before ${said(flat)}; pinched ${said(pinched)}`,
          )
          check(
            'the pinch does not zoom the page (visualViewport.scale stays 1)',
            during?.page === 1 && pinched.page === 1,
            `while pinching ${during === undefined ? 'unknown' : said(during)}`,
          )
          await shot('26-zoom-pinched.png')
        } else {
          note('skip the pinch: this shell has no touch input')
        }

        // A double tap on a phone, a double click elsewhere: in, and out.
        const verb = page.touch ? 'tap' : 'click'
        const doubleTap = async () => {
          if (page.touch) {
            const finger = await page.pointer('touch')
            try {
              await finger.down(cx, cy)
              await finger.up()
              await finger.down(cx, cy)
              await finger.up()
            } finally {
              await finger.close()
            }
          } else {
            await page.dblclickAt(cx, cy)
          }
        }
        const toggled = async want => {
          await doubleTap()
          const ok = await waitFor(async () => (await zoomed()) === want, 3_000)
          // Its 0.2 s ease, and well past a double tap's 300 ms.
          await delay(450)
          return ok
        }
        if (await zoomed()) {
          check(`a double ${verb} on the zoomed photo zooms it back out`, await toggled(false), said(await zoomState()))
        }
        check(`a double ${verb} zooms the photo in`, await toggled(true), said(await zoomState()))
        await shot('27-zoom-double.png')
        check(`another double ${verb} zooms it back out`, await toggled(false), said(await zoomState()))

        if (!page.touch) {
          // Ctrl and the wheel, as a trackpad's pinch comes. The page notes
          // the wheel events it gets, to tell what the automation could not
          // send from what the app did not do.
          const wheelsSeen = () =>
            page.evaluate(() => {
              if (globalThis.__crmWheels === undefined) {
                globalThis.__crmWheels = []
                addEventListener('wheel', event => globalThis.__crmWheels.push(event.ctrlKey), {
                  capture: true,
                  passive: true,
                })
              }
              return globalThis.__crmWheels.splice(0)
            })
          await wheelsSeen()
          let refused = ''
          const turn = async (deltaY, ctrl) => {
            for (let notch = 0; notch < 3; notch += 1) {
              await page.wheelAt(cx, cy, deltaY, { ctrl }).catch(error => {
                refused = String(error?.message ?? error).slice(0, 200)
              })
              await delay(150)
            }
          }
          // A plain wheel first: it does not zoom, but says whether wheel
          // events reach the page at all.
          await turn(40, false)
          const plain = await wheelsSeen()
          await turn(-100, true)
          const wheels = await wheelsSeen()
          const wheeled = await zoomState()
          const withCtrl = wheels.filter(Boolean).length
          const heard = `the page got ${plain.length} plain wheel events, then ${wheels.length} with Ctrl held (${withCtrl} with ctrlKey)`
          if (wheeled.scale > 1.2 || withCtrl > 0 || (plain.length > 0 && wheels.length === 0 && refused === '')) {
            // Ctrl and the wheel reached the page, or only they did not.
            check('Ctrl and the wheel zoom the photo', wheeled.scale > 1.2, `${said(wheeled)}; ${heard}`)
            check('Ctrl and the wheel do not zoom the page', wheeled.page === 1, said(wheeled))
            await shot('28-zoom-wheel.png')
            await turn(100, true)
            check('Ctrl and the wheel the other way zoom it back out', !(await zoomed()), said(await zoomState()))
          } else {
            note(`Ctrl+wheel: the automation could not send it (${refused || heard}); a wheel event from the page instead`)
            await photo.evaluate(
              (img, [x, y]) => {
                for (let notch = 0; notch < 3; notch += 1) {
                  img.dispatchEvent(
                    new WheelEvent('wheel', { deltaY: -100, ctrlKey: true, clientX: x, clientY: y, bubbles: true, cancelable: true }),
                  )
                }
              },
              [cx, cy],
            )
            const synthetic = await zoomState()
            check('a Ctrl+wheel event (sent from the page) zooms the photo', synthetic.scale > 1.2, said(synthetic))
          }
          if (await zoomed()) {
            await toggled(false)
          }
        }
      }

      // The viewer closed: the page at its own size, the chat as before.
      const closed = await closeViewer()
      await delay(500)
      const after = await layout()
      const same = (a, b) =>
        a === null || b === null ? a === b : Math.abs(a.x - b.x) <= 1 && Math.abs(a.width - b.width) <= 1
      check(
        'after the viewer closes the page is not zoomed (visualViewport.scale is 1)',
        closed && after.scale === 1,
        `scale ${after.scale}`,
      )
      check(
        'the chat keeps its layout: the same width, the composer in place',
        after.width === before.width &&
          same(before.chat, after.chat) &&
          same(before.composer, after.composer) &&
          (await composer.isVisible()),
        `before ${JSON.stringify(before)}; after ${JSON.stringify(after)}`,
      )
      if (after.width < 768 && after.chat !== null) {
        check(
          'on a phone the chat still fills the screen',
          after.chat.x === 0 && after.chat.width === after.width,
          JSON.stringify(after.chat),
        )
      }
      await shot('29-zoom-closed.png')
    }
    await closeViewer()
  }

  if (runs('chatactions')) {
    // The open chat's header and its menu's Auto-delete (main.ts,
    // shellView.ts; crates/telegram/src/chats.rs). Delete chat and Log out
    // are left alone: the test accounts are shared.
    await toNewest()

    // No network's client here calls: nothing offers to.
    check('Nothing offers a call', (await page.getByRole('button', { name: 'Call', exact: true }).count()) === 0)

    // Auto-delete: 1 day, as B sees it too (a private chat shares its
    // timer), then Off again; Off is put back even when a step fails.
    const chatMenuButton = page.getByRole('button', { name: 'Chat menu', exact: true })
    const chatMenu = page.getByRole('menu', { name: 'Chat menu', exact: true })
    const autoDelete = chatMenu.getByRole('button', { name: 'Auto-delete', exact: true })
    const timers = page.getByRole('menu', { name: 'Auto-delete menu', exact: true })
    const timer = label => timers.getByRole('menuitemradio', { name: label, exact: true })
    // The chat menu, open; resolves to the timer its Auto-delete shows.
    const shownTimer = async () => {
      if (!(await chatMenu.isVisible())) {
        await chatMenuButton.click()
      }
      await chatMenu.waitFor({ timeout: 5_000 })
      return ((await autoDelete.textContent()) ?? '').replace(/^\s*Auto-delete\s*/, '').trim()
    }
    const closeMenu = async () => {
      if (await chatMenu.isVisible()) {
        await chatMenuButton.click().catch(() => undefined)
      }
      await waitFor(async () => (await chatMenu.count()) === 0, 5_000)
    }
    const choose = async label => {
      await shownTimer()
      if (!(await timers.isVisible())) {
        await autoDelete.click()
      }
      await timers.waitFor({ timeout: 5_000 })
      await timer(label).click()
      return waitFor(async () => (await chatMenu.count()) === 0, 5_000)
    }
    // B's timer for the chat once B's TDLib is up to date, waiting up to
    // 60 s for it to be `seconds`: "86400", "0", or "?" when unknown.
    const timerForB = async seconds => {
      const out = await helperRun('peer-do', 'auto-delete', String(seconds), '60').catch(error => {
        note(`peer-do auto-delete: ${error.message}`)
        return ''
      })
      return out.match(/^peer-do: auto-delete seconds=(\S+)$/m)?.[1] ?? '?'
    }
    let restored = false
    try {
      const found = await shownTimer()
      if (found !== 'Off') {
        note(`the chat had a ${found} auto-delete timer (a run that stopped half way?): turning it off first`)
        await choose('Off')
        await timerForB(0)
      }
      await closeMenu()

      // A refusal shows as a notice and puts the old timer back.
      const noticeNow = async () =>
        (await page.locator('button[role=status]').count()) > 0
          ? `notice: ${await page.locator('button[role=status]').first().textContent({ timeout: 1_000 }).catch(() => '')}`
          : 'no notice'
      check('choosing 1 day closes the menu', await choose('1 day'))
      const dayShown = await shownTimer()
      check('the chat menu shows the 1 day timer at once', dayShown === '1 day', `${dayShown}; ${await noticeNow()}`)
      await closeMenu()
      const day = await timerForB(86_400)
      check(
        "Telegram has it: B's side of the chat has an 86400 s timer",
        day === '86400',
        `seconds=${day}; ${await noticeNow()}`,
      )
      // After Telegram's word (a refusal would put the old timer back).
      await shownTimer()
      await autoDelete.click()
      await timers.waitFor({ timeout: 5_000 })
      const marked = await timers
        .getByRole('menuitemradio')
        .evaluateAll(items =>
          items.filter(item => item.getAttribute('aria-checked') === 'true').map(item => item.textContent.trim()),
        )
      check('the Auto-delete menu marks 1 day, and only it', marked.length === 1 && marked[0] === '1 day', marked.join(', '))
      await shot('31-auto-delete-1-day.png')

      check('choosing Off closes the menu', await choose('Off'))
      check('the chat menu shows Off', (await shownTimer()) === 'Off')
      await closeMenu()
      const off = await timerForB(0)
      restored = off === '0'
      check("B's side of the chat has no timer once it is Off", restored, `seconds=${off}`)
    } finally {
      await closeMenu().catch(() => undefined)
      if (!restored) {
        note('restoring: no auto-delete timer on the chat with B')
        await helperRun('peer-do', 'a-restore').catch(error => note(`restore: ${error.message}`))
      }
    }
  }

  if (runs('playerseek')) {
    // The player bar's Seek, a slider along its bottom (web/src/player.ts):
    // dragged (a finger on a phone, the mouse elsewhere) it moves the voice
    // message playing while it is still held, and the bar's "Voice message
    // · 0:12 / 0:30" follows. B sends a 30 s voice message.
    await toNewest()
    const seconds = 30
    const voiceFile = join(work, 'seek-voice.ogg')
    await ff('-f', 'lavfi', '-i', 'sine=frequency=350', '-t', String(seconds), '-c:a', 'libopus', '-b:a', '32k', voiceFile)
    const sent = await mediaFromB('.tg-listen-voice', 'voice', voiceFile, '-', String(seconds))
    check(`B's ${seconds} s voice message shows`, sent.key !== '')
    if (sent.key !== '') {
      const voice = rowByKey(sent.key).locator('.tg-listen-voice')
      const bar = page.getByRole('region', { name: 'Player' })
      const seek = bar.getByRole('slider', { name: 'Seek', exact: true })
      // Where the voice message is, as the page has it from its player.
      const time = async () => Number(await attrOf(voice, 'data-time'))
      // The bar's time line, in seconds: { at, of, text }.
      const barTime = async () => {
        const text = (await bar.textContent({ timeout: 2_000 }).catch(() => '')) ?? ''
        const found = /Voice message · (\d+):(\d{2}) \/ (\d+):(\d{2})/.exec(text)
        return found === null
          ? undefined
          : {
              at: Number(found[1]) * 60 + Number(found[2]),
              of: Number(found[3]) * 60 + Number(found[4]),
              text: found[0],
            }
      }
      await voice.getByRole('button', { name: 'Play voice message', exact: true }).click()
      const plays = await waitFor(
        async () => (await attrOf(voice, 'data-playing')) === 'true' && (await time()) > 0.5,
        30_000,
      )
      const hasSeek = (await seek.count()) === 1
      check(
        'the voice message plays, and the player bar has a Seek slider',
        plays && hasSeek,
        `at ${await time()} s; ${(await barTime())?.text ?? 'no time in the bar'}; Seek ${hasSeek ? 'there' : 'missing'}`,
      )
      if (plays && hasSeek) {
        const length = (await barTime())?.of || seconds
        const box = await seek.boundingBox()
        // The handle is 12 px wide; its middle travels the bar less that.
        const half = 6
        const xAt = fraction => box.x + half + (box.width - 2 * half) * fraction
        const y = box.y + box.height / 2
        const near = (fraction, t, slack = 1.5) => Math.abs(t - fraction * length) <= slack
        const samples = []
        const reaches = fraction =>
          waitFor(async () => {
            const t = await time()
            samples.push(t.toFixed(1))
            return near(fraction, t)
          }, 6_000)
        const shown = []
        // The bar's time at `fraction` of the voice message, near enough.
        const barAt = async fraction => {
          const said = await barTime()
          shown.push(said?.text ?? 'no time')
          return said !== undefined && near(fraction, said.at, 2)
        }
        const start = await time()
        const pointer = await page.pointer(page.touch ? 'touch' : 'mouse')
        let middle = false
        let far = false
        let stays = false
        let barFollows = false
        try {
          await pointer.down(xAt(Math.min(1, start / length)), y)
          await pointer.move(xAt(0.4), y, 10)
          middle = await reaches(0.4)
          const barMiddle = await barAt(0.4)
          await pointer.move(xAt(0.75), y, 10)
          far = await reaches(0.75)
          const barFar = await barAt(0.75)
          barFollows = barMiddle && barFar
          // Still held a moment: it plays on from there as the player
          // reports it, rather than going back to where it was.
          await delay(1_500)
          const later = await time()
          samples.push(later.toFixed(1))
          stays = later >= 0.75 * length - 1 && later <= 0.75 * length + 4
          await shot('32-player-seek-held.png')
        } finally {
          await pointer.up().catch(() => undefined)
          await pointer.close()
        }
        const released = await time()
        check(
          "dragging the player bar's Seek moves the voice message while it is still held",
          middle && far && stays,
          `from ${start.toFixed(1)} of ${length} s, held at 40 % then 75 %: ${samples.slice(-12).join(', ')}`,
        )
        check("the player bar's time follows the drag", barFollows, shown.join('; '))
        check(
          'let go, it plays on from there',
          released >= 0.6 * length && (await waitFor(async () => (await time()) > released + 0.5, 10_000)),
          `let go at ${released.toFixed(1)} s; now at ${await time()} s`,
        )
      }
    }
    await closePlayer()
  }

  if (runs('showinchat')) {
    // "Show in chat", as Telegram's: on a row of the open chat's profile
    // (Files, Voice, Links) and in the media viewer (opened in the chat or
    // from the profile's Media tab), it closes what covers the chat and
    // jumps to the message, highlighted. B sends a document, a voice
    // message, a link and a photo, then one tall message, so at the newest
    // they are out of view and each jump has to scroll there.
    await toNewest()
    const docName = `showinchat-${nonce}.txt`
    const docFile = join(work, docName)
    await writeFile(docFile, `crm-chat show in chat ${nonce}\n`)
    const voiceFile = join(work, 'showinchat-voice.ogg')
    await ff('-f', 'lavfi', '-i', 'sine=frequency=380', '-t', '3', '-c:a', 'libopus', '-b:a', '32k', voiceFile)
    const photoFile = join(work, 'showinchat.jpg')
    await ff('-f', 'lavfi', '-i', `color=c=0x${(0x306090 + (Date.now() % 200)).toString(16)}:s=800x600`, '-frames:v', '1', photoFile)
    const link = `https://telegram.org/blog?show=${nonce}`
    const linkText = `show ${link}`
    const doc = await mediaFromB(`[aria-label$="${docName}"]`, 'document', docFile)
    const voice = await mediaFromB('.tg-listen-voice', 'voice', voiceFile, '-', '3')
    await helperRun('peer-send', 'text', linkText)
    const linked = await waitFor(async () => (await bubble(linkText).count()) > 0, 30_000)
    const photo = await mediaFromB('[aria-label="Open photo"]', 'photo', photoFile)
    const ids = {
      document: await idInRow(doc.key),
      voice: await idInRow(voice.key),
      link: linked ? await bubble(linkText).getAttribute('data-message-id', { timeout: 5_000 }).catch(() => null) : null,
      photo: await idInRow(photo.key),
    }
    check(
      "B's document, voice message, link and photo show",
      Object.values(ids).every(id => id !== null),
      Object.entries(ids)
        .filter(([, id]) => id === null)
        .map(([what]) => `no ${what}`)
        .join(', '),
    )
    const viewerShowIn = mediaViewer.getByRole('button', { name: 'Show in chat', exact: true })

    // The viewer opened from the chat.
    if (ids.photo !== null) {
      await rowByKey(photo.key).locator('[aria-label="Open photo"]').click()
      const opened = await waitFor(() => mediaViewer.isVisible(), 15_000)
      const offered = opened && (await waitFor(async () => (await viewerShowIn.count()) === 1, 5_000))
      if (offered) await viewerShowIn.click()
      check(
        "the viewer's Show in chat closes it and shows the photo's message, highlighted",
        offered &&
          (await waitFor(async () => (await mediaViewer.count()) === 0, 5_000)) &&
          (await shownJumped(ids.photo)),
        opened ? (offered ? '' : 'no Show in chat in the viewer') : 'the viewer did not open',
      )
      await shot('33-show-in-chat-viewer.png')
      await closeViewer()
    }

    await toNewest()
    if (!(await tallFromB('showinchat'))) {
      note("B's tall message did not show: the jumps may not need to scroll")
    }
    const profile = page.getByRole('complementary', { name: 'Profile' })
    const tab = name => profile.getByRole('tab', { name, exact: true })
    const panel = profile.getByRole('tabpanel')
    const closeProfile = async () => {
      if ((await profile.count()) > 0) {
        await profile.getByRole('button', { name: 'Close profile' }).click().catch(() => undefined)
      }
    }
    // The open chat's profile on tab `name`, once `row` lists there (a tab
    // shows once Telegram counted something in it; another tap loads it
    // again, as Telegram's search may lag a fresh message).
    const profileTab = async (name, row) => {
      await page.getByRole('button', { name: 'Chat info' }).click()
      if (!(await waitFor(() => profile.isVisible(), 10_000))) return false
      if (!(await waitFor(async () => (await tab(name).count()) > 0, 30_000))) return false
      for (let tries = 0; tries < 3; tries += 1) {
        await tab(name).click()
        if (await waitFor(async () => (await row().count()) > 0, 15_000)) return true
      }
      return false
    }
    // Whether message `id` is out of the thread's view (or not rendered).
    const outOfView = async id => !(await inView(messageById(id)))
    // A row's Show in chat on profile tab `name`: the profile closes and
    // the chat shows the message, highlighted.
    const showFromTab = async (name, what, row, id, file) => {
      const label = `the ${name} tab's Show in chat closes the profile and jumps to the ${what}, highlighted`
      if (id === null) {
        check(label, false, `the ${what} did not show in the chat`)
        return
      }
      await toNewest()
      const before = await outOfView(id)
      const listed = await profileTab(name, row)
      if (listed) {
        await row().first().getByRole('button', { name: 'Show in chat', exact: true }).click()
      }
      const closed = listed && (await waitFor(async () => (await profile.count()) === 0, 10_000))
      check(
        label,
        closed && (await shownJumped(id)),
        `${listed ? '' : `not listed in ${name}; `}${listed && !closed ? 'the profile stayed open; ' : ''}out of view before: ${before}`,
      )
      await shot(file)
      await closeProfile()
    }
    await showFromTab(
      'Files',
      'document',
      () => panel.locator('div:has(> .tg-shared-row)').filter({ hasText: docName }),
      ids.document,
      '34-show-in-chat-files.png',
    )
    // The tab lists newest first: B's voice message here is its newest.
    await showFromTab(
      'Voice',
      'voice message',
      () => panel.locator('div:has(> .tg-shared-row .tg-listen-voice)'),
      ids.voice,
      '35-show-in-chat-voice.png',
    )
    await showFromTab(
      'Links',
      "link's message",
      () => panel.locator('div:has(> .tg-shared-link)').filter({ hasText: link }),
      ids.link,
      '36-show-in-chat-links.png',
    )

    // The viewer opened from the profile's Media tab (B's photo is its
    // newest): Show in chat closes both.
    if (ids.photo !== null) {
      await toNewest()
      const before = await outOfView(ids.photo)
      const cells = () => profile.locator('.tg-shared-cell')
      const listed = await profileTab('Media', cells)
      if (listed) await cells().first().click()
      const opened = listed && (await waitFor(() => mediaViewer.isVisible(), 15_000))
      if (opened) await viewerShowIn.click()
      const closed =
        opened && (await waitFor(async () => (await mediaViewer.count()) === 0 && (await profile.count()) === 0, 10_000))
      check(
        "from the profile's Media tab, the viewer's Show in chat closes both and jumps to the photo, highlighted",
        closed && (await shownJumped(ids.photo)),
        `${listed ? '' : 'nothing in Media; '}${listed && !opened ? 'the viewer did not open; ' : ''}${opened && !closed ? 'the viewer or the profile stayed open; ' : ''}out of view before: ${before}`,
      )
      await shot('37-show-in-chat-media.png')
      await closeViewer()
      await closeProfile()
    }
    await toNewest()
  }

  if (runs('forwardnav')) {
    // "Forwarded from" is a button to the original message (threadView.ts;
    // crates/telegram/src/origin.rs): a public channel's post B forwards
    // opens that channel at the post, read-only; a copy A saved to Saved
    // Messages opens the chat with B at the message it came from; a forward
    // from someone who hides their account in forwards (B does) says so.
    await toNewest()
    const header = message => message.locator('.tg-forwarded')
    // Whether a header's title is `want` (its emoji show as images, which
    // have no text there).
    const titled = (title, want) => title.includes(want.replace(/[\p{Extended_Pictographic}\u{FE0F}]/gu, '').replace(/\s+/g, ' ').trim())

    // A public channel's post, from a while back.
    const post = await rowFromB('.tg-forwarded', 'peer-do', 'forward-post', CHANNELS).catch(error => ({
      key: '',
      out: String(error?.message ?? error),
    }))
    const posted = /^peer-do: forward-post message=(\S+) a-member=(\w+) title=(.*)$/m.exec(post.out)
    check(
      'B forwarded a public channel post here',
      post.key !== '' && posted !== null,
      posted === null ? redact(post.out.trim().split('\n').pop() ?? '') : '',
    )
    if (post.key !== '' && posted !== null) {
      const [, postId, member, channelTitle] = posted
      const fromChannel = header(rowByKey(post.key).locator('.tg-message').last())
      const label = (await attrOf(fromChannel, 'aria-label')) ?? ''
      check(
        'its "Forwarded from" is a button: Go to the original message from …',
        label.startsWith('Go to the original message from ') && label.length > 'Go to the original message from '.length,
      )
      await fromChannel.click()
      const opened = await waitFor(async () => titled(await openTitle(), channelTitle), 30_000)
      const jumped = opened && (await shownJumped(postId))
      check(
        'it opens the channel at the post, highlighted',
        jumped,
        opened ? (jumped ? '' : 'the channel opened, not at the post') : 'the channel did not open',
      )
      // One A has not joined has Join channel there instead (join.ts).
      const bottom =
        member === 'true'
          ? (await page.getByText('Only admins can write here', { exact: true }).count()) > 0
          : await waitFor(
              async () => (await page.getByRole('button', { name: 'Join channel', exact: true }).count()) === 1,
              15_000,
            )
      check(
        member === 'true'
          ? 'the channel opens read-only: "Only admins can write here", no message field'
          : 'the channel, not joined, opens with Join channel in place of "Only admins can write here", no message field',
        opened && (await composer.count()) === 0 && bottom,
      )
      await shot('38-forward-channel.png')
    }
    await openPeer()

    // A's copy in Saved Messages of B's message, which is far back in the
    // chat with B by then.
    const savedText = `b-fwdnav-${nonce}`
    await helperRun('peer-send', 'text', savedText)
    await bubble(savedText).waitFor({ timeout: 30_000 })
    if (!(await tallFromB('forwardnav'))) {
      note("B's tall message did not show: the jump may not need to scroll")
    }
    const saving = await helperRun('peer-do', 'a-save', savedText).catch(error => String(error?.message ?? error))
    const savedId = /^peer-do: a-save (\S+)$/m.exec(saving)?.[1] ?? ''
    await (await listMenu()).getByRole('button', { name: 'Saved messages' }).click()
    const copy = bubble(savedText)
    const inSaved = savedId !== '' && (await waitFor(async () => (await header(copy).count()) === 1, 30_000))
    check(
      "A's copy of B's message shows in Saved Messages, with its Forwarded from",
      inSaved,
      savedId === '' ? redact(saving.trim().split('\n').pop() ?? '') : '',
    )
    if (inSaved) {
      await header(copy).click()
      // What the tap said, when it says something instead of opening.
      const said = await page
        .locator('button[role=status]')
        .first()
        .textContent({ timeout: 3_000 })
        .catch(() => '')
      // When B hides their account in forwards, Telegram keeps no source
      // on A's copy either (its Saved Messages topic is "Author hidden"),
      // and Telegram's apps say so instead of opening anything.
      const hidden = said === 'The account was hidden by the user'
      const opened =
        !hidden && (await waitFor(async () => titled(await openTitle(), peerTitle) && (await composer.isVisible()), 30_000))
      if (!opened && !hidden) {
        note(`forwardnav: the tap on the copy's Forwarded from said "${said ?? ''}"; ${await header(copy).getAttribute('aria-label').catch(() => 'no label')}`)
      }
      const jumped = opened && (await shownJumped(savedId))
      check(
        "the copy's Forwarded from opens the chat with B at the message, highlighted, or says B's account is hidden",
        jumped || hidden,
        hidden
          ? 'B hides their account in forwards: "The account was hidden by the user"'
          : opened
            ? jumped
              ? ''
              : 'the chat with B opened, not at the message'
            : 'the chat with B did not open',
      )
      await shot('39-forward-saved.png')
    }
    await openPeer()

    // A forwards B's message back into the chat with B. B hides their
    // account in forwards (the copies show "Author hidden"): its Forwarded
    // from says so. Were B's forwards not hidden, it would open B's chat.
    await toNewest()
    const forwarding = await helperRun('peer-do', 'a-forward', savedText).catch(error => String(error?.message ?? error))
    const forwarded = /^peer-do: a-forward id=(\S+) origin=(\w+)$/m.exec(forwarding)
    const mine = messageById(forwarded?.[1] ?? 'none')
    const shows = forwarded !== null && (await waitFor(async () => (await header(mine).count()) === 1, 30_000))
    check(
      "A's forward of B's message shows here, with its Forwarded from",
      shows,
      forwarded === null ? redact(forwarding.trim().split('\n').pop() ?? '') : `origin ${forwarded[2]}`,
    )
    if (shows) {
      await header(mine).click()
      if (forwarded[2] === 'Hidden') {
        const notice = page.locator('button[role=status]').filter({ hasText: 'The account was hidden by the user' })
        check(
          'a forward from an account hidden in forwards says "The account was hidden by the user"',
          await waitFor(async () => (await notice.count()) > 0, 15_000),
        )
        check(
          'and the chat with B stays open',
          titled(await openTitle(), peerTitle) && (await composer.isVisible()),
        )
        await shot('40-forward-hidden.png')
        await notice.click().catch(() => undefined)
      } else {
        note(`B's forwards are not hidden (origin ${forwarded[2]}): the hidden-account notice is not reachable`)
        check(
          "a forward from B, not hidden, opens the chat with B",
          await waitFor(async () => titled(await openTitle(), peerTitle) && (await composer.isVisible()), 15_000),
        )
      }
    }
    await toNewest()
  }

  if (runs('buildline')) {
    // The list's menu ends with which build this is: "crm-chat <version> ·
    // <commit> · <date>" (vite.config.ts, flake.nix), labelled Build; the
    // "More" item and its "About this build" are gone.
    const menu = await listMenu()
    const build = menu.getByLabel('Build', { exact: true })
    const line = (await build.count()) === 1 ? ((await build.textContent()) ?? '').replace(/\s+/g, ' ').trim() : ''
    const last = await menu.evaluate(el => el.lastElementChild?.getAttribute('aria-label') ?? '')
    check(
      'the menu ends with a line labelled Build',
      (await build.count()) === 1 && last === 'Build' && (await build.isVisible()),
      `the last line is labelled "${last}"`,
    )
    check('the Build line reads "crm-chat …"', /^crm-chat \S/.test(line), line)
    note(`build line: ${/^crm-chat \S+ · \S+ · \d{4}-\d{2}-\d{2}$/.test(line) ? 'version · commit · date' : 'not version · commit · date'}`)
    const leftovers =
      (await menu.getByText('About this build').count()) +
      (await page.getByText('About this build').count()) +
      (await menu.getByText('More', { exact: true }).count()) +
      (await menu.getByLabel('More', { exact: true }).count()) +
      (await menu.getByRole('button', { name: 'More', exact: true }).count()) +
      (await menu.getByRole('menuitem', { name: 'More', exact: true }).count())
    check('the menu has nothing called "More" or "About this build"', leftovers === 0, `${leftovers} found`)
    await shot('41-menu-build.png')
    // The menu's button closes it again; Escape if that missed.
    await menuButton.click({ timeout: 5_000 }).catch(() => undefined)
    if (!(await waitFor(async () => (await menu.count()) === 0, 3_000))) {
      await page.press('Escape').catch(() => undefined)
    }
    await openPeer()
  }

  // What the client keeps of each chat's history download (backfill.rs's
  // `backfill/<chat>.json`, read from the shell's files): null where they
  // cannot be read (run-as refused, as on Waydroid); otherwise a digest that
  // changes whenever one is written, the chats recorded, the messages they
  // count, and the records.
  const backfillState = async () => {
    const records = await page.backfillRecords().catch(error => {
      note(`backfill records: ${error.message}`)
      return null
    })
    if (records === null) return null
    const walks = records
      .map(record => {
        try {
          return JSON.parse(record.text)
        } catch {
          return null
        }
      })
      .filter(walk => walk !== null)
    return {
      digest: records
        .map(record => `${record.name}=${record.text}`)
        .sort()
        .join('|'),
      chats: records.length,
      messages: walks.reduce((sum, walk) => sum + (Number(walk.count) || 0), 0),
      walks,
    }
  }
  const seconds = ms => `${(ms / 1000).toFixed(1)} s`

  if (runs('firstmessage')) {
    // "Go to first message" (the open chat's menu, and the thread's own
    // round button once scrolled up; shellView.ts, threadView.ts, main.ts,
    // crates/telegram/src/backfill.rs): the client pages the chat's history
    // back to its start, with a popup once that takes 400 ms ("Loading
    // messages… N of about M", a bar, Cancel); then the thread shows the
    // chat's first message at the top, highlighted, and pages forward as it
    // scrolls. A second time the history is on this device: at once, no
    // popup. Paging reads nothing: B's message from before stays unread for
    // B. Ghost mode is on meanwhile, as the open chat would read it
    // otherwise. The helper pages A's history itself (`peer-do first-id`) to
    // know which message is the first.
    const chatMenuButton = page.getByRole('button', { name: 'Chat menu', exact: true })
    const chatMenu = page.getByRole('menu', { name: 'Chat menu', exact: true })
    const menuFirst = chatMenu.getByRole('button', { name: 'Go to first message', exact: true })
    // The thread's round button, told from the menu's item by its tooltip.
    const floatFirst = thread.locator('button[title="Go to first message"]')
    const floatNewest = thread.getByRole('button', { name: 'Scroll to newest messages', exact: true })
    const popup = page.getByRole('dialog', { name: 'Going to the first message', exact: true })
    const failedNotice = page.locator('button[role=status]').filter({ hasText: 'Could not load the messages' })
    const receipt = async () =>
      ((await helperRun('peer-do', 'receipt')).match(/peer-do: receipt (\w+)/) ?? [])[1] ?? '?'
    // The popup's line, "Loading messages… 1,200 of about 9,800": { loaded, total }.
    const popupCount = line => {
      const found = /^Loading messages… ([\d,]+)(?: of about ([\d,]+))?$/.exec(line.trim())
      const number = value => Number(value.replace(/,/g, ''))
      return found === null
        ? undefined
        : { loaded: number(found[1]), total: found[2] === undefined ? undefined : number(found[2]) }
    }
    // Watches the page for the popup from now on, so one that shows between
    // looks is not missed: when it showed and went (ms after this), each line
    // it read, its bar, and whether it had Cancel.
    const watchPopup = () =>
      page.evaluate(() => {
        const previous = globalThis.__crmFirstPopup
        if (previous !== undefined) previous.observer.disconnect()
        const start = performance.now()
        const seen = { shown: -1, gone: -1, lines: [], bar: null, cancel: false }
        const look = () => {
          const dialog = document.querySelector('[role="dialog"][aria-label="Going to the first message"]')
          if (dialog === null) {
            if (seen.shown >= 0 && seen.gone < 0) seen.gone = Math.round(performance.now() - start)
            return
          }
          if (seen.shown < 0) seen.shown = Math.round(performance.now() - start)
          seen.gone = -1
          const status = dialog.querySelector('[role="status"]')
          const line = status === null ? '' : status.textContent.trim()
          if (seen.lines[seen.lines.length - 1] !== line) {
            seen.lines.push(line)
            // The first lines and the latest.
            if (seen.lines.length > 200) seen.lines.splice(10, 1)
          }
          const bar = dialog.querySelector('[role="progressbar"]')
          if (bar !== null) {
            seen.bar = { now: bar.getAttribute('aria-valuenow'), max: bar.getAttribute('aria-valuemax') }
          }
          if (!seen.cancel) {
            seen.cancel = [...dialog.querySelectorAll('button')].some(button => button.textContent.trim() === 'Cancel')
          }
        }
        const observer = new MutationObserver(look)
        observer.observe(document.body, { subtree: true, childList: true, characterData: true, attributes: true })
        globalThis.__crmFirstPopup = { observer, seen }
        look()
        return true
      })
    const popupSeen = () =>
      page.evaluate(() => {
        const watch = globalThis.__crmFirstPopup
        return watch === undefined ? null : JSON.parse(JSON.stringify(watch.seen))
      })
    const stopWatching = () =>
      page.evaluate(() => {
        const watch = globalThis.__crmFirstPopup
        if (watch !== undefined) watch.observer.disconnect()
        return true
      })
    // Picks Go to first message (the chat menu's item, or with `via:
    // 'button'` the thread's) and waits up to `timeout` for the thread to
    // show message `id` highlighted with the popup gone, or for the page to
    // say it failed. Resolves to { shown, ms, popup (what the watch saw),
    // failed }.
    const goToFirst = async (id, { via = 'menu', timeout = 60_000, progress = false } = {}) => {
      await watchPopup()
      const started = Date.now()
      if (via === 'menu') {
        await chatMenuButton.click()
        await chatMenu.waitFor({ timeout: 5_000 })
        await menuFirst.click()
      } else {
        await floatFirst.click()
      }
      let shown = false
      let failed = ''
      let told = Date.now()
      let pictured = false
      while (Date.now() - started < timeout) {
        if ((await failedNotice.count()) > 0) {
          failed = ((await failedNotice.first().textContent({ timeout: 2_000 }).catch(() => '')) ?? '').trim() || 'failed'
          break
        }
        const loading = (await popup.count()) > 0
        if (!loading && (await inView(jumpedTo(id)))) {
          shown = true
          break
        }
        if (progress && loading && !pictured) {
          pictured = true
          await shot('42-first-message-popup.png')
        }
        if (progress && Date.now() - told >= 30_000) {
          told = Date.now()
          const seen = await popupSeen().catch(() => null)
          note(`firstmessage: still loading after ${seconds(told - started)}: ${seen?.lines.at(-1) ?? 'no popup'}`)
        }
        await delay(progress ? 500 : 200)
      }
      const ms = Date.now() - started
      const seen = await popupSeen().catch(() => null)
      await stopWatching().catch(() => undefined)
      return { shown, ms, popup: seen, failed }
    }
    // Scrolls the thread to its 'top' or 'bottom', or 'up' two screens;
    // resolves to where it is ({ top, height, view }; null with no messages).
    const scrollThread = how =>
      thread.evaluate(
        (el, how) => {
          let view = el.querySelector('.tg-message')
          while (view !== null && !/(auto|scroll)/.test(getComputedStyle(view).overflowY)) {
            view = view.parentElement
          }
          if (view === null) return null
          if (how === 'top') view.scrollTop = 0
          if (how === 'bottom') view.scrollTop = view.scrollHeight
          if (how === 'up') view.scrollTop = Math.max(0, view.scrollTop - 2 * view.clientHeight)
          return { top: Math.round(view.scrollTop), height: view.scrollHeight, view: view.clientHeight }
        },
        how,
        { timeout: 5_000 },
      )
    // A's ids of the messages the thread renders, top to bottom.
    const renderedIds = async () =>
      (await thread
        .locator('.tg-message[data-message-id]')
        .evaluateAll(els => els.map(el => el.getAttribute('data-message-id')))) ?? []

    try {
      // Which message is the first: the helper pages A's history back.
      note('firstmessage: the helper pages the chat with B back to its start')
      const helperStarted = Date.now()
      const out = await run(helper, ['peer-do', 'first-id', String(Math.round(FIRST_WAIT_MS / 1000))], {}, line => {
        if (line.startsWith('peer-do: first-id paged')) note(line)
      })
      const found =
        /^peer-do: first-id id=(\S+) shown=(\S+) kind=(\S+) date=(\d+) messages=(\d+) pages=\d+ seconds=\d+ text=(.*)$/m.exec(
          out,
        )
      if (found === null || found[2] === 'none') {
        throw fail(`the helper found no first message: ${redact(out.trim().split('\n').pop() ?? '')}`)
      }
      const [, firstId, shownId, kind, date, total] = found
      const firstText = JSON.parse(found[6])
      note(
        `firstmessage: the chat's first message is ${firstId}${shownId === firstId ? '' : ` (one the page does not show; the first it shows is ${shownId})`}, ${kind}, from ${new Date(Number(date) * 1000).toISOString().slice(0, 10)}; ${total} messages; the helper took ${seconds(Date.now() - helperStarted)}`,
      )

      // B's message, unread: ghost mode keeps the open chat from reading it.
      const ghostOn = await setGhost(true)
      await toNewest()
      const freshText = `b-first-${nonce}`
      await helperRun('peer-send', 'text', freshText)
      await bubble(freshText).waitFor({ timeout: 30_000 })

      // The first time the history pages back from Telegram.
      const first = await goToFirst(shownId, { timeout: FIRST_WAIT_MS, progress: true })
      await shot('43-first-message.png')
      const topIds = await renderedIds()
      const topText =
        (await thread
          .locator('.tg-message[data-message-id] .tg-text')
          .evaluateAll(els => (els[0] === undefined ? '' : els[0].textContent))) ?? ''
      check(
        "Go to first message shows the chat's first message, highlighted, in view",
        first.shown,
        first.failed !== ''
          ? redact(first.failed)
          : `${seconds(first.ms)}${first.shown ? '' : `; highlighted ${(await attrOf(thread.locator('.tg-message.tg-jumped'), 'data-message-id')) ?? 'none'}, top ${topIds[0] ?? 'none'}, its text ${firstText !== '' && topText.includes(firstText) ? 'matches' : 'differs'}`}`,
      )
      const lines = first.popup?.lines ?? []
      const counts = lines.map(popupCount).filter(count => count !== undefined)
      if (first.popup !== null && first.popup.shown >= 0) {
        const totals = counts.filter(count => count.total !== undefined)
        const lasted = (first.popup.gone < 0 ? first.ms : first.popup.gone) - first.popup.shown
        check(
          'the popup counts the messages: "Loading messages… N of about M"',
          totals.length > 0,
          `it showed after ${first.popup.shown} ms, for ${seconds(lasted)}: ${lines[0] ?? ''} … ${lines.at(-1) ?? ''}`,
        )
        check(
          'the popup has a progress bar and Cancel',
          first.popup.bar !== null && first.popup.cancel,
          `bar ${JSON.stringify(first.popup.bar)}, Cancel ${first.popup.cancel ? 'there' : 'missing'}`,
        )
        note(
          `firstmessage: the popup counted ${counts[0]?.loaded ?? '?'} to ${counts.at(-1)?.loaded ?? '?'} of about ${totals.at(-1)?.total ?? '?'} in ${counts.length} steps (the helper paged ${total})`,
        )
      } else {
        note(`firstmessage: no popup: the history was on this device already (${seconds(first.ms)})`)
        check('a load that takes seconds shows the popup', !first.shown || first.ms < 8_000, seconds(first.ms))
      }

      // Paging read nothing: B still sees its message unread.
      await delay(4_000)
      const unread = await receipt()
      check(
        "paging the history reads nothing: B's message from before stays unread for B (ghost mode)",
        ghostOn && unread === 'sent',
        ghostOn ? unread : 'ghost mode did not switch on',
      )

      if (first.shown) {
        // At the top: nothing older shows, or loads once scrolled there.
        await scrollThread('top')
        await delay(2_000)
        const ids = await renderedIds()
        check("it is the thread's top message: nothing older shows or loads", ids[0] === shownId, `top ${ids[0] ?? 'none'}`)
        check(
          'after the jump the thread has its Go to first message and Scroll to newest messages buttons',
          (await floatFirst.isVisible()) && (await floatNewest.isVisible()),
        )
        const records = await backfillState()
        if (records !== null) {
          check(
            "the client keeps the chat's download: complete, from its first message",
            records.walks.some(walk => walk.complete === true && String(walk.oldest) === firstId),
            `${records.chats} chats recorded`,
          )
        }

        // Scrolled down, it pages forward: the first load is the message and
        // at most 40 around it (search.rs's AROUND), so more than 45 messages
        // shown on the way down means newer pages came.
        // The list renders only the rows near the view, so what counts is
        // the thread growing under it as newer pages come.
        if (Number(total) > 150) {
          const passed = new Set(ids)
          let height = 0
          let grew = 0
          for (let round = 0; round < 8 && passed.size <= 45 && grew < 2; round += 1) {
            const at = await scrollThread('bottom')
            if (at !== null && height > 0 && at.height > height) grew += 1
            height = at?.height ?? height
            await delay(2_500)
            for (const id of await renderedIds()) passed.add(id)
          }
          check(
            'scrolled down, the thread pages forward from the first message',
            passed.size > 45 || grew >= 2,
            `${passed.size} messages shown on the way down; the thread grew ${grew} times`,
          )
        } else {
          note(`firstmessage: the chat has ${total} messages: paging forward is not tried`)
        }

        // Back to the newest, then again: at once, no popup.
        await toNewest()
        check(
          "Scroll to newest messages goes back to the newest: B's message shows",
          await waitFor(() => inView(bubble(freshText)), 30_000),
        )
        const again = await goToFirst(shownId, { timeout: 60_000 })
        check(
          'a second time it is at once: no popup, the first message shows',
          again.shown && again.popup !== null && again.popup.shown < 0,
          `${seconds(again.ms)}${(again.popup?.shown ?? -1) >= 0 ? `; a popup showed after ${again.popup.shown} ms` : ''}${again.failed === '' ? '' : `; ${redact(again.failed)}`}`,
        )
        note(`firstmessage: the first time took ${seconds(first.ms)}, the second ${seconds(again.ms)}`)

        // The thread's own button, once scrolled up from the newest (which
        // load again first: the thread had left them).
        await toNewest()
        await waitFor(() => inView(bubble(freshText)), 30_000)
        const offered = await waitFor(async () => {
          await scrollThread('up')
          return floatFirst.isVisible()
        }, 10_000)
        const viaButton = offered ? await goToFirst(shownId, { via: 'button', timeout: 60_000 }) : undefined
        check(
          "scrolled up, the thread's own Go to first message button goes there too, at once",
          viaButton !== undefined && viaButton.shown && viaButton.popup !== null && viaButton.popup.shown < 0,
          viaButton === undefined
            ? 'no button once scrolled up'
            : `${seconds(viaButton.ms)}${(viaButton.popup?.shown ?? -1) >= 0 ? '; a popup showed' : ''}`,
        )
        await shot('44-first-message-button.png')
      } else {
        note('firstmessage: the first message did not show: the rest of the step is skipped')
      }
    } catch (error) {
      check('firstmessage ran to its end', false, redact(error instanceof Error ? error.message : String(error)))
    } finally {
      // No load left running, the thread at its newest, ghost mode off.
      if ((await popup.count().catch(() => 0)) > 0) {
        note('firstmessage: cancelling the load')
        await popup.getByRole('button', { name: 'Cancel', exact: true }).click().catch(() => undefined)
      }
      await stopWatching().catch(() => undefined)
      if (await chatMenu.isVisible().catch(() => false)) {
        await chatMenuButton.click().catch(() => undefined)
      }
      await toNewest().catch(error => note(`firstmessage: back to the newest: ${error.message}`))
      await setGhost(false).catch(error => note(`firstmessage: ghost mode off: ${error.message}`))
    }
  }

  if (runs('backfill')) {
    // "Download all chats in the background" (Settings; overlays.ts,
    // main.ts; crates/telegram/src/backfill.rs): on, the client walks every
    // chat, one at a time, and Settings says "Downloaded 12 of 340 chats ·
    // <chat>" ("All 340 chats downloaded" once through); off, the line goes
    // and the client stops (its record of each chat stops changing). Only
    // until the count moves: the shared accounts' chats are not downloaded
    // to the end, and it is switched off however the step ends.
    const settings = page.getByRole('dialog', { name: 'Settings', exact: true })
    const toggle = settings.getByRole('switch', { name: 'Download all chats in the background', exact: true })
    const line = settings.getByRole('status', { name: 'Background download', exact: true })
    const openSettings = async () => {
      if ((await settings.count()) > 0) return
      const menu = await listMenu()
      await menu.getByRole('button', { name: 'Settings', exact: true }).click()
      await settingsPage(settings, 'Data')
    }
    const closeSettings = async () => {
      if ((await settings.count()) > 0) {
        await settings.getByRole('button', { name: 'Close settings' }).click().catch(() => undefined)
      }
    }
    const downloading = async () => (await toggle.getAttribute('aria-checked')) === 'true'
    // Switches it on or off (Settings stays open); resolves to whether it is so.
    const setDownload = async on => {
      await openSettings()
      if ((await downloading()) !== on) {
        await toggle.click()
      }
      return waitFor(async () => (await downloading()) === on, 5_000)
    }
    // Settings' line: { text (with a chat's name left out), done, total, all }.
    const progress = async () => {
      const text =
        (await line.count()) === 1
          ? ((await line.textContent({ timeout: 2_000 }).catch(() => '')) ?? '').replace(/\s+/g, ' ').trim()
          : ''
      const found = /Downloaded ([\d,]+) of ([\d,]+) chats|All ([\d,]+) chats downloaded/.exec(text)
      const number = value => Number(value.replace(/,/g, ''))
      const waiting = /waiting (\d+) s/.exec(text)
      return {
        text:
          found === null
            ? text === ''
              ? '(no line)'
              : text === 'Starting…'
                ? text
                : '(another line)'
            : `${found[0]}${waiting !== null ? ` · waiting ${waiting[1]} s` : text.includes(' · ') ? ' · <chat>' : ''}`,
        done: found === null ? undefined : number(found[1] ?? found[3]),
        total: found === null ? undefined : number(found[2] ?? found[3]),
        all: found !== null && found[3] !== undefined,
      }
    }
    let switchedOff = false
    try {
      const before = await backfillState()
      const on = await setDownload(true)
      const started = Date.now()
      check('Settings switches "Download all chats in the background" on', on)
      let first
      const counting =
        on &&
        (await waitFor(async () => {
          const now = await progress()
          if (now.done === undefined) return false
          first = now
          return true
        }, 60_000))
      check(
        'Settings shows how far it is: "Downloaded N of M chats" or "All M chats downloaded"',
        counting,
        counting ? `${first.text} after ${seconds(Date.now() - started)}` : (await progress()).text,
      )
      await shot('45-background-download.png')

      // The count moves on (a chat done) within the bound; in one long
      // chat, the client's record of it grows instead.
      const changed = state => state !== null && before !== null && state.digest !== before.digest
      let last = first
      let moved = first?.all === true
      let grew = false
      let told = Date.now()
      const deadline = Date.now() + BACKFILL_WAIT_MS
      while (counting && !moved && Date.now() < deadline) {
        await delay(1_000)
        const now = await progress()
        if (now.done !== undefined) {
          moved = now.done > first.done || now.all
          last = now
        }
        if (Date.now() - told >= 30_000) {
          told = Date.now()
          const state = await backfillState()
          grew ||= changed(state)
          note(
            `backfill: ${now.text} after ${seconds(Date.now() - started)}${state === null ? '' : `; ${state.chats} chats recorded, ${state.messages} messages`}`,
          )
        }
      }
      // A chat done may have been one already complete (nothing written):
      // a little longer for the client to write something.
      let during = await backfillState()
      grew ||= changed(during)
      if (during !== null && !grew) {
        await waitFor(async () => {
          during = await backfillState()
          return changed(during)
        }, Math.min(60_000, Math.max(10_000, deadline - Date.now())))
        grew = changed(during)
      }
      check(
        'the background download moves on: the count of chats goes up (or, in one long chat, its record grows)',
        moved || grew,
        `${first?.text ?? '?'} → ${last?.text ?? '?'} in ${seconds(Date.now() - started)}${moved ? '' : grew ? '; the count stayed, the chat it is on grew' : ''}`,
      )
      if (during === null) {
        note("backfill: this shell's app files cannot be read (run-as refused): that it stops shows in Settings only")
      } else {
        check(
          "while on, the client keeps where it got to (each chat's backfill record)",
          grew,
          `${before?.chats ?? 0} → ${during.chats} chats recorded, ${during.messages} messages counted`,
        )
      }

      // Off: the line goes, and the client stops. A page already asked for
      // may still be saved: from 5 s on, 20 s with nothing written.
      switchedOff = await setDownload(false)
      check(
        'switched off, the line in Settings goes',
        switchedOff && (await waitFor(async () => (await line.count()) === 0, 5_000)),
      )
      await delay(5_000)
      const settled = await backfillState()
      await delay(20_000)
      const later = await backfillState()
      check('it stays off: no line, the switch off', (await line.count()) === 0 && !(await downloading()))
      if (settled !== null && later !== null && grew) {
        check(
          'switched off, the client stops: its records do not change for 20 s',
          settled.digest === later.digest,
          `${settled.chats} → ${later.chats} chats recorded, ${settled.messages} → ${later.messages} messages`,
        )
      } else {
        note(
          `backfill: whether the client itself stopped is not seen here (${later === null ? 'its files cannot be read' : 'its records did not change while on'})`,
        )
      }
    } catch (error) {
      check('backfill ran to its end', false, redact(error instanceof Error ? error.message : String(error)))
    } finally {
      if (!switchedOff) {
        note('backfill: switching the background download off')
        const off = await setDownload(false).catch(error => {
          note(`backfill: switching it off: ${error.message}`)
          return false
        })
        if (!off) {
          note('backfill: it could not be switched off here; closing the shell stops it')
        }
      }
      await closeSettings()
    }
  }

  const errors = (await page.problems())
    .filter(event => event.kind !== 'console' || event.type === 'error')
    .map(event => redact(event.text).slice(0, 300))
  if (errors.length > 0) {
    note(`page errors: ${errors.slice(0, 5).join(' | ')}`)
  }
} catch (error) {
  failed = true
  note(`FAIL ${error instanceof Error ? error.message : String(error)}`)
  await opened?.shell.screenshot(join(shots, 'failure.png')).catch(() => undefined)
} finally {
  await opened?.close().catch(() => undefined)
  // The desktop app may still be writing its data as it exits: retry, and
  // never let the cleanup fail a run.
  await rm(work, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }).catch(error =>
    note(`could not remove ${work}: ${error.code ?? error}`),
  )
}

const passed = results.filter(result => result.ok).length
note(`${failed ? 'FAIL' : 'PASS'} ${passed}/${results.length} checks; screenshots in ${shots}`)
process.exit(failed ? 1 : 0)
