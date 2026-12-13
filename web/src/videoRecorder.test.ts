import { expect, test } from 'vitest'

import { centreSquare, isWebKitGtk, videoNoteFormat } from './videoRecorder'

test('a round video records as MPEG-4 with H.264, AAC sound first', () => {
  const offers =
    (...types: Array<string>) =>
    (type: string) =>
      types.includes(type)
  // Android's WebView: AAC.
  expect(
    videoNoteFormat(
      offers('video/mp4;codecs=avc1.42E01E,mp4a.40.2', 'video/webm'),
    ),
  ).toBe('video/mp4;codecs=avc1.42E01E,mp4a.40.2')
  // Chromium on Linux: no AAC encoder, so Opus.
  expect(
    videoNoteFormat(
      offers('video/mp4;codecs=avc1.42E01E,opus', 'video/mp4', 'video/webm'),
    ),
  ).toBe('video/mp4;codecs=avc1.42E01E,opus')
  // WebKitGTK: its own MPEG-4.
  expect(videoNoteFormat(offers('video/mp4'))).toBe('video/mp4')
  // WebM only: Telegram's apps would not play it as a round video.
  expect(videoNoteFormat(offers('video/webm;codecs=vp9,opus'))).toBeUndefined()
})

test("a frame's middle square is what the circle shows", () => {
  expect(centreSquare(640, 480)).toEqual({ x: 80, y: 0, side: 480 })
  expect(centreSquare(480, 640)).toEqual({ x: 0, y: 80, side: 480 })
  expect(centreSquare(400, 400)).toEqual({ x: 0, y: 0, side: 400 })
})

test('the desktop app (WebKitGTK) does not record round videos; Chromium and Android do', () => {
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
