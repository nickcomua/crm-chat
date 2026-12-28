// The app's own things: the PIN over it, its look, what loads by itself, a
// chat saved to files (scenarios/ui-only/lock-and-look.feature), and
// proxies and secret chats (scenarios/ui-only/proxy-and-keys.feature).
import { readFile, readdir } from 'node:fs/promises'
import { join } from 'node:path'

import { closeSettings as closeWindow, settingsPage } from '../../settings-pages.mjs'
import { DEFAULT, eventually } from '../world.mjs'
import { accountPage, accountsTab } from './ui-only.mjs'

/** What is pressed while the app may be in Ukrainian (web/src/languages/uk.ts). */
const UKRAINIAN = {
  Menu: 'Меню',
  Settings: 'Налаштування',
}
const either = name => new RegExp(`^(?:${name}|${UKRAINIAN[name]})$`, 'u')

/** Settings beside the open chat, which `accountsTab` would close. */
const settingsHere = async w => {
  const menu = w.page.getByRole('button', { name: either('Menu') })
  const settings = w.page.getByRole('dialog', { name: either('Settings') })
  if ((await settings.count()) > 0) return settings
  // Not there: the page still starts, or a chat covers the list.
  const covered = (await w.openTitle()) !== undefined
  const seen = await menu.waitFor({ timeout: covered ? 5_000 : 30_000 }).then(() => true, () => false)
  if (!seen) return accountsTab(w)
  await menu.click()
  await w.entry(either('Settings')).click()
  await settings.waitFor({ timeout: DEFAULT })
  return settings
}

const dialog = (w, name) => w.page.getByRole('dialog', { name, exact: true })
const press = (where, name) => where.getByRole('button', { name, exact: true }).click()

const closeSettings = async w => closeWindow(w.page)

/** Settings, on one of its pages. */
const onPage = async (w, page) => settingsPage(await settingsHere(w), page)

const inSettings = async (w, page, work) => {
  await work(await onPage(w, page))
  await closeSettings(w)
}

// The lock. Hashing a PIN takes a while by design.
const SLOW = 60_000
const locked = w => dialog(w, 'App locked')
const lockPart = settings => settings.getByRole('region', { name: 'App lock', exact: true })

const unlockWith = async (w, label, text) => {
  await locked(w).getByLabel(label, { exact: true }).fill(text)
  await press(locked(w), 'Unlock')
}

// The profile.

const openProfile = async w => {
  const profile = w.page.getByRole('complementary', { name: 'Profile' })
  if ((await profile.count()) === 0) await w.page.getByRole('button', { name: 'Chat info' }).click()
  await profile.waitFor({ timeout: DEFAULT })
  return profile
}

const closeProfile = async w => press(w.page, 'Close profile')

const exportsFolder = w => join(w.options.profile, 'exports')

/** The one folder a chat was saved to. */
const saved = async w => {
  const root = exportsFolder(w)
  const names = await readdir(root)
  if (names.length !== 1) throw new Error(`the exports are ${JSON.stringify(names)}`)
  return join(root, names[0])
}

// Proxies.

const proxies = w => w.page.locator('.tg-proxies')

const openProxies = async w => {
  if ((await proxies(w).count()) === 0) {
    const settings = await accountPage(w)
    await settings.getByRole('button', { name: /^Proxy for / }).click()
    await proxies(w).waitFor({ timeout: DEFAULT })
  }
  await answered(w)
}

const answered = async w =>
  eventually(DEFAULT, async () => (await proxies(w).getAttribute('aria-busy')) === 'false', 'the network answers about its proxies')

const writeProxy = async (w, server, port) => {
  await openProxies(w)
  await press(proxies(w), 'Add a proxy')
  await proxies(w).getByLabel('Address', { exact: true }).fill(server)
  await proxies(w).getByLabel('Port', { exact: true }).fill(port)
}

/** The proxy whose name ends with this address is the one chosen. */
const inUse = async (w, address) => {
  await openProxies(w)
  await eventually(DEFAULT, async () => {
    const chosen = await proxies(w).getByRole('radio').evaluateAll(all => all.filter(one => one.checked).map(one => one.getAttribute('aria-label')))
    return (chosen.length === 1 && chosen[0].endsWith(address)) || { seen: chosen }
  }, `${address} is in use`)
}

const proxiesSay = async (w, role, words) =>
  eventually(DEFAULT, async () => {
    const seen = (await proxies(w).getByRole(role).allTextContents()).join(' ')
    return words.test(seen) || { seen }
  }, `the proxies say ${words}`)

const encryption = async w => {
  await openProfile(w)
  await press(w.page, 'Encryption')
  await dialog(w, 'Encryption').waitFor({ timeout: DEFAULT })
  return dialog(w, 'Encryption')
}

// The viewer's window (web/src/viewerWindow.ts).

const videoControls = w => dialog(w, 'Media viewer').getByRole('group', { name: 'Video controls' })
/** The controls fade while nobody moves the pointer. */
const showControls = async (w, name) => {
  const box = await videoControls(w).getByRole('button', { name, exact: true }).boundingBox()
  const mouse = await w.page.pointer('mouse')
  await mouse.move(box.x + box.width / 2, box.y - 60)
  await mouse.move(box.x + box.width / 2, box.y + box.height / 2, 3)
  await mouse.close()
}
const fillsScreen = async (w, full) => eventually(DEFAULT, async () => {
  const [seen] = await w.page.locator('body').evaluateAll(() => {
    const video = document.querySelector('[role=dialog][aria-label="Media viewer"] video')
    const box = video?.getBoundingClientRect()
    return [{ full: document.fullscreenElement?.contains(video) === true, box: box === undefined ? null : [box.width, box.height], window: [innerWidth, innerHeight] }]
  })
  return seen.full === full || { seen }
}, full ? 'the video fills the screen' : 'the video left the full screen')

/** Where each choice is, what it is called there, and how it is made. */
const CHOICES = {
  'Night mode': ['Appearance', 'Night mode', 'list'],
  'Text size': ['Appearance', 'Text size', 'radios'],
  Colours: ['Appearance', 'Colours', 'radios'],
  Background: ['Appearance', 'Background', 'radios'],
  'Load photos by themselves': ['Data', 'Photos', 'list'],
}

/** In the page: the style that is on, and whether letters are on their way. */
const readStyle = () => [{
  on: document.querySelector('.app-wallpaper')?.getAttribute('data-style'),
  fetching: document.fonts.status === 'loading',
}]

/** In the page: how each style's sample looks. Its measures follow the card,
 *  and all of CSS takes WebKitGTK minutes, so: letters, colours, corners,
 *  lines and room. */
const readSamples = () => {
  const sides = ['top', 'right', 'bottom', 'left']
  const names = [
    'content', 'display', 'opacity', 'color', 'box-shadow', 'background-color', 'background-image',
    'font-family', 'font-size', 'font-weight', 'font-style', 'font-variant-caps', 'font-variant-numeric',
    'letter-spacing', 'line-height', 'text-align', 'text-transform',
    ...['top-left', 'top-right', 'bottom-left', 'bottom-right'].map(corner => `border-${corner}-radius`),
    ...sides.flatMap(side => [`border-${side}-width`, `border-${side}-style`, `border-${side}-color`, `padding-${side}`]),
  ]
  const looksOf = root => {
    const looks = {}
    for (const [at, one] of [root, ...root.querySelectorAll('*')].entries()) {
      for (const part of ['', '::before', '::after']) {
        const style = getComputedStyle(one, part === '' ? null : part)
        if (part !== '' && /^(?:none|normal)$/u.test(style.content)) continue
        for (const name of names) looks[`${at}${part} ${name}`] = style.getPropertyValue(name)
      }
    }
    return looks
  }
  const root = document.querySelector('.app-wallpaper')
  const fonts = [...document.fonts]
  const samples = Object.fromEntries([...document.querySelectorAll('.tg-style-sample')].map(one => {
    const letters = getComputedStyle(one).fontFamily
    // The families this app brings: one of each must have been fetched.
    const brought = [...letters.matchAll(/Style [\w ]+/gu)].map(([name]) => name.trim())
    const missing = brought.filter(name => !fonts.some(font => font.family.includes(name) && font.status === 'loaded'))
    return [one.getAttribute('data-style'), { letters, missing, looks: looksOf(one) }]
  }))
  return [{ letters: getComputedStyle(root).fontFamily, samples }]
}

export const ownAppSteps = [
  [/^A sets the viewer's volume to (\d+) percent$/u, async (w, a) => {
    const volume = videoControls(w).getByRole('slider', { name: 'Volume' })
    await volume.evaluateAll(([bar], value) => {
      bar.value = value
      bar.dispatchEvent(new Event('input', { bubbles: true }))
      bar.dispatchEvent(new Event('change', { bubbles: true }))
    }, String(Number(a.text(0)) / 100))
  }],
  [/^the viewer's volume is (\d+) percent$/u, async (w, a) => eventually(DEFAULT, async () => {
    const seen = await videoControls(w).getByRole('slider', { name: 'Volume' }).inputValue()
    return Math.abs(Number(seen) - Number(a.text(0)) / 100) < 0.01 || { seen }
  }, "the viewer's volume")],
  [/^A clicks the viewer's "([^"]*)"$/u, async (w, a) => {
    await showControls(w, a.text(0))
    await press(videoControls(w), a.text(0))
  }],
  [/^the viewer's video fills the screen$/u, async w => fillsScreen(w, true)],
  [/^the viewer's video no longer fills the screen$/u, async w => fillsScreen(w, false)],
  [/^A locks the app with the PIN "([^"]*)"$/u, async (w, a) => {
    const part = lockPart(await onPage(w, 'Privacy'))
    await press(part, 'Set a PIN')
    await part.getByLabel('New PIN', { exact: true }).fill(a.text(0))
    await part.getByLabel('New PIN again', { exact: true }).fill(a.text(0))
    await press(part, 'Save PIN')
    const code = part.getByLabel('Recovery code', { exact: true })
    await code.waitFor({ timeout: SLOW })
    w.notes.recovery = await code.textContent()
    await press(part, 'I wrote it down, turn the lock on')
    await part.getByRole('button', { name: 'Lock now', exact: true }).waitFor({ timeout: DEFAULT })
    await closeSettings(w)
  }],
  [/^A locks the app now$/u, async w => {
    await press(lockPart(await onPage(w, 'Privacy')), 'Lock now')
    await locked(w).waitFor({ timeout: DEFAULT })
  }],
  [/^the app is locked, and no chat can be seen or read$/u, async w => {
    await locked(w).waitFor({ timeout: 30_000 })
    const text = await w.pageText()
    // What a screen reader or the Tab key could reach counts too.
    const reached = await w.page.locator('.chat-row').evaluateAll(rows => rows.filter(row => row.checkVisibility() || row.closest('[inert]') === null).length)
    if (reached > 0 || text.includes(w.titleOf({ kind: 'direct' }))) throw new Error(`behind the lock: ${reached} rows, ${JSON.stringify(text)}`)
  }],
  [/^A lets notifications show names while the app is locked$/u, async w => {
    const shows = lockPart(await onPage(w, 'Privacy')).getByRole('switch', { name: 'Show names and text in notifications while locked', exact: true })
    if ((await shows.getAttribute('aria-checked')) !== 'true') await shows.click()
    await eventually(DEFAULT, async () => (await shows.getAttribute('aria-checked')) === 'true', 'the names show')
    await closeSettings(w)
  }],
  [/^A enters the PIN "([^"]*)"$/u, async (w, a) => unlockWith(w, 'PIN', a.text(0))],
  [/^the lock says "([^"]*)"$/u, async (w, a) => eventually(SLOW, async () => {
    const seen = await locked(w).textContent()
    return seen.includes(a.text(0)) || { seen }
  }, `the lock says ${JSON.stringify(a.text(0))}`)],
  [/^the app is open$/u, async w => {
    await locked(w).waitFor({ state: 'detached', timeout: SLOW })
    if ((await dialog(w, 'Settings').count()) > 0) await closeSettings(w)
  }],
  [/^A reloads the locked page$/u, async w => w.page.reload()],
  [/^A opens the app with the recovery code$/u, async w => {
    await press(locked(w), 'Forgot the PIN?')
    await unlockWith(w, 'Recovery code', w.notes.recovery)
  }],
  [/^the app has no lock$/u, async w => inSettings(w, 'Privacy', async settings =>
    lockPart(settings).getByRole('button', { name: 'Set a PIN', exact: true }).waitFor({ timeout: DEFAULT }))],
  [/^the page's storage does not hold "([^"]*)"$/u, async (w, a) => {
    const kept = await w.page.locator('body').evaluateAll(() => JSON.stringify({ ...localStorage }) + JSON.stringify({ ...sessionStorage }))
    if (!kept.includes('crm-chat.lock')) throw new Error('no lock is kept')
    if (new RegExp(`(?<![0-9A-Za-z])${a.text(0)}(?![0-9A-Za-z])`, 'u').test(kept)) throw new Error('the PIN is kept as it is')
  }],
  [/^A sets "([^"]*)" to "([^"]*)"$/u, async (w, a) => {
    const [page, label, role] = CHOICES[a.text(0)]
    await inSettings(w, page, async settings => {
      if (role === 'list') return settings.getByLabel(label, { exact: true }).selectOption({ label: a.text(1) })
      const one = settings.getByRole('radiogroup', { name: label, exact: true }).getByRole('radio', { name: a.text(1), exact: true })
      await one.click()
      await eventually(DEFAULT, async () => (await one.getAttribute('aria-checked')) === 'true', `${label} is ${a.text(1)}`)
    })
  }],
  [/^A sets night to last all day$/u, async w => inSettings(w, 'Appearance', async settings => {
    await settings.getByLabel('From', { exact: true }).fill('00:00')
    await settings.getByLabel('Until', { exact: true }).fill('23:59')
  })],
  // Found in whatever language Settings are: its name has the English too.
  [/^A chooses the app's language "([^"]*)"$/u, async (w, a) => {
    const settings = await onPage(w, 'Language')
    await settings.getByRole('radiogroup', { name: /Language/u }).getByRole('radio', { name: a.text(0), exact: true }).click()
  }],
  [/^Settings has the parts "([^"]*)" and "([^"]*)"$/u, async (w, a) => {
    for (const [at, page] of ['Appearance', 'Privacy'].entries()) {
      const settings = await onPage(w, page)
      await settings.getByRole('region', { name: a.text(at), exact: true }).waitFor({ timeout: DEFAULT })
    }
    await closeSettings(w)
  }],
  [/^A chooses the style "([^"]*)"$/u, async (w, a) => inSettings(w, 'Appearance', async settings => {
    // The radio itself is for the keyboard and readers; a hand presses its card.
    const card = settings.locator('.tg-style-card').filter({ has: w.page.getByRole('radio', { name: new RegExp(`^${a.text(0)}\\.`, 'u') }) })
    await card.click()
  })],
  // What a style passes on reaches into the samples of the others, unless each
  // says it anew: so all of a sample's looks are compared, under every style,
  // with what they are under its own.
  [/^each style's sample looks the same under every style, in that style's letters$/u, async w => inSettings(w, 'Appearance', async settings => {
    const cards = settings.locator('.tg-style-card')
    await cards.first().waitFor({ timeout: DEFAULT })
    const ids = await settings.locator('.tg-style-sample').evaluateAll(all => all.map(one => one.getAttribute('data-style')))
    if (ids.length < 2) throw new Error(`only ${ids.length} samples`)
    const under = {}
    for (const [at, id] of ids.entries()) {
      await cards.nth(at).click()
      await eventually(DEFAULT, async () => {
        const [seen] = await w.page.locator('body').evaluateAll(readStyle)
        return (seen.on === id && !seen.fetching) || { seen }
      }, `the page in the style ${id}, its letters fetched`)
      ;[under[id]] = await w.page.locator('body').evaluateAll(readSamples)
    }
    const wrong = []
    for (const id of ids) {
      const own = under[id].samples[id]
      if (own.letters !== under[id].letters) wrong.push(`${id}: letters ${own.letters}, the page's are ${under[id].letters}`)
      for (const on of ids) {
        const seen = under[on].samples[id]
        if (seen.missing.length > 0) wrong.push(`${id} under ${on}: ${seen.missing.join(', ')} not fetched`)
        const others = Object.keys(own.looks).filter(key => own.looks[key] !== seen.looks[key])
        for (const key of others.slice(0, 5)) wrong.push(`${id} under ${on}: ${key} is ${seen.looks[key]}, not ${own.looks[key]}`)
      }
    }
    if (wrong.length > 0) throw new Error(`${wrong.length} differ: ${wrong.slice(0, 20).join('; ')}`)
  })],
  [/^A goes to the next style with the arrow key$/u, async w => inSettings(w, 'Appearance', async settings => {
    await settings.getByRole('radiogroup', { name: 'Style', exact: true }).getByRole('radio').first().evaluate(one => one.focus())
    await w.page.press('ArrowRight')
  })],
  [/^the app is drawn in the style "([^"]*)"$/u, async (w, a) => eventually(DEFAULT, async () => {
    const seen = await w.page.locator('.app-wallpaper').evaluateAll(all => all.map(one => one.getAttribute('data-style')))
    return (seen.length === 1 && seen[0] === a.text(0)) || { seen }
  }, `the app is in the style ${a.text(0)}`)],
  // The terminal's: square rows, letters of one width that were fetched, and
  // a line that takes the thread's whole width.
  [/^the chats, the thread and its letters are the style's$/u, async w => {
    await eventually(DEFAULT, async () => {
      const [seen] = await w.page.locator('body').evaluateAll(() => {
        const of = (where, what) => {
          const found = [...document.querySelectorAll(where)].at(-1)
          return found === undefined ? 'none' : getComputedStyle(found)[what]
        }
        return [{
          row: of('.chat-row', 'borderTopLeftRadius'),
          bubble: of('.tg-bubble', 'borderTopLeftRadius'),
          letters: of('.tg-text', 'fontFamily'),
          fetched: [...document.fonts].some(font => font.family.includes('JetBrains') && font.status === 'loaded'),
        }]
      })
      return ((seen.row === '0px' || seen.row === 'none') && seen.bubble === '0px' && seen.letters.includes('JetBrains') && seen.fetched) || { seen }
    }, 'the terminal style')
  }],
  [/^the page is dark$/u, async w => eventually(DEFAULT, async () => {
    const [seen] = await w.page.locator('body').evaluateAll(() => {
      const panel = document.querySelector('.chat-row')?.closest('[class*="bg-tg-panel"]')
      return [panel === null || panel === undefined ? '' : getComputedStyle(panel).backgroundColor]
    })
    const [red = 255, green = 255, blue = 255] = (seen.match(/[\d.]+/gu) ?? []).map(Number)
    return red + green + blue < 300 || { seen }
  }, 'the page is dark')],
  [/^the text of B's last message is (\d+) pixels large$/u, async (w, a) => eventually(DEFAULT, async () => {
    const sizes = await w.page.locator('.tg-text').evaluateAll(all => all.map(one => getComputedStyle(one).fontSize))
    return sizes.at(-1) === `${a.text(0)}px` || { seen: sizes }
  }, 'the size of the text')],
  [/^A gives the chat with B the theme "([^"]*)"$/u, async (w, a) => {
    const profile = await openProfile(w)
    await profile.getByLabel('Chat theme', { exact: true }).selectOption({ label: a.text(0) })
    await closeProfile(w)
  }],
  [/^the chat with B is drawn in (its own|the usual) colours$/u, async (w, a) => eventually(DEFAULT, async () => {
    const styles = await w.page.locator('[style*="--tg-bubble-out"]').count()
    return styles > 0 === (a.text(0) === 'its own') || { seen: styles }
  }, 'the colours of the chat')],
  [/^B's last photo waits for a tap$/u, async w => {
    await eventually(DEFAULT, async () => (await w.thread()).messages.some(m => !m.mine && m.media.includes('photo')), "B's photo comes")
    await w.calm(1500)
    const drawn = await w.page.locator('[data-message-id] img.tg-media-fill').evaluateAll(all => all.filter(one => /^(blob|https?|asset|tauri|tgfile):/u.test(one.src) && one.naturalWidth > 100).length)
    if (drawn > 0) throw new Error('the photo loaded by itself')
  }],
  [/^A saves the chat with B to files$/u, async w => {
    const profile = await openProfile(w)
    await press(profile, 'Save chat to files')
    const asks = dialog(w, 'Save chat to files')
    await press(asks, 'Choose a folder')
    await eventually(60_000, async () => {
      const seen = await asks.textContent()
      return /Saved \d+ messages/u.test(seen) || { seen }
    }, 'the chat is saved')
    await press(asks, 'Close saving')
    await closeProfile(w)
  }],
  [/^the saved folder has "([^"]*)" and (\d+) files?$/u, async (w, a) => {
    const folder = await saved(w)
    const names = await readdir(folder)
    for (const name of names.filter(one => /\.(html|json)$/u.test(one))) {
      if (!(await readFile(join(folder, name), 'utf8')).includes(a.text(0))) throw new Error(`${name} does not have the message`)
    }
    const files = await readdir(join(folder, 'files'))
    if (files.length !== Number(a.text(1))) throw new Error(`the files are ${JSON.stringify(files)}`)
  }],
  [/^the saved folder names no other chat$/u, async w => {
    const folder = await saved(w)
    const own = w.titleOf({ kind: 'direct' })
    const titles = (await w.rows()).map(row => row.title).filter(title => title !== own && title.length > 3)
    const names = (await readdir(folder)).filter(one => /\.(html|json)$/u.test(one))
    for (const name of names) {
      const text = await readFile(join(folder, name), 'utf8')
      const other = titles.find(title => text.includes(title))
      if (other !== undefined) throw new Error(`${name} names ${other}`)
    }
  }],
  [/^A writes the proxy "([^"]*)" with the port "([^"]*)"$/u, async (w, a) => writeProxy(w, a.text(0), a.text(1))],
  [/^A adds the proxy "([^"]*)" with the port "([^"]*)"$/u, async (w, a) => {
    await writeProxy(w, a.text(0), a.text(1))
    await proxies(w).getByLabel('Kind', { exact: true }).selectOption('socks5')
    await press(proxies(w), 'Save and use')
    await answered(w)
  }],
  [/^the proxy "([^"]*)" is in use$/u, async (w, a) => inUse(w, a.text(0))],
  [/^no proxy is in use$/u, async w => inUse(w, 'No proxy')],
  [/^A tries the proxy "([^"]*)"$/u, async (w, a) => {
    await openProxies(w)
    await proxies(w).getByRole('button', { name: new RegExp(`^Try .*${a.text(0).replaceAll('.', '\\.')}$`, 'u') }).click()
    await answered(w)
  }],
  [/^the proxies say it answers$/u, async w => proxiesSay(w, 'status', /\d+ ms/u)],
  [/^the proxies say "([^"]*)"$/u, async (w, a) => proxiesSay(w, 'alert', new RegExp(a.text(0), 'u'))],
  [/^the proxy "([^"]*)" answers no more$/u, async (w, a) => w.world('proxy_dead', { server: a.text(0) })],
  [/^the proxy "([^"]*)" answers again$/u, async (w, a) => w.world('proxy_dead', { server: a.text(0), dead: false })],
  [/^A closes the proxies$/u, async w => {
    await press(proxies(w), 'Close proxies')
    await proxies(w).waitFor({ state: 'detached', timeout: DEFAULT })
    if ((await dialog(w, 'Settings').count()) > 0) await closeSettings(w)
  }],
  [/^A chooses no proxy, and says (yes|no)$/u, async (w, a) => {
    await openProxies(w)
    await proxies(w).getByRole('radio', { name: 'No proxy', exact: true }).click()
    await press(proxies(w).getByRole('alertdialog'), a.text(0) === 'yes' ? 'Go without' : 'Cancel')
    await answered(w)
  }],
  [/^A looks its address up$/u, async w => {
    await press(proxies(w), 'Look up its address')
    await press(proxies(w).getByRole('alertdialog'), 'Look up')
    await answered(w)
  }],
  [/^the proxy's address reads "([^"]*)"$/u, async (w, a) => eventually(DEFAULT, async () => {
    const seen = await proxies(w).getByLabel('Address', { exact: true }).inputValue()
    return seen === a.text(0) || { seen }
  }, "the proxy's address")],
  [/^A starts a secret chat with B$/u, async w => {
    await press(await encryption(w), 'Start secret chat')
    // The secret chat opens in its place.
    await dialog(w, 'Encryption').waitFor({ state: 'detached', timeout: DEFAULT })
  }],
  [/^the open chat has a key to compare$/u, async w => {
    const shown = await encryption(w)
    await shown.locator('.tg-key-picture').waitFor({ timeout: DEFAULT })
    const text = await shown.locator('.tg-key-text').textContent()
    if (!/^([0-9A-F]{2} ){31}[0-9A-F]{2}$/u.test(text)) throw new Error(`the key reads ${JSON.stringify(text)}`)
    await press(shown, 'Close encryption')
  }],
  [/^A ends the secret chat$/u, async w => {
    const shown = await encryption(w)
    await press(shown, 'End secret chat')
    await press(shown.getByRole('alertdialog'), 'End it')
  }],
  [/^the open chat says it was ended$/u, async w => {
    await eventually(DEFAULT, async () => {
      const seen = await dialog(w, 'Encryption').textContent()
      return seen.includes('This chat was ended') || { seen }
    }, 'the chat was ended')
  }],
]
