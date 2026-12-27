/**
 * Sending messages on, to chats of any account on any network (across.ts).
 *
 * The picker lists every account's chats. A tap on one sends there at once,
 * as Telegram's does; its tick picks it instead, and with several picked the
 * button sends to all of them. Each chat is a run of its own: the tray says
 * how far each is, and what a chat would not take, and why. Messages sent on
 * to one chat of the same account open it, as Telegram does.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import {
  ForwardHow,
  type ForwardRun,
  type ForwardStage,
  forwardAcross,
  forwardStage,
} from './across'
import { ChatLine, fileKey } from './chatFace'
import type { Chat } from './generated/core'
import { checkIcon, closeIcon, networkIcon } from './icons'
import type { Model } from './main'
import { avatar } from './mediaView'
import { Message } from './message'
import { accountOfChat, canInChat, networkName, showsBadges } from './networks'
import { byOrder, dialogBackdrop, dialogClass, primaryButton } from './overlays'
import { emojiText } from './richText'
import { desktopFailure, lineFrom, showable } from './telegram'
import { t, tCount } from './words'
import { closedChat } from './writing'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

/** What forwarding needs of main.ts. */
export type ForwardSteps = {
  readonly openChat: (step: Step, chatId: string) => Step
  readonly sentLine: (step: Step, chatId: string, line: ChatLine) => Step
}

const Place = Schema.Struct({
  accountId: Schema.String,
  chatId: Schema.String,
})

export const ForwardAcross = Command.make(
  'ForwardAcross',
  {
    args: {
      job: Schema.String,
      from: Place,
      to: Place,
      lines: Schema.Array(ChatLine),
      how: ForwardHow,
    },
  },
  ({ job, from, to, lines, how }) =>
    Effect.tryPromise(() => forwardAcross(job, from, to, lines, how)).pipe(
      Effect.match({
        onSuccess: ({ sent, failed }) =>
          Message.FinishedForward({
            job,
            sent: sent.map(lineFrom).filter(showable),
            failed,
          }),
        onFailure: error =>
          Message.FailedForward({ job, error: desktopFailure(error.cause) }),
      }),
    ),
)

// How often a run under way is asked how far it is.
const STAGE_EVERY = 700

export const WatchForward = Command.make(
  'WatchForward',
  { args: { job: Schema.String } },
  ({ job }) =>
    Effect.sleep(STAGE_EVERY).pipe(
      Effect.andThen(Effect.tryPromise(() => forwardStage(job))),
      Effect.match({
        onSuccess: stage =>
          Message.GotForwardStage({
            job,
            ...(stage === undefined ? {} : { stage }),
          }),
        onFailure: () => Message.GotForwardStage({ job }),
      }),
    ),
)

const runWith = (
  $: Step,
  job: string,
  change: (run: ForwardRun) => ForwardRun,
): Step =>
  $.evolve({
    forwards: runs => runs.map(run => (run.job === job ? change(run) : run)),
  })

/** Sends the picked messages to `chatIds`, a run for each. */
const send = (
  $: Step,
  chatIds: ReadonlyArray<string>,
  steps: ForwardSteps,
): Step => {
  const { model } = $
  if (Option.isNone(model.forward) || chatIds.length === 0) {
    return $
  }
  const { fromChatId, messageIds, text, how } = model.forward.value
  const closed = $.evolve({
    forward: Option.none(),
    selection: Option.none(),
  })
  const face = model.faces.find(known => known.id === fromChatId)
  const source = accountOfChat(model.accounts, fromChatId)
  const picked = new Set(messageIds)
  // A link (a post's) goes as a text of its own.
  const lines: ReadonlyArray<ChatLine> =
    text === undefined
      ? (face?.lines ?? []).filter(
          line => line.id !== undefined && picked.has(line.id),
        )
      : [{ id: 'link', text, mine: true, time: '' }]
  const only = chatIds.length === 1 ? chatIds[0] : undefined
  const next =
    only !== undefined &&
    accountOfChat(model.accounts, only)?.id === model.selectedAccountId
      ? steps.openChat(closed, only)
      : closed
  if (model.fixturePreview || source === undefined || lines.length === 0) {
    return next
  }
  const from = { accountId: source.id, chatId: fromChatId }
  const runs = chatIds.flatMap((chatId, index): ReadonlyArray<ForwardRun> => {
    const target = accountOfChat(model.accounts, chatId)
    return target === undefined
      ? []
      : [
          {
            job: `f${model.forwardCount + index + 1}`,
            from,
            to: { accountId: target.id, chatId },
            title:
              target.chats.find(chat => chat.id === chatId)?.title ??
              networkName[target.network],
            lines,
            how,
            state: 'Sending',
            failed: [],
          },
        ]
  })
  return next
    .evolve({
      forwardCount: count => count + chatIds.length,
      forwards: known => [
        // What went is done with; what failed waits for its answer.
        ...known.filter(run => run.state !== 'Sent'),
        ...runs,
      ],
    })
    .run(...runs.flatMap(start))
}

const start = (run: ForwardRun) => [
  ForwardAcross.make({
    job: run.job,
    from: run.from,
    to: run.to,
    lines: run.lines,
    how: run.how,
  }),
  WatchForward.make({ job: run.job }),
]

const chats = (count: number) => tCount(count, '{count} chat', '{count} chats')

/** With nothing left to tell, the tray goes and a note says it went. */
const settle = ($: Step): Step => {
  const runs = $.model.forwards
  if (runs.length === 0 || runs.some(run => run.state !== 'Sent')) {
    return $
  }
  const [only] = runs
  return $.evolve({
    forwards: [],
    notice:
      runs.length > 1
        ? t('Forwarded to {chats}', { chats: chats(runs.length) })
        : only !== undefined &&
            !Option.contains($.model.maybeOpenChatId, only.to.chatId)
          ? t('Forwarded to {only}', { only: only.title })
          : $.model.notice,
  })
}

/** The handlers for the messages of forwarding (spread into `update`). */
export const forwardHandlers = (steps: ForwardSteps) => ({
  UpdatedForwardQuery: ($: Step, { value }: Of<'UpdatedForwardQuery'>): Step =>
    $.evolve({
      forward: forward =>
        Option.map(forward, current => ({ ...current, query: value })),
    }),
  ToggledForwardChat: ($: Step, { chatId }: Of<'ToggledForwardChat'>): Step =>
    $.evolve({
      forward: forward =>
        Option.map(forward, current => ({
          ...current,
          picked: current.picked.includes(chatId)
            ? current.picked.filter(id => id !== chatId)
            : [...current.picked, chatId],
        })),
    }),
  ChoseForwardHow: ($: Step, { how }: Of<'ChoseForwardHow'>): Step =>
    $.evolve({
      forward: forward => Option.map(forward, current => ({ ...current, how })),
    }),
  ChoseForwardChat: ($: Step, { chatId }: Of<'ChoseForwardChat'>): Step =>
    send($, [chatId], steps),
  ClickedForwardPicked: ($: Step): Step =>
    send(
      $,
      Option.match($.model.forward, {
        onNone: () => [],
        onSome: ({ picked }) => picked,
      }),
      steps,
    ),
  ClosedForward: ($: Step): Step => $.evolve({ forward: Option.none() }),
  GotForwardStage: ($: Step, { job, stage }: Of<'GotForwardStage'>): Step =>
    $.model.forwards.some(run => run.job === job && run.state === 'Sending')
      ? runWith($, job, run => ({
          ...run,
          ...(stage === undefined ? {} : { stage }),
        })).run(WatchForward.make({ job }))
      : $,
  FinishedForward: (
    $: Step,
    { job, sent, failed }: Of<'FinishedForward'>,
  ): Step => {
    const { model } = $
    const run = model.forwards.find(known => known.job === job)
    if (run === undefined) {
      return $
    }
    const { chatId } = run.to
    // The chat's row is on this page already; one that is not comes with
    // the chat list.
    const listed = model.faces.some(face => face.id === chatId)
    const shown = listed
      ? sent.reduce<Step>((step, line) => steps.sentLine(step, chatId, line), $)
      : $
    return settle(
      runWith(shown, job, known => ({
        ...known,
        // The words ahead went when anything did: not again with the rest.
        how: sent.length === 0 ? known.how : { ...known.how, comment: '' },
        state: failed.length === 0 ? 'Sent' : 'Failed',
        failed,
      })),
    )
  },
  FailedForward: ($: Step, { job, error }: Of<'FailedForward'>): Step =>
    runWith($, job, run => ({
      ...run,
      state: 'Failed',
      failed: run.lines.map(line => ({ message: line.id ?? '', error })),
    })),
  // Again, only what did not go.
  ClickedRetryForward: ($: Step, { job }: Of<'ClickedRetryForward'>): Step => {
    const run = $.model.forwards.find(known => known.job === job)
    if (run === undefined || run.state !== 'Failed') {
      return $
    }
    const refused = new Set(run.failed.map(failure => failure.message))
    const { stage: _stage, ...rest } = run
    const again: ForwardRun = {
      ...rest,
      lines: run.lines.filter(line => refused.has(line.id ?? '')),
      state: 'Sending',
      failed: [],
    }
    return runWith($, job, () => again).run(...start(again))
  },
  DismissedForward: ($: Step, { job }: Of<'DismissedForward'>): Step =>
    settle($.evolve({ forwards: runs => runs.filter(run => run.job !== job) })),
})

/** What may be chosen for the messages picked: whose they were matters only
 *  where the network says so, captions only where there are some. */
const choices = (model: Model, h: Html.H<Message>) => {
  if (Option.isNone(model.forward) || model.forward.value.text !== undefined) {
    return null
  }
  const { fromChatId, messageIds, how } = model.forward.value
  const picked = new Set(messageIds)
  const captions = model.faces
    .find(known => known.id === fromChatId)
    ?.lines.some(
      line =>
        line.id !== undefined &&
        picked.has(line.id) &&
        line.media !== undefined &&
        line.media.caption !== '',
    )
  const check = (label: string, on: boolean, next: Partial<ForwardHow>) =>
    h.label
      .key(label)
      .class('flex cursor-pointer items-center gap-2 py-0.5 text-[14px]')
      .children(
        h.input
          .attrs({ type: 'checkbox' })
          .class('size-[1.1rem] accent-[var(--tg-primary)]')
          .prop('checked', on)
          .on('change', Message.ChoseForwardHow({ how: { ...how, ...next } })),
        label,
      )
  return h.div
    .class('flex flex-col border-t border-tg-border px-3 py-2')
    .children(
      canInChat(model, fromChatId, 'hideForwardSender')
        ? check(t('Hide the sender'), how.hideSender, {
            hideSender: !how.hideSender,
            // The words stay only with whose they are.
            hideCaption: false,
          })
        : null,
      captions === true
        ? check(t('Leave out captions'), how.hideCaption, {
            hideSender: how.hideSender || !how.hideCaption,
            hideCaption: !how.hideCaption,
          })
        : null,
      h.input
        .key('comment')
        .class(
          'mt-1 rounded-tg-field-lg border-2 border-transparent bg-tg-hover px-3 py-[0.4rem] text-[15px] text-tg-text outline-none placeholder:text-tg-muted focus:border-tg-primary pointer-coarse:text-[16px]',
        )
        .attrs({
          type: 'text',
          placeholder: t('Add a comment'),
          'aria-label': t('Comment'),
        })
        .value(how.comment)
        .on('input', ({ value }) =>
          Message.ChoseForwardHow({ how: { ...how, comment: value } }),
        ),
    )
}

/** Rows drawn at most: a search finds the rest. */
const MOST_ROWS = 200

/** Picks the chats messages are sent on to. */
export const forwardPicker = (model: Model, h: Html.H<Message>) => {
  if (Option.isNone(model.forward)) {
    return null
  }
  const { query, messageIds, picked, text } = model.forward.value
  const needle = query.trim().toLowerCase()
  const badges = showsBadges(model.accounts)
  const all = model.accounts.flatMap(account =>
    account.chats.map(chat => ({ account, chat })),
  )
  const order = byOrder(model)
  const saved = (chat: Chat) => Number(chat.kind === 'Saved')
  const shown = all
    .filter(
      ({ account, chat }) =>
        // One may allow SMS and MMS on the way; the rest take nothing.
        [undefined, 'CarrierOff'].includes(closedChat(model, chat.id)) &&
        (needle === '' ||
          chat.title.toLowerCase().includes(needle) ||
          networkName[account.network].toLowerCase() === needle),
    )
    .sort((a, b) => order(a.chat, b.chat))
    // Saved Messages first, as in Telegram's picker.
    .sort((a, b) => saved(b.chat) - saved(a.chat))
    .slice(0, MOST_ROWS)
  const several = picked.length > 0
  // Accounts of one network are told apart by their names.
  const where = (account: Model['accounts'][number]) =>
    model.accounts.filter(known => known.network === account.network).length > 1
      ? `${networkName[account.network]} · ${account.title}`
      : networkName[account.network]
  return h.div.class(dialogBackdrop).children(
    h.div
      .class(`${dialogClass} flex max-h-[min(36rem,85dvh)] flex-col p-0`)
      .attrs({
        role: 'dialog',
        'aria-modal': 'true',
        'aria-label': t('Forward to'),
      })
      .children(
        h.div
          .class('flex items-center gap-2 border-b border-tg-border px-3 py-2')
          .children(
            h.button
              .class(
                'flex size-9 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-tg-muted hover:bg-tg-hover',
              )
              .attrs({ type: 'button', 'aria-label': t('Close') })
              .on('click', Message.ClosedForward())
              .children(closeIcon(h)),
            h.div
              .class('flex-1 text-[16px] font-semibold')
              .children(
                text !== undefined
                  ? t('Send to…')
                  : messageIds.length > 1
                    ? tCount(
                        messageIds.length,
                        'Forward {count} message to…',
                        'Forward {count} messages to…',
                      )
                    : t('Forward to…'),
              ),
          ),
        h.input
          .class(
            'mx-3 my-2 rounded-tg-search border-2 border-transparent bg-tg-hover px-4 py-[0.4rem] text-[15px] text-tg-text outline-none placeholder:text-tg-muted focus:border-tg-primary pointer-coarse:text-[16px]',
          )
          .attrs({
            type: 'search',
            placeholder: t('Search'),
            'aria-label': t('Search chats to forward to'),
          })
          .value(query)
          .on('input', ({ value }) => Message.UpdatedForwardQuery({ value })),
        h.ul
          .class('m-0 min-h-0 flex-1 list-none overflow-y-auto p-0 px-1.5 pb-2')
          .children(
            ...(shown.length === 0
              ? [
                  h.li
                    .class('px-3 py-6 text-center text-[14px] text-tg-muted')
                    .children(t('No chats')),
                ]
              : shown.map(({ account, chat }) => {
                  const on = picked.includes(chat.id)
                  return h.li
                    .key(chat.id)
                    .class('flex items-center rounded-tg-row hover:bg-tg-hover')
                    .attr('data-network', account.network)
                    .children(
                      h.button
                        .class(
                          'flex min-w-0 flex-1 cursor-pointer items-center gap-3 border-0 bg-transparent py-2 pl-2.5 text-left text-tg-text',
                        )
                        .attrs({
                          type: 'button',
                          'aria-label': several
                            ? t('Pick {chat}', { chat: chat.title })
                            : t('Forward to {chat}', { chat: chat.title }),
                        })
                        .on(
                          'click',
                          several
                            ? Message.ToggledForwardChat({ chatId: chat.id })
                            : Message.ChoseForwardChat({ chatId: chat.id }),
                        )
                        .children(
                          avatar(model, chat, 'size-10 text-sm', h),
                          h.span
                            .class('flex min-w-0 flex-col')
                            .children(
                              h.span
                                .class('truncate text-[15px] font-medium')
                                .children(...emojiText(chat.title, h)),
                              badges
                                ? h.span
                                    .class(
                                      'flex items-center gap-1 truncate text-[13px] text-tg-muted',
                                    )
                                    .children(
                                      networkIcon(
                                        h,
                                        account.network,
                                        'size-3.5 shrink-0',
                                      ),
                                      where(account),
                                    )
                                : null,
                            ),
                        ),
                      h.button
                        .class(
                          'flex size-11 shrink-0 cursor-pointer items-center justify-center border-0 bg-transparent p-0',
                        )
                        .attrs({
                          type: 'button',
                          role: 'checkbox',
                          'aria-checked': on ? 'true' : 'false',
                          'aria-label': t('Select {chat}', {
                            chat: chat.title,
                          }),
                        })
                        .on(
                          'click',
                          Message.ToggledForwardChat({ chatId: chat.id }),
                        )
                        .children(
                          h.span
                            .class(
                              `flex size-[1.35rem] items-center justify-center rounded-tg-tick border-2 ${
                                on
                                  ? 'border-tg-primary bg-tg-primary text-tg-primary-text'
                                  : 'border-tg-muted text-transparent'
                              }`,
                            )
                            .children(checkIcon(h)),
                        ),
                    )
                })),
          ),
        choices(model, h),
        several
          ? h.div.class('border-t border-tg-border p-2').children(
              h.button
                .class(
                  'w-full cursor-pointer rounded-tg-button-lg border-0 bg-tg-primary px-4 py-2.5 text-[15px] font-semibold text-tg-primary-text',
                )
                .attrs({ type: 'button' })
                .on('click', Message.ClickedForwardPicked())
                .children(
                  t('Forward to {chats}', { chats: chats(picked.length) }),
                ),
            )
          : null,
      ),
  )
}

const percent = (moving: { done: number; total: number }) =>
  Math.min(100, Math.round((100 * moving.done) / Math.max(1, moving.total)))

/** The file a run is moving now, and how much of it. */
const moving = (model: Model, run: ForwardRun, stage: ForwardStage) => {
  if (stage.step === 'fetch') {
    return stage.file === undefined
      ? undefined
      : model.transfers[fileKey(run.from.accountId, stage.file)]
  }
  return undefined
}

const progressLabel = (model: Model, run: ForwardRun): string => {
  const { stage } = run
  if (stage === undefined) {
    return t('Sending…')
  }
  const count =
    stage.of > 1
      ? t(' {at} of {all}', { at: stage.done + 1, all: stage.of })
      : ''
  if (stage.step === 'send') {
    return t('Sending{count}…', { count })
  }
  const file = moving(model, run, stage)
  return file === undefined
    ? t('Getting the file{count}…', { count })
    : t('Getting the file{count}… {percent}%', {
        count,
        percent: percent(file),
      })
}

const failureLabel = (run: ForwardRun): string => {
  const reasons = [...new Set(run.failed.map(failure => failure.error))]
  const what =
    run.lines.length === 1
      ? ''
      : t('{failed} of {all} not sent. ', {
          failed: run.failed.length,
          all: run.lines.length,
        })
  return `${what}${reasons.join(' ')}`
}

/** Where messages sent on are, chat by chat, while there is something to say. */
export const forwardTray = (model: Model, h: Html.H<Message>) => {
  // One going to the chat now open shows there, with its own clock.
  const runs = model.forwards.filter(
    run =>
      run.state === 'Failed' ||
      model.forwards.length > 1 ||
      run.stage !== undefined ||
      !Option.contains(model.maybeOpenChatId, run.to.chatId),
  )
  if (runs.length === 0) {
    return null
  }
  return h.section
    .class(
      'tg-forward-tray animate-menu-in fixed top-[calc(0.75rem+env(safe-area-inset-top))] left-1/2 z-95 flex max-h-[50dvh] w-[min(22rem,calc(100%-1.5rem))] -translate-x-1/2 flex-col gap-1 overflow-y-auto rounded-tg-menu bg-tg-menu p-2 text-tg-text shadow-tg-menu backdrop-blur-[12px]',
    )
    .attr('aria-label', t('Forwarding'))
    .children(
      ...runs.map(run =>
        h.div
          .key(run.job)
          .class('flex items-start gap-2 rounded-tg-well px-2 py-1.5')
          .children(
            h.div.class('min-w-0 flex-1').children(
              h.div
                .class('truncate text-[14px] font-medium')
                .children(...emojiText(run.title, h)),
              run.state === 'Failed'
                ? h.p
                    .class('m-0 text-[13px] text-tg-danger')
                    .attr('role', 'alert')
                    .children(failureLabel(run))
                : h.p
                    .class('m-0 text-[13px] text-tg-muted')
                    .attr('role', 'status')
                    .children(
                      run.state === 'Sent'
                        ? t('Sent')
                        : progressLabel(model, run),
                    ),
            ),
            run.state === 'Failed'
              ? h.button
                  .class(`${primaryButton} shrink-0 py-1`)
                  .attrs({
                    type: 'button',
                    'aria-label': t('Try again: {chat}', { chat: run.title }),
                  })
                  .on('click', Message.ClickedRetryForward({ job: run.job }))
                  .children(t('Retry'))
              : null,
            run.state === 'Sending'
              ? null
              : h.button
                  .class(
                    'flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent p-0 text-tg-muted hover:bg-tg-hover',
                  )
                  .attrs({
                    type: 'button',
                    'aria-label': `Dismiss: ${run.title}`,
                  })
                  .on('click', Message.DismissedForward({ job: run.job }))
                  .children(closeIcon(h)),
          ),
      ),
    )
}
