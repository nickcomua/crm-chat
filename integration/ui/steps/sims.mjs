// The sentences of scenarios/ui-only/sims.feature: which of the phone's SIM
// cards a chat goes by. The cards are the second mock's (crates/mock-network/
// src/sims.rs); a card's id is its name in small letters.
import { DEFAULT, eventually } from '../world.mjs'

const NUMBERS = { Blue: '+1 555 0100', Red: '+1 555 0200' }
const open = w => w.page.getByRole('region', { name: 'Open chat', exact: true })
const line = w => open(w).getByRole('button', { name: /^SIM card: /u })

const put = async (w, names, without = []) =>
  w.second.world('sims', {
    cards: names.map(name => ({
      id: name.toLowerCase(),
      name,
      number: NUMBERS[name] ?? '',
      rcs: !without.includes(name),
    })),
  })

export const sims = [
  ["A's phone has the SIM cards {text} and {text}", async (w, a) => put(w, [a.text(0), a.text(1)])],
  [
    "A's phone has the SIM cards {text} and {text}, and {text} has no RCS",
    async (w, a) => put(w, [a.text(0), a.text(1)], [a.text(2)]),
  ],
  [
    "A's phone takes the SIM card {text} for the chat",
    async (w, a) => w.second.world('sim', { chat: 'direct', sim: a.text(0).toLowerCase() }),
  ],
  [
    'the chat names no SIM card',
    async w => {
      if ((await line(w).count()) > 0) throw new Error('it names one')
    },
  ],
  [
    'A takes the SIM card {text} for the chat',
    async (w, a) => {
      await line(w).click()
      const cards = open(w).getByRole('radiogroup', { name: 'SIM card', exact: true })
      await cards.getByRole('radio', { name: new RegExp(`^${a.text(0)}`, 'u') }).click()
      await cards.waitFor({ state: 'detached', timeout: DEFAULT })
    },
  ],
  [
    'the chat goes by the SIM card {text}',
    async (w, a) =>
      eventually(
        DEFAULT,
        async () => {
          const kept = await w.second.world('sim', { chat: 'direct' })
          const shown = (await line(w).count()) === 0 ? '' : await line(w).getAttribute('aria-label')
          const right = kept === a.text(0).toLowerCase() && shown.startsWith(`SIM card: ${a.text(0)}`)
          return right || { kept, shown }
        },
        `the chat goes by ${a.text(0)}`,
      ),
  ],
]
