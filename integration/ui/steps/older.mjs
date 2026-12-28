// Whether what one reads stays in its place as an older page loads above it.
// Each load is met with the top of the screen cutting the first drawn row,
// as it does for one who scrolls up until nothing more is there: the list
// keeps that row's top in place, so a change of its height moves all the
// messages below it (`heldRows`, web/src/threadView.ts).
import { DEFAULT, eventually } from '../world.mjs'

// The thread's own padding above its first row, and a little of the row.
const INTO_FIRST_ROW = 12 + 10

/** Where the open thread stands, for a page that does not come: rows, scroll, the first row drawn, and whether a page is asked for. */
export const threadPlace = async w => {
  const at = await w.page.evaluate(() => {
    const scroll = document.querySelector('.tg-open-chat .tg-scroll')
    const row = scroll?.querySelector('[data-virtual-list-item]') ?? null
    if (row === null) return 'no rows'
    const below = Math.round(row.getBoundingClientRect().top - scroll.getBoundingClientRect().top)
    return `${row.getAttribute('aria-setsize')} rows, scrolled to ${Math.round(scroll.scrollTop)}, first drawn ${row.getAttribute('aria-posinset')} at ${below} px`
  })
  // A page built without the inspector does not say what it waits for.
  if (!(await w.page.inspected())) return at
  return `${at}, ${(await w.page.pending()).includes('LoadHistory') ? 'a page asked for' : 'no page asked for'}`
}

/** Scrolls to `into`, and follows a message in view until the page before it is there, or the chat's first message. */
const load = async into => {
  const frame = () => new Promise(done => requestAnimationFrame(() => done()))
  const scroll = document.querySelector('.tg-open-chat .tg-scroll')
  const rows = () => Number(scroll.querySelector('[data-virtual-list-item]')?.getAttribute('aria-setsize'))
  const first = () => scroll.querySelector('[data-virtual-list-item][aria-posinset="1"]') !== null
  const held = rows()
  scroll.scrollTop = into
  // The list draws the place it is scrolled to some frames later, more of them
  // on a busy machine. Until then the rows of the old place are still there,
  // far below the screen, and go as it draws: none of them is being read.
  const view = scroll.getBoundingClientRect()
  const inView = () =>
    [...scroll.querySelectorAll('.tg-message[data-message-id]')].find(one => {
      const { top } = one.getBoundingClientRect()
      return top > view.top + scroll.clientHeight / 2 && top < view.bottom
    })
  const drawn = performance.now() + 15_000
  let message
  do {
    await frame()
    await frame()
    message = inView()
  } while (message === undefined && performance.now() < drawn)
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
    if (until === Infinity && (rows() > held || first())) until = performance.now() + 500
  }
  if (until === Infinity) return { error: `no page came: ${held} rows` }
  return { text: message.textContent.slice(0, 40), first: first(), moved: [...new Set(moves)].filter(by => by === 'gone' || Math.abs(by) > 1) }
}

/** Opens a chat, and waits for its messages. */
const open = async (w, chat) => {
  await w.open(chat)
  const drawn = () => w.page.evaluate(() => document.querySelectorAll('.tg-open-chat .tg-message[data-message-id]').length)
  await eventually(DEFAULT, async () => (await drawn()) > 5, 'its messages show')
}

/** Loads one page as `load` does; what it moved, if anything. */
const page = async (w, number, into) => {
  // Never twice to the very same place: the list (Effect's Virtualizer)
  // takes a scroll to where it last said it was for none, a page having
  // moved it since, and draws nothing there until the next scroll
  // (web/AGENTS.md).
  const { error, first, text, moved } = await w.page.evaluate(load, into + 2 * number)
  if (error !== undefined) throw new Error(`page ${number}: ${error}; ${await threadPlace(w)}`)
  return { first, faults: moved.length > 0 ? [`page ${number} moved "${text}" by ${moved.join(', ')} px`] : [] }
}

const none = faults => {
  if (faults.length > 0) throw new Error(faults.join('; '))
}

export const olderSteps = [
  [
    /^the messages A reads in (.+) stay in place as (\d+) older pages load$/u,
    async (w, a) => {
      await open(w, a.chat(0))
      const faults = []
      for (let number = 1; number <= a.n(1); number += 1) faults.push(...(await page(w, number, INTO_FIRST_ROW)).faults)
      none(faults)
    },
  ],
  [
    /^the messages A reads in (.+) stay in place as its first message loads$/u,
    async (w, a) => {
      await open(w, a.chat(0))
      const faults = []
      for (let number = 1, done = false; !done; number += 1) {
        if (number > 10) throw new Error('the first message never came')
        // At the very top, where whatever goes above the messages shows.
        const loaded = await page(w, number, 0)
        faults.push(...loaded.faults)
        done = loaded.first
      }
      none(faults)
    },
  ],
  [
    /^the messages of (.+) show as A scrolls back to where an older page was asked for$/u,
    async (w, a) => {
      await open(w, a.chat(0))
      const to = place => w.page.evaluate(top => { document.querySelector('.tg-open-chat .tg-scroll').scrollTop = top }, place)
      const at = () =>
        w.page.evaluate(() => {
          const scroll = document.querySelector('.tg-open-chat .tg-scroll')
          const row = scroll.querySelector('[data-virtual-list-item]')
          return {
            rows: Number(row.getAttribute('aria-setsize')),
            blank: Number(row.getAttribute('aria-posinset')) > 1 && row.getBoundingClientRect().top > scroll.getBoundingClientRect().top + 1,
          }
        })
      const from = (await at()).rows
      // To the pixel, both times: that is what the list does not tell of.
      await to(100)
      await eventually(DEFAULT, async () => (await at()).rows > from, 'an older page comes')
      await new Promise(done => setTimeout(done, 1000))
      const { rows } = await at()
      await to(100)
      const back = async () => {
        const now = await at()
        return !now.blank && now.rows > rows
      }
      await eventually(DEFAULT, back, 'messages show there, and the page before them comes').catch(async error => {
        throw new Error(`${error.message}; ${await threadPlace(w)}`)
      })
    },
  ],
]
