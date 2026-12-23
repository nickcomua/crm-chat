import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import {
  Come,
  DropMention,
  JoinCommunityGroup,
  KeepMessage,
  LoadCommunity,
  LoadFound,
  LoadNote,
  LoadNoticeLevel,
  LoadOwnName,
  LoadOwnStatus,
  LoadPlans,
  LoadPosts,
  MakeCommunity,
  MakePlan,
  MuteFor,
  SetNote,
  SetNoticeLevel,
  SetOwnName,
  SetOwnStatus,
  StartThread,
  asideBack,
  foundTabs,
} from './aside'
import { PlanField } from './asideSchema'
import { LiveEvent } from './chatFace'
// main.ts first: the page's modules import each other.
import { App, Message, type Model, initialModel } from './main'

const seeded: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [
    {
      id: 'a',
      title: 'Me',
      network: 'discord',
      chats: [
        { id: 'a:b', title: 'B', kind: 'Dialog' },
        { id: 'a:g', title: 'Den', kind: 'Group' },
      ],
    },
    {
      id: 't',
      title: 'Other',
      network: 'telegram',
      chats: [{ id: 't:b', title: 'B', kind: 'Dialog' }],
    },
  ],
  selectedAccountId: 'a',
  connection: { a: 'Ready', t: 'Ready' },
})

const row = (id: string) => ({
  chatId: 'a:g~t5',
  title: 'Den, general',
  line: { id, text: `Hello ${id}`, mine: false, time: '12:00' },
})

const topic = (id: number, name: string) => ({
  id,
  name,
  color: 0,
  pinned: false,
  unread: 0,
  mentions: 0,
  order: '1',
  readOutbox: '0',
  muted: false,
})

const story = (
  run: (s: Story.Steps<typeof App>, panel: () => object) => void,
) =>
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(seeded)
    run(s, () => Option.getOrThrow(s.model.aside))
  }).pipe(Effect.scoped, Effect.runSync)

const args = (s: Story.Steps<typeof App>, name: string) =>
  s.pending
    .filter(({ command }) => command.name === name)
    .map(({ command }) => command.args)

const done = Message.FinishedAside({ close: false })
const closed = Message.FinishedAside({ close: true })

test('only a network that has the lists is asked for them', () => {
  expect(foundTabs(seeded, 'a')).toEqual(['Mentions', 'Kept'])
  expect(foundTabs(seeded, 't')).toEqual([])
  expect(foundTabs(seeded, 'nobody')).toEqual([])
})

test('a chat says what it tells of, and a mute for a time closes the panel', () => {
  story((s, panel) => {
    s.send(Message.OpenedNotices({ chatId: 'a:g' }))
    s.resolve(
      LoadNoticeLevel,
      Message.LoadedNoticeLevel({ chatId: 'a:g', level: 'mentions' }),
    )
    expect(panel()).toMatchObject({ status: 'Loaded', level: 'mentions' })
    s.send(Message.ChoseNoticeLevel({ level: 'all' }))
    s.resolve(SetNoticeLevel, Message.FailedAside({ error: 'Not now' }))
    expect(panel()).toMatchObject({ status: 'Loaded', error: 'Not now' })
    s.send(Message.ChoseMute({ seconds: 3600 }))
    expect(args(s, 'MuteFor')).toEqual([
      { accountId: 'a', chatId: 'a:g', seconds: 3600 },
    ])
    s.resolve(MuteFor, closed)
    expect(Option.isNone(s.model.aside)).toBe(true)
  })
})

test('mentions come by pages, and one is taken off the list', () => {
  story((s, panel) => {
    const page = { accountId: 'a', tab: 'Mentions' as const }
    s.send(Message.ClickedMenu())
    s.send(Message.OpenedFound(page))
    // The main menu it was chosen from is gone, also once the list closes.
    expect(s.model.menuOpen).toBe(false)
    s.resolve(
      LoadFound,
      Message.LoadedFound({
        ...page,
        rows: [row('9'), row('8')],
        next: '8',
        more: false,
      }),
    )
    s.send(Message.ClickedMoreFound())
    // Asked for once.
    s.keepPending(LoadFound).send(Message.ClickedMoreFound())
    expect(args(s, 'LoadFound')).toEqual([{ ...page, from: '8' }])
    s.resolve(
      LoadFound,
      Message.LoadedFound({ ...page, rows: [row('7')], more: true }),
    )
    expect(panel()).toMatchObject({ rows: [row('9'), row('8'), row('7')] })
    expect(panel()).not.toHaveProperty('next')
    s.send(Message.ClickedDropFound({ chatId: 'a:g~t5', messageId: '8' }))
    expect(args(s, 'DropMention')).toEqual([{ accountId: 'a', messageId: '8' }])
    s.resolve(DropMention, done)
    expect(panel()).toMatchObject({ rows: [row('9'), row('7')] })
  })
})

test('a message is kept from its menu', () => {
  story(s => {
    s.send(Message.ClickedKeepMessage({ chatId: 'a:b', messageId: '9' }))
    expect(args(s, 'KeepMessage')).toEqual([
      { accountId: 'a', chatId: 'a:b', messageId: '9', keep: true },
    ])
    s.resolve(KeepMessage, Message.KeptMessage())
  })
})

test('the own status is read, changed and sent without the space around', () => {
  story((s, panel) => {
    s.send(Message.OpenedOwnStatus({ accountId: 'a' }))
    s.resolve(
      LoadOwnStatus,
      Message.LoadedOwnStatus({ accountId: 'a', kind: 'online', text: '' }),
    )
    s.send(Message.ChoseStatusKind({ kind: 'busy' }))
    s.send(Message.UpdatedAsideText({ value: ' On a train ' }))
    s.send(Message.SubmittedAside())
    s.keepPending(SetOwnStatus).send(Message.SubmittedAside())
    expect(args(s, 'SetOwnStatus')).toEqual([
      { accountId: 'a', kind: 'busy', text: 'On a train' },
    ])
    s.resolve(SetOwnStatus, Message.FailedAside({ error: 'Not now' }))
    // What was written stays.
    expect(panel()).toMatchObject({ text: ' On a train ', kind: 'busy' })
    s.send(Message.SubmittedAside())
    s.resolve(SetOwnStatus, closed)
    expect(Option.isNone(s.model.aside)).toBe(true)
  })
})

test('a note is on the person of the chat', () => {
  story((s, panel) => {
    // Nobody known behind the chat: nothing opens.
    s.send(Message.OpenedNote({ chatId: 'a:b' }))
    expect(Option.isNone(s.model.aside)).toBe(true)
    s.given(
      UiStruct.evolve(seeded, {
        people: {
          ...seeded.people,
          ofChat: { 'a:b': { user: '20', name: 'B', relation: 'friend' } },
        },
      }),
    )
    s.send(Message.OpenedNote({ chatId: 'a:b' }))
    s.resolve(LoadNote, Message.LoadedNote({ user: '20', text: 'Maps' }))
    expect(panel()).toMatchObject({ text: 'Maps', title: 'B' })
    s.send(Message.UpdatedAsideText({ value: '' }))
    s.send(Message.SubmittedAside())
    expect(args(s, 'SetNote')).toEqual([
      { accountId: 'a', user: '20', text: '' },
    ])
    s.resolve(SetNote, closed)
  })
})

test('an old note is set right in the open panel, but for what is written', () => {
  story((s, panel) => {
    const told = (accountId: string, user: string, text: string) =>
      s.send(
        Message.ReceivedLive({
          accountId,
          events: [LiveEvent.PersonNote({ user, text })],
        }),
      )
    s.given(
      UiStruct.evolve(seeded, {
        people: {
          ...seeded.people,
          ofChat: { 'a:b': { user: '20', name: 'B', relation: 'friend' } },
        },
      }),
    )
    s.send(Message.OpenedNote({ chatId: 'a:b' }))
    s.resolve(LoadNote, Message.LoadedNote({ user: '20', text: 'Old' }))
    told('a', '21', 'Of someone else')
    told('other', '20', 'Of another account')
    expect(panel()).toMatchObject({ text: 'Old' })
    told('a', '20', '')
    expect(panel()).toMatchObject({ text: '' })
    s.send(Message.UpdatedAsideText({ value: 'Mine' }))
    told('a', '20', 'From the phone')
    expect(panel()).toMatchObject({ text: 'Mine' })
    s.send(Message.ClosedAside())
    // Told before the answer, which is then the older one.
    s.send(Message.OpenedNote({ chatId: 'a:b' }))
    s.keepPending(LoadNote)
    told('a', '20', 'New')
    s.resolve(LoadNote, Message.LoadedNote({ user: '20', text: 'Old' }))
    expect(panel()).toMatchObject({ text: 'New', status: 'Loaded' })
  })
})

test('the own name in a group is read, changed and taken off', () => {
  story((s, panel) => {
    s.send(Message.OpenedOwnName({ chatId: 'a:g', title: 'Den' }))
    s.resolve(LoadOwnName, Message.LoadedOwnName({ chatId: 'a:g', text: 'Me' }))
    expect(panel()).toMatchObject({ text: 'Me', status: 'Loaded' })
    s.send(Message.UpdatedAsideText({ value: ' ' }))
    s.send(Message.SubmittedAside())
    expect(args(s, 'SetOwnName')).toEqual([
      { accountId: 'a', chatId: 'a:g', name: '' },
    ])
    s.resolve(SetOwnName, closed)
    expect(Option.isNone(s.model.aside)).toBe(true)
  })
})

test('coming to an event is counted at once', () => {
  story((s, panel) => {
    const event = {
      id: '1',
      title: 'Lunch',
      start: 1_900_000_000,
      on: false,
      coming: 2,
      mine: false,
    }
    s.send(Message.OpenedPlans({ chatId: 'a:g' }))
    s.resolve(
      LoadPlans,
      Message.LoadedPlans({ chatId: 'a:g', events: [event] }),
    )
    s.send(Message.ClickedCome({ event: '1', come: true }))
    expect(args(s, 'Come')).toEqual([
      { accountId: 'a', chatId: 'a:g', event: '1', come: true },
    ])
    s.resolve(Come, done)
    expect(panel()).toMatchObject({ events: [{ mine: true, coming: 3 }] })
  })
})

test('an event needs a name and a time, and an end only when it has one', () => {
  story((s, panel) => {
    s.send(Message.OpenedNewPlan({ chatId: 'a:g' }))
    const write = (fields: Partial<Record<typeof PlanField.Type, string>>) => {
      for (const field of PlanField.literals) {
        const value = fields[field]
        if (value !== undefined) {
          s.send(Message.UpdatedPlanField({ field, value }))
        }
      }
      s.send(Message.SubmittedAside())
    }
    write({ date: '2030-05-01', time: '18:00' })
    write({ name: ' Supper ', time: '' })
    expect(args(s, 'MakePlan')).toEqual([])
    write({ time: '18:00', endTime: '20:00', place: 'The old mill' })
    const start = new Date(2030, 4, 1, 18).getTime() / 1000
    expect(args(s, 'MakePlan')).toEqual([
      {
        accountId: 'a',
        chatId: 'a:g',
        title: 'Supper',
        description: '',
        place: 'The old mill',
        start,
        end: start + 7200,
      },
    ])
    s.resolve(MakePlan, Message.FailedAside({ error: 'Not now' }))
    expect(panel()).toMatchObject({ error: 'Not now', status: 'Loaded' })
    write({ endTime: '' })
    s.resolve(MakePlan, Message.MadePlan({ chatId: 'a:g' }))
    expect(panel()).toMatchObject({ _tag: 'Plans' })
    s.resolve(LoadPlans, Message.LoadedPlans({ chatId: 'a:g', events: [] }))
  })
})

test('a community is made of a group, and another group of it is joined', () => {
  story((s, panel) => {
    const alone = { own: [], mayMake: true }
    s.send(Message.OpenedCommunity({ chatId: 'a:g' }))
    s.resolve(
      LoadCommunity,
      Message.LoadedCommunity({ chatId: 'a:g', place: alone }),
    )
    s.send(Message.ChoseCommunityForm({ form: 'Community' }))
    s.send(Message.SubmittedAside())
    expect(args(s, 'MakeCommunity')).toEqual([])
    s.send(Message.UpdatedAsideName({ value: ' Roof ' }))
    s.send(Message.UpdatedAsideText({ value: 'Up there' }))
    s.send(Message.SubmittedAside())
    expect(args(s, 'MakeCommunity')).toEqual([
      {
        accountId: 'a',
        chatId: 'a:g',
        title: 'Roof',
        description: 'Up there',
      },
    ])
    s.resolve(MakeCommunity, Message.ChangedCommunity({ chatId: 'a:g' }))
    expect(panel()).toMatchObject({ form: 'None', status: 'Loading' })
    const group = { members: 2, announcements: false }
    s.resolve(
      LoadCommunity,
      Message.LoadedCommunity({
        chatId: 'a:g',
        place: {
          community: {
            id: 'a:r',
            title: 'Roof',
            runs: true,
            groups: [
              { ...group, id: 'a:g', title: 'Den', joined: true },
              { ...group, id: 'a:h', title: 'Attic', joined: false },
            ],
          },
          own: [],
          mayMake: false,
        },
      }),
    )
    s.send(Message.ClickedCommunityGroup({ group: 'a:h' }))
    expect(args(s, 'JoinCommunityGroup')).toEqual([
      { accountId: 'a', chatId: 'a:g', group: 'a:h' },
    ])
    // Its admins have to let the account in.
    s.resolve(JoinCommunityGroup, Message.EnteredGroup({}))
    expect(Option.isNone(s.model.aside)).toBe(true)
    expect(s.model.notice).toBe('Request sent')
  })
})

test('a post needs a title and a text, a thread only its name', () => {
  story((s, panel) => {
    s.send(Message.OpenedPosts({ chatId: 'a:g~t11', title: 'ideas' }))
    s.resolve(
      LoadPosts,
      Message.LoadedForumPosts({
        chatId: 'a:g~t11',
        topics: [topic(20, 'Lunch')],
        more: false,
      }),
    )
    expect(panel()).toMatchObject({ topics: [{ name: 'Lunch' }] })
    s.send(Message.OpenedNewThread({ chatId: 'a:g~t11', post: true }))
    s.send(Message.UpdatedAsideName({ value: 'Tea' }))
    s.send(Message.SubmittedAside())
    expect(args(s, 'StartThread')).toEqual([])
    s.send(Message.OpenedNewThread({ chatId: 'a:g~t5', post: false }))
    s.send(Message.UpdatedAsideName({ value: ' Tea ' }))
    s.send(Message.SubmittedAside())
    expect(args(s, 'StartThread')).toEqual([
      { accountId: 'a', chatId: 'a:g~t5', name: 'Tea', text: '' },
    ])
    s.resolve(StartThread, Message.FailedAside({ error: 'Not allowed here' }))
    expect(panel()).toMatchObject({ name: ' Tea ', error: 'Not allowed here' })
  })
})

test('where an account has a note only, nothing is offered to be shown as', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(seeded, {
        accounts: accounts =>
          accounts.map(account => ({
            ...account,
            network: 'instagram' as const,
          })),
        aside: Option.some({
          _tag: 'Status' as const,
          accountId: 'a',
          status: 'Loaded' as const,
          error: '',
          title: 'Me',
          kind: 'online' as const,
          text: 'Tea',
        }),
      }),
    )
      .expect(HtmlLocator.role('radio', { name: 'Away' }))
      .toBeAbsent()
      .expect(HtmlLocator.role('textbox', { name: 'Status text' }))
      .toHaveValue('Tea')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('Back closes the panel, and the dialog says what it is', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(seeded, {
        aside: Option.some({
          _tag: 'Status' as const,
          accountId: 'a',
          status: 'Loaded' as const,
          error: '',
          title: 'Me',
          kind: 'away' as const,
          text: 'Tea',
        }),
      }),
    )
      .expect(HtmlLocator.role('dialog', { name: 'Status of Me' }))
      .toExist()
      .expect(HtmlLocator.role('radio', { name: 'Away' }))
      .toHaveAttribute('aria-checked', 'true')
      .click(HtmlLocator.role('button', { name: 'Cancel' }))
      .expect(HtmlLocator.role('dialog', { name: 'Status of Me' }))
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
  expect(Option.isNone(asideBack(seeded))).toBe(true)
})
