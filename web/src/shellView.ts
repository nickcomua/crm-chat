import * as Array from 'effect/Array'
import * as Option from 'effect/Option'
import { Mount, type View } from 'effect/ui'
import type { Html } from 'effect/ui/html'
import { VirtualList } from 'effect/ui/kit'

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
import { avatar, mediaBubble, mediaBubbleClass } from './mediaView'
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

const bubbleClass = (mine: boolean, tail: boolean): string =>
  `tg-bubble ${mine ? 'tg-bubble-out' : 'tg-bubble-in'} ${
    tail ? (mine ? 'tg-bubble-tail-out' : 'tg-bubble-tail-in') : ''
  }`

const messageTail = <Message>(mine: boolean, h: Html.H<Message>) =>
  h.span
    .attr('aria-hidden', 'true')
    .class(mine ? 'bubble-tail bubble-tail-out' : 'bubble-tail bubble-tail-in')

const menuItemClass = 'tg-menu-item'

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
      .class(muted ? 'tg-unread tg-unread-muted' : 'tg-unread')
      .children(String(unread))
  }
  if (mark === 'read') {
    return h.span
      .class('tg-receipt tg-receipt-read')
      .attrs({ role: 'img', 'aria-label': 'Read' })
      .children(checksIcon(h))
  }
  if (mark === 'sent') {
    return h.span
      .class('tg-receipt')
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
) => [h.span.class('tg-menu-icon').children(icon), h.span.children(label)]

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

/**
 * Under a message Telegram refused, as in Telegram: why, and Retry (when
 * sending again can work) or Delete.
 */
const failedRow = (chatId: string, line: ChatLine, h: Html.H<Message>) => {
  const messageId = line.id ?? ''
  return h.div
    .class('tg-failed')
    .attr('role', 'alert')
    .children(
      h.span.class('tg-failed-icon').attr('aria-hidden', 'true').children('!'),
      h.span.children('Not sent'),
      line.failed?.retry === true
        ? h.button
            .class('tg-failed-action')
            .attrs({ type: 'button', 'aria-label': 'Retry sending' })
            .on('click', Message.ClickedRetrySend({ chatId, messageId }))
            .children('Retry')
        : null,
      h.button
        .class('tg-failed-action')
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
    .class(
      'tg-composer tg-recording flex min-w-0 flex-1 items-center gap-3 px-3',
    )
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
      h.span.class('tg-recording-dot').attr('aria-hidden', 'true'),
      h.span
        .class('tg-recording-time')
        .children(`${durationLabel(recording.elapsed)},${tenths}`),
      h.div
        .class('tg-recording-levels')
        .attr('aria-hidden', 'true')
        .children(
          ...levels.map(level =>
            h.span.class('tg-recording-level').style({
              height: `${Math.round(3 + Math.min(1, level * 2.5) * 19)}px`,
            }),
          ),
        ),
      h.button
        .class('tg-recording-cancel')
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
    .class('tg-icon-button')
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
    avatar(model, chat, 'size-12 text-base', h),
    h.div
      .class('min-w-0 flex-1')
      .children(
        h.div
          .class('flex items-baseline justify-between gap-3')
          .children(
            h.div.class('chat-title truncate').children(chat.title),
            h.div
              .class('chat-row-meta shrink-0 text-xs')
              .children(
                model.mutedChatIds.includes(chat.id) ? 'Muted' : face.time,
              ),
          ),
        h.div
          .class('flex items-center justify-between gap-3')
          .children(
            h.div
              .class('chat-row-meta truncate text-[13px]')
              .children(
                ...(draft === undefined
                  ? [preview]
                  : [
                      h.span.class('tg-draft-label').children('Draft: '),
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
    .class('tg-shell')
    .attr('aria-label', 'Telegram chats')
    .children(
      h.aside
        .class(
          `${listHidden(isOpen)} tg-panel tg-list w-full shrink-0 flex-col md:w-[24.375rem]`,
        )
        .children(
          h.div.class('flex items-center gap-2 px-3 pb-1 pt-3').children(
            h.div.class('relative').children(
              h.button
                .class('tg-menu-button')
                .attr('aria-label', 'Menu')
                .on('click', Message.ClickedMenu())
                .children(hamburgerIcon(h)),
              model.menuOpen
                ? h.div
                    .class('tg-menu absolute left-0 top-12 z-40 w-64 py-2')
                    .attrs({ role: 'menu', 'aria-label': 'Menu' })
                    .children(
                      h.div.class('flex items-center gap-3 px-3 py-2').children(
                        h.div.class('tg-avatar-button size-9 text-sm').children(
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
                      h.div.class('tg-menu-divider'),
                      menuButton(
                        bookmarkIcon(h),
                        'Saved messages',
                        Message.ClickedDismissMenu(),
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
                      h.div.class('tg-menu-divider'),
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
                          .class('tg-menu-item justify-between')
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
                                'tg-menu absolute left-full top-0 z-40 ml-2 w-52 py-2',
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
            h.label.class('tg-search-field').children(
              h.span.class('tg-search-icon').children(searchIcon(h)),
              h.input
                .class('tg-search')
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
            .class('tg-folders')
            .attrs({ role: 'tablist', 'aria-label': 'Chat folders' })
            .children(
              folders.map(folder =>
                h.button
                  .key(folder)
                  .class(
                    model.folder === folder
                      ? 'tg-folder tg-folder-active'
                      : 'tg-folder',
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
                        'tg-scroll min-h-0 flex-1 overflow-y-auto px-2 py-2',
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
                              .class(
                                selected
                                  ? 'chat-row chat-row-selected'
                                  : 'chat-row',
                              )
                              .on('click', Message.ClickedChat({ id: chat.id }))
                              .children(...chatRowContent(model, chat, h))
                          }),
                        ),
                    ),
              }),
          }),
        ),
      h.section
        .class(`${paneHidden(isOpen)} relative min-w-0 flex-1 flex-col`)
        .attr('aria-label', 'Open chat')
        .children(
          Option.match(opened, {
            onNone: () =>
              h.div
                .class('flex flex-1 items-center justify-center')
                .children(
                  h.p
                    .class('tg-empty-pill')
                    .children('Select a chat to start messaging'),
                ),
            onSome: chat => {
              const face = faceFor(model.faces, chat.id)
              const muted = model.mutedChatIds.includes(chat.id)
              return h.div.class('flex h-full w-full flex-col').children(
                h.header
                  .class(
                    'tg-header relative z-30 flex h-14 shrink-0 items-center gap-2 px-2',
                  )
                  .children(
                    h.button
                      .class('tg-icon-button tg-back')
                      .attr('aria-label', 'Back')
                      .on('click', Message.ClickedBack())
                      .children(backIcon(h)),
                    avatar(model, chat, 'size-10 text-sm', h),
                    h.div
                      .class('min-w-0 flex-1')
                      .children(
                        h.div
                          .class('truncate text-[15px] font-semibold')
                          .children(chat.title),
                        h.div
                          .class('truncate text-[13px] text-[var(--tg-muted)]')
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
                      .class('tg-icon-button relative')
                      .attr('aria-label', 'Chat menu')
                      .on('click', Message.ClickedHeaderMenu())
                      .children(moreIcon(h)),
                    model.headerMenuOpen
                      ? h.div
                          .class(
                            'tg-menu absolute right-2 top-12 z-40 w-52 py-1.5',
                          )
                          .attrs({ role: 'menu', 'aria-label': 'Chat menu' })
                          .children(
                            h.div.class('relative').children(
                              h.button
                                .class('tg-menu-item justify-between')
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
                                      'tg-menu absolute right-full -top-1.5 z-40 mr-1 w-40 py-1.5',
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
                                          .class('tg-menu-item')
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
                              .class('tg-menu-item')
                              .on('click', Message.ClickedMute())
                              .children(
                                ...menuLabel(
                                  muted ? bellIcon(h) : bellOffIcon(h),
                                  muted ? 'Unmute' : 'Mute',
                                  h,
                                ),
                              ),
                            h.button
                              .class('tg-menu-item tg-menu-danger')
                              .on('click', Message.ClickedDeleteChat())
                              .children(
                                ...menuLabel(trashIcon(h), 'Delete chat', h),
                              ),
                          )
                      : null,
                  ),
                face.older === 'Loading'
                  ? h.div
                      .class('tg-older-loading')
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
                              'tg-scroll min-h-0 flex-1 overflow-y-auto px-4 py-3',
                            ),
                          )
                          .children(
                            virtualList.list(h.div.class('tg-thread')).children(
                              virtualList.items.map(index => {
                                const line = lines[index]!
                                const tail = isLastInGroup(lines, index)
                                const time = h.span
                                  .class('bubble-time')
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
                                          .class('tg-date-pill')
                                          .children(dayLabel(line.date))
                                      : null,
                                    h.div
                                      .class(
                                        `flex ${line.mine ? 'justify-end' : 'justify-start'}${line.failed === undefined ? '' : ' flex-col items-end'}`,
                                      )
                                      .children(
                                        h.div
                                          .class(
                                            line.media !== undefined
                                              ? mediaBubbleClass(
                                                  line,
                                                  bubbleClass(line.mine, tail),
                                                )
                                              : bubbleClass(line.mine, tail),
                                          )
                                          .children(
                                            ...(line.media !== undefined
                                              ? mediaBubble(
                                                  model,
                                                  chat.id,
                                                  line,
                                                  time,
                                                  tail
                                                    ? messageTail(line.mine, h)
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
                                                      .class('tg-photo')
                                                      .children(
                                                        h.div
                                                          .class('tg-photo-art')
                                                          .children(
                                                            photoArt(h),
                                                            h.span
                                                              .class(
                                                                'tg-photo-caption',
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
                      .class(
                        'tg-composer flex h-12 shrink-0 items-center justify-center text-sm text-[var(--tg-muted)]',
                      )
                      .children('Replies are off')
                  : h.div
                      .class(
                        'tg-composer-dock flex shrink-0 items-end justify-center gap-2',
                      )
                      .children(
                        Option.match(model.recording, {
                          onNone: () =>
                            h.div
                              .class(
                                'tg-composer flex min-w-0 flex-1 items-center gap-0.5 px-1.5',
                              )
                              .children(
                                // The paper clip opens the browser's own file
                                // picker: a label around a hidden file input.
                                h.label
                                  .class('tg-icon-button tg-attach')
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
                                  .class('tg-composer-input')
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
                        h.span.class('tg-send-button').children(
                          Option.isSome(model.recording)
                            ? h.button
                                .class('tg-icon-button')
                                .attrs({
                                  type: 'button',
                                  'aria-label': 'Send voice message',
                                })
                                .on('click', Message.ClickedSendRecording())
                                .children(sendIcon(h))
                            : model.draft.trim() === ''
                              ? h.button
                                  .class('tg-icon-button')
                                  .attrs({
                                    type: 'button',
                                    'aria-label': 'Record voice message',
                                    title: 'Record a voice message',
                                  })
                                  .on('click', Message.ClickedRecordVoice())
                                  .children(voiceIcon(h))
                              : h.button
                                  .class('tg-icon-button')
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
    .class('tg-shell')
    .attrs({ 'aria-label': 'Loading chats', 'aria-busy': 'true' })
    .children(
      h.aside
        .class(
          'tg-panel tg-list flex w-full shrink-0 flex-col md:w-[24.375rem]',
        )
        .children(
          h.div
            .class('flex items-center gap-2 px-3 pb-1 pt-3')
            .children(
              h.div.class('tg-skeleton size-10 rounded-full'),
              h.div.class('tg-skeleton h-10 flex-1 rounded-full'),
            ),
          h.div
            .class('flex gap-2 px-3 pb-2 pt-2')
            .children(
              ...[44, 64, 52, 68].map(width =>
                h.div
                  .class('tg-skeleton h-7 rounded-full')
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
                  .class('chat-row tg-skeleton-row')
                  .style({ animationDelay: `${index * 60}ms` })
                  .children(
                    h.div.class('tg-skeleton shrink-0 rounded-full'),
                    h.div
                      .class('flex min-w-0 flex-1 flex-col gap-2')
                      .children(
                        h.div
                          .class('flex items-center justify-between gap-3')
                          .children(
                            h.div
                              .class('tg-skeleton h-3.5 rounded-full')
                              .style({ width: `${title}%` }),
                            h.div.class('tg-skeleton h-3 w-8 rounded-full'),
                          ),
                        h.div
                          .class('tg-skeleton h-3 rounded-full')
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
                .class('tg-empty-pill tg-skeleton-pill')
                .children('Connecting to Telegram…'),
            ),
        ),
    )
