// The sentences of scenarios/ui-only/unread-count.feature: unread messages
// the network does not count to the end (web/src/unreadBadge.ts).
import { mockChat } from '../sentence.mjs'
import { DEFAULT, eventually } from '../world.mjs'

const says = async (w, chat, wanted, bound, numbered) =>
  eventually(
    bound,
    async () => {
      await w.back()
      const row = await w.row(chat)
      const plain = numbered || row?.badge === 0
      return (row?.marks.includes(wanted) === true && plain) || { seen: row }
    },
    `the row says ${wanted}`,
  )

export const unreadCountSteps = [
  [
    'the network counts what is unread in {chat} no further than {n}',
    async (w, a) => w.peer('elsewhere', 'change_chat', { chat: mockChat(a.chat(0)), countsTo: a.n(1) }),
  ],
  [
    'the network does not say what is written last in {chat}',
    async (w, a) => w.peer('elsewhere', 'change_chat', { chat: mockChat(a.chat(0)), wordless: true }),
  ],
  [
    'the network says what is written last in {chat}',
    async (w, a) => w.peer('elsewhere', 'change_chat', { chat: mockChat(a.chat(0)), wordless: false }),
  ],
  [
    'the last line of {chat} is {text}',
    async (w, a) =>
      eventually(
        a.bound(),
        async () => {
          await w.back()
          const row = await w.row(a.chat(0))
          return row?.line === a.text(1) || { seen: row }
        },
        `the row's line is ${a.text(1)}`,
      ),
  ],
  [
    'the unread badge of {chat} is {text}',
    async (w, a) => {
      const row = await w.row(a.chat(0))
      const line = w.page.locator('.chat-row').nth(row.index)
      const seen = await line.locator('.tg-new-badge').evaluate(el => {
        const { left, right, height, width } = el.getBoundingClientRect()
        const around = el.closest('.chat-row').getBoundingClientRect()
        const color = getComputedStyle(el).backgroundColor
        // All of the word shows, inside the row.
        const whole = el.scrollWidth <= el.clientWidth + 1 && left >= around.left && right <= around.right
        return { text: el.textContent.trim(), whole, height, width, color }
      })
      if (seen.text !== a.text(1) || !seen.whole || seen.height < 14 || seen.height > 26 || seen.color === 'rgba(0, 0, 0, 0)')
        throw new Error(`no such badge: ${JSON.stringify(seen)}`)
    },
  ],
  ['the row of {chat} says {text}', async (w, a) => says(w, a.chat(0), a.text(1), a.bound(), true)],
  ['the row of {chat} says {text}, without a number', async (w, a) => says(w, a.chat(0), a.text(1), a.bound(), false)],
  [
    'A sees {text} in the open thread',
    async (w, a) => w.page.locator('.tg-open-chat').getByText(a.text(0), { exact: true }).first().waitFor({ timeout: DEFAULT }),
  ],
  [
    'the topic {text} in the list says {text}, without a number',
    async (w, a) =>
      eventually(
        a.bound(),
        async () => {
          const rows = await w.page.locator('.tg-topic-list').evaluateAll(lists =>
            lists.flatMap(list =>
              [...list.querySelectorAll('button')].map(row => ({
                text: row.textContent ?? '',
                marks: [...row.querySelectorAll('[aria-label]')].map(el => [el.getAttribute('aria-label'), el.textContent.trim()]),
              })),
            ),
          )
          const row = rows.find(one => one.text.includes(a.text(0)))
          return row?.marks.some(([said, shown]) => said === a.text(1) && shown === 'New') === true || { seen: row }
        },
        `the topic's row says ${a.text(1)}`,
      ),
  ],
]
