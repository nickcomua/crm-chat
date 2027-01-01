/**
 * What a network's client lacks is not offered in a chat there: a control
 * that can only fail, or find nothing, is worse than none.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { SearchInChat, SearchTelegram } from './commands'
import { EmojiField } from './emojiField'
import { SwipeGestures } from './gestures'
import { App, Message, type Model, initialModel } from './main'
import type { Network } from './networks'
import { LoadGroupMembers } from './people'
import { profileTabs } from './profileView'
import { RecordButton } from './recordButton'
import { WatchThread } from './threadWatch'
import { LeavePlace } from './whoPlace'

const bob = { id: 'user:9', name: 'Bob' }
const team = { id: 'a:2', title: 'Team', kind: 'Group' } as const
const saved = { id: 'a:3', title: 'Saved Messages', kind: 'Saved' } as const

/** The group Team of an account on `network`, open. */
const openOn = (network: Network, extra: Partial<Model> = {}): Model =>
  UiStruct.evolve(initialModel, {
    login: { _tag: 'Closed' },
    accounts: [{ id: 'a', title: 'Me', network, chats: [team, saved] }],
    selectedAccountId: 'a',
    connection: { a: 'Ready' },
    maybeOpenChatId: Option.some('a:2'),
    faces: [
      {
        id: 'a:2',
        order: '20',
        time: '12:00',
        preview: 'Question?',
        unread: 0,
        receipt: 'none',
        history: 'Loaded',
        lines: [
          {
            id: '1048576',
            text: 'Question?',
            mine: false,
            time: '12:00',
            date: 1_700_000_000,
            sender: bob,
          },
        ],
      },
    ],
    ...extra,
  })

/** A shell whose WhatsApp client does not search. */
const noSearch: Partial<Model> = {
  reportedFeatures: [{ network: 'whatsapp', features: ['voice', 'kept'] }],
}

const shown = (model: Model) =>
  Effect.gen(function* () {
    const scene = yield* HtmlScene.make(App, {})
    return scene
      .given(model)
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
  })

test("a chat's Search and Deleted messages are where the client has them", () => {
  Effect.gen(function* () {
    const menu = HtmlLocator.role('button', { name: 'Chat menu' })
    const search = HtmlLocator.role('button', { name: 'Search' })
    const kept = HtmlLocator.role('button', { name: 'Deleted messages' })
    const slack = yield* shown(openOn('slack'))
    slack.expect(search).toExist().click(menu).expect(kept).toBeAbsent()
    const whatsapp = yield* shown(openOn('whatsapp'))
    whatsapp.expect(search).toExist().click(menu).expect(kept).toExist()
    const without = yield* shown(openOn('whatsapp', noSearch))
    without.expect(search).toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('"Messages from" a member is a search, and there only with one', () => {
  Effect.gen(function* () {
    const menu: Partial<Model> = {
      messageMenu: Option.some({
        chatId: 'a:2',
        messageId: '1048576',
        x: 10,
        y: 10,
        actions: Option.none(),
      }),
    }
    const from = HtmlLocator.role('menuitem', { name: 'Messages from Bob' })
    const slack = yield* shown(openOn('slack', menu))
    slack.expect(from).toExist()
    const without = yield* shown(openOn('whatsapp', { ...menu, ...noSearch }))
    without.expect(from).toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a profile lists media, files and links only where the client does', () => {
  expect(profileTabs(openOn('slack'), team)).toContain('files')
  expect(profileTabs(openOn('discord'), team)).toEqual(['members'])
  // Saved Messages by source chat is Telegram's; WhatsApp's has the rest.
  expect(profileTabs(openOn('whatsapp'), saved)).not.toContain('chats')
  expect(profileTabs(openOn('telegram'), saved)[0]).toBe('chats')
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(openOn('discord'))
      .send(Message.ClickedChatInfo({ chatId: 'a:2' }))
      .resolve(LeavePlace, Message.CompletedQuietly())
    // Nothing is asked for that could only fail: only who is in it.
    expect(s.pending.map(item => item.command.name)).toEqual([
      'LoadGroupMembers',
    ])
    s.resolve(
      LoadGroupMembers,
      Message.FailedGroupMembers({ chatId: 'a:2', error: '' }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the search says what it did not look through', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(openOn('whatsapp', noSearch))
      .send(Message.UpdatedQuery({ value: 'invoice' }))
      .send(Message.SearchPaused({ query: 'invoice' }))
    expect(s.pending).toEqual([])
    expect(s.model.search.status).toBe('Done')
    const scene = yield* shown(s.model)
    scene
      .expect(HtmlLocator.role('region', { name: 'Search results' }))
      .toHaveText(/Messages on WhatsApp cannot be searched here yet\./)
  }).pipe(Effect.scoped, Effect.runSync)
})

const results = HtmlLocator.role('region', { name: 'Search results' })
const nothing = {
  accountId: 'a',
  query: 'invoice',
  chats: [],
  messages: [],
}

test('a search of this device alone says so', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(openOn('whatsapp', { headerTool: 'Search' }))
      .send(Message.UpdatedQuery({ value: 'invoice' }))
      .send(Message.SearchPaused({ query: 'invoice' }))
      .resolve(SearchTelegram, Message.FoundChats(nothing))
    const list = yield* shown(s.model)
    list
      .expect(results)
      .toHaveText(
        /On WhatsApp, only the messages on this device are searched\./,
      )
    s.send(Message.UpdatedQuery({ value: '' }))
      .send(Message.UpdatedChatQuery({ value: 'invoice' }))
      .send(Message.ChatSearchPaused({ chatId: 'a:2', query: 'invoice' }))
      .resolve(
        SearchInChat,
        Message.FoundInChat({ chatId: 'a:2', query: 'invoice', lines: [] }),
      )
    const chat = yield* shown(s.model)
    chat
      .expect(HtmlLocator.role('search'))
      .toHaveText(/No results on this device/)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('Discord is searched on Enter, not as one types', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(openOn('discord', { headerTool: 'Search' }))
      .send(Message.UpdatedQuery({ value: 'invoice' }))
      .send(Message.SearchPaused({ query: 'invoice' }))
    expect(s.pending).toEqual([])
    const typed = yield* shown(s.model)
    typed.expect(results).toHaveText(/Press Enter to search Discord\./)
    const enter = Message.SearchPaused({ query: 'invoice', entered: true })
    s.send(enter)
    expect(s.model.search.status).toBe('Loading')
    s.resolve(SearchTelegram, Message.FoundChats(nothing))
    expect(s.model.search.status).toBe('Done')
    // The same search is not asked for twice.
    s.send(enter)
    expect(s.pending).toEqual([])

    // The same in a chat; "from:" someone is one press already.
    const paused = { chatId: 'a:2', query: 'invoice' }
    s.send(Message.UpdatedQuery({ value: '' }))
      .send(Message.UpdatedChatQuery({ value: 'invoice' }))
      .send(Message.ChatSearchPaused(paused))
    expect(s.pending).toEqual([])
    const chat = yield* shown(s.model)
    chat.expect(HtmlLocator.role('search')).toHaveText(/Press Enter/)
    s.send(Message.ChatSearchPaused({ ...paused, entered: true })).resolve(
      SearchInChat,
      Message.FoundInChat({ ...paused, lines: [] }),
    )
    expect(s.model.chatSearch.status).toBe('Done')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a search that failed says so, not that nothing was found', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(openOn('telegram'))
      .send(Message.UpdatedQuery({ value: 'invoice' }))
      .send(Message.SearchPaused({ query: 'invoice' }))
      .resolve(
        SearchTelegram,
        Message.FoundChats({
          accountId: 'a',
          query: 'invoice',
          chats: [],
          messages: [],
          failed: true,
        }),
      )
    expect(s.model.search.failed).toEqual(['a'])
    s.send(Message.UpdatedChatQuery({ value: 'invoice' }))
      .send(Message.ChatSearchPaused({ chatId: 'a:2', query: 'invoice' }))
      .resolve(
        SearchInChat,
        Message.FoundInChat({
          chatId: 'a:2',
          query: 'invoice',
          lines: [],
          failed: true,
        }),
      )
    expect(s.model.chatSearch.status).toBe('Failed')
  }).pipe(Effect.scoped, Effect.runSync)
})
