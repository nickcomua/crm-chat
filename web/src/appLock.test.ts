import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Redacted from 'effect/Redacted'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { beforeEach, expect, test } from 'vitest'

import { StoreLock, TryLock, restoredLock } from './appLock'
import type { StoredLock } from './appLockSchema'
import { type ChatLine, LiveEvent } from './chatFace'
// main.ts first: the page's modules import each other.
import { App, Message, type Model, backMessage, initialModel } from './main'
import { hashOf, newCode, newHashes, plainCode, waitAfter } from './pinHash'

const stored: StoredLock = {
  salt: 's',
  hash: 'h',
  recovery: 'r',
  rounds: 1,
  idle: 5,
  fingerprint: true,
  wrong: 0,
  waitUntil: 0,
}

const signedIn: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [
    {
      id: 'a',
      title: 'Me',
      network: 'telegram',
      chats: [{ id: 'a:b', title: 'B', kind: 'Dialog' }],
    },
  ],
})

const locked: Model = {
  ...signedIn,
  settingsOpen: true,
  appLock: {
    ...signedIn.appLock,
    stored: Option.some(stored),
    locked: true,
    canFingerprint: true,
  },
}

const story = (model: Model, steps: (s: Story.Steps<typeof App>) => void) =>
  steps(Story.start(App, {}).given(model))

beforeEach(() => localStorage.clear())

test('a PIN and its code are kept as hashes only', async () => {
  const code = newCode()
  expect(code).toMatch(/^([A-Z2-9]{4}-){4}[A-Z2-9]{4}$/)
  const kept = await newHashes('2468', code)
  expect(JSON.stringify(kept)).not.toContain('2468')
  expect(await hashOf('2468', kept.salt, kept.rounds)).toBe(kept.hash)
  expect(await hashOf('2469', kept.salt, kept.rounds)).not.toBe(kept.hash)
  expect(
    await hashOf(plainCode(code.toLowerCase()), kept.salt, kept.rounds),
  ).toBe(kept.recovery)
}, 60_000)

test('the wait grows with each wrong try and ends at an hour', () => {
  expect([4, 5, 6, 7].map(waitAfter)).toEqual([0, 30_000, 60_000, 120_000])
  expect(waitAfter(100)).toBe(3_600_000)
})

test('a kept lock shuts the app at the start, one that cannot be read too', () => {
  expect(restoredLock().locked).toBe(false)
  localStorage.setItem('crm-chat.lock', JSON.stringify(stored))
  expect(restoredLock()).toMatchObject({ locked: true, broken: false })
  localStorage.setItem('crm-chat.lock', '{')
  expect(restoredLock()).toMatchObject({ locked: true, broken: true })
})

test('only the right PIN opens it; five wrong ones make the next wait', () => {
  story(locked, s => {
    const tries = (right: boolean) =>
      s
        .send(
          Message.UpdatedLockField({
            field: 'entry',
            value: Redacted.make('1111'),
          }),
        )
        .send(Message.TriedLock())
        .resolve(
          TryLock,
          Message.AnsweredLock({ right, at: 1000, waits: false }),
        )
        .resolve(StoreLock, Message.CompletedQuietly())
    for (let wrong = 1; wrong <= 5; wrong += 1) {
      tries(false)
      expect(s.model.appLock.locked).toBe(true)
      expect(Redacted.value(s.model.appLock.entry)).toBe('')
    }
    expect(Option.getOrThrow(s.model.appLock.stored)).toMatchObject({
      wrong: 5,
      waitUntil: 31_000,
    })
    tries(true)
    expect(s.model.appLock.locked).toBe(false)
    expect(Option.getOrThrow(s.model.appLock.stored).wrong).toBe(0)
  })
})

test('the recovery code opens the app and takes the lock away', () => {
  story(locked, s => {
    s.send(Message.ToggledRecovery())
      .send(
        Message.UpdatedLockField({
          field: 'entry',
          value: Redacted.make('ABCD'),
        }),
      )
      .send(Message.TriedLock())
    expect(s.pending.at(-1)?.command.args).toMatchObject({ recovery: true })
    s.resolve(
      TryLock,
      Message.AnsweredLock({ right: true, at: 1, waits: false }),
    )
    expect(s.model.appLock.locked).toBe(false)
    expect(Option.isNone(s.model.appLock.stored)).toBe(true)
    expect(s.model.accounts).toHaveLength(1)
  })
})

test('a fingerprint opens it only where the person chose that', () => {
  story(locked, s => {
    s.send(Message.AnsweredFingerprint({ passed: false }))
    expect(s.model.appLock.locked).toBe(true)
    s.send(Message.AnsweredFingerprint({ passed: true }))
    expect(s.model.appLock.locked).toBe(false)
  })
  const without: Model = {
    ...locked,
    appLock: {
      ...locked.appLock,
      stored: Option.some({ ...stored, fingerprint: false }),
    },
  }
  story(without, s => {
    s.send(Message.AnsweredFingerprint({ passed: true }))
    expect(s.model.appLock.locked).toBe(true)
  })
})

test('nothing of the app is reached behind the lock', () => {
  expect(Option.isNone(backMessage(locked))).toBe(true)
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(locked)
      .expect(HtmlLocator.role('dialog', { name: 'App locked' }))
      .toHaveText(/Forgot the PIN/)
  }).pipe(Effect.scoped, Effect.runSync)
})

const line = (id: string): ChatLine => ({
  id,
  text: 'Hello',
  time: '10:00',
  date: 1,
  mine: false,
})

test('nothing is read behind the lock; the open chat is once it opens', () => {
  const behind: Model = {
    ...locked,
    fixturePreview: false,
    selectedAccountId: 'a',
    maybeOpenChatId: Option.some('a:b'),
    faces: [
      {
        id: 'a:b',
        time: '10:00',
        preview: 'Hello',
        unread: 0,
        receipt: 'none',
        lines: [line('1')],
      },
    ],
  }
  story(behind, s => {
    const reads = () =>
      s.pending
        .filter(({ command }) => command.name === 'MarkRead')
        .map(({ command }): unknown => command.args)
    s.send(
      Message.ReceivedLive({
        accountId: 'a',
        events: [LiveEvent.NewLine({ chatId: 'a:b', line: line('2') })],
      }),
    )
    expect(reads()).toEqual([])
    s.send(Message.AnsweredFingerprint({ passed: true }))
    expect(reads()).toMatchObject([{ chatId: 'a:b', messageIds: ['1', '2'] }])
  })
})

test('leaving the app shuts it, at once or when back too late', () => {
  const open = (idle: number): Model => ({
    ...locked,
    appLock: {
      ...locked.appLock,
      locked: false,
      stored: Option.some({ ...stored, idle }),
    },
  })
  const leaves = (idle: number, back?: number) => {
    let shut = false
    story(open(idle), s => {
      s.send(Message.ChangedVisibility({ visible: false, at: 1000 }))
      if (back !== undefined) {
        s.send(Message.ChangedVisibility({ visible: true, at: 1000 + back }))
      }
      shut = s.model.appLock.locked
    })
    return shut
  }
  expect(leaves(0)).toBe(true)
  expect(leaves(5)).toBe(false)
  expect(leaves(5, 60_000)).toBe(false)
  expect(leaves(5, 300_000)).toBe(true)
  expect(leaves(-1, 300_000_000)).toBe(false)
})
