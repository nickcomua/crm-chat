/**
 * A message's Details, as AyuGram's "Message details": when it was sent
 * and edited, to the second; its id, its chat's and its sender's (with the
 * username); where a forward came from and when; views, forwards and
 * replies; a self-destruct or auto-delete timer; and its file's name, size,
 * type, dimensions and length. "Copy link" where Telegram gives a link
 * (supergroups and channels, `getMessageLink`), and "Copy ID".
 *
 * The client reads them from TDLib (crates/telegram's `details.rs`). A
 * kept copy of a message Telegram deleted has nothing there: the dialog
 * shows what this client kept of it.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import * as Commands from './commands'
import type { Model } from './main'
import { Message } from './message'
import { detailRows, lineOf, serverNumber, shownId } from './messageInfo'
import { accountIdOf, networkOfChat } from './networks'
import { emojiText } from './richText'
import { messageDetails } from './telegram'
import { NAME, whoButton } from './whoButton'
import { t } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

/** Asks the client for a message's details. */
export const LoadDetails = Command.make(
  'LoadDetails',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageId: Schema.String,
    },
  },
  ({ accountId, chatId, messageId }) =>
    Effect.tryPromise(() => messageDetails(accountId, chatId, messageId)).pipe(
      Effect.match({
        onSuccess: details =>
          Message.LoadedDetails({ chatId, messageId, details }),
        onFailure: () => Message.FailedDetails({ chatId, messageId }),
      }),
    ),
)

const isShown = (model: Model, chatId: string, messageId: string) =>
  Option.exists(
    model.details,
    shown => shown.chatId === chatId && shown.messageId === messageId,
  )

export const detailsUpdates = {
  ClickedDetails: ($: Step, { chatId, messageId }: Of<'ClickedDetails'>) => {
    const { model } = $
    const line = lineOf(model, chatId, messageId)
    // Telegram has no deleted message, nor one still on its way.
    const asks =
      line !== undefined &&
      line.deleted !== true &&
      serverNumber(messageId) !== '' &&
      !model.fixturePreview &&
      model.selectedAccountId !== ''
    const next = $.evolve({
      messageMenu: Option.none(),
      details: Option.some({
        chatId,
        messageId,
        status: asks ? ('Loading' as const) : ('Kept' as const),
      }),
    })
    return asks
      ? next.run(
          LoadDetails.make({
            accountId: model.selectedAccountId,
            chatId,
            messageId,
          }),
        )
      : next
  },
  LoadedDetails: (
    $: Step,
    { chatId, messageId, details }: Of<'LoadedDetails'>,
  ) =>
    isShown($.model, chatId, messageId)
      ? $.evolve({
          details: Option.some({
            chatId,
            messageId,
            status: 'Loaded' as const,
            details,
          }),
        })
      : $,
  // Telegram no longer has it: what this client kept shows.
  FailedDetails: ($: Step, { chatId, messageId }: Of<'FailedDetails'>) =>
    isShown($.model, chatId, messageId)
      ? $.evolve({
          details: Option.some({ chatId, messageId, status: 'Kept' as const }),
        })
      : $,
  ClosedDetails: ($: Step) => $.evolve({ details: Option.none() }),
  ClickedCopyDetail: ($: Step, { text }: Of<'ClickedCopyDetail'>) =>
    text === '' ? $ : $.run(Commands.CopyText.make({ text })),
}

const dialogBackdrop =
  'fixed inset-0 z-100 flex items-center justify-center bg-black/45 p-4'

const dialogClass =
  'animate-menu-in flex max-h-[calc(100dvh-2rem)] w-full max-w-[26rem] flex-col rounded-tg-panel bg-tg-panel p-4 text-tg-text shadow-tg-panel'

const textButton =
  'cursor-pointer rounded-tg-button border-0 bg-transparent px-3 py-2 text-[14px] font-semibold case-tg-action text-tg-primary hover:bg-tg-hover disabled:opacity-50'

/** The Details dialog, over everything. */
export const detailsDialog = (model: Model, h: Html.H<Message>) => {
  if (Option.isNone(model.details)) {
    return null
  }
  const { chatId, messageId, status, details } = model.details.value
  const line = lineOf(model, chatId, messageId)
  if (line === undefined) {
    return null
  }
  const network = networkOfChat(model, chatId)
  const rows = detailRows(line, details, chatId, network)
  const link = details?.link ?? ''
  const id = details?.messageId ?? shownId(line.id, network)
  return h.div.class(dialogBackdrop).children(
    h.button
      .class('fixed inset-0 cursor-default border-0 bg-transparent')
      .attrs({
        type: 'button',
        'aria-label': t('Close details'),
        tabindex: '-1',
      })
      .on('click', Message.ClosedDetails()),
    h.div
      .class(`${dialogClass} relative`)
      .attrs({
        role: 'dialog',
        'aria-modal': 'true',
        'aria-label': t('Message details'),
        'aria-busy': status === 'Loading' ? 'true' : 'false',
      })
      .children(
        h.h2
          .class('m-0 mb-3 text-[18px] font-semibold')
          .children(t('Message details')),
        h.dl
          .class('tg-details m-0 flex min-h-0 flex-col overflow-y-auto')
          .children(
            ...rows.map(row =>
              h.div
                .key(row.label)
                .class(
                  'flex items-start gap-3 border-0 border-b border-solid border-tg-hover py-2 last:border-b-0',
                )
                .children(
                  h.dt
                    .class('w-[8.5rem] shrink-0 text-[13.5px] text-tg-muted')
                    .children(row.label),
                  h.dd
                    .class(
                      'm-0 min-w-0 flex-1 text-[14.5px] break-words select-text tabular-nums',
                    )
                    .children(
                      ...(row.who === undefined
                        ? emojiText(row.value, h)
                        : [
                            whoButton(
                              {
                                accountId: accountIdOf(model, chatId),
                                id: row.who.id,
                                name: row.who.name,
                              },
                              `${NAME} text-tg-primary`,
                              h,
                              true,
                            ).children(...emojiText(row.value, h)),
                          ]),
                    ),
                  row.copy === undefined
                    ? null
                    : h.button
                        .class(
                          'shrink-0 cursor-pointer rounded-tg-inset border-0 bg-transparent px-1.5 py-0.5 text-[12.5px] font-medium text-tg-primary hover:bg-tg-hover',
                        )
                        .attrs({
                          type: 'button',
                          'aria-label': t('Copy {row}', { row: row.label }),
                        })
                        .on(
                          'click',
                          Message.ClickedCopyDetail({ text: row.copy }),
                        )
                        .children(t('Copy')),
                ),
            ),
          ),
        status === 'Loading'
          ? h.p
              .class('m-0 mt-2 text-[13px] text-tg-muted')
              .attr('role', 'status')
              .children(t('Asking Telegram…'))
          : status === 'Kept' && line.deleted === true
            ? h.p
                .class('m-0 mt-2 text-[13px] text-tg-muted')
                .children(
                  line.expired === true
                    ? t(
                        'The timer of this message ran out; this is the copy kept here.',
                      )
                    : t(
                        'This message was deleted; this is the copy kept here.',
                      ),
                )
            : null,
        h.div.class('mt-3 flex flex-wrap justify-end gap-1').children(
          link === ''
            ? null
            : h.button
                .class(textButton)
                .attrs({ type: 'button' })
                .on('click', Message.ClickedCopyDetail({ text: link }))
                .children(t('Copy link')),
          id === ''
            ? null
            : h.button
                .class(textButton)
                .attrs({ type: 'button' })
                .on('click', Message.ClickedCopyDetail({ text: id }))
                .children(t('Copy ID')),
          h.button
            .class(textButton)
            .attrs({ type: 'button' })
            .on('click', Message.ClosedDetails())
            .children(t('Close')),
        ),
      ),
  )
}
