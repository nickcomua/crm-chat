import { readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from 'vitest'

import {
  isSilent,
  isWebKitGtk,
  setSilent,
  silent,
  stopTracks,
} from './webKitGtk'

test('the desktop app (WebKitGTK) is told apart from Chromium and Android', () => {
  expect(
    isWebKitGtk(
      'Mozilla/5.0 (X11; Ubuntu; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15',
    ),
  ).toBe(true)
  expect(
    isWebKitGtk(
      'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36',
    ),
  ).toBe(false)
  expect(
    isWebKitGtk(
      'Mozilla/5.0 (Linux; Android 16; Pixel 9 Pro XL Build/BP2A; wv) AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/140.0.0.0 Mobile Safari/537.36',
    ),
  ).toBe(false)
})

test('what plays without sound is turned down in WebKitGTK, which freezes muted media', () => {
  expect(silent(true)).toEqual({ muted: false, volume: 0 })
  expect(silent(false)).toEqual({ muted: true, volume: 1 })
  for (const webKitGtk of [true, false]) {
    const media = { muted: false, volume: 1 }
    expect(isSilent(media)).toBe(false)
    setSilent(media, true, webKitGtk)
    expect(media.muted).toBe(!webKitGtk)
    expect(isSilent(media)).toBe(true)
    setSilent(media, false, webKitGtk)
    expect(isSilent(media)).toBe(false)
  }
})

test('a preview lets go of its camera before the camera stops in WebKitGTK, which freezes otherwise', () => {
  const stream: MediaStream = Object.create(null)
  for (const webKitGtk of [true, false]) {
    const shown: Pick<HTMLVideoElement, 'pause' | 'srcObject'> = {
      pause: () => undefined,
      srcObject: stream,
    }
    const seen: Array<unknown> = []
    const track = { stop: () => void seen.push(shown.srcObject) }
    stopTracks([track, track], shown, webKitGtk)
    expect(seen).toEqual(webKitGtk ? [null, null] : [stream, stream])
    // A camera nothing shows yet stops too.
    stopTracks([track], null, webKitGtk)
    expect(seen).toHaveLength(3)
  }
})

test('no video or audio is muted directly: WebKitGTK stops a muted video out of view, and can freeze', () => {
  const folder = import.meta.dirname
  const muting = readdirSync(folder, { recursive: true, encoding: 'utf8' })
    .filter(name => name.endsWith('.ts') && !name.endsWith('.test.ts'))
    .filter(name =>
      /\.muted = true|\.prop\('muted', (true|![\w.]+)\)|\bmuted: ''/.test(
        readFileSync(join(folder, name), 'utf8'),
      ),
    )
  expect(muting).toEqual([])
})
