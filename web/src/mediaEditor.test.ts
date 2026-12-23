import './main'
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import {
  App,
  Message,
  type Model,
  SendMedia,
  backMessage,
  initialModel,
} from './main'
import type { MediaEditor } from './mediaEditor'
import {
  MakeEditedMedia,
  OpenMediaEditor,
  ratioOf,
  textAt,
  videoEdited,
} from './mediaEditorView'
import { LookAtOutgoing } from './outgoing'
import { untouched } from './pictureEdit'
import { type SendHow, plainHow } from './sendHow'
import { DropPictures } from './sendPreviewView'

const photo = new File(['x'], 'a.jpg', { type: 'image/jpeg' })
const item = {
  key: 1,
  file: photo,
  kind: 'picture' as const,
  url: 'blob:a',
}
const what = {
  kind: 'picture' as const,
  width: 400,
  height: 200,
  edit: untouched,
  past: [],
  tool: 'crop' as const,
  shape: 'Free',
  colour: '#ff3b30',
  thickness: 3,
  text: '',
}
const editor: MediaEditor = {
  key: 1,
  file: photo,
  url: 'blob:editor',
  what,
  working: false,
  error: '',
}
const previewing: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [
    {
      id: 'a',
      title: 'Me',
      network: 'telegram',
      chats: [{ id: 'a:1', title: 'Ann', kind: 'Dialog' }],
    },
  ],
  selectedAccountId: 'a',
  connection: { a: 'Ready' },
  maybeOpenChatId: Option.some('a:1'),
  sendPreview: Option.some({
    chatId: 'a:1',
    items: [item],
    caption: '',
    how: plainHow,
  }),
})
const editing: Model = UiStruct.evolve(previewing, {
  mediaEditor: Option.some(editor),
})

const pictureIn = (model: Model) => {
  const open = Option.getOrThrow(model.mediaEditor).what
  if (open.kind !== 'picture') {
    throw new Error('not a photo')
  }
  return open
}

test('the edited photo takes the picked one’s place, which is kept to edit again', () => {
  const made = new File(['y'], 'a.jpg', { type: 'image/jpeg' })
  const edit = { ...untouched, turns: 1 }
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(previewing)
      .send(Message.ClickedEditItem({ key: 1 }))
      .resolve(OpenMediaEditor, Message.OpenedMediaEditor({ editor }))
      .send(Message.ClickedTurnPicture())
      .send(Message.ClickedDoneEditing())
      .resolve(
        MakeEditedMedia,
        Message.MadeEditedMedia({
          key: 1,
          file: made,
          url: 'blob:made',
          picture: edit,
        }),
      )
      .resolve(DropPictures, Message.CompletedQuietly())
      .resolve(DropPictures, Message.CompletedQuietly())
    const { mediaEditor, sendPreview } = s.model
    expect(Option.isNone(mediaEditor)).toBe(true)
    const [sent] = Option.getOrThrow(sendPreview).items
    expect(sent?.file).toBe(made)
    expect(sent?.original).toBe(photo)
    expect(sent?.picture).toEqual(edit)
    expect(sent?.url).toBe('blob:made')
    s.send(Message.ClickedEditItem({ key: 1 }))
    expect(s.pending.map(({ command }) => command)).toMatchObject([
      {
        name: 'OpenMediaEditor',
        args: {
          key: 1,
          file: photo,
          video: false,
          picture: edit,
        },
      },
    ])
    s.resolve(
      OpenMediaEditor,
      Message.FailedMediaEditor({ error: 'This cannot be edited here' }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('an edited photo sent as a file, or covered, is the edited one', () => {
  const made = new File(['y'], 'a.jpg', { type: 'image/jpeg' })
  const sentWith = (how: Partial<SendHow>) =>
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.given(previewing)
        // Chosen before the edit: the choice stays, the file is the new one.
        .send(Message.ChoseSendHow({ how: { ...plainHow, ...how } }))
        .send(Message.ClickedEditItem({ key: 1 }))
        .resolve(OpenMediaEditor, Message.OpenedMediaEditor({ editor }))
        .send(Message.ClickedTurnPicture())
        .send(Message.ClickedDoneEditing())
        .resolve(
          MakeEditedMedia,
          Message.MadeEditedMedia({
            key: 1,
            file: made,
            url: 'blob:made',
            picture: { ...untouched, turns: 1 },
          }),
        )
        .resolve(DropPictures, Message.CompletedQuietly())
        .resolve(DropPictures, Message.CompletedQuietly())
        .send(Message.ClickedSendFiles())
      const sent = s.pending
        .map(({ command }) => command)
        .find(command => command.name === 'SendMedia')?.args
      s.resolve(DropPictures, Message.CompletedQuietly())
      if (how.asFile !== true) {
        s.resolve(LookAtOutgoing, Message.SawOutgoing({ id: '' }))
      }
      s.resolve(
        SendMedia,
        Message.FailedSend({ id: 'a:1', text: '', error: 'test' }),
      )
      return sent
    }).pipe(Effect.scoped, Effect.runSync)
  const asFile = sentWith({ asFile: true })
  expect(asFile).toMatchObject({ kind: 'document' })
  expect(Reflect.get(asFile ?? {}, 'file')).toBe(made)
  const covered = sentWith({ covered: true })
  expect(covered).toMatchObject({ kind: 'photo', covered: true })
  expect(Reflect.get(covered ?? {}, 'file')).toBe(made)
})

test('Back gives the edits up and leaves the preview', () => {
  expect(backMessage(editing)).toEqual(Option.some(Message.ClosedMediaEditor()))
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(editing)
      .send(Message.ClosedMediaEditor())
      .resolve(DropPictures, Message.CompletedQuietly())
    const { mediaEditor, sendPreview } = s.model
    expect(Option.isNone(mediaEditor)).toBe(true)
    expect(Option.getOrThrow(sendPreview).items).toEqual([item])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a text is put in the middle, and each change can be taken back', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(editing).send(Message.ClickedCropShape({ name: 'Square' }))
    const { crop } = pictureIn(s.model).edit
    expect(crop.width * 400).toBeCloseTo(crop.height * 200)
    s.send(Message.ClickedEditTool({ tool: 'text' }))
      .send(Message.UpdatedMarkText({ value: ' Hello ' }))
      .send(Message.ClickedAddMarkText())
    const { edit, text } = pictureIn(s.model)
    expect(text).toBe('')
    expect(edit.marks).toMatchObject([
      { kind: 'text', text: 'Hello', at: { x: 0.5, y: 0.5 } },
    ])
    expect(textAt(edit.marks, { x: 0.5, y: 0.5 }, what)).toBe(0)
    expect(textAt(edit.marks, { x: 0.05, y: 0.9 }, what)).toBe(-1)
    s.send(Message.ClickedUndoEdit())
      .send(Message.ClickedUndoEdit())
      .send(Message.ClickedUndoEdit())
    expect(pictureIn(s.model).edit).toEqual(untouched)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a shape is of the photo as it is held', () => {
  expect(ratioOf({ ...what, shape: 'Square' })).toBe(0.5)
  expect(
    ratioOf({ ...what, shape: 'Square', edit: { ...untouched, turns: 1 } }),
  ).toBe(2)
  expect(ratioOf(what)).toBe(0)
})

test('a video keeps its order: start, cover, end', () => {
  const clip = {
    kind: 'video' as const,
    duration: 10,
    keys: [0, 2, 4, 6, 8],
    edit: { from: 0, to: 10, cover: 0.5 },
    at: 0.5,
  }
  const later = videoEdited(clip, 'from', 3.8)
  expect(later.edit).toEqual({ from: 4, to: 10, cover: 4 })
  const shorter = videoEdited(later, 'to', 1)
  expect(shorter.edit).toEqual({ from: 4, to: 4.5, cover: 4 })
  expect(videoEdited(shorter, 'cover', 9).edit.cover).toBe(4.5)
  expect(videoEdited(shorter, 'from', 9).edit.from).toBe(4)
})
