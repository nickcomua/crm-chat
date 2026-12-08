import * as Array from 'effect/Array'
import * as Option from 'effect/Option'
import { Mount, type View } from 'effect/ui'
import type { Html } from 'effect/ui/html'
import { VirtualList } from 'effect/ui/kit'

import { bubbleClass, tailClass } from './bubble'
import {
  type ChatLine,
  Presence,
  dayLabel,
  dayOf,
  durationLabel,
  faceFor,
  hasOlder,
  kindStatus,
  markFor,
  presenceLabel,
} from './chatFace'
import type { Chat } from './generated/core'
import {
  archiveIcon,
  attachIcon,
  backIcon,
  bellIcon,
  bellOffIcon,
  bookmarkIcon,
  checkIcon,
  checksIcon,
  emojiIcon,
  hamburgerIcon,
  infoIcon,
  moonIcon,
  moreIcon,
  phoneIcon,
  refreshIcon,
  searchIcon,
  sendIcon,
  settingsIcon,
  sunIcon,
  timerIcon,
  trashIcon,
  userPlusIcon,
  voiceIcon,
} from './icons'
import type { Model } from './main'
import { avatar, mediaBubble, mediaLayout } from './mediaView'
import { Message } from './message'
import { type RecordEvent, RecordVoice } from './voiceRecorder'

const folders = ['All', 'Personal', 'Groups', 'Channels'] as const

const folderFor = (kind: Chat['kind']): 'Personal' | 'Groups' | 'Channels' =>
  kind === 'Group' ? 'Groups' : kind === 'Channel' ? 'Channels' : 'Personal'

const listHidden = (open: boolean): string => (open ? 'hidden md:flex' : 'flex')

const paneHidden = (open: boolean): string => (open ? 'flex' : 'hidden md:flex')

const isLastInGroup = (
  lines: ReadonlyArray<{ readonly mine: boolean }>,
  index: number,
): boolean => {
  const line = lines[index]
  const next = lines[index + 1]
  if (line === undefined) {
    return false
  }
  return next === undefined || next.mine !== line.mine
}

const messageTail = <Message>(mine: boolean, h: Html.H<Message>) =>
  h.span.attr('aria-hidden', 'true').class(tailClass(mine))

// Thin scrollbars in the theme's muted colour. `tg-scroll` marks scroll
// areas for tests. Overscroll stays inside, so pulling at the top of a list
// on a phone scrolls it instead of reloading the page.
const scrollClass =
  'tg-scroll overscroll-contain [scrollbar-color:color-mix(in_srgb,var(--tg-muted)_45%,transparent)_transparent] [scrollbar-width:thin] [&::-webkit-scrollbar]:w-1.5 [&::-webkit-scrollbar-thumb]:rounded-[3px] [&::-webkit-scrollbar-thumb]:bg-[color-mix(in_srgb,var(--tg-muted)_45%,transparent)]'

const iconButtonClass =
  'flex size-9 shrink-0 items-center justify-center rounded-full text-tg-muted hover:bg-tg-hover'

const menuClass =
  'rounded-xl bg-tg-menu text-tg-text shadow-[0_0.25rem_1rem_rgba(0,0,0,0.35)] backdrop-blur-[12px]'

const menuItemClass =
  'mx-[0.3rem] flex w-[calc(100%-0.6rem)] items-center gap-[1.1rem] rounded-lg px-3 py-[0.45rem] text-left text-[14px] font-medium hover:bg-tg-hover disabled:opacity-50'

const menuDividerClass = 'my-[0.3rem] border-t border-tg-border'

const emptyPillClass =
  'rounded-full bg-black/35 px-[0.9rem] py-[0.45rem] text-[14px] text-white'

// Header, messages and composer share one centred column, as in Telegram
// Web; on a desktop the chat list floats as a card over the wallpaper. The
// height is the visible one (`dvh`): on a phone `100vh` reaches under the
// browser's address bar and hides the composer.
const shellClass =
  'flex h-dvh text-tg-text [--tg-column:45.5rem] md:py-4 md:pl-4'

// No overflow clipping on the card: the menus open past its edge. The
// list's scroll area carries the bottom corners instead.
const listClass =
  'min-h-0 bg-tg-panel text-tg-text md:rounded-2xl md:shadow-[0_1px_3px_rgba(0,0,0,0.18)]'

// Below `md` a submenu opens under its item, as wide as the menu, instead
// of beside the menu, which a phone's width has no room for.
const subMenuBelow =
  'max-md:left-0 max-md:right-0 max-md:top-full max-md:ml-0 max-md:mr-0 max-md:mt-1 max-md:w-auto'

// Text inputs are 16px on a touch screen, whatever its width: iOS zooms the
// page into smaller ones when they take focus.
const inputTextClass = 'text-[15px] pointer-coarse:text-[16px]'

// The composer's row, also the channel's "Replies are off" bar.
const composerRowClass =
  'mx-auto flex w-full max-w-[calc(var(--tg-column)+2rem)] shrink-0 gap-2 px-3 pt-1 pb-3 md:px-4 md:pb-4'

const composerClass =
  'min-h-[3.375rem] rounded-xl bg-tg-panel text-tg-text shadow-[0_1px_3px_rgba(0,0,0,0.18)]'

const sendButtonClass =
  'flex size-[3.375rem] shrink-0 items-center justify-center rounded-full bg-tg-primary text-tg-primary-text shadow-[0_1px_2px_rgba(0,0,0,0.12)] hover:bg-[color-mix(in_srgb,var(--tg-primary)_88%,#000000)]'

// A soft band sweeps across the placeholders while the saved session loads.
const skeletonClass =
  'animate-skeleton-sweep bg-[linear-gradient(90deg,var(--tg-hover)_0%,color-mix(in_srgb,var(--tg-muted)_22%,transparent)_50%,var(--tg-hover)_100%)] bg-size-[200%_100%] motion-reduce:animate-none'

// A chat row. `chat-row` and `chat-row-selected` mark rows for tests and
// for the `group/row` variants of what is inside.
const chatRowBase =
  'chat-row group/row flex items-center gap-3 rounded-xl px-3 py-[0.5625rem]'

const chatRowClass = (selected: boolean): string =>
  selected
    ? `${chatRowBase} chat-row-selected cursor-pointer bg-tg-selected text-tg-selected-text`
    : `${chatRowBase} cursor-pointer hover:bg-tg-hover`

const rowMetaClass =
  'chat-row-meta text-tg-muted group-[.chat-row-selected]/row:text-tg-selected-text'

const selectedAccount = (model: Model) =>
  Array.findFirst(
    model.accounts,
    account => account.id === model.selectedAccountId,
  )

const accountChats = (model: Model): ReadonlyArray<Chat> =>
  Option.match(selectedAccount(model), {
    onNone: () => [],
    onSome: account => account.chats,
  })

const shownChats = (model: Model): ReadonlyArray<Chat> => {
  const needle = model.query.trim().toLowerCase()
  const dates = new Map(model.faces.map(face => [face.id, face.date ?? 0]))
  // Newest message first, as Telegram orders the list; a stable sort keeps
  // Telegram's order for chats without a known date.
  return [
    ...Array.filter(
      accountChats(model),
      chat =>
        !model.hiddenChatIds.includes(chat.id) &&
        (model.folder === 'All' || folderFor(chat.kind) === model.folder) &&
        (needle === '' || chat.title.toLowerCase().includes(needle)),
    ),
  ].sort((a, b) => (dates.get(b.id) ?? 0) - (dates.get(a.id) ?? 0))
}

const openChat = (model: Model): Option.Option<Chat> =>
  Option.flatMap(model.maybeOpenChatId, id =>
    Array.findFirst(
      accountChats(model),
      chat => chat.id === id && !model.hiddenChatIds.includes(chat.id),
    ),
  )

const receipt = (
  unread: number,
  mark: 'none' | 'sent' | 'read',
  muted: boolean,
  h: Html.H<Message>,
) => {
  if (unread > 0) {
    // Muted chats count in grey, as Telegram does.
    return h.div
      .class(
        `flex h-5 min-w-5 shrink-0 items-center justify-center rounded-full px-1.5 text-[11px] font-medium text-tg-primary-text group-[.chat-row-selected]/row:bg-tg-selected-text group-[.chat-row-selected]/row:text-tg-selected ${muted ? 'bg-tg-badge-muted' : 'bg-tg-primary'}`,
      )
      .children(String(unread))
  }
  if (mark === 'read') {
    return h.span
      .class(
        '-mr-0.5 flex shrink-0 text-tg-primary group-[.chat-row-selected]/row:text-tg-selected-text',
      )
      .attrs({ role: 'img', 'aria-label': 'Read' })
      .children(checksIcon(h))
  }
  if (mark === 'sent') {
    return h.span
      .class(
        '-mr-0.5 flex shrink-0 text-tg-muted group-[.chat-row-selected]/row:text-tg-selected-text',
      )
      .attrs({ role: 'img', 'aria-label': 'Sent' })
      .children(checkIcon(h))
  }
  return null
}

const photoArt = (h: Html.H<Message>) =>
  h.svg
    .class('absolute inset-0 size-full')
    .attrs({
      viewBox: '0 0 240 144',
      preserveAspectRatio: 'xMidYMid slice',
      'aria-hidden': 'true',
    })
    .children(
      h.circle.attrs({ cx: '184', cy: '38', r: '14', fill: '#ffe7a3' }),
      h.path.attrs({
        d: 'M0 112 52 64l34 30 44-46 58 56 52-30v70H0z',
        fill: 'rgba(255,255,255,0.22)',
      }),
      h.path.attrs({
        d: 'M0 128 64 92l40 22 50-34 86 48v16H0z',
        fill: 'rgba(0,0,0,0.22)',
      }),
    )

const menuLabel = (
  icon: View.Input<Message>,
  label: string,
  h: Html.H<Message>,
  danger = false,
) => [
  h.span
    .class(`flex shrink-0 ${danger ? 'text-tg-danger' : 'text-tg-muted'}`)
    .children(icon),
  h.span.children(label),
]

const menuButton = (
  icon: View.Input<Message>,
  label: string,
  message: Message,
  h: Html.H<Message>,
) =>
  h.button
    .class(menuItemClass)
    .on('click', message)
    .children(...menuLabel(icon, label, h))

const failedActionClass =
  'cursor-pointer border-0 bg-transparent font-semibold text-tg-primary'

/**
 * Under a message Telegram refused, as in Telegram: why, and Retry (when
 * sending again can work) or Delete.
 */
const failedRow = (chatId: string, line: ChatLine, h: Html.H<Message>) => {
  const messageId = line.id ?? ''
  return h.div
    .class('tg-failed mt-1 flex items-center gap-2 text-[13px] text-tg-danger')
    .attr('role', 'alert')
    .children(
      h.span
        .class(
          'inline-flex size-[18px] items-center justify-center rounded-full bg-tg-danger text-[12px] font-bold text-white',
        )
        .attr('aria-hidden', 'true')
        .children('!'),
      h.span.children('Not sent'),
      line.failed?.retry === true
        ? h.button
            .class(failedActionClass)
            .attrs({ type: 'button', 'aria-label': 'Retry sending' })
            .on('click', Message.ClickedRetrySend({ chatId, messageId }))
            .children('Retry')
        : null,
      h.button
        .class(failedActionClass)
        .attrs({ type: 'button', 'aria-label': 'Delete unsent message' })
        .on('click', Message.ClickedDeleteFailed({ chatId, messageId }))
        .children('Delete'),
    )
}

// Live level bars while recording, newest on the right.
const RECORDING_BARS = 40

/**
 * The composer while a voice message records, as in Telegram: a pulsing red
 * dot, the time, the microphone's level as bars, and Cancel. The recorder
 * runs on this element: removing it (Cancel, another chat) discards the
 * recording; Send asks it for the file.
 */
const recordingBar = (
  recording: {
    readonly send: boolean
    readonly elapsed: number
    readonly levels: ReadonlyArray<number>
  },
  h: Html.H<Message>,
) => {
  const levels = [
    ...Array.makeBy(
      Math.max(0, RECORDING_BARS - recording.levels.length),
      () => 0,
    ),
    ...recording.levels,
  ]
  const tenths = Math.floor((recording.elapsed * 10) % 10)
  return h.div
    .key('recording')
    .class(`${composerClass} flex h-12 min-w-0 flex-1 items-center gap-3 px-3`)
    .attrs({ role: 'status', 'aria-label': 'Recording voice message' })
    .onMount(
      RecordVoice({ send: recording.send }).pipe(
        Mount.map((event: RecordEvent) =>
          event.kind === 'level'
            ? Message.RecordingTicked({
                elapsed: event.elapsed,
                level: event.level,
              })
            : event.kind === 'done'
              ? Message.RecordedVoice({
                  file: event.file,
                  duration: event.duration,
                })
              : Message.RecordingFailed({ error: event.error }),
        ),
      ),
    )
    .children(
      h.span
        .class(
          'size-2.5 shrink-0 animate-recording-pulse rounded-full bg-tg-danger',
        )
        .attr('aria-hidden', 'true'),
      h.span
        .class('min-w-14 text-[15px] tabular-nums')
        .children(`${durationLabel(recording.elapsed)},${tenths}`),
      h.div
        .class('flex h-6 min-w-0 flex-1 items-center gap-0.5 overflow-hidden')
        .attr('aria-hidden', 'true')
        .children(
          ...levels.map(level =>
            h.span
              .class(
                'tg-recording-level w-[3px] shrink-0 rounded-[2px] bg-tg-primary transition-[height] duration-100 ease-[ease]',
              )
              .style({
                height: `${Math.round(3 + Math.min(1, level * 2.5) * 19)}px`,
              }),
          ),
        ),
      h.button
        .class(
          'cursor-pointer border-0 bg-transparent text-[15px] font-semibold text-tg-primary',
        )
        .attrs({ type: 'button' })
        .on('click', Message.ClickedCancelRecording())
        .children('Cancel'),
    )
}

const iconButton = (
  label: string,
  pressed: boolean,
  message: Message,
  icon: View.Input<Message>,
  h: Html.H<Message>,
) =>
  h.button
    .class(iconButtonClass)
    .attrs({
      'aria-label': label,
      'aria-pressed': pressed ? 'true' : 'false',
    })
    .on('click', message)
    .children(icon)

const chatRowContent = (model: Model, chat: Chat, h: Html.H<Message>) => {
  const face = faceFor(model.faces, chat.id)
  const preview = face.preview === '' ? kindStatus[chat.kind] : face.preview
  // Like Telegram, an unsent draft replaces the preview, except in the open chat.
  const draft =
    face.draft === undefined ||
    face.draft === '' ||
    Option.contains(model.maybeOpenChatId, chat.id)
      ? undefined
      : face.draft
  return [
    avatar(model, chat, 'size-[3.375rem] text-[1.25rem]', h),
    h.div
      .class('min-w-0 flex-1')
      .children(
        h.div
          .class('flex items-baseline justify-between gap-3')
          .children(
            h.div
              .class('truncate text-[16px] font-medium')
              .children(chat.title),
            h.div
              .class(`${rowMetaClass} shrink-0 text-xs`)
              .children(
                model.mutedChatIds.includes(chat.id) ? 'Muted' : face.time,
              ),
          ),
        h.div
          .class('flex items-center justify-between gap-3')
          .children(
            h.div
              .class(`${rowMetaClass} truncate text-[15px]`)
              .children(
                ...(draft === undefined
                  ? [preview]
                  : [
                      h.span
                        .class('font-medium text-tg-danger')
                        .children('Draft: '),
                      draft,
                    ]),
              ),
            receipt(
              face.unread,
              face.receipt,
              model.mutedChatIds.includes(chat.id),
              h,
            ),
          ),
      ),
  ] as const
}

export const chatShell = (model: Model, h: Html.H<Message>) => {
  const opened = openChat(model)
  const isOpen = Option.isSome(opened)
  const chats = shownChats(model)
  const account = selectedAccount(model)

  return h.section
    .class(shellClass)
    .attr('aria-label', 'Telegram chats')
    .children(
      h.aside
        .class(
          `${listHidden(isOpen)} ${listClass} w-full shrink-0 flex-col md:w-[24.375rem]`,
        )
        .children(
          h.div.class('flex items-center gap-2 px-3 pb-1 pt-3').children(
            h.div.class('relative').children(
              h.button
                .class(
                  'flex size-10 shrink-0 items-center justify-center rounded-full text-tg-muted hover:bg-tg-hover',
                )
                .attr('aria-label', 'Menu')
                .on('click', Message.ClickedMenu())
                .children(hamburgerIcon(h)),
              model.menuOpen
                ? h.div
                    .class(`${menuClass} absolute left-0 top-12 z-40 w-64 py-2`)
                    .attrs({ role: 'menu', 'aria-label': 'Menu' })
                    .children(
                      h.div.class('flex items-center gap-3 px-3 py-2').children(
                        h.div
                          .class(
                            'flex size-10 shrink-0 items-center justify-center rounded-full bg-tg-primary text-[15px] font-semibold text-tg-primary-text',
                          )
                          .children(
                            Option.match(account, {
                              onNone: () => 'Y',
                              onSome: current => markFor(current.title),
                            }),
                          ),
                        h.div
                          .class('min-w-0 truncate text-[15px] font-medium')
                          .children(
                            Option.match(account, {
                              onNone: () => 'You',
                              onSome: current => current.title,
                            }),
                          ),
                      ),
                      ...model.accounts
                        .filter(
                          current => current.id !== model.selectedAccountId,
                        )
                        .map(current =>
                          h.button
                            .key(current.id)
                            .class(menuItemClass)
                            .on(
                              'click',
                              Message.SelectedAccount({ id: current.id }),
                            )
                            .children(current.title),
                        ),
                      h.div.class(menuDividerClass),
                      menuButton(
                        bookmarkIcon(h),
                        'Saved messages',
                        Message.ClickedSavedMessages(),
                        h,
                      ),
                      menuButton(
                        archiveIcon(h),
                        'Archived chats',
                        Message.ClickedDismissMenu(),
                        h,
                      ),
                      menuButton(
                        settingsIcon(h),
                        'Settings',
                        Message.ClickedDismissMenu(),
                        h,
                      ),
                      menuButton(
                        model.theme === 'Night' ? sunIcon(h) : moonIcon(h),
                        model.theme === 'Night' ? 'Day mode' : 'Night mode',
                        Message.ClickedTheme(),
                        h,
                      ),
                      h.div.class(menuDividerClass),
                      h.button
                        .class(menuItemClass)
                        .attr('aria-label', 'Add account')
                        .disabled(model.status === 'Busy')
                        .on('click', Message.ClickedAddAccount())
                        .children(
                          ...menuLabel(userPlusIcon(h), 'Add account', h),
                        ),
                      h.button
                        .class(menuItemClass)
                        .attr('aria-label', 'Refresh chats')
                        .disabled(
                          model.status === 'Busy' ||
                            model.selectedAccountId === '',
                        )
                        .on('click', Message.ClickedRefresh())
                        .children(
                          ...menuLabel(refreshIcon(h), 'Refresh chats', h),
                        ),
                      h.div.class('relative').children(
                        h.button
                          .class(`${menuItemClass} justify-between`)
                          .attr('aria-label', 'More')
                          .on('click', Message.ClickedMore())
                          .children(
                            ...menuLabel(infoIcon(h), 'More', h),
                            h.span
                              .class('ml-auto text-[#9a9aa8]')
                              .children('›'),
                          ),
                        model.moreOpen
                          ? h.div
                              .class(
                                `${menuClass} absolute left-full top-0 z-40 ml-2 w-52 py-2 ${subMenuBelow}`,
                              )
                              .attrs({
                                role: 'menu',
                                'aria-label': 'More menu',
                              })
                              .children(
                                h.div
                                  .class('px-3 py-2 text-[15px]')
                                  .children('About this build'),
                              )
                          : null,
                      ),
                    )
                : null,
            ),
            h.label.class('relative flex min-w-0 flex-1 items-center').children(
              h.span
                .class(
                  'pointer-events-none absolute left-[0.8rem] flex text-tg-muted',
                )
                .children(searchIcon(h)),
              h.input
                .class(
                  `w-full rounded-full border-2 border-transparent bg-tg-hover py-[0.45rem] pr-4 pl-[2.6rem] ${inputTextClass} text-tg-text outline-none placeholder:text-tg-muted focus:border-tg-primary focus:bg-transparent`,
                )
                .attrs({
                  type: 'search',
                  placeholder: 'Search',
                  'aria-label': 'Search chats',
                })
                .value(model.query)
                .on('input', ({ value }) => Message.UpdatedQuery({ value })),
            ),
          ),
          h.div
            .class(
              'flex gap-[0.4rem] overflow-x-auto px-3 pt-[0.15rem] pb-[0.55rem]',
            )
            .attrs({ role: 'tablist', 'aria-label': 'Chat folders' })
            .children(
              folders.map(folder =>
                h.button
                  .key(folder)
                  .class(
                    `shrink-0 rounded-full px-[0.8rem] py-[0.3rem] text-[14px] font-medium ${
                      model.folder === folder
                        ? 'bg-tg-primary text-tg-primary-text'
                        : 'text-tg-muted'
                    }`,
                  )
                  .attrs({
                    role: 'tab',
                    'aria-selected': model.folder === folder ? 'true' : 'false',
                  })
                  .on('click', Message.ClickedFolder({ folder }))
                  .children(folder),
              ),
            ),
          model.status === 'Busy'
            ? h.p
                .attr('role', 'status')
                .class('px-4 py-2 text-sm text-[#9a9aa8]')
                .children('Loading chats…')
            : null,
          Array.match(chats, {
            onEmpty: () =>
              h.p
                .class('px-4 py-6 text-sm text-[#9a9aa8]')
                .children('No chats'),
            onNonEmpty: items =>
              VirtualList(h, {
                key: 'chat-list',
                props: {
                  count: items.length,
                  itemSize: 72,
                  keys: items.map(chat => chat.id),
                  initialCount: 16,
                },
                view: virtualList =>
                  virtualList
                    .viewport(
                      h.div.class(
                        `${scrollClass} min-h-0 flex-1 overflow-y-auto px-2 py-2 md:rounded-b-2xl`,
                      ),
                    )
                    .children(
                      virtualList
                        .list(h.ul.class('m-0 list-none p-0'))
                        .children(
                          virtualList.items.map(index => {
                            const chat = items[index]!
                            const selected = Option.match(
                              model.maybeOpenChatId,
                              {
                                onNone: () => false,
                                onSome: id => id === chat.id,
                              },
                            )
                            return virtualList
                              .item({ element: h.li.key(chat.id), index })
                              .class(chatRowClass(selected))
                              .on('click', Message.ClickedChat({ id: chat.id }))
                              .children(...chatRowContent(model, chat, h))
                          }),
                        ),
                    ),
              }),
          }),
        ),
      h.section
        .class(
          `${paneHidden(isOpen)} relative min-w-0 flex-1 flex-col md:-my-4`,
        )
        .attr('aria-label', 'Open chat')
        .children(
          Option.match(opened, {
            onNone: () =>
              h.div
                .class('flex flex-1 items-center justify-center')
                .children(
                  h.p
                    .class(emptyPillClass)
                    .children('Select a chat to start messaging'),
                ),
            onSome: chat => {
              const face = faceFor(model.faces, chat.id)
              const muted = model.mutedChatIds.includes(chat.id)
              return h.div.class('flex h-full w-full flex-col').children(
                // A full-width bar on a phone, as in Telegram's apps; a
                // floating card over the wallpaper from `md` up.
                h.header
                  .class(
                    'relative z-30 flex h-14 w-full shrink-0 items-center gap-2 bg-tg-panel px-2 text-tg-text shadow-[0_1px_3px_rgba(0,0,0,0.18)] md:mx-auto md:mt-2 md:w-[calc(100%-2rem)] md:max-w-(--tg-column) md:rounded-xl',
                  )
                  .children(
                    h.button
                      .class(`${iconButtonClass} md:hidden`)
                      .attr('aria-label', 'Back')
                      .on('click', Message.ClickedBack())
                      .children(backIcon(h)),
                    avatar(model, chat, 'size-10 text-sm', h),
                    h.div.class('min-w-0 flex-1').children(
                      h.div
                        .class('truncate text-[15px] font-semibold')
                        .children(chat.title),
                      // Saved Messages has no status line, as in Telegram.
                      chat.kind === 'Saved' && !muted
                        ? null
                        : h.div
                            .class(
                              'truncate text-[13px] text-[var(--tg-muted)]',
                            )
                            .children(
                              muted
                                ? 'muted'
                                : chat.kind === 'Dialog'
                                  ? presenceLabel(
                                      model.presence[chat.id] ??
                                        Presence.Recently(),
                                    )
                                  : kindStatus[chat.kind],
                            ),
                    ),
                    h.span
                      .class('flex shrink-0 items-center gap-0.5')
                      .children(
                        iconButton(
                          'Search',
                          model.headerTool === 'Search',
                          Message.ClickedHeaderSearch(),
                          searchIcon(h),
                          h,
                        ),
                        iconButton(
                          'Call',
                          model.headerTool === 'Call',
                          Message.ClickedCall(),
                          phoneIcon(h),
                          h,
                        ),
                      ),
                    h.button
                      .class(`${iconButtonClass} relative`)
                      .attr('aria-label', 'Chat menu')
                      .on('click', Message.ClickedHeaderMenu())
                      .children(moreIcon(h)),
                    model.headerMenuOpen
                      ? h.div
                          .class(
                            `${menuClass} absolute right-2 top-12 z-40 w-52 py-1.5`,
                          )
                          .attrs({ role: 'menu', 'aria-label': 'Chat menu' })
                          .children(
                            h.div.class('relative').children(
                              h.button
                                .class(`${menuItemClass} justify-between`)
                                .attr('aria-label', 'Auto-delete')
                                .on('click', Message.ClickedAutoDelete())
                                .children(
                                  ...menuLabel(timerIcon(h), 'Auto-delete', h),
                                  h.span
                                    .class('ml-auto text-[13px] text-[#9a9aa8]')
                                    .children(model.autoDelete),
                                ),
                              model.autoDeleteOpen
                                ? h.div
                                    .class(
                                      `${menuClass} absolute right-full -top-1.5 z-40 mr-1 w-40 py-1.5 ${subMenuBelow}`,
                                    )
                                    .attrs({
                                      role: 'menu',
                                      'aria-label': 'Auto-delete menu',
                                    })
                                    .children(
                                      [
                                        'Never',
                                        '1 day',
                                        '1 week',
                                        '1 month',
                                        'Other',
                                      ].map(label =>
                                        h.button
                                          .key(label)
                                          .class(menuItemClass)
                                          .on(
                                            'click',
                                            Message.ClickedAutoDeleteChoice({
                                              value: label,
                                            }),
                                          )
                                          .children(label),
                                      ),
                                    )
                                : null,
                            ),
                            h.button
                              .class(menuItemClass)
                              .on('click', Message.ClickedMute())
                              .children(
                                ...menuLabel(
                                  muted ? bellIcon(h) : bellOffIcon(h),
                                  muted ? 'Unmute' : 'Mute',
                                  h,
                                ),
                              ),
                            h.button
                              .class(`${menuItemClass} text-tg-danger`)
                              .on('click', Message.ClickedDeleteChat())
                              .children(
                                ...menuLabel(
                                  trashIcon(h),
                                  'Delete chat',
                                  h,
                                  true,
                                ),
                              ),
                          )
                      : null,
                  ),
                face.older === 'Loading'
                  ? h.div
                      .class(
                        'pointer-events-none absolute top-[4.25rem] left-1/2 z-5 -translate-x-1/2 rounded-full bg-black/45 px-3 py-1 text-[0.8125rem] text-white',
                      )
                      .attr('role', 'status')
                      .children('Loading older messages…')
                  : null,
                Array.match(face.lines, {
                  onEmpty: () =>
                    h.div
                      .class(
                        'flex min-h-0 flex-1 items-center justify-center text-sm text-[#9a9aa8]',
                      )
                      .children('No messages yet'),
                  onNonEmpty: lines =>
                    VirtualList(h, {
                      key: `thread:${chat.id}`,
                      props: {
                        // Keyed by message id: an older page added before the
                        // loaded lines leaves the rows on screen in place.
                        keys: lines.map(
                          (line, index) => line.id ?? `#${index}`,
                        ),
                        itemSize: 48,
                        dataset: chat.id,
                        initialCount: 30,
                        contentAlignment: 'end',
                        followEnd: true,
                        // Space for the next older page while one may exist.
                        reserveStart: hasOlder(face) ? 240 : 0,
                        scrollTo: { target: { _tag: 'End' }, id: chat.id },
                      },
                      onEmit: {
                        Scrolled: ({ first }) =>
                          Message.ScrolledThread({ id: chat.id, first }),
                      },
                      view: virtualList =>
                        virtualList
                          .viewport(
                            h.div.class(
                              `${scrollClass} min-h-0 flex-1 overflow-y-auto px-3 py-3 md:px-4`,
                            ),
                          )
                          .children(
                            virtualList
                              .list(
                                h.div.class(
                                  'mx-auto w-full max-w-(--tg-column)',
                                ),
                              )
                              .children(
                                virtualList.items.map(index => {
                                  const line = lines[index]!
                                  const tail = isLastInGroup(lines, index)
                                  const time = h.span
                                    .class(
                                      'bubble-time float-right -mr-1 -mb-[0.35rem] mt-[0.45rem] ml-[0.6rem] text-[11px] leading-none text-tg-bubble-meta',
                                    )
                                    .children(line.time)
                                  // A day pill above the first message of each day.
                                  const previous = lines[index - 1]
                                  const newDay =
                                    line.date !== undefined &&
                                    (previous?.date === undefined ||
                                      dayOf(previous.date) !== dayOf(line.date))
                                  return virtualList
                                    .item({
                                      element: h.div.key(
                                        line.id ?? `${chat.id}:${index}`,
                                      ),
                                      index,
                                    })
                                    .class(
                                      index === lines.length - 1
                                        ? ''
                                        : tail
                                          ? 'pb-2'
                                          : 'pb-1',
                                    )
                                    .children(
                                      newDay && line.date !== undefined
                                        ? h.div
                                            .class(
                                              'mx-auto mt-2 mb-[0.625rem] w-fit rounded-full bg-tg-pill px-[0.625rem] py-1 text-[14px] font-medium text-white',
                                            )
                                            .children(dayLabel(line.date))
                                        : null,
                                      h.div
                                        .class(
                                          `flex ${line.mine ? 'justify-end' : 'justify-start'}${line.failed === undefined ? '' : ' flex-col items-end'}`,
                                        )
                                        .children(
                                          h.div
                                            .class(
                                              bubbleClass(
                                                line.mine,
                                                tail,
                                                line.media !== undefined
                                                  ? mediaLayout(line)
                                                  : 'text',
                                              ),
                                            )
                                            .children(
                                              ...(line.media !== undefined
                                                ? mediaBubble(
                                                    model,
                                                    chat.id,
                                                    line,
                                                    time,
                                                    tail
                                                      ? messageTail(
                                                          line.mine,
                                                          h,
                                                        )
                                                      : null,
                                                    h,
                                                  )
                                                : line.caption === undefined
                                                  ? [
                                                      line.text,
                                                      time,
                                                      tail
                                                        ? messageTail(
                                                            line.mine,
                                                            h,
                                                          )
                                                        : null,
                                                    ]
                                                  : [
                                                      h.div
                                                        .class(
                                                          '-mx-2 -mt-1 mb-[0.4rem] overflow-hidden rounded-[0.8rem]',
                                                        )
                                                        .children(
                                                          h.div
                                                            .class(
                                                              'relative h-[9.5rem] min-w-[15rem] bg-[linear-gradient(160deg,#6aa7d8_0%,#8f7fd8_55%,#3d4a7a_100%)]',
                                                            )
                                                            .children(
                                                              photoArt(h),
                                                              h.span
                                                                .class(
                                                                  'absolute bottom-2 left-2 rounded-full bg-black/35 px-2 py-[0.1rem] text-[12px] text-white',
                                                                )
                                                                .children(
                                                                  line.caption,
                                                                ),
                                                            ),
                                                        ),
                                                      h.div
                                                        .class('px-0.5')
                                                        .children(
                                                          line.text,
                                                          time,
                                                        ),
                                                      tail
                                                        ? messageTail(
                                                            line.mine,
                                                            h,
                                                          )
                                                        : null,
                                                    ]),
                                            ),
                                          line.failed === undefined
                                            ? null
                                            : failedRow(chat.id, line, h),
                                        ),
                                    )
                                }),
                              ),
                          ),
                    }),
                }),
                chat.kind === 'Channel'
                  ? h.div
                      .class(composerRowClass)
                      .children(
                        h.div
                          .class(
                            `${composerClass} flex flex-1 items-center justify-center text-sm text-tg-muted`,
                          )
                          .children('Replies are off'),
                      )
                  : h.div
                      .class(`${composerRowClass} items-end justify-center`)
                      .children(
                        Option.match(model.recording, {
                          onNone: () =>
                            h.div
                              .class(
                                `${composerClass} flex min-w-0 flex-1 items-center gap-0.5 px-1.5`,
                              )
                              .children(
                                // The paper clip opens the browser's own file
                                // picker: a label around a hidden file input.
                                h.label
                                  .class(
                                    `${iconButtonClass} tg-attach cursor-pointer`,
                                  )
                                  .attrs({
                                    title: 'Attach photos, videos or files',
                                  })
                                  .children(
                                    attachIcon(h),
                                    h.input
                                      .class('sr-only')
                                      .attrs({
                                        type: 'file',
                                        multiple: '',
                                        'aria-label': 'Attach',
                                      })
                                      .value('')
                                      .on('change', ({ files }) =>
                                        Message.ChoseAttachment({ files }),
                                      ),
                                  ),
                                h.input
                                  .class(
                                    `min-w-0 flex-1 bg-transparent px-2 py-[0.6rem] ${inputTextClass} text-tg-text outline-none placeholder:text-tg-muted`,
                                  )
                                  .attrs({
                                    type: 'text',
                                    placeholder: 'Message',
                                    'aria-label': 'Message',
                                  })
                                  .value(model.draft)
                                  .on('input', ({ value }) =>
                                    Message.UpdatedDraft({ value }),
                                  )
                                  // Enter sends, like Telegram; Shift+Enter is left alone.
                                  .on(
                                    'keydown',
                                    ({ key, shift, composing }) =>
                                      key === 'Enter' && !shift && !composing
                                        ? Message.ClickedSend()
                                        : undefined,
                                    { preventDefault: true },
                                  ),
                                iconButton(
                                  'Emoji',
                                  model.composerTool === 'Emoji',
                                  Message.ClickedEmoji(),
                                  emojiIcon(h),
                                  h,
                                ),
                              ),
                          onSome: recording => recordingBar(recording, h),
                        }),
                        h.span.class('flex shrink-0').children(
                          Option.isSome(model.recording)
                            ? h.button
                                .class(sendButtonClass)
                                .attrs({
                                  type: 'button',
                                  'aria-label': 'Send voice message',
                                })
                                .on('click', Message.ClickedSendRecording())
                                .children(sendIcon(h))
                            : model.draft.trim() === ''
                              ? h.button
                                  .class(sendButtonClass)
                                  .attrs({
                                    type: 'button',
                                    'aria-label': 'Record voice message',
                                    title: 'Record a voice message',
                                  })
                                  .on('click', Message.ClickedRecordVoice())
                                  .children(voiceIcon(h))
                              : h.button
                                  .class(sendButtonClass)
                                  .attrs({
                                    type: 'button',
                                    'aria-label': 'Send',
                                  })
                                  .on('click', Message.ClickedSend())
                                  .children(sendIcon(h)),
                        ),
                      ),
              )
            },
          }),
        ),
    )
}

// Placeholder rows while the saved session loads: varying title and preview
// widths so the list does not read as one repeated bar.
const skeletonRows = [
  [46, 72],
  [62, 54],
  [38, 80],
  [55, 64],
  [70, 48],
  [42, 76],
  [58, 60],
  [50, 70],
  [66, 52],
  [40, 68],
] as const

/** The chat shell's layout with shimmering placeholders, shown while the
 *  Telegram client starts and restores a saved session. */
export const loadingShell = (h: Html.H<Message>) =>
  h.section
    .class(shellClass)
    .attrs({ 'aria-label': 'Loading chats', 'aria-busy': 'true' })
    .children(
      h.aside
        .class(`${listClass} flex w-full shrink-0 flex-col md:w-[24.375rem]`)
        .children(
          h.div
            .class('flex items-center gap-2 px-3 pb-1 pt-3')
            .children(
              h.div.class(`${skeletonClass} size-10 rounded-full`),
              h.div.class(`${skeletonClass} h-10 flex-1 rounded-full`),
            ),
          h.div
            .class('flex gap-2 px-3 pb-2 pt-2')
            .children(
              ...[44, 64, 52, 68].map(width =>
                h.div
                  .class(`${skeletonClass} h-7 rounded-full`)
                  .style({ width: `${width}px` }),
              ),
            ),
          h.p
            .attr('role', 'status')
            .class('sr-only')
            .children('Loading chats…'),
          h.ul
            .class('m-0 min-h-0 flex-1 list-none overflow-hidden p-0 px-2 py-2')
            .children(
              ...skeletonRows.map(([title, preview], index) =>
                h.li
                  .class(
                    `${chatRowBase} cursor-default animate-skeleton-in motion-reduce:animate-none`,
                  )
                  .style({ animationDelay: `${index * 60}ms` })
                  .children(
                    h.div.class(
                      `${skeletonClass} size-[3.375rem] shrink-0 rounded-full`,
                    ),
                    h.div
                      .class('flex min-w-0 flex-1 flex-col gap-2')
                      .children(
                        h.div
                          .class('flex items-center justify-between gap-3')
                          .children(
                            h.div
                              .class(`${skeletonClass} h-3.5 rounded-full`)
                              .style({ width: `${title}%` }),
                            h.div.class(
                              `${skeletonClass} h-3 w-8 rounded-full`,
                            ),
                          ),
                        h.div
                          .class(`${skeletonClass} h-3 rounded-full`)
                          .style({ width: `${preview}%` }),
                      ),
                  ),
              ),
            ),
        ),
      h.section
        .class('relative hidden min-w-0 flex-1 flex-col md:flex')
        .children(
          h.div
            .class('flex flex-1 items-center justify-center')
            .children(
              h.p
                .class(
                  `${emptyPillClass} animate-skeleton-pulse motion-reduce:animate-none`,
                )
                .children('Connecting to Telegram…'),
            ),
        ),
    )
