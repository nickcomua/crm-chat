// The sentences of scenarios/ui-only/own-accounts.feature: the same chat in
// two accounts of A's own (web/src/ones.ts, writer.ts). The second one is
// B's: the mock's `Setup::b_is_mine` has it in the app as `as-b`. What the
// accounts told the network is read from the mock's world, not the page.
import { mockChat } from '../sentence.mjs'
import { DEFAULT, eventually, stays } from '../world.mjs'
import { SENDING } from './rights.mjs'
import { muteBy, rowAction } from './shared.mjs'

const GROUP = { kind: 'group', name: 'Test group' }
// "@b_mock" is the second account, the other has A's number.
const OTHER = '@b_mock'
const BETWEEN = /↔/u

const group = async (w, name) => {
  const { world } = await w.world('state')
  const chat = Object.values(world.chats).find(one => one.title === name)
  if (chat === undefined) throw new Error(`the mock has no group ${name}`)
  return chat
}

const newest = chat => Math.max(0, ...chat.messages.map(message => message.id))

const writer = w => w.page.locator('.tg-writer')

const writesAs = async w => (await writer(w).getAttribute('aria-label')) ?? ''

const isOther = said => said.includes(OTHER)

const writeAs = async (w, other) => {
  await writer(w).click()
  const menu = w.page.locator('.tg-writer-menu')
  const entries = menu.getByRole('menuitemradio')
  const names = await entries.allTextContents()
  if (names.length !== 2 || names[0] === names[1]) throw new Error(`not two accounts that look different: ${JSON.stringify(names)}`)
  await entries.nth(names.findIndex(name => isOther(name) === other)).click()
  await eventually(DEFAULT, async () => isOther(await writesAs(w)) === other || { seen: await writesAs(w) }, 'the photo is the account chosen')
  await w.calm(0)
}

const notices = w => w.page.evaluate(() => globalThis.__TAURI_INTERNALS__.invoke('test_desktop_notices'))

const between = async w => (await w.rows()).filter(row => BETWEEN.test(row.title))

const bubble = (w, text) =>
  eventually(DEFAULT, async () => (await w.thread()).messages.some(message => message.text === text), `${text} shows`).then(async () =>
    (await w.thread()).messages.find(message => message.text === text),
  )

export const ownAccountSteps = [
  ["B's account is A's own, too", async w => w.reset({ bIsMine: true })],
  [
    'C writes {text} in the group both accounts are in',
    async (w, a) => w.peer('c', 'send', { chat: mockChat(GROUP), text: a.text(0) }),
  ],
  [
    'there is one row of {chat}',
    async (w, a) =>
      eventually(
        a.bound(),
        async () => {
          await w.back()
          const rows = (await w.rows()).filter(row => row.title === w.titleOf(a.chat(0)))
          return rows.length === 1 || { seen: rows }
        },
        'one row',
      ),
  ],
  [
    'both accounts have read {chat}',
    async (w, a) =>
      eventually(
        a.bound(),
        async () => {
          const chat = await group(w, w.titleOf(a.chat(0)))
          const reads = [chat.users.a?.read, chat.users.b?.read]
          return reads.every(read => read === newest(chat)) || { seen: reads }
        },
        'the network has both read marks',
      ),
  ],
  [
    'neither account has told that it read {chat}',
    async (w, a) =>
      stays(
        3_000,
        async () => {
          const chat = await group(w, w.titleOf(a.chat(0)))
          return [chat.users.a, chat.users.b].every(user => (user?.read ?? 0) < newest(chat))
        },
        'no read mark reaches the network',
      ),
  ],
  ['A chooses to write as the other account', async w => writeAs(w, true)],
  ['A chooses to write as the first account', async w => writeAs(w, false)],
  ['A writes {text} in the open chat', async (w, a) => (await w.send(a.text(0)), w.calm(0))],
  [
    'the network has {text} in {chat} from B',
    async (w, a) =>
      eventually(
        a.bound(),
        async () => {
          const chat = await group(w, w.titleOf(a.chat(1)))
          const sent = chat.messages.filter(message => message.text === a.text(0)).map(message => message.from)
          return (sent.length === 1 && sent[0] === 'b') || { seen: sent }
        },
        'it is sent once, by the account chosen',
      ),
  ],
  [
    'the open chat is written as the other account',
    async (w, a) => eventually(a.bound(), async () => isOther(await writesAs(w)) || { seen: await writesAs(w) }, "the other account's photo"),
  ],
  ['A types {text}', async (w, a) => w.type(a.text(0))],
  [
    'the message field has {text}',
    async (w, a) => eventually(a.bound(), async () => ((await w.field().textContent()) ?? '').trim() === a.text(0) || { seen: await w.field().textContent() }, 'the draft'),
  ],
  [
    "{text} is on the own side, by the other account's name",
    async (w, a) => {
      const { mine, id } = await bubble(w, a.text(0))
      const by = await w.page.locator(`.tg-message[data-message-id="${id}"] .tg-own-writer`).textContent()
      if (!mine || !isOther(by ?? '')) throw new Error(`mine ${mine}, by ${by}`)
    },
  ],
  [
    '{text} is on the other side',
    async (w, a) => {
      if ((await bubble(w, a.text(0))).mine) throw new Error('it is on the own side')
    },
  ],
  ['A mutes the row of {chat}', async (w, a) => muteBy(w, a.chat(0), 'Until unmuted')],
  [
    'both accounts have muted {chat}',
    async (w, a) =>
      eventually(
        a.bound(),
        async () => {
          const { users } = await group(w, w.titleOf(a.chat(0)))
          return (users.a?.muted === true && users.b?.muted === true) || { seen: [users.a?.muted, users.b?.muted] }
        },
        'both are muted at the network',
      ),
  ],
  [
    'A sends {text} to B as the first account',
    async (w, a) => w.peer('elsewhere', 'send', { chat: 'direct', text: a.text(0) }),
  ],
  [
    'there is one row of the chat between the own accounts',
    async (w, a) => eventually(a.bound(), async () => (await between(w)).length === 1 || { seen: await between(w) }, 'one row, by both names'),
  ],
  [
    'the chat between the own accounts is not unread',
    async w => stays(2_000, async () => (await between(w)).every(row => row.badge === 0), 'no number'),
  ],
  [
    'A opens the chat between the own accounts',
    async w => {
      await w.page.locator('.chat-row').filter({ hasText: '↔' }).first().click()
      await eventually(DEFAULT, async () => BETWEEN.test((await w.openTitle()) ?? ''), 'it opens')
    },
  ],
  [
    'A leaves {chat} with all accounts',
    async (w, a) => {
      await rowAction(w, a.chat(0), 'Leave group')
      const dialog = w.page.getByRole('dialog', { name: 'Leave group' })
      await dialog.locator('.tg-leave-as input').click()
      await dialog.getByRole('button', { name: 'Leave group', exact: true }).click()
    },
  ],
  [
    'neither account is in {chat}',
    async (w, a) =>
      eventually(
        a.bound(),
        async () => {
          const { members } = await group(w, w.titleOf(a.chat(0)))
          return !members.some(member => ['a', 'b'].includes(member)) || { seen: members }
        },
        'both have left',
      ),
  ],
  [
    'only B may write in the group both accounts are in',
    async w => w.world('refused', { chat: mockChat(GROUP), refused: SENDING }),
  ],
  [
    'the open chat takes no message',
    async w => eventually(DEFAULT, async () => (await w.field().count()) === 0, 'there is no message field'),
  ],
  ['the other account is offline', async w => w.world('lose_network', { account: 'as-b' })],
  ['the other account is back', async w => w.world('network_back', { account: 'as-b' })],
  [
    'the desktop shows {text} once',
    async (w, a) => {
      const once = async () => {
        const { up } = await notices(w)
        return (up.length === 1 && up[0].at(-1).endsWith(a.text(0))) || { seen: up }
      }
      await eventually(a.bound(), once, 'one notification')
      await stays(3_000, async () => (await once()) === true, 'no second one comes')
    },
  ],
  [
    'the desktop shows no notification',
    async w => stays(3_000, async () => (await notices(w)).up.length === 0, 'none comes'),
  ],
  [
    'C writes {text} to both accounts',
    async (w, a) => {
      await w.peer('c', 'send', { chat: 'direct', text: a.text(0) })
      await w.peer('c', 'send', { chat: 'withB', text: a.text(0) })
    },
  ],
  [
    'C waits twice among the people not answered, each by the account',
    async w => {
      await eventually(
        45_000,
        async () => {
          await w.back()
          const row = w.page.locator('.tg-not-answered')
          const seen = (await row.count()) === 0 ? '' : await row.first().textContent()
          return seen.endsWith('· 2') || { seen }
        },
        'two wait',
      )
      await w.page.locator('.tg-not-answered').first().click()
      const names = await w.page.locator('.tg-not-answered-account').allTextContents()
      if (names.length !== 2 || names.filter(isOther).length !== 1) throw new Error(`not one for each account: ${JSON.stringify(names)}`)
    },
  ],
  [
    'C is in the chat list twice, each by the account',
    async w =>
      eventually(
        DEFAULT,
        async () => {
          await w.back()
          const rows = (await w.rows()).filter(row => row.title.startsWith('C'))
          const texts = await w.page.locator('.chat-row').filter({ hasText: 'hello you two' }).allTextContents()
          return (rows.length === 2 && texts.filter(isOther).length === 1) || { seen: texts }
        },
        'two rows that look different',
      ),
  ],
  ['the first account is logged out by the network', async w => w.world('end_session', { account: 'a' })],
]
