import * as Effect from 'effect/Effect'
import * as Queue from 'effect/Queue'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Mount } from 'effect/ui'

import { diag, since } from './diag'
import { t } from './words'

/*
 * Voice messages, recorded the way Telegram stores them: Opus in an Ogg
 * file, mono, 48 kHz. Firefox records that natively (MediaRecorder);
 * Chromium records only WebM, which Telegram apps do not play as a voice
 * message, so there the microphone is encoded with WebCodecs' Opus encoder
 * and the packets are written into an Ogg file here.
 */

/** What recording needs of the microphone's track. */
type Microphone = Pick<MediaStreamTrack, 'getSettings' | 'stop'>

// Chromium's stream-to-frames reader; not yet in TypeScript's DOM types.
declare class MediaStreamTrackProcessor {
  constructor(init: {
    readonly track: Microphone
    readonly maxBufferSize?: number
  })
  readonly readable: ReadableStream<AudioData>
}

const SAMPLE_RATE = 48_000
// Samples libopus adds at the start; players skip them (RFC 7845).
const PRE_SKIP = 312
// Opus packets per Ogg page: about a second of audio at 20 ms a packet.
const PACKETS_PER_PAGE = 50

const CRC_TABLE = (() => {
  const table = new Uint32Array(256)
  for (let index = 0; index < 256; index += 1) {
    let crc = index << 24
    for (let bit = 0; bit < 8; bit += 1) {
      crc = crc & 0x80000000 ? (crc << 1) ^ 0x04c11db7 : crc << 1
    }
    table[index] = crc >>> 0
  }
  return table
})()

/** Ogg's CRC-32: polynomial 0x04c11db7, not reflected, starting at 0. */
const oggCrc = (bytes: Uint8Array): number => {
  let crc = 0
  for (const byte of bytes) {
    crc = ((crc << 8) ^ (CRC_TABLE[((crc >>> 24) ^ byte) & 0xff] ?? 0)) >>> 0
  }
  return crc
}

/** One Ogg page holding `packets`, each complete (RFC 3533). */
const oggPage = (
  packets: ReadonlyArray<Uint8Array>,
  granule: bigint,
  sequence: number,
  flags: number,
): Uint8Array => {
  const lacing: Array<number> = []
  for (const packet of packets) {
    let left = packet.length
    while (left >= 255) {
      lacing.push(255)
      left -= 255
    }
    lacing.push(left)
  }
  const bodyLength = packets.reduce((sum, packet) => sum + packet.length, 0)
  const page = new Uint8Array(27 + lacing.length + bodyLength)
  const view = new DataView(page.buffer)
  page.set([0x4f, 0x67, 0x67, 0x53]) // "OggS"
  page[4] = 0 // version
  page[5] = flags
  view.setBigInt64(6, granule, true)
  view.setUint32(14, 0x63726d63, true) // stream serial: "cmrc"
  view.setUint32(18, sequence, true)
  view.setUint32(22, 0, true) // CRC, filled below
  page[26] = lacing.length
  page.set(lacing, 27)
  let at = 27 + lacing.length
  for (const packet of packets) {
    page.set(packet, at)
    at += packet.length
  }
  view.setUint32(22, oggCrc(page), true)
  return page
}

const ascii = (text: string) => Uint8Array.from(text, c => c.charCodeAt(0))

/** An Ogg Opus file from mono 48 kHz Opus packets and their total samples. */
export const oggOpus = (
  packets: ReadonlyArray<Uint8Array>,
  samples: number,
): Uint8Array<ArrayBuffer> => {
  const head = new Uint8Array(19)
  const headView = new DataView(head.buffer)
  head.set(ascii('OpusHead'))
  head[8] = 1 // version
  head[9] = 1 // channels
  headView.setUint16(10, PRE_SKIP, true)
  headView.setUint32(12, SAMPLE_RATE, true)
  headView.setInt16(16, 0, true) // output gain
  head[18] = 0 // mapping family
  const vendor = ascii('crm-chat')
  const tags = new Uint8Array(8 + 4 + vendor.length + 4)
  const tagsView = new DataView(tags.buffer)
  tags.set(ascii('OpusTags'))
  tagsView.setUint32(8, vendor.length, true)
  tags.set(vendor, 12)
  tagsView.setUint32(12 + vendor.length, 0, true)
  const pages = [oggPage([head], 0n, 0, 0x02), oggPage([tags], 0n, 1, 0)]
  const perPacket = packets.length === 0 ? 0 : samples / packets.length
  for (let start = 0; start < packets.length; start += PACKETS_PER_PAGE) {
    const group = packets.slice(start, start + PACKETS_PER_PAGE)
    const last = start + PACKETS_PER_PAGE >= packets.length
    const granule = BigInt(
      Math.round(PRE_SKIP + perPacket * (start + group.length)),
    )
    pages.push(oggPage(group, granule, pages.length, last ? 0x04 : 0))
  }
  const file = new Uint8Array(pages.reduce((sum, page) => sum + page.length, 0))
  let at = 0
  for (const page of pages) {
    file.set(page, at)
    at += page.length
  }
  return file
}

/** What the recorder reports while it records, and at the end. */
export type RecordEvent =
  | { readonly kind: 'level'; readonly elapsed: number; readonly level: number }
  | {
      readonly kind: 'done'
      readonly file: File
      readonly duration: number
      // Telegram's waveform: 100 loudness samples, 0–31.
      readonly waveform: ReadonlyArray<number>
    }
  | { readonly kind: 'failed'; readonly error: string }

type Recording = {
  readonly finish: () => Promise<{ file: Blob; duration: number }>
  readonly stop: () => void
}

/**
 * Waits for `work` at most `ms`. Stopping a phone's microphone can take
 * its time to end the stream; what was recorded by then is the recording.
 */
const within = (ms: number, work: Promise<unknown>): Promise<unknown> =>
  Promise.race([work, new Promise(resolve => setTimeout(resolve, ms))])

// Telegram clients send 100 samples for a voice note's waveform.
const WAVEFORM_SAMPLES = 100

/**
 * A voice note's waveform from the loudness peaks measured while it
 * recorded: the peak of each of 100 slices, scaled so the loudest is 31.
 */
export const waveformOf = (peaks: ReadonlyArray<number>): Array<number> => {
  if (peaks.length === 0) {
    return []
  }
  const slice = peaks.length / WAVEFORM_SAMPLES
  const slices = Array.from({ length: WAVEFORM_SAMPLES }, (_, index) => {
    let peak = 0
    const end = Math.max(
      Math.floor((index + 1) * slice),
      Math.floor(index * slice) + 1,
    )
    for (
      let at = Math.floor(index * slice);
      at < Math.min(end, peaks.length);
      at += 1
    ) {
      peak = Math.max(peak, peaks[at] ?? 0)
    }
    return peak
  })
  const loudest = Math.max(...slices, 1e-6)
  return slices.map(peak => Math.round((peak / loudest) * 31))
}

// The microphone's blocks (10 ms each) that wait for a busy page to read
// them. Chromium keeps ten unless told: a page busy for longer lost the rest,
// words out of the middle of the message.
const BLOCKS_WAITING = 1_000

/** Chromium: WebCodecs' Opus encoder, written into Ogg here. */
export const encodeWithWebCodecs = (
  track: Microphone,
  onLevel: (level: number) => void,
): Recording => {
  const packets: Array<Uint8Array> = []
  let samples = 0
  const settings = track.getSettings()
  diag(
    `voice: recording with WebCodecs, microphone ${settings.sampleRate ?? '?'} Hz, ${settings.channelCount ?? '?'} ch`,
  )
  const encoder = new AudioEncoder({
    output: chunk => {
      const packet = new Uint8Array(chunk.byteLength)
      chunk.copyTo(packet)
      packets.push(packet)
    },
    error: error => diag(`voice: the encoder failed: ${error.name}`),
  })
  encoder.configure({
    codec: 'opus',
    sampleRate: SAMPLE_RATE,
    numberOfChannels: 1,
    bitrate: 32_000,
  })
  const processor = new MediaStreamTrackProcessor({
    track,
    maxBufferSize: BLOCKS_WAITING,
  })
  const reader = processor.readable.getReader()
  let running = true
  const pump = (async () => {
    while (running) {
      const { value, done } = await reader.read()
      if (done || value === undefined) {
        break
      }
      // Loudness for the live waveform: the peak of this block.
      const frame = new Float32Array(value.numberOfFrames)
      value.copyTo(frame, { planeIndex: 0, format: 'f32-planar' })
      let peak = 0
      for (const sample of frame) {
        peak = Math.max(peak, Math.abs(sample))
      }
      onLevel(peak)
      samples += Math.round(
        (value.numberOfFrames * SAMPLE_RATE) / value.sampleRate,
      )
      encoder.encode(value)
      value.close()
    }
  })()
  return {
    finish: async () => {
      const start = performance.now()
      // What was said before the tap and still waits is part of the message;
      // stopping the track throws it away. It is read far faster than it was
      // said, so once no more comes than is being said, that was all.
      while (since(start) < 1_000) {
        const [read, at] = [samples, performance.now()]
        await new Promise(resolve => setTimeout(resolve, 20))
        const said = ((performance.now() - at) * SAMPLE_RATE) / 1_000
        if (samples - read <= 2 * said) {
          break
        }
      }
      running = false
      track.stop()
      await within(
        300,
        reader.cancel().catch(() => undefined),
      )
      const cancelled = since(start)
      await within(
        300,
        pump.catch(() => undefined),
      )
      const drained = since(start)
      await within(
        1_000,
        encoder.flush().catch(() => undefined),
      )
      if (encoder.state !== 'closed') {
        encoder.close()
      }
      const bytes = oggOpus(packets, samples)
      diag(
        `voice: stopped in ${since(start)} ms (cancel ${cancelled}, reader ${drained}), ${packets.length} packets, ${bytes.length} bytes`,
      )
      return {
        file: new Blob([bytes], { type: 'audio/ogg' }),
        duration: samples / SAMPLE_RATE,
      }
    },
    stop: () => {
      running = false
      track.stop()
      reader.cancel().catch(() => undefined)
      if (encoder.state !== 'closed') {
        encoder.close()
      }
    },
  }
}

/** Firefox: the browser records Ogg Opus itself. */
const recordOgg = (
  stream: MediaStream,
  onLevel: (level: number) => void,
  onStart: () => void,
): Recording => {
  const recorder = new MediaRecorder(stream, {
    mimeType: 'audio/ogg;codecs=opus',
  })
  const chunks: Array<Blob> = []
  recorder.ondataavailable = event => chunks.push(event.data)
  const context = new AudioContext()
  const analyser = context.createAnalyser()
  context.createMediaStreamSource(stream).connect(analyser)
  const buffer = new Float32Array(analyser.fftSize)
  const timer = setInterval(() => {
    analyser.getFloatTimeDomainData(buffer)
    onLevel(
      buffer.reduce((peak, sample) => Math.max(peak, Math.abs(sample)), 0),
    )
  }, 100)
  let started = performance.now()
  recorder.onstart = () => {
    started = performance.now()
    onStart()
  }
  diag('voice: recording with MediaRecorder')
  recorder.start(250)
  const end = () => {
    clearInterval(timer)
    context.close().catch(() => undefined)
    for (const track of stream.getTracks()) {
      track.stop()
    }
  }
  return {
    finish: () =>
      new Promise(resolve => {
        let ended = false
        const stopping = performance.now()
        const done = () => {
          if (ended) {
            return
          }
          ended = true
          diag(`voice: stopped in ${since(stopping)} ms`)
          end()
          resolve({
            file: new Blob(chunks, { type: 'audio/ogg' }),
            duration: (performance.now() - started) / 1000,
          })
        }
        recorder.onstop = done
        recorder.stop()
        // The last chunk comes with `stop`; don't wait long for it.
        setTimeout(done, 1_500)
      }),
    stop: () => {
      if (recorder.state !== 'inactive') {
        recorder.stop()
      }
      end()
    },
  }
}

/**
 * Records a voice message while its bar is on screen. `send` turns true to
 * finish and hand over the file; removing the element (Cancel, or leaving
 * the chat) discards the recording. Reports the elapsed time and the
 * microphone's level as it goes.
 */
export const RecordVoice = Mount.makeStream(
  'RecordVoice',
  { args: { send: Schema.Boolean } },
  (_node: HTMLElement, first, changes) =>
    Stream.callback<RecordEvent>(
      Effect.fnUntraced(function* (queue) {
        const mounted = performance.now()
        // When the microphone's first sound came. A microphone can take
        // seconds to open; counting them told the person to speak while
        // nothing was recorded.
        let started: number | undefined
        const onStart = () => {
          if (started === undefined) {
            started = performance.now()
            diag(`voice: the microphone took ${since(mounted)} ms`)
          }
        }
        let asked = first.send
        let level = 0
        // Every block's peak, for the waveform sent with the message.
        const peaks: Array<number> = []
        let recording: Recording | undefined
        let finished = false
        // The loudest the microphone was since the last report, so a short
        // syllable between two reports still shows.
        const report = () => {
          Queue.offerUnsafe(queue, {
            kind: 'level',
            elapsed:
              started === undefined ? 0 : (performance.now() - started) / 1000,
            level,
          })
          level = 0
        }
        const finish = () => {
          if (finished || recording === undefined) {
            return
          }
          finished = true
          diag(
            `voice: send tapped after ${since(started ?? mounted)} ms of recording`,
          )
          const current = recording
          current
            .finish()
            .then(({ file, duration }) =>
              Queue.offerUnsafe(queue, {
                kind: 'done',
                file: new File([file], `voice-${Date.now()}.ogg`, {
                  type: 'audio/ogg',
                }),
                duration,
                waveform: waveformOf(peaks),
              }),
            )
            .catch(() =>
              Queue.offerUnsafe(queue, {
                kind: 'failed',
                error: t('Could not finish the recording.'),
              }),
            )
        }
        yield* Effect.acquireRelease(
          Effect.promise(async () => {
            try {
              const stream = await navigator.mediaDevices.getUserMedia({
                audio: true,
              })
              const [track] = stream.getAudioTracks()
              if (track === undefined) {
                throw new Error('no microphone')
              }
              const onLevel = (peak: number) => {
                if (started === undefined) {
                  return
                }
                level = Math.max(level, peak)
                peaks.push(peak)
              }
              recording =
                typeof MediaRecorder !== 'undefined' &&
                MediaRecorder.isTypeSupported('audio/ogg;codecs=opus')
                  ? recordOgg(stream, onLevel, onStart)
                  : encodeWithWebCodecs(track, peak => {
                      onStart()
                      onLevel(peak)
                    })
              // Send may have come before the microphone.
              if (asked) {
                finish()
              }
            } catch (error) {
              const denied =
                error instanceof DOMException &&
                error.name === 'NotAllowedError'
              Queue.offerUnsafe(queue, {
                kind: 'failed',
                error: denied
                  ? t('Allow the microphone to record a voice message.')
                  : t('No microphone to record with.'),
              })
            }
          }),
          () =>
            Effect.sync(() => {
              if (!finished) {
                recording?.stop()
              }
            }),
        )
        const timer = setInterval(report, 100)
        yield* Effect.addFinalizer(() =>
          Effect.sync(() => clearInterval(timer)),
        )
        yield* Stream.runForEach(changes, ({ send }) =>
          Effect.sync(() => {
            asked = send
            if (send) {
              finish()
            }
          }),
        ).pipe(Effect.forkScoped)
      }),
    ),
)
