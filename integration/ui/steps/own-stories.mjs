// The sentences of scenarios/own-stories.feature and
// scenarios/ui-only/own-stories.feature: A puts stories up in the page's
// "Add a story" dialog, always for B alone, and the mock says what each of
// the others sees (`stories_of`). The shared sentences are the network
// half's, word for word (integration/networks/src/steps/own_stories.rs).
import { writeFile } from 'node:fs/promises'
import { join } from 'node:path'

import { DEFAULT, eventually, stays } from '../world.mjs'

const dialogOf = w => w.page.getByRole('dialog', { name: 'Add a story', exact: true })
const viewerOf = w => w.page.getByRole('dialog', { name: 'Stories', exact: true })

/** Puts a story up for B, through the main menu. */
const putUp = async (w, text, file) => {
  await w.back()
  await w.page.getByRole('button', { name: 'Menu', exact: true }).click()
  await w.entry('Add a story').click()
  const dialog = dialogOf(w)
  await dialog.getByRole('textbox', { name: 'Words of the story', exact: true }).fill(text)
  if (file !== undefined) {
    await dialog.locator('input[type=file]').setInputFiles([file])
    await dialog.locator('.tg-story-file').waitFor({ timeout: DEFAULT })
  }
  await dialog.getByRole('radio', { name: 'Only the people I pick', exact: true }).check()
  await dialog.getByRole('checkbox', { name: 'B', exact: true }).check()
  await dialog.getByRole('button', { name: 'Put up', exact: true }).click()
  // Its text is not read meanwhile: that would wait for a dialog that closed.
  await dialog.waitFor({ state: 'detached', timeout: DEFAULT })
}

/** Opens A's own stories, from the main menu, on the one with these words. */
const openOwn = async (w, text, tries = 4) => {
  const viewer = viewerOf(w)
  await w.back()
  await w.page.getByRole('button', { name: 'Menu', exact: true }).click()
  // It comes once the network has the story.
  const entry = w.entry('Your stories')
  await entry.waitFor({ timeout: DEFAULT })
  await entry.click()
  await eventually(
    DEFAULT,
    async () => {
      // Which one it is first: words read before it came are not its own,
      // and Next on the last one closes them all.
      const story = (await viewer.getAttribute('data-story')) ?? ''
      const shown = (await viewer.textContent()) ?? ''
      if (shown.includes(text)) return true
      const next = viewer.getByRole('button', { name: 'Next story', exact: true })
      if (shown.includes('Your stories') && story !== '') await next.click()
      return { seen: shown }
    },
    `A's story ${text} shows`,
  )
  // It stays while it is read. On a slow machine its time may be over before
  // the press: then it is opened again.
  const pause = viewer.getByRole('button', { name: 'Pause', exact: true })
  if ((await pause.count()) > 0) await pause.click({ timeout: 2000 }).catch(() => undefined)
  const held =
    (await viewer.getByRole('button', { name: 'Play', exact: true }).count()) > 0 &&
    (await viewer.allTextContents()).join('').includes(text)
  if (held) return viewer
  if (tries <= 1) throw new Error(`A's story ${text} went on before it could be held`)
  await shut(w)
  return openOwn(w, text, tries - 1)
}

const shut = async w => {
  const close = viewerOf(w).getByRole('button', { name: 'Close stories', exact: true })
  if ((await close.count()) > 0) await close.click()
}

/** A's story with these words, as one of the others has it. */
const seenBy = async (w, who, text) => (await w.peer(who, 'stories_of', { user: 'a' })).find(story => story.text === text)

export const ownStories = [
  ['A puts up the story {text} for B', async (w, a) => putUp(w, a.text(0))],
  [
    'A puts up a photo with {text} as a story for B',
    async (w, a) => {
      const sample = await w.world('sample', { kind: 'photo' })
      const path = join(w.options.profile, `story-${Date.now()}-${sample.name}`)
      await writeFile(path, Buffer.from(sample.data, 'base64'))
      await putUp(w, a.text(0), path)
      const story = await seenBy(w, 'b', a.text(0))
      if (story?.kind !== 'photo') throw new Error(`B has no photo there: ${JSON.stringify(story)}`)
    },
  ],
  [
    "A takes A's story {text} down",
    async (w, a) => {
      const viewer = await openOwn(w, a.text(0))
      await viewer.getByRole('button', { name: 'Delete story', exact: true }).click()
      await eventually(
        DEFAULT,
        // All at once: it may close between a count and a look at its text.
        async () => !(await viewer.allTextContents()).join('').includes(a.text(0)),
        'the story is gone from the page',
      )
      await shut(w)
    },
  ],
  [
    "B sees A's story {text}",
    async (w, a) => eventually(a.bound(), async () => (await seenBy(w, 'b', a.text(0))) !== undefined, "B sees A's story"),
  ],
  [
    "B does not see A's story {text}",
    async (w, a) =>
      eventually(a.bound(), async () => (await seenBy(w, 'b', a.text(0))) === undefined, "B no longer sees A's story"),
  ],
]

export const ownStoriesUi = [
  [
    "B gives A's story {text} the reaction {text}",
    async (w, a) => {
      const story = await seenBy(w, 'b', a.text(0))
      if (story === undefined) throw new Error('B has no such story')
      await w.peer('b', 'see_story', { id: story.id, reaction: a.text(1) })
    },
  ],
  [
    "A reads that B gave A's story {text} the reaction {text}",
    async (w, a) => {
      const viewer = await openOwn(w, a.text(0))
      const line = viewer.locator('.tg-story-viewers')
      await eventually(
        a.bound(),
        async () => {
          // An emoji is a picture there, with the emoji as its words.
          const said = await line.evaluate(node =>
            [...node.childNodes].map(one => one.alt ?? one.textContent).join(''),
          )
          return said === `Seen by 1: B ${a.text(1)}` || { seen: said }
        },
        'the story says what B gave it',
      )
      await shut(w)
    },
  ],
  [
    "B looks at A's story {text}",
    async (w, a) => {
      const story = await seenBy(w, 'b', a.text(0))
      if (story === undefined) throw new Error('B has no such story')
      await w.peer('b', 'see_story', { id: story.id })
    },
  ],
  [
    "A reads that B saw A's story {text}",
    async (w, a) => {
      const viewer = await openOwn(w, a.text(0))
      await eventually(
        a.bound(),
        async () => {
          const line = await viewer.locator('.tg-story-viewers').textContent()
          return line === 'Seen by 1: B' || { seen: line }
        },
        'the story says who saw it',
      )
      await shut(w)
    },
  ],
  [
    "C is not shown A's story {text}",
    async (w, a) => stays(a.bound(), async () => (await seenBy(w, 'c', a.text(0))) === undefined, "C never sees A's story"),
  ],
]
