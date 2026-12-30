import { expect, test } from 'vitest'

import {
  hasTwin,
  inTwo,
  labelsOf,
  ownLabel,
  ownLabelSaid,
} from './accountLabels'
import type { Account } from './telegram'

const own = (
  id: string,
  network: Account['network'],
  title: string,
  handle = '',
): Account => ({ id, network, title, handle, chats: [] })

test('the only account on a network has the network’s name', () => {
  const accounts = [
    own('a', 'telegram', 'Olha', '@olha'),
    own('b', 'whatsapp', 'Olha', '+15550100'),
  ]
  expect(ownLabel(accounts, 'a')).toBe('Telegram')
  expect(ownLabel(accounts, 'b')).toBe('WhatsApp')
  expect(ownLabelSaid(accounts, 'a')).toBe('Telegram')
  expect(hasTwin(accounts, 'a')).toBe(false)
})

test('several on a network have what tells each apart', () => {
  const accounts = [
    own('a', 'telegram', 'Olha', '@olha'),
    own('b', 'telegram', 'Olha', '+15550100'),
    own('c', 'telegram', 'Olha'),
    own('d', 'telegram', 'Olha'),
    own('e', 'signal', 'Olha'),
  ]
  expect(accounts.map(({ id }) => ownLabel(accounts, id))).toEqual([
    '@olha',
    '+15550100',
    'Olha',
    'Olha (2)',
    'Signal',
  ])
  expect(ownLabelSaid(accounts, 'a')).toBe('Telegram @olha')
  expect(hasTwin(accounts, 'a')).toBe(true)
  expect(ownLabel(accounts, 'gone')).toBe('')
})

test('somebody else’s accounts: user name, number, name, network', () => {
  expect(
    labelsOf([
      { network: 'telegram', name: 'Olha', username: 'olha', number: '+1555' },
      { network: 'telegram', name: 'Olha', number: '+15550100' },
      { network: 'telegram', name: ' ' },
      { network: 'telegram', name: 'olha', username: '@OLHA' },
      { network: 'discord', name: 'Olha', username: 'olha' },
    ]),
  ).toEqual(['@olha', '+15550100', 'Telegram', '@OLHA (2)', 'Discord'])
})

test('a long label is cut before its end, and a name is left whole', () => {
  expect(inTwo('@shop_in_kyiv_1')).toEqual(['@shop_in_k', 'yiv_1'])
  expect(inTwo('@olha')).toEqual(['@olha', ''])
  expect(inTwo('Olha 👩‍👩‍👧 and the rest')).toEqual(['Olha 👩‍👩‍👧 and the rest', ''])
})
