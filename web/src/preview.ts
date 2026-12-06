import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'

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
