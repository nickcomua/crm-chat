import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Locator, Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import {
  type ActivityState,
  type ChatActivity,
  activityLabel,
  engaged,
  expired,
  noActivity,
  received,
  wanted,
  wrote,
} from './activity'
import { LiveEvent } from './chatFace'
import { EmojiField } from './emojiField'
import { SwipeGestures } from './gestures'
// main.ts first: the modules below are parts of it.
import { App, Message, type Model, initialModel } from './main'
import { RecordButton } from './recordButton'

const activity = (
  chatId: string,
  senderId: string,
  name: string,
  action: ChatActivity['action'],
): ChatActivity => ({ chatId, senderId, name, action })

const signedIn: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [
    {
      id: 'a',
      title: 'Me',
      network: 'telegram',
      chats: [
        { id: 'a:1', title: 'Ann', kind: 'Dialog' },
        { id: 'a:2', title: 'Team', kind: 'Group' },
      ],
    },
  ],
  selectedAccountId: 'a',
  connection: { a: 'Ready' },
  faces: [
    {
      id: 'a:1',
      time: '12:00',
      preview: 'hi',
      unread: 0,
      receipt: 'none',
      lines: [],
      order: '10',
      history: 'Loaded',
    },
    {
      id: 'a:2',
      time: '11:00',
      preview: 'standup at 10',
      unread: 0,
      receipt: 'none',
      lines: [],
      order: '9',
    },
  ],
})

const openAnn: Model = UiStruct.evolve(signedIn, {
  maybeOpenChatId: () => Option.some('a:1'),
})

const showing = (state: ActivityState, chatId: string) =>
  (state.chats[chatId] ?? []).map(shown => [shown.senderId, shown.action])

test("someone's activity shows until cancelled, or 6 s unrenewed", () => {
  let state = received(noActivity, activity('a:2', 'user:7', 'Ann', 'Typing'))
  state = received(state, activity('a:2', 'user:8', 'Bob', 'RecordingVoice'))
  expect(showing(state, 'a:2')).toEqual([
    ['user:7', 'Typing'],
    ['user:8', 'RecordingVoice'],
  ])
  // Renewed: a new expiry, in the same place.
  const first = state.chats['a:2']?.[0]?.seq ?? 0
  state = received(state, activity('a:2', 'user:7', '', 'Typing'))
  expect(state.chats['a:2']?.[0]).toMatchObject({
    senderId: 'user:7',
    name: 'Ann',
  })
  expect(state.chats['a:2']?.[0]?.seq).toBeGreaterThan(first)
  // The old expiry finds nothing to take.
  expect(showing(expired(state, 'a:2', 'user:7', first), 'a:2')).toHaveLength(2)
  // Cancelled, and expired: gone, and the chat with them.
  state = received(state, activity('a:2', 'user:8', '', 'Cancel'))
  expect(showing(state, 'a:2')).toEqual([['user:7', 'Typing']])
  const seq = state.chats['a:2']?.[0]?.seq ?? 0
  state = expired(state, 'a:2', 'user:7', seq)
  expect(state.chats).toEqual({})
})

test("a message ends what its writer was doing, and nobody else's", () => {
  let state = received(noActivity, activity('a:2', 'user:7', 'Ann', 'Typing'))
  state = received(state, activity('a:2', 'user:8', 'Bob', 'Typing'))
  expect(showing(wrote(state, 'a:2', 'user:7'), 'a:2')).toEqual([
    ['user:8', 'Typing'],
  ])
  expect(wrote(state, 'a:2', 'user:9')).toBe(state)
  expect(wrote(state, 'a:1', 'user:7')).toBe(state)
  // A private chat has one other person, however the network names them.
  state = received(noActivity, activity('a:1', 'user:1', '', 'Typing'))
  expect(wrote(state, 'a:1', undefined).chats).toEqual({})
})

test('the words are Telegram\'s: "typing…" alone, named in groups', () => {
  const one = received(noActivity, activity('a:1', 'user:1', '', 'Typing'))
  expect(activityLabel(one, 'a:1', false)).toBe('typing…')
  expect(activityLabel(noActivity, 'a:1', false)).toBe('')
  const voice = received(
    noActivity,
    activity('a:1', 'user:1', '', 'RecordingVoice'),
  )
  expect(activityLabel(voice, 'a:1', false)).toBe('recording a voice message…')
  const say = (action: ChatActivity['action']) =>
    activityLabel(
      received(noActivity, activity('a:2', 'user:7', 'Ann', action)),
      'a:2',
      true,
    )
  expect(say('Typing')).toBe('Ann is typing…')
  expect(say('RecordingVideoNote')).toBe('Ann is recording a video message…')
  expect(say('UploadingPhoto')).toBe('Ann is sending a photo…')
  expect(say('ChoosingSticker')).toBe('Ann is choosing a sticker…')
  let group = received(noActivity, activity('a:2', 'user:7', 'Ann', 'Typing'))
  group = received(group, activity('a:2', 'user:8', 'Bob', 'Typing'))
  expect(activityLabel(group, 'a:2', true)).toBe('Ann and Bob are typing…')
  group = received(group, activity('a:2', 'user:9', 'Cy', 'Typing'))
  expect(activityLabel(group, 'a:2', true)).toBe('Ann and 2 others are typing…')
})

test('what this account reports: recording, a sticker, or typing; a pause keeps it engaged', () => {
  const own = {
    accountId: 'a',
    chatId: 'a:1',
    ghost: false,
    recording: undefined,
    stickers: false,
    typing: false,
    drafting: false,
  } as const
  expect(wanted(own)).toBeUndefined()
  expect(wanted({ ...own, typing: true, drafting: true })).toBe('Typing')
  expect(wanted({ ...own, recording: 'Voice', typing: true })).toBe(
    'RecordingVoice',
  )
  expect(wanted({ ...own, recording: 'Video' })).toBe('RecordingVideoNote')
  expect(wanted({ ...own, stickers: true })).toBe('ChoosingSticker')
  // Paused: the draft is saved, nothing to report, still at it.
  expect(wanted({ ...own, drafting: true })).toBeUndefined()
  expect(engaged({ ...own, drafting: true })).toBe('Typing')
})

// Subscription keys, as a Story lists them.
const key = (name: string, ...parts: ReadonlyArray<string>) =>
  `${name}:${JSON.stringify(parts.join('\u0000'))}`

test("others' activity comes live, shows in the header and the row, and expires", () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(openAnn).send(
      Message.ReceivedLive({
        accountId: 'a',
        events: [
          LiveEvent.Activity(activity('a:1', 'user:1', '', 'Typing')),
          LiveEvent.Activity(activity('a:2', 'user:7', 'Ann', 'Typing')),
        ],
      }),
    )
    const expiries = () =>
      s.subscriptions.filter(name => name.startsWith('chat-activity:'))
    expect(expiries()).toEqual([
      key('chat-activity', 'a:1', 'user:1', '1'),
      key('chat-activity', 'a:2', 'user:7', '2'),
    ])
    s.send(
      Message.ExpiredActivity({ chatId: 'a:1', senderId: 'user:1', seq: 1 }),
    )
    expect(expiries()).toEqual([key('chat-activity', 'a:2', 'user:7', '2')])
    s.send(
      Message.ReceivedLive({
        accountId: 'a',
        events: [LiveEvent.Activity(activity('a:2', 'user:7', '', 'Cancel'))],
      }),
    )
    expect(expiries()).toEqual([])
    // A network that does not cancel it: the message does.
    const live = (event: LiveEvent) =>
      s.send(Message.ReceivedLive({ accountId: 'a', events: [event] }))
    live(LiveEvent.Activity(activity('a:2', 'user:7', 'Ann', 'Typing')))
    expect(expiries()).toHaveLength(1)
    const sender = { id: 'user:7', name: 'Ann' }
    const line = { mine: false, text: 'here it is', time: '10:00', sender }
    live(LiveEvent.NewLine({ chatId: 'a:2', line }))
    expect(expiries()).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('"typing…" takes the header\'s status and the row\'s preview, in the accent colour', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    let shown = received(noActivity, activity('a:1', 'user:1', '', 'Typing'))
    shown = received(shown, activity('a:2', 'user:7', 'Bob', 'RecordingVoice'))
    s.given(UiStruct.evolve(openAnn, { activity: () => shown }))
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(HtmlLocator.role('button', { name: 'Chat info' }))
      .toHaveText(/Ann\s*typing…/)
      .expect(HtmlLocator.role('region', { name: 'Chats' }))
      .toHaveText(/Bob is recording a voice message…/)
    // In place of the preview, in the accent colour.
    expect(
      Locator.textOf(s.get(HtmlLocator.role('region', { name: 'Chats' }))),
    ).not.toContain('standup at 10')
    // Ann's row and Team's row, then the open chat's header.
    const status = s.all(Locator.className('tg-activity'))
    expect(status.map(node => Locator.textOf(node))).toEqual([
      'typing…',
      'Bob is recording a voice message…',
      'typing…',
    ])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('typing reports "typing…" once a report lapses, and cancels it once the draft goes', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const own = () =>
      s.subscriptions.filter(name => name.startsWith('chat-action'))
    s.given(openAnn)
    expect(own()).toEqual([])
    s.send(Message.UpdatedDraft({ value: 'hel' }))
    expect(own()).toEqual([key('chat-action', 'a', 'a:1', 'Typing')])
    // Reported: nothing more until it lapses, 5 s on.
    s.send(
      Message.ReportedChatAction({
        accountId: 'a',
        chatId: 'a:1',
        action: 'Typing',
      }),
    ).send(Message.UpdatedDraft({ value: 'hello' }))
    expect(own()).toEqual([key('chat-action-lapse', '1')])
    s.send(Message.LapsedChatAction({ nonce: 1 }))
    expect(own()).toEqual([key('chat-action', 'a', 'a:1', 'Typing')])
    s.send(
      Message.ReportedChatAction({
        accountId: 'a',
        chatId: 'a:1',
        action: 'Typing',
      }),
    )
    // Cleared: the report standing is cancelled.
    s.send(Message.UpdatedDraft({ value: '' }))
    expect(own()).toEqual([
      key('chat-action-lapse', '2'),
      key('chat-action-cancel', '2'),
    ])
    s.send(Message.LapsedChatAction({ nonce: 2 }))
    expect(own()).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('recording reports itself; another chat opened cancels what stands', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const own = () =>
      s.subscriptions.filter(name => name.startsWith('chat-action'))
    const recording = (kind: 'Voice' | 'Video') =>
      Option.some({
        kind,
        send: false,
        elapsed: 1,
        levels: [],
        held: true,
        cancelling: false,
        front: true,
        cameras: 1,
      })
    s.given(UiStruct.evolve(openAnn, { recording: () => recording('Voice') }))
    expect(own()).toEqual([key('chat-action', 'a', 'a:1', 'RecordingVoice')])
    s.given(UiStruct.evolve(openAnn, { recording: () => recording('Video') }))
    expect(own()).toEqual([
      key('chat-action', 'a', 'a:1', 'RecordingVideoNote'),
    ])
    s.given(
      UiStruct.evolve(openAnn, {
        draft: () => 'unsent',
        activity: () => ({
          ...noActivity,
          reported: Option.some({
            accountId: 'a',
            chatId: 'a:2',
            action: 'Typing' as const,
            nonce: 4,
          }),
        }),
      }),
    )
    // Typed in the group, then Ann's chat opened: the group's is cancelled,
    // and Ann's typing reported.
    expect(own()).toEqual([
      key('chat-action-lapse', '4'),
      key('chat-action-cancel', '4'),
      key('chat-action', 'a', 'a:1', 'Typing'),
    ])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('in ghost mode nothing is reported, not even a cancel', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const own = () =>
      s.subscriptions.filter(name => name.startsWith('chat-action'))
    const ghostHere = UiStruct.evolve(openAnn, {
      settings: settings => ({ ...settings, ghostChats: ['a:1'] }),
    })
    s.given(ghostHere).send(Message.UpdatedDraft({ value: 'psst' }))
    expect(own()).toEqual([])
    s.given(
      UiStruct.evolve(ghostHere, {
        recording: () =>
          Option.some({
            kind: 'Voice' as const,
            send: false,
            elapsed: 1,
            levels: [],
            held: true,
            cancelling: false,
            front: true,
            cameras: 1,
          }),
      }),
    )
    expect(own()).toEqual([])
    // Reported before ghost mode went on: it only lapses.
    s.given(
      UiStruct.evolve(ghostHere, {
        activity: () => ({
          ...noActivity,
          reported: Option.some({
            accountId: 'a',
            chatId: 'a:1',
            action: 'Typing' as const,
            nonce: 3,
          }),
        }),
      }),
    )
    expect(own()).toEqual([key('chat-action-lapse', '3')])
    // Everywhere, too.
    s.given(
      UiStruct.evolve(openAnn, {
        draft: () => 'psst',
        settings: settings => ({ ...settings, ghost: true }),
      }),
    )
    expect(own()).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})
