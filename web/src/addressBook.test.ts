import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Locator } from 'effect/ui/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

// First, as in the app: addressBookView.ts and main.ts import each other.
import './main'
import {
  type Book,
  type Joined,
  type Member,
  PeopleRequest,
  emptyBook,
  foundFor,
  hasBook,
  oneRowEach,
  rowFace,
  sameRow,
} from './addressBookState'
import {
  CallPeople,
  FindMemberChat,
  ImportPhoneContacts,
  ReadVcfFiles,
} from './addressBookView'
import { LoadBots } from './botCalls'
import { LiveEvent, type StoredFace } from './chatFace'
import { StoreSettings } from './commands'
import { FindContactChat } from './contactsView'
import { EmojiField } from './emojiField'
import { SwipeGestures } from './gestures'
import { LoadKnown, knownPeople, matching } from './knownPeople'
import {
  App,
  LoadHistory,
  LoadPresence,
  Message,
  type Model,
  backMessage,
  initialModel,
} from './main'
import { faceHere } from './readHere'
import { RecordButton } from './recordButton'

const face = (id: string, extra: Partial<StoredFace> = {}): StoredFace => ({
  id,
  time: '09:00',
  preview: 'hi',
  unread: 0,
  receipt: 'none',
  lines: [],
  ...extra,
})

const ann = (network: string, account: string, chat: string): Member => ({
  network,
  account,
  chat,
  name: 'Ann',
})

const annOnTelegram = ann('telegram', 't', 't:1')
const annOnWhatsApp = ann('whatsapp', 'w', 'w:1')

const joinedAnn: Joined = {
  id: 'p1',
  name: 'Ann',
  members: [annOnTelegram, annOnWhatsApp],
}

const book = (extra: Partial<Book> = {}): Book => ({ ...emptyBook, ...extra })

const base: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [
    {
      id: 't',
      title: 'Me',
      network: 'telegram',
      chats: [
        { id: 't:1', title: 'Ann', kind: 'Dialog' },
        { id: 't:2', title: 'Bob', kind: 'Dialog' },
        { id: 't:3', title: 'A group', kind: 'Group' },
      ],
    },
    {
      id: 'w',
      title: 'Me too',
      network: 'whatsapp',
      chats: [{ id: 'w:1', title: 'Ann W', kind: 'Dialog' }],
    },
  ],
  selectedAccountId: 't',
  reportedFeatures: [{ network: 'whatsapp', features: ['matchContacts'] }],
  faces: [
    face('t:1', { unread: 2, date: 100, order: '100', muted: true }),
    face('t:2', { unread: 1, date: 90, order: '90' }),
    face('t:3', { date: 80, order: '80' }),
    face('w:1', { unread: 3, date: 200, order: '200' }),
  ],
})

const withPeople = (
  people: Partial<Model['addressBook']>,
  model = base,
): Model =>
  UiStruct.evolve(model, {
    addressBook: current => ({ ...current, loaded: true, ...people }),
  })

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

const nth = (locator: Locator.Locator, index: number): Locator.Locator =>
  Locator.make(`${locator.description}[${index}]`, root => {
    const found = Locator.all(root, locator)[index]
    return found === undefined ? [] : [found]
  })

const quiet = Message.CompletedQuietly()

// Rules

test('one row per joined person: the first of their chats in the list', () => {
  const chats = [{ id: 'w:1' }, { id: 't:2' }, { id: 't:1' }, { id: 'x:9' }]
  expect(oneRowEach([joinedAnn], chats).map(chat => chat.id)).toEqual([
    'w:1',
    't:2',
    'x:9',
  ])
  expect(oneRowEach([], chats)).toBe(chats)
  expect(sameRow([joinedAnn], 'w:1', 't:1')).toBe(true)
  expect(sameRow([joinedAnn], 'w:1', 't:2')).toBe(false)
  expect(sameRow([], 't:2', 't:2')).toBe(true)
})

test("a person's row adds up the unread, and is muted only when all are", () => {
  const faces = new Map(base.faces.map(one => [one.id, one]))
  const merged = Option.getOrThrow(
    rowFace([joinedAnn], 'w:1', id => faces.get(id)),
  )
  expect(merged.unread).toBe(5)
  expect(merged.muted).toBe(false)
  expect(merged.preview).toBe('hi')
  // Alone in the list, or of no one joined: as it is.
  expect(Option.isNone(rowFace([joinedAnn], 't:2', id => faces.get(id)))).toBe(
    true,
  )
  expect(
    Option.isNone(
      rowFace([joinedAnn], 'w:1', id =>
        id === 'w:1' ? faces.get(id) : undefined,
      ),
    ),
  ).toBe(true)
  // What was read here in one of them comes off the sum.
  const reads = { 't:1': { count: 1 } }
  const read = rowFace([joinedAnn], 'w:1', id => {
    const one = faces.get(id)
    return one === undefined ? undefined : faceHere(reads, one)
  })
  expect(Option.getOrThrow(read).unread).toBe(4)
})

test("a contact's finds are the networks' answers for its numbers", () => {
  const found = book({
    matches: [
      {
        network: 'whatsapp',
        account: 'w',
        when: 1,
        found: [
          { by: '+1 555 0101', person: { user: '1', name: 'Ann' } },
          { by: '+1 555 0199', person: { user: '2', name: 'Other' } },
        ],
      },
    ],
  })
  expect(
    foundFor(found, { phones: ['+1 555 0101'] }).map(f => f.match.person.name),
  ).toEqual(['Ann'])
  expect(foundFor(found, {})).toEqual([])
})

// The panel and the settings

test('the Contacts panel reads the book with the private chats, and Back closes it', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(base).send(Message.ClickedContacts())
    expect(s.model.addressBook.open).toBe(true)
    expect(pendingArgs(s, 'CallPeople')).toEqual([
      {
        request: PeopleRequest.Book(),
        chats: [
          { network: 'telegram', account: 't', chat: 't:1', name: 'Ann' },
          { network: 'telegram', account: 't', chat: 't:2', name: 'Bob' },
          { network: 'whatsapp', account: 'w', chat: 'w:1', name: 'Ann W' },
        ],
      },
    ])
    s.resolve(
      CallPeople,
      Message.GotBook({ book: book(), request: PeopleRequest.Book() }),
    )
    expect(s.model.addressBook.loaded).toBe(true)
    expect(Option.getOrUndefined(backMessage(s.model))).toEqual(
      Message.ClosedContacts(),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the panel lists whom the networks know, each once, and opens their chat', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(
      UiStruct.evolve(base, { connection: { t: 'Ready', w: 'Updating' } }),
    ).send(Message.ClickedContacts())
    // Only what is connected is asked, once.
    expect(pendingArgs(s, 'LoadKnown')).toEqual([{ accountId: 't' }])
    s.resolve(
      CallPeople,
      Message.GotBook({ book: book(), request: PeopleRequest.Book() }),
    )
    const zoe = { name: 'Zoe', phones: ['+1 555 0109'], user: 'user:9' }
    s.resolve(
      LoadKnown,
      Message.LoadedKnown({
        accountId: 't',
        contacts: [{ name: 'ann' }, { name: 'Bob' }, { name: 'Bob' }, zoe],
      }),
    )
    const listed = (from: Model) =>
      knownPeople(from).map(({ account, name, chat }) => [account, name, chat])
    // A second Bob is another person.
    expect(listed(s.model)).toEqual([
      ['t', 'Ann', 't:1'],
      ['w', 'Ann W', 'w:1'],
      ['t', 'Bob', 't:2'],
      ['t', 'Bob', undefined],
      ['t', 'Zoe', undefined],
    ])
    expect(
      matching(knownPeople(s.model), '0109').map(({ name }) => name),
    ).toEqual(['Zoe'])
    // Who is joined is in the panel already.
    expect(
      listed(
        UiStruct.evolve(s.model, {
          addressBook: kept => ({
            ...kept,
            book: book({
              people: [
                {
                  id: 'p',
                  name: 'Ann',
                  members: [annOnTelegram, annOnWhatsApp],
                },
              ],
            }),
          }),
        }),
      ).map(([, name]) => name),
    ).toEqual(['Bob', 'Bob', 'Zoe'])
    s.send(Message.ClickedKnown({ accountId: 't', contact: zoe }))
    expect(s.model.addressBook.open).toBe(false)
    expect(pendingArgs(s, 'FindContactChat')).toEqual([
      { accountId: 't', contact: zoe },
    ])
    s.resolve(
      FindContactChat,
      Message.FoundContactChat({ accountId: 't', contact: zoe }),
    )
    expect(s.model.notice).toBe('Zoe is not on Telegram')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a bot is nobody: not listed, and suggested as no person', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const bob = face('t:2', { unread: 1, date: 90, order: '90' })
    s.given(
      UiStruct.evolve(base, {
        faces: faces =>
          faces.map(one => (one.id === 't:2' ? { ...bob, bot: true } : one)),
      }),
    ).send(Message.ClickedContacts())
    expect(knownPeople(s.model).map(({ name }) => name)).toEqual([
      'Ann',
      'Ann W',
    ])
    const [asked] = pendingArgs(s, 'CallPeople')
    expect(
      Object(asked).chats.map(({ name }: { name: string }) => name),
    ).toEqual(['Ann', 'Ann W'])
    // A person of the bot's name is one still.
    const named = UiStruct.evolve(s.model, {
      addressBook: book => ({ ...book, known: { t: [{ name: 'Bob' }] } }),
    })
    expect(
      knownPeople(named).map(({ name, chat }) => [name, chat]),
    ).toContainEqual(['Bob', undefined])
    s.resolve(
      CallPeople,
      Message.GotBook({ book: book(), request: PeopleRequest.Book() }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a phone’s own contacts are not asked for: they have their switch', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(
      UiStruct.evolve(base, {
        accounts: all =>
          all.map(one => ({ ...one, network: 'googlemessages' as const })),
        connection: { t: 'Ready', w: 'Ready' },
      }),
    ).send(Message.ClickedContacts())
    expect(pendingArgs(s, 'LoadKnown')).toEqual([])
    s.resolve(
      CallPeople,
      Message.GotBook({ book: book(), request: PeopleRequest.Book() }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('suggestions come first: Join joins them, Not the same dismisses', () => {
  const suggestion = {
    key: 'k1',
    reason: 'phone' as const,
    name: 'Ann',
    members: [annOnTelegram, annOnWhatsApp],
  }
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      withPeople({
        open: true,
        book: book({
          suggestions: [suggestion],
          contacts: [{ name: 'Ann', phones: ['+1 555 0101'], source: 'file' }],
        }),
      }),
    )
      .expect(HtmlLocator.role('dialog', { name: 'Contacts' }))
      .toExist()
      .expect(HtmlLocator.role('listitem', { name: 'Suggested: Ann' }))
      .toHaveText(/The same number/)
      .expect(HtmlLocator.role('listitem', { name: 'Contact: Ann' }))
      .toHaveText(/\+1 555 0101/)
      .click(HtmlLocator.role('button', { name: 'Join' }))
    expect(pendingArgs(s, 'CallPeople')).toMatchObject([
      { request: PeopleRequest.Join({ members: suggestion.members }) },
    ])
    s.resolve(
      CallPeople,
      Message.GotBook({
        book: book({ people: [joinedAnn] }),
        request: PeopleRequest.Join({ members: suggestion.members }),
      }),
    )
      .expect(HtmlLocator.role('listitem', { name: 'Suggested: Ann' }))
      .toBeAbsent()
      .expect(HtmlLocator.role('listitem', { name: 'Person: Ann' }))
      .toExist()
      .click(HtmlLocator.role('button', { name: 'Split Ann' }))
    expect(pendingArgs(s, 'CallPeople')).toMatchObject([
      { request: PeopleRequest.Split({ person: 'p1' }) },
    ])
    s.resolve(
      CallPeople,
      Message.GotBook({ book: book(), request: PeopleRequest.Book() }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(withPeople({ book: book({ suggestions: [suggestion] }) })).send(
      Message.ClickedNotSame({ key: 'k1' }),
    )
    expect(pendingArgs(s, 'CallPeople')).toMatchObject([
      { request: PeopleRequest.Dismiss({ key: 'k1' }) },
    ])
    s.resolve(
      CallPeople,
      Message.FailedPeople({ error: 'The contacts could not be kept' }),
    )
    expect(s.model.addressBook.error).toBe('The contacts could not be kept')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a .vcf file is read and imported, and the panel says how many came', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const file = new File(['BEGIN:VCARD'], 'ann.vcf', { type: 'text/vcard' })
    s.given(withPeople({ open: true })).send(
      Message.ChoseVcfFiles({ files: [file] }),
    )
    expect(pendingArgs(s, 'ReadVcfFiles')).toHaveLength(1)
    s.resolve(ReadVcfFiles, Message.ReadVcf({ text: 'BEGIN:VCARD' }))
    expect(pendingArgs(s, 'CallPeople')).toMatchObject([
      { request: PeopleRequest.Import({ text: 'BEGIN:VCARD' }) },
    ])
    s.resolve(
      CallPeople,
      Message.GotBook({
        book: book({ added: 2 }),
        request: PeopleRequest.Import({ text: 'BEGIN:VCARD' }),
      }),
    )
    expect(s.model.addressBook.notice).toBe('2 contacts added')
  }).pipe(Effect.scoped, Effect.runSync)
})

test("the phone's contacts are asked for on the tap, kept up to date, and a refusal is said", () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(withPeople({ open: true })).send(Message.ClickedImportPhone())
    expect(s.model.addressBook.phone).toBe('Asking')
    s.resolve(ImportPhoneContacts, quiet).send(
      Message.GotPhoneContacts({
        allowed: true,
        cards: [{ name: 'Ann', phones: ['+1 555 0101'] }],
      }),
    )
    expect(s.model.settings.phoneContacts).toBe(true)
    expect(s.model.addressBook.phone).toBe('On')
    expect(pendingArgs(s, 'CallPeople')).toMatchObject([
      {
        request: PeopleRequest.Phone({
          cards: [{ name: 'Ann', phones: ['+1 555 0101'] }],
        }),
      },
    ])
    s.resolve(StoreSettings, quiet).resolve(
      CallPeople,
      Message.GotBook({ book: book(), request: PeopleRequest.Book() }),
    )
    // Taken back later: no error, the contacts stay until forgotten.
    s.send(Message.GotPhoneContacts({ allowed: false }))
    expect(s.model.addressBook.phone).toBe('Refused')
    expect(s.model.addressBook.error).toBe('')
    s.send(Message.ClickedForgetContacts({ source: 'phone' }))
    expect(s.model.settings.phoneContacts).toBe(false)
    expect(pendingArgs(s, 'CallPeople')).toMatchObject([
      { request: PeopleRequest.Forget({ source: 'phone' }) },
    ])
    s.resolve(StoreSettings, quiet).resolve(
      CallPeople,
      Message.GotBook({ book: book(), request: PeopleRequest.Book() }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(withPeople({ open: true, phone: 'Asking' })).send(
      Message.GotPhoneContacts({ allowed: false }),
    )
    expect(s.model.addressBook.error).toMatch(/Contacts access is off/)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('Settings → Contacts: a switch per account whose network can match, off at first', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      withPeople(
        {
          book: book({
            contacts: [
              { name: 'Ann', phones: ['+1 555 0101'], source: 'phone' },
            ],
          }),
        },
        UiStruct.evolve(base, {
          settingsOpen: () => true,
          settingsTab: () => 'Contacts' as const,
        }),
      ),
    )
      .expect(HtmlLocator.role('switch', { name: /^Find contacts on Me too/ }))
      .toHaveAttribute('aria-checked', 'false')
      .expect(HtmlLocator.role('switch', { name: /^Find contacts on Me$/ }))
      .toBeAbsent()
      .click(HtmlLocator.role('switch', { name: /^Find contacts on Me too/ }))
    expect(pendingArgs(s, 'CallPeople')).toMatchObject([
      {
        request: PeopleRequest.Matching({
          network: 'whatsapp',
          account: 'w',
          on: true,
        }),
      },
    ])
    s.resolve(
      CallPeople,
      Message.GotBook({
        book: book({
          contacts: [{ name: 'Ann', phones: ['+1 555 0101'], source: 'phone' }],
          matching: [{ network: 'whatsapp', account: 'w' }],
          matches: [
            {
              network: 'whatsapp',
              account: 'w',
              when: 1,
              found: [
                { by: '+1 555 0101', person: { user: '1', name: 'Ann' } },
              ],
            },
          ],
        }),
        request: PeopleRequest.Book(),
      }),
    )
      .expect(HtmlLocator.role('switch', { name: /^Find contacts on Me too/ }))
      .toHaveAttribute('aria-checked', 'true')
      .expect(HtmlLocator.role('switch', { name: /^Find contacts on Me too/ }))
      .toHaveText(/1 contact is on it/)
      .click(HtmlLocator.role('switch', { name: /^Find contacts on Me too/ }))
    expect(pendingArgs(s, 'CallPeople')).toMatchObject([
      { request: { _tag: 'Matching', on: false } },
    ])
    s.resolve(
      CallPeople,
      Message.GotBook({ book: book(), request: PeopleRequest.Book() }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

// The chat list, the header and the profile

test('"One row per person" merges a joined person\'s chats, keeps unread and mute right, and finds them', () => {
  const merged = withPeople(
    { book: book({ people: [joinedAnn] }) },
    UiStruct.evolve(base, { settings: s => ({ ...s, onePerPerson: true }) }),
  )
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    // Off: every chat its own row.
    s.given(withPeople({ book: book({ people: [joinedAnn] }) }))
      .expect(HtmlLocator.role('listitem'))
      .toHaveCount(4)
      .given(merged)
      .expect(HtmlLocator.role('listitem'))
      .toHaveCount(3)
      // The newest of Ann's chats stands for both, with both counts; one of
      // them unmuted, so not muted.
      .expect(nth(HtmlLocator.role('listitem'), 0))
      .toHaveText(/Ann W/)
      .expect(nth(HtmlLocator.role('listitem'), 0))
      .toHaveText(/5/)
      // A search by the other chat's title finds the person once.
      .given((model: Model) => UiStruct.evolve(model, { query: () => 'ann' }))
      .expect(HtmlLocator.role('listitem'))
      .toHaveCount(1)
  }).pipe(Effect.scoped, Effect.runSync)
  // The folder tab counts Ann once.
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(merged)
      .expect(HtmlLocator.role('tab', { name: 'Personal' }))
      .toHaveAttribute('title', 'Personal: 2 unread')
  }).pipe(Effect.scoped, Effect.runSync)
})

const openOnWhatsApp = (model: Model): Model =>
  UiStruct.evolve(model, {
    settings: settings => ({ ...settings, onePerPerson: true }),
    maybeOpenChatId: () => Option.some('w:1'),
    selectedAccountId: () => 'w',
  })

test("the chat's header switches between a joined person's networks", () => {
  const model = withPeople({ book: book({ people: [joinedAnn] }) }, base)
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(openOnWhatsApp(model))
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(EmojiField({ text: '' }))
      .expect(HtmlLocator.role('group', { name: 'Networks' }))
      .toExist()
      .expect(HtmlLocator.role('button', { name: 'Open Ann on WhatsApp' }))
      .toHaveAttribute('aria-pressed', 'true')
      .expect(HtmlLocator.role('button', { name: 'Open Ann on Telegram' }))
      .toHaveAttribute('aria-pressed', 'false')
      // Off: no switch.
      .given(model)
      .expect(HtmlLocator.role('group', { name: 'Networks' }))
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(openOnWhatsApp(model)).send(
      Message.ClickedMember({ member: annOnTelegram }),
    )
    expect(Option.getOrUndefined(s.model.maybeOpenChatId)).toBe('t:1')
    s.resolve(LoadPresence, quiet)
      .resolve(LoadBots, Message.CompletedQuietly())
      .resolve(LoadHistory, Message.FailedHistory({ id: 'gone' }))
  }).pipe(Effect.scoped, Effect.runSync)
})

test("a joined person's profile lists their other accounts; one not listed opens with person_chat", () => {
  const bob: Member = {
    network: 'whatsapp',
    account: 'w',
    user: '42',
    name: 'Bob',
  }
  const joinedBob: Joined = {
    id: 'p2',
    name: 'Bob',
    members: [
      { network: 'telegram', account: 't', chat: 't:2', name: 'Bob' },
      bob,
    ],
  }
  const model = withPeople(
    { book: book({ people: [joinedAnn, joinedBob] }) },
    UiStruct.evolve(base, {
      maybeOpenChatId: () => Option.some('t:2'),
      profile: () =>
        Option.some({
          chatId: 't:2',
          tab: 'media' as const,
          counts: {},
          items: [],
          status: 'Loaded' as const,
          topics: [],
        }),
    }),
  )
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(model)
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(HtmlLocator.role('group', { name: 'Also on' }))
      .toHaveText(/Bob on WhatsApp/)
      .expect(HtmlLocator.role('button', { name: 'Not the same person' }))
      .toExist()
  }).pipe(Effect.scoped, Effect.runSync)
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(model).send(Message.ClickedMember({ member: bob }))
    expect(pendingArgs(s, 'FindMemberChat')).toEqual([{ member: bob }])
    s.resolve(
      FindMemberChat,
      Message.FoundMemberChat({
        face: face('w:42', { title: 'Bob', kind: 'Dialog' }),
      }),
    )
    expect(Option.getOrUndefined(s.model.maybeOpenChatId)).toBe('w:42')
    expect(Option.isNone(s.model.profile)).toBe(true)
    s.resolve(LoadPresence, quiet).resolve(
      LoadHistory,
      Message.FailedHistory({ id: 'gone' }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test("an account's phone hands over its contacts, anew when they change", () => {
  Effect.gen(function* () {
    const place = { network: 'googlemessages', account: 'g' }
    const s = yield* Story.make(App, {})
    s.given(base).send(Message.ToggledAccountBook(place))
    expect(pendingArgs(s, 'CallPeople')).toMatchObject([
      { request: PeopleRequest.Account({ ...place, on: true }) },
    ])
    s.resolve(
      CallPeople,
      Message.GotBook({
        book: book({ books: [place] }),
        request: PeopleRequest.Account({ ...place, on: true }),
      }),
    )
    expect(hasBook(s.model.addressBook.book, 'g')).toBe(true)
    // Its phone says that they changed; of another account nothing is asked.
    s.send(
      Message.ReceivedLive({
        accountId: 'g',
        events: [LiveEvent.Contacts()],
      }),
    )
    expect(pendingArgs(s, 'CallPeople')).toMatchObject([
      { request: PeopleRequest.Account({ ...place, on: true }) },
    ])
    s.resolve(
      CallPeople,
      Message.GotBook({
        book: book({ books: [] }),
        request: PeopleRequest.Account({ ...place, on: true }),
      }),
    )
    expect(hasBook(s.model.addressBook.book, 'g')).toBe(false)
    // With the book gone, a later change is no reason to ask.
    s.send(
      Message.ReceivedLive({
        accountId: 'g',
        events: [LiveEvent.Contacts()],
      }),
    )
    expect(pendingArgs(s, 'CallPeople')).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})
