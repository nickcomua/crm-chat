/**
 * A chat's deleted messages, as AyuGram's "View deleted": the open chat's
 * menu lists the messages Telegram deleted that this client kept (KAM-50,
 * crates/telegram's `history.rs`), newest first, with their time, author
 * and content. A row goes to the message in the thread (the history
 * around it loads, kept copies in their places). Clear forgets them and
 * their kept files, after asking. Nothing leaves the device.
 */
import * as Option from 'effect/Option'
import type { Html } from 'effect/ui/html'

import { type ChatLine, dayLabel } from './chatFace'
import type { Model } from './main'
import { stillOf } from './mediaView'
import { menuIcon } from './menuParts'
import { Message } from './message'
import { previewText } from './overlays'
import { emojiText } from './richText'
import { t, tCount } from './words'

const panelBackdrop =
  'fixed inset-0 z-100 flex items-center justify-center bg-black/45 p-4'

const panelClass =
  'animate-menu-in relative flex max-h-[min(36rem,calc(100dvh-2rem))] w-full max-w-[26rem] flex-col overflow-hidden rounded-tg-panel bg-tg-panel text-tg-text shadow-tg-panel'

const textButton =
  'cursor-pointer rounded-tg-button border-0 bg-transparent px-3 py-2 text-[14px] font-semibold case-tg-action text-tg-primary hover:bg-tg-hover disabled:opacity-50'

/** A row's picture: the kept file, else the blurred preview Telegram sent. */
const still = (model: Model, line: ChatLine, h: Html.H<Message>) => {
  if (line.media === undefined) {
    return null
  }
  const { image } = stillOf(model, line.media)
  return h.span
    .class(
      'flex size-11 shrink-0 items-center justify-center overflow-hidden rounded-tg-thumb bg-tg-hover text-[11px] text-tg-muted',
    )
    .children(
      image === undefined
        ? previewText({ ...line, text: '' }).slice(0, 5)
        : h.img
            .class('size-full object-cover')
            .attrs({ src: image, alt: '', draggable: 'false' }),
    )
}

/** The list of a chat's deleted messages, over the chat. */
export const deletedPanel = (model: Model, h: Html.H<Message>) => {
  if (Option.isNone(model.deletedList)) {
    return null
  }
  const { chatId, status, lines, confirming, clearing } =
    model.deletedList.value
  const shown = lines.filter(line => line.id !== undefined)
  return h.div.class(panelBackdrop).children(
    h.button
      .class('fixed inset-0 cursor-default border-0 bg-transparent')
      .attrs({
        type: 'button',
        'aria-label': t('Close deleted messages'),
        tabindex: '-1',
      })
      .on('click', Message.ClosedDeleted()),
    h.div
      .class(panelClass)
      .attrs({
        role: 'dialog',
        'aria-modal': 'true',
        'aria-label': t('Deleted messages'),
        'aria-busy': status === 'Loading' || clearing ? 'true' : 'false',
      })
      .children(
        h.div.class('flex items-center gap-2 px-4 pt-4 pb-2').children(
          h.h2
            .class('m-0 min-w-0 flex-1 text-[18px] font-semibold')
            .children(t('Deleted messages')),
          h.span
            .class('text-[13px] text-tg-muted tabular-nums')
            .attr('role', 'status')
            .children(
              status === 'Loading'
                ? t('Loading…')
                : status === 'Failed'
                  ? ''
                  : tCount(shown.length, '{count} message', '{count} messages'),
            ),
        ),
        h.p
          .class('m-0 px-4 pb-2 text-[13px] text-tg-muted')
          .children(
            t(
              'Deleted messages that were seen here, kept on this device only.',
            ),
          ),
        h.div
          .class('tg-deleted-list min-h-0 flex-1 overflow-y-auto py-1')
          .attrs({ role: 'list', 'aria-label': t('Deleted messages') })
          .children(
            ...(shown.length === 0
              ? [
                  h.p
                    .key('empty')
                    .class(
                      'm-0 px-4 py-8 text-center text-[14px] text-tg-muted',
                    )
                    .children(
                      status === 'Loading'
                        ? t('Loading…')
                        : status === 'Failed'
                          ? t('Could not read the deleted messages')
                          : t('No deleted messages kept for this chat'),
                    ),
                ]
              : shown.map(line =>
                  h.button
                    .key(line.id ?? '')
                    .class(
                      'tg-deleted-row flex w-full cursor-pointer items-start gap-3 border-0 bg-transparent px-4 py-2 text-left text-tg-text hover:bg-tg-hover',
                    )
                    .attrs({
                      type: 'button',
                      role: 'listitem',
                      'data-message-id': line.id ?? '',
                    })
                    .on(
                      'click',
                      Message.ClickedDeletedLine({
                        chatId,
                        messageId: line.id ?? '',
                      }),
                    )
                    .children(
                      still(model, line, h),
                      h.span
                        .class('flex min-w-0 flex-1 flex-col')
                        .children(
                          h.span
                            .class('flex items-baseline gap-2')
                            .children(
                              h.span
                                .class(
                                  'min-w-0 flex-1 truncate text-[14px] font-semibold text-tg-primary',
                                )
                                .children(
                                  ...emojiText(line.sender?.name ?? '', h),
                                ),
                              h.span
                                .class(
                                  'shrink-0 text-[12px] text-tg-muted tabular-nums',
                                )
                                .children(
                                  line.date === undefined
                                    ? line.time
                                    : `${dayLabel(line.date)} ${line.time}`,
                                ),
                            ),
                          h.span
                            .class('line-clamp-2 text-[14.5px]')
                            .children(...emojiText(previewText(line), h)),
                        ),
                    ),
                )),
          ),
        confirming
          ? h.div
              .key('confirm')
              .class('border-0 border-t border-solid border-tg-hover px-4 py-3')
              .attrs({
                role: 'alertdialog',
                'aria-label': t('Clear deleted messages'),
              })
              .children(
                h.p
                  .class('m-0 mb-2 text-[14.5px]')
                  .children(
                    t(
                      'Forget these deleted messages and their files on this device? This cannot be undone.',
                    ),
                  ),
                h.div
                  .class('flex justify-end gap-1')
                  .children(
                    h.button
                      .class(textButton)
                      .attrs({ type: 'button' })
                      .on('click', Message.CancelledClearDeleted())
                      .children(t('Cancel')),
                    h.button
                      .class(`${textButton} text-tg-danger`)
                      .attrs({ type: 'button' })
                      .on('click', Message.ConfirmedClearDeleted())
                      .children(t('Clear')),
                  ),
              )
          : h.div
              .key('actions')
              .class('flex justify-end gap-1 px-2 py-2')
              .children(
                h.button
                  .class(`${textButton} text-tg-danger`)
                  .attrs({ type: 'button' })
                  .disabled(shown.length === 0 || clearing)
                  .on('click', Message.ClickedClearDeleted())
                  .children(clearing ? t('Clearing…') : t('Clear')),
                h.button
                  .class(textButton)
                  .attrs({ type: 'button' })
                  .on('click', Message.ClosedDeleted())
                  .children(t('Close')),
              ),
      ),
  )
}

/** The open chat's menu item, beside Go to first message. */
export const deletedMenuItem = (
  chatId: string,
  menuItemClass: string,
  h: Html.H<Message>,
) =>
  h.button
    .class(menuItemClass)
    .on('click', Message.ClickedDeletedMessages({ chatId }))
    .children(
      menuIcon(
        h.svg
          .class('size-5')
          .attrs({
            viewBox: '0 0 24 24',
            fill: 'none',
            stroke: 'currentColor',
            'stroke-width': '1.8',
            'stroke-linecap': 'round',
            'stroke-linejoin': 'round',
            'aria-hidden': 'true',
          })
          .children(
            h.path.attr(
              'd',
              'M3.5 12a8.5 8.5 0 1 0 2.5-6M3.5 4v4h4M9.5 9.5l5 5M14.5 9.5l-5 5',
            ),
          ),
        h,
      ),
      h.span.children(t('Deleted messages')),
    )
