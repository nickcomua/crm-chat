// The sentences of scenarios/ui-only/sharing.feature: messages and stickers
// that go from one network to another. The app runs with a second mock
// network beside the first (`World.also`, desktop/src/mock.rs), and B is on
// both of them.
import { DEFAULT, eventually } from '../world.mjs'
import { parseKind, parseMsg } from '../sentence.mjs'
import { bubbleOf, messageAction } from './shared.mjs'

/** The picker's row of the chat with B on a network. */
const pickerRow = (w, network) =>
  w.page.locator(`[role=dialog][aria-label="Forward to"] li[data-network="${network}"]:has([aria-label="Select B"])`)

const otherBReceives = (w, bound, test, what) =>
  eventually(
    bound,
    async () => {
      const { marks } = await w.second.peer('b', 'view', { chat: 'direct' })
      return marks.some(m => m.from === 'a' && test(m)) ? true : { seen: marks.slice(-4).map(m => `${m.kind} ${m.text}`) }
    },
    what,
  )

const stickers = async (w, tab) => {
  await w.page.getByRole('button', { name: 'Emoji', exact: true }).click()
  await w.page.getByRole('tab', { name: 'Stickers', exact: true }).first().click()
  await w.page.getByRole('tablist', { name: 'Sticker packs' }).getByRole('tab', { name: tab, exact: true }).click()
}

const FIRST_STICKER = '[role=tablist][aria-label="Sticker packs"] + div button[aria-label^="Sticker"]'

export const sharing = [
  [
    'A also has a chat with B on another network',
    async w => {
      if (w.started) throw new Error('the second network is set up before A starts the app')
      w.also = w.pose === 'whatsapp' ? 'telegram' : 'whatsapp'
    },
  ],
  ['the chat with B does not allow forwarding', async w => w.world('protect', { chat: 'direct', on: true })],
  [
    'A forwards {msg} to B on both networks',
    async (w, a) => {
      await messageAction(w, parseMsg(a.text(0)), 'Forward')
      await pickerRow(w, w.pose).getByRole('checkbox', { name: 'Select B' }).click()
      // With one picked, a row's own button picks too.
      await pickerRow(w, w.also).getByRole('button', { name: 'Pick B' }).click()
      await w.page.getByRole('button', { name: 'Forward to 2 chats', exact: true }).click()
    },
  ],
  [
    'A forwards {msg} to B on the other network',
    async (w, a) => {
      await messageAction(w, parseMsg(a.text(0)), 'Forward')
      await pickerRow(w, w.also).getByRole('button', { name: 'Forward to B', exact: true }).click()
    },
  ],
  ['B receives {text} on the other network', async (w, a) => otherBReceives(w, a.bound(), m => m.text === a.text(0), `B receives ${a.text(0)} on the other network`)],
  [
    'B receives the same {kind} on the other network',
    async (w, a) => {
      const { media } = parseKind(a.text(0))
      const { marks } = await w.view({ kind: 'direct' })
      const sent = [...marks].reverse().find(m => m.from === 'b' && m.kind === media)
      if (sent === undefined) throw new Error(`B sent no ${media}`)
      await otherBReceives(w, a.bound(), m => m.kind === media && m.sha256 === sent.sha256, `B receives the ${media}, byte for byte`)
    },
  ],
  ['B receives a {kind} on the other network', async (w, a) => otherBReceives(w, a.bound(), m => m.kind === parseKind(a.text(0)).media, `B receives a ${a.text(0)} on the other network`)],
  [
    'the menu of {msg} has no Forward',
    async (w, a) => {
      const bubble = await bubbleOf(w, parseMsg(a.text(0)))
      await w.messageMenu(bubble.id)
      const entry = w.page.getByRole('menu', { name: 'Message menu' }).getByRole('menuitem', { name: 'Forward', exact: true })
      if ((await entry.count()) > 0) throw new Error('the menu offers Forward')
      await w.page.press('Escape')
    },
  ],
  [
    'A saves the sticker {msg}',
    async (w, a) => {
      await messageAction(w, parseMsg(a.text(0)), 'Save sticker')
      await eventually(DEFAULT, async () => (await w.pageText()).includes('Sticker saved'), 'the page says the sticker is saved')
    },
  ],
  [
    'A sends the saved sticker to B on the other network',
    async w => {
      await w.openAlso()
      await stickers(w, 'Saved stickers')
      await w.page.locator(FIRST_STICKER).first().click()
    },
  ],
  [
    "A sends the first network's sticker of the pack {text} to B on the other network",
    async (w, a) => {
      await w.openAlso()
      await stickers(w, a.text(0))
      await w.page.locator(FIRST_STICKER).first().click()
    },
  ],
]
