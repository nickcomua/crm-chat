// The UI half of scenarios/chat-view.feature: what the open chat offers over
// its thread and in its field.
import { parseMsg } from '../sentence.mjs'
import { DEFAULT, eventually, stays } from '../world.mjs'
import { bubbleOf, openSettings } from './shared.mjs'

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
  await openSettings(w)
  const choice = w.page.getByRole('radio', { name: a.text(0), exact: true })
  await choice.waitFor({ timeout: DEFAULT })
  await choice.click()
  await w.page.press('Escape')
}

/** Beside the bubble: on its words a double click chooses one. */
const doubleTaps = async (w, a) => {
  const bubble = await bubbleOf(w, parseMsg(a.text(0)))
  const at = await w.bubbleLocator(bubble.id).locator('.tg-bubble, .tg-bare').first().boundingBox()
  await w.page.dblclickAt(at.x + at.width + 16, at.y + at.height / 2)
}

export const chatViewSteps = [
  ['B is among those who reacted to {msg}, with {emoji}', amongReactors],
  ["A's double tap reaction is {emoji}", quickReaction],
  ['A double taps {msg}', doubleTaps],
  ['A goes through the unseen mentions of {chat}, {text} the last', goesThrough('mention')],
  ['A goes through the unseen reactions of {chat}, {text} the last', goesThrough('reaction')],
  ['{chat} has no unseen mention', noneUnseen('mention')],
  ['{chat} has no unseen reaction', noneUnseen('reaction')],
]
