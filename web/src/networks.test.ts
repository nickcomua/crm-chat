import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Redacted from 'effect/Redacted'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Locator, Story } from 'effect/ui/testing'
import { describe, expect, test } from 'vitest'

import { LoadBots } from './botCalls'
import type { StoredFace } from './chatFace'
import { EmojiField } from './emojiField'
import { SwipeGestures } from './gestures'
import { Login } from './login'
import {
  App,
  BeginLogin,
  BeginNetworkLogin,
  Disconnect,
  LoadPresence,
  MarkRead,
  Message,
  comesAfter,
  initialModel,
  isServerId,
} from './main'
import {
  NETWORKS,
  accountOfChat,
  autoDeleteTimes,
  can,
  canHere,
  networkTab,
  networksOf,
  showsBadges,
  tabNetwork,
  triesAgain,
} from './networks'
import { byOrder } from './overlays'
import { StoreRecentCountries } from './phoneForm'
import { phoneLabel } from './profileView'
import { RecordButton } from './recordButton'
import { SLACK_APP_PAGE } from './slackLogin'
import type { Account, AuthResult } from './telegram'
import { isRead } from './threadView'
import { WatchThread } from './threadWatch'

const nth = (locator: Locator.Locator, index: number): Locator.Locator =>
  Locator.make(`${locator.description}[${index}]`, root => {
    const found = Locator.all(root, locator)[index]
    return found === undefined ? [] : [found]
  })

const telegram: Account = {
  id: 'tg',
  title: 'Ann',
  network: 'telegram',
  chats: [
    { id: 'tg:1', title: 'Ada', kind: 'Dialog' },
    { id: 'tg:2', title: 'Book club', kind: 'Group' },
  ],
}

const whatsapp: Account = {
  id: 'wa',
  title: 'Ann',
  network: 'whatsapp',
  chats: [
    { id: 'wa:1', title: 'Mira', kind: 'Dialog' },
    { id: 'wa:2', title: 'Family', kind: 'Group' },
  ],
}

// Newest first: Mira, Ada, Family, Book club.
const face = (id: string, preview: string, order: string): StoredFace => ({
  id,
  time: '12:00',
  preview,
  unread: 0,
  receipt: 'none',
  order,
  lines: [{ id: `${id}/1`, text: preview, mine: false, time: '12:00' }],
})

const faces = [
  face('wa:1', 'On my way', '40'),
  face('tg:1', 'Bring the notes.', '30'),
  face('wa:2', 'Dinner at eight', '20'),
  face('tg:2', 'Chapter four', '10'),
]

const both = UiStruct.evolve(initialModel, {
  login: () => ({ _tag: 'Closed' as const }),
  accounts: () => [telegram, whatsapp],
  selectedAccountId: () => 'tg',
  faces: () => faces,
})

const telegramOnly = UiStruct.evolve(both, {
  accounts: () => [telegram],
  faces: () => faces.filter(known => known.id.startsWith('tg:')),
})

const rows = HtmlLocator.role('listitem')

describe('the network table', () => {
  test('Telegram has every feature, the others what their client does', () => {
    expect(can('telegram', 'polls')).toBe(true)
    expect(can('telegram', 'ghost')).toBe(true)
    expect(can('discord', 'voice')).toBe(true)
    expect(NETWORKS.filter(network => can(network, 'polls'))).toEqual([
      'telegram',
      'whatsapp',
      'discord',
    ])
    expect(NETWORKS.filter(network => can(network, 'contacts'))).toEqual([
      'telegram',
      'whatsapp',
      'googlemessages',
    ])
    for (const network of NETWORKS.filter(known => known !== 'telegram')) {
      // Only Telegram's client shares live locations.
      expect(can(network, 'liveLocations')).toBe(false)
      // Their own lists: WhatsApp's favourites, Discord's servers',
      // Instagram's panel.
      expect(can(network, 'stickers')).toBe(
        ['discord', 'whatsapp', 'instagram'].includes(network),
      )
    }
  })

  test('what the shell reports from a network’s trait wins over the table', () => {
    const reported = [
      { network: 'whatsapp' as const, features: ['polls' as const] },
    ]
    expect(can('whatsapp', 'polls', reported)).toBe(true)
    // The report is the whole row: voice is no longer there.
    expect(can('whatsapp', 'voice', reported)).toBe(false)
    // A network the shell did not report keeps the page's table.
    expect(can('discord', 'voice', reported)).toBe(true)
    expect(can('whatsapp', 'voice')).toBe(true)
  })

  test('the restore takes the shell’s report into the model', () => {
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.given(both).send(
        Message.CompletedRestore({
          accounts: [telegram, whatsapp],
          features: [{ network: 'whatsapp', features: ['polls'] }],
        }),
      )
      expect(s.model.reportedFeatures).toEqual([
        { network: 'whatsapp', features: ['polls'] },
      ])
      expect(
        canHere(
          UiStruct.evolve(s.model, { selectedAccountId: () => 'wa' }),
          'polls',
        ),
      ).toBe(true)
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test('Auto-delete offers the times the network has', () => {
    const reported = [
      {
        network: 'whatsapp' as const,
        features: ['autoDelete' as const],
        autoDeleteTimes: [86_400, 604_800, 7_776_000],
      },
    ]
    expect(autoDeleteTimes('whatsapp', reported)).toEqual([
      0, 86_400, 604_800, 7_776_000,
    ])
    expect(autoDeleteTimes('telegram', reported)).toEqual([
      0, 86_400, 604_800, 2_678_400,
    ])
  })

  test('a chat belongs to the account its id is namespaced by', () => {
    expect(accountOfChat([telegram, whatsapp], 'wa:2')?.network).toBe(
      'whatsapp',
    )
    expect(accountOfChat([telegram, whatsapp], 'tg:9')?.id).toBe('tg')
    expect(networksOf([whatsapp, telegram])).toEqual(['telegram', 'whatsapp'])
    expect(showsBadges([telegram])).toBe(false)
    expect(showsBadges([telegram, whatsapp])).toBe(true)
    expect(tabNetwork(networkTab('discord'))).toBe('discord')
    expect(tabNetwork('Groups')).toBeUndefined()
  })
})

describe('a message its network refused', () => {
  const tiktok: Account = {
    id: 'tt',
    title: 'Ann',
    network: 'tiktok',
    chats: [{ id: 'tt:1', title: 'Mira', kind: 'Dialog' }],
  }
  const refused = (error: string, retry: boolean) =>
    UiStruct.evolve(both, {
      accounts: () => [telegram, tiktok],
      selectedAccountId: () => 'tt',
      maybeOpenChatId: () => Option.some('tt:1'),
      faces: () => [
        {
          ...face('tt:1', 'Hello', '50'),
          lines: [
            {
              id: '1700000000001000',
              text: 'Hello',
              mine: true,
              time: '12:00',
              failed: { error, retry },
            },
          ],
        },
      ],
    })

  test('an identity check says what to do, with Retry', () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(App, {})
      s.given(refused('TikTok wants you to verify this account', true))
        .expectMount(SwipeGestures({ back: true, reply: true }))
        .expectMount(WatchThread({ first: '1700000000001000' }))
        .expectMount(EmojiField({ text: '' }))
        .expect(HtmlLocator.role('alert'))
        .toHaveText(/Not sent: TikTok wants you to verify this account\./)
        .expect(HtmlLocator.role('button', { name: 'Retry sending' }))
        .toExist()
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test('a blocked account has no Retry', () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(App, {})
      s.given(refused('TikTok has blocked this account', false))
        .expectMount(SwipeGestures({ back: true, reply: true }))
        .expectMount(WatchThread({ first: '1700000000001000' }))
        .expectMount(EmojiField({ text: '' }))
        .expect(HtmlLocator.role('alert'))
        .toHaveText(/Not sent: TikTok has blocked this account\./)
        .expect(HtmlLocator.role('button', { name: 'Retry sending' }))
        .toHaveCount(0)
        .expect(HtmlLocator.role('button', { name: 'Delete unsent message' }))
        .toExist()
    }).pipe(Effect.scoped, Effect.runSync)
  })
})

describe('one chat list for every network', () => {
  test('rows carry their network mark once two networks are present', () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(App, {})
      s.given(both)
        .expect(rows)
        .toHaveCount(4)
        .expect(nth(rows, 0))
        .toHaveText(/Mira/)
        .expect(nth(rows, 1))
        .toHaveText(/Ada/)
        .expect(HtmlLocator.role('img', { name: 'WhatsApp' }))
        .toHaveCount(2)
        .expect(HtmlLocator.role('img', { name: 'Telegram' }))
        .toHaveCount(2)
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test('chats sort by time across networks, whatever their own sort keys', () => {
    // Telegram's key holds the date in its upper 32 bits; WhatsApp's is in
    // seconds, TikTok's and Messenger's in milliseconds.
    const at = (id: string, date: number, order: bigint): StoredFace => ({
      ...face(id, id, String(order)),
      date,
    })
    const sorted = UiStruct.evolve(both, {
      faces: () => [
        at('tg:1', 1_700_000_200, (1_700_000_200n << 32n) + 7n),
        at('wa:1', 1_700_000_300, 1_700_000_300n),
        at('wa:2', 1_700_000_100, 1_700_000_100_000n),
        at('tg:2', 1_700_000_000, 1_700_000_000n << 32n),
      ],
    })
    const chats = [telegram, whatsapp].flatMap(account => account.chats)
    expect(chats.sort(byOrder(sorted)).map(chat => chat.id)).toEqual([
      'wa:1',
      'tg:1',
      'wa:2',
      'tg:2',
    ])
  })

  test('a list of Telegram chats alone has no marks and no network tabs', () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(App, {})
      s.given(telegramOnly)
        .expect(rows)
        .toHaveCount(2)
        .expect(HtmlLocator.role('img', { name: 'Telegram' }))
        .toBeAbsent()
        .expect(HtmlLocator.role('tab', { name: 'Telegram' }))
        .toBeAbsent()
        .expect(HtmlLocator.role('tab', { name: 'Groups' }))
        .toExist()
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test('a network tab shows that network’s chats only', () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(App, {})
      s.given(both)
        .expect(HtmlLocator.role('tab', { name: 'All' }))
        .toHaveAttribute('aria-selected', 'true')
        .click(HtmlLocator.role('tab', { name: 'WhatsApp' }))
        .expect(HtmlLocator.role('tab', { name: 'WhatsApp' }))
        .toHaveAttribute('aria-selected', 'true')
        .expect(rows)
        .toHaveCount(2)
        .expect(nth(rows, 0))
        .toHaveText(/Mira/)
        .expect(nth(rows, 1))
        .toHaveText(/Family/)
        .click(HtmlLocator.role('tab', { name: 'Telegram' }))
        .expect(rows)
        .toHaveCount(2)
        .expect(nth(rows, 0))
        .toHaveText(/Ada/)
        // The kinds still filter across both networks.
        .click(HtmlLocator.role('tab', { name: 'Groups' }))
        .expect(rows)
        .toHaveCount(2)
        .expect(nth(rows, 0))
        .toHaveText(/Family/)
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test('opening another account’s chat selects that account', () => {
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.given(both)
        .send(Message.ClickedChat({ id: 'wa:2' }))
        // Its incoming message is marked read, on WhatsApp's account.
        .resolve(MarkRead, Message.CompletedQuietly())
      expect(s.model.selectedAccountId).toBe('wa')
      expect(Option.getOrUndefined(s.model.maybeOpenChatId)).toBe('wa:2')
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test('a WhatsApp chat has WhatsApp’s own entries in its menu', () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(App, {})
      s.given(both)
        .click(nth(rows, 2))
        .expectMount(SwipeGestures({ back: true, reply: true }))
        .expectMount(WatchThread({ first: 'wa:2/1' }))
        .expectMount(EmojiField({ text: '' }))
        // WhatsApp has voice messages: the record button is there.
        .expectMount(RecordButton({}))
        .resolve(MarkRead, Message.CompletedQuietly())
        .expect(HtmlLocator.role('region', { name: 'Open chat' }))
        .toHaveText(/Dinner at eight/)
        .click(HtmlLocator.role('button', { name: 'Chat menu' }))
        .expect(HtmlLocator.role('menu', { name: 'Chat menu' }))
        .toExist()
        .expect(HtmlLocator.role('button', { name: 'Auto-delete' }))
        .toExist()
        // Polls, in private chats too.
        .expect(HtmlLocator.role('button', { name: 'Create poll' }))
        .toExist()
        // Ghost mode is on every network.
        .expect(HtmlLocator.role('menuitem', { name: 'Ghost mode' }))
        .toExist()
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test('a chat’s menu shows only where it has an entry', () => {
    // Google Chat has ghost mode alone, as every network has; a shell that
    // reports nothing of it leaves the menu empty.
    for (const [reported, there] of [
      [[], true],
      [[{ network: 'googlechat', features: ['photos'] }], false],
    ] as const) {
      Effect.gen(function* () {
        const s = yield* HtmlScene.make(App, {})
        const menu = s
          .given(
            UiStruct.evolve(both, {
              accounts: () => [{ ...whatsapp, network: 'googlechat' as const }],
              reportedFeatures: () => reported,
              selectedAccountId: () => 'wa',
              maybeOpenChatId: () => Option.some('wa:1'),
              faces: all => all.filter(known => known.id === 'wa:1'),
            }),
          )
          .expectMount(SwipeGestures({ back: true, reply: true }))
          .expectMount(WatchThread({ first: 'wa:1/1' }))
          .expectMount(EmojiField({ text: '' }))
          .expect(HtmlLocator.role('button', { name: 'Chat menu' }))
        if (there) {
          menu.toExist()
        } else {
          menu.toBeAbsent()
        }
      }).pipe(Effect.scoped, Effect.runSync)
    }
  })

  test('a Telegram chat keeps everything', () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(App, {})
      s.given(both)
        .click(nth(rows, 1))
        .expectMount(SwipeGestures({ back: true, reply: true }))
        .expectMount(WatchThread({ first: 'tg:1/1' }))
        .expectMount(EmojiField({ text: '' }))
        .expectMount(RecordButton({}))
        .resolve(LoadPresence, Message.CompletedQuietly())
        .resolve(LoadBots, Message.CompletedQuietly())
        .resolve(MarkRead, Message.CompletedQuietly())
        .click(HtmlLocator.role('button', { name: 'Chat menu' }))
        .expect(HtmlLocator.role('button', { name: 'Auto-delete' }))
        .toExist()
        .expect(HtmlLocator.role('menuitem', { name: 'Ghost mode' }))
        .toExist()
    }).pipe(Effect.scoped, Effect.runSync)
  })
})

describe('Add account', () => {
  const adding = (inApp: boolean) =>
    UiStruct.evolve(both, { inApp: () => inApp })

  test('lists the networks; in the browser only Telegram logs in', () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(App, {})
      s.given(adding(false))
        .click(HtmlLocator.role('button', { name: 'Menu' }))
        .click(HtmlLocator.role('button', { name: 'Accounts' }))
        .click(HtmlLocator.role('button', { name: 'Add account' }))
        .expect(HtmlLocator.role('region', { name: 'Add account' }))
        .toExist()
        .expect(HtmlLocator.role('listitem'))
        .toHaveCount(6)
        .expect(HtmlLocator.role('button', { name: 'WhatsApp' }))
        .toHaveText('WhatsAppAvailable in the desktop and Android apps')
        .expect(HtmlLocator.role('button', { name: 'Telegram' }))
        .toHaveText('Telegram')
        .click(HtmlLocator.role('button', { name: 'Discord' }))
        .expect(HtmlLocator.role('region', { name: 'Discord login' }))
        .toExist()
        .expect(HtmlLocator.role('status'))
        .toHaveText('Available in the desktop and Android apps')
        .click(HtmlLocator.role('button', { name: 'Other networks' }))
        .expect(HtmlLocator.role('region', { name: 'Add account' }))
        .toExist()
        .click(HtmlLocator.role('button', { name: 'Cancel' }))
        .expect(HtmlLocator.role('region', { name: 'Add account' }))
        .toBeAbsent()
        .expect(rows)
        .toHaveCount(4)
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test('in the apps a network says its login comes with its client', () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(App, {})
      s.given(adding(true))
        .click(HtmlLocator.role('button', { name: 'Menu' }))
        .click(HtmlLocator.role('button', { name: 'Accounts' }))
        .click(HtmlLocator.role('button', { name: 'Add account' }))
        .expect(HtmlLocator.role('button', { name: 'WhatsApp' }))
        .toHaveText('WhatsApp')
        .click(HtmlLocator.role('button', { name: 'WhatsApp' }))
        .expect(HtmlLocator.role('status'))
        .toHaveText('The WhatsApp login arrives with its client.')
    }).pipe(Effect.scoped, Effect.runSync)
  })

  // The app's shell has WhatsApp's client (desktop/src/whatsapp.rs).
  const withWhatsApp = UiStruct.evolve(adding(true), {
    networks: () => ['telegram', 'whatsapp'] as const,
  })

  test('WhatsApp begins its login, turns codes over, and gives it up', () => {
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.given(UiStruct.evolve(withWhatsApp, { login: () => Login.Choosing() }))
        .send(Message.ClickedNetwork({ network: 'whatsapp' }))
        .resolve(
          BeginNetworkLogin,
          Message.SucceededAuthenticate({
            result: {
              _tag: 'Qr',
              id: 'wa-new',
              image: 'data:image/png;base64,AA',
            },
            sourceId: '',
          }),
        )
      expect(s.model.login).toEqual(
        Login.Network({
          network: 'whatsapp',
          id: 'wa-new',
          image: 'data:image/png;base64,AA',
        }),
      )
      // A new code (WhatsApp turns them over) replaces the old one.
      s.send(
        Message.SucceededAuthenticate({
          result: {
            _tag: 'Qr',
            id: 'wa-new',
            image: 'data:image/png;base64,BB',
          },
          sourceId: 'wa-new',
        }),
      )
      expect(s.model.login).toEqual(
        Login.Network({
          network: 'whatsapp',
          id: 'wa-new',
          image: 'data:image/png;base64,BB',
        }),
      )
      // Other networks: the account the login began goes.
      s.send(Message.ClickedAddAccount()).resolve(
        Disconnect,
        Message.CompletedDisconnect(),
      )
      expect(s.model.login).toEqual(Login.Choosing())
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test('WhatsApp’s login view draws the QR code', () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(App, {})
      s.given(
        UiStruct.evolve(withWhatsApp, {
          login: () =>
            Login.Network({
              network: 'whatsapp',
              id: 'wa-new',
              image: 'data:image/png;base64,AA',
            }),
        }),
      )
        .expect(HtmlLocator.role('region', { name: 'WhatsApp login' }))
        .toExist()
        .expect(HtmlLocator.role('img', { name: 'WhatsApp login QR code' }))
        .toHaveAttribute('src', 'data:image/png;base64,AA')
        .expect(HtmlLocator.role('region', { name: 'WhatsApp login' }))
        .toHaveText(/Linked devices/)
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test('WhatsApp gives a code to type on the phone, for a number', () => {
    const answer = (result: AuthResult) =>
      Message.SucceededAuthenticate({ result, sourceId: '' })
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      const qr = { _tag: 'Qr', id: 'wa-1', image: 'data:,' } as const
      s.given(UiStruct.evolve(withWhatsApp, { login: () => Login.Choosing() }))
        .send(Message.ClickedNetwork({ network: 'whatsapp' }))
        .resolve(BeginNetworkLogin, answer(qr))
        // The QR code's login goes, and nothing begins without a number.
        .send(Message.ClickedNetwork({ network: 'whatsapp', method: 'Phone' }))
        .resolve(Disconnect, Message.CompletedDisconnect())
        .send(Message.ClickedPhoneLogin())
      expect(s.model.error).toBe('Enter your phone number')
      const code = { _tag: 'PairCode', id: 'wa-2', code: 'ABCD2345' } as const
      s.send(Message.UpdatedPhone({ value: Redacted.make('+1 555 000 1111') }))
        .send(Message.ClickedPhoneLogin())
        .resolve(StoreRecentCountries, Message.CompletedQuietly())
        .resolve(BeginNetworkLogin, answer(code))
      expect(s.model.login).toEqual(
        Login.Network({
          network: 'whatsapp',
          method: 'Phone',
          id: 'wa-2',
          code: 'ABCD2345',
        }),
      )
      const shown = yield* HtmlScene.make(App, {})
      shown
        .given(s.model)
        .expect(HtmlLocator.role('status'))
        .toHaveText('ABCD-2345')
        .expect(HtmlLocator.role('region', { name: 'WhatsApp login' }))
        .toHaveText(/Link with phone number instead/)
        .expect(HtmlLocator.role('button', { name: 'Use a QR code instead' }))
        .toExist()
    }).pipe(Effect.scoped, Effect.runSync)
  })

  // The app's shell has Messenger's client (desktop/src/messenger.rs).
  const withMessenger = UiStruct.evolve(adding(true), {
    networks: () => ['telegram', 'messenger'] as const,
  })

  test('Messenger opens its login window, says why it failed, and gives it up', () => {
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.given(UiStruct.evolve(withMessenger, { login: () => Login.Choosing() }))
        .send(Message.ClickedNetwork({ network: 'messenger' }))
        .resolve(
          BeginNetworkLogin,
          Message.SucceededAuthenticate({
            result: { _tag: 'Window', id: 'fb-new' },
            sourceId: '',
          }),
        )
      expect(s.model.login).toEqual(
        Login.Network({ network: 'messenger', id: 'fb-new' }),
      )
      expect(s.model.status).toBe('Ready')
      s.send(
        Message.FailedAuthenticate({
          error: 'The Messenger login window was closed.',
          sourceId: 'fb-new',
        }),
      )
      expect(s.model.error).toBe('The Messenger login window was closed.')
      // Other networks: the account the login began goes, with its window.
      s.send(Message.ClickedAddAccount()).resolve(
        Disconnect,
        Message.CompletedDisconnect(),
      )
      expect(s.model.login).toEqual(Login.Choosing())
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test('a login window that opens after the login was left is closed', () => {
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.given(UiStruct.evolve(withMessenger, { login: () => Login.Choosing() }))
        .send(
          Message.SucceededAuthenticate({
            result: { _tag: 'Window', id: 'fb-late' },
            sourceId: '',
          }),
        )
        .resolve(Disconnect, Message.CompletedDisconnect())
      expect(s.model.login).toEqual(Login.Choosing())
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test('Messenger’s login view points to the window', () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(App, {})
      s.given(
        UiStruct.evolve(withMessenger, {
          login: () => Login.Network({ network: 'messenger', id: 'fb-new' }),
        }),
      )
        .expect(HtmlLocator.role('region', { name: 'Messenger login' }))
        .toExist()
        .expect(HtmlLocator.role('status'))
        .toHaveText('Log in to Facebook in the window that opened.')
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test('Instagram logs in on its own page in a window, as Messenger does', () => {
    const withInstagram = UiStruct.evolve(adding(true), {
      networks: () => ['telegram', 'instagram'] as const,
    })
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.given(UiStruct.evolve(withInstagram, { login: () => Login.Choosing() }))
        .send(Message.ClickedNetwork({ network: 'instagram' }))
        .resolve(
          BeginNetworkLogin,
          Message.SucceededAuthenticate({
            result: { _tag: 'Window', id: 'ig-new' },
            sourceId: '',
          }),
        )
      expect(s.model.login).toEqual(
        Login.Network({ network: 'instagram', id: 'ig-new' }),
      )
      const view = yield* HtmlScene.make(App, {})
      view
        .given(
          UiStruct.evolve(withInstagram, {
            login: () => Login.Network({ network: 'instagram', id: 'ig-new' }),
          }),
        )
        .expect(HtmlLocator.role('region', { name: 'Instagram login' }))
        .toExist()
        .expect(HtmlLocator.role('status'))
        .toHaveText('Log in to Instagram in the window that opened.')
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test('TikTok’s login view points to the window and says what works in it', () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(App, {})
      s.given(
        UiStruct.evolve(adding(true), {
          networks: () => ['telegram', 'tiktok'] as const,
          login: () => Login.Network({ network: 'tiktok', id: 'tt-new' }),
        }),
      )
        .expect(HtmlLocator.role('status'))
        .toHaveText('Log in to TikTok in the window that opened.')
        .expect(HtmlLocator.role('region', { name: 'TikTok login' }))
        .toHaveText(/Google, Facebook or Apple does not work here/)
    }).pipe(Effect.scoped, Effect.runSync)
  })

  // Built without an account to try them on (docs/plans/new-networks.md).
  test('an untried network is listed only where its client is, and says so', () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(App, {})
      s.given(
        UiStruct.evolve(adding(true), {
          networks: () => ['telegram', 'googlemessages'] as const,
          login: () => Login.Choosing(),
        }),
      )
        .expect(HtmlLocator.role('button', { name: 'Google Messages' }))
        .toHaveText(/Experimental$/)
        .expect(HtmlLocator.role('button', { name: 'Signal' }))
        .toBeAbsent()
        .expect(HtmlLocator.role('button', { name: 'Google Chat' }))
        .toBeAbsent()
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test('Signal logs in by a code, Google Chat in a window', () => {
    const at = (network: 'signal' | 'googlechat') =>
      UiStruct.evolve(adding(true), {
        networks: () => ['telegram', network] as const,
        login: () =>
          Login.Network({
            network,
            id: 'new',
            ...(network === 'googlechat'
              ? {}
              : { image: 'data:image/png;base64,AA' }),
          }),
      })
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(App, {})
      s.given(at('signal'))
        .expect(HtmlLocator.role('img', { name: 'Signal login QR code' }))
        .toExist()
        .expect(HtmlLocator.role('region', { name: 'Signal login' }))
        .toHaveText(
          /Experimental: not yet tested.*Linked devices.*only new ones/,
        )
      // Signal cannot scan the screen of the phone it is on.
      const phone = yield* HtmlScene.make(App, {})
      phone
        .given(UiStruct.evolve(at('signal'), { androidApp: () => true }))
        .expect(HtmlLocator.role('img', { name: 'Signal login QR code' }))
        .toExist()
        .expect(HtmlLocator.role('region', { name: 'Signal login' }))
        .toHaveText(/Photograph this code.*takes no link or saved picture/)
      const failed = yield* HtmlScene.make(App, {})
      failed
        .given(
          UiStruct.evolve(at('signal'), { error: () => 'No more devices' }),
        )
        .expect(HtmlLocator.role('img', { name: 'Signal login QR code' }))
        .toBeAbsent()
        .click(HtmlLocator.role('button', { name: 'Try again' }))
        .resolve(
          BeginNetworkLogin,
          Message.FailedAuthenticate({ error: 'Still none', sourceId: '' }),
        )
        .resolve(Disconnect, Message.CompletedDisconnect())
        .expect(HtmlLocator.role('alert'))
        .toHaveText(/Still none/)
      const chat = yield* HtmlScene.make(App, {})
      chat
        .given(at('googlechat'))
        .expect(HtmlLocator.role('status'))
        .toHaveText('Log in to Google in the window that opened.')
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test('the bar of chosen chats offers what the networks in the list can', () => {
    const chat: Account = {
      ...whatsapp,
      network: 'googlechat',
      chats: [{ id: 'wa:1', title: 'Mira', kind: 'Dialog' }],
    }
    const bar = HtmlLocator.role('toolbar', { name: 'Chosen chats' })
    const choosing = (accounts: ReadonlyArray<Account>) =>
      UiStruct.evolve(both, {
        accounts: () => accounts,
        faces: () =>
          faces.filter(known =>
            accounts.some(({ chats }) =>
              chats.some(({ id }) => id === known.id),
            ),
          ),
        rooms: rooms => ({ ...rooms, chosen: Option.some(['wa:1']) }),
      })
    Effect.gen(function* () {
      const alone = yield* HtmlScene.make(App, {})
      alone
        .given(choosing([chat]))
        .expect(bar)
        .toHaveText(/1 chosen/)
        .expect(HtmlLocator.role('button', { name: 'Mute' }))
        .toBeAbsent()
        .expect(HtmlLocator.role('button', { name: 'Pin' }))
        .toBeAbsent()
        .expect(HtmlLocator.role('button', { name: 'Archive' }))
        .toBeAbsent()
      // Beside a Telegram chat it is there, for when that one is chosen.
      const beside = yield* HtmlScene.make(App, {})
      beside
        .given(choosing([telegram, chat]))
        .expect(HtmlLocator.role('button', { name: 'Mute' }))
        .toBeDisabled()
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test('chats are not chosen where the bar of chosen ones could do nothing', () => {
    const at = (network: 'tiktok' | 'whatsapp') =>
      UiStruct.evolve(both, {
        accounts: () => [{ ...whatsapp, network }],
        faces: () => faces.filter(known => known.id.startsWith('wa:')),
        menuOpen: () => true,
      })
    const choose = HtmlLocator.role('button', { name: 'Choose chats' })
    Effect.gen(function* () {
      const tiktok = yield* HtmlScene.make(App, {})
      tiktok.given(at('tiktok')).expect(choose).toBeAbsent()
      const able = yield* HtmlScene.make(App, {})
      able.given(at('whatsapp')).expect(choose).toExist()
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test('media to view once says so outside Telegram, with no timer to start', () => {
    const signal: Account = {
      id: 'sg',
      title: 'Ann',
      network: 'signal',
      chats: [{ id: 'sg:1', title: 'Mira', kind: 'Dialog' }],
    }
    const media = {
      kind: 'photo' as const,
      fileId: 5,
      width: 100,
      height: 100,
      duration: 0,
      name: '',
      mime: 'image/jpeg',
      size: 10,
      caption: '',
      secret: true,
      spoiler: false,
    }
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(App, {})
      s.given(
        UiStruct.evolve(both, {
          accounts: () => [signal],
          selectedAccountId: () => 'sg',
          maybeOpenChatId: () => Option.some('sg:1'),
          faces: () => [
            {
              ...face('sg:1', '', '1'),
              lines: [{ id: 'm', text: '', mine: false, time: '12:00', media }],
            },
          ],
        }),
      )
        .expect(HtmlLocator.role('region', { name: 'Open chat' }))
        .toHaveText(/View once · kept here/)
        .expect(HtmlLocator.role('button', { name: /view once/ }))
        .toBeAbsent()
        .expectMount(SwipeGestures({ back: true, reply: true }))
        .expectMount(WatchThread({ first: 'm' }))
        .expectMount(EmojiField({ text: '' }))
        .expectMount(RecordButton({}))
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test('Google Messages logs in with Google, then by an emoji on the phone', () => {
    const region = HtmlLocator.role('region', { name: 'Google Messages login' })
    const again = HtmlLocator.role('button', { name: 'Try again' })
    const step = (emoji: string) =>
      Message.SucceededAuthenticate({
        result: { _tag: 'Emoji', id: 'gm-new', emoji },
        sourceId: 'gm-new',
      })
    const at = (login: Partial<Login & { readonly _tag: 'Network' }>) =>
      UiStruct.evolve(adding(true), {
        networks: () => ['telegram', 'googlemessages'] as const,
        login: () =>
          Login.Network({ network: 'googlemessages', id: 'gm-new', ...login }),
      })
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(App, {})
      s.given(at({}))
        .expect(HtmlLocator.role('status'))
        .toHaveText('Log in to Google in the window that opened.')
        .expect(region)
        .toHaveText(
          /Device pairing.*click once on an empty place.*whole Google account.*may not be secure/,
        )
        .expect(again)
        .toBeAbsent()
        .expect(HtmlLocator.role('button', { name: /log in as a tablet/ }))
        .toExist()
      const waiting = yield* HtmlScene.make(App, {})
      waiting
        .given(at({ emoji: '' }))
        .expect(HtmlLocator.role('status'))
        .toHaveText(
          /click once on an empty place.*Waiting for your phone.*wait here for the emoji first/,
        )
      // The window closed, or Google refused: said, and tried again.
      const closed = yield* HtmlScene.make(App, {})
      closed
        .given(UiStruct.evolve(at({}), { error: () => 'Closed' }))
        .expect(region)
        .toHaveText(/The login did not finish/)
        .expect(again)
        .toExist()
      const shown = yield* HtmlScene.make(App, {})
      shown
        .given(at({ emoji: '🦊' }))
        .expect(HtmlLocator.role('img', { name: '🦊' }))
        .toExist()
        .expect(HtmlLocator.role('status'))
        .toHaveText(
          /^Open Google Messages on your phone and tap this emoji\..*this same phone, remember the emoji/,
        )
      // A wrong emoji: said, no longer shown, and tried again.
      const wrong = yield* HtmlScene.make(App, {})
      wrong
        .given(UiStruct.evolve(at({ emoji: '🦊' }), { error: () => 'Wrong' }))
        .expect(HtmlLocator.role('img', { name: '🦊' }))
        .toBeAbsent()
        .expect(again)
        .toExist()
    }).pipe(Effect.scoped, Effect.runSync)
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.given(at({ again: 'gm-old' })).send(step(''))
      expect(s.model.login).toMatchObject({ emoji: '', again: 'gm-old' })
      s.send(step('🦊'))
      expect(s.model.login).toMatchObject({ emoji: '🦊', id: 'gm-new' })
      // Tried again, it is still the same person's.
      s.send(
        Message.ClickedNetwork({ network: 'googlemessages', method: 'Window' }),
      )
      expect(s.model.login).toEqual(
        Login.Network({
          network: 'googlemessages',
          method: 'Window',
          again: 'gm-old',
        }),
      )
      s.resolve(Disconnect, Message.CompletedDisconnect()).resolve(
        BeginNetworkLogin,
        Message.FailedAuthenticate({ error: 'No window', sourceId: '' }),
      )
      expect(s.model.error).toBe('No window')
      // Nothing opens before it is said how the phone lists this app: Google's
      // page covers a phone's whole screen. So too for a login again.
      for (const again of [undefined, 'gm-old']) {
        const story = yield* Story.make(App, {})
        story
          .given(
            UiStruct.evolve(adding(true), {
              networks: () => ['telegram', 'googlemessages'] as const,
              accounts: (): ReadonlyArray<Account> => [
                {
                  id: 'gm-old',
                  title: 'Ann',
                  user: 'ann',
                  network: 'googlemessages',
                  chats: [],
                },
              ],
              login: () => Login.Choosing(),
            }),
          )
          .send(
            again === undefined
              ? Message.ClickedNetwork({ network: 'googlemessages' })
              : Message.ClickedAccountLogin({ accountId: again }),
          )
        const first = yield* HtmlScene.make(App, {})
        first
          .given(story.model)
          .expect(region)
          .toHaveText(/one website connected at a time.*Device pairing/)
          .click(HtmlLocator.role('button', { name: 'Log in as a tablet' }))
          .resolve(
            BeginNetworkLogin,
            Message.FailedAuthenticate({ error: 'No window', sourceId: '' }),
          )
          .expect(
            HtmlLocator.role('button', { name: 'Log in as a website instead' }),
          )
          .toExist()
      }
      // As a tablet, beside Messages for web; and so again when tried again.
      const beside = Login.Network({
        network: 'googlemessages',
        method: 'Window',
        again: 'gm-old',
        beside: true,
      })
      for (const said of [{ beside: true }, {}]) {
        s.send(
          Message.ClickedNetwork({
            network: 'googlemessages',
            method: 'Window',
            ...said,
          }),
        )
        expect(s.model.login).toEqual(beside)
        s.resolve(
          BeginNetworkLogin,
          Message.FailedAuthenticate({ error: 'No window', sourceId: '' }),
        )
      }
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test('LinkedIn and X log in in a window, and can be tried again', () => {
    for (const [network, name] of [
      ['linkedin', 'LinkedIn'],
      ['x', 'X'],
    ] as const) {
      expect(triesAgain(network)).toBe(true)
      Effect.gen(function* () {
        const s = yield* HtmlScene.make(App, {})
        s.given(
          UiStruct.evolve(adding(true), {
            networks: () => ['telegram', network] as const,
            login: () => Login.Network({ network, id: 'new' }),
          }),
        )
          .expect(HtmlLocator.role('region', { name: `${name} login` }))
          .toHaveText(/Experimental: not yet tested.*Continuing with Google/)
      }).pipe(Effect.scoped, Effect.runSync)
    }
  })

  test('Slack begins its login once both keys are given', () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(App, {})
      s.given(
        UiStruct.evolve(adding(true), {
          networks: () => ['telegram', 'slack'] as const,
          login: () => Login.Choosing(),
        }),
      )
        .click(HtmlLocator.role('button', { name: 'Slack' }))
        .expect(HtmlLocator.role('region', { name: 'Slack login' }))
        .toHaveText(/Experimental: not yet tested.*connections:write/)
        .expect(HtmlLocator.role('link', { name: /Make the app/ }))
        .toHaveAttribute('href', SLACK_APP_PAGE)
        .expect(HtmlLocator.role('button', { name: 'Log in' }))
        .toHaveAttribute('disabled')
        .type(HtmlLocator.label('App-Level Token'), 'xapp-1')
        .type(HtmlLocator.label('User OAuth Token'), 'xoxp-1')
        .click(HtmlLocator.role('button', { name: 'Log in' }))
        .resolve(
          BeginNetworkLogin,
          Message.FailedAuthenticate({
            error: 'Slack does not take this User OAuth Token (xoxp-)',
            sourceId: '',
          }),
        )
        // What was typed stays, to be put right.
        .expect(HtmlLocator.role('button', { name: 'Log in' }))
        .toHaveAttribute('disabled', false)
    }).pipe(Effect.scoped, Effect.runSync)
    // The description fits in the link whole.
    const given = new URL(SLACK_APP_PAGE).searchParams.get('manifest_json')
    expect(JSON.parse(given ?? '')).toMatchObject({
      settings: { socket_mode_enabled: true },
    })
  })

  test('Telegram goes to its login', () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(App, {})
      s.given(adding(false))
        .click(HtmlLocator.role('button', { name: 'Menu' }))
        .click(HtmlLocator.role('button', { name: 'Accounts' }))
        .click(HtmlLocator.role('button', { name: 'Add account' }))
        .click(HtmlLocator.role('button', { name: 'Telegram' }))
        .resolve(
          BeginLogin,
          Message.FailedAuthenticate({ error: 'Try again', sourceId: '' }),
        )
        .expect(HtmlLocator.role('region', { name: 'Telegram login' }))
        .toExist()
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test('Discord starts QR login in the apps once its client is present', () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(App, {})
      s.given(
        UiStruct.evolve(both, {
          inApp: () => true,
          networks: () => ['telegram', 'discord'],
        }),
      )
        .click(HtmlLocator.role('button', { name: 'Menu' }))
        .click(HtmlLocator.role('button', { name: 'Accounts' }))
        .click(HtmlLocator.role('button', { name: 'Add account' }))
        .click(HtmlLocator.role('button', { name: 'Discord' }))
        .resolve(
          BeginNetworkLogin,
          Message.SucceededAuthenticate({
            result: {
              _tag: 'Qr',
              id: 'dc-login-1',
              image: 'data:image/png;base64,AA==',
            },
            sourceId: '',
          }),
        )
        .expect(HtmlLocator.role('region', { name: 'Discord login' }))
        .toExist()
        .expect(HtmlLocator.role('img', { name: 'Discord login QR code' }))
        .toExist()
    }).pipe(Effect.scoped, Effect.runSync)
  })

  // The app's shell has Discord's client, with its QR code and its window.
  const withDiscord = UiStruct.evolve(adding(true), {
    networks: () => ['telegram', 'discord'] as const,
  })
  const discordQr = Login.Network({
    network: 'discord',
    id: 'dc-qr',
    image: 'data:image/png;base64,AA==',
  })
  const begun = (s: {
    readonly pending: ReadonlyArray<{
      readonly command: { readonly name: string; readonly args: unknown }
    }>
  }) => s.pending.map(({ command }) => [command.name, command.args])

  test('Discord’s view offers its QR code and its login window', () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(App, {})
      s.given(UiStruct.evolve(withDiscord, { login: () => discordQr }))
        .expect(HtmlLocator.role('img', { name: 'Discord login QR code' }))
        .toExist()
        .expect(
          HtmlLocator.role('button', {
            name: 'Log in with email or phone instead',
          }),
        )
        .toExist()
        .click(
          HtmlLocator.role('button', {
            name: 'Log in with email or phone instead',
          }),
        )
        .resolve(Disconnect, Message.CompletedDisconnect())
        .resolve(
          BeginNetworkLogin,
          Message.SucceededAuthenticate({
            result: { _tag: 'Window', id: 'dc-window' },
            sourceId: '',
          }),
        )
        .expect(HtmlLocator.role('status'))
        .toHaveText('Log in to Discord in the window that opened.')
        .expect(HtmlLocator.role('region', { name: 'Discord login' }))
        .toHaveText(/a captcha, appear in that window/)
        .expect(HtmlLocator.role('img', { name: 'Discord login QR code' }))
        .toBeAbsent()
        .expect(HtmlLocator.role('button', { name: 'Use a QR code instead' }))
        .toExist()
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test('Discord’s window replaces its QR login, and the QR code comes back', () => {
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.given(UiStruct.evolve(withDiscord, { login: () => discordQr })).send(
        Message.ClickedNetwork({ network: 'discord', method: 'Window' }),
      )
      // The QR login under way goes; the window's begins.
      expect(begun(s)).toEqual(
        expect.arrayContaining([
          ['BeginNetworkLogin', { network: 'discord', method: 'Window' }],
          ['Disconnect', { id: 'dc-qr' }],
        ]),
      )
      s.resolve(Disconnect, Message.CompletedDisconnect()).resolve(
        BeginNetworkLogin,
        Message.SucceededAuthenticate({
          result: { _tag: 'Window', id: 'dc-window' },
          sourceId: '',
        }),
      )
      const inWindow = Login.Network({
        network: 'discord',
        method: 'Window',
        id: 'dc-window',
      })
      expect(s.model.login).toEqual(inWindow)
      expect(s.model.status).toBe('Ready')
      // Polling answers the window's step while it is open.
      s.send(
        Message.SucceededAuthenticate({
          result: { _tag: 'Window', id: 'dc-window' },
          sourceId: 'dc-window',
        }),
      )
      expect(s.model.login).toEqual(inWindow)
      // Closed: Try again opens the window again.
      s.send(
        Message.FailedAuthenticate({
          error: 'The Discord login window was closed.',
          sourceId: 'dc-window',
        }),
      ).send(Message.ClickedNetwork({ network: 'discord', method: 'Window' }))
      expect(begun(s)).toEqual(
        expect.arrayContaining([
          ['BeginNetworkLogin', { network: 'discord', method: 'Window' }],
          ['Disconnect', { id: 'dc-window' }],
        ]),
      )
      s.resolve(Disconnect, Message.CompletedDisconnect()).resolve(
        BeginNetworkLogin,
        Message.SucceededAuthenticate({
          result: { _tag: 'Window', id: 'dc-window-2' },
          sourceId: '',
        }),
      )
      // Back to the QR code: a QR login begins in place of the window's.
      s.send(Message.ClickedNetwork({ network: 'discord', method: 'Qr' }))
      expect(begun(s)).toEqual(
        expect.arrayContaining([
          ['BeginNetworkLogin', { network: 'discord', method: 'Qr' }],
          ['Disconnect', { id: 'dc-window-2' }],
        ]),
      )
      s.resolve(Disconnect, Message.CompletedDisconnect()).resolve(
        BeginNetworkLogin,
        Message.SucceededAuthenticate({
          result: {
            _tag: 'Qr',
            id: 'dc-qr-2',
            image: 'data:image/png;base64,BB==',
          },
          sourceId: '',
        }),
      )
      expect(s.model.login).toEqual(
        Login.Network({
          network: 'discord',
          method: 'Qr',
          id: 'dc-qr-2',
          image: 'data:image/png;base64,BB==',
        }),
      )
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test('Try again on Discord begins the way the person chose', () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(App, {})
      s.given(
        UiStruct.evolve(withDiscord, {
          login: () =>
            Login.Network({
              network: 'discord',
              method: 'Window',
              id: 'dc-window',
            }),
          error: () => 'The Discord login window was closed.',
        }),
      )
        .click(HtmlLocator.role('button', { name: 'Try again' }))
        .check(current =>
          expect(begun(current)).toContainEqual([
            'BeginNetworkLogin',
            { network: 'discord', method: 'Window' },
          ]),
        )
        .resolve(Disconnect, Message.CompletedDisconnect())
        .resolve(
          BeginNetworkLogin,
          Message.SucceededAuthenticate({
            result: { _tag: 'Window', id: 'dc-window-2' },
            sourceId: '',
          }),
        )
        .expect(HtmlLocator.role('status'))
        .toHaveText('Log in to Discord in the window that opened.')
    }).pipe(Effect.scoped, Effect.runSync)
  })
})

describe('message ids that are not numbers', () => {
  const line = (id: string, date: number) => ({
    id,
    date,
    text: '',
    mine: true,
    time: '',
  })

  test('another network’s ids are its server’s', () => {
    expect(isServerId('3EB0D6039928C032B141B5', 'whatsapp')).toBe(true)
    // A Discord snowflake: digits past a double's safe range.
    expect(isServerId('1500000000000000004', 'discord')).toBe(true)
    // Google Messages: the phone's own row numbers.
    expect(isServerId('4711', 'googlemessages')).toBe(true)
    // One of this client's own, for a message on its way.
    expect(isServerId('local-4711', 'googlemessages')).toBe(false)
    expect(isServerId('outbox-1', 'messenger')).toBe(false)
    expect(isServerId('1048576', 'telegram')).toBe(true)
    // Telegram's temporary id for a message on its way.
    expect(isServerId('1048577', 'telegram')).toBe(false)
    expect(isServerId('', 'telegram')).toBe(false)
  })

  test('read ticks follow the time WhatsApp gives', () => {
    expect(isRead('1700000100', line('3EB0AA', 1_700_000_000))).toBe(true)
    expect(isRead('1700000100', line('3EB0BB', 1_700_000_200))).toBe(false)
    expect(isRead('0', line('3EB0CC', 1_700_000_000))).toBe(false)
    expect(isRead('2097152', line('1048576', 0))).toBe(true)
    expect(isRead(undefined, line('3EB0DD', 1))).toBe(false)
  })

  test('a time mark never compares with an id', () => {
    // Messenger: end-to-end ids are random 64-bit numbers.
    expect(
      isRead('@1700000100', line('7311986400125235112', 1_700_000_000)),
    ).toBe(true)
    expect(isRead('@1700000100', line('12', 1_700_000_200))).toBe(false)
    expect(isRead('@1700000100', line('3EB0AA', 1_700_000_100))).toBe(true)
    expect(isRead('@x', line('12', 1))).toBe(false)
  })

  test('order in a thread is by time', () => {
    expect(comesAfter(line('3EB0BB', 20), line('3EB0AA', 10), 'whatsapp')).toBe(
      true,
    )
    expect(comesAfter(line('3EB0AA', 10), line('3EB0BB', 20), 'whatsapp')).toBe(
      false,
    )
    expect(comesAfter(line('2097152', 1), line('1048576', 9), 'telegram')).toBe(
      true,
    )
    // Discord's are too long for a number, and a message with several files
    // is a line for each.
    const [one, two] = ['1500000000000000001', '1500000000000000002']
    expect(comesAfter(line(two, 1), line(one, 9), 'discord')).toBe(true)
    expect(comesAfter(line(one, 9), line(two, 1), 'discord')).toBe(false)
    expect(comesAfter(line(`${one}#1`, 9), line(one, 9), 'discord')).toBe(true)
    // Messenger's numbers say nothing of order.
    expect(
      comesAfter(line('2097152', 1), line('1048576', 9), 'messenger'),
    ).toBe(false)
    expect(comesAfter(line('3EB0AA', 10), undefined, 'whatsapp')).toBe(true)
  })
})

test("a profile's number has one plus, and a short one has none", () => {
  expect(phoneLabel('15550101000')).toBe('+15550101000')
  expect(phoneLabel('+1 555 0101')).toBe('+1 555 0101')
  expect(phoneLabel('72345')).toBe('72345')
  expect(phoneLabel('')).toBe('')
})
