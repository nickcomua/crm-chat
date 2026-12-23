// The sentences of scenarios/ui-only/carrier.feature: how a chat's messages
// go (RCS, or SMS and MMS through the carrier), the switch that allows the
// carrier, and senders that take no answers. The second mock stands in for
// Google Messages (`World.also`); its `carriage` operation (crates/
// mock-network/src/carriage.rs) is the phone changing its mind.
import { DEFAULT, eventually } from '../world.mjs'
import { accountsTab } from './ui-only.mjs'

const ALLOW = 'Allow SMS and MMS'

const open = w => w.page.getByRole('region', { name: 'Open chat', exact: true })
const field = w => open(w).getByRole('textbox', { name: 'Message', exact: true })

const calledEncrypted = (w, yes) =>
  eventually(
    DEFAULT,
    async () => (await w.page.locator('.tg-encrypted').filter({ hasText: 'end-to-end encrypted now' }).count()) > 0 === yes,
    yes ? 'the chat is called encrypted' : 'the chat is not called encrypted',
  )

const goes = async (w, body) => w.second.world('carriage', { chat: 'direct', ...body })

const allowed = async (w, on) =>
  eventually(
    DEFAULT,
    async () => {
      const seen = await w.second.world('carrier_texts', { account: 'also' })
      return seen === on || { seen }
    },
    on ? 'SMS and MMS are allowed' : 'SMS and MMS are not allowed',
  )

/** Turns the account's switch, waits until the client kept it, and closes Settings. */
const turn = async (w, on) => {
  const settings = await accountsTab(w)
  // Both mocks have such a switch, whatever network they pose as.
  const lever = settings
    .getByRole('region', { name: 'Google Messages', exact: true })
    .getByRole('switch', { name: ALLOW, exact: true })
  await lever.waitFor({ timeout: DEFAULT })
  if (((await lever.getAttribute('aria-checked')) === 'true') !== on) await lever.click()
  await eventually(DEFAULT, async () => ((await lever.getAttribute('aria-checked')) === 'true') === on, `the switch is ${on ? 'on' : 'off'}`)
  await allowed(w, on)
  await settings.getByRole('button', { name: 'Close settings', exact: true }).click()
  await settings.waitFor({ state: 'detached', timeout: DEFAULT })
}

const textOf = async (w, wanted, what) =>
  eventually(
    DEFAULT,
    async () => {
      const seen = await open(w).textContent()
      return seen?.includes(wanted) === true ? true : { seen }
    },
    what,
  )

export const carrier = [
  ['the Google Messages chat with B goes by SMS', async w => goes(w, { carriage: 'Sms' })],
  ['the Google Messages chat with B goes by RCS', async w => goes(w, { carriage: 'Rcs' })],
  ["RCS is turned off on A's phone", async w => w.second.world('rcs', { on: false })],
  ["RCS is turned on on A's phone", async w => w.second.world('rcs', { on: true })],
  ['the Google Messages chat with B is encrypted from now on', async w => goes(w, { carriage: 'Rcs', encrypted: true })],
  ['the chat is called encrypted', async w => calledEncrypted(w, true)],
  ['the chat is not called encrypted', async w => calledEncrypted(w, false)],
  ['the Google Messages chat with B takes no answers', async w => goes(w, { carriage: 'Sms', noReplies: true })],
  [
    'A opens the Google Messages chat with B',
    async w => {
      await w.openAlso()
    },
  ],
  [
    'the message field offers {text}',
    async (w, a) =>
      eventually(
        DEFAULT,
        async () => {
          if ((await field(w).count()) === 0) return { seen: 'no message field' }
          const seen = await field(w).getAttribute('data-placeholder')
          return seen === a.text(0) || { seen }
        },
        `the message field offers ${a.text(0)}`,
      ),
  ],
  [
    'there is no message field, and the page says {text}',
    async (w, a) => {
      await textOf(w, a.text(0), `the chat says ${a.text(0)}`)
      const left = await field(w).count()
      if (left > 0) throw new Error('the message field is still there')
      const send = await open(w).getByRole('button', { name: /^(Send|Attach|Record.*)$/u }).count()
      if (send > 0) throw new Error('something to send with is still there')
    },
  ],
  [
    'A presses "Allow SMS and MMS" in the chat',
    async w => open(w).getByRole('button', { name: ALLOW, exact: true }).click(),
  ],
  [
    'the chat offers no "Allow SMS and MMS"',
    async w => {
      if ((await open(w).getByRole('button', { name: ALLOW, exact: true }).count()) > 0) throw new Error('it is offered')
    },
  ],
  ['A allows SMS and MMS under Accounts', async w => turn(w, true)],
  ['A turns SMS and MMS off under Accounts', async w => turn(w, false)],
  ['SMS and MMS are allowed', async w => allowed(w, true)],
  ['SMS and MMS are not allowed', async w => allowed(w, false)],
  ['A writes {text} there', async (w, a) => w.send(a.text(0))],
  [
    'B gets {text} as {text} on Google Messages',
    async (w, a) =>
      eventually(
        DEFAULT,
        async () => {
          const { messages } = await w.second.peer('b', 'view', { chat: 'direct' })
          const seen = messages.map(({ text, carriage }) => ({ text, carriage }))
          return seen.some(one => one.text === a.text(0) && one.carriage === a.text(1)) || { seen }
        },
        `B gets ${a.text(0)} as ${a.text(1)}`,
      ),
  ],
  ['the page says {text} in the thread', async (w, a) => textOf(w, a.text(0), `the thread says ${a.text(0)}`)],
  [
    "the chat's row is marked {text}",
    async (w, a) => {
      await w.back()
      await eventually(
        DEFAULT,
        async () => {
          const seen = await w.page.locator('.chat-row .tg-carriage').allTextContents()
          return seen.includes(a.text(0)) || { seen }
        },
        `a row is marked ${a.text(0)}`,
      )
    },
  ],
]
