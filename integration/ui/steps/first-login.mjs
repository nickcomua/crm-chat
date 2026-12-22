// The sentences of the first login (scenarios/ui-only/login-page.feature):
// with no account the app opens on the networks' list, and an account on any
// of them can be the first. The mock poses as the network that is logged in
// to, in place of its real client (desktop/src/mock.rs). It is Signal, whose
// login goes through the dispatcher: WhatsApp, Messenger, Instagram and TikTok
// log in with modules of their own (`clients`, desktop/src/networks.rs), so
// choosing one of them would reach the real network, not the mock.
import { DEFAULT, eventually } from '../world.mjs'

const list = w => w.page.locator('section[aria-label="Add account"]')
const row = (w, name) => list(w).locator(`button[aria-label="${name}"]`)

export const firstLogin = [
  [
    'the mock network is Signal',
    async w => {
      if (w.started) throw new Error('the mock takes its network before A starts the app')
      w.pose = 'signal'
    },
  ],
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
