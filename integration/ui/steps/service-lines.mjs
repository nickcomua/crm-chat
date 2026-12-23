// The sentences of scenarios/service-lines.feature, word for word the network
// half's (`tells` in integration/networks/src/steps/features.rs), and of
// scenarios/ui-only/service-lines.feature. The mock's `service` and `unshown`
// (crates/mock-network/src/service.rs) make what no other step brings about.
import { DEFAULT, eventually } from '../world.mjs'

const lines = async w => (await w.page.locator('.tg-open-chat .tg-service').allTextContents()).map(text => text.trim())

const tells = actor => async (w, a) => {
  await w.open(a.chat(0))
  const line = `${actor} ${a.text(1)}`
  await eventually(a.bound(), async () => (await lines(w)).includes(line), `a grey line says ${line}`)
}

const left = async (w, a) => w.world('service', { chat: { group: a.text(0) }, event: { _tag: 'Left' } })

export const serviceLineSteps = [
  ['B leaves the group {text}', left],
  ['{chat} tells that A {text}', tells('You')],
  ['{chat} tells that B {text}', tells('B')],
]

export const serviceLineUiSteps = [
  ['B leaves a line in the group {text} that it left', left],
  ['B sends a message of the kind {text} to the chat with A', async (w, a) => w.world('unshown', { chat: 'direct', name: a.text(0) })],
  [
    '{chat} names a message of the kind {text}',
    async (w, a) => {
      await w.open(a.chat(0))
      await w.page.locator('.tg-unshown', { hasText: a.text(1) }).waitFor({ timeout: DEFAULT })
    },
  ],
]
