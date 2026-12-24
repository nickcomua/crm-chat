// Whether what one reads stays in its place as an older page loads above it.
// Each load is met with the top of the screen cutting the first drawn row,
// as it does for one who scrolls up until nothing more is there: the list
// keeps that row's top in place, so a change of its height moves all the
// messages below it (`heldRows`, web/src/threadView.ts).
import { DEFAULT, eventually } from '../world.mjs'

// The space the thread keeps above its first row while there are older
// messages (`reserveStart`), its own padding, and a little of the row.
const INTO_FIRST_ROW = 240 + 12 + 10

/** Scrolls into the first row, and follows a message in view until the page before it is there. */
const load = async into => {
  const frame = () => new Promise(done => requestAnimationFrame(() => done()))
  const scroll = document.querySelector('.tg-open-chat .tg-scroll')
  const rows = () => Number(scroll.querySelector('[data-virtual-list-item]')?.getAttribute('aria-setsize'))
  const held = rows()
  scroll.scrollTop = into
  await frame()
  await frame()
  const middle = scroll.getBoundingClientRect().top + scroll.clientHeight / 2
  const message = [...scroll.querySelectorAll('.tg-message[data-message-id]')].find(one => one.getBoundingClientRect().top > middle)
  if (message === undefined) return { error: 'no message in view' }
  const id = message.dataset.messageId
  const place = () => scroll.querySelector(`.tg-message[data-message-id="${id}"]`)?.getBoundingClientRect().top
  const from = place()
  const moves = []
  const late = performance.now() + 15_000
  let until = Infinity
  while (performance.now() < Math.min(late, until)) {
    await frame()
    const now = place()
    moves.push(now === undefined ? 'gone' : Math.round(now - from))
    // The page is there: a little longer, for what is measured after it.
    if (until === Infinity && rows() > held) until = performance.now() + 500
  }
  if (until === Infinity) return { error: `no page came: ${held} rows` }
  return { text: message.textContent.slice(0, 40), moved: [...new Set(moves)].filter(by => by === 'gone' || Math.abs(by) > 1) }
}

export const olderSteps = [
  [
    /^the messages A reads in (.+) stay in place as (\d+) older pages load$/u,
    async (w, a) => {
      await w.open(a.chat(0))
      const drawn = () => w.page.evaluate(() => document.querySelectorAll('.tg-open-chat .tg-message[data-message-id]').length)
      await eventually(DEFAULT, async () => (await drawn()) > 5, 'its messages show')
      const faults = []
      for (let page = 1; page <= a.n(1); page += 1) {
        // Never twice to the very same place: the list (Effect's Virtualizer)
        // takes a scroll to where it last said it was for none, a page having
        // moved it since, and draws nothing there until the next scroll.
        const { error, text, moved } = await w.page.evaluate(load, INTO_FIRST_ROW + 2 * page)
        if (error !== undefined) throw new Error(`page ${page}: ${error}`)
        if (moved.length > 0) faults.push(`page ${page} moved "${text}" by ${moved.join(', ')} px`)
      }
      if (faults.length > 0) throw new Error(faults.join('; '))
    },
  ],
]
