// main.ts first: the page's modules import each other.
import './main'
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Locator, Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { plainForward } from './across'
import type { ChatLine, StoredFace } from './chatFace'
import { EmojiField } from './emojiField'
import { ForwardAcross, WatchForward } from './forward'
import { SwipeGestures } from './gestures'
import { App, Message, type Model, initialModel } from './main'
import { RecordButton } from './recordButton'
import { WatchThread } from './threadWatch'

const line = (id: string, text: string): ChatLine => ({
  id,
  text,
  mine: false,
  time: '12:00',
  date: 1_700_000_000,
})

const face = (id: string, lines: ReadonlyArray<ChatLine>): StoredFace => ({
  id,
  time: '12:00',
  preview: 'hi',
  unread: 0,
  receipt: 'none',
  lines: [...lines],
  history: 'Loaded',
})

/** A Telegram and a WhatsApp account, and two messages of Ann's to send on. */
const picking: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [
    {
      id: 'a',
      title: 'Me',
      network: 'telegram',
      chats: [
        { id: 'a:1', title: 'Ann', kind: 'Dialog' },
        { id: 'a:2', title: 'Team', kind: 'Group' },
        { id: 'a:3', title: 'News', kind: 'Channel' },
      ],
    },
    {
      id: 'w',
      title: 'Me',
      network: 'whatsapp',
      chats: [{ id: 'w:1', title: 'Bob', kind: 'Dialog' }],
    },
  ],
  selectedAccountId: 'a',
  connection: { a: 'Ready', w: 'Ready' },
  faces: [
    face('a:1', [line('1048576', 'one'), line('2097152', 'two')]),
    face('a:2', []),
    face('w:1', []),
  ],
  forward: Option.some({
    fromChatId: 'a:1',
    messageIds: ['1048576', '2097152'],
    query: '',
    picked: [],
    how: plainForward,
  }),
})

const jobs = (model: Model) =>
  model.forwards.map(run => [run.job, run.title, run.state])

test('messages go to several chats of several networks, each on its own', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(picking)
      .send(Message.ToggledForwardChat({ chatId: 'a:2' }))
      .send(Message.ToggledForwardChat({ chatId: 'w:1' }))
      .send(Message.ClickedForwardPicked())
    expect(jobs(s.model)).toEqual([
      ['f1', 'Team', 'Sending'],
      ['f2', 'Bob', 'Sending'],
    ])
    // Several chats: none of them opens.
    expect(Option.isNone(s.model.maybeOpenChatId)).toBe(true)
    s.resolve(
      ForwardAcross,
      Message.FinishedForward({ job: 'f1', sent: [], failed: [] }),
    )
      .resolve(WatchForward, Message.GotForwardStage({ job: 'f1' }))
      .resolve(
        ForwardAcross,
        Message.FinishedForward({
          job: 'f2',
          sent: [],
          failed: [{ message: '2097152', error: 'Too large.' }],
        }),
      )
      .resolve(WatchForward, Message.GotForwardStage({ job: 'f2' }))
    expect(jobs(s.model)).toEqual([
      ['f1', 'Team', 'Sent'],
      ['f2', 'Bob', 'Failed'],
    ])
    // Again, only the one that did not go.
    s.send(Message.ClickedRetryForward({ job: 'f2' }))
    expect(s.model.forwards[1]?.lines.map(({ id }) => id)).toEqual(['2097152'])
    s.resolve(
      ForwardAcross,
      Message.FinishedForward({ job: 'f2', sent: [], failed: [] }),
    ).resolve(WatchForward, Message.GotForwardStage({ job: 'f2' }))
    expect(s.model.forwards).toEqual([])
    expect(s.model.notice).toBe('Forwarded to 2 chats')
  }).pipe(Effect.scoped, Effect.runSync)
})

/** A photo with words under it, which hides its sender and them. */
const captioned: Model = UiStruct.evolve(picking, {
  faces: [
    face('a:1', [
      {
        ...line('3145728', 'words'),
        media: {
          kind: 'photo',
          fileId: 3,
          width: 1,
          height: 1,
          duration: 0,
          name: '',
          mime: 'image/jpeg',
          size: 1,
          caption: 'words',
          secret: false,
          spoiler: false,
        },
      },
    ]),
    face('a:2', []),
    face('w:1', []),
  ],
  forward: Option.some({
    fromChatId: 'a:1',
    messageIds: ['3145728'],
    query: '',
    picked: [],
    how: plainForward,
  }),
})

test('the picker offers to hide the sender and captions, and a comment', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    const box = (name: string) => HtmlLocator.role('checkbox', { name })
    s.given(captioned)
      // Captions go only with the sender.
      .click(box('Leave out captions'))
      .expect(box('Hide the sender'))
      .toBeChecked()
      .type(HtmlLocator.role('textbox', { name: 'Comment' }), 'look')
      .expect(HtmlLocator.role('textbox', { name: 'Comment' }))
      .toHaveValue('look')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a comment and what is hidden go along, the comment only once', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const how = { hideSender: true, hideCaption: true, comment: 'look' }
    s.given(captioned)
      .send(Message.ChoseForwardHow({ how }))
      .send(Message.ToggledForwardChat({ chatId: 'w:1' }))
      .send(Message.ClickedForwardPicked())
    expect(s.model.forwards.map(run => run.how)).toEqual([how])
    // The comment went, the photo did not: only the photo goes again.
    s.resolve(
      ForwardAcross,
      Message.FinishedForward({
        job: 'f1',
        sent: [line('9', 'look')],
        failed: [{ message: '3145728', error: 'Too large.' }],
      }),
    ).resolve(WatchForward, Message.GotForwardStage({ job: 'f1' }))
    expect(s.model.forwards.map(run => run.how)).toEqual([
      { ...how, comment: '' },
    ])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the picker lists every account’s chats but channels, and searches them', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    const dialog = HtmlLocator.role('dialog', { name: 'Forward to' })
    const row = (title: string) =>
      HtmlLocator.role('checkbox', { name: `Select ${title}` })
    s.given(picking)
      .expect(dialog)
      .toHaveText(/Ann/)
      .expect(dialog)
      .toHaveText(/Bob/)
      .expect(dialog)
      .toHaveText(/WhatsApp/)
      .expect(row('News'))
      .toBeAbsent()
      .click(HtmlLocator.role('checkbox', { name: 'Select Bob' }))
      // With one picked, a row picks too.
      .click(HtmlLocator.role('button', { name: 'Pick Team' }))
      .expect(HtmlLocator.role('button', { name: 'Forward to 2 chats' }))
      .toExist()
      .type(
        HtmlLocator.role('searchbox', { name: 'Search chats to forward to' }),
        'whatsapp',
      )
      .expect(row('Team'))
      .toBeAbsent()
      .expect(dialog)
      .toHaveText(/Bob/)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the tray says what is on its way, and what did not go and why', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    const from = { accountId: 'a', chatId: 'a:1' }
    const lines = [line('1048576', 'one'), line('2097152', 'two')]
    s.given(
      UiStruct.evolve(picking, {
        forward: Option.none(),
        transfers: { 'a:7': { done: 25, total: 100, upload: false } },
        forwards: [
          {
            job: 'f1',
            from,
            to: { accountId: 'w', chatId: 'w:1' },
            title: 'Bob',
            lines,
            how: plainForward,
            state: 'Sending',
            stage: { done: 1, of: 2, step: 'fetch', file: 7 },
            failed: [],
          },
          {
            job: 'f2',
            from,
            to: { accountId: 'a', chatId: 'a:2' },
            title: 'Team',
            lines,
            how: plainForward,
            state: 'Failed',
            failed: [{ message: '1048576', error: 'Protected.' }],
          },
        ],
      }),
    )
    const tray = HtmlLocator.role('region', { name: 'Forwarding' })
    s.expect(tray)
      .toHaveText(/Getting the file 2 of 2… 25%/)
      .expect(tray)
      .toHaveText(/1 of 2 not sent\. Protected\./)
      .expect(HtmlLocator.role('button', { name: 'Try again: Team' }))
      .toExist()
      .click(HtmlLocator.role('button', { name: 'Dismiss: Team' }))
      .expect(HtmlLocator.role('button', { name: 'Try again: Team' }))
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a forward that does not say whose it was is marked so, with nowhere to go', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(picking, {
        forward: Option.none(),
        maybeOpenChatId: Option.some('w:1'),
        selectedAccountId: 'w',
        faces: [
          face('w:1', [{ ...line('5', 'passed on'), forward: { from: '' } }]),
        ],
      }),
    )
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '5' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(Locator.text('Forwarded', { exact: true }))
      .toExist()
      .expect(HtmlLocator.role('button', { name: /original message/ }))
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})
