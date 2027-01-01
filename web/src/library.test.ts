import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { describe, expect, test } from 'vitest'

import type { ChatLine } from './chatFace'
import { OpenLink } from './commands'
import {
  type LibraryState,
  type Song,
  initialLibrary,
  librarySize,
  linkIn,
  musicLinkOf,
  musicService,
  shownSongs,
  songBeside,
} from './library'
import {
  DeleteSong,
  KeepLink,
  KeepMessageSong,
  OpenSong,
  ReadLibrary,
  ReadSongToSend,
  SavePlaylists,
  ShuffleQueue,
  fileNameOf,
  splitName,
} from './libraryUpdates'
import { Login } from './login'
import { App, Message, type Model, backMessage, initialModel } from './main'
import { DropPictures, OpenSendPreview } from './sendPreviewView'

const song = (id: string, extra: Partial<Song> = {}): Song => ({
  id,
  kind: 'file',
  title: `Title ${id}`,
  artist: `Artist ${id}`,
  album: '',
  duration: 100,
  cover: '',
  added: Number(id) || 0,
  name: `${id}.mp3`,
  mime: 'audio/mpeg',
  size: 1000,
  url: '',
  plays: true,
  ...extra,
})
const link = (id: string, url: string, plays: boolean): Song =>
  song(id, { kind: 'link', name: '', mime: '', size: 0, url, plays })

const withLibrary = (library: Partial<LibraryState>): Model =>
  UiStruct.evolve(initialModel, {
    library: () => ({
      ...initialLibrary,
      loaded: true,
      open: true,
      ...library,
    }),
    starting: () => false,
    login: () => Login.Closed(),
    selectedAccountId: () => 'a',
    accounts: () => [
      {
        id: 'a',
        title: 'A',
        network: 'telegram' as const,
        chats: [{ id: 'a:1', title: 'Ann', kind: 'Dialog' as const }],
      },
    ],
    maybeOpenChatId: () => Option.some('a:1'),
  })

const names = (model: Model) => Option.getOrUndefined(model.audio)?.track.title
const run = (body: (s: Effect.Success<ReturnType<typeof story>>) => void) =>
  Effect.runSync(Effect.scoped(Effect.map(story(), body)))
const story = () => Story.make(App, {})

describe('the list', () => {
  const library: LibraryState = {
    ...initialLibrary,
    songs: [
      song('1', { title: 'Beta', artist: 'Zoe' }),
      song('2', { title: 'Alpha', artist: 'Yan', cover: 'abc' }),
      song('3', { title: 'Gamma', artist: 'Xi' }),
    ],
    playlists: [{ id: 'p1', name: 'Run', songs: ['3', 'gone', '1'] }],
  }
  const ids = (state: LibraryState) => shownSongs(state).map(({ id }) => id)

  test('newest first, or by title or artist', () => {
    expect(ids(library)).toEqual(['3', '2', '1'])
    expect(ids({ ...library, sort: 'title' })).toEqual(['2', '1', '3'])
    expect(ids({ ...library, sort: 'artist' })).toEqual(['3', '2', '1'])
  })

  test('every word is looked for, in title and artist', () => {
    expect(ids({ ...library, query: 'zoe BET' })).toEqual(['1'])
    expect(ids({ ...library, query: 'zoe alpha' })).toEqual([])
  })

  test('a playlist keeps its own order, without songs that are gone', () => {
    expect(ids({ ...library, playlist: 'p1' })).toEqual(['3', '1'])
  })

  test('the space it takes counts covers too', () => {
    expect(librarySize(library)).toBe(3003)
  })
})

test('the queue ends, or goes round while repeating all', () => {
  const library: LibraryState = {
    ...initialLibrary,
    songs: [song('1'), song('2')],
    queue: ['1', 'gone', '2'],
  }
  expect(songBeside(library, '1', 1)?.id).toBe('2')
  expect(songBeside(library, '2', 1)).toBeUndefined()
  expect(songBeside(library, '1', -1)).toBeUndefined()
  const round: LibraryState = { ...library, repeat: 'all' }
  expect(songBeside(round, '2', 1)?.id).toBe('1')
  expect(songBeside(round, '1', -1)?.id).toBe('2')
  expect(songBeside(round, 'other', 1)).toBeUndefined()
})

describe('links', () => {
  test('only the music services are taken', () => {
    expect(musicService('https://music.youtube.com/watch?v=x')).toBe(
      'YouTube Music',
    )
    expect(musicService('https://m.youtube.com/watch?v=x')).toBe('YouTube')
    expect(musicService('https://on.soundcloud.com/x')).toBe('SoundCloud')
    expect(musicService('https://notspotify.com/x')).toBeUndefined()
    expect(musicService('javascript:alert(1)')).toBeUndefined()
  })

  test('a share text gives the link in it', () => {
    expect(linkIn('Listen: https://youtu.be/x now')).toBe('https://youtu.be/x')
    expect(linkIn(' open.spotify.com/track/1 ')).toBe(
      'https://open.spotify.com/track/1',
    )
    expect(linkIn('hello there')).toBe('')
  })

  test("a message's first link to a music service", () => {
    const text = 'https://example.com https://youtu.be/x'
    const line: ChatLine = {
      id: '1',
      text,
      mine: false,
      time: '',
      entities: [
        { offset: 0, length: 19, type: 'url' },
        { offset: 20, length: 18, type: 'url' },
      ],
    }
    expect(musicLinkOf(line)).toBe('https://youtu.be/x')
  })
})

test("a message's song gets a file name, and its name taken apart", () => {
  expect(fileNameOf('Singer – Song', 'audio/mpeg')).toBe('Singer – Song.mp3')
  expect(fileNameOf('tune.mp3', 'audio/mpeg')).toBe('tune.mp3')
  expect(splitName('Singer – Song')).toEqual({
    artist: 'Singer',
    title: 'Song',
  })
  expect(splitName('tune.mp3')).toEqual({ artist: '', title: 'tune' })
})

test('opening reads the library once, and Back closes it', () => {
  run(s => {
    s.given(withLibrary({ loaded: false, open: false }))
      .send(Message.ClickedLibrary())
      .resolve(
        ReadLibrary,
        Message.LoadedLibrary({ songs: [song('1')], playlists: [] }),
      )
    expect(s.model.library.songs).toHaveLength(1)
    s.send(Message.OpenedLibraryPanel({ panel: { _tag: 'Song', id: '1' } }))
    expect(backMessage(s.model)).toEqual(
      Option.some(Message.ClosedLibraryPanel()),
    )
    s.send(Message.ClosedLibraryPanel())
    expect(backMessage(s.model)).toEqual(Option.some(Message.ClosedLibrary()))
    s.send(Message.ClosedLibrary()).send(Message.ClickedLibrary())
    expect(s.model.library.open).toBe(true)
  })
})

test('a song plays, then the next of its list, until the queue ends', () => {
  run(s => {
    s.given(withLibrary({ songs: [song('1'), song('2')] })).send(
      Message.ClickedSong({ id: '2' }),
    )
    expect(names(s.model)).toBe('Artist 2 – Title 2')
    s.resolve(OpenSong, Message.OpenedSong({ id: '2', url: 'blob:2' }))
    expect(s.model.library.source).toEqual({ id: '2', url: 'blob:2' })
    const ended = (id: string) =>
      Message.ReportedAudio({
        chatId: 'library',
        messageId: id,
        time: 100,
        duration: 100,
        playing: false,
        ended: true,
      })
    s.send(ended('2'))
    expect(names(s.model)).toBe('Artist 1 – Title 1')
    s.resolve(OpenSong, Message.OpenedSong({ id: '1', url: 'blob:1' }))
    s.send(ended('1'))
    expect(Option.getOrUndefined(s.model.audio)?.playing).toBe(false)
  })
})

test('a song skipped while it loads does not come back', () => {
  run(s => {
    s.given(withLibrary({ songs: [song('1')] }))
      .send(Message.OpenedSong({ id: '1', url: 'blob:late' }))
      .resolve(DropPictures, Message.CompletedQuietly())
    expect(s.model.library.source.url).toBe('')
  })
})

test('repeating one song seeks it back and plays on', () => {
  run(s => {
    s.given(withLibrary({ songs: [song('1')], repeat: 'one' }))
      .send(Message.ClickedSong({ id: '1' }))
      .resolve(OpenSong, Message.OpenedSong({ id: '1', url: 'blob:1' }))
      .send(
        Message.ReportedAudio({
          chatId: 'library',
          messageId: '1',
          time: 100,
          duration: 100,
          playing: false,
          ended: true,
        }),
      )
    expect(Option.getOrUndefined(s.model.audio)).toMatchObject({
      playing: true,
      time: 0,
      seekNonce: 1,
    })
  })
})

test('shuffle keeps the song that plays, and mixes the rest', () => {
  run(s => {
    s.given(withLibrary({ songs: [song('1'), song('2'), song('3')] }))
      .send(Message.ClickedShuffle())
      .send(Message.ClickedSong({ id: '2' }))
      .resolve(OpenSong, Message.OpenedSong({ id: '2', url: 'blob:2' }))
      .resolve(ShuffleQueue, Message.ShuffledQueue({ queue: ['2', '3', '1'] }))
    expect(names(s.model)).toBe('Artist 2 – Title 2')
    expect(s.model.library.queue).toEqual(['2', '3', '1'])
    // Off again: the list's own order.
    s.send(Message.ClickedShuffle())
    expect(s.model.library.queue).toEqual(['3', '2', '1'])
  })
})

test('a link the app cannot play opens in its own app, and is not queued', () => {
  run(s => {
    const url = 'https://open.spotify.com/track/1'
    s.given(withLibrary({ songs: [song('1'), link('2', url, false)] }))
      .send(Message.ClickedSong({ id: '2' }))
      .resolve(OpenLink, Message.CompletedQuietly())
    expect(s.model.audio).toEqual(Option.none())
    s.send(Message.ClickedPlayAll()).resolve(
      OpenSong,
      Message.OpenedSong({ id: '1', url: 'blob:1' }),
    )
    expect(s.model.library.queue).toEqual(['1'])
  })
})

test('a song goes to a chat through the preview, a link as text', () => {
  run(s => {
    const url = 'https://youtu.be/x'
    const file = new File(['x'], '1.mp3', { type: 'audio/mpeg' })
    s.given(withLibrary({ songs: [song('1'), link('2', url, true)] }))
      .send(Message.ChoseSongChat({ id: '1', chatId: 'a:1' }))
      .resolve(ReadSongToSend, Message.ReadSongToSend({ chatId: 'a:1', file }))
    expect(s.model.library.open).toBe(false)
    s.resolve(
      OpenSendPreview,
      Message.OpenedSendPreview({
        chatId: 'a:1',
        items: [{ key: 1, file, kind: 'music', url: '' }],
      }),
    )
    s.send(Message.ClosedSendPreview()).send(
      Message.ChoseSongChat({ id: '2', chatId: 'a:1' }),
    )
    expect(s.model.draft).toBe(url)
  })
})

test('from the attach menu a tap sends the song instead of playing it', () => {
  run(s => {
    s.given(withLibrary({ songs: [song('1')], open: false })).send(
      Message.ClickedAttachEntry({ key: 'music' }),
    )
    expect(s.model.library.sendTo).toEqual(Option.some('a:1'))
    s.send(Message.ClickedSong({ id: '1' }))
    expect(s.model.audio).toEqual(Option.none())
    s.resolve(ReadSongToSend, Message.FailedLibrary({ error: 'gone' }))
    expect(s.model.notice).toBe('Music library: gone')
  })
})

test("a message's song or link is kept only when asked", () => {
  run(s => {
    const url = 'https://youtu.be/x'
    const lines: ReadonlyArray<ChatLine> = [
      {
        id: '1',
        text: '',
        mine: false,
        time: '',
        media: {
          kind: 'audio',
          fileId: 7,
          width: 0,
          height: 0,
          duration: 60,
          name: 'Singer – Song',
          mime: 'audio/mpeg',
          size: 10,
          caption: '',
          secret: false,
          spoiler: false,
        },
      },
      {
        id: '2',
        text: url,
        mine: false,
        time: '',
        entities: [{ offset: 0, length: url.length, type: 'url' }],
      },
    ]
    s.given(
      UiStruct.evolve(withLibrary({ open: false }), {
        faces: () => [
          {
            id: 'a:1',
            time: '',
            preview: '',
            unread: 0,
            receipt: 'none' as const,
            lines: [...lines],
          },
        ],
      }),
    ).send(Message.ClickedKeepSong({ chatId: 'a:1', messageId: '1' }))
    expect(s.model.library.adding).toBe(1)
    const added = (...songs: ReadonlyArray<Song>) =>
      Message.AddedSongs({ songs, asked: 1, known: 0, failed: 0, error: '' })
    s.resolve(KeepMessageSong, added(song('1')))
    s.send(Message.ClickedKeepLink({ chatId: 'a:1', messageId: '2', url }))
    s.resolve(
      KeepLink,
      Message.AddedSongs({
        songs: [],
        asked: 1,
        known: 1,
        failed: 0,
        error: '',
      }),
    )
    expect(s.model.library.songs).toHaveLength(1)
    expect(s.model.library.adding).toBe(0)
    expect(s.model.notice).toBe('This is in your library already')
  })
})

test('removing a song stops it and takes it out of playlists', () => {
  run(s => {
    s.given(
      withLibrary({
        songs: [song('1'), song('2')],
        playlists: [{ id: 'p1', name: 'Run', songs: ['1', '2'] }],
      }),
    )
      .send(Message.ClickedSong({ id: '1' }))
      .resolve(OpenSong, Message.OpenedSong({ id: '1', url: 'blob:1' }))
      .send(Message.ConfirmedRemoveSong({ id: '1' }))
      .resolve(DeleteSong, Message.RemovedSong({ id: '1' }))
      .resolve(SavePlaylists, Message.CompletedQuietly())
    expect(s.model.audio).toEqual(Option.none())
    expect(s.model.library.playlists[0]?.songs).toEqual(['2'])
  })
})

test("the system's buttons drive the player", () => {
  run(s => {
    s.given(withLibrary({ songs: [song('1'), song('2')] }))
      .send(Message.ClickedSong({ id: '2' }))
      .resolve(OpenSong, Message.OpenedSong({ id: '2', url: 'blob:2' }))
      .send(Message.PressedSystemMedia({ action: 'pause' }))
      .send(Message.PressedSystemMedia({ action: 'seek', to: 50 }))
    expect(Option.getOrUndefined(s.model.audio)).toMatchObject({
      playing: false,
      time: 50,
    })
    s.send(Message.PressedSystemMedia({ action: 'next' }))
    expect(names(s.model)).toBe('Artist 1 – Title 1')
    s.resolve(OpenSong, Message.FailedSong({ id: '1', error: 'no such song' }))
    expect(s.model.notice).toBe('Could not play: no such song')
    expect(s.model.audio).toEqual(Option.none())
  })
})

test('the button that adds songs waits for its place, and is there once', () => {
  Effect.gen(function* () {
    const add = HtmlLocator.label('Add from device')
    const noChat = (model: Model): Model => ({
      ...model,
      maybeOpenChatId: Option.none(),
    })
    const opening = yield* HtmlScene.make(App, {})
    opening
      .given(noChat(withLibrary({ loaded: false })))
      .expect(add)
      .toBeAbsent()
    const empty = yield* HtmlScene.make(App, {})
    empty
      .given(noChat(withLibrary({})))
      .expect(add)
      .toHaveCount(1)
    const full = yield* HtmlScene.make(App, {})
    full
      .given(noChat(withLibrary({ songs: [song('1')] })))
      .expect(add)
      .toHaveCount(1)
  }).pipe(Effect.scoped, Effect.runSync)
})
