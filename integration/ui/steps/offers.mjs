// The step of scenarios/ui-only/offers.feature: what the page offers beside
// what the network says it can (web/src/networks.ts, `capabilities()` of the
// mock's posed network). Scenarios that use a thing are skipped where a
// network lacks it; this one sees that the page then does not show it.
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

export const offersSteps = [
  [
    /^the page offers what the network can, and nothing it cannot$/u,
    async w => {
      const can = await w.world('capabilities', {})
      const wrong = []
      const compare = (place, names, wanted) => {
        for (const [name, need] of wanted) {
          const there = names.some(one => name.test(one))
          if (there !== can.includes(need)) wrong.push(`${place}: ${name.source} is ${there ? '' : 'not '}there, and the network has ${can.includes(need) ? '' : 'no '}${need}`)
        }
      }
      const one = (place, there, need) => compare(place, there ? ['it'] : [], [[/^it$/, need]])
      const menu = name => w.page.getByRole('menu', { name, exact: true })
      const shut = async name => {
        await w.page.press('Escape')
        await eventually(DEFAULT, async () => (await menu(name).count()) === 0, `${name} closes`)
      }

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
      compare('row menu', await entriesOf(menu('Chat actions')), ROW_MENU)
      await shut('Chat actions')
      await w.page.getByRole('button', { name: 'Menu', exact: true }).click()
      await menu('Menu').waitFor({ timeout: DEFAULT })
      const main = await entriesOf(menu('Menu'))
      compare('main menu', main, [[/^Saved messages$/, 'savedMessages'], [/^Archived chats$/, 'archive']])
      await shut('Menu')
      const settings = await accountsTab(w)
      await settings.getByRole('button', { name: /^Log out of / }).first().waitFor({ timeout: DEFAULT })
      one('own bio', (await settings.getByRole('button', { name: /^Bio of / }).count()) > 0, 'ownBio')
      one('proxy', (await settings.getByRole('button', { name: /^Proxy for / }).count()) > 0, 'proxy')
      const own = settings.getByRole('button', { name: /^Settings of / }).first()
      const pages = [[/^Devices$/, 'devices'], [/^Name and username$/, 'ownDetails'], [/^Privacy$/, 'privacy'], [/^Blocked people$/, 'blockedList'], [/^Storage$/, 'storage'], [/^Password and login e-mail$/, 'accountPassword'], [/^Passkeys$/, 'passkeys']]
      if ((await own.count()) > 0) {
        await own.click()
        const panel = w.page.locator('.tg-account-settings')
        await panel.waitFor({ timeout: DEFAULT })
        compare('account settings', await entriesOf(panel), pages)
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
]
