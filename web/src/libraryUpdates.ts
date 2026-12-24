/** The music library's Commands and updates (library.ts). */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Random from 'effect/Random'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'

import type { ChatLine, Media } from './chatFace'
import { OpenLink } from './commands'
import {
  LIBRARY_CHAT,
  type LibraryPanel,
  type LibraryState,
  Playlist,
  REPEATS,
  Song,
  linkIn,
  musicLinkOf,
  musicService,
  playsHere,
  shownSongs,
  songBeside,
  songName,
} from './library'
import {
  deleteSong,
  loadLibrary,
  savePlaylists,
  saveSong,
  songFile,
} from './libraryStore'
import type { Model } from './main'
import { apartFromPage, letGo } from './mediaOpening'
import { type AudioTrack, Message } from './message'
import { DropPictures } from './sendPreviewView'
import {
  songFolder,
  songFolderFile,
  songLinkAudio,
  songLinkDetails,
} from './songLinks'
import { musicType, readTags, smallCover } from './songTags'
import { desktopFailure, fileBytesUrl, linkSites } from './telegram'
import { readBase64 } from './upload'
import { t, tCount } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

/** What the updates need from main.ts. */
export type LibrarySteps = {
  /** Opens a chat, with its account. */
  readonly openChat: ($: Step, chatId: string) => Step
  /** Shows files with a caption before they go to the open chat. */
  readonly preview: ($: Step, files: ReadonlyArray<File>) => Step
  /** Puts a track in the player, from `fraction` of it. */
  readonly play: ($: Step, track: AudioTrack, fraction: number) => Step
  /** A message, in its thread or its chat's profile. */
  readonly lineOf: (
    model: Model,
    chatId: string,
    messageId: string,
  ) => ChatLine | undefined
}

// ── Commands ───────────────────────────────────────────────────────────────

// A cover in the list and the player, sharp on a dense screen.
const COVER_SIDE = 160

const coverOf = async (cover: Blob | undefined): Promise<string> => {
  const small =
    cover === undefined ? undefined : await smallCover(cover, COVER_SIDE)
  return small === undefined
    ? ''
    : `data:image/jpeg;base64,${await readBase64(small.blob)}`
}

/** A file's length in seconds, 0 when the browser cannot tell. */
const lengthOf = (file: Blob): Promise<number> =>
  new Promise(resolve => {
    const url = URL.createObjectURL(file)
    const audio = apartFromPage(document.createElement('audio'))
    const settle = (seconds: number) => {
      clearTimeout(timer)
      letGo(audio)
      URL.revokeObjectURL(url)
      resolve(seconds)
    }
    const timer = setTimeout(() => settle(0), 4_000)
    audio.preload = 'metadata'
    audio.onloadedmetadata = () =>
      settle(Number.isFinite(audio.duration) ? Math.round(audio.duration) : 0)
    audio.onerror = () => settle(0)
    audio.src = url
  })

type Added = {
  songs: Array<Song>
  known: number
  failed: number
  error: string
}

/** Keeps files not in the library yet, one after another. */
const keepFiles = async (
  files: ReadonlyArray<() => Promise<File>>,
  hint?: Pick<Song, 'title' | 'artist' | 'duration'>,
): Promise<Added> => {
  const have = [...(await loadLibrary()).songs]
  const added: Added = { songs: [], known: 0, failed: 0, error: '' }
  for (const read of files) {
    try {
      const file = await read()
      const mime = musicType(file)
      if (mime === '' || file.size === 0) {
        added.failed += 1
        added.error = t('This is not a music file')
        continue
      }
      const tags = await readTags(file, file.name)
      const { title, artist } =
        tags.tagged || hint === undefined || hint.title === '' ? tags : hint
      if (
        have.some(
          song =>
            song.size === file.size &&
            (song.name === file.name ||
              (song.title === title && song.artist === artist)),
        )
      ) {
        added.known += 1
        continue
      }
      const song: Song = {
        id: crypto.randomUUID(),
        kind: 'file',
        title,
        artist,
        album: tags.album,
        duration: (await lengthOf(file)) || (hint?.duration ?? 0),
        cover: await coverOf(tags.cover),
        added: Date.now(),
        name: file.name,
        mime,
        size: file.size,
        url: '',
        plays: true,
      }
      await saveSong(song, file)
      have.push(song)
      added.songs.push(song)
    } catch (error) {
      added.failed += 1
      added.error =
        error instanceof DOMException && error.name === 'QuotaExceededError'
          ? t('There is no space left for more songs')
          : desktopFailure(error)
    }
  }
  return added
}

const addedMessage = (asked: number, work: () => Promise<Added>) =>
  Effect.tryPromise(work).pipe(
    Effect.match({
      onSuccess: added => Message.AddedSongs({ ...added, asked }),
      onFailure: error =>
        Message.AddedSongs({
          songs: [],
          asked,
          known: 0,
          failed: asked,
          error: desktopFailure(error.cause),
        }),
    }),
  )

export const ReadLibrary = Command.make('ReadLibrary', {}, () =>
  Effect.tryPromise(loadLibrary).pipe(
    Effect.match({
      onSuccess: library => Message.LoadedLibrary(library),
      onFailure: error =>
        Message.FailedLibrary({ error: desktopFailure(error.cause) }),
    }),
  ),
)

export const KeepFiles = Command.make(
  'KeepFiles',
  { args: { files: Schema.Array(Schema.instanceOf(File)) } },
  ({ files }) =>
    addedMessage(files.length, () =>
      keepFiles(files.map(file => () => Promise.resolve(file))),
    ),
)

/** Asks for a folder and keeps its songs (the desktop app). */
export const KeepFolder = Command.make('KeepFolder', {}, () =>
  Effect.tryPromise(async () => {
    const names = await songFolder()
    const added = await keepFiles(
      names.map((name, index) => () => songFolderFile(index, name)),
    )
    return { ...added, asked: 0 }
  }).pipe(
    Effect.match({
      // Cancelled, or a folder without music: nothing to say or add.
      onSuccess: added =>
        added.songs.length + added.known + added.failed === 0
          ? Message.ReadSongFolder()
          : Message.AddedSongs(added),
      onFailure: error =>
        Message.FailedLibrary({ error: desktopFailure(error.cause) }),
    }),
  ),
)

/** Keeps a message's music: its bytes, so it outlives the chat. */
export const KeepMessageSong = Command.make(
  'KeepMessageSong',
  {
    args: {
      accountId: Schema.String,
      fileId: Schema.Number,
      mime: Schema.String,
      name: Schema.String,
      duration: Schema.Number,
    },
  },
  ({ accountId, fileId, mime, name, duration }) =>
    addedMessage(1, () =>
      keepFiles(
        [
          async () => {
            const url = await fileBytesUrl(accountId, fileId, mime)
            try {
              const blob = await (await fetch(url)).blob()
              return new File([blob], fileNameOf(name, mime), { type: mime })
            } finally {
              if (url.startsWith('blob:')) {
                URL.revokeObjectURL(url)
              }
            }
          },
        ],
        { ...splitName(name), duration },
      ),
    ),
)

/** "Artist – Title", as a music message is named, taken apart. */
export const splitName = (
  name: string,
): { readonly title: string; readonly artist: string } => {
  const dash = name.indexOf(' – ')
  return dash > 0
    ? { artist: name.slice(0, dash), title: name.slice(dash + 3) }
    : { artist: '', title: name.replace(/\.[a-z0-9]{2,4}$/i, '') }
}

const EXTENSIONS: Record<string, string> = {
  'audio/mpeg': 'mp3',
  'audio/mp3': 'mp3',
  'audio/mp4': 'm4a',
  'audio/x-m4a': 'm4a',
  'audio/aac': 'aac',
  'audio/flac': 'flac',
  'audio/x-flac': 'flac',
  'audio/ogg': 'ogg',
  'audio/opus': 'opus',
  'audio/wav': 'wav',
  'audio/x-wav': 'wav',
}

/** A name for a message's song as a file, with its type's extension. */
export const fileNameOf = (name: string, mime: string): string => {
  const extension = EXTENSIONS[mime.split(';')[0] ?? '']
  return extension === undefined ||
    /\.(mp3|m4a|m4b|aac|flac|ogg|oga|opus|wav)$/i.test(name)
    ? name
    : `${name || 'Audio'}.${extension}`
}

/** Keeps a music link with what its site says of it (the apps). */
export const KeepLink = Command.make(
  'KeepLink',
  { args: { url: Schema.String, title: Schema.String } },
  ({ url, title }) =>
    addedMessage(1, async () => {
      if ((await loadLibrary()).songs.some(song => song.url === url)) {
        return { songs: [], known: 1, failed: 0, error: '' }
      }
      const [details, sites] = await Promise.all([
        songLinkDetails(url).catch(() => undefined),
        linkSites([url]).catch(() => []),
      ])
      const song: Song = {
        id: crypto.randomUUID(),
        kind: 'link',
        title:
          details?.title ||
          title ||
          `${musicService(url) ?? t('Link')}: ${new URL(url).pathname.split('/').filter(Boolean).at(-1) ?? ''}`,
        artist: details?.artist ?? '',
        album: '',
        duration: Math.round(details?.duration ?? 0),
        cover: await coverOf(details?.cover),
        added: Date.now(),
        name: '',
        mime: '',
        size: 0,
        url,
        plays: sites[0] === 'youTube' || sites[0] === 'youTubeMusic',
      }
      await saveSong(song)
      return { songs: [song], known: 0, failed: 0, error: '' }
    }),
)

const quietly = (work: () => Promise<void>) =>
  Effect.tryPromise(work).pipe(
    Effect.match({
      onSuccess: () => Message.CompletedQuietly(),
      onFailure: error =>
        Message.FailedLibrary({ error: desktopFailure(error.cause) }),
    }),
  )

export const SavePlaylists = Command.make(
  'SavePlaylists',
  { args: { playlists: Schema.Array(Playlist) } },
  ({ playlists }) => quietly(() => savePlaylists(playlists)),
)

export const SaveSong = Command.make(
  'SaveSong',
  { args: { song: Song } },
  ({ song }) => quietly(() => saveSong(song)),
)

export const DeleteSong = Command.make(
  'DeleteSong',
  { args: { id: Schema.String } },
  ({ id }) =>
    Effect.tryPromise(() => deleteSong(id)).pipe(
      Effect.match({
        onSuccess: () => Message.RemovedSong({ id }),
        onFailure: error =>
          Message.FailedLibrary({ error: desktopFailure(error.cause) }),
      }),
    ),
)

/** A song's object URL for the player, in place of the last one's. */
export const OpenSong = Command.make(
  'OpenSong',
  { args: { song: Song, revoke: Schema.String } },
  ({ song, revoke }) =>
    Effect.tryPromise(async () => {
      if (revoke !== '') {
        URL.revokeObjectURL(revoke)
      }
      return URL.createObjectURL(
        song.kind === 'file'
          ? await songFile(song)
          : await songLinkAudio(song.url),
      )
    }).pipe(
      Effect.match({
        onSuccess: url => Message.OpenedSong({ id: song.id, url }),
        onFailure: error =>
          Message.FailedSong({
            id: song.id,
            error: desktopFailure(error.cause),
          }),
      }),
    ),
)

/** A song's file, to send it to a chat. */
export const ReadSongToSend = Command.make(
  'ReadSongToSend',
  { args: { song: Song, chatId: Schema.String } },
  ({ song, chatId }) =>
    Effect.tryPromise(() => songFile(song)).pipe(
      Effect.match({
        onSuccess: file => Message.ReadSongToSend({ chatId, file }),
        onFailure: error =>
          Message.FailedLibrary({ error: desktopFailure(error.cause) }),
      }),
    ),
)

/** Shuffles the queue; `first` stays first, '' for any. */
export const ShuffleQueue = Command.make(
  'ShuffleQueue',
  { args: { queue: Schema.Array(Schema.String), first: Schema.String } },
  ({ queue, first }) =>
    Effect.map(Random.shuffle(queue.filter(id => id !== first)), rest =>
      Message.ShuffledQueue({
        queue: first === '' ? rest : [first, ...rest],
      }),
    ),
)

// ── Rules ──────────────────────────────────────────────────────────────────

/** Whether a track is the library's, not a message's. */
export const isSong = (track: Pick<AudioTrack, 'chatId'>): boolean =>
  track.chatId === LIBRARY_CHAT

export const trackOfSong = (song: Song): AudioTrack => ({
  chatId: LIBRARY_CHAT,
  messageId: song.id,
  fileId: 0,
  mime: song.mime,
  duration: song.duration,
  kind: 'audio',
  title: songName(song),
})

/** The library's track after or before one, for the player. */
export const trackBeside = (
  library: LibraryState,
  track: AudioTrack,
  step: number,
): AudioTrack | undefined => {
  const song = songBeside(library, track.messageId, step)
  return song === undefined ? undefined : trackOfSong(song)
}

const change = ($: Step, next: Partial<LibraryState>): Step =>
  $.evolve({ library: library => ({ ...library, ...next }) })

const songIn = (library: LibraryState, id: string): Song | undefined =>
  library.songs.find(song => song.id === id)

/** The song in the player, if one of the library's is. */
export const playingSong = (model: Model): Song | undefined => {
  const track = Option.getOrUndefined(model.audio)?.track
  return track !== undefined && isSong(track)
    ? songIn(model.library, track.messageId)
    : undefined
}

/** Loads the file of the song just put in the player. */
export const loadSong = ($: Step, track: AudioTrack): Step => {
  const { library } = $.model
  const song = songIn(library, track.messageId)
  return song === undefined || library.source.id === song.id
    ? $
    : change($, { source: { id: '', url: '' } }).run(
        OpenSong.make({ song, revoke: library.source.url }),
      )
}

const read = ($: Step): Step =>
  $.model.library.loaded ? $ : $.run(ReadLibrary.make())

/** Opens the library; from the attach menu, `sendTo` is the open chat. */
export const openLibrary = ($: Step, sendTo?: string): Step =>
  read(
    change($, {
      open: true,
      query: '',
      panel: Option.none(),
      sendTo: Option.fromNullishOr(sendTo),
    }).evolve({ menuOpen: false, attachMenu: Option.none() }),
  )

const adding = ($: Step, count: number): Step =>
  change($, { adding: $.model.library.adding + count, panel: Option.none() })

const addedNotice = (message: Of<'AddedSongs'>): string => {
  const { songs, known, failed, error } = message
  const [song] = songs
  if (song === undefined) {
    return failed > 0
      ? t('Could not add to the library: {error}', { error })
      : known > 1
        ? t('These songs are in your library already')
        : t('This is in your library already')
  }
  const added =
    songs.length === 1
      ? t('Added to your library: {song}', { song: songName(song) })
      : tCount(
          songs.length,
          'Added {count} song to your library',
          'Added {count} songs to your library',
        )
  return failed > 0
    ? t('{added}; {failed} could not be added', { added, failed })
    : added
}

/** Files or a message's music, as the page's messages say it. */
export const isMusic = (media: Media | undefined): media is Media =>
  media !== undefined &&
  (media.kind === 'audio' ||
    (media.kind === 'document' &&
      musicType({ name: media.name, type: media.mime }) !== ''))

// ── Updates ────────────────────────────────────────────────────────────────

export const libraryUpdates = (steps: LibrarySteps) => {
  /** Sends a song to a chat: its file through the preview, a link as text
   *  in the composer. */
  const send = ($: Step, song: Song, chatId: string): Step => {
    const closed = change($, {
      open: false,
      panel: Option.none(),
      sendTo: Option.none(),
    })
    const opened = Option.contains($.model.maybeOpenChatId, chatId)
      ? closed
      : steps.openChat(closed, chatId)
    return song.kind === 'link'
      ? opened.evolve({
          draft: draft =>
            draft.trim() === '' ? song.url : `${draft.trimEnd()}\n${song.url}`,
        })
      : opened.run(ReadSongToSend.make({ song, chatId }))
  }

  const play = ($: Step, song: Song): Step =>
    steps.play($, trackOfSong(song), 0)

  /** Plays a song, then the rest of the list it is in. */
  const playIn = (
    $: Step,
    song: Song | undefined,
    list: ReadonlyArray<Song>,
  ): Step => {
    const queue = list.filter(playsHere).map(({ id }) => id)
    const { shuffle } = $.model.library
    if (shuffle) {
      return (song === undefined ? $ : play(change($, { queue }), song)).run(
        ShuffleQueue.make({ queue, first: song?.id ?? '' }),
      )
    }
    const first = song ?? list.find(playsHere)
    return first === undefined ? $ : play(change($, { queue }), first)
  }

  const withPlaylists = (
    $: Step,
    playlists: ReadonlyArray<Playlist>,
    next: Partial<LibraryState> = {},
  ): Step =>
    change($, { ...next, playlists }).run(SavePlaylists.make({ playlists }))

  return {
    ClickedLibrary: ($: Step): Step => openLibrary($),
    ClosedLibrary: ($: Step): Step =>
      change($, { open: false, panel: Option.none(), sendTo: Option.none() }),
    // What was added while the library was being read is in it already, or
    // is kept.
    LoadedLibrary: ($: Step, { songs, playlists }: Of<'LoadedLibrary'>): Step =>
      change($, {
        loaded: true,
        songs: [
          ...songs,
          ...$.model.library.songs.filter(
            song => !songs.some(({ id }) => id === song.id),
          ),
        ],
        playlists,
      }),
    FailedLibrary: ($: Step, { error }: Of<'FailedLibrary'>): Step =>
      $.evolve({ notice: t('Music library: {error}', { error }) }),
    UpdatedLibraryQuery: (
      $: Step,
      { value }: Of<'UpdatedLibraryQuery'>,
    ): Step => change($, { query: value }),
    ChoseLibrarySort: ($: Step, { sort }: Of<'ChoseLibrarySort'>): Step =>
      change($, { sort }),
    ChosePlaylist: ($: Step, { id }: Of<'ChosePlaylist'>): Step =>
      change($, { playlist: id }),
    OpenedLibraryPanel: ($: Step, { panel }: Of<'OpenedLibraryPanel'>): Step =>
      change($, { panel: Option.some<LibraryPanel>(panel) }),
    ClosedLibraryPanel: ($: Step): Step => change($, { panel: Option.none() }),

    ChoseSongFiles: ($: Step, { files }: Of<'ChoseSongFiles'>): Step =>
      files.length === 0
        ? $
        : adding($, files.length).run(KeepFiles.make({ files })),
    ClickedAddFolder: ($: Step): Step => $.run(KeepFolder.make()),
    ReadSongFolder: ($: Step): Step => $,
    SubmittedSongLink: ($: Step): Step => {
      const panel = Option.getOrUndefined($.model.library.panel)
      if (panel?._tag !== 'Link') {
        return $
      }
      const url = linkIn(panel.value)
      return url === ''
        ? $.evolve({ notice: t('This is not a link') })
        : musicService(url) === undefined
          ? $.evolve({
              notice: t(
                'Links to YouTube, YouTube Music, Spotify, SoundCloud, Apple Music, Deezer, Tidal and Bandcamp can be added',
              ),
            })
          : adding($, 1).run(KeepLink.make({ url, title: '' }))
    },
    ClickedKeepSong: (
      $: Step,
      { chatId, messageId }: Of<'ClickedKeepSong'>,
    ): Step => {
      const closed = $.evolve({ messageMenu: Option.none() })
      const media = steps.lineOf($.model, chatId, messageId)?.media
      return !isMusic(media) || $.model.selectedAccountId === ''
        ? closed
        : adding(closed, 1)
            .evolve({ notice: t('Adding to your library…') })
            .run(
              KeepMessageSong.make({
                accountId: $.model.selectedAccountId,
                fileId: media.fileId,
                mime: musicType({ name: media.name, type: media.mime }),
                name: media.name,
                duration: media.duration,
              }),
            )
    },
    ClickedKeepLink: (
      $: Step,
      { chatId, messageId, url }: Of<'ClickedKeepLink'>,
    ): Step => {
      const line = steps.lineOf($.model, chatId, messageId)
      const closed = $.evolve({ messageMenu: Option.none() })
      return line === undefined || musicLinkOf(line) !== url
        ? closed
        : adding(closed, 1)
            .evolve({ notice: t('Adding to your library…') })
            .run(KeepLink.make({ url, title: line.linkPreview?.title ?? '' }))
    },
    AddedSongs: ($: Step, message: Of<'AddedSongs'>): Step => {
      const { library } = $.model
      const list = library.playlists.find(({ id }) => id === library.playlist)
      const next = change($, {
        adding: Math.max(0, library.adding - message.asked),
        songs: [...library.songs, ...message.songs],
      }).evolve({ notice: addedNotice(message) })
      // Added while a playlist is shown: they go in it too.
      return list === undefined || !library.open || message.songs.length === 0
        ? next
        : withPlaylists(
            next,
            library.playlists.map(item =>
              item.id === list.id
                ? {
                    ...item,
                    songs: [
                      ...item.songs,
                      ...message.songs.map(({ id }) => id),
                    ],
                  }
                : item,
            ),
          )
    },

    SubmittedPlaylist: ($: Step): Step => {
      const { panel, playlists } = $.model.library
      const open = Option.getOrUndefined(panel)
      const name = open?._tag === 'NewPlaylist' ? open.value.trim() : ''
      if (open?._tag !== 'NewPlaylist' || name === '') {
        return $
      }
      // Its number is one more than the highest: ids are never used twice.
      const id = `p${Math.max(0, ...playlists.map(item => Number(item.id.slice(1)) || 0)) + 1}`
      const songs = open.song === '' ? [] : [open.song]
      return withPlaylists($, [...playlists, { id, name, songs }], {
        panel: Option.none(),
        ...(open.song === '' ? { playlist: id } : {}),
      })
    },
    ToggledInPlaylist: (
      $: Step,
      { playlist, song }: Of<'ToggledInPlaylist'>,
    ): Step =>
      withPlaylists(
        $,
        $.model.library.playlists.map(item =>
          item.id !== playlist
            ? item
            : {
                ...item,
                songs: item.songs.includes(song)
                  ? item.songs.filter(id => id !== song)
                  : [...item.songs, song],
              },
        ),
      ),
    SubmittedSongName: ($: Step): Step => {
      const { panel, songs } = $.model.library
      const open = Option.getOrUndefined(panel)
      const song =
        open?._tag === 'Rename' ? songIn($.model.library, open.id) : undefined
      if (
        open?._tag !== 'Rename' ||
        song === undefined ||
        open.title.trim() === ''
      ) {
        return $
      }
      const named = {
        ...song,
        title: open.title.trim(),
        artist: open.artist.trim(),
      }
      return change($, {
        panel: Option.none(),
        songs: songs.map(item => (item.id === song.id ? named : item)),
      }).run(SaveSong.make({ song: named }))
    },
    ConfirmedRemoveSong: ($: Step, { id }: Of<'ConfirmedRemoveSong'>): Step =>
      change($, { panel: Option.none() }).run(DeleteSong.make({ id })),
    RemovedSong: ($: Step, { id }: Of<'RemovedSong'>): Step => {
      const { library } = $.model
      const stopped =
        playingSong($.model)?.id === id ? $.evolve({ audio: Option.none() }) : $
      const next = change(stopped, {
        songs: library.songs.filter(song => song.id !== id),
        queue: library.queue.filter(item => item !== id),
      })
      return library.playlists.some(({ songs }) => songs.includes(id))
        ? withPlaylists(
            next,
            library.playlists.map(item => ({
              ...item,
              songs: item.songs.filter(song => song !== id),
            })),
          )
        : next
    },
    ConfirmedRemovePlaylist: (
      $: Step,
      { id }: Of<'ConfirmedRemovePlaylist'>,
    ): Step =>
      withPlaylists(
        $,
        $.model.library.playlists.filter(item => item.id !== id),
        { panel: Option.none(), playlist: '' },
      ),

    ClickedSong: ($: Step, { id }: Of<'ClickedSong'>): Step => {
      const { library } = $.model
      const song = songIn(library, id)
      if (song === undefined) {
        return $
      }
      if (Option.isSome(library.sendTo)) {
        return send($, song, library.sendTo.value)
      }
      if (!playsHere(song)) {
        return $.run(OpenLink.make({ url: song.url }))
      }
      // The song in the player: play or pause.
      return playingSong($.model)?.id === id
        ? $.evolve({
            audio: audio =>
              Option.map(audio, player => ({
                ...player,
                playing: !player.playing,
              })),
          })
        : playIn($, song, shownSongs(library))
    },
    ClickedPlayAll: ($: Step): Step =>
      playIn($, undefined, shownSongs($.model.library)),
    ClickedPlayNext: ($: Step, { id }: Of<'ClickedPlayNext'>): Step => {
      const { library } = $.model
      const song = songIn(library, id)
      const current = playingSong($.model)
      if (song === undefined || current === undefined || current.id === id) {
        return song === undefined ? $ : playIn($, song, [song])
      }
      const queue = library.queue.filter(item => item !== id)
      const at = queue.indexOf(current.id) + 1
      return change($, {
        panel: Option.none(),
        queue: [...queue.slice(0, at), id, ...queue.slice(at)],
      }).evolve({ notice: t('Plays next: {song}', { song: songName(song) }) })
    },
    ClickedShuffle: ($: Step): Step => {
      const { library } = $.model
      const current = playingSong($.model)
      const next = change($, { shuffle: !library.shuffle })
      if (current === undefined) {
        return next
      }
      // Off: the queue goes back to the library's order.
      return library.shuffle
        ? change(next, {
            queue: shownSongs({ ...library, query: '' })
              .map(({ id }) => id)
              .filter(id => library.queue.includes(id)),
          })
        : next.run(
            ShuffleQueue.make({ queue: library.queue, first: current.id }),
          )
    },
    ShuffledQueue: ($: Step, { queue }: Of<'ShuffledQueue'>): Step => {
      const next = change($, { queue })
      const current = playingSong($.model)
      const first = songIn($.model.library, queue[0] ?? '')
      return first === undefined || current?.id === first.id
        ? next
        : play(next, first)
    },
    ClickedRepeat: ($: Step): Step =>
      change($, {
        repeat:
          REPEATS[
            (REPEATS.indexOf($.model.library.repeat) + 1) % REPEATS.length
          ] ?? 'off',
      }),
    OpenedSong: ($: Step, { id, url }: Of<'OpenedSong'>): Step =>
      // Skipped while it loaded: it must not replace the one playing now.
      playingSong($.model)?.id === id
        ? change($, { source: { id, url } })
        : $.run(DropPictures.make({ urls: [url] })),
    FailedSong: ($: Step, { id, error }: Of<'FailedSong'>): Step =>
      playingSong($.model)?.id === id
        ? $.evolve({
            audio: Option.none(),
            notice: t('Could not play: {error}', { error }),
          })
        : $,
    ClickedOpenSongLink: ($: Step, { id }: Of<'ClickedOpenSongLink'>): Step => {
      const song = songIn($.model.library, id)
      const closed = change($, { panel: Option.none() })
      return song === undefined || song.url === ''
        ? closed
        : closed.run(OpenLink.make({ url: song.url }))
    },

    ChoseSongChat: ($: Step, { id, chatId }: Of<'ChoseSongChat'>): Step => {
      const song = songIn($.model.library, id)
      return song === undefined ? $ : send($, song, chatId)
    },
    ReadSongToSend: ($: Step, { chatId, file }: Of<'ReadSongToSend'>): Step =>
      // Another chat was opened meanwhile: nothing goes there by mistake.
      Option.contains($.model.maybeOpenChatId, chatId)
        ? steps.preview($, [file])
        : $,
  }
}

/** What Android's Back closes: what is open over the list, then the library. */
export const libraryBack = (model: Model): Option.Option<Message> =>
  !model.library.open
    ? Option.none()
    : Option.some(
        Option.isSome(model.library.panel)
          ? Message.ClosedLibraryPanel()
          : Message.ClosedLibrary(),
      )
