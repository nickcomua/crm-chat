import { afterEach, beforeEach, expect, test, vi } from 'vitest'

import { firstOf } from './mediaFacts'

beforeEach(() => void vi.useFakeTimers())
afterEach(() => void vi.useRealTimers())

const never = () => new Promise<string>(() => undefined)

test('a file that does not open is tried again beside it', async () => {
  let tries = 0
  const opened = firstOf(() => {
    tries += 1
    return tries === 1 ? never() : Promise.resolve('second')
  }, true)
  await vi.advanceTimersByTimeAsync(2_999)
  expect(tries).toBe(1)
  await vi.advanceTimersByTimeAsync(1)
  expect(await opened).toBe('second')
  // None follows the one that opened.
  await vi.advanceTimersByTimeAsync(20_000)
  expect(tries).toBe(2)
})

test('a slow file still counts when it opens first', async () => {
  let tries = 0
  const opened = firstOf(() => {
    tries += 1
    return tries === 1
      ? new Promise<string>(resolve => setTimeout(resolve, 3_500, 'first'))
      : never()
  }, true)
  await vi.advanceTimersByTimeAsync(3_500)
  expect(await opened).toBe('first')
})

test('a file that fails is tried again at once, five times in all', async () => {
  let tries = 0
  const opened = firstOf(() => {
    tries += 1
    return Promise.reject(new Error('no'))
  }, true)
  await expect(opened).rejects.toThrow('no')
  await vi.advanceTimersByTimeAsync(20_000)
  expect(tries).toBe(5)
})

test('a file none of whose tries opens or fails is given up', async () => {
  let tries = 0
  const opened = firstOf(() => {
    tries += 1
    return never()
  }, true)
  const given = expect(opened).rejects.toThrow('did not open')
  await vi.advanceTimersByTimeAsync(140_000)
  await given
  expect(tries).toBe(5)
})

test('elsewhere one try is all', async () => {
  let tries = 0
  void firstOf(() => {
    tries += 1
    return never()
  }, false)
  await vi.advanceTimersByTimeAsync(20_000)
  expect(tries).toBe(1)
})
