import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Redacted from 'effect/Redacted'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { LoadBots } from './botCalls'
import { LiveEvent, Presence } from './chatFace'
import { DeleteChosen, TakeNotifiedChat } from './commands'
import { Login } from './login'
import {
  App,
  BeginLogin,
  Disconnect,
  KeepSecret,
  LoadFile,
  LoadHistory,
  LoadPresence,
  MarkRead,
  Message,
  type Model,
  OpenSecret,
  Refresh,
  ResendMessage,
  Restore,
  SaveDraft,
  SendMedia,
  SendMessage,
  SubmitAnswer,
  initialModel,
} from './main'
import { LookAtOutgoing } from './outgoing'
import { LoadSpeech } from './speechUpdates'
import { settleStartLoads } from './startLoads'
import { AuthResult } from './telegram'

const quiet = Message.CompletedQuietly()

const first = {
  id: 'first',
  title: 'First',
  network: 'telegram',
  chats: [{ id: 'first:1', title: 'Private', kind: 'Dialog' }],
} satisfies typeof import('./telegram').Account.Type
const second = {
  id: 'second',
  title: 'Second',
  network: 'telegram',
  chats: [{ id: 'second:1', title: 'Broadcast', kind: 'Channel' }],
} satisfies typeof import('./telegram').Account.Type
const signedIn: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [first],
  selectedAccountId: first.id,
})

test('attaching another account preserves the first account, whose chats still open', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(signedIn)
      .send(Message.ClickedAddAccount())
      .send(Message.ClickedNetwork({ network: 'telegram' }))
      .resolve(
        BeginLogin,
        Message.SucceededAuthenticate({
          result: AuthResult.Authorized({ account: second }),
          sourceId: '',
        }),
      )
      .resolve(Refresh, Message.SucceededRefresh({ account: second }))
    settleStartLoads(s)
    expect(s.model.accounts).toEqual([first, second])
    expect(s.model.selectedAccountId).toBe('second')
    s.send(Message.ClickedChat({ id: first.chats[0]?.id ?? '' }))
      .resolve(LoadPresence, Message.CompletedQuietly())
      .resolve(LoadBots, Message.CompletedQuietly())
      .resolve(LoadHistory, Message.FailedHistory({ id: 'first:1' }))
    expect(s.model.selectedAccountId).toBe('first')
    expect(s.model.accounts[0]?.chats[0]?.kind).toBe('Dialog')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('cancelled QR authentication cannot reattach itself or overwrite a new login', () => {
  const scanning = UiStruct.evolve(signedIn, {
    login: { _tag: 'Qr', id: 'cancelled', image: 'image' },
  })
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(scanning)
      .send(Message.ClickedCancel())
      .resolve(Disconnect, Message.CompletedDisconnect())
      .send(Message.ClickedAddAccount())
      .send(Message.ClickedNetwork({ network: 'telegram' }))
      .resolve(
        BeginLogin,
        Message.SucceededAuthenticate({
          sourceId: '',
          result: AuthResult.Qr({ id: 'new', image: 'new' }),
        }),
      )
      .send(
        Message.SucceededAuthenticate({
          sourceId: 'cancelled',
          result: AuthResult.Authorized({ account: second }),
        }),
      )
      .send(
        Message.FailedAuthenticate({
          sourceId: 'cancelled',
          error: 'old error',
        }),
      )
    expect(s.model.login).toEqual({ _tag: 'Qr', id: 'new', image: 'new' })
    expect(s.model.accounts).toEqual([first])
    expect(s.model.error).toBe('')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a chat-list failure keeps the authenticated account available for retry', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(signedIn)
      .send(Message.ClickedRefresh())
      .resolve(Refresh, Message.FailedRefresh())
    expect(s.model.accounts).toEqual([first])
    expect(s.model.status).toBe('Ready')
    expect(s.model.error).toContain('Could not load chats')
    s.send(Message.ClickedRefresh()).resolve(
      Refresh,
      Message.SucceededRefresh({ account: first }),
    )
    settleStartLoads(s)
    expect(s.model.error).toBe('')
    expect(s.model.accounts).toEqual([first])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a failed login can be retried', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(
      UiStruct.evolve(signedIn, {
        login: { _tag: 'Editing' },
        countryIso: 'US',
        countryDial: '1',
        recentCountries: ['US'],
      }),
    ).send(Message.ClickedPhoneLogin())
    // Not the country's code alone.
    expect(s.model.error).toBe('Enter your phone number')
    s.send(Message.UpdatedPhone({ value: Redacted.make('5550100') }))
      .send(Message.ClickedPhoneLogin())
      .resolve(
        BeginLogin,
        Message.FailedAuthenticate({ sourceId: '', error: 'Try again' }),
      )
    expect(s.model.status).toBe('Ready')
    expect(s.model.error).toBe('Try again')
    s.send(Message.ClickedPhoneLogin()).resolve(
      BeginLogin,
      Message.SucceededAuthenticate({
        sourceId: '',
        result: AuthResult.Code({ id: 'retry' }),
      }),
    )
    expect(s.model.login).toEqual({ _tag: 'Code', id: 'retry' })
    expect(s.model.error).toBe('')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a login by e-mail asks for the address, then the code sent to it', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const answered = (result: AuthResult) =>
      Message.SucceededAuthenticate({ sourceId: 'tg', result })
    s.given(
      UiStruct.evolve(signedIn, { login: Login.Email({ id: 'tg' }) }),
    ).send(Message.SubmittedAnswer())
    expect(s.model.error).toBe('Enter your e-mail address')
    s.send(Message.UpdatedAnswer({ value: Redacted.make('nobody') }))
      .send(Message.SubmittedAnswer())
      .resolve(
        SubmitAnswer,
        Message.FailedAuthenticate({ sourceId: 'tg', error: 'Incorrect' }),
      )
    // The poll that finds the same step leaves the error standing.
    s.send(answered(AuthResult.Email({ id: 'tg' })))
    expect(s.model.error).toBe('Incorrect')
    const code = { id: 'tg', address: 'a***@example.com' }
    s.send(Message.UpdatedAnswer({ value: Redacted.make('ann@example.com') }))
      .send(Message.SubmittedAnswer())
      .resolve(SubmitAnswer, answered(AuthResult.EmailCode(code)))
    expect(s.model.login).toEqual(Login.EmailCode(code))
    expect(s.model.status).toBe('Ready')
    // Telegram may want its own app's code after that.
    s.send(Message.UpdatedAnswer({ value: Redacted.make('12345') }))
      .send(Message.SubmittedAnswer())
      .resolve(SubmitAnswer, answered(AuthResult.Code({ id: 'tg' })))
    expect(s.model.login).toEqual(Login.Code({ id: 'tg' }))
    expect(s.model.status).toBe('Ready')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a QR poll that reaches Ready opens the chat list', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(
      UiStruct.evolve(signedIn, {
        login: { _tag: 'Qr', id: 'qr', image: 'old' },
        accounts: [],
        selectedAccountId: '',
      }),
    ).send(
      Message.SucceededAuthenticate({
        sourceId: 'qr',
        result: AuthResult.Qr({ id: 'qr', image: 'refreshed' }),
      }),
    )
    expect(s.model.login).toEqual({
      _tag: 'Qr',
      id: 'qr',
      image: 'refreshed',
    })
    s.send(
      Message.SucceededAuthenticate({
        sourceId: 'qr',
        result: AuthResult.Authorized({ account: first }),
      }),
    ).resolve(Refresh, Message.SucceededRefresh({ account: first }))
    settleStartLoads(s)
    expect(s.model.login._tag).toBe('Closed')
    expect(s.model.accounts).toEqual([first])
    expect(s.model.selectedAccountId).toBe('first')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a successful QR poll clears a transient authentication error', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(
      UiStruct.evolve(signedIn, {
        login: { _tag: 'Qr', id: 'qr', image: 'old' },
      }),
    )
      .send(
        Message.FailedAuthenticate({
          sourceId: 'qr',
          error: 'Temporary failure',
        }),
      )
      .send(
        Message.SucceededAuthenticate({
          sourceId: 'qr',
          result: AuthResult.Qr({ id: 'qr', image: 'new' }),
        }),
      )
    expect(s.model.error).toBe('')
    expect(s.model.login).toEqual({ _tag: 'Qr', id: 'qr', image: 'new' })
  }).pipe(Effect.scoped, Effect.runSync)
})

// The application credentials are built in, so `init` restores at once.
test('startup restores a saved account', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    expect(s.model.status).toBe('Busy')
    s.resolve(
      Restore,
      Message.CompletedRestore({
        accounts: [first],
        faces: [
          {
            id: 'first:1',
            time: '18:35',
            preview: 'joined Telegram',
            unread: 0,
            receipt: 'none',
            lines: [],
          },
        ],
      }),
    )
    // The app has no chat from a notification to open.
    s.resolve(TakeNotifiedChat, quiet)
    settleStartLoads(s)
    expect(s.model.login._tag).toBe('Closed')
    expect(s.model.status).toBe('Ready')
    expect(s.model.accounts).toEqual([first])
    expect(s.model.selectedAccountId).toBe('first')
    expect(s.model.faces[0]?.preview).toBe('joined Telegram')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('scrolling to the top of a long thread loads older pages until the start', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const line = (id: number) => ({
      id: String(id),
      text: `message ${id}`,
      mine: false,
      time: '12:00',
    })
    const pendingBefore = () =>
      s.pending
        .filter(item => item.command.name === 'LoadHistory')
        .map(item => Reflect.get(Object(item.command.args), 'before'))
    s.given(signedIn)
      .send(Message.ClickedChat({ id: 'first:1' }))
      .resolve(LoadPresence, quiet)
      .resolve(LoadBots, Message.CompletedQuietly())
      .resolve(
        LoadHistory,
        Message.LoadedHistory({
          id: 'first:1',
          lines: [line(41), line(42)],
          oldestId: '41',
          complete: false,
        }),
      )
      .resolve(MarkRead, quiet)
    // Rows far from the top do not load anything.
    s.send(Message.ScrolledThread({ id: 'first:1', first: 30, atEnd: false }))
    expect(pendingBefore()).toEqual([])
    // Near the top: one request for the page before the oldest message,
    // and repeated scroll events while it loads add nothing.
    s.send(Message.ScrolledThread({ id: 'first:1', first: 2, atEnd: false }))
      .keepPending(LoadHistory)
      .send(Message.ScrolledThread({ id: 'first:1', first: 0, atEnd: false }))
    expect(pendingBefore()).toEqual(['41'])
    s.resolve(
      LoadHistory,
      Message.LoadedHistory({
        id: 'first:1',
        older: true,
        // A service message without text still moves the cursor.
        lines: [line(40)],
        oldestId: '39',
        complete: false,
      }),
    )
    const face = () => s.model.faces.find(item => item.id === 'first:1')
    expect(face()?.lines.map(item => item.id)).toEqual(['40', '41', '42'])
    s.send(Message.ScrolledThread({ id: 'first:1', first: 0, atEnd: false }))
    expect(pendingBefore()).toEqual(['39'])
    s.resolve(
      LoadHistory,
      Message.LoadedHistory({
        id: 'first:1',
        older: true,
        lines: [],
        complete: true,
      }),
    )
    expect(face()?.older).toBe('Complete')
    expect(face()?.lines).toHaveLength(3)
    // At the start of the chat nothing more is requested.
    s.send(Message.ScrolledThread({ id: 'first:1', first: 0, atEnd: false }))
    expect(pendingBefore()).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a failed older page can be retried by scrolling again', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(signedIn)
      .send(Message.ClickedChat({ id: 'first:1' }))
      .resolve(LoadPresence, quiet)
      .resolve(LoadBots, Message.CompletedQuietly())
      .resolve(
        LoadHistory,
        Message.LoadedHistory({
          id: 'first:1',
          lines: [{ id: '7', text: 'hi', mine: true, time: '09:00' }],
          oldestId: '7',
        }),
      )
      .send(Message.ScrolledThread({ id: 'first:1', first: 0, atEnd: false }))
      .resolve(LoadHistory, Message.FailedOlderHistory({ id: 'first:1' }))
    expect(s.model.faces.find(item => item.id === 'first:1')?.older).toBe(
      'Idle',
    )
    s.send(Message.ScrolledThread({ id: 'first:1', first: 0, atEnd: false }))
    expect(s.pending.map(item => item.command.name)).toContain('LoadHistory')
    s.resolve(
      LoadHistory,
      Message.LoadedHistory({
        id: 'first:1',
        older: true,
        lines: [],
        complete: true,
      }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('an older page that does not move the cursor back ends paging', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const newest = [
      { id: '41', text: 'a', mine: false, time: '12:00' },
      { id: '42', text: 'b', mine: true, time: '12:01' },
    ]
    s.given(signedIn)
      .send(Message.ClickedChat({ id: 'first:1' }))
      .resolve(LoadPresence, quiet)
      .resolve(LoadBots, Message.CompletedQuietly())
      .resolve(
        LoadHistory,
        Message.LoadedHistory({ id: 'first:1', lines: newest, oldestId: '41' }),
      )
      .resolve(MarkRead, quiet)
      .send(Message.ScrolledThread({ id: 'first:1', first: 0, atEnd: false }))
      // A client that ignores `before` answers with the newest page again.
      .resolve(
        LoadHistory,
        Message.LoadedHistory({
          id: 'first:1',
          older: true,
          lines: newest,
          oldestId: '41',
        }),
      )
    const face = s.model.faces.find(item => item.id === 'first:1')
    expect(face?.lines.map(line => line.id)).toEqual(['41', '42'])
    expect(face?.older).toBe('Complete')
    s.send(Message.ScrolledThread({ id: 'first:1', first: 0, atEnd: false }))
    expect(s.pending).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('startup keeps the loading view until restore, then shows chats or login', () => {
  Effect.gen(function* () {
    const restored = yield* Story.make(App, {})
    expect(restored.model.starting).toBe(true)
    restored.resolve(Restore, Message.CompletedRestore({ accounts: [first] }))
    restored.resolve(TakeNotifiedChat, quiet)
    settleStartLoads(restored)
    expect(restored.model.starting).toBe(false)
    expect(restored.model.login._tag).toBe('Closed')

    const empty = yield* Story.make(App, {})
    empty.resolve(Restore, Message.CompletedRestore({ accounts: [] }))
    expect(empty.model.starting).toBe(false)
    // No saved session: the QR login starts behind the login card.
    empty.resolve(
      BeginLogin,
      Message.FailedAuthenticate({ error: 'offline', sourceId: '' }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('sending the draft adds the message to the thread and the chat preview', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const sentArgs = () =>
      s.pending
        .filter(item => item.command.name === 'SendMessage')
        .map(item => Object(item.command.args))
    s.given(signedIn)
      .send(Message.ClickedChat({ id: 'first:1' }))
      .resolve(LoadPresence, quiet)
      .resolve(LoadBots, Message.CompletedQuietly())
      .resolve(
        LoadHistory,
        Message.LoadedHistory({
          id: 'first:1',
          lines: [{ id: '10', text: 'hi', mine: false, time: '12:00' }],
          oldestId: '10',
        }),
      )
      .resolve(MarkRead, quiet)
    // A blank draft sends nothing.
    s.send(Message.UpdatedDraft({ value: '   ' })).send(Message.ClickedSend())
    expect(sentArgs()).toEqual([])
    s.send(Message.UpdatedDraft({ value: '  hello  ' }))
      .send(Message.ClickedSend())
      .keepPending(SendMessage)
    expect(s.model.draft).toBe('')
    expect(sentArgs()).toEqual([
      {
        accountId: 'first',
        chatId: 'first:1',
        text: 'hello',
        fixture: false,
      },
    ])
    s.resolve(
      SendMessage,
      Message.SentMessage({
        id: 'first:1',
        line: { id: '11', text: 'hello', mine: true, time: '12:01' },
      }),
    )
    const face = s.model.faces.find(item => item.id === 'first:1')
    expect(face?.lines.map(item => item.text)).toEqual(['hi', 'hello'])
    expect(face?.preview).toBe('hello')
    expect(face?.receipt).toBe('sent')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a failed send puts the text back in the composer', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(signedIn)
      .send(Message.ClickedChat({ id: 'first:1' }))
      .resolve(LoadPresence, quiet)
      .resolve(LoadBots, Message.CompletedQuietly())
      .resolve(LoadHistory, Message.LoadedHistory({ id: 'first:1', lines: [] }))
      .send(Message.UpdatedDraft({ value: 'hello' }))
      .send(Message.ClickedSend())
      .resolve(
        SendMessage,
        Message.FailedSend({
          id: 'first:1',
          text: 'hello',
          error: 'Telegram requires a wait before trying again.',
        }),
      )
    expect(s.model.draft).toBe('hello')
    expect(s.model.error).toBe('Telegram requires a wait before trying again.')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a failed send does not lose the text to what was typed since, nor to another chat', () => {
  Effect.gen(function* () {
    const failed = Message.FailedSend({
      id: 'first:1',
      text: 'hello',
      error: 'Not allowed',
    })
    const s = yield* Story.make(App, {})
    s.given(signedIn)
      .send(Message.ClickedChat({ id: 'first:1' }))
      .resolve(LoadPresence, quiet)
      .resolve(LoadBots, Message.CompletedQuietly())
      .resolve(LoadHistory, Message.LoadedHistory({ id: 'first:1', lines: [] }))
      .send(Message.UpdatedDraft({ value: 'hello' }))
      .send(Message.ClickedSend())
      .keepPending(SendMessage)
      .send(Message.UpdatedDraft({ value: 'and more' }))
      .resolve(SendMessage, failed)
    expect(s.model.draft).toBe('hello\nand more')

    const t = yield* Story.make(App, {})
    t.given(signedIn)
      .send(Message.ClickedChat({ id: 'first:1' }))
      .resolve(LoadPresence, quiet)
      .resolve(LoadBots, Message.CompletedQuietly())
      .resolve(LoadHistory, Message.LoadedHistory({ id: 'first:1', lines: [] }))
      .send(Message.UpdatedDraft({ value: 'hello' }))
      .send(Message.ClickedSend())
      .keepPending(SendMessage)
      .send(Message.ClickedBack())
      .resolve(SendMessage, failed)
      .resolve(SaveDraft, Message.CompletedSaveDraft())
    expect(t.model.draft).toBe('')
    expect(t.model.faces.find(face => face.id === 'first:1')?.draft).toBe(
      'hello',
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test("a sent message shows in an empty chat when Telegram's Sent comes before the send's reply", () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(signedIn)
      .send(Message.ClickedChat({ id: 'first:1' }))
      .resolve(LoadPresence, quiet)
      .resolve(LoadBots, Message.CompletedQuietly())
      .resolve(LoadHistory, Message.LoadedHistory({ id: 'first:1', lines: [] }))
      .send(Message.UpdatedDraft({ value: 'first words' }))
      .send(Message.ClickedSend())
      .keepPending(SendMessage)
      .send(
        Message.ReceivedLive({
          accountId: 'first',
          events: [
            LiveEvent.Sent({
              chatId: 'first:1',
              oldId: '901',
              line: {
                id: '1048576',
                text: 'first words',
                mine: true,
                time: '12:01',
              },
            }),
          ],
        }),
      )
      .resolve(
        SendMessage,
        Message.SentMessage({
          id: 'first:1',
          line: {
            id: '901',
            text: 'first words',
            mine: true,
            time: '12:01',
            sending: true,
          },
        }),
      )
    const face = s.model.faces.find(item => item.id === 'first:1')
    expect(face?.lines.map(item => [item.id, item.text])).toEqual([
      ['1048576', 'first words'],
    ])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a chat keeps its draft across chat switches and saves it to Telegram', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const twoChats = {
      ...first,
      chats: [
        ...first.chats,
        { id: 'first:2', title: 'Other', kind: 'Dialog' as const },
      ],
    }
    const saved = () =>
      s.pending
        .filter(item => item.command.name === 'SaveDraft')
        .map(item => Object(item.command.args))
    s.given({
      ...signedIn,
      accounts: [twoChats],
      faces: [
        {
          id: 'first:1',
          time: '',
          preview: '',
          unread: 0,
          receipt: 'none',
          lines: [{ id: '1', text: 'a', mine: false, time: '' }],
        },
        {
          id: 'first:2',
          time: '',
          preview: '',
          unread: 0,
          receipt: 'none',
          lines: [{ id: '2', text: 'b', mine: false, time: '' }],
          draft: 'from phone',
        },
      ],
    })
      .send(Message.ClickedChat({ id: 'first:1' }))
      .resolve(LoadPresence, quiet)
      .resolve(LoadBots, Message.CompletedQuietly())
      .resolve(MarkRead, quiet)
      .send(Message.UpdatedDraft({ value: 'half written' }))
      .send(Message.ClickedChat({ id: 'first:2' }))
      .resolve(LoadPresence, quiet)
      .resolve(LoadBots, Message.CompletedQuietly())
      .resolve(MarkRead, quiet)
      .keepPending(SaveDraft)
    expect(saved()).toEqual([
      { accountId: 'first', chatId: 'first:1', text: 'half written' },
    ])
    // The other chat opens with the draft Telegram synced from another device.
    expect(s.model.draft).toBe('from phone')
    s.resolve(SaveDraft, Message.CompletedSaveDraft())
      .send(Message.ClickedChat({ id: 'first:1' }))
      .resolve(LoadPresence, quiet)
      .resolve(LoadBots, Message.CompletedQuietly())
      .resolve(MarkRead, quiet)
    // Nothing changed in the second chat, so nothing is saved for it.
    expect(saved()).toEqual([])
    expect(s.model.draft).toBe('half written')
    // A pause in typing saves; sending clears the draft.
    s.send(Message.UpdatedDraft({ value: 'half written, done' }))
      .send(Message.PausedTyping())
      .resolve(SaveDraft, Message.CompletedSaveDraft())
      .send(Message.ClickedSend())
      .keepPending(SendMessage)
    expect(s.model.faces.find(item => item.id === 'first:1')?.draft).toBe('')
    s.send(Message.ClickedBack())
    expect(saved()).toEqual([])
    s.resolve(
      SendMessage,
      Message.SentMessage({
        id: 'first:1',
        line: { id: '3', text: 'half written, done', mine: true, time: '' },
      }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('live updates add, confirm, edit and delete messages in an open thread', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(signedIn)
      .send(Message.ClickedChat({ id: 'first:1' }))
      .resolve(LoadPresence, quiet)
      .resolve(LoadBots, Message.CompletedQuietly())
      .resolve(
        LoadHistory,
        Message.LoadedHistory({
          id: 'first:1',
          lines: [{ id: '1', text: 'hi', mine: true, time: '12:00' }],
          oldestId: '1',
        }),
      )
    const lines = () =>
      s.model.faces
        .find(item => item.id === 'first:1')
        ?.lines.map(line => `${line.id}:${line.text}`)
    // An incoming message joins the open thread and is marked read.
    s.send(
      Message.ReceivedLive({
        accountId: 'first',
        events: [
          LiveEvent.NewLine({
            chatId: 'first:1',
            line: { id: '2', text: 'yo', mine: false, time: '12:01' },
          }),
          // The same message again (a repeated update) is not added twice.
          LiveEvent.NewLine({
            chatId: 'first:1',
            line: { id: '2', text: 'yo', mine: false, time: '12:01' },
          }),
        ],
      }),
    ).keepPending(MarkRead)
    expect(lines()).toEqual(['1:hi', '2:yo'])
    expect(
      s.pending
        .filter(item => item.command.name === 'MarkRead')
        .map(item => Reflect.get(Object(item.command.args), 'messageIds')),
    ).toEqual([['2']])
    s.resolve(MarkRead, quiet)
    // A message sent from this tab: pending id 900, then the server's id.
    s.send(Message.UpdatedDraft({ value: 'ok' }))
      .send(Message.ClickedSend())
      .keepPending(SendMessage)
      .send(
        Message.ReceivedLive({
          accountId: 'first',
          events: [
            LiveEvent.Sent({
              chatId: 'first:1',
              oldId: '900',
              line: { id: '3', text: 'ok', mine: true, time: '12:02' },
            }),
          ],
        }),
      )
      // The send's own reply, with the old id, arrives late and is dropped.
      .resolve(
        SendMessage,
        Message.SentMessage({
          id: 'first:1',
          line: { id: '900', text: 'ok', mine: true, time: '12:02' },
        }),
      )
    expect(lines()).toEqual(['1:hi', '2:yo', '3:ok'])
    s.send(
      Message.ReceivedLive({
        accountId: 'first',
        events: [
          LiveEvent.Edited({ chatId: 'first:1', messageId: '2', text: 'yo!' }),
          LiveEvent.Deleted({ chatId: 'first:1', messageIds: ['1'] }),
          LiveEvent.Status({ chatId: 'first:1', presence: Presence.Online() }),
        ],
      }),
    )
    expect(lines()).toEqual(['2:yo!', '3:ok'])
    expect(s.model.presence['first:1']).toEqual(Presence.Online())
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a chat-list update reorders the list, and its photo loads once its avatar shows', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(signedIn).send(
      Message.ReceivedLive({
        accountId: 'first',
        events: [
          LiveEvent.Preview({
            face: {
              id: 'first:1',
              time: '12:05',
              preview: 'new',
              unread: 1,
              receipt: 'none',
              lines: [],
              date: 100,
              photo: 55,
            },
          }),
        ],
      }),
    )
    expect(s.model.faces.find(face => face.id === 'first:1')?.preview).toBe(
      'new',
    )
    // Not for a row nobody sees: an account has a thousand of them.
    expect(s.model.files['first:55']).toBeUndefined()
    s.send(Message.ShownAvatar({ accountId: 'first', fileId: 55 }))
    expect(s.model.files['first:55']).toBe('')
    s.resolve(
      LoadFile,
      Message.LoadedFile({ key: 'first:55', url: 'blob:avatar' }),
    )
    expect(s.model.files['first:55']).toBe('blob:avatar')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('history with media loads the image each bubble shows, and a tap loads a video', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const media = {
      thumbFileId: 8,
      width: 640,
      height: 360,
      duration: 12,
      name: '',
      mime: 'video/mp4',
      size: 5_000_000,
      caption: '',
      secret: false,
      spoiler: false,
    }
    const loads = () =>
      s.pending
        .filter(item => item.command.name === 'LoadFile')
        .map(item => Reflect.get(Object(item.command.args), 'fileId'))
    s.given(signedIn)
      .send(Message.ClickedChat({ id: 'first:1' }))
      .resolve(LoadPresence, quiet)
      .resolve(LoadBots, Message.CompletedQuietly())
      .resolve(
        LoadHistory,
        Message.LoadedHistory({
          id: 'first:1',
          lines: [
            {
              id: '1',
              text: '',
              mine: true,
              time: '',
              media: { ...media, kind: 'photo', fileId: 7, mime: 'image/jpeg' },
            },
            {
              id: '2',
              text: '',
              mine: true,
              time: '',
              media: { ...media, kind: 'video', fileId: 9 },
            },
            {
              id: '3',
              text: '',
              mine: true,
              time: '',
              media: { ...media, kind: 'voice', fileId: 10 },
            },
          ],
          oldestId: '1',
        }),
      )
      .resolve(LoadSpeech, Message.AskedNothingMore())
      .keepPending(LoadFile)
    // The photo itself, the video's thumbnail; a voice note waits for a tap.
    expect(loads()).toEqual([7, 8])
    s.resolve(LoadFile, Message.LoadedFile({ key: 'first:7', url: 'blob:7' }))
      .resolve(LoadFile, Message.LoadedFile({ key: 'first:8', url: 'blob:8' }))
      .send(Message.ClickedMedia({ fileId: 9, mime: 'video/mp4' }))
      .keepPending(LoadFile)
    expect(loads()).toEqual([9])
    s.resolve(LoadFile, Message.FailedFile({ key: 'first:9' }))
      // A failed download is tried again on the next tap.
      .send(Message.ClickedMedia({ fileId: 9, mime: 'video/mp4' }))
      .resolve(LoadFile, Message.LoadedFile({ key: 'first:9', url: 'blob:9' }))
    expect(s.model.files['first:9']).toBe('blob:9')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('secret media is kept, opened with a timer, and stays after Telegram destroys it', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const secret = {
      kind: 'photo' as const,
      fileId: 5,
      width: 100,
      height: 100,
      duration: 0,
      name: '',
      mime: 'image/jpeg',
      size: 10,
      caption: '',
      secret: true,
      spoiler: false,
      destruct: { after: 10, left: 0 },
    }
    const kept = { ...secret, fileId: -77, kept: true }
    const line = () =>
      s.model.faces
        .find(face => face.id === 'first:1')
        ?.lines.find(item => item.id === '2')
    s.given(signedIn)
      .send(Message.ClickedChat({ id: 'first:1' }))
      .resolve(LoadPresence, quiet)
      .resolve(LoadBots, Message.CompletedQuietly())
      .resolve(
        LoadHistory,
        Message.LoadedHistory({
          id: 'first:1',
          lines: [{ id: '1', text: 'hi', mine: true, time: '' }],
          oldestId: '1',
        }),
      )
      // A new secret photo shows like any photo, and our copy is saved.
      .send(
        Message.ReceivedLive({
          accountId: 'first',
          events: [
            LiveEvent.NewLine({
              chatId: 'first:1',
              line: { id: '2', text: '', mine: false, time: '', media: secret },
            }),
          ],
        }),
      )
      .resolve(MarkRead, quiet)
      .resolve(LoadFile, Message.LoadedFile({ key: 'first:5', url: 'blob:5' }))
      .resolve(
        KeepSecret,
        Message.KeptSecret({
          chatId: 'first:1',
          line: { id: '2', text: '', mine: false, time: '', media: kept },
        }),
      )
      .resolve(
        LoadFile,
        Message.LoadedFile({ key: 'first:-77', url: 'blob:kept' }),
      )
    expect(line()?.media?.kept).toBe(true)
    // The button opens it in Telegram, which starts the 10 s timer.
    s.send(
      Message.ClickedOpenSecret({ chatId: 'first:1', messageId: '2' }),
    ).resolve(
      OpenSecret,
      Message.OpenedSecret({
        chatId: 'first:1',
        line: {
          id: '2',
          text: '',
          mine: false,
          time: '',
          media: { ...kept, destruct: { after: 10, left: 10 } },
        },
        at: 1_000,
      }),
    )
    expect(s.model.countdowns['first:1/2']).toBe(11_000)
    s.send(Message.Ticked({ now: 4_000 }))
    expect(s.model.now).toBe(4_000)
    // Telegram replaces it with "Photo has expired" and later deletes it;
    // this client keeps its copy, marked destroyed.
    s.send(
      Message.ReceivedLive({
        accountId: 'first',
        events: [
          LiveEvent.Edited({
            chatId: 'first:1',
            messageId: '2',
            text: 'Photo has expired',
          }),
          LiveEvent.Deleted({ chatId: 'first:1', messageIds: ['2'] }),
        ],
      }),
    )
    expect(line()?.media).toMatchObject({ fileId: -77, destroyed: true })
    // The timer stops ticking a few seconds after it ends.
    s.send(Message.Ticked({ now: 20_000 }))
    expect(s.model.countdowns).toEqual({})
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a message that arrives while history loads stays after the loaded page', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(signedIn)
      .send(Message.ClickedChat({ id: 'first:1' }))
      .resolve(LoadPresence, quiet)
      .resolve(LoadBots, Message.CompletedQuietly())
      .keepPending(LoadHistory)
      .send(
        Message.ReceivedLive({
          accountId: 'first',
          events: [
            LiveEvent.NewLine({
              chatId: 'first:1',
              line: { id: '50', text: 'just now', mine: false, time: '' },
            }),
          ],
        }),
      )
      .resolve(MarkRead, quiet)
      // The page was read before message 50 arrived.
      .resolve(
        LoadHistory,
        Message.LoadedHistory({
          id: 'first:1',
          lines: [{ id: '49', text: 'before', mine: true, time: '' }],
          oldestId: '49',
        }),
      )
    expect(
      s.model.faces
        .find(face => face.id === 'first:1')
        ?.lines.map(line => line.id),
    ).toEqual(['49', '50'])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the viewer opens a photo full size, steps through media, and closes', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const media = (fileId: number) => ({
      kind: 'photo' as const,
      fileId,
      width: 100,
      height: 100,
      duration: 0,
      name: '',
      mime: 'image/jpeg',
      // Too large to load by itself in the thread.
      size: 9_000_000,
      caption: '',
      secret: false,
      spoiler: false,
    })
    s.given(signedIn)
      .send(Message.ClickedChat({ id: 'first:1' }))
      .resolve(LoadPresence, quiet)
      .resolve(LoadBots, Message.CompletedQuietly())
      .resolve(
        LoadHistory,
        Message.LoadedHistory({
          id: 'first:1',
          lines: [
            { id: '1', text: '', mine: true, time: '', media: media(11) },
            { id: '2', text: 'no media', mine: true, time: '' },
            { id: '3', text: '', mine: true, time: '', media: media(13) },
          ],
          oldestId: '1',
        }),
      )
      .send(Message.ClickedViewMedia({ chatId: 'first:1', messageId: '1' }))
      .resolve(
        LoadFile,
        Message.LoadedFile({ key: 'first:11', url: 'blob:11' }),
      )
    expect(s.model.viewer).toEqual(
      Option.some({ chatId: 'first:1', messageId: '1' }),
    )
    // The next item skips the text message and loads its full photo.
    s.send(Message.SteppedViewer({ step: 1 })).resolve(
      LoadFile,
      Message.LoadedFile({ key: 'first:13', url: 'blob:13' }),
    )
    expect(s.model.viewer).toEqual(
      Option.some({ chatId: 'first:1', messageId: '3' }),
    )
    // There is nothing after the last one.
    s.send(Message.SteppedViewer({ step: 1 }))
    expect(s.model.viewer).toEqual(
      Option.some({ chatId: 'first:1', messageId: '3' }),
    )
    s.send(Message.ClosedViewer())
    expect(s.model.viewer).toEqual(Option.none())
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the audio player plays, pauses, seeks, switches tracks and resets at the end', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const track = (messageId: string, fileId: number) => ({
      chatId: 'first:1',
      messageId,
      fileId,
      mime: 'audio/ogg',
      duration: 10,
    })
    const player = () => Option.getOrUndefined(s.model.audio)
    // Play loads the file and starts.
    s.given(signedIn)
      .send(Message.ClickedPlayAudio({ track: track('1', 21) }))
      .resolve(
        LoadFile,
        Message.LoadedFile({ key: 'first:21', url: 'blob:21' }),
      )
    expect(player()).toMatchObject({ playing: true, time: 0 })
    s.send(
      Message.ReportedAudio({
        chatId: 'first:1',
        messageId: '1',
        time: 4,
        duration: 10,
        playing: true,
        ended: false,
      }),
    )
    expect(player()?.time).toBe(4)
    // The same button pauses it, keeping the position.
    s.send(Message.ClickedPlayAudio({ track: track('1', 21) }))
    expect(player()).toMatchObject({ playing: false, time: 4 })
    // A tap on the waveform plays from there.
    s.send(Message.ClickedSeekAudio({ track: track('1', 21), fraction: 0.5 }))
    expect(player()).toMatchObject({ playing: true, seekAt: 5, seekNonce: 1 })
    // At the end it goes back to the start, paused.
    s.send(
      Message.ReportedAudio({
        chatId: 'first:1',
        messageId: '1',
        time: 10,
        duration: 10,
        playing: false,
        ended: true,
      }),
    )
    expect(player()).toMatchObject({ playing: false, time: 0 })
    // Another voice note replaces it.
    s.send(Message.ClickedPlayAudio({ track: track('2', 22) })).resolve(
      LoadFile,
      Message.LoadedFile({ key: 'first:22', url: 'blob:22' }),
    )
    expect(player()?.track.messageId).toBe('2')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a round video plays, pauses and seeks, and one thing plays at a time', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const voice = {
      chatId: 'first:1',
      messageId: '1',
      fileId: 31,
      mime: 'audio/ogg',
      duration: 5,
    }
    const round = {
      ...voice,
      messageId: '2',
      fileId: 32,
      mime: 'video/mp4',
      duration: 8,
    }
    s.given(signedIn)
      .send(Message.ClickedPlayAudio({ track: voice }))
      .resolve(
        LoadFile,
        Message.LoadedFile({ key: 'first:31', url: 'blob:31' }),
      )
      // Tapping a round video stops the voice note and plays the video.
      .send(Message.TappedRoundVideo({ track: round }))
      .resolve(
        LoadFile,
        Message.LoadedFile({ key: 'first:32', url: 'blob:32' }),
      )
    expect(Option.isNone(s.model.audio)).toBe(true)
    expect(Option.getOrUndefined(s.model.roundVideo)).toMatchObject({
      playing: true,
      time: 0,
    })
    s.send(
      Message.ReportedRoundVideo({
        track: round,
        time: 2,
        duration: 8,
        playing: true,
        ended: false,
      }),
    )
      // A tap on the ring at three o'clock seeks a quarter in.
      .send(Message.SeekedRoundVideo({ track: round, fraction: 0.25 }))
    expect(Option.getOrUndefined(s.model.roundVideo)).toMatchObject({
      playing: true,
      seekAt: 2,
      seekNonce: 1,
    })
    // Another tap pauses it; the voice note then stops the video.
    s.send(Message.TappedRoundVideo({ track: round }))
    expect(Option.getOrUndefined(s.model.roundVideo)?.playing).toBe(false)
    s.send(Message.TappedRoundVideo({ track: round })).send(
      Message.ClickedPlayAudio({ track: voice }),
    )
    expect(Option.isNone(s.model.roundVideo)).toBe(true)
    expect(Option.getOrUndefined(s.model.audio)?.playing).toBe(true)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a sent photo shows the picked file at once, marked sending until Telegram has it', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const media = {
      kind: 'photo' as const,
      fileId: 77,
      width: 4000,
      height: 3000,
      duration: 0,
      name: '',
      mime: 'image/jpeg',
      size: 9_000_000,
      caption: '',
      secret: false,
      spoiler: false,
    }
    const line = () =>
      s.model.faces
        .find(face => face.id === 'first:1')
        ?.lines.find(item => item.media !== undefined)
    s.given(signedIn)
      .send(Message.ClickedChat({ id: 'first:1' }))
      .resolve(LoadPresence, quiet)
      .resolve(LoadBots, Message.CompletedQuietly())
      .resolve(LoadHistory, Message.LoadedHistory({ id: 'first:1', lines: [] }))
      .send(
        Message.SentMessage({
          id: 'first:1',
          line: {
            id: '901',
            text: '',
            mine: true,
            time: '',
            media,
            sending: true,
          },
          localUrl: 'blob:picked',
        }),
      )
    // No download: the picked file is the picture.
    expect(s.model.files['first:77']).toBe('blob:picked')
    expect(s.pending.filter(item => item.command.name === 'LoadFile')).toEqual(
      [],
    )
    expect(line()?.sending).toBe(true)
    // Telegram's copy replaces it once uploaded.
    s.send(
      Message.ReceivedLive({
        accountId: 'first',
        events: [
          LiveEvent.Sent({
            chatId: 'first:1',
            oldId: '901',
            line: {
              id: '1048576',
              text: '',
              mine: true,
              time: '',
              media: { ...media, fileId: 78, size: 400_000 },
            },
          }),
        ],
      }),
    ).resolve(LoadFile, Message.LoadedFile({ key: 'first:78', url: 'blob:78' }))
    expect(line()?.id).toBe('1048576')
    expect(line()?.sending).toBeUndefined()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('picked files are each sent as their type says, the first with the caption', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const photo = new File(['p'], 'a.jpg', { type: 'image/jpeg' })
    const clip = new File(['v'], 'b.mp4', { type: 'video/mp4' })
    const notes = new File(['d'], 'c.pdf', { type: 'application/pdf' })
    s.given(signedIn)
      .send(Message.ClickedChat({ id: 'first:1' }))
      .resolve(LoadPresence, quiet)
      .resolve(LoadBots, Message.CompletedQuietly())
      .resolve(LoadHistory, Message.LoadedHistory({ id: 'first:1', lines: [] }))
      .send(Message.UpdatedDraft({ value: 'holiday' }))
      .send(
        Message.OpenedSendPreview({
          chatId: 'first:1',
          items: [clip, notes, photo].map((file, key) => ({
            key,
            file,
            kind: 'file' as const,
            url: '',
          })),
        }),
      )
      .send(Message.ClickedSendFiles())
      .keepPending(SendMedia)
    const sends = s.pending
      .filter(item => item.command.name === 'SendMedia')
      .map(item => {
        const args = Object(item.command.args)
        return [Reflect.get(args, 'kind'), Reflect.get(args, 'caption')]
      })
    expect(sends).toEqual([
      ['video', 'holiday'],
      ['document', ''],
      ['photo', ''],
    ])
    expect(s.model.draft).toBe('')
    for (let sent = 0; sent < 3; sent += 1) {
      s.resolve(
        SendMedia,
        Message.FailedSend({ id: 'first:1', text: '', error: 'test' }),
      )
    }
    // The video and the photo; a file of another kind has nothing to look at.
    s.resolve(LookAtOutgoing, Message.SawOutgoing({ id: '' })).resolve(
      LookAtOutgoing,
      Message.SawOutgoing({ id: '' }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a voice message records, sends as a voice note, and can be cancelled', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(signedIn)
      .send(Message.ClickedChat({ id: 'first:1' }))
      .resolve(LoadPresence, quiet)
      .resolve(LoadBots, Message.CompletedQuietly())
      .resolve(LoadHistory, Message.LoadedHistory({ id: 'first:1', lines: [] }))
      .send(Message.ClickedRecordVoice())
    expect(Option.isSome(s.model.recording)).toBe(true)
    s.send(Message.RecordingTicked({ elapsed: 1.2, level: 0.4 }))
    expect(Option.getOrUndefined(s.model.recording)).toMatchObject({
      elapsed: 1.2,
      levels: [0.4],
    })
    // Send asks the recorder for its file; the file goes as a voice note.
    s.send(Message.ClickedSendRecording())
    expect(Option.getOrUndefined(s.model.recording)?.send).toBe(true)
    const voice = new File(['ogg'], 'voice.ogg', { type: 'audio/ogg' })
    s.send(Message.RecordedVoice({ file: voice, duration: 2.5 })).keepPending(
      SendMedia,
    )
    expect(Option.isNone(s.model.recording)).toBe(true)
    expect(
      s.pending
        .filter(item => item.command.name === 'SendMedia')
        .map(item => Reflect.get(Object(item.command.args), 'kind')),
    ).toEqual(['voice'])
    s.resolve(
      SendMedia,
      Message.FailedSend({ id: 'first:1', text: '', error: 'test' }),
    )
    // A tap shorter than half a second sends nothing.
    s.send(Message.ClickedRecordVoice())
      .send(Message.ClickedSendRecording())
      .send(Message.RecordedVoice({ file: voice, duration: 0.2 }))
    expect(s.pending).toEqual([])
    // Cancel discards; a refused microphone says so.
    s.send(Message.ClickedRecordVoice()).send(Message.ClickedCancelRecording())
    expect(Option.isNone(s.model.recording)).toBe(true)
    s.send(Message.ClickedRecordVoice()).send(
      Message.RecordingFailed({
        error: 'Allow the microphone to record a voice message.',
      }),
    )
    expect(Option.isNone(s.model.recording)).toBe(true)
    expect(s.model.error).toBe(
      'Allow the microphone to record a voice message.',
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a player on a sent message follows it to its server id', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const track = {
      chatId: 'first:1',
      messageId: '901',
      fileId: 41,
      mime: 'audio/ogg',
      duration: 3,
    }
    s.given(signedIn)
      .send(Message.ClickedPlayAudio({ track }))
      .resolve(
        LoadFile,
        Message.LoadedFile({ key: 'first:41', url: 'blob:41' }),
      )
      .send(
        Message.ReceivedLive({
          accountId: 'first',
          events: [
            LiveEvent.Sent({
              chatId: 'first:1',
              oldId: '901',
              line: { id: '1048576', text: '', mine: true, time: '' },
            }),
          ],
        }),
      )
    expect(Option.getOrUndefined(s.model.audio)?.track.messageId).toBe(
      '1048576',
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a refused message shows why, and can be sent again or deleted', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const line = () =>
      s.model.faces.find(face => face.id === 'first:1')?.lines.at(-1)
    s.given(signedIn)
      .send(Message.ClickedChat({ id: 'first:1' }))
      .resolve(LoadPresence, quiet)
      .resolve(LoadBots, Message.CompletedQuietly())
      .resolve(
        LoadHistory,
        Message.LoadedHistory({
          id: 'first:1',
          lines: [
            { id: '901', text: 'hi', mine: true, time: '', sending: true },
          ],
          oldestId: '901',
        }),
      )
      .send(
        Message.ReceivedLive({
          accountId: 'first',
          events: [
            LiveEvent.SendFailed({
              chatId: 'first:1',
              oldId: '901',
              line: {
                id: '902',
                text: 'hi',
                mine: true,
                time: '',
                failed: { error: 'FLOOD_WAIT', retry: true },
              },
            }),
          ],
        }),
      )
    expect(line()).toMatchObject({ id: '902', failed: { retry: true } })
    expect(s.model.error).toContain('FLOOD_WAIT')
    // Retry: shown as sending again until Telegram answers.
    s.send(
      Message.ClickedRetrySend({ chatId: 'first:1', messageId: '902' }),
    ).resolve(ResendMessage, quiet)
    expect(line()).toMatchObject({ id: '902', sending: true })
    expect(line()?.failed).toBeUndefined()
    // Delete gives it up; when that is refused, it is back and says why.
    const failed = line()
    s.send(Message.ClickedDeleteFailed({ chatId: 'first:1', messageId: '902' }))
    expect(line()).toBeUndefined()
    s.resolve(
      DeleteChosen,
      Message.FailedChange({
        chatId: 'first:1',
        before: failed === undefined ? [] : [failed],
        error: 'Not now',
      }),
    )
    expect(line()).toEqual(failed)
    expect(s.model.error).toBe('Not now')
    s.send(
      Message.ClickedDeleteFailed({ chatId: 'first:1', messageId: '902' }),
    ).resolve(DeleteChosen, quiet)
    expect(line()).toBeUndefined()
  }).pipe(Effect.scoped, Effect.runSync)
})

// A tapped notification (the Android app's) opens its chat: the page asks
// the app which, then opens it as a click would.
test('a notified chat opens once the page takes it from the app', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(signedIn)
      .send(Message.NotifiedChat())
      .resolve(TakeNotifiedChat, Message.ClickedChat({ id: 'first:1' }))
    expect(s.model.maybeOpenChatId).toEqual(Option.some('first:1'))
    s.resolve(LoadPresence, quiet)
      .resolve(LoadBots, Message.CompletedQuietly())
      .resolve(
        LoadHistory,
        Message.LoadedHistory({
          id: 'first:1',
          lines: [],
          oldestId: '',
          complete: true,
        }),
      )
  }).pipe(Effect.scoped, Effect.runSync)
})
