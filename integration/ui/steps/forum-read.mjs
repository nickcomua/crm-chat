// The sentences of scenarios/ui-only/forum-read.feature: a forum's row and its
// topics say the same of what is unread (web/src/topicsHere.ts).
import { DEFAULT, eventually } from '../world.mjs'

const FORUM = { kind: 'group', name: 'Test forum' }

/** The mark is there, and has the colour of a muted chat's. */
const isGrey = async mark => {
  const seen = await mark.evaluateAll(all => all.map(one => one.className))
  return (seen.length === 1 && /\bbg-tg-badge-muted\b/u.test(seen[0])) || { seen }
}

const topicRow = (w, topic) => w.page.locator('.tg-topic-list li').filter({ has: w.page.getByRole('button', { name: `Topic ${topic}`, exact: true }) })

export const forumReadSteps = [
  [
    /^A marks the topic "([^"]*)" of the forum "Test forum" read in the list$/u,
    async (w, a) => {
      await w.open(FORUM)
      await w.page.getByRole('button', { name: `Mark topic ${a.text(0)} as read`, exact: true }).click()
    },
  ],
  [
    /^the unread mark of the group "Test forum" is grey$/u,
    async w => {
      await w.back()
      const row = w.page.locator('.chat-row').filter({ hasText: 'Test forum' })
      await eventually(DEFAULT, async () => isGrey(row.locator('.rounded-tg-badge').filter({ hasText: /^\d+$/u })), 'the row has a grey number')
    },
  ],
  [
    /^the unread mark of the topic "([^"]*)" in the forum "Test forum" is grey$/u,
    async (w, a) => {
      await w.open(FORUM)
      await eventually(DEFAULT, async () => isGrey(topicRow(w, a.text(0)).locator('.rounded-tg-badge').filter({ hasText: /^\d+$/u })), 'the topic has a grey number')
    },
  ],
]
