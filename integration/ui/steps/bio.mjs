// The sentences of scenarios/bio.feature, word for word the network half's
// (integration/networks/src/steps/bio.rs), and of scenarios/ui-only/
// bio.feature. A changes A's own bio in the page's panel (Settings →
// Accounts → "Bio of …"); B's side is the mock's: `person` is A as B sees
// them, `set_bio` B's own bio, `set_description` a group's.
import { mockChat } from '../sentence.mjs'
import { DEFAULT, eventually } from '../world.mjs'
import { accountsTab } from './ui-only.mjs'

const profileOf = w => w.page.getByRole('complementary', { name: 'Profile' })
const shown = w => profileOf(w).locator('.tg-bio-text')
const panel = w => w.page.getByRole('dialog', { name: 'Bio', exact: true })
const field = w => panel(w).getByRole('textbox', { name: 'Bio', exact: true })
const saveButton = w => panel(w).getByRole('button', { name: 'Save', exact: true })
const fieldText = w => field(w).evaluate(el => el.value)

const bSees = async w => (await w.peer('b', 'person', { user: 'a' })).bio ?? ''

const openProfile = async (w, chat) => {
  await w.open(chat)
  if ((await profileOf(w).count()) === 0) await w.page.getByRole('button', { name: 'Chat info' }).click()
  await profileOf(w).waitFor({ timeout: DEFAULT })
}

const closeProfile = async w => {
  const close = w.page.getByRole('button', { name: 'Close profile' })
  if ((await close.count()) > 0) await close.click()
}

/** Opens the panel with A's own bio, unless it is open. */
const openPanel = async w => {
  if ((await panel(w).count()) === 0) {
    const settings = await accountsTab(w)
    await settings.getByRole('button', { name: /^Bio of / }).first().click()
    await panel(w).waitFor({ timeout: DEFAULT })
  }
  await eventually(DEFAULT, async () => (await field(w).count()) > 0, "A's bio is loaded")
}

/** Closes the panel and the settings it was opened from. */
const closePanel = async w => {
  if ((await panel(w).count()) > 0) {
    await panel(w).getByRole('button', { name: 'Close bio', exact: true }).click()
    await panel(w).waitFor({ state: 'detached', timeout: DEFAULT })
  }
  const settings = w.page.getByRole('dialog', { name: 'Settings', exact: true })
  if ((await settings.count()) > 0) await settings.getByRole('button', { name: 'Close settings', exact: true }).click()
}

const write = async (w, text) => {
  await openPanel(w)
  await field(w).fill(text)
}

/** Saves, and waits until the network took it: the panel closes. */
const save = async w => {
  await saveButton(w).click()
  await eventually(
    DEFAULT,
    async () => {
      // One look: asking a panel that has just closed for its text waits.
      const open = await panel(w).allTextContents()
      return open.length === 0 || { seen: open }
    },
    'the bio is saved',
  )
  await closePanel(w)
}

const change = async (w, text) => {
  w.notes.bioBefore ??= await bSees(w)
  await openPanel(w)
  // The same text again is nothing to save.
  if ((await fieldText(w)) === text) return closePanel(w)
  await write(w, text)
  await save(w)
}

const bCheck = async (w, a, text) =>
  eventually(
    a.bound(),
    async () => {
      const now = await bSees(w)
      return now === text || { seen: now }
    },
    text === '' ? 'B sees no bio of A' : `B sees A's bio ${JSON.stringify(text)}`,
  )

/** The profile shows the text, once; the profile closes after. */
const profileSays = async (w, a, chat, text) => {
  await openProfile(w, chat)
  await eventually(
    a.bound(),
    async () => {
      const texts = await shown(w).allTextContents()
      // Emoji are pictures: their characters are the pictures' names.
      const plain = text.replace(/\p{Extended_Pictographic}/gu, '').trim()
      return (texts.length === 1 && texts[0].replace(/\p{Extended_Pictographic}/gu, '').trim() === plain) || { seen: texts }
    },
    `the profile says ${JSON.stringify(text)}, once`,
  )
  const emoji = [...text.matchAll(/\p{Extended_Pictographic}/gu)].length
  const pictures = await shown(w).locator('img').count()
  if (pictures !== emoji) throw new Error(`the bio has ${emoji} emoji and shows ${pictures} pictures`)
  await closeProfile(w)
}

/** How the bio is laid out in the profile. */
const layout = w =>
  shown(w).evaluate(el => {
    const profile = el.closest('.tg-profile')
    return {
      folded: el.scrollHeight > el.clientHeight + 1,
      wide: el.scrollWidth > el.clientWidth + 1 || profile.scrollWidth > profile.clientWidth + 1,
      text: el.textContent.length,
    }
  })

const folds = async (w, folded) =>
  eventually(
    DEFAULT,
    async () => {
      const now = await layout(w)
      return (now.folded === folded && !now.wide) || { seen: now }
    },
    folded ? 'the bio is folded and fits the profile' : 'the bio is whole and fits the profile',
  )

export const bioSteps = [
  [
    "B's bio is {text}",
    async (w, a) => {
      const before = await w.peer('b', 'set_bio', { text: a.text(0) })
      w.notes.bBioBefore ??= before
    },
  ],
  ["B's old bio is put back", async w => w.peer('b', 'set_bio', { text: w.notes.bBioBefore })],
  ['the profile of {chat} says {text}', async (w, a) => profileSays(w, a, a.chat(0), a.text(1))],
  ["A changes A's bio to {text}", async (w, a) => change(w, a.text(0))],
  ["A removes A's bio", async w => change(w, '')],
  ["A's old bio is put back", async w => change(w, w.notes.bioBefore)],
  [
    'A tries a bio one character too long',
    async w => {
      await openPanel(w)
      const limit = Number(/\/ (\d+)$/u.exec(await panel(w).locator('.tg-bio-length').textContent())?.[1])
      if (!(limit > 0)) throw new Error('the panel names no limit')
      await write(w, 'a'.repeat(limit + 1))
    },
  ],
  [
    'A is told the bio is too long',
    async w => {
      await eventually(
        DEFAULT,
        async () => {
          const text = await panel(w).textContent()
          return (text.includes('Too long by 1') && (!(await saveButton(w).isEnabled()))) || { seen: text }
        },
        'the panel says the bio is too long, and does not save it',
      )
      await closePanel(w)
    },
  ],
  [
    "A's bio is still {text}",
    async (w, a) => {
      await openPanel(w)
      const now = await fieldText(w)
      if (now !== a.text(0)) throw new Error(`A's bio is ${JSON.stringify(now)}`)
      await closePanel(w)
    },
  ],
  ['B sees the bio {text} of A', async (w, a) => bCheck(w, a, a.text(0))],
  ['B sees no bio of A', async (w, a) => bCheck(w, a, '')],
  [
    'the description of {chat} is {text}',
    async (w, a) => {
      const before = await w.peer('b', 'set_description', { chat: mockChat(a.chat(0)), text: a.text(1) })
      w.notes.descriptionBefore ??= before
    },
  ],
  [
    'the old description of {chat} is put back',
    async (w, a) => w.peer('b', 'set_description', { chat: mockChat(a.chat(0)), text: w.notes.descriptionBefore }),
  ],
]

const LINES = ['Tea and maps 🌱', 'A garden: ', 'and a river']

export const bioUiSteps = [
  [
    /^B's bio is on 3 lines with the link "([^"]*)"$/u,
    async (w, a) => w.peer('b', 'set_bio', { text: `${LINES[0]}\n${LINES[1]}${a.text(0)}\n${LINES[2]}` }),
  ],
  [/^B's bio is (\d+) characters without a space$/u, async (w, a) => w.peer('b', 'set_bio', { text: 'long'.repeat(a.n(0) / 4) })],
  [
    /^the profile shows the bio on 3 lines with the link "([^"]*)"$/u,
    async (w, a) =>
      eventually(
        DEFAULT,
        async () => {
          const seen = {
            text: await shown(w).innerText(),
            links: await shown(w).locator('a').evaluateAll(links => links.map(link => link.getAttribute('href'))),
            emoji: await shown(w).locator('img').count(),
          }
          return (seen.text.split('\n').length === 3 && seen.links.length === 1 && seen.links[0] === a.text(0) && seen.emoji === 1) || { seen }
        },
        'the bio has its lines, link and emoji',
      ),
  ],
  [/^the bio is folded and no wider than the profile$/u, async w => folds(w, true)],
  [/^the bio is shown whole and no wider than the profile$/u, async w => folds(w, false)],
  [
    /^A presses "(Show more|Show less)" in the profile$/u,
    async (w, a) => profileOf(w).getByRole('button', { name: a.text(0), exact: true }).click(),
  ],
  [
    /^A writes the bio "([^"]*)" and saves it$/u,
    async (w, a) => {
      w.notes.bioBefore ??= await bSees(w)
      await write(w, a.text(0))
      await saveButton(w).click()
    },
  ],
  [
    /^the bio field reads "([^"]*)"$/u,
    async (w, a) =>
      eventually(
        DEFAULT,
        async () => {
          const now = await fieldText(w)
          return now === a.text(0) || { seen: now }
        },
        'the field keeps what was written',
      ),
  ],
  [/^A saves the bio again$/u, save],
  [/^A writes a bio of (\d+) characters$/u, async (w, a) => write(w, 'a'.repeat(a.n(0)))],
  [
    /^the bio panel reads "([^"]*)" and (saves|does not save)$/u,
    async (w, a) =>
      eventually(
        DEFAULT,
        async () => {
          const seen = { length: await panel(w).locator('.tg-bio-length').textContent(), off: !(await saveButton(w).isEnabled()) }
          return (seen.length === a.text(0) && seen.off === (a.text(1) !== 'saves')) || { seen }
        },
        `the panel reads ${a.text(0)}`,
      ),
  ],
]
