// The own-photo sentences of scenarios/profile-photos.feature, bound with
// their UI-half meaning: A adds and deletes photos in the page's Photos
// dialog (Settings → the account → "Photos of …" for A's own, a group
// profile's "Change photo" for the group's), and B's side is the mock's
// `photos`, the ids B sees. "The new photo" is the one B did not see before
// A added it, as in the network half (integration/networks/src/steps/
// own_photos.rs), whose sentences these are word for word.
import { writeFile } from 'node:fs/promises'
import { join } from 'node:path'

import { DEFAULT, eventually } from '../world.mjs'
import { accountPage } from './ui-only.mjs'

const photosDialog = w => w.page.getByRole('dialog', { name: 'Photos', exact: true })
const profileOf = w => w.page.getByRole('complementary', { name: 'Profile' })
const cells = w => photosDialog(w).locator('li.tg-own-photo')

/** The ids of the photos B sees: A's (`chat` undefined) or the group's. */
const bSees = async (w, chat) =>
  new Set(await w.peer('b', 'photos', chat === undefined ? { user: 'a' } : { title: w.titleOf(chat) }))

/** Waits until the dialog is done loading or changing. */
const settled = async w =>
  eventually(DEFAULT, async () => (await photosDialog(w).getAttribute('aria-busy')) === 'false', 'the photos are loaded')

/** The Photos dialog, of A's own (`chat` undefined) or of the group's. */
const openPhotos = async (w, chat) => {
  if (chat === undefined) {
    const settings = await accountPage(w)
    await settings.getByRole('button', { name: /^Photos of / }).first().click()
  } else {
    await w.open(chat)
    if ((await profileOf(w).count()) === 0) await w.page.getByRole('button', { name: 'Chat info' }).click()
    await profileOf(w).getByRole('button', { name: 'Change photo', exact: true }).click()
  }
  await photosDialog(w).waitFor({ timeout: DEFAULT })
  await settled(w)
}

/** Closes the dialog and what it was opened from. */
const closePhotos = async (w, chat) => {
  if ((await photosDialog(w).count()) > 0) {
    await photosDialog(w).getByRole('button', { name: 'Close photos', exact: true }).click()
    await photosDialog(w).waitFor({ state: 'detached', timeout: DEFAULT })
  }
  if (chat === undefined) {
    const settings = w.page.getByRole('dialog', { name: 'Settings', exact: true })
    if ((await settings.count()) > 0) await settings.getByRole('button', { name: 'Close settings', exact: true }).click()
  } else {
    const close = w.page.getByRole('button', { name: 'Close profile' })
    if ((await close.count()) > 0) await close.click()
  }
}

const adds = async (w, chat) => {
  const before = await bSees(w, chat)
  await openPhotos(w, chat)
  const sample = await w.world('sample', { kind: 'photo' })
  const path = join(w.options.profile, `own-photo-${Date.now()}-${sample.name}`)
  await writeFile(path, Buffer.from(sample.data, 'base64'))
  await photosDialog(w).locator('input[type=file][aria-label="Add photo"]').setInputFiles([path])
  // The dialog shows the network's answer, newest first: the new photo leads.
  const { id } = await eventually(
    DEFAULT,
    async () => {
      if ((await photosDialog(w).getAttribute('aria-busy')) !== 'false') return { seen: 'still adding' }
      const first = (await cells(w).count()) > 0 ? await cells(w).first().getAttribute('data-photo') : null
      return first !== null && !before.has(first) ? { ok: true, id: first } : { seen: first ?? 'no photo' }
    },
    'the new photo leads the dialog',
  )
  w.notes.newPhoto = { chat, id, before }
  await closePhotos(w, chat)
}

const newPhoto = (w, chat) => {
  const photo = w.notes.newPhoto
  if (photo === undefined || (photo.chat === undefined) !== (chat === undefined)) throw new Error('A added no such photo')
  return photo
}

const deletes = async (w, chat) => {
  const { id } = newPhoto(w, chat)
  await openPhotos(w, chat)
  const cell = photosDialog(w).locator(`li.tg-own-photo[data-photo="${id}"]`)
  await cell.getByRole('button', { name: /^Delete / }).click()
  await eventually(
    DEFAULT,
    async () => (await photosDialog(w).getAttribute('aria-busy')) === 'false' && (await cell.count()) === 0,
    'the photo leaves the dialog',
  )
  await closePhotos(w, chat)
}

/** B sees a photo it did not see before the add, or (`gone`) none. */
const bCheck = async (w, a, chat, gone) => {
  const { before } = newPhoto(w, chat)
  await eventually(
    a.bound(),
    async () => {
      const added = [...(await bSees(w, chat))].filter(id => !before.has(id))
      return (gone ? added.length === 0 : added.length > 0) || { seen: added }
    },
    gone ? 'B no longer sees the new photo' : 'B sees the new photo',
  )
}

export const ownPhotoSteps = [
  ['A adds a profile photo', async w => adds(w, undefined)],
  ["A deletes A's new profile photo", async w => deletes(w, undefined)],
  ['A adds a photo to {chat}', async (w, a) => adds(w, a.chat(0))],
  ['A deletes the new photo of {chat}', async (w, a) => deletes(w, a.chat(0))],
  ["B sees A's new profile photo", async (w, a) => bCheck(w, a, undefined, false)],
  ["B no longer sees A's new profile photo", async (w, a) => bCheck(w, a, undefined, true)],
  ['B sees the new photo of {chat}', async (w, a) => bCheck(w, a, a.chat(0), false)],
  ['B no longer sees the new photo of {chat}', async (w, a) => bCheck(w, a, a.chat(0), true)],
]
