// Locations, live locations and contacts in the UI half (spread into
// shared.mjs's bindings). The device's position is the test's: the page's
// `navigator.geolocation` is replaced, so no permission is asked and the
// machine's own place is never read. The map needs the network for its
// tiles; no step depends on them (the place is read from the text under it).
import { DEFAULT, Skip, eventually } from '../world.mjs'

const direct = { kind: 'direct' }

/** "10.2500, 20.5000". */
const point = text => {
  const [latitude, longitude] = text.split(',').map(part => Number(part.trim()))
  if (!Number.isFinite(latitude) || !Number.isFinite(longitude)) throw new Error(`not a point: ${text}`)
  return { latitude, longitude }
}
const shown = text => {
  const { latitude, longitude } = point(text)
  return `${latitude.toFixed(5)}, ${longitude.toFixed(5)}`
}
const isAt = (place, text) => {
  const { latitude, longitude } = point(text)
  return Math.abs(place.latitude - latitude) < 1e-4 && Math.abs(place.longitude - longitude) < 1e-4
}

/** Says the device is at `text` from now on, also to who already watches. */
const deviceAt = (w, text) =>
  w.page.evaluate(at => {
    globalThis.__place = at
    if (globalThis.__placed === true) return
    globalThis.__placed = true
    const position = () => ({
      timestamp: Date.now(),
      coords: { ...globalThis.__place, accuracy: 10, heading: null, altitude: null, altitudeAccuracy: null, speed: null },
    })
    const fake = {
      getCurrentPosition: done => setTimeout(() => done(position()), 0),
      watchPosition: moved => {
        setTimeout(() => moved(position()), 0)
        return setInterval(() => moved(position()), 1000)
      },
      clearWatch: watch => clearInterval(watch),
    }
    Object.defineProperty(navigator, 'geolocation', { configurable: true, get: () => fake })
  }, point(text))

const attach = async (w, chat, entry) => {
  await w.open(chat)
  await w.page.locator('.tg-attach').click()
  await w.page.locator('.tg-attach-menu').waitFor({ timeout: DEFAULT })
  await w.page.locator('.tg-attach-menu').getByRole('menuitem', { name: entry, exact: true }).click()
}

/** Picks the device's own point on the map and sends it. */
const sendPlace = async (w, chat, text, title) => {
  await deviceAt(w, text)
  await attach(w, chat, 'Location')
  const dialog = w.page.getByRole('dialog', { name: 'Send location' })
  await dialog.getByRole('button', { name: 'My location' }).click()
  await eventually(DEFAULT, async () => ((await dialog.textContent()) ?? '').includes(shown(text)), 'the point is picked')
  if (title !== undefined) await dialog.getByRole('textbox', { name: 'Name of the place' }).fill(title)
  await dialog.getByRole('button', { name: 'Send this location' }).click()
}

const receivedByB = async (w, bound, test, what) =>
  eventually(
    bound,
    async () => {
      const { messages } = await w.view(direct, 'b')
      const got = messages.filter(m => !m.outgoing && (m.location !== undefined || m.contacts !== undefined))
      return got.some(test) ? true : { seen: got.map(m => m.location ?? m.contacts) }
    },
    what,
  )

/** Opens a received place's map, and reads what stands under it. */
const mapOf = async (w, title) => {
  await w.open(direct)
  await w.page.getByRole('button', { name: `Show on the map: ${title}` }).last().click()
  const dialog = w.page.getByRole('dialog', { name: title, exact: true })
  const text = (await dialog.textContent()) ?? ''
  await dialog.getByRole('button', { name: 'Close', exact: true }).click()
  return text
}
const aSees = async (w, bound, title, at) =>
  eventually(
    bound,
    async () => {
      await w.open(direct)
      if ((await w.page.getByRole('button', { name: `Show on the map: ${title}` }).count()) === 0) return { seen: `no ${title}` }
      const text = await mapOf(w, title)
      return text.includes(shown(at)) ? true : { seen: text }
    },
    `A sees ${title} at ${at}`,
  )

const contact = a => ({ name: a.text(0), phones: [a.text(1)] })
const hasContact = (m, a) => (m.contacts ?? []).some(c => c.name === a.text(0) && c.phones?.includes(a.text(1)))

/** `[sentence, run]`, as shared.mjs lists them. */
export const places = [
  ['A sends the location {text} to {chat}', async (w, a) => sendPlace(w, a.chat(1), a.text(0))],
  ['A sends the place {text} at {text} to {chat}', async (w, a) => sendPlace(w, a.chat(2), a.text(1), a.text(0))],
  [
    'A shares its live location {text} in {chat} for {n} minutes',
    async (w, a) => {
      // The app's service reads the phone's own position there.
      if (w.options.shell === 'android') throw new Skip('the Android app shares through its service, not the page')
      await deviceAt(w, a.text(0))
      await attach(w, a.chat(1), 'Location')
      const dialog = w.page.getByRole('dialog', { name: 'Send location' })
      await dialog.getByRole('button', { name: 'Share live location' }).click()
      await dialog.getByRole('button', { name: `Share for ${a.n(2)} minutes` }).click()
      await eventually(DEFAULT, async () => (await w.page.locator('.tg-sharing').count()) === 1, 'the bar says it is shared')
    },
  ],
  ["A's live location moves to {text}", async (w, a) => deviceAt(w, a.text(0))],
  ['A stops sharing its live location', async w => w.page.locator('.tg-sharing').getByRole('button', { name: /^Stop sharing/ }).first().click()],
  [
    'A sends the contact {text} with the number {text} to {chat}',
    async (w, a) => {
      await attach(w, a.chat(2), 'Contact')
      const dialog = w.page.getByRole('dialog', { name: 'Send contact' })
      await dialog.getByRole('searchbox', { name: 'Search contacts' }).fill(a.text(1))
      await dialog.locator('[role=listitem] button').filter({ hasText: a.text(1) }).first().click()
      await dialog.getByRole('button', { name: 'Send', exact: true }).click()
    },
  ],
  ['B sends the location {text}', async (w, a) => w.peer('b', 'send_location', { chat: 'direct', location: point(a.text(0)) })],
  ['B sends the place {text} at {text}', async (w, a) => w.peer('b', 'send_location', { chat: 'direct', location: { ...point(a.text(1)), title: a.text(0) } })],
  ['B shares its live location {text} for {n} minutes', async (w, a) => w.peer('b', 'start_live', { chat: 'direct', point: point(a.text(0)), seconds: a.n(1) * 60 })],
  ["B's live location moves to {text}", async (w, a) => w.peer('b', 'move_live', { chat: 'direct', point: point(a.text(0)) })],
  ['B stops sharing its live location', async w => w.peer('b', 'stop_live', { chat: 'direct' })],
  ['B sends the contact {text} with the number {text}', async (w, a) => w.peer('b', 'send_contact', { chat: 'direct', contact: contact(a) })],
  ["B sees A's location at {text}", async (w, a) => receivedByB(w, a.bound(), m => m.location !== undefined && m.location.live === undefined && isAt(m.location, a.text(0)), "B sees A's location")],
  ["B sees A's place {text} at {text}", async (w, a) => receivedByB(w, a.bound(), m => m.location?.title === a.text(0) && isAt(m.location, a.text(1)), "B sees A's place")],
  ["B sees A's live location at {text}", async (w, a) => receivedByB(w, a.bound(), m => m.location?.live !== undefined && isAt(m.location, a.text(0)), "B sees A's live location")],
  ["B sees that A's live location ended", async (w, a) => receivedByB(w, a.bound(), m => m.location?.live?.stopped === true, "B sees A's live location end")],
  ["B sees A's contact {text} with the number {text}", async (w, a) => receivedByB(w, a.bound(), m => hasContact(m, a), "B sees A's contact")],
  ["A sees B's location at {text}", async (w, a) => aSees(w, a.bound(), 'Location', a.text(0))],
  ["A sees B's place {text} at {text}", async (w, a) => aSees(w, a.bound(), a.text(0), a.text(1))],
  ["A sees B's live location at {text}", async (w, a) => aSees(w, a.bound(), 'Live location', a.text(0))],
  [
    "A sees that B's live location ended",
    async (w, a) => {
      await w.open(direct)
      await eventually(a.bound(), async () => ((await w.page.locator('.tg-location').last().textContent()) ?? '').includes('Sharing ended'), "B's live location ended")
    },
  ],
  [
    "A sees B's contact {text} with the number {text}",
    async (w, a) => {
      await w.open(direct)
      const card = w.page.getByRole('group', { name: `Contact: ${a.text(0)}` }).last()
      await eventually(a.bound(), async () => (((await card.textContent()) ?? '').includes(a.text(1)) ? true : { seen: 'no such contact' }), "A sees B's contact")
    },
  ],
  ['A shares no live location', async (w, a) => eventually(a.bound(), async () => (await w.page.locator('.tg-sharing, .tg-sharing-list').count()) === 0, 'A shares no live location')],
]
