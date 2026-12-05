import * as Array from 'effect/Array'
import * as Option from 'effect/Option'
import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { faceFor, kindStatus, markFor, tintFor } from './chatFace'
import type { Chat } from './generated/core'
import {
  attachIcon,
  emojiIcon,
  moreIcon,
  phoneIcon,
  searchIcon,
  sendIcon,
  voiceIcon,
} from './icons'
import type { Model } from './main'
import { Message } from './message'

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
  return Array.filter(
    accountChats(model),
    chat =>
      !model.hiddenChatIds.includes(chat.id) &&
      (model.folder === 'All' || folderFor(chat.kind) === model.folder) &&
      (needle === '' || chat.title.toLowerCase().includes(needle)),
  )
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
  h: Html.H<Message>,
) => {
  if (unread > 0) {
    return h.div.class('tg-unread').children(String(unread))
  }
  if (mark === 'read') {
    return h.div
      .class(
        'shrink-0 text-base font-semibold tracking-[-0.12em] text-[#4fc3f7]',
      )
      .children('✓✓')
  }
  if (mark === 'sent') {
    return h.div
      .class('shrink-0 text-base font-semibold text-[#c8c8d0]')
      .children('✓')
  }
  return null
}

const menuButton = (
  label: string,
  message: Message,
  h: Html.H<Message>,
  className = menuItemClass,
) => h.button.class(className).on('click', message).children(label)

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
          `${listHidden(isOpen)} tg-panel tg-list w-full shrink-0 flex-col md:w-[22.5rem]`,
        )
        .children(
          h.div
            .class('flex items-center gap-2 px-3 pb-1 pt-3')
            .children(
              h.div
                .class('relative')
                .children(
                  h.button
                    .class('tg-avatar-button')
                    .attr('aria-label', 'Menu')
                    .on('click', Message.ClickedMenu())
                    .children(
                      Option.match(account, {
                        onNone: () => 'Y',
                        onSome: current => markFor(current.title),
                      }),
                    ),
                  model.menuOpen
                    ? h.div
                        .class(
                          'tg-menu absolute left-0 top-12 z-40 w-64 py-2',
                        )
                        .attrs({ role: 'menu', 'aria-label': 'Menu' })
                        .children(
                          h.div
                            .class('flex items-center gap-3 px-3 py-2')
                            .children(
                              h.div
                                .class('tg-avatar-button size-9 text-sm')
                                .children(
                                  Option.match(account, {
                                    onNone: () => 'Y',
                                    onSome: current => markFor(current.title),
                                  }),
                                ),
                              h.div
                                .class(
                                  'min-w-0 truncate text-[15px] font-medium',
                                )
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
                          menuButton(
                            'Saved messages',
                            Message.ClickedDismissMenu(),
                            h,
                          ),
                          menuButton(
                            'Archived chats',
                            Message.ClickedDismissMenu(),
                            h,
                          ),
                          menuButton(
                            'Settings',
                            Message.ClickedDismissMenu(),
                            h,
                          ),
                          h.button
                            .class('tg-menu-item justify-between')
                            .attr('aria-label', 'Add account')
                            .disabled(model.status === 'Busy')
                            .on('click', Message.ClickedAddAccount())
                            .children('Add account'),
                          h.button
                            .class(menuItemClass)
                            .attr('aria-label', 'Refresh chats')
                            .disabled(
                              model.status === 'Busy' ||
                                model.selectedAccountId === '',
                            )
                            .on('click', Message.ClickedRefresh())
                            .children('Refresh chats'),
                          h.div
                            .class('relative')
                            .children(
                              h.button
                                .class('tg-menu-item justify-between')
                                .attr('aria-label', 'More')
                                .on('click', Message.ClickedMore())
                                .children(
                                  'More',
                                  h.span
                                    .class('text-[#9a9aa8]')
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
              h.ul
                .class(
                  'm-0 min-h-0 flex-1 list-none overflow-y-auto px-2 py-2',
                )
                .children(
                  items.map(chat => {
                    const face = faceFor(model.faces, chat.id)
                    const selected = Option.match(model.maybeOpenChatId, {
                      onNone: () => false,
                      onSome: id => id === chat.id,
                    })
                    const preview =
                      face.preview === '' ? kindStatus[chat.kind] : face.preview
                    return h.li
                      .key(chat.id)
                      .class(
                        selected ? 'chat-row chat-row-selected' : 'chat-row',
                      )
                      .on('click', Message.ClickedChat({ id: chat.id }))
                      .children(
                        h.div
                          .class(
                            `flex size-12 shrink-0 items-center justify-center rounded-full text-base font-medium text-white ${tintFor(chat.kind)}`,
                          )
                          .children(markFor(chat.title)),
                        h.div
                          .class('min-w-0 flex-1')
                          .children(
                            h.div
                              .class(
                                'flex items-baseline justify-between gap-3',
                              )
                              .children(
                                h.div
                                  .class('truncate text-[15px] font-medium')
                                  .children(chat.title),
                                h.div
                                  .class('chat-row-meta shrink-0 text-xs')
                                  .children(
                                    model.mutedChatIds.includes(chat.id)
                                      ? 'Muted'
                                      : face.time,
                                  ),
                              ),
                            h.div
                              .class(
                                'flex items-center justify-between gap-3',
                              )
                              .children(
                                h.div
                                  .class('chat-row-meta truncate text-[13px]')
                                  .children(preview),
                                receipt(face.unread, face.receipt, h),
                              ),
                          ),
                      )
                  }),
                ),
          }),
        ),
      h.section
        .class(`${paneHidden(isOpen)} min-w-0 flex-1 flex-col`)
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
              return h.div
                .class('flex h-full w-full flex-col')
                .children(
                  h.header
                    .class(
                      'tg-header relative z-30 flex h-14 shrink-0 items-center gap-2 px-2',
                    )
                    .children(
                      h.button
                        .class(
                          'rounded-full px-3 py-2 text-sm text-[var(--tg-primary)] md:hidden',
                        )
                        .on('click', Message.ClickedBack())
                        .children('Back'),
                      h.div
                        .class(
                          `flex size-10 shrink-0 items-center justify-center rounded-full text-sm font-medium ${tintFor(chat.kind)}`,
                        )
                        .children(markFor(chat.title)),
                      h.div
                        .class('min-w-0 flex-1')
                        .children(
                          h.div
                            .class('truncate text-[15px] font-semibold')
                            .children(chat.title),
                          h.div
                            .class('truncate text-[13px] text-[#8eb8d4]')
                            .children(
                              muted
                                ? 'muted'
                                : chat.kind === 'Dialog'
                                  ? 'last seen recently'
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
                              h.div
                                .class('relative')
                                .children(
                                  h.button
                                    .class('tg-menu-item justify-between')
                                    .attr('aria-label', 'Auto-delete')
                                    .on('click', Message.ClickedAutoDelete())
                                    .children(
                                      'Auto-delete',
                                      h.span
                                        .class('text-[#9a9aa8]')
                                        .children(model.autoDelete),
                                    ),
                                  model.autoDeleteOpen
                                    ? h.div
                                        .class(
                                          'tg-menu absolute right-full top-0 z-40 mr-2 w-40 py-1.5',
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
                                                Message.ClickedAutoDeleteChoice(
                                                  {
                                                    value: label,
                                                  },
                                                ),
                                              )
                                              .children(label),
                                          ),
                                        )
                                    : null,
                                ),
                              h.button
                                .class('tg-menu-item')
                                .on('click', Message.ClickedMute())
                                .children(muted ? 'Unmute' : 'Mute'),
                              h.button
                                .class('tg-menu-item text-[#e25c5c]')
                                .on('click', Message.ClickedDeleteChat())
                                .children('Delete chat'),
                            )
                        : null,
                    ),
                  Array.match(face.lines, {
                    onEmpty: () =>
                      h.div
                        .class(
                          'flex min-h-0 flex-1 items-center justify-center text-sm text-[#9a9aa8]',
                        )
                        .children('No messages yet'),
                    onNonEmpty: lines =>
                      h.div
                        .class(
                          'flex min-h-0 flex-1 flex-col justify-end overflow-y-auto px-4 py-3',
                        )
                        .children(
                          lines.map((line, index) => {
                            const tail = isLastInGroup(lines, index)
                            const time = h.span
                              .class('bubble-time')
                              .children(line.time)
                            return h.div
                              .class(
                                `flex ${line.mine ? 'justify-end' : 'justify-start'} ${
                                  index === lines.length - 1
                                    ? ''
                                    : tail
                                      ? 'mb-2'
                                      : 'mb-0.5'
                                }`,
                              )
                              .children(
                                h.div
                                  .class(bubbleClass(line.mine, tail))
                                  .children(
                                    ...(line.caption === undefined
                                      ? [
                                          line.text,
                                          time,
                                          tail
                                            ? messageTail(line.mine, h)
                                            : null,
                                        ]
                                      : [
                                          h.div
                                            .class(
                                              'mb-1.5 overflow-hidden rounded-xl',
                                            )
                                            .children(
                                              h.div
                                                .class(
                                                  'flex h-36 items-end bg-gradient-to-br from-[#3a2f63] to-[#1c2438] px-3 py-2 text-sm text-white/80',
                                                )
                                                .children(line.caption),
                                            ),
                                          h.div
                                            .class('px-0.5')
                                            .children(line.text),
                                          time,
                                          tail
                                            ? messageTail(line.mine, h)
                                            : null,
                                        ]),
                                  ),
                              )
                          }),
                        ),
                  }),
                  chat.kind === 'Channel'
                    ? h.div
                        .class(
                          'tg-composer flex h-12 shrink-0 items-center justify-center text-sm text-[var(--tg-muted)]',
                        )
                        .children('Replies are off')
                    : h.div
                        .class(
                          'tg-composer flex w-full shrink-0 items-center gap-0.5 px-1.5',
                        )
                        .children(
                          iconButton(
                            'Emoji',
                            model.composerTool === 'Emoji',
                            Message.ClickedEmoji(),
                            emojiIcon(h),
                            h,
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
                            ),
                          iconButton(
                            'Attach',
                            model.composerTool === 'Attach',
                            Message.ClickedAttach(),
                            attachIcon(h),
                            h,
                          ),
                          model.draft.trim() === ''
                            ? iconButton(
                                'Voice message',
                                model.composerTool === 'Voice',
                                Message.ClickedVoice(),
                                voiceIcon(h),
                                h,
                              )
                            : iconButton(
                                'Send',
                                model.composerTool === 'Send',
                                Message.ClickedSend(),
                                sendIcon(h),
                                h,
                              ),
                        ),
                )
            },
          }),
        ),
    )
}
