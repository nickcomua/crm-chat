import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Scope from 'effect/Scope'
import * as Stream from 'effect/Stream'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { LoadBots } from './botCalls'
import { StoreSettings } from './commands'
import { EmojiField } from './emojiField'
import { SwipeGestures } from './gestures'
import {
  HideOnline,
  ghostMode,
  ghostNotice,
  ghostRules,
  ghostSubscriptions,
  ghostWhy,
  ghostWith,
  isGhost,
  mapGhostChats,
  onlineChanges,
} from './ghost'
import { ghostExplained } from './ghostView'
import {
  App,
  LoadPresence,
  MarkRead,
  Message,
  type Model,
  initialModel,
} from './main'
import { NETWORKS, type Network } from './networks'
import { RecordButton } from './recordButton'

const ann = { id: 'tg:1', title: 'Ann', kind: 'Dialog' } as const
const annWa = { id: 'wa:7', title: 'Ann', kind: 'Dialog' } as const
const team = { id: 'tg:2', title: 'Team', kind: 'Group' } as const

const joined = {
  id: 'p1',
  name: 'Ann Lee',
  members: [
    { network: 'telegram', account: 'tg', chat: 'tg:1', name: 'Ann' },
    { network: 'whatsapp', account: 'wa', chat: 'wa:7', name: 'Ann' },
  ],
}

const model = (
  settings: Partial<Model['settings']> = {},
  people: Model['addressBook']['book']['people'] = [joined],
): Model =>
  UiStruct.evolve(initialModel, {
    login: { _tag: 'Closed' },
    accounts: [
      { id: 'tg', title: 'Me', network: 'telegram', chats: [ann, team] },
      { id: 'wa', title: 'Me', network: 'whatsapp', chats: [annWa] },
    ],
    selectedAccountId: 'tg',
    maybeOpenChatId: Option.some('tg:1'),
    connection: { tg: 'Ready', wa: 'Ready' },
    settings: kept => ({ ...kept, ...settings }),
    addressBook: book => ({ ...book, book: { ...book.book, people } }),
  })

test('the chat goes before the person, and the person before Settings', () => {
  const never = { ghostPeople: { 'tg:1': 'Never' } } as const
  expect(ghostWhy(model({ ghost: true }), 'tg:1')).toBe('everywhere')
  expect(ghostWhy(model({ ghost: true, ...never }), 'tg:1')).toBe(undefined)
  expect(ghostWhy(model({ ghost: true, ...never }), 'tg:2')).toBe('everywhere')
  expect(
    ghostWhy(model({ ghost: true, ghostChats: ['tg:1'], ...never }), 'tg:1'),
  ).toBe('chat')
  expect(ghostWhy(model({ ghostPeople: { 'tg:1': 'Always' } }), 'tg:1')).toBe(
    'person',
  )
  expect(isGhost(model(), 'tg:1')).toBe(false)
})

test("a joined person's switch holds in every chat with them", () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(model()).send(
      Message.ChoseGhost({ chatId: 'wa:7', choice: 'Always' }),
    )
    s.resolve(StoreSettings, Message.CompletedQuietly())
    expect(s.model.settings.ghostPeople).toEqual({
      'tg:1': 'Always',
      'wa:7': 'Always',
    })
    expect(isGhost(s.model, 'tg:1')).toBe(true)

    // Split, each keeps it; joined again with someone else, they share it.
    const split = model(s.model.settings, [])
    expect(isGhost(split, 'tg:1')).toBe(true)
    expect(isGhost(split, 'wa:7')).toBe(true)
    const oneSaid = { ghost: true, ghostPeople: { 'wa:7': 'Never' } } as const
    expect(ghostWith(model(oneSaid), 'tg:1')).toBe('Never')
    expect(
      ghostWith(
        model({ ghostPeople: { 'wa:7': 'Never', 'tg:1': 'Always' } }),
        'wa:7',
      ),
    ).toBe('Always')

    s.send(Message.ChoseGhost({ chatId: 'tg:1', choice: 'General' }))
    s.resolve(StoreSettings, Message.CompletedQuietly())
    expect(s.model.settings.ghostPeople).toEqual({})
  }).pipe(Effect.scoped, Effect.runSync)
})

test('what was chosen with the two old switches keeps its meaning', () => {
  const shown = (settings: Partial<Model['settings']>, chatId = 'tg:1') => {
    const kept = model(settings)
    return [ghostMode(kept, chatId), isGhost(kept, chatId)]
  }
  const always = { ghostPeople: { 'tg:1': 'Always' } } as const
  const never = { ghostPeople: { 'tg:1': 'Never' } } as const
  const here = { ghostChats: ['tg:1', 'tg:2'] }
  expect(shown({})).toEqual(['General', false])
  expect(shown({ ghost: true })).toEqual(['General', true])
  expect(shown(here)).toEqual(['Chat', true])
  expect(shown(here, 'tg:2')).toEqual(['Chat', true])
  expect(shown(always)).toEqual(['Always', true])
  expect(shown({ ghost: true, ...never })).toEqual(['Never', false])
  // Both at once: on, everywhere with them; or on here, off elsewhere.
  expect(shown({ ...here, ...always })).toEqual(['Always', true])
  expect(shown({ ...here, ...never })).toEqual(['Chat', true])
  expect(shown({ ...here, ...never }, 'wa:7')).toEqual(['Never', false])
})

test('one choice takes the place of the one before it', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(model({ ghostPeople: { 'tg:1': 'Always', 'wa:7': 'Always' } }))
    const choose = (choice: 'General' | 'Always' | 'Never' | 'Chat') => {
      s.send(Message.ChoseGhost({ chatId: 'tg:1', choice }))
      s.resolve(StoreSettings, Message.CompletedQuietly())
      return [ghostMode(s.model, 'tg:1'), isGhost(s.model, 'wa:7')]
    }
    // "Only here" ends it in their other chat, which had it by the person.
    expect(choose('Chat')).toEqual(['Chat', false])
    expect(s.model.settings).toMatchObject({
      ghostChats: ['tg:1'],
      ghostPeople: {},
    })
    expect(choose('Always')).toEqual(['Always', true])
    expect(s.model.settings.ghostChats).toEqual([])
    expect(choose('Never')).toEqual(['Never', false])
    // Off with them elsewhere stays while it is on in this chat.
    expect(choose('Chat')).toEqual(['Chat', false])
    expect(s.model.settings.ghostPeople).toEqual({
      'tg:1': 'Never',
      'wa:7': 'Never',
    })
    expect(choose('General')).toEqual(['General', false])
    expect(s.model.settings).toMatchObject({ ghostChats: [], ghostPeople: {} })
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the shells are told where it is on and where it is off', () => {
  expect(
    ghostRules(
      model({
        ghost: true,
        ghostChats: ['tg:2'],
        ghostPeople: { 'wa:7': 'Never' },
      }),
    ),
  ).toEqual({ everywhere: true, on: ['tg:2'], off: ['tg:1', 'wa:7'] })
  expect(
    ghostRules(
      model({ ghostChats: ['tg:1'], ghostPeople: { 'wa:7': 'Always' } }),
    ),
  ).toEqual({ everywhere: false, on: ['tg:1', 'wa:7'], off: [] })
})

test('an account that goes takes its chats out of the settings', () => {
  const kept = model({
    ghostChats: ['tg:2', 'wa:9'],
    ghostPeople: { 'tg:1': 'Never', 'wa:7': 'Never' },
  })
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(kept).send(Message.LoggedOut({ accountId: 'wa' }))
    expect(s.model.settings.ghostChats).toEqual(['tg:2'])
    expect(s.model.settings.ghostPeople).toEqual({ 'tg:1': 'Never' })
    s.resolve(StoreSettings, Message.CompletedQuietly())
  }).pipe(Effect.scoped, Effect.runSync)
  expect(
    mapGhostChats(kept.settings, id => id.replace(/^wa:/, 'new:')),
  ).toMatchObject({
    ghostChats: ['tg:2', 'new:9'],
    ghostPeople: { 'tg:1': 'Never', 'new:7': 'Never' },
  })
})

test('the menu of a private chat and the profile have the switch', () => {
  Effect.gen(function* () {
    const shown = (from: Model) =>
      Effect.map(HtmlScene.make(App, {}), scene =>
        scene
          .given(from)
          .expectMount(SwipeGestures({ back: true, reply: true }))
          .expectMount(EmojiField({ text: '' }))
          .expectMount(RecordButton({})),
      )
    const always = HtmlLocator.role('menuitemradio', {
      name: 'On with Ann Lee',
    })
    const only = HtmlLocator.role('menuitemradio', {
      name: 'Only in this chat',
    })
    const open = yield* shown(
      UiStruct.evolve(model(), { headerMenuOpen: true, ghostMenuOpen: true }),
    )
    open.expect(always).toExist()
    open.expect(only).toExist()
    const group = yield* shown(
      UiStruct.evolve(model(), {
        headerMenuOpen: true,
        ghostMenuOpen: true,
        maybeOpenChatId: Option.some('tg:2'),
      }),
    )
    group.expect(always).toBeAbsent()
    group.expect(only).toExist()
  }).pipe(Effect.scoped, Effect.runSync)
  const said = ghostExplained(model({ ghostPeople: { 'tg:1': 'Always' } }), ann)
  expect(said).toMatch(/^Ann Lee does not see .* on Telegram and WhatsApp\./)
  expect(said).toMatch(/Where this app shows you online, everybody sees it/)
})

test('whom ghost mode is always on with sees no online status, where a network can', () => {
  const always = model({ ghostPeople: { 'tg:1': 'Always' } })
  const change = { accountId: 'tg', chatId: 'tg:1', hidden: true }
  // Telegram has such a list; WhatsApp's chat with them has none.
  expect(onlineChanges(always)).toEqual([change])
  expect(onlineChanges(model({ ghost: true }))).toEqual([])
  expect(
    onlineChanges(UiStruct.evolve(always, { connection: { tg: 'Updating' } })),
  ).toEqual([])
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(always).send(Message.FoundOnlineChange(change))
    s.resolve(
      HideOnline,
      Message.HidOnline({ chatId: 'tg:1', hidden: true, changed: true }),
    ).resolve(StoreSettings, Message.CompletedQuietly())
    expect(s.model.settings.ghostHidden).toEqual({ 'tg:1': true })
    expect(onlineChanges(s.model)).toEqual([])
    expect(ghostExplained(s.model, ann)).toMatch(
      /On Telegram you two no longer see .* Where WhatsApp shows you online, everybody sees it/,
    )
    s.send(Message.ChoseGhost({ chatId: 'tg:1', choice: 'General' }))
    s.resolve(StoreSettings, Message.CompletedQuietly())
    expect(onlineChanges(s.model)).toEqual([{ ...change, hidden: false }])
    s.send(Message.FoundOnlineChange({ ...change, hidden: false }))
    expect(s.pending.map(item => item.command.args)).toEqual([
      { ...change, hidden: false, kept: false },
    ])
    s.resolve(
      HideOnline,
      Message.HidOnline({ chatId: 'tg:1', hidden: false, changed: true }),
    ).resolve(StoreSettings, Message.CompletedQuietly())
    expect(s.model.settings.ghostHidden).toEqual({})
  }).pipe(Effect.scoped, Effect.runSync)
})

test('who was on the list before the app put them there stays on it', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(model({ ghostHidden: { 'tg:1': false } })).send(
      Message.FoundOnlineChange({
        accountId: 'tg',
        chatId: 'tg:1',
        hidden: false,
      }),
    )
    expect(s.pending.map(item => item.command.args)).toEqual([
      { accountId: 'tg', chatId: 'tg:1', hidden: false, kept: true },
    ])
    s.resolve(
      HideOnline,
      Message.HidOnline({ chatId: 'tg:1', hidden: false, changed: false }),
    ).resolve(StoreSettings, Message.CompletedQuietly())
  }).pipe(Effect.scoped, Effect.runSync)
})

/** A private chat of an account on `network`, not open yet. */
const unreadOn = (network: Network, settings: Partial<Model['settings']>) =>
  UiStruct.evolve(initialModel, {
    login: { _tag: 'Closed' },
    accounts: [
      {
        id: 'a',
        title: 'Me',
        network,
        chats: [{ id: 'a:1', title: 'Ann', kind: 'Dialog' as const }],
      },
    ],
    selectedAccountId: 'a',
    connection: { a: 'Ready' },
    settings: kept => ({ ...kept, ...settings }),
    faces: [
      {
        id: 'a:1',
        order: '1',
        time: '12:00',
        preview: 'hi',
        unread: 1,
        receipt: 'none' as const,
        history: 'Loaded' as const,
        lines: [
          {
            id: '1048576',
            text: 'hi',
            mine: false,
            time: '12:00',
            date: 1_700_000_000,
          },
        ],
      },
    ],
  })

/** One step from `from`, and what it leaves to be done. The story ends there:
 *  its scope stays open, so nothing has to be settled first. */
const after = (from: Model, message: Message) =>
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(from).send(message)
    return {
      model: s.model,
      commands: s.pending.map(item => item.command.name),
      // Read marks others would see.
      tells: s.pending.some(
        item =>
          item.command.name === 'MarkRead' &&
          Object(item.command.args).quiet !== true,
      ),
      subscriptions: [...s.subscriptions],
    }
  }).pipe(
    Effect.provideService(Scope.Scope, Scope.makeUnsafe()),
    Effect.runSync,
  )

/** What reading and typing in that chat asks of the network. */
const told = (from: Model) => {
  const opened = after(from, Message.ClickedChat({ id: 'a:1' }))
  const typed = after(opened.model, Message.UpdatedDraft({ value: 'psst' }))
  // Marking it read by hand stays here too.
  const marked = after(
    from,
    Message.ClickedMarkRead({ chatId: 'a:1', read: true }),
  )
  return {
    read: opened.tells || marked.tells,
    typing: typed.subscriptions.some(name => name.startsWith('chat-action')),
    marked: marked.commands.includes('ChangeChat'),
  }
}

test('on every network ghost mode asks for no read mark and no typing', () => {
  for (const network of NETWORKS) {
    const nothing = { read: false, typing: false, marked: false }
    for (const settings of [
      { ghost: true },
      { ghostChats: ['a:1'] },
      { ghostPeople: { 'a:1': 'Always' } },
    ] as const) {
      expect(told(unreadOn(network, settings)), network).toEqual(nothing)
    }
    // Never with this person: told as usual, whatever Settings say.
    const never = { ghost: true, ghostPeople: { 'a:1': 'Never' } } as const
    expect(told(unreadOn(network, never)), network).toEqual(
      told(unreadOn(network, {})),
    )
    expect(told(unreadOn(network, never)).read, network).toBe(true)
  }
})

test('a chat with only own lines left is read when it is unread, but not in ghost mode', () => {
  const ownLeft = (settings: Partial<Model['settings']>, unread: number) =>
    UiStruct.evolve(unreadOn('discord', settings), {
      faces: faces =>
        faces.map(face => ({
          ...face,
          unread,
          lines: face.lines.map(line => ({ ...line, mine: true })),
        })),
    })
  const open = (from: Model) => after(from, Message.ClickedChat({ id: 'a:1' }))
  expect(open(ownLeft({}, 1)).commands).toContain('MarkRead')
  expect(open(ownLeft({}, 0)).commands).not.toContain('MarkRead')
  const ghost = open(ownLeft({ ghost: true }, 1))
  expect(ghost.tells).toBe(false)
})

test('until the page knows who is joined with whom nobody is told', () => {
  // Always with Ann, who was joined with a second chat after that was said.
  const settings = { ghostPeople: { 'wa:7': 'Always' } } as const
  const line = { id: '5', text: 'Hi', mine: false, time: '10:00' }
  const starting = UiStruct.evolve(model(settings, []), {
    maybeOpenChatId: () => Option.none(),
    accounts: all =>
      all.map(one =>
        one.id === 'tg'
          ? { ...one, chats: [...one.chats, { ...ann, id: 'tg:3' }] }
          : one,
      ),
    faces: () =>
      ['tg:1', 'tg:3'].map(id => ({
        id,
        time: '10:00',
        preview: 'Hi',
        unread: 1,
        receipt: 'none' as const,
        order: '1',
        lines: [line],
      })),
  })
  const shells = (now: Model) =>
    ghostSubscriptions({ ...now, reportedFeatures: [] }).length
  expect(shells(starting)).toBe(0)
  const kinds = [
    ['tg:1', false],
    ['tg:3', true],
  ] as const
  for (const [chat, read] of kinds) {
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.given(starting).send(Message.ClickedChat({ id: chat }))
      const reads = () =>
        s.pending.filter(({ command }) => command.name === 'MarkRead').length
      expect(reads(), chat).toBe(0)
      const quiet = Message.CompletedQuietly()
      s.resolve(LoadBots, quiet).resolve(LoadPresence, quiet)
      s.send(
        Message.GotBook({
          book: { ...starting.addressBook.book, people: [joined] },
          request: { _tag: 'Book' },
        }),
      )
      expect(reads(), chat).toBe(read ? 1 : 0)
      expect(shells(s.model)).toBeGreaterThan(0)
      if (read) {
        s.resolve(MarkRead, quiet)
      }
    }).pipe(Effect.scoped, Effect.runSync)
  }
})

test('ghost mode that could not be saved says so, until it is', async () => {
  const notice =
    'Ghost mode could not be saved. It works now, but may be off when the app starts again.'
  // As the shell answers: refused, then kept.
  const heard = async (now: Model, fails: boolean) => {
    Reflect.set(globalThis, '__TAURI_INTERNALS__', {
      invoke: () =>
        fails
          ? Promise.reject('ghost mode was not kept: disk full')
          : Promise.resolve(null),
    })
    try {
      const told = ghostSubscriptions(now).find(
        ({ name }) => name === 'ghost-rules',
      )
      const stream: Stream.Stream<Message> = told?.stream ?? Stream.empty
      return await Effect.runPromise(Stream.runCollect(stream))
    } finally {
      Reflect.deleteProperty(globalThis, '__TAURI_INTERNALS__')
    }
  }
  const on = model({ ghost: true })
  expect(await heard(on, true)).toEqual([Message.ToldGhost({ kept: false })])
  expect(await heard(on, false)).toEqual([Message.ToldGhost({ kept: true })])

  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(on).send(Message.ToldGhost({ kept: false }))
    expect(s.model.error).toBe(notice)
    s.send(Message.ToldGhost({ kept: true }))
    expect(s.model.error).toBe('')
  }).pipe(Effect.scoped, Effect.runSync)

  // Off everywhere there is nothing to forget; on in one chat there is.
  expect(ghostNotice(model(), false)).toBe('')
  expect(ghostNotice(model({ ghostChats: ['tg:1'] }), false)).toBe(notice)
  expect(ghostNotice({ ...model(), error: notice }, false)).toBe('')
  // Another error stays.
  expect(ghostNotice({ ...on, error: 'Other' }, true)).toBe('Other')
})
