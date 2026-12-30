// The sentences of scenarios/ui-only/quiet-chats.feature: chats that hold
// only the network's own line, people never answered, and shared posts
// (web/src/shownChat.ts, crates/core/src/shown.rs). The mock's `talk`
// (crates/mock-network/src/shown.rs) has it know whether A ever answered.
import { closeSettings, settingsOf, settingsPage } from '../../settings-pages.mjs'
import { DEFAULT, eventually } from '../world.mjs'

const B_ROW = { kind: 'direct' }
// A chat's history is looked at 3 seconds after it is wanted, one at a time.
const LOOKED = 45_000

const row = w => w.page.locator('.tg-not-answered')
const list = w => w.page.locator('.tg-not-answered-list')

const says = async w => ((await row(w).count()) === 0 ? '' : (await row(w).first().textContent()).trim())

/** Settings → Chats, where a person finds it. */
const chatsPage = async w => {
  await w.back()
  if ((await settingsOf(w.page).count()) === 0) {
    await w.page.getByRole('button', { name: 'Menu', exact: true }).click()
    await w.choose('Settings')
  }
  return settingsPage(settingsOf(w.page), 'Chats')
}

const lever = (settings, name) => settings.getByRole('switch', { name, exact: true })

const setSwitch = async (w, name, on) => {
  const toggle = lever(await chatsPage(w), name)
  await toggle.waitFor({ timeout: DEFAULT })
  if (((await toggle.getAttribute('aria-checked')) === 'true') !== on) await toggle.click()
  await eventually(DEFAULT, async () => (await toggle.getAttribute('aria-checked')) === String(on), `${name} is ${on ? 'on' : 'off'}`)
  await closeSettings(w.page)
}

/** The network's switch among "Put people I never answered aside". */
const NETWORK = { telegram: 'Telegram', discord: 'Discord', instagram: 'Instagram', messenger: 'Messenger', linkedin: 'LinkedIn', googlemessages: 'Google Messages' }

const setAside = (w, on) => setSwitch(w, NETWORK[w.pose], on)

const waitsThere = async w => {
  await row(w).first().click()
  await list(w).waitFor({ timeout: DEFAULT })
  return list(w)
}

export const quietChatSteps = [
  ['the network tells whether A ever answered', async w => w.world('talk', { on: true })],
  ['the network does not tell whether A ever answered', async w => w.world('talk', { on: false })],
  [
    'the network writes {text} in the chat with B by itself',
    async (w, a) => w.world('service', { chat: 'direct', event: { _tag: 'Note', text: a.text(0) } }),
  ],
  [
    'B sent {text} {n} days ago',
    async (w, a) => {
      const away = a.n(1) * 86_400
      await w.world('clock', { advance: -away })
      await w.peer('b', 'send', { chat: 'direct', text: a.text(0) })
      await w.world('clock', { advance: away })
    },
  ],
  ['B shares a post without a word', async w => w.world('unshown', { chat: 'direct', name: 'Shared post' })],
  [
    'the chat with B goes from the chat list',
    async w =>
      eventually(
        LOOKED,
        async () => {
          await w.back()
          const seen = await w.row(B_ROW)
          return seen === undefined || { seen }
        },
        'the chat with B is in the list no more',
      ),
  ],
  // Not for a moment, either: from the page's start on.
  [
    'the chat with B never shows in the chat list',
    async w => {
      for (const end = Date.now() + 9_000; Date.now() < end; await new Promise(done => setTimeout(done, 50))) {
        const seen = await w.row(B_ROW)
        if (seen !== undefined) throw new Error(`the chat with B showed: ${JSON.stringify(seen)}`)
      }
      if ((await w.rows()).length === 0) throw new Error('no chat shows at all')
    },
  ],
  [
    'the chat with B stays in the chat list',
    // Longer than a look at its history takes to begin and to end.
    async w => {
      const there = async () => {
        await w.back()
        const seen = await w.row(B_ROW)
        return seen !== undefined || { seen: (await w.rows()).map(({ title }) => title) }
      }
      await eventually(DEFAULT, there, 'the chat with B is in the list')
      for (const end = Date.now() + 9_000; Date.now() < end; await new Promise(done => setTimeout(done, 500))) {
        if ((await there()) !== true) throw new Error('the chat with B went from the list')
      }
    },
  ],
  [
    'the chat list says {text} in one quiet row',
    async (w, a) =>
      eventually(
        LOOKED,
        async () => {
          await w.back()
          const seen = await says(w)
          return seen === a.text(0) || { seen }
        },
        `the row says ${a.text(0)}`,
      ),
  ],
  [
    'no row of people not answered is in the chat list',
    async w =>
      eventually(
        LOOKED,
        async () => {
          await w.back()
          const seen = await says(w)
          return seen === '' || { seen }
        },
        'no such row',
      ),
  ],
  [
    'A opens B from the people not answered',
    async w => {
      await w.back()
      if ((await list(w).count()) === 0) await waitsThere(w)
      await list(w).getByRole('listitem').getByRole('button').first().click()
      await eventually(DEFAULT, async () => (await w.openTitle()) === 'B', 'the chat with B is open')
    },
  ],
  [
    'A shows B among the chats for good',
    async w => {
      await w.back()
      if ((await list(w).count()) === 0) await waitsThere(w)
      await list(w).getByRole('button', { name: 'Show B in chats', exact: true }).click()
      await list(w).getByText('Nobody waits here', { exact: true }).waitFor({ timeout: DEFAULT })
      await list(w).getByRole('button', { name: 'Back to chats', exact: true }).click()
      await list(w).waitFor({ state: 'detached', timeout: DEFAULT })
    },
  ],
  [
    'A deletes the chat with B from the people not answered',
    async w => {
      await w.back()
      if ((await list(w).count()) === 0) await waitsThere(w)
      await list(w).getByRole('button', { name: 'Delete the chat with B', exact: true }).click()
      const dialog = w.page.getByRole('dialog', { name: 'Delete chat', exact: true })
      await dialog.waitFor({ timeout: DEFAULT })
      await dialog.getByRole('button', { name: /^Delete/u }).last().click()
      await dialog.waitFor({ state: 'detached', timeout: DEFAULT })
    },
  ],
  ['A has people never answered put aside', async w => setAside(w, true)],
  ['A has people never answered left among the chats', async w => setAside(w, false)],
  ['A turns the setting {text} on', async (w, a) => setSwitch(w, a.text(0), true)],
  ['A turns the setting {text} off', async (w, a) => setSwitch(w, a.text(0), false)],
  [
    'the setting {text} is {text}',
    async (w, a) => {
      const toggle = lever(await chatsPage(w), a.text(0))
      const wanted = String(a.text(1) === 'on')
      await eventually(DEFAULT, async () => (await toggle.getAttribute('aria-checked')) === wanted, `it is ${a.text(1)}`)
      await closeSettings(w.page)
    },
  ],
  [
    'people never answered are {text} on this network',
    async (w, a) => {
      const toggle = lever(await chatsPage(w), NETWORK[w.pose])
      const wanted = String(a.text(0) === 'put aside')
      await eventually(DEFAULT, async () => (await toggle.getAttribute('aria-checked')) === wanted, a.text(0))
      await closeSettings(w.page)
    },
  ],
  [
    'the chat with B is found by the search for {text}',
    async (w, a) => {
      await w.back()
      await w.page.getByRole('searchbox', { name: 'Search chats' }).fill(a.text(0))
      await eventually(DEFAULT, async () => (await w.row(B_ROW)) !== undefined || { seen: (await w.rows()).map(({ title }) => title) }, 'the search finds B')
      await w.back()
    },
  ],
  [
    'the row of the chat with B says a day, not a time',
    async w =>
      eventually(
        DEFAULT,
        async () => {
          await w.back()
          const seen = (await w.row(B_ROW))?.meta
          return /^(?:Mon|Tue|Wed|Thu|Fri|Sat|Sun|\d{1,2} [A-Z][a-z]{2}|\d\d\/\d\d\/\d\d)$/u.test(seen ?? '') || { seen }
        },
        'the day',
      ),
  ],
]
