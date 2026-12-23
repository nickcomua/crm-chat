import './main'
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { Webcam } from './cameraView'
import { type StoredFace, sizeLabel } from './chatFace'
import { SendAlbum } from './commands'
import { EmojiField } from './emojiField'
import type { Chat, Network } from './generated/core'
import { SwipeGestures } from './gestures'
import {
  App,
  Message,
  type Model,
  SendMedia,
  backMessage,
  initialModel,
} from './main'
import { LookAtOutgoing } from './outgoing'
import { RecordButton } from './recordButton'
import { type SendHow, plainHow } from './sendHow'
import { batchesOf } from './sendPreview'
import { DropPictures, OpenSendPreview, sendHeading } from './sendPreviewView'

const ann = { id: 'a:1', title: 'Ann', kind: 'Dialog' } satisfies Chat
const face: StoredFace = {
  id: 'a:1',
  time: '12:00',
  preview: 'hi',
  unread: 0,
  receipt: 'none',
  lines: [],
  history: 'Loaded',
}
const openOn = (network: Network): Model =>
  UiStruct.evolve(initialModel, {
    login: { _tag: 'Closed' },
    accounts: [{ id: 'a', title: 'Me', network, chats: [ann] }],
    selectedAccountId: 'a',
    connection: { a: 'Ready' },
    maybeOpenChatId: Option.some('a:1'),
    faces: [face],
    draft: 'holiday',
  })

const file = (name: string, type: string) => new File(['x'], name, { type })
const photo = file('a.jpg', 'image/jpeg')
const clip = file('b.mp4', 'video/mp4')
const notes = file('c.pdf', 'application/pdf')
const song = file('d.mp3', 'audio/mpeg')

const items = (files: ReadonlyArray<File>) =>
  files.map((picked, index) => ({
    key: index + 1,
    file: picked,
    kind: picked.type.startsWith('image/')
      ? ('picture' as const)
      : picked.type.startsWith('video/')
        ? ('video' as const)
        : ('file' as const),
    url: /^(image|video)/.test(picked.type) ? `blob:${picked.name}` : '',
  }))

test('photos and videos go as albums of ten where there are albums, in order', () => {
  const visual = (name: string) => name.startsWith('p')
  const photos = Array.from({ length: 12 }, (_, index) => `p${index}`)
  expect(
    batchesOf([...photos, 'doc', 'p12'], { albums: true, visual }),
  ).toEqual([
    { album: true, files: photos.slice(0, 10) },
    { album: true, files: photos.slice(10) },
    { album: false, files: ['doc'] },
    { album: false, files: ['p12'] },
  ])
  expect(batchesOf(['p1', 'p2'], { albums: false, visual })).toEqual([
    { album: false, files: ['p1'] },
    { album: false, files: ['p2'] },
  ])
})

test('the heading and sizes say what is sent', () => {
  expect(sendHeading([{ kind: 'picture' }])).toBe('Send a photo')
  expect(sendHeading([{ kind: 'music' }, { kind: 'music' }])).toBe(
    'Send 2 songs',
  )
  expect(sendHeading([{ kind: 'picture' }, { kind: 'video' }])).toBe(
    'Send 2 photos and videos',
  )
  expect(sendHeading([{ kind: 'picture' }, { kind: 'file' }])).toBe(
    'Send 2 files',
  )
  expect(sizeLabel(900)).toBe('900 B')
  expect(sizeLabel(3.4 * 1024 * 1024)).toBe('3.4 MB')
})

const argsOf = (
  s: { readonly pending: ReadonlyArray<unknown> },
  name: string,
) =>
  s.pending.flatMap(item => {
    const command: unknown = Reflect.get(Object(item), 'command')
    return Reflect.get(Object(command), 'name') === name
      ? [Object(Reflect.get(Object(command), 'args'))]
      : []
  })

test('a file the network does not take is refused when picked, and said', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    // X takes photos and videos only.
    s.given(openOn('x')).send(Message.ChoseAttachment({ files: [notes] }))
    expect(argsOf(s, 'OpenSendPreview')).toEqual([])
    expect(s.model.notice).toBe('X does not take such a file from here')
    s.send(Message.ChoseAttachment({ files: [photo, notes] }))
    expect(argsOf(s, 'OpenSendPreview')).toMatchObject([{ files: [photo] }])
    s.resolve(
      OpenSendPreview,
      Message.OpenedSendPreview({ chatId: 'a:1', items: items([photo]) }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('picked files wait for Send, with the composer text as their caption', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(openOn('telegram')).send(
      Message.ChoseAttachment({ files: [photo, clip, notes] }),
    )
    expect(argsOf(s, 'SendAlbum')).toEqual([])
    s.resolve(
      OpenSendPreview,
      Message.OpenedSendPreview({
        chatId: 'a:1',
        items: items([photo, clip, notes]),
      }),
    )
    expect(Option.getOrUndefined(s.model.sendPreview)?.caption).toBe('holiday')
    expect(backMessage(s.model)).toEqual(
      Option.some(Message.ClosedSendPreview()),
    )
    s.send(Message.UpdatedSendCaption({ value: 'by the sea ' })).send(
      Message.ClickedSendFiles(),
    )
    expect(argsOf(s, 'SendAlbum')).toMatchObject([
      { files: [photo, clip], caption: 'by the sea' },
    ])
    expect(argsOf(s, 'SendMedia')).toMatchObject([
      { kind: 'document', file: notes, caption: '' },
    ])
    expect(s.model.draft).toBe('')
    expect(s.model.sendPreview).toEqual(Option.none())
    const failed = Message.FailedSend({ id: 'a:1', text: '', error: 'test' })
    s.resolve(DropPictures, Message.CompletedQuietly())
      .resolve(SendAlbum, failed)
      .resolve(LookAtOutgoing, Message.SawOutgoing({ id: '' }))
      .resolve(LookAtOutgoing, Message.SawOutgoing({ id: '' }))
      .resolve(SendMedia, failed)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('photos picked to go as files, covered or with a timer are sent so', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const failed = Message.FailedSend({ id: 'a:1', text: '', error: 'test' })
    const pick = (how: Partial<SendHow>) =>
      s
        .send(
          Message.OpenedSendPreview({ chatId: 'a:1', items: items([photo]) }),
        )
        .send(Message.ChoseSendHow({ how: { ...plainHow, ...how } }))
        .send(Message.ClickedSendFiles())
    s.given(openOn('telegram'))
    pick({ asFile: true, covered: true, timer: 10 })
    const [asFile] = argsOf(s, 'SendMedia')
    expect(asFile).toMatchObject({ kind: 'document', file: photo })
    expect(asFile).not.toHaveProperty('covered')
    expect(asFile).not.toHaveProperty('timer')
    s.resolve(DropPictures, Message.CompletedQuietly()).resolve(
      SendMedia,
      failed,
    )
    pick({ covered: true, timer: 0 })
    expect(argsOf(s, 'SendMedia')).toMatchObject([
      { kind: 'photo', covered: true, timer: 0 },
    ])
    s.resolve(DropPictures, Message.CompletedQuietly())
      .resolve(LookAtOutgoing, Message.SawOutgoing({ id: '' }))
      .resolve(SendMedia, failed)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a picture is not offered as a file where it would be shown as one', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(openOn('discord'))
      .send(Message.OpenedSendPreview({ chatId: 'a:1', items: items([photo]) }))
      .send(Message.ChoseSendHow({ how: { ...plainHow, asFile: true } }))
      .send(Message.ClickedSendFiles())
    expect(argsOf(s, 'SendMedia')).toMatchObject([{ kind: 'photo' }])
    s.resolve(DropPictures, Message.CompletedQuietly())
      .resolve(LookAtOutgoing, Message.SawOutgoing({ id: '' }))
      .resolve(
        SendMedia,
        Message.FailedSend({ id: 'a:1', text: '', error: 'test' }),
      )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a network without albums gets the photos one by one, as one batch', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(openOn('linkedin'))
      .send(
        Message.OpenedSendPreview({
          chatId: 'a:1',
          items: items([photo, clip]),
        }),
      )
      .send(Message.ClickedSendFiles())
    const sent = argsOf(s, 'SendMedia')
    expect(sent).toMatchObject([
      { file: photo, caption: 'holiday' },
      { file: clip, caption: '' },
    ])
    expect(Reflect.get(sent[0] ?? {}, 'batch')).toBeDefined()
    expect(Reflect.get(sent[0] ?? {}, 'batch')).toBe(
      Reflect.get(sent[1] ?? {}, 'batch'),
    )
    const failed = Message.FailedSend({ id: 'a:1', text: '', error: 'test' })
    s.resolve(DropPictures, Message.CompletedQuietly())
      .resolve(SendMedia, failed)
      .resolve(SendMedia, failed)
      .resolve(LookAtOutgoing, Message.SawOutgoing({ id: '' }))
      .resolve(LookAtOutgoing, Message.SawOutgoing({ id: '' }))
  }).pipe(Effect.scoped, Effect.runSync)
})

test('Cancel sends nothing and keeps the caption in the composer', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(openOn('telegram'))
      .send(Message.OpenedSendPreview({ chatId: 'a:1', items: items([song]) }))
      .send(Message.UpdatedSendCaption({ value: 'listen' }))
      .send(Message.ClosedSendPreview())
    expect(s.model.sendPreview).toEqual(Option.none())
    expect(s.model.draft).toBe('listen')
    expect(argsOf(s, 'SendMedia')).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('files picked for a chat left since are not sent to the next one', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(openOn('telegram')).send(
      Message.OpenedSendPreview({ chatId: 'a:2', items: items([song]) }),
    )
    expect(s.model.sendPreview).toEqual(Option.none())
  }).pipe(Effect.scoped, Effect.runSync)
})

test('Camera shows the webcam; what it takes goes to the preview', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    const args = { front: false, shots: 0, recording: false }
    s.given(openOn('telegram'))
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(EmojiField({ text: 'holiday' }))
      .click(HtmlLocator.role('button', { name: 'Attach' }))
      .click(HtmlLocator.role('menuitem', { name: 'Camera' }))
      .mounted(Webcam(args), { kind: 'ready', cameras: 1, records: false })
      // No video where the page cannot record one, and no camera to switch to.
      .expect(HtmlLocator.role('button', { name: 'Record a video' }))
      .toBeAbsent()
      .expect(HtmlLocator.role('button', { name: 'Switch camera' }))
      .toBeAbsent()
      .click(HtmlLocator.role('button', { name: 'Take a photo' }))
      .mounted(Webcam({ ...args, shots: 1 }), { kind: 'took', file: photo })
      .resolve(
        OpenSendPreview,
        Message.OpenedSendPreview({ chatId: 'a:1', items: items([photo]) }),
      )
      .expect(HtmlLocator.role('dialog', { name: 'Send a photo' }))
      .toExist()
      .expect(HtmlLocator.role('dialog', { name: 'Camera' }))
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('in the Android app Camera offers the phone camera for a photo or a video', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(openOn('telegram'), { androidApp: true, draft: '' }),
    )
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .click(HtmlLocator.role('button', { name: 'Attach' }))
      .click(HtmlLocator.role('menuitem', { name: 'Camera' }))
      .expect(HtmlLocator.label('Take a photo'))
      .toExist()
      .expect(HtmlLocator.label('Record a video'))
      .toExist()
  }).pipe(Effect.scoped, Effect.runSync)
})
