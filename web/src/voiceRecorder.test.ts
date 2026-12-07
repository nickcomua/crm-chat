import { expect, test } from 'vitest'

import { oggOpus } from './voiceRecorder'

// Reads an Ogg file's pages: header type, granule, sequence and packets.
const pages = (bytes: Uint8Array) => {
  const out = []
  let at = 0
  while (at < bytes.length) {
    const view = new DataView(bytes.buffer, bytes.byteOffset + at)
    expect(String.fromCharCode(...bytes.slice(at, at + 4))).toBe('OggS')
    const segments = bytes[at + 26] ?? 0
    const lacing = [...bytes.slice(at + 27, at + 27 + segments)]
    const body = lacing.reduce((sum, value) => sum + value, 0)
    out.push({
      flags: bytes[at + 5],
      granule: Number(view.getBigInt64(6, true)),
      sequence: view.getUint32(18, true),
      first: String.fromCharCode(...bytes.slice(at + 27 + segments, at + 27 + segments + 8)),
      packets: lacing.filter(value => value < 255).length,
    })
    at += 27 + segments + body
  }
  return out
}

test('voice recordings are written as an Ogg Opus file', () => {
  // 120 packets of 20 ms: 2.4 s at 48 kHz.
  const packets = Array.from({ length: 120 }, (_, i) => new Uint8Array(40 + (i % 7)).fill(i))
  const file = pages(oggOpus(packets, 115_200))
  // OpusHead (beginning of stream), OpusTags, then audio pages.
  expect(file[0]).toMatchObject({ flags: 0x02, first: 'OpusHead', sequence: 0, granule: 0 })
  expect(file[1]).toMatchObject({ flags: 0, first: 'OpusTags', sequence: 1 })
  expect(file.slice(2).map(page => page.packets)).toEqual([50, 50, 20])
  expect(file.map(page => page.sequence)).toEqual([0, 1, 2, 3, 4])
  // The last page ends the stream; its granule counts every sample plus
  // the encoder's pre-skip.
  expect(file.at(-1)).toMatchObject({ flags: 0x04, granule: 115_200 + 312 })
})
