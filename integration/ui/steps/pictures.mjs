// The sentences of scenarios/ui-only/photos-stay.feature: pictures that fail
// and come after all (web/src/pictures.ts).
import { DEFAULT, eventually, stays } from '../world.mjs'
import { closeSettings, settingsPage } from '../../settings-pages.mjs'
import { openSettings } from './shared.mjs'

/** The first bytes of an HEIC picture, which no web view here draws. */
const HEIC = Buffer.from('\0\0\0\u0018ftypheic\0\0\0\0mif1heic made up', 'latin1').toString('base64')

/** What went wrong at the network, as its client says it. */
const FAULTS = {
  'an expired address': { error: 'http: media answered 403' },
  'a network that is away': { error: 'Not connected yet.' },
  'an error of the network': { error: 'The network said no' },
  'bytes that are no picture': { broken: true },
}

const bubble = (w, mine) => w.page.locator(`.tg-open-chat .tg-message${mine ? '.justify-end' : ':not(.justify-end)'}`).last()

/** The picture in the last bubble: drawn whole, not only its blurred copy. */
const drawn = (w, mine) =>
  bubble(w, mine).evaluate(el => {
    const pictures = [...el.querySelectorAll('.tg-media-clickable img')]
    const whole = pictures.filter(img => img.complete && img.naturalWidth > 0 && !img.classList.contains('tg-blur'))
    const seen = pictures.map(img => ({ src: img.src.slice(0, 24), width: img.naturalWidth, blurred: img.classList.contains('tg-blur') }))
    return pictures.length > 0 && whole.length === pictures.length ? true : { seen: { pictures: seen, text: el.innerText.slice(0, 60) } }
  })

const loadAgain = w => bubble(w, false).locator('.tg-load-again')

/** The list of failures as the settings copy it, once it has `told`. */
const listed = async (w, told) => {
  const settings = await settingsPage(await openSettings(w), 'Data')
  // A driven browser may have no clipboard to read: what the page puts there
  // is kept instead.
  await w.page.evaluate(() => {
    globalThis.copiedText = ''
    Object.defineProperty(navigator, 'clipboard', {
      configurable: true,
      value: { writeText: async text => void (globalThis.copiedText = text) },
    })
  })
  await settings.getByRole('button', { name: 'Copy the report about pictures', exact: true }).click()
  await eventually(DEFAULT, async () => {
    const seen = await w.page.evaluate(() => globalThis.copiedText)
    // When, the network, and nothing else but what is told.
    return new RegExp(`^\\d{4}-\\d\\d-\\d\\d \\d\\d:\\d\\d:\\d\\d, [a-z]+, ${told}$`, 'u').test(seen) || { seen }
  }, 'the list of failures copied')
  await closeSettings(w.page)
}

export const pictureSteps = [
  [/^the settings tell that a picture was refused and came again$/u, async w => listed(w, 'picture, refused, failed 1x, came again')],
  [/^the settings tell that a photo was not sent$/u, async w => listed(w, 'sending, other, failed 1x, given up')],
  [/^each picture's first request meets (.*)$/u, async (w, a) => w.world('file_fault', { times: 1, ...FAULTS[a.text(0)] })],
  [/^every picture's request meets (.*)$/u, async (w, a) => w.world('file_fault', { times: 1000, ...FAULTS[a.text(0)] })],
  [/^the network gives its pictures again$/u, async w => w.world('file_fault', { times: 0 })],
  [/^B sends a photo no web view can draw$/u, async w =>
    w.peer('b', 'send_media', { chat: 'direct', kind: 'photo', name: 'photo.heic', mime: 'image/heic', data: HEIC })],
  [/^B's last photo shows by itself$/u, async w => eventually(30_000, () => drawn(w, false), 'the photo shows')],
  [/^A's last photo still shows$/u, async w => stays(30_000, () => drawn(w, true), 'the photo shows')],
  [/^all (\d+) photos of B's album show by themselves$/u, async (w, a) =>
    eventually(30_000, () => w.page.evaluate(count => {
      const cells = [...document.querySelectorAll('.tg-open-chat .tg-album-cell img')]
      const whole = cells.filter(img => img.complete && img.naturalWidth > 0 && !img.classList.contains('tg-blur'))
      return whole.length === count ? true : { seen: { cells: cells.length, whole: whole.length } }
    }, Number(a.text(0))), 'the whole album shows')],
  [/^B's last photo asks for a tap to load again$/u, async w => {
    // The page tries by itself first.
    await loadAgain(w).waitFor({ timeout: 90_000 })
  }],
  [/^B's last photo says it cannot be shown here$/u, async w =>
    bubble(w, false).getByText('This picture cannot be shown here. Tap to save it').waitFor({ timeout: 30_000 })],
  [/^A taps it to load again$/u, async w => loadAgain(w).click()],
  [/^no picture shows as broken$/u, async w => eventually(DEFAULT, () => w.page.evaluate(() => {
    const broken = [...document.images].filter(img => {
      const box = img.getBoundingClientRect()
      return img.complete && img.naturalWidth === 0 && box.width > 0 && getComputedStyle(img).visibility !== 'hidden'
    })
    return broken.length === 0 ? true : { seen: broken.map(img => `${img.className.slice(0, 40)} ${img.src.slice(0, 24)}`) }
  }), 'no broken picture is seen')],
  // What the system does to a page it is short of memory or files for: the
  // files behind the addresses go, and the pictures are drawn anew.
  [/^the page loses every picture it holds$/u, async w => {
    const lost = await w.page.evaluate(() => {
      const held = [...document.images].filter(img => img.src.startsWith('blob:'))
      for (const img of held) URL.revokeObjectURL(img.src)
      for (const img of held) img.src = String(img.src)
      return held.length
    })
    if (lost === 0) throw new Error('the page holds no picture')
  }],
  [/^the photo in the viewer asks for a tap to load again$/u, async w =>
    w.page.getByRole('dialog', { name: 'Media viewer' }).getByRole('button', { name: 'Tap to load again', exact: true }).waitFor({ timeout: 90_000 })],
  [/^A taps the photo in the viewer to load it again$/u, async w =>
    w.page.getByRole('dialog', { name: 'Media viewer' }).getByRole('button', { name: 'Tap to load again', exact: true }).click()],
  [/^the viewer shows the whole photo$/u, async w => eventually(30_000, () =>
    w.page.getByRole('dialog', { name: 'Media viewer' }).locator('.tg-viewer-stage img').first().evaluate(img =>
      (img.complete && img.naturalWidth > 0 && !img.classList.contains('tg-blur')) || { seen: { width: img.naturalWidth, blurred: img.classList.contains('tg-blur') } }), 'the photo shows whole')],
  [/^B puts up a photo as a story$/u, async w => w.peer('b', 'post_story', { kind: 'photo', text: 'a photo story' })],
  [/^A opens B's story$/u, async w => {
    await w.back()
    await w.page.getByRole('button', { name: 'Stories of B', exact: true }).first().click()
  }],
  [/^the story asks for a tap to load again$/u, async w => w.page.locator('.tg-story-stage .tg-load-again').waitFor({ timeout: 60_000 })],
  [/^A taps the story to load it again$/u, async w => w.page.locator('.tg-story-stage .tg-load-again').click()],
  [/^the story shows its photo$/u, async w => eventually(4_000, () =>
    w.page.locator('.tg-story-stage img.tg-story-media').evaluate(img => (img.complete && img.naturalWidth > 0) || { seen: img.naturalWidth }), 'the story shows its photo')],
  // Longer than the page lets a picture rest that it gave up (pictures.ts).
  [/^A leaves the chat for (\d+) seconds$/u, async (w, a) => {
    await w.back()
    await w.open({ kind: 'group', name: 'Test group' })
    await new Promise(resolve => setTimeout(resolve, Number(a.text(0)) * 1000))
  }],
]
