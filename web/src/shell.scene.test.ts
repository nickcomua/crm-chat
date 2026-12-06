import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Locator } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { fixtureChats, fixtureFaces } from './fixture'
import { App, LoadPresence, Message, initialModel } from './main'

const nth = (locator: Locator.Locator, index: number): Locator.Locator =>
  Locator.make(`${locator.description}[${index}]`, root => {
    const found = Locator.all(root, locator)[index]
    return found === undefined ? [] : [found]
  })

const signedIn = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [{ id: 'preview', title: 'You', chats: [...fixtureChats] }],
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
      .resolve(LoadPresence, Message.CompletedQuietly())
      .expect(HtmlLocator.role('region', { name: 'Open chat' }))
      .toHaveText(/See you at the station\./)
      .expect(HtmlLocator.role('region', { name: 'Open chat' }))
      .toHaveText(/Station sketch/)
      .expect(HtmlLocator.role('textbox', { name: 'Message' }))
      .toExist()
      .expect(HtmlLocator.role('button', { name: 'Emoji' }))
      .toExist()
      .expect(HtmlLocator.role('button', { name: 'Attach' }))
      .toExist()
      .expect(HtmlLocator.role('button', { name: 'Voice message' }))
      .toExist()
      .expect(HtmlLocator.role('button', { name: 'Search' }))
      .toExist()
      .expect(HtmlLocator.role('button', { name: 'Call' }))
      .toExist()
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
      .expect(HtmlLocator.role('button', { name: 'Add account' }))
      .toExist()
      .click(HtmlLocator.role('button', { name: 'More' }))
      .expect(HtmlLocator.role('menu', { name: 'More menu' }))
      .toHaveText(/About this build/)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('mute, auto-delete, and delete stay in the open chat menu', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(signedIn)
      .click(nth(HtmlLocator.role('listitem'), 0))
      .resolve(LoadPresence, Message.CompletedQuietly())
      .click(HtmlLocator.role('button', { name: 'Chat menu' }))
      .click(HtmlLocator.role('button', { name: 'Auto-delete' }))
      .click(HtmlLocator.role('button', { name: '1 week' }))
      .click(HtmlLocator.role('button', { name: 'Chat menu' }))
      .expect(HtmlLocator.role('menu', { name: 'Chat menu' }))
      .toHaveText(/1 week/)
      .click(HtmlLocator.role('button', { name: 'Mute' }))
      .expect(nth(HtmlLocator.role('listitem'), 0))
      .toHaveText(/Muted/)
      .click(HtmlLocator.role('button', { name: 'Chat menu' }))
      .expect(HtmlLocator.role('button', { name: 'Unmute' }))
      .toExist()
      .click(HtmlLocator.role('button', { name: 'Delete chat' }))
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
      .expect(HtmlLocator.role('region', { name: 'Telegram chats' }))
      .toHaveText(/Book club/)
      .expect(HtmlLocator.role('region', { name: 'Telegram chats' }))
      .toHaveText(/Ops/)
    const chatsText = Locator.textOf(
      s.get(HtmlLocator.role('region', { name: 'Telegram chats' })),
    )
    expect(chatsText).not.toContain('Ada')
    expect(chatsText).not.toContain('Announcements')
  }).pipe(Effect.scoped, Effect.runSync)
})
