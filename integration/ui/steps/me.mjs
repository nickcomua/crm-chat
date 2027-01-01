// The sentences of scenarios/ui-only/me.feature: A's own card on top of
// Contacts and four accounts on one network (web/src/myCardView.ts,
// accountLabels.ts). The accounts are the mock's `own_account`.
import { readFile, readdir, writeFile } from 'node:fs/promises'
import { join } from 'node:path'

import { DEFAULT, eventually } from '../world.mjs'
import { closePanel, contactsOf, openPanel, toList } from './contacts.mjs'
import { messageAction } from './shared.mjs'

/** The first is the account every scenario has. */
const OWN = [
  { id: 'a', title: 'Ann', username: 'ann', numbers: ['+15550140'] },
  { id: 'a2', title: 'Ann Travels', username: 'ann_reads_and_travels_far', numbers: ['+15550141'] },
  { id: 'a3', title: 'Ann', username: '', numbers: ['+15550142'] },
  { id: 'a4', title: 'Ann Work', username: '', numbers: ['+15550100'] },
].map(own => ({ address: '', ...own }))

const digits = text => text.replace(/[^\d+]/gu, '')

const dialog = (w, name) => w.page.getByRole('dialog', { name, exact: true })
const button = (within, name) => within.getByRole('button', { name, exact: true })

/** A's own card, beside the list, or over it on a phone. */
const cardOf = w => contactsOf(w).getByRole('region', { name: 'Me', exact: true })

/** A driven browser may have no clipboard to read: what the page puts there is kept instead. */
const keepCopied = w =>
  w.page.evaluate(() => {
    globalThis.copiedText = ''
    Object.defineProperty(navigator, 'clipboard', {
      configurable: true,
      value: {
        writeText: async text => {
          globalThis.copiedText = text
        },
      },
    })
  })

const openCard = async w => {
  await openPanel(w)
  await contactsOf(w).getByRole('button', { name: /^Me, /u }).click()
  await cardOf(w).getByRole('list', { name: 'My accounts', exact: true }).waitFor({ timeout: DEFAULT })
}

/** The dialog with the ticks, without the rows that `off` picks. */
const giving = async (w, title, off = () => false) => {
  await button(cardOf(w), title).click()
  const card = dialog(w, title)
  await card.waitFor({ timeout: DEFAULT })
  const ticks = await card.getByRole('checkbox').evaluateAll(all => all.map(one => [one.getAttribute('aria-label'), one.getAttribute('aria-checked')]))
  if (ticks.length === 0 || ticks.some(([, on]) => on !== 'true')) throw new Error(`not everything is ticked at first: ${JSON.stringify(ticks)}`)
  for (const [name] of ticks) if (off(name)) await card.getByRole('checkbox', { name, exact: true }).click()
  return card
}

const sendToB = async (w, contact, off) => {
  const card = await giving(w, 'Send as contact card', off)
  await button(card, 'Send in a chat…').click()
  const picker = dialog(w, 'Send what was shared to')
  await picker.waitFor({ timeout: DEFAULT })
  await picker.getByRole('searchbox').fill('B')
  await picker.getByRole('button', { name: /^Send to B/u }).first().click()
  await picker.waitFor({ state: 'detached', timeout: DEFAULT })
  // The chat opens, for a last look: the contact first, the text in the field.
  if (contact) {
    const question = dialog(w, 'Send contact')
    await button(question, 'Send').click()
    await question.waitFor({ state: 'detached', timeout: DEFAULT })
  }
  await w.page.getByRole('button', { name: 'Send', exact: true }).click()
}

const filesIn = async (folder, name) => {
  for (const one of await readdir(folder, { withFileTypes: true }).catch(() => [])) {
    const path = join(folder, one.name)
    const found = one.isDirectory() ? await filesIn(path, name) : one.name === name ? path : undefined
    if (found !== undefined) return found
  }
  return undefined
}

const note = w => cardOf(w).getByRole('textbox', { name: 'Private note', exact: true })

export const meSteps = [
  [
    /^A has four accounts of A's own on the network$/u,
    async w => {
      if (w.started) throw new Error("A's accounts are set up before A starts the app")
      for (const own of OWN) await w.world('own_account', own)
    },
  ],
  [/^A opens A's own card$/u, async w => openCard(w)],
  [
    /^the card has the usernames and numbers of all four accounts$/u,
    async (w, a) => {
      const list = cardOf(w).getByRole('list', { name: 'My accounts', exact: true })
      const wanted = OWN.flatMap(({ username, numbers }) => [...(username === '' ? [] : [username]), ...numbers])
      await eventually(a.bound(), async () => {
        const text = (await list.textContent()) ?? ''
        const missing = wanted.filter(one => !text.includes(one) && !digits(text).includes(one))
        return missing.length === 0 || { seen: { missing } }
      }, 'every username and number is on the card')
      const names = await list.locator(':scope > li').evaluateAll(all => all.map(one => one.getAttribute('aria-label')))
      if (names.length !== OWN.length || new Set(names).size !== names.length) throw new Error(`accounts look the same: ${JSON.stringify(names)}`)
    },
  ],
  [
    /^A copies "([^"]*)" from the card$/u,
    async (w, a) => {
      await keepCopied(w)
      await button(cardOf(w), `Copy ${a.text(0)}`).click()
    },
  ],
  [
    /^the clipboard has "([^"]*)", and it is said$/u,
    async (w, a) => {
      await w.page.getByRole('status').filter({ hasText: 'Copied to clipboard' }).first().waitFor({ timeout: DEFAULT })
      const seen = await w.page.evaluate(() => globalThis.copiedText)
      if (seen !== a.text(0)) throw new Error(`copied: ${seen}`)
    },
  ],
  [
    /^A copies the card without "([^"]*)"$/u,
    async (w, a) => {
      await keepCopied(w)
      const card = await giving(w, 'Copy or share', name => digits(name).startsWith(digits(a.text(0))))
      await button(card, 'Copy').click()
      await card.waitFor({ state: 'detached', timeout: DEFAULT })
    },
  ],
  [
    /^the text copied has "([^"]*)" and not "([^"]*)"$/u,
    async (w, a) =>
      eventually(a.bound(), async () => {
        const seen = await w.page.evaluate(() => globalThis.copiedText)
        return (seen.includes(a.text(0)) && !digits(seen).includes(digits(a.text(1)))) || { seen }
      }, 'the text has what was ticked alone'),
  ],
  [
    /^A names the card "([^"]*)"$/u,
    async (w, a) => {
      await button(cardOf(w), 'Edit your name and photo').click()
      const form = dialog(w, 'Edit your name and photo')
      await form.getByRole('textbox', { name: 'Name', exact: true }).fill(a.text(0))
      await button(form, 'Save').click()
      await form.waitFor({ state: 'detached', timeout: DEFAULT })
      await cardOf(w).getByRole('heading', { name: a.text(0), exact: true }).waitFor({ timeout: DEFAULT })
    },
  ],
  [/^A sends the card to B$/u, async w => sendToB(w, true)],
  [/^A sends the card to B without its numbers$/u, async w => sendToB(w, false, name => /^\+[\d ]+, /u.test(name))],
  [
    /^B receives a message with "([^"]*)"$/u,
    async (w, a) =>
      eventually(a.bound(), async () => {
        const seen = (await w.peer('b', 'view', { chat: 'direct' })).messages.map(({ text }) => text)
        return seen.some(text => text?.includes(a.text(0))) || { seen }
      }, `B receives ${a.text(0)}`),
  ],
  [
    /^A saves the card as a file$/u,
    async w => {
      const card = await giving(w, 'Send as contact card')
      await button(card, 'Save as a file').click()
      await card.waitFor({ state: 'detached', timeout: DEFAULT })
    },
  ],
  [
    /^the file has the name "([^"]*)" and the number "([^"]*)"$/u,
    async (w, a) => {
      const folder = w.shell.dirs.downloads
      await eventually(a.bound(), async () => {
        const name = (await readdir(folder)).find(one => one.endsWith('.vcf'))
        if (name === undefined) return { seen: 'no file in Downloads' }
        const lines = (await readFile(join(folder, name), 'utf8')).split('\r\n')
        return (lines.includes(`FN:${a.text(0)}`) && lines.some(line => line.startsWith('TEL') && digits(line).endsWith(a.text(1)))) || { seen: lines }
      }, 'the file has the card')
    },
  ],
  [
    /^A notes "([^"]*)" on the card$/u,
    async (w, a) => {
      await note(w).fill(a.text(0))
      // Kept as it is left.
      await note(w).evaluate(el => el.blur())
      await w.calm(1_000)
    },
  ],
  [
    /^the card is named "([^"]*)" with the note "([^"]*)"$/u,
    async (w, a) => {
      await cardOf(w).getByRole('heading', { name: a.text(0), exact: true }).waitFor({ timeout: a.bound() })
      await eventually(a.bound(), async () => {
        const seen = await note(w).evaluate(el => el.value)
        return seen === a.text(1) || { seen }
      }, 'the note is there')
    },
  ],
  [
    /^an older app kept the contact "([^"]*)" with two accounts of A's own, B, and the note "([^"]*)"$/u,
    async (w, a) => {
      // The app writes its file once Contacts was read; then an older one's
      // stands in its place.
      await openPanel(w)
      await closePanel(w)
      await w.goOffline()
      const path = await filesIn(w.shell.dirs.data, '.people.json')
      if (path === undefined) throw new Error('no file of contacts')
      const network = w.pose
      const member = (chat, user, name) => ({ network, account: 'a', chat, user, name })
      const file = {
        version: 2,
        next: 1,
        contacts: [],
        people: [
          {
            id: 'p1',
            name: a.text(0),
            ownName: a.text(0),
            note: a.text(1),
            members: [member('a:own2', 'own-a2', 'Ann Travels'), member('a:own3', 'own-a3', 'Ann'), member('a:b', 'b', 'B')],
          },
        ],
      }
      await writeFile(path, JSON.stringify(file))
      await w.ensureShell()
      await w.chatList()
    },
  ],
  [
    /^A looks for B among the chats to forward to$/u,
    async w => {
      await toList(w)
      await w.peer('b', 'send', { chat: 'direct', text: 'for the others' })
      await messageAction(w, { text: 'for the others' }, 'Forward')
      await w.page.getByRole('searchbox', { name: /^Search/u }).last().fill('B')
    },
  ],
  [
    /^each of B's rows says as whom A writes there$/u,
    async (w, a) =>
      eventually(a.bound(), async () => {
        const rows = await w.page.getByRole('dialog').getByRole('listitem').evaluateAll(all => all.map(one => one.textContent ?? ''))
        const wanted = ['@ann', '@ann_reads_and_travels_far', '+15550142', '+15550100'].map(own => `you as ${own}`)
        const missing = wanted.filter(one => !rows.some(row => row.replaceAll(' ', '').endsWith(one.replaceAll(' ', ''))))
        return missing.length === 0 || { seen: { rows, missing } }
      }, 'the rows say as whom'),
  ],
]
