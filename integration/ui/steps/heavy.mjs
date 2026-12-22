// The steps of scenarios/ui-only/heavy-account.feature: how much the page
// asks of the app and how much it draws with a heavy account (the mock's
// `seed_heavy`, crates/mock-network/src/heavy.rs). Counts, never times: they
// are the account's and the page's, the same on any machine, and their
// limits are a few times what is needed. perf.mjs measures the times.
import { fileURLToPath } from 'node:url'

import { DEFAULT, eventually, stays } from '../world.mjs'

const count = (w, selector) => w.page.evaluate(what => document.querySelectorAll(what).length, selector)

/** What the page counted since it started (perf-page.js). */
const counted = w =>
  w.page.evaluate(() => {
    const { calls, urls, revoked } = globalThis.crmPerf
    return { files: calls.telegram_file ?? 0, all: Object.values(calls).reduce((sum, one) => sum + one, 0), kept: urls - revoked }
  })

/** Scrolls what holds `inside` by `by` px before each of `times` frames. */
const scroll = (w, inside, by, times) =>
  w.page.evaluate(
    ([selector, step, frames]) => globalThis.crmPerf.frames(frames, () => void (globalThis.crmPerf.scroller(selector).scrollTop += step)),
    [inside, by, times],
  )

const atMost = (what, most, seen) => {
  if (seen > most) throw new Error(`${seen} ${what}, over the limit of ${most}`)
}

export const heavySteps = [
  [
    /^A has (\d+) accounts with (\d+) chats, some of (\d+) messages$/u,
    async (w, a) => {
      process.env.CRM_CHAT_MOCK_SCRIPT = fileURLToPath(new URL('../perf-page.js', import.meta.url))
      await w.world('seed_heavy', { accounts: a.n(0), chats: a.n(1), long: a.n(2), media: 60, each: 1, short: 10 })
    },
  ],
  [
    /^the chat list shows, with photos$/u,
    async w => {
      await w.chatList(120_000)
      const rows = () =>
        w.page.evaluate(() =>
          [...document.querySelectorAll('.chat-row')]
            .filter(row => row.getBoundingClientRect().top < innerHeight)
            .map(row => [row.querySelector('.truncate')?.textContent ?? '', row.querySelector('.tg-avatar img')?.src.slice(0, 12) ?? 'no photo']),
        )
      await eventually(60_000, async () => (await w.page.evaluate(() => globalThis.crmPerf.marks.avatars !== undefined)) || { rows: await rows(), asked: await counted(w) }, "the first rows' photos show")
      // Whatever else a start loads has begun by now.
      await w.calm(3_000)
    },
  ],
  [/^the page asked the app for at most (\d+) files$/u, async (w, a) => atMost('files asked for', a.n(0), (await counted(w)).files)],
  [/^the page called the app at most (\d+) times$/u, async (w, a) => atMost('calls', a.n(0), (await counted(w)).all)],
  [/^the page holds at most (\d+) elements$/u, async (w, a) => atMost('elements', a.n(0), await count(w, '*'))],
  [/^the page holds at most (\d+) messages$/u, async (w, a) => atMost('messages', a.n(0), await count(w, '.tg-open-chat .tg-message'))],
  [/^the page holds at most (\d+) chat rows$/u, async (w, a) => atMost('chat rows', a.n(0), await count(w, '.chat-row'))],
  [/^A scrolls down the chat list$/u, async w => void (await scroll(w, '.chat-row', 400, 40))],
  [
    /^A opens the chat titled "([^"]*)"$/u,
    async (w, a) => {
      const row = () =>
        w.page.evaluate(title => {
          const found = [...document.querySelectorAll('.chat-row')].find(one => one.querySelector('.truncate')?.textContent === title)
          found?.click()
          return found !== undefined
        }, a.text(0))
      // It is one of the newest: at the list's top.
      await scroll(w, '.chat-row', -100_000, 2)
      await eventually(DEFAULT, row, 'the chat is in the list')
      await eventually(DEFAULT, async () => (await count(w, '.tg-open-chat .tg-message[data-message-id]')) > 0, 'its messages show')
    },
  ],
  [
    /^A scrolls back through it$/u,
    async w => {
      const top = () => w.page.evaluate(() => document.querySelector('.tg-open-chat .tg-message[data-message-id]')?.dataset.messageId)
      const before = await top()
      await scroll(w, '.tg-open-chat .tg-message', -300, 40)
      await eventually(DEFAULT, async () => (await top()) !== before, 'older messages show')
      await stays(500, async () => (await count(w, '.tg-open-chat .tg-message')) > 0, 'the messages stay')
    },
  ],
]
