// The sentences of the first login (scenarios/ui-only/login-page.feature):
// with no account the app opens on the networks' list, and an account on any
// of them can be the first. The mock poses as the network that is logged in
// to, in place of its real client (desktop/src/mock.rs).
import { DEFAULT, eventually } from '../world.mjs'

const list = w => w.page.locator('section[aria-label="Add account"]')
const row = (w, name) => list(w).locator(`button[aria-label="${name}"]`)

export const firstLogin = [
  [
    'the mock network is WhatsApp',
    async w => {
      if (w.started) throw new Error('the mock takes its network before A starts the app')
      w.pose = 'whatsapp'
    },
  ],
  [
    'the page lists the networks to log in to, Telegram and WhatsApp among them',
    async w =>
      eventually(
        DEFAULT,
        async () => ((await row(w, 'Telegram').count()) === 1 && (await row(w, 'WhatsApp').count()) === 1 ? true : { seen: (await w.pageText()).slice(0, 300) }),
        "the networks' list shows",
      ),
  ],
  ['A chooses WhatsApp from the networks', async w => row(w, 'WhatsApp').click()],
  ["the page shows WhatsApp's QR code", async w => w.page.locator('img[alt="WhatsApp login QR code"]').waitFor({ timeout: DEFAULT })],
  ['A goes back to the other networks', async w => w.page.getByRole('button', { name: 'Other networks', exact: true }).click()],
]
