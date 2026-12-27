// The sentences of scenarios/ui-only/shortcuts.feature: the keyboard's
// shortcuts and their settings (web/src/shortcuts.ts).
import { DEFAULT, eventually, stays } from '../world.mjs'

const settings = w => w.page.getByRole('dialog', { name: 'Settings', exact: true })
const row = (w, title) => settings(w).getByRole('listitem', { name: title, exact: true })

/** Waits for new keys in place of the shortcut's first, and presses them. */
const give = async (w, title, keys) => {
  await row(w, title).locator('button[aria-label^="Change "]').first().click()
  await row(w, title).getByRole('button', { name: `Stop waiting for keys: ${title}`, exact: true }).waitFor({ timeout: DEFAULT })
  await w.page.press(keys)
  await eventually(
    DEFAULT,
    async () => !(await row(w, title).textContent()).includes('Press keys'),
    'the new keys are taken',
  )
}

export const shortcutSteps = [
  [/^A presses "([^"]*)"$/u, async (w, a) => w.page.press(a.text(0))],
  [
    /^A presses "([^"]*)" in the message field$/u,
    async (w, a) => {
      // The one above is answered once it is there: a chat just opened may
      // still load its messages.
      if (a.text(0) === 'Control+ArrowUp') await eventually(DEFAULT, async () => (await w.thread()).messages.length > 0, 'the chat has messages')
      await w.field().click()
      await w.page.press(a.text(0))
    },
  ],
  [
    /^the chat list's search reads "([^"]*)"$/u,
    async (w, a) =>
      eventually(
        DEFAULT,
        async () => {
          const seen = await w.page.evaluate(() => document.querySelector('input[aria-label="Search chats"]')?.value)
          return seen === a.text(0) || { seen }
        },
        `the search reads ${a.text(0)}`,
      ),
  ],
  [
    /^the group "([^"]*)" is open$/u,
    async (w, a) => {
      const title = w.titleOf({ kind: 'group', name: a.text(0) })
      await eventually(DEFAULT, async () => (await w.openTitle()) === title, `${title} is open`)
    },
  ],
  [
    /^the composer answers nothing$/u,
    async w =>
      eventually(
        DEFAULT,
        async () => (await w.page.getByRole('button', { name: 'Cancel reply', exact: true }).count()) === 0,
        'no reply bar',
      ),
  ],
  [/^A gives the shortcut "([^"]*)" the keys "([^"]*)"$/u, async (w, a) => give(w, a.text(0), a.text(1))],
  [
    /^the shortcut "([^"]*)" says "([^"]*)"$/u,
    async (w, a) =>
      eventually(
        DEFAULT,
        async () => {
          const seen = await row(w, a.text(0)).textContent()
          return seen.includes(a.text(1)) || { seen }
        },
        `the shortcut says ${a.text(1)}`,
      ),
  ],
  [
    /^A puts back the usual keys of "([^"]*)"$/u,
    async (w, a) => row(w, a.text(0)).getByRole('button', { name: `Put back the usual keys: ${a.text(0)}`, exact: true }).click(),
  ],
  [
    /^A turns the shortcut "([^"]*)" off$/u,
    async (w, a) => row(w, a.text(0)).getByRole('switch', { name: `Use the shortcut: ${a.text(0)}`, exact: true }).click(),
  ],
  [
    /^A closes the settings$/u,
    async w => {
      await settings(w).getByRole('button', { name: 'Close settings', exact: true }).click()
      await settings(w).waitFor({ state: 'detached', timeout: DEFAULT })
    },
  ],
  [
    /^no dialog opens$/u,
    async w => stays(DEFAULT, async () => (await w.page.locator('[role=dialog]').count()) === 0, 'no dialog'),
  ],
]
