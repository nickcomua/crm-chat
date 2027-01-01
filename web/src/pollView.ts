import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component, type View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import type { ChatLine, LiveEvent, Media, StoredFace } from './chatFace'
import { senderIn } from './contactBook'
/**
 * Polls and quizzes in the thread, as Telegram's apps show them: the
 * question, "Anonymous poll", "Public poll" or "Quiz", and the options. A
 * tap on an option votes at once; a multiple-answer poll ticks options and
 * votes with Vote. Once voted, or closed ("Final results"), each option
 * shows its share; a quiz marks the right answer green and a wrong one
 * red, and shows its explanation. The message menu's Retract vote takes
 * the vote back and Stop poll closes the account's own poll. The composer's
 * attach menu and the open chat's menu have Create poll, where the chat's
 * network takes one (`pollRules`).
 *
 * Schemas and pure rules are in `poll.ts`; the client's side is
 * each network crate's `polls.rs`.
 */
import { DIALOG } from './dialogParts'
import type { Chat } from './generated/core'
import { type Model, customEmojiShown, isServerId, lineIn } from './main'
import { stillOf } from './mediaView'
import { Message } from './message'
import {
  accountIdOf,
  canInChat,
  networkOfChat,
  selectedNetwork,
} from './networks'
import { photoAppIcons } from './photoApps'
import {
  EXPLANATION_MAX,
  type Poll,
  type PollDraft,
  type PollOption,
  barWidth,
  canVote,
  draftProblem,
  durationLabel,
  newDraft,
  newPollOf,
  optionResult,
  pollKey,
  pollKind,
  pollMedia,
  pollRules,
  removedOption,
  showsResults,
  toggleTick,
  toggledSetting,
  typedOption,
  voted,
  votersLabel,
  withPending,
  withoutVote,
} from './poll'
import { emojiText, richText } from './richText'
import { openGallery } from './stories'
import {
  accountCall,
  desktopFailure,
  lineFrom,
  sendPoll,
  stopPoll,
  vote,
} from './telegram'
import { whoIn } from './whoButton'
import { english, t, tCount } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

// Commands

/** Votes for options; none takes the vote back. */
export const Vote = Command.make(
  'Vote',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageId: Schema.String,
      optionIds: Schema.Array(Schema.Number),
    },
  },
  ({ accountId, chatId, messageId, optionIds }) =>
    Effect.tryPromise(() => vote(accountId, chatId, messageId, optionIds)).pipe(
      Effect.match({
        // Telegram's new counts come as a live update.
        onSuccess: () => Message.CompletedQuietly(),
        onFailure: error =>
          Message.FailedVote({
            chatId,
            messageId,
            error: desktopFailure(error.cause),
          }),
      }),
    ),
)

export const StopPoll = Command.make(
  'StopPoll',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageId: Schema.String,
    },
  },
  ({ accountId, chatId, messageId }) =>
    Effect.tryPromise(() => stopPoll(accountId, chatId, messageId)).pipe(
      Effect.match({
        onSuccess: () => Message.CompletedQuietly(),
        onFailure: error =>
          Message.FailedAction({ error: desktopFailure(error.cause) }),
      }),
    ),
)

/** Sends the dialog's poll; it joins the thread as a sent message does. */
export const SendPoll = Command.make(
  'SendPoll',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      question: Schema.String,
      options: Schema.Array(Schema.String),
      anonymous: Schema.Boolean,
      multiple: Schema.Boolean,
      quiz: Schema.Boolean,
      duration: Schema.Number,
      correct: Schema.optional(Schema.Number),
      explanation: Schema.optional(Schema.String),
      open: Schema.optional(Schema.Boolean),
      about: Schema.optional(Schema.String),
      photo: Schema.optional(Schema.instanceOf(File)),
      optionPhotos: Schema.optional(
        Schema.Array(Schema.NullOr(Schema.instanceOf(File))),
      ),
    },
  },
  ({ accountId, chatId, ...poll }) =>
    Effect.tryPromise(() => sendPoll(accountId, chatId, poll)).pipe(
      Effect.match({
        onSuccess: message =>
          Message.SentMessage({
            id: chatId,
            line: lineFrom(message),
          }),
        onFailure: error =>
          Message.FailedPoll({ error: desktopFailure(error.cause) }),
      }),
    ),
)

/** Adds an option of the account's own; it comes back as a live update. */
export const AddPollOption = Command.make(
  'AddPollOption',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageId: Schema.String,
      text: Schema.String,
    },
  },
  ({ accountId, chatId, messageId, text }) =>
    Effect.tryPromise(() =>
      accountCall(accountId, 'add_poll_option', { chatId, messageId, text }),
    ).pipe(
      Effect.match({
        onSuccess: () => Message.CompletedQuietly(),
        onFailure: error =>
          Message.FailedAction({ error: desktopFailure(error.cause) }),
      }),
    ),
)

// Updates

/** A poll in a loaded chat changed. */
const mapPoll = (
  faces: ReadonlyArray<StoredFace>,
  chatId: string,
  messageId: string,
  change: (poll: Poll) => Poll,
): Array<StoredFace> =>
  faces.map(face =>
    face.id !== chatId
      ? face
      : {
          ...face,
          lines: face.lines.map(line =>
            line.id === messageId && line.poll !== undefined
              ? { ...line, poll: change(line.poll) }
              : line,
          ),
        },
  )

/**
 * The page's preview has no Telegram: a vote counts here at once, with
 * the shares worked out as Telegram rounds them roughly.
 */
const countedHere = (poll: Poll, optionIds: ReadonlyArray<number>): Poll => {
  const options = poll.options.map(option =>
    optionIds.includes(option.id)
      ? { ...option, chosen: true, pending: false, voters: option.voters + 1 }
      : option,
  )
  const total = poll.total + 1
  const votes = options.reduce((sum, option) => sum + option.voters, 0)
  return {
    ...poll,
    total,
    revocable: !poll.quiz,
    options: options.map(option => ({
      ...option,
      percent: votes === 0 ? 0 : Math.round((option.voters / votes) * 100),
    })),
  }
}

const castVote = (
  $: Step,
  chatId: string,
  messageId: string,
  optionIds: ReadonlyArray<number>,
): Step => {
  const { model } = $
  const next = $.evolve({
    faces: faces =>
      mapPoll(faces, chatId, messageId, poll =>
        model.fixturePreview
          ? countedHere(poll, optionIds)
          : withPending(poll, optionIds),
      ),
    polls: polls => {
      const { [pollKey(chatId, messageId)]: _, ...ticked } = polls.ticked
      return { ...polls, ticked }
    },
  })
  return model.fixturePreview || model.selectedAccountId === ''
    ? next
    : next.run(
        Vote.make({
          accountId: model.selectedAccountId,
          chatId,
          messageId,
          optionIds,
        }),
      )
}

const evolveDraft = ($: Step, change: (draft: PollDraft) => PollDraft) =>
  $.evolve({
    polls: polls => ({ ...polls, draft: Option.map(polls.draft, change) }),
  })

/** The poll messages' handlers, spread into `main.ts`'s update. */
export const pollUpdates = {
  ClickedPollOption: (
    $: Step,
    { chatId, messageId, optionId }: Of<'ClickedPollOption'>,
  ): Step => {
    const poll = lineIn($.model, chatId, messageId)?.poll
    if (poll === undefined || !canVote(poll)) {
      return $
    }
    if (!poll.multiple) {
      return castVote($, chatId, messageId, [optionId])
    }
    const key = pollKey(chatId, messageId)
    return $.evolve({
      polls: polls => ({
        ...polls,
        ticked: {
          ...polls.ticked,
          [key]: toggleTick(polls.ticked[key] ?? [], optionId),
        },
      }),
    })
  },
  ClickedPollVote: (
    $: Step,
    { chatId, messageId }: Of<'ClickedPollVote'>,
  ): Step => {
    const ticked = $.model.polls.ticked[pollKey(chatId, messageId)] ?? []
    const poll = lineIn($.model, chatId, messageId)?.poll
    return ticked.length === 0 || poll === undefined || !canVote(poll)
      ? $
      : castVote($, chatId, messageId, ticked)
  },
  ClickedRetractVote: (
    $: Step,
    { chatId, messageId }: Of<'ClickedRetractVote'>,
  ): Step => {
    const { model } = $
    const next = $.evolve({
      messageMenu: Option.none(),
      faces: faces => mapPoll(faces, chatId, messageId, withoutVote),
    })
    return model.fixturePreview || model.selectedAccountId === ''
      ? next
      : next.run(
          Vote.make({
            accountId: model.selectedAccountId,
            chatId,
            messageId,
            optionIds: [],
          }),
        )
  },
  FailedVote: ($: Step, { chatId, messageId, error }: Of<'FailedVote'>): Step =>
    $.evolve({
      error,
      faces: faces =>
        mapPoll(faces, chatId, messageId, poll => ({
          ...poll,
          options: poll.options.map(option => ({ ...option, pending: false })),
        })),
    }),
  ClickedStopPoll: (
    $: Step,
    { chatId, messageId }: Of<'ClickedStopPoll'>,
  ): Step =>
    $.evolve({
      messageMenu: Option.none(),
      polls: polls => ({
        ...polls,
        stopping: Option.some({ chatId, messageId }),
      }),
    }),
  ClosedStopPoll: ($: Step): Step =>
    $.evolve({ polls: polls => ({ ...polls, stopping: Option.none() }) }),
  ConfirmedStopPoll: ($: Step): Step => {
    const { model } = $
    if (Option.isNone(model.polls.stopping)) {
      return $
    }
    const { chatId, messageId } = model.polls.stopping.value
    const next = $.evolve({
      polls: polls => ({ ...polls, stopping: Option.none() }),
      faces: faces =>
        mapPoll(faces, chatId, messageId, poll => ({
          ...poll,
          closed: true,
          revocable: false,
        })),
    })
    return model.fixturePreview || model.selectedAccountId === ''
      ? next
      : next.run(
          StopPoll.make({
            accountId: model.selectedAccountId,
            chatId,
            messageId,
          }),
        )
  },
  ClickedCreatePoll: ($: Step): Step =>
    Option.match($.model.maybeOpenChatId, {
      onNone: () => $,
      onSome: chatId =>
        $.evolve({
          headerMenuOpen: false,
          autoDeleteOpen: false,
          polls: polls => ({
            ...polls,
            draft: Option.some(newDraft(chatId, selectedNetwork($.model))),
          }),
        }),
    }),
  UpdatedPollQuestion: ($: Step, { value }: Of<'UpdatedPollQuestion'>): Step =>
    evolveDraft($, draft => ({ ...draft, question: value, error: '' })),
  UpdatedPollOption: (
    $: Step,
    { index, value }: Of<'UpdatedPollOption'>,
  ): Step =>
    evolveDraft($, draft => ({
      ...draft,
      options: typedOption(
        draft.options,
        index,
        value,
        pollRules(draft.network).options,
      ),
      error: '',
    })),
  ClickedRemovePollOption: (
    $: Step,
    { index }: Of<'ClickedRemovePollOption'>,
  ): Step =>
    evolveDraft($, draft => ({
      ...draft,
      ...removedOption(draft, index),
      error: '',
    })),
  ToggledPollSetting: ($: Step, { setting }: Of<'ToggledPollSetting'>): Step =>
    evolveDraft($, draft => ({ ...toggledSetting(draft, setting), error: '' })),
  ChosePollDuration: ($: Step, { seconds }: Of<'ChosePollDuration'>): Step =>
    evolveDraft($, draft => ({ ...draft, duration: seconds, error: '' })),
  ChoseQuizAnswer: ($: Step, { index }: Of<'ChoseQuizAnswer'>): Step =>
    evolveDraft($, draft => ({ ...draft, correct: index, error: '' })),
  UpdatedQuizExplanation: (
    $: Step,
    { value }: Of<'UpdatedQuizExplanation'>,
  ): Step =>
    evolveDraft($, draft => ({ ...draft, explanation: value, error: '' })),
  ClosedPollDialog: ($: Step): Step =>
    $.evolve({ polls: polls => ({ ...polls, draft: Option.none() }) }),
  // The dialog goes at once, as Telegram's does, and the poll shows in the
  // thread on its way; a refusal brings the dialog back with why.
  SubmittedPoll: ($: Step): Step => {
    const { model } = $
    if (Option.isNone(model.polls.draft)) {
      return $
    }
    const draft = model.polls.draft.value
    const problem = draftProblem(draft)
    if (problem !== '') {
      return evolveDraft($, current => ({ ...current, error: problem }))
    }
    if (model.fixturePreview || model.selectedAccountId === '') {
      return $.evolve({ polls: polls => ({ ...polls, draft: Option.none() }) })
    }
    return evolveDraft($, current => ({ ...current, busy: true })).run(
      SendPoll.make({
        accountId: model.selectedAccountId,
        chatId: draft.chatId,
        ...newPollOf(draft),
      }),
    )
  },
  FailedPoll: ($: Step, { error }: Of<'FailedPoll'>): Step =>
    evolveDraft($, draft => ({ ...draft, busy: false, error })),
}

/** Pictures, and options added to somebody's poll. */
export const pollMoreUpdates = (steps: {
  readonly viewGallery: (step: Step, chatId: string, messageId: string) => Step
}) => ({
  UpdatedPollAbout: ($: Step, { value }: Of<'UpdatedPollAbout'>): Step =>
    evolveDraft($, draft => ({ ...draft, about: value, error: '' })),
  ChosePollPhoto: ($: Step, { index, files }: Of<'ChosePollPhoto'>): Step =>
    evolveDraft($, draft => {
      const file = files[0]
      if (index >= 0) {
        return {
          ...draft,
          photos: draft.options.map((_, at) =>
            at === index ? (file ?? null) : (draft.photos[at] ?? null),
          ),
        }
      }
      const { photo: _, ...plain } = draft
      return file === undefined ? plain : { ...plain, photo: file }
    }),
  ClickedPollPicture: (
    $: Step,
    { chatId, messageId, index }: Of<'ClickedPollPicture'>,
  ): Step => {
    const line = lineIn($.model, chatId, messageId)
    if (line?.poll === undefined) {
      return $
    }
    const items = pollMedia(line.poll).map((media, at) => ({
      id: `poll${at}`,
      text: media.caption,
      mine: line.mine,
      time: line.time,
      media,
    }))
    return steps.viewGallery(
      openGallery($, { chatId, title: line.poll.question, items }),
      chatId,
      `poll${index}`,
    )
  },
  ClickedAddOption: (
    $: Step,
    { chatId, messageId }: Of<'ClickedAddOption'>,
  ): Step =>
    $.evolve({
      polls: polls => ({
        ...polls,
        adding: Option.some({ chatId, messageId, text: '' }),
      }),
    }),
  UpdatedNewOption: ($: Step, { value }: Of<'UpdatedNewOption'>): Step =>
    $.evolve({
      polls: polls => ({
        ...polls,
        adding: Option.map(polls.adding, adding => ({
          ...adding,
          text: value,
        })),
      }),
    }),
  ClosedNewOption: ($: Step): Step =>
    $.evolve({ polls: polls => ({ ...polls, adding: Option.none() }) }),
  SubmittedNewOption: ($: Step): Step =>
    Option.match($.model.polls.adding, {
      onNone: () => $,
      onSome: ({ chatId, messageId, text }) => {
        const closed = $.evolve({
          polls: polls => ({ ...polls, adding: Option.none() }),
        })
        return text.trim() === ''
          ? $
          : $.model.fixturePreview
            ? closed
            : closed.run(
                AddPollOption.make({
                  accountId: accountIdOf($.model, chatId),
                  chatId,
                  messageId,
                  text: text.trim(),
                }),
              )
      },
    }),
})

/** What Android's Back closes first: Stop poll?, then the new-poll dialog. */
export const pollBack = (model: Model): Option.Option<Message> =>
  Option.isSome(model.polls.stopping)
    ? Option.some(Message.ClosedStopPoll())
    : Option.exists(
          model.polls.draft,
          draft =>
            !draft.busy && Option.contains(model.maybeOpenChatId, draft.chatId),
        )
      ? Option.some(Message.ClosedPollDialog())
      : Option.none()

/**
 * Applies a live change's poll before the page's own handling: an edit of
 * a poll message carries its new counts (TDLib's `updateMessageContent`).
 */
export const applyPollLive = (step: Step, event: LiveEvent): Step => {
  if (event._tag !== 'Edited' || event.poll === undefined) {
    return step
  }
  const { chatId, messageId, poll } = event
  return step.evolve({
    faces: faces => mapPoll(faces, chatId, messageId, () => poll),
  })
}

// Views

const icon = (h: Html.H<Message>, d: string, className = 'size-5') =>
  h.svg
    .class(className)
    .attrs({
      viewBox: '0 0 24 24',
      fill: 'none',
      stroke: 'currentColor',
      'stroke-width': '2',
      'stroke-linecap': 'round',
      'stroke-linejoin': 'round',
      'aria-hidden': 'true',
    })
    .children(h.path.attr('d', d))

const tick = (h: Html.H<Message>, className = 'size-3') =>
  icon(h, 'M5 12.5 9.5 17 19 7.5', className)
const cross = (h: Html.H<Message>, className = 'size-3') =>
  icon(h, 'M6 6l12 12M18 6 6 18', className)

/** The message menu's Retract vote. */
export const retractIcon = (h: Html.H<Message>) =>
  icon(h, 'M9 14 4 9l5-5M4 9h10.5a5.5 5.5 0 0 1 0 11H11')
/** The message menu's Stop poll. */
export const stopPollIcon = (h: Html.H<Message>) =>
  icon(h, 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM9 9h6v6H9z')
/** The chat menu's Create poll. */
export const pollIcon = (h: Html.H<Message>) =>
  icon(h, 'M6 20V13M12 20V4M18 20v-9')

const RIGHT = 'text-[#31b545]'
/** What is drawn on a mark filled with it. */
const ON_ACCENT =
  'text-tg-primary-text group-[.bubble-out]/bubble:text-tg-chosen-text'
const ACCENT = 'text-tg-primary group-[.bubble-out]/bubble:text-tg-bubble-meta'

/** A picture of the poll's, small beside an option or wide over it all. */
const pollPicture = (
  model: Model,
  target: { readonly chatId: string; readonly messageId: string },
  poll: Poll,
  media: Media,
  wide: boolean,
  h: Html.H<Message>,
) => {
  const { image, blurred } = stillOf(model, media)
  return h.button
    .key(`picture${media.fileId}`)
    .class(
      `tg-poll-picture shrink-0 cursor-pointer overflow-hidden rounded-tg-thumb border-0 bg-black/10 p-0 *:pointer-events-none ${wide ? 'mb-1 aspect-video w-full' : 'size-10'}`,
    )
    .attrs({ type: 'button', 'aria-label': t('View picture') })
    .on(
      'click',
      Message.ClickedPollPicture({
        ...target,
        index: pollMedia(poll).findIndex(
          known => known.fileId === media.fileId,
        ),
      }),
    )
    .children(
      image === undefined
        ? null
        : h.img
            .class(`size-full object-cover${blurred ? ' blur-[8px]' : ''}`)
            .attrs({ src: image, alt: '', draggable: 'false' }),
    )
}

/** An option to vote for: a radio, or a checkbox in a multiple-answer poll. */
const voteOption = (
  model: Model,
  chatId: string,
  messageId: string,
  poll: Poll,
  option: PollOption,
  ticked: boolean,
  h: Html.H<Message>,
) =>
  h.button
    .key(String(option.id))
    .class(
      'tg-poll-option flex w-full cursor-pointer items-start gap-3 rounded-tg-item border-0 bg-transparent px-1 py-[0.4rem] text-left text-[15px] leading-[1.3] text-inherit hover:bg-tg-hover',
    )
    .attrs({
      type: 'button',
      role: poll.multiple ? 'checkbox' : 'radio',
      'aria-checked': ticked ? 'true' : 'false',
      'aria-label': option.text,
    })
    .on(
      'click',
      Message.ClickedPollOption({ chatId, messageId, optionId: option.id }),
    )
    .children(
      h.span
        .class(
          `mt-[0.05rem] flex size-[1.15rem] shrink-0 items-center justify-center border-2 ${poll.multiple ? 'rounded-tg-check' : 'rounded-tg-tick'} ${ticked ? `${ACCENT} border-current bg-current` : 'border-tg-muted opacity-70'}`,
        )
        .attr('aria-hidden', 'true')
        .children(
          ticked
            ? h.span.class(`flex ${ON_ACCENT}`).children(tick(h, 'size-3'))
            : null,
        ),
      h.span
        .class('min-w-0 flex-1 whitespace-pre-wrap [overflow-wrap:anywhere]')
        .children(
          ...richText(option.text, option.entities, customEmojiShown(model), h),
        ),
    )

/**
 * An option once results show: its share, a bar against the most voted
 * option, and marks for the account's choice and a quiz's right answer.
 */
const resultOption = (
  model: Model,
  poll: Poll,
  option: PollOption,
  h: Html.H<Message>,
) => {
  const { chosen, right } = optionResult(poll, option)
  const wrong = right === false && chosen
  const tone = right === true ? RIGHT : wrong ? 'text-tg-danger' : ACCENT
  const label = [
    `${option.text}: ${option.percent}%`,
    chosen ? t('your vote') : '',
    right === true ? t('correct answer') : wrong ? t('wrong answer') : '',
  ]
    .filter(part => part !== '')
    .join(', ')
  return h.div
    .key(String(option.id))
    .class(
      'tg-poll-option flex w-full min-w-0 flex-1 flex-col gap-1 px-1 py-[0.3rem]',
    )
    .attrs({
      role: 'listitem',
      'aria-label': label,
      ...(chosen ? { 'data-chosen': 'true' } : {}),
      ...(right === undefined ? {} : { 'data-right': String(right) }),
    })
    .children(
      h.div.class('flex items-start gap-2 text-[15px] leading-[1.3]').children(
        h.span
          .class(
            'tg-poll-percent w-10 shrink-0 text-right text-[14px] font-semibold',
          )
          .children(`${option.percent}%`),
        h.span
          .class('min-w-0 flex-1 whitespace-pre-wrap [overflow-wrap:anywhere]')
          .children(
            ...richText(
              option.text,
              option.entities,
              customEmojiShown(model),
              h,
            ),
          ),
        chosen || right === true
          ? h.span
              .class(
                `flex size-[1.1rem] shrink-0 items-center justify-center rounded-tg-tick ${wrong ? 'bg-tg-danger' : right === true ? 'bg-[#31b545]' : `${ACCENT} bg-current`}`,
              )
              .attr('aria-hidden', 'true')
              .children(
                h.span
                  .class(
                    `flex ${wrong ? 'text-tg-danger-text' : right === true ? 'text-white' : ON_ACCENT}`,
                  )
                  .children(wrong ? cross(h) : tick(h)),
              )
          : null,
      ),
      h.div
        .class('ml-12 h-[0.25rem] overflow-hidden rounded-full')
        .attr('aria-hidden', 'true')
        .children(
          h.div
            .class(`tg-poll-bar h-full rounded-full bg-current ${tone}`)
            .style({ width: `${Math.max(barWidth(poll, option), 2)}%` }),
        ),
    )
}

/** An option voted for with results hidden, or a vote on its way. */
const waitingOption = (model: Model, option: PollOption, h: Html.H<Message>) =>
  h.div
    .key(String(option.id))
    .class(
      'tg-poll-option flex w-full items-start gap-3 px-1 py-[0.4rem] text-[15px] leading-[1.3]',
    )
    .attrs({
      role: 'listitem',
      'aria-label':
        option.chosen || option.pending === true
          ? `${option.text}, ${t('your vote')}`
          : option.text,
      ...(option.pending === true ? { 'aria-busy': 'true' } : {}),
    })
    .children(
      h.span
        .class(
          `mt-[0.05rem] flex size-[1.15rem] shrink-0 items-center justify-center rounded-tg-tick border-2 ${
            option.pending === true
              ? `${ACCENT} animate-spin border-current border-t-transparent`
              : option.chosen
                ? `${ACCENT} border-current bg-current`
                : 'border-tg-muted opacity-50'
          }`,
        )
        .attr('aria-hidden', 'true')
        .children(
          option.chosen
            ? h.span.class(`flex ${ON_ACCENT}`).children(tick(h))
            : null,
        ),
      h.span
        .class('min-w-0 flex-1 whitespace-pre-wrap [overflow-wrap:anywhere]')
        .children(
          ...richText(option.text, option.entities, customEmojiShown(model), h),
        ),
    )

/** "Add an option", and the field to write it in. */
const addOption = (
  model: Model,
  chatId: string,
  messageId: string,
  h: Html.H<Message>,
) => {
  const adding = Option.getOrUndefined(
    Option.filter(
      model.polls.adding,
      known => known.chatId === chatId && known.messageId === messageId,
    ),
  )
  return adding === undefined
    ? h.button
        .key('add')
        .class(
          `cursor-pointer rounded-tg-item border-0 bg-transparent px-1 py-1.5 text-left text-[14px] hover:bg-tg-hover ${ACCENT}`,
        )
        .attrs({ type: 'button' })
        .on('click', Message.ClickedAddOption({ chatId, messageId }))
        .children(t('+ Add an option'))
    : h.input
        .key('adding')
        .class(
          'w-full min-w-0 rounded-tg-field border-2 border-tg-border bg-transparent px-2 py-1.5 text-[15px] text-inherit outline-none focus:border-tg-primary pointer-coarse:text-[16px]',
        )
        .attrs({
          type: 'text',
          placeholder: t('Your option, then Enter'),
          'aria-label': t('New option'),
          autofocus: '',
          maxlength: '100',
        })
        .value(adding.text)
        .on('input', ({ value }) => Message.UpdatedNewOption({ value }))
        .on('keydown', ({ key }) =>
          key === 'Enter'
            ? Message.SubmittedNewOption()
            : key === 'Escape'
              ? Message.ClosedNewOption()
              : undefined,
        )
}

/** A poll message's poll, inside its bubble. */
export const pollView = (
  model: Model,
  chatId: string,
  line: ChatLine,
  poll: Poll,
  h: Html.H<Message>,
): View.Input<Message> => {
  const messageId = line.id ?? ''
  const ticked = model.polls.ticked[pollKey(chatId, messageId)] ?? []
  // A poll still on its way, or a fixture's, cannot take votes yet.
  const sent =
    model.fixturePreview ||
    (isServerId(messageId, networkOfChat(model, chatId)) &&
      line.sending !== true)
  const open = canVote(poll) && sent
  // Its options take no press meanwhile, and the line under them says why.
  const awaited = canVote(poll) && line.sending === true
  const results = showsResults(poll)
  const answered = voted(poll) || poll.closed
  const explanation = poll.explanation ?? ''
  return h.div
    .class('tg-poll flex w-[min(18rem,68vw)] flex-col gap-0.5 px-0.5 pt-0.5')
    .attrs({
      role: 'group',
      'aria-label': t('Poll: {question}', { question: poll.question }),
    })
    .children(
      poll.media === undefined
        ? null
        : pollPicture(model, { chatId, messageId }, poll, poll.media, true, h),
      h.div
        .class(
          'tg-poll-question text-[15px] font-semibold leading-[1.3] whitespace-pre-wrap [overflow-wrap:anywhere]',
        )
        .children(
          ...richText(
            poll.question,
            poll.questionEntities,
            customEmojiShown(model),
            h,
          ),
        ),
      h.div
        .class(
          'tg-poll-kind text-[13px] text-tg-muted group-[.bubble-out]/bubble:text-tg-bubble-meta',
        )
        .children(pollKind(poll)),
      (poll.about ?? '') === ''
        ? null
        : h.div
            .key('about')
            .class(
              'tg-poll-about text-[14px] leading-[1.3] whitespace-pre-wrap [overflow-wrap:anywhere]',
            )
            .children(...emojiText(poll.about ?? '', h)),
      h.div
        .class('flex flex-col gap-0.5 pt-1.5')
        .attrs(
          open
            ? {
                role: poll.multiple ? 'group' : 'radiogroup',
                'aria-label': t('Options'),
              }
            : {
                role: 'list',
                'aria-label': awaited ? t('Options') : t('Results'),
              },
        )
        .children(
          ...poll.options.map(option => {
            const row = open
              ? voteOption(
                  model,
                  chatId,
                  messageId,
                  poll,
                  option,
                  ticked.includes(option.id),
                  h,
                )
              : results
                ? resultOption(model, poll, option, h)
                : waitingOption(model, option, h)
            // Who chose it, where votes are not secret (roster.ts).
            const asks =
              results &&
              !poll.anonymous &&
              option.voters > 0 &&
              canInChat(model, chatId, 'polls')
            return option.media === undefined &&
              option.by === undefined &&
              !asks
              ? row
              : h.div
                  .key(String(option.id))
                  .class('flex w-full items-center gap-1')
                  .children(
                    h.div.class('flex min-w-0 flex-1 flex-col').children(
                      row,
                      option.by === undefined
                        ? null
                        : h.span
                            .key('by')
                            .class('pl-12 text-[13px] text-tg-muted')
                            .children(
                              ...whoIn(
                                t('Added by {name}', { name: option.by.name }),
                                [
                                  {
                                    ...option.by,
                                    called: senderIn(model, chatId, option.by),
                                  },
                                ],
                                h,
                              ),
                            ),
                    ),
                    option.media === undefined
                      ? null
                      : pollPicture(
                          model,
                          { chatId, messageId },
                          poll,
                          option.media,
                          false,
                          h,
                        ),
                    asks
                      ? h.button
                          .key('voters')
                          .class(
                            `shrink-0 cursor-pointer rounded-tg-button border-0 bg-transparent px-1.5 py-1 text-[13px] hover:bg-tg-hover ${ACCENT}`,
                          )
                          .attrs({
                            type: 'button',
                            'aria-label': t('Who voted for {option}', {
                              option: option.text,
                            }),
                          })
                          .on(
                            'click',
                            Message.ClickedRoster({
                              of: {
                                chatId,
                                messageId,
                                optionId: option.id,
                                title: option.text,
                              },
                            }),
                          )
                          .children(`${option.voters}`)
                      : null,
                  )
          }),
        ),
      poll.canAdd === true && sent && !poll.closed
        ? addOption(model, chatId, messageId, h)
        : null,
      poll.quiz && answered && explanation !== ''
        ? h.div
            .key('explanation')
            .class(
              'tg-poll-explanation mt-1 rounded-tg-well bg-tg-hover px-2 py-1.5 text-[14px] leading-[1.3] whitespace-pre-wrap [overflow-wrap:anywhere]',
            )
            .attrs({ role: 'note', 'aria-label': t('Explanation') })
            .children(
              ...richText(
                explanation,
                poll.explanationEntities,
                customEmojiShown(model),
                h,
              ),
            )
        : null,
      !poll.closed && (poll.restricted ?? '') !== ''
        ? h.div
            .key('restricted')
            .class('text-[13px] text-tg-muted')
            .children(poll.restricted ?? '')
        : null,
      open && poll.multiple
        ? h.button
            .key('vote')
            .class(
              `tg-poll-vote mt-1 cursor-pointer rounded-tg-button border-0 bg-transparent py-1.5 text-[14px] font-semibold case-tg-action hover:bg-tg-hover disabled:cursor-default disabled:opacity-50 ${ACCENT}`,
            )
            .attrs({ type: 'button' })
            .disabled(ticked.length === 0)
            .on('click', Message.ClickedPollVote({ chatId, messageId }))
            .children(t('Vote'))
        : h.div
            .key('total')
            .class(
              'tg-poll-total mt-1 text-center text-[13px] text-tg-muted group-[.bubble-out]/bubble:text-tg-bubble-meta',
            )
            .children(
              awaited
                ? t('You can vote once it is sent')
                : voted(poll) &&
                    !results &&
                    !poll.closed &&
                    poll.hiddenResults === true
                  ? t('{voters} · Results after the poll closes', {
                      voters: votersLabel(poll),
                    })
                  : votersLabel(poll),
            ),
    )
}

// Dialogs

const fieldClass =
  'w-full min-w-0 rounded-tg-field border-2 border-tg-border bg-transparent px-3 py-2 text-[16px] text-tg-text outline-none placeholder:text-tg-muted focus:border-tg-primary'

const settingRow = (
  label: string,
  on: boolean,
  disabled: boolean,
  message: Message,
  h: Html.H<Message>,
) =>
  h.button
    .class(
      'flex w-full cursor-pointer items-center gap-3 rounded-tg-item border-0 bg-transparent px-1 py-2 text-left text-[15px] text-tg-text hover:bg-tg-hover disabled:cursor-default disabled:opacity-50',
    )
    .attrs({
      type: 'button',
      role: 'switch',
      'aria-checked': on ? 'true' : 'false',
      'aria-label': label,
    })
    .disabled(disabled)
    .on('click', message)
    .children(
      h.span.class('min-w-0 flex-1').children(label),
      h.span
        .class(
          `tg-switch relative h-[1.25rem] w-[2.2rem] shrink-0 rounded-tg-switch transition-colors ${on ? 'bg-tg-primary' : 'bg-tg-badge-muted'}`,
        )
        .attr('aria-hidden', 'true')
        .children(
          h.span.class(
            `tg-switch-knob absolute top-[2px] size-4 rounded-tg-switch bg-white shadow transition-[left] ${on ? 'left-[1.05rem]' : 'left-[2px]'}`,
          ),
        ),
    )

const SETTING_LABEL = {
  anonymous: english('Anonymous voting'),
  multiple: english('Multiple answers'),
  quiz: english('Quiz mode'),
  open: english('Others may add options'),
} as const

/** A picture for the poll or an option: picks one, or takes it away. */
const photoPick = (
  label: string,
  index: number,
  file: File | undefined,
  h: Html.H<Message>,
) => {
  const box =
    'flex size-9 shrink-0 cursor-pointer items-center justify-center rounded-tg-button border-0 bg-transparent p-0 text-[13px] hover:bg-tg-hover'
  return file === undefined
    ? h.label
        .key('pick')
        .class(`${box} text-tg-muted`)
        .children(
          icon(h, 'M4 6h16v13H4zM4 16l5-5 4 4 3-3 4 4M15 9.5h.01'),
          h.input
            .class('sr-only')
            .attrs({ type: 'file', accept: 'image/*', 'aria-label': label })
            .on('change', ({ files }) =>
              Message.ChosePollPhoto({ index, files }),
            ),
        )
    : h.button
        .key('picked')
        .class(`${box} text-tg-primary`)
        .attrs({
          type: 'button',
          title: file.name,
          'aria-label': t('Remove: {what}', { what: label }),
        })
        .on('click', Message.ChosePollPhoto({ index, files: [] }))
        .children(icon(h, 'M4 6h16v13H4zM8 12.5l3 3 5-5'))
}

/** "New poll", as Telegram's dialog asks it. */
export const pollDialog = (model: Model, h: Html.H<Message>) => {
  const draft = Option.getOrUndefined(model.polls.draft)
  if (
    draft === undefined ||
    draft.busy ||
    !Option.contains(model.maybeOpenChatId, draft.chatId)
  ) {
    return null
  }
  const rules = pollRules(draft.network)
  // Newer parts of a poll, where the network has them (networks.ts).
  const opens = canInChat(model, draft.chatId, 'openPolls')
  const pictures = canInChat(model, draft.chatId, 'pollPhotos')
  const left = rules.options - draft.options.filter(o => o.trim() !== '').length
  return h.div.class(DIALOG.backdrop).children(
    h.div
      .class(DIALOG.ask)
      .attrs({
        role: 'dialog',
        'aria-modal': 'true',
        'aria-label': draft.quiz ? t('New quiz') : t('New poll'),
      })
      .children(
        h.h2
          .class(DIALOG.titleAlone)
          .children(draft.quiz ? t('New quiz') : t('New poll')),
        h.input
          .class(fieldClass)
          .attrs({
            type: 'text',
            placeholder: t('Ask a question'),
            'aria-label': t('Question'),
            maxlength: String(rules.question),
          })
          .value(draft.question)
          .on('input', ({ value }) => Message.UpdatedPollQuestion({ value })),
        pictures
          ? h.div
              .key('about')
              .class('mt-1.5 flex items-center gap-2')
              .children(
                h.input
                  .class(fieldClass)
                  .attrs({
                    type: 'text',
                    placeholder: t('More about it (optional)'),
                    'aria-label': t('About the poll'),
                    maxlength: '1024',
                  })
                  .value(draft.about)
                  .on('input', ({ value }) =>
                    Message.UpdatedPollAbout({ value }),
                  ),
                photoPick(t('Picture for the poll'), -1, draft.photo, h),
                ...(draft.photo === undefined
                  ? photoAppIcons(
                      model,
                      { _tag: 'Poll', index: -1 },
                      t('Picture for the poll'),
                      h,
                    )
                  : []),
              )
          : null,
        h.div
          .class('mt-3 mb-1 text-[14px] font-semibold text-tg-primary')
          .children(t('Options')),
        h.div.class('flex flex-col gap-1.5').children(
          ...draft.options.map((option, index) =>
            h.div
              .key(String(index))
              .class('flex items-center gap-2')
              .children(
                draft.quiz
                  ? h.button
                      .class(
                        `flex size-[1.25rem] shrink-0 cursor-pointer items-center justify-center rounded-tg-tick border-2 p-0 ${draft.correct === index ? 'border-[#31b545] bg-[#31b545] text-white' : 'border-tg-muted bg-transparent'}`,
                      )
                      .attrs({
                        type: 'button',
                        role: 'radio',
                        'aria-checked':
                          draft.correct === index ? 'true' : 'false',
                        'aria-label': t('Correct answer: option {number}', {
                          number: index + 1,
                        }),
                      })
                      .on('click', Message.ChoseQuizAnswer({ index }))
                      .children(draft.correct === index ? tick(h) : null)
                  : null,
                h.input
                  .class(fieldClass)
                  .attrs({
                    type: 'text',
                    placeholder: t('Add an option'),
                    'aria-label': t('Option {number}', { number: index + 1 }),
                    maxlength: String(rules.option),
                  })
                  .value(option)
                  .on('input', ({ value }) =>
                    Message.UpdatedPollOption({ index, value }),
                  ),
                pictures && option.trim() !== ''
                  ? photoPick(
                      t('Picture for option {number}', { number: index + 1 }),
                      index,
                      draft.photos[index] ?? undefined,
                      h,
                    )
                  : null,
                ...(pictures &&
                option.trim() !== '' &&
                (draft.photos[index] ?? null) === null
                  ? photoAppIcons(
                      model,
                      { _tag: 'Poll', index },
                      t('Picture for option {number}', { number: index + 1 }),
                      h,
                    )
                  : []),
                draft.options.length > 2 && option.trim() !== ''
                  ? h.button
                      .class(
                        'flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent p-0 text-tg-muted hover:bg-tg-hover',
                      )
                      .attrs({
                        type: 'button',
                        'aria-label': t('Remove option {number}', {
                          number: index + 1,
                        }),
                      })
                      .on('click', Message.ClickedRemovePollOption({ index }))
                      .children(cross(h, 'size-4'))
                  : null,
              ),
          ),
        ),
        h.div
          .class('mt-1 text-[13px] text-tg-muted')
          .children(
            left <= 0
              ? t('You have added the most options.')
              : tCount(
                  left,
                  'You can add {count} more option.',
                  'You can add {count} more options.',
                ),
          ),
        h.div.class('mt-3 flex flex-col').children(
          ...rules.settings
            .filter(setting => setting !== 'open' || opens)
            .map(setting =>
              settingRow(
                t(SETTING_LABEL[setting]),
                draft[setting],
                (setting === 'multiple' || setting === 'open') && draft.quiz,
                Message.ToggledPollSetting({ setting }),
                h,
              ),
            ),
          rules.durations.length < 2
            ? null
            : h.label
                .key('duration')
                .class('flex items-center gap-3 px-1 py-2 text-[15px]')
                .children(
                  h.span.class('min-w-0 flex-1').children(t('Ends after')),
                  h.select
                    .class(
                      'rounded-tg-field border-2 border-tg-border bg-tg-panel px-2 py-1.5 text-[15px] text-tg-text outline-none focus:border-tg-primary',
                    )
                    .attr('aria-label', t('Ends after'))
                    .value(String(draft.duration))
                    .on('change', ({ value }) =>
                      Message.ChosePollDuration({ seconds: Number(value) }),
                    )
                    .children(
                      ...rules.durations.map(seconds =>
                        h.option
                          .key(String(seconds))
                          .attr('value', String(seconds))
                          .children(durationLabel(seconds)),
                      ),
                    ),
                ),
        ),
        draft.quiz
          ? h.div
              .key('quiz')
              .class('mt-2 flex flex-col gap-1')
              .children(
                h.div
                  .class('text-[13px] text-tg-muted')
                  .children(t('Tap the circle by the correct answer.')),
                rules.explains
                  ? h.input
                      .class(fieldClass)
                      .attrs({
                        type: 'text',
                        placeholder: t('Explanation (optional)'),
                        'aria-label': t('Explanation'),
                        maxlength: String(EXPLANATION_MAX),
                      })
                      .value(draft.explanation)
                      .on('input', ({ value }) =>
                        Message.UpdatedQuizExplanation({ value }),
                      )
                  : null,
              )
          : null,
        draft.error === ''
          ? null
          : h.p
              .key('error')
              .class('m-0 mt-2 text-[14px] text-tg-danger')
              .attr('role', 'alert')
              .children(draft.error),
        h.div
          .key('buttons')
          .class(DIALOG.actions)
          .children(
            h.button
              .class(DIALOG.button)
              .attrs({ type: 'button' })
              .on('click', Message.ClosedPollDialog())
              .children(t('Cancel')),
            h.button
              .class(DIALOG.button)
              .attrs({ type: 'button' })
              .on('click', Message.SubmittedPoll())
              .children(t('Create')),
          ),
      ),
  )
}

/** "Stop poll?": no more votes, and it cannot be undone. */
export const stopPollDialog = (model: Model, h: Html.H<Message>) =>
  Option.isNone(model.polls.stopping)
    ? null
    : h.div.class(DIALOG.backdrop).children(
        h.div
          .class(DIALOG.ask)
          .attrs({
            role: 'dialog',
            'aria-modal': 'true',
            'aria-label': t('Stop poll'),
          })
          .children(
            h.h2.class(DIALOG.titleAlone).children(t('Stop poll')),
            h.p
              .class('m-0 mb-3 text-[15px]')
              .children(
                t(
                  'If you stop this poll now, nobody will be able to vote in it anymore. This cannot be undone.',
                ),
              ),
            h.div
              .class(DIALOG.actions)
              .children(
                h.button
                  .class(DIALOG.button)
                  .attrs({ type: 'button' })
                  .on('click', Message.ClosedStopPoll())
                  .children(t('Cancel')),
                h.button
                  .class(DIALOG.danger)
                  .attrs({ type: 'button' })
                  .on('click', Message.ConfirmedStopPoll())
                  .children(t('Stop')),
              ),
          ),
      )

/** Whether a poll may be created in a chat: its network's own rule. */
export const canCreatePoll = (model: Model, chat: Chat): boolean =>
  canInChat(model, chat.id, 'polls') &&
  pollRules(selectedNetwork(model)).kinds.includes(chat.kind)

/** Whether the network lets a poll's author close it. */
export const canStopPoll = (model: Model): boolean =>
  pollRules(selectedNetwork(model)).closes
