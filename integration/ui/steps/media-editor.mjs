// The sentences of scenarios/ui-only/media-editor.feature.
import { readFile, writeFile } from 'node:fs/promises'
import { join } from 'node:path'

import { attachFiles } from '../../driver.mjs'
import { DEFAULT, eventually } from '../world.mjs'

const editor = w => w.page.getByRole('dialog', { name: /^Edit (photo|video)$/u })
const preview = w => w.page.locator('.tg-send-preview')

const COLOURS = { Green: [0x34, 0xc7, 0x59], Blue: [0x0a, 0x84, 0xff] }

const pick = async (w, kind) => {
  const sample = await w.world('sample', { kind })
  const path = join(w.options.profile, `picked-${sample.name}`)
  const bytes = Buffer.from(sample.data, 'base64')
  await writeFile(path, bytes)
  w.notes.picked = { path, bytes }
  await w.open({ kind: 'direct' })
  await attachFiles(w.page, [path], { send: false })
  await preview(w).locator(kind === 'video' ? 'video' : 'img').waitFor({ timeout: DEFAULT })
  if (kind === 'photo') w.notes.size = await shape(w, '.tg-send-preview .tg-send-item img')
}

/** A picture's own size, once it is there. */
const shape = async (w, selector) => {
  let size
  await eventually(DEFAULT, async () => {
    size = await w.page.evaluate(where => {
      const image = [...document.querySelectorAll(where)].at(-1)
      return image?.complete ? [image.naturalWidth, image.naturalHeight] : [0, 0]
    }, selector)
    return size[0] > 0 || { seen: size }
  }, 'the picture is there')
  return size
}

const open = async w => {
  await preview(w).getByRole('button', { name: /^Edit /u }).click()
  await editor(w).waitFor({ timeout: DEFAULT })
}

const button = (w, name) => editor(w).getByRole('button', { name, exact: true })

const done = async (w, name) => {
  await button(w, name).click()
  await editor(w).waitFor({ state: 'detached', timeout: DEFAULT * 2 })
}

/** Moves a slider as a finger does: its value, and the event of it. */
const slide = (w, name, value) =>
  w.page.evaluate(
    ([label, wanted]) => {
      const input = document.querySelector(`.tg-media-editor input[aria-label="${label}"]`)
      input.value = String(wanted)
      input.dispatchEvent(new Event('input', { bubbles: true }))
    },
    [name, value],
  )

const lasts = async (w, selector, wanted) =>
  eventually(DEFAULT, async () => {
    const seen = await w.page.evaluate(where => [...document.querySelectorAll(where)].at(-1)?.duration ?? null, selector)
    return (seen !== null && Math.abs(seen - wanted) < 0.15) || { seen }
  }, `the video lasts ${wanted} s`)

const SENT = '.tg-message .tg-bubble'

export const editorSteps = [
  ['A picks a photo to send', async w => pick(w, 'photo')],
  ['A picks a video to send', async w => pick(w, 'video')],
  ['A opens the editor', open],
  ['A turns the photo', async w => button(w, 'Turn').click()],
  [
    'A crops it to {text}',
    async (w, a) => {
      await button(w, 'Crop').click()
      await button(w, a.text(0)).click()
    },
  ],
  [
    'A draws a line in {text}',
    async (w, a) => {
      await button(w, 'Draw').click()
      await button(w, a.text(0)).click()
      await slide(w, 'Size', 10)
      // The canvas is painted anew for the tool, a frame later.
      await w.page.evaluate(() => new Promise(go => requestAnimationFrame(() => requestAnimationFrame(go))))
      const box = await w.page.evaluate(() => {
        const { left, top, width, height } = document.querySelector('.tg-media-editor canvas').getBoundingClientRect()
        return { left, top, width, height }
      })
      const pointer = await w.page.pointer('mouse')
      try {
        const y = box.top + box.height * 0.15
        await pointer.down(box.left + box.width * 0.1, y)
        await pointer.move(box.left + box.width * 0.9, y, 8)
        await pointer.up()
      } finally {
        await pointer.close()
      }
    },
  ],
  [
    'A writes {text} on it in {text}',
    async (w, a) => {
      await button(w, 'Text').click()
      await button(w, a.text(1)).click()
      await slide(w, 'Size', 8)
      await editor(w).getByLabel('Text on the photo').fill(a.text(0))
      await button(w, 'Add').click()
    },
  ],
  ['A takes the last edit back', async w => button(w, 'Undo').click()],
  ['A finishes editing', async w => done(w, 'Done')],
  ['A leaves the editor', async w => done(w, 'Cancel')],
  [
    'the photo to send is square',
    async w => {
      const [width, height] = await shape(w, '.tg-send-preview .tg-send-item img')
      if (Math.abs(width - height) > 1) throw new Error(`it is ${width} by ${height}`)
    },
  ],
  [
    'the photo to send has its own shape',
    async w => {
      const size = await shape(w, '.tg-send-preview .tg-send-item img')
      if (String(size) !== String(w.notes.size)) throw new Error(`it is ${size}, was ${w.notes.size}`)
    },
  ],
  [
    'the photo to send lies on its side',
    async w => {
      const size = await shape(w, '.tg-send-preview .tg-send-item img')
      if (String(size) !== String([...w.notes.size].reverse())) throw new Error(`it is ${size}, was ${w.notes.size}`)
    },
  ],
  [
    "A's sent photo is square, with {text} and {text} on it",
    async (w, a) =>
      eventually(DEFAULT * 2, async () => {
        const seen = await w.page.evaluate(
          async ([where, colours]) => {
            const image = [...document.querySelectorAll(`${where} img`)].at(-1)
            if (!image?.complete || image.naturalWidth === 0) return null
            const canvas = document.createElement('canvas')
            canvas.width = image.naturalWidth
            canvas.height = image.naturalHeight
            const pen = canvas.getContext('2d')
            pen.drawImage(image, 0, 0)
            const { data } = pen.getImageData(0, 0, canvas.width, canvas.height)
            const counts = colours.map(() => 0)
            for (let at = 0; at < data.length; at += 4) {
              colours.forEach((colour, index) => {
                if (colour.every((part, channel) => Math.abs(data[at + channel] - part) < 40)) counts[index] += 1
              })
            }
            return { width: canvas.width, height: canvas.height, shares: counts.map(count => count / (canvas.width * canvas.height)) }
          },
          [SENT, [COLOURS[a.text(0)], COLOURS[a.text(1)]]],
        )
        return (
          (seen !== null && Math.abs(seen.width - seen.height) <= 1 && seen.shares.every(share => share > 0.002)) || { seen }
        )
      }, 'the sent photo is the edited one'),
  ],
  [
    'the picked file is as it was',
    async w => {
      const { path, bytes } = w.notes.picked
      if (!(await readFile(path)).equals(bytes)) throw new Error('the picked file changed')
    },
  ],
  [
    /^A moves the video's "([^"]*)" to ([\d.]+) seconds?$/u,
    async (w, a) => slide(w, a.text(0), a.n(1)),
  ],
  [
    'the editor says the video lasts {text}',
    async (w, a) => editor(w).getByText(`Length ${a.text(0)}`, { exact: true }).waitFor({ timeout: DEFAULT }),
  ],
  ['the video to send lasts {s} second', async (w, a) => lasts(w, '.tg-send-preview .tg-send-item video', a.n(0))],
  [
    "A's sent video lasts {s} second",
    async (w, a) =>
      eventually(DEFAULT * 2, async () => {
        const seen = await w.page.locator(SENT).allTextContents()
        return seen.some(text => text.includes(`0:0${a.n(0)}`)) || { seen }
      }, 'the sent video has its new length'),
  ],
]
