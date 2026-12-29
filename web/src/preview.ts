import * as Option from 'effect/Option'
import * as Redacted from 'effect/Redacted'
import { UiStruct } from 'effect/ui'

import { type ChatLine, type Media, type StoredFace, fileKey } from './chatFace'
import { contactsPreview } from './contactsPreview'
import { fixtureChats, fixtureFaces } from './fixture'
import { Login } from './login'
import { lookOf } from './look'
import {
  AppDef,
  type Model,
  initialModel,
  subscriptions,
  update,
  view,
} from './main'
import { stylesPreview } from './stylesPreview'
import { topicsPreview } from './topicsPreview'

const previewQrImage =
  'data:image/svg+xml,' +
  encodeURIComponent(
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" shape-rendering="crispEdges"><rect width="100" height="100" fill="white"/><rect x="8" y="8" width="28" height="28" fill="#212121"/><rect x="14" y="14" width="16" height="16" fill="white"/><rect x="18" y="18" width="8" height="8" fill="#212121"/><rect x="64" y="8" width="28" height="28" fill="#212121"/><rect x="70" y="14" width="16" height="16" fill="white"/><rect x="74" y="18" width="8" height="8" fill="#212121"/><rect x="8" y="64" width="28" height="28" fill="#212121"/><rect x="14" y="70" width="16" height="16" fill="white"/><rect x="18" y="74" width="8" height="8" fill="#212121"/><rect x="44" y="44" width="6" height="6" fill="#212121"/><rect x="54" y="44" width="6" height="6" fill="#212121"/><rect x="44" y="54" width="6" height="6" fill="#212121"/><rect x="64" y="64" width="6" height="6" fill="#212121"/><rect x="76" y="52" width="6" height="6" fill="#212121"/><rect x="52" y="76" width="6" height="6" fill="#212121"/><rect x="84" y="84" width="6" height="6" fill="#212121"/></svg>',
  )

const previewAccount = {
  id: 'preview',
  title: 'You',
  network: 'telegram' as const,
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
    `<svg xmlns="http://www.w3.org/2000/svg" width="320" height="240" viewBox="0 0 320 240"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="${from}"/><stop offset="1" stop-color="${to}"/></linearGradient></defs><rect width="320" height="240" fill="url(#g)"/><circle cx="240" cy="70" r="34" fill="#fff" opacity="0.5"/><text x="20" y="220" font-family="sans-serif" font-size="28" fill="#fff">${label}</text></svg>`,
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
  const base = UiStruct.evolve(initialModel, {
    // `&theme=night` previews the night theme.
    theme: () => (readParam('theme') === 'night' ? 'Night' : 'Day'),
    // `&style=gallery` a style (looks.ts), `&colour=`, `&wallpaper=` and
    // `&text=` what goes with it, `&language=uk` the words.
    settings: settings => ({
      ...settings,
      look: {
        ...lookOf(settings),
        colour: readParam('colour') ?? '',
        wallpaper: readParam('wallpaper') ?? '',
        text: Number(readParam('text') ?? 16),
        style: readParam('style') ?? '',
      },
      language: readParam('language') === 'uk' ? ('uk' as const) : undefined,
    }),
    fixturePreview: true,
  })
  if (screen === 'code') {
    return UiStruct.evolve(base, {
      login: Login.Code({ id: 'preview' }),
    })
  }
  if (screen === 'email') {
    return UiStruct.evolve(base, {
      login: Login.Email({ id: 'preview' }),
    })
  }
  if (screen === 'email-code') {
    return UiStruct.evolve(base, {
      login: Login.EmailCode({ id: 'preview', address: 'a***@example.com' }),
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
  // Google Messages' login: Google's window, waiting for the phone, and the
  // emoji to pick on it.
  const googleMessages: Readonly<Record<string, string | undefined>> = {
    'google-messages': undefined,
    'google-messages-waiting': '',
    'google-messages-emoji': '🦊',
  }
  if (Object.hasOwn(googleMessages, screen)) {
    const emoji = googleMessages[screen]
    return UiStruct.evolve(base, {
      inApp: true,
      networks: ['telegram', 'googlemessages'] as const,
      login: Login.Network({
        network: 'googlemessages',
        id: 'preview',
        ...(emoji === undefined ? {} : { emoji }),
      }),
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
  // `?screen=polls`: a poll to vote in, one voted, a quiz answered wrong
  // and a closed one; `?screen=scheduled`: a chat's scheduled messages.
  if (screen === 'polls' || screen === 'scheduled') {
    const model = shell(base)
    const now = Math.floor(Date.now() / 1000)
    const option = (
      id: number,
      text: string,
      voters = 0,
      percent = 0,
      chosen = false,
    ) => ({ id, text, voters, percent, chosen })
    const poll = (
      id: string,
      mine: boolean,
      shown: NonNullable<ChatLine['poll']>,
    ): ChatLine => ({
      id,
      text: shown.question,
      mine,
      time: '12:00',
      date: now - 120,
      poll: shown,
    })
    const polls: ReadonlyArray<ChatLine> = [
      poll('1048576', false, {
        id: '1',
        question: 'Where do we meet on Friday?',
        options: [option(0, 'The quay'), option(1, 'The old mill')],
        total: 3,
        anonymous: true,
        multiple: false,
        quiz: false,
        closed: false,
      }),
      poll('2097152', true, {
        id: '2',
        question: 'Which builds should we keep?',
        options: [
          option(0, 'Nightly', 5, 63, true),
          option(1, 'Weekly', 2, 25),
          option(2, 'Release only', 1, 12),
        ],
        total: 8,
        anonymous: false,
        multiple: false,
        quiz: false,
        closed: false,
        revocable: true,
      }),
      poll('3145728', false, {
        id: '3',
        question: 'Which planet is closest to the Sun?',
        options: [option(0, 'Mercury', 4, 67), option(1, 'Venus', 2, 33, true)],
        total: 6,
        anonymous: true,
        multiple: false,
        quiz: true,
        correct: [0],
        explanation: 'Mercury orbits at about 0.39 AU.',
        closed: false,
      }),
      poll('4194304', true, {
        id: '4',
        question: 'Lunch on Monday?',
        options: [option(0, 'Pizza', 4, 80), option(1, 'Soup', 1, 20)],
        total: 5,
        anonymous: true,
        multiple: true,
        quiz: false,
        closed: true,
      }),
    ]
    const at = (id: string, text: string, hours: number): ChatLine => ({
      id,
      text,
      mine: true,
      time: '',
      scheduled: { _tag: 'At', date: now + hours * 3600 },
    })
    return UiStruct.evolve(model, {
      maybeOpenChatId: Option.some('ada'),
      faces: model.faces.map(face =>
        face.id !== 'ada'
          ? face
          : screen === 'polls'
            ? { ...face, lines: polls }
            : { ...face, scheduled: true },
      ),
      schedule: current =>
        screen === 'polls'
          ? current
          : {
              ...current,
              list: Option.some({
                chatId: 'ada',
                status: 'Loaded' as const,
                lines: [
                  at('16777220', 'Happy birthday!', 20),
                  at('33554436', 'The report is attached.', 50),
                  {
                    ...at('50331652', 'Call me when you are back.', 0),
                    scheduled: { _tag: 'WhenOnline' as const },
                  },
                ],
              }),
            },
    })
  }
  // `?screen=places`: a location, a place, a live one of the other side's, one
  // shared from here, an ended one and contacts; `location-picker` and
  // `contact-picker`: what the attach menu's entries open; `place-map`: a
  // card's map (the preview's policy lets no tiles in).
  if (
    screen === 'places' ||
    screen === 'location-picker' ||
    screen === 'contact-picker' ||
    screen === 'place-map'
  ) {
    const model = shell(base)
    const now = Math.floor(Date.now() / 1000)
    const accountId = model.selectedAccountId
    const sent = (
      id: string,
      mine: boolean,
      held: Pick<ChatLine, 'location' | 'contacts'>,
    ): ChatLine => ({
      id,
      text: '',
      mine,
      time: '12:00',
      date: now - 120,
      ...held,
    })
    const live = (left: number, stopped = false) => ({
      until: now + left,
      updated: now - 130,
      ...(stopped ? { stopped } : {}),
    })
    const contacts = [
      { name: 'Grace Hopper', phones: ['+1 555 0107'] },
      { name: 'Alan Turing', phones: ['+1 555 0108', '+1 555 0109'] },
      { name: '', phones: ['+1 555 0110'] },
    ]
    const point = { latitude: 10.25, longitude: 20.5 }
    const lines: ReadonlyArray<ChatLine> = [
      sent('1048576', false, { location: point }),
      sent('2097152', true, {
        location: { ...point, title: 'Old well', address: '3 Sand Road' },
      }),
      sent('3145728', false, { location: { ...point, live: live(1500) } }),
      sent('4194304', false, { location: { ...point, live: live(900, true) } }),
      sent('5242880', false, { contacts: contacts.slice(0, 2) }),
      sent('6291456', true, { contacts: contacts.slice(2) }),
      sent('7340032', true, { location: { ...point, live: live(840) } }),
    ]
    return UiStruct.evolve(model, {
      maybeOpenChatId: Option.some('ada'),
      faces: model.faces.map(face =>
        face.id === 'ada' ? { ...face, lines } : face,
      ),
      places: places => ({
        ...places,
        now,
        shares:
          screen === 'places'
            ? {
                [accountId]: [
                  { chatId: 'ada', messageId: '7340032', until: now + 840 },
                ],
              }
            : {},
        viewing:
          screen === 'place-map'
            ? Option.some({ chatId: 'ada', messageId: '2097152' })
            : Option.none(),
        picker:
          screen === 'location-picker'
            ? Option.some({
                chatId: 'ada',
                point: Option.some(point),
                here: Option.none(),
                flights: 0,
                locating: false,
                title: '',
                choosing: true,
                error: '',
              })
            : Option.none(),
        contacts:
          screen === 'contact-picker'
            ? Option.some({
                chatId: 'ada',
                contacts: Option.some(contacts),
                query: '',
                chosen: Option.none(),
                error: '',
              })
            : Option.none(),
      }),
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
          kind: 'Voice' as const,
          send: false,
          elapsed: 4.2,
          levels: Array.from({ length: 40 }, (_, index) => (index % 7) / 7),
          held: false,
          cancelling: false,
          front: true,
          cameras: 0,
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
  // "Remind me" and "Snooze": `?screen=remind`, `?screen=snooze`.
  if (screen === 'remind' || screen === 'snooze') {
    const model = shell(base)
    return UiStruct.evolve(model, {
      maybeOpenChatId: Option.some('ada'),
      later: later => ({
        ...later,
        picker: Option.some({
          kind: screen === 'remind' ? ('Remind' as const) : ('Snooze' as const),
          chatId: 'ada',
          date: '2026-12-21',
          time: '16:00',
          error: '',
        }),
      }),
    })
  }
  // Links nobody marked, as every network but Telegram sends them.
  if (screen === 'links') {
    return UiStruct.evolve(shell(base), {
      maybeOpenChatId: Option.some('ada'),
      faces: faces =>
        faces.map(face =>
          face.id === 'ada'
            ? {
                ...face,
                lines: [
                  {
                    id: 'l1',
                    text: 'Look: https://example.com/a/very/long/path?with=a&query=string and instagram.com/p/abc',
                    mine: false,
                    time: '12:00',
                    date: 1_766_300_000,
                  },
                  {
                    id: 'l2',
                    text: 'Mine: www.example.com, or write to me@example.com',
                    mine: true,
                    time: '12:00',
                    date: 1_766_300_000,
                  },
                ],
              }
            : face,
        ),
    })
  }
  if (screen === 'menu') {
    return UiStruct.evolve(shell(base), {
      menuOpen: true,
    })
  }
  if (screen === 'chat-menu') {
    return UiStruct.evolve(shell(base), {
      maybeOpenChatId: Option.some('ada'),
      headerMenuOpen: true,
      autoDeleteOpen: true,
    })
  }
  // The composer's attach menu (attachMenu.ts).
  if (screen === 'attach') {
    return UiStruct.evolve(shell(base), {
      maybeOpenChatId: Option.some('ada'),
      attachMenu: () => Option.some('ada'),
    })
  }
  if (screen === 'chats') {
    return shell(base)
  }
  // `?screen=networks`: the fixture chats on six accounts, one per network,
  // so every row carries its network's mark and the tabs list the networks;
  // `networks-whatsapp` with WhatsApp's tab chosen.
  if (screen === 'networks' || screen === 'networks-whatsapp') {
    const networks = ['telegram', 'whatsapp', 'instagram', 'discord'] as const
    const accounts = [
      ...networks.map((network, index) => ({
        id: network,
        title: 'You',
        network,
        chats: fixtureChats.filter((_, at) => at % 6 === index),
      })),
      {
        id: 'messenger',
        title: 'You',
        network: 'messenger' as const,
        chats: fixtureChats.filter((_, at) => at % 6 === 4),
      },
      {
        id: 'tiktok',
        title: 'You',
        network: 'tiktok' as const,
        chats: fixtureChats.filter((_, at) => at % 6 === 5),
      },
    ]
    return UiStruct.evolve(shell(base), {
      accounts: () => accounts,
      selectedAccountId: () => 'telegram',
      folder: () => (screen === 'networks' ? 'All' : 'n:whatsapp'),
    })
  }
  // `?screen=unread-rows`: what is unread and counted, counted in part and
  // not at all, marked by hand, one server in two accounts, and rows whose
  // words are not known.
  if (screen === 'unread-rows') {
    const row = (id: string, more: Partial<StoredFace>): StoredFace => ({
      id,
      time: '12:04',
      preview: 'See you there',
      by: 'Ann',
      unread: 1,
      unreadAtLeast: true,
      receipt: 'none',
      lines: [],
      order: '1',
      ...more,
    })
    const server = { forum: true, thread: 't2', threadName: 'general' }
    const untold = {
      preview: '',
      by: undefined,
      unread: 0,
      unreadAtLeast: false,
    }
    const group = (id: string, title: string) => ({
      id,
      title,
      kind: 'Group' as const,
    })
    return UiStruct.evolve(shell(base), {
      accounts: () => [
        {
          id: 'one',
          title: 'Ann',
          handle: '@ann',
          network: 'discord' as const,
          chats: [
            group('one:1', 'Club'),
            group('one:2', 'Garden'),
            group('one:3', 'Trip'),
            group('one:4', 'Neighbours'),
            group('one:5', 'Workshop'),
            group('one:6', 'Library'),
            group('one:7', 'Cinema'),
          ],
        },
        {
          id: 'two',
          title: 'Ann at work',
          handle: '@ann.works',
          network: 'discord' as const,
          chats: [group('two:1', 'Club')],
        },
      ],
      selectedAccountId: () => 'one',
      maybeOpenChatId: () => Option.none(),
      faces: () => [
        row('one:1', { ...server, order: '5' }),
        row('two:1', { ...server, muted: true, order: '4' }),
        row('one:2', { ...server, unread: 35, mentions: 2, order: '3' }),
        row('one:3', { unread: 4, unreadAtLeast: false, order: '2' }),
        row('one:4', {
          unread: 0,
          unreadAtLeast: false,
          markedUnread: true,
        }),
        row('one:5', { ...server, ...untold }),
        row('one:6', {
          ...server,
          ...untold,
          unread: 1,
          unreadAtLeast: true,
        }),
        row('one:7', untold),
      ],
    })
  }
  // `?screen=add-account`: Add account's network list; `network-login` is
  // WhatsApp's login view. `&app=1` as in the desktop and Android apps.
  if (screen === 'add-account' || screen === 'network-login') {
    return UiStruct.evolve(shell(base), {
      inApp: () => readParam('app') === '1',
      login: () =>
        screen === 'add-account'
          ? Login.Choosing()
          : Login.Network({ network: 'whatsapp' }),
    })
  }
  if (screen === 'empty') {
    return UiStruct.evolve(shell(base), {
      accounts: [
        { id: 'preview', title: 'You', network: 'telegram', chats: [] },
      ],
    })
  }
  // `?screen=backup`: an encrypted Messenger chat that begins where this
  // device's messages do; `backup-code`, `backup-pin` and
  // `backup-unfinished` with the dialog.
  if (screen.startsWith('backup')) {
    const model = shell(base)
    const ada = model.faces.find(face => face.id === 'ada')
    const id = 'messenger:e:7'
    return UiStruct.evolve(model, {
      accounts: () => [
        {
          id: 'messenger',
          title: 'You',
          network: 'messenger' as const,
          chats: [{ id, title: 'Ada', kind: 'Dialog' as const }],
        },
      ],
      selectedAccountId: () => 'messenger',
      maybeOpenChatId: Option.some(id),
      faces: () =>
        ada === undefined
          ? []
          : [
              {
                ...ada,
                id,
                history: 'Loaded' as const,
                older: 'Complete' as const,
              },
            ],
      backups: () => ({
        messenger:
          screen === 'backup-unfinished'
            ? ('unfinished' as const)
            : ('missing' as const),
      }),
      backupDialog: () =>
        screen === 'backup'
          ? Option.none()
          : Option.some({
              accountId: 'messenger',
              chatId: id,
              method:
                screen === 'backup-pin' ? ('pin' as const) : ('code' as const),
              secret: Redacted.make(''),
              shown: false,
              busy: 'No' as const,
              check:
                screen === 'backup-pin'
                  ? Option.some({ pin: true, attempts: 8, refusal: null })
                  : Option.none(),
              error: '',
            }),
    })
  }
  // `?screen=topics`, `topic` and `comments` (topicsPreview.ts); `talk`,
  // `stories`, `settings`, `message-menu` and `dialog` (stylesPreview.ts).
  return (
    topicsPreview(screen, shell(base)) ??
    stylesPreview(screen, shell(base)) ??
    contactsPreview(screen, shell(base)) ??
    base
  )
}

export const PreviewApp = AppDef.make({
  init: () => previewModel(readScreen()),
  update,
  view,
  subscriptions,
})
