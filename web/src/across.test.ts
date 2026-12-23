import { afterEach, expect, test } from 'vitest'

import { forwardAcross } from './across'
import type { ChatLine } from './chatFace'

afterEach(() => {
  Reflect.deleteProperty(globalThis, '__TAURI_INTERNALS__')
})

test('a place and contacts are handed over with their message', async () => {
  const handed: Array<unknown> = []
  Reflect.set(globalThis, '__TAURI_INTERNALS__', {
    invoke: (_command: string, args?: Record<string, unknown>) => {
      handed.push(args)
      return Promise.resolve({ sent: [], failed: [] })
    },
  })
  const location = { latitude: 10.5, longitude: 20.25, title: 'Cafe' }
  const contacts = [{ name: 'Zoe', phones: ['+15550100'] }]
  const line = (id: string): ChatLine => ({
    id,
    text: '',
    mine: false,
    time: '12:00',
    date: 1,
  })
  await forwardAcross(
    'f1',
    { accountId: 'a', chatId: 'a:1' },
    { accountId: 'b', chatId: 'b:1' },
    [
      { ...line('1'), location },
      { ...line('2'), contacts },
    ],
  )
  expect(handed).toMatchObject([
    {
      command: 'forward_across',
      args: {
        messages: [
          { id: '1', location },
          { id: '2', contacts },
        ],
      },
    },
  ])
})
