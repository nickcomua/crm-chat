import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Locator } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { LoadBots } from './botCalls'
import { ChangeChat, DeleteChat, SetAutoDelete } from './commands'
import { EmojiField } from './emojiField'
import { fixtureChats, fixtureFaces } from './fixture'
import { SwipeGestures } from './gestures'
import { Login } from './login'
import {
  APP_EVENT,
  App,
  BACK_EVENT,
  LoadPresence,
  Message,
  backMessage,
  initialModel,
} from './main'
import { RecordButton } from './recordButton'
import { WatchThread } from './threadWatch'

const nth = (locator: Locator.Locator, index: number): Locator.Locator =>
  Locator.make(`${locator.description}[${index}]`, root => {
    const found = Locator.all(root, locator)[index]
    return found === undefined ? [] : [found]
  })

const signedIn = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [
    {
      id: 'preview',
      title: 'You',
      network: 'telegram',
      chats: [...fixtureChats],
    },
  ],
  selectedAccountId: 'preview',
  faces: fixtureFaces(),
})

test('opens a fixture chat, shows a caption, and returns with back', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(signedIn)
      .expect(HtmlLocator.role('button', { name: 'Menu' }))
      .toExist()
      .expect(HtmlLocator.role('button', { name: 'Back' }))
      .toBeAbsent()
      .expect(HtmlLocator.role('listitem'))
      .toHaveCount(12)
      .expect(nth(HtmlLocator.role('listitem'), 0))
      .toHaveText(/Ada/)
      .expect(nth(HtmlLocator.role('listitem'), 0))
      .toHaveText(/Bring the notes\./)
      .expect(HtmlLocator.role('img', { name: 'Read' }))
      .toExist()
      .expect(nth(HtmlLocator.role('listitem'), 1))
      .toHaveText(/3/)
      .expect(HtmlLocator.role('region', { name: 'Open chat' }))
      .toHaveText(/Select a chat/)
      .click(nth(HtmlLocator.role('listitem'), 0))
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '#0' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .resolve(LoadPresence, Message.CompletedQuietly())
      .resolve(LoadBots, Message.CompletedQuietly())
      .expect(HtmlLocator.role('region', { name: 'Open chat' }))
      .toHaveText(/See you at the station\./)
      .expect(HtmlLocator.role('region', { name: 'Open chat' }))
      .toHaveText(/Station sketch/)
      .expect(HtmlLocator.role('textbox', { name: 'Message' }))
      .toExist()
      .expect(HtmlLocator.role('button', { name: 'Emoji' }))
      .toExist()
      .expect(HtmlLocator.label('Attach'))
      .toExist()
      .expect(HtmlLocator.role('button', { name: 'Record voice message' }))
      .toExist()
      .expect(HtmlLocator.role('button', { name: 'Search' }))
      .toExist()
      // No network's client here calls, so nothing offers to.
      .expect(HtmlLocator.role('button', { name: 'Call' }))
      .toBeAbsent()
      .expect(HtmlLocator.role('button', { name: 'Back' }))
      .toExist()
    expect(
      Locator.textOf(s.get(HtmlLocator.role('region', { name: 'Open chat' }))),
    ).not.toContain('☎')
    s.click(HtmlLocator.role('button', { name: 'Back' }))
      .expect(HtmlLocator.role('button', { name: 'Back' }))
      .toBeAbsent()
      .expect(HtmlLocator.role('region', { name: 'Open chat' }))
      .toHaveText(/Select a chat/)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('opens the menu and the more flyout', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(signedIn)
      .expect(HtmlLocator.role('menu', { name: 'Menu' }))
      .toBeAbsent()
      .click(HtmlLocator.role('button', { name: 'Menu' }))
      .expect(HtmlLocator.role('menu', { name: 'Menu' }))
      .toHaveText(/Saved messages/)
      .expect(HtmlLocator.role('button', { name: 'Accounts' }))
      .toExist()
      // No account to switch to: all of them are under Accounts.
      .expect(HtmlLocator.role('button', { name: 'Add account' }))
      .toBeAbsent()
      // Its last line says which build this is.
      .expect(HtmlLocator.label('Build'))
      .toHaveText('crm-chat test')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the open chat menu mutes, sets auto-delete and deletes the chat in Telegram', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(signedIn)
      .click(nth(HtmlLocator.role('listitem'), 0))
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '#0' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .resolve(LoadPresence, Message.CompletedQuietly())
      .resolve(LoadBots, Message.CompletedQuietly())
      .click(HtmlLocator.role('button', { name: 'Chat menu' }))
      .click(HtmlLocator.role('button', { name: 'Auto-delete' }))
      .click(HtmlLocator.role('menuitemradio', { name: '1 week' }))
      .resolve(SetAutoDelete, Message.CompletedQuietly())
      .click(HtmlLocator.role('button', { name: 'Chat menu' }))
      .expect(HtmlLocator.role('menu', { name: 'Chat menu' }))
      .toHaveText(/1 week/)
      .click(HtmlLocator.role('menuitem', { name: 'Mute' }))
      .click(HtmlLocator.role('menuitem', { name: 'Until unmuted' }))
      .resolve(ChangeChat, Message.CompletedQuietly())
      .expect(nth(HtmlLocator.role('listitem'), 0))
      .toHaveText(/Muted/)
      .click(HtmlLocator.role('button', { name: 'Chat menu' }))
      .click(HtmlLocator.role('menuitem', { name: 'Mute' }))
      .expect(HtmlLocator.role('menuitem', { name: 'Unmute' }))
      .toExist()
      .click(HtmlLocator.role('button', { name: 'Delete chat' }))
      .expect(HtmlLocator.role('dialog', { name: 'Delete chat' }))
      .toHaveText(/Are you sure you want to delete the chat with/)
      .click(HtmlLocator.role('button', { name: 'Delete chat' }))
    // The chat leaves the list once Telegram has deleted it.
    const chatId = String(
      Object(s.pending.find(item => item.command.name === 'DeleteChat')).command
        .args.chatId,
    )
    s.expect(HtmlLocator.role('dialog', { name: 'Delete chat' }))
      .toBeAbsent()
      .expect(HtmlLocator.role('button', { name: 'Chat menu' }))
      .toExist()
      .resolve(
        DeleteChat,
        Message.DeletedChat({ accountId: 'preview', chatId }),
      )
      .expect(HtmlLocator.role('listitem'))
      .toHaveCount(11)
      .expect(HtmlLocator.role('region', { name: 'Open chat' }))
      .toHaveText(/Select a chat/)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a channel thread has no composer', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(signedIn, {
        maybeOpenChatId: Option.some('announcements'),
      }),
    )
      .expectMount(SwipeGestures({ back: true, reply: false }))
      .expectMount(WatchThread({ first: '#0' }))
      .expect(HtmlLocator.role('region', { name: 'Open chat' }))
      .toHaveText(/Replies are off/)
      .expect(HtmlLocator.role('textbox', { name: 'Message' }))
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('search hides chats that do not match', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(signedIn)
      .type(HtmlLocator.role('searchbox', { name: 'Search chats' }), 'Ada')
      .expect(HtmlLocator.role('listitem'))
      .toHaveCount(1)
      .expect(nth(HtmlLocator.role('listitem'), 0))
      .toHaveText(/Ada/)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the Groups folder shows only groups', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(signedIn)
      .expect(HtmlLocator.role('tab', { name: 'All' }))
      .toExist()
      .click(HtmlLocator.role('tab', { name: 'Groups' }))
      .expect(HtmlLocator.role('listitem'))
      .toHaveCount(4)
      .expect(HtmlLocator.role('region', { name: 'Chats' }))
      .toHaveText(/Book club/)
      .expect(HtmlLocator.role('region', { name: 'Chats' }))
      .toHaveText(/Ops/)
    const chatsText = Locator.textOf(
      s.get(HtmlLocator.role('region', { name: 'Chats' })),
    )
    expect(chatsText).not.toContain('Ada')
    expect(chatsText).not.toContain('Announcements')
  }).pipe(Effect.scoped, Effect.runSync)
})

// The Android app's WebView never hides the page, so the app says when it
// goes to the background and comes back (MainActivity.kt).
test('the Android app going away and back hides and shows the page', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    // Online status follows: the account is offline while the app is away.
    const online = () =>
      s.subscriptions.filter(key => key.startsWith('online:'))
    s.given(signedIn)
    expect(online()).toEqual([String.raw`online:"preview\u0000true"`])
    s.fireCustomEvent(APP_EVENT, { detail: false })
    expect(online()).toEqual([String.raw`online:"preview\u0000false"`])
    s.fireCustomEvent(APP_EVENT, { detail: true })
    expect(online()).toEqual([String.raw`online:"preview\u0000true"`])
  }).pipe(Effect.scoped, Effect.runSync)
})

// Back as the Android app sends it (MainActivity.kt): a cancelable event on
// the document. It closes the topmost thing open, one at a time.
test('Back closes the topmost menu, then the open chat, then the search', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(signedIn)
      .click(HtmlLocator.role('button', { name: 'Menu' }))
      .expect(HtmlLocator.role('menu', { name: 'Menu' }))
      .toExist()
      .fireCustomEvent(BACK_EVENT)
      .expect(HtmlLocator.role('menu', { name: 'Menu' }))
      .toBeAbsent()
      .click(nth(HtmlLocator.role('listitem'), 0))
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '#0' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .resolve(LoadPresence, Message.CompletedQuietly())
      .resolve(LoadBots, Message.CompletedQuietly())
      .click(HtmlLocator.role('button', { name: 'Chat menu' }))
      .fireCustomEvent(BACK_EVENT)
      .expect(HtmlLocator.role('menu', { name: 'Chat menu' }))
      .toBeAbsent()
      .expect(HtmlLocator.role('button', { name: 'Back' }))
      .toExist()
      .fireCustomEvent(BACK_EVENT)
      .expect(HtmlLocator.role('button', { name: 'Back' }))
      .toBeAbsent()
      .expect(HtmlLocator.role('region', { name: 'Open chat' }))
      .toHaveText(/Select a chat/)
      .type(HtmlLocator.role('searchbox', { name: 'Search chats' }), 'Ada')
      .expect(HtmlLocator.role('listitem'))
      .toHaveCount(1)
      .fireCustomEvent(BACK_EVENT)
      .expect(HtmlLocator.role('listitem'))
      .toHaveCount(12)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('Back closes the viewer before the chat, and is not taken with nothing open', () => {
  const chat = UiStruct.evolve(signedIn, {
    maybeOpenChatId: Option.some('ada'),
  })
  expect(
    backMessage(
      UiStruct.evolve(chat, {
        viewer: Option.some({ chatId: 'ada', messageId: '1' }),
      }),
    ),
  ).toEqual(Option.some(Message.ClosedViewer()))
  expect(
    backMessage(
      UiStruct.evolve(chat, {
        recording: Option.some({
          kind: 'Voice' as const,
          send: false,
          elapsed: 1,
          levels: [],
          held: false,
          cancelling: false,
          front: true,
          cameras: 0,
        }),
      }),
    ),
  ).toEqual(Option.some(Message.ClickedCancelRecording()))
  expect(backMessage(chat)).toEqual(Option.some(Message.ClickedBack()))
  // The chat list with nothing open: Android does its own Back.
  expect(backMessage(signedIn)).toEqual(Option.none())
  // Still loading the saved session.
  expect(backMessage(UiStruct.evolve(signedIn, { starting: true }))).toEqual(
    Option.none(),
  )
})

test('Back on the login card is its Cancel, while the card shows one', () => {
  // The first login, nothing to go back to.
  expect(backMessage(initialModel)).toEqual(Option.none())
  // A QR login under way: Cancel goes back to the phone form.
  expect(
    backMessage(
      UiStruct.evolve(initialModel, {
        login: Login.Qr({ id: 'login', image: '' }),
      }),
    ),
  ).toEqual(Option.some(Message.ClickedCancel()))
  // Adding an account while signed in.
  expect(
    backMessage(UiStruct.evolve(signedIn, { login: Login.Editing() })),
  ).toEqual(Option.some(Message.ClickedCancel()))
  // The country list closes first.
  expect(
    backMessage(UiStruct.evolve(initialModel, { countryOpen: true })),
  ).toEqual(Option.some(Message.ClickedCountry()))
})
