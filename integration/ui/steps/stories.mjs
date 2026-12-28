// The sentences of scenarios/stories.feature and scenarios/profile-photos.feature
// (stories, profile photos, posts), bound with their UI-half meaning. B's
// stories and posts are the mock's own (seeded in crates/mock-network's
// stories.rs, made with the control port's `post_story` and `add_post`), and
// `story_views` says who of the mock's users was told they saw one: A never
// is. The sentences are the network half's, word for word
// (integration/networks/src/steps/mod.rs).
import { mockChat, parseChat } from '../sentence.mjs'
import { DEFAULT, eventually, stays } from '../world.mjs'
import { openProfileTab } from './shared.mjs'

const storyViewer = w => w.page.getByRole('dialog', { name: 'Stories' })
const mediaViewer = w => w.page.getByRole('dialog', { name: 'Media viewer' })
const profileOf = w => w.page.getByRole('complementary', { name: 'Profile' })

/** B's stories, opened from the ring round B's picture in the chat list. */
const openStories = async w => {
  await w.back()
  const circle = w.page.getByRole('button', { name: 'Stories of B', exact: true })
  await eventually(DEFAULT, async () => (await circle.count()) > 0, 'B has a ring in the chat list')
  await circle.first().click()
  await eventually(
    DEFAULT,
    async () => {
      const story = await storyViewer(w).getAttribute('data-story')
      return (story ?? '') !== '' || { seen: 'no story shown' }
    },
    "B's stories open",
  )
}

const closeStories = async w => {
  const close = storyViewer(w).getByRole('button', { name: 'Close stories', exact: true })
  // The last story's end closes them too, maybe just before the press.
  if ((await close.count()) > 0) await close.click({ timeout: 3000 }).catch(() => undefined)
  await eventually(DEFAULT, async () => (await storyViewer(w).count()) === 0, 'the stories close')
}

const reactionsIn = w => storyViewer(w).getByRole('button', { name: /^React / })
const lit = w => storyViewer(w).locator('button[aria-pressed="true"]')

/**
 * Opens B's first story, held: it stays while it is read, and it may not be
 * the one the viewer opens on. On a slow machine a story's time may be over
 * before the press, and after the last one the viewer closes: then it is
 * opened again.
 */
const openFirst = async (w, tries = 5) => {
  await openStories(w)
  await storyViewer(w)
    .getByRole('button', { name: 'Pause', exact: true })
    .click({ timeout: 3000 })
    .catch(() => undefined)
  if ((await storyViewer(w).getByRole('button', { name: 'Play', exact: true }).count()) === 0) {
    if (tries <= 1) throw new Error("B's stories went on before one could be held")
    await closeStories(w)
    return openFirst(w, tries - 1)
  }
  const first = (await views(w))[0].id
  await eventually(
    DEFAULT,
    async () => {
      const shown = await storyViewer(w).getAttribute('data-story')
      if (shown === first) return true
      await storyViewer(w).getByRole('button', { name: 'Previous story', exact: true }).click()
      return { seen: shown }
    },
    "B's first story shows",
  )
}

/** Looks at B's first story, opened anew, and closes it. */
const showsReaction = async (w, a, given) => {
  await openFirst(w)
  await eventually(
    a.bound(),
    async () => {
      const names = await lit(w).evaluateAll(buttons => buttons.map(button => button.getAttribute('aria-label')))
      const said = names.map(name => name.replace(/^React /, ''))
      const right = given === undefined ? said.length === 0 : said.length === 1 && plain(said[0]) === plain(given)
      return right || { seen: said }
    },
    given === undefined ? 'no reaction is lit' : `${given} is lit`,
  )
  await closeStories(w)
}

const plain = emoji => emoji.replaceAll('\u{fe0f}', '')

/** A's emoji on B's first story, as the mock has it. */
const onFirst = async w => (await views(w))[0].reactions.a

/** B's stories, as the mock has them: who was told they saw each. */
const views = w => w.peer('b', 'story_views')

const openProfile = async (w, chat) => {
  await w.open(chat)
  if ((await profileOf(w).count()) === 0) await w.page.getByRole('button', { name: 'Chat info' }).click()
  await eventually(DEFAULT, async () => (await profileOf(w).count()) > 0, 'the profile opens')
}

const closeProfile = async w => {
  if ((await mediaViewer(w).count()) > 0) await w.page.press('Escape')
  const close = w.page.getByRole('button', { name: 'Close profile' })
  if ((await close.count()) > 0) await close.click()
}

const openPosts = async w => {
  await openProfile(w, { kind: 'direct' })
  await openProfileTab(profileOf(w), 'Posts')
  await eventually(DEFAULT, async () => (await profileOf(w).locator('.tg-post-cell').count()) > 0, "B's posts are listed")
}

export const stories = [
  [
    'B has a story',
    async w => {
      // B has seeded stories; a world without one gets one now.
      const live = await views(w)
      if (live.length === 0) await w.peer('b', 'post_story', { kind: 'photo', text: 'a story' })
    },
  ],
  // The mock seeds B's posts: a photo, an album, a video, a text.
  // It seeds B's profile photos too.
  ['B has a profile photo', async () => {}],
  ['B has posts', async () => {}],
  [
    "A watches B's stories",
    async w => {
      await openStories(w)
      // Each of them, as the viewer goes on.
      for (let step = 0; step < 6 && (await storyViewer(w).count()) > 0; step += 1) {
        const name = await storyViewer(w).locator('.tg-story-name').textContent().catch(() => '')
        if (name !== 'B') break
        await storyViewer(w).getByRole('button', { name: 'Next story', exact: true }).click()
      }
      if ((await storyViewer(w).count()) > 0) await closeStories(w)
    },
  ],
  [
    "A replies {text} to B's story",
    async (w, a) => {
      await openStories(w)
      await storyViewer(w).getByRole('textbox', { name: 'Reply to story' }).fill(a.text(0))
      await storyViewer(w).getByRole('button', { name: 'Send reply', exact: true }).click()
      await eventually(
        DEFAULT,
        async () => ((await storyViewer(w).textContent()) ?? '').includes('Reply sent'),
        'the reply is sent',
      )
      await closeStories(w)
    },
  ],
  [
    "A reacts to B's story",
    async w => {
      await openFirst(w)
      const names = await reactionsIn(w).evaluateAll(buttons => buttons.map(button => button.getAttribute('aria-label')))
      const heart = names.find(name => plain(name) === 'React ❤') ?? names[0]
      if (heart === undefined) throw new Error('the story offers no reaction')
      w.storyReaction = heart.replace(/^React /, '')
      await storyViewer(w).getByRole('button', { name: heart, exact: true }).click()
      // A refusal is said in the viewer, and the button goes dark again.
      await eventually(
        DEFAULT,
        async () => {
          const there = await onFirst(w)
          const said = await storyViewer(w).getByRole('status').allTextContents()
          return (there !== undefined && (await lit(w).count()) === 1) || { seen: `${there}, said: ${said.join(' ')}` }
        },
        'the reaction is sent and lit',
      )
      await closeStories(w)
    },
  ],
  [
    "A takes the reaction to B's story back",
    async w => {
      await openFirst(w)
      await lit(w).first().click()
      await eventually(DEFAULT, async () => (await lit(w).count()) === 0, 'no reaction is lit')
      await closeStories(w)
    },
  ],
  ["B's story shows A's reaction", async (w, a) => showsReaction(w, a, w.storyReaction)],
  ["B's story shows no reaction of A's", async (w, a) => showsReaction(w, a, undefined)],
  [
    "B sees A's reaction to B's story",
    async (w, a) =>
      eventually(
        a.bound(),
        async () => {
          const there = await onFirst(w)
          return (there !== undefined && plain(there) === plain(w.storyReaction)) || { seen: there }
        },
        "B's story has A's reaction",
      ),
  ],
  [
    "B does not see A's reaction to B's story",
    async (w, a) => eventually(a.bound(), async () => (await onFirst(w)) === undefined, "B's story has no reaction of A's"),
  ],
  [
    'A opens the profile photos of {chat}',
    async (w, a) => {
      await openProfile(w, a.chat(0))
      await profileOf(w).getByRole('button', { name: 'Profile photos', exact: true }).click()
      await eventually(DEFAULT, async () => (await mediaViewer(w).count()) > 0, 'the photos open')
    },
  ],
  ["A opens B's posts", async w => openPosts(w)],
  [
    "A sends B's newest post to {chat}",
    async (w, a) => {
      const chat = parseChat(a.text(0))
      await openPosts(w)
      await profileOf(w).locator('.tg-post-cell').first().click()
      await mediaViewer(w).getByRole('button', { name: 'Send to chat', exact: true }).click()
      const picker = w.page.getByRole('dialog', { name: 'Forward to' })
      await picker.getByRole('button', { name: `Forward to ${w.titleOf(chat)}`, exact: true }).click()
      await closeProfile(w)
    },
  ],
  [
    'B is among the people with stories',
    async (w, a) =>
      eventually(
        a.bound(),
        async () => (await w.page.getByRole('button', { name: 'Stories of B', exact: true }).count()) > 0,
        'B has a ring in the chat list',
      ),
  ],
  [
    "B is not told that A saw B's stories",
    async (w, a) =>
      stays(
        a.bound(),
        async () => {
          const live = await views(w)
          const told = live.filter(story => story.viewers.length > 0)
          return told.length === 0 || { seen: told.map(story => `${story.id}: ${story.viewers.join(', ')}`) }
        },
        'B is told nobody saw its stories',
      ),
  ],
  [
    "A sees B's profile photos",
    async (w, a) => {
      await eventually(
        a.bound(),
        async () => {
          const count = (await mediaViewer(w).locator('.tg-viewer-count').textContent()) ?? ''
          const shown = await mediaViewer(w).locator('img.tg-viewer-media').count()
          return (/^1 of [1-9]/.test(count) && shown > 0) || { seen: `${count}, ${shown} pictures` }
        },
        "B's profile photos show, large",
      )
      await closeProfile(w)
    },
  ],
  [
    "A sees B's posts",
    async (w, a) => {
      await eventually(
        a.bound(),
        async () => {
          const kinds = await profileOf(w).locator('.tg-post-cell').evaluateAll(cells => cells.map(cell => cell.dataset.kind))
          return ['Album of 3', 'Video 0:02', 'Text', 'Photo'].every(kind => kinds.includes(kind)) || { seen: kinds }
        },
        "B's posts are listed: a photo, an album, a video, a text",
      )
      // A post opens in the viewer.
      await profileOf(w).locator('.tg-post-cell[data-kind="Album of 3"]').click()
      await eventually(
        DEFAULT,
        async () => ((await mediaViewer(w).locator('.tg-viewer-count').textContent()) ?? '') === '1 of 3',
        'the album opens in the viewer',
      )
      await closeProfile(w)
    },
  ],
  [
    "B receives the link of B's newest post in {chat}",
    async (w, a) =>
      eventually(
        a.bound(),
        async () => {
          const { marks } = await w.peer('b', 'view', { chat: mockChat(a.chat(0)) })
          return marks.some(m => m.from === 'a' && /^https:\/\/mock\.example\/b\/p\//.test(m.text)) || { seen: marks.slice(-3).map(m => m.text) }
        },
        "B receives the link of B's newest post",
      ),
  ],
]
