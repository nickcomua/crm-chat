// The sentences of scenarios/ui-only/story-places.feature: stories without
// the bar above the chat list (web/src/storyPlaces.ts).
import { DEFAULT, eventually, stays } from '../world.mjs'
import { settingsPage } from '../../settings-pages.mjs'
import { openSettings } from './shared.mjs'

const viewer = w => w.page.getByRole('dialog', { name: 'Stories', exact: true })
const bar = w => w.page.locator('.tg-story-row')
const ringIn = (w, within) => w.page.locator(within).locator('button.tg-story-ring[aria-label="Stories of B"]').first()
const inList = w => ringIn(w, '.chat-row')

const setBar = async (w, on) => {
  const settings = await settingsPage(await openSettings(w), 'Chats')
  const toggle = settings.getByRole('switch', { name: 'Stories above the chat list', exact: true })
  if (((await toggle.getAttribute('aria-checked')) === 'true') !== on) await toggle.click()
  await eventually(DEFAULT, async () => (await toggle.getAttribute('aria-checked')) === String(on), `the switch is ${on ? 'on' : 'off'}`)
  await settings.getByRole('button', { name: 'Close settings', exact: true }).click()
}

const open = (w, name) =>
  eventually(
    DEFAULT,
    async () => {
      const shown = (await viewer(w).locator('.tg-story-name').allTextContents()).join('')
      const story = (await viewer(w).count()) > 0 ? await viewer(w).getAttribute('data-story') : ''
      return (shown === name && (story ?? '') !== '') || { seen: { shown, story } }
    },
    `${name}'s stories are open`,
  )

const ringGoes = async (w, bound) => {
  await w.back()
  await eventually(bound, async () => (await w.row({ kind: 'direct' })) !== undefined && (await inList(w).count()) === 0, 'the ring goes')
}

export const storyPlaceSteps = [
  [/^no bar of stories is above the chat list$/u, async w => stays(DEFAULT, async () => (await bar(w).count()) === 0, 'there is no bar')],
  [
    /^the bar of stories has B$/u,
    async w =>
      eventually(DEFAULT, async () => (await bar(w).getByRole('button', { name: 'Stories of B', exact: true }).count()) === 1, 'B is in the bar'),
  ],
  ['A turns the bar of stories on', async w => setBar(w, true)],
  ['A turns the bar of stories off', async w => setBar(w, false)],
  [
    /^B's picture in the chat list has a (coloured|grey) ring$/u,
    async (w, a) => {
      await w.back()
      const seen = a.text(0) === 'grey' ? 'true' : 'false'
      await eventually(DEFAULT, async () => ((await inList(w).count()) > 0 ? (await inList(w).getAttribute('data-seen')) === seen : { seen: 'no ring' }), `the ring is ${a.text(0)}`)
    },
  ],
  [/^B's picture in the chat list has no ring$/u, async w => ringGoes(w, DEFAULT)],
  [/^B's picture in the chat list has no ring once the story is over$/u, async w => ringGoes(w, 40_000)],
  [/^B takes all B's stories down$/u, async w => w.peer('b', 'take_down_stories')],
  [/^B puts up a story$/u, async w => w.peer('b', 'post_story', { kind: 'text', text: 'one more' })],
  [/^B puts up a story for (\d+) seconds$/u, async (w, a) => w.peer('b', 'post_story', { kind: 'text', text: 'a short one', seconds: Number(a.text(0)) })],
  [/^A presses B's picture in the chat list$/u, async w => inList(w).click()],
  [
    /^A reaches B's picture in the chat list with the keyboard and presses Enter$/u,
    async w => {
      await inList(w).waitFor({ timeout: DEFAULT })
      await inList(w).evaluate(el => {
        if (el.tabIndex < 0) throw new Error('the keyboard passes it by')
        el.focus()
      })
      await w.page.press('Enter')
    },
  ],
  [/^A presses the picture in the chat's header$/u, async w => ringIn(w, '.tg-open-chat header').click()],
  [/^(B|C)'s stories are open$/u, async (w, a) => open(w, a.text(0))],
  [
    /^B's stories are open, and no chat$/u,
    async w => {
      await open(w, 'B')
      if ((await w.openTitle()) !== undefined) throw new Error('the row opened its chat too')
    },
  ],
  [
    /^A closes the stories$/u,
    async w => {
      await viewer(w).getByRole('button', { name: 'Close stories', exact: true }).click()
      await viewer(w).waitFor({ state: 'detached', timeout: DEFAULT })
    },
  ],
  [
    /^A opens the first story in the profile$/u,
    async w => {
      const story = w.page.locator('.tg-profile .tg-profile-story').first()
      await story.waitFor({ timeout: DEFAULT })
      await story.click()
    },
  ],
  [
    /^the menu leads to A's story "([^"]*)"$/u,
    async (w, a) => {
      await w.back()
      await w.page.getByRole('button', { name: 'Menu', exact: true }).click()
      await w.choose('Your stories')
      await eventually(
        DEFAULT,
        async () => {
          const story = (await viewer(w).count()) > 0 ? ((await viewer(w).getAttribute('data-story')) ?? '') : ''
          const shown = (await viewer(w).allTextContents()).join('')
          if (shown.includes(a.text(0))) return true
          // Not before it has come: Next would close what is still loading.
          if (story !== '') await viewer(w).getByRole('button', { name: 'Next story', exact: true }).click()
          return { seen: shown }
        },
        "A's story shows",
      )
    },
  ],
]
