// The sentences of scenarios/ui-only/paste-login.feature: a session the
// person copied from their own browser. The app runs with a second mock
// network beside the first (`World.also`), posing as Instagram.
import { DEFAULT, eventually } from '../world.mjs'
import { accountsTab } from './ui-only.mjs'

const LABEL = 'Cookies or copied request'
const field = w => w.page.getByLabel(LABEL, { exact: true })

const paste = async (w, cookies) => {
  // As a browser extension exports them, with one the app has no use for.
  const list = Object.entries({ ...cookies, other: 'x' }).map(([name, value]) => ({ name, value, domain: '.mock.example', path: '/' }))
  await field(w).fill(JSON.stringify(list))
  await w.page.getByRole('button', { name: 'Log in', exact: true }).click()
}

export const pasting = [
  [
    'A also uses Instagram',
    async w => {
      if (w.started) throw new Error('the second network is set up before A starts the app')
      w.also = 'instagram'
    },
  ],
  [
    'A chooses to paste an Instagram session',
    async w => {
      const accounts = await accountsTab(w)
      await accounts.getByRole('button', { name: 'Add account', exact: true }).click()
      await w.page.getByRole('button', { name: /^Instagram/ }).first().click()
      await w.page.getByRole('button', { name: 'Paste a session', exact: true }).click()
      await field(w).waitFor({ timeout: DEFAULT })
    },
  ],
  [
    'the page warns that a session gives full access',
    async w => {
      await w.page.getByText('This gives full access to your account. Paste only your own.', { exact: true }).waitFor({ timeout: DEFAULT })
      if ((await field(w).getAttribute('type')) !== 'password') throw new Error('the pasted text shows')
    },
  ],
  ["A pastes the session's cookies", async w => paste(w, { mock_session: 'a', mock_user: '1' })],
  ['A pastes the session without {text}', async (w, a) => paste(w, Object.fromEntries(Object.entries({ mock_session: 'a', mock_user: '1' }).filter(([name]) => name !== a.text(0))))],
  ['A pastes a session that has ended', async w => paste(w, { mock_session: 'ended', mock_user: '1' })],
  [
    'the login says {text}',
    async (w, a) =>
      eventually(
        a.bound(),
        async () => {
          const text = await w.pageText()
          return text.includes(a.text(0)) ? true : { seen: text.slice(0, 300) }
        },
        `the login says ${a.text(0)}`,
      ),
  ],
  [
    'nothing pasted is left in the page',
    async w => {
      const left = await field(w).evaluate(input => input.value)
      if (left !== '') throw new Error(`${left.length} pasted characters are left`)
    },
  ],
]
