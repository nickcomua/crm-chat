import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { expect, test, vi } from 'vitest'

import { type ChatLine, LiveEvent, type Media } from './chatFace'
import { SendAlbum } from './commands'
import {
  App,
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
    ).resolve(
      SendMedia,
      Message.FailedSend({ id: chat, text: '', error: 'No', sending: key }),
    )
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
const closedWith = (date: number) => {
  const stored = new Map<string, string>()
  vi.stubGlobal('localStorage', {
    getItem: (key: string) => stored.get(key) ?? null,
    setItem: (key: string, value: string) => stored.set(key, value),
  })
  vi.useFakeTimers()
  vi.setSystemTime(date * 1000)
  keepSend('sending-x', { accountId: 'me', chatId: chat, caption: 'look' }, [
    { file: clip, kind: 'video' },
  ])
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
