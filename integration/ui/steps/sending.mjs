// The sentences of scenarios/sending.feature and of what the pins, search and
// polls features have since, word for word the network half's
// (integration/networks/src/steps/sending.rs): the page's own way to do each
// (sendPreviewView.ts, linkCard.ts, effects.ts, pins.ts, finder.ts,
// roster.ts, pollView.ts), and what the mock's B got.
import { appendFile } from 'node:fs/promises'

import { mockChat, parseMsg } from '../sentence.mjs'
import { DEFAULT, eventually } from '../world.mjs'
import { bubbleOf, chatMenuAction, messageAction, nameOf, pollAtB, pollBubble, sampleFile, sendKind, sendMenu } from './shared.mjs'

const photo = { name: 'photo', media: 'photo', viewOnce: false }

const bGot = async (w, bound, test, what) =>
  eventually(
    bound,
    async () => {
      const { messages, marks } = await w.view({ kind: 'direct' }, 'b')
      const at = messages.findLastIndex(m => !m.outgoing && m.media !== undefined)
      if (at < 0) return { seen: 'no picture from A' }
      const { media } = messages[at]
      const mark = marks.findLast(m => m.from === 'a' && m.kind !== undefined && m.kind !== null)
      return test(media, mark) ? true : { seen: { kind: media.kind, spoiler: media.spoiler, secret: media.secret, destruct: media.destruct } }
    },
    what,
  )

/** Forwards a message with what is chosen in the picker (web/src/forward.ts). */
const forward = async (w, a, choose) => {
  await messageAction(w, parseMsg(a.text(0)), 'Forward')
  const picker = w.page.getByRole('dialog', { name: 'Forward to' })
  await choose(picker)
  await picker.getByRole('button', { name: `Forward to ${w.titleOf(a.chat(1))}`, exact: true }).click()
}

const last = messages => messages.findLast(m => m.outgoing !== undefined)

/** What B has of a text of A's. */
const bHas = async (w, text, bound, test, what) =>
  eventually(
    bound,
    async () => {
      const { messages } = await w.view({ kind: 'direct' }, 'b')
      const got = messages.findLast(m => !m.outgoing && m.text === text)
      return got !== undefined && test(got) ? true : { seen: got ?? messages.slice(-3).map(m => m.text) }
    },
    what,
  )

const dialog = (w, name) => w.page.getByRole('dialog', { name, exact: true })

/** Types a text with a link and waits for its card over the composer. */
const typed = async (w, chat, text) => {
  await w.open(chat)
  await w.type(text)
  const card = w.page.getByRole('group', { name: 'Link preview' })
  await card.waitFor({ timeout: DEFAULT })
  return card
}

const send = async w => {
  await w.page.getByRole('button', { name: 'Send', exact: true }).click()
  w.actionDone = Date.now()
}

/** Opens the menu's list of starred messages, looks, and closes it. */
const starredHas = async (w, a, there) => {
  if ((await w.openTitle()) !== undefined) await w.back()
  await w.page.getByRole('button', { name: 'Menu', exact: true }).click()
  await w.choose('Starred messages')
  const list = dialog(w, 'Starred messages')
  await eventually(
    a.bound(),
    async () => {
      if ((await list.getAttribute('aria-busy')) === 'true') return { seen: 'loading' }
      const rows = await list.getByRole('listitem').allTextContents()
      return rows.some(row => row.startsWith(a.text(0))) === there ? true : { seen: rows }
    },
    `the list ${there ? 'has' : 'does not have'} it`,
  )
  await list.getByRole('button', { name: 'Close', exact: true }).click()
}

/** The search with filters, open on a chat. */
const finder = async (w, chat, text) => {
  await w.open(chat)
  if ((await dialog(w, 'Find messages').count()) > 0) await dialog(w, 'Find messages').getByRole('button', { name: 'Close', exact: true }).click()
  if ((await w.page.getByRole('searchbox', { name: 'Search messages' }).count()) === 0) await w.page.getByRole('button', { name: 'Search', exact: true }).click()
  await w.page.getByRole('button', { name: 'More search options' }).click()
  const open = dialog(w, 'Find messages')
  await open.getByRole('searchbox', { name: 'Find' }).fill(text)
  return open
}

/** A date input's value. */
const day = shift => {
  const at = new Date()
  at.setDate(at.getDate() + shift)
  return `${at.getFullYear()}-${`${at.getMonth() + 1}`.padStart(2, '0')}-${`${at.getDate()}`.padStart(2, '0')}`
}

const results = w => dialog(w, 'Find messages').locator('.tg-finder-result').allTextContents()

/** `[sentence, run]`, as shared.mjs lists them. */
export const sendingSteps = [
  ['A sends a photo as a file to {chat}', async (w, a) => sendKind(w, photo, a.chat(0), undefined, { asFile: true })],
  ['A sends a covered photo to {chat}', async (w, a) => sendKind(w, photo, a.chat(0), undefined, { covered: true })],
  ['A sends a photo to {chat} that goes {n} seconds after opening', async (w, a) => sendKind(w, photo, a.chat(0), undefined, { timer: a.n(1) })],
  [
    "B receives A's photo as a file, with the bytes A sent",
    async (w, a) => bGot(w, a.bound(), (media, mark) => media.kind === 'document' && mark?.sha256 === w.notes.sent.sha256, "B receives A's photo as a file"),
  ],
  ["B sees A's photo covered", async (w, a) => bGot(w, a.bound(), media => media.kind === 'photo' && media.spoiler, "B sees A's photo covered")],
  ["B sees that A's photo can be seen once", async (w, a) => bGot(w, a.bound(), media => media.kind === 'photo' && media.secret && (media.destruct?.after ?? 0) === 0, "A's photo can be seen once")],
  ["B sees that A's photo goes {n} seconds after opening", async (w, a) => bGot(w, a.bound(), media => media.kind === 'photo' && media.destruct?.after === a.n(0), `A's photo goes after ${a.n(0)} s`)],
  ['A forwards {msg} to {chat} without its sender', async (w, a) => forward(w, a, picker => picker.getByRole('checkbox', { name: 'Hide the sender' }).click())],
  ['A forwards {msg} to {chat} without its caption', async (w, a) => forward(w, a, picker => picker.getByRole('checkbox', { name: 'Leave out captions' }).click())],
  ['A forwards {msg} to {chat} with the comment {text}', async (w, a) => forward(w, a, picker => picker.getByRole('textbox', { name: 'Comment' }).fill(a.text(2)))],
  [
    'B receives {text} not marked forwarded',
    async (w, a) =>
      eventually(
        a.bound(DEFAULT),
        async () => {
          const { marks } = await w.view({ kind: 'direct' }, 'b')
          const got = marks.filter(m => m.text === a.text(0) && m.from === 'a')
          return got.some(m => !m.forwarded) ? true : { seen: got }
        },
        `B receives ${a.text(0)}, not marked forwarded`,
      ),
  ],
  [
    'B receives a photo without a caption',
    async (w, a) => bGot(w, a.bound(), (media, mark) => media.kind === 'photo' && media.caption === '' && !mark?.forwarded, 'B receives a photo without a caption'),
  ],
  [
    'A sends {text} to {chat} without a link card',
    async (w, a) => {
      const card = await typed(w, a.chat(1), a.text(0))
      await card.getByRole('button', { name: 'Send without link preview' }).click()
      await send(w)
    },
  ],
  [
    'A sends {text} to {chat} with the link card above',
    async (w, a) => {
      const card = await typed(w, a.chat(1), a.text(0))
      await card.getByRole('button', { name: 'Above the text' }).click()
      await card.getByRole('button', { name: 'Below the text' }).waitFor({ timeout: DEFAULT })
      await send(w)
    },
  ],
  [
    'A sends {text} to {chat} with a big link card',
    async (w, a) => {
      const card = await typed(w, a.chat(1), a.text(0))
      await card.getByRole('button', { name: 'Larger' }).click()
      await card.getByRole('button', { name: 'Smaller' }).waitFor({ timeout: DEFAULT })
      await send(w)
    },
  ],
  [
    'A sends {text} to {chat} with a small link card',
    async (w, a) => {
      const card = await typed(w, a.chat(1), a.text(0))
      // Small is the mock's usual: chosen all the same.
      await card.getByRole('button', { name: 'Larger' }).click()
      await card.getByRole('button', { name: 'Smaller' }).click()
      await card.getByRole('button', { name: 'Larger' }).waitFor({ timeout: DEFAULT })
      await send(w)
    },
  ],
  ['B receives {text} with a big link card', async (w, a) => bHas(w, a.text(0), a.bound(), m => m.linkPreview?.large === true, 'its card is big')],
  ['B receives {text} with a small link card', async (w, a) => bHas(w, a.text(0), a.bound(), m => m.linkPreview !== undefined && m.linkPreview.large !== true, 'its card is small')],
  [
    'A reads the page of {msg} in the app',
    async (w, a) => {
      const bubble = await bubbleOf(w, parseMsg(a.text(0)))
      await w.bubbleLocator(bubble.id).getByRole('button', { name: /Read here/ }).click()
      const article = dialog(w, 'Article')
      await eventually(a.bound(), async () => (await article.textContent()).includes('The first paragraph of the article') || { seen: await article.textContent() }, 'the article has text')
      await article.getByRole('button', { name: 'Close article' }).click()
    },
  ],
  ['the animation of the reaction {emoji} plays for A', async (w, a) => w.page.locator('.tg-effect-overlay').waitFor({ state: 'attached', timeout: a.bound() })],
  [
    'A looks for public posts with {text}',
    async (w, a) => {
      const open = await finder(w, { kind: 'direct' }, a.text(0))
      await open.getByRole('tab', { name: 'Public posts', exact: true }).click()
      await open.getByRole('button', { name: 'Find', exact: true }).click()
    },
  ],
  [
    'A finds a public post with {text}',
    async (w, a) =>
      eventually(
        a.bound(),
        async () => {
          const found = await results(w)
          return found.some(row => row.toLowerCase().includes(a.text(0).toLowerCase())) ? true : { seen: found }
        },
        'a public post is found',
      ),
  ],
  [
    'A creates a poll {text} with a picture, and one for each of the options {text}, in {chat}',
    async (w, a) => {
      await chatMenuAction(w, a.chat(2), 'Create poll')
      w.pollChats = { ...w.pollChats, [a.text(0)]: a.chat(2) }
      const open = w.page.getByRole('dialog', { name: /poll/i })
      const file = await sampleFile(w, { media: 'photo' })
      const pick = async name => open.locator(`input[type=file][aria-label="${name}"]`).setInputFiles(file.path)
      await open.getByRole('textbox', { name: 'Question' }).fill(a.text(0))
      await pick('Picture for the poll')
      for (const [i, option] of a
        .text(1)
        .split(',')
        .map(o => o.trim())
        .entries()) {
        await open.getByRole('textbox', { name: `Option ${i + 1}` }).fill(option)
        await pick(`Picture for option ${i + 1}`)
      }
      await open.getByRole('button', { name: 'Create', exact: true }).click()
    },
  ],
  [
    'B sees a picture for the poll {text} and for each of its options',
    async (w, a) =>
      pollAtB(w, a.text(0), a.bound(), poll => poll.media?.kind === 'photo' && poll.options.length > 1 && poll.options.every(o => o.media?.kind === 'photo'), 'the poll has its pictures'),
  ],
  ['B receives {text} with a link card', async (w, a) => bHas(w, a.text(0), a.bound(), m => (m.linkPreview?.title ?? '') !== '', 'it has a card')],
  ['B receives {text} without a link card', async (w, a) => bHas(w, a.text(0), a.bound(), m => m.linkPreview === undefined, 'it has no card')],
  ['B receives {text} with the link card above', async (w, a) => bHas(w, a.text(0), a.bound(), m => m.linkPreview?.aboveText === true, 'its card is above')],
  [
    'A sends {text} to {chat} with an effect',
    async (w, a) => {
      await sendMenu(w, a.chat(1), a.text(0))
      await w.page.getByRole('menuitem', { name: /^Send with effect / }).first().click()
    },
  ],
  ['B receives {text} with an effect', async (w, a) => bHas(w, a.text(0), a.bound(), m => m.extras?.effect !== undefined, 'it has an effect')],
  [
    'A throws a die in {chat}',
    async (w, a) => {
      await w.open(a.chat(0))
      await w.send('🎲')
    },
  ],
  [
    'A and B see the same number on the die',
    async (w, a) =>
      eventually(
        a.bound(),
        async () => {
          const { messages } = await w.view({ kind: 'direct' }, 'b')
          const value = last(messages)?.extras?.dice?.value ?? 0
          const here = await w.page.locator('.tg-dice').last().getAttribute('aria-label')
          return value > 0 && here === `🎲 ${value}` ? true : { seen: { here, value } }
        },
        'both see the same number',
      ),
  ],
  [
    'A puts another picture in place of {msg}',
    async (w, a) => {
      const bubble = await bubbleOf(w, parseMsg(a.text(0)))
      const file = await sampleFile(w, { media: 'photo' })
      // The same picture with other bytes.
      await appendFile(file.path, 'another')
      await w.messageMenu(bubble.id)
      await w.page.locator('[role=menu] input[aria-label="Replace the file"]').setInputFiles(file.path)
    },
  ],
  [
    "B sees another picture in place of A's photo",
    async (w, a) =>
      eventually(
        a.bound(),
        async () => {
          const { marks } = await w.view({ kind: 'direct' }, 'b')
          const pictures = marks.filter(m => m.from === 'a' && m.kind === 'photo')
          return pictures.length === 1 && pictures[0].sha256 !== w.notes.sent.sha256 ? true : { seen: pictures }
        },
        'the picture is another',
      ),
  ],
  [
    'A sees that B read {msg}',
    async (w, a) => {
      await messageAction(w, parseMsg(a.text(0)), 'Who read it')
      const list = dialog(w, 'Read by')
      await eventually(a.bound(), async () => (await list.textContent()).includes(nameOf(w.b)) || { seen: await list.textContent() }, 'B is in the list')
      await list.getByRole('button', { name: 'Close', exact: true }).click()
    },
  ],
  [
    'A pins {msg} and tells everyone',
    async (w, a) => {
      await messageAction(w, parseMsg(a.text(0)), 'Pin')
      const ask = dialog(w, 'Pin this message?')
      await ask.getByRole('checkbox').click()
      await ask.getByRole('button', { name: 'Pin', exact: true }).click()
    },
  ],
  [
    'A unpins all messages in {chat}',
    async (w, a) => {
      await w.open(a.chat(0))
      if ((await dialog(w, 'Pinned messages').count()) === 0) await w.page.getByRole('button', { name: 'All pinned messages' }).click()
      await dialog(w, 'Pinned messages').getByRole('button', { name: 'Unpin all', exact: true }).click()
      await dialog(w, 'Unpin all messages?').getByRole('button', { name: 'Unpin all', exact: true }).click()
    },
  ],
  [
    'the pinned messages of {chat} are {text}',
    async (w, a) => {
      await w.open(a.chat(0))
      const list = dialog(w, 'Pinned messages')
      if ((await list.count()) === 0) await w.page.getByRole('button', { name: 'All pinned messages' }).click()
      const wanted = a.text(1).split(',').map(text => text.trim())
      await eventually(
        a.bound(),
        async () => {
          const rows = await list.getByRole('listitem').allTextContents()
          return rows.length === wanted.length && rows.every((row, at) => row.startsWith(wanted[at])) ? true : { seen: rows }
        },
        'the list has them, newest first',
      )
    },
  ],
  ['A stars {msg}', async (w, a) => messageAction(w, parseMsg(a.text(0)), 'Star')],
  ['A takes the star off {msg}', async (w, a) => messageAction(w, parseMsg(a.text(0)), 'Remove star')],
  ["A's starred messages have {text}", async (w, a) => starredHas(w, a, true)],
  ["A's starred messages do not have {text}", async (w, a) => starredHas(w, a, false)],
  [
    'A looks for {text} with {text} in {chat}',
    async (w, a) => {
      const open = await finder(w, a.chat(2), a.text(1))
      await open.getByRole('tab', { name: a.text(0), exact: true }).click()
    },
  ],
  [
    'A looks for {text} of before today in {chat}',
    async (w, a) => {
      const open = await finder(w, a.chat(1), a.text(0))
      await open.getByLabel('To date').fill(day(-1))
    },
  ],
  [
    'A finds {text} and not {text}',
    async (w, a) =>
      eventually(
        a.bound(),
        async () => {
          const found = await results(w)
          return found.some(row => row.includes(a.text(0))) && !found.some(row => row.includes(a.text(1))) ? true : { seen: found }
        },
        `the search finds ${a.text(0)} alone`,
      ),
  ],
  [
    'A finds nothing',
    async (w, a) => {
      const open = dialog(w, 'Find messages')
      await eventually(a.bound(), async () => ((await open.textContent()).includes('Nothing found') && (await results(w)).length === 0) || { seen: await results(w) }, 'the search finds nothing')
      await open.getByRole('button', { name: 'Close', exact: true }).click()
    },
  ],
  [
    'A goes to today in the calendar of {chat}',
    async (w, a) => {
      await w.open(a.chat(0))
      await w.page.getByRole('button', { name: 'Search', exact: true }).click()
      await w.page.getByLabel('Go to a day').fill(day(0))
    },
  ],
  [
    'A is at the first message of today',
    async (w, a) => {
      const midnight = new Date().setHours(0, 0, 0, 0) / 1000
      await eventually(
        a.bound(),
        async () => {
          const { messages } = await w.view({ kind: 'direct' }, 'a')
          const first = messages.find(m => m.date >= midnight)
          const at = (await w.thread()).messages.find(m => m.jumped)
          return first !== undefined && at?.text === first.text ? true : { seen: { at: at?.text, first: first?.text } }
        },
        "the day's first message shows",
      )
    },
  ],
  [
    'B sends a poll {text} with the options {text} that others may add to in {chat}',
    async (w, a) => {
      w.pollChats = { ...w.pollChats, [a.text(0)]: a.chat(2) }
      await w.peer('b', 'send_poll', { chat: mockChat(a.chat(2)), poll: { question: a.text(0), options: a.text(1).split(',').map(o => o.trim()), open: true } })
      w.lastChat = a.chat(2)
    },
  ],
  [
    'A adds the option {text} to the poll {text}',
    async (w, a) => {
      await w.open(w.pollChats[a.text(1)])
      const at = w.bubbleLocator((await pollBubble(w, a.text(1))).id)
      await at.getByRole('button', { name: '+ Add an option' }).click()
      const field = at.getByRole('textbox', { name: 'New option' })
      await field.fill(a.text(0))
      await w.page.press('Enter')
    },
  ],
  ['B sees the option {text} in the poll {text}', async (w, a) => pollAtB(w, a.text(1), a.bound(), poll => poll.options.some(o => o.text === a.text(0)), 'B sees the option')],
  [
    'A sees that B voted {text} in the poll {text}',
    async (w, a) => {
      const at = w.bubbleLocator((await pollBubble(w, a.text(1))).id)
      await at.getByRole('button', { name: `Who voted for ${a.text(0)}`, exact: true }).click()
      const list = dialog(w, a.text(0))
      await eventually(a.bound(), async () => (await list.textContent()).includes(nameOf(w.b)) || { seen: await list.textContent() }, 'B is in the list')
      await list.getByRole('button', { name: 'Close', exact: true }).click()
    },
  ],
]
