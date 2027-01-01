// The sentences of scenarios/ui-only/who.feature: a name or a picture,
// wherever it is, opens the profile of whoever it is of, and Back returns to
// where it was (web/src/who.ts, docs/plans/usability.md). Every such button
// has `data-who`; C is the mock's third account, who has no chat with A.
import { writeFile } from 'node:fs/promises'
import { join } from 'node:path'

import { settingsPage } from '../../settings-pages.mjs'
import { parseChat, parseMsg } from '../sentence.mjs'
import { DEFAULT, eventually } from '../world.mjs'
import { B_PHONE, contactPage, contactsOf, toList } from './contacts.mjs'
import { bubbleOf } from './shared.mjs'

const profile = w => w.page.locator('.tg-profile')
const nameIn = (within, name) => within.locator('[data-who]').filter({ hasText: name }).first()
const dialog = (w, name) => w.page.getByRole('dialog', { name, exact: true })

/** The profile shown, and that it is all there: whose, and no longer loading. */
const shows = (w, name, bound = DEFAULT) =>
  eventually(
    bound,
    async () => {
      const shown = (await profile(w).locator('.tg-profile-name').allTextContents()).join('|')
      const waits = await profile(w).getByText('Loading…').count()
      return (shown === name && waits === 0) || { seen: shown === '' ? 'no profile' : shown }
    },
    `the profile of ${name} shows`,
  )

const line = (w, text) => w.page.locator('.tg-open-chat .tg-service').filter({ hasText: text }).last()

export const whoSteps = [
  [
    'C is in the group {text}',
    async (w, a) => w.world('membership', { chat: { group: a.text(0) }, user: 'c', member: true }),
  ],
  ['C sends {text} in the group {text}', async (w, a) => w.peer('c', 'send', { chat: { group: a.text(1) }, text: a.text(0) })],
  [
    'A presses the name over {text} in {chat}',
    async (w, a) => {
      await w.open(a.chat(1))
      const bubble = await bubbleOf(w, parseMsg(`"${a.text(0)}"`))
      await w.bubbleLocator(bubble.id).locator('.tg-sender').click()
    },
  ],
  [/^the profile of (A|B|C) shows$/u, async (w, a) => shows(w, a.text(0), a.bound())],
  [
    /^the profile has no Back, only a cross$/u,
    async w => {
      if ((await profile(w).getByRole('button', { name: 'Back', exact: true }).count()) > 0) throw new Error('it has a Back')
      await profile(w).getByRole('button', { name: 'Close profile', exact: true }).waitFor({ timeout: DEFAULT })
    },
  ],
  [
    /^A goes back from the profile$/u,
    async w => profile(w).getByRole('button', { name: 'Back', exact: true }).click(),
  ],
  [/^A closes the profile$/u, async w => profile(w).getByRole('button', { name: 'Close profile', exact: true }).click()],
  [
    /^the focus is on (B|C)'s name$/u,
    async (w, a) =>
      eventually(
        DEFAULT,
        async () => {
          const at = await w.page.evaluate(() => {
            const el = document.activeElement
            return { who: el?.getAttribute('data-who') !== null, text: el?.textContent ?? '', tag: el?.tagName }
          })
          return (at.who && at.text.includes(a.text(0))) || { seen: at }
        },
        'the name has the focus',
      ),
  ],
  [
    /^A writes to them from the profile$/u,
    async w => profile(w).getByRole('button', { name: 'Message', exact: true }).first().click(),
  ],
  [/^C's chat is open$/u, async w => eventually(DEFAULT, async () => (await w.openTitle()) === 'C', "C's chat is open")],
  [
    /^A presses (B|C)'s name among the members$/u,
    async (w, a) => nameIn(w.page.getByRole('list', { name: 'Members', exact: true }), a.text(0)).click(),
  ],
  [
    /^A opens who reacted to (.+)$/u,
    async (w, a) => {
      const bubble = await bubbleOf(w, parseMsg(a.text(0)))
      await w.messageMenu(bubble.id)
      await w.choose('Reactions')
      await dialog(w, 'Reactions').waitFor({ timeout: DEFAULT })
    },
  ],
  [
    /^A opens who voted "([^"]*)" in the poll "([^"]*)"$/u,
    async (w, a) => {
      await w.page.locator('.tg-message').filter({ hasText: a.text(1) }).last().getByRole('button', { name: `Who voted for ${a.text(0)}`, exact: true }).click()
      await dialog(w, a.text(0)).waitFor({ timeout: DEFAULT })
    },
  ],
  [
    /^A presses (B|C)'s name in the list "([^"]*)"$/u,
    async (w, a) => nameIn(dialog(w, a.text(1)), a.text(0)).click(),
  ],
  [
    /^the list "([^"]*)" is there again$/u,
    async (w, a) => {
      await dialog(w, a.text(0)).waitFor({ timeout: DEFAULT })
      if ((await profile(w).count()) > 0) throw new Error('the profile is still open')
    },
  ],
  [
    /^A presses (B|C)'s name in the line "([^"]*)"$/u,
    async (w, a) => {
      await line(w, a.text(1)).waitFor({ timeout: DEFAULT })
      await nameIn(line(w, a.text(1)), a.text(0)).click()
    },
  ],
  [
    /^A presses "([^"]*)" in the line "([^"]*)"$/u,
    async (w, a) => line(w, a.text(1)).getByRole('button', { name: a.text(0) }).click(),
  ],
  [
    'A chooses the profile of B in the menu of {msg}',
    async (w, a) => {
      const bubble = await bubbleOf(w, parseMsg(a.text(0)))
      await w.messageMenu(bubble.id)
      await w.choose('Profile of B')
    },
  ],
  [
    'A chooses View profile in the menu of the row of {chat}',
    async (w, a) => {
      await w.rowMenu(parseChat(a.text(0)))
      await w.choose('View profile')
    },
  ],
  [
    /^A has (\d+) contacts and then "([^"]*)" with B's number$/u,
    async (w, a) => {
      const cards = Array.from({ length: a.n(0) }, (_, at) => [`Ann ${String(at + 10)}`, `+1 555 02${String(at + 10)}`])
      const path = join(w.options.profile, 'many-contacts.vcf')
      await writeFile(
        path,
        [...cards, [a.text(1), B_PHONE]]
          .map(([name, phone]) => `BEGIN:VCARD\r\nVERSION:3.0\r\nFN:${name}\r\nTEL;TYPE=CELL:${phone}\r\nEND:VCARD\r\n`)
          .join(''),
      )
      await w.ensureShell()
      await w.chatList()
      await w.page.getByRole('button', { name: 'Menu', exact: true }).first().click()
      await w.entry('Settings').click()
      const settings = dialog(w, 'Settings')
      await settingsPage(settings, 'Contacts')
      await settings.locator('input[type=file][aria-label="Import contacts from a file"]').setInputFiles([path])
      await settings.getByRole('status').filter({ hasText: /contacts? added/ }).first().waitFor({ timeout: DEFAULT })
      await settings.getByRole('button', { name: 'Close settings', exact: true }).click()
    },
  ],
  [
    /^A opens the contact "([^"]*)" far down the list$/u,
    async (w, a) => {
      const row = await scrolledTo(w, a.text(0))
      if ((await scrolled(w)) <= 0) throw new Error('the list does not scroll')
      // Where the row is, not how far the list says it is scrolled: that
      // changes as rows are measured, and the rows stay in their place.
      await eventually(
        DEFAULT,
        async () => {
          const was = w.notes.row?.top
          w.notes.row = { name: a.text(0), top: await topOf(row) }
          return was === w.notes.row.top || { seen: w.notes.row }
        },
        'the list stands still',
      )
      await row.click()
      await contactPage(w).getByRole('heading', { name: a.text(0), exact: true }).waitFor({ timeout: DEFAULT })
    },
  ],
  [
    /^A presses B's account on the contact page$/u,
    async w => nameIn(contactPage(w).getByRole('list', { name: 'Accounts', exact: true }), 'B').click(),
  ],
  [
    /^the page of the contact "([^"]*)" shows$/u,
    async (w, a) => contactPage(w).getByRole('heading', { name: a.text(0), exact: true }).waitFor({ timeout: DEFAULT }),
  ],
  [
    /^the list of contacts is scrolled as it was$/u,
    async w => {
      await toList(w)
      const { name, top } = w.notes.row
      const row = contactsOf(w).getByRole('button', { name: new RegExp(`^${name}(,|$)`, 'u') }).first()
      await eventually(
        DEFAULT,
        async () => {
          const now = (await row.count()) === 0 ? undefined : await topOf(row)
          return (now !== undefined && Math.abs(now - top) < 3) || { seen: [now, top] }
        },
        'its row is where it was',
      )
    },
  ],
  [
    /^A presses (B|C)'s name among the requests$/u,
    async (w, a) => {
      await w.back()
      await w.page.getByRole('button', { name: /^Message requests, /u }).first().click()
      await nameIn(w.page.locator('.tg-requests-list'), a.text(0)).click()
    },
  ],
  [
    /^A opens the story of B and presses B's name$/u,
    async w => {
      await w.back()
      await w.page.getByRole('button', { name: 'Stories of B', exact: true }).first().click()
      const viewer = dialog(w, 'Stories')
      await viewer.waitFor({ timeout: DEFAULT })
      await nameIn(viewer, 'B').click()
    },
  ],
  [
    /^B's story waits, paused$/u,
    async w => {
      const viewer = dialog(w, 'Stories')
      await viewer.getByRole('button', { name: 'Play', exact: true }).waitFor({ timeout: DEFAULT })
    },
  ],
  [
    /^A reaches B's name over "([^"]*)" with the keyboard and presses Enter$/u,
    async (w, a) => {
      const bubble = await bubbleOf(w, parseMsg(`"${a.text(0)}"`))
      await w.bubbleLocator(bubble.id).locator('.tg-sender').evaluate(el => {
        if (el.tabIndex < 0) throw new Error('the keyboard passes it by')
        el.focus()
      })
      await w.page.press('Enter')
    },
  ],
  [
    /^A presses the mention "([^"]*)" in (.+)$/u,
    async (w, a) => {
      const bubble = await bubbleOf(w, parseMsg(a.text(1)))
      await w.bubbleLocator(bubble.id).locator('.tg-text').getByText(a.text(0)).first().click()
    },
  ],
]

/** The list of Contacts, which draws only the rows in view. */
const list = w => contactsOf(w).getByRole('list', { name: 'Contacts', exact: true })

const topOf = row => row.evaluate(el => Math.round(el.getBoundingClientRect().top))

/** How far it is scrolled. */
const scrolled = w =>
  list(w).evaluate(el => {
    for (let at = el; at !== null; at = at.parentElement) if (at.scrollTop > 0) return at.scrollTop
    return Math.max(0, ...[...el.querySelectorAll('*')].map(node => node.scrollTop))
  })

/** Someone's row, scrolled to as far as it takes. */
const scrolledTo = async (w, name) => {
  const row = contactsOf(w).getByRole('button', { name: new RegExp(`^${name}(,|$)`, 'u') }).first()
  await eventually(
    DEFAULT,
    async () => {
      if ((await row.count()) > 0) return true
      await list(w).evaluate(el => {
        let at = el
        while (at !== null && at.scrollHeight <= at.clientHeight + 1) at = at.parentElement
        at?.scrollBy(0, at.clientHeight / 2)
      })
      return { seen: 'not drawn yet' }
    },
    `the row of ${name} shows`,
  )
  await row.evaluate(el => el.scrollIntoView({ block: 'center' }))
  return row
}
