// The steps of scenarios/ui-only/notices.feature: the desktop app's own
// notifications (web/src/notices.ts, desktop/src/notifying.rs). A mock build
// says which are up (`test_desktop_notices`, desktop/src/mock.rs).
import { DEFAULT, eventually, stays } from '../world.mjs'

const B_ROW = { kind: 'direct' }

const shown = w =>
  w.page.evaluate(() => globalThis.__TAURI_INTERNALS__.invoke('test_desktop_notices'))

const fromB = async w => (await shown(w)).up.filter(([, title]) => title === w.titleOf(B_ROW))

export const noticeSteps = [
  [/^A opens the chat with B$/u, async w => w.open(B_ROW)],
  [
    /^the desktop shows "([^"]*)" from the chat with B$/u,
    async (w, a) =>
      eventually(
        DEFAULT,
        async () => (await fromB(w)).some(([, , text]) => text === a.text(0)) || { seen: await shown(w) },
        'the notification is up',
      ),
  ],
  [
    /^that notification has (a|no) picture$/u,
    async (w, a) =>
      eventually(
        DEFAULT,
        async () => {
          const { up, pictured } = await shown(w)
          const has = up.filter(([chat]) => pictured.includes(chat)).length
          return (up.length > 0 && has === (a.text(0) === 'a' ? up.length : 0)) || { up, pictured }
        },
        'the picture is as it should be',
      ),
  ],
  [
    /^the desktop shows no notification of the chat with B$/u,
    async w => {
      await eventually(DEFAULT, async () => (await fromB(w)).length === 0 || { seen: await shown(w) }, 'none is up')
      await stays(1_000, async () => (await fromB(w)).length === 0, 'none comes')
    },
  ],
  [
    /^the desktop says that (\d+) messages? came, and not from whom$/u,
    async (w, a) =>
      eventually(
        DEFAULT,
        async () => {
          const { up } = await shown(w)
          const bare = up.every(([, title, text]) => title === 'CRM Chat' && text === 'New message')
          return (bare && up.length === Number(a.text(0))) || { seen: up }
        },
        'one bare notification a chat',
      ),
  ],
  [
    /^the icon counts (\d+) messages?$/u,
    async (w, a) =>
      eventually(DEFAULT, async () => (await shown(w)).waiting === Number(a.text(0)) || { seen: await shown(w) }, 'the count'),
  ],
]
