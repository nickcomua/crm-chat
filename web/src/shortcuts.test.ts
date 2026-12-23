import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import type { ChatLine, StoredFace } from './chatFace'
import { StoreSettings } from './commands'
import { App, Message, type Model, initialModel } from './main'
import { CheckEditLast, pressed } from './shortcutActions'
import {
  SHORTCUTS,
  changeShortcut,
  clashesOf,
  keysLabel,
  keysOf,
  refusal,
  withKeys,
} from './shortcuts'

const line = (id: string, mine: boolean): ChatLine => ({
  id,
  text: `text ${id}`,
  time: '09:00',
  mine,
})

const face = (id: string, extra: Partial<StoredFace> = {}): StoredFace => ({
  id,
  time: '09:00',
  preview: 'hi',
  unread: 0,
  receipt: 'none',
  lines: [],
  ...extra,
})

const chats = ['a:1', 'a:2', 'a:3'].map(id => ({
  id,
  title: `Chat ${id}`,
  kind: 'Dialog' as const,
}))

const signedIn = UiStruct.evolve(initialModel, {
  starting: false,
  login: { _tag: 'Closed' },
  accounts: [{ id: 'a', title: 'Me', network: 'telegram', chats }],
  selectedAccountId: 'a',
  faces: [
    face('a:1', { order: '30' }),
    face('a:2', { order: '20' }),
    face('a:3', { order: '10', unread: 2 }),
  ],
})

const open = UiStruct.evolve(signedIn, {
  maybeOpenChatId: Option.some('a:1'),
  faces: [
    face('a:1', {
      order: '30',
      history: 'Loaded',
      lines: [
        line('1048576', false),
        line('2097152', true),
        line('3145728', false),
      ],
    }),
    face('a:2', { order: '20' }),
    face('a:3', { order: '10', unread: 2 }),
  ],
})

type Keys = Partial<Parameters<typeof pressed>[1]>
const press = (model: Model, keys: Keys): Message | undefined =>
  pressed(model, {
    key: '',
    code: '',
    shift: false,
    ctrl: false,
    alt: false,
    meta: false,
    composing: false,
    repeat: false,
    editable: true,
    selectionStart: null,
    selectionEnd: null,
    defaultPrevented: false,
    timeStamp: 0,
    modal: false,
    ...keys,
  })

test('keys are the ones pressed, in any alphabet', () => {
  expect(keysOf({ key: 'k', ctrl: true })).toBe('ctrl+k')
  expect(keysOf({ key: 'л', code: 'KeyK', ctrl: true })).toBe('ctrl+k')
  expect(keysOf({ key: 'K', code: 'KeyK', meta: true, shift: true })).toBe(
    'ctrl+shift+k',
  )
  // A layout that writes signs with the digits.
  expect(keysOf({ key: '&', code: 'Digit1', ctrl: true })).toBe('ctrl+1')
  expect(keysOf({ key: 'ю', code: 'Period', ctrl: true })).toBe('ctrl+.')
  expect(keysOf({ key: 'Control', ctrl: true })).toBe('')
  expect(keysLabel('ctrl+shift+ArrowDown')).toBe('Ctrl+Shift+↓')
  expect(keysLabel('ctrl++')).toBe('Ctrl++')
})

test('a key that writes is no shortcut, one with Ctrl or Alt is', () => {
  expect(refusal('j')).not.toBe('')
  expect(refusal('shift+j')).not.toBe('')
  expect(refusal('Enter')).not.toBe('')
  expect(refusal('ctrl+j')).toBe('')
  expect(refusal('F5')).toBe('')
  expect(refusal('ArrowUp')).toBe('')
})

test('no two shortcuts have the same keys to begin with', () => {
  expect(
    SHORTCUTS.flatMap(({ id, title }) =>
      clashesOf(undefined, id, true).map(clash => `${title}: ${clash.keys}`),
    ),
  ).toEqual([])
  expect(new Set(SHORTCUTS.map(({ id }) => id)).size).toBe(SHORTCUTS.length)
})

test('a change keeps only what differs from the usual, and clashes show', () => {
  const changed = changeShortcut(undefined, 'search', { keys: ['ctrl+f'] })
  expect(changed).toEqual({ search: { keys: ['ctrl+f'] } })
  expect(clashesOf(changed, 'search', false)).toEqual([
    { keys: 'ctrl+f', title: 'Search in the chat' },
  ])
  expect(clashesOf(changed, 'searchChat', false)).toHaveLength(1)
  // One that is off takes no keys.
  expect(
    clashesOf(
      changeShortcut(changed, 'searchChat', { off: true }),
      'search',
      false,
    ),
  ).toEqual([])
  expect(changeShortcut(changed, 'search', { keys: ['ctrl+k'] })).toEqual({})
  expect(withKeys(['ctrl+k', 'ctrl+j'], 'ctrl+k', 'ctrl+l')).toEqual([
    'ctrl+l',
    'ctrl+j',
  ])
  expect(withKeys(['ctrl+k'], '', 'ctrl+k')).toEqual(['ctrl+k'])
})

test('Alt and the arrows go through the chats, with Shift the unread ones', () => {
  expect(press(open, { key: 'ArrowDown', alt: true })).toEqual(
    Message.PressedChat({ id: 'a:2' }),
  )
  expect(press(open, { key: 'ArrowUp', alt: true })).toBeUndefined()
  expect(press(open, { key: 'ArrowDown', alt: true, shift: true })).toEqual(
    Message.PressedChat({ id: 'a:3' }),
  )
  expect(press(signedIn, { key: 'ArrowDown', alt: true })).toEqual(
    Message.PressedChat({ id: 'a:1' }),
  )
})

test('Up edits only from an empty message field', () => {
  const up = { key: 'ArrowUp' }
  expect(press(open, up)).toEqual(Message.PressedEditLast())
  expect(press(UiStruct.evolve(open, { draft: 'hi' }), up)).toBeUndefined()
  expect(press(open, { ...up, editable: false })).toBeUndefined()
  expect(press(signedIn, up)).toBeUndefined()
})

test('a dialog keeps the page’s shortcuts away, but for Esc', () => {
  const settings = UiStruct.evolve(open, { settingsOpen: true })
  expect(press(settings, { key: 'k', ctrl: true })).toBeUndefined()
  expect(press(settings, { key: 'Escape' })).toEqual(Message.ClosedSettings())
  // Esc never closes the open chat itself.
  expect(press(open, { key: 'Escape' })).toBeUndefined()
})

test('one turned off or cleared does nothing, a new one does', () => {
  const ctrlK = { key: 'k', ctrl: true }
  expect(press(open, ctrlK)).toEqual(Message.PressedSearchChats())
  const having = (shortcuts: Model['settings']['shortcuts']) =>
    UiStruct.evolve(open, {
      settings: settings => ({ ...settings, shortcuts }),
    })
  expect(press(having({ search: { off: true } }), ctrlK)).toBeUndefined()
  expect(press(having({ search: { keys: [] } }), ctrlK)).toBeUndefined()
  const moved = having({ search: { keys: ['alt+s'] } })
  expect(press(moved, ctrlK)).toBeUndefined()
  expect(press(moved, { key: 's', alt: true })).toEqual(
    Message.PressedSearchChats(),
  )
})

test('Ctrl+Up answers the message above, and Down past the last none', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(open)
    const reply = () =>
      Option.getOrUndefined(Option.map(s.model.reply, r => r.messageId))
    s.send(Message.PressedReplyStep({ step: -1 }))
    expect(reply()).toBe('3145728')
    s.send(Message.PressedReplyStep({ step: -1 }))
    expect(reply()).toBe('2097152')
    s.send(Message.PressedReplyStep({ step: 1 })).send(
      Message.PressedReplyStep({ step: 1 }),
    )
    expect(reply()).toBeUndefined()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('Up puts the last own message in the field once the network allows it', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const asked = { chatId: 'a:1', messageId: '2097152' }
    s.given(open)
      .send(Message.PressedEditLast())
      .resolve(
        CheckEditLast,
        Message.CheckedEditLast({ ...asked, canEdit: false }),
      )
    expect(s.model.draft).toBe('')
    expect(s.model.notice).toBe('This message cannot be edited')
    s.send(Message.PressedEditLast()).resolve(
      CheckEditLast,
      Message.CheckedEditLast({ ...asked, canEdit: true }),
    )
    expect(s.model.draft).toBe('text 2097152')
    expect(Option.isSome(s.model.editing)).toBe(true)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('Up does not edit the message before one that is still being sent', () => {
  const last = open.faces.find(face => face.id === 'a:1')?.lines.at(-1)
  const after = (line: Partial<ChatLine>): Model => ({
    ...open,
    faces: open.faces.map(face =>
      face.id === 'a:1' && last !== undefined
        ? {
            ...face,
            lines: [
              ...face.lines,
              { ...last, id: '3145729', mine: true, ...line },
            ],
          }
        : face,
    ),
  })
  const up = { key: 'ArrowUp', editable: true }
  expect(press(after({}), up)).toBeUndefined()
  expect(press(after({ id: undefined }), up)).toBeUndefined()
  // One that failed is not on its way.
  expect(
    press(after({ failed: { error: 'refused', retry: false } }), up),
  ).toEqual(Message.PressedEditLast())
})

test('the settings change a shortcut by pressing new keys, and say of a clash', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    const row = HtmlLocator.role('listitem', { name: 'Search all chats' })
    const button = (name: string) => HtmlLocator.role('button', { name })
    s.given(signedIn)
      .fireDocument('keydown', { key: '/', ctrl: true })
      .expect(HtmlLocator.role('tabpanel', { name: 'Shortcuts' }))
      .toExist()
      .click(button('Change Ctrl+K: Search all chats'))
      .expect(row)
      .toHaveText(/Press keys/)
      // A letter alone writes text.
      .fireDocument('keydown', { key: 'j' })
      .expect(row)
      .toHaveText(/hold Ctrl or Alt/)
      .fireDocument('keydown', { key: 'f', ctrl: true })
      .resolve(StoreSettings, Message.CompletedQuietly())
      .expect(row)
      .toHaveText(/Ctrl\+F is also for “Search in the chat”/)
      .click(button('Put back the usual keys: Search all chats'))
      .resolve(StoreSettings, Message.CompletedQuietly())
      .expect(button('Change Ctrl+K: Search all chats'))
      .toExist()
      .click(button('Clear: Search all chats'))
      .resolve(StoreSettings, Message.CompletedQuietly())
      .expect(button('Change Ctrl+K: Search all chats'))
      .toBeAbsent()
    // Esc gives the wait up, and only then closes the settings.
    s.click(button('Add keys: Search all chats'))
      .fireDocument('keydown', { key: 'Escape' })
      .expect(row)
      .toExist()
      .fireDocument('keydown', { key: 'Escape' })
      .expect(HtmlLocator.role('dialog', { name: 'Settings' }))
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})
