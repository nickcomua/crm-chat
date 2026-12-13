/**
 * Polls and quizzes (crates/telegram's `polls.rs`): the poll a message
 * carries, the page's own state for polls (options ticked before Vote, the
 * new-poll dialog), its messages, and what a poll shows when. Schemas and
 * pure functions only: `chatFace.ts` and `message.ts` import this module,
 * so it imports neither. The views and Commands are in `pollView.ts`.
 */
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'

/** A run of formatting in a question or option (chatFace's `Entity`). */
const PollEntity = Schema.Struct({
  offset: Schema.Number,
  length: Schema.Number,
  type: Schema.String,
  url: Schema.optional(Schema.String),
  id: Schema.optional(Schema.String),
})

/** One answer of a poll; `id` is what `setPollAnswer` takes. */
export const PollOption = Schema.Struct({
  id: Schema.Number,
  text: Schema.String,
  entities: Schema.optional(Schema.Array(PollEntity)),
  voters: Schema.Number,
  // Its share of the votes, 0–100, as Telegram rounds it.
  percent: Schema.Number,
  chosen: Schema.Boolean,
  // A vote for it is on its way.
  pending: Schema.optional(Schema.Boolean),
})
export type PollOption = typeof PollOption.Type

/** A poll message's poll, options in the order they show. */
export const Poll = Schema.Struct({
  id: Schema.String,
  question: Schema.String,
  questionEntities: Schema.optional(Schema.Array(PollEntity)),
  options: Schema.Array(PollOption),
  // Everyone who voted.
  total: Schema.Number,
  anonymous: Schema.Boolean,
  // More than one option may be chosen.
  multiple: Schema.Boolean,
  quiz: Schema.Boolean,
  // A quiz's right options, once Telegram tells (answered, or closed).
  correct: Schema.optional(Schema.Array(Schema.Number)),
  explanation: Schema.optional(Schema.String),
  explanationEntities: Schema.optional(Schema.Array(PollEntity)),
  closed: Schema.Boolean,
  // The account's vote may be taken back.
  revocable: Schema.optional(Schema.Boolean),
  // Results stay hidden until it closes.
  hiddenResults: Schema.optional(Schema.Boolean),
  // Why the account cannot vote.
  restricted: Schema.optional(Schema.String),
  closeDate: Schema.optional(Schema.Number),
})
export type Poll = typeof Poll.Type

/** The new-poll dialog, as Telegram's "New poll" asks. */
export const PollDraft = Schema.Struct({
  chatId: Schema.String,
  question: Schema.String,
  options: Schema.Array(Schema.String),
  anonymous: Schema.Boolean,
  multiple: Schema.Boolean,
  quiz: Schema.Boolean,
  // A quiz's right option: its place in `options`, -1 for none yet.
  correct: Schema.Number,
  explanation: Schema.String,
  busy: Schema.Boolean,
  error: Schema.String,
})
export type PollDraft = typeof PollDraft.Type

export const PollState = Schema.Struct({
  // A multiple-answer poll's options ticked before Vote, by
  // `chatId/messageId`.
  ticked: Schema.Record(Schema.String, Schema.Array(Schema.Number)),
  draft: Schema.Option(PollDraft),
  // "Stop poll?" asked for this message.
  stopping: Schema.Option(
    Schema.Struct({ chatId: Schema.String, messageId: Schema.String }),
  ),
})
export type PollState = typeof PollState.Type

export const initialPolls: PollState = {
  ticked: {},
  draft: Option.none(),
  stopping: Option.none(),
}

/** The poll settings the dialog toggles. */
export const PollSetting = Schema.Literals(['anonymous', 'multiple', 'quiz'])
export type PollSetting = typeof PollSetting.Type

const Target = { chatId: Schema.String, messageId: Schema.String }

/** The page's messages for polls (merged into `message.ts`). */
export const pollMessages = {
  // A tap on an option: a vote at once, or a tick in a multiple-answer poll.
  ClickedPollOption: { ...Target, optionId: Schema.Number },
  // Vote, under a multiple-answer poll's ticks.
  ClickedPollVote: Target,
  // Telegram refused a vote: the options can be tapped again.
  FailedVote: { ...Target, error: Schema.String },
  // The message menu's Retract vote and Stop poll.
  ClickedRetractVote: Target,
  ClickedStopPoll: Target,
  ConfirmedStopPoll: {},
  ClosedStopPoll: {},
  // The chat menu's Create poll and its dialog.
  ClickedCreatePoll: {},
  UpdatedPollQuestion: { value: Schema.String },
  UpdatedPollOption: { index: Schema.Number, value: Schema.String },
  ClickedRemovePollOption: { index: Schema.Number },
  ToggledPollSetting: { setting: PollSetting },
  ChoseQuizAnswer: { index: Schema.Number },
  UpdatedQuizExplanation: { value: Schema.String },
  SubmittedPoll: {},
  ClosedPollDialog: {},
  FailedPoll: { error: Schema.String },
} as const

/** Options a new poll may have, as Telegram's apps offer them. */
export const OPTIONS_MAX = 10
export const QUESTION_MAX = 255
export const OPTION_MAX = 100
export const EXPLANATION_MAX = 200

/** Names a message's poll in `PollState`. */
export const pollKey = (chatId: string, messageId: string): string =>
  `${chatId}/${messageId}`

/** The account voted (or a vote is on its way). */
export const voted = (poll: Poll): boolean =>
  poll.options.some(option => option.chosen || option.pending === true)

/** Options can be tapped: open, not voted, nothing stopping the account. */
export const canVote = (poll: Poll): boolean =>
  !poll.closed && !voted(poll) && (poll.restricted ?? '') === ''

/** Each option's share shows: once voted or closed, unless hidden. */
export const showsResults = (poll: Poll): boolean =>
  (poll.closed || poll.options.some(option => option.chosen)) &&
  poll.hiddenResults !== true

/** The line under the question, as Telegram's apps write it. */
export const pollKind = (poll: Poll): string =>
  poll.closed
    ? 'Final results'
    : poll.quiz
      ? poll.anonymous
        ? 'Anonymous quiz'
        : 'Quiz'
      : poll.anonymous
        ? 'Anonymous poll'
        : 'Public poll'

/** "3 votes", "1 answer", "No votes": everyone who voted. */
export const votersLabel = (poll: Poll): string => {
  const [one, many] = poll.quiz ? ['answer', 'answers'] : ['vote', 'votes']
  if (poll.total <= 0) {
    return `No ${many}`
  }
  return `${poll.total.toLocaleString('en')} ${poll.total === 1 ? one : many}`
}

/**
 * How an option shows once results do: its share, chosen by this account,
 * and for a quiz right or wrong. `right` is undefined while the quiz does
 * not say which options are right.
 */
export const optionResult = (
  poll: Poll,
  option: PollOption,
): { readonly chosen: boolean; readonly right: boolean | undefined } => ({
  chosen: option.chosen,
  right:
    !poll.quiz || poll.correct === undefined || poll.correct.length === 0
      ? undefined
      : poll.correct.includes(option.id),
})

/** The share's bar width, relative to the most voted option, as Telegram draws it. */
export const barWidth = (poll: Poll, option: PollOption): number => {
  const most = Math.max(0, ...poll.options.map(item => item.voters))
  return most <= 0 ? 0 : Math.round((option.voters / most) * 100)
}

/** A vote cast here, shown before Telegram answers: those options pending. */
export const withPending = (
  poll: Poll,
  optionIds: ReadonlyArray<number>,
): Poll => ({
  ...poll,
  options: poll.options.map(option =>
    optionIds.includes(option.id) ? { ...option, pending: true } : option,
  ),
})

/** The vote taken back, shown before Telegram answers. */
export const withoutVote = (poll: Poll): Poll => {
  const mine = poll.options.filter(option => option.chosen).length
  return {
    ...poll,
    total: mine > 0 ? Math.max(0, poll.total - 1) : poll.total,
    revocable: false,
    options: poll.options.map(option =>
      option.chosen
        ? {
            ...option,
            chosen: false,
            pending: false,
            voters: Math.max(0, option.voters - 1),
          }
        : { ...option, pending: false },
    ),
  }
}

/** A tick added or taken away in a multiple-answer poll. */
export const toggleTick = (
  ticked: ReadonlyArray<number>,
  optionId: number,
): Array<number> =>
  ticked.includes(optionId)
    ? ticked.filter(id => id !== optionId)
    : [...ticked, optionId]

/** An empty dialog for a chat. */
export const newDraft = (chatId: string): PollDraft => ({
  chatId,
  question: '',
  options: ['', ''],
  anonymous: true,
  multiple: false,
  quiz: false,
  correct: -1,
  explanation: '',
  busy: false,
  error: '',
})

/**
 * An option typed in: the list keeps one empty option at its end to type
 * the next into, as Telegram's dialog does, up to ten options.
 */
export const typedOption = (
  options: ReadonlyArray<string>,
  index: number,
  value: string,
): Array<string> => {
  const next = options.map((option, at) => (at === index ? value : option))
  const last = next.at(-1)
  return last !== undefined && last.trim() !== '' && next.length < OPTIONS_MAX
    ? [...next, '']
    : next
}

/** An option removed; two fields stay at least. */
export const removedOption = (
  draft: PollDraft,
  index: number,
): Pick<PollDraft, 'options' | 'correct'> => {
  const options = draft.options.filter((_, at) => at !== index)
  const correct =
    draft.correct === index
      ? -1
      : draft.correct > index
        ? draft.correct - 1
        : draft.correct
  return {
    options: options.length < 2 ? [...options, ''] : options,
    correct,
  }
}

/** A setting toggled: a quiz has one answer, so it turns Multiple off. */
export const toggledSetting = (
  draft: PollDraft,
  setting: PollSetting,
): PollDraft => {
  switch (setting) {
    case 'anonymous':
      return { ...draft, anonymous: !draft.anonymous }
    case 'multiple':
      return draft.quiz ? draft : { ...draft, multiple: !draft.multiple }
    case 'quiz':
      return {
        ...draft,
        quiz: !draft.quiz,
        multiple: false,
        correct: draft.quiz ? -1 : draft.correct,
      }
  }
}

/** What is wrong with the dialog, as Telegram would refuse it; '' when nothing. */
export const draftProblem = (draft: PollDraft): string => {
  const question = draft.question.trim()
  if (question === '') {
    return 'Enter a question'
  }
  if (question.length > QUESTION_MAX) {
    return `The question is longer than ${QUESTION_MAX} characters`
  }
  const options = draft.options.map(option => option.trim())
  const filled = options.filter(option => option !== '')
  if (filled.length < 2) {
    return 'Add at least two options'
  }
  if (filled.some(option => option.length > OPTION_MAX)) {
    return `An option is longer than ${OPTION_MAX} characters`
  }
  if (new Set(filled).size !== filled.length) {
    return 'Two options are the same'
  }
  if (draft.quiz && (options[draft.correct] ?? '') === '') {
    return 'Choose the correct answer'
  }
  if (draft.quiz && draft.explanation.trim().length > EXPLANATION_MAX) {
    return `The explanation is longer than ${EXPLANATION_MAX} characters`
  }
  return ''
}

/** The poll as crates/telegram's `NewPoll` takes it. */
export const newPollOf = (draft: PollDraft) => ({
  question: draft.question.trim(),
  options: draft.options.map(option => option.trim()),
  anonymous: draft.anonymous,
  multiple: draft.multiple && !draft.quiz,
  quiz: draft.quiz,
  ...(draft.quiz ? { correct: draft.correct } : {}),
  ...(draft.quiz && draft.explanation.trim() !== ''
    ? { explanation: draft.explanation.trim() }
    : {}),
})
