import { expect, test } from 'vitest'

import type { LiveEvent } from './chatFace'
import { makeLivePolls } from './livePolls'

const state = (name: 'Connecting' | 'Ready' | 'LoggedOut'): LiveEvent => ({
  _tag: 'Connection',
  state: name,
})
const gone: LiveEvent = { _tag: 'Deleted', chatId: 'a:1', messageIds: ['4'] }

/** The shell: polls answered by hand, in the order they were asked. */
const shell = () => {
  const asked: Array<{
    readonly first: boolean
    readonly answer: (events: ReadonlyArray<LiveEvent>) => void
    readonly fail: (error: Error) => void
  }> = []
  const poll = makeLivePolls(
    (_id, first) =>
      new Promise((answer, fail) => {
        asked.push({ first, answer, fail })
      }),
  )
  return { asked, poll }
}

test('a poll answers its own subscription, and a failure is its own', async () => {
  const { asked, poll } = shell()
  const { signal } = new AbortController()
  const first = poll('a', true, signal)
  asked[0]?.answer([state('Ready')])
  expect(await first).toEqual([state('Ready')])
  const next = poll('a', false, signal)
  asked[1]?.fail(new Error('gone'))
  await expect(next).rejects.toThrow('gone')
  expect(asked.map(({ first }) => first)).toEqual([true, false])
})

test('what the last subscription’s poll is given goes to the new one', async () => {
  const { asked, poll } = shell()
  const old = new AbortController()
  const given = poll('a', false, old.signal)
  // Renewed: a new subscription, with the old poll still waiting.
  old.abort()
  const { signal } = new AbortController()
  const first = poll('a', true, signal)
  asked[1]?.answer([state('Connecting')])
  expect(await first).toEqual([state('Connecting')])
  const next = poll('a', false, signal)
  // The old poll takes the news. Its state may be old, so it is asked for.
  asked[0]?.answer([state('LoggedOut'), gone])
  expect(await given).toEqual([])
  expect(await next).toEqual([gone])
  expect(asked.map(({ first }) => first)).toEqual([false, true, false, true])
  const after = poll('a', false, signal)
  asked[3]?.answer([state('Ready')])
  expect(await after).toEqual([state('Ready')])
})

test('an old poll that fails is no failure of the new subscription', async () => {
  const { asked, poll } = shell()
  const old = new AbortController()
  void poll('a', false, old.signal)
  old.abort()
  const next = poll('a', true, new AbortController().signal)
  asked[0]?.fail(new Error('the old login ended'))
  expect(await next).toEqual([])
})
