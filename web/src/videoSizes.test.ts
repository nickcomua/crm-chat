import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { emptyFace } from './chatFace'
// main.ts first: the page's modules import each other.
import { App, LoadFile, Message, type Model, initialModel } from './main'
import {
  FindVideoPlace,
  LoadVideoSizes,
  StreamFile,
  sizeName,
  sizesOf,
} from './videoSizes'

const video = {
  kind: 'video' as const,
  fileId: 20,
  mime: 'video/mp4',
  name: '',
  caption: '',
  width: 1920,
  height: 1080,
  duration: 60,
  size: 1000,
  secret: false,
  spoiler: false,
}

const model = (network: 'telegram' | 'instagram'): Model =>
  UiStruct.evolve(initialModel, {
    login: { _tag: 'Closed' },
    accounts: [
      {
        id: 'a',
        title: 'Me',
        network,
        chats: [{ id: 'a:1', title: 'Ann', kind: 'Dialog' as const }],
      },
    ],
    selectedAccountId: 'a',
    connection: { a: 'Ready' as const },
    maybeOpenChatId: Option.some('a:1'),
    faces: [
      {
        ...emptyFace,
        id: 'a:1',
        lines: [{ id: '7', text: '', mine: false, time: '', media: video }],
      },
    ],
  })

const size = (fileId: number, width: number, height: number) => ({
  fileId,
  width,
  height,
  size: 0,
  mime: 'video/mp4',
})

test('a video plays from its stream, and another size goes on from the same place', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(model('telegram'))
      .send(Message.ClickedViewMedia({ chatId: 'a:1', messageId: '7' }))
      .resolve(
        StreamFile,
        Message.LoadedFile({ key: 'a:20', url: 'http://127.0.0.1:1/s/play/x' }),
      )
      .resolve(
        LoadVideoSizes,
        Message.LoadedVideoSizes({
          messageId: '7',
          sizes: [size(20, 1920, 1080), size(21, 1280, 720)],
        }),
      )
      .send(Message.ChoseVideoSize({ fileId: 21 }))
      .resolve(
        FindVideoPlace,
        Message.FoundVideoPlace({ messageId: '7', fileId: 21, from: 12.5 }),
      )
    expect(
      s.pending.map(({ command }) => [
        command.name,
        Object(command.args).fileId,
      ]),
    ).toEqual([['StreamFile', 21]])
    expect(sizesOf(s.model, '7')).toMatchObject({ chosen: 21, from: 12.5 })
    s.resolve(
      StreamFile,
      Message.LoadedFile({ key: 'a:21', url: 'http://127.0.0.1:1/s/play/y' }),
    )
    // An answer for a video no longer shown changes nothing.
    s.send(Message.ClosedViewer()).send(
      Message.LoadedVideoSizes({ messageId: '7', sizes: [] }),
    )
    expect(sizesOf(s.model, '7')?.sizes).toHaveLength(2)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a network with no pieces of files downloads the video whole', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(model('instagram')).send(
      Message.ClickedViewMedia({ chatId: 'a:1', messageId: '7' }),
    )
    expect(s.pending.map(({ command }) => command.name)).toEqual(['LoadFile'])
    s.resolve(LoadFile, Message.FailedFile({ key: 'none' }))
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a size is named by its short side', () => {
  expect(sizeName(size(1, 1280, 720))).toBe('720p')
  expect(sizeName(size(1, 720, 1280))).toBe('720p')
})
