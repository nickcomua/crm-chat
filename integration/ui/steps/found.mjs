// The sentences of scenarios/found.feature, word for word the network
// half's (integration/networks/src/steps/found.rs): the panels of
// web/src/asideView.ts, opened from where a person opens them.
import { bubbleOf, messageAction, sendInvite } from './shared.mjs'
import { DEFAULT, eventually } from '../world.mjs'
import { accountsTab } from './ui-only.mjs'

export const dialog = (w, name) => w.page.getByRole('dialog', { name, exact: true })
const LISTS = 'Mentions and kept messages'

/** Waits until the panel has what it asked for. */
export const ready = async panel => {
  await panel.waitFor({ timeout: DEFAULT })
  await eventually(DEFAULT, async () => (await panel.getAttribute('aria-busy')) === 'false', 'the panel is loaded')
}

export const close = async panel => {
  if ((await panel.count()) === 0) return
  await panel.getByRole('button', { name: 'Close', exact: true }).click()
  await panel.waitFor({ state: 'detached', timeout: DEFAULT })
}

/** Presses the form's button; the panel closes once the network took it. */
export const submit = async (panel, name) => {
  await panel.getByRole('button', { name, exact: true }).click()
  await panel.waitFor({ state: 'detached', timeout: DEFAULT })
}

// The lists of messages out of their chats.

const openList = async (w, tab) => {
  await w.back()
  await w.page.getByRole('button', { name: 'Menu', exact: true }).click()
  await w.entry(LISTS).click()
  const panel = dialog(w, LISTS)
  await ready(panel)
  const chosen = panel.getByRole('tab', { name: tab, exact: true })
  if ((await chosen.getAttribute('aria-selected')) !== 'true') await chosen.click()
  await ready(panel)
  return panel
}

const listed = (panel, text) => panel.locator('.tg-noted').filter({ hasText: text })

/** The list is read when the panel opens: it is opened again until it fits. */
const isListed = (tab, there) => async (w, a) =>
  eventually(
    a.bound(),
    async () => {
      const panel = await openList(w, tab)
      const found = await listed(panel, a.text(0)).count()
      const rows = await panel.locator('.tg-noted').allTextContents()
      await close(panel)
      return found > 0 === there || { seen: rows }
    },
    `${JSON.stringify(a.text(0))} is ${there ? '' : 'not '}in the list ${tab}`,
  )

const takeOff = tab => async (w, a) => {
  const panel = await openList(w, tab)
  await listed(panel, a.text(0)).getByRole('button', { name: 'Take off this list' }).click()
  await listed(panel, a.text(0)).waitFor({ state: 'detached', timeout: DEFAULT })
  await close(panel)
}

// What a chat tells of.

const openNotices = async (w, chat) => {
  await w.back()
  await w.rowMenu(chat)
  await w.entry('Notifications…', w.page.getByRole('menu', { name: 'Chat actions' })).click()
  const panel = dialog(w, 'Notifications')
  await ready(panel)
  return panel
}

const level = (panel, name) => panel.getByRole('radio', { name, exact: true })

const setLevel = name => async (w, a) => {
  const panel = await openNotices(w, a.chat(0))
  await level(panel, name).click()
  await eventually(DEFAULT, async () => (await level(panel, name).getAttribute('aria-checked')) === 'true', `${name} is chosen`)
  await close(panel)
}

const hasLevel = name => async (w, a) => {
  const panel = await openNotices(w, a.chat(0))
  await eventually(a.bound(), async () => (await level(panel, name).getAttribute('aria-checked')) === 'true', `${name} holds`)
  await close(panel)
}

// The own status.

const KINDS = { online: 'Online', away: 'Away', busy: 'Do not disturb', hidden: 'Hidden' }

const kindIn = (panel, word) => {
  const name = KINDS[word]
  if (name === undefined) throw new Error(`no status is called ${word}`)
  return panel.getByRole('radio', { name: new RegExp(`^${name}`, 'u') })
}

const openStatus = async w => {
  const settings = await accountsTab(w)
  await settings.getByRole('button', { name: /^Status of / }).first().click()
  const panel = w.page.getByRole('dialog', { name: /^Status of / })
  await ready(panel)
  return panel
}

const closeSettings = async w => {
  const settings = dialog(w, 'Settings')
  if ((await settings.count()) > 0) await settings.getByRole('button', { name: 'Close settings', exact: true }).click()
}

// A note on a person.

const openNote = async w => {
  await w.open({ kind: 'direct' })
  const profile = w.page.getByRole('complementary', { name: 'Profile' })
  if ((await profile.count()) === 0) await w.page.getByRole('button', { name: 'Chat info' }).click()
  await profile.getByRole('button', { name: 'Note', exact: true }).click()
  const panel = w.page.getByRole('dialog', { name: /^Note on / })
  await ready(panel)
  return panel
}

const noteField = panel => panel.getByRole('textbox', { name: 'Note', exact: true })

export const closeProfile = async w => {
  const button = w.page.getByRole('button', { name: 'Close profile' })
  if ((await button.count()) > 0) await button.click()
}

// The own name in one group.

const nameField = panel => panel.getByRole('textbox', { name: 'Your name here', exact: true })

const openOwnName = async (w, group) => {
  await w.open({ kind: 'group', name: group })
  const profile = w.page.getByRole('complementary', { name: 'Profile' })
  if ((await profile.count()) === 0) await w.page.getByRole('button', { name: 'Chat info' }).click()
  await profile.getByRole('button', { name: 'Your name here', exact: true }).click()
  const panel = w.page.getByRole('dialog', { name: /^Your name in / })
  await ready(panel)
  return panel
}

// What a group plans.

const openPlans = async (w, group) => {
  await w.open({ kind: 'group', name: group })
  const profile = w.page.getByRole('complementary', { name: 'Profile' })
  if ((await profile.count()) === 0) await w.page.getByRole('button', { name: 'Chat info' }).click()
  await profile.getByRole('button', { name: 'Events', exact: true }).click()
  const panel = dialog(w, 'Events')
  await ready(panel)
  return panel
}

const planned = (panel, title) => panel.locator('.tg-planned').filter({ hasText: title })
const comeButton = row => row.getByRole('button', { name: /nterested/ })

const comes = come => async (w, a) => {
  const panel = await openPlans(w, a.text(1))
  const button = comeButton(planned(panel, a.text(0)))
  if (((await button.getAttribute('aria-pressed')) === 'true') !== come) await button.click()
  await ready(panel)
  await close(panel)
  await closeProfile(w)
}

const isComing = come => async (w, a) => {
  const panel = await openPlans(w, a.text(1))
  const row = planned(panel, a.text(0))
  await eventually(a.bound(), async () => (await comeButton(row).getAttribute('aria-pressed')) === String(come), `A ${come ? 'comes' : 'does not come'}`)
  await row.getByText(`${come ? 1 : 0} interested`, { exact: true }).waitFor({ timeout: DEFAULT })
  await close(panel)
  await closeProfile(w)
}

/** Tomorrow, as a date field takes it. */
const tomorrow = w =>
  w.page.evaluate(() => {
    const at = new Date(Date.now() + 86_400_000)
    const pad = value => String(value).padStart(2, '0')
    return `${at.getFullYear()}-${pad(at.getMonth() + 1)}-${pad(at.getDate())}`
  })

export const foundSteps = [
  [
    'A plans the event {text} at {text} in the group {text}',
    async (w, a) => {
      const plans = await openPlans(w, a.text(2))
      await plans.getByRole('button', { name: 'New event', exact: true }).click()
      const panel = dialog(w, 'New event')
      await panel.getByRole('textbox', { name: 'Name of the event', exact: true }).fill(a.text(0))
      await panel.getByLabel('Start date', { exact: true }).fill(await tomorrow(w))
      await panel.getByLabel('Start time', { exact: true }).fill('18:00')
      await panel.getByLabel('End time', { exact: true }).fill('20:00')
      await panel.getByRole('textbox', { name: 'Where (may be empty)', exact: true }).fill(a.text(1))
      await submit(panel, 'Create')
      const made = dialog(w, 'Events')
      await ready(made)
      await close(made)
      await closeProfile(w)
    },
  ],
  [
    'the group {text} plans {text} at {text}',
    async (w, a) => {
      const panel = await openPlans(w, a.text(0))
      const row = planned(panel, a.text(1))
      await row.getByText(a.text(2), { exact: true }).waitFor({ timeout: a.bound() })
      await row.getByText(/18:00|6:00/).waitFor({ timeout: DEFAULT })
      await close(panel)
      await closeProfile(w)
    },
  ],
  [
    'B finds {text} among the plans of the group {text}',
    async (w, a) => {
      const plans = await w.world('plans', { chat: { group: a.text(1) } })
      if (!plans.includes(a.text(0))) throw new Error(`the group plans ${JSON.stringify(plans)}`)
    },
  ],
  ['A comes to {text} in the group {text}', comes(true)],
  ['A does not come to {text} in the group {text}', comes(false)],
  ['A is among those who come to {text} in the group {text}', isComing(true)],
  ['A is not among those who come to {text} in the group {text}', isComing(false)],
  ['{msg} is among the mentions of A', isListed('Mentions', true)],
  ['{msg} is not among the mentions of A', isListed('Mentions', false)],
  ['A takes {msg} off the mentions', takeOff('Mentions')],
  [
    'A keeps the message {msg}',
    async (w, a) => {
      await bubbleOf(w, a.msg(0))
      await messageAction(w, a.msg(0), 'Keep')
    },
  ],
  ['{msg} is among what A kept', isListed('Kept', true)],
  ['{msg} is not among what A kept', isListed('Kept', false)],
  ['A keeps {msg} no longer', takeOff('Kept')],
  ['A wants to hear of {chat} only when mentioned', setLevel('Only mentions of me')],
  ['A wants to hear of everything in {chat}', setLevel('All messages')],
  ['{chat} tells A only of mentions', hasLevel('Only mentions of me')],
  ['{chat} tells A of everything', hasLevel('All messages')],
  [
    'A mutes {chat} for an hour',
    async (w, a) => {
      const panel = await openNotices(w, a.chat(0))
      await panel.getByRole('button', { name: 'For 1 hour', exact: true }).click()
      await panel.getByRole('button', { name: 'Unmute', exact: true }).waitFor({ timeout: DEFAULT })
      await close(panel)
    },
  ],
  [
    'A is to be shown as {text} with the words {text}',
    async (w, a) => {
      const panel = await openStatus(w)
      await kindIn(panel, a.text(0)).click()
      await panel.getByRole('textbox', { name: 'Status text', exact: true }).fill(a.text(1))
      await submit(panel, 'Save')
      await closeSettings(w)
    },
  ],
  [
    "A's own status is {text} with the words {text}",
    async (w, a) => {
      const panel = await openStatus(w)
      await eventually(
        a.bound(),
        async () => {
          const on = await kindIn(panel, a.text(0)).getAttribute('aria-checked')
          const words = await panel.getByRole('textbox', { name: 'Status text', exact: true }).inputValue()
          return (on === 'true' && words === a.text(1)) || { seen: { on, words } }
        },
        `the status reads ${a.text(0)} with ${JSON.stringify(a.text(1))}`,
      )
      await close(panel)
      await closeSettings(w)
    },
  ],
  [
    'A gives itself the note {text}',
    async (w, a) => {
      const panel = await openStatus(w)
      await panel.getByRole('textbox', { name: 'Status text', exact: true }).fill(a.text(0))
      await submit(panel, 'Save')
      await closeSettings(w)
    },
  ],
  [
    "A's own note is {text}",
    async (w, a) => {
      const panel = await openStatus(w)
      await eventually(
        a.bound(),
        async () => {
          const words = await panel.getByRole('textbox', { name: 'Status text', exact: true }).inputValue()
          return words === a.text(0) || { seen: words }
        },
        `the note reads ${JSON.stringify(a.text(0))}`,
      )
      await close(panel)
      await closeSettings(w)
    },
  ],
  [
    'A notes {text} on B',
    async (w, a) => {
      const panel = await openNote(w)
      await noteField(panel).fill(a.text(0))
      await submit(panel, 'Save')
      await closeProfile(w)
    },
  ],
  [
    "A's note on B reads {text}",
    async (w, a) => {
      const panel = await openNote(w)
      await eventually(
        a.bound(),
        async () => {
          const now = await noteField(panel).inputValue()
          return now === a.text(0) || { seen: now }
        },
        `the note reads ${JSON.stringify(a.text(0))}`,
      )
      await close(panel)
      await closeProfile(w)
    },
  ],
  [
    'A goes by {text} in the group {text}',
    async (w, a) => {
      const panel = await openOwnName(w, a.text(1))
      await nameField(panel).fill(a.text(0))
      await submit(panel, 'Save')
      await closeProfile(w)
    },
  ],
  [
    "A's name in the group {text} is {text}",
    async (w, a) => {
      const panel = await openOwnName(w, a.text(0))
      const now = await nameField(panel).inputValue()
      await close(panel)
      await closeProfile(w)
      if (now !== a.text(1)) throw new Error(`the name reads ${JSON.stringify(now)}`)
    },
  ],
  [
    'A starts the thread {text} in {chat} with {text}',
    async (w, a) => {
      await w.open(a.chat(1))
      await w.chatMenu()
      await w.entry('New thread', w.page.getByRole('menu', { name: 'Chat menu', exact: true })).click()
      const panel = dialog(w, 'New thread')
      await panel.waitFor({ timeout: DEFAULT })
      await panel.getByRole('textbox', { name: 'Name of the thread', exact: true }).fill(a.text(0))
      await panel.getByRole('textbox', { name: 'Text', exact: true }).fill(a.text(2))
      await submit(panel, 'Start')
    },
  ],
  [
    'the forum {text} has the thread {text}',
    async (w, a) => {
      await w.back()
      await w.open({ kind: 'topic', name: a.text(1), forum: a.text(0) })
    },
  ],
  ["A opens B's invite to the forum {text}", async (w, a) => sendInvite(w, a.text(0))],
  [
    'the invite leads to the forum {text}',
    async (w, a) => {
      const panel = dialog(w, 'Invite link')
      await panel.getByText(a.text(0), { exact: true }).first().waitFor({ timeout: a.bound() })
      await w.page.keyboard.press('Escape')
      if ((await panel.count()) > 0) await panel.getByRole('button', { name: /^(Cancel|Close)$/ }).first().click()
    },
  ],
]
