// The sentences of scenarios/rights.feature, word for word the network
// half's (integration/networks/src/steps/rights.rs). The mock's `role`,
// `refused` and `slow_mode` change A's rights as the chat's owner would
// (crates/mock-network/src/groups.rs); the page says what they leave in
// the composer's place, and takes back what it said once they return.
import { DEFAULT, eventually } from '../world.mjs'

const SENDING = ['Text', 'Photos', 'Videos', 'Files', 'Music', 'Voice', 'RoundVideo', 'Stickers', 'Polls']

const field = w => w.page.getByRole('textbox', { name: 'Message', exact: true })
const waiting = w => w.page.locator('.tg-slow-mode')

const role = value => async (w, a) => w.world('role', { chat: { channel: a.text(0) }, user: 'a', role: value })
const refuse = refused => async (w, a) => w.world('refused', { chat: { group: a.text(0) }, refused })

export const rightsSteps = [
  ['B makes A an admin of the channel {text} who may post', role({ _tag: 'Admin', rights: ['Post'] })],
  ['B makes A a plain member of the channel {text}', role({ _tag: 'Member' })],
  ["A is a plain member of B's group {text}", async (w, a) => w.world('own_group', { title: a.text(0) })],
  ['B lets only admins write in the group {text}', refuse(SENDING)],
  ['B lets everyone write in the group {text}', refuse([])],
  ['B lets nobody send photos in the group {text}', refuse(['Photos'])],
  ['B sets slow mode of {n} seconds in the group {text}', async (w, a) => w.world('slow_mode', { chat: { group: a.text(1) }, seconds: a.n(0) })],
  [
    'A cannot write in the group {text}',
    async (w, a) => {
      await w.open({ kind: 'group', name: a.text(0) })
      await w.page.getByRole('note').getByText('Only admins can write here', { exact: true }).waitFor({ timeout: a.bound() })
      if ((await field(w).count()) > 0) throw new Error('the message field is still there')
    },
  ],
  [
    'A cannot send a {kind} to {chat}',
    async (w, a) => {
      if (a.text(0) !== 'photo') throw new Error(`the page has no check for a refused ${a.text(0)}`)
      await w.open(a.chat(1))
      await field(w).waitFor({ timeout: DEFAULT })
      const name = 'refused.png'
      const pixel = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64')
      await eventually(
        a.bound(),
        async () => {
          // Dropped before the page knew what the group refuses.
          if ((await w.page.getByRole('dialog').count()) > 0) await w.page.keyboard.press('Escape')
          await w.page.evaluate(
            ([data, called]) => {
              const bytes = Uint8Array.from(atob(data), c => c.charCodeAt(0))
              const files = new DataTransfer()
              files.items.add(new File([bytes], called, { type: 'image/png' }))
              document.body.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: files }))
            },
            [pixel.toString('base64'), name],
          )
          return (await w.pageText()).includes('Photos are not allowed here')
        },
        'the page says photos are not allowed',
      )
    },
  ],
  [
    'A has to wait before the next message in the group {text}',
    async (w, a) => {
      await w.open({ kind: 'group', name: a.text(0) })
      await waiting(w).waitFor({ timeout: a.bound() })
      const said = await waiting(w).getAttribute('aria-label')
      if (!/^Slow mode: the next message can go in 0:\d\d$/u.test(said ?? '')) throw new Error(`the wait reads ${said}`)
    },
  ],
  ['A may write again in the group {text}', async (w, a) => waiting(w).waitFor({ state: 'detached', timeout: a.bound() })],
]
