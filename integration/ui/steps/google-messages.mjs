// The sentences of the Google Messages login (scenarios/ui-only/accounts.feature):
// Google's page in a window, then the emoji to tap on the phone. A second
// mock network stands in for Google Messages (`World.also`,
// desktop/src/mock.rs), so no page of Google's opens; its control port says
// how far the person and the phone are.
import { DEFAULT, eventually } from '../world.mjs'

const NAME = 'Google Messages'

const login = w => w.page.getByRole('region', { name: `${NAME} login`, exact: true })

const says = (w, text) =>
  eventually(
    DEFAULT,
    async () => {
      const seen = await login(w).textContent().catch(() => '')
      return seen?.includes(text) === true ? true : { seen }
    },
    `the login says ${text}`,
  )

export const googleMessages = [
  [
    'A also has an account on Google Messages',
    async w => {
      if (w.started) throw new Error('the second network is set up before A starts the app')
      w.also = 'googlemessages'
    },
  ],
  [
    'A adds a Google Messages account',
    async w => {
      await w.back()
      await w.page.getByRole('button', { name: 'Menu', exact: true }).click()
      await w.entry('Accounts').click()
      const settings = w.page.getByRole('dialog', { name: 'Settings', exact: true })
      await settings.getByRole('button', { name: 'Add account', exact: true }).click()
      await w.page.getByRole('button', { name: NAME, exact: true }).click()
      // Google's page opens only after this.
      await login(w).getByRole('button', { name: 'Log in as a website', exact: true }).click()
    },
  ],
  ['A is asked to log in to Google in the window', async w => says(w, 'Log in to Google in the window that opened.')],
  ["A is through Google's page and the phone has not answered", async w => w.second.world('login_page_done', { emoji: '' })],
  ['A is told to wait for the phone', async w => says(w, 'Waiting for your phone')],
  ['the phone answers with {text}', async (w, a) => w.second.world('login_page_done', { emoji: a.text(0) })],
  [
    'A is shown {text} to tap on the phone',
    async (w, a) => {
      await says(w, 'Open Google Messages on your phone and tap this emoji.')
      await login(w).getByRole('img', { name: a.text(0), exact: true }).waitFor({ timeout: DEFAULT })
    },
  ],
  ['A taps another emoji on the phone', async w => w.second.world('tap_emoji', { right: false })],
  ['A taps that emoji on the phone', async w => w.second.world('tap_emoji', {})],
  [
    'A is told that another emoji was tapped',
    async w =>
      eventually(
        DEFAULT,
        async () => {
          const seen = await w.pageText()
          return seen.includes('Another emoji was tapped on the phone') ? true : { seen }
        },
        'the page says another emoji was tapped',
      ),
  ],
  [
    'A tries the Google Messages login again',
    async w => {
      await login(w).getByRole('button', { name: 'Try again', exact: true }).click()
      await says(w, 'Log in to Google in the window that opened.')
    },
  ],
]
