import { afterEach, beforeEach, expect, test, vi } from 'vitest'

import { keepLanguage, newMessage } from './languageKept'
import { tellLanguage } from './languageTold'
// main.ts first: the page's modules import each other.
import './main'

/** As much of the browser's caches as is used. */
const fakeCaches = () => {
  const all = new Map<string, Map<string, Response>>()
  return {
    has: async (name: string) => all.has(name),
    open: async (name: string) => {
      const cache = all.get(name) ?? new Map<string, Response>()
      all.set(name, cache)
      return {
        match: async (key: string) => cache.get(key)?.clone(),
        put: async (key: string, value: Response) => {
          cache.set(key, value)
        },
      }
    },
  }
}

beforeEach(() => {
  vi.stubGlobal('caches', fakeCaches())
})
afterEach(() => vi.unstubAllGlobals())

test('the push worker speaks the language chosen, English without a choice', async () => {
  expect(await newMessage()).toBe('New message')
  await keepLanguage('en')
  expect(await caches.has('crm-chat-language')).toBe(false)
  await keepLanguage('uk')
  expect(await newMessage()).toBe('Нове повідомлення')
  await keepLanguage('en')
  expect(await newMessage()).toBe('New message')
})

test('on the site the choice is kept for it', async () => {
  await tellLanguage('uk')
  expect(await newMessage()).toBe('Нове повідомлення')
})
