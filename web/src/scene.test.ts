import * as Effect from 'effect/Effect'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Locator } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { LoadBots } from './botCalls'
import type { StoredFace } from './chatFace'
import { EmojiField } from './emojiField'
import { SwipeGestures } from './gestures'
import {
  App,
  BeginLogin,
  LoadHistory,
  LoadPresence,
  Message,
  Refresh,
  SubmitAnswer,
  initialModel,
} from './main'
import { StoreRecentCountries } from './phoneForm'
import { RecordButton } from './recordButton'
import { wordless } from './shellView'
import { settleStartLoads } from './startLoads'
import { AuthResult } from './telegram'
import { WatchThread } from './threadWatch'

const nth = (locator: Locator.Locator, index: number): Locator.Locator =>
  Locator.make(`${locator.description}[${index}]`, root => {
    const found = Locator.all(root, locator)[index]
    return found === undefined ? [] : [found]
  })

const account = {
  id: 'one',
  title: 'Ada',
  network: 'telegram',
  chats: [
    { id: 'one:1', title: 'Saved Messages', kind: 'Dialog' },
    { id: 'one:2', title: 'Book club', kind: 'Group' },
    { id: 'one:3', title: 'News', kind: 'Channel' },
  ],
} satisfies typeof import('./telegram').Account.Type

test('phone login requests 2FA then loads distinct chat types', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(initialModel)
      .click(HtmlLocator.role('button', { name: 'Log in by phone number' }))
      .type(
        HtmlLocator.role('textbox', { name: 'Phone number' }),
        '+31612345678',
      )
      .click(HtmlLocator.role('button', { name: 'Next' }))
      .resolve(StoreRecentCountries, Message.CompletedQuietly())
      .resolve(
        BeginLogin,
        Message.SucceededAuthenticate({
          result: AuthResult.Code({ id: 'one' }),
          sourceId: '',
        }),
      )
      .type(HtmlLocator.label('Login code'), '12345')
      .click(HtmlLocator.role('button', { name: 'Continue' }))
      .resolve(
        SubmitAnswer,
        Message.SucceededAuthenticate({
          result: AuthResult.Password({ id: 'one' }),
          sourceId: 'one',
        }),
      )
      .type(HtmlLocator.label('2FA password'), 'test password')
      .click(HtmlLocator.role('button', { name: 'Continue' }))
      .resolve(
        SubmitAnswer,
        Message.SucceededAuthenticate({
          result: AuthResult.Authorized({ account }),
          sourceId: 'one',
        }),
      )
      .resolve(Refresh, Message.SucceededRefresh({ account }))
      .pipe(settleStartLoads)
      .expect(HtmlLocator.role('region', { name: 'Telegram login' }))
      .toBeAbsent()
      .expect(HtmlLocator.role('listitem'))
      .toHaveCount(3)
      .expect(HtmlLocator.role('region', { name: 'Chats' }))
      .toHaveText(/(?:No messages yet.*){3}/s)
      .expect(HtmlLocator.role('region', { name: 'Open chat' }))
      .toHaveText(/Select a chat to start messaging/)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a chat is called empty only where nothing hints at a message in it', () => {
  const none: StoredFace = {
    id: 'a:1',
    time: '',
    preview: '',
    unread: 0,
    receipt: 'none',
    lines: [],
  }
  expect(wordless(none)).toBe('No messages yet')
  expect(wordless({ ...none, date: 0, readInbox: '' })).toBe('No messages yet')
  // Unread, and the network has not told its words since the start.
  expect(wordless({ ...none, unread: 3 })).toBe('New messages')
  expect(wordless({ ...none, unread: 3, time: '12:00' })).toBe('New messages')
  expect(wordless({ ...none, unreadAtLeast: true })).toBe('New messages')
  // A line where there is a time, whatever else is not known.
  for (const dated of [{ time: '12:00' }, { date: 1_798_000_000 }]) {
    expect(wordless({ ...none, ...dated })).toBe('Earlier messages')
  }
  for (const hint of [
    { markedUnread: true },
    { readInbox: '1048576' },
    { readOutbox: '1048576' },
  ]) {
    expect(wordless({ ...none, ...hint })).toBe('')
  }
})

test('opening a chat loads its message history', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(initialModel, {
        login: { _tag: 'Closed' },
        accounts: [account],
        selectedAccountId: 'one',
        faces: [
          {
            id: 'one:1',
            time: '12:00',
            preview: 'Bring the notes.',
            unread: 0,
            receipt: 'none',
            lines: [],
          },
        ],
      }),
    )
      .expect(HtmlLocator.role('region', { name: 'Chats' }))
      .toHaveText(/Bring the notes\./)
      .click(nth(HtmlLocator.role('listitem'), 0))
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(HtmlLocator.role('status', { name: 'Loading messages' }))
      .toExist()
      .resolve(LoadPresence, Message.CompletedQuietly())
      .resolve(LoadBots, Message.CompletedQuietly())
      .resolve(
        LoadHistory,
        Message.LoadedHistory({
          id: 'one:1',
          lines: [
            { text: 'See you at the station.', mine: false, time: '12:04' },
          ],
        }),
      )
      .expectMount(WatchThread({ first: '#0' }))
      .expect(HtmlLocator.role('region', { name: 'Open chat' }))
      .toHaveText(/See you at the station\./)
    expect(
      Locator.textOf(s.get(HtmlLocator.role('region', { name: 'Open chat' }))),
    ).not.toContain('No messages yet')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('QR login displays a scannable image', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(initialModel)
      .click(HtmlLocator.role('button', { name: 'Log in by QR code' }))
      .resolve(
        BeginLogin,
        Message.SucceededAuthenticate({
          result: AuthResult.Qr({
            id: 'one',
            image: 'data:image/png;base64,AAAA',
          }),
          sourceId: '',
        }),
      )
      .expect(HtmlLocator.role('img', { name: 'Telegram login QR code' }))
      .toExist()
      .expect(HtmlLocator.role('button', { name: 'Cancel' }))
      .toExist()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('invalid 2FA answers announce the error and allow another attempt', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(initialModel, {
        login: { _tag: 'Password', id: 'one' },
      }),
    )
      .type(HtmlLocator.label('2FA password'), 'incorrect')
      .click(HtmlLocator.role('button', { name: 'Continue' }))
      .resolve(
        SubmitAnswer,
        Message.FailedAuthenticate({
          sourceId: 'one',
          error: 'The password is incorrect. Try again.',
        }),
      )
      .expect(HtmlLocator.role('alert'))
      .toHaveText(/The password is incorrect/)
      .type(HtmlLocator.label('2FA password'), 'correct')
      .click(HtmlLocator.role('button', { name: 'Continue' }))
      .resolve(
        SubmitAnswer,
        Message.SucceededAuthenticate({
          sourceId: 'one',
          result: AuthResult.Authorized({ account }),
        }),
      )
      .resolve(Refresh, Message.SucceededRefresh({ account }))
      .pipe(settleStartLoads)
      .expect(HtmlLocator.role('alert'))
      .toBeAbsent()
      .expect(HtmlLocator.role('region', { name: 'Chats' }))
      .toExist()
  }).pipe(Effect.scoped, Effect.runSync)
})

// The application ID and hash are built in (telegramApp.ts).
test('the login card asks for no application credentials', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given({ ...initialModel, countryIso: 'NL', countryDial: '31' })
      .expect(HtmlLocator.label('API ID'))
      .toBeAbsent()
      .expect(HtmlLocator.label('API hash'))
      .toBeAbsent()
      .expect(HtmlLocator.role('textbox', { name: 'Phone number' }))
      .toBeAbsent()
      .expect(HtmlLocator.role('checkbox', { name: 'Keep me signed in' }))
      .toBeAbsent()
      .expect(HtmlLocator.role('button', { name: 'Log in by QR code' }))
      .toExist()
      .expect(HtmlLocator.role('button', { name: 'Log in by phone number' }))
      .toExist()
      .click(HtmlLocator.role('button', { name: 'Log in by phone number' }))
      .expect(HtmlLocator.role('button', { name: 'Country' }))
      .toExist()
      .expect(HtmlLocator.role('textbox', { name: 'Phone number' }))
      .toExist()
      .expect(HtmlLocator.role('textbox', { name: 'Country code' }))
      .toHaveValue('+31')
      .expect(HtmlLocator.role('checkbox', { name: 'Keep me signed in' }))
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('startup shows a loading chat list, not the login card', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(UiStruct.evolve(initialModel, { starting: true }))
      .expect(HtmlLocator.role('region', { name: 'Loading chats' }))
      .toExist()
      .expect(HtmlLocator.role('region', { name: 'Telegram login' }))
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})
