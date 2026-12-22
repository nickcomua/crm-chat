import { afterEach, expect, test, vi } from 'vitest'

import { encodeWithWebCodecs, oggOpus, waveformOf } from './voiceRecorder'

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
      first: String.fromCharCode(
        ...bytes.slice(at + 27 + segments, at + 27 + segments + 8),
      ),
      packets: lacing.filter(value => value < 255).length,
    })
    at += 27 + segments + body
  }
  return out
}

test('voice recordings are written as an Ogg Opus file', () => {
  // 120 packets of 20 ms: 2.4 s at 48 kHz.
  const packets = Array.from({ length: 120 }, (_, i) =>
    new Uint8Array(40 + (i % 7)).fill(i),
  )
  const file = pages(oggOpus(packets, 115_200))
  // OpusHead (beginning of stream), OpusTags, then audio pages.
  expect(file[0]).toMatchObject({
    flags: 0x02,
    first: 'OpusHead',
    sequence: 0,
    granule: 0,
  })
  expect(file[1]).toMatchObject({ flags: 0, first: 'OpusTags', sequence: 1 })
  expect(file.slice(2).map(page => page.packets)).toEqual([50, 50, 20])
  expect(file.map(page => page.sequence)).toEqual([0, 1, 2, 3, 4])
  // The last page ends the stream; its granule counts every sample plus
  // the encoder's pre-skip.
  expect(file.at(-1)).toMatchObject({ flags: 0x04, granule: 115_200 + 312 })
})

test("a recording's waveform is 100 samples scaled to 31", () => {
  const peaks = Array.from({ length: 1000 }, (_, index) =>
    index < 500 ? 0.1 : 0.4,
  )
  const waveform = waveformOf(peaks)
  expect(waveform).toHaveLength(100)
  expect(Math.max(...waveform)).toBe(31)
  expect(waveform[0]).toBe(8)
  expect(waveformOf([])).toEqual([])
  // Fewer peaks than samples still fill all 100.
  expect(waveformOf([0.5, 1])).toHaveLength(100)
})

afterEach(() => {
  vi.unstubAllGlobals()
})

test('a page too busy to read the microphone loses nothing of what was said', async () => {
  // Chromium's reader of a track: it keeps the newest blocks nobody has read
  // yet, ten unless told, and drops them all when the track stops.
  const kept = { size: 0, blocks: 0 }
  class Processor {
    readonly readable: ReadableStream<unknown>
    constructor({ maxBufferSize = 10 }: { maxBufferSize?: number }) {
      kept.size = maxBufferSize
      this.readable = new ReadableStream(
        {
          pull: async controller => {
            while (kept.blocks === 0) {
              await new Promise(resolve => setTimeout(resolve, 1))
            }
            kept.blocks -= 1
            controller.enqueue({
              numberOfFrames: 480,
              sampleRate: 48_000,
              copyTo: () => undefined,
              close: () => undefined,
            })
          },
        },
        { highWaterMark: 0 },
      )
    }
  }
  vi.stubGlobal('MediaStreamTrackProcessor', Processor)
  vi.stubGlobal(
    'AudioEncoder',
    class {
      state = 'configured'
      configure() {}
      encode() {}
      flush = () => Promise.resolve()
      close() {
        this.state = 'closed'
      }
    },
  )
  const track = {
    getSettings: () => ({}),
    stop: () => {
      kept.blocks = 0
    },
  }
  const recording = encodeWithWebCodecs(track, () => {})
  // 3 s are said while the page does something else, and Send is tapped.
  for (let block = 0; block < 300; block += 1) {
    kept.blocks = Math.min(kept.size, kept.blocks + 1)
  }
  expect((await recording.finish()).duration).toBe(3)
})
