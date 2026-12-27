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
  if ((await close.count()) > 0) await close.click()
  await eventually(DEFAULT, async () => (await storyViewer(w).count()) === 0, 'the stories close')
}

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
