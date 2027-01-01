/**
 * A link's preview card, as Telegram draws it in a text bubble: an accent
 * bar, the site, the title and description, and the picture or media
 * Telegram fetched for the link (crates/telegram `link_preview.rs`). A tap
 * opens the link the way a link in the text does; on a link the app can
 * play (linkMedia.ts), it plays it in the chat as the button below does.
 */
import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import type { ChatLine, Media } from './chatFace'
import { playIcon } from './icons'
import { downloadableLink, siteName } from './linkMedia'
import type { Model } from './main'
import { stillOf } from './mediaView'
import { Message } from './message'
import { t } from './words'

// The card's colour follows the link colour (richText.ts): the accent, in
// an outgoing bubble that one's.
const ACCENT = 'text-tg-primary group-[.bubble-out]/bubble:text-tg-bubble-meta'
const BAR =
  'bg-tg-primary group-[.bubble-out]/bubble:bg-tg-bubble-meta opacity-90'

const picture = (
  model: Model,
  media: Media,
  large: boolean,
  plays: boolean,
  h: Html.H<Message>,
): View.Input<Message> => {
  const { image, blurred } = stillOf(model, media)
  const playable =
    plays ||
    media.kind === 'video' ||
    media.kind === 'animation' ||
    media.kind === 'videoNote'
  return h.div
    .class(
      large
        ? 'tg-link-preview-media relative mt-[6px] w-full overflow-hidden rounded-tg-thumb bg-[rgba(0,0,0,0.08)]'
        : 'tg-link-preview-thumb relative float-right ml-[8px] mb-[4px] size-[56px] shrink-0 overflow-hidden rounded-tg-inset bg-[rgba(0,0,0,0.08)]',
    )
    .style(
      large && media.width > 0 && media.height > 0
        ? {
            aspectRatio: `${media.width} / ${Math.max(media.height, media.width / 2)}`,
          }
        : large
          ? { aspectRatio: '16 / 9' }
          : {},
    )
    .children(
      image === undefined
        ? null
        : h.img
            .class(
              `size-full object-cover${blurred ? ' tg-blur blur-[14px] scale-[1.12]' : ''}`,
            )
            .attrs({ src: image, alt: '', draggable: 'false' }),
      playable && large
        ? h.div
            .class('absolute inset-0 flex items-center justify-center')
            .children(
              h.span
                .class(
                  'flex size-[44px] items-center justify-center rounded-tg-round bg-black/45 text-[20px] text-white',
                )
                .children(playIcon(h)),
            )
        : null,
    )
}

/** The card, or nothing for a line without a preview. */
export const linkPreviewCard = (
  model: Model,
  chatId: string,
  line: ChatLine,
  h: Html.H<Message>,
): View.Input<Message> => {
  const preview = line.linkPreview
  if (preview === undefined) {
    return null
  }
  const kept = (line.linkMedia?.media.length ?? 0) > 0
  // The link the card shows, not another one in the text.
  const link =
    model.inApp && !kept
      ? downloadableLink(model.linkMedia, { ...line, entities: [] })
      : undefined
  const play =
    link === undefined || line.id === undefined
      ? undefined
      : {
          site: link.site,
          message: Message.ClickedLinkMedia({
            chatId,
            messageId: line.id,
            url: link.url,
          }),
        }
  // Once downloaded, the media itself is under the card.
  const first = kept ? undefined : preview.media?.[0]
  const large = preview.large === true
  const site = preview.site ?? ''
  const title = preview.title ?? ''
  const description = preview.description ?? ''
  const shown =
    first === undefined
      ? null
      : picture(
          model,
          first,
          large,
          play !== undefined && play.site !== 'youTubeMusic',
          h,
        )
  const text = [
    site === ''
      ? null
      : h.div
          .class(
            `tg-link-preview-site truncate text-[14px] font-semibold ${ACCENT}`,
          )
          .children(site),
    title === ''
      ? null
      : h.div
          .class(
            'tg-link-preview-title text-[14px] font-semibold leading-[18px]',
          )
          .children(title),
    description === ''
      ? null
      : h.div
          .class(
            'tg-link-preview-description line-clamp-6 whitespace-pre-wrap text-[14px] leading-[18px]',
          )
          .children(description),
  ]
  return h.a
    .class(
      'tg-link-preview relative my-[4px] flex min-w-0 max-w-full cursor-pointer gap-[8px] overflow-hidden rounded-tg-inset bg-black/[0.04] py-[4px] pr-[8px] pl-[10px] no-underline night:bg-white/[0.06]',
    )
    .attrs({
      href: preview.url,
      target: '_blank',
      rel: 'noopener noreferrer',
      'data-url': preview.url,
      ...(play === undefined
        ? {}
        : {
            role: 'button',
            'aria-label': t('Play {site} link here', {
              site: siteName[play.site],
            }),
          }),
    })
    .on('click', play?.message ?? Message.ClickedLink({ url: preview.url }), {
      preventDefault: true,
    })
    .children(
      h.span.class(`absolute inset-y-0 left-0 w-[3px] ${BAR}`),
      h.div
        .class('block min-w-0 flex-1')
        .children(
          ...(large && preview.mediaAbove === true
            ? [shown, ...text]
            : large
              ? [...text, shown]
              : [shown, ...text]),
        ),
    )
}
