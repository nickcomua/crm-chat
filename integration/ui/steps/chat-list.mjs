// The steps of scenarios/ui-only/chat-list-order.feature: what stays on the
// screen when chats move in the chat list. A's list is longer than the
// screen (the mock's `seed_heavy`): the groups "Long 1" to "Long 40", the
// newest first, then the channels "Media 1" to "Media 40". The world's own
// "Test channel" comes before them all.
import { DEFAULT, eventually, stays } from '../world.mjs'

/** The rows wholly on the screen, as `{ title, top, at }`: `at` is the chat's place in the list, from 1. */
const onScreen = w =>
  w.page.evaluate(() => {
    let area = document.querySelector('.chat-row')
    while (area !== null && !/auto|scroll/.test(getComputedStyle(area).overflowY)) area = area.parentElement
    if (area === null) return []
    const view = area.getBoundingClientRect()
    return [...area.querySelectorAll('.chat-row')]
      .map(row => {
        const { top, bottom } = row.getBoundingClientRect()
        return {
          title: row.querySelector('.min-w-0.flex-1 > :first-child > :first-child')?.textContent.trim() ?? '',
          top: Math.round(top - view.top),
          bottom: Math.round(bottom - view.top),
          at: Number(row.getAttribute('aria-posinset')),
        }
      })
      .filter(row => row.top >= 0 && row.bottom <= view.height)
      .sort((a, b) => a.top - b.top)
  })

const titles = rows => rows.map(row => row.title)

/** The rows noted before, but `but`, are where they were. */
const unmoved = async (w, but) => {
  const now = await onScreen(w)
  const moved = w.notes.listRows
    .filter(row => row.title !== but)
    .filter(row => !now.some(one => one.title === row.title && Math.abs(one.top - row.top) <= 1))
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
      await eventually(60_000, async () => (await onScreen(w))[0]?.at === 1, 'the chats show')
    },
  ],
  [
    /^the chat list shows ((?:"[^"]*"(?:, then )?)+) at its top$/u,
    async (w, a) => {
      const wanted = a.text(0).split(', then ').map(title => title.slice(1, -1))
      const top = async () => {
        const rows = await onScreen(w)
        return (rows[0]?.at === 1 && wanted.every((title, n) => rows[n]?.title === title)) || { seen: titles(rows) }
      }
      await stays(DEFAULT, top, `the list shows ${a.text(0)} at its top`)
    },
  ],
  [
    /^A scrolls the chat list down by (\d+) chats$/u,
    async (w, a) => {
      // And a part of one: the topmost row is cut by the edge.
      await w.page.evaluate(chats => {
        let area = document.querySelector('.chat-row')
        const row = area.getBoundingClientRect().height
        while (!/auto|scroll/.test(getComputedStyle(area).overflowY)) area = area.parentElement
        area.scrollTop = chats * row + 20
      }, a.n(0))
      await eventually(DEFAULT, async () => (await onScreen(w))[0]?.at > a.n(0), 'the list is scrolled down')
      await w.calm(500)
      w.notes.listRows = await onScreen(w)
      if (w.notes.listRows.length < 4) throw new Error(`only ${w.notes.listRows.length} chats are on the screen`)
    },
  ],
  [
    /^the chats on the screen stay where they are, with another one above them$/u,
    async w => {
      const [first] = w.notes.listRows
      await eventually(
        DEFAULT,
        async () => {
          const rows = await onScreen(w)
          return rows.find(row => row.title === first.title)?.at === first.at + 1 || { seen: rows }
        },
        'another chat goes above them',
      )
      await stays(DEFAULT, () => unmoved(w), 'the chats on the screen stay where they are')
      w.notes.listRows = await onScreen(w)
    },
  ],
  [
    /^B sends "([^"]*)" in the group cut by the list's top edge$/u,
    async (w, a) => {
      // The row before the first one wholly on the screen.
      const [first] = w.notes.listRows
      const title = await w.page.evaluate(
        at => document.querySelector(`.chat-row[aria-posinset="${at}"] .min-w-0.flex-1 > :first-child > :first-child`)?.textContent.trim(),
        first.at - 1,
      )
      if (!/^Long \d+$/u.test(title ?? '')) throw new Error(`the row at the edge is ${title}, no group of B's`)
      w.notes.listMoved = title
      await w.peer('b', 'send', { chat: { group: title }, text: a.text(0) })
    },
  ],
  [
    /^it goes, and the chats on the screen stay where they are$/u,
    async w => {
      const [first] = w.notes.listRows
      const edge = () =>
        w.page.evaluate(
          at => document.querySelector(`.chat-row[aria-posinset="${at}"] .min-w-0.flex-1 > :first-child > :first-child`)?.textContent.trim(),
          first.at - 1,
        )
      await eventually(DEFAULT, async () => {
        const title = await edge()
        return (title !== undefined && title !== null && title !== w.notes.listMoved) || { seen: { edge: title, rows: await onScreen(w) } }
      }, `${w.notes.listMoved} leaves its place`)
      await stays(DEFAULT, () => unmoved(w), 'the chats on the screen stay where they are')
    },
  ],
]
