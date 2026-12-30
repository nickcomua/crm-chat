// The sentences of the first login (scenarios/ui-only/login-page.feature):
// with no account the app opens on the networks' list, and an account on any
// of them can be the first. The mock poses as the network that is logged in
// to, in place of its real client (desktop/src/mock.rs). It is Signal or
// WhatsApp, whose logins go through the dispatcher; a test build refuses every
// login that is not the mock's.
import { chooseNetwork } from '../../driver.mjs'
import { DEFAULT, NETWORK_NAMES, eventually } from '../world.mjs'

const list = w => w.page.locator('section[aria-label="Add account"]')
const row = (w, name) => list(w).locator(`button[aria-label="${name}"]`)

/** The number's form, where a code typed on the phone links this device. */
const openPairForm = async w => {
  await w.ensureShell()
  const other = w.page.getByRole('button', { name: 'Link with a phone number instead', exact: true })
  const field = w.page.getByLabel('Phone number', { exact: true })
  await eventually(
    30_000,
    async () => {
      if ((await field.count()) > 0) return true
      await chooseNetwork(w.page, NETWORK_NAMES[w.pose])
      if ((await other.count()) > 0 && (await other.isEnabled())) await other.click({ timeout: 3000 })
      return (await field.count()) > 0 || { seen: 'no phone field' }
    },
    'the phone number field shows',
  )
  return field
}

/** The code to type on the phone: shared (scenarios/login.feature). */
export const pairCodeSteps = [
  [
    'A begins logging in with a code for its phone',
    async w => {
      const field = await openPairForm(w)
      await field.fill('5550100')
      await w.page.getByRole('button', { name: 'Next', exact: true }).click()
    },
  ],
  [
    'A is shown a code to type on its phone',
    async (w, a) => {
      const shown = w.page.getByRole('status', { name: /^Code / })
      await eventually(a.bound(), async () => ((await shown.count()) === 1 ? true : { seen: (await w.pageText()).slice(0, 300) }), 'the code shows')
      const code = (await shown.innerText()).trim()
      if (!/^[A-Z0-9]{4}-[A-Z0-9]{4}$/u.test(code)) throw new Error(`the code reads ${code}`)
      w.pairCode = code.replace('-', '')
    },
  ],
]

export const firstLogin = [
  [
    'the mock network is Signal',
    async w => {
      if (w.started) throw new Error('the mock takes its network before A starts the app')
      w.pose = 'signal'
    },
  ],
  [
    'the mock network is WhatsApp',
    async w => {
      if (w.started) throw new Error('the mock takes its network before A starts the app')
      w.pose = 'whatsapp'
    },
  ],
  ["A opens WhatsApp's phone number login", async w => void (await openPairForm(w))],
  ['A types the code on its phone', async w => w.peer('elsewhere', 'approve_qr', { link: w.pairCode })],
  [
    'the page lists the networks to log in to, Telegram and {text} among them',
    async (w, a) =>
      eventually(
        DEFAULT,
        async () => ((await row(w, 'Telegram').count()) === 1 && (await row(w, a.text(0)).count()) === 1 ? true : { seen: (await w.pageText()).slice(0, 300) }),
        "the networks' list shows",
      ),
  ],
  ['A chooses Signal from the networks', async w => row(w, 'Signal').click()],
  ["the page shows Signal's QR code", async w => w.page.locator('img[alt="Signal login QR code"]').waitFor({ timeout: DEFAULT })],
  ['A goes back to the other networks', async w => w.page.getByRole('button', { name: 'Other networks', exact: true }).click()],
]
