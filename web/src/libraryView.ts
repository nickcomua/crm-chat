import * as Option from 'effect/Option'
import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { durationLabel, sizeLabel } from './chatFace'
/** The music library's dialog (library.ts). */
import { isTitled } from './contactBook'
import { DIALOG, closeButton } from './dialogParts'
import { shownAccounts } from './duplicates'
import { EMPTY_ACTION, emptyState } from './emptyParts'
import {
  attachIcon,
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
import { english, t, tCount } from './words'

type H = Html.H<Message>

const iconButton =
  'flex size-9 shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent p-0 text-tg-muted hover:bg-tg-hover disabled:cursor-default disabled:opacity-35'
const controlsClass = 'flex shrink-0 flex-wrap items-center gap-0.5 px-3 pb-1'
const chip =
  'flex h-8 shrink-0 cursor-pointer items-center gap-1.5 rounded-tg-pill border-0 px-3 text-[13.5px] font-medium hover:bg-tg-hover'
const field =
  'w-full rounded-tg-field border-2 border-tg-border bg-transparent px-3 py-2 text-[16px] text-tg-text outline-none placeholder:text-tg-muted focus:border-tg-primary'

const show = (panel: LibraryPanel) => Message.OpenedLibraryPanel({ panel })

const cover = (song: Song, h: H) =>
  song.cover === ''
    ? h.span
        .class(
          'flex size-11 shrink-0 items-center justify-center rounded-tg-thumb bg-tg-primary text-tg-primary-text',
        )
        .children(song.kind === 'link' ? linkIcon(h) : musicIcon(h))
    : h.img
        .class('size-11 shrink-0 rounded-tg-thumb object-cover')
        .attrs({ src: song.cover, alt: '', draggable: 'false' })

const songDetail = (song: Song): string =>
  [
    song.artist,
    song.kind === 'link' ? (musicService(song.url) ?? t('Link')) : '',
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
    ? t('Send')
    : playing
      ? t('Pause')
      : playsHere(song)
        ? t('Play')
        : t('Open')
  return h.li
    .key(song.id)
    .class('tg-song flex items-center rounded-tg-row hover:bg-tg-hover')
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
                      'absolute inset-0 flex items-center justify-center rounded-tg-thumb bg-black/50 text-white',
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
              'aria-label': t('More for {song}', { song: songName(song) }),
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
  h.label
    .class(
      `${className} has-focus-visible:outline-2 has-focus-visible:outline-tg-primary`,
    )
    .children(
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

const SORT_LABEL = {
  added: english('Newest'),
  title: english('Title##of a song'),
  artist: english('Artist'),
}
const REPEAT_LABEL = {
  off: english('Repeat: off'),
  all: english('Repeat: all'),
  one: english('Repeat: one song'),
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
    .attrs({ role: 'group', 'aria-label': t('Playlists') })
    .children(
      ...[{ id: '', name: t('All songs') }, ...library.playlists].map(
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
        .attrs({ type: 'button', 'aria-label': t('New playlist') })
        .on('click', show({ _tag: 'NewPlaylist', value: '', song: '' }))
        .children(plusIcon(h), t('Playlist')),
    )

const chips = {
  row: 'flex shrink-0 flex-wrap gap-1.5 px-3 pb-2',
  first: `${chip} bg-tg-hover text-tg-text`,
} as const
/** The same where there is no music yet: the first is what to press. */
const middle = {
  row: 'flex w-full max-w-[18rem] flex-wrap items-center justify-center gap-1.5',
  first: `${EMPTY_ACTION} w-full`,
} as const

const addButtons = (
  model: Model,
  h: H,
  look: { readonly row: string; readonly first: string },
) =>
  h.div.class(look.row).children(
    filePicker(
      t('Add from device'),
      fileIcon(h),
      look.first,
      files => Message.ChoseSongFiles({ files }),
      h,
    ),
    // The desktop app's own folder dialog; phones have no such picker.
    model.inApp && !model.androidApp
      ? h.button
          .class(`${chip} bg-tg-hover text-tg-text`)
          .attrs({ type: 'button' })
          .on('click', Message.ClickedAddFolder())
          .children(downloadIcon(h), t('Add a folder'))
      : null,
    h.button
      .class(`${chip} bg-tg-hover text-tg-text`)
      .attrs({ type: 'button' })
      .on('click', show({ _tag: 'Link', value: '' }))
      .children(linkIcon(h), t('Add a link')),
  )

const playControls = (
  library: LibraryState,
  songs: ReadonlyArray<Song>,
  h: H,
) =>
  h.div.class(controlsClass).children(
    h.button
      .class(`${DIALOG.button} whitespace-nowrap`)
      .attrs({ type: 'button' })
      .disabled(!songs.some(playsHere))
      .on('click', Message.ClickedPlayAll())
      .children(t('Play all')),
    toggle(
      t('Shuffle'),
      shuffleIcon(h),
      library.shuffle,
      Message.ClickedShuffle(),
      h,
    ),
    toggle(
      t(REPEAT_LABEL[library.repeat]),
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
      .attrs({
        type: 'button',
        title: t('Up next'),
        'aria-label': t('Up next'),
      })
      .on('click', show({ _tag: 'Queue' }))
      .children(queueIcon(h)),
    h.span.class('flex-1'),
    library.playlist === ''
      ? null
      : h.button
          .class(iconButton)
          .attrs({
            type: 'button',
            title: t('Delete playlist'),
            'aria-label': t('Delete playlist'),
          })
          .on('click', show({ _tag: 'RemovePlaylist', id: library.playlist }))
          .children(trashIcon(h)),
    h.div
      .class('flex')
      .attrs({ role: 'group', 'aria-label': t('Sort by') })
      .children(
        ...SORTS.map(sort =>
          h.button
            .key(sort)
            .class(
              `cursor-pointer rounded-tg-button border-0 bg-transparent px-2 py-1.5 text-[13px] hover:bg-tg-hover ${library.sort === sort ? 'font-semibold text-tg-primary' : 'text-tg-muted'}`,
            )
            .attrs({
              type: 'button',
              'aria-pressed': library.sort === sort ? 'true' : 'false',
            })
            .on('click', Message.ChoseLibrarySort({ sort }))
            .children(t(SORT_LABEL[sort])),
        ),
      ),
  )

const emptyText = (library: LibraryState): string =>
  !library.loaded
    ? t('Opening your library…')
    : library.query.trim() !== ''
      ? t('Nothing found')
      : library.playlist !== ''
        ? t('No songs in this playlist yet')
        : t(
            'No music yet. Add songs from this device, a link, or a message’s menu.',
          )

/** The library over the page, and what is open over it. */
export const libraryDialog = (model: Model, h: H) => {
  const { library } = model
  if (!library.open) {
    return null
  }
  const picking = Option.isSome(library.sendTo)
  const songs = shownSongs(library)
  // No music at all, not only none of what is looked for.
  const nothing =
    !picking &&
    library.loaded &&
    songs.length === 0 &&
    library.query.trim() === '' &&
    library.playlist === ''
  const title = picking ? t('Send music') : t('Music')
  return h.div
    .class(
      'fixed inset-0 z-90 flex items-center justify-center bg-black/45 sm:p-4',
    )
    .children(
      h.div
        .class(
          'tg-library animate-menu-in flex h-full w-full flex-col overflow-hidden bg-tg-panel text-tg-text shadow-tg-panel sm:h-[min(44rem,90dvh)] sm:max-w-[34rem] sm:rounded-tg-panel',
        )
        .attrs({ role: 'dialog', 'aria-modal': 'true', 'aria-label': title })
        .children(
          h.div
            .class('flex shrink-0 items-center gap-2 px-3 py-2')
            .children(
              h.h2
                .class(
                  'm-0 min-w-0 flex-1 px-1 truncate text-[18px] font-semibold',
                )
                .children(title),
              library.adding > 0
                ? h.span
                    .class('px-2 text-[13px] text-tg-muted')
                    .attr('role', 'status')
                    .children(t('Adding…'))
                : null,
              closeButton(t('Close music'), Message.ClosedLibrary(), h),
            ),
          h.div.class('relative mx-3 mb-2 shrink-0').children(
            h.span
              .class(
                'pointer-events-none absolute top-1/2 left-3 -translate-y-1/2 text-tg-muted',
              )
              .children(searchIcon(h)),
            h.input
              .class(
                'w-full rounded-tg-search border-2 border-transparent bg-tg-hover py-[0.4rem] pr-4 pl-10 text-[16px] text-tg-text outline-none placeholder:text-tg-muted focus:border-tg-primary',
              )
              .attrs({
                type: 'search',
                placeholder: t('Search music'),
                'aria-label': t('Search music'),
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
                    t('Choose from device'),
                    attachIcon(h),
                    `${chip} bg-tg-hover text-tg-text`,
                    files => Message.ChoseAttachment({ files }),
                    h,
                  ),
                )
            : // Not before it is known where they belong: a file chosen from
              // a button that then moves would be lost.
              nothing || !library.loaded
              ? null
              : addButtons(model, h, chips),
          playlistChips(library, h),
          // Nothing plays, and nothing is sorted, where there is no music.
          picking || nothing ? null : playControls(library, songs, h),
          songs.length === 0
            ? h.div
                .class(
                  'flex flex-1 items-center justify-center px-4 text-center text-[14.5px] text-tg-muted',
                )
                .children(
                  library.loaded
                    ? emptyState(
                        {
                          icon:
                            library.query.trim() === ''
                              ? musicIcon(h)
                              : searchIcon(h),
                          title: emptyText(library),
                          action: nothing ? addButtons(model, h, middle) : null,
                        },
                        h,
                      )
                    : emptyText(library),
                )
            : h.ul
                .class(
                  'm-0 min-h-0 flex-1 list-none overflow-y-auto p-0 px-1.5 pb-2',
                )
                .attr('aria-label', t('Songs'))
                .children(...songs.map(song => songRow(model, song, h))),
          h.div
            .class(
              'tg-library-size shrink-0 border-t border-tg-border px-4 py-2 text-[12.5px] text-tg-muted',
            )
            .children(
              tCount(
                library.songs.length,
                '{count} song · {size} on this device',
                '{count} songs · {size} on this device',
                { size: sizeLabel(librarySize(library)) },
              ),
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
          'aria-label': t('Close this'),
          tabindex: '-1',
        })
        .on('click', Message.ClosedLibraryPanel()),
      h.div
        .class(
          'tg-library-panel animate-menu-in relative flex max-h-[85dvh] w-full max-w-[22rem] flex-col rounded-tg-panel bg-tg-panel p-4 text-tg-text shadow-tg-panel',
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
      .class(DIALOG.button)
      .attrs({ type: 'button' })
      .on('click', Message.ClosedLibraryPanel())
      .children(t('Cancel')),
    h.button
      .class(`${DIALOG.button} ${look === 'danger' ? 'text-tg-danger' : ''}`)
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
      `flex w-full cursor-pointer items-center gap-4 rounded-tg-item border-0 bg-transparent px-3 py-2.5 text-left text-[15px] hover:bg-tg-hover ${danger ? 'text-tg-danger' : 'text-tg-text'}`,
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
    t('Song menu'),
    h,
    heading(songName(song), h),
    h.div.attrs({ role: 'menu', 'aria-label': songName(song) }).children(
      playsHere(song) && playingSong(model) !== undefined
        ? row(
            t('Play next'),
            nextTrackIcon(h),
            Message.ClickedPlayNext({ id }),
            h,
          )
        : null,
      song.kind === 'link'
        ? row(
            musicService(song.url) === undefined
              ? t('Open in its app')
              : t('Open in {app}', { app: musicService(song.url) ?? '' }),
            linkIcon(h),
            Message.ClickedOpenSongLink({ id }),
            h,
          )
        : null,
      row(
        t('Send to chat'),
        forwardIcon(h),
        show({ _tag: 'Send', id, query: '' }),
        h,
      ),
      row(t('Playlists'), queueIcon(h), show({ _tag: 'Playlists', id }), h),
      row(
        t('Rename'),
        editIcon(h),
        show({
          _tag: 'Rename',
          id,
          title: song.title,
          artist: song.artist,
        }),
        h,
      ),
      row(t('Remove'), trashIcon(h), show({ _tag: 'Remove', id }), h, true),
    ),
    h.div
      .class('px-3 pt-2 text-[12.5px] text-tg-muted')
      .children(
        song.kind === 'link'
          ? t('A link: its music is not kept here')
          : `${song.name} · ${sizeLabel(song.size)}`,
      ),
  )
}

const playlistsOf = (library: LibraryState, song: Song, h: H) =>
  sheet(
    t('Playlists'),
    h,
    heading(t('Playlists with “{song}”', { song: song.title }), h),
    h.div.class('min-h-0 overflow-y-auto').children(
      ...library.playlists.map(playlist => {
        const inside = playlist.songs.includes(song.id)
        return h.button
          .key(playlist.id)
          .class(
            'flex w-full cursor-pointer items-center gap-4 rounded-tg-item border-0 bg-transparent px-3 py-2.5 text-left text-[15px] text-tg-text hover:bg-tg-hover',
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
        t('New playlist'),
        plusIcon(h),
        show({ _tag: 'NewPlaylist', value: '', song: song.id }),
        h,
      ),
    ),
    h.div
      .class('mt-3 flex justify-end')
      .children(
        h.button
          .class(DIALOG.button)
          .attrs({ type: 'button' })
          .on('click', Message.ClosedLibraryPanel())
          .children(t('Done')),
      ),
  )

/** Every account's chats: a song goes to any network. */
const chatPicker = (model: Model, song: Song, query: string, h: H) => {
  const needle = query.trim().toLowerCase()
  const chats = shownAccounts(model)
    .flatMap(account => account.chats)
    .filter(chat => isTitled(model, chat, needle))
    .sort(byOrder(model))
  return sheet(
    t('Send to'),
    h,
    heading(t('Send “{song}” to…', { song: song.title }), h),
    textField(
      t('Search chats'),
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
              .children(t('No chats')),
          ]
        : chats.map(chat =>
            h.button
              .key(chat.id)
              .class(
                'flex w-full cursor-pointer items-center gap-3 rounded-tg-row border-0 bg-transparent px-2.5 py-2 text-left text-tg-text hover:bg-tg-hover',
              )
              .attrs({
                type: 'button',
                'aria-label': t('Send to {chat}', { chat: chat.title }),
              })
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
    t('Up next'),
    h,
    heading(t('Up next'), h),
    left.length === 0
      ? h.div
          .class('py-6 text-center text-[14px] text-tg-muted')
          .children(t('Nothing is playing'))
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
      t('Add a link'),
      h,
      heading(t('Add a link'), h),
      textField(
        t('Link to a song'),
        panel.value,
        value => show({ _tag: 'Link', value }),
        h,
        'url',
      ),
      h.p
        .class('m-0 text-[13px] text-tg-muted')
        .children(
          t(
            'YouTube, YouTube Music, Spotify, SoundCloud, Apple Music, Deezer, Tidal or Bandcamp. The link is kept, not its music.',
          ),
        ),
      buttons(t('Add'), Message.SubmittedSongLink(), h),
    )
  }
  if (panel._tag === 'NewPlaylist') {
    return sheet(
      t('New playlist'),
      h,
      heading(t('New playlist'), h),
      textField(
        t('Playlist name'),
        panel.value,
        value => show({ ...panel, value }),
        h,
      ),
      buttons(t('Create'), Message.SubmittedPlaylist(), h),
    )
  }
  if (panel._tag === 'Queue') {
    return upNext(model, h)
  }
  if (panel._tag === 'RemovePlaylist') {
    return sheet(
      t('Delete playlist'),
      h,
      heading(t('Delete this playlist?'), h),
      h.p
        .class('m-0 text-[14px] text-tg-muted')
        .children(t('Its songs stay in your library.')),
      buttons(
        t('Delete'),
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
        t('Rename'),
        h,
        heading(t('Title and artist'), h),
        textField(
          t('Title##of a song'),
          panel.title,
          title => show({ ...panel, title }),
          h,
        ),
        textField(
          t('Artist'),
          panel.artist,
          artist => show({ ...panel, artist }),
          h,
        ),
        buttons(t('Save'), Message.SubmittedSongName(), h),
      )
    case 'Remove':
      return sheet(
        t('Remove song'),
        h,
        heading(t('Remove “{song}”?', { song: song.title }), h),
        h.p
          .class('m-0 text-[14px] text-tg-muted')
          .children(
            song.kind === 'link'
              ? t('The link goes from your library.')
              : t('The song goes from this device. Messages keep theirs.'),
          ),
        buttons(
          t('Remove'),
          Message.ConfirmedRemoveSong({ id: song.id }),
          h,
          'danger',
        ),
      )
  }
}
