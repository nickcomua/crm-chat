// The sentences of scenarios/ui-only/share-in.feature: a browser stands in
// for the Android app. `PHONE` gives the page what MainActivity.kt's bridge
// has of sharing (Incoming.kt, ShareTargets.kt, PhotoApps.kt).
import { settingsPage } from '../../settings-pages.mjs'
import { DEFAULT, eventually, stays } from '../world.mjs'

// Runs in the page before its own scripts.
const PHONE = `(() => {
  const waiting = []
  const at = {}
  const newest = kind => {
    const found = waiting.filter(one => one.kind === kind).at(-1)
    return found === undefined ? '' : JSON.stringify(found.about)
  }
  const phone = (globalThis.__phone = {
    targets: [],
    offline: false,
    photo: '',
    made: 0,
    add(kind, about, files) {
      phone.made += 1
      const id = String(phone.made)
      waiting.push({ kind, files, about: { id, over: 0, refused: 0, ...about } })
      document.dispatchEvent(new CustomEvent(kind === 'share' ? 'crm:shared' : 'crm:picked'))
    },
  })
  globalThis.CrmAndroid = {
    takeShared: () => newest('share'),
    takePicked: () => newest('pick'),
    doneIncoming(id) {
      const index = waiting.findIndex(one => one.about.id === id)
      if (index >= 0) waiting.splice(index, 1)
    },
    readIncoming(id, index) {
      const key = id + '/' + index
      const file = waiting.find(one => one.about.id === id)?.files[index]
      if (file === undefined || phone.offline) return '!'
      const step = (at[key] ?? 0) + 1
      at[key] = step
      // Still coming, all of it, its end.
      if (step === 1) return '.'
      if (step === 2) return file
      delete at[key]
      return ''
    },
    setShareTargets(chats) {
      phone.targets = JSON.parse(chats).map(chat => chat.title)
      phone.ids = JSON.parse(chats).map(chat => chat.chat)
      return true
    },
    keepShareTargets(chats) {
      const kept = JSON.parse(chats)
      phone.targets = phone.targets.filter((_, index) => kept.includes(phone.ids[index]))
      phone.ids = (phone.ids ?? []).filter(id => kept.includes(id))
    },
    photoApps: () => JSON.stringify({
      apps: [{ component: 'photos/pick', name: 'Google Photos', icon: 'data:image/gif;base64,R0lGODlhAQABAAAAACH5BAEKAAEALAAAAAABAAEAAAICTAEAOw==' }],
      others: false,
    }),
    openPhotoApp(component, many, videos, purpose) {
      phone.add('pick', { purpose, files: [{ name: '', mime: 'image/png' }] }, [phone.photo])
    },
  }
})()`

/** A small picture, base64, as the browser draws it. */
const drawPhoto = () => {
  const canvas = document.createElement('canvas')
  canvas.width = 320
  canvas.height = 240
  const pen = canvas.getContext('2d')
  pen.fillStyle = '#2a7'
  pen.fillRect(0, 0, 320, 240)
  globalThis.__phone.photo = canvas.toDataURL('image/png').split(',')[1]
}

const share = (w, about, files = []) =>
  w.page.evaluate(
    ([given, bytes]) =>
      globalThis.__phone.add('share', { text: '', html: '', title: '', chat: '', picture: false, files: [], ...given }, bytes ?? [globalThis.__phone.photo]),
    [about, files],
  )

const B_ROW = { kind: 'direct' }
const dialog = w => w.page.getByRole('dialog', { name: 'Send what was shared to', exact: true })
const preview = w => w.page.locator('.tg-send-preview')
const field = w => w.page.getByRole('textbox', { name: 'Message', exact: true })

const fromA = async w => (await w.peer('b', 'view', { chat: 'direct' })).marks.filter(mark => mark.from === 'a')

const shareMenu = async (w, titles, what) =>
  eventually(
    DEFAULT,
    async () => {
      const seen = await w.page.evaluate(() => globalThis.__phone.targets)
      return JSON.stringify(seen) === JSON.stringify(titles) || { seen }
    },
    what,
  )

const openChatSettings = async w => {
  const settings = w.page.getByRole('dialog', { name: 'Settings', exact: true })
  if ((await settings.count()) === 0) {
    await w.page.getByRole('button', { name: 'Menu', exact: true }).first().click()
    await w.entry('Settings').click()
  }
  return settingsPage(settings, 'Chats')
}

const pickInPhotos = async w => {
  await w.page.evaluate(drawPhoto)
  await w.open(B_ROW)
  await w.page.locator('.tg-attach').click()
  await w.page.locator('.tg-attach-menu').getByRole('menuitem', { name: 'Google Photos', exact: true }).click()
}

export const shareInSteps = [
  [
    "A uses the phone's app",
    async w => {
      await w.page.page.addInitScript(PHONE)
      await w.page.reload()
      await w.chatList(30_000)
      await w.page.evaluate(drawPhoto)
    },
  ],
  ['another app shares the text {text} with the title {text}', async (w, a) => share(w, { text: a.text(0), title: a.text(1) })],
  ['another app shares the text {text}', async (w, a) => share(w, { text: a.text(0) })],
  ['another app shares a photo', async w => share(w, { files: [{ name: 'shared.png', mime: 'image/png' }] }, null)],
  [
    'another app shares the text {text} to B in the share menu',
    async (w, a) => share(w, { text: a.text(0), chat: await w.page.evaluate(title => globalThis.__phone.ids[globalThis.__phone.targets.indexOf(title)], w.titleOf(B_ROW)) }),
  ],
  ['A picks B in the share dialog', async w => dialog(w).getByRole('button', { name: `Send to ${w.titleOf(B_ROW)}`, exact: true }).click()],
  [
    'A ticks B in the share dialog and writes {text}',
    async (w, a) => {
      await dialog(w).getByRole('checkbox', { name: `Select ${w.titleOf(B_ROW)}`, exact: true }).click()
      await dialog(w).getByLabel('Comment', { exact: true }).fill(a.text(0))
    },
  ],
  ['A presses Send in the share dialog', async w => dialog(w).getByRole('button', { name: 'Send to 1 chat', exact: true }).click()],
  [
    'the message field has {text} and {text}',
    async (w, a) =>
      eventually(
        DEFAULT,
        async () => {
          const text = await field(w).innerText()
          return (text.includes(a.text(0)) && text.includes(a.text(1))) || { seen: text }
        },
        'the shared text is in the message field',
      ),
  ],
  ['the photo waits in the preview', async w => preview(w).locator('.tg-send-item img').waitFor({ timeout: DEFAULT })],
  ['A sends what is in the preview', async w => preview(w).getByRole('button', { name: 'Send', exact: true }).click()],
  ['B has received nothing', async w => stays(DEFAULT, async () => (await fromA(w)).length === 0, 'nothing has gone to B')],
  [
    'B gets the shared photo',
    async (w, a) => eventually(a.bound(), async () => (await fromA(w)).some(mark => mark.kind === 'photo') || { seen: await fromA(w) }, 'B gets the photo'),
  ],
  [
    'B gets the text {text} with {text}',
    async (w, a) =>
      eventually(
        a.bound(),
        async () => (await fromA(w)).some(mark => mark.text.includes(a.text(0)) && mark.text.includes(a.text(1))) || { seen: await fromA(w) },
        'B gets the text with the comment',
      ),
  ],
  ["the phone's share menu has B", async w => shareMenu(w, [w.titleOf(B_ROW)], 'B is in the share menu')],
  ["the phone's share menu has no chats", async w => shareMenu(w, [], 'no chat is in the share menu')],
  [
    'A sets the chats in the share menu to {text}',
    async (w, a) => {
      const settings = await openChatSettings(w)
      await settings.getByRole('combobox', { name: 'Chats in the share menu', exact: true }).selectOption({ label: a.text(0) })
    },
  ],
  [
    'A chooses B for the share menu',
    async w => {
      const picker = w.page.getByRole('dialog', { name: 'Chats in the share menu', exact: true })
      await picker.getByRole('checkbox', { name: `Select ${w.titleOf(B_ROW)}`, exact: true }).click()
      await picker.getByRole('button', { name: 'Done', exact: true }).click()
    },
  ],
  ['A picks a photo in Google Photos for B', pickInPhotos],
  [
    'A picks a photo in Google Photos for B while the phone is offline',
    async w => {
      await w.page.evaluate(() => {
        globalThis.__phone.offline = true
      })
      await pickInPhotos(w)
    },
  ],
  [
    'A is told that the photo could not be fetched',
    async w => w.page.getByRole('dialog', { name: 'Picked files', exact: true }).getByRole('alert').filter({ hasText: 'could not be fetched' }).waitFor({ timeout: DEFAULT }),
  ],
  [
    'the phone is online again and A tries again',
    async w => {
      await w.page.evaluate(() => {
        globalThis.__phone.offline = false
      })
      await w.page.getByRole('dialog', { name: 'Picked files', exact: true }).getByRole('button', { name: 'Try again', exact: true }).click()
    },
  ],
]
