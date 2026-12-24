// main.ts first: the page's modules import each other.
import './main'
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import type { Article } from './articleSchema'
import { LoadArticle, titleOf } from './articleView'
import { LoadBots } from './botCalls'
import { PressBotButton, RunBotCommand, commandIn } from './bots'
import { MarkTask } from './cardsView'
import type { ChatLine, StoredFace } from './chatFace'
import { SetMessagePinned } from './commands'
import { EmojiField } from './emojiField'
import type { Extras, ExtrasState } from './extrasSchema'
import { FindDay, FindMessages, dayStart, queryOf } from './finder'
import type { FinderAsk } from './finderSchema'
import { SwipeGestures } from './gestures'
import { LoadLinkCard, firstLink } from './linkCard'
import { App, Message, type Model, initialModel } from './main'
import { LoadPins, PinWithNotice, UnpinAll } from './pins'
import { RecordButton } from './recordButton'
import { ReplaceMedia } from './replaceMedia'
import { LoadRoster } from './roster'
import { sendOptionsArg } from './sendOptions'
import { WatchThread } from './threadWatch'

const line = (id: string, text: string, extras?: Extras): ChatLine => ({
  id,
  text,
  mine: false,
  time: '12:00',
  date: 1_700_000_000,
  ...(extras === undefined ? {} : { extras }),
})

const face = (id: string, lines: ReadonlyArray<ChatLine>): StoredFace => ({
  id,
  time: '12:00',
  preview: 'hi',
  unread: 0,
  receipt: 'none',
  history: 'Loaded',
  lines,
})

/** Ann's chat open, with these lines. */
const open = (lines: ReadonlyArray<ChatLine>): Model =>
  UiStruct.evolve(initialModel, {
    login: { _tag: 'Closed' },
    accounts: [
      {
        id: 'a',
        title: 'Me',
        network: 'telegram',
        chats: [{ id: 'a:1', title: 'Ann', kind: 'Dialog' }],
      },
    ],
    selectedAccountId: 'a',
    connection: { a: 'Ready' },
    maybeOpenChatId: Option.some('a:1'),
    faces: [face('a:1', lines)],
  })

const article: Article = {
  url: 'https://example.org/post',
  blocks: [
    { _tag: 'Heading', level: 1, text: { text: 'A long post' } },
    { _tag: 'Paragraph', text: { text: 'It begins here' } },
    {
      _tag: 'Details',
      title: { text: 'More' },
      open: false,
      blocks: [{ _tag: 'Paragraph', text: { text: 'Folded words' } }],
    },
  ],
}

test('the first link of a text is what its card is of', () => {
  expect(firstLink('see https://a.example/b, and c.com')).toBe(
    'https://a.example/b',
  )
  expect(firstLink('no link, me@example.org')).toBeUndefined()
  expect(sendOptionsArg({ link: { off: true }, effect: '5' })).toEqual({
    silent: false,
    link: { off: true },
    effect: '5',
  })
})

test('a card is offered in another size only where it has one', () => {
  const offers = (resizable: boolean) =>
    Effect.gen(function* () {
      const text = 'see https://a.example'
      const s = yield* HtmlScene.make(App, {})
      s.given(
        UiStruct.evolve(open([]), {
          draft: text,
          linkCard: state => ({
            ...state,
            key: 'a:1\u0000https://a.example',
            card: Option.some({
              url: 'https://a.example',
              title: 'A page',
              resizable,
            }),
          }),
        }),
      )
        .expectMount(SwipeGestures({ back: true, reply: true }))
        .expectMount(EmojiField({ text }))
        .expect(HtmlLocator.role('button', { name: 'Larger' }))
        .toHaveCount(resizable ? 1 : 0)
    }).pipe(Effect.scoped, Effect.runSync)
  offers(true)
  offers(false)
})

test('a link asks for its card, and an answer to an earlier choice is dropped', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const key = 'a:1\u0000https://a.example'
    const card = { url: 'https://a.example', title: 'A page' }
    s.given(open([]))
      .send(Message.UpdatedDraft({ value: 'see https://a.example' }))
      .send(Message.PausedAtLink({ key }))
      .resolve(LoadLinkCard, Message.LoadedLinkCard({ key, choice: {}, card }))
    expect(Option.getOrUndefined(s.model.linkCard.card)?.title).toBe('A page')
    const choice = { above: true }
    s.send(Message.ChoseLinkCard({ choice }))
      .keepPending(LoadLinkCard)
      .send(Message.LoadedLinkCard({ key, choice: {} }))
      .resolve(LoadLinkCard, Message.LoadedLinkCard({ key, choice, card }))
    expect(Option.isSome(s.model.linkCard.card)).toBe(true)
    // Another chat's or an edited text's link starts over.
    s.send(Message.PausedAtLink({ key: 'a:1\u0000https://b.example' }))
    expect(s.model.linkCard.key).toBe(key)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the pinned bar steps back through all of them, and unpins all', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const lines = [line('3', 'three'), line('2', 'two'), line('1', 'one')]
    s.given(
      UiStruct.evolve(open([...lines].reverse()), {
        pinnedBar: { 'a:1': lines[0]! },
      }),
    ).send(Message.LoadedPins({ chatId: 'a:1', lines }))
    expect(s.model.pins.at).toBe(0)
    s.send(Message.ClickedPinnedBar({ chatId: 'a:1', messageId: '3' }))
    expect(s.model.pins.at).toBe(1)
    s.send(Message.ClickedPinnedBar({ chatId: 'a:1', messageId: '2' }))
    s.send(Message.ClickedPinnedBar({ chatId: 'a:1', messageId: '1' }))
    // Past the oldest it is the newest again.
    expect(s.model.pins.at).toBe(0)
    s.send(Message.ClickedPinnedList({ chatId: 'a:1' }))
      .send(Message.ClickedUnpinAll())
      .send(Message.ConfirmedUnpinAll())
      .resolve(UnpinAll, Message.UnpinnedAll({ chatId: 'a:1' }))
    expect(s.model.pinnedBar['a:1']).toBeUndefined()
    expect(s.model.pins.lines).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('pinning asks whether to tell everyone', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(open([line('1', 'one')]))
      .send(Message.AskedPin({ chatId: 'a:1', messageId: '1' }))
      .send(Message.ToggledPinNotice())
      .send(Message.ConfirmedPin())
      .resolve(PinWithNotice, Message.ChangedPin({ chatId: 'a:1' }))
      // What is pinned now is asked for: nothing else says so here.
      .resolve(
        LoadPins,
        Message.LoadedPins({
          chatId: 'a:1',
          lines: [line('2', 'later'), line('1', 'first')],
        }),
      )
    expect(s.model.pins.lines.map(({ id }) => id)).toEqual(['2', '1'])
    expect(s.model.pinnedBar['a:1']?.id).toBe('2')
    // The newest unpinned from here: the one left is in the bar.
    s.send(
      Message.ClickedPinMessage({
        chatId: 'a:1',
        messageId: '2',
        pinned: false,
      }),
    )
      .resolve(SetMessagePinned, Message.ChangedPin({ chatId: 'a:1' }))
      .resolve(
        LoadPins,
        Message.LoadedPins({ chatId: 'a:1', lines: [line('1', 'first')] }),
      )
    expect(s.model.pinnedBar['a:1']?.id).toBe('1')
    // A page of pins of a chat left since changes nothing.
    s.send(Message.LoadedPins({ chatId: 'a:9', lines: [line('8', 'x')] }))
    expect(s.model.pins.chatId).toBe('a:1')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('who read a message is asked for, with why not where it is not told', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const of = { chatId: 'a:1', messageId: '1', title: 'Read by' }
    s.given(open([line('1', 'one')]))
      .send(Message.ClickedRoster({ of }))
      .resolve(
        LoadRoster,
        Message.LoadedRoster({ of, people: [], note: 'They hide it' }),
      )
    expect(Option.getOrUndefined(s.model.roster)).toMatchObject({
      status: 'Loaded',
      note: 'They hide it',
    })
  }).pipe(Effect.scoped, Effect.runSync)
})

const ask: FinderAsk = {
  accountId: 'a',
  chatId: 'a:1',
  scope: 'chat',
  text: ' tea ',
  kind: 'files',
  after: '2026-12-01',
  before: '2026-12-01',
}

test('a search asks for whole days, and for all chats without one', () => {
  const start = dayStart('2026-12-01') ?? 0
  expect(queryOf(ask)).toEqual({
    chatId: 'a:1',
    text: 'tea',
    kind: 'files',
    after: start,
    before: dayStart('2026-12-02'),
    public: false,
  })
  expect(queryOf({ ...ask, scope: 'all', kind: '' }, '9')).toMatchObject({
    chatId: '',
    from: '9',
  })
  expect(dayStart('soon')).toBeUndefined()
})

test('results come page after page, and those of a changed search do not', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const found = (id: string) => [{ chatId: 'a:1', line: line(id, 'tea') }]
    s.given(open([]))
      .send(Message.ClickedFinder({ chatId: 'a:1' }))
      .send(Message.ChangedFinder({ ask }))
    // Words wait for Enter.
    s.send(Message.SubmittedFinder()).resolve(
      FindMessages,
      Message.LoadedFinder({
        ask,
        results: found('2'),
        faces: [],
        next: 'more',
        note: '',
      }),
    )
    s.send(Message.ClickedMoreFinder()).resolve(
      FindMessages,
      Message.LoadedFinder({
        ask,
        from: 'more',
        results: found('1'),
        faces: [],
        note: '',
      }),
    )
    const finder = Option.getOrThrow(s.model.finder)
    expect(finder.results.map(item => item.line.id)).toEqual(['2', '1'])
    expect(finder.next).toBeUndefined()
    s.send(
      Message.LoadedFinder({
        ask: { ...ask, text: 'coffee' },
        results: found('7'),
        faces: [],
        note: '',
      }),
    )
    expect(Option.getOrThrow(s.model.finder).results).toHaveLength(2)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('from the chat list, the words typed are looked for in every chat at once', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given({ ...open([]), query: 'tea' })
      .send(Message.ClickedFinder({ chatId: '', accountId: 'a' }))
      .resolve(
        FindMessages,
        Message.LoadedFinder({
          ask: {
            accountId: 'a',
            chatId: '',
            scope: 'all',
            text: 'tea',
            kind: '',
            after: '',
            before: '',
          },
          results: [{ chatId: 'a:1', line: line('2', 'tea') }],
          faces: [],
          note: '',
        }),
      )
    const finder = Option.getOrThrow(s.model.finder)
    expect(finder.ask.scope).toBe('all')
    expect(finder.results.map(item => item.line.id)).toEqual(['2'])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the calendar goes to a day, and says when there is nothing', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(open([line('1', 'one')]))
      .send(Message.ChoseDay({ chatId: 'a:1', value: '2026-12-01' }))
      .resolve(FindDay, Message.FoundDay({ chatId: 'a:1', messageId: '1' }))
    expect(Option.getOrUndefined(s.model.jump)?.messageId).toBe('1')
    s.send(Message.FoundDay({ chatId: 'a:1' }))
    expect(s.model.notice).toBe('There are no messages here')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a button that pays says so, one that opens a page asks first', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const at = { chatId: 'a:1', messageId: '1' }
    s.given(open([line('1', 'one')])).send(
      Message.ClickedBotButton({
        ...at,
        button: { id: '0.0', text: 'Buy', does: { _tag: 'Pay' } },
      }),
    )
    expect(s.model.notice).not.toBe('')
    s.send(
      Message.ClickedBotButton({
        ...at,
        button: {
          id: '0.1',
          text: 'Play',
          does: { _tag: 'App', url: 'https://app.example' },
        },
      }),
    )
    expect(Option.getOrUndefined(s.model.extras.leaving)).toEqual({
      url: 'https://app.example',
      app: true,
    })
    s.send(Message.ClosedLeaving())
      .send(
        Message.ClickedBotButton({
          ...at,
          button: { id: '0.2', text: 'Yes', does: { _tag: 'Answer' } },
        }),
      )
      .resolve(
        PressBotButton,
        Message.AnsweredBotButton({
          ...at,
          button: '0.2',
          answer: { text: 'Done', alert: true, url: '' },
        }),
      )
    expect(s.model.extras.alert).toBe('Done')
    expect(s.model.extras.pressed).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a refused tick goes back', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const at = { chatId: 'a:1', messageId: '1', task: 1 }
    s.given(
      open([
        line('1', '', {
          checklist: {
            title: 'List',
            tasks: [{ id: 1, text: 'Milk', done: false }],
            canMark: true,
            canAdd: false,
          },
        }),
      ]),
    )
      .send(Message.ClickedTask({ ...at, done: true }))
      .resolve(MarkTask, Message.SettledTask({ ...at, error: 'Not allowed' }))
    expect(s.model.extras.marking).toEqual([])
    expect(s.model.notice + s.model.error).toContain('Not allowed')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a page is read in the app, its parts unfold', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    const reader = HtmlLocator.role('dialog', { name: 'Article' })

    expect(titleOf(article)).toBe('A long post')
    s.given(
      UiStruct.evolve(open([]), {
        maybeOpenChatId: Option.none(),
        extras: extras => ({
          ...extras,
          reading: Option.some({
            accountId: 'a',
            url: 'https://example.org/post',
            status: 'Loaded' as const,
            article,
            toggled: [],
          }),
        }),
      }),
    )
      .expect(reader)
      .toHaveText(/It begins here/)
      .click(HtmlLocator.role('button', { name: /More/ }))
      .expect(reader)
      .toHaveText(/Folded words/)
      .click(HtmlLocator.role('button', { name: 'Close article' }))
      .expect(reader)
      .toBeAbsent()
    expect(LoadArticle).toBeDefined()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a message whose picture is being replaced shows it is on its way', () => {
  const id = '1048576'
  const at = { chatId: 'a:1', messageId: id }
  const mine = { ...line(id, 'A picture'), mine: true }
  const marks = (model: Model) =>
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(App, {})
      s.given(model)
        .expectMount(SwipeGestures({ back: true, reply: true }))
        .expectMount(WatchThread({ first: '1048576' }))
        .expectMount(EmojiField({ text: '' }))
        .expectMount(RecordButton({}))
        .expect(HtmlLocator.role('img', { name: 'Sending' }))
        .toHaveCount(model.replacing.length)
    }).pipe(Effect.scoped, Effect.runSync)
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(open([mine])).send(
      Message.ChoseReplacement({
        ...at,
        files: [new File(['x'], 'b.png', { type: 'image/png' })],
      }),
    )
    expect(s.model.replacing).toEqual([`a:1/${id}`])
    marks(s.model)
    s.resolve(
      ReplaceMedia,
      Message.FailedReplaceMedia({ ...at, error: 'Not allowed' }),
    )
    expect(s.model.replacing).toEqual([])
    expect(s.model.notice).toBe('Not allowed')
    marks(s.model)
  }).pipe(Effect.scoped, Effect.runSync)
})

const server = (menus: ExtrasState['menus'] = {}): Model =>
  UiStruct.evolve(open([line('1', 'hi')]), {
    accounts: accounts =>
      accounts.map(account => ({ ...account, network: 'discord' as const })),
    extras: state => ({ ...state, menus }),
  })

const ban = {
  command: '/ban',
  about: 'Sends someone away',
  options: [
    { name: 'user', about: 'Who', required: true },
    { name: 'reason', about: 'Why', required: false },
  ],
}

test('a command begun asks which there are, and one picked is filled in', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(server())
    s.send(Message.UpdatedDraft({ value: '/' })).resolve(
      LoadBots,
      Message.LoadedBots({
        chatId: 'a:1',
        menu: { commands: [ban], about: '', start: false },
      }),
    )
    s.send(Message.ClickedCommand({ command: '/ban' }))
    expect(s.model.draft).toBe('/ban user:')
    s.send(Message.UpdatedDraft({ value: '/ban user:@ann' }))
    s.send(Message.ClickedCommandOption({ name: 'reason' }))
    expect(s.model.draft).toBe('/ban user:@ann reason:')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a command is run, not sent, and a refused one is back in the field', () => {
  Effect.gen(function* () {
    const menu = { commands: [ban], about: '', start: false }
    const s = yield* Story.make(App, {})
    s.given({ ...server({ 'a:1': menu }), draft: '/ban' })
    s.send(Message.SubmittedDraft({ value: '/ban' }))
    expect(s.model.draft).toBe('')
    s.resolve(
      RunBotCommand,
      Message.FailedSend({
        id: 'a:1',
        text: '/ban',
        error: '/ban also needs user',
      }),
    )
    expect(s.model.draft).toBe('/ban')
    expect(s.model.error).toBe('/ban also needs user')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the longest command that fits is meant', () => {
  const menu = {
    commands: [
      { command: '/set', about: '' },
      { command: '/set word', about: '' },
    ],
    about: '',
    start: false,
  }
  expect(commandIn(menu, '/set word hello')?.command).toBe('/set word')
  expect(commandIn(menu, '/set wording')?.command).toBe('/set')
  expect(commandIn(menu, '/settings')).toBeUndefined()
})
