import { expect, test } from 'vitest'

import { unreadLabel, unreadSaid } from './unreadBadge'

test('a count that may be too low says so', () => {
  expect(unreadLabel(100)).toBe('100')
  expect(unreadLabel(100, false)).toBe('100')
  expect(unreadLabel(100, true)).toBe('100+')
  expect(unreadSaid(3, true)).toBe('3+ unread')
})

test('one that nobody counted has no number', () => {
  expect(unreadLabel(1)).toBe('1')
  expect(unreadLabel(1, true)).toBe('')
  expect(unreadSaid(1, true)).toBe('Unread')
})
