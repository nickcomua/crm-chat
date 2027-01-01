// The sentences of scenarios/run-forums.feature, word for word the network
// half's (integration/networks/src/steps/run_forums.rs), and those of
// scenarios/ui-only/run-forums.feature. A works in the panels of
// web/src/forumView.ts; B's side is the mock's (crates/mock-network/src/rooms.rs).
import { DEFAULT, eventually } from '../world.mjs'
import { fill, leave, menu, openPanel, openProfile, press, pressSure, profile, saved, settled, topicNamed } from './rooms.mjs'

const group = name => ({ kind: 'group', name })
const room = (w, forum) => w.world('room', { chat: { group: forum } })
const topicRow = (w, name) => w.page.getByRole('button', { name: `Topic ${name}`, exact: true })

const make = kind => async (w, a) => {
  await leave(w)
  await w.open(group(a.text(1)))
  await press(w.page, 'New topic')
  const dialog = await settled(w, 'Topic')
  await fill(dialog, 'Topic name', a.text(0))
  await dialog.getByRole('combobox', { name: 'What it is for', exact: true }).selectOption(kind)
  await saved(w, 'Topic', 'Create')
  await topicRow(w, a.text(0)).first().waitFor({ timeout: DEFAULT })
}

const openGroups = async (w, forum) => {
  await leave(w)
  await w.open(group(forum))
  await press(w.page, 'New topic')
  await press(await settled(w, 'Topic'), 'Groups of topics')
  return settled(w, 'Groups of topics')
}

const groupRow = (dialog, name) => dialog.getByRole('list', { name: 'Groups of topics', exact: true }).getByRole('listitem', { name, exact: true })

const groupIs = count => async (w, a) => {
  const dialog = await openGroups(w, a.text(0))
  await eventually(DEFAULT, async () => (await groupRow(dialog, a.text(1)).count()) === count, `${count} groups of topics are called ${a.text(1)}`)
  await leave(w)
}

const linkEnds = async (w, forum) => {
  const { links } = await room(w, forum)
  return links.find(known => known.link === w.notes.link)?.ended === true
}

export const runForumSteps = [
  [
    'A has the forum {text} made in the app',
    async (w, a) => {
      await menu(w, 'New server')
      const dialog = await settled(w, 'New server')
      await fill(dialog, 'Server name', a.text(0))
      await saved(w, 'New server', 'Create')
      await w.open(group(a.text(0)))
      await topicRow(w, 'general').first().waitFor({ timeout: DEFAULT })
    },
  ],
  ['A makes the topic {text} for messages in the forum {text}', make('text')],
  ['A makes the topic {text} for posts in the forum {text}', make('posts')],
  [
    'A deletes the topic {text} in the forum {text}',
    async (w, a) => {
      await press(await topicNamed(w, a.text(1), a.text(0)), 'Delete topic')
      const dialog = await settled(w, 'Delete topic')
      await dialog.getByText(a.text(0)).first().waitFor({ timeout: DEFAULT })
      await saved(w, 'Delete topic', 'Delete topic')
    },
  ],
  [
    'the forum {text} has no topic {text}',
    async (w, a) => {
      await eventually(DEFAULT, async () => (await topicRow(w, a.text(1)).count()) === 0, 'the topic leaves the list')
      const { topicNames } = await room(w, a.text(0))
      if (Object.values(topicNames).includes(a.text(1))) throw new Error('the mock still has it')
    },
  ],
  [
    'A makes the group of topics {text} in the forum {text}',
    async (w, a) => {
      const dialog = await openGroups(w, a.text(1))
      await fill(dialog, 'New group’s name', a.text(0))
      await press(dialog, 'Add')
      await groupRow(dialog, a.text(0)).waitFor({ timeout: DEFAULT })
      await leave(w)
    },
  ],
  [
    'A deletes the group of topics {text} of the forum {text}',
    async (w, a) => {
      const dialog = await openGroups(w, a.text(1))
      await press(groupRow(dialog, a.text(0)), 'Delete')
      await groupRow(dialog, a.text(0)).waitFor({ state: 'detached', timeout: DEFAULT })
      await leave(w)
    },
  ],
  ['the forum {text} has the group of topics {text}', groupIs(1)],
  ['the forum {text} has no group of topics {text}', groupIs(0)],
  [
    'A makes an invite link to the forum {text}',
    async (w, a) => {
      await press(await openPanel(w, group(a.text(0)), 'Invite links'), 'New link')
      const dialog = await settled(w, 'Invite link')
      await dialog.getByRole('combobox', { name: 'How many may come', exact: true }).selectOption('5')
      const before = (await room(w, a.text(0))).links.map(known => known.link)
      await saved(w, 'Invite link', 'Make link')
      const made = (await room(w, a.text(0))).links.find(known => !before.includes(known.link))
      if (made === undefined) throw new Error('the mock has no new link')
      w.notes.link = made.link
      await (await settled(w, 'Invite links')).getByText(made.link.replace(/^https:\/\//u, '')).first().waitFor({ timeout: DEFAULT })
      await leave(w)
    },
  ],
  ['B comes into the forum {text} by that link', async (w, a) => w.world('come_in', { chat: { group: a.text(0) }, user: 'b', link: w.notes.link })],
  [
    'B is in the forum {text}',
    async (w, a) => eventually(DEFAULT, async () => (await room(w, a.text(0))).members.includes('b'), 'B is in it'),
  ],
  [
    'A ends that invite link of the forum {text}',
    async (w, a) => {
      const dialog = await openPanel(w, group(a.text(0)), 'Invite links')
      const row = dialog.getByRole('list', { name: 'Invite links', exact: true }).getByRole('listitem').filter({ hasText: w.notes.link.replace(/^https:\/\//u, '') })
      await pressSure(row, 'End')
      await eventually(DEFAULT, () => linkEnds(w, a.text(0)), 'the link has ended')
      await leave(w)
    },
  ],
  [
    'that invite link of the forum {text} has ended',
    async (w, a) => eventually(DEFAULT, () => linkEnds(w, a.text(0)), 'the link has ended'),
  ],
]

export const runForumUiSteps = [
  [
    'A renames the group of topics {text} of the forum {text} to {text}',
    async (w, a) => {
      const dialog = await openGroups(w, a.text(1))
      await fill(dialog, `Name of the group ${a.text(0)}`, a.text(2))
      await press(groupRow(dialog, a.text(0)), 'Save')
      await groupRow(dialog, a.text(2)).waitFor({ timeout: DEFAULT })
      await leave(w)
    },
  ],
  [
    'A renames the forum {text} to {text}',
    async (w, a) => {
      await fill(await openPanel(w, group(a.text(0)), 'Edit group', 'Edit'), 'Name', a.text(1))
      await saved(w, 'Edit')
    },
  ],
  [
    "the forum {text} is in A's list, and {text} is not",
    async (w, a) => {
      await leave(w)
      await w.back()
      await eventually(DEFAULT, async () => {
        const titles = (await w.rows()).map(row => row.title)
        return titles.includes(a.text(0)) && !titles.includes(a.text(1))
      }, 'the list has the new name')
    },
  ],
  ['A asks to delete the forum {text}', async (w, a) => openPanel(w, group(a.text(0)), 'Delete server')],
  ['A is asked about {text} before it goes', async (w, a) => (await settled(w, 'Delete server')).getByText(`Delete ${a.text(0)} with all`).waitFor({ timeout: DEFAULT })],
  ['A says yes to deleting the forum', async w => saved(w, 'Delete server', 'Delete server')],
  [
    'A has no forum {text}',
    async (w, a) => {
      await w.back()
      await eventually(DEFAULT, async () => !(await w.rows()).some(row => row.title === a.text(0)), 'its row goes')
    },
  ],
  [
    'A is not offered to delete the forum {text}',
    async (w, a) => {
      await openProfile(w, group(a.text(0)))
      await profile(w).locator('.tg-profile-rooms').getByRole('button').first().waitFor({ timeout: DEFAULT })
      if ((await profile(w).getByRole('button', { name: 'Delete server', exact: true }).count()) > 0) throw new Error('it is offered')
      await leave(w)
    },
  ],
  [
    'A is not offered a new topic in the forum {text}',
    async (w, a) => {
      await w.open(group(a.text(0)))
      await topicRow(w, 'Test topic').first().waitFor({ timeout: DEFAULT })
      if ((await w.page.getByRole('button', { name: 'New topic', exact: true }).count()) > 0) throw new Error('it is offered')
    },
  ],
  [
    'A posts {text} with {text} in the topic {text} of the forum {text}',
    async (w, a) => {
      await leave(w)
      await w.open(group(a.text(3)))
      await topicRow(w, a.text(2)).first().click()
      await press(w.page, 'New post')
      const dialog = w.page.getByRole('dialog', { name: 'New post', exact: true })
      await dialog.waitFor({ timeout: DEFAULT })
      await fill(dialog, 'Title', a.text(0))
      await fill(dialog, 'Text', a.text(1))
      await press(dialog, 'Post')
      await dialog.waitFor({ state: 'detached', timeout: DEFAULT })
    },
  ],
  [
    'the topic {text} of the forum {text} lists the post {text}',
    async (w, a) => {
      const { topicNames } = await room(w, a.text(1))
      if (!Object.values(topicNames).includes(a.text(2))) throw new Error('the mock has no such post')
      await leave(w)
      await w.open(group(a.text(1)))
      await topicRow(w, a.text(0)).first().click()
      await w.page.getByRole('list', { name: 'Posts', exact: true }).getByText(a.text(2)).first().waitFor({ timeout: DEFAULT })
    },
  ],
]
