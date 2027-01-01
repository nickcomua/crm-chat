// The sentences of scenarios/ui-only/ghost-read.feature: a chat read in ghost
// mode is read for the person themselves (web/src/readHere.ts, topicsHere.ts).
import { DEFAULT, eventually } from '../world.mjs'
import { recordA, rowAction } from './shared.mjs'

const HERE = 'Read on this device only.'

const notices = async w => (await w.page.getByRole('status').allTextContents()).filter(said => said.startsWith(HERE))

/** "Mark as read" on the chat's notification, as Android's push service does it (desktop/src/mock.rs). */
const readFromNotice = async (w, chat) => {
  const { id } = (await recordA(w, chat)).preview
  await w.page.evaluate(args => globalThis.__TAURI_INTERNALS__.invoke('test_read_notice', args), { account: 'a', chatId: id.startsWith('a:') ? id : `a:${id}` })
}

/** What Android would show of the chat now, were it asked (desktop/src/mock.rs). */
const phoneShows = async (w, chat) => {
  const { id } = (await recordA(w, chat)).preview
  return w.page.evaluate(args => globalThis.__TAURI_INTERNALS__.invoke('test_unread_notices', args), { account: 'a', chatId: id.startsWith('a:') ? id : `a:${id}` })
}

export const ghostReadSteps = [
  [
    'the phone notifies of {text} from {chat} alone',
    async (w, a) =>
      eventually(
        a.bound(),
        async () => {
          const seen = await phoneShows(w, a.chat(1))
          return (seen.length === 1 && seen[0] === a.text(0)) || { seen }
        },
        'its notification has this message and no other',
      ),
  ],
  [
    'the phone notifies of nothing from {chat}',
    async (w, a) =>
      eventually(
        a.bound(),
        async () => {
          const seen = await phoneShows(w, a.chat(0))
          return seen.length === 0 || { seen }
        },
        'no notification of it',
      ),
  ],
  [
    'A marks {chat} read from its notification in the app',
    async (w, a) => {
      await readFromNotice(w, a.chat(0))
      // What PushWork.kt then has MainActivity.kt say.
      await w.page.evaluate(() => document.dispatchEvent(new CustomEvent('crm:read-here', { detail: null })))
    },
  ],
  [
    'the phone marks {chat} read from its notification before the page starts',
    async (w, a) => {
      await readFromNotice(w, a.chat(0))
      await w.page.reload()
      await w.chatList(30_000)
    },
  ],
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
