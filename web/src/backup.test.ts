import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Redacted from 'effect/Redacted'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { CheckBackup, LoadBackupState, RestoreBackup } from './backup'
import type { BackupCheck, BackupState } from './backupSchema'
import type { StoredFace } from './chatFace'
import { EmojiField } from './emojiField'
import { SwipeGestures } from './gestures'
import {
  App,
  LoadHistory,
  Message,
  type Model,
  backMessage,
  initialModel,
} from './main'
import { RecordButton } from './recordButton'
import { WatchThread } from './threadWatch'

const CHAT = 'f:e:7'
const CODE = 'MADE-UP-CODE'

const face = (extra: Partial<StoredFace> = {}): StoredFace => ({
  id: CHAT,
  time: '12:00',
  preview: 'hi',
  unread: 0,
  receipt: 'none',
  lines: [{ id: 'm9', text: 'Hello', mine: false, time: '12:00', date: 9 }],
  oldestId: 'm9',
  history: 'Loaded',
  older: 'Complete',
  ...extra,
})

/** An encrypted Messenger chat, scrolled to where this device's begins. */
const open = (state: BackupState, chat: Partial<StoredFace> = {}): Model =>
  UiStruct.evolve(initialModel, {
    login: () => ({ _tag: 'Closed' as const }),
    accounts: () => [
      {
        id: 'f',
        title: 'Me',
        network: 'messenger' as const,
        chats: [
          { id: CHAT, title: 'Bob', kind: 'Dialog' as const },
          { id: 'f:m:3', title: 'Team', kind: 'Group' as const },
        ],
      },
    ],
    selectedAccountId: () => 'f',
    connection: () => ({ f: 'Ready' as const }),
    maybeOpenChatId: () => Option.some(CHAT),
    faces: () => [face(chat), face({ id: 'f:m:3' })],
    backups: () => ({ f: state }),
  })

const check = (extra: Partial<BackupCheck> = {}): BackupCheck => ({
  pin: true,
  attempts: 8,
  refusal: null,
  ...extra,
})

const dialogOf = (model: Model) => {
  const dialog = Option.getOrUndefined(model.backupDialog)
  if (dialog === undefined) {
    throw new Error('no dialog')
  }
  return dialog
}

const typed = (value: string) =>
  Message.UpdatedBackupSecret({ value: Redacted.make(value) })

const offer = HtmlLocator.role('button', { name: 'Restore earlier messages' })
const dialog = HtmlLocator.role('dialog', { name: 'Restore earlier messages' })

const scene = (
  model: Model,
  run: (s: Effect.Success<ReturnType<typeof makeScene>>) => void,
) =>
  Effect.gen(function* () {
    const s = yield* makeScene()
    s.given(model)
    s.expectMount(SwipeGestures({ back: true, reply: true }))
    const first = model.faces.find(({ id }) =>
      Option.contains(model.maybeOpenChatId, id),
    )?.lines[0]?.id
    if (first !== undefined) {
      s.expectMount(WatchThread({ first }))
    }
    s.expectMount(EmojiField({ text: '' }))
    s.expectMount(RecordButton({}))
    run(s)
  }).pipe(Effect.scoped, Effect.runSync)
const makeScene = () => HtmlScene.make(App, {})

const story = (
  model: Model,
  run: (s: Effect.Success<ReturnType<typeof makeStory>>) => void,
) =>
  Effect.gen(function* () {
    const s = yield* makeStory()
    run(s.given(model))
  }).pipe(Effect.scoped, Effect.runSync)
const makeStory = () => Story.make(App, {})

test('nothing is offered while the client’s switch is off, or once restored', () => {
  for (const state of ['off', 'ready'] as const) {
    scene(open(state), s => s.expect(offer).toBeAbsent())
    scene(open(state, { lines: [], oldestId: undefined }), s =>
      s.expect(offer).toBeAbsent(),
    )
    story(open(state), s => {
      s.send(Message.ClickedRestoreEarlier({ chatId: CHAT }))
      expect(Option.isNone(s.model.backupDialog)).toBe(true)
    })
  }
})

test('an encrypted chat offers it where this device’s messages begin', () => {
  scene(open('missing'), s => s.expect(offer).toExist())
  scene(open('missing', { lines: [], oldestId: undefined }), s =>
    s.expect(offer).toExist(),
  )
  // Older messages may still be on this device.
  scene(open('missing', { older: 'Idle' }), s => s.expect(offer).toBeAbsent())
  scene(open('unfinished'), s =>
    s
      .expect(
        HtmlLocator.role('button', {
          name: 'Finish restoring earlier messages',
        }),
      )
      .toExist(),
  )
  // Not in the mailbox's chats, whose history is Messenger's.
  scene(
    UiStruct.evolve(open('missing'), {
      maybeOpenChatId: () => Option.some('f:m:3'),
    }),
    s => s.expect(offer).toBeAbsent(),
  )
})

test('the chat’s history asks this device whether to offer it', () => {
  story(open('off'), s => {
    const page = { lines: [], older: true }
    s.send(Message.LoadedHistory({ id: CHAT, ...page, complete: true }))
    expect(s.pending.map(item => item.command.name)).toEqual([
      'LoadBackupState',
    ])
    s.resolve(
      LoadBackupState,
      Message.GotBackupState({ accountId: 'f', state: 'missing' }),
    )
    expect(s.model.backups).toEqual({ f: 'missing' })
    s.send(Message.LoadedHistory({ id: 'f:m:3', ...page, complete: true }))
    expect(s.pending).toEqual([])
  })
})

test('the dialog says what it does, and asks nobody as it opens', () => {
  scene(open('missing'), s => {
    s.click(offer)
      .expect(dialog)
      .toHaveText(/adds this app to that backup as one more device/)
      .expect(dialog)
      .toHaveText(/Facebook may log this account out/)
      .expect(HtmlLocator.label('Recovery code'))
      .toHaveAttribute('type', 'password')
      .expect(HtmlLocator.role('button', { name: 'Restore' }))
      .toBeDisabled()
  })
})

test('a recovery code is sent once, and kept nowhere', () => {
  story(open('missing'), s => {
    s.send(Message.ClickedRestoreEarlier({ chatId: CHAT })).send(
      Message.SubmittedBackup(),
    )
    expect(s.pending).toEqual([])
    s.send(typed(CODE))
    expect(JSON.stringify(s.model.backupDialog)).not.toContain(CODE)
    s.send(Message.SubmittedBackup())
    expect(Redacted.value(dialogOf(s.model).secret)).toBe('')
    expect(dialogOf(s.model).busy).toBe('Restoring')
    // A second press, Back and typing do nothing while it runs.
    for (const message of [
      Message.SubmittedBackup(),
      Message.ClosedBackupDialog(),
      typed(CODE),
    ]) {
      s.keepPending(RestoreBackup).send(message)
    }
    expect(s.pending.map(item => item.command.name)).toEqual(['RestoreBackup'])
    expect(Redacted.value(dialogOf(s.model).secret)).toBe('')
    s.resolve(RestoreBackup, Message.RestoredBackup({ accountId: 'f' }))
    expect(Option.isNone(s.model.backupDialog)).toBe(true)
    expect(s.model.backups).toEqual({ f: 'ready' })
    // The chat goes on from its oldest message.
    expect(s.model.faces[0]?.older).toBe('Loading')
    expect(s.pending.map(item => item.command.args)).toEqual([
      { accountId: 'f', chatId: CHAT, before: 'm9' },
    ])
    s.resolve(
      LoadHistory,
      Message.LoadedHistory({
        id: CHAT,
        older: true,
        oldestId: 'm1',
        lines: [{ id: 'm1', text: 'Old', mine: true, time: '11:00', date: 1 }],
      }),
    )
    expect(s.model.faces[0]?.lines.map(line => line.id)).toEqual(['m1', 'm9'])
  })
})

test('a PIN is sent only after a check, and each PIN needs a new one', () => {
  story(open('missing'), s => {
    s.send(Message.ClickedRestoreEarlier({ chatId: CHAT }))
      .send(Message.ChoseBackupMethod({ method: 'pin' }))
      .send(typed('123456'))
      .send(Message.SubmittedBackup())
    expect(s.pending).toEqual([])
    s.send(Message.ClickedBackupCheck()).resolve(
      CheckBackup,
      Message.CheckedBackup({ accountId: 'f', check: check() }),
    )
    s.send(Message.SubmittedBackup())
    expect(s.pending.map(item => item.command.name)).toEqual(['RestoreBackup'])
    const error = 'That PIN is wrong. 7 attempts are left.'
    s.resolve(RestoreBackup, Message.FailedBackup({ accountId: 'f', error }))
    expect(dialogOf(s.model)).toMatchObject({ busy: 'No', error })
    // Only where this device stands is asked, never the PIN again.
    expect(s.pending.map(item => item.command.name)).toEqual([
      'LoadBackupState',
    ])
    s.resolve(
      LoadBackupState,
      Message.GotBackupState({ accountId: 'f', state: 'missing' }),
    )
    s.send(typed('654321')).send(Message.SubmittedBackup())
    expect(s.pending).toEqual([])
  })
})

test('the dialog shows the attempts left, or why a PIN is not taken', () => {
  const pin = HtmlLocator.label('PIN')
  const at = (said: BackupCheck): Model =>
    UiStruct.evolve(open('missing'), {
      backupDialog: () =>
        Option.some({
          accountId: 'f',
          chatId: CHAT,
          method: 'pin' as const,
          secret: Redacted.make(''),
          shown: false,
          busy: 'No' as const,
          check: Option.some(said),
          error: '',
        }),
    })
  scene(at(check()), s =>
    s
      .expect(dialog)
      .toHaveText(/8 PIN attempts are left/)
      .expect(pin)
      .toExist(),
  )
  const refusal = 'Only 3 PIN attempts are left, so the PIN was not sent.'
  scene(at(check({ attempts: 3, refusal })), s =>
    s
      .expect(dialog)
      .toHaveText(/Only 3 PIN attempts/)
      .expect(pin)
      .toBeAbsent(),
  )
})

test('an unfinished restore is finished with nothing typed', () => {
  story(open('unfinished'), s => {
    s.send(Message.ClickedRestoreEarlier({ chatId: CHAT })).send(
      Message.SubmittedBackup(),
    )
    expect(s.pending.map(item => item.command.args)).toMatchObject([
      { accountId: 'f', method: 'finish' },
    ])
    s.resolve(
      RestoreBackup,
      Message.FailedBackup({ accountId: 'f', error: 'Not reached.' }),
    ).resolve(
      LoadBackupState,
      Message.GotBackupState({ accountId: 'f', state: 'unfinished' }),
    )
    expect(backMessage(s.model)).toEqual(
      Option.some(Message.ClosedBackupDialog()),
    )
    s.send(Message.ClosedBackupDialog())
    expect(Option.isNone(s.model.backupDialog)).toBe(true)
  })
})

test('an older page that fails says why, in an encrypted chat only', () => {
  const error = 'Messenger could not be reached. Try again later.'
  story(open('ready', { older: 'Loading' }), s => {
    s.send(Message.FailedOlderHistory({ id: 'f:m:3', error }))
    expect(s.model.notice).toBe('')
    s.send(Message.FailedOlderHistory({ id: CHAT, error }))
    expect(s.model.notice).toBe(error)
    expect(s.model.faces[0]?.older).toBe('Idle')
  })
})
