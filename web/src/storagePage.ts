/**
 * What an account's files take on this device (`storage`), and clearing
 * them: by kind, by chat, all, or only what was not opened for a while.
 * What is nowhere but here (kept deleted messages, saved self-destructing
 * media, the song library) is never cleared, and the page says so.
 */
import * as Option from 'effect/Option'
import type { Html } from 'effect/ui/html'

import type { AccountPanel, StorageKind } from './accountPanelSchema'
import { Message } from './message'
import { byteSize } from './messageInfo'
import {
  dangerButton,
  panelHeading,
  panelHint,
  panelLoading,
  panelSelect,
} from './panelParts'
import { english, t, tCount } from './words'

type H = Html.H<Message>

const kindName: Readonly<Record<StorageKind, string>> = {
  photos: english('Photos'),
  videos: english('Videos'),
  voice: english('Voice and video messages'),
  music: english('Music'),
  files: english('Files'),
  small: english('Small pictures and stickers'),
  other: english('Other'),
}

const ages: ReadonlyArray<readonly [string, string]> = [
  ['0', english('Everything')],
  ['3', english('Unused for 3 days')],
  ['7', english('Unused for a week')],
  ['30', english('Unused for a month')],
]

export const storagePage = (panel: AccountPanel, h: H) => {
  const use = Option.getOrUndefined(panel.storage)
  if (use === undefined) {
    return panel.busy ? panelLoading(h) : null
  }
  const unusedDays = Number(panel.fields['age'] ?? '0')
  const all = use.parts.reduce((sum, part) => sum + part.size, 0)
  const clear = (
    what: string,
    which: {
      readonly kinds?: ReadonlyArray<StorageKind>
      readonly chats?: ReadonlyArray<string>
    },
  ): Message =>
    Message.AskedAccountCall({
      command: 'clear_storage',
      args: { clear: { ...which, unusedDays } },
      questions: [
        unusedDays === 0
          ? t(
              '{what}: the files are deleted from this device and loaded again when you open them. Messages stay, and so does everything that is only here.',
              { what },
            )
          : t(
              '{what}: the files not opened lately are deleted from this device and loaded again when you open them. Messages stay, and so does everything that is only here.',
              { what },
            ),
      ],
      act: t('Clear'),
    })
  const row = (
    key: string,
    name: string,
    size: number,
    count: number,
    message: Message,
  ) =>
    h.li
      .key(key)
      .class('flex items-center gap-2')
      .children(
        h.span.class('min-w-0 flex-1 truncate text-[15px]').children(name),
        h.span
          .class('text-[13px] text-tg-muted tabular-nums')
          .attrs({ title: tCount(count, '{count} file', '{count} files') })
          .children(byteSize(size)),
        dangerButton(
          t('Clear'),
          message,
          panel.busy || size === 0,
          h,
          t('Clear {what}', { what: name }),
        ),
      )
  return h.div
    .key('storage')
    .class('flex flex-col gap-2')
    .children(
      h.p
        .class('tg-storage-total m-0 text-[15px]')
        .children(
          t(
            '{files} of files that can be loaded again, {messages} of messages.',
            { files: byteSize(all), messages: byteSize(use.database) },
          ),
        ),
      h.p
        .class('tg-storage-kept m-0 text-[13px] text-tg-muted')
        .children(
          use.onlyHere > 0
            ? t(
                'Clearing never deletes what is only on this device: deleted messages that were kept, saved self-destructing media and your songs ({size}).',
                { size: byteSize(use.onlyHere) },
              )
            : t(
                'Clearing never deletes what is only on this device: deleted messages that were kept, saved self-destructing media and your songs.',
              ),
        ),
      panelSelect(
        {
          label: t('Clear##what'),
          value: panel.fields['age'] ?? '0',
          options: ages.map(([days, name]) => [days, t(name)] as const),
          disabled: panel.busy,
        },
        value => Message.UpdatedAccountField({ field: 'age', value }),
        h,
      ),
      dangerButton(
        t('Clear all files'),
        clear(t('All chats'), {}),
        panel.busy || all === 0,
        h,
      ),
      panelHeading(t('By kind'), h),
      h.ul
        .class('m-0 list-none p-0')
        .attrs({ 'aria-label': t('By kind') })
        .children(
          use.parts.map(part =>
            row(
              part.kind,
              t(kindName[part.kind]),
              part.size,
              part.count,
              clear(t(kindName[part.kind]), { kinds: [part.kind] }),
            ),
          ),
        ),
      panelHeading(t('By chat'), h),
      use.chats.length === 0 ? panelHint(t('Nothing.'), h) : null,
      h.ul
        .class('m-0 list-none p-0')
        .attrs({ 'aria-label': t('By chat') })
        .children(
          use.chats.map(chat =>
            row(
              chat.chatId,
              chat.title,
              chat.size,
              chat.count,
              clear(chat.title, { chats: [chat.chatId] }),
            ),
          ),
        ),
    )
}
