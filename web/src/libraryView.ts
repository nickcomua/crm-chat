/** The music library's dialog (library.ts). */
import * as Option from 'effect/Option'
import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { durationLabel, sizeLabel } from './chatFace'
import { shownAccounts } from './duplicates'
import {
  attachIcon,
  closeIcon,
  downloadIcon,
  editIcon,
  fileIcon,
  forwardIcon,
  linkIcon,
  moreIcon,
  musicIcon,
  nextTrackIcon,
  pauseIcon,
  playIcon,
  plusIcon,
  queueIcon,
  repeatIcon,
  searchIcon,
  selectIcon,
  shuffleIcon,
  trashIcon,
} from './icons'
import {
  type LibraryPanel,
  type LibraryState,
  SORTS,
  type Song,
  librarySize,
  musicService,
  playsHere,
  shownSongs,
  songName,
} from './library'
import { playingSong } from './libraryUpdates'
import type { Model } from './main'
import { avatar } from './mediaView'
import { Message } from './message'
import { byOrder } from './overlays'
import { SIDE_SCROLL } from './sideScroll'

type H = Html.H<Message>

const iconButton =
  'flex size-9 shrink-0 cursor-pointer items-center justify-center rounded-full border-0 bg-transparent p-0 text-tg-muted hover:bg-tg-hover disabled:cursor-default disabled:opacity-35'
const textButton =
  'cursor-pointer rounded-lg border-0 bg-transparent px-3 py-2 text-[14px] font-semibold uppercase text-tg-primary hover:bg-tg-hover disabled:opacity-50'
const chip =
  'flex h-8 shrink-0 cursor-pointer items-center gap-1.5 rounded-full border-0 px-3 text-[13.5px] font-medium hover:bg-tg-hover'
const field =
  'w-full rounded-lg border-2 border-tg-border bg-transparent px-3 py-2 text-[16px] text-tg-text outline-none placeholder:text-tg-muted focus:border-tg-primary'

const show = (panel: LibraryPanel) => Message.OpenedLibraryPanel({ panel })

const cover = (song: Song, h: H) =>
  song.cover === ''
    ? h.span
        .class(
          'flex size-11 shrink-0 items-center justify-center rounded-lg bg-tg-primary text-white',
        )
        .children(song.kind === 'link' ? linkIcon(h) : musicIcon(h))
    : h.img
        .class('size-11 shrink-0 rounded-lg object-cover')
        .attrs({ src: song.cover, alt: '', draggable: 'false' })

const songDetail = (song: Song): string =>
  [
    song.artist,
    song.kind === 'link' ? (musicService(song.url) ?? 'Link') : '',
    song.duration > 0 ? durationLabel(song.duration) : '',
  ]
    .filter(part => part !== '')
    .join(' · ')

/** A song's row: a tap plays it (or sends it, from the attach menu). */
const songRow = (model: Model, song: Song, h: H) => {
  const { sendTo } = model.library
  const picking = Option.isSome(sendTo)
  const current = !picking && playingSong(model)?.id === song.id
  const playing = current && Option.exists(model.audio, audio => audio.playing)
  const verb = picking
    ? 'Send'
    : playing
      ? 'Pause'
      : playsHere(song)
        ? 'Play'
        : 'Open'
  return h.li
    .key(song.id)
    .class('tg-song flex items-center rounded-xl hover:bg-tg-hover')
    .children(
      h.button
        .class(
          'flex min-w-0 flex-1 cursor-pointer items-center gap-3 border-0 bg-transparent px-2 py-1.5 text-left text-tg-text',
        )
        .attrs({
          type: 'button',
          'aria-label': `${verb} ${songName(song)}`,
          ...(current ? { 'aria-current': 'true' } : {}),
        })
        .on('click', Message.ClickedSong({ id: song.id }))
        .children(
          h.span
            .class('relative flex shrink-0')
            .children(
              cover(song, h),
              current
                ? h.span
                    .class(
                      'absolute inset-0 flex items-center justify-center rounded-lg bg-black/50 text-white',
                    )
                    .children(playing ? pauseIcon(h) : playIcon(h))
                : null,
            ),
          h.span
            .class('flex min-w-0 flex-1 flex-col')
            .children(
              h.span
                .class(
                  `truncate text-[15px] font-medium ${current ? 'text-tg-primary' : ''}`,
                )
                .children(song.title),
              h.span
                .class('truncate text-[13px] text-tg-muted')
                .children(songDetail(song)),
            ),
        ),
      picking
        ? null
        : h.button
            .class(`${iconButton} mr-1`)
            .attrs({
              type: 'button',
              'aria-label': `More for ${songName(song)}`,
              'aria-haspopup': 'menu',
            })
            .on('click', show({ _tag: 'Song', id: song.id }))
            .children(moreIcon(h)),
    )
}

/** A label around a hidden input: the shell's own file picker. */
const filePicker = (
  label: string,
  icon: View.Input<Message>,
  className: string,
  chose: (files: ReadonlyArray<File>) => Message,
  h: H,
) =>
  h.label.class(`${className} focus-within:bg-tg-hover`).children(
    icon,
    label,
    h.input
      .class('sr-only')
      .attrs({
        type: 'file',
        multiple: '',
        accept: 'audio/*',
        'aria-label': label,
        'data-songs': '',
      })
      .on('change', ({ files }) => chose(files)),
  )

const SORT_LABEL = { added: 'Newest', title: 'Title', artist: 'Artist' }
const REPEAT_LABEL = {
  off: 'Repeat: off',
  all: 'Repeat: all',
  one: 'Repeat: one song',
}

const toggle = (
  label: string,
  icon: View.Input<Message>,
  on: boolean,
  message: Message,
  h: H,
) =>
  h.button
    .class(`${iconButton} ${on ? 'text-tg-primary' : ''}`)
    .attrs({
      type: 'button',
      title: label,
      'aria-label': label,
      'aria-pressed': on ? 'true' : 'false',
    })
    .on('click', message)
    .children(icon)

/** Playlists as chips, "All songs" first. */
const playlistChips = (library: LibraryState, h: H) =>
  h.div
    .class(`flex shrink-0 gap-1.5 overflow-x-auto px-3 pb-2 ${SIDE_SCROLL}`)
    .attrs({ role: 'group', 'aria-label': 'Playlists' })
    .children(
      ...[{ id: '', name: 'All songs' }, ...library.playlists].map(
        ({ id, name }) =>
          h.button
            .key(`playlist-${id}`)
            .class(
              `${chip} ${library.playlist === id ? 'bg-tg-primary text-tg-primary-text' : 'bg-tg-hover text-tg-text'}`,
            )
            .attrs({
              type: 'button',
              'aria-pressed': library.playlist === id ? 'true' : 'false',
            })
            .on('click', Message.ChosePlaylist({ id }))
            .children(name),
      ),
      h.button
        .key('new')
        .class(`${chip} bg-transparent text-tg-primary`)
        .attrs({ type: 'button', 'aria-label': 'New playlist' })
        .on('click', show({ _tag: 'NewPlaylist', value: '', song: '' }))
        .children(plusIcon(h), 'Playlist'),
    )

const addButtons = (model: Model, h: H) =>
  h.div
    .class(`flex shrink-0 gap-1.5 overflow-x-auto px-3 pb-2 ${SIDE_SCROLL}`)
    .children(
      filePicker(
        'Add from device',
        fileIcon(h),
        `${chip} bg-tg-hover text-tg-text`,
        files => Message.ChoseSongFiles({ files }),
        h,
      ),
      // The desktop app's own folder dialog; phones have no such picker.
      model.inApp && !model.androidApp
        ? h.button
            .class(`${chip} bg-tg-hover text-tg-text`)
            .attrs({ type: 'button' })
            .on('click', Message.ClickedAddFolder())
            .children(downloadIcon(h), 'Add a folder')
        : null,
      h.button
        .class(`${chip} bg-tg-hover text-tg-text`)
        .attrs({ type: 'button' })
        .on('click', show({ _tag: 'Link', value: '' }))
        .children(linkIcon(h), 'Add a link'),
    )

const playControls = (
  library: LibraryState,
  songs: ReadonlyArray<Song>,
  h: H,
) =>
  h.div.class('flex shrink-0 items-center gap-0.5 px-3 pb-1').children(
    h.button
      .class(textButton)
      .attrs({ type: 'button' })
      .disabled(!songs.some(playsHere))
      .on('click', Message.ClickedPlayAll())
      .children('Play all'),
    toggle(
      'Shuffle',
      shuffleIcon(h),
      library.shuffle,
      Message.ClickedShuffle(),
      h,
    ),
    toggle(
      REPEAT_LABEL[library.repeat],
      h.span
        .class('relative flex')
        .children(
          repeatIcon(h),
          library.repeat === 'one'
            ? h.span
                .class('absolute -top-1 -right-1.5 text-[10px] font-bold')
                .children('1')
            : null,
        ),
      library.repeat !== 'off',
      Message.ClickedRepeat(),
      h,
    ),
    h.button
      .class(iconButton)
      .attrs({ type: 'button', title: 'Up next', 'aria-label': 'Up next' })
      .on('click', show({ _tag: 'Queue' }))
      .children(queueIcon(h)),
    h.span.class('flex-1'),
    library.playlist === ''
      ? null
      : h.button
          .class(iconButton)
          .attrs({
            type: 'button',
            title: 'Delete playlist',
            'aria-label': 'Delete playlist',
          })
          .on('click', show({ _tag: 'RemovePlaylist', id: library.playlist }))
          .children(trashIcon(h)),
    h.div
      .class('flex')
      .attrs({ role: 'group', 'aria-label': 'Sort by' })
      .children(
        ...SORTS.map(sort =>
          h.button
            .key(sort)
            .class(
              `cursor-pointer rounded-lg border-0 bg-transparent px-2 py-1.5 text-[13px] hover:bg-tg-hover ${library.sort === sort ? 'font-semibold text-tg-primary' : 'text-tg-muted'}`,
            )
            .attrs({
              type: 'button',
              'aria-pressed': library.sort === sort ? 'true' : 'false',
            })
            .on('click', Message.ChoseLibrarySort({ sort }))
            .children(SORT_LABEL[sort]),
        ),
      ),
  )

const emptyText = (library: LibraryState): string =>
  !library.loaded
    ? 'Opening your library…'
    : library.query.trim() !== ''
      ? 'Nothing found'
      : library.playlist !== ''
        ? 'No songs in this playlist yet'
        : 'No music yet. Add songs from this device, a link, or a message’s menu.'

/** The library over the page, and what is open over it. */
export const libraryDialog = (model: Model, h: H) => {
  const { library } = model
  if (!library.open) {
    return null
  }
  const picking = Option.isSome(library.sendTo)
  const songs = shownSongs(library)
  const title = picking ? 'Send music' : 'Music'
  return h.div
    .class(
      'fixed inset-0 z-90 flex items-center justify-center bg-black/45 sm:p-4',
    )
    .children(
      h.div
        .class(
          'tg-library animate-menu-in flex h-full w-full flex-col overflow-hidden bg-tg-panel text-tg-text shadow-[0_0.25rem_1.5rem_rgba(0,0,0,0.4)] sm:h-[min(44rem,90dvh)] sm:max-w-[34rem] sm:rounded-2xl',
        )
        .attrs({ role: 'dialog', 'aria-modal': 'true', 'aria-label': title })
        .children(
          h.div
            .class('flex shrink-0 items-center gap-2 px-3 py-2')
            .children(
              h.button
                .class(iconButton)
                .attrs({ type: 'button', 'aria-label': 'Close music' })
                .on('click', Message.ClosedLibrary())
                .children(closeIcon(h)),
              h.h2
                .class('m-0 flex-1 truncate text-[18px] font-semibold')
                .children(title),
              library.adding > 0
                ? h.span
                    .class('px-2 text-[13px] text-tg-muted')
                    .attr('role', 'status')
                    .children('Adding…')
                : null,
            ),
          h.div.class('relative mx-3 mb-2 shrink-0').children(
            h.span
              .class(
                'pointer-events-none absolute top-1/2 left-3 -translate-y-1/2 text-tg-muted',
              )
              .children(searchIcon(h)),
            h.input
              .class(
                'w-full rounded-full border-2 border-transparent bg-tg-hover py-[0.4rem] pr-4 pl-10 text-[16px] text-tg-text outline-none placeholder:text-tg-muted focus:border-tg-primary',
              )
              .attrs({
                type: 'search',
                placeholder: 'Search music',
                'aria-label': 'Search music',
              })
              .value(library.query)
              .on('input', ({ value }) =>
                Message.UpdatedLibraryQuery({ value }),
              ),
          ),
          picking
            ? h.div
                .class('flex shrink-0 px-3 pb-2')
                .children(
                  filePicker(
                    'Choose from device',
                    attachIcon(h),
                    `${chip} bg-tg-hover text-tg-text`,
                    files => Message.ChoseAttachment({ files }),
                    h,
                  ),
                )
            : addButtons(model, h),
          playlistChips(library, h),
          picking ? null : playControls(library, songs, h),
          songs.length === 0
            ? h.div
                .class(
                  'flex flex-1 items-center justify-center px-8 text-center text-[14.5px] text-tg-muted',
                )
                .children(emptyText(library))
            : h.ul
                .class(
                  'm-0 min-h-0 flex-1 list-none overflow-y-auto p-0 px-1.5 pb-2',
                )
                .attr('aria-label', 'Songs')
                .children(...songs.map(song => songRow(model, song, h))),
          h.div
            .class(
              'tg-library-size shrink-0 border-t border-tg-border px-4 py-2 text-[12.5px] text-tg-muted',
            )
            .children(
              `${library.songs.length} ${library.songs.length === 1 ? 'song' : 'songs'} · ${sizeLabel(librarySize(library))} on this device`,
            ),
        ),
      panelView(model, h),
    )
}

// ── What is open over the list ─────────────────────────────────────────────

const sheet = (
  label: string,
  h: H,
  ...body: ReadonlyArray<View.Input<Message>>
) =>
  h.div
    .key(`panel-${label}`)
    .class(
      'fixed inset-0 z-100 flex items-center justify-center bg-black/45 p-4',
    )
    .children(
      h.button
        .class('absolute inset-0 cursor-default border-0 bg-transparent p-0')
        .attrs({
          type: 'button',
          'aria-label': 'Close this',
          tabindex: '-1',
        })
        .on('click', Message.ClosedLibraryPanel()),
      h.div
        .class(
          'tg-library-panel animate-menu-in relative flex max-h-[85dvh] w-full max-w-[22rem] flex-col rounded-2xl bg-tg-panel p-4 text-tg-text shadow-[0_0.25rem_1.5rem_rgba(0,0,0,0.4)]',
        )
        .attrs({ role: 'dialog', 'aria-modal': 'true', 'aria-label': label })
        .children(...body),
    )

const heading = (text: string, h: H) =>
  h.h2.class('m-0 mb-3 truncate text-[17px] font-semibold').children(text)

const buttons = (
  done: string,
  message: Message,
  h: H,
  look: 'plain' | 'danger' = 'plain',
) =>
  h.div.class('mt-3 flex shrink-0 justify-end gap-1').children(
    h.button
      .class(textButton)
      .attrs({ type: 'button' })
      .on('click', Message.ClosedLibraryPanel())
      .children('Cancel'),
    h.button
      .class(`${textButton} ${look === 'danger' ? 'text-tg-danger' : ''}`)
      .attrs({ type: 'button' })
      .on('click', message)
      .children(done),
  )

const textField = (
  label: string,
  value: string,
  input: (value: string) => Message,
  h: H,
  type = 'text',
) =>
  h.input
    .class(`${field} mb-2`)
    .attrs({
      type,
      placeholder: label,
      'aria-label': label,
      autocomplete: 'off',
    })
    .value(value)
    .on('input', event => input(event.value))

const row = (
  label: string,
  icon: View.Input<Message>,
  message: Message,
  h: H,
  danger = false,
) =>
  h.button
    .class(
      `flex w-full cursor-pointer items-center gap-4 rounded-lg border-0 bg-transparent px-3 py-2.5 text-left text-[15px] hover:bg-tg-hover ${danger ? 'text-tg-danger' : 'text-tg-text'}`,
    )
    .attrs({ type: 'button', role: 'menuitem' })
    .on('click', message)
    .children(
      h.span
        .class(`flex shrink-0 ${danger ? 'text-tg-danger' : 'text-tg-muted'}`)
        .children(icon),
      label,
    )

const songMenu = (model: Model, song: Song, h: H) => {
  const { id } = song
  return sheet(
    'Song menu',
    h,
    heading(songName(song), h),
    h.div.attrs({ role: 'menu', 'aria-label': songName(song) }).children(
      playsHere(song) && playingSong(model) !== undefined
        ? row('Play next', nextTrackIcon(h), Message.ClickedPlayNext({ id }), h)
        : null,
      song.kind === 'link'
        ? row(
            `Open in ${musicService(song.url) ?? 'its app'}`,
            linkIcon(h),
            Message.ClickedOpenSongLink({ id }),
            h,
          )
        : null,
      row(
        'Send to chat',
        forwardIcon(h),
        show({ _tag: 'Send', id, query: '' }),
        h,
      ),
      row('Playlists', queueIcon(h), show({ _tag: 'Playlists', id }), h),
      row(
        'Rename',
        editIcon(h),
        show({
          _tag: 'Rename',
          id,
          title: song.title,
          artist: song.artist,
        }),
        h,
      ),
      row('Remove', trashIcon(h), show({ _tag: 'Remove', id }), h, true),
    ),
    h.div
      .class('px-3 pt-2 text-[12.5px] text-tg-muted')
      .children(
        song.kind === 'link'
          ? 'A link: its music is not kept here'
          : `${song.name} · ${sizeLabel(song.size)}`,
      ),
  )
}

const playlistsOf = (library: LibraryState, song: Song, h: H) =>
  sheet(
    'Playlists',
    h,
    heading(`Playlists with “${song.title}”`, h),
    h.div.class('min-h-0 overflow-y-auto').children(
      ...library.playlists.map(playlist => {
        const inside = playlist.songs.includes(song.id)
        return h.button
          .key(playlist.id)
          .class(
            'flex w-full cursor-pointer items-center gap-4 rounded-lg border-0 bg-transparent px-3 py-2.5 text-left text-[15px] text-tg-text hover:bg-tg-hover',
          )
          .attrs({
            type: 'button',
            role: 'checkbox',
            'aria-checked': inside ? 'true' : 'false',
          })
          .on(
            'click',
            Message.ToggledInPlaylist({
              playlist: playlist.id,
              song: song.id,
            }),
          )
          .children(
            h.span
              .class(
                `flex shrink-0 ${inside ? 'text-tg-primary' : 'text-tg-muted opacity-40'}`,
              )
              .children(selectIcon(h)),
            playlist.name,
          )
      }),
      row(
        'New playlist',
        plusIcon(h),
        show({ _tag: 'NewPlaylist', value: '', song: song.id }),
        h,
      ),
    ),
    h.div
      .class('mt-3 flex justify-end')
      .children(
        h.button
          .class(textButton)
          .attrs({ type: 'button' })
          .on('click', Message.ClosedLibraryPanel())
          .children('Done'),
      ),
  )

/** Every account's chats: a song goes to any network. */
const chatPicker = (model: Model, song: Song, query: string, h: H) => {
  const needle = query.trim().toLowerCase()
  const chats = shownAccounts(model)
    .flatMap(account => account.chats)
    .filter(chat => chat.title.toLowerCase().includes(needle))
    .sort(byOrder(model))
  return sheet(
    'Send to',
    h,
    heading(`Send “${song.title}” to…`, h),
    textField(
      'Search chats',
      query,
      value => show({ _tag: 'Send', id: song.id, query: value }),
      h,
      'search',
    ),
    h.div.class('min-h-0 overflow-y-auto').children(
      ...(chats.length === 0
        ? [
            h.div
              .class('px-3 py-6 text-center text-[14px] text-tg-muted')
              .children('No chats'),
          ]
        : chats.map(chat =>
            h.button
              .key(chat.id)
              .class(
                'flex w-full cursor-pointer items-center gap-3 rounded-xl border-0 bg-transparent px-2.5 py-2 text-left text-tg-text hover:bg-tg-hover',
              )
              .attrs({ type: 'button', 'aria-label': `Send to ${chat.title}` })
              .on(
                'click',
                Message.ChoseSongChat({ id: song.id, chatId: chat.id }),
              )
              .children(
                avatar(model, chat, 'size-10 text-sm', h),
                h.span
                  .class('truncate text-[15px] font-medium')
                  .children(chat.title),
              ),
          )),
    ),
  )
}

/** What plays now and after it. */
const upNext = (model: Model, h: H) => {
  const { library } = model
  const current = playingSong(model)
  const songs = library.queue.flatMap(
    id => library.songs.find(song => song.id === id) ?? [],
  )
  const from = songs.findIndex(song => song.id === current?.id)
  const left = current === undefined ? [] : songs.slice(from)
  return sheet(
    'Up next',
    h,
    heading('Up next', h),
    left.length === 0
      ? h.div
          .class('py-6 text-center text-[14px] text-tg-muted')
          .children('Nothing is playing')
      : h.ul
          .class('m-0 min-h-0 list-none overflow-y-auto p-0')
          .children(...left.map(song => songRow(model, song, h))),
  )
}

const panelView = (model: Model, h: H) => {
  const { library } = model
  const panel = Option.getOrUndefined(library.panel)
  if (panel === undefined) {
    return null
  }
  if (panel._tag === 'Link') {
    return sheet(
      'Add a link',
      h,
      heading('Add a link', h),
      textField(
        'Link to a song',
        panel.value,
        value => show({ _tag: 'Link', value }),
        h,
        'url',
      ),
      h.p
        .class('m-0 text-[13px] text-tg-muted')
        .children(
          'YouTube, YouTube Music, Spotify, SoundCloud, Apple Music, Deezer, Tidal or Bandcamp. The link is kept, not its music.',
        ),
      buttons('Add', Message.SubmittedSongLink(), h),
    )
  }
  if (panel._tag === 'NewPlaylist') {
    return sheet(
      'New playlist',
      h,
      heading('New playlist', h),
      textField(
        'Playlist name',
        panel.value,
        value => show({ ...panel, value }),
        h,
      ),
      buttons('Create', Message.SubmittedPlaylist(), h),
    )
  }
  if (panel._tag === 'Queue') {
    return upNext(model, h)
  }
  if (panel._tag === 'RemovePlaylist') {
    return sheet(
      'Delete playlist',
      h,
      heading('Delete this playlist?', h),
      h.p
        .class('m-0 text-[14px] text-tg-muted')
        .children('Its songs stay in your library.'),
      buttons(
        'Delete',
        Message.ConfirmedRemovePlaylist({ id: panel.id }),
        h,
        'danger',
      ),
    )
  }
  const song = library.songs.find(({ id }) => id === panel.id)
  if (song === undefined) {
    return null
  }
  switch (panel._tag) {
    case 'Song':
      return songMenu(model, song, h)
    case 'Playlists':
      return playlistsOf(library, song, h)
    case 'Send':
      return chatPicker(model, song, panel.query, h)
    case 'Rename':
      return sheet(
        'Rename',
        h,
        heading('Title and artist', h),
        textField('Title', panel.title, title => show({ ...panel, title }), h),
        textField(
          'Artist',
          panel.artist,
          artist => show({ ...panel, artist }),
          h,
        ),
        buttons('Save', Message.SubmittedSongName(), h),
      )
    case 'Remove':
      return sheet(
        'Remove song',
        h,
        heading(`Remove “${song.title}”?`, h),
        h.p
          .class('m-0 text-[14px] text-tg-muted')
          .children(
            song.kind === 'link'
              ? 'The link goes from your library.'
              : 'The song goes from this device. Messages keep theirs.',
          ),
        buttons(
          'Remove',
          Message.ConfirmedRemoveSong({ id: song.id }),
          h,
          'danger',
        ),
      )
  }
}
