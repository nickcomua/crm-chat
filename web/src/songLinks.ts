/**
 * The library's calls to the shell (desktop/src/songs.rs): a music link's
 * details and its sound, and a folder's songs on the desktop. In the
 * browser none of these exist: the website contacts Telegram only, so a
 * link is kept as it is.
 */
import { tauriInvoke } from './telegram'
import { t } from './words'

export type SongDetails = {
  readonly title: string
  readonly artist: string
  readonly duration: number
  readonly cover?: Blob
}

const textOf = (value: object, key: string): string => {
  const text: unknown = Reflect.get(value, key)
  return typeof text === 'string' ? text : ''
}

/** A link's title, artist, length and cover; undefined in the browser. */
export const songLinkDetails = async (
  url: string,
): Promise<SongDetails | undefined> => {
  const value = await tauriInvoke()?.('song_link_details', { url })
  if (typeof value !== 'object' || value === null) {
    return undefined
  }
  const duration: unknown = Reflect.get(value, 'duration')
  const cover = textOf(value, 'cover')
  return {
    title: textOf(value, 'title'),
    artist: textOf(value, 'artist'),
    duration: typeof duration === 'number' ? duration : 0,
    ...(cover === ''
      ? {}
      : {
          cover: new Blob([
            Uint8Array.from(atob(cover), char => char.charCodeAt(0)),
          ]),
        }),
  }
}

const bytesFrom = async (
  command: string,
  args: Record<string, unknown>,
): Promise<ArrayBuffer> => {
  const value = await tauriInvoke()?.(command, args)
  if (value instanceof ArrayBuffer) {
    return value
  }
  // Tauri's fallback channel carries bytes as numbers.
  if (Array.isArray(value)) {
    return Uint8Array.from(value).buffer
  }
  throw new Error(t('The song could not be read'))
}

/** The sound behind a link the shell can play. */
export const songLinkAudio = async (url: string): Promise<Blob> =>
  new Blob([await bytesFrom('song_link_audio', { url })], { type: 'audio/mp4' })

/** Asks for a folder; its songs' names, none when cancelled. */
export const songFolder = async (): Promise<ReadonlyArray<string>> => {
  const names = await tauriInvoke()?.('song_folder')
  return Array.isArray(names) ? names.map(String) : []
}

/** One of the chosen folder's songs. */
export const songFolderFile = async (
  index: number,
  name: string,
): Promise<File> =>
  new File([await bytesFrom('song_folder_file', { index })], name)
