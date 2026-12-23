import { expect, test } from 'vitest'

import { isStream } from './mediaOpening'
import {
  PIECE_BYTES,
  pieceResponse,
  streamAddress,
  streamedFile,
  wantedBytes,
} from './mediaPieces'
import { webStreamUrl } from './webStream'

const SITE = 'https://site.example/crm-chat/'

test('an address names its file, and no other address does', () => {
  const url = streamAddress(SITE, 'a:b', 12, 'video/mp4')
  expect(url).toBe(`${SITE}stream/a%3Ab%2F12%2Fvideo%2Fmp4`)
  expect(streamedFile(SITE, url)).toEqual({
    account: 'a:b',
    fileId: 12,
    mime: 'video/mp4',
  })
  expect(streamedFile(SITE, `${SITE}assets/index.js`)).toBeUndefined()
  // Never a page of the site's own.
  expect(
    streamedFile(SITE, streamAddress(SITE, 'a', 1, 'text/html')),
  ).toBeUndefined()
  expect(
    streamedFile(SITE, 'https://other.example/stream/a%2F1%2Fvideo%2Fmp4'),
  ).toBeUndefined()
})

test('a player gets the start of what it asks for, and asks on from there', async () => {
  expect(wantedBytes('bytes=0-')).toEqual({ offset: 0, length: PIECE_BYTES })
  expect(wantedBytes('bytes=10-19')).toEqual({ offset: 10, length: 10 })
  expect(wantedBytes('bytes=9-3')).toBeUndefined()
  expect(wantedBytes(null)).toBeUndefined()

  const bytes = new Uint8Array([1, 2, 3]).buffer
  const part = pieceResponse('video/mp4', 4, { bytes, total: 10 })
  expect(part.status).toBe(206)
  expect(part.headers.get('content-range')).toBe('bytes 4-6/10')
  expect((await part.arrayBuffer()).byteLength).toBe(3)
  const none = { bytes: new ArrayBuffer(0), total: 10 }
  expect(pieceResponse('video/mp4', 10, none).status).toBe(416)
  expect(pieceResponse('video/mp4', 4, undefined).status).toBe(404)
})

test('without a service worker the page waits for the whole file', async () => {
  const get = () => Promise.resolve({ bytes: new ArrayBuffer(1), total: 9 })
  expect(await webStreamUrl('a', 1, 'video/mp4', get)).toBeUndefined()
})

test('each shell’s streaming address is known as one', () => {
  expect(isStream('http://127.0.0.1:4000/5ec7e7/play/x')).toBe(true)
  expect(isStream('http://tdfile.localhost/play/x')).toBe(true)
  expect(isStream('http://tdfile.localhost/a%2F1%2Fvideo%2Fmp4')).toBe(false)
  expect(isStream('blob:http://localhost/1')).toBe(false)
})
