import * as Effect from 'effect/Effect'
import * as Fiber from 'effect/Fiber'
import * as Stream from 'effect/Stream'
import { expect, test } from 'vitest'

import { filesIn, filesOf } from './filesIn'

const shot = new File(['x'], 'image.png', { type: 'image/png' })

const holding = (files: ReadonlyArray<File>, text = '') => {
  const data = new DataTransfer()
  files.forEach(file => data.items.add(file))
  if (text !== '') {
    data.setData('text/plain', text)
  }
  return data
}

test('a paste brings its files, and words with their picture stay words', () => {
  expect(filesOf(holding([shot]))).toEqual([shot])
  expect(filesOf(holding([shot], 'the words'))).toEqual([])
  expect(filesOf(null)).toEqual([])
})

test('files pasted into and dropped on the page are taken, text is not', () =>
  Effect.gen(function* () {
    const taken = yield* Effect.forkChild(
      Stream.runCollect(Stream.take(filesIn(document), 2)),
    )
    yield* Effect.yieldNow
    yield* Effect.sleep(1)
    const event = (type: string, key: string, data: DataTransfer) => {
      const made = new Event(type, { bubbles: true, cancelable: true })
      Object.defineProperty(made, key, { value: data })
      document.body.dispatchEvent(made)
      return made.defaultPrevented
    }
    expect(event('paste', 'clipboardData', holding([], 'hello'))).toBe(false)
    expect(event('paste', 'clipboardData', holding([shot]))).toBe(true)
    expect(event('drop', 'dataTransfer', holding([shot]))).toBe(true)
    expect([...(yield* Fiber.join(taken))]).toEqual([[shot], [shot]])
  }).pipe(Effect.runPromise))
