/*
 * Fixture screens for checking how a style looks (preview.html, look.ts):
 * `?screen=stories` has the row of stories; `talk` is a group with all a text bubble can hold, in Ukrainian
 * too; `settings`, `message-menu` and `dialog` show what lies over the chats.
 */
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'

import type { ChatLine } from './chatFace'
import type { Model } from './main'

const MIRA = { id: 'user:2', name: 'Mira' }
const LEO = { id: 'user:3', name: 'Лев Ґалаґан' }
// A server's id of the message `n`.
const at = (n: number): string => String(n * 1_048_576)

const talk = (now: number): ReadonlyArray<ChatLine> => {
  const line = (
    n: number,
    text: string,
    extra: Partial<ChatLine> = {},
  ): ChatLine => ({
    id: at(n),
    text,
    mine: false,
    time: `10:${String(n + 10)}`,
    date: now - (30 - n) * 60 - (n < 3 ? 86_400 : 0),
    ...extra,
  })
  return [
    line(1, 'Mira pinned “Friday’s plan”', { service: { _tag: 'Pinned' } }),
    line(2, 'Are we still on for Friday?', { sender: MIRA }),
    line(3, 'I can bring the projector.', { sender: MIRA }),
    line(4, 'The plan is at example.com/friday, page 2.', {
      sender: MIRA,
      reactions: [
        { emoji: '👍', count: 3, chosen: true },
        { emoji: '🔥', count: 1, chosen: false },
      ],
    }),
    line(5, 'Yes!', { mine: true }),
    line(6, 'Doors at seven, we start at half past.', { mine: true }),
    line(7, 'See example.com/map for the way in.', {
      mine: true,
      edited: true,
      reactions: [{ emoji: '❤️', count: 2, chosen: true }],
      reply: {
        messageId: at(4),
        sender: 'Mira',
        text: 'The plan is at example.com/friday, page 2.',
      },
    }),
    line(
      8,
      'Привіт! Ґанок пофарбовано, їжа є, ключ під килимком. Чи всім зручно о сьомій?',
      { sender: LEO },
    ),
    line(9, 'npm run build', {
      sender: LEO,
      entities: [{ offset: 0, length: 13, type: 'code' }],
      reply: { messageId: at(6), sender: 'You', text: 'Doors at seven' },
    }),
    line(10, 'Так, буду. Дякую!', { mine: true }),
    line(11, '🎉', { sender: LEO }),
  ]
}

const author = (user: string, name: string, own = false) => ({
  accountId: 'preview',
  person: { user, name, ...(own ? { relation: 'me' } : {}) },
  count: 1,
  newest: 10,
})
const STORIES = {
  authors: [
    author('me', 'Me', true),
    author('2', 'Mira'),
    author('3', 'Лев Ґалаґан'),
    author('4', 'Noah'),
  ],
  seen: { 'preview|4': 10 },
}

export const stylesPreview = (
  screen: string,
  model: Model,
): Model | undefined => {
  if (screen === 'stories') {
    // Unseen, one's own, seen; and who has none.
    return UiStruct.evolve(model, {
      stories: stories => ({ ...stories, ...STORIES }),
    })
  }
  if (screen === 'settings') {
    return UiStruct.evolve(model, { settingsOpen: true })
  }
  if (screen !== 'talk' && screen !== 'message-menu' && screen !== 'dialog') {
    return undefined
  }
  const lines = talk(Math.floor(Date.now() / 1000))
  return UiStruct.evolve(model, {
    maybeOpenChatId: Option.some('book-club'),
    faces: faces =>
      faces.map(face => (face.id === 'book-club' ? { ...face, lines } : face)),
    messageMenu: () =>
      screen === 'message-menu'
        ? Option.some({
            chatId: 'book-club',
            messageId: at(6),
            x: 620,
            y: 300,
            actions: Option.none(),
          })
        : Option.none(),
    deletingChat: () =>
      screen === 'dialog'
        ? Option.some({ chatId: 'book-club', revoke: true })
        : Option.none(),
  })
}
