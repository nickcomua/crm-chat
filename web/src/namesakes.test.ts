import { expect, test } from 'vitest'

import { namesakeAccount } from './namesakes'

const chat = (
  id: string,
  title: string,
  kind: 'Group' | 'Dialog' = 'Group',
) => ({
  id,
  title,
  kind,
})

const accounts = [
  {
    id: 'a',
    title: 'Ann',
    network: 'discord' as const,
    handle: '@ann',
    chats: [chat('a:1', 'Club'), chat('a:2', 'Only here'), chat('a:3', 'Club')],
  },
  {
    id: 'b',
    title: 'Ann two',
    network: 'discord' as const,
    chats: [chat('b:1', 'Club'), chat('b:2', 'Only here', 'Dialog')],
  },
  {
    id: 'c',
    title: 'Ann',
    network: 'telegram' as const,
    handle: '@ann',
    chats: [chat('c:1', 'Club')],
  },
]

test('a chat two accounts of a network have says whose row it is', () => {
  expect(namesakeAccount(accounts, () => accounts, 'a:1')).toBe('@ann')
  expect(namesakeAccount(accounts, () => accounts, 'b:1')).toBe('Ann two')
})

test('two accounts of one name do not look the same', () => {
  const twins = [
    {
      id: 'a',
      title: 'Ann',
      network: 'x' as const,
      chats: [chat('a:1', 'Bo')],
    },
    {
      id: 'b',
      title: 'Ann',
      network: 'x' as const,
      chats: [chat('b:1', 'Bo')],
    },
  ]
  expect(namesakeAccount(twins, () => twins, 'a:1')).toBe('Ann')
  expect(namesakeAccount(twins, () => twins, 'b:1')).toBe('Ann (2)')
})

test('a chat only one account has says nothing', () => {
  expect(namesakeAccount(accounts, () => accounts, 'a:2')).toBeUndefined()
  // Another kind, and another network, look different.
  expect(namesakeAccount(accounts, () => accounts, 'b:2')).toBeUndefined()
  expect(namesakeAccount(accounts, () => accounts, 'c:1')).toBeUndefined()
  // Two of one account, as the network's own app shows them.
  expect(namesakeAccount([], () => accounts.slice(0, 1), 'a:3')).toBeUndefined()
})
