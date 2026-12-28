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
import { dangerButton, panelLoading } from './panelParts'
import {
  actionRow,
  emptyRow,
  pickRow,
  settingsBody,
  settingsGroup,
  settingsPage,
  thingRow,
} from './settingsParts'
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
    thingRow(
      {
        key,
        title: name,
        details: [
          `${byteSize(size)} · ${tCount(count, '{count} file', '{count} files')}`,
        ],
      },
      dangerButton(
        t('Clear'),
        message,
        panel.busy || size === 0,
        h,
        t('Clear {what}', { what: name }),
      ),
      h,
    )
  return settingsPage(
    'storage',
    [
      settingsGroup(
        {
          key: 'all',
          hint: h.span
            .class('tg-storage-kept')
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
        },
        [
          settingsBody(
            'total',
            h.p
              .class('tg-storage-total m-0')
              .children(
                t(
                  '{files} of files that can be loaded again, {messages} of messages.',
                  { files: byteSize(all), messages: byteSize(use.database) },
                ),
              ),
            h,
          ),
          pickRow(
            {
              label: t('Clear##what'),
              value: panel.fields['age'] ?? '0',
              options: ages.map(([days, name]) => [days, t(name)] as const),
              disabled: panel.busy,
            },
            value => Message.UpdatedAccountField({ field: 'age', value }),
            h,
          ),
          actionRow(
            {
              label: t('Clear all files'),
              message: clear(t('All chats'), {}),
              disabled: panel.busy || all === 0,
              danger: true,
            },
            h,
          ),
        ],
        h,
      ),
      // With no files there are no kinds of them.
      use.parts.length === 0
        ? null
        : settingsGroup(
            { title: t('By kind'), list: t('By kind') },
            use.parts.map(part =>
              row(
                part.kind,
                t(kindName[part.kind]),
                part.size,
                part.count,
                clear(t(kindName[part.kind]), { kinds: [part.kind] }),
              ),
            ),
            h,
          ),
      settingsGroup(
        {
          title: t('By chat'),
          ...(use.chats.length === 0 ? {} : { list: t('By chat') }),
        },
        use.chats.length === 0
          ? emptyRow(t('Nothing.'), h)
          : use.chats.map(chat =>
              row(
                chat.chatId,
                chat.title,
                chat.size,
                chat.count,
                clear(chat.title, { chats: [chat.chatId] }),
              ),
            ),
        h,
      ),
    ],
    h,
  )
}
