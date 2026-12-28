// The sentences of scenarios/ui-only/mistakes.feature: Undo, what was
// refused, and what asks first (web/src/undo.ts, web/src/overlays.ts).
import { DEFAULT, eventually } from '../world.mjs'

const B_ROW = { kind: 'direct' }
const undo = w => w.page.getByRole('button', { name: 'Undo', exact: true })
const failure = w => w.page.locator('.tg-error')
const listed = async w => (await w.rows()).some(row => row.title === w.titleOf(B_ROW) && w.ours(row))

const waits = async w => (await w.page.locator('.tg-chat-info').innerText()).includes('Waiting for network')

export const mistakeSteps = [
  [/^the header of the open chat says it waits for the network$/u, async w => eventually(60_000, () => waits(w), 'the header says so')],
  [/^the header of the open chat says so no more$/u, async w => eventually(60_000, async () => !(await waits(w)), 'the header is as before')],
  [/^the page offers Undo for the chat put away$/u, async w => {
    await undo(w).waitFor({ timeout: DEFAULT })
    if (await listed(w)) throw new Error('the chat is still in the list')
  }],
  [/^A presses Undo$/u, async w => undo(w).click()],
  [/^the page offers no Undo$/u, async w => eventually(DEFAULT, async () => (await undo(w).count()) === 0, 'there is no Undo')],
  [/^the network refuses A's next archiving$/u, async w => w.world('refuse', { what: 'archive', error: 'The network said no' })],
  [/^what went wrong stands under the header of the chat with B$/u, async w =>
    eventually(
      DEFAULT,
      async () => {
        const at = await w.page.evaluate(() => ({
          header: document.querySelector('.tg-open-chat header')?.getBoundingClientRect().bottom,
          error: document.querySelector('.tg-error')?.getBoundingClientRect().top,
        }))
        return (at.header != null && at.error != null && at.error >= at.header) || { seen: at }
      },
      'the header is whole',
    )],
  [/^what went wrong covers no folder of the chat list$/u, async w =>
    eventually(
      DEFAULT,
      async () => {
        const at = await w.page.evaluate(() => {
          const box = el => {
            const { left, right, top, bottom } = el.getBoundingClientRect()
            return { left, right, top, bottom }
          }
          const error = document.querySelector('.tg-error')
          return { error: error === null ? undefined : box(error), folders: [...document.querySelectorAll('.tg-tab')].map(box) }
        })
        const { error, folders } = at
        const over = error == null || folders.some(tab => tab.left < error.right && tab.right > error.left && tab.top < error.bottom && tab.bottom > error.top)
        return (folders.length > 0 && !over) || { seen: at }
      },
      'the folders are free',
    )],
  [/^A dismisses what went wrong$/u, async w => failure(w).getByRole('button', { name: 'Dismiss', exact: true }).click()],
  [/^the page says nothing went wrong$/u, async w => eventually(DEFAULT, async () => (await failure(w).count()) === 0, 'the page is quiet')],
  [/^A opens "([^"]*)" among those found$/u, async (w, a) => w.page.locator('.tg-found-message').filter({ hasText: a.text(0) }).first().click()],
  [/^A returns to what was found$/u, async w => {
    // Beside the chat in a wide window; on a phone the chat covers it.
    if (await w.page.evaluate(() => innerWidth < 768)) await w.page.getByRole('button', { name: 'Back', exact: true }).first().click()
    await w.page.locator('.tg-found-message').first().waitFor({ timeout: DEFAULT })
  }],
  [/^the row of the chat with B says that a message was not sent$/u, async w => {
    await w.back()
    await w.page.locator('.chat-row').getByRole('img', { name: 'Not sent', exact: true }).waitFor({ timeout: DEFAULT, state: 'attached' })
  }],
  [/^A chooses Delete chat in the menu of the row of the chat with B$/u, async w => {
    await w.rowMenu(B_ROW)
    await w.choose('Delete chat')
  }],
  [/^the page asks before it deletes the chat with B$/u, async w => w.page.getByRole('dialog', { name: 'Delete chat', exact: true }).waitFor({ timeout: DEFAULT })],
  [/^A cancels it$/u, async w => {
    const dialog = w.page.getByRole('dialog', { name: 'Delete chat', exact: true })
    await dialog.getByRole('button', { name: 'Cancel', exact: true }).click()
    await dialog.waitFor({ timeout: DEFAULT, state: 'detached' })
  }],
]
