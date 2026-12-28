import { afterEach, expect, test } from 'vitest'

import { tellLanguage } from './languageTold'

afterEach(() => {
  document.documentElement.lang = 'en'
})

test('the document says which language it is in', async () => {
  await tellLanguage('uk')
  expect(document.documentElement.lang).toBe('uk')
  await tellLanguage('en')
  expect(document.documentElement.lang).toBe('en')
})
