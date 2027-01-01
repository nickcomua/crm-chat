// The sentences of scenarios/rooms.feature, word for word the network half's
// (integration/networks/src/steps/rooms.rs), and those of
// scenarios/ui-only/rooms.feature. A works in the panel a chat's profile (or
// the menu) opens (web/src/roomsView.ts); B's side and what the network was
// told are the mock's `room` and `folder_rules`
// (crates/mock-network/src/rooms.rs).
import { closeSettings } from '../../settings-pages.mjs'
import { COUNTS_NO_MEMBERS, DEFAULT, eventually } from '../world.mjs'
import { accountPage } from './ui-only.mjs'

const group = name => ({ kind: 'group', name })
const panel = (w, name) => w.page.getByRole('dialog', { name, exact: true })
export const profile = w => w.page.getByRole('complementary', { name: 'Profile' })
export const press = async (within, name) => within.getByRole('button', { name, exact: true }).click()
export const fill = async (within, label, text) => within.getByRole('textbox', { name: label, exact: true }).fill(text)

/** What the mock knows of a chat. */
const room = (w, chat) => w.world('room', { chat })
const groupRoom = (w, title) => room(w, { group: title })

/** A dialog that is open and done asking. */
export const settled = async (w, name) => {
  const dialog = panel(w, name)
  await dialog.waitFor({ timeout: DEFAULT })
  await eventually(DEFAULT, async () => (await dialog.getAttribute('aria-busy')) === 'false', `${name} is loaded`)
  return dialog
}

/** Closes whichever panel is open, and the profile under it. */
export const leave = async w => {
  const dialog = w.page.locator('.tg-room')
  if ((await dialog.count()) > 0) {
    await press(dialog, 'Close')
    await dialog.waitFor({ state: 'detached', timeout: DEFAULT })
  }
  const close = w.page.getByRole('button', { name: 'Close profile' })
  if ((await close.count()) > 0) await close.click()
  await closeSettings(w.page)
}

/** Opens what a row of A's account's page of Settings leads to. */
export const fromAccount = async (w, name) => {
  await leave(w)
  const settings = await accountPage(w)
  await settings.getByRole('button', { name: new RegExp(`^${name} of `, 'u') }).click()
}

export const openProfile = async (w, chat) => {
  await leave(w)
  await w.open(chat)
  if ((await profile(w).count()) === 0) await w.page.getByRole('button', { name: 'Chat info' }).click()
  await profile(w).waitFor({ timeout: DEFAULT })
}

/** A row's name, and the number it may show (how many members). */
export const withValue = row => new RegExp(`^${row}\\s*\\d*$`, 'u')

/** Opens a chat's profile and the panel its row `row` leads to. */
export const openPanel = async (w, chat, row, name = row) => {
  await openProfile(w, chat)
  await profile(w).locator('.tg-profile-rooms').getByRole('button', { name: withValue(row) }).click()
  return settled(w, name)
}

/** Ticks a box that is not ticked yet. */
const tick = async box => {
  if (!(await box.evaluate(el => el.checked))) await box.click()
}

export const menu = async (w, entry) => {
  await leave(w)
  await w.back()
  await w.page.getByRole('button', { name: 'Menu', exact: true }).click()
  await w.choose(entry)
}

/** Presses what asks first: Cancel leaves all as it was, a second press does it. */
export const pressSure = async (place, button) => {
  await press(place, button)
  await place.getByRole('alert').waitFor({ timeout: DEFAULT })
  await press(place, 'Cancel')
  await place.getByRole('alert').waitFor({ state: 'detached', timeout: DEFAULT })
  await press(place, button)
  await place.getByRole('alert').waitFor({ timeout: DEFAULT })
  await press(place, button)
}

/** Does what cannot be taken back, by a button that asks first; back from there. */
export const removed = async (w, name, button) => {
  await pressSure(panel(w, name), button)
  await panel(w, name).waitFor({ state: 'detached', timeout: DEFAULT })
}

/** Saves the open form: it goes once the network took it. */
export const saved = async (w, name, button = 'Save') => {
  await press(panel(w, name), button)
  await panel(w, name).waitFor({ state: 'detached', timeout: DEFAULT })
}

const owned = extra => async (w, a) => w.world('own_group', { title: a.text(0), owner: 'a', ...extra })

// Members.

const memberB = async (w, title) => {
  const dialog = await openPanel(w, group(title), 'Manage members', 'Members')
  return dialog.getByRole('list', { name: 'Members', exact: true }).getByRole('listitem', { name: 'B', exact: true })
}

/** B's row says these words under the name, or none. */
const bIs = async (w, title, words) => {
  const row = await memberB(w, title)
  await row.waitFor({ timeout: DEFAULT })
  const said = (await row.textContent()).replace(/online/u, '')
  if (words.length === 0 ? /admin|restricted|banned/u.test(said) : !words.every(word => said.includes(word))) throw new Error(`B's row reads ${said}`)
  await leave(w)
}

const changeB = async (w, title) => {
  await (await memberB(w, title)).getByRole('button', { name: 'Change B', exact: true }).click()
  return settled(w, 'Member')
}

/** Whether the network the mock poses as has a capability. */
const has = async (w, name) => (await w.world('capabilities', {})).includes(name)

/** The group's one link, where it has no more than that. */
const theLink = dialog => dialog.getByRole('list', { name: 'Invite links', exact: true }).getByRole('listitem').first()

const pickRole = (dialog, role) => dialog.getByRole('combobox', { name: 'What they are here', exact: true }).selectOption(role)

// Topics.

/** The panel of what the members may do. */
const RULES = 'What members may do'

export const topicNamed = async (w, forum, name) => {
  await leave(w)
  if ((await w.page.getByRole('button', { name: `Change topic ${name}`, exact: true }).count()) === 0) await w.open(group(forum))
  await w.page.getByRole('button', { name: `Change topic ${name}`, exact: true }).click()
  return settled(w, 'Topic')
}

const keptTopic = async (w, forum, name) => {
  const { topics, topicNames } = await groupRoom(w, forum)
  const id = Object.entries(topicNames).find(([, known]) => known === name)?.[0]
  if (id === undefined) throw new Error(`the mock has no topic ${name}, only ${Object.values(topicNames)}`)
  return topics[id] ?? {}
}

const topicPress = button => async (w, a) => {
  await topicNamed(w, a.text(1), a.text(0))
  await saved(w, 'Topic', button)
}

const topicIs = field => async (w, a) => eventually(DEFAULT, async () => (await keptTopic(w, a.text(1), a.text(0)))[field] === true, `the topic is ${field}`)

// The list.

const folderTab = (w, name) => w.page.getByRole('tab', { name: new RegExp(`^${name}\\b`, 'u') })
const place = async (w, chat) => (await w.rows()).findIndex(row => row.title === w.titleOf(chat))

export const roomSteps = [
  ['A has the group {text} of its own with B in it', owned({})],
  ['A has the forum {text} of its own', owned({ forum: true })],
  [
    'A has the channel {text} of its own',
    async (w, a) => {
      await menu(w, 'New channel')
      const dialog = await settled(w, 'New channel')
      await fill(dialog, 'Channel name', a.text(0))
      await saved(w, 'New channel', 'Create')
      await eventually(DEFAULT, async () => (await w.openTitle()) === a.text(0), 'the new channel opens')
    },
  ],
  [
    'the group {text} has {n} members',
    async (w, a) => {
      const dialog = await openPanel(w, group(a.text(0)), 'Manage members', 'Members')
      const rows = dialog.getByRole('list', { name: 'Members', exact: true }).locator('.tg-room-row')
      await eventually(DEFAULT, async () => (await rows.count()) === a.n(1), `${a.n(1)} are listed`)
      await leave(w)
      if (COUNTS_NO_MEMBERS.includes(w.pose)) return
      const says = `${a.n(1)} members`
      await eventually(DEFAULT, async () => (await w.page.locator('.tg-open-chat header').first().textContent()).includes(says), `the header says ${says}`)
    },
  ],
  ['B is a member of the group {text}', async (w, a) => bIs(w, a.text(0), [])],
  ['B is an admin of the group {text}', async (w, a) => bIs(w, a.text(0), ['admin'])],
  ['B is an admin of the group {text} called {text}', async (w, a) => bIs(w, a.text(0), ['admin', a.text(1)])],

  [
    'B is not in the group {text}',
    async (w, a) => {
      const row = await memberB(w, a.text(0))
      await eventually(DEFAULT, async () => (await row.count()) === 0, 'B is not listed')
      await leave(w)
      const { members } = await groupRoom(w, a.text(0))
      if (members.includes('b')) throw new Error('the mock still has B in it')
    },
  ],
  [
    'A makes B an admin of the group {text}',
    async (w, a) => {
      const dialog = await changeB(w, a.text(0))
      await pickRole(dialog, 'Admin')
      if (await has(w, 'adminRights')) await tick(dialog.getByRole('checkbox', { name: 'Add people', exact: true }))
      await saved(w, 'Member')
    },
  ],
  [
    'A makes B an admin of the group {text} called {text}',
    async (w, a) => {
      const dialog = await changeB(w, a.text(0))
      await pickRole(dialog, 'Admin')
      for (const right of ['Pin messages', 'Add people']) await tick(dialog.getByRole('checkbox', { name: right, exact: true }))
      await fill(dialog, 'Tag beside the name', a.text(1))
      await saved(w, 'Member')
    },
  ],
  [
    'A makes B a plain member of the group {text}',
    async (w, a) => {
      await pickRole(await changeB(w, a.text(0)), 'Member')
      await saved(w, 'Member')
    },
  ],
  [
    'A removes B from the group {text}',
    async (w, a) => {
      await changeB(w, a.text(0))
      await removed(w, 'Member', 'Remove from group')
    },
  ],
  ['B lets nobody add them to the group {text}', async (w, a) => w.world('shy', { chat: { group: a.text(0) }, user: 'b' })],
  [
    'A cannot add B to the group {text}',
    async (w, a) => {
      const members = await openPanel(w, group(a.text(0)), 'Manage members', 'Members')
      await press(members, 'Add people')
      const dialog = await settled(w, 'Add people')
      await tick(dialog.getByRole('checkbox', { name: 'B', exact: true }))
      await press(dialog, 'Add')
      await dialog.getByRole('alert').filter({ hasText: /choose who may add them/ }).waitFor({ timeout: DEFAULT })
      const { members: inside } = await groupRoom(w, a.text(0))
      if (inside.includes('b')) throw new Error('B was added')
    },
  ],
  [
    'A sends B an invite to the group {text}',
    async w => {
      await press(await settled(w, 'Add people'), 'Send an invite')
      await settled(w, 'Members')
      await leave(w)
    },
  ],
  [
    'B takes the invite to the group {text}',
    async (w, a) => {
      const { messages } = await w.view({ kind: 'direct' })
      if (!messages.some(m => m.text === `Group invite: ${a.text(0)}`)) throw new Error('B has no invite')
      await w.world('take_invite', { chat: { group: a.text(0) }, user: 'b' })
    },
  ],
  [
    'the recent actions in the group {text} name B',
    async (w, a) => {
      const dialog = await openPanel(w, group(a.text(0)), 'Recent actions')
      await dialog.getByRole('list', { name: 'Recent actions', exact: true }).getByText(/ B\b/u).first().waitFor({ timeout: DEFAULT })
      await leave(w)
    },
  ],
  [
    'A puts {text} before the name of the group {text}',
    async (w, a) => {
      const dialog = await openPanel(w, group(a.text(1)), 'Edit group', 'Edit')
      await fill(dialog, 'Name', `${a.text(0)} ${a.text(1)}`)
      await saved(w, 'Edit')
      w.notes.renamed = `${a.text(0)} ${a.text(1)}`
    },
  ],
  [
    'A takes {text} off the name of the group {text}',
    async (w, a) => {
      const dialog = await openPanel(w, group(`${a.text(0)} ${a.text(1)}`), 'Edit group', 'Edit')
      await fill(dialog, 'Name', a.text(1))
      await saved(w, 'Edit')
    },
  ],
  [
    'B sees {text} before the name of the group {text}',
    async (w, a) => {
      const title = `${a.text(0)} ${a.text(1)}`
      await eventually(DEFAULT, async () => (await w.openTitle()) === title, `the chat is called ${title}`)
      await groupRoom(w, title)
    },
  ],
  [
    'B sees the group {text} by its old name',
    async (w, a) => {
      await eventually(DEFAULT, async () => (await w.openTitle()) === a.text(0), `the chat is called ${a.text(0)}`)
      await groupRoom(w, a.text(0))
    },
  ],
  [
    'A makes an invite link to the group {text} that asks',
    async (w, a) => {
      if (!(await has(w, 'manyLinks'))) {
        const known = theLink(await openPanel(w, group(a.text(0)), 'Invite links'))
        w.notes.link = await known.getAttribute('aria-label')
        await press(known, 'Change')
        await tick((await settled(w, 'Invite link')).getByRole('checkbox', { name: 'An admin lets each one in', exact: true }))
        await saved(w, 'Invite link')
        await theLink(await settled(w, 'Invite links')).getByText('an admin lets each in').waitFor({ timeout: DEFAULT })
        return leave(w)
      }
      await press(await openPanel(w, group(a.text(0)), 'Invite links'), 'New link')
      const dialog = await settled(w, 'Invite link')
      await fill(dialog, 'Name (only admins see it)', 'Scenario')
      await tick(dialog.getByRole('checkbox', { name: 'An admin lets each one in', exact: true }))
      await saved(w, 'Invite link', 'Make link')
      const link = (await settled(w, 'Invite links')).getByRole('listitem', { name: 'Scenario', exact: true })
      await link.getByText('an admin lets each in').waitFor({ timeout: DEFAULT })
      await leave(w)
    },
  ],
  [
    'A opens the invite link to the group {text}',
    async (w, a) => {
      const url = await w.world('link', { chat: { group: a.text(0) }, kind: 'invite' })
      await w.peer('b', 'send', { chat: 'direct', text: url })
      await w.open({ kind: 'direct' })
      await w.page.locator(`.tg-open-chat a[href="${url}"]`).last().click({ timeout: DEFAULT })
    },
  ],
  ['B asks to join the group {text} by that link', async (w, a) => w.world('ask_to_join', { chat: { group: a.text(0) }, user: 'b' })],
  [
    'B is among those who ask to join the group {text}',
    async (w, a) => {
      const dialog = await openPanel(w, group(a.text(0)), 'Requests to join')
      await dialog.getByRole('listitem', { name: 'B', exact: true }).waitFor({ timeout: DEFAULT })
      await leave(w)
    },
  ],
  [
    'A lets B into the group {text}',
    async (w, a) => {
      const dialog = await openPanel(w, group(a.text(0)), 'Requests to join')
      await press(dialog.getByRole('listitem', { name: 'B', exact: true }), 'Let in')
      await dialog.getByText('Nobody asks to join', { exact: true }).waitFor({ timeout: DEFAULT })
      await leave(w)
    },
  ],
  [
    'A ends that invite link of the group {text}',
    async (w, a) => {
      const dialog = await openPanel(w, group(a.text(0)), 'Invite links')
      const many = await has(w, 'manyLinks')
      await pressSure(many ? dialog.getByRole('listitem', { name: 'Scenario', exact: true }) : theLink(dialog), many ? 'End' : 'Make another')
      await settled(w, 'Invite links')
      await leave(w)
    },
  ],
  [
    'that invite link of the group {text} has ended',
    async (w, a) => {
      const link = async () => (await groupRoom(w, a.text(0))).links.find(known => (w.notes.link === undefined ? known.name === 'Scenario' : known.link === w.notes.link))
      await eventually(DEFAULT, async () => (await link())?.ended === true, 'the link has ended')
    },
  ],
  [
    'A clears the history of the group {text}',
    async (w, a) => {
      await openPanel(w, group(a.text(0)), 'Clear history')
      await saved(w, 'Clear history', 'Clear')
    },
  ],
  [
    'A clears the history of the group {text} for everyone',
    async (w, a) => {
      const dialog = await openPanel(w, group(a.text(0)), 'Clear history')
      const everyone = dialog.getByRole('checkbox', { name: 'For everyone in it', exact: true })
      if ((await everyone.count()) > 0) await tick(everyone)
      await saved(w, 'Clear history', 'Clear')
    },
  ],
  [
    'neither A nor B has {text} in the group {text}',
    async (w, a) => {
      await leave(w)
      await w.open(group(a.text(1)))
      await eventually(DEFAULT, async () => !(await w.thread()).messages.some(m => m.text === a.text(0)), 'the message leaves the page')
      const { messages } = await w.view(group(a.text(1)))
      if (messages.some(m => m.text === a.text(0) && m.deleted !== true)) throw new Error('B still has it')
    },
  ],
  [
    'A makes the topic {text} in the forum {text}',
    async (w, a) => {
      await w.open(group(a.text(1)))
      await press(w.page, 'New topic')
      await fill(await settled(w, 'Topic'), 'Topic name', a.text(0))
      await saved(w, 'Topic', 'Create')
      await w.page.getByRole('button', { name: `Topic ${a.text(0)}`, exact: true }).first().waitFor({ timeout: DEFAULT })
    },
  ],
  [
    'A renames the topic {text} in the forum {text} to {text}',
    async (w, a) => {
      await fill(await topicNamed(w, a.text(1), a.text(0)), 'Topic name', a.text(2))
      await saved(w, 'Topic')
    },
  ],
  [
    'the forum {text} has the topic {text}',
    async (w, a) => {
      await w.page.getByRole('button', { name: `Topic ${a.text(1)}`, exact: true }).first().waitFor({ timeout: DEFAULT })
      await keptTopic(w, a.text(0), a.text(1))
    },
  ],
  ['A pins the topic {text} in the forum {text}', topicPress('Pin')],
  ['A closes the topic {text} in the forum {text}', topicPress('Close topic')],
  ['the topic {text} in the forum {text} is pinned', topicIs('pinned')],
  ['the topic {text} in the forum {text} is closed', topicIs('closed')],
  [
    'A makes the folder {text} with {chat} in it',
    async (w, a) => {
      await fromAccount(w, 'Folders')
      await press(await settled(w, 'Folders'), 'New folder')
      const dialog = await settled(w, 'Folder')
      await fill(dialog, 'Folder name', a.text(0))
      await tick(dialog.getByRole('list', { name: 'Chats in the folder', exact: true }).getByRole('checkbox', { name: w.titleOf(a.chat(1)), exact: true }).first())
      await saved(w, 'Folder')
      await leave(w)
    },
  ],
  [
    '{chat} is in the folder {text}',
    async (w, a) => {
      await leave(w)
      await w.back()
      await folderTab(w, a.text(1)).click()
      await eventually(DEFAULT, async () => (await w.rows()).map(row => row.title).join() === w.titleOf(a.chat(0)), 'the folder shows the chat alone')
      await folderTab(w, 'All').click()
    },
  ],
  [
    'A deletes the folder {text}',
    async (w, a) => {
      await fromAccount(w, 'Folders')
      await press(await settled(w, 'Folders'), `Change ${a.text(0)}`)
      await settled(w, 'Folder')
      await removed(w, 'Folder', 'Delete folder')
      await leave(w)
    },
  ],
  [
    'A has no folder {text}',
    async (w, a) => {
      await eventually(DEFAULT, async () => (await folderTab(w, a.text(0)).count()) === 0, 'its tab goes')
      const { folders } = await w.world('folder_rules')
      if (folders.some(folder => folder.title === a.text(0))) throw new Error('the mock still has it')
    },
  ],
  [
    'the group {text} is among the groups A shares with B',
    async (w, a) => {
      await openProfile(w, { kind: 'direct' })
      await profile(w).locator('.tg-profile-rooms').getByRole('button', { name: /^Groups in common/u }).click()
      const dialog = await settled(w, 'Groups in common')
      await dialog.getByRole('button', { name: `Open ${a.text(0)}`, exact: true }).waitFor({ timeout: DEFAULT })
      await leave(w)
    },
  ],
  [
    'the post {text} in the channel {text} says how many saw it',
    async (w, a) => {
      await w.open({ kind: 'channel', name: a.text(1) })
      // The post may still be on its way.
      await eventually(DEFAULT, async () => {
        await w.world('views', { chat: { channel: a.text(1) }, text: a.text(0), views: 1234 })
        return true
      }, 'the network has the post')
      await w.page.locator('.tg-message', { hasText: a.text(0) }).locator('.tg-views', { hasText: '1.2K' }).waitFor({ timeout: DEFAULT })
    },
  ],
  [
    'A moves {chat} above {chat}',
    async (w, a) => {
      await w.rowMenu(a.chat(0))
      await w.entry('Move up', w.page.getByRole('menu', { name: 'Chat actions' })).click()
      await w.calm(0)
    },
  ],
  [
    '{chat} is above {chat}',
    async (w, a) => {
      await eventually(
        DEFAULT,
        async () => {
          const [upper, lower] = [await place(w, a.chat(0)), await place(w, a.chat(1))]
          return (upper >= 0 && upper < lower) || { seen: (await w.rows()).map(row => row.title) }
        },
        'the order in the list',
      )
    },
  ],
]

const chosenBar = w => w.page.getByRole('toolbar', { name: 'Chosen chats', exact: true })

const CATALOGUE = 'https://wa.me/c/99966000002'

export const roomUiSteps = [
  [
    'the network says that B is {text}',
    async (w, a) => {
      // Open first: rows are clicked by a title without a badge.
      await w.open({ kind: 'direct' })
      await w.world('badge', { chat: 'direct', badge: a.text(0) })
    },
  ],
  ['the badge {text} stands after the name of {chat}', async (w, a) => {
    const after = place => w.page.locator(place).getByRole('img', { name: a.text(0), exact: true }).first().waitFor({ timeout: DEFAULT })
    await after('.tg-open-chat header')
    // A phone shows the list or the chat.
    await w.back()
    await after('.chat-row')
  }],
  [
    'B is a business at {text}, open {text}',
    async (w, a) => w.world('shop', { chat: 'direct', shop: { address: a.text(0), hours: [a.text(1)], catalogue: CATALOGUE } }),
  ],
  [
    'the profile of B says {text}',
    async (w, a) => {
      await openProfile(w, { kind: 'direct' })
      await profile(w).getByText(a.text(0), { exact: true }).waitFor({ timeout: DEFAULT })
    },
  ],
  ['the profile of B leads to its catalogue', async w => profile(w).locator(`a[href="${CATALOGUE}"]`).waitFor({ timeout: DEFAULT })],
  ['{n} more people are online in the group {text}', async (w, a) => w.world('headcount', { chat: { group: a.text(1) }, online: a.n(0) })],
  [
    'the group {text} says {text}',
    async (w, a) => {
      const says = async () => (await w.page.locator('.tg-open-chat header').first().textContent()).includes(a.text(1)) || { seen: await w.page.locator('.tg-open-chat header').first().textContent() }
      await w.open(group(a.text(0)))
      await eventually(DEFAULT, says, `the header says ${a.text(1)}`)
    },
  ],
  [
    'A chooses {chat} and {chat}',
    async (w, a) => {
      await menu(w, 'Choose chats')
      for (const at of [0, 1]) await w.clickRow(a.chat(at))
      await chosenBar(w).getByText('2 chosen', { exact: true }).waitFor({ timeout: DEFAULT })
    },
  ],
  ['A presses {text} for the chosen chats', async (w, a) => press(chosenBar(w), a.text(0))],
  ['no chats are being chosen', async w => chosenBar(w).waitFor({ state: 'detached', timeout: DEFAULT })],
  [
    'A marks all chats read',
    async w => {
      await menu(w, 'Mark all as read')
      await w.calm(0)
    },
  ],
  ['no chat is unread', async w => eventually(DEFAULT, async () => (await w.rows()).every(row => row.badge === 0), 'no row counts unread messages')],
  [
    'A sets slow mode of {text} in the topic {text} of the forum {text}',
    async (w, a) => {
      const change = w.page.getByRole('button', { name: `Change topic ${a.text(1)}`, exact: true })
      await w.open(group(a.text(2)))
      await change.click()
      // Where topics can be changed too, the rules are one of the ways on.
      if (await has(w, 'runForums')) await press(await settled(w, 'Topic'), 'What may be written in it')
      const dialog = await settled(w, RULES)
      await dialog.getByText(a.text(1), { exact: true }).waitFor({ timeout: DEFAULT })
      await dialog.getByRole('combobox', { name: 'Slow mode: between two messages of one', exact: true }).selectOption({ label: a.text(0) })
      await saved(w, RULES)
    },
  ],
  [
    'the forum {text} has slow mode of {n} seconds',
    async (w, a) => eventually(DEFAULT, async () => (await w.world('rights', { chat: { group: a.text(0) } })).slow === a.n(1), 'slow mode is set'),
  ],
]
