/** The dialog, Commands and updates of `sendPreview.ts`. */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { sizeLabel } from './chatFace'
import { closeIcon, fileIcon, musicIcon, pencilIcon } from './icons'
import type { Model } from './main'
import { Message } from './message'
import { canInChat } from './networks'
import {
  type HowOffered,
  type SendHow,
  offeredFor,
  plainHow,
  settledHow,
  timerFrom,
  timersOf,
} from './sendHow'
import { type SendItem, canEdit } from './sendPreview'
import { readTags, smallCover } from './songTags'
import { kindForFile } from './telegram'
import { silent } from './webKitGtk'
import { t, tCount } from './words'

type Step = Component.Step<Model, Message, never>

const itemKind = (file: File): SendItem['kind'] => {
  const kind = kindForFile(file)
  return kind === 'photo' || kind === 'animation'
    ? 'picture'
    : kind === 'video'
      ? 'video'
      : kind === 'audio'
        ? 'music'
        : 'file'
}

let keys = 0

// A cover in the list, twice its size on the page for a dense screen.
const COVER_SIDE = 96

/** One file as the preview shows it. A song's tags are read from the file. */
const itemOf = async (file: File, key: number): Promise<SendItem> => {
  const kind = itemKind(file)
  if (kind === 'music') {
    const { title, artist, cover } = await readTags(file, file.name)
    const small =
      cover === undefined ? undefined : await smallCover(cover, COVER_SIDE)
    return {
      key,
      file,
      kind,
      url: small === undefined ? '' : URL.createObjectURL(small.blob),
      song: { title, artist },
    }
  }
  return {
    key,
    file,
    kind,
    url: kind === 'file' ? '' : URL.createObjectURL(file),
  }
}

/** Makes the picked files' pictures, then opens the preview. */
export const OpenSendPreview = Command.make(
  'OpenSendPreview',
  {
    args: {
      chatId: Schema.String,
      files: Schema.Array(Schema.instanceOf(File)),
    },
  },
  ({ chatId, files }) =>
    Effect.promise(async () =>
      Message.OpenedSendPreview({
        chatId,
        items: await Promise.all(
          files.map(file => {
            keys += 1
            return itemOf(file, keys)
          }),
        ),
      }),
    ),
)

/** Lets the pictures of a closed preview go. */
export const DropPictures = Command.make(
  'DropPictures',
  { args: { urls: Schema.Array(Schema.String) } },
  ({ urls }) =>
    Effect.sync(() => {
      urls.forEach(url => URL.revokeObjectURL(url))
      return Message.CompletedQuietly()
    }),
)

const urlsOf = (items: ReadonlyArray<SendItem>) =>
  items.flatMap(item => (item.url === '' ? [] : [item.url]))

const close = ($: Step, items: ReadonlyArray<SendItem>): Step => {
  const urls = urlsOf(items)
  const next = $.evolve({ sendPreview: Option.none() })
  return urls.length === 0 ? next : next.run(DropPictures.make({ urls }))
}

/**
 * The page's updates for the preview. `send` sends the files with a caption
 * to the chat (main.ts, which has the composer's reply and the networks).
 */
export const sendPreviewUpdates = (
  send: (
    $: Step,
    chatId: string,
    files: ReadonlyArray<File>,
    caption: string,
    how: SendHow,
  ) => Step,
) => ({
  // Files picked while the preview is open join it.
  OpenedSendPreview: (
    $: Step,
    {
      chatId,
      items,
    }: { readonly chatId: string; readonly items: ReadonlyArray<SendItem> },
  ): Step => {
    const open = Option.getOrUndefined($.model.sendPreview)
    // Another chat was opened meanwhile: nothing is sent there by mistake.
    if (!Option.contains($.model.maybeOpenChatId, chatId)) {
      return close($, items)
    }
    return $.evolve({
      sendPreview: Option.some({
        chatId,
        items: open?.chatId === chatId ? [...open.items, ...items] : items,
        // The composer's text goes along as the caption, as in Telegram.
        caption: open?.chatId === chatId ? open.caption : $.model.draft,
        how: open?.chatId === chatId ? open.how : plainHow,
      }),
    })
  },
  UpdatedSendCaption: ($: Step, { value }: { readonly value: string }): Step =>
    $.evolve({
      sendPreview: open =>
        Option.map(open, preview => ({ ...preview, caption: value })),
    }),
  ChoseSendHow: ($: Step, { how }: { readonly how: SendHow }): Step =>
    $.evolve({
      sendPreview: open => Option.map(open, preview => ({ ...preview, how })),
    }),
  ClickedRemoveSendItem: ($: Step, { key }: { readonly key: number }): Step =>
    Option.match($.model.sendPreview, {
      onNone: () => $,
      onSome: preview => {
        const left = preview.items.filter(item => item.key !== key)
        const gone = urlsOf(preview.items.filter(item => item.key === key))
        const next = $.evolve({
          sendPreview:
            left.length === 0
              ? Option.none()
              : Option.some({ ...preview, items: left }),
        })
        return gone.length === 0
          ? next
          : next.run(DropPictures.make({ urls: gone }))
      },
    }),
  // What was typed as a caption stays in the composer.
  ClosedSendPreview: ($: Step): Step =>
    Option.match($.model.sendPreview, {
      onNone: () => $,
      onSome: preview =>
        close(
          Option.contains($.model.maybeOpenChatId, preview.chatId)
            ? $.evolve({ draft: preview.caption })
            : $,
          preview.items,
        ),
    }),
  ClickedSendFiles: ($: Step): Step =>
    Option.match($.model.sendPreview, {
      onNone: () => $,
      onSome: preview =>
        send(
          close($, preview.items),
          preview.chatId,
          preview.items.map(item => item.file),
          preview.caption.trim(),
          settledHow(preview.how, offeredIn($.model, preview)),
        ),
    }),
})

/** What may be chosen for the files of a preview. */
const offeredIn = (
  model: Model,
  preview: {
    readonly chatId: string
    readonly items: ReadonlyArray<{ readonly kind: SendItem['kind'] }>
  },
): HowOffered =>
  offeredFor(
    preview.items.map(item => item.kind),
    {
      asFile: canInChat(model, preview.chatId, 'pictureFiles'),
      covered: canInChat(model, preview.chatId, 'mediaCover'),
      once: canInChat(model, preview.chatId, 'viewOnce'),
      timer: canInChat(model, preview.chatId, 'mediaTimer'),
    },
    model.faces.find(face => face.id === preview.chatId)?.kind === 'Dialog' ||
      model.accounts.some(account =>
        account.chats.some(
          chat => chat.id === preview.chatId && chat.kind === 'Dialog',
        ),
      ),
  )

/** What Android's Back closes: the preview. */
export const sendPreviewBack = (model: Model): Option.Option<Message> =>
  Option.map(model.sendPreview, () => Message.ClosedSendPreview())

/** What is being sent: "Send 3 photos", "Send a video", "Send 2 files". */
export const sendHeading = (
  items: ReadonlyArray<{ readonly kind: SendItem['kind'] }>,
): string => {
  const count = items.length
  const kinds = new Set(items.map(item => item.kind))
  // Photos and videos together are neither.
  if (kinds.size === 2 && kinds.has('picture') && kinds.has('video')) {
    return tCount(
      count,
      'Send {count} photo or video',
      'Send {count} photos and videos',
    )
  }
  switch (kinds.size === 1 ? items[0]?.kind : 'file') {
    case 'picture':
      return count === 1
        ? t('Send a photo')
        : tCount(count, 'Send {count} photo', 'Send {count} photos')
    case 'video':
      return count === 1
        ? t('Send a video')
        : tCount(count, 'Send {count} video', 'Send {count} videos')
    case 'music':
      return count === 1
        ? t('Send a song')
        : tCount(count, 'Send {count} song', 'Send {count} songs')
    default:
      return count === 1
        ? t('Send a file')
        : tCount(count, 'Send {count} file', 'Send {count} files')
  }
}

const remove = (item: SendItem, h: Html.H<Message>, className: string) =>
  h.button
    .class(
      `flex size-7 shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 p-0 ${className}`,
    )
    .attrs({
      type: 'button',
      'aria-label': t('Remove {file}', { file: item.file.name }),
    })
    .on('click', Message.ClickedRemoveSendItem({ key: item.key }))
    .children(closeIcon(h))

const picture = (item: SendItem, alone: boolean, h: Html.H<Message>) =>
  h.div
    .key(String(item.key))
    .class(
      `tg-send-item relative overflow-hidden rounded-tg-thumb bg-black ${alone ? 'col-span-full flex max-h-[46dvh] justify-center' : 'aspect-square'}`,
    )
    .children(
      item.kind === 'video'
        ? h.video
            // By its file, never another in the same element (mediaView.ts).
            .key(`video:${item.url}`)
            .class(
              alone ? 'max-h-[46dvh] max-w-full' : 'size-full object-cover',
            )
            .attrs({
              src: item.url,
              preload: 'metadata',
              playsinline: '',
              'aria-label': item.file.name,
              ...(alone ? { controls: '' } : {}),
            })
            .prop('muted', !alone && silent().muted)
            .prop('volume', alone ? 1 : silent().volume)
        : h.img
            .class(
              alone
                ? 'max-h-[46dvh] max-w-full object-contain'
                : 'size-full object-cover',
            )
            .attrs({ src: item.url, alt: item.file.name }),
      canEdit(item)
        ? h.button
            .class(
              'absolute top-1 right-9 flex size-7 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-black/55 p-0 text-white hover:bg-black/75',
            )
            .attrs({
              type: 'button',
              'aria-label': t('Edit {file}', { file: item.file.name }),
            })
            .on('click', Message.ClickedEditItem({ key: item.key }))
            .children(pencilIcon(h))
        : null,
      remove(
        item,
        h,
        'absolute top-1 right-1 bg-black/55 text-white hover:bg-black/75',
      ),
    )

const row = (item: SendItem, h: Html.H<Message>) =>
  h.div
    .key(String(item.key))
    .class('tg-send-item col-span-full flex items-center gap-3 py-1')
    .children(
      item.url === ''
        ? h.span
            .class(
              'flex size-11 shrink-0 items-center justify-center rounded-tg-avatar bg-tg-primary text-tg-primary-text',
            )
            .children(item.kind === 'music' ? musicIcon(h) : fileIcon(h))
        : h.img
            .class('size-11 shrink-0 rounded-tg-thumb object-cover')
            .attrs({ src: item.url, alt: '' }),
      h.span
        .class('flex min-w-0 flex-1 flex-col')
        .children(
          h.span
            .class('truncate text-[15px] font-medium')
            .children(item.song?.title ?? item.file.name),
          h.span
            .class('truncate text-[13px] text-tg-muted')
            .children(
              item.song === undefined || item.song.artist === ''
                ? sizeLabel(item.file.size)
                : `${item.song.artist} · ${sizeLabel(item.file.size)}`,
            ),
        ),
      remove(item, h, 'bg-transparent text-tg-muted hover:bg-tg-hover'),
    )

const check = (label: string, on: boolean, how: SendHow, h: Html.H<Message>) =>
  h.label
    .key(label)
    .class('flex cursor-pointer items-center gap-2 py-1 text-[15px]')
    .children(
      h.input
        .attrs({ type: 'checkbox' })
        .class('size-[1.1rem] accent-[var(--tg-primary)]')
        .prop('checked', on)
        .on('change', Message.ChoseSendHow({ how })),
      label,
    )

/** How photos and videos go: as files, covered, or for a moment only. */
const choices = (how: SendHow, offered: HowOffered, h: Html.H<Message>) => {
  const timers = timersOf(offered)
  const asFile = how.asFile && offered.asFile
  const rows = [
    offered.asFile
      ? check(
          t('Send as a file, nothing made smaller'),
          asFile,
          { ...how, asFile: !asFile },
          h,
        )
      : null,
    offered.covered && !asFile
      ? check(
          t('Covered until a tap'),
          how.covered,
          { ...how, covered: !how.covered },
          h,
        )
      : null,
    timers.length > 0 && !asFile
      ? h.label
          .key('timer')
          .class('flex items-center gap-2 py-1 text-[15px]')
          .children(
            h.span.class('flex-1').children(t('Once it is opened')),
            h.select
              .class(
                'min-w-0 cursor-pointer rounded-tg-field border-2 border-tg-border bg-tg-panel px-2 py-1 text-[15px] text-tg-text outline-none focus:border-tg-primary',
              )
              .attrs({ 'aria-label': t('Once it is opened') })
              .on('change', ({ value }) =>
                Message.ChoseSendHow({
                  how: { ...how, timer: timerFrom(value) },
                }),
              )
              .children(
                ...timers.map(timer =>
                  h.option
                    .attrs({ value: String(timer.value) })
                    .prop('selected', timer.value === how.timer)
                    .children(timer.label),
                ),
              ),
          )
      : null,
  ].filter(row => row !== null)
  return rows.length === 0
    ? null
    : h.div.class('mt-2 flex shrink-0 flex-col').children(...rows)
}

/** The dialog over the chat: the files, a caption, Cancel and Send. */
export const sendPreviewDialog = (model: Model, h: Html.H<Message>) => {
  const preview = Option.getOrUndefined(model.sendPreview)
  if (
    preview === undefined ||
    !Option.contains(model.maybeOpenChatId, preview.chatId)
  ) {
    return null
  }
  const { items } = preview
  const heading = sendHeading(items)
  const isPicture = (item: SendItem) =>
    item.kind === 'picture' || item.kind === 'video'
  const pictures = items.filter(isPicture).length
  return h.div
    .class(
      'fixed inset-0 z-100 flex items-center justify-center bg-black/45 p-4',
    )
    .children(
      h.div
        .class(
          'tg-send-preview animate-menu-in flex max-h-[calc(100dvh-2rem)] w-full max-w-[26rem] flex-col rounded-tg-panel bg-tg-panel p-4 text-tg-text shadow-tg-panel',
        )
        .attrs({ role: 'dialog', 'aria-modal': 'true', 'aria-label': heading })
        .children(
          h.h2.class('m-0 mb-3 text-[18px] font-semibold').children(heading),
          h.div
            .class(
              `grid min-h-0 gap-1 overflow-y-auto ${pictures === 2 ? 'grid-cols-2' : 'grid-cols-3'}`,
            )
            .children(
              ...items.map(item =>
                isPicture(item)
                  ? picture(item, items.length === 1, h)
                  : row(item, h),
              ),
            ),
          h.textarea
            .class(
              'mt-3 max-h-[7rem] min-h-[2.75rem] w-full shrink-0 resize-none rounded-tg-field border-2 border-tg-border bg-transparent px-3 py-2 text-[16px] text-tg-text outline-none placeholder:text-tg-muted focus:border-tg-primary',
            )
            .attrs({
              rows: '1',
              placeholder: t('Caption'),
              'aria-label': t('Caption'),
            })
            .value(preview.caption)
            .on('input', ({ value }) => Message.UpdatedSendCaption({ value })),
          choices(preview.how, offeredIn(model, preview), h),
          h.div
            .class('mt-3 flex shrink-0 justify-end gap-1')
            .children(
              h.button
                .class(textButton)
                .attrs({ type: 'button' })
                .on('click', Message.ClosedSendPreview())
                .children(t('Cancel')),
              h.button
                .class(textButton)
                .attrs({ type: 'button' })
                .on('click', Message.ClickedSendFiles())
                .children(t('Send')),
            ),
        ),
    )
}

const textButton =
  'cursor-pointer rounded-tg-button border-0 bg-transparent px-3 py-2 text-[14px] font-semibold case-tg-action text-tg-primary hover:bg-tg-hover disabled:opacity-50'
