// The page loads main.ts first, which loads attachMenu.ts (they import each
// other): so does this test.
import './main'
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { attachEntries } from './attachMenu'
import type { StoredFace } from './chatFace'
import { EmojiField } from './emojiField'
import type { Chat } from './generated/core'
import { SwipeGestures } from './gestures'
import { App, Message, type Model, backMessage, initialModel } from './main'
import { RecordButton } from './recordButton'

const face = (id: string): StoredFace => ({
  id,
  time: '12:00',
  preview: 'hi',
  unread: 0,
  receipt: 'none',
  lines: [],
  history: 'Loaded',
})

const ann = { id: 'a:1', title: 'Ann', kind: 'Dialog' } satisfies Chat
const team = { id: 'a:2', title: 'Team', kind: 'Group' } satisfies Chat

const openIn = (
  chat: Chat,
  network: 'telegram' | 'whatsapp' | 'tiktok' | 'x' = 'telegram',
): Model =>
  UiStruct.evolve(initialModel, {
    login: { _tag: 'Closed' },
    accounts: [{ id: 'a', title: 'Me', network, chats: [ann, team] }],
    selectedAccountId: 'a',
    connection: { a: 'Ready' },
    maybeOpenChatId: Option.some(chat.id),
    faces: [face('a:1'), face('a:2')],
  })

const keys = (model: Model, chat: Chat) =>
  attachEntries(model, chat).map(({ key }) => key)

test('entries show only where the chat takes them, in one order', () => {
  expect(keys(openIn(team), team)).toEqual([
    'photo',
    'camera',
    'file',
    'music',
    'poll',
    'location',
    'contact',
  ])
  // Telegram takes no polls in a private chat; WhatsApp does.
  expect(keys(openIn(ann), ann)).toEqual([
    'photo',
    'camera',
    'file',
    'music',
    'location',
    'contact',
  ])
  expect(keys(openIn(ann, 'whatsapp'), ann)).toContain('poll')
  // TikTok's client sends text alone: no photos, files or polls, and a
  // place goes there as a map link.
  expect(keys(openIn(team, 'tiktok'), team)).toEqual(['location'])
  // X takes photos and videos, and no other file.
  expect(keys(openIn(ann, 'x'), ann)).toEqual(['photo', 'camera', 'location'])
})

test('the paper clip opens and closes the menu, and Back closes it', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(openIn(team)).send(Message.ClickedAttach())
    expect(s.model.attachMenu).toEqual(Option.some('a:2'))
    expect(backMessage(s.model)).toEqual(
      Option.some(Message.ClosedAttachMenu()),
    )
    s.send(Message.ClickedAttach())
    expect(s.model.attachMenu).toEqual(Option.none())
  }).pipe(Effect.scoped, Effect.runSync)
})

test('Poll closes the menu and opens the new-poll dialog', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(openIn(team))
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .click(HtmlLocator.role('button', { name: 'Attach' }))
      .expect(HtmlLocator.label('Photo or video'))
      .toExist()
      .expect(HtmlLocator.label('File'))
      .toExist()
      .click(HtmlLocator.role('menuitem', { name: 'Poll' }))
      .expect(HtmlLocator.role('dialog', { name: 'New poll' }))
      .toExist()
      .expect(HtmlLocator.role('menu', { name: 'Attach menu' }))
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})
