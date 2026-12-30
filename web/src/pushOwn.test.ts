import { expect, test } from 'vitest'

import { type PushAction, pushAction } from './pushNotice'
import { type OwnTable, ownPush } from './pushOwn'

const table: OwnTable = {
  accounts: {
    a: { network: 'telegram', user: '1' },
    b: { network: 'telegram', user: '2' },
    c: { network: 'discord', user: '9' },
  },
  chats: { 'telegram g -1001234567890': [] },
}

const push = (account: string, custom: Record<string, string>): PushAction =>
  pushAction(
    account,
    JSON.stringify({
      loc_key: 'MESSAGE_TEXT',
      title: 'Team',
      description: 'hello',
      custom,
    }),
  )

const inGroup = (account: string, message: string) =>
  push(account, { channel_id: '1234567890', msg_id: message })

test('a message of a group two accounts are in is shown by the first', () => {
  const first = ownPush(table, [], 'a', inGroup('a', '7'))
  expect(first.show).toBe(true)
  const late = ownPush(table, first.shown, 'b', inGroup('b', '7'))
  expect(late).toEqual({ show: false, shown: first.shown })
  // Telegram may send one twice; and the next message is news.
  expect(ownPush(table, first.shown, 'a', inGroup('a', '7')).show).toBe(true)
  expect(ownPush(table, first.shown, 'b', inGroup('b', '8')).show).toBe(true)
})

test('an own account writing to another shows nothing, others do', () => {
  expect(ownPush(table, [], 'a', push('a', { from_id: '2' })).show).toBe(false)
  expect(ownPush(table, [], 'a', push('a', { from_id: '9' })).show).toBe(true)
  // A small group numbers its messages for each account.
  const small = push('a', { chat_id: '55', from_id: '2', msg_id: '3' })
  expect(ownPush(table, [], 'a', small)).toEqual({ show: true, shown: [] })
})
