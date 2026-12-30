import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import {
  type Joined,
  type Member,
  MineEvent,
  SharedEvent,
  emptyBook,
} from './addressBookState'
import { shortOf, tellingChat, tellingRow, whereOf } from './contactParts'
// main.ts first: the page's modules import each other.
import { App, Message, type Model, initialModel } from './main'
import {
  NAME,
  cardFile,
  cardMessage,
  cardText,
  chosenAccount,
  isMeFound,
  myAccounts,
  myName,
  myOthers,
  ownPhotoKey,
} from './myCard'
import type { Account } from './telegram'

const own = (
  id: string,
  network: Account['network'],
  user: string,
  reach: Account['reach'],
): Account => ({ id, network, user, title: `Olha ${id}`, chats: [], reach })

const base: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [
    own('a', 'telegram', '1', {
      username: 'olha',
      numbers: ['+15550100'],
      address: '',
    }),
    own('b', 'telegram', '2', {
      username: '',
      numbers: ['+15550101'],
      address: '',
    }),
    own('c', 'signal', '3', {
      username: 'olha.42',
      numbers: ['+1 555 0100'],
      address: '',
    }),
    own('d', 'googlechat', '4', {
      username: '',
      numbers: [],
      address: 'olha@example.com',
    }),
    own('e', 'messenger', '5', { username: '', numbers: [], address: '' }),
  ],
})

const withMe = (me: Partial<Joined>): Model =>
  UiStruct.evolve(base, {
    addressBook: people => ({
      ...people,
      book: { ...emptyBook, me: { id: 'me', name: '', members: [], ...me } },
    }),
  })

test('the card has every account with what it is found by', () => {
  expect(
    myAccounts(base).map(({ label, values }) => [
      label,
      ...values.map(({ value }) => value),
    ]),
  ).toEqual([
    ['@olha', '@olha', '+15550100'],
    ['+15550101', '+15550101'],
    ['Signal', 'olha.42', '+1 555 0100'],
    ['Google Chat', 'olha@example.com'],
    ['Messenger'],
  ])
})

test('the name given here stands before the network’s', () => {
  expect(myName(base)).toBe('Olha a')
  expect(myName(withMe({ ownName: 'Olha K' }))).toBe('Olha K')
  expect(isMeFound(base, '@OLHA')).toBe(true)
  expect(isMeFound(base, '0101')).toBe(true)
  expect(isMeFound(base, 'bohdan')).toBe(false)
})

test('what the contact had besides is kept, and nothing twice', () => {
  const model = withMe({
    phones: ['+1 555 0100', '+15550199'],
    emails: ['home@example.com'],
  })
  expect(myOthers(model).map(({ value }) => value)).toEqual([
    '+15550199',
    'home@example.com',
  ])
})

test('the photo chosen before one’s own accounts became Me still counts', () => {
  const seen: Member = {
    network: 'telegram',
    account: 'a',
    chat: 'a:2',
    user: 'user:2',
    name: 'Olha b',
  }
  expect(chosenAccount(withMe({ photo: ownPhotoKey('c') }))?.id).toBe('c')
  expect(chosenAccount(withMe({ members: [seen] }))).toBeUndefined()
})

test('as text: a line for each account, without what is not ticked', () => {
  expect(cardText(base, [])).toBe(
    [
      'Olha a',
      'Telegram: @olha, +15550100',
      'Telegram: +15550101',
      'Signal: olha.42, +1 555 0100',
      'Google Chat: olha@example.com',
    ].join('\n'),
  )
  expect(
    cardText(base, [
      NAME,
      'a +15550100',
      'b +15550101',
      'c username',
      'c +1 555 0100',
      'd address',
    ]),
  ).toBe('Telegram: @olha')
})

test('as a contact message: each number once, the rest as text', () => {
  expect(cardMessage(base, [])).toEqual({
    contact: { name: 'Olha a', phones: ['+15550100', '+15550101'] },
    text: 'Telegram: @olha\nSignal: olha.42\nGoogle Chat: olha@example.com',
  })
  expect(cardMessage(base, [NAME]).contact?.name).toBe('+15550100')
  const numbers = ['a +15550100', 'b +15550101', 'c +1 555 0100']
  expect(cardMessage(base, numbers)).toEqual({ text: cardText(base, numbers) })
})

test('as a file: numbers, mail, pages and a note', () => {
  const file = cardFile(base, []).split('\r\n')
  expect(file).toContain('FN:Olha a')
  expect(file.filter(line => line.startsWith('TEL'))).toEqual([
    'TEL;TYPE=CELL:+15550100',
    'TEL;TYPE=CELL:+15550101',
  ])
  expect(file).toContain('EMAIL:olha@example.com')
  expect(file).toContain('URL:https://t.me/olha')
  expect(file.at(-2)).toBe('END:VCARD')
})

const copiedBy = (events: ReadonlyArray<MineEvent>) => {
  const s = Story.start(App, {}).given(base)
  for (const event of events) {
    s.send(mine(event))
  }
  return {
    giving: s.model.addressBook.giving,
    copied: s.pending
      .filter(({ command }) => command.name === 'CopyText')
      .map(({ command }) => Object(command.args)),
  }
}

const mine = (event: MineEvent) =>
  Message.ContactShared({ event: SharedEvent.Mine({ event }) })

test('what is not ticked is not copied', () => {
  const { copied, giving } = copiedBy([
    MineEvent.Opened({ as: 'Text' }),
    MineEvent.Toggled({ key: 'b +15550101' }),
    MineEvent.Toggled({ key: 'd address' }),
    MineEvent.Toggled({ key: 'd address' }),
    MineEvent.Copied(),
  ])
  expect(copied).toEqual([{ text: cardText(base, ['b +15550101']) }])
  expect(Option.isNone(giving)).toBe(true)
})

test('with nothing ticked nothing is given', () => {
  const { copied, giving } = copiedBy([
    MineEvent.Opened({ as: 'Text' }),
    ...myAccounts(base).flatMap(({ values }) =>
      values.map(({ key }) => MineEvent.Toggled({ key })),
    ),
    MineEvent.Copied(),
  ])
  expect(copied).toEqual([])
  expect(Option.isSome(giving)).toBe(true)
})

// The accounts of a contact

const theirs = (
  account: string,
  id: string,
  username: string | undefined,
): Member => ({
  network: 'telegram',
  account,
  chat: `${account}:${id}`,
  user: `user:${id}`,
  name: 'Bohdan',
  ...(username === undefined ? {} : { username }),
})

const withContact = (members: ReadonlyArray<Member>): Model =>
  UiStruct.evolve(base, {
    addressBook: people => ({
      ...people,
      book: {
        ...emptyBook,
        people: [{ id: 'p', name: 'Bohdan', ownName: 'Bohdan', members }],
      },
    }),
  })

test('two accounts of a contact on one network never look the same', () => {
  const [one, two, three] = [
    theirs('a', '21', 'bohdan'),
    theirs('a', '22', undefined),
    theirs('a', '23', undefined),
  ]
  const model = withContact([one, two, three])
  expect([one, two, three].map(member => shortOf(model, member))).toEqual([
    '@bohdan',
    'Bohdan',
    'Bohdan (2)',
  ])
  expect(whereOf(model, one)).toBe('Telegram @bohdan')
  expect(tellingChat(model, 'a:21')).toBe('@bohdan')
  expect(tellingChat(withContact([one]), 'a:21')).toBeUndefined()
})

test('one account seen from two of one’s own says as whom', () => {
  // By their chats alone, as before a profile was read.
  const seen = [
    { ...theirs('a', '21', 'bohdan'), user: '' },
    { ...theirs('b', '21', undefined), user: '' },
  ]
  const model = withContact(seen)
  expect(seen.map(member => shortOf(model, member))).toEqual([
    'Telegram, you as @olha',
    'Telegram, you as +15550101',
  ])
  expect(tellingChat(model, 'a:21')).toBeUndefined()
  expect(tellingRow(model, 'a:21')).toBe('you as @olha')
  expect(tellingRow(model, 'b:21')).toBe('you as +15550101')
})
