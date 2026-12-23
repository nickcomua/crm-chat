// The sentences of scenarios/communities.feature, word for word the network
// half's (integration/networks/src/steps/communities.rs): the panel
// "Community" of web/src/asideView.ts, opened from the group's profile.
import { close, closeProfile, dialog, ready, submit } from './found.mjs'
import { DEFAULT, eventually } from '../world.mjs'

const group = name => ({ kind: 'group', name })

const openCommunity = async (w, name) => {
  await w.open(group(name))
  const profile = w.page.getByRole('complementary', { name: 'Profile' })
  if ((await profile.count()) === 0) await w.page.getByRole('button', { name: 'Chat info' }).click()
  await profile.getByRole('button', { name: 'Community', exact: true }).click()
  const panel = dialog(w, 'Community')
  await ready(panel)
  return panel
}

const leave = async (w, panel) => {
  await close(panel)
  await closeProfile(w)
}

/** What the panel says is read when it opens: opened again until it fits. */
const seen = (w, a, name, what, fits) =>
  eventually(
    a.bound(),
    async () => {
      const panel = await openCommunity(w, name)
      const found = await fits(panel)
      const text = await panel.innerText()
      await leave(w, panel)
      return found || { seen: text }
    },
    what,
  )

const isIn = async (w, a) =>
  seen(w, a, a.text(0), `the group is in ${JSON.stringify(a.text(1))}`, async panel => {
    const title = await panel.getByRole('heading', { name: a.text(1), exact: true }).count()
    return title > 0 && (await panel.getByText(/^Announcements/).count()) === 1
  })

const isAlone = async (w, a) => seen(w, a, a.text(0), 'the group is in no community', async panel => (await panel.getByText('This group is in no community').count()) > 0)

export const communitySteps = [
  [
    'A makes the community {text} of the group {text}',
    async (w, a) => {
      const panel = await openCommunity(w, a.text(1))
      await panel.getByRole('button', { name: 'New community with this group', exact: true }).click()
      const form = dialog(w, 'New community')
      await form.getByRole('textbox', { name: 'Name of the community', exact: true }).fill(a.text(0))
      await form.getByRole('textbox', { name: 'About the community', exact: true }).fill('Made by a test')
      await submit(form, 'Create')
      const made = dialog(w, 'Community')
      await ready(made)
      await made.getByText('Made by a test', { exact: true }).waitFor({ timeout: DEFAULT })
      await leave(w, made)
    },
  ],
  ['the group {text} is in the community {text}', isIn],
  ['the group {text} is in no community', isAlone],
  [
    'A makes the group {text} in the community of the group {text}',
    async (w, a) => {
      const panel = await openCommunity(w, a.text(1))
      await panel.getByRole('button', { name: 'New group', exact: true }).click()
      const form = dialog(w, 'New group in the community')
      await form.getByRole('textbox', { name: 'Name of the group', exact: true }).fill(a.text(0))
      await submit(form, 'Create')
      // The new group opens.
      await eventually(DEFAULT, async () => (await w.openTitle()) === a.text(0), `${a.text(0)} opens`)
    },
  ],
  [
    'the community of the group {text} has the group {text}',
    async (w, a) =>
      seen(w, a, a.text(0), `the community has ${JSON.stringify(a.text(1))}`, async panel => (await panel.getByRole('button', { name: `Open ${a.text(1)}`, exact: true }).count()) === 1),
  ],
  [
    'A takes the group {text} out of its community',
    async (w, a) => {
      const panel = await openCommunity(w, a.text(0))
      await panel.getByRole('button', { name: 'Take this group out', exact: true }).click()
      await panel.getByText('This group is in no community').waitFor({ timeout: DEFAULT })
      await leave(w, panel)
    },
  ],
  [
    'A puts the group {text} into the community {text}',
    async (w, a) => {
      const panel = await openCommunity(w, a.text(0))
      await panel.getByRole('button', { name: `Put into ${a.text(1)}`, exact: true }).click()
      await panel.getByRole('heading', { name: a.text(1), exact: true }).waitFor({ timeout: DEFAULT })
      await leave(w, panel)
    },
  ],
  [
    'A ends the community of the group {text}',
    async (w, a) => {
      const panel = await openCommunity(w, a.text(0))
      await panel.getByRole('button', { name: 'End the community', exact: true }).click()
      await submit(dialog(w, 'End the community'), 'End the community')
      const after = dialog(w, 'Community')
      await ready(after)
      await leave(w, after)
    },
  ],
  [
    'B has the community {text} with A in the group {text} and not in the group {text}',
    async (w, a) => {
      await w.world('community', { title: a.text(0), group: a.text(1), room: a.text(2) })
    },
  ],
  [
    'A joins the group {text} from the community of the group {text}',
    async (w, a) => {
      const panel = await openCommunity(w, a.text(1))
      await panel.getByRole('button', { name: `Join ${a.text(0)}`, exact: true }).click()
      await panel.waitFor({ state: 'detached', timeout: DEFAULT })
      await eventually(DEFAULT, async () => (await w.openTitle()) === a.text(0), `${a.text(0)} opens`)
    },
  ],
  [
    'B ends the community of the group {text}',
    async (w, a) => {
      await w.world('end_community', { group: a.text(0) })
    },
  ],
]
