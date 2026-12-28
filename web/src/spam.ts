/**
 * Reporting the open chat as spam (`reportSpam`, Google Messages): asked
 * first, as nothing takes a report back. A person is blocked with it, a
 * group only reported; the chat goes to "Spam" in the account's settings
 * (spamPage.ts), out of the chat list.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import type { Chat } from './generated/core'
import type { Model } from './main'
import { Message } from './message'
import { accountIdOf, canInChat, networkName, networkOfChat } from './networks'
import {
  dangerButton,
  dialogBackdrop,
  dialogClass,
  primaryButton,
} from './overlays'
import { accountCall, desktopFailure } from './telegram'
import { t } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

export const canReportSpam = (model: Model, chat: Chat): boolean =>
  (chat.kind === 'Dialog' || chat.kind === 'Group') &&
  canInChat(model, chat.id, 'reportSpam')

/** What the menu and the dialog call it. */
export const reportSpamLabel = (kind: Chat['kind']): string =>
  kind === 'Group' ? t('Report spam') : t('Block and report')

export const ReportSpam = Command.make(
  'ReportSpam',
  { args: { accountId: Schema.String, chatId: Schema.String } },
  ({ accountId, chatId }) =>
    Effect.tryPromise(() =>
      accountCall(accountId, 'report_spam', { chatId }),
    ).pipe(
      Effect.match({
        onSuccess: () => Message.ReportedSpam({ accountId, chatId }),
        onFailure: ({ cause }) =>
          Message.FailedReportSpam({ chatId, error: desktopFailure(cause) }),
      }),
    ),
)

const reporting = (model: Model, chatId: string): boolean =>
  Option.exists(model.reportingSpam, one => one.chatId === chatId)

export const spamUpdates = {
  ClickedReportSpam: ($: Step, { chatId }: Of<'ClickedReportSpam'>): Step =>
    $.evolve({
      reportingSpam: Option.some({ chatId, busy: false, note: '' }),
      headerMenuOpen: false,
      autoDeleteOpen: false,
    }),
  // What is on its way is not taken back by closing.
  ClosedReportSpam: ($: Step): Step =>
    Option.exists($.model.reportingSpam, one => one.busy)
      ? $
      : $.evolve({ reportingSpam: Option.none() }),
  ConfirmedReportSpam: ($: Step): Step => {
    const one = Option.getOrUndefined($.model.reportingSpam)
    if (one === undefined || one.busy) {
      return $
    }
    const { chatId } = one
    return $.evolve({
      reportingSpam: Option.some({ chatId, busy: true, note: '' }),
    }).run(ReportSpam.make({ accountId: accountIdOf($.model, chatId), chatId }))
  },
  FailedReportSpam: (
    $: Step,
    { chatId, error }: Of<'FailedReportSpam'>,
  ): Step =>
    reporting($.model, chatId)
      ? $.evolve({
          reportingSpam: Option.some({ chatId, busy: false, note: error }),
        })
      : $.evolve({ notice: error }),
}

export const reportSpamDialog = (model: Model, h: Html.H<Message>) => {
  const one = Option.getOrUndefined(model.reportingSpam)
  if (one === undefined) {
    return null
  }
  const { chatId, busy, note } = one
  const chat = model.accounts
    .flatMap(account => account.chats)
    .find(known => known.id === chatId)
  const kind = chat?.kind ?? 'Dialog'
  const name = chat?.title ?? ''
  const label = reportSpamLabel(kind)
  const network = networkName[networkOfChat(model, chatId)]
  const lines = [
    kind === 'Group'
      ? t('The group goes to “Spam” in the account’s settings. You stay in it.')
      : t(
          'They cannot write to you any more. The chat goes to “Spam” in the account’s settings.',
        ),
    canInChat(model, chatId, 'carrierTexts')
      ? t(
          'Its latest messages go to {network} for review, and may go to your carrier, which may charge for that. A report cannot be taken back.',
          { network },
        )
      : t(
          'Its latest messages go to {network} for review. A report cannot be taken back.',
          { network },
        ),
  ]
  return h.div.class(dialogBackdrop).children(
    h.div
      .class(dialogClass)
      .attrs({ role: 'dialog', 'aria-modal': 'true', 'aria-label': label })
      .children(
        h.h2
          .class('m-0 mb-2 text-[18px] font-semibold wrap-anywhere')
          .children(
            kind === 'Group'
              ? t('Report {name}?', { name })
              : t('Block and report {name}?', { name }),
          ),
        ...lines.map(line => h.p.class('m-0 mb-3 text-[15px]').children(line)),
        note === ''
          ? null
          : h.p
              .class('m-0 mb-3 text-[14px] text-tg-danger wrap-anywhere')
              .attr('role', 'alert')
              .children(note),
        h.div
          .class('flex justify-end gap-1')
          .children(
            h.button
              .class(primaryButton)
              .attrs({ type: 'button' })
              .disabled(busy)
              .on('click', Message.ClosedReportSpam())
              .children(t('Cancel')),
            h.button
              .class(dangerButton)
              .attrs({ type: 'button' })
              .disabled(busy)
              .on('click', Message.ConfirmedReportSpam())
              .children(label),
          ),
      ),
  )
}
