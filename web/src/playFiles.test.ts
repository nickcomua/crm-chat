import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { expect, test, vi } from 'vitest'

import type { ChatLine, Media } from './chatFace'
import { OpenContent } from './commands'
import { App, LoadFile, Message, type Model, initialModel } from './main'
import { viewerItems } from './mediaView'
import {
  AskForPieces,
  LookAtFile,
  makingOf,
  makingSubscriptions,
} from './playFiles'
import { adjacentTrack, trackOf } from './player'
import { LoadVideoSizes, StreamFile } from './videoSizes'

const file = (fileId: number, extra: Partial<Media> = {}): Media => ({
  kind: 'document',
  fileId,
  width: 0,
  height: 0,
  duration: 0,
  name: 'clip.mkv',
  mime: 'application/octet-stream',
  size: 1000,
  caption: '',
  secret: false,
  spoiler: false,
  ...extra,
})

const line = (id: string, media: Media): ChatLine => ({
  id,
  text: '',
  mine: false,
  time: '12:00',
  date: 1_700_000_000,
  media,
})

const withLines = (...lines: ReadonlyArray<ChatLine>): Model =>
  UiStruct.evolve(initialModel, {
    login: { _tag: 'Closed' },
    accounts: [
      {
        id: 'a',
        title: 'Me',
        network: 'telegram' as const,
        chats: [{ id: 'a:1', title: 'Ann', kind: 'Dialog' as const }],
      },
    ],
    selectedAccountId: 'a',
    connection: { a: 'Ready' as const },
    maybeOpenChatId: Option.some('a:1'),
    faces: [
      {
        id: 'a:1',
        time: '12:00',
        preview: 'hi',
        unread: 0,
        receipt: 'none' as const,
        lines,
        history: 'Loaded' as const,
      },
    ],
  })

const unknown = { name: 'recording', mime: 'application/octet-stream' }

test('a video sent as a file opens in the viewer with a type players know', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const model = withLines(line('1048576', file(5)))
    expect(viewerItems(model, 'a:1')[0]?.media).toMatchObject({
      kind: 'video',
      mime: 'video/x-matroska',
    })
    s.given(model).send(
      Message.ClickedViewMedia({ chatId: 'a:1', messageId: '1048576' }),
    )
    expect(Option.isSome(s.model.viewer)).toBe(true)
    s.resolve(
      StreamFile,
      Message.LoadedFile({ key: 'a/5', url: 'blob:x' }),
    ).resolve(
      LoadVideoSizes,
      Message.LoadedVideoSizes({ messageId: '1048576', sizes: [] }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('music sent as files plays on from one to the next', () => {
  const song = line('1048576', file(5, { name: 'a.flac' }))
  const next = line('2097152', file(6, { name: 'b.mp3', mime: 'audio/mpeg' }))
  const model = withLines(song, line('1572864', file(7)), next)
  const track = trackOf('a:1', song, file(5, { kind: 'audio' }))
  expect(adjacentTrack(model, track, 1)?.messageId).toBe('2097152')
})

const look = (kind: 'video' | 'audio' | '', mime: string) =>
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(withLines(line('1048576', file(5, unknown)))).send(
      Message.ClickedUnknownFile({
        chatId: 'a:1',
        messageId: '1048576',
        fileId: 5,
        mime: unknown.mime,
      }),
    )
    const key = s.model.playFiles.looking[0] ?? ''
    s.resolve(
      LookAtFile,
      Message.LookedAtFile({
        chatId: 'a:1',
        messageId: '1048576',
        fileId: 5,
        mime: unknown.mime,
        key,
        seen: { kind, mime },
      }),
    )
    expect(s.model.playFiles.looking).toEqual([])
    return { s, key }
  })

test('a file of no known type plays by its first bytes, with one press', () => {
  Effect.gen(function* () {
    const { s, key } = yield* look('video', 'video/mp4')
    expect(Option.getOrUndefined(s.model.viewer)?.messageId).toBe('1048576')
    s.resolve(StreamFile, Message.LoadedFile({ key, url: 'blob:x' })).resolve(
      LoadVideoSizes,
      Message.LoadedVideoSizes({ messageId: '1048576', sizes: [] }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
  Effect.gen(function* () {
    const { s, key } = yield* look('audio', 'audio/amr')
    // The network is told it was played, as of any sound.
    s.resolve(OpenContent, Message.CompletedQuietly())
    expect(Option.getOrUndefined(s.model.audio)?.track).toMatchObject({
      kind: 'audio',
      mime: 'audio/amr',
    })
    s.resolve(LoadFile, Message.LoadedFile({ key, url: 'blob:x' }))
  }).pipe(Effect.scoped, Effect.runSync)
})

test('one that does not play is fetched, as any file', () => {
  Effect.gen(function* () {
    const { s, key } = yield* look('', unknown.mime)
    expect(Option.isNone(s.model.viewer)).toBe(true)
    s.resolve(LoadFile, Message.LoadedFile({ key, url: 'blob:x' }))
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a video whose pieces do not come is fetched whole, once', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const stream = 'http://127.0.0.1:4000/secret/play/a%2F5%2Fvideo%2Fmp4'
    s.given(withLines(line('1048576', file(5)))).send(
      Message.ClickedViewMedia({ chatId: 'a:1', messageId: '1048576' }),
    )
    const key = Object.keys(s.model.files)[0] ?? ''
    s.resolve(StreamFile, Message.LoadedFile({ key, url: stream }))
      .resolve(
        LoadVideoSizes,
        Message.LoadedVideoSizes({ messageId: '1048576', sizes: [] }),
      )
      .send(Message.FailedToPlay({ fileId: 5, mime: 'video/mp4' }))
      .resolve(
        AskForPieces,
        Message.LostPieces({ fileId: 5, mime: 'video/mp4', key }),
      )
      .resolve(LoadFile, Message.LoadedFile({ key, url: 'blob:whole' }))
    expect(s.model.files[key]).toBe('blob:whole')
    s.send(Message.FailedToPlay({ fileId: 5, mime: 'video/mp4' }))
    expect(s.pending).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the Android app makes a video its web view cannot play, once', () => {
  vi.stubGlobal('CrmAndroid', { makePlayable: () => {}, stopMaking: () => {} })
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(withLines(line('1048576', file(5)))).send(
      Message.ClickedViewMedia({ chatId: 'a:1', messageId: '1048576' }),
    )
    const key = Object.keys(s.model.files)[0] ?? ''
    s.resolve(StreamFile, Message.LoadedFile({ key, url: 'blob:x' })).resolve(
      LoadVideoSizes,
      Message.LoadedVideoSizes({ messageId: '1048576', sizes: [] }),
    )
    const failed = Message.FailedToPlay({ fileId: 5, mime: 'video/x-msvideo' })
    s.send(failed).send(Message.ReportedMaking({ key, percent: 40 }))
    expect(makingOf(s.model, 5)).toBe(40)
    expect(makingSubscriptions(s.model)).toHaveLength(1)
    // Left, it is made no more, and what comes late changes nothing.
    s.send(Message.ClosedViewer())
    expect(makingSubscriptions(s.model)).toHaveLength(0)
    s.send(Message.MadePlayable({ fileId: 5, key, url: '' }))
    expect(s.model.files[key]).toBe('blob:x')
    // Asked for again, it is made again.
    s.send(failed).send(
      Message.MadePlayable({ fileId: 5, key, url: 'blob:made' }),
    )
    expect(s.model.files[key]).toBe('blob:made')
    // What was made does not play either: not made a second time.
    s.send(failed)
    expect(makingOf(s.model, 5)).toBeUndefined()
    // Pressed again later, it is tried again; one that could not be made too.
    s.send(failed).send(Message.MadePlayable({ fileId: 5, key, url: '' }))
    expect(makingOf(s.model, 5)).toBeUndefined()
    s.send(failed)
    expect(makingOf(s.model, 5)).toBe(0)
  }).pipe(Effect.scoped, Effect.runSync)
  vi.unstubAllGlobals()
})
