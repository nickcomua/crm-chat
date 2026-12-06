import * as Effect from 'effect/Effect'
import * as Redacted from 'effect/Redacted'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import {
  App,
  BeginLogin,
  Disconnect,
  LoadHistory,
  Message,
  type Model,
  Refresh,
  Restore,
  initialModel,
} from './main'
import { AuthResult } from './telegram'

const first = {
  id: 'first',
  title: 'First',
  chats: [{ id: 'first:1', title: 'Private', kind: 'Dialog' }],
} satisfies typeof import('./telegram').Account.Type
const second = {
  id: 'second',
  title: 'Second',
  chats: [{ id: 'second:1', title: 'Broadcast', kind: 'Channel' }],
} satisfies typeof import('./telegram').Account.Type
const signedIn: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [first],
  selectedAccountId: first.id,
  apiId: '12345',
  apiHash: Redacted.make('0123456789abcdef0123456789abcdef'),
})

test('attaching another account preserves the first account and switching selects it', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(signedIn)
      .send(Message.ClickedAddAccount())
      .send(Message.ClickedQrLogin())
      .resolve(
        BeginLogin,
        Message.SucceededAuthenticate({
          result: AuthResult.Authorized({ account: second }),
          sourceId: '',
        }),
      )
      .resolve(Refresh, Message.SucceededRefresh({ account: second }))
    expect(s.model.accounts).toEqual([first, second])
    expect(s.model.selectedAccountId).toBe('second')
    s.send(Message.SelectedAccount({ id: 'first' }))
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
    expect(s.model.login._tag).toBe('Editing')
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
    expect(s.model.error).toBe('')
    expect(s.model.accounts).toEqual([first])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a failed login can be retried without losing application credentials', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(UiStruct.evolve(signedIn, { login: { _tag: 'Editing' } }))
      .send(Message.ClickedPhoneLogin())
      .resolve(
        BeginLogin,
        Message.FailedAuthenticate({ sourceId: '', error: 'Try again' }),
      )
    expect(s.model.status).toBe('Ready')
    expect(s.model.error).toBe('Try again')
    expect(s.model.apiId).toBe('12345')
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

test('startup restores a saved account after credentials load', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(initialModel).send(
      Message.CompletedLoadAppCredentials({
        credentials: {
          _tag: 'Present',
          apiId: '12345',
          apiHash: Redacted.make('0123456789abcdef0123456789abcdef'),
        },
      }),
    )
    expect(s.model.appCredentials).toBe('Supplied')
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
    expect(s.model.login._tag).toBe('Closed')
    expect(s.model.status).toBe('Ready')
    expect(s.model.accounts).toEqual([first])
    expect(s.model.selectedAccountId).toBe('first')
    expect(s.model.faces[0]?.preview).toBe('joined Telegram')
    s.send(
      Message.CompletedLoadAppCredentials({
        credentials: { _tag: 'Absent' },
      }),
    )
    expect(s.model.accounts).toEqual([first])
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
      .resolve(
        LoadHistory,
        Message.LoadedHistory({
          id: 'first:1',
          lines: [line(41), line(42)],
          oldestId: '41',
          complete: false,
        }),
      )
    // Rows far from the top do not load anything.
    s.send(Message.ScrolledThread({ id: 'first:1', first: 30 }))
    expect(pendingBefore()).toEqual([])
    // Near the top: one request for the page before the oldest message,
    // and repeated scroll events while it loads add nothing.
    s.send(Message.ScrolledThread({ id: 'first:1', first: 2 }))
      .keepPending(LoadHistory)
      .send(Message.ScrolledThread({ id: 'first:1', first: 0 }))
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
    s.send(Message.ScrolledThread({ id: 'first:1', first: 0 }))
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
    s.send(Message.ScrolledThread({ id: 'first:1', first: 0 }))
    expect(pendingBefore()).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a failed older page can be retried by scrolling again', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(signedIn)
      .send(Message.ClickedChat({ id: 'first:1' }))
      .resolve(
        LoadHistory,
        Message.LoadedHistory({
          id: 'first:1',
          lines: [{ id: '7', text: 'hi', mine: true, time: '09:00' }],
          oldestId: '7',
        }),
      )
      .send(Message.ScrolledThread({ id: 'first:1', first: 0 }))
      .resolve(LoadHistory, Message.FailedOlderHistory({ id: 'first:1' }))
    expect(s.model.faces.find(item => item.id === 'first:1')?.older).toBe(
      'Idle',
    )
    s.send(Message.ScrolledThread({ id: 'first:1', first: 0 }))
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
      .resolve(
        LoadHistory,
        Message.LoadedHistory({ id: 'first:1', lines: newest, oldestId: '41' }),
      )
      .send(Message.ScrolledThread({ id: 'first:1', first: 0 }))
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
    s.send(Message.ScrolledThread({ id: 'first:1', first: 0 }))
    expect(s.pending).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('startup keeps the loading view until restore, then shows chats or login', () => {
  Effect.gen(function* () {
    const present = Message.CompletedLoadAppCredentials({
      credentials: {
        _tag: 'Present',
        apiId: '12345',
        apiHash: Redacted.make('0123456789abcdef0123456789abcdef'),
      },
    })
    const restored = yield* Story.make(App, {})
    restored
      .given(UiStruct.evolve(initialModel, { starting: true }))
      .send(present)
    expect(restored.model.starting).toBe(true)
    restored.resolve(Restore, Message.CompletedRestore({ accounts: [first] }))
    expect(restored.model.starting).toBe(false)
    expect(restored.model.login._tag).toBe('Closed')

    const empty = yield* Story.make(App, {})
    empty.given(UiStruct.evolve(initialModel, { starting: true })).send(present)
    empty.resolve(Restore, Message.CompletedRestore({ accounts: [] }))
    expect(empty.model.starting).toBe(false)
    // No saved session: the QR login starts behind the login card.
    empty.resolve(
      BeginLogin,
      Message.FailedAuthenticate({ error: 'offline', sourceId: '' }),
    )

    const manual = yield* Story.make(App, {})
    manual.given(UiStruct.evolve(initialModel, { starting: true })).send(
      Message.CompletedLoadAppCredentials({
        credentials: { _tag: 'Absent' },
      }),
    )
    expect(manual.model.starting).toBe(false)
  }).pipe(Effect.scoped, Effect.runSync)
})
