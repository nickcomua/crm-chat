import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { expect, test } from 'vitest'

import { type Joined, emptyBook } from './addressBookState'
import type { ChatLine, Media, StoredFace } from './chatFace'
import { calledIn, networkTitle, photoChatOf } from './contactBook'
import { drawnNames } from './drawnNames'
import { type Model, initialModel } from './main'
import { trackOf, trackTitle } from './player'
import { decodeFace } from './telegram'

const face = (id: string, extra: Partial<StoredFace> = {}): StoredFace => ({
  id,
  time: '09:00',
  preview: 'hi',
  unread: 0,
  receipt: 'none',
  lines: [],
  ...extra,
})

const bob: Joined = {
  id: 'p',
  name: 'Uncle Bob',
  ownName: 'Uncle Bob',
  members: [
    { network: 'telegram', account: 't', chat: 't:2', name: 'Bob' },
    // As Discord: the chat's id is not the person's.
    { network: 'discord', account: 'd', chat: 'd:900', name: 'bobby' },
  ],
}

const base: Model = UiStruct.evolve(initialModel, {
  accounts: [
    {
      id: 't',
      title: 'Me',
      network: 'telegram',
      chats: [
        { id: 't:2', title: 'Bob', kind: 'Dialog' },
        { id: 't:3', title: 'A group', kind: 'Group' },
      ],
    },
    {
      id: 'd',
      title: 'Me too',
      network: 'discord',
      chats: [
        { id: 'd:900', title: 'bobby', kind: 'Dialog' },
        { id: 'd:901', title: 'A room', kind: 'Group' },
      ],
    },
  ],
  selectedAccountId: 't',
  faces: [face('t:2', { photo: 1 }), face('t:3'), face('d:900', { photo: 2 })],
  addressBook: book => ({ ...book, book: { ...emptyBook, people: [bob] } }),
})

const person = {
  user: '2',
  name: 'Bob',
  relation: 'none' as const,
}

test('every list of people is drawn by the contacts’ names, and the Model keeps the networks’', () => {
  const model = UiStruct.evolve(base, {
    people: people => ({
      ...people,
      asking: [
        { accountId: 't', person },
        { accountId: 't', person: { ...person, user: '5', name: 'Eve' } },
      ],
      ofChat: { 't:2': person },
    }),
    activity: activity => ({
      ...activity,
      chats: {
        't:3': [
          {
            senderId: 'user:2',
            name: 'Bob',
            action: 'Typing' as const,
            seq: 1,
          },
        ],
      },
    }),
    reactors: Option.some({
      chatId: 't:3',
      messageId: '1',
      emoji: '',
      people: [{ id: 'user:2', name: 'Bob', emoji: '👍', date: 0 }],
      status: 'Loaded' as const,
      error: '',
    }),
    suggestions: Option.some({
      for: { kind: 'people' as const, query: '', from: 0, to: 1 },
      people: [{ user: '2', name: 'Bob', insert: '@bob' }],
      hashtags: [],
      emoji: [],
      stickers: [],
      replies: [],
      at: 0,
    }),
  })
  const drawn = drawnNames(model)
  expect(drawn.people.asking.map(one => one.person.name)).toEqual([
    'Uncle Bob',
    'Eve',
  ])
  expect(drawn.activity.chats['t:3']?.[0]?.name).toBe('Uncle Bob')
  expect(
    Option.map(drawn.reactors, ({ people }) => people.map(one => one.name)),
  ).toEqual(Option.some(['Uncle Bob']))
  // What a pick writes is the network's own.
  expect(
    Option.map(drawn.suggestions, ({ people }) =>
      people.map(({ name, insert }) => [name, insert]),
    ),
  ).toEqual(Option.some([['Uncle Bob', '@bob']]))
  // A profile says what the network does.
  expect(drawn.people.ofChat['t:2']?.name).toBe('Bob')
  expect(networkTitle(drawn, { id: 't:2', title: 'Uncle Bob' })).toBe('Bob')
  expect(model.people.asking[0]?.person.name).toBe('Bob')
  // What has nobody to rename is the same, and so is the same page again.
  expect(drawn.stories).toBe(model.stories)
  expect(drawnNames(model).people).toBe(drawn.people)
  // Nobody has a name of the person's own: nothing is done.
  const plain = { ...model, addressBook: initialModel.addressBook }
  expect(drawnNames(plain)).toBe(plain)
})

test("a name in a chat is the contact's: by the id, or by the name of the chat's own person", () => {
  expect(calledIn(base, 't:3', 'user:2', 'Bob')).toBe('Uncle Bob')
  // A group with somebody else of that name, and no id to tell by.
  expect(calledIn(base, 't:3', '', 'Bob')).toBe('Bob')
  expect(calledIn(base, 't:3', 'user:9', 'Bob')).toBe('Bob')
  expect(calledIn(base, 'd:900', 'user:44', 'bobby')).toBe('Uncle Bob')
  expect(calledIn(base, 'd:900', 'user:45', 'someone')).toBe('someone')
  expect(calledIn(base, 'd:901', 'user:44', 'bobby')).toBe('bobby')
})

test('the row says who wrote by the id the network gave', () => {
  const row = {
    id: 't:3',
    title: 'A group',
    kind: 'Group',
    time: '09:00',
    date: 1,
    text: 'hi all',
    unread: 0,
    receipt: 'none',
    by: 'Bob',
  }
  expect(decodeFace({ ...row, byId: 'user:2' })[0]).toMatchObject({
    by: 'Bob',
    byId: 'user:2',
  })
  expect(decodeFace(row)[0]?.byId).toBeUndefined()
})

test("the player says who sent a voice message by their contact's name", () => {
  const media: Media = {
    kind: 'voice',
    fileId: 1,
    width: 0,
    height: 0,
    duration: 3,
    name: '',
    mime: 'audio/ogg',
    size: 1,
    caption: '',
    secret: false,
    spoiler: false,
  }
  const line: ChatLine = {
    id: '1',
    mine: false,
    text: '',
    time: '09:00',
    sender: { id: 'user:2', name: 'Bob' },
  }
  expect(trackTitle(base, trackOf('t:3', line, media))).toBe('Uncle Bob')
  // A file's own name is no person's.
  expect(
    trackTitle(
      base,
      trackOf('t:3', line, { ...media, kind: 'audio', name: 'Bob' }),
    ),
  ).toBe('Bob')
})

test('the photo chosen for a contact is that of all their chats, while there is one', () => {
  const chosen = (photo?: string): Model => ({
    ...base,
    addressBook: {
      ...base.addressBook,
      book: {
        ...emptyBook,
        people: [{ ...bob, ...(photo === undefined ? {} : { photo }) }],
      },
    },
  })
  const discord = chosen('discord/d/c:d:900')
  expect(photoChatOf(discord, 't:2')).toBe('d:900')
  expect(photoChatOf(discord, 'd:900')).toBe('d:900')
  expect(photoChatOf(discord, 't:3')).toBe('t:3')
  // None was chosen: each has its own.
  expect(photoChatOf(chosen(), 't:2')).toBe('t:2')
  // The chosen one has no photo any more.
  expect(
    photoChatOf(
      { ...discord, faces: [face('t:2', { photo: 1 }), face('d:900')] },
      't:2',
    ),
  ).toBe('t:2')
})
