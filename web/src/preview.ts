import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'

import { type ChatLine, type Media, fileKey } from './chatFace'
import { fixtureChats, fixtureFaces } from './fixture'
import { Login } from './login'
import {
  AppDef,
  type Model,
  initialModel,
  subscriptions,
  update,
  view,
} from './main'

const previewQrImage =
  'data:image/svg+xml,' +
  encodeURIComponent(
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" shape-rendering="crispEdges"><rect width="100" height="100" fill="white"/><rect x="8" y="8" width="28" height="28" fill="#212121"/><rect x="14" y="14" width="16" height="16" fill="white"/><rect x="18" y="18" width="8" height="8" fill="#212121"/><rect x="64" y="8" width="28" height="28" fill="#212121"/><rect x="70" y="14" width="16" height="16" fill="white"/><rect x="74" y="18" width="8" height="8" fill="#212121"/><rect x="8" y="64" width="28" height="28" fill="#212121"/><rect x="14" y="70" width="16" height="16" fill="white"/><rect x="18" y="74" width="8" height="8" fill="#212121"/><rect x="44" y="44" width="6" height="6" fill="#212121"/><rect x="54" y="44" width="6" height="6" fill="#212121"/><rect x="44" y="54" width="6" height="6" fill="#212121"/><rect x="64" y="64" width="6" height="6" fill="#212121"/><rect x="76" y="52" width="6" height="6" fill="#212121"/><rect x="52" y="76" width="6" height="6" fill="#212121"/><rect x="84" y="84" width="6" height="6" fill="#212121"/></svg>',
  )

const previewAccount = {
  id: 'preview',
  title: 'You',
  chats: [...fixtureChats],
}

const shell = (model: Model): Model =>
  UiStruct.evolve(model, {
    login: Login.Closed(),
    accounts: [previewAccount],
    selectedAccountId: previewAccount.id,
    faces: fixtureFaces(),
    fixturePreview: true,
  })

// `?screen=huge`: one chat with this many messages, to check the thread's
// virtual list at the size of a long-lived Telegram chat.
const HUGE_CHAT = 30_000

const words =
  'the deploy is green again and the build cache looks warm so ship it before lunch tomorrow'.split(
    ' ',
  )

const hugeLines = () => {
  const now = Math.floor(Date.now() / 1000)
  return Array.from({ length: HUGE_CHAT }, (_, index) => {
    // Lengths from one word to a few wrapped lines, sides in runs of 1-4.
    const length = 1 + ((index * 7919) % 37)
    const text = Array.from(
      { length },
      (_, word) => words[(index + word) % words.length]!,
    ).join(' ')
    const minutes = index % 60
    // 60 messages a day, the newest today.
    const day = Math.floor((HUGE_CHAT - 1 - index) / 60)
    return {
      id: String(index + 1),
      date: now - day * 86_400 - (60 - (index % 60)) * 60,
      text: `#${index + 1} ${text}`,
      mine: Math.floor(index / (1 + (index % 4))) % 2 === 0,
      time: `${String(8 + (Math.floor(index / 60) % 12)).padStart(2, '0')}:${String(minutes).padStart(2, '0')}`,
    }
  })
}

// `?screen=media`: one chat with every kind of media in every state, for
// checking how media looks (and that a style change keeps it so).
const picture = (from: string, to: string, label: string): string =>
  'data:image/svg+xml,' +
  encodeURIComponent(
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 320 240"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="${from}"/><stop offset="1" stop-color="${to}"/></linearGradient></defs><rect width="320" height="240" fill="url(#g)"/><circle cx="240" cy="70" r="34" fill="#fff" opacity="0.5"/><text x="20" y="220" font-family="sans-serif" font-size="28" fill="#fff">${label}</text></svg>`,
  )

const mediaOf = (
  kind: Media['kind'],
  fileId: number,
  extra: Partial<Media> = {},
): Media => ({
  kind,
  fileId,
  width: 320,
  height: 240,
  duration: 0,
  name: '',
  mime: '',
  size: 0,
  caption: '',
  secret: false,
  spoiler: false,
  ...extra,
})

const waveform = Array.from({ length: 60 }, (_, index) =>
  Math.round(15 + 14 * Math.sin(index / 3) * Math.cos(index / 11)),
)

const mediaLines = (): ReadonlyArray<ChatLine> => {
  const line = (
    id: number,
    mine: boolean,
    media: Media | undefined,
    extra: Partial<ChatLine> = {},
  ): ChatLine => ({
    id: String(id * 1_048_576),
    text: '',
    mine,
    time: `10:${String(id).padStart(2, '0')}`,
    ...(media === undefined ? {} : { media }),
    ...extra,
  })
  return [
    line(1, false, mediaOf('photo', 101)),
    line(
      2,
      true,
      mediaOf('photo', 102, { caption: 'A photo with a caption' }),
      {
        caption: 'A photo with a caption',
      },
    ),
    line(3, true, mediaOf('photo', 103), { sending: true }),
    line(4, false, mediaOf('photo', 104, { mini: '' })),
    line(5, false, mediaOf('video', 105, { thumbFileId: 205, duration: 83 })),
    line(6, false, mediaOf('animation', 106, { thumbFileId: 206 })),
    line(
      7,
      false,
      mediaOf('videoNote', 107, {
        thumbFileId: 207,
        duration: 12,
        width: 240,
        height: 240,
      }),
    ),
    line(8, true, mediaOf('voice', 108, { duration: 14, waveform })),
    line(9, false, mediaOf('voice', 109, { duration: 7, waveform })),
    line(
      10,
      false,
      mediaOf('audio', 110, {
        duration: 191,
        name: 'Morning song.mp3',
        size: 4_200_000,
      }),
    ),
    line(11, false, mediaOf('document', 111, { name: 'notes.txt', size: 35 })),
    line(
      12,
      false,
      mediaOf('document', 112, { name: 'archive.tar', size: 204_000_000 }),
    ),
    line(
      13,
      true,
      mediaOf('document', 113, { name: 'report.pdf', size: 5_400_000 }),
      {
        sending: true,
      },
    ),
    line(
      14,
      false,
      mediaOf('photo', 114, { secret: true, destruct: { after: 5, left: 0 } }),
    ),
    line(
      15,
      false,
      mediaOf('photo', 115, { secret: true, kept: true, destroyed: true }),
    ),
    line(16, false, mediaOf('sticker', 116, { width: 512, height: 512 })),
    line(17, true, undefined, {
      text: 'This one did not go out',
      failed: { error: 'Network is unreachable', retry: true },
    }),
    line(18, true, undefined, { text: 'A plain text reply' }),
  ]
}

const mediaFiles = (): Record<string, string> => {
  const key = (fileId: number) => fileKey('preview', fileId)
  return {
    [key(101)]: picture('#4facfe', '#00f2fe', 'photo'),
    [key(102)]: picture('#f093fb', '#f5576c', 'caption'),
    [key(103)]: picture('#43e97b', '#38f9d7', 'sending'),
    [key(104)]: '',
    [key(205)]: picture('#fa709a', '#fee140', 'video'),
    [key(206)]: picture('#30cfd0', '#330867', 'gif'),
    [key(207)]: picture('#2a9d8f', '#264653', 'round'),
    [key(111)]: 'data:text/plain,notes',
    [key(112)]: '',
    [key(114)]: picture('#667eea', '#764ba2', 'secret'),
    [key(115)]: picture('#ff9a9e', '#fecfef', 'kept'),
    [key(116)]: picture('#ffb703', '#fb8500', 'sticker'),
  }
}

const mediaTransfers = () => ({
  [fileKey('preview', 103)]: { done: 35, total: 100, upload: true },
  [fileKey('preview', 104)]: { done: 60, total: 100, upload: false },
  [fileKey('preview', 112)]: { done: 72, total: 204, upload: false },
  [fileKey('preview', 113)]: { done: 2, total: 5, upload: true },
})

const readParam = (name: string): string | null =>
  typeof window === 'undefined'
    ? null
    : new URLSearchParams(window.location.search).get(name)

const readScreen = (): string => {
  if (typeof window === 'undefined') {
    return 'login'
  }
  return new URLSearchParams(window.location.search).get('screen') ?? 'login'
}

const previewModel = (screen: string): Model => {
  const manual = screen === 'login-manual'
  const base = UiStruct.evolve(initialModel, {
    // `&theme=night` previews the night theme.
    theme: () => (readParam('theme') === 'night' ? 'Night' : 'Day'),
    fixturePreview: true,
    appCredentials: manual ? 'Manual' : 'Supplied',
    apiId: manual ? '' : '1',
  })
  if (screen === 'code') {
    return UiStruct.evolve(base, {
      login: Login.Code({ id: 'preview' }),
    })
  }
  if (screen === 'password') {
    return UiStruct.evolve(base, {
      login: Login.Password({ id: 'preview' }),
    })
  }
  if (screen === 'qr') {
    return UiStruct.evolve(base, {
      authEntry: 'Qr',
      login: Login.Qr({ id: 'preview', image: previewQrImage }),
    })
  }
  if (screen === 'phone') {
    return UiStruct.evolve(base, {
      authEntry: 'Phone',
    })
  }
  if (screen === 'thread') {
    const model = shell(base)
    // Dated so the thread shows its day separators: two from yesterday.
    const now = Math.floor(Date.now() / 1000)
    return UiStruct.evolve(model, {
      maybeOpenChatId: Option.some('ada'),
      faces: model.faces.map(face =>
        face.id === 'ada'
          ? {
              ...face,
              lines: face.lines.map((line, index) => ({
                ...line,
                date:
                  now -
                  (index < 2 ? 86_400 : 0) -
                  (face.lines.length - index) * 60,
              })),
            }
          : face,
      ),
    })
  }
  if (screen === 'media' || screen === 'media-viewer') {
    const model = shell(base)
    return UiStruct.evolve(model, {
      maybeOpenChatId: Option.some('ada'),
      faces: model.faces.map(face =>
        face.id === 'ada'
          ? { ...face, lines: mediaLines(), older: 'Complete' as const }
          : face,
      ),
      files: () => mediaFiles(),
      transfers: () => mediaTransfers(),
      viewer: () =>
        screen === 'media-viewer'
          ? Option.some({ chatId: 'ada', messageId: String(2 * 1_048_576) })
          : Option.none(),
    })
  }
  if (screen === 'saved') {
    const model = shell(base)
    return UiStruct.evolve(model, {
      accounts: accounts =>
        accounts.map(account => ({
          ...account,
          chats: [
            { id: 'saved', title: 'Saved Messages', kind: 'Saved' as const },
            ...account.chats,
          ],
        })),
      faces: faces => [
        {
          id: 'saved',
          time: '09:41',
          date: Math.floor(Date.now() / 1000),
          preview: 'Gate code 4512',
          unread: 0,
          receipt: 'none' as const,
          lines: [
            {
              id: '1048576',
              text: 'Gate code 4512',
              mine: true,
              time: '09:41',
            },
          ],
        },
        ...faces,
      ],
      maybeOpenChatId: Option.some('saved'),
    })
  }
  if (screen === 'recording') {
    return UiStruct.evolve(shell(base), {
      maybeOpenChatId: Option.some('ada'),
      recording: () =>
        Option.some({
          send: false,
          elapsed: 4.2,
          levels: Array.from({ length: 40 }, (_, index) => (index % 7) / 7),
        }),
    })
  }
  if (screen === 'huge') {
    const model = shell(base)
    return UiStruct.evolve(model, {
      maybeOpenChatId: Option.some('ada'),
      faces: model.faces.map(face =>
        face.id === 'ada'
          ? { ...face, lines: hugeLines(), older: 'Complete' as const }
          : face,
      ),
    })
  }
  if (screen === 'menu') {
    return UiStruct.evolve(shell(base), {
      menuOpen: true,
      moreOpen: true,
    })
  }
  if (screen === 'chat-menu') {
    return UiStruct.evolve(shell(base), {
      maybeOpenChatId: Option.some('ada'),
      headerMenuOpen: true,
      autoDeleteOpen: true,
    })
  }
  if (screen === 'chats') {
    return shell(base)
  }
  if (screen === 'empty') {
    return UiStruct.evolve(shell(base), {
      accounts: [{ id: 'preview', title: 'You', chats: [] }],
    })
  }
  return base
}

export const PreviewApp = AppDef.make({
  init: () => previewModel(readScreen()),
  update,
  view,
  subscriptions,
})
