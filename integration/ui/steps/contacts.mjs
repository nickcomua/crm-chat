// The person's contacts in the UI half (web/src/addressBookView.ts): the shared
// sentences of scenarios/match-contacts.feature (spread into shared.mjs's
// bindings) and the UI-only ones of scenarios/ui-only/contacts.feature.
// Contacts come in as a .vcf file through Settings → Contacts' own file
// input, as a person picks one; the phone's address book is the Android
// app's and is not driven here. B's number is the mock's (B_PHONE in
// crates/mock-network).
import { writeFile } from 'node:fs/promises'
import { join } from 'node:path'

import { settingsPage } from '../../settings-pages.mjs'
import { DEFAULT, eventually, stays } from '../world.mjs'

export const B_PHONE = '+1 555 0102'

/** B's number, or the third account's where that one plays B. */
export const phoneOfB = w => (w.b === 'c' ? '+1 555 0103' : B_PHONE)
const B_ROW = { kind: 'direct' }

const vcf = cards =>
  cards.map(([name, phone]) => `BEGIN:VCARD\r\nVERSION:3.0\r\nFN:${name}\r\nTEL;TYPE=CELL:${phone}\r\nEND:VCARD\r\n`).join('')

/** Settings, open on its Contacts page. */
const contactsTab = async w => {
  const settings = w.page.getByRole('dialog', { name: 'Settings', exact: true })
  if ((await settings.count()) === 0) {
    await closePanel(w)
    await w.back()
    await w.page.getByRole('button', { name: 'Menu', exact: true }).first().click()
    await w.entry('Settings').click()
  }
  return settingsPage(settings, 'Contacts')
}

const closeSettings = async w => {
  const settings = w.page.getByRole('dialog', { name: 'Settings', exact: true })
  if ((await settings.count()) === 0) return
  await settings.getByRole('button', { name: 'Close settings', exact: true }).click()
  await settings.waitFor({ state: 'detached', timeout: DEFAULT })
}

/** B among those the network knows. */
const knownB = (w, panel) => panel.getByRole('button', { name: new RegExp(`^${w.titleOf(B_ROW)} on `) })

const panelOf = w => w.page.getByRole('dialog', { name: 'Contacts', exact: true })

const closePanel = async w => {
  const panel = panelOf(w)
  if ((await panel.count()) === 0) return
  await panel.getByRole('button', { name: 'Close', exact: true }).click()
  await panel.waitFor({ state: 'detached', timeout: DEFAULT })
}

/** The Contacts panel, from the main menu, read anew. */
const openPanel = async w => {
  await closeSettings(w)
  await closePanel(w)
  await w.back()
  await w.page.getByRole('button', { name: 'Menu', exact: true }).first().click()
  await w.entry('Contacts').click()
  const panel = panelOf(w)
  await panel.waitFor({ timeout: DEFAULT })
  return panel
}

/** Picks a .vcf file of these cards in Settings → Contacts. */
const importCards = async (w, cards) => {
  const settings = await contactsTab(w)
  const path = join(w.options.profile, `contacts-${Date.now()}.vcf`)
  await writeFile(path, vcf(cards))
  await settings.locator('input[type=file][aria-label="Import a .vcf file"]').setInputFiles([path])
  await settings.getByRole('status').filter({ hasText: /contacts? added|No new contacts/ }).first().waitFor({ timeout: DEFAULT })
  await closeSettings(w)
}

const matchingSwitch = settings => settings.getByRole('switch', { name: /^Find contacts on / }).first()

const setMatching = async (w, on) => {
  const settings = await contactsTab(w)
  const toggle = matchingSwitch(settings)
  await toggle.waitFor({ timeout: DEFAULT })
  if (((await toggle.getAttribute('aria-checked')) === 'true') !== on) await toggle.click()
  await eventually(DEFAULT, async () => (await toggle.getAttribute('aria-checked')) === String(on), `the switch is ${on ? 'on' : 'off'}`)
  await closeSettings(w)
}

/** The switch of the Google Messages account whose phone has the contacts. */
const setPhoneBook = async (w, on) => {
  const settings = await contactsTab(w)
  const toggle = settings.getByRole('switch', { name: /^Contacts of / })
  await toggle.waitFor({ timeout: DEFAULT })
  if (((await toggle.getAttribute('aria-checked')) === 'true') !== on) await toggle.click()
  await eventually(DEFAULT, async () => (await toggle.getAttribute('aria-checked')) === String(on), `the switch is ${on ? 'on' : 'off'}`)
  await closeSettings(w)
}

/** Whether the panel shows the contact as found on the network as B. */
const foundAsB = async (w, name) => {
  const card = panelOf(w).getByRole('listitem', { name: `Contact: ${name}`, exact: true })
  if ((await card.count()) === 0) return { seen: `no contact ${name}` }
  const labels = await card.getByRole('button').evaluateAll(buttons => buttons.map(b => b.getAttribute('aria-label') ?? ''))
  const found = labels.filter(label => label.startsWith(`${name} is on `))
  return { ok: found.some(label => label.endsWith(` as ${w.titleOf(B_ROW)}`)), found, seen: labels }
}

/** The sentences the network half shares. */
export const contactsShared = [
  [
    "A has the contacts {text} with B's number and {text} with the number {text}",
    async (w, a) =>
      importCards(w, [
        [a.text(0), B_PHONE],
        [a.text(1), a.text(2)],
      ]),
  ],
  ['A lets the network look for its contacts', async w => setMatching(w, true)],
  [
    'the contact {text} is found on the network as B',
    async (w, a) => {
      await openPanel(w)
      await eventually(a.bound(), async () => foundAsB(w, a.text(0)), `${a.text(0)} is found as B`)
    },
  ],
  [
    'the contact {text} is not found on the network',
    async (w, a) => {
      await openPanel(w)
      await stays(
        a.bound(),
        async () => {
          const shown = await foundAsB(w, a.text(0))
          return shown.found !== undefined && shown.found.length === 0 ? true : { seen: shown.found ?? shown.seen }
        },
        `${a.text(0)} is not found`,
      )
    },
  ],
]

/** The UI-only sentences of scenarios/ui-only/contacts.feature. */
export const contactSteps = [
  [
    'A begins a new group',
    async w => {
      await w.page.getByRole('button', { name: 'Menu', exact: true }).click()
      await w.entry('New group').click()
      await w.page.getByRole('dialog', { name: 'New group', exact: true }).waitFor({ timeout: DEFAULT })
    },
  ],
  [
    'it offers B as one A writes to most',
    async w =>
      w.page
        .getByRole('dialog', { name: 'New group', exact: true })
        .getByRole('list', { name: 'You write to most', exact: true })
        .getByRole('checkbox', { name: w.titleOf({ kind: 'direct' }), exact: true })
        .waitFor({ timeout: DEFAULT }),
  ],
  [
    /^A imports the contacts "([^"]*)" with the number "([^"]*)" and "([^"]*)" with the number "([^"]*)"$/u,
    async (w, a) =>
      importCards(w, [
        [a.text(0), a.text(1)],
        [a.text(2), a.text(3)],
      ]),
  ],
  [
    /^the Contacts panel lists "([^"]*)" and "([^"]*)"$/u,
    async (w, a) => {
      const panel = await openPanel(w)
      for (const name of [a.text(0), a.text(1)]) {
        await panel.getByRole('listitem', { name: `Contact: ${name}`, exact: true }).waitFor({ timeout: a.bound() })
      }
    },
  ],
  [
    /^the Contacts panel lists B on the network$/u,
    async (w, a) => {
      const panel = await openPanel(w)
      await knownB(w, panel).waitFor({ timeout: a.bound() })
      if ((await knownB(w, panel).count()) !== 1) throw new Error('B is listed more than once')
    },
  ],
  [
    /^a search in it for "([^"]*)" says that there is nobody$/u,
    async (w, a) => {
      const search = panelOf(w).getByRole('searchbox', { name: 'Search contacts', exact: true })
      await search.fill(a.text(0))
      await panelOf(w).getByText('Nobody by that name').waitFor({ timeout: DEFAULT })
      await search.fill('')
    },
  ],
  [
    /^A opens B in the Contacts panel$/u,
    async w => {
      await knownB(w, panelOf(w)).click()
      await panelOf(w).waitFor({ state: 'detached', timeout: DEFAULT })
    },
  ],
  [
    /^the Contacts panel lists C only where the network has a contact list that needs no switch$/u,
    async (w, a) => {
      const can = await w.world('capabilities', {})
      const wanted = can.includes('contacts') && !can.includes('phoneBook')
      const panel = await openPanel(w)
      await knownB(w, panel).waitFor({ timeout: a.bound() })
      const there = async () => ((await panel.getByRole('button', { name: /^C on / }).count()) === 1) === wanted
      await eventually(a.bound(), there, `C is ${wanted ? '' : 'not '}listed`)
      await stays(2_000, there, `C is ${wanted ? '' : 'not '}listed`)
    },
  ],
  [
    /^the Contacts panel lists B only where the network does not call it a bot$/u,
    async (w, a) => {
      const wanted = !['telegram', 'discord'].includes(w.pose)
      const panel = await openPanel(w)
      const there = async () => ((await knownB(w, panel).count()) === 1) === wanted
      await eventually(a.bound(), there, `B is ${wanted ? '' : 'not '}listed`)
      await stays(2_000, there, `B is ${wanted ? '' : 'not '}listed`)
    },
  ],
  [
    /^the Contacts panel lists no contacts$/u,
    async (w, a) => {
      const panel = await openPanel(w)
      await stays(a.bound(), async () => (await panel.getByRole('listitem', { name: /^Contact: / }).count()) === 0, 'no contacts are listed')
    },
  ],
  [
    /^A's phone has the contacts "([^"]*)" and "([^"]*)"$/u,
    async (w, a) =>
      w.second.world('phone_book', {
        cards: [0, 1].map(i => ({ name: a.text(i), phones: [`+1 555 017${i}`] })),
      }),
  ],
  [/^A takes in the contacts of the phone$/u, async w => setPhoneBook(w, true)],
  [/^A takes the contacts of the phone out again$/u, async w => setPhoneBook(w, false)],
  [
    /^the open Contacts panel lists "([^"]*)" and not "([^"]*)"$/u,
    async (w, a) => {
      const card = name => panelOf(w).getByRole('listitem', { name: `Contact: ${name}`, exact: true })
      await card(a.text(0)).waitFor({ timeout: a.bound() })
      await card(a.text(1)).waitFor({ state: 'detached', timeout: a.bound() })
    },
  ],
  [/^A forgets the imported contacts$/u, async w => {
    const settings = await contactsTab(w)
    await settings.getByRole('button', { name: 'Forget imported files', exact: true }).click()
    await eventually(DEFAULT, async () => (await settings.getByText('0 contacts on this device').count()) > 0, 'the contacts are forgotten')
    await closeSettings(w)
  }],
  [/^the switch to find contacts on the network is off$/u, async (w, a) => {
    const settings = await contactsTab(w)
    await eventually(a.bound(), async () => (await matchingSwitch(settings).getAttribute('aria-checked')) === 'false', 'the switch is off')
    await closeSettings(w)
  }],
  [/^A stops the network looking for its contacts$/u, async w => setMatching(w, false)],
  [/^A opens the contact "([^"]*)" on the network$/u, async (w, a) => {
    const panel = await openPanel(w)
    const card = panel.getByRole('listitem', { name: `Contact: ${a.text(0)}`, exact: true })
    await card.getByRole('button', { name: new RegExp(`^${a.text(0).replace(/[.*+?^${}()|[\]\\]/g, '\\$&')} is on `) }).first().click()
    await panel.waitFor({ state: 'detached', timeout: DEFAULT })
  }],
]
