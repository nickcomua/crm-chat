import { beforeEach, expect, test } from 'vitest'

// First: the page's modules import each other, and this one starts them all.
import './main'
import { notSent, sendKey } from './pictureFailure'
import { cameAgain, keepFailure, pictureReport } from './pictureLog'

const T = new Date(2026, 11, 29, 13, 40, 2).getTime()

const failed = (key: string, end: 'trying' | 'given up', at: number) =>
  keepFailure(key, { accountId: 'a', what: 'picture', why: 'offline', end }, at)

const texts = () => pictureReport().text.split('\n')

beforeEach(() => localStorage.clear())

test('a picture is one line, however often it was asked for', () => {
  failed('a:1', 'trying', T)
  failed('a:1', 'trying', T + 2_000)
  expect(texts()).toEqual([
    '2026-12-29 13:40:02, telegram, picture, offline, failed 2x, trying',
  ])
  failed('a:1', 'given up', T + 10_000)
  expect(texts()[0]).toMatch(/failed 3x, given up$/u)
  cameAgain('a:1')
  expect(texts()[0]).toMatch(/failed 3x, came again$/u)
  // Much later it is another failure; a picture that never failed is none.
  failed('a:1', 'given up', T + 900_000)
  cameAgain('a:2')
  expect(pictureReport().count).toBe(2)
})

test('only the last fifty stay, none with the picture it was about', () => {
  for (let n = 0; n < 60; n += 1) {
    failed(`account-7:${1000 + n}`, 'given up', T)
  }
  expect(pictureReport().count).toBe(50)
  expect(JSON.stringify({ ...localStorage })).not.toContain('account-7')
  // The one that failed first is gone: nothing else changes for it.
  cameAgain('account-7:1000')
  expect(pictureReport().text).not.toContain('came again')
})

test('what was still being asked for when the app closed says so', () => {
  localStorage.setItem(
    'crm-chat.picture-failures',
    JSON.stringify([
      {
        at: T,
        network: 'instagram',
        what: 'picture',
        why: 'refused',
        tries: 1,
        end: 'trying',
      },
    ]),
  )
  expect(texts()[0]).toMatch(/refused, failed 1x, the app closed first$/u)
  localStorage.setItem('crm-chat.picture-failures', 'damaged')
  expect(pictureReport().count).toBe(0)
})

test('photos sent together that fail are one line, without the error', () => {
  const gone = new DOMException(
    'The requested file could not be read: /my/photo.jpg',
    'NotReadableError',
  )
  notSent('a', gone, 'one')
  notSent('a', gone, 'two')
  expect(pictureReport().count).toBe(1)
  expect(pictureReport().text).toMatch(
    /telegram, sending, not readable, failed 2x, given up$/u,
  )
})

test('a photo sent again came through; another one does not count for it', () => {
  notSent('a', 'The network said no', 'three')
  cameAgain(sendKey('four'))
  cameAgain(sendKey(undefined))
  expect(pictureReport().text).toMatch(/sending, other, .*given up$/u)
  cameAgain(sendKey('three'))
  expect(pictureReport().text).toMatch(/came again$/u)
  localStorage.clear()
  // The network refused it later: nothing tells which it was.
  notSent('a', 'The network said no')
  cameAgain(sendKey(undefined))
  expect(pictureReport().text).toMatch(/given up$/u)
})
