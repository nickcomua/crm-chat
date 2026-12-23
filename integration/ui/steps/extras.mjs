// What some messages carry besides text and media (scenarios/ui-only/
// extras.feature): the mock's bot sends it (crates/mock-network/src/
// extras.rs), the page draws it (web/src/bots.ts, cardsView.ts,
// articleView.ts).
import { DEFAULT, eventually } from '../world.mjs'
import { bubbleOf } from './shared.mjs'

const list = text => text.split(',').map(part => part.trim())
const line = text => ({ text })

const sendExtras = (w, body) => w.peer('b', 'send_extras', body)

/** B's record of the chat. */
const record = w => w.peer('b', 'extras', {})
const pressed = async w => (await record(w)).messages.flatMap(m => m.pressed ?? [])

const button = (text, does) => ({ buttons: [[{ id: text, text, does }]] })

const dialog = (w, name) => w.page.getByRole('dialog', { name, exact: true })
const checklist = (w, title) => w.page.getByRole('group', { name: `Checklist: ${title}`, exact: true })
const tasksAtB = async (w, title) => (await record(w)).messages.findLast(m => m.extras?.checklist?.title === title)?.extras.checklist.tasks ?? []

const says = (w, locator, text, bound) =>
  eventually(bound, async () => ((await locator.allTextContents()).join('\n').includes(text) ? true : { seen: await locator.allTextContents() }), `it says ${text}`)

/** `[sentence, run]`, as ui-only.mjs lists them. */
export const extrasSteps = [
  ['B sends {text} with the button {text} that answers {text}', async (w, a) => sendExtras(w, { text: a.text(0), extras: button(a.text(1), { _tag: 'Answer' }), answers: { [a.text(1)]: { text: a.text(2), alert: true, url: '' } } })],
  ['B sends {text} with a button {text} that pays', async (w, a) => sendExtras(w, { text: a.text(0), extras: button(a.text(1), { _tag: 'Pay' }) })],
  ['B sends {text} with a button {text} to {text}', async (w, a) => sendExtras(w, { text: a.text(0), extras: button(a.text(1), { _tag: 'Link', url: a.text(2) }) })],
  [
    'A taps {text} under {msg}',
    async (w, a) => {
      const bubble = await bubbleOf(w, a.msg(1))
      await w.bubbleLocator(bubble.id).getByRole('group', { name: 'Buttons' }).getByRole('button', { name: a.text(0), exact: true }).click()
    },
  ],
  [
    'the bot says {text}',
    async (w, a) => {
      const said = dialog(w, 'The bot says')
      await says(w, said, a.text(0), a.bound())
      await said.getByRole('button', { name: 'OK', exact: true }).click()
    },
  ],
  ['B was told of the button {text} once', async (w, a) => eventually(a.bound(), async () => ((await pressed(w)).join() === a.text(0) ? true : { seen: await pressed(w) }), 'the bot was told once')],
  [
    'B was told of no button',
    async w => {
      const told = await pressed(w)
      if (told.length > 0) throw new Error(`the bot was told of ${told.join(', ')}`)
    },
  ],
  ['the page reads {text}', async (w, a) => w.page.getByText(a.text(0)).first().waitFor({ timeout: a.bound() })],
  [
    'A is asked whether to open {text}',
    async (w, a) => {
      const asked = dialog(w, 'Open this page?')
      await says(w, asked, a.text(0), a.bound())
      await asked.getByRole('button', { name: 'Cancel', exact: true }).click()
      await asked.waitFor({ state: 'detached', timeout: DEFAULT })
    },
  ],
  [
    'B is a bot that says it does {text}',
    async (w, a) => w.peer('b', 'be_bot', { menu: { start: true, about: a.text(0), commands: [{ command: '/help', about: 'What I do' }] } }),
  ],
  [
    'B is a bot that bans the {text} it is given',
    async (w, a) =>
      w.peer('b', 'be_bot', { menu: { commands: [{ command: '/ban', about: 'Sends someone away', options: [{ name: a.text(0), about: 'Who', required: true }] }] } }),
  ],
  [
    'A begins the command {text} and picks it',
    async (w, a) => {
      await w.type('/')
      await w.page.getByRole('listbox', { name: 'Commands' }).getByRole('option', { name: a.text(0) }).click()
    },
  ],
  [
    'A ends the command with {text}',
    async (w, a) => {
      for (const key of a.text(0)) await w.page.press(key)
      await w.page.press('Enter')
    },
  ],
  ['A taps Start', async w => w.page.locator('.tg-start-bot').click()],
  [
    "A opens the bot's commands and picks {text}",
    async (w, a) => {
      await w.page.getByRole('button', { name: 'Commands', exact: true }).click()
      await w.page.getByRole('listbox', { name: 'Commands' }).getByRole('option', { name: a.text(0) }).click()
    },
  ],
  ['B shows a keyboard with the keys {text}', async (w, a) => w.peer('b', 'keyboard', { keyboard: { rows: [list(a.text(0)).map(text => ({ text, does: { _tag: 'Send' } }))] } })],
  ['A taps the key {text}', async (w, a) => w.page.getByRole('group', { name: 'Bot keyboard keys' }).getByRole('button', { name: a.text(0), exact: true }).click()],
  [
    'B sends A a gift {text}, a bill {text} and paid media {text}',
    async (w, a) => {
      await sendExtras(w, { extras: { card: { kind: 'Gift', title: a.text(0), text: 'For you' } } })
      await sendExtras(w, { extras: { card: { kind: 'Bill', title: a.text(1), facts: [{ label: 'Price', value: '20 EUR' }] } } })
      await sendExtras(w, { extras: { card: { kind: 'PaidMedia', title: a.text(2), locked: '50 Stars to unlock' } } })
    },
  ],
  [
    'B sends the event {text} at {text} with the answers {text}',
    async (w, a) =>
      sendExtras(w, {
        text: a.text(0),
        extras: {
          card: { kind: 'Event', title: a.text(0), facts: [{ label: 'Where', value: a.text(1) }] },
          buttons: [a.text(2).split(', ').map(text => ({ id: text, text, does: { _tag: 'Answer' } }))],
        },
      }),
  ],
  ['A sees the card {text}', async (w, a) => w.page.getByRole('group', { name: a.text(0), exact: true }).waitFor({ timeout: a.bound() })],
  ['A sees the card {text} that says {text}', async (w, a) => says(w, w.page.getByRole('group', { name: a.text(0), exact: true }), a.text(1), a.bound())],
  [
    'no card has a button to pay with',
    async w => {
      const buttons = await w.page.locator('.tg-card').getByRole('button').allTextContents()
      if (buttons.length > 0) throw new Error(`a card has ${buttons.join(', ')}`)
    },
  ],
  [
    'B sends a checklist {text} with the tasks {text}',
    async (w, a) => sendExtras(w, { extras: { checklist: { title: a.text(0), tasks: list(a.text(1)).map((text, at) => ({ id: at + 1, text, done: false })), canMark: true, canAdd: true } } }),
  ],
  ['A ticks {text} in the checklist {text}', async (w, a) => checklist(w, a.text(1)).getByRole('checkbox', { name: a.text(0) }).click()],
  [
    'B ticks {text} in the checklist {text}',
    async (w, a) => {
      const task = (await tasksAtB(w, a.text(1))).find(one => one.text === a.text(0))
      await w.peer('b', 'mark_task', { text: a.text(1), task: task.id, done: true })
    },
  ],
  [
    'A adds the task {text} to the checklist {text}',
    async (w, a) => {
      const at = checklist(w, a.text(1))
      await at.getByRole('button', { name: 'Add a task', exact: true }).click()
      await at.getByRole('textbox', { name: 'New task' }).fill(a.text(0))
      await at.getByRole('button', { name: 'Add', exact: true }).click()
    },
  ],
  [
    'B sees {text} ticked in the checklist {text}',
    async (w, a) => eventually(a.bound(), async () => ((await tasksAtB(w, a.text(1))).some(t => t.text === a.text(0) && t.done) ? true : { seen: await tasksAtB(w, a.text(1)) }), 'the task is ticked at B'),
  ],
  [
    'B sees the task {text} in the checklist {text}',
    async (w, a) => eventually(a.bound(), async () => ((await tasksAtB(w, a.text(1))).some(t => t.text === a.text(0)) ? true : { seen: await tasksAtB(w, a.text(1)) }), 'B has the task'),
  ],
  ['the checklist {text} says {text}', async (w, a) => says(w, checklist(w, a.text(0)), a.text(1), a.bound())],
  ['A chooses to read it here', async w => w.page.getByRole('button', { name: /Read here/ }).last().click()],
  [
    'B sends a long post {text} cut after its first lines',
    async (w, a) => {
      const blocks = [{ _tag: 'Heading', level: 1, text: line(a.text(0)) }, { _tag: 'Paragraph', text: line('Apples grow on trees.') }]
      await sendExtras(w, { extras: { article: { cut: true, blocks } }, whole: { blocks: [...blocks, { _tag: 'Paragraph', text: line('The very last line') }] } })
    },
  ],
  ['A chooses to read the post', async w => w.page.getByRole('button', { name: 'Read the post', exact: true }).last().click()],
  ['the article has {text}', async (w, a) => says(w, dialog(w, 'Article'), a.text(0), a.bound())],
  ['A closes the article', async w => dialog(w, 'Article').getByRole('button', { name: 'Close article' }).click()],
  ['no article is open', async (w, a) => dialog(w, 'Article').waitFor({ state: 'detached', timeout: a.bound() })],
  [
    'A looks for public posts with {text}',
    async (w, a) => {
      await w.open({ kind: 'direct' })
      await w.page.getByRole('button', { name: 'Search', exact: true }).click()
      await w.page.getByRole('button', { name: 'More search options' }).click()
      const open = dialog(w, 'Find messages')
      await open.getByRole('tab', { name: 'Public posts', exact: true }).click()
      await open.getByRole('searchbox', { name: 'Find' }).fill(a.text(0))
      await open.getByRole('button', { name: 'Find', exact: true }).click()
    },
  ],
  [
    'A finds {text} alone',
    async (w, a) => {
      const rows = dialog(w, 'Find messages').locator('.tg-finder-result')
      await eventually(a.bound(), async () => ((await rows.count()) === 1 && (await rows.first().textContent()).includes(a.text(0)) ? true : { seen: await rows.allTextContents() }), 'the one post is found')
    },
  ],
]
