import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Locator, Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { LoadBots } from './botCalls'
import type { StoredFace } from './chatFace'
import { LoadAround, OpenLink } from './commands'
import { SwipeGestures } from './gestures'
import {
  JoinByInvite,
  JoinChat,
  LoadMembership,
  OpenNetworkLink,
  REQUEST_SENT,
  joinable,
  memberCount,
} from './join'
import {
  type InviteInfo,
  JoinResult,
  LinkTarget,
  type Membership,
} from './joinLink'
// main.ts first: the modules below are parts of it.
import {
  App,
  LoadFile,
  LoadHistory,
  LoadPresence,
  Message,
  type Model,
  backMessage,
  initialModel,
} from './main'
import { networkOfLink } from './networks'

const signedIn: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [
    {
      id: 'a',
      title: 'Me',
      network: 'telegram',
      chats: [{ id: 'a:1', title: 'Ann', kind: 'Dialog' }],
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
    },
  ],
})

const channel: StoredFace = {
  id: 'a:-100',
  time: '',
  preview: 'Big news',
  unread: 0,
  receipt: 'none',
  lines: [],
  title: 'News',
  kind: 'Channel',
  closed: 'AdminsOnly',
  order: '0',
}

const notJoined: Membership = {
  member: false,
  canJoin: true,
  request: false,
  joinToSend: true,
}

const invite: InviteInfo = {
  link: 'https://t.me/+AbCd',
  title: 'Book club',
  kind: 'Channel',
  description: 'Weekly reads',
  members: 12,
  request: false,
  member: false,
}

const pendingArgs = (
  s: {
    readonly pending: ReadonlyArray<{
      readonly command: { readonly name: string; readonly args: unknown }
    }>
  },
  name: string,
) =>
  s.pending
    .filter(item => item.command.name === name)
    .map(item => Object(item.command.args))

const loaded = (id: string) => Message.LoadedHistory({ id, lines: [] })

test("A network's own links open in the app; others outside", () => {
  for (const url of [
    'https://t.me/+AbCd',
    'https://t.me/joinchat/AbCd',
    't.me/telegram',
    'http://www.telegram.me/durov/5',
    'https://telegram.dog/x',
    'tg://join?invite=AbCd',
    'TG:resolve?domain=telegram',
  ]) {
    expect(networkOfLink(url), url).toBe('telegram')
  }
  for (const url of [
    'https://chat.whatsapp.com/AbCdEfGhIjKl',
    'wa.me/15550001111?text=hi',
    'whatsapp://send?phone=15550001111',
  ]) {
    expect(networkOfLink(url), url).toBe('whatsapp')
  }
  for (const url of [
    'https://discord.gg/abc',
    'https://discordapp.com/invite/abc',
    'https://ptb.discord.com/channels/@me/2',
  ]) {
    expect(networkOfLink(url), url).toBe('discord')
  }
  expect(
    networkOfLink('https://new.example/x', [
      { network: 'discord', features: [], linkHosts: ['new.example'] },
    ]),
  ).toBe('discord')
  for (const url of [
    'https://example.com/t.me/x',
    'https://t.me.example.com/x',
    'https://nott.me/x',
    'https://discord.com/download',
    'https://discord.com/channelsurf/1',
    'mailto:a@t.me',
    'tel:+1555',
  ]) {
    expect(networkOfLink(url), url).toBeUndefined()
  }
  expect(memberCount(1, true)).toBe('1 subscriber')
  expect(memberCount(12, false)).toBe('12 members')
})

test('a tapped Telegram link asks the client; any other opens outside', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(signedIn).send(
      Message.ClickedLink({ url: 'https://example.com/a' }),
    )
    expect(pendingArgs(s, 'OpenLink')).toEqual([
      { url: 'https://example.com/a' },
    ])
    s.resolve(OpenLink, Message.CompletedQuietly())
      .send(Message.ClickedLink({ url: 'https://t.me/+AbCd' }))
      .expectExact(OpenNetworkLink)
    expect(pendingArgs(s, 'OpenNetworkLink')).toEqual([
      { accountId: 'a', url: 'https://t.me/+AbCd' },
    ])
    // A t.me link that is not a chat's (a sticker pack's, say) opens
    // outside after all.
    s.resolve(
      OpenNetworkLink,
      Message.FoundLinkTarget({
        accountId: 'a',
        url: 'https://t.me/+AbCd',
        target: LinkTarget.External(),
      }),
    ).expectExact(OpenLink)
    s.resolve(OpenLink, Message.CompletedQuietly())
    // A link that leads nowhere says why.
    s.send(Message.ClickedLink({ url: 'https://t.me/+Gone' })).resolve(
      OpenNetworkLink,
      Message.FoundLinkTarget({
        accountId: 'a',
        url: 'https://t.me/+Gone',
        target: LinkTarget.Notice({
          reason: 'This invite link is broken or has expired.',
        }),
      }),
    )
    expect(s.model.notice).toBe('This invite link is broken or has expired.')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a Discord link asks a Discord account; without one it opens outside', () => {
  const asked = (model: Model, url: string) =>
    Story.start(App, {})
      .given(model)
      .send(Message.ClickedLink({ url }))
      .pending.map(item => [item.command.name, item.command.args])
  const discord = UiStruct.evolve(signedIn, {
    accounts: accounts => [
      ...accounts,
      { id: 'd', title: 'Den', network: 'discord' as const, chats: [] },
    ],
  })
  for (const url of [
    'https://discord.gg/abc',
    'https://discord.com/invite/abc',
    'https://discord.com/channels/1/2/3',
  ]) {
    expect(asked(discord, url)).toEqual([
      ['OpenNetworkLink', { accountId: 'd', url }],
    ])
    expect(asked(signedIn, url)).toEqual([['OpenLink', { url }]])
  }
  const page = 'https://discord.com/download'
  expect(asked(discord, page)).toEqual([['OpenLink', { url: page }]])
})

test('a channel not joined has Join in place of the composer; joined, it is read-only and listed', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(signedIn, {
        accounts: [
          {
            id: 'a',
            title: 'Me',
            network: 'telegram',
            chats: [
              { id: 'a:1', title: 'Ann', kind: 'Dialog' },
              { id: 'a:-100', title: 'News', kind: 'Channel' },
            ],
          },
        ],
        faces: faces => [...faces, { ...channel, history: 'Loaded' as const }],
        maybeOpenChatId: () => Option.some('a:-100'),
        membership: () => ({ 'a:-100': notJoined }),
      }),
    )
      .expectMount(SwipeGestures({ back: true, reply: false }))
      .expect(HtmlLocator.role('button', { name: 'Join channel' }))
      .toExist()
      .expect(Locator.text('Only admins can write here'))
      .toBeAbsent()
      .expect(HtmlLocator.role('textbox', { name: 'Message' }))
      .toBeAbsent()
      .click(HtmlLocator.role('button', { name: 'Join channel' }))
      .expectExact(JoinChat)
      // One join at a time.
      .expect(HtmlLocator.role('button', { name: 'Join channel' }))
      .toBeDisabled()
    expect(pendingArgs(s, 'JoinChat')).toEqual([
      { accountId: 'a', chatId: 'a:-100' },
    ])
    s.resolve(
      JoinChat,
      Message.JoinedChat({
        accountId: 'a',
        chatId: 'a:-100',
        result: JoinResult.Joined({ face: { ...channel, order: '99' } }),
      }),
    )
      .expect(HtmlLocator.role('button', { name: 'Join channel' }))
      .toBeAbsent()
      .expect(HtmlLocator.role('region', { name: 'Open chat' }))
      .toHaveText(/Only admins can write here/)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a public channel from a link opens as a preview, membership known', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(signedIn).send(Message.ClickedLink({ url: 'https://t.me/news' }))
    s.resolve(
      OpenNetworkLink,
      Message.FoundLinkTarget({
        accountId: 'a',
        url: 'https://t.me/news',
        target: LinkTarget.Chat({ face: channel, membership: notJoined }),
      }),
    )
    expect(Option.getOrUndefined(s.model.maybeOpenChatId)).toBe('a:-100')
    expect(s.model.accounts[0]?.chats).toContainEqual({
      id: 'a:-100',
      title: 'News',
      kind: 'Channel',
    })
    expect(s.model.membership['a:-100']).toEqual(notJoined)
    // The client said already: it is not asked again.
    expect(pendingArgs(s, 'LoadMembership')).toEqual([])
    s.resolve(LoadHistory, loaded('a:-100'))
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a public group not joined has Join; a refusal says why and Join is back', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const group: StoredFace = {
      ...channel,
      id: 'a:-200',
      title: 'Club',
      kind: 'Group',
    }
    // Found by search: in no list, so the client is asked.
    s.given(signedIn)
      .send(Message.ClickedFoundChat({ face: group }))
      .resolve(LoadHistory, loaded('a:-200'))
      .resolve(LoadBots, Message.CompletedQuietly())
    expect(pendingArgs(s, 'LoadMembership')).toEqual([
      { accountId: 'a', chatId: 'a:-200' },
    ])
    s.resolve(
      LoadMembership,
      Message.LoadedMembership({
        accountId: 'a',
        chatId: 'a:-200',
        membership: { ...notJoined, request: true },
      }),
    ).send(Message.ClickedJoin({ chatId: 'a:-200' }))
    expect(s.model.membership['a:-200']?.busy).toBe(true)
    s.resolve(
      JoinChat,
      Message.JoinedChat({
        accountId: 'a',
        chatId: 'a:-200',
        result: JoinResult.Requested(),
      }),
    )
    // A request went to the admins: Telegram's words, and Join stays.
    expect(s.model.notice).toBe(REQUEST_SENT)
    expect(s.model.membership['a:-200']).toEqual({
      ...notJoined,
      request: true,
      busy: false,
    })
    s.send(Message.ClickedJoin({ chatId: 'a:-200' })).resolve(
      JoinChat,
      Message.JoinedChat({
        accountId: 'a',
        chatId: 'a:-200',
        result: JoinResult.Failed({ error: 'This group is full.' }),
      }),
    )
    expect(s.model.notice).toBe('This group is full.')
    expect(s.model.membership['a:-200']?.member).toBe(false)
  }).pipe(Effect.scoped, Effect.runSync)
})

test("a chat with a place in a list is the account's: no Join", () => {
  const known = UiStruct.evolve(signedIn, {
    faces: faces => [...faces, channel],
    membership: () => ({ 'a:-100': notJoined }),
  })
  expect(joinable(known, 'a:-100')).toBe(true)
  // Joined on another device: Telegram gives it a place in a list.
  const listed = UiStruct.evolve(known, {
    faces: faces =>
      faces.map(face =>
        face.id === 'a:-100' ? { ...face, order: '42' } : face,
      ),
  })
  expect(joinable(listed, 'a:-100')).toBe(false)
  // Where anyone may comment, the composer stays.
  const comments = UiStruct.evolve(known, {
    membership: () => ({ 'a:-100': { ...notJoined, joinToSend: false } }),
  })
  expect(joinable(comments, 'a:-100')).toBe(false)
})

test('a chat in a list is not asked about; a private chat never is', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(signedIn)
      .send(
        Message.ClickedFoundChat({
          face: { ...channel, order: '5' },
        }),
      )
      .resolve(LoadHistory, loaded('a:-100'))
      .send(
        Message.ClickedFoundChat({
          face: { ...channel, id: 'a:7', kind: 'Dialog', title: 'Bob' },
        }),
      )
    expect(pendingArgs(s, 'LoadMembership')).toEqual([])
    s.resolve(LoadHistory, loaded('a:7'))
    s.resolve(LoadPresence, Message.CompletedQuietly()).resolve(
      LoadBots,
      Message.CompletedQuietly(),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('an invite link shows what it leads to; Join opens the chat in the list', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    const dialog = HtmlLocator.role('dialog', { name: 'Invite link' })
    s.given(
      UiStruct.evolve(signedIn, {
        invite: () =>
          Option.some({ accountId: 'a', info: invite, busy: false }),
      }),
    )
      .expect(dialog)
      .toHaveText(/Book club/)
      .expect(dialog)
      .toHaveText(/Channel · 12 subscribers/)
      .expect(dialog)
      .toHaveText(/Weekly reads/)
      .click(HtmlLocator.role('button', { name: 'Join channel' }))
      .expectExact(JoinByInvite)
      .expect(HtmlLocator.role('button', { name: 'Joining…' }))
      .toBeDisabled()
    expect(pendingArgs(s, 'JoinByInvite')).toEqual([
      { accountId: 'a', link: 'https://t.me/+AbCd' },
    ])
    s.resolve(
      JoinByInvite,
      Message.JoinedChat({
        accountId: 'a',
        result: JoinResult.Joined({
          face: { ...channel, id: 'a:-300', title: 'Book club', order: '7' },
        }),
      }),
    )
      .expectMount(SwipeGestures({ back: true, reply: false }))
      .resolve(LoadHistory, loaded('a:-300'))
      .expect(dialog)
      .toBeAbsent()
      .expect(HtmlLocator.role('region', { name: 'Open chat' }))
      .toHaveText(/Only admins can write here/)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the requests say so once none is left', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(signedIn, {
        requests: requests => ({ ...requests, open: true }),
      }),
    )
      .expect(HtmlLocator.role('region', { name: 'Message requests' }))
      .toHaveText(/No message requests/)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('Back closes the invite dialog; a request to join is not asked twice', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(
      UiStruct.evolve(signedIn, {
        invite: () => Option.some({ accountId: 'a', info: invite, busy: true }),
      }),
    )
    expect(Option.getOrUndefined(backMessage(s.model))).toEqual(
      Message.ClosedInvite(),
    )
    s.send(Message.ClickedInviteJoin())
    expect(pendingArgs(s, 'JoinByInvite')).toEqual([])
    s.send(Message.ClosedInvite())
    expect(Option.isNone(s.model.invite)).toBe(true)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('an invite that sends a request says so; one to a chat joined already opens it', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(signedIn)
      .send(Message.ClickedLink({ url: 'tg://join?invite=Req' }))
      .resolve(
        OpenNetworkLink,
        Message.FoundLinkTarget({
          accountId: 'a',
          url: 'tg://join?invite=Req',
          target: LinkTarget.Invite({
            info: { ...invite, kind: 'Group', request: true, photo: 9 },
          }),
        }),
      )
    // The chat's photo loads for the dialog.
    expect(s.pending.map(item => item.command.name)).toContain('LoadFile')
    s.resolve(LoadFile, Message.FailedFile({ key: 'a:9' }))
    s.send(Message.ClickedInviteJoin()).resolve(
      JoinByInvite,
      Message.JoinedChat({ accountId: 'a', result: JoinResult.Requested() }),
    )
    expect(Option.isNone(s.model.invite)).toBe(true)
    expect(s.model.notice).toBe(REQUEST_SENT)
    // Already in the chat: Open.
    s.send(Message.ClickedLink({ url: 'https://t.me/+Mine' })).resolve(
      OpenNetworkLink,
      Message.FoundLinkTarget({
        accountId: 'a',
        url: 'https://t.me/+Mine',
        target: LinkTarget.Invite({
          info: { ...invite, member: true },
          face: { ...channel, id: 'a:-400', title: 'Book club', order: '3' },
        }),
      }),
    )
    s.send(Message.ClickedInviteOpen()).resolve(LoadHistory, loaded('a:-400'))
    expect(Option.getOrUndefined(s.model.maybeOpenChatId)).toBe('a:-400')
    expect(Option.isNone(s.model.invite)).toBe(true)
    expect(s.model.accounts[0]?.chats.map(chat => chat.id)).toContain('a:-400')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a post link opens its chat at the post', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(signedIn)
      .send(Message.ClickedLink({ url: 'https://t.me/news/5' }))
      .resolve(
        OpenNetworkLink,
        Message.FoundLinkTarget({
          accountId: 'a',
          url: 'https://t.me/news/5',
          target: LinkTarget.Message({
            face: channel,
            membership: notJoined,
            messageId: '5242880',
          }),
        }),
      )
    expect(Option.getOrUndefined(s.model.maybeOpenChatId)).toBe('a:-100')
    expect(s.model.membership['a:-100']).toEqual(notJoined)
    expect(pendingArgs(s, 'LoadAround')).toEqual([
      { accountId: 'a', chatId: 'a:-100', messageId: '5242880' },
    ])
    s.resolve(
      LoadAround,
      Message.FailedAround({ id: 'a:-100', messageId: '5242880' }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})
