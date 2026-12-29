// The sentences of scenarios/ui-only/ghost-read.feature: a chat read in ghost
// mode is read for the person themselves (web/src/readHere.ts, topicsHere.ts).
import { DEFAULT, eventually } from '../world.mjs'
import { rowAction } from './shared.mjs'

const HERE = 'Read on this device only.'

const notices = async w => (await w.page.getByRole('status').allTextContents()).filter(said => said.startsWith(HERE))

export const ghostReadSteps = [
  ['A marks {chat} read', async (w, a) => rowAction(w, a.chat(0), 'Mark as read')],
  [
    '{chat} has no unread mark',
    async (w, a) =>
      eventually(
        a.bound(),
        async () => {
          await w.back()
          const row = await w.row(a.chat(0))
          const marked = row?.marks.some(mark => /unread/iu.test(mark))
          return (row?.badge === 0 && !marked) || { seen: row }
        },
        'the row has neither a number nor a word',
      ),
  ],
  [
    'no topic in the list is unread',
    async w =>
      eventually(
        DEFAULT,
        async () => {
          const list = w.page.locator('.tg-topic-list')
          if ((await list.getByText('Test topic', { exact: true }).count()) === 0) return { seen: 'no topics' }
          const marks = await list.locator('[aria-label*="nread"]').evaluateAll(all => all.map(one => one.getAttribute('aria-label')))
          return marks.length === 0 || { seen: marks }
        },
        'no topic has an unread mark',
      ),
  ],
  [
    'the page says once that it is read on this device only',
    async w => eventually(DEFAULT, async () => (await notices(w)).length === 1, 'the notice'),
  ],
  [
    'the page does not say that it is read on this device only',
    async w => {
      // The first notice goes by itself.
      await eventually(15_000, async () => (await notices(w)).length === 0, 'no notice')
    },
  ],
]
