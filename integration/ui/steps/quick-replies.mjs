// The sentences of scenarios/quick-replies.feature, word for word the network
// half's (integration/networks/src/steps/quick.rs): the panel "Quick replies"
// of web/src/roomsView.ts, and what "/" offers over the message field.
import { fill, fromAccount, leave, press, removed, saved, settled } from './rooms.mjs'
import { DEFAULT, eventually } from '../world.mjs'

const LIST = 'Quick replies'
const FORM = 'Quick reply'

const change = shortcut => `Change /${shortcut}`

/** The list, just loaded. */
const opened = async w => {
  await fromAccount(w, LIST)
  return settled(w, LIST)
}

const kept = async (w, shortcut) => (await w.world('quick_replies')).replies.find(reply => reply.shortcut === shortcut)

const isGone = async (w, a) => {
  const list = await opened(w)
  if ((await list.getByRole('button', { name: change(a.text(0)), exact: true }).count()) > 0) throw new Error('the list still has it')
  if ((await kept(w, a.text(0))) !== undefined) throw new Error('the mock still has it')
}

export const quickReplySteps = [
  [
    'A keeps the quick reply {text} with {text}',
    async (w, a) => {
      const list = await opened(w)
      const known = list.getByRole('button', { name: change(a.text(0)), exact: true })
      if ((await known.count()) > 0) await known.click()
      else await press(list, 'New quick reply')
      const form = await settled(w, FORM)
      await fill(form, 'Shortcut, one word', a.text(0))
      await fill(form, 'Text', a.text(1))
      await saved(w, FORM)
      await settled(w, LIST)
    },
  ],
  [
    'A has the quick reply {text} with {text}',
    async (w, a) => {
      const list = await opened(w)
      await list.getByRole('button', { name: change(a.text(0)), exact: true }).getByText(a.text(1), { exact: true }).waitFor({ timeout: DEFAULT })
      const { text } = (await kept(w, a.text(0))) ?? {}
      if (text !== a.text(1)) throw new Error(`the mock has ${JSON.stringify(text)}`)
    },
  ],
  ['A has no quick reply {text}', isGone],
  [
    'A sends the quick reply {text} to {chat}',
    async (w, a) => {
      const { text } = await kept(w, a.text(0))
      await leave(w)
      await w.open(a.chat(1))
      await w.type(`/${a.text(0)}`)
      await w.page.getByRole('listbox', { name: LIST, exact: true }).getByRole('option', { name: `/${a.text(0)}`, exact: true }).waitFor({ timeout: DEFAULT })
      // Enter puts it in, and sends nothing yet.
      await w.page.press('Enter')
      await eventually(DEFAULT, async () => (await w.field().textContent()).trim() === text, 'the text is in the field')
      await w.page.getByRole('button', { name: 'Send', exact: true }).click()
      w.actionDone = Date.now()
    },
  ],
  [
    'A deletes the quick reply {text}',
    async (w, a) => {
      await press(await opened(w), change(a.text(0)))
      await settled(w, FORM)
      await removed(w, FORM, 'Delete quick reply')
      await settled(w, LIST)
    },
  ],
]
