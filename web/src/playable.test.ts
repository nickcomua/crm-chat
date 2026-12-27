import { describe, expect, it } from 'vitest'

import { mayPlay, playableAs, playableByBytes } from './playable'

const bytes = (...parts: ReadonlyArray<string | number>): Uint8Array =>
  Uint8Array.from(
    parts.flatMap(part =>
      typeof part === 'number'
        ? Array.from({ length: part }, () => 0)
        : [...part].map(char => char.charCodeAt(0)),
    ),
  )

describe('playableAs', () => {
  it.each([
    ['clip.mp4', 'video/mp4', 'video', 'video/mp4'],
    ['clip.MOV', 'application/octet-stream', 'video', 'video/quicktime'],
    ['clip.mkv', '', 'video', 'video/x-matroska'],
    ['song.flac', 'application/octet-stream', 'audio', 'audio/flac'],
    ['song', 'audio/mpeg', 'audio', 'audio/mpeg'],
    ['song.opus', 'application/ogg', 'audio', 'audio/ogg'],
    ['cat.gif', 'application/octet-stream', 'animation', 'image/gif'],
  ])('%s of type "%s" plays as %s', (name, mime, kind, type) => {
    expect(playableAs({ name, mime })).toEqual({ kind, mime: type })
  })

  it.each([
    ['main.ts', 'video/mp2t'],
    ['main.ts', 'text/plain'],
    ['notes.txt', 'application/octet-stream'],
    ['list.m3u', 'audio/x-mpegurl'],
    ['clip.mp4', 'application/pdf'],
    ['report', 'application/octet-stream'],
    ['constructor', ''],
    ['a.constructor', ''],
  ])('%s of type "%s" is not said to play', (name, mime) => {
    expect(playableAs({ name, mime })).toBeUndefined()
  })
})

describe('mayPlay', () => {
  it('asks the bytes only where nothing else tells', () => {
    const asks = (name: string, mime: string) => mayPlay({ name, mime })
    expect(asks('recording', 'application/octet-stream')).toBe(true)
    expect(asks('recording', '')).toBe(true)
    expect(asks('00012.ts', 'video/mp2t')).toBe(true)
    expect(asks('clip.mp4', '')).toBe(false)
    expect(asks('notes.txt', 'application/octet-stream')).toBe(false)
    expect(asks('report', 'application/pdf')).toBe(false)
    expect(asks('main.ts', 'text/plain')).toBe(false)
  })
})

describe('playableByBytes', () => {
  it.each([
    ['MP4', bytes(3, ' ftypisom'), 'video/mp4'],
    ['QuickTime', bytes(3, ' ftypqt  '), 'video/quicktime'],
    ['M4A', bytes(3, ' ftypM4A '), 'audio/mp4'],
    ['3GP', bytes(3, ' ftyp3gp4'), 'video/3gpp'],
    ['WebM', bytes('\x1a\x45\xdf\xa3', 8, 'webm', 20, 'V_VP9'), 'video/webm'],
    [
      'WebM sound',
      bytes('\x1a\x45\xdf\xa3', 8, 'webm', 20, 'A_OPUS'),
      'audio/webm',
    ],
    ['Matroska', bytes('\x1a\x45\xdf\xa3', 8, 'matroska'), 'video/x-matroska'],
    ['AVI', bytes('RIFF', 4, 'AVI '), 'video/x-msvideo'],
    ['WAV', bytes('RIFF', 4, 'WAVE'), 'audio/wav'],
    ['AIFF', bytes('FORM', 4, 'AIFF'), 'audio/aiff'],
    ['Ogg', bytes('OggS', 24, 'OpusHead'), 'audio/ogg'],
    ['FLAC', bytes('fLaC'), 'audio/flac'],
    ['GIF', bytes('GIF89a'), 'image/gif'],
    ['AMR', bytes('#!AMR\n'), 'audio/amr'],
    ['FLV', bytes('FLV\x01'), 'video/x-flv'],
    ['MPEG-TS', bytes('\x47', 187, '\x47', 187, '\x47'), 'video/mp2t'],
    ['MPEG-PS', bytes('\x00\x00\x01\xba'), 'video/mpeg'],
    ['MP3 with tags', bytes('ID3\x04'), 'audio/mpeg'],
    ['MP3', bytes('\xff\xfb\x90\x64'), 'audio/mpeg'],
    ['AAC', bytes('\xff\xf1\x50\x80'), 'audio/aac'],
  ])('knows %s', (_, head, mime) => {
    expect(playableByBytes(head)).toEqual({
      kind: mime === 'image/gif' ? 'animation' : mime.split('/')[0],
      mime,
    })
  })

  it.each([
    ['text', bytes('Hello, world')],
    ['PDF', bytes('%PDF-1.7')],
    ['ZIP', bytes('PK\x03\x04')],
    ['JPEG', bytes('\xff\xd8\xff\xe0')],
    ['HEIC', bytes(3, ' ftypheic')],
    ['WebP', bytes('RIFF', 4, 'WEBP')],
    ['UTF-16 text', bytes('\xff\xfeh\x00')],
    ['nothing', bytes()],
  ])('leaves %s alone', (_, head) => {
    expect(playableByBytes(head)).toBeUndefined()
  })
})
