// The UI half of scenarios/chat-view.feature: what the open chat offers over
// its thread and in its field.
import { parseMsg } from '../sentence.mjs'
import { settingsPage } from '../../settings-pages.mjs'
import { DEFAULT, eventually, stays } from '../world.mjs'
import { bubbleNow, bubbleOf, messageAction, openSettings } from './shared.mjs'

const BUTTONS = {
  mention: 'button[aria-label^="Go to the next mention"]',
  reaction: 'button[aria-label^="Go to the next reaction"]',
}

/** Whether the bubble with this text is on the screen. */
const onScreen = (w, text) =>
  w.page.evaluate(wanted => {
    const list = document.querySelector('.tg-open-chat .tg-scroll')?.getBoundingClientRect()
    return [...document.querySelectorAll('.tg-open-chat .tg-message')].some(bubble => {
      const at = bubble.getBoundingClientRect()
      return bubble.textContent.includes(wanted) && list !== undefined && at.bottom > list.top && at.top < list.bottom
    })
  }, text)

const goesThrough = kind => async (w, a) => {
  await w.open(a.chat(0))
  const button = w.page.locator(BUTTONS[kind])
  await button.waitFor({ timeout: DEFAULT })
  const by = Date.now() + 2 * DEFAULT
  while ((await button.count()) > 0) {
    if (Date.now() > by) throw new Error(`the ${kind} button never goes`)
    const before = await button.getAttribute('aria-label').catch(() => null)
    await button.click().catch(() => undefined)
    await eventually(
      DEFAULT,
      async () => (await button.count()) === 0 || (await button.getAttribute('aria-label')) !== before,
      'the button goes on',
    )
  }
  await eventually(DEFAULT, () => onScreen(w, a.text(1)), `“${a.text(1)}” is on the screen`)
}

const noneUnseen = kind => async (w, a) => {
  await w.open(a.chat(0))
  await stays(DEFAULT, async () => (await w.page.locator(BUTTONS[kind]).count()) === 0, `no ${kind} button`)
}

const amongReactors = async (w, a) => {
  const bubble = await bubbleOf(w, parseMsg(a.text(0)))
  const emoji = a.text(1)
  await w.messageMenu(bubble.id)
  await w.choose('Reactions')
  const dialog = w.page.getByRole('dialog', { name: 'Reactions', exact: true })
  await dialog.waitFor({ timeout: DEFAULT })
  const listed = () =>
    w.page.evaluate(() =>
      [...document.querySelectorAll('.tg-reactors li')].map(row => `${row.textContent} ${[...row.querySelectorAll('img')].map(image => image.alt).join(' ')}`),
    )
  await eventually(DEFAULT, async () => (await listed()).some(row => row.includes(w.b.toUpperCase()) && row.includes(emoji)), `B is listed with ${emoji}`)
  await w.page.press('Escape')
}

const quickReaction = async (w, a) => {
  await settingsPage(await openSettings(w), 'Chats')
  const choice = w.page.getByRole('radio', { name: a.text(0), exact: true })
  await choice.waitFor({ timeout: DEFAULT })
  await choice.click()
  await eventually(DEFAULT, async () => (await choice.getAttribute('aria-checked')) === 'true', `${a.text(0)} is chosen`)
  await w.page.press('Escape')
}

/** Beside the bubble: on its words a double click chooses one. */
const doubleTaps = async (w, a) => {
  const bubble = await bubbleOf(w, parseMsg(a.text(0)))
  const shown = w.bubbleLocator(bubble.id).locator('.tg-bubble, .tg-bare').first()
  let at
  await eventually(
    DEFAULT,
    async () => {
      const spot = () =>
        shown.evaluate(el => {
          const box = el.getBoundingClientRect()
          const [x, y] = [box.right + 16, box.top + box.height / 2]
          const hit = document.elementFromPoint(x, y)?.closest('[data-message-id]')
          return { x, y, inRow: hit != null && hit === el.closest('[data-message-id]') }
        })
      const before = await spot()
      await w.calm(100)
      at = await spot()
      return at.inRow && at.x === before.x && at.y === before.y ? true : { seen: [before, at] }
    },
    'the message is still',
  )
  await w.page.dblclickAt(at.x, at.y)
}

/** Each place the first message of the thread is drawn at, from the start. */
const comesInAtItsPlace = async (w, a) => {
  await w.page.evaluate(() => {
    const places = (window.__places = [])
    const look = () => {
      const row = document.querySelector('.tg-open-chat .tg-message')
      if (row) places.push(Math.round(row.getBoundingClientRect().bottom))
    }
    new MutationObserver(look).observe(document.querySelector('.tg-open-chat'), { childList: true, subtree: true, attributes: true })
    const frame = () => (look(), requestAnimationFrame(frame))
    frame()
  })
  await w.peer('b', 'send', { chat: 'direct', text: a.text(0) })
  await bubbleOf(w, { text: a.text(0) })
  await w.calm(500)
  const places = await w.page.evaluate(() => window.__places)
  const last = places.at(-1)
  // The scroll area's own edge (24 px) is not a jump.
  const away = places.filter(place => Math.abs(place - last) > 24)
  if (away.length > 0) throw new Error(`the message was drawn at ${[...new Set(away)].join(', ')} before its place at ${last}`)
}

const offered = w => w.page.locator('[role=listbox][aria-label="People to mention"] [role=option]')

const startsNaming = async (w, a) => {
  await w.open(a.chat(0))
  await w.type(`@${w.b}`)
}

const isOffered = async (w, _a) => {
  await eventually(
    DEFAULT,
    async () => (await w.page.evaluate(() => [...document.querySelectorAll('[aria-label="People to mention"] [role=option]')].map(row => row.getAttribute('aria-label')))).includes(w.b.toUpperCase()),
    'B is offered',
  )
  // Taken with Enter, it is in the text, and the message is not sent.
  await w.page.press('Enter')
  await eventually(DEFAULT, async () => (await offered(w).count()) === 0 && (await w.field().textContent()).trim() !== `@${w.b}`.slice(0, 1), 'the name is in the field')
  await w.type('')
}

/** Chooses the last word with the keyboard, and presses Bold in the bar. */
const madeBold = async (w, a) => {
  const [text, word] = [a.text(0), a.text(2)]
  if (!text.endsWith(word)) throw new Error('only the last word can be chosen here')
  await w.open(a.chat(1))
  await w.type(text)
  await w.field().click()
  await w.page.press('End')
  for (const _ of word) await w.page.press('Shift+ArrowLeft')
  const bold = w.page.getByRole('button', { name: 'Bold', exact: true })
  await bold.waitFor({ timeout: DEFAULT })
  await bold.click()
  await eventually(DEFAULT, async () => (await w.field().textContent()) !== text, 'the marks are in the field')
  await w.page.getByRole('button', { name: 'Send', exact: true }).click()
}

/** With nothing chosen in the message, its menu asks for the part. */
const answersPart = async (w, a) => {
  const part = a.text(0)
  await messageAction(w, parseMsg(a.text(1)), 'Quote and reply')
  const field = w.page.locator('#reply-part')
  await field.waitFor({ timeout: DEFAULT })
  const found = await w.page.evaluate(wanted => {
    const area = document.getElementById('reply-part')
    const at = area.value.indexOf(wanted)
    area.focus()
    if (at >= 0) area.setSelectionRange(at, at + wanted.length)
    return at >= 0
  }, part)
  if (!found) throw new Error(`“${part}” is not in the message`)
  await w.page.getByRole('button', { name: 'Quote', exact: true }).click()
  await field.waitFor({ state: 'hidden', timeout: DEFAULT })
  await w.send(a.text(2))
}

const answersElsewhere = async (w, a) => {
  await messageAction(w, parseMsg(`"${a.text(0)}"`), 'Reply')
  await w.page.getByRole('button', { name: 'Reply options', exact: true }).click()
  const elsewhere = w.page.getByRole('button', { name: 'Reply in another chat', exact: true })
  if ((await elsewhere.count()) > 0) await elsewhere.click()
  await w.page.getByRole('button', { name: `Reply in ${w.titleOf(a.chat(1))}`, exact: true }).click()
  await w.send(a.text(2))
}

const savesGif = async w => {
  await w.open({ kind: 'direct' })
  const gif = w.page.locator('.tg-open-chat .tg-message:has([aria-label="Open GIF"])').last()
  await gif.waitFor({ timeout: DEFAULT })
  await w.messageMenu(await gif.getAttribute('data-message-id'))
  await w.choose('Save GIF')
  await w.page.getByText('GIF saved', { exact: true }).first().waitFor({ timeout: DEFAULT })
}

/** The middle is reached before the whole file is here: the player asks for it. */
const playsMiddle = async (w, a) => {
  const { id } = await bubbleOf(w, parseMsg(a.text(0)))
  await w.bubbleLocator(id).locator('[aria-label="Play video"]').first().click()
  const video = w.page.locator('[role=dialog][aria-label="Media viewer"] video')
  await video.waitFor({ timeout: DEFAULT })
  const at = () => video.evaluate(player => ({ time: player.currentTime, length: player.duration, src: player.currentSrc.replace(/^(\w+:\/\/[^/]+\/)[^/]+/u, '$1…'), error: player.error?.code ?? null }))
  await eventually(DEFAULT, async () => {
    const seen = await at()
    return seen.length > 0 && seen.time > 0 ? true : { seen }
  }, 'the video plays')
  await video.evaluate(player => { player.currentTime = player.duration / 2 })
  await eventually(DEFAULT, async () => {
    const seen = await at()
    return seen.time >= seen.length / 2 - 0.1 ? true : { seen }
  }, 'the video is past its middle')
  const seen = await at()
  if (w.shell.name === 'desktop' && !seen.src.includes('/play/')) throw new Error(`it does not stream: ${seen.src}`)
}

const openGifs = async w => {
  await w.page.getByRole('button', { name: 'Emoji', exact: true }).first().click()
  await w.page.getByRole('tab', { name: 'GIFs', exact: true }).click()
}

const sendsFirst = async (w, list) => {
  const first = w.page.getByRole('list', { name: list, exact: true }).getByRole('button', { name: 'Send GIF 1', exact: true })
  await first.waitFor({ timeout: DEFAULT })
  await first.click()
}

export const chatViewUi = [['B sends {text}, and it comes in at its place', comesInAtItsPlace]]

export const chatViewSteps = [
  ['A plays {msg} from its middle, with the bytes B sent', playsMiddle],
  ['A saves the GIF from B', savesGif],
  [
    'A sends the newest saved GIF to {chat}',
    async (w, a) => {
      await w.open(a.chat(0))
      await openGifs(w)
      await sendsFirst(w, 'Saved GIFs')
    },
  ],
  [
    'A searches GIFs for {text} and sends the first to {chat}',
    async (w, a) => {
      await w.open(a.chat(1))
      await openGifs(w)
      await w.page.getByRole('searchbox', { name: 'Search GIFs', exact: true }).fill(a.text(0))
      await sendsFirst(w, 'GIFs found')
    },
  ],
  ['A answers only {text} of {msg} with {text}', answersPart],
  ['A answers {text} in {chat} with {text}', answersElsewhere],
  [
    '{msg} quotes only {text}',
    async (w, a) =>
      eventually(
        a.bound(),
        async () => {
          const { quote } = await bubbleNow(w, parseMsg(a.text(0)))
          return quote?.endsWith(a.text(1)) === true && !quote.includes(`or ${a.text(1)}`) ? true : { seen: quote }
        },
        `the quote is only ${a.text(1)}`,
      ),
  ],
  ['A starts naming B in {chat}', startsNaming],
  ["A is offered B's name in {chat}", isOffered],
  ['A writes {text} to {chat}, with {text} made bold', madeBold],
  ['B is among those who reacted to {msg}, with {emoji}', amongReactors],
  ["A's double tap reaction is {emoji}", quickReaction],
  ['A double taps {msg}', doubleTaps],
  ['A goes through the unseen mentions of {chat}, {text} the last', goesThrough('mention')],
  ['A goes through the unseen reactions of {chat}, {text} the last', goesThrough('reaction')],
  ['{chat} has no unseen mention', noneUnseen('mention')],
  ['{chat} has no unseen reaction', noneUnseen('reaction')],
]
