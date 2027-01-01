/**
 * Where the music library is kept: the page's IndexedDB, in the app's (or
 * the site's) own storage. The songs' bytes sit apart from what the list
 * shows, so opening the library reads no music, and a song read back is a
 * Blob the browser keeps on disk.
 */
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'

import { Playlist, Song } from './library'
import { t } from './words'

const NAME = 'crm-chat-library'
const VERSION = 1

const done = <A>(request: IDBRequest<A>): Promise<A> =>
  new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result)
    request.onerror = () => reject(request.error)
  })

const finished = (work: IDBTransaction): Promise<void> =>
  new Promise((resolve, reject) => {
    work.oncomplete = () => resolve()
    work.onerror = () => reject(work.error)
    work.onabort = () => reject(work.error)
  })

const open = (): Promise<IDBDatabase> => {
  const request = indexedDB.open(NAME, VERSION)
  request.onupgradeneeded = () => {
    for (const store of ['songs', 'files', 'playlists']) {
      request.result.createObjectStore(store)
    }
  }
  return done(request)
}

/** One transaction over `stores`, done when it is on disk. */
const withStores = async <A>(
  stores: ReadonlyArray<'songs' | 'files' | 'playlists'>,
  mode: IDBTransactionMode,
  use: (work: IDBTransaction) => Promise<A> | A,
): Promise<A> => {
  const database = await open()
  try {
    const work = database.transaction([...stores], mode)
    const end = finished(work)
    const [result] = await Promise.all([use(work), end])
    return result
  } finally {
    database.close()
  }
}

/** Entries that still read as `schema`; others are passed over. */
const readable = <A>(
  schema: Schema.Codec<A, unknown>,
  values: ReadonlyArray<unknown>,
): Array<A> =>
  values.flatMap(value =>
    Option.toArray(Schema.decodeUnknownOption(schema)(value)),
  )

export const loadLibrary = (): Promise<{
  readonly songs: ReadonlyArray<Song>
  readonly playlists: ReadonlyArray<Playlist>
}> =>
  withStores(['songs', 'playlists'], 'readonly', async work => {
    const [songs, playlists] = await Promise.all([
      done(work.objectStore('songs').getAll()),
      done(work.objectStore('playlists').getAll()),
    ])
    return {
      songs: readable(Song, songs),
      playlists: readable(Playlist, playlists),
    }
  })

/** Keeps a song, with its bytes when it is a file. */
export const saveSong = async (song: Song, file?: Blob): Promise<void> => {
  // Asks the browser not to clear the site's storage when space runs low.
  await navigator.storage?.persist?.().catch(() => false)
  await withStores(['songs', 'files'], 'readwrite', work => {
    work.objectStore('songs').put(song, song.id)
    if (file !== undefined) {
      work.objectStore('files').put(file, song.id)
    }
  })
}

/** A kept song's bytes. */
export const songFile = async (song: Song): Promise<File> => {
  const blob: unknown = await withStores(['files'], 'readonly', work =>
    done(work.objectStore('files').get(song.id)),
  )
  if (!(blob instanceof Blob)) {
    throw new Error(t('The song is no longer in the library'))
  }
  return new File([blob], song.name, { type: song.mime })
}

export const deleteSong = (id: string): Promise<void> =>
  withStores(['songs', 'files'], 'readwrite', work => {
    work.objectStore('songs').delete(id)
    work.objectStore('files').delete(id)
  })

/** Writes the playlists as they now are. */
export const savePlaylists = (
  playlists: ReadonlyArray<Playlist>,
): Promise<void> =>
  withStores(['playlists'], 'readwrite', work => {
    const store = work.objectStore('playlists')
    store.clear()
    for (const playlist of playlists) {
      store.put(playlist, playlist.id)
    }
  })
