// The steps of scenarios/ui-only/choices.feature: "Mute" and "Ghost mode",
// one entry each (web/src/muteMenu.ts, web/src/ghostView.ts), and the box for
// the others' copy of a message, which stays as it was left.
import { DEFAULT, eventually } from '../world.mjs'
import { messageAction } from './shared.mjs'

const B_ROW = { kind: 'direct' }
const menuOf = (w, name) => w.page.getByRole('menu', { name, exact: true })
const labels = within => within.locator('button').evaluateAll(all => all.map(one => (one.getAttribute('aria-label') ?? one.textContent).trim()))

const shut = async (w, name) => {
  for (let tries = 0; tries < 3 && (await menuOf(w, name).count()) > 0; tries += 1) await w.page.press('Escape')
  await eventually(DEFAULT, async () => (await menuOf(w, name).count()) === 0, `${name} closes`)
}

const chatMenu = async w => {
  if ((await w.openTitle()) === undefined) await w.open(B_ROW)
  await w.chatMenu()
  const menu = menuOf(w, 'Chat menu')
  await menu.waitFor({ timeout: DEFAULT })
  return menu
}

/** Opens an entry of a menu, and says which entries it brought. */
const behind = async (w, menu, name) => {
  const before = await labels(menu)
  await w.entry(name, menu).click()
  return eventually(DEFAULT, async () => {
    const now = await labels(menu)
    return now.length > before.length ? { ok: true, entries: now.filter(one => !before.includes(one)) } : { seen: now }
  }, `${name} opens`).then(({ entries }) => entries)
}

const same = (what, seen, wanted) => {
  if (JSON.stringify(seen) !== JSON.stringify(wanted)) throw new Error(`${what}: ${JSON.stringify(seen)}, not ${JSON.stringify(wanted)}`)
}

const ghostEntry = async w => w.entry('Ghost mode', await chatMenu(w))

/** Waits until the network said for whom the message can go. */
const deleteDialog = async (w, a) => {
  await messageAction(w, { text: a.text(0) }, 'Delete')
  const dialog = w.page.getByRole('dialog', { name: /^Delete message/ })
  await eventually(DEFAULT, async () => dialog.getByRole('button', { name: 'Delete', exact: true }).evaluateAll(all => all.some(one => !one.disabled)), 'the dialog says what the network allows')
  return { dialog, box: dialog.locator('input[type=checkbox]') }
}

const mayNotChoose = async (w, dialog) => {
  const said = (await dialog.textContent()) ?? ''
  if (!/goes for everyone|deleted for you only/.test(said)) throw new Error('the dialog has no box, and does not say for whom the message goes')
}

export const choiceSteps = [
  [
    /^the row's menu and the chat's menu have one entry for notifications, with what the network can behind it$/u,
    async w => {
      const can = await w.world('capabilities', {})
      const wanted = [
        ...(can.includes('muteFor') ? ['For an hour', 'Until…'] : []),
        'Until unmuted',
        ...(can.includes('noticeLevels') ? ['Sounds'] : []),
      ]
      const look = async (name, menu) => {
        const about = (await labels(menu)).filter(one => /mute|notif|sound/i.test(one))
        same(`${name}: what is about notifications`, about, ['Mute'])
        if (wanted.length > 1) same(`${name}: behind Mute`, await behind(w, menu, 'Mute'), wanted)
        else if ((await w.entry('Mute', menu).getAttribute('aria-haspopup')) !== null) throw new Error(`${name}: Mute opens a menu of one entry`)
        await shut(w, name)
      }
      await w.back()
      await w.rowMenu(B_ROW)
      await menuOf(w, 'Chat actions').waitFor({ timeout: DEFAULT })
      await look('Chat actions', menuOf(w, 'Chat actions'))
      await w.open(B_ROW)
      await look('Chat menu', await chatMenu(w))
    },
  ],
  [
    /^A mutes the chat with B until "([^"]*)" in the chat's menu$/u,
    async (w, a) => {
      await w.open(B_ROW)
      const menu = await chatMenu(w)
      await w.entry('Mute', menu).click()
      await w.entry('Until…', menu).click()
      const picker = w.page.getByRole('dialog', { name: 'Mute until', exact: true })
      await picker.getByRole('button', { name: a.text(0), exact: true }).click()
      await picker.waitFor({ state: 'detached', timeout: DEFAULT })
      await w.back()
    },
  ],
  [
    /^Mute in the row's menu of the channel "([^"]*)" offers a time only where the network takes one$/u,
    async (w, a) => {
      await w.back()
      await w.rowMenu({ kind: 'channel', name: a.text(0) })
      const menu = menuOf(w, 'Chat actions')
      await menu.waitFor({ timeout: DEFAULT })
      const opens = (await w.entry('Mute', menu).getAttribute('aria-haspopup')) === 'menu'
      if (w.pose === 'whatsapp') same('Mute opens more', opens, false)
      else same('behind Mute', (await behind(w, menu, 'Mute')).slice(0, 3), ['For an hour', 'Until…', 'Until unmuted'])
      await shut(w, 'Chat actions')
    },
  ],
  [
    /^A mutes the channel "([^"]*)" with the first choice there is$/u,
    async (w, a) => {
      await w.rowMenu({ kind: 'channel', name: a.text(0) })
      const menu = menuOf(w, 'Chat actions')
      await menu.waitFor({ timeout: DEFAULT })
      const mute = w.entry('Mute', menu)
      const opens = (await mute.getAttribute('aria-haspopup')) === 'menu'
      await mute.click()
      if (opens) await w.entry('For an hour', menu).click()
      await menu.waitFor({ state: 'detached', timeout: DEFAULT })
    },
  ],
  [
    /^A opens Mute in the chat's menu$/u,
    async w => {
      await w.open(B_ROW)
      await behind(w, await chatMenu(w), 'Mute')
    },
  ],
  [
    /^the chat's menu is open, and Mute in it is shut$/u,
    async w => {
      const mute = w.entry('Mute', menuOf(w, 'Chat menu'))
      await eventually(DEFAULT, async () => (await mute.getAttribute('aria-expanded')) === 'false', 'Mute is shut')
      await shut(w, 'Chat menu')
    },
  ],
  [
    /^the chat menu has one entry for ghost mode, set to "([^"]*)", with (.*)$/u,
    async (w, a) => {
      const menu = await chatMenu(w)
      const about = (await labels(menu)).filter(one => /ghost|with them/i.test(one))
      same('what is about ghost mode', about, ['Ghost mode'])
      const said = (await w.entry('Ghost mode', menu).textContent()) ?? ''
      if (!said.includes(a.text(0))) throw new Error(`Ghost mode says ${said}`)
      same('behind Ghost mode', await behind(w, menu, 'Ghost mode'), [...a.text(1).matchAll(/"([^"]*)"/gu)].map(([, one]) => one))
      await shut(w, 'Chat menu')
    },
  ],
  [
    /^A chooses "([^"]*)" for ghost mode in the chat's menu$/u,
    async (w, a) => {
      const menu = await chatMenu(w)
      await w.entry('Ghost mode', menu).click()
      await menu.getByRole('menuitemradio', { name: a.text(0), exact: true }).click()
      await menu.waitFor({ state: 'detached', timeout: DEFAULT })
    },
  ],
  [
    /^the chat menu says ghost mode is "([^"]*)"$/u,
    async (w, a) => {
      const line = await ghostEntry(w)
      await eventually(DEFAULT, async () => {
        const text = (await line.textContent()) ?? ''
        return text.includes(a.text(0)) || { seen: text }
      }, `the menu says ${a.text(0)}`)
      await shut(w, 'Chat menu')
    },
  ],
  [
    /^the Delete dialog of "([^"]*)" has the box for B's copy (ticked|not ticked), where A may choose$/u,
    async (w, a) => {
      const { dialog, box } = await deleteDialog(w, a)
      if ((await box.count()) === 0) await mayNotChoose(w, dialog)
      else {
        const ticked = await box.evaluate(el => el.checked)
        if (ticked !== (a.text(1) === 'ticked')) throw new Error(`the box is ${ticked ? '' : 'not '}ticked`)
      }
      await dialog.getByRole('button', { name: 'Cancel', exact: true }).click()
      await dialog.waitFor({ state: 'detached', timeout: DEFAULT })
    },
  ],
  [
    /^A deletes "([^"]*)" and leaves B's copy, where A may choose$/u,
    async (w, a) => {
      const { dialog, box } = await deleteDialog(w, a)
      if ((await box.count()) === 0) await mayNotChoose(w, dialog)
      else if (await box.evaluate(el => el.checked)) await box.click()
      await dialog.getByRole('button', { name: 'Delete', exact: true }).click()
      await dialog.waitFor({ state: 'detached', timeout: DEFAULT })
      await eventually(DEFAULT, async () => (await w.bubble(a.text(0))) === undefined, 'the message is gone')
    },
  ],
  [
    /^the question about deleting the chat with B has no box ticked$/u,
    async w => {
      const can = await w.world('capabilities', {})
      if (!can.includes('deleteChat')) return
      const menu = await chatMenu(w)
      await w.entry('Delete chat', menu).click()
      const dialog = w.page.getByRole('dialog', { name: 'Delete chat', exact: true })
      await dialog.waitFor({ timeout: DEFAULT })
      if (await dialog.locator('input[type=checkbox]').evaluateAll(all => all.some(one => one.checked))) throw new Error('a box is ticked')
      await dialog.getByRole('button', { name: 'Cancel', exact: true }).click()
      await dialog.waitFor({ state: 'detached', timeout: DEFAULT })
    },
  ],
]
