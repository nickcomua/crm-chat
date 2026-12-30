// The person's contacts in the UI half (web/src/contactsPage.ts): the shared
// sentences of scenarios/match-contacts.feature (spread into shared.mjs's
// bindings) and the UI-only ones of scenarios/ui-only/contacts.feature.
// Contacts come in as a .vcf file through Settings → Contacts' own file
// input, as a person picks one; the phone's address book is the Android
// app's and is not driven here. B's number is the mock's (B_PHONE in
// crates/mock-network).
import { writeFile } from 'node:fs/promises'
import { join } from 'node:path'

import { settingsPage } from '../../settings-pages.mjs'
import { DEFAULT, NETWORK_NAMES, eventually, stays } from '../world.mjs'

export const B_PHONE = '+1 555 0102'

/** B's number, or the third account's where that one plays B. */
export const phoneOfB = w => (w.b === 'c' ? '+1 555 0103' : B_PHONE)
const B_ROW = { kind: 'direct' }

const NETWORKS = new Set(Object.values(NETWORK_NAMES))

const vcf = cards =>
  cards.map(([name, phone]) => `BEGIN:VCARD\r\nVERSION:3.0\r\nFN:${name}\r\nTEL;TYPE=CELL:${phone}\r\nEND:VCARD\r\n`).join('')

/** Settings, open on its Contacts page. */
export const contactsTab = async w => {
  const settings = w.page.getByRole('dialog', { name: 'Settings', exact: true })
  if ((await settings.count()) === 0) {
    await closePanel(w)
    await w.back()
    await w.page.getByRole('button', { name: 'Menu', exact: true }).first().click()
    await w.entry('Settings').click()
  }
  return settingsPage(settings, 'Contacts')
}

export const closeSettings = async w => {
  const settings = w.page.getByRole('dialog', { name: 'Settings', exact: true })
  if ((await settings.count()) === 0) return
  await settings.getByRole('button', { name: 'Close settings', exact: true }).click()
  await settings.waitFor({ state: 'detached', timeout: DEFAULT })
}

const escaped = text => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')

/** Contacts, over the whole window: everyone on the left, the chosen one beside it, or over it on a phone. */
export const contactsOf = w => w.page.getByRole('dialog', { name: 'Contacts', exact: true })

/** The open contact's own page. */
export const contactPage = w => contactsOf(w).getByRole('region', { name: 'Contact', exact: true })

/** Someone's row: "Name", or "Name, Telegram, WhatsApp" with accounts. */
const rowOf = (w, name) => contactsOf(w).getByRole('button', { name: new RegExp(`^${escaped(name)}(,|$)`, 'u') })

/** The same, only with an account. */
const onNetwork = (w, name) => contactsOf(w).getByRole('button', { name: new RegExp(`^${escaped(name)}, `, 'u') })

/** B among those the network knows. */
const knownB = w => onNetwork(w, w.titleOf(B_ROW))

/** On a phone the contact's page is over the list: back to it. */
export const toList = async w => {
  const back = contactsOf(w).getByRole('button', { name: 'Back', exact: true })
  if ((await back.count()) > 0 && (await back.first().isVisible())) await back.first().click()
}

export const closePanel = async w => {
  const panel = contactsOf(w)
  if ((await panel.count()) === 0) return
  await toList(w)
  await panel.getByRole('button', { name: 'Close contacts', exact: true }).click()
  await panel.waitFor({ state: 'detached', timeout: DEFAULT })
}

/** Contacts, from the main menu, read anew. */
export const openPanel = async w => {
  await closeSettings(w)
  await closePanel(w)
  await w.back()
  await w.page.getByRole('button', { name: 'Menu', exact: true }).first().click()
  await w.entry('Contacts').click()
  const panel = contactsOf(w)
  await panel.waitFor({ timeout: DEFAULT })
  return panel
}

/** The list as it stays: a search has narrowed it, and no row moves under the press. */
const settledRows = async w => {
  let before
  await eventually(DEFAULT, async () => {
    const seen = (await contactsOf(w).locator('.contact-row').evaluateAll(all => all.map(one => `${one.getAttribute('aria-label')} ${one.getBoundingClientRect().top}`))).join('|')
    const same = seen !== '' && seen === before
    before = seen
    return same || { seen }
  }, 'the list stands still')
}

/** Someone's own page, from their row. */
export const openContact = async (w, name) => {
  await settledRows(w)
  await rowOf(w, name).first().click()
  await contactPage(w).getByRole('heading', { name, exact: true }).waitFor({ timeout: DEFAULT })
}

/** Picks a .vcf file of these cards in Settings → Contacts. */
const importCards = async (w, cards) => {
  w.notes.cards = [...(w.notes.cards ?? []), ...cards.map(([name]) => name)]
  const settings = await contactsTab(w)
  const path = join(w.options.profile, `contacts-${Date.now()}.vcf`)
  await writeFile(path, vcf(cards))
  await settings.locator('input[type=file][aria-label="Import contacts from a file"]').setInputFiles([path])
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

/** The list draws only what is in view: a search brings somebody there. */
export const searchFor = (w, text) => contactsOf(w).getByRole('searchbox', { name: 'Search contacts', exact: true }).fill(text)

/**
 * The names of the accounts on the open contact's page: what a row says beside
 * the network, a username, a number and as whom A writes; nothing of these
 * where the account is called as the contact is.
 */
export const accountNames = async w => {
  const page = contactPage(w)
  const rows = await page
    .getByRole('list', { name: 'Accounts', exact: true })
    .locator('[data-who]')
    .evaluateAll(all => all.map(one => [...one.querySelectorAll(':scope > span:last-child > span')].map(line => line.textContent ?? '')))
  if (rows.length === 0) return []
  const heading = (await page.getByRole('heading').evaluateAll(all => all.map(one => one.textContent ?? ''))).find(text => text !== 'Contact') ?? ''
  const other = part => !NETWORKS.has(part) && !/^(@|\+\d|you as |Connected by )/u.test(part)
  return rows.map(lines => lines.flatMap(line => line.split(' · ')).find(other) ?? heading)
}

/** Whether the contact has B's account of the network, by the row and its page. */
const foundAsB = async (w, name) => {
  await searchFor(w, name)
  if ((await rowOf(w, name).count()) === 0) return { seen: `no contact ${name}` }
  const found = await onNetwork(w, name).count()
  if (found === 0) return { ok: false, found, seen: 'on no network' }
  await openContact(w, name)
  const names = await accountNames(w)
  await toList(w)
  await searchFor(w, '')
  return { ok: names.includes(w.titleOf(B_ROW)), found, seen: names }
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
          return shown.found === 0 ? true : { seen: shown.seen }
        },
        `${a.text(0)} is not found`,
      )
    },
  ],
]

/** The open contact's first account: the chat there. */
const writeTo = w =>
  contactPage(w)
    .getByRole('list', { name: 'Accounts', exact: true })
    .getByRole('button', { name: /^Write on /u })
    .first()
    .click()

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
      await openPanel(w)
      for (const name of [a.text(0), a.text(1)]) await rowOf(w, name).waitFor({ timeout: a.bound() })
    },
  ],
  [
    /^the Contacts panel lists B on the network$/u,
    async (w, a) => {
      await openPanel(w)
      await knownB(w).waitFor({ timeout: a.bound() })
      if ((await knownB(w).count()) !== 1) throw new Error('B is listed more than once')
    },
  ],
  [
    /^a search in it for "([^"]*)" says that there is nobody$/u,
    async (w, a) => {
      const search = contactsOf(w).getByRole('searchbox', { name: 'Search contacts', exact: true })
      await search.fill(a.text(0))
      await contactsOf(w).getByText('Nobody by that name').waitFor({ timeout: DEFAULT })
      await search.fill('')
    },
  ],
  [
    /^A opens B in the Contacts panel$/u,
    async w => {
      await openContact(w, w.titleOf(B_ROW))
      await writeTo(w)
      await contactsOf(w).waitFor({ state: 'detached', timeout: DEFAULT })
    },
  ],
  [
    /^the Contacts panel lists C only where the network has a contact list that needs no switch$/u,
    async (w, a) => {
      const can = await w.world('capabilities', {})
      const wanted = can.includes('contacts') && !can.includes('phoneBook')
      await openPanel(w)
      await knownB(w).waitFor({ timeout: a.bound() })
      const there = async () => ((await onNetwork(w, 'C').count()) === 1) === wanted
      await eventually(a.bound(), there, `C is ${wanted ? '' : 'not '}listed`)
      await stays(2_000, there, `C is ${wanted ? '' : 'not '}listed`)
    },
  ],
  [
    /^the Contacts panel lists B only where the network does not call it a bot$/u,
    async (w, a) => {
      const wanted = !['telegram', 'discord'].includes(w.pose)
      await openPanel(w)
      const there = async () => ((await knownB(w).count()) === 1) === wanted
      await eventually(a.bound(), there, `B is ${wanted ? '' : 'not '}listed`)
      await stays(2_000, there, `B is ${wanted ? '' : 'not '}listed`)
    },
  ],
  [
    /^the Contacts panel lists none of them$/u,
    async (w, a) => {
      await openPanel(w)
      const none = async () => {
        for (const name of w.notes.cards) if ((await rowOf(w, name).count()) > 0) return { seen: name }
        return true
      }
      await eventually(a.bound(), none, 'none of the contacts is listed')
      await stays(2_000, none, 'none of the contacts is listed')
    },
  ],
  [
    /^A's phone has the contacts "([^"]*)" and "([^"]*)"$/u,
    async (w, a) => {
      w.notes.cards = [...(w.notes.cards ?? []), a.text(0), a.text(1)]
      await w.second.world('phone_book', {
        cards: [0, 1].map(i => ({ name: a.text(i), phones: [`+1 555 017${i}`] })),
      })
    },
  ],
  [/^A takes in the contacts of the phone$/u, async w => setPhoneBook(w, true)],
  [/^A takes the contacts of the phone out again$/u, async w => setPhoneBook(w, false)],
  [
    /^the open Contacts panel lists "([^"]*)" and not "([^"]*)"$/u,
    async (w, a) => {
      await rowOf(w, a.text(0)).waitFor({ timeout: a.bound() })
      await rowOf(w, a.text(1)).waitFor({ state: 'detached', timeout: a.bound() })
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
  [
    /^the contact "([^"]*)" is found on the network$/u,
    async (w, a) => {
      await openPanel(w)
      await onNetwork(w, a.text(0)).waitFor({ timeout: a.bound() })
    },
  ],
  [
    /^the chat with B is open under the name "([^"]*)"$/u,
    async (w, a) =>
      eventually(a.bound(), async () => (await w.openTitle()) === a.text(0) || { seen: await w.openTitle() }, 'the chat is open by that name'),
  ],
  [/^A stops the network looking for its contacts$/u, async w => setMatching(w, false)],
  [/^A opens the contact "([^"]*)" on the network$/u, async (w, a) => {
    await openPanel(w)
    await openContact(w, a.text(0))
    await writeTo(w)
    await contactsOf(w).waitFor({ state: 'detached', timeout: DEFAULT })
  }],
]
