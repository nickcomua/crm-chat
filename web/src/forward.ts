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
import { pickList, pickSearch, pickable } from './chatPick'
/**
 * Sending messages on, to chats of any account on any network (across.ts).
 *
 * The picker lists every account's chats. A tap on one sends there at once,
 * as Telegram's does; its tick picks it instead, and with several picked the
 * button sends to all of them. Each chat is a run of its own: the tray says
 * how far each is, and what a chat would not take, and why. Messages sent on
 * to one chat of the same account open it, as Telegram does.
 */
import { contactNameOf } from './contactBook'
import { DIALOG, closeButton } from './dialogParts'
import { closeIcon } from './icons'
import type { Model } from './main'
import { Message } from './message'
import { accountOfChat, canInChat, networkName } from './networks'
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
              contactNameOf(model, chatId) ??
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

/** Picks the chats messages are sent on to. */
export const forwardPicker = (model: Model, h: Html.H<Message>) => {
  if (Option.isNone(model.forward)) {
    return null
  }
  const { query, messageIds, picked, text } = model.forward.value
  // One may allow SMS and MMS on the way; the rest take nothing.
  const shown = pickable(model, query, chat =>
    [undefined, 'CarrierOff'].includes(closedChat(model, chat.id)),
  )
  const several = picked.length > 0
  return h.div.class(DIALOG.backdrop).children(
    h.div
      .class(DIALOG.list)
      .attrs({
        role: 'dialog',
        'aria-modal': 'true',
        'aria-label': t('Forward to'),
      })
      .children(
        h.div
          .class(DIALOG.listHead)
          .children(
            h.h2
              .class(DIALOG.title)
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
            closeButton(t('Close'), Message.ClosedForward(), h),
          ),
        pickSearch(
          query,
          t('Search chats to forward to'),
          value => Message.UpdatedForwardQuery({ value }),
          h,
        ),
        pickList(
          model,
          shown,
          {
            picked,
            choose: {
              label: chat => t('Forward to {chat}', { chat }),
              message: chatId => Message.ChoseForwardChat({ chatId }),
            },
            toggle: chatId => Message.ToggledForwardChat({ chatId }),
          },
          h,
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
                  .class(`${DIALOG.button} shrink-0 py-1`)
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
