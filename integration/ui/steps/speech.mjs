// The sentences of scenarios/speech.feature, word for word the network
// half's (integration/networks/src/steps/speech.rs), and of
// scenarios/ui-only/speech.feature. The app's own recogniser is the pretended
// one of test builds (crates/speech/src/posed.rs), which serves its own
// models on this machine.
import { DEFAULT, eventually } from '../world.mjs'
import { bubbleOf } from './shared.mjs'

const settings = w => w.page.getByRole('dialog', { name: 'Settings', exact: true })
const tab = w => settings(w).getByRole('tab', { name: 'Transcription', exact: true })

/** Settings' Transcription tab, open. */
const openTab = async w => {
  if ((await settings(w).count()) === 0) {
    await w.back()
    await w.page.getByRole('button', { name: 'Menu', exact: true }).click()
    await w.entry('Settings').click()
  }
  await tab(w).click()
  await settings(w).getByRole('tabpanel', { name: 'Transcription' }).waitFor({ timeout: DEFAULT })
  return settings(w)
}

const closeTab = async w => {
  if ((await settings(w).count()) === 0) return
  await settings(w).getByRole('button', { name: 'Close settings', exact: true }).click()
  await settings(w).waitFor({ state: 'detached', timeout: DEFAULT })
}

/** A message's bubble on the page. */
const bubble = async (w, msg) => {
  await closeTab(w)
  const { id } = await bubbleOf(w, msg)
  return w.page.locator(`[data-message-id="${id}"]`)
}

const note = at => at.getByRole('note', { name: 'Voice message as text' })
const row = (w, name) => settings(w).getByRole('listitem').filter({ has: w.page.getByText(name, { exact: true }) })

const press = async (w, msg) => {
  const at = await bubble(w, msg)
  await at.getByRole('button', { name: /^(Show as|Hide) text$/u }).click()
}

/**
 * Presses the button `name` as soon as `start` has made it appear. The
 * pretended recogniser is done in two seconds, sooner than a busy machine
 * gets from one step to the next.
 */
const pressAtOnce = async (w, name, start) => {
  await w.page.evaluate(label => {
    window.pressedAtOnce = false
    const look = () => {
      const button = [...document.querySelectorAll('button')].find(each => each.getAttribute('aria-label') === label)
      if (button === undefined) return
      watch.disconnect()
      window.pressedAtOnce = true
      button.click()
    }
    const watch = new MutationObserver(look)
    watch.observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ['aria-label'] })
  }, name)
  await start()
  await eventually(DEFAULT, async () => (await w.page.evaluate(() => window.pressedAtOnce)) || { seen: 'no such button' }, `"${name}" is pressed`)
}

const says = async (w, msg, text, bound) => {
  await closeTab(w)
  await eventually(
    bound,
    async () => {
      const seen = await note(await bubble(w, msg)).allTextContents()
      return seen.join(' ').includes(text) || { seen }
    },
    `the text says ${text}`,
  )
}

const download = async (w, name) => {
  await openTab(w)
  await row(w, name).getByRole('button', { name: `Download ${name}`, exact: true }).click()
}

const here = (w, name) =>
  eventually(
    DEFAULT * 2,
    async () => {
      const seen = await row(w, name).allTextContents()
      return seen.some(text => text.includes('On this device')) || { seen }
    },
    `${name} is on this device`,
  )

const offered = async (w, name) => {
  await openTab(w)
  await row(w, name)
    .getByRole('button', { name: `Download ${name}`, exact: true })
    .waitFor({ timeout: DEFAULT * 2 })
}

const byNetwork = async w => {
  await openTab(w)
  const choice = settings(w).getByRole('radio', { name: /servers$/u })
  await choice.click()
  await eventually(DEFAULT, async () => (await choice.getAttribute('aria-checked')) === 'true', 'the network reads')
  await closeTab(w)
}

/** Shared with the network half. */
export const speechSteps = [
  [
    'the network says what it still reads for A',
    async w => {
      await w.control.world('speech', { left: 2, longest: 300 })
      await openTab(w)
      await settings(w).getByText('2 left', { exact: false }).waitFor({ timeout: DEFAULT })
      await closeTab(w)
    },
  ],
  [
    'A has the network read {msg}',
    async (w, a) => {
      await byNetwork(w)
      w.notes.read = a.msg(0)
      await press(w, a.msg(0))
    },
  ],
  ["A has the network's text, or its reason", async w => says(w, w.notes.read, 'What the network heard', DEFAULT)],
]

/** The app's own. */
export const speechUi = [
  ['A asks for the text of {msg}', async (w, a) => press(w, a.msg(0))],
  ['A asks for the text of {msg} and stops the reading', async (w, a) => pressAtOnce(w, 'Stop reading', () => press(w, a.msg(0)))],
  ['the text of {msg} says {text}', async (w, a) => says(w, a.msg(0), a.text(1), a.bound(DEFAULT * 2))],
  [
    '{msg} shows no text',
    async (w, a) => {
      const at = await bubble(w, a.msg(0))
      await note(at).waitFor({ state: 'detached', timeout: DEFAULT })
    },
  ],
  [
    'A has {msg} read again as {text}',
    async (w, a) => {
      const at = await bubble(w, a.msg(0))
      const choice = at.locator('select[aria-label="Transcribe again as"]')
      await choice.waitFor({ timeout: DEFAULT })
      await choice.evaluate((select, name) => {
        select.value = [...select.options].find(option => option.label === name).value
        select.dispatchEvent(new Event('change', { bubbles: true }))
      }, a.text(1))
    },
  ],
  // The languages it can be read again in are all that are here but this.
  [
    '{msg} was read in {text}',
    async (w, a) =>
      eventually(DEFAULT * 2, async () => {
        const at = await bubble(w, a.msg(0))
        const seen = await at.locator('select[aria-label="Transcribe again as"]').locator('option').allTextContents()
        return (seen.length === 3 && !seen.includes(a.text(1))) || { seen }
      }, `it was read in ${a.text(1)}`),
  ],
  [
    'A chooses languages from there',
    async w => {
      await w.page.getByRole('button', { name: 'Choose languages', exact: true }).click()
      await settings(w).getByRole('tabpanel', { name: 'Transcription' }).waitFor({ timeout: DEFAULT })
    },
  ],
  ['the languages offer {text} for download', async (w, a) => offered(w, a.text(0))],
  ['A downloads {text}', async (w, a) => download(w, a.text(0))],
  ['{text} is on this device', async (w, a) => here(w, a.text(0))],
  [
    'A has downloaded {text}',
    async (w, a) => {
      await download(w, a.text(0))
      await here(w, a.text(0))
      await closeTab(w)
    },
  ],
  [
    'A starts downloading {text} and stops it',
    async (w, a) => {
      await pressAtOnce(w, `Stop ${a.text(0)}`, () => download(w, a.text(0)))
    },
  ],
  [
    'A deletes all languages',
    async w => {
      await openTab(w)
      await settings(w).getByRole('button', { name: 'Delete all languages', exact: true }).click()
      await settings(w).getByRole('button', { name: /^Delete \d/u }).click()
    },
  ],
  ['A lets the network read voice messages', async w => byNetwork(w)],
  ['the network read nothing for A', async w => asked(w, 0)],
  ['the network read {n} message for A', async (w, a) => asked(w, a.n(0))],
]

const asked = async (w, wanted) => {
  const seen = (await w.control.world('speech', {})).asked
  if (seen !== wanted) throw new Error(`the network was asked for ${seen}`)
}
