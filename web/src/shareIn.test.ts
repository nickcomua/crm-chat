import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { afterEach, expect, test } from 'vitest'

import { SendContact } from './contactsView'
import { ReadIncoming, cameIn, incomingOf, nameOf } from './incoming'
// main.ts first: the page's modules import each other.
import { App, Message, type Model, backMessage, initialModel } from './main'
import { ReadSharedCard, TakeShared, sharedChats } from './shareIn'
import type { ShareAbout } from './shareInSchema'

const seeded: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  androidApp: true,
  accounts: [
    {
      id: 'a',
      title: 'Me',
      network: 'telegram',
      chats: [
        { id: 'a:1', title: 'Ann', kind: 'Dialog' },
        { id: 'a:2', title: 'News', kind: 'Channel' },
        { id: 'a:3', title: 'Notes', kind: 'Saved' },
        { id: 'a:4', title: 'Bob', kind: 'Dialog' },
      ],
    },
  ],
  selectedAccountId: 'a',
})

const about = (share: Partial<ShareAbout>): ShareAbout => ({
  id: '1',
  text: '',
  html: '',
  title: '',
  chat: '',
  picture: false,
  over: 0,
  refused: 0,
  files: [],
  ...share,
})

const photo = { name: 'a.jpg', mime: 'image/jpeg', size: 5 }

/** Another look at a file of the share. */
const look = (
  index: number,
  state: 'Coming' | 'Done' | 'Failed',
  part = new Blob(['hello']),
  id = '1',
) => Message.GotIncoming({ id, index, state, part, quiet: 0 })

const start = (share: Partial<ShareAbout>, model = seeded) => {
  const s = Story.start(App, {})
  s.given(model)
    .send(Message.SharedIn())
    .resolve(TakeShared, Message.GotShared({ about: about(share) }))
  return s
}

const names = (s: {
  readonly pending: ReadonlyArray<{ command: { name: string } }>
}) => s.pending.map(({ command }) => command.name)

afterEach(() => {
  Reflect.deleteProperty(globalThis, 'CrmAndroid')
})

test('a file is read part by part, and waited for while it is coming', async () => {
  const parts = [btoa('hel'), '.', '.', btoa('lo'), '']
  Reflect.set(globalThis, 'CrmAndroid', {
    readIncoming: () => parts.shift() ?? '!',
  })
  const command = ReadIncoming.make({
    id: '1',
    index: 0,
    part: new Blob(['> ']),
    quiet: 0,
  })
  const answer = await Effect.runPromise(command.effect)
  expect(answer).toMatchObject({ _tag: 'GotIncoming', state: 'Done' })
  if (answer?._tag === 'GotIncoming') {
    const read = cameIn(incomingOf('1', [photo]), answer)
    const [file] = read.files
    expect(file).toBeInstanceOf(File)
    expect(file instanceof File && (await file.text())).toBe('> hello')
  }
})

test('one that hangs says so again and again, and one that breaks fails', async () => {
  let answer = '.'
  Reflect.set(globalThis, 'CrmAndroid', { readIncoming: () => answer })
  const run = () =>
    Effect.runPromise(
      ReadIncoming.make({ id: '1', index: 0, part: new Blob(), quiet: 9_900 })
        .effect,
    )
  const waiting = await run()
  expect(waiting).toMatchObject({ state: 'Coming' })
  expect(waiting?._tag === 'GotIncoming' && waiting.quiet).toBeGreaterThan(
    10_000,
  )
  answer = '!'
  expect(await run()).toMatchObject({ state: 'Failed' })
})

test('a file without a name gets one by its type', () => {
  expect(nameOf({ name: '', mime: 'image/jpeg' }, 0)).toBe('image-1.jpg')
  expect(nameOf({ name: ' ', mime: 'image/heic' }, 1)).toBe('image-2.heic')
  expect(nameOf({ name: '', mime: 'application/octet-stream' }, 0)).toBe(
    'file-1',
  )
  expect(nameOf({ name: 'x.png', mime: 'image/png' }, 0)).toBe('x.png')
})

test('a shared text waits in the composer of the chat picked, unsent', () => {
  const s = start({ text: 'https://example.org' })
  expect(Option.isSome(backMessage(s.model))).toBe(true)
  expect(sharedChats(s.model, '').map(({ chat }) => chat.title)).toEqual([
    'Notes',
    'Ann',
    'Bob',
  ])
  s.send(Message.ChoseSharedChat({ chatId: 'a:1' }))
  expect(s.model.maybeOpenChatId).toEqual(Option.some('a:1'))
  expect(s.model.draft).toBe('https://example.org')
  expect(Option.isNone(s.model.shared)).toBe(true)
  expect(names(s).filter(name => name.startsWith('Send'))).toEqual([])
  // The app is told, and gives the share that waited behind this one.
  expect(names(s)).toContain('TakeShared')
})

test('a chat picked while files are read is opened once they are there', () => {
  const s = start({ files: [photo, photo] })
  s.keepPending(ReadIncoming).send(Message.ChoseSharedChat({ chatId: 'a:1' }))
  expect(Option.isNone(s.model.maybeOpenChatId)).toBe(true)
  s.resolve(ReadIncoming, look(0, 'Coming', new Blob(['he'])))
  expect(names(s)).toContain('ReadIncoming')
  s.resolve(ReadIncoming, look(0, 'Done'))
  expect(Option.isNone(s.model.maybeOpenChatId)).toBe(true)
  s.resolve(ReadIncoming, look(1, 'Done'))
  expect(s.model.maybeOpenChatId).toEqual(Option.some('a:1'))
  expect(names(s)).toContain('OpenSendPreview')
  expect(names(s).filter(name => name === 'SendMedia')).toEqual([])
})

test('what cannot be read is said before anything goes, and is tried again', () => {
  const s = start({ files: [photo, photo] })
  s.keepPending(ReadIncoming)
    .send(Message.ChoseSharedChat({ chatId: 'a:1' }))
    .resolve(ReadIncoming, look(0, 'Done'))
    .resolve(ReadIncoming, look(1, 'Failed'))
  expect(Option.isNone(s.model.maybeOpenChatId)).toBe(true)
  s.send(Message.ClickedReadSharedAgain())
  expect(names(s)).toContain('ReadIncoming')
  s.resolve(ReadIncoming, look(1, 'Failed'))
  // Then the rest goes, when that is what the person wants.
  s.send(Message.ChoseSharedChat({ chatId: 'a:1' }))
  expect(s.model.maybeOpenChatId).toEqual(Option.some('a:1'))
})

test('ticked chats get it at the press of the button, with the comment', () => {
  const s = start({ text: 'https://example.org' })
  s.send(Message.ToggledSharedChat({ chatId: 'a:1' }))
    .send(Message.ToggledSharedChat({ chatId: 'a:4' }))
    .send(Message.UpdatedSharedComment({ value: 'Look' }))
  expect(names(s).filter(name => name === 'SendMessage')).toEqual([])
  s.send(Message.ClickedSendShared())
  const sent = s.pending.filter(({ command }) => command.name === 'SendMessage')
  expect(sent).toHaveLength(2)
  expect(Option.isNone(s.model.shared)).toBe(true)
  expect(Option.isNone(s.model.maybeOpenChatId)).toBe(true)
})

test('a chat picked in the share sheet opens with it, unless it is gone', () => {
  const s = start({ text: 'hi', chat: 'a:4' })
  expect(s.model.maybeOpenChatId).toEqual(Option.some('a:4'))
  expect(s.model.draft).toBe('hi')
  const gone = start({ text: 'hi', chat: 'a:9' })
  expect(Option.isNone(gone.model.maybeOpenChatId)).toBe(true)
  expect(Option.isSome(gone.model.shared)).toBe(true)
})

test("a link's picture goes only when asked for", () => {
  const link = { text: 'https://example.org', picture: true, files: [photo] }
  const s = start(link)
  // Nobody waits for it.
  s.keepPending(ReadIncoming).send(Message.ChoseSharedChat({ chatId: 'a:1' }))
  expect(s.model.draft).toBe('https://example.org')
  expect(names(s)).not.toContain('OpenSendPreview')
  const both = start(link)
  both
    .resolve(ReadIncoming, look(0, 'Done'))
    .send(Message.ToggledSharedPicture())
    .send(Message.ChoseSharedChat({ chatId: 'a:1' }))
  expect(names(both)).toContain('OpenSendPreview')
})

test('a newer share goes before the one on the page, which is kept', () => {
  const s = start({ files: [photo] })
  s.keepPending(ReadIncoming)
    .send(Message.SharedIn())
    .resolve(
      TakeShared,
      Message.GotShared({ about: about({ id: '2', text: 'new' }) }),
    )
  expect(Option.getOrThrow(s.model.shared).about.id).toBe('2')
  // What still comes of the first is not the second's.
  s.resolve(ReadIncoming, look(0, 'Done'))
  expect(Option.getOrThrow(s.model.shared).incoming.files).toEqual([])
  s.send(Message.ClosedShared())
  expect(Option.isNone(s.model.shared)).toBe(true)
  expect(names(s)).toContain('TakeShared')
})

test('a shared contact is asked about in the chat, not sent as a file', () => {
  const card = { name: 'Jane.vcf', mime: 'text/x-vcard' }
  const contact = { name: 'Jane', phones: ['+1 555 0100'] }
  const s = start({ files: [card] })
  s.keepPending(ReadIncoming)
    .send(Message.ChoseSharedChat({ chatId: 'a:1' }))
    .resolve(ReadIncoming, look(0, 'Done'))
    .resolve(
      ReadSharedCard,
      Message.ReadSharedCard({ id: '1', contact: Option.some(contact) }),
    )
  expect(
    Option.flatMap(s.model.places.contacts, ({ chosen }) => chosen),
  ).toEqual(Option.some(contact))
  expect(names(s)).not.toContain(SendContact.name)
  // Several contacts in one file stay the file.
  const file = start({ files: [card] })
  file
    .keepPending(ReadIncoming)
    .send(Message.ChoseSharedChat({ chatId: 'a:1' }))
    .resolve(ReadIncoming, look(0, 'Done'))
    .resolve(
      ReadSharedCard,
      Message.ReadSharedCard({ id: '1', contact: Option.none() }),
    )
  expect(names(file)).toContain('OpenSendPreview')
})

test('a shared place is shown on the map, unsent', () => {
  const s = start({ text: 'geo:50.45,30.52?q=50.45,30.52(Home)' })
  s.send(Message.ChoseSharedChat({ chatId: 'a:1' }))
  expect(Option.getOrThrow(s.model.places.picker)).toMatchObject({
    title: 'Home',
    point: Option.some({ latitude: 50.45, longitude: 30.52 }),
  })
  expect(s.model.draft).toBe('')
})
