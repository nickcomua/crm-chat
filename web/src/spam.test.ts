import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { CallAccount } from './accountPanel'
import { EmojiField } from './emojiField'
import { SwipeGestures } from './gestures'
// main.ts first: the page's modules import each other.
import { App, Message, type Model, initialModel } from './main'
import { RecordButton } from './recordButton'
import { ReportSpam } from './spam'
import { decodeFace } from './telegram'

const account = (network: 'googlemessages' | 'whatsapp') => ({
  id: 'g',
  title: 'Phone',
  network,
  chats: [
    { id: 'g:1', title: 'Rita', kind: 'Dialog' as const },
    { id: 'g:2', title: 'Prizes', kind: 'Group' as const },
  ],
})

const seeded: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [account('googlemessages')],
  faces: ['g:1', 'g:2'].flatMap(id =>
    decodeFace({ id, text: 'Hi', date: 1, unread: 0 }).map(face => ({
      ...face,
      history: 'Loaded' as const,
    })),
  ),
  selectedAccountId: 'g',
  maybeOpenChatId: Option.some('g:1'),
  connection: { g: 'Ready' },
})

const reported = { accountId: 'g', chatId: 'g:1' }

test('a chat is reported once A says so, and leaves the list then', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(seeded).send(Message.ClickedReportSpam({ chatId: 'g:1' }))
    s.send(Message.ConfirmedReportSpam())
    // On its way: closing takes nothing back.
    s.keepPending(ReportSpam).send(Message.ClosedReportSpam())
    expect(Option.isSome(s.model.reportingSpam)).toBe(true)
    s.resolve(ReportSpam, Message.ReportedSpam(reported))
    expect(Option.isNone(s.model.reportingSpam)).toBe(true)
    expect(s.model.accounts[0]?.chats.map(chat => chat.id)).toEqual(['g:2'])
    expect(Option.isNone(s.model.maybeOpenChatId)).toBe(true)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a refused report says why, and the chat stays', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(seeded)
      .send(Message.ClickedReportSpam({ chatId: 'g:1' }))
      .send(Message.ConfirmedReportSpam())
    s.resolve(
      ReportSpam,
      Message.FailedReportSpam({ chatId: 'g:1', error: 'No phone' }),
    )
    expect(Option.getOrThrow(s.model.reportingSpam).note).toBe('No phone')
    expect(s.model.accounts[0]?.chats.length).toBe(2)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('spam is let go from the account settings, and the list asked for anew', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(seeded)
      .send(Message.ClickedAccountSettings({ accountId: 'g' }))
      .send(Message.OpenedAccountPage({ page: 'Spam' }))
    const answer = (command: string, value: unknown) =>
      s.resolve(
        CallAccount,
        Message.CompletedAccountCall({ accountId: 'g', command, value }),
      )
    answer('spam_chats', [{ id: 'g:9', title: 'Prizes', text: 'You won' }])
    expect(
      Option.getOrThrow(Option.getOrThrow(s.model.accountPanel).spam),
    ).toEqual([{ id: 'g:9', title: 'Prizes', text: 'You won' }])
    s.send(
      Message.AskedAccountCall({
        command: 'not_spam',
        args: { chatId: 'g:9' },
        questions: [],
        act: '',
      }),
    )
    answer('not_spam', null)
    answer('spam_chats', [])
    expect(
      Option.getOrThrow(Option.getOrThrow(s.model.accountPanel).spam),
    ).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the menu reports only where the network takes reports', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    const line = HtmlLocator.role('button', { name: 'Block and report' })
    s.given({ ...seeded, headerMenuOpen: true })
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(line)
      .toExist()
      .click(line)
      .expect(HtmlLocator.role('dialog', { name: 'Block and report' }))
      .toExist()
    s.given({
      ...seeded,
      headerMenuOpen: true,
      accounts: [account('whatsapp')],
    })
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(line)
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})
