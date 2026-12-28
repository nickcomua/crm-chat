/**
 * Link media in the thread (linkMedia.ts): the play and download button
 * under a TikTok, Instagram or YouTube link, its progress, and the media
 * once kept. A video or photo shows in the bubble and opens the viewer; a
 * post's several show as an album; a track plays in the Player. Each item
 * is a line of its own (`linkItems`), so they behave as Telegram's media.
 * Commands and handlers: `linkMediaUpdates.ts`.
 */
import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { type ChatLine, fileKey } from './chatFace'
import { downloadIcon, playIcon } from './icons'
import { downloadableLink, linkItems, linkKey, siteName } from './linkMedia'
import type { Model } from './main'
import { albumCell, listen } from './mediaView'
import { Message } from './message'
import { t } from './words'

// View

const BUTTON =
  'tg-link-media-button mt-[6px] flex w-full cursor-pointer items-center justify-center gap-[8px] rounded-tg-thumb border-0 bg-tg-primary/10 px-[10px] py-[7px] text-[14px] font-medium text-tg-primary hover:bg-tg-primary/15 disabled:cursor-default disabled:opacity-70 group-[.bubble-out]/bubble:bg-tg-bubble-meta/15 group-[.bubble-out]/bubble:text-tg-bubble-meta'

/** "Downloading… 42%" from the first file's reported progress. */
const progressLabel = (model: Model, chatId: string, messageId: string) => {
  const loading = model.linkMedia.loading[linkKey(chatId, messageId)]
  const moving =
    loading === undefined
      ? undefined
      : model.transfers[fileKey(model.selectedAccountId, loading)]
  return moving === undefined || moving.total <= 0
    ? t('Downloading…')
    : t('Downloading… {percent}%', {
        percent: Math.round(Math.min(1, moving.done / moving.total) * 100),
      })
}

/** The downloaded media, laid out as Telegram lays out media. */
const keptMedia = (
  model: Model,
  chatId: string,
  line: ChatLine,
  h: Html.H<Message>,
): View.Input<Message> => {
  const items = linkItems(line)
  const visual = items.filter(
    item => item.media?.kind === 'photo' || item.media?.kind === 'video',
  )
  const tracks = items.filter(item => item.media?.kind === 'audio')
  return h.div.class('tg-link-media mt-[6px] flex flex-col gap-[2px]').children(
    visual.length === 0
      ? null
      : h.div
          .class(
            'tg-album flex w-[min(22.5rem,70vw)] flex-wrap gap-[2px] overflow-hidden rounded-tg-thumb',
          )
          .attrs({
            role: 'group',
            'aria-label':
              visual.length === 1
                ? t('Downloaded media')
                : t('Album of {count}', { count: visual.length }),
          })
          .children(
            ...visual.map(item =>
              h.div
                .key(item.id ?? '')
                .class(
                  visual.length === 1
                    ? 'flex w-full'
                    : 'flex basis-[calc(50%-1px)] grow',
                )
                .children(
                  albumCell(
                    model,
                    chatId,
                    item,
                    ratioOf(item, visual.length),
                    h,
                  ),
                ),
            ),
          ),
    ...tracks.map(item =>
      item.media === undefined
        ? null
        : h.div
            .key(item.id ?? '')
            .children(listen(model, chatId, item, item.media, h)),
    ),
  )
}

const ratioOf = (line: ChatLine, count: number): number => {
  const media = line.media
  const ratio =
    media === undefined || media.width <= 0 || media.height <= 0
      ? count === 1
        ? 9 / 16
        : 1
      : media.width / media.height
  return Math.min(2.4, Math.max(0.5, ratio))
}

/**
 * Under a text message's link with a downloader: the media once kept, or
 * the button (with its progress, or why it failed). Nothing otherwise, and
 * nothing in the browser, which has no downloader.
 */
export const linkMediaBlock = (
  model: Model,
  chatId: string,
  line: ChatLine,
  h: Html.H<Message>,
): View.Input<Message> => {
  const messageId = line.id
  if (messageId === undefined) {
    return null
  }
  if (line.linkMedia !== undefined && line.linkMedia.media.length > 0) {
    return keptMedia(model, chatId, line, h)
  }
  const link = downloadableLink(model.linkMedia, line)
  if (link === undefined || !model.inApp) {
    return null
  }
  const key = linkKey(chatId, messageId)
  const loading = key in model.linkMedia.loading
  const failed = model.linkMedia.failed[key]
  const music = link.site === 'youTubeMusic'
  return h.div.children(
    h.button
      .class(BUTTON)
      .attrs({
        type: 'button',
        'data-site': link.site,
        'aria-label': music
          ? t('Play from {site}', { site: siteName[link.site] })
          : t('Play or download from {site}', { site: siteName[link.site] }),
        ...(loading ? { disabled: '', 'aria-busy': 'true' } : {}),
      })
      .on(
        'click',
        Message.ClickedLinkMedia({ chatId, messageId, url: link.url }),
      )
      .children(
        h.span.class('flex').children(loading ? downloadIcon(h) : playIcon(h)),
        loading
          ? progressLabel(model, chatId, messageId)
          : music
            ? t('Play')
            : t('Play / Download'),
      ),
    failed === undefined
      ? null
      : h.div
          .class('tg-link-media-error pt-[4px] text-[13px] text-tg-danger')
          .attr('role', 'alert')
          .children(failed),
  )
}
