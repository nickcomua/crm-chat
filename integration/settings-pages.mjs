// The way about the app's Settings (web/src/settingsView.ts): a list of the
// accounts and the app's pages, with the page chosen beside it on a wide
// screen, and in its place on a phone. For the scenarios' steps (ui/steps)
// and for the runs on real accounts (features.mjs). The app may be in
// Ukrainian (web/src/languages/uk.ts).
const NAME = /^(?:Settings|Налаштування)$/u
const BACK = /^(?:Back|Назад)$/u
const CLOSE = /^(?:Close settings|Закрити налаштування)$/u
const TIMEOUT = 30_000

/** The window, of a page or of anything to look in. */
export const settingsOf = page => page.getByRole('dialog', { name: NAME })

const until = async (check, what) => {
  const end = Date.now() + TIMEOUT
  while (!(await check())) {
    if (Date.now() > end) throw new Error(`not in ${TIMEOUT / 1000} s: ${what}`)
    await new Promise(done => setTimeout(done, 100))
  }
}

/** On a phone an open page covers the list: back out of it. */
export const settingsList = async settings => {
  await settings.waitFor({ timeout: TIMEOUT })
  const list = settings.getByRole('navigation', { name: NAME })
  await until(async () => {
    if ((await list.count()) > 0) return true
    const back = settings.getByRole('button', { name: BACK })
    if ((await back.count()) > 0) await back.click()
    return false
  }, 'the list of Settings')
  return list
}

/** One of the app's pages: "Privacy", "Notifications", "Appearance",
 *  "Chats", "Data", "Contacts", "Shortcuts", "Transcription", "Language". */
export const settingsPage = async (settings, page) => {
  const at = async () => (await settings.getAttribute('data-settings-page')) === page
  await settings.waitFor({ timeout: TIMEOUT })
  if (await at()) return settings
  const list = await settingsList(settings)
  await list.locator(`[data-opens="${page}"]`).click()
  await until(at, `Settings' ${page} page`)
  return settings
}

/** The first account's own page, or the first of `network`'s. */
export const accountSettings = async (settings, network) => {
  const list = await settingsList(settings)
  const from = network === undefined ? list : list.getByRole('region', { name: network, exact: true })
  await from.locator('.tg-account').first().getByRole('button').first().click()
  await settings.locator('.tg-account-settings').waitFor({ timeout: TIMEOUT })
  return settings
}

export const closeSettings = async page => {
  const settings = settingsOf(page)
  if ((await settings.count()) === 0) return
  await settings.getByRole('button', { name: CLOSE }).click()
  await settings.waitFor({ state: 'detached', timeout: TIMEOUT })
}
