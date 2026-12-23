import { expect, test } from 'vitest'

import { choseAutoLoad, loadsNow } from './autoLoad'
// main.ts first: the page's modules import each other.
import { initialModel } from './main'

const { settings } = initialModel

test('everything loads by itself until the person says otherwise', () => {
  expect(loadsNow({ settings, mobileData: true })).toEqual({
    photos: true,
    gifs: true,
  })
})

test('mobile data and never hold back only what they were chosen for', () => {
  const chosen = choseAutoLoad(
    choseAutoLoad(settings, 'photos', 'unmetered'),
    'gifs',
    'never',
  )
  expect(loadsNow({ settings: chosen, mobileData: false })).toEqual({
    photos: true,
    gifs: false,
  })
  expect(loadsNow({ settings: chosen, mobileData: true })).toEqual({
    photos: false,
    gifs: false,
  })
})
