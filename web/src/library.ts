/**
 * The music library: songs the person added themselves (from a message, the
 * device or a link), with playlists and a queue, kept on this device. State,
 * messages and pure rules, so `message.ts` can import it; storage is in
 * `libraryStore.ts`, Commands and updates in `libraryUpdates.ts`, the dialog
 * in `libraryView.ts`. Plan: docs/plans/music-library.md.
 *
 * Nothing is added by itself. A song's bytes are kept here, so it stays when
 * its chat goes; a link keeps only its title, artist, length and cover.
 */
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'

import type { ChatLine } from './chatFace'
import { linksOf } from './linkMedia'

/** A song kept here (`file`), or a link to one. */
export const Song = Schema.Struct({
  id: Schema.String,
  kind: Schema.Literals(['file', 'link']),
  title: Schema.String,
  artist: Schema.String,
  album: Schema.String,
  // Seconds, 0 when unknown.
  duration: Schema.Number,
  // A small JPEG as a data: URL, or ''.
  cover: Schema.String,
  // When it was added, Unix milliseconds.
  added: Schema.Number,
  // A file's name, media type and size; '' and 0 for a link.
  name: Schema.String,
  mime: Schema.String,
  size: Schema.Number,
  // A link's address, and whether the app can play it here (the shell's
  // downloader knows its site); else it opens in its own app.
  url: Schema.String,
  plays: Schema.Boolean,
})
export type Song = typeof Song.Type

export const Playlist = Schema.Struct({
  id: Schema.String,
  name: Schema.String,
  songs: Schema.Array(Schema.String),
})
export type Playlist = typeof Playlist.Type

export const SORTS = ['added', 'title', 'artist'] as const
export const SongSort = Schema.Literals(SORTS)
export type SongSort = typeof SongSort.Type

export const REPEATS = ['off', 'all', 'one'] as const
export const Repeat = Schema.Literals(REPEATS)

/** What is open over the list. */
export const LibraryPanel = Schema.Union([
  // The address of a link to add.
  Schema.Struct({ _tag: Schema.Literal('Link'), value: Schema.String }),
  // A song's menu.
  Schema.Struct({ _tag: Schema.Literal('Song'), id: Schema.String }),
  // Which playlists a song is in.
  Schema.Struct({ _tag: Schema.Literal('Playlists'), id: Schema.String }),
  // A new playlist's name; `song` goes in it, '' for none.
  Schema.Struct({
    _tag: Schema.Literal('NewPlaylist'),
    value: Schema.String,
    song: Schema.String,
  }),
  // A song's title and artist.
  Schema.Struct({
    _tag: Schema.Literal('Rename'),
    id: Schema.String,
    title: Schema.String,
    artist: Schema.String,
  }),
  // The chat a song goes to.
  Schema.Struct({
    _tag: Schema.Literal('Send'),
    id: Schema.String,
    query: Schema.String,
  }),
  // "Remove?" for a song or a playlist.
  Schema.Struct({ _tag: Schema.Literal('Remove'), id: Schema.String }),
  Schema.Struct({ _tag: Schema.Literal('RemovePlaylist'), id: Schema.String }),
  // What plays next.
  Schema.Struct({ _tag: Schema.Literal('Queue') }),
])
export type LibraryPanel = typeof LibraryPanel.Type

export const LibraryState = Schema.Struct({
  open: Schema.Boolean,
  // Read from storage once, when it is first opened or added to.
  loaded: Schema.Boolean,
  songs: Schema.Array(Song),
  playlists: Schema.Array(Playlist),
  query: Schema.String,
  sort: SongSort,
  // The playlist shown, or '' for all songs.
  playlist: Schema.String,
  panel: Schema.Option(LibraryPanel),
  // Opened from the attach menu: a tap sends the song to this chat.
  sendTo: Schema.Option(Schema.String),
  // Songs being added now.
  adding: Schema.Number,
  // Song ids in the order they play.
  queue: Schema.Array(Schema.String),
  shuffle: Schema.Boolean,
  repeat: Repeat,
  // The object URL of the song in the player, and whose it is.
  source: Schema.Struct({ id: Schema.String, url: Schema.String }),
})
export type LibraryState = typeof LibraryState.Type

export const initialLibrary: LibraryState = {
  open: false,
  loaded: false,
  songs: [],
  playlists: [],
  query: '',
  sort: 'added',
  playlist: '',
  panel: Option.none(),
  sendTo: Option.none(),
  adding: 0,
  queue: [],
  shuffle: false,
  repeat: 'off',
  source: { id: '', url: '' },
}

export const libraryMessages = {
  ClickedLibrary: {},
  ClosedLibrary: {},
  LoadedLibrary: {
    songs: Schema.Array(Song),
    playlists: Schema.Array(Playlist),
  },
  FailedLibrary: { error: Schema.String },
  UpdatedLibraryQuery: { value: Schema.String },
  ChoseLibrarySort: { sort: SongSort },
  ChosePlaylist: { id: Schema.String },
  OpenedLibraryPanel: { panel: LibraryPanel },
  ClosedLibraryPanel: {},
  // Adding: files from the device, a folder (desktop), a link, a message's
  // music.
  ChoseSongFiles: { files: Schema.Array(Schema.instanceOf(File)) },
  ClickedAddFolder: {},
  // The folder was read; its songs came as `AddedSongs`.
  ReadSongFolder: {},
  SubmittedSongLink: {},
  ClickedKeepSong: { chatId: Schema.String, messageId: Schema.String },
  ClickedKeepLink: {
    chatId: Schema.String,
    messageId: Schema.String,
    url: Schema.String,
  },
  // Added; `known` were in the library already, `failed` could not be read.
  AddedSongs: {
    songs: Schema.Array(Song),
    asked: Schema.Number,
    known: Schema.Number,
    failed: Schema.Number,
    error: Schema.String,
  },
  // Changing.
  SubmittedPlaylist: {},
  ToggledInPlaylist: { playlist: Schema.String, song: Schema.String },
  SubmittedSongName: {},
  ConfirmedRemoveSong: { id: Schema.String },
  ConfirmedRemovePlaylist: { id: Schema.String },
  RemovedSong: { id: Schema.String },
  // Playing.
  ClickedSong: { id: Schema.String },
  ClickedPlayAll: {},
  ClickedPlayNext: { id: Schema.String },
  ClickedShuffle: {},
  ShuffledQueue: { queue: Schema.Array(Schema.String) },
  ClickedRepeat: {},
  OpenedSong: { id: Schema.String, url: Schema.String },
  FailedSong: { id: Schema.String, error: Schema.String },
  ClickedOpenSongLink: { id: Schema.String },
  // Sending.
  ChoseSongChat: { id: Schema.String, chatId: Schema.String },
  ReadSongToSend: { chatId: Schema.String, file: Schema.instanceOf(File) },
} as const

/** The player's `chatId` for the library's songs; no chat has it. */
export const LIBRARY_CHAT = 'library'

/** The songs a list shows: its playlist's or all, searched and sorted. A
 *  playlist keeps its own order unless sorted by title or artist. */
export const shownSongs = (library: LibraryState): ReadonlyArray<Song> => {
  const list = library.playlists.find(({ id }) => id === library.playlist)
  const songs =
    list === undefined
      ? [...library.songs].sort((a, b) => b.added - a.added)
      : list.songs.flatMap(
          id => library.songs.find(song => song.id === id) ?? [],
        )
  const words = library.query.toLowerCase().split(/\s+/).filter(Boolean)
  const found = songs.filter(song => {
    const text =
      `${song.title} ${song.artist} ${song.album} ${song.name}`.toLowerCase()
    return words.every(word => text.includes(word))
  })
  const { sort } = library
  return sort === 'added'
    ? found
    : [...found].sort(
        (a, b) =>
          a[sort].localeCompare(b[sort]) || a.title.localeCompare(b.title),
      )
}

/** Whether a song plays in the app; a link that does not opens instead. */
export const playsHere = (song: Song): boolean =>
  song.kind === 'file' || song.plays

/** The song after (1) or before (-1) one in the queue; past an end, the
 *  other end while repeating all. */
export const songBeside = (
  library: LibraryState,
  id: string,
  step: number,
): Song | undefined => {
  const queue = library.queue.filter(item =>
    library.songs.some(song => song.id === item),
  )
  const at = queue.indexOf(id)
  if (at < 0) {
    return undefined
  }
  const next = at + step
  const wrapped =
    library.repeat === 'all' && queue.length > 0
      ? (next + queue.length) % queue.length
      : next
  return library.songs.find(song => song.id === queue[wrapped])
}

/** The space the library's songs take, covers included. */
export const librarySize = (library: LibraryState): number =>
  library.songs.reduce((sum, song) => sum + song.size + song.cover.length, 0)

/** "Artist – Title", as a music message names itself. */
export const songName = (song: Pick<Song, 'title' | 'artist'>): string =>
  song.artist === '' ? song.title : `${song.artist} – ${song.title}`

// The music services whose links the library takes. The shell asks only
// these for a link's details (crates/linkmedia/src/song.rs).
const SERVICES: ReadonlyArray<readonly [domain: string, name: string]> = [
  ['music.youtube.com', 'YouTube Music'],
  ['youtube.com', 'YouTube'],
  ['youtu.be', 'YouTube'],
  ['open.spotify.com', 'Spotify'],
  ['soundcloud.com', 'SoundCloud'],
  ['music.apple.com', 'Apple Music'],
  ['deezer.com', 'Deezer'],
  ['tidal.com', 'Tidal'],
  ['bandcamp.com', 'Bandcamp'],
]

/** The music service a link is to, or undefined. */
export const musicService = (link: string): string | undefined => {
  try {
    const url = new URL(link)
    return /^https?:$/.test(url.protocol)
      ? SERVICES.find(
          ([domain]) =>
            url.hostname === domain || url.hostname.endsWith(`.${domain}`),
        )?.[1]
      : undefined
  } catch {
    return undefined
  }
}

/** What the person typed or pasted, as a link; '' when it is none. A share
 *  text ("Listen to … https://…") gives the link in it. */
export const linkIn = (text: string): string => {
  const found = /https?:\/\/\S+/i.exec(text)?.[0]
  const link =
    found ?? (/^\S+\.\S+$/.test(text.trim()) ? `https://${text.trim()}` : '')
  try {
    return link === '' ? '' : new URL(link).href
  } catch {
    return ''
  }
}

/** A message's first link to a music service. */
export const musicLinkOf = (line: ChatLine): string | undefined =>
  linksOf(line).find(url => musicService(url) !== undefined)
