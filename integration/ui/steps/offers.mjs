// The step of scenarios/ui-only/offers.feature: what the page offers beside
// what the network says it can (web/src/networks.ts, `capabilities()` of the
// mock's posed network). Scenarios that use a thing are skipped where a
// network lacks it; this one sees that the page then does not show it.
import { writeFile } from 'node:fs/promises'
import { join } from 'node:path'

import { attachFiles } from '../../driver.mjs'
import { DEFAULT, eventually } from '../world.mjs'
import { accountsTab } from './ui-only.mjs'

const B_ROW = { kind: 'direct' }

/** What an open menu's entries say. */
const entriesOf = menu => menu.locator('button').evaluateAll(all => all.map(one => (one.getAttribute('aria-label') ?? one.textContent).trim()))

/** What each place offers: a control's name, and what the network needs for it. */
const CHAT_MENU = [
  [/^Auto-delete$/, 'autoDelete'],
  [/^(Mute|Unmute)$/, 'mute'],
  [/^Go to first message$/, 'firstMessage'],
  [/^Deleted messages$/, 'kept'],
  [/^Ghost mode/, 'ghost'],
  [/^Block and report$/, 'reportSpam'],
  [/^Delete chat$/, 'deleteChat'],
]
const ROW_MENU = [
  [/^(Pin|Unpin)$/, 'pinChats'],
  [/^(Archive|Unarchive)$/, 'archive'],
  [/^(Mute|Unmute)$/, 'mute'],
  [/^Mark as (un)?read$/, 'markUnread'],
]
const MESSAGE_MENU = [
  [/^Edit$/, 'edit'],
  [/^Delete$/, 'delete'],
]
const ATTACH_MENU = [
  [/^(Photo or video|Camera)$/, 'photos'],
  [/^(File|Music)$/, 'files'],
  [/^Contact$/, 'contacts'],
]
const PROFILE_TABS = [
  [/^(Media|Files|Links|Music|Voice|GIFs)$/, 'profile'],
  [/^Posts$/, 'posts'],
]

/** Notes where a control and what the network can do disagree. */
const comparing = can => {
  const wrong = []
  const compare = (place, names, wanted) => {
    for (const [name, need] of wanted) {
      const there = names.some(one => name.test(one))
      if (there !== can.includes(need)) wrong.push(`${place}: ${name.source} is ${there ? '' : 'not '}there, and the network has ${can.includes(need) ? '' : 'no '}${need}`)
    }
  }
  return { wrong, compare, one: (place, there, need) => compare(place, there ? ['it'] : [], [[/^it$/, need]]) }
}

const shutMenu = async (w, name) => {
  await w.page.press('Escape')
  await eventually(DEFAULT, async () => (await w.page.getByRole('menu', { name, exact: true }).count()) === 0, `${name} closes`)
}

export const offersSteps = [
  [/^A searches the chat list for the word "([^"]*)"$/u, async (w, a) => {
    await w.back()
    await w.page.getByRole('searchbox', { name: 'Search chats' }).fill(a.text(0))
  }],
  [
    /^the search says how far it looked, in the list and in the chat with B$/u,
    async w => {
      const can = await w.world('capabilities', {})
      // Before Enter, then after it where the network waits for it.
      const results = w.page.getByRole('region', { name: 'Search results' })
      const says = async (pattern, there, what) =>
        eventually(DEFAULT, async () => {
          const text = (await results.textContent()) ?? ''
          return pattern.test(text) === there || { seen: text }
        }, `the list's search ${there ? 'says' : 'does not say'} ${what}`)
      await eventually(DEFAULT, async () => (await results.count()) > 0, 'the results show')
      await says(/Press Enter to search/, can.includes('searchOnEnter'), 'to press Enter')
      await says(/only the messages on this device are searched/, !can.includes('wholeSearch'), 'that it looked on this device only')
      await w.page.press('Enter')
      await says(/Press Enter to search/, false, 'to press Enter, after it')

      await w.page.getByRole('searchbox', { name: 'Search chats' }).fill('')
      await w.open(B_ROW)
      await w.page.getByRole('button', { name: 'Search', exact: true }).click()
      const field = w.page.getByRole('searchbox', { name: 'Search messages' })
      await field.fill('nowhere to be found')
      const count = w.page.locator('.tg-chat-search').getByRole('status')
      const reads = async wanted => eventually(DEFAULT, async () => {
        const text = ((await count.textContent()) ?? '').trim()
        return text === wanted || { seen: text }
      }, `the chat's search reads ${wanted}`)
      if (can.includes('searchOnEnter')) {
        await reads('Press Enter')
        await w.page.press('Enter')
      }
      await reads(can.includes('wholeSearch') ? 'No results' : 'No results on this device')
    },
  ],
  [
    /^the page offers what the network can, and nothing it cannot$/u,
    async w => {
      const can = await w.world('capabilities', {})
      const { wrong, compare, one } = comparing(can)
      const menu = name => w.page.getByRole('menu', { name, exact: true })
      const shut = name => shutMenu(w, name)

      // A profile shows a tab only for what the chat has.
      if (can.includes('profile')) {
        await w.peer('b', 'send_media', { chat: 'direct', kind: 'photo' })
        await eventually(DEFAULT, async () => (await w.thread()).messages.some(m => !m.mine && m.media.includes('photo')), "B's photo comes")
      }

      // A message's menu, once the network said what the message allows.
      const { id } = await eventually(DEFAULT, async () => {
        const mine = (await w.thread()).messages.find(m => m.text === 'mine to look at' && m.id != null)
        return mine === undefined ? { seen: 'not sent yet' } : { ok: true, id: mine.id }
      }, 'the message is sent')
      await w.messageMenu(id)
      compare('message menu', await entriesOf(menu('Message menu')), MESSAGE_MENU)
      await shut('Message menu')

      // When B was last online, only where the network tells.
      one("the header's last seen", /online|last seen/.test((await w.thread()).status), 'presence')
      // The chat's header: no menu button when the menu would be empty.
      one('header search', (await w.page.getByRole('button', { name: 'Search', exact: true }).count()) > 0, 'search')
      const button = w.page.getByRole('button', { name: 'Chat menu', exact: true })
      if ((await button.count()) > 0) {
        await w.chatMenu()
        await menu('Chat menu').waitFor({ timeout: DEFAULT })
        const entries = await entriesOf(menu('Chat menu'))
        compare('chat menu', entries, CHAT_MENU)
        if (entries.length === 0) wrong.push('chat menu: it is empty')
        if (entries.includes('Create poll') && !can.includes('polls')) wrong.push('chat menu: Create poll is there, and the network has no polls')
        await shut('Chat menu')
      } else {
        compare('chat menu (no button)', [], CHAT_MENU)
      }

      // The composer.
      one('record button', (await w.page.getByRole('button', { name: 'Record voice message', exact: true }).count()) > 0, 'voice')
      await w.page.getByRole('button', { name: 'Attach', exact: true }).click()
      const attach = w.page.locator('.tg-attach-menu')
      await attach.waitFor({ timeout: DEFAULT })
      const attached = await attach.locator('button, label').evaluateAll(all => all.map(each => each.textContent.trim()))
      compare('attach menu', attached, ATTACH_MENU)
      if (!attached.includes('Location')) wrong.push('attach menu: Location is not there (a map link where the network has no places)')
      if (attached.includes('Poll') && !can.includes('polls')) wrong.push('attach menu: Poll is there, and the network has no polls')
      await w.page.press('Escape')
      await eventually(DEFAULT, async () => (await attach.count()) === 0, 'the attach menu closes')

      // The profile.
      await w.page.getByRole('button', { name: 'Chat info' }).click()
      const profile = w.page.getByRole('complementary', { name: 'Profile' })
      await profile.waitFor({ timeout: DEFAULT })
      const tabs = () => profile.getByRole('tab').evaluateAll(all => all.map(each => (each.getAttribute('aria-label') ?? each.textContent).trim()))
      // It asks the network what the chat has first.
      await eventually(DEFAULT, async () => (await tabs()).length > 0 || !can.includes('profile'), 'the profile lists its tabs')
      await w.calm(500)
      compare('profile', await tabs(), PROFILE_TABS)
      one('encryption', (await profile.getByRole('button', { name: 'Encryption', exact: true }).count()) > 0, 'chatKeys')
      // The network is asked for its themes as the chat opens.
      if (can.includes('chatThemes')) await profile.getByLabel('Chat theme', { exact: true }).waitFor({ timeout: DEFAULT })
      one('chat theme', (await profile.getByLabel('Chat theme', { exact: true }).count()) > 0, 'chatThemes')
      await w.page.getByRole('button', { name: 'Close profile' }).click()

      // The chat's row, the main menu and the settings.
      await w.rowMenu(B_ROW)
      await menu('Chat actions').waitFor({ timeout: DEFAULT })
      const row = await entriesOf(menu('Chat actions'))
      compare('row menu', row, ROW_MENU)
      // The same for several chats: the bar over the list. Where it could do
      // nothing, chats are not chosen.
      const choosing = ROW_MENU.some(([, need]) => can.includes(need))
      if (row.includes('Choose') !== choosing) wrong.push(`row menu: Choose is ${choosing ? 'not ' : ''}there, and the bar of chosen chats has ${choosing ? 'something' : 'nothing'} to do`)
      if (row.includes('Choose')) {
        await w.entry('Choose', menu('Chat actions')).click()
        const chosen = w.page.getByRole('toolbar', { name: 'Chosen chats', exact: true })
        await chosen.waitFor({ timeout: DEFAULT })
        compare('chosen chats', await entriesOf(chosen), ROW_MENU)
        await chosen.getByRole('button', { name: 'Stop choosing chats', exact: true }).click()
        await eventually(DEFAULT, async () => (await chosen.count()) === 0, 'the bar of chosen chats closes')
      } else {
        await shut('Chat actions')
      }
      await w.page.getByRole('button', { name: 'Menu', exact: true }).click()
      await menu('Menu').waitFor({ timeout: DEFAULT })
      const main = await entriesOf(menu('Menu'))
      compare('main menu', main, [[/^Saved messages$/, 'savedMessages'], [/^Archived chats$/, 'archive']])
      if (main.includes('Choose chats') !== choosing) wrong.push(`main menu: Choose chats is ${choosing ? 'not ' : ''}there`)
      await shut('Menu')
      const settings = await accountsTab(w)
      await settings.getByRole('button', { name: /^Log out of / }).first().waitFor({ timeout: DEFAULT })
      one('own bio', (await settings.getByRole('button', { name: /^Bio of / }).count()) > 0, 'ownBio')
      one('proxy', (await settings.getByRole('button', { name: /^Proxy for / }).count()) > 0, 'proxy')
      const own = settings.getByRole('button', { name: /^Settings of / }).first()
      const pages = [[/^Devices$/, 'devices'], [/^Name and username$/, 'ownDetails'], [/^Privacy$/, 'privacy'], [/^Blocked people$/, 'blockedList'], [/^Spam$/, 'reportSpam'], [/^Storage$/, 'storage'], [/^Password and login e-mail$/, 'accountPassword'], [/^Passkeys$/, 'passkeys']]
      if ((await own.count()) > 0) {
        await own.click()
        const panel = w.page.locator('.tg-account-settings')
        await panel.waitFor({ timeout: DEFAULT })
        // A network with one page has no menu: it opens at once.
        const title = await panel.getAttribute('aria-label')
        compare('account settings', title.startsWith('Settings of ') ? await entriesOf(panel) : [title], pages)
        await panel.getByRole('button', { name: 'Close account settings', exact: true }).click()
      } else {
        compare('account settings (no button)', [], pages)
      }
      await settings.getByRole('tab', { name: 'Contacts', exact: true }).click()
      await settings.getByRole('tabpanel', { name: 'Contacts' }).waitFor({ timeout: DEFAULT })
      one('finding contacts', (await settings.getByRole('switch', { name: /^Find contacts on / }).count()) > 0, 'matchContacts')
      await settings.getByRole('button', { name: 'Close settings', exact: true }).click()
      if (wrong.length > 0) throw new Error(wrong.join('\n'))
    },
  ],
  [
    /^stories, groups, stickers, albums and Send's menu are there where the network has them, and only there$/u,
    async w => {
      const can = await w.world('capabilities', {})
      const { wrong, compare, one } = comparing(can)
      const menu = name => w.page.getByRole('menu', { name, exact: true })

      // The list: the row of stories, and New group.
      if (can.includes('stories')) {
        await w.peer('b', 'post_story', { kind: 'photo', text: 'a story' })
        await eventually(DEFAULT, async () => (await w.page.getByRole('button', { name: 'Stories of B', exact: true }).count()) > 0, 'B is in the stories row')
      } else {
        one('stories row', (await w.page.getByRole('group', { name: 'Stories', exact: true }).count()) > 0, 'stories')
      }
      await w.page.getByRole('button', { name: 'Menu', exact: true }).click()
      await menu('Menu').waitFor({ timeout: DEFAULT })
      compare('main menu', await entriesOf(menu('Menu')), [[/^New group$/, 'groupAdmin'], [/^Add a story$/, 'postStories']])
      await shutMenu(w, 'Menu')

      // A group: who is in it, and leaving it.
      if (can.includes('groups')) {
        await w.open({ kind: 'group', name: 'Test group' })
        const button = w.page.getByRole('button', { name: 'Chat menu', exact: true })
        await button.click()
        await menu('Chat menu').waitFor({ timeout: DEFAULT })
        const leaves = (await entriesOf(menu('Chat menu'))).includes('Leave group')
        if (leaves !== (can.includes('groupAdmin') || can.includes('deleteChat'))) wrong.push(`the group's menu: Leave group is ${leaves ? '' : 'not '}there`)
        await shutMenu(w, 'Chat menu')
        await w.page.getByRole('button', { name: 'Chat info' }).click()
        const profile = w.page.getByRole('complementary', { name: 'Profile' })
        await profile.waitFor({ timeout: DEFAULT })
        await w.calm(500)
        one("the group's Members", (await profile.getByRole('tab', { name: 'Members', exact: true }).count()) > 0, 'groupMembers')
        await w.page.getByRole('button', { name: 'Close profile' }).click()
      }

      // Send's menu: no menu where it would be empty.
      await w.open(B_ROW)
      await w.type('not sent')
      await w.page.getByRole('button', { name: 'Send', exact: true }).rightClick()
      const send = menu('Send options')
      if (can.includes('silent') || can.includes('scheduled')) await send.waitFor({ timeout: DEFAULT })
      else await w.calm(300)
      const open = (await send.count()) > 0
      compare("Send's menu", open ? await entriesOf(send) : [], [[/^Send without sound$/, 'silent'], [/^Schedule message$/, 'scheduled']])
      if (open) await shutMenu(w, 'Send options')
      await w.type('')

      // Stickers go wherever pictures do.
      await w.page.getByRole('button', { name: 'Emoji', exact: true }).click()
      await w.page.getByRole('tab', { name: 'Emoji', exact: true }).waitFor({ timeout: DEFAULT })
      one('Stickers', (await w.page.getByRole('tab', { name: 'Stickers', exact: true }).count()) > 0, 'photos')
      await w.page.press('Escape')

      // Two photos sent at once: one album, or two messages.
      if (can.includes('photos')) {
        const sample = await w.world('sample', { kind: 'photo' })
        const paths = ['one', 'two'].map(name => join(w.options.profile, `${name}-${sample.name}`))
        for (const path of paths) await writeFile(path, Buffer.from(sample.data, 'base64'))
        await attachFiles(w.page, paths, { send: false })
        const preview = w.page.locator('.tg-send-preview')
        await preview.getByRole('button', { name: 'Send', exact: true }).waitFor({ timeout: DEFAULT })
        one('sending a picture as a file', (await preview.getByRole('checkbox', { name: 'Send as a file, nothing made smaller' }).count()) > 0, 'pictureFiles')
        await preview.getByRole('button', { name: 'Send', exact: true }).click()
        const sent = await eventually(DEFAULT, async () => {
          const mine = (await w.thread()).messages.filter(m => m.mine && m.media.some(kind => kind === 'photo' || kind === 'album'))
          const album = mine.some(m => m.media.includes('album'))
          return album || mine.length === 2 ? { ok: true, album } : { seen: mine.map(m => m.media) }
        }, 'both photos are in the chat')
        one('an album of two photos', sent.album, 'albums')
      }
      if (wrong.length > 0) throw new Error(wrong.join('\n'))
    },
  ],
]
