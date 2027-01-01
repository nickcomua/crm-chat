import { describe, expect, test } from 'vitest'

import { musicType, readTags, titleFromName } from './songTags'

type Part = string | number | ReadonlyArray<number> | Uint8Array
const bytes = (...parts: ReadonlyArray<Part>): Uint8Array<ArrayBuffer> =>
  Uint8Array.from(
    parts.flatMap(part =>
      typeof part === 'string'
        ? [...new TextEncoder().encode(part)]
        : typeof part === 'number'
          ? [part]
          : [...part],
    ),
  )
const be32 = (value: number) => [
  (value >>> 24) & 255,
  (value >>> 16) & 255,
  (value >>> 8) & 255,
  value & 255,
]
const le32 = (value: number) => [...be32(value)].reverse()
const syncsafe = (value: number) => [
  (value >> 21) & 127,
  (value >> 14) & 127,
  (value >> 7) & 127,
  value & 127,
]
const utf16 = (text: string) => [
  0xff,
  0xfe,
  ...[...text].flatMap(char => [
    char.charCodeAt(0) & 255,
    char.charCodeAt(0) >> 8,
  ]),
]
const file = (data: Uint8Array<ArrayBuffer>, name = 'track.mp3') =>
  new File([data], name)
const PICTURE = [0xff, 0xd8, 0xff, 1, 2, 3]
const coverBytes = async (cover: Blob | undefined) =>
  cover === undefined
    ? undefined
    : [...new Uint8Array(await cover.arrayBuffer())]

const id3 = (version: number, ...frames: ReadonlyArray<Uint8Array>) => {
  const body = bytes(...frames)
  return bytes('ID3', version, 0, 0, syncsafe(body.length), body, 'audio…')
}
const frame = (version: number, id: string, body: Uint8Array) =>
  bytes(
    id,
    version === 4 ? syncsafe(body.length) : be32(body.length),
    0,
    0,
    body,
  )

const comments = (...entries: ReadonlyArray<string>) =>
  bytes(
    le32(4),
    'test',
    le32(entries.length),
    ...entries.map(entry => {
      const text = bytes(entry)
      return bytes(le32(text.length), text)
    }),
  )

const atom = (type: string, ...parts: ReadonlyArray<Part>) => {
  const body = bytes(...parts)
  // Atom names are Latin-1: © is one byte.
  const name = [...type].map(char => char.charCodeAt(0))
  return bytes(be32(body.length + 8), name, body)
}

const oggPage = (...packets: ReadonlyArray<Uint8Array>) => {
  const segments = packets.flatMap(packet => [
    ...Array.from({ length: Math.floor(packet.length / 255) }, () => 255),
    packet.length % 255,
  ])
  return bytes(
    'OggS',
    Array.from({ length: 22 }, () => 0),
    segments.length,
    segments,
    ...packets,
  )
}

describe("a music file's tags", () => {
  test.each([3, 4])(
    'ID3v2.%i: UTF-16 and UTF-8 text, and the cover',
    async version => {
      const tags = await readTags(
        file(
          id3(
            version,
            frame(version, 'TIT2', bytes(1, utf16('Пісня'))),
            frame(version, 'TPE1', bytes(3, 'Singer')),
            frame(version, 'TALB', bytes(0, 'Album')),
            frame(
              version,
              'APIC',
              bytes(0, 'image/jpeg', 0, 3, 'front', 0, PICTURE),
            ),
          ),
        ),
        'track.mp3',
      )
      expect(tags).toMatchObject({
        title: 'Пісня',
        artist: 'Singer',
        album: 'Album',
        tagged: true,
      })
      expect(tags.cover?.type).toBe('image/jpeg')
      expect(await coverBytes(tags.cover)).toEqual(PICTURE)
    },
  )

  test('FLAC: comments and a picture block', async () => {
    const picture = bytes(
      be32(3),
      be32(9),
      'image/png',
      be32(0),
      be32(1),
      be32(1),
      be32(24),
      be32(0),
      be32(PICTURE.length),
      PICTURE,
    )
    const said = comments('TITLE=Song', 'artist=Singer')
    const tags = await readTags(
      file(
        bytes(
          'fLaC',
          [0, 0, 0, 2, 9, 9],
          4,
          be32(said.length).slice(1),
          said,
          0x86,
          be32(picture.length).slice(1),
          picture,
        ),
      ),
      'a.flac',
    )
    expect(tags).toMatchObject({ title: 'Song', artist: 'Singer' })
    expect(tags.cover?.type).toBe('image/png')
    expect(await coverBytes(tags.cover)).toEqual(PICTURE)
  })

  test('Ogg Opus: comments longer than one segment', async () => {
    const long = 'x'.repeat(700)
    const tags = await readTags(
      file(
        bytes(
          oggPage(bytes('OpusHead')),
          oggPage(
            bytes(
              'OpusTags',
              comments(`comment=${long}`, 'title=Song', 'artist=Singer'),
            ),
          ),
        ),
      ),
      'a.opus',
    )
    expect(tags).toMatchObject({ title: 'Song', artist: 'Singer' })
  })

  test('M4A: the list deep inside moov, after the audio', async () => {
    const data = (type: number, ...parts: ReadonlyArray<Part>) =>
      atom('data', be32(type), be32(0), ...parts)
    const tags = await readTags(
      file(
        bytes(
          atom('ftyp', 'M4A '),
          atom('mdat', 'sound'),
          atom(
            'moov',
            atom('mvhd', be32(0)),
            atom(
              'udta',
              atom(
                'meta',
                be32(0),
                atom(
                  'ilst',
                  atom('©nam', data(1, 'Song')),
                  atom('©ART', data(1, 'Singer')),
                  atom('covr', data(14, PICTURE)),
                ),
              ),
            ),
          ),
        ),
      ),
      'a.m4a',
    )
    expect(tags).toMatchObject({ title: 'Song', artist: 'Singer' })
    expect(tags.cover?.type).toBe('image/png')
  })

  test("an old MP3's last 128 bytes", async () => {
    const field = (text: string) => bytes(text.padEnd(30, '\0'))
    const tags = await readTags(
      file(
        bytes(
          'x'.repeat(200),
          'TAG',
          field('Song'),
          field('Singer'),
          field('Album'),
          Array.from({ length: 35 }, () => 0),
        ),
      ),
      'a.mp3',
    )
    expect(tags).toMatchObject({
      title: 'Song',
      artist: 'Singer',
      album: 'Album',
    })
  })

  test('no tags, or broken ones: the name', async () => {
    expect(await readTags(file(bytes('noise')), 'Singer - Song.mp3')).toEqual({
      title: 'Song',
      artist: 'Singer',
      album: '',
      tagged: false,
    })
    const broken = bytes('ID3', 3, 0, 0, [127, 127, 127, 127], 'TIT2')
    expect(await readTags(file(broken), 'my_song.mp3')).toMatchObject({
      title: 'my song',
      tagged: false,
    })
    const cut = bytes('fLaC', 4, [0, 1, 0], [255, 255, 255, 255])
    expect(await readTags(file(cut), 'x.flac')).toMatchObject({ title: 'x' })
  })
})

test('a name without its extension', () => {
  expect(titleFromName('Song.v2.mp3')).toBe('Song.v2')
  expect(titleFromName('.mp3')).toBe('Audio')
})

test('a file without a media type is music by its extension', () => {
  expect(musicType({ name: 'a.FLAC', type: '' })).toBe('audio/flac')
  expect(musicType({ name: 'a.mp3', type: 'audio/mpeg' })).toBe('audio/mpeg')
  expect(musicType({ name: 'a.mp3', type: 'text/plain' })).toBe('')
  expect(musicType({ name: 'a.txt', type: '' })).toBe('')
})
