import * as Option from 'effect/Option'
import { describe, expect, test } from 'vitest'

import { decodeFace } from './telegram'

const row = (over: Record<string, unknown>) =>
  Option.getOrThrow(
    Option.fromNullishOr(
      decodeFace({ id: 'a:g', text: 'Hi', date: 1, unread: 0, ...over })[0],
    ),
  )

describe("a group's row", () => {
  test('keeps who wrote its newest message, where the network says', () => {
    expect(row({ by: 'Ann' }).by).toBe('Ann')
    expect(row({}).by).toBeUndefined()
    expect(row({ by: '' }).by).toBeUndefined()
  })
})
