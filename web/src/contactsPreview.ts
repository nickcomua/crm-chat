/*
 * Fixture screens of Contacts, with made-up people (preview.html):
 * `?screen=contacts` the list and, wide, nobody chosen; `contacts-page`
 * somebody's page; `contacts-few` somebody with one chat; `contacts-matches`,
 * `contacts-form`, `contacts-connect`, `contacts-whose`, `contacts-delete`,
 * `contacts-none`; `contacts-profile` a chat's profile with their other
 * accounts; `contacts-many` ten thousand of them; `contacts-group` a group and
 * `contacts-chat` a chat, by the names and the photo the person chose.
 * `contacts-me` one's own card, with four accounts on one network; `-me-form`,
 * `-me-text` and `-me-card` its form and its two ways out. `contacts-four`
 * somebody with four accounts on one network; `-four-form`, `-four-connect`,
 * `-four-profile`, `-four-chats` and `-four-forward` where they are listed.
 */
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'

import { plainForward } from './across'
import type {
  Book,
  Joined,
  Kept,
  Member,
  SharedOfAll,
  Whom,
} from './addressBookState'
import { type ChatLine, type StoredFace, emptyFace, fileKey } from './chatFace'
import { draftOf } from './contactDraft'
import type { Model } from './main'
import type { Network } from './networks'

const NAMES = [
  'Ada Winter',
  'Adam Oakes',
  'Alma Reyes',
  'Anna Kovalenko',
  'Arlo Finch',
  'Bea Lindqvist',
  'Ben Okafor',
  'Bianca Rossi',
  'Carl Jensen',
  'Cleo Martin',
  'Dana Whitlock',
  'Dario Conti',
  'Edith Moreau',
  'Elias Berg',
  'Emma Stone-Hart',
  'Farah Aziz',
  'Felix Brandt',
  'Greta Holm',
  'Hana Sato',
  'Hugo Leclerc',
  'Ida Nyberg',
  'Ivo Marek',
  'Jonas Weber',
  'Júlia Santos',
  'Kai Tanaka',
  'Lena Fischer',
  'Leo Marchetti',
  'Mira Patel',
  'Marta Zielińska',
  'Noah Ellison',
  'Nora Dahl',
  'Olga Bondar',
  'Omar Haddad',
  'Paula Ortiz',
  'Quinn Harper',
  'Rosa Delgado',
  'Sam Achebe',
  'Sofia Lindgren',
  'Theo Papadakis',
  'Uma Krishnan',
  'Vera Novak',
  'Walt Emerson',
  'Yusuf Demir',
  'Zoe Laurent',
  'Іван Мельник',
  'Леся Гончар',
  'Тарас Шульга',
  '24/7 Taxi',
]
const NETWORKS: ReadonlyArray<Network> = [
  'telegram',
  'whatsapp',
  'discord',
  'signal',
]
const HUES = [212, 28, 154, 338, 262, 96, 186, 8]

/** A made-up picture: two colours and a head. */
const picture = (index: number): string => {
  const hue = HUES[index % HUES.length] ?? 0
  return `data:image/svg+xml,${encodeURIComponent(
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 96"><rect width="96" height="96" fill="hsl(${hue} 55% 72%)"/><circle cx="48" cy="38" r="17" fill="hsl(${hue} 40% 34%)"/><path d="M12 96c2-26 18-36 36-36s34 10 36 36z" fill="hsl(${hue} 48% 46%)"/></svg>`,
  )}`
}

const phoneOf = (index: number): string =>
  `+1 555 01${String(index % 100).padStart(2, '0')}`

/** Who has a chat on which networks. */
const isOn = (index: number, network: number): boolean =>
  network === 0 ? index % 3 !== 1 : index % (network + 3) === network

const handleOf = (name: string): string =>
  name
    .normalize('NFD')
    .replace(/[^A-Za-z]/gu, '')
    .toLowerCase()

const memberOf = (index: number, name: string, network: Network): Member => {
  const username = handleOf(name)
  return {
    network,
    account: network,
    chat: `${network}:${index}`,
    name,
    ...(username === '' || network === 'whatsapp' ? {} : { username }),
  }
}

const book = (names: ReadonlyArray<string>): Book => {
  const ada: Joined = {
    id: 'p1',
    name: 'Ada Winter',
    ownName: 'Ada Winter',
    members: [
      memberOf(0, 'Ada W', 'telegram'),
      { ...memberOf(400, 'Ada Winter', 'whatsapp'), by: 'phone' },
      memberOf(401, 'winterfox', 'discord'),
      memberOf(402, 'Ada', 'signal'),
    ],
    cards: ['c0'],
    emails: ['ada@example.com'],
    note: 'Met at the book fair. Likes ginger tea, birthday in March.',
  }
  const contacts = names.flatMap((name, index): ReadonlyArray<Kept> =>
    index % 4 === 0 || index % 3 === 1
      ? [
          {
            id: `c${index}`,
            name,
            phones: [phoneOf(index)],
            source: index % 8 === 0 ? 'phone' : 'file',
            ...(index % 8 === 0 ? { key: `k${index}` } : {}),
          },
        ]
      : [],
  )
  return {
    contacts,
    matching: [],
    matches: [],
    people: names.length < 5 ? [] : [ada],
    suggestions:
      names.length < 5
        ? []
        : [
            {
              key: 's1',
              reason: 'name',
              name: 'Ada Winter',
              members: [memberOf(403, 'Ada Winters', 'telegram')],
              cards: [],
              people: ['p1'],
            },
            {
              key: 's2',
              reason: 'phone',
              name: 'Farah Aziz',
              members: [memberOf(15, 'Farah Aziz', 'telegram')],
              cards: ['c16'],
              people: [],
            },
          ],
  }
}

const face = (id: string, index: number): StoredFace => ({
  ...emptyFace,
  id,
  preview: 'See you there',
  time: '10:20',
  date: 1_790_000_000 - index * 3_600,
  // As Telegram's keys: the date, above 32 bits.
  order: String(BigInt(1_790_000_000 - index * 3_600) << 32n),
  ...(index % 3 === 0 ? { photo: index } : {}),
})

/** What two chats of Ada have together, and the groups. */
const sharedOfAda = (tab: SharedOfAll['tab']): SharedOfAll => {
  const line = (id: number, more: Partial<ChatLine>): ChatLine => ({
    id: String(id),
    text: '',
    mine: false,
    time: '10:20',
    date: 1_790_000_000 - id * 7_200,
    ...more,
  })
  const media = (id: number, kind: 'photo' | 'video' | 'document') => ({
    kind,
    fileId: 500 + id,
    width: 800,
    height: 800,
    duration: kind === 'video' ? 34 : 0,
    name: kind === 'document' ? `Reading list ${id}.pdf` : '',
    mime: kind === 'document' ? 'application/pdf' : 'image/jpeg',
    size: 184_000 + id * 9_000,
    caption: '',
    secret: false,
    spoiler: false,
  })
  const lines = (from: number, count: number): ReadonlyArray<ChatLine> =>
    Array.from({ length: count }, (_, at) => {
      const id = from + at * 2
      return tab === 'media'
        ? line(id, { media: media(id, 'photo') })
        : tab === 'files'
          ? line(id, { media: media(id, 'document') })
          : line(id, {
              text: `https://example.com/books/${id}`,
              entities: [
                {
                  offset: 0,
                  length: `https://example.com/books/${id}`.length,
                  type: 'url',
                },
              ],
            })
    })
  return {
    tab,
    chats: {
      'telegram:0': { lines: lines(1, 6), next: 'more', status: 'Loaded' },
      'signal:402': { lines: lines(2, 5), status: 'Loaded' },
    },
    groups: {
      'telegram:0': [
        { id: 'telegram:900', title: 'Book fair', kind: 'Group', members: 24 },
        { id: 'telegram:901', title: 'Tea on Sunday', kind: 'Group' },
      ],
      'discord:401': [
        { id: 'discord:902', title: 'Winter reads', kind: 'Group', members: 7 },
      ],
    },
    allGroups: false,
  }
}

const GROUP = 'telegram:900'

/** What a group says of Ada, whom the network calls "Ada W". */
const groupLines: ReadonlyArray<ChatLine> = [
  {
    id: '20',
    mine: false,
    text: 'Who brings the cups on Sunday?',
    time: '10:02',
    date: 1_790_000_000,
    sender: { id: 'user:3', name: 'Anna Kovalenko' },
  },
  {
    id: '21',
    mine: false,
    text: 'I do, as I said',
    time: '10:04',
    date: 1_790_000_120,
    sender: { id: 'user:3', name: 'Anna Kovalenko' },
    // Not loaded: only its id says whose it is.
    reply: {
      messageId: '4',
      sender: 'Ada W',
      senderId: 'user:0',
      text: 'Somebody please bring cups',
    },
  },
  {
    id: '22',
    mine: false,
    text: 'Then I bring ginger tea',
    time: '10:05',
    date: 1_790_000_180,
    sender: { id: 'user:0', name: 'Ada W' },
  },
]

/** The chats with the group open, and somebody's voice message playing. */
const chatsOf = (model: Model, chatId: string): Model =>
  UiStruct.evolve(model, {
    accounts: accounts =>
      accounts.map(account =>
        account.id === 'telegram'
          ? {
              ...account,
              chats: [
                { id: GROUP, title: 'Tea on Sunday', kind: 'Group' as const },
                ...account.chats,
              ],
            }
          : account,
      ),
    faces: faces => [
      {
        ...emptyFace,
        id: GROUP,
        time: '10:05',
        date: 1_990_000_000,
        preview: 'Then I bring ginger tea',
        by: 'Ada W',
        byId: 'user:0',
        pinned: true,
        lines: groupLines,
        history: 'Loaded' as const,
      },
      ...faces.map(one =>
        /:(?:0|400|401|402)$/u.test(one.id)
          ? { ...one, date: 1_980_000_000, history: 'Loaded' as const }
          : one,
      ),
    ],
    maybeOpenChatId: () => Option.some(chatId),
    addressBook: kept => ({
      ...kept,
      open: false,
      book: {
        ...kept.book,
        people: kept.book.people.map(person =>
          person.id === 'p1'
            ? { ...person, photo: 'signal/signal/c:signal:402' }
            : person,
        ),
      },
    }),
    audio: () =>
      Option.some({
        track: {
          chatId: GROUP,
          messageId: '19',
          fileId: 1,
          mime: 'audio/ogg',
          duration: 14,
          kind: 'voice' as const,
          title: 'Ada W',
          senderId: 'user:0',
        },
        playing: false,
        time: 5,
        duration: 14,
        seekAt: 0,
        seekNonce: 0,
      }),
  })

// Four accounts on one network, one's own and somebody else's

const OWN = [
  ['olha', '+1 555 0140', 'Olha'],
  ['olha_reads_and_travels_far', '+1 555 0141', 'Olha Travels'],
  ['', '+1 555 0142', 'Olha'],
  ['', '', 'Olha Work'],
] as const

const THEIRS = [
  ['bohdan', 'Bohdan'],
  ['bohdan_photography_studio_kyiv', 'Bohdan Photo'],
  ['', 'Bohdan'],
  ['', 'Bohdan'],
] as const

const theirs = (): ReadonlyArray<Member> => [
  ...THEIRS.map(([username, name], index): Member => ({
    network: 'telegram',
    account: 'telegram',
    chat: `telegram:${700 + index}`,
    user: `user:${700 + index}`,
    name,
    ...(username === '' ? {} : { username }),
    ...(index === 2 ? { phones: ['+1 555 0172'] } : {}),
  })),
  {
    network: 'telegram',
    account: 'telegram1',
    chat: 'telegram1:700',
    user: 'user:700',
    name: 'Bohdan',
    username: 'bohdan',
  },
  {
    network: 'whatsapp',
    account: 'whatsapp',
    chat: 'whatsapp:704',
    name: 'Bohdan',
  },
]

const FOUR: Whom = { person: 'p4' }

const fourOf = (screen: string): Partial<Model['addressBook']> => {
  const me: Whom = { person: 'me' }
  switch (screen) {
    case 'contacts-me':
    case 'contacts-me-form':
      return { open: true, shown: Option.some(me) }
    case 'contacts-me-text':
    case 'contacts-me-card':
      return {
        open: true,
        shown: Option.some(me),
        giving: Option.some({
          as: screen === 'contacts-me-text' ? 'Text' : 'Card',
          off: [],
        }),
      }
    case 'contacts-four':
    case 'contacts-four-form':
      return { open: true, shown: Option.some(FOUR) }
    case 'contacts-four-connect':
      return {
        open: true,
        shown: Option.some(FOUR),
        connecting: Option.some({
          who: FOUR,
          to: 'account',
          query: 'bohdan',
          network: '',
        }),
      }
    default:
      return { open: false }
  }
}

const isFour = (screen: string): boolean =>
  /^contacts-(?:me|four)(?:-|$)/u.test(screen)

/** The same people, with four accounts of one's own and of Bohdan's. */
const four = (screen: string, model: Model): Model => {
  const chats = (account: string) =>
    [
      ...theirs(),
      { chat: 'telegram:705', name: 'Bohdan B', account: 'telegram' },
    ]
      .filter(member => member.account === account)
      .map(({ chat, name }) => ({
        id: chat ?? '',
        title: name,
        kind: 'Dialog' as const,
      }))
  const accounts: Model['accounts'] = [
    ...OWN.map(([username, number, title], index) => {
      const id = index === 0 ? 'telegram' : `telegram${index}`
      return {
        id,
        title,
        network: 'telegram' as const,
        user: String(900 + index),
        reach: {
          username,
          numbers: number === '' ? [] : [number],
          address: '',
        },
        chats: [
          ...chats(id),
          ...(model.accounts.find(one => one.id === id)?.chats ?? []),
        ],
      }
    }),
    ...model.accounts
      .filter(({ network }) => network !== 'telegram')
      .map(account => ({
        ...account,
        title: 'Olha',
        reach: {
          username: account.network === 'signal' ? 'olha.42' : '',
          numbers: account.network === 'discord' ? [] : ['+1 555 0140'],
          address: '',
        },
        chats: [...chats(account.id), ...account.chats],
      })),
  ]
  const members = theirs()
  return UiStruct.evolve(model, {
    accounts: () => accounts,
    faces: faces => [
      ...members.map(({ chat }, index) => ({
        ...face(chat ?? '', index + 2),
        date: 1_990_000_000 - index * 60,
        order: String(BigInt(1_990_000_000 - index * 60) << 32n),
        history: 'Loaded' as const,
      })),
      ...faces,
    ],
    files: files => ({
      ...files,
      ...Object.fromEntries(
        accounts.flatMap(({ id }, at) =>
          Array.from(
            { length: 8 },
            (_, index) => [fileKey(id, index), picture(index + at)] as const,
          ),
        ),
      ),
    }),
    addressBook: kept => ({
      ...kept,
      book: {
        ...kept.book,
        me: {
          id: 'me',
          name: '',
          ownName: 'Olha Kovalenko',
          members: [],
          emails: ['olha@example.com'],
          note: 'The work number is for the shop.',
        },
        people: [
          ...kept.book.people,
          { id: 'p4', name: 'Bohdan', ownName: 'Bohdan', members, note: '' },
        ],
      },
      ...fourOf(screen),
    }),
    ...(screen === 'contacts-four-forward'
      ? {
          forward: () =>
            Option.some({
              fromChatId: 'telegram:700',
              messageIds: ['1'],
              query: 'bohdan',
              picked: [],
              how: plainForward,
            }),
        }
      : {}),
    ...(screen === 'contacts-four-profile'
      ? {
          maybeOpenChatId: () => Option.some('telegram:700'),
          profile: () =>
            Option.some({
              chatId: 'telegram:700',
              tab: 'media' as const,
              counts: {},
              items: [],
              topics: [],
              status: 'Loaded' as const,
            }),
        }
      : {}),
  })
}

const shown = (screen: string): Partial<Model['addressBook']> => {
  const ada: Whom = { person: 'p1' }
  switch (screen) {
    case 'contacts-page':
      return { open: true, shown: Option.some(ada) }
    case 'contacts-media':
      return {
        open: true,
        shown: Option.some(ada),
        shared: sharedOfAda('media'),
      }
    case 'contacts-files':
      return {
        open: true,
        shown: Option.some(ada),
        shared: sharedOfAda('files'),
      }
    case 'contacts-links':
      return {
        open: true,
        shown: Option.some(ada),
        shared: sharedOfAda('links'),
      }
    case 'contacts-export':
      return { exporting: true }
    case 'contacts-few':
      return {
        open: true,
        shown: Option.some({
          member: memberOf(2, 'Alma Reyes', 'telegram'),
        }),
      }
    case 'contacts-delete':
      return { open: true, shown: Option.some(ada), deleting: true }
    case 'contacts-matches':
      return { open: true, matches: true }
    case 'contacts-connect':
      return {
        open: true,
        shown: Option.some(ada),
        connecting: Option.some({
          who: ada,
          to: 'account',
          query: '',
          network: '',
        }),
      }
    case 'contacts-whose':
      return {
        connecting: Option.some({
          who: { member: memberOf(2, 'Alma Reyes', 'telegram') },
          to: 'contact',
          query: '',
          network: '',
        }),
      }
    case 'contacts-profile':
      return {}
    default:
      return { open: true }
  }
}

export const contactsPreview = (
  screen: string,
  model: Model,
): Model | undefined => {
  if (screen !== 'contacts' && !screen.startsWith('contacts-')) {
    return undefined
  }
  const names =
    screen === 'contacts-none'
      ? []
      : screen === 'contacts-many'
        ? Array.from({ length: 10_000 }, (_, index) => {
            const [first = ''] = (NAMES[index % NAMES.length] ?? '').split(' ')
            const last = (NAMES[(index * 7) % NAMES.length] ?? '').split(' ')[1]
            return `${first} ${last ?? ''} ${index}`
          })
        : NAMES
  const extra: ReadonlyArray<readonly [number, string, number]> =
    names.length === 0
      ? []
      : [
          [400, 'Ada Winter', 1],
          [401, 'winterfox', 2],
          [402, 'Ada', 3],
          [403, 'Ada Winters', 0],
        ]
  const accounts = NETWORKS.map((network, at) => ({
    id: network,
    title: 'You',
    network,
    chats: [
      ...names.flatMap((name, index) =>
        isOn(index, at)
          ? [
              {
                id: `${network}:${index}`,
                title: index === 0 ? 'Ada W' : name,
                kind: 'Dialog' as const,
              },
            ]
          : [],
      ),
      ...extra
        .filter(([, , of]) => of === at)
        .map(([index, title]) => ({
          id: `${network}:${index}`,
          title,
          kind: 'Dialog' as const,
        })),
    ],
  }))
  const faces = accounts.flatMap(({ chats }) =>
    chats.map(({ id }) => face(id, Number(id.split(':')[1]))),
  )
  const next = UiStruct.evolve(model, {
    accounts: () => accounts,
    selectedAccountId: () => 'telegram',
    connection: () =>
      Object.fromEntries(NETWORKS.map(network => [network, 'Ready' as const])),
    faces: () => faces,
    files: files => ({
      ...files,
      ...Object.fromEntries(
        ['telegram', 'signal'].flatMap(account =>
          Array.from(
            { length: 14 },
            (_, id) =>
              [fileKey(account, 500 + id), picture(id * 3 + 1)] as const,
          ),
        ),
      ),
      ...Object.fromEntries(
        faces.flatMap(({ id, photo }) =>
          photo === undefined
            ? []
            : [
                [
                  fileKey(id.split(':')[0] ?? '', photo),
                  picture(photo),
                ] as const,
              ],
        ),
      ),
    }),
    addressBook: kept => ({
      ...kept,
      loaded: true,
      book: book(names),
      ...shown(screen),
    }),
    ...(screen === 'contacts-profile'
      ? {
          maybeOpenChatId: () => Option.some('telegram:0'),
          profile: () =>
            Option.some({
              chatId: 'telegram:0',
              tab: 'media' as const,
              counts: {},
              items: [],
              topics: [],
              status: 'Loaded' as const,
            }),
        }
      : {}),
  })
  if (screen === 'contacts-group' || screen === 'contacts-chat') {
    return chatsOf(next, screen === 'contacts-group' ? GROUP : 'telegram:0')
  }
  if (isFour(screen)) {
    const all = four(screen, next)
    const who: Whom | undefined =
      screen === 'contacts-me-form'
        ? { person: 'me' }
        : screen === 'contacts-four-form'
          ? FOUR
          : undefined
    return who === undefined
      ? all
      : UiStruct.evolve(all, {
          addressBook: kept => ({
            ...kept,
            draft: Option.some(draftOf(all, who, undefined)),
          }),
        })
  }
  return screen === 'contacts-form'
    ? UiStruct.evolve(next, {
        addressBook: kept => ({
          ...kept,
          shown: Option.some({ person: 'p1' }),
          draft: Option.some(draftOf(next, { person: 'p1' }, undefined)),
        }),
      })
    : next
}
