// The steps of scenarios/ui-only/chat-list-order.feature and
// topic-list-order.feature: what stays on the screen when chats move in the
// chat list, or topics in a forum's. The lists are longer than the screen
// (the mock's `seed_heavy`): the groups "Long 1" to "Long 40", the newest
// first, then the channels "Media 1" to "Media 40", with the world's own
// "Test channel" before them all; and the topics "Topic 1" to "Topic 40".
import { DEFAULT, eventually, stays } from '../world.mjs'

/** The two lists: where one's rows are, and the title in a row. */
const LISTS = {
  chat: { row: '.chat-row', title: '.min-w-0.flex-1 > :first-child > :first-child' },
  topic: { row: '.tg-topic-list [data-virtual-list-item]', title: '.truncate' },
}

/** The rows wholly on the screen, as `{ title, top, at }`: `at` is the row's place in the list, from 1. */
const onScreen = (w, list) =>
  w.page.evaluate(({ row: rows, title }) => {
    let area = document.querySelector(rows)
    while (area !== null && !/auto|scroll/.test(getComputedStyle(area).overflowY)) area = area.parentElement
    if (area === null) return []
    const view = area.getBoundingClientRect()
    return [...document.querySelectorAll(rows)]
      .map(row => {
        const { top, bottom } = row.getBoundingClientRect()
        return {
          title: row.querySelector(title)?.textContent.trim() ?? '',
          top: Math.round(top - view.top),
          bottom: Math.round(bottom - view.top),
          at: Number(row.getAttribute('aria-posinset')),
        }
      })
      .filter(row => row.top >= 0 && row.bottom <= view.height)
      .sort((a, b) => a.top - b.top)
  }, LISTS[list])

/** The title of the row cut by the list's top edge: the one before the first noted. */
const atEdge = (w, list) =>
  w.page.evaluate(
    ([{ row, title }, at]) => document.querySelector(`${row}[aria-posinset="${at}"]`)?.querySelector(title)?.textContent.trim() ?? '',
    [LISTS[list], w.notes.listRows[0].at - 1],
  )

const titles = rows => rows.map(row => row.title)

/** The rows noted before are where they were. */
const unmoved = async (w, list) => {
  const now = await onScreen(w, list)
  const moved = w.notes.listRows.filter(row => !now.some(one => one.title === row.title && Math.abs(one.top - row.top) <= 1))
  return moved.length === 0 || { seen: { moved, now } }
}

export const chatListSteps = [
  [
    /^A has 40 groups and 40 channels$/u,
    async w => {
      await w.world('seed_heavy', { accounts: 1, chats: 80, each: 40, long: 2, media: 1, short: 1 })
      await w.ensureShell()
      await w.chatList(60_000)
      // The chats themselves, not the grey rows that hold their place.
      await eventually(60_000, async () => (await onScreen(w, 'chat'))[0]?.at === 1, 'the chats show')
    },
  ],
  [/^the forum "Test forum" has 40 more topics$/u, async w => void (await w.world('seed_heavy', { accounts: 1, chats: 0, each: 0, topics: 40 }))],
  [
    /^the (chat|topic) list shows ((?:"[^"]*"(?:, then )?)+) at its top$/u,
    async (w, a) => {
      const wanted = a.text(1).split(', then ').map(title => title.slice(1, -1))
      const top = async () => {
        const rows = await onScreen(w, a.text(0))
        return (rows[0]?.at === 1 && wanted.every((title, n) => rows[n]?.title === title)) || { seen: titles(rows) }
      }
      await stays(DEFAULT, top, `the list shows ${a.text(1)} at its top`)
    },
  ],
  [
    /^A scrolls the (chat|topic) list down by (\d+) (?:chats|topics)$/u,
    async (w, a) => {
      const list = a.text(0)
      // And a part of one: the topmost row is cut by the edge.
      await w.page.evaluate(
        ([rows, by]) => {
          let area = document.querySelector(rows)
          const row = area.getBoundingClientRect().height
          while (!/auto|scroll/.test(getComputedStyle(area).overflowY)) area = area.parentElement
          area.scrollTop = by * row + 20
        },
        [LISTS[list].row, a.n(1)],
      )
      await eventually(DEFAULT, async () => (await onScreen(w, list))[0]?.at > a.n(1), 'the list is scrolled down')
      await w.calm(500)
      w.notes.listRows = await onScreen(w, list)
      if (w.notes.listRows.length < 4) throw new Error(`only ${w.notes.listRows.length} rows are on the screen`)
    },
  ],
  [
    /^the (chat|topic)s on the screen stay where they are, with another one above them$/u,
    async (w, a) => {
      const list = a.text(0)
      const [first] = w.notes.listRows
      await eventually(
        DEFAULT,
        async () => {
          const rows = await onScreen(w, list)
          return rows.find(row => row.title === first.title)?.at === first.at + 1 || { seen: rows }
        },
        'another one goes above them',
      )
      await stays(DEFAULT, () => unmoved(w, list), 'the rows on the screen stay where they are')
      w.notes.listRows = await onScreen(w, list)
    },
  ],
  [
    /^B sends "([^"]*)" in the (group|topic) cut by the list's top edge$/u,
    async (w, a) => {
      const topic = a.text(1) === 'topic'
      const title = await atEdge(w, topic ? 'topic' : 'chat')
      if (!(topic ? /^Topic \d+$/u : /^Long \d+$/u).test(title)) throw new Error(`the row at the edge is ${title}, no ${a.text(1)} of B's`)
      w.notes.listMoved = title
      await w.peer('b', 'send', { chat: topic ? { topic: { forum: 'Test forum', topic: title } } : { group: title }, text: a.text(0) })
    },
  ],
  [
    /^it goes, and the (chat|topic)s on the screen stay where they are$/u,
    async (w, a) => {
      const list = a.text(0)
      await eventually(
        DEFAULT,
        async () => {
          const title = await atEdge(w, list)
          return (title !== '' && title !== w.notes.listMoved) || { seen: { edge: title, rows: await onScreen(w, list) } }
        },
        `${w.notes.listMoved} leaves its place`,
      )
      await stays(DEFAULT, () => unmoved(w, list), 'the rows on the screen stay where they are')
    },
  ],
]
