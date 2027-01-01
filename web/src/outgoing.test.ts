import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { expect, test, vi } from 'vitest'

import { type ChatLine, LiveEvent, type Media } from './chatFace'
import { LogOut, SendAlbum } from './commands'
import {
  App,
  LoadFile,
  MarkRead,
  Message,
  type Model,
  SendMedia,
  initialModel,
} from './main'
import type { Network } from './networks'
import {
  ForgetOutgoing,
  LookAtOutgoing,
  isOutgoing,
  restored,
  withOutgoing,
} from './outgoing'
import { forget, keepSend } from './outgoingKept'
import { LoadAgain, LookAtBroken } from './pictures'
import { LoadSpeech } from './speechUpdates'
import type * as Telegram from './telegram'
import { rowsOf } from './threadView'

const { removeConnection } = vi.hoisted(() => ({
  removeConnection: vi.fn(async (_id: string) => undefined),
}))
vi.mock('./telegram', async importOriginal => ({
  ...(await importOriginal<typeof Telegram>()),
  removeConnection,
}))

// A file on its way shows at once, on every network, and never twice
// (outgoing.ts).

const quiet = Message.CompletedQuietly()
const chat = 'me:1'
const clip = new File(['clip'], 'clip.mp4', { type: 'video/mp4' })
const paper = new File(['paper'], 'paper.pdf', { type: 'application/pdf' })
const seen = { width: 640, height: 360, duration: 9 }

const on = (network: Network): Model =>
  UiStruct.evolve(initialModel, {
    login: { _tag: 'Closed' },
    accounts: [
      {
        id: 'me',
        network,
        title: 'Me',
        chats: [{ id: chat, title: 'Ann', kind: 'Dialog' as const }],
      },
    ],
    selectedAccountId: 'me',
    maybeOpenChatId: Option.some(chat),
    faces: [
      {
        id: chat,
        time: '',
        preview: '',
        unread: 0,
        receipt: 'none' as const,
        lines: [],
        history: 'Loaded' as const,
      },
    ],
  })

const mediaOf = (kind: Media['kind'], fileId: number): Media => ({
  kind,
  fileId,
  width: 640,
  height: 360,
  duration: 9,
  name: '',
  mime: '',
  size: 4,
  caption: '',
  secret: false,
  spoiler: false,
})

const theirs = (
  id: string,
  kind: Media['kind'] = 'video',
  more: Partial<ChatLine> = {},
): ChatLine => ({
  id,
  date: 1_700_000_000,
  time: '10:00',
  mine: true,
  text: '',
  media: mediaOf(kind, 7),
  ...more,
})

const shown = (model: Model): ReadonlyArray<ChatLine> => {
  const face = model.faces.find(known => known.id === chat)
  return face === undefined ? [] : withOutgoing(model, chat, face)
}

const news = (...events: ReadonlyArray<LiveEvent>) =>
  Message.ReceivedLive({ accountId: 'me', events })

const recorded = Message.RecordedVideo({
  file: clip,
  duration: 9,
  side: 240,
  still: new Blob(['still']),
})

/** What the send on its way is called. */
const keyOf = (model: Model): string => model.outgoing[0]?.key ?? ''

const made = Story.make(App, {})

const story = (run: (s: Effect.Success<typeof made>) => void) =>
  Effect.gen(function* () {
    run(yield* made)
  }).pipe(Effect.scoped, Effect.runSync)

const picked = (files: ReadonlyArray<File>) =>
  Message.OpenedSendPreview({
    chatId: chat,
    items: files.map((file, key) => ({
      key,
      file,
      kind: 'file' as const,
      url: '',
    })),
  })

const networks: ReadonlyArray<Network> = [
  'telegram',
  'whatsapp',
  'discord',
  'instagram',
  'messenger',
  'slack',
]

test.each(networks)('%s: a file shows before the network has it', network => {
  story(s => {
    s.given(on(network))
      .send(picked([clip]))
      .send(Message.ClickedSendFiles())
    s.keepPending(SendMedia).keepPending(LookAtOutgoing)
    const [line, ...others] = shown(s.model)
    expect(others).toEqual([])
    expect(line).toMatchObject({
      mine: true,
      sending: true,
      media: { kind: 'video', name: 'clip.mp4', size: 4 },
    })
    // Its size and still, once the page has read them.
    s.resolve(
      LookAtOutgoing,
      Message.SawOutgoing({ id: line?.id ?? '', size: seen, still: 'blob:s' }),
    )
    const media = shown(s.model)[0]?.media
    expect(media).toMatchObject(seen)
    expect(s.model.files[`me:${String(media?.thumbFileId)}`]).toBe('blob:s')
    // The network's message takes its place.
    s.resolve(
      SendMedia,
      Message.SentMessage({
        id: chat,
        line: theirs('m1'),
        sending: keyOf(s.model),
      }),
    )
    expect(shown(s.model).map(item => item.id)).toEqual(['m1'])
    expect(s.model.outgoing).toEqual([])
  })
})

/** The keys of the thread's rows, as they are drawn. */
const rowsShown = (model: Model) =>
  rowsOf(shown(model), model.messageRows).map(row => row.key)

test('a message keeps its row as its id changes, so its video plays on', () => {
  story(s => {
    s.given(on('telegram')).send(recorded).keepPending(SendMedia)
    const before = rowsShown(s.model)
    // The client's own id, then the network's.
    s.resolve(
      SendMedia,
      Message.SentMessage({
        id: chat,
        line: { ...theirs('tmp'), sending: true },
        sending: keyOf(s.model),
      }),
    )
    expect(rowsShown(s.model)).toEqual(before)
    s.send(
      news(LiveEvent.Sent({ chatId: chat, oldId: 'tmp', line: theirs('m1') })),
    )
    expect(shown(s.model).map(line => line.id)).toEqual(['m1'])
    expect(rowsShown(s.model)).toEqual(before)
  })
})

test('a message that came as news first keeps the row too, and no two share one', () => {
  story(s => {
    s.given(on('discord')).send(recorded).keepPending(SendMedia)
    const before = rowsShown(s.model)
    const key = keyOf(s.model)
    s.send(news(LiveEvent.NewLine({ chatId: chat, line: theirs('m1') })))
    expect(rowsShown(s.model)).toEqual(before)
    // It was another device's: ours is the next one.
    s.resolve(
      SendMedia,
      Message.SentMessage({ id: chat, line: theirs('m2'), sending: key }),
    )
    const rows = rowsShown(s.model)
    expect(rows).toHaveLength(2)
    expect(new Set(rows).size).toBe(2)
  })
})

test('news of the message before the answer hides ours: never both', () => {
  story(s => {
    s.given(on('discord')).send(recorded).keepPending(SendMedia)
    const key = keyOf(s.model)
    s.send(news(LiveEvent.NewLine({ chatId: chat, line: theirs('m1') })))
    expect(shown(s.model).map(line => line.id)).toEqual(['m1'])
    s.resolve(
      SendMedia,
      Message.SentMessage({ id: chat, line: theirs('m1'), sending: key }),
    )
    expect(shown(s.model).map(line => line.id)).toEqual(['m1'])
    expect(s.model.outgoing).toEqual([])
  })
})

test("another device's message in the meantime hides ours no longer than the answer", () => {
  story(s => {
    s.given(on('telegram')).send(recorded).keepPending(SendMedia)
    const key = keyOf(s.model)
    s.send(news(LiveEvent.NewLine({ chatId: chat, line: theirs('other') })))
    s.resolve(
      SendMedia,
      Message.SentMessage({ id: chat, line: theirs('m1'), sending: key }),
    )
    expect(shown(s.model).map(line => line.id)).toEqual(['other', 'm1'])
  })
})

test("someone else's file, or other words, hides nothing", () => {
  story(s => {
    s.given(on('discord')).send(recorded).keepPending(SendMedia)
    s.send(
      news(
        LiveEvent.NewLine({
          chatId: chat,
          line: theirs('b1', 'video', { mine: false }),
        }),
        LiveEvent.NewLine({
          chatId: chat,
          line: theirs('m0', 'video', { text: 'an old one' }),
        }),
      ),
    )
    s.resolve(MarkRead, quiet)
    expect(shown(s.model)).toHaveLength(3)
    s.resolve(
      SendMedia,
      Message.FailedSend({ id: chat, text: '', error: 'No' }),
    )
  })
})

test('a client that uploads before there is a message moves its ring', () => {
  story(s => {
    s.given(on('whatsapp')).send(recorded).keepPending(SendMedia)
    const key = keyOf(s.model)
    s.send(
      news(
        LiveEvent.Progress({
          fileId: 55,
          done: 10,
          total: 100,
          upload: true,
          complete: false,
        }),
      ),
    )
    expect(shown(s.model)[0]?.media?.fileId).toBe(55)
    expect(s.model.transfers['me:55']).toMatchObject({ done: 10, total: 100 })
    const media = mediaOf('videoNote', 55)
    s.resolve(
      SendMedia,
      Message.SentMessage({
        id: chat,
        line: theirs('3EB0', 'videoNote', { media }),
        sending: key,
      }),
    )
    s.resolve(LoadSpeech, Message.AskedNothingMore())
    expect(shown(s.model).map(line => line.id)).toEqual(['3EB0'])
  })
})

test('a file that fails says so, keeps its words, and goes again', () => {
  story(s => {
    s.given(on('messenger'))
      .send(Message.UpdatedDraft({ value: 'the paper' }))
      .send(picked([paper]))
      .send(Message.ClickedSendFiles())
      .keepPending(SendMedia)
    const key = keyOf(s.model)
    const no = Message.FailedSend({
      id: chat,
      text: 'the paper',
      error: 'The connection was lost',
      sending: key,
    })
    s.resolve(SendMedia, no)
    const [line] = shown(s.model)
    expect(line).toMatchObject({
      text: 'the paper',
      failed: { error: 'The connection was lost', retry: true },
    })
    expect(line?.sending).toBeUndefined()
    // The words are with the message, not in the field as well.
    expect(s.model.draft).toBe('')
    const messageId = line?.id ?? ''
    s.send(Message.ClickedRetrySend({ chatId: chat, messageId }))
    expect(shown(s.model)).toHaveLength(1)
    expect(shown(s.model)[0]).toMatchObject({ sending: true })
    expect(shown(s.model)[0]?.failed).toBeUndefined()
    expect(
      s.pending
        .filter(item => item.command.name === 'SendMedia')
        .map(item => Object(item.command.args)),
    ).toMatchObject([{ file: paper, caption: 'the paper', sending: key }])
    s.resolve(SendMedia, no)
    s.send(Message.ClickedDeleteFailed({ chatId: chat, messageId })).resolve(
      ForgetOutgoing,
      quiet,
    )
    expect(shown(s.model)).toEqual([])
    expect(s.pending).toEqual([])
  })
})

test('a refusal the network told as a message of its own shows once', () => {
  story(s => {
    s.given(on('instagram')).send(recorded).keepPending(SendMedia)
    const key = keyOf(s.model)
    s.send(
      news(
        LiveEvent.NewLine({
          chatId: chat,
          line: theirs('local-1', 'videoNote', {
            failed: { error: 'No', retry: true },
          }),
        }),
      ),
    )
      .resolve(
        SendMedia,
        Message.FailedSend({ id: chat, text: '', error: 'No', sending: key }),
      )
      .resolve(LoadSpeech, Message.AskedNothingMore())
    expect(shown(s.model).map(line => line.id)).toEqual(['local-1'])
  })
})

test('an album shows together, and each photo gives way to its own', () => {
  const photo = new File(['a'], 'a.jpg', { type: 'image/jpeg' })
  const other = new File(['b'], 'b.jpg', { type: 'image/jpeg' })
  story(s => {
    s.given(on('telegram'))
      .send(picked([photo, other]))
      .send(Message.ClickedSendFiles())
      .keepPending(SendAlbum)
    const lines = shown(s.model)
    expect(lines).toHaveLength(2)
    expect(new Set(lines.map(line => line.album)).size).toBe(1)
    for (const line of lines) {
      // A photo is its own picture, there at once.
      expect(s.model.files[`me:${String(line.media?.fileId)}`]).toMatch(
        /^blob:/,
      )
      s.resolve(
        LookAtOutgoing,
        Message.SawOutgoing({ id: line.id ?? '', size: seen }),
      )
    }
    s.resolve(
      SendAlbum,
      Message.SentAlbum({
        id: chat,
        lines: [theirs('1', 'photo'), theirs('2', 'photo')],
        sending: keyOf(s.model),
      }),
    )
    expect(shown(s.model).map(line => line.id)).toEqual(['1', '2'])
  })
})

test('a chat read again meanwhile keeps the file on its way', () => {
  story(s => {
    s.given(on('whatsapp')).send(recorded).keepPending(SendMedia)
    s.send(
      Message.LoadedHistory({
        id: chat,
        lines: [theirs('b1', 'document', { mine: false })],
      }),
    ).resolve(MarkRead, quiet)
    const ids = shown(s.model).map(line => line.id ?? '')
    expect(ids).toHaveLength(2)
    expect(ids[0]).toBe('b1')
    expect(isOutgoing(ids[1] ?? '')).toBe(true)
    // The client kept the message, and the chat was read before the answer.
    s.send(
      Message.LoadedHistory({
        id: chat,
        lines: [
          theirs('b1', 'document', { mine: false }),
          theirs('local-1', 'videoNote', { sending: true }),
        ],
      }),
    ).resolve(MarkRead, quiet)
    expect(shown(s.model).map(line => line.id)).toEqual(['b1', 'local-1'])
    s.resolve(
      SendMedia,
      Message.SentMessage({
        id: chat,
        line: theirs('local-1', 'videoNote', { sending: true }),
        sending: keyOf(s.model),
      }),
    )
    expect(shown(s.model).map(line => line.id)).toEqual(['b1', 'local-1'])
  })
})

/** A device's storage, and what it kept when the app closed. */
const closedWith = (
  date: number,
  sends: ReadonlyArray<{
    readonly file: File
    readonly kind: Media['kind']
    readonly alone?: boolean
  }> = [{ file: clip, kind: 'video' }],
) => {
  const stored = new Map<string, string>()
  vi.stubGlobal('localStorage', {
    getItem: (key: string) => stored.get(key) ?? null,
    setItem: (key: string, value: string) => stored.set(key, value),
  })
  vi.useFakeTimers()
  vi.setSystemTime(date * 1000)
  for (const [index, { file, kind, alone }] of sends.entries()) {
    keepSend(
      index === 0 ? 'sending-x' : `sending-x${index}`,
      { accountId: 'me', chatId: chat, caption: 'look', alone },
      [{ file, kind }],
    )
  }
  vi.useRealTimers()
  return stored
}

test('a file the app closed on is marked failed at the next start, until removed', () => {
  closedWith(1_700_000_000)
  try {
    const outgoing = restored()
    story(s => {
      s.given({ ...on('whatsapp'), outgoing })
      const [line, ...others] = shown(s.model)
      expect(others).toEqual([])
      expect(line).toMatchObject({
        text: 'look',
        media: { kind: 'video', name: 'clip.mp4' },
        // Its bytes are gone: it cannot go again from here.
        failed: { retry: false },
      })
      expect(line?.sending).toBeUndefined()
      // An older message with the same words is another one.
      s.send(
        Message.LoadedHistory({
          id: chat,
          lines: [
            theirs('old', 'video', { text: 'look', date: 1_600_000_000 }),
          ],
        }),
      )
      expect(shown(s.model)).toHaveLength(2)
      s.send(
        Message.ClickedDeleteFailed({
          chatId: chat,
          messageId: line?.id ?? '',
        }),
      ).resolve(ForgetOutgoing, quiet)
      expect(shown(s.model).map(item => item.id)).toEqual(['old'])
    })
    forget(['sending-x'])
    expect(restored()).toEqual([])
  } finally {
    vi.unstubAllGlobals()
  }
})

const picture = new File(['picture'], 'IMG_1.jpg', { type: 'image/jpeg' })
const other = new File(['other one'], 'IMG_2.jpg', { type: 'image/jpeg' })

/** A message with the file's words, and what the network says of its file. */
const sentAs = (
  id: string,
  kind: Media['kind'],
  media: Partial<Media>,
  more: Partial<ChatLine> = {},
) =>
  theirs(id, kind, {
    text: 'look',
    date: 1_700_000_030,
    media: { ...mediaOf(kind, 7), ...media },
    ...more,
  })

/** How many are still marked "Not sent" once the chat's messages are read. */
const marked = (...lines: ReadonlyArray<ChatLine>): number => {
  const outgoing = restored()
  let left = -1
  story(s => {
    s.given({ ...on('whatsapp'), outgoing }).send(
      Message.LoadedHistory({ id: chat, lines }),
    )
    left = s.model.outgoing.length
    // The chat's own work is not what this is about.
    const running = new Set(s.pending.map(({ command }) => command.name))
    if (running.has('ForgetOutgoing')) {
      s.resolve(ForgetOutgoing, quiet)
    }
    if (running.has('MarkRead')) {
      s.resolve(MarkRead, quiet)
    }
    if (running.has('LoadFile')) {
      s.resolve(LoadFile, Message.LoadedFile({ key: 'me:7', url: 'blob:x' }))
    }
  })
  return left
}

test('only the very message takes the mark off a file the app closed on', () => {
  const since = 1_700_000_000
  const alone = true
  try {
    closedWith(since, [{ file: paper, kind: 'document', alone }])
    const same = { name: 'paper.pdf', size: paper.size }
    expect(marked(sentAs('1', 'document', same))).toBe(0)
    expect(marked(sentAs('1', 'document', { ...same, name: '' }))).toBe(0)
    // A file goes as it is: another size is another version of it.
    expect(marked(sentAs('1', 'document', { ...same, size: 9 }))).toBe(1)
    expect(marked(sentAs('1', 'document', { ...same, size: 0 }))).toBe(1)
    expect(marked(sentAs('1', 'document', { ...same, name: 'b.pdf' }))).toBe(1)
    expect(marked(sentAs('1', 'audio', same))).toBe(1)
    expect(marked(sentAs('1', 'document', same, { mine: false }))).toBe(1)
    expect(marked(sentAs('1', 'document', same, { text: 'Look' }))).toBe(1)
    expect(marked(sentAs('1', 'document', same, { date: since - 1 }))).toBe(1)

    // A photo the network made anew: by its time alone, and not for long.
    closedWith(since, [{ file: picture, kind: 'photo', alone }])
    const anew = { size: 99 }
    expect(marked(sentAs('1', 'photo', anew))).toBe(0)
    expect(marked(sentAs('1', 'photo', { ...anew, name: 'IMG_2.jpg' }))).toBe(1)
    expect(marked(sentAs('1', 'photo', anew, { date: since + 121 }))).toBe(1)
    // Its own size tells it at any time.
    expect(
      marked(
        sentAs('1', 'photo', { size: picture.size }, { date: since + 999 }),
      ),
    ).toBe(0)
  } finally {
    vi.unstubAllGlobals()
  }
})

test('a photo sent after the start is not the one the app closed on', () => {
  const since = 1_700_000_000
  closedWith(since, [{ file: picture, kind: 'photo', alone: true }])
  vi.useFakeTimers()
  try {
    // The app was open again after ten seconds.
    vi.setSystemTime((since + 10) * 1000)
    expect(marked(sentAs('1', 'photo', { size: 99 }))).toBe(1)
  } finally {
    vi.useRealTimers()
    vi.unstubAllGlobals()
  }
})

test('of files that were on their way together, none is taken for another', () => {
  const since = 1_700_000_000
  try {
    // One got out before the app closed; its own mark is gone since.
    closedWith(since, [
      { file: picture, kind: 'photo', alone: true },
      { file: other, kind: 'photo', alone: true },
    ])
    forget(['sending-x1'])
    expect(marked(sentAs('1', 'photo', { size: 99 }))).toBe(1)
    // The same file twice, and one message: which went is unknown.
    closedWith(since, [
      { file: clip, kind: 'video' },
      { file: clip, kind: 'video' },
    ])
    expect(marked(sentAs('1', 'video', {}))).toBe(2)
    expect(marked(sentAs('1', 'video', {}), sentAs('2', 'video', {}))).toBe(0)
  } finally {
    vi.unstubAllGlobals()
  }
})

test('of an album, every file must have come', () => {
  closedWith(1_700_000_000, [])
  try {
    keepSend('sending-a', { accountId: 'me', chatId: chat, caption: '' }, [
      { file: clip, kind: 'video' },
      { file: picture, kind: 'photo' },
    ])
    const date = Math.floor(Date.now() / 1000) + 5
    const first = sentAs('1', 'video', {}, { text: '', date })
    const second = sentAs(
      '2',
      'photo',
      { size: picture.size },
      { text: '', date },
    )
    expect(marked(first)).toBe(1)
    expect(marked(first, second)).toBe(0)
  } finally {
    vi.unstubAllGlobals()
  }
})

test('what is kept of a send is its words and names, never what is in it', () => {
  const stored = closedWith(1_700_000_000, [
    { file: picture, kind: 'photo', alone: true },
  ])
  try {
    expect([...stored.keys()]).toEqual(['crm-chat.outgoing'])
    expect(JSON.parse(stored.get('crm-chat.outgoing') ?? '')).toEqual([
      {
        key: 'sending-x',
        accountId: 'me',
        chatId: chat,
        caption: 'look',
        date: 1_700_000_000,
        files: [
          { kind: 'photo', name: 'IMG_1.jpg', mime: 'image/jpeg', size: 7 },
        ],
        alone: true,
      },
    ])
  } finally {
    vi.unstubAllGlobals()
  }
})

test('nothing on its way stays of an account that is logged out', async () => {
  closedWith(1_700_000_000)
  try {
    keepSend('sending-y', { accountId: 'you', chatId: 'you:1', caption: '' }, [
      { file: paper, kind: 'document' },
    ])
    const outgoing = restored()
    story(s => {
      const model = on('whatsapp')
      const accounts = [
        ...model.accounts,
        { id: 'you', network: 'signal' as const, title: 'You', chats: [] },
      ]
      s.given({ ...model, accounts, outgoing }).send(
        Message.LoggedOut({ accountId: 'me' }),
      )
      expect(s.model.outgoing.map(item => item.key)).toEqual(['sending-y'])
    })
    await Effect.runPromise(LogOut.make({ accountId: 'me' }).effect)
    expect(removeConnection).toHaveBeenCalledWith('me')
    expect(restored().map(item => item.key)).toEqual(['sending-y'])
  } finally {
    vi.unstubAllGlobals()
  }
})

test('a file that went out as the app closed does not come back twice', () => {
  closedWith(1_700_000_000)
  try {
    const outgoing = restored()
    story(s => {
      s.given({ ...on('whatsapp'), outgoing })
        .send(
          Message.LoadedHistory({
            id: chat,
            lines: [
              theirs('3EB0', 'video', { text: 'look', date: 1_700_000_030 }),
            ],
          }),
        )
        .resolve(ForgetOutgoing, quiet)
      expect(shown(s.model).map(item => item.id)).toEqual(['3EB0'])
    })
  } finally {
    vi.unstubAllGlobals()
  }
})

// A video whose address changes starts anew, so an address in use stays.
test('a sent video keeps the address it plays from', () => {
  const sent = (id: string, localUrl?: string) =>
    Message.SentMessage({ id: chat, line: theirs(id), localUrl })
  story(s => {
    s.given(on('telegram')).send(sent('m1', 'blob:picked'))
    expect(s.model.files['me:7']).toBe('blob:picked')
    // The network's own copy of it, and the same file sent once more.
    s.send(Message.LoadedFile({ key: 'me:7', url: 'http://media/7' }))
    s.send(sent('m2', 'blob:again'))
    expect(s.model.files['me:7']).toBe('blob:picked')
  })
  // One that could not be loaded takes the next address.
  story(s => {
    s.given({ ...on('telegram'), files: { 'me:7': 'failed' } })
    s.send(Message.LoadedFile({ key: 'me:7', url: 'http://media/7' }))
    expect(s.model.files['me:7']).toBe('http://media/7')
  })
})

// Telegram answers a GIF file with an MP4, which the page plays as a video.
test.each([
  ['image/gif', 'blob:picked'],
  ['video/mp4', ''],
])('a sent GIF kept as %s shows %j first', (mime, shows) => {
  const line = theirs('m1', 'animation', {
    media: { ...mediaOf('animation', 7), mime },
  })
  story(s => {
    s.given(on('telegram')).send(
      Message.SentMessage({ id: chat, line, localUrl: 'blob:picked' }),
    )
    expect(s.model.files['me:7']).toBe(shows)
    if (shows === '') {
      s.resolve(LoadFile, Message.LoadedFile({ key: 'me:7', url: 'served:7' }))
      expect(s.model.files['me:7']).toBe('served:7')
    }
  })
})

test("one chat's sent message hides no message of another with its number", () => {
  story(s => {
    s.given(on('googlemessages')).send(
      news(LiveEvent.Sent({ chatId: 'me:2', oldId: '1', line: theirs('9') })),
    )
    s.send(
      news(
        LiveEvent.NewLine({
          chatId: chat,
          line: { ...theirs('1'), mine: false },
        }),
      ),
    )
    s.resolve(MarkRead, quiet)
    expect(shown(s.model).map(line => line.id)).toEqual(['1'])
  })
})

test("a photo sent shows its copy, and the network's own once that is gone", () => {
  story(s => {
    s.given(on('whatsapp'))
      .send(picked([picture]))
      .send(Message.ClickedSendFiles())
      .keepPending(SendMedia)
    const line = shown(s.model)[0]
    const own = `me:${String(line?.media?.fileId)}`
    const was = s.model.files[own] ?? ''
    expect(was).toMatch(/^blob:/)
    s.resolve(
      SendMedia,
      Message.SentMessage({
        id: chat,
        line: theirs('m1', 'photo'),
        localUrl: was,
        sending: keyOf(s.model),
      }),
    )
    const network = `me:${String(shown(s.model)[0]?.media?.fileId)}`
    expect(s.model.files[network]).toBe(was)
    // The small copy is ready only now: it takes the picked file's place.
    s.resolve(
      LookAtOutgoing,
      Message.SawOutgoing({
        id: line?.id ?? '',
        picture: { was, now: 'blob:copy' },
      }),
    )
    expect(s.model.files[network]).toBe('blob:copy')
    // The web view cannot draw it: the network's file is fetched.
    s.send(Message.BrokenPicture({ url: 'blob:copy' }))
    expect(s.model.files[own]).toBe('failed')
    expect(s.model.files[network]).toBe('')
    s.resolve(
      LookAtBroken,
      Message.FailedFile({
        key: network,
        mime: 'image/jpeg',
        why: 'not readable',
        at: 1,
      }),
    ).resolve(LoadAgain, Message.LoadedFile({ key: network, url: 'blob:new' }))
    expect(s.model.files[network]).toBe('blob:new')
  })
})
