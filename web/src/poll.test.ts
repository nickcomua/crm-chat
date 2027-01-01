import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Locator, Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { type ChatLine, LiveEvent, type StoredFace } from './chatFace'
import { EmojiField } from './emojiField'
import { SwipeGestures } from './gestures'
import { App, Message, type Model, initialModel, lineIn } from './main'
import {
  type Poll,
  barWidth,
  canVote,
  draftProblem,
  durationLabel,
  newDraft,
  newPollOf,
  optionResult,
  pollKind,
  pollRules,
  removedOption,
  showsResults,
  toggledSetting,
  typedOption,
  votersLabel,
  withoutVote,
} from './poll'
import { SendPoll, StopPoll, Vote } from './pollView'
import { RecordButton } from './recordButton'
import { lineFrom } from './telegram'
import { WatchThread } from './threadWatch'

const quiet = Message.CompletedQuietly()

const poll = (extra: Partial<Poll> = {}): Poll => ({
  id: '77',
  question: 'Lunch?',
  options: [
    { id: 0, text: 'Pizza', voters: 0, percent: 0, chosen: false },
    { id: 1, text: 'Sushi', voters: 0, percent: 0, chosen: false },
  ],
  total: 0,
  anonymous: true,
  multiple: false,
  quiz: false,
  closed: false,
  ...extra,
})

const results: Poll = poll({
  total: 4,
  revocable: true,
  options: [
    { id: 0, text: 'Pizza', voters: 3, percent: 75, chosen: true },
    { id: 1, text: 'Sushi', voters: 1, percent: 25, chosen: false },
  ],
})

const quiz: Poll = poll({
  question: 'Closest planet?',
  quiz: true,
  anonymous: false,
  total: 2,
  correct: [0],
  explanation: 'Mercury orbits closest',
  options: [
    { id: 0, text: 'Mercury', voters: 1, percent: 50, chosen: false },
    { id: 1, text: 'Venus', voters: 1, percent: 50, chosen: true },
  ],
})

const line = (id: string, extra: Partial<ChatLine> = {}): ChatLine => ({
  id,
  text: 'Lunch?',
  mine: false,
  time: '12:00',
  date: 1_700_000_000,
  ...extra,
})

const face = (id: string, extra: Partial<StoredFace> = {}): StoredFace => ({
  id,
  time: '12:00',
  preview: 'hi',
  unread: 0,
  receipt: 'none',
  lines: [],
  ...extra,
})

const account = {
  id: 'a',
  title: 'Me',
  network: 'telegram',
  chats: [
    { id: 'a:1', title: 'Ann', kind: 'Dialog' },
    { id: 'a:2', title: 'Team', kind: 'Group' },
  ],
} satisfies typeof import('./telegram').Account.Type

/** The group Team open, with one poll in its thread. */
const withPoll = (shown: Poll): Model =>
  UiStruct.evolve(initialModel, {
    login: { _tag: 'Closed' },
    accounts: [account],
    selectedAccountId: 'a',
    connection: { a: 'Ready' },
    maybeOpenChatId: Option.some('a:2'),
    faces: [
      face('a:1'),
      face('a:2', {
        history: 'Loaded',
        lines: [line('1048576', { poll: shown })],
      }),
    ],
  })

const pendingArgs = (
  s: {
    readonly pending: ReadonlyArray<{
      readonly command: { readonly name: string; readonly args: unknown }
    }>
  },
  name: string,
) =>
  s.pending
    .filter(item => item.command.name === name)
    .map(item => Object(item.command.args))

const shownPoll = (model: Model) => lineIn(model, 'a:2', '1048576')?.poll

test("a poll says what it is and who voted, as Telegram's apps write it", () => {
  expect(pollKind(poll())).toBe('Anonymous poll')
  expect(pollKind(poll({ anonymous: false }))).toBe('Public poll')
  expect(pollKind(quiz)).toBe('Quiz')
  expect(pollKind(poll({ quiz: true }))).toBe('Anonymous quiz')
  expect(pollKind(poll({ closed: true }))).toBe('Final results')
  expect(votersLabel(poll())).toBe('No votes')
  expect(votersLabel(poll({ total: 1 }))).toBe('1 vote')
  expect(votersLabel(poll({ total: 1200 }))).toBe('1,200 votes')
  expect(votersLabel(quiz)).toBe('2 answers')
})

test('results show once voted or closed, unless hidden until it closes', () => {
  expect(showsResults(poll())).toBe(false)
  expect(canVote(poll())).toBe(true)
  expect(showsResults(results)).toBe(true)
  expect(canVote(results)).toBe(false)
  expect(showsResults(poll({ closed: true }))).toBe(true)
  expect(canVote(poll({ closed: true }))).toBe(false)
  expect(showsResults({ ...results, hiddenResults: true })).toBe(false)
  expect(canVote(poll({ restricted: 'You cannot vote in this poll' }))).toBe(
    false,
  )
  // The most voted option's bar is full.
  expect(barWidth(results, results.options[0]!)).toBe(100)
  expect(barWidth(results, results.options[1]!)).toBe(33)
})

test("a quiz marks the right answer and this account's wrong one", () => {
  expect(optionResult(quiz, quiz.options[0]!)).toEqual({
    chosen: false,
    right: true,
  })
  expect(optionResult(quiz, quiz.options[1]!)).toEqual({
    chosen: true,
    right: false,
  })
  expect(optionResult(results, results.options[0]!)).toEqual({
    chosen: true,
    right: undefined,
  })
})

test('a vote taken back leaves the counts without it', () => {
  const back = withoutVote(results)
  expect(back.total).toBe(3)
  expect(back.revocable).toBe(false)
  expect(back.options.map(option => [option.chosen, option.voters])).toEqual([
    [false, 2],
    [false, 1],
  ])
})

test('the new-poll dialog keeps an empty option to type into, up to ten', () => {
  expect(typedOption(['', ''], 1, 'b', 10)).toEqual(['', 'b', ''])
  const nine = Array.from({ length: 9 }, (_, at) => String(at))
  expect(typedOption([...nine, ''], 9, 'x', 10)).toHaveLength(10)
  const draft = { ...newDraft('a:2'), options: ['a', 'b', 'c'], correct: 2 }
  expect(removedOption(draft, 0)).toEqual({
    options: ['b', 'c'],
    photos: [],
    correct: 1,
  })
  expect(removedOption(draft, 2)).toEqual({
    options: ['a', 'b'],
    photos: [],
    correct: -1,
  })
  expect(removedOption({ ...draft, options: ['a', 'b'] }, 0).options).toEqual([
    'b',
    '',
  ])
  // A quiz has one answer: Multiple answers goes off and stays off.
  const multiple = toggledSetting(newDraft('a:2'), 'multiple')
  expect(multiple.multiple).toBe(true)
  const asQuiz = toggledSetting(multiple, 'quiz')
  expect([asQuiz.quiz, asQuiz.multiple]).toEqual([true, false])
  expect(toggledSetting(asQuiz, 'multiple').multiple).toBe(false)
})

test('the new-poll dialog says what Telegram would refuse', () => {
  const draft = newDraft('a:2')
  expect(draftProblem(draft)).toBe('Enter a question')
  expect(draftProblem({ ...draft, question: 'Q', options: ['a', ''] })).toBe(
    'Add at least two options',
  )
  expect(draftProblem({ ...draft, question: 'Q', options: ['a', 'a'] })).toBe(
    'Two options are the same',
  )
  const ready = { ...draft, question: 'Q', options: ['a', 'b', ''] }
  expect(draftProblem(ready)).toBe('')
  expect(draftProblem({ ...ready, quiz: true })).toBe(
    'Choose the correct answer',
  )
  expect(draftProblem({ ...ready, quiz: true, correct: 1 })).toBe('')
  expect(
    newPollOf({ ...ready, quiz: true, correct: 1, explanation: ' why ' }),
  ).toEqual({
    question: 'Q',
    options: ['a', 'b', ''],
    anonymous: true,
    multiple: false,
    quiz: true,
    duration: 0,
    correct: 1,
    explanation: 'why',
  })
})

test('an open poll names who adds to it, and is no quiz', () => {
  const open = toggledSetting(newDraft('a:2'), 'open')
  expect([open.open, open.anonymous]).toEqual([true, false])
  expect(toggledSetting(open, 'anonymous').open).toBe(false)
  const asQuiz = toggledSetting(open, 'quiz')
  expect(asQuiz.open).toBe(false)
  expect(toggledSetting(asQuiz, 'open').open).toBe(false)
  const picture = new File(['x'], 'b.jpg')
  expect(
    newPollOf({
      ...open,
      question: 'Q',
      options: ['a', 'b', ''],
      about: ' more ',
      photos: [null, picture],
    }),
  ).toMatchObject({
    open: true,
    about: 'more',
    optionPhotos: [null, picture, null],
  })
})

test('a poll keeps to what its network allows', () => {
  const ready = { question: 'Q', options: ['a', 'b'] }
  // WhatsApp and Discord show who voted; Discord's polls always end.
  const whatsapp = { ...newDraft('a:2', 'whatsapp'), ...ready }
  expect(newPollOf(whatsapp)).toMatchObject({ anonymous: false, duration: 0 })
  const discord = { ...newDraft('a:2', 'discord'), ...ready }
  expect(newPollOf(discord)).toMatchObject({
    anonymous: false,
    duration: 86_400,
  })
  const long = { options: ['a', 'b'.repeat(56)] }
  expect(draftProblem({ ...whatsapp, ...long })).toBe('')
  expect(draftProblem({ ...discord, ...long })).toBe(
    'An option is longer than 55 characters',
  )
  expect(pollRules('whatsapp').options).toBe(12)
  // A quiz on WhatsApp has no explanation; Discord has no quizzes.
  expect(pollRules('whatsapp').settings).toContain('quiz')
  expect(pollRules('whatsapp').explains).toBe(false)
  expect(pollRules('discord').settings).not.toContain('quiz')
  expect([0, 3600, 14_400, 86_400].map(durationLabel)).toEqual([
    'No end',
    '1 hour',
    '4 hours',
    '1 day',
  ])
})

test('a message from the client carries its poll into the thread line', () => {
  const shown = lineFrom({
    id: '1048576',
    text: 'Lunch?',
    outgoing: false,
    date: 1_700_000_000,
    poll: results,
  })
  expect(shown.poll).toEqual(results)
  expect(shown.text).toBe('Lunch?')
})

test('a tap on an option votes at once in a single-answer poll', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(withPoll(poll())).send(
      Message.ClickedPollOption({
        chatId: 'a:2',
        messageId: '1048576',
        optionId: 1,
      }),
    )
    expect(pendingArgs(s, 'Vote')).toEqual([
      { accountId: 'a', chatId: 'a:2', messageId: '1048576', optionIds: [1] },
    ])
    // On its way: no more taps until Telegram answers.
    expect(shownPoll(s.model)?.options[1]?.pending).toBe(true)
    expect(canVote(shownPoll(s.model)!)).toBe(false)
    s.resolve(
      Vote,
      Message.FailedVote({
        chatId: 'a:2',
        messageId: '1048576',
        error: 'Telegram refused it',
      }),
    )
    // Refused: the options can be tapped again.
    expect(canVote(shownPoll(s.model)!)).toBe(true)
    expect(s.model.error).toBe('Telegram refused it')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a multiple-answer poll ticks options and votes with Vote', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const target = { chatId: 'a:2', messageId: '1048576' }
    s.given(withPoll(poll({ multiple: true })))
      .send(Message.ClickedPollOption({ ...target, optionId: 0 }))
      .send(Message.ClickedPollOption({ ...target, optionId: 1 }))
      .send(Message.ClickedPollOption({ ...target, optionId: 0 }))
    expect(pendingArgs(s, 'Vote')).toEqual([])
    expect(s.model.polls.ticked['a:2/1048576']).toEqual([1])
    s.send(Message.ClickedPollVote(target))
    expect(pendingArgs(s, 'Vote')).toEqual([
      { accountId: 'a', ...target, optionIds: [1] },
    ])
    expect(s.model.polls.ticked['a:2/1048576']).toBeUndefined()
    s.resolve(Vote, quiet)
  }).pipe(Effect.scoped, Effect.runSync)
})

test("Retract vote takes the vote back, and Telegram's counts follow live", () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const target = { chatId: 'a:2', messageId: '1048576' }
    s.given(
      UiStruct.evolve(withPoll(results), {
        messageMenu: Option.some({
          ...target,
          x: 10,
          y: 10,
          actions: Option.none(),
        }),
      }),
    ).send(Message.ClickedRetractVote(target))
    expect(Option.isNone(s.model.messageMenu)).toBe(true)
    expect(pendingArgs(s, 'Vote')).toEqual([
      { accountId: 'a', ...target, optionIds: [] },
    ])
    expect(canVote(shownPoll(s.model)!)).toBe(true)
    s.resolve(Vote, quiet)
    // updateMessageContent: someone else voted.
    const counted = poll({
      total: 1,
      options: [
        { id: 0, text: 'Pizza', voters: 0, percent: 0, chosen: false },
        { id: 1, text: 'Sushi', voters: 1, percent: 100, chosen: false },
      ],
    })
    s.send(
      Message.ReceivedLive({
        accountId: 'a',
        events: [
          LiveEvent.Edited({ ...target, text: 'Lunch?', poll: counted }),
        ],
      }),
    )
    expect(shownPoll(s.model)).toEqual(counted)
    // The question did not change: the message is not marked edited.
    expect(lineIn(s.model, 'a:2', '1048576')?.edited).not.toBe(true)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('Stop poll asks first, then closes the poll', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const target = { chatId: 'a:2', messageId: '1048576' }
    s.given(withPoll(results))
      .send(Message.ClickedStopPoll(target))
      .send(Message.ClosedStopPoll())
    expect(pendingArgs(s, 'StopPoll')).toEqual([])
    s.send(Message.ClickedStopPoll(target)).send(Message.ConfirmedStopPoll())
    expect(pendingArgs(s, 'StopPoll')).toEqual([{ accountId: 'a', ...target }])
    expect(shownPoll(s.model)?.closed).toBe(true)
    expect(Option.isNone(s.model.polls.stopping)).toBe(true)
    s.resolve(StopPoll, quiet)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('Create poll sends the dialog as a poll, and a refusal brings it back', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(withPoll(poll()))
      .send(Message.ClickedHeaderMenu())
      .send(Message.ClickedCreatePoll())
    expect(s.model.headerMenuOpen).toBe(false)
    s.send(Message.SubmittedPoll())
    expect(Option.getOrUndefined(s.model.polls.draft)?.error).toBe(
      'Enter a question',
    )
    s.send(Message.UpdatedPollQuestion({ value: 'Where?' }))
      .send(Message.UpdatedPollOption({ index: 0, value: 'Here' }))
      .send(Message.UpdatedPollOption({ index: 1, value: 'There' }))
      .send(Message.ToggledPollSetting({ setting: 'anonymous' }))
    expect(Option.getOrUndefined(s.model.polls.draft)?.options).toEqual([
      'Here',
      'There',
      '',
    ])
    s.send(Message.SubmittedPoll())
    expect(pendingArgs(s, 'SendPoll')).toEqual([
      {
        accountId: 'a',
        chatId: 'a:2',
        question: 'Where?',
        options: ['Here', 'There', ''],
        anonymous: false,
        multiple: false,
        quiz: false,
        duration: 0,
      },
    ])
    s.resolve(SendPoll, Message.FailedPoll({ error: 'POLL_ANSWERS_INVALID' }))
    expect(Option.getOrUndefined(s.model.polls.draft)).toMatchObject({
      busy: false,
      error: 'POLL_ANSWERS_INVALID',
      question: 'Where?',
    })
    s.send(Message.SubmittedPoll()).resolve(
      SendPoll,
      Message.SentMessage({
        id: 'a:2',
        line: line('2097152', {
          mine: true,
          text: 'Where?',
          sending: true,
          poll: poll({ question: 'Where?', anonymous: false }),
        }),
      }),
    )
    expect(lineIn(s.model, 'a:2', '2097152')?.poll?.question).toBe('Where?')
  }).pipe(Effect.scoped, Effect.runSync)
})

const sceneWith = (shown: Poll, mine = false, sending = false) =>
  UiStruct.evolve(withPoll(shown), {
    faces: [
      face('a:1'),
      face('a:2', {
        history: 'Loaded',
        lines: [
          line('1048576', {
            poll: shown,
            mine,
            ...(sending ? { sending } : {}),
          }),
        ],
      }),
    ],
  })

const inPoll = (locator: Locator.Locator) =>
  Locator.inside(HtmlLocator.role('group', { name: 'Poll: Lunch?' }), locator)

test('an open poll shows its options to tap; a tap votes', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(sceneWith(poll()))
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(HtmlLocator.role('group', { name: 'Poll: Lunch?' }))
      .toHaveText(/Anonymous poll/)
      .expect(HtmlLocator.role('group', { name: 'Poll: Lunch?' }))
      .toHaveText(/No votes/)
      .expect(inPoll(HtmlLocator.role('radio', { name: 'Sushi' })))
      .toExist()
      .click(inPoll(HtmlLocator.role('radio', { name: 'Sushi' })))
    expect(pendingArgs(s, 'Vote')).toEqual([
      { accountId: 'a', chatId: 'a:2', messageId: '1048576', optionIds: [1] },
    ])
    s.resolve(Vote, quiet)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a poll on its way says that it takes no votes yet', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(sceneWith(poll({ multiple: true }), true, true))
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(HtmlLocator.role('group', { name: 'Poll: Lunch?' }))
      .toHaveText(/You can vote once it is sent/)
      .expect(inPoll(HtmlLocator.role('listitem', { name: 'Sushi' })))
      .toExist()
      .expect(inPoll(HtmlLocator.role('checkbox')))
      .toBeAbsent()
      .expect(inPoll(HtmlLocator.role('button', { name: 'Vote' })))
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a voted poll shows each share and the vote; a quiz its right answer', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(sceneWith(results))
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(
        inPoll(HtmlLocator.role('listitem', { name: 'Pizza: 75%, your vote' })),
      )
      .toExist()
      .expect(inPoll(HtmlLocator.role('listitem', { name: 'Sushi: 25%' })))
      .toExist()
      .expect(HtmlLocator.role('group', { name: 'Poll: Lunch?' }))
      .toHaveText(/4 votes/)
      .expect(inPoll(HtmlLocator.role('radio')))
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(sceneWith({ ...quiz, question: 'Lunch?' }))
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(HtmlLocator.role('group', { name: 'Poll: Lunch?' }))
      .toHaveText(/Quiz/)
      .expect(
        inPoll(
          HtmlLocator.role('listitem', {
            name: 'Mercury: 50%, correct answer',
          }),
        ),
      )
      .toExist()
      .expect(
        inPoll(
          HtmlLocator.role('listitem', {
            name: 'Venus: 50%, your vote, wrong answer',
          }),
        ),
      )
      .toExist()
      .expect(inPoll(HtmlLocator.role('note', { name: 'Explanation' })))
      .toHaveText(/Mercury orbits closest/)
      .expect(HtmlLocator.role('group', { name: 'Poll: Lunch?' }))
      .toHaveText(/2 answers/)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a closed poll says Final results; its menu offers no Edit', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(sceneWith(results, true), {
        messageMenu: Option.some({
          chatId: 'a:2',
          messageId: '1048576',
          x: 10,
          y: 10,
          actions: Option.none(),
        }),
      }),
    )
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(HtmlLocator.role('menuitem', { name: 'Retract vote' }))
      .toExist()
      .expect(HtmlLocator.role('menuitem', { name: 'Stop poll' }))
      .toExist()
      .expect(HtmlLocator.role('menuitem', { name: 'Edit' }))
      .toBeAbsent()
      .click(HtmlLocator.role('menuitem', { name: 'Stop poll' }))
      .expect(HtmlLocator.role('dialog', { name: 'Stop poll' }))
      .toExist()
      .click(HtmlLocator.role('button', { name: 'Stop' }))
      .expect(HtmlLocator.role('group', { name: 'Poll: Lunch?' }))
      .toHaveText(/Final results/)
    s.resolve(StopPoll, quiet)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the chat menu has Create poll in a group, not in a private chat', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(sceneWith(poll()))
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .click(HtmlLocator.role('button', { name: 'Chat menu' }))
      .click(Locator.text('Create poll'))
      .expect(HtmlLocator.role('dialog', { name: 'New poll' }))
      .toExist()
      .fire(HtmlLocator.role('textbox', { name: 'Question' }), 'input', {
        value: 'Where?',
      })
      .fire(HtmlLocator.role('textbox', { name: 'Option 1' }), 'input', {
        value: 'Here',
      })
      .fire(HtmlLocator.role('textbox', { name: 'Option 2' }), 'input', {
        value: 'There',
      })
      .expect(HtmlLocator.role('textbox', { name: 'Option 3' }))
      .toExist()
      .click(HtmlLocator.role('switch', { name: 'Quiz mode' }))
      .expect(HtmlLocator.role('dialog', { name: 'New quiz' }))
      .toExist()
      .click(HtmlLocator.role('button', { name: 'Create' }))
      .expect(HtmlLocator.role('alert'))
      .toHaveText(/Choose the correct answer/)
      .click(HtmlLocator.role('radio', { name: 'Correct answer: option 2' }))
      .click(HtmlLocator.role('button', { name: 'Create' }))
      .expect(HtmlLocator.role('dialog', { name: 'New quiz' }))
      .toBeAbsent()
    expect(pendingArgs(s, 'SendPoll')).toMatchObject([
      { question: 'Where?', quiz: true, correct: 1 },
    ])
    s.resolve(SendPoll, Message.FailedPoll({ error: 'offline' }))
  }).pipe(Effect.scoped, Effect.runSync)
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(sceneWith(poll()), {
        maybeOpenChatId: Option.some('a:1'),
      }),
    )
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .click(HtmlLocator.role('button', { name: 'Chat menu' }))
      .expect(Locator.text('Create poll'))
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})
