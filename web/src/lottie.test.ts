import { expect, test } from 'vitest'

import { selfContained } from './lottie'

test('a sticker keeps nothing that would fetch from the web', () => {
  const precomp = { id: 'comp_0', layers: [] }
  const embedded = { id: 'image_0', p: 'data:image/png;base64,AAAA', e: 1 }
  expect(
    selfContained({
      v: '5.5.2',
      layers: [{ ty: 4 }],
      fonts: { list: [{ fPath: 'https://fonts.example/a.css' }] },
      assets: [
        precomp,
        embedded,
        { id: 'image_1', u: 'https://cdn.example/', p: 'face.png' },
        { id: 'video_0', p: 'https://cdn.example/clip.mp4' },
      ],
    }),
  ).toEqual({ v: '5.5.2', layers: [{ ty: 4 }], assets: [precomp, embedded] })
  // Telegram's own stickers have no fonts or files: unchanged.
  expect(selfContained({ v: '5.5.2', layers: [] })).toEqual({
    v: '5.5.2',
    layers: [],
  })
})
