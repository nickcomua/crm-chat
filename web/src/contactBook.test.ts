import { UiStruct } from 'effect/ui'
import { expect, test } from 'vitest'

import {
  type Book,
  type Joined,
  type Member,
  emptyBook,
} from './addressBookState'
import type { StoredFace } from './chatFace'
import {
  contactList,
  contactNameOf,
  contactOf,
  contactRows,
  entryOf,
  entryOfChat,
  everyMember,
  isTitled,
  latestMember,
  likeness,
  matchesOf,
  membersKey,
  nameOfSender,
  networkTitle,
  photoMember,
  withNames,
} from './contactBook'
import { type Model, initialModel } from './main'

const face = (id: string, extra: Partial<StoredFace> = {}): StoredFace => ({
  id,
  time: '09:00',
  preview: 'hi',
  unread: 0,
  receipt: 'none',
  lines: [],
  ...extra,
})

const base: Model = UiStruct.evolve(initialModel, {
  accounts: [
    {
      id: 't',
      title: 'Me',
      network: 'telegram',
      user: '7',
      chats: [
        { id: 't:1', title: 'Ann', kind: 'Dialog' },
        { id: 't:2', title: 'Bob', kind: 'Dialog' },
        { id: 't:3', title: 'A group', kind: 'Group' },
        { id: 't:4', title: 'Helper', kind: 'Dialog' },
        { id: 't:7', title: 'Me myself', kind: 'Dialog' },
        { id: 't:0', title: 'Saved Messages', kind: 'Saved' },
      ],
    },
    {
      id: 'w',
      title: 'Me too',
      network: 'whatsapp',
      chats: [{ id: 'w:1', title: 'Ann W', kind: 'Dialog' }],
    },
  ],
  faces: [
    face('t:1', { date: 100 }),
    face('t:2'),
    face('t:4', { bot: true }),
    face('w:1', { date: 200, mini: 'x' }),
  ],
})

const member = (network: string, chat: string, name: string): Member => ({
  network,
  account: chat.split(':')[0] ?? '',
  chat,
  name,
})

const ann: Joined = {
  id: 'p1',
  name: 'Ann Lee',
  ownName: 'Ann Lee',
  members: [
    member('telegram', 't:1', 'Ann'),
    member('whatsapp', 'w:1', 'Ann W'),
  ],
  cards: ['c1'],
}

const withBook = (book: Partial<Book>, model = base): Model =>
  UiStruct.evolve(model, {
    addressBook: kept => ({
      ...kept,
      loaded: true,
      book: { ...emptyBook, ...book },
    }),
  })

const names = (model: Model) => contactList(model).map(({ name }) => name)

test('everyone is listed once, A to Z: no bot, no group, not oneself', () => {
  expect(names(base)).toEqual(['Ann', 'Ann W', 'Bob'])
  const model = withBook({
    people: [ann],
    contacts: [
      { id: 'c1', name: 'Annie', phones: ['+1 555 0101'], source: 'phone' },
      { id: 'c2', name: '24 Taxi', phones: ['+1 555 0102'], source: 'file' },
      { id: 'c3', name: 'Ålice', source: 'file' },
    ],
  })
  // Numbers last; the contact and both chats of Ann's are one row.
  expect(names(model)).toEqual(['Ålice', 'Ann Lee', 'Bob', '24 Taxi'])
  const entry = entryOfChat(model, 'w:1')
  expect(entry?.name).toBe('Ann Lee')
  expect(entry?.phones.map(({ value }) => value)).toEqual(['+1 555 0101'])
  expect(entryOf(model, { card: 'c1' })).toBe(entry)
  expect(entryOf(model, { person: 'p1' })).toBe(entry)
  expect(entryOfChat(model, 't:3')).toBeUndefined()
  expect(entryOfChat(model, 't:4')).toBeUndefined()
})

test("a network's own list adds whoever has no chat; one with a chat is one", () => {
  const known = (contacts: Model['addressBook']['known'][string]): Model =>
    UiStruct.evolve(base, {
      addressBook: kept => ({ ...kept, known: { t: contacts } }),
    })
  const model = known([
    { name: 'Ann from work', user: 'user:1', phones: ['+1 555 0101'] },
    { name: 'Zoe', user: 'user:9' },
    { name: 'Yan', phones: ['+1 555 0109'] },
    { name: 'Nobody can reach' },
  ])
  expect(names(model)).toEqual(['Ann', 'Ann W', 'Bob', 'Yan', 'Zoe'])
  expect(entryOfChat(model, 't:1')?.phones[0]?.value).toBe('+1 555 0101')
  // Known by a number alone: asked for by it.
  const yan = everyMember(model).find(({ name }) => name === 'Yan')
  expect(yan === undefined ? undefined : contactOf(yan)).toEqual({
    name: 'Yan',
    phones: ['+1 555 0109'],
  })
  // By name, where the ids do not say it, and only where it is one's alone.
  expect(names(known([{ name: 'ann', phones: ['+1 555 0101'] }]))).toEqual([
    'Ann',
    'Ann W',
    'Bob',
  ])
  expect(
    names(
      known([
        { name: 'Bob', phones: ['+1 555 0102'] },
        { name: 'Bob', phones: ['+1 555 0103'] },
      ]),
    ),
  ).toEqual(['Ann', 'Ann W', 'Bob', 'Bob', 'Bob'])
  // Somebody new is a reason to ask the shell who is who.
  expect(membersKey(model)).not.toBe(membersKey(base))
  expect(membersKey(UiStruct.evolve(base, { query: 'x' }))).toBe(
    membersKey(base),
  )
})

test('a search finds by every name, a username and a number however written', () => {
  const model = withBook({
    people: [
      {
        ...ann,
        members: [
          { ...member('telegram', 't:1', 'Ann'), username: 'annlee' },
          member('whatsapp', 'w:1', 'Ann W'),
        ],
      },
    ],
    contacts: [
      { id: 'c1', name: 'Annie', phones: ['+1 (555) 01-01'], source: 'file' },
    ],
  })
  const found = (query: string, network = '') =>
    contactRows(
      UiStruct.evolve(model, {
        addressBook: kept => ({ ...kept, query, network }),
      }),
    ).flatMap(row => (row._tag === 'Entry' ? [row.entry.name] : []))
  expect(found('ann w')).toEqual(['Ann Lee'])
  expect(found('annie')).toEqual(['Ann Lee'])
  expect(found('@annl')).toEqual(['Ann Lee'])
  expect(found('5550101')).toEqual(['Ann Lee'])
  expect(found('nobody')).toEqual([])
  expect(found('', 'whatsapp')).toEqual(['Ann Lee'])
  expect(found('', 'telegram')).toEqual(['Ann Lee', 'Bob'])
  // Letters stand over the whole list, and not over what was found.
  expect(contactRows(model).map(({ _tag }) => _tag)).toEqual([
    'Letter',
    'Entry',
    'Letter',
    'Entry',
  ])
})

test('the chosen photo shows, else the first there is; Message goes to the latest chat', () => {
  const entry = entryOfChat(withBook({ people: [ann] }), 't:1')
  if (entry === undefined) {
    throw new Error('Ann is listed')
  }
  expect(photoMember(entry, base.faces)?.chat).toBe('w:1')
  expect(latestMember(entry, base.faces)?.chat).toBe('w:1')
  // Chosen, but without a photo now: another's.
  expect(
    photoMember(
      { ...entry, person: { ...ann, photo: 'telegram/t/c:t:1' } },
      base.faces,
    )?.chat,
  ).toBe('w:1')
})

test('a match shows only between two who are both listed', () => {
  const suggestion = {
    key: 'k',
    reason: 'name' as const,
    name: 'Ann',
    cards: [],
    people: [],
  }
  const model = withBook({
    suggestions: [
      {
        ...suggestion,
        members: [
          member('telegram', 't:1', 'Ann'),
          member('whatsapp', 'w:1', 'Ann W'),
        ],
      },
      {
        ...suggestion,
        key: 'bot',
        members: [
          member('telegram', 't:4', 'Helper'),
          member('whatsapp', 'w:1', 'Ann W'),
        ],
      },
    ],
  })
  expect(
    matchesOf(model).map(({ key, entries }) => [
      key,
      entries.map(({ name }) => name),
    ]),
  ).toEqual([['k', ['Ann', 'Ann W']]])
})

test('names alike share a word; Ada and Adam do not', () => {
  expect(likeness('Ann Lee', 'lee, ann')).toBe(4)
  expect(likeness('Alexander B', 'Alex')).toBe(1)
  expect(likeness('Ada Winter', 'Adam Oakes')).toBe(0)
})

test("a contact's name stands for the network's, which is not lost", () => {
  const model = withBook({ people: [ann] })
  const drawn = withNames(model)
  const titles = drawn.accounts.flatMap(({ chats }) =>
    chats.map(({ title }) => title),
  )
  expect(titles.slice(0, 3)).toEqual(['Ann Lee', 'Bob', 'A group'])
  expect(titles.at(-1)).toBe('Ann Lee')
  // The same page again is the same accounts: nothing is worked out anew.
  expect(withNames(model).accounts).toBe(drawn.accounts)
  expect(networkTitle(drawn, { id: 'w:1', title: 'Ann Lee' })).toBe('Ann W')
  expect(contactNameOf(model, 't:1')).toBe('Ann Lee')
  expect(isTitled(drawn, { id: 'w:1', title: 'Ann Lee' }, 'ann w')).toBe(true)
  expect(isTitled(drawn, { id: 'w:1', title: 'Ann Lee' }, 'lee')).toBe(true)
  expect(isTitled(drawn, { id: 't:2', title: 'Bob' }, 'lee')).toBe(false)
  // In a group too, where the network says who wrote.
  expect(nameOfSender(model, 't', 'user:1', 'Ann')).toBe('Ann Lee')
  expect(nameOfSender(model, 't', 'user:2', 'Bob')).toBe('Bob')
  expect(nameOfSender(model, 'w', 'user:9', 'Zoe')).toBe('Zoe')
  // The list and the page of a contact keep the network's name.
  expect(entryOfChat(drawn, 'w:1')?.members.map(({ name }) => name)).toEqual([
    'Ann',
    'Ann W',
  ])
  expect(withNames(base)).toBe(base)
})
