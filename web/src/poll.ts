/**
 * Polls and quizzes (crates/telegram's `polls.rs`): the poll a message
 * carries, the page's own state for polls (options ticked before Vote, the
 * new-poll dialog), its messages, and what a poll shows when. Schemas and
 * pure functions only: `chatFace.ts` and `message.ts` import this module,
 * so it imports neither. The views and Commands are in `pollView.ts`.
 */
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'

import { Media, Sender } from './chatFace'
import { Network } from './networks'
import { t, tCount } from './words'

// `chatFace.ts` imports this module while it still makes these.
const media = Schema.suspend((): typeof Media => Media)
const sender = Schema.suspend((): typeof Sender => Sender)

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
  media: Schema.optional(media),
  // Who added it after the poll was made.
  by: Schema.optional(sender),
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
  // More about it, and its picture or video.
  about: Schema.optional(Schema.String),
  media: Schema.optional(media),
  // This account may add an option.
  canAdd: Schema.optional(Schema.Boolean),
})
export type Poll = typeof Poll.Type

/** The new-poll dialog, as Telegram's "New poll" asks. */
export const PollDraft = Schema.Struct({
  chatId: Schema.String,
  // The chat's network: what it allows is in `POLL_RULES`.
  network: Network,
  question: Schema.String,
  options: Schema.Array(Schema.String),
  anonymous: Schema.Boolean,
  multiple: Schema.Boolean,
  quiz: Schema.Boolean,
  // Seconds until it closes by itself; 0 for no end.
  duration: Schema.Number,
  // A quiz's right option: its place in `options`, -1 for none yet.
  correct: Schema.Number,
  explanation: Schema.String,
  // Others may add options of their own.
  open: Schema.Boolean,
  about: Schema.String,
  // A picture for the poll, and one for each of `options`.
  photo: Schema.optional(Schema.instanceOf(File)),
  photos: Schema.Array(Schema.NullOr(Schema.instanceOf(File))),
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
  // An option of the account's own, being written.
  adding: Schema.Option(
    Schema.Struct({
      chatId: Schema.String,
      messageId: Schema.String,
      text: Schema.String,
    }),
  ),
})
export type PollState = typeof PollState.Type

export const initialPolls: PollState = {
  ticked: {},
  draft: Option.none(),
  stopping: Option.none(),
  adding: Option.none(),
}

/** The poll settings the dialog toggles. */
export const PollSetting = Schema.Literals([
  'anonymous',
  'multiple',
  'quiz',
  'open',
])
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
  ChosePollDuration: { seconds: Schema.Number },
  ChoseQuizAnswer: { index: Schema.Number },
  UpdatedQuizExplanation: { value: Schema.String },
  UpdatedPollAbout: { value: Schema.String },
  // A picture for the poll (-1) or an option; no file takes it away.
  ChosePollPhoto: {
    index: Schema.Number,
    files: Schema.Array(Schema.instanceOf(File)),
  },
  // A picture of a poll in the thread, for the viewer.
  ClickedPollPicture: { ...Target, index: Schema.Number },
  // An option of one's own in somebody's poll.
  ClickedAddOption: Target,
  UpdatedNewOption: { value: Schema.String },
  SubmittedNewOption: {},
  ClosedNewOption: {},
  SubmittedPoll: {},
  ClosedPollDialog: {},
  FailedPoll: { error: Schema.String },
} as const

const HOUR = 3600
const DAY = 24 * HOUR

/** What a network's own apps let a new poll have. */
type PollRules = {
  /** The most options, and the longest question and option. */
  readonly options: number
  readonly question: number
  readonly option: number
  /** The settings that can be changed; the others are off. */
  readonly settings: ReadonlyArray<PollSetting>
  /** How long it may run, in seconds (0: no end); the first is the default. */
  readonly durations: ReadonlyArray<number>
  /** The chats that take one. */
  readonly kinds: ReadonlyArray<string>
  /** Its author can close it. */
  readonly closes: boolean
  /** A quiz carries a word on its answer. */
  readonly explains: boolean
}

const telegramRules: PollRules = {
  options: 10,
  question: 255,
  option: 100,
  settings: ['anonymous', 'multiple', 'open', 'quiz'],
  durations: [0, HOUR, DAY, 3 * DAY, 7 * DAY],
  // Telegram refuses polls in other private chats.
  kinds: ['Group', 'Saved'],
  closes: true,
  explains: true,
}

/**
 * Each network's polls (crates/<network>'s `polls.rs` checks the same). A
 * network without the 'polls' feature (networks.ts) is not asked.
 */
const POLL_RULES: Partial<Record<Network, PollRules>> = {
  telegram: telegramRules,
  // Everyone sees who voted, and a poll stays open.
  whatsapp: {
    options: 12,
    question: 255,
    option: 100,
    settings: ['multiple', 'quiz'],
    durations: [0],
    kinds: ['Dialog', 'Group', 'Saved'],
    closes: false,
    explains: false,
  },
  // Everyone sees who voted, and every poll ends.
  discord: {
    options: 10,
    question: 300,
    option: 55,
    settings: ['multiple'],
    durations: [DAY, HOUR, 4 * HOUR, 8 * HOUR, 3 * DAY, 7 * DAY, 14 * DAY],
    kinds: ['Dialog', 'Group'],
    closes: true,
    explains: false,
  },
}

export const pollRules = (network: Network): PollRules =>
  POLL_RULES[network] ?? telegramRules

export const EXPLANATION_MAX = 200

/** "No end", "4 hours", "1 day". */
export const durationLabel = (seconds: number): string => {
  if (seconds <= 0) {
    return t('No end')
  }
  return seconds % DAY === 0
    ? tCount(seconds / DAY, '{count} day', '{count} days')
    : tCount(seconds / HOUR, '{count} hour', '{count} hours')
}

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
    ? t('Final results')
    : poll.quiz
      ? poll.anonymous
        ? t('Anonymous quiz')
        : t('Quiz')
      : poll.anonymous
        ? t('Anonymous poll')
        : t('Public poll')

/** "3 votes", "1 answer", "No votes": everyone who voted. */
export const votersLabel = (poll: Poll): string => {
  if (poll.total <= 0) {
    return poll.quiz ? t('No answers') : t('No votes')
  }
  return poll.quiz
    ? tCount(poll.total, '{count} answer', '{count} answers')
    : tCount(poll.total, '{count} vote', '{count} votes')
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
export const newDraft = (
  chatId: string,
  network: Network = 'telegram',
): PollDraft => ({
  chatId,
  network,
  question: '',
  options: ['', ''],
  anonymous: pollRules(network).settings.includes('anonymous'),
  multiple: false,
  quiz: false,
  duration: pollRules(network).durations[0] ?? 0,
  correct: -1,
  explanation: '',
  open: false,
  about: '',
  photos: [],
  busy: false,
  error: '',
})

/**
 * An option typed in: the list keeps one empty option at its end to type
 * the next into, as Telegram's dialog does, up to the most it may have.
 */
export const typedOption = (
  options: ReadonlyArray<string>,
  index: number,
  value: string,
  most: number,
): Array<string> => {
  const next = options.map((option, at) => (at === index ? value : option))
  const last = next.at(-1)
  return last !== undefined && last.trim() !== '' && next.length < most
    ? [...next, '']
    : next
}

/** An option removed; two fields stay at least. */
export const removedOption = (
  draft: PollDraft,
  index: number,
): Pick<PollDraft, 'options' | 'correct' | 'photos'> => {
  const options = draft.options.filter((_, at) => at !== index)
  const correct =
    draft.correct === index
      ? -1
      : draft.correct > index
        ? draft.correct - 1
        : draft.correct
  return {
    options: options.length < 2 ? [...options, ''] : options,
    photos: draft.photos.filter((_, at) => at !== index),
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
      // Who added an option shows, so an open poll is not anonymous.
      return { ...draft, anonymous: !draft.anonymous, open: false }
    case 'open':
      return draft.quiz
        ? draft
        : { ...draft, open: !draft.open, anonymous: false }
    case 'multiple':
      return draft.quiz ? draft : { ...draft, multiple: !draft.multiple }
    case 'quiz':
      return {
        ...draft,
        quiz: !draft.quiz,
        multiple: false,
        open: false,
        correct: draft.quiz ? -1 : draft.correct,
      }
  }
}

/** What is wrong with the dialog, as its network would refuse it; '' when nothing. */
export const draftProblem = (draft: PollDraft): string => {
  const rules = pollRules(draft.network)
  const question = draft.question.trim()
  if (question === '') {
    return t('Enter a question')
  }
  if (question.length > rules.question) {
    return t('The question is longer than {count} characters', {
      count: rules.question,
    })
  }
  const options = draft.options.map(option => option.trim())
  const filled = options.filter(option => option !== '')
  if (filled.length < 2) {
    return t('Add at least two options')
  }
  if (filled.some(option => option.length > rules.option)) {
    return t('An option is longer than {count} characters', {
      count: rules.option,
    })
  }
  if (new Set(filled).size !== filled.length) {
    return t('Two options are the same')
  }
  if (draft.quiz && (options[draft.correct] ?? '') === '') {
    return t('Choose the correct answer')
  }
  if (draft.quiz && draft.explanation.trim().length > EXPLANATION_MAX) {
    return t('The explanation is longer than {count} characters', {
      count: EXPLANATION_MAX,
    })
  }
  return ''
}

/** The poll as crates/core's `NewPoll` takes it. */
export const newPollOf = (draft: PollDraft) => ({
  question: draft.question.trim(),
  options: draft.options.map(option => option.trim()),
  anonymous: draft.anonymous,
  multiple: draft.multiple && !draft.quiz,
  quiz: draft.quiz,
  duration: draft.duration,
  ...(draft.open && !draft.quiz ? { open: true } : {}),
  ...(draft.about.trim() === '' ? {} : { about: draft.about.trim() }),
  ...(draft.photo === undefined ? {} : { photo: draft.photo }),
  ...(draft.photos.some(photo => photo !== null)
    ? { optionPhotos: draft.options.map((_, at) => draft.photos[at] ?? null) }
    : {}),
  ...(draft.quiz ? { correct: draft.correct } : {}),
  ...(draft.quiz && draft.explanation.trim() !== ''
    ? { explanation: draft.explanation.trim() }
    : {}),
})

/** A poll's pictures: its own, then its options', in their order. */
export const pollMedia = (poll: Poll): ReadonlyArray<Media> => [
  ...(poll.media === undefined ? [] : [poll.media]),
  ...poll.options.flatMap(option =>
    option.media === undefined ? [] : [option.media],
  ),
]
