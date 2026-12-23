import { readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, vi } from 'vitest'

import {
  isSilent,
  isWebKitGtk,
  looping,
  markWebKitGtk,
  setSilent,
  silent,
  stopTracks,
  watchLoops,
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

test('a looping video is played again by the page in WebKitGTK, which freezes one that loops itself', () => {
  expect(looping(false)).toEqual({ loop: '' })
  expect(looping(true)).not.toHaveProperty('loop')
  // Without compositing, playing again can freeze the page: a GIF plays once.
  const plain = document.implementation.createHTMLDocument()
  const listens = vi.spyOn(plain, 'addEventListener')
  watchLoops(plain, true, false)
  expect(listens).not.toHaveBeenCalled()
  watchLoops(document, true, true)
  const videos = [looping(true), {}].map(attributes => {
    const video = document.createElement('video')
    for (const [name, value] of Object.entries(attributes)) {
      video.setAttribute(name, value)
    }
    document.body.append(video)
    const play = vi.spyOn(video, 'play').mockResolvedValue(undefined)
    video.dispatchEvent(new Event('ended'))
    video.remove()
    return play
  })
  // The GIF, and not a video that plays once.
  expect(videos.map(play => play.mock.calls.length)).toEqual([1, 0])
})

// GTK's own scrollbars lie unseen over the content and take its clicks.
test('scrollbars take room of their own in WebKitGTK, and only there', () => {
  const page = document.createElement('html')
  markWebKitGtk(page, false)
  expect(page.className).toBe('')
  markWebKitGtk(page, true)
  expect(page.className).toBe('webkitgtk')
  const styles = readFileSync(join(import.meta.dirname, 'styles.css'), 'utf8')
  // WebKit only looks at ::-webkit-scrollbar where neither of these is set.
  expect(styles).toMatch(
    /\.webkitgtk \*:not\(\.tg-side-scroll\) \{\s*scrollbar-width: auto;\s*scrollbar-color: auto;/u,
  )
  expect(styles).toMatch(
    /\.webkitgtk \*::-webkit-scrollbar \{\s*width: [1-9]\d*px;/u,
  )
  expect(styles).toMatch(
    /\.webkitgtk \.overflow-y-auto \{\s*overflow-y: scroll;/u,
  )
  // Everything it says of scrollbars is for that page alone.
  const rules = [
    ...styles
      .replaceAll(/\/\*[\s\S]*?\*\//gu, '')
      .matchAll(/([^{}]+)\{([^{}]*)\}/gu),
  ].filter(([rule]) => /scrollbar|overflow/u.test(rule))
  expect(rules.length).toBe(4)
  for (const [, selector] of rules) {
    expect(selector?.trim()).toMatch(/^\.webkitgtk /u)
  }
})

test('no video loops by itself: `looping` says how it does', () => {
  const folder = import.meta.dirname
  const itself = readdirSync(folder, { recursive: true, encoding: 'utf8' })
    .filter(name => name.endsWith('.ts') && !name.endsWith('.test.ts'))
    .filter(name => name !== 'webKitGtk.ts')
    .filter(name =>
      /\bloop: ''|\.loop = true|\.prop\('loop'/.test(
        readFileSync(join(folder, name), 'utf8'),
      ),
    )
  expect(itself).toEqual([])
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
