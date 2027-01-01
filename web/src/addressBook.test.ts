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
  DraftEdit,
  type Joined,
  type Member,
  PeopleRequest,
  SharedEvent,
  emptyBook,
  hasBook,
  noShared,
  oneRowEach,
  rowFace,
  sameRow,
} from './addressBookState'
import {
  CallPeople,
  FindMemberChat,
  ImportPhoneContacts,
  ReadVcfFiles,
  WriteToPhone,
} from './addressBookView'
import { LoadBots } from './botCalls'
import { type ChatLine, LiveEvent, type StoredFace } from './chatFace'
import { StoreSettings } from './commands'
import { contactList, networkTitle, senderIn, withNames } from './contactBook'
import { draftOf, editedDraft, freshDraft, requestOf } from './contactDraft'
import {
  LoadGroupsInCommon,
  LoadOfAll,
  SaveContactsFile,
  mergedShared,
} from './contactShared'
import { FindContactChat } from './contactsView'
import { EmojiField } from './emojiField'
import { SwipeGestures } from './gestures'
import { LoadKnown } from './knownPeople'
import {
  App,
  LoadHistory,
  LoadPresence,
  Message,
  type Model,
  backMessage,
  initialModel,
} from './main'
import { noticeOf } from './notices'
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

/** Their media could not be read. */
const unanswered = Message.ContactShared({
  event: SharedEvent.Failed({ chatId: 't:1', tab: 'media' }),
})

/** Somebody's page has answers for what their chats have. */
const nothingShared = {
  shared: {
    ...noShared,
    chats: {
      't:1': { lines: [], status: 'Loaded' as const },
      'w:1': { lines: [], status: 'Loaded' as const },
    },
    groups: { 't:1': [], 'w:1': [] },
  },
}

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

test('a form opened before the contacts are read shows them once they are', () => {
  const who = { member: annOnTelegram }
  const chosen = 'whatsapp/w/c:w:1'
  const now = withPeople({
    book: book({ people: [{ ...joinedAnn, photo: chosen }] }),
  })
  const opened = draftOf(base, who, undefined)
  expect(opened.photo).toBe('')
  const fresh = freshDraft(opened, base, now)
  expect(fresh.photo).toBe(chosen)
  expect(fresh.wasPhoto).toBe(chosen)
  // What was written in it already is not lost.
  const written = editedDraft(opened, DraftEdit.Name({ value: 'Annie' }))
  expect(freshDraft(written, base, now)).toBe(written)
})

test('a number is kept as the networks take it, however it was written', () => {
  const adding = editedDraft(
    draftOf(base, undefined, undefined),
    DraftEdit.AddedValue({ list: 'phones' }),
  )
  const key = adding.phones.at(-1)?.key ?? 0
  const phonesFor = (value: string) =>
    requestOf(
      editedDraft(adding, DraftEdit.Value({ list: 'phones', key, value })),
    )
  expect(phonesFor('0084 (0)912-345-678')).toMatchObject({
    phones: [{ to: '+84912345678' }],
  })
  // Whose country's it is, nobody said.
  expect(phonesFor(' 0912 345 678 ')).toMatchObject({
    phones: [{ to: '0912 345 678' }],
  })
})

// The page and the settings

test('Contacts reads the book with the private chats, and Back closes it', () => {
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
        own: [],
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

test('whom the networks know are asked for, listed, and opened by what is known', () => {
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
    const zoe = { name: 'Zoe', phones: ['+1 555 0109'] }
    s.resolve(
      LoadKnown,
      Message.LoadedKnown({ accountId: 't', contacts: [{ name: 'ann' }, zoe] }),
    )
    const listed = contactList(s.model)
    expect(listed.map(({ name }) => name)).toEqual([
      'Ann',
      'Ann W',
      'Bob',
      'Zoe',
    ])
    const member = listed[3]?.members[0]
    if (member === undefined) {
      throw new Error('Zoe is on Telegram')
    }
    s.send(Message.ClickedMember({ member }))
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

test('a bot is nobody: the shell is not told of it', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(
      UiStruct.evolve(base, {
        faces: faces =>
          faces.map(one => (one.id === 't:2' ? { ...one, bot: true } : one)),
      }),
    ).send(Message.ClickedContacts())
    const [asked] = pendingArgs(s, 'CallPeople')
    expect(
      Object(asked).chats.map(({ name }: { name: string }) => name),
    ).toEqual(['Ann', 'Ann W'])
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

const suggestion = {
  key: 'k1',
  reason: 'phone' as const,
  name: 'Ann',
  members: [annOnTelegram, annOnWhatsApp],
  cards: [],
  people: [],
}
const both = [{ member: annOnTelegram }, { member: annOnWhatsApp }]

test('possible matches: connected with Undo, or kept apart', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      withPeople({ open: true, book: book({ suggestions: [suggestion] }) }),
    )
      .click(HtmlLocator.role('button', { name: '1 possible match' }))
      .expect(HtmlLocator.role('list', { name: 'Possible matches' }))
      .toHaveText(/The same number/)
      .click(HtmlLocator.role('button', { name: 'Connect' }))
    const [asked] = pendingArgs(s, 'CallPeople')
    expect(Object(asked).request._tag).toBe('Join')
    expect(
      Object(asked).request.whom.map(
        ({ member }: { member: Member }) => member.chat,
      ),
    ).toEqual(['t:1', 'w:1'])
    s.resolve(
      CallPeople,
      Message.GotBook({
        book: book({ people: [joinedAnn], undo: true }),
        request: PeopleRequest.Join({ whom: both }),
      }),
    ).click(HtmlLocator.role('button', { name: 'Undo' }))
    expect(pendingArgs(s, 'CallPeople')).toMatchObject([
      { request: PeopleRequest.Undo() },
    ])
    s.resolve(
      CallPeople,
      Message.GotBook({ book: book(), request: PeopleRequest.Undo() }),
    )
      .expect(HtmlLocator.role('button', { name: 'Undo' }))
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(withPeople({ open: true })).send(
      Message.AskedPeople({ request: PeopleRequest.Apart({ whom: both }) }),
    )
    s.resolve(
      CallPeople,
      Message.FailedPeople({ error: 'The contacts could not be kept' }),
    )
    expect(s.model.addressBook.error).toBe('The contacts could not be kept')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a contact page has every account; one comes off, another is looked for', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(withPeople({ open: true, book: book({ people: [joinedAnn] }) }))
      .click(HtmlLocator.role('button', { name: 'Ann, Telegram, WhatsApp' }))
      .expect(HtmlLocator.role('region', { name: 'Contact' }))
      .toHaveText(/Ann W/)
    s.resolve(LoadOfAll, unanswered)
      .resolve(LoadGroupsInCommon, quiet)
      .click(HtmlLocator.role('button', { name: 'Disconnect WhatsApp' }))
    expect(pendingArgs(s, 'CallPeople')).toMatchObject([
      { request: { _tag: 'Split', person: 'p1', off: { chat: 'w:1' } } },
    ])
    s.resolve(
      CallPeople,
      Message.GotBook({
        book: book({ undo: true }),
        request: PeopleRequest.Split({ person: 'p1' }),
      }),
    )
      // Nothing is kept of Ann now: her chat's page stays.
      .expect(HtmlLocator.role('region', { name: 'Contact' }))
      .toHaveText(/Ann/)
      .click(HtmlLocator.role('button', { name: 'Connect an account' }))
      .expect(HtmlLocator.role('dialog', { name: 'Connect an account to Ann' }))
      .toHaveText(/Similar names/)
      .click(HtmlLocator.role('button', { name: 'Connect Ann W, WhatsApp' }))
    const [asked] = pendingArgs(s, 'CallPeople')
    expect(Object(asked).request.whom).toMatchObject([
      { member: { chat: 't:1' } },
      { member: { chat: 'w:1' } },
    ])
    s.resolve(
      CallPeople,
      Message.GotBook({
        book: book({ people: [joinedAnn] }),
        request: PeopleRequest.Book(),
      }),
    )
      .expect(HtmlLocator.role('dialog', { name: 'Connect an account to Ann' }))
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})

const phoneCard = {
  id: 'c1',
  name: 'Ann',
  phones: ['+1 555 0101'],
  source: 'phone' as const,
  key: 'k1',
}
const annOnPhone = book({
  contacts: [phoneCard],
  people: [{ ...joinedAnn, cards: ['c1'] }],
})

test("what is changed goes to the phone's contact too, and the page says when it did not", () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(
      withPeople({
        open: true,
        book: annOnPhone,
        shown: Option.some({ person: 'p1' }),
        ...nothingShared,
      }),
    )
      .send(Message.OpenedContactDraft({ who: { person: 'p1' } }))
      .send(
        Message.EditedContact({ edit: DraftEdit.Name({ value: 'Ann Lee ' }) }),
      )
      .send(
        Message.EditedContact({
          edit: DraftEdit.AddedValue({ list: 'phones' }),
        }),
      )
      .send(
        Message.EditedContact({
          edit: DraftEdit.Value({
            list: 'phones',
            key: 1,
            value: '+1 555 0199',
          }),
        }),
      )
      .send(Message.SavedContactDraft())
    const change = {
      name: 'Ann Lee',
      phones: [{ to: '+15550199' }],
    }
    const [asked] = pendingArgs(s, 'CallPeople')
    expect(Object(asked).request).toMatchObject({
      _tag: 'Change',
      ...change,
      who: { person: 'p1' },
    })
    s.resolve(
      CallPeople,
      Message.GotBook({ book: annOnPhone, request: Object(asked).request }),
    )
    expect(Option.isNone(s.model.addressBook.draft)).toBe(true)
    const [write] = pendingArgs(s, 'WriteToPhone')
    expect(Object(write).write).toMatchObject({
      id: '1',
      change: { key: 'k1', ...change },
      card: { phones: ['+1 555 0101', '+15550199'] },
    })
    s.resolve(WriteToPhone, quiet)
    // No answer: the app was closed with the question open.
    s.send(Message.WaitedForPhone({ id: '1' }))
    expect(s.model.addressBook.writes).toEqual([])
    expect(Option.getOrUndefined(s.model.addressBook.notWritten)?.state).toBe(
      'failed',
    )
    // It comes after all.
    s.send(
      Message.AnsweredPhoneWrite({
        saved: { id: '1', state: 'saved', key: 'k2' },
      }),
    )
    expect(Option.isNone(s.model.addressBook.notWritten)).toBe(true)
    expect(pendingArgs(s, 'CallPeople')).toMatchObject([
      {
        request: { _tag: 'Saved', who: { card: 'c1' }, cards: [{ key: 'k2' }] },
      },
    ])
    s.resolve(
      CallPeople,
      Message.GotBook({ book: annOnPhone, request: PeopleRequest.Book() }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('changes go to the phone one after the other', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const write = (id: string) => ({
      id,
      who: { person: 'p1' },
      change: { key: 'k1', name: id },
      card: { name: id },
    })
    s.given(
      withPeople({
        open: true,
        book: annOnPhone,
        writes: [write('1'), write('2')],
        writeCount: 2,
      }),
    ).send(
      Message.AnsweredPhoneWrite({ saved: { id: '1', state: 'notAllowed' } }),
    )
    expect(pendingArgs(s, 'WriteToPhone')).toMatchObject([
      { write: { id: '2' } },
    ])
    // Of a change that is not the first one an answer changes nothing.
    s.resolve(WriteToPhone, quiet).send(
      Message.AnsweredPhoneWrite({ saved: { id: '1', state: 'saved' } }),
    )
    expect(s.model.addressBook.writes.map(({ id }) => id)).toEqual(['2'])
    s.send(Message.AnsweredPhoneWrite({ saved: { id: '2', state: 'gone' } }))
    s.send(Message.ClickedWriteAgain())
    expect(pendingArgs(s, 'WriteToPhone')).toMatchObject([
      { write: { id: '3', change: { name: '2' } } },
    ])
    s.resolve(WriteToPhone, quiet)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a note is kept at a pause and when its page is left', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(
      withPeople({
        open: true,
        book: book({ people: [joinedAnn] }),
        shown: Option.some({ person: 'p1' }),
      }),
    )
      .send(Message.UpdatedContactNote({ value: 'Likes tea' }))
      .send(Message.ClosedContact())
    expect(pendingArgs(s, 'CallPeople')).toMatchObject([
      { request: { _tag: 'Change', note: 'Likes tea', who: { person: 'p1' } } },
    ])
    expect(Option.isNone(s.model.addressBook.shown)).toBe(true)
    s.resolve(
      CallPeople,
      Message.GotBook({
        book: book({ people: [{ ...joinedAnn, note: 'Likes tea' }] }),
        request: PeopleRequest.Change({
          who: { person: 'p1' },
          note: 'Likes tea',
        }),
      }),
    )
    // Written on meanwhile: what is in the field stays.
    s.send(Message.OpenedContact({ who: { person: 'p1' } }))
      .resolve(LoadOfAll, unanswered)
      .resolve(LoadGroupsInCommon, quiet)
      .send(Message.UpdatedContactNote({ value: 'Likes tea a lot' }))
      .send(
        Message.GotBook({
          book: s.model.addressBook.book,
          request: PeopleRequest.Change({
            who: { person: 'p1' },
            note: 'Likes tea a',
          }),
        }),
      )
    expect(s.model.addressBook.note).toEqual(Option.some('Likes tea a lot'))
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
              {
                name: 'Ann',
                phones: ['+1 555 0101'],
                source: 'phone',
                id: 'c1',
              },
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
          contacts: [
            { name: 'Ann', phones: ['+1 555 0101'], source: 'phone', id: 'c1' },
          ],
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
      .toHaveText(/Ann(?! W)/)
      .expect(nth(HtmlLocator.role('listitem'), 0))
      .toHaveText(/5/)
      // A search by the other chat's title finds the person once.
      .given((model: Model) => UiStruct.evolve(model, { query: () => 'ann w' }))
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
      .expect(HtmlLocator.role('group', { name: 'Their accounts' }))
      .toHaveText(/TelegramWhatsApp/)
      .expect(HtmlLocator.role('button', { name: 'Profile on Telegram' }))
      .toHaveAttribute('aria-current', 'true')
      .expect(HtmlLocator.role('button', { name: 'Contact page' }))
      .toExist()
      .expect(HtmlLocator.role('button', { name: 'Connect to contact' }))
      .toBeAbsent()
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

test("a contact's name shows in the list, over what they say in a group, and in a notice", () => {
  const named = withPeople(
    {
      book: book({
        people: [
          {
            id: 'p2',
            name: 'Robert from work',
            ownName: 'Robert from work',
            members: [
              { network: 'telegram', account: 't', chat: 't:2', name: 'Bob' },
            ],
          },
        ],
      }),
    },
    UiStruct.evolve(base, {
      later: later => ({
        ...later,
        desktop: Option.some({
          closeToTray: true,
          openAtLogin: false,
          tray: true,
        }),
      }),
      faces: faces =>
        faces.map(one =>
          one.id === 't:3'
            ? {
                ...one,
                history: 'Loaded' as const,
                lines: [
                  {
                    id: '1',
                    mine: false,
                    text: 'hi all',
                    time: '09:00',
                    sender: { id: 'user:2', name: 'Bob' },
                  },
                ],
              }
            : one,
        ),
    }),
  )
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(named)
      .expect(nth(HtmlLocator.role('listitem'), 2))
      .toHaveText(/Robert from work/)
    // By either name.
    for (const query of ['bob', 'from work']) {
      s.given(UiStruct.evolve(named, { query: () => query }))
        .expect(HtmlLocator.role('listitem'))
        .toHaveCount(1)
        .expect(HtmlLocator.role('listitem'))
        .toHaveText(/Robert from work/)
    }
  }).pipe(Effect.scoped, Effect.runSync)
  const said = named.faces.find(({ id }) => id === 't:3')?.lines[0]
  expect(senderIn(named, 't:3', said?.sender)).toBe('Robert from work')
  expect(
    said === undefined ? undefined : noticeOf(named, 't', 't:3', said)?.text,
  ).toBe('Robert from work: hi all')
  expect(
    said === undefined ? undefined : noticeOf(named, 't', 't:2', said)?.title,
  ).toBe('Robert from work')
  // The Model keeps what the network says, which the profile shows.
  const drawn = withNames(named)
  expect(networkTitle(drawn, { id: 't:2', title: 'Robert from work' })).toBe(
    'Bob',
  )
})

const photo = (id: string, date: number): ChatLine => ({
  id,
  mine: false,
  text: '',
  time: '09:00',
  date,
})

test('what several chats have comes in one order, and never above what was seen', () => {
  const ids = (chats: Parameters<typeof mergedShared>[0]) =>
    mergedShared(chats).lines.map(({ line }) => line.id)
  const telegram = {
    lines: [photo('t9', 9), photo('t7', 7)],
    status: 'Loaded' as const,
    next: 'x',
  }
  const whatsapp = {
    lines: [photo('w8', 8), photo('w2', 2)],
    status: 'Loaded' as const,
  }
  // Telegram may have more between 7 and 2, so 2 waits for it.
  expect(ids({ 't:1': telegram, 'w:1': whatsapp })).toEqual(['t9', 'w8', 't7'])
  expect(mergedShared({ 't:1': telegram, 'w:1': whatsapp }).next).toEqual([
    't:1',
  ])
  const { next: _next, ...ended } = telegram
  expect(
    ids({
      't:1': { ...ended, lines: [...ended.lines, photo('t3', 3)] },
      'w:1': whatsapp,
    }),
  ).toEqual(['t9', 'w8', 't7', 't3', 'w2'])
  // A chat not answered yet holds nothing back.
  expect(
    ids({ 't:1': { lines: [], status: 'Loading' }, 'w:1': whatsapp }),
  ).toEqual(['w8', 'w2'])
})

test('the page of somebody asks each of their chats, and more of the one that is behind', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(
      withPeople(
        { open: true, book: book({ people: [joinedAnn] }) },
        UiStruct.evolve(base, {
          reportedFeatures: () => [
            { network: 'whatsapp', features: ['profile'] },
          ],
        }),
      ),
    ).send(Message.OpenedContact({ who: { person: 'p1' } }))
    const asked = pendingArgs(s, 'LoadOfAll')
    expect(asked.map(args => args.chatId)).toEqual(['t:1', 'w:1'])
    const got = (
      chatId: string,
      lines: ReadonlyArray<ChatLine>,
      next?: string,
    ) =>
      Message.ContactShared({
        event: SharedEvent.Got({
          chatId,
          tab: 'media',
          lines,
          ...(next === undefined ? {} : { next }),
        }),
      })
    s.resolve(LoadOfAll, got('t:1', [photo('t9', 9)], 'x'))
      .resolve(LoadOfAll, got('w:1', [photo('w2', 2)]))
      .resolve(LoadGroupsInCommon, quiet)
      .send(Message.ContactShared({ event: SharedEvent.More() }))
    expect(pendingArgs(s, 'LoadOfAll')).toMatchObject([
      { chatId: 't:1', from: 'x', tab: 'media' },
    ])
    s.resolve(LoadOfAll, got('t:1', [photo('t5', 5)]))
    expect(
      mergedShared(s.model.addressBook.shared.chats).lines.map(
        ({ line }) => line.id,
      ),
    ).toEqual(['t9', 't5', 'w2'])
    // An answer for a tab that was left is dropped.
    s.send(Message.ContactShared({ event: SharedEvent.Tab({ tab: 'files' }) }))
      .resolve(LoadOfAll, got('t:1', [photo('t9', 9)]))
      .resolve(LoadOfAll, unanswered)
    expect(mergedShared(s.model.addressBook.shared.chats).lines).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the contacts are written to a file only after the question, which says what is in it', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(withPeople({ book: book({ people: [joinedAnn] }) })).send(
      Message.ContactShared({ event: SharedEvent.AskedExport({ open: true }) }),
    )
    expect(s.model.addressBook.exporting).toBe(true)
    s.send(Message.AskedPeople({ request: PeopleRequest.Export() }))
    s.resolve(
      CallPeople,
      Message.GotBook({
        book: book({ people: [joinedAnn], file: '{"format":"x"}' }),
        request: PeopleRequest.Export(),
      }),
    )
    expect(pendingArgs(s, 'SaveContactsFile')).toEqual([
      { text: '{"format":"x"}' },
    ])
    // The text is not kept in the page.
    expect(s.model.addressBook.book.file).toBeUndefined()
    s.resolve(
      SaveContactsFile,
      Message.ContactShared({
        event: SharedEvent.Exported({ where: 'Downloads/contacts.json' }),
      }),
    )
    expect(s.model.addressBook.exporting).toBe(false)
    expect(s.model.addressBook.notice).toContain('Downloads/contacts.json')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a look at the contacts by itself turns no button off', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(base).send(Message.ClickedContacts())
    // The first one is waited for.
    expect(s.model.addressBook.busy).toBe(true)
    s.resolve(
      CallPeople,
      Message.GotBook({ book: book(), request: PeopleRequest.Book() }),
    )
    s.send(Message.AskedPeople({ request: PeopleRequest.Book() }))
    expect(pendingArgs(s, 'CallPeople')).toHaveLength(1)
    expect(s.model.addressBook.busy).toBe(false)
    s.resolve(
      CallPeople,
      Message.GotBook({ book: book(), request: PeopleRequest.Book() }),
    )
    expect(s.model.addressBook.busy).toBe(false)
  }).pipe(Effect.scoped, Effect.runSync)
})
