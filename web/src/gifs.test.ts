import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

// First: the page's modules import each other, and this one starts them all.
import './main'
import { LoadGifs, PauseGifQuery, SearchGifs, SendGif } from './gifs'
import { App, LoadFile, Message, type Model, initialModel } from './main'

const gif = (id: string, fileId: number) => ({
  id,
  fileId,
  thumbFileId: fileId + 1,
  mime: 'video/mp4',
  width: 320,
  height: 240,
})

const open: Model = UiStruct.evolve(initialModel, {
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
  reply: Option.some({ chatId: 'a:1', messageId: '7' }),
})

test('the saved GIFs show as stills, only the pointed one moves, and one is sent as an answer', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const asked = () =>
      s.pending.flatMap(({ command }) =>
        command.name === 'LoadFile' ? [Object(command.args).fileId] : [],
      )
    s.given(open)
      .send(Message.ClickedComposerTab({ tab: 'Gifs' }))
      .resolve(
        LoadGifs,
        Message.LoadedGifs({ accountId: 'a', gifs: [gif('x', 10)] }),
      )
    expect(asked()).toEqual([11])
    s.resolve(LoadFile, Message.FailedFile({ key: 'none' }))
    s.send(Message.PointedGif({ id: 'x' }))
    expect(asked()).toEqual([10])
    s.resolve(LoadFile, Message.FailedFile({ key: 'none' }))
    s.send(Message.ClickedGif({ gif: gif('x', 10) }))
    expect(
      s.pending.find(({ command }) => command.name === 'SendGif')?.command.args,
    ).toMatchObject({ chatId: 'a:1', replyTo: '7' })
    expect(s.model.composerTool).toBe('Closed')
    s.resolve(SendGif, Message.FailedSend({ id: 'a:1', text: '', error: '' }))
  }).pipe(Effect.scoped, Effect.runSync)
})

test('where the network saves no GIFs the panel opens on those in fashion', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const found = (query: string, id: string, fileId = 30) =>
      Message.FoundGifs({
        accountId: 'a',
        query,
        page: { gifs: [gif(id, fileId)] },
      })
    s.given({
      ...open,
      accounts: open.accounts.map(account => ({
        ...account,
        network: 'instagram' as const,
      })),
    })
      .send(Message.ClickedComposerTab({ tab: 'Gifs' }))
      .resolve(SearchGifs, found('', 'x'))
      .resolve(LoadFile, Message.FailedFile({ key: 'none' }))
    expect(s.model.gifs.found.map(({ id }) => id)).toEqual(['x'])
    // The words are taken back: the same ones again.
    s.send(Message.UpdatedGifQuery({ value: '' }))
      .resolve(PauseGifQuery, Message.PausedGifQuery({ query: '' }))
      .resolve(SearchGifs, found('', 'y', 40))
      .resolve(LoadFile, Message.FailedFile({ key: 'none' }))
    expect(s.model.gifs.found.map(({ id }) => id)).toEqual(['y'])
    s.send(Message.ClickedGif({ gif: gif('y', 40) }))
    expect(s.model.gifs.saved).toEqual([])
    s.resolve(SendGif, Message.FailedSend({ id: 'a:1', text: '', error: '' }))
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a search starts after a pause, goes on by pages and drops late answers', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given({
      ...open,
      gifs: { ...open.gifs, accountId: 'a', status: 'Loaded' },
    })
      .send(Message.UpdatedGifQuery({ value: 'cat ' }))
      .resolve(PauseGifQuery, Message.PausedGifQuery({ query: 'cat' }))
      .resolve(
        SearchGifs,
        Message.FoundGifs({
          accountId: 'a',
          query: 'cat',
          page: { gifs: [gif('1', 20)], next: '1' },
        }),
      )
      .resolve(LoadFile, Message.FailedFile({ key: 'none' }))
    expect(s.model.gifs.found.map(item => item.id)).toEqual(['1'])
    s.send(Message.ClickedMoreGifs()).resolve(
      SearchGifs,
      // The same again: there are no more.
      Message.FoundGifs({
        accountId: 'a',
        query: 'cat',
        page: { gifs: [gif('1', 20)], next: '2' },
      }),
    )
    expect(s.model.gifs.next).toBeUndefined()
    s.send(
      Message.FoundGifs({
        accountId: 'a',
        query: 'dog',
        page: { gifs: [gif('9', 40)] },
      }),
    )
    expect(s.model.gifs.found.map(item => item.id)).toEqual(['1'])
  }).pipe(Effect.scoped, Effect.runSync)
})
