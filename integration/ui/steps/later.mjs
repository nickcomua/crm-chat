// The steps of scenarios/ui-only/later.feature: reminders and snoozed chats
// (web/src/later.ts, desktop/src/later.rs). The mock build's clock for them
// can be moved on (`test_advance_clock`, desktop/src/mock.rs), and it says
// which reminders it notified of (`test_shown_reminders`).
import { DEFAULT, eventually, stays } from '../world.mjs'

const B_ROW = { kind: 'direct' }

const invoke = (w, command, args) =>
  w.page.evaluate(([name, given]) => globalThis.__TAURI_INTERNALS__.invoke(name, given), [command, args ?? {}])

const pick = async (w, dialog, choice) => {
  const open = w.page.getByRole('dialog', { name: dialog })
  await open.getByRole('button', { name: choice, exact: true }).click()
  await eventually(DEFAULT, async () => (await open.count()) === 0, `${dialog} closes`)
  // Kept by the shell, before a step that restarts the app.
  await w.calm(500)
}

const fromRow = async (w, entry, dialog, choice) => {
  await w.rowMenu(B_ROW)
  await w.entry(entry, w.page.getByRole('menu', { name: 'Chat actions' })).click()
  await pick(w, dialog, choice)
}

const listed = async w => (await w.rows()).some(row => row.title === w.titleOf(B_ROW))

const reminded = async (w, text) => {
  const shown = async () => (await invoke(w, 'test_shown_reminders')).filter(one => one.title === w.titleOf(B_ROW) && one.text === text)
  await eventually(DEFAULT, async () => (await shown()).length === 1 || { seen: await invoke(w, 'test_shown_reminders') }, 'the reminder is notified of')
  await stays(2_000, async () => (await shown()).length === 1, 'the reminder comes once')
}

const dueRow = w => w.page.locator('.tg-due')

export const laterSteps = [
  [
    /^A writes "([^"]*)" to B, to be sent in 1 hour$/u,
    async (w, a) => {
      await w.open(B_ROW)
      await w.type(a.text(0))
      await w.page.getByRole('button', { name: 'Send', exact: true }).click({ button: 'right' })
      await w.choose('Send later')
      await pick(w, 'Send later', 'In 1 hour')
    },
  ],
  [
    /^the chat with B shows no message "([^"]*)" yet$/u,
    async (w, a) => stays(2_000, async () => (await w.bubble(a.text(0))) === undefined, 'nothing was sent yet'),
  ],
  [/^the chat list says a message was not sent$/u, async w => (await w.back(), w.page.locator('.tg-unsent').waitFor({ timeout: DEFAULT }))],
  [
    /^A sends the text that was not sent now$/u,
    async w => {
      await w.page.locator('.tg-unsent').click()
      const list = w.page.getByRole('dialog', { name: 'Reminders and snoozed chats' })
      await list.getByRole('button', { name: 'Send now', exact: true }).click()
      await list.getByRole('button', { name: 'Close', exact: true }).click()
    },
  ],
  [/^A snoozes the chat with B until a new message$/u, async w => fromRow(w, 'Snooze', 'Snooze chat', 'Until a new message')],
  [/^A snoozes the chat with B for 1 hour$/u, async w => fromRow(w, 'Snooze', 'Snooze chat', 'In 1 hour')],
  [/^the chat with B is in the chat list again$/u, async w => eventually(DEFAULT, () => listed(w), 'B is in the list')],
  [
    /^A unsnoozes the chat with B from the list of snoozed chats$/u,
    async w => {
      await w.page.getByRole('button', { name: 'Menu', exact: true }).click()
      await w.choose('Reminders and snoozed')
      const list = w.page.getByRole('dialog', { name: 'Reminders and snoozed chats' })
      await list.getByRole('button', { name: 'Unsnooze', exact: true }).click()
      await list.getByRole('button', { name: 'Close', exact: true }).click()
    },
  ],
  [
    /^A asks to be reminded of "([^"]*)" in 1 hour$/u,
    async (w, a) => {
      await eventually(DEFAULT, async () => (await w.bubble(a.text(0))) !== undefined, 'the message shows')
      await w.messageMenu((await w.bubble(a.text(0))).id)
      await w.choose('Remind me')
      await pick(w, 'Remind me', 'In 1 hour')
    },
  ],
  [/^A asks to be reminded of the chat with B in 1 hour$/u, async w => fromRow(w, 'Remind me', 'Remind me', 'In 1 hour')],
  [
    /^(\d+) minutes pass for the app$/u,
    async (w, a) => {
      await invoke(w, 'test_advance_clock', { seconds: a.n(0) * 60 })
      // The page's own timer keeps the real time.
      await w.page.evaluate(() => {
        document.dispatchEvent(new CustomEvent('crm:later'))
      })
    },
  ],
  [/^no reminder has come$/u, async w => stays(2_000, async () => (await invoke(w, 'test_shown_reminders')).length === 0, 'no reminder yet')],
  [/^a notification reminds A of "([^"]*)" once$/u, async (w, a) => reminded(w, a.text(0))],
  [/^a notification reminds A of the chat with B once$/u, async w => reminded(w, '')],
  [/^the chat list says a reminder is due$/u, async w => (await w.back(), eventually(DEFAULT, async () => (await dueRow(w).count()) === 1, 'the due row shows'))],
  [
    /^A opens the due reminder$/u,
    async w => {
      await dueRow(w).click()
      await w.page.getByRole('dialog', { name: 'Reminders and snoozed chats' }).getByRole('button', { name: 'Open', exact: true }).first().click()
    },
  ],
  [
    /^the message "([^"]*)" shows highlighted after the reminder$/u,
    async (w, a) =>
      eventually(
        DEFAULT,
        async () => {
          const { messages } = await w.thread()
          return messages.some(m => m.jumped && m.text === a.text(0)) || { seen: messages.filter(m => m.jumped).map(m => m.text) }
        },
        'the message shows highlighted',
      ),
  ],
  [/^no reminder is due any more$/u, async w => eventually(DEFAULT, async () => (await dueRow(w).count()) === 0, 'the due row goes')],
]
