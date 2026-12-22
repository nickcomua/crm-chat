import { expect, test, vi } from 'vitest'

import { centreSquare, recordableSound, videoNoteFormat } from './videoRecorder'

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
  // No encoder named: the browser's own MPEG-4.
  expect(videoNoteFormat(offers('video/mp4'))).toBe('video/mp4')
  // WebM only: Telegram's apps would not play it as a round video.
  expect(videoNoteFormat(offers('video/webm;codecs=vp9,opus'))).toBeUndefined()
})

test("a frame's middle square is what the circle shows", () => {
  expect(centreSquare(640, 480)).toEqual({ x: 80, y: 0, side: 480 })
  expect(centreSquare(480, 640)).toEqual({ x: 0, y: 80, side: 480 })
  expect(centreSquare(400, 400)).toEqual({ x: 0, y: 0, side: 400 })
})

test('the Linux app records the microphone through Web Audio, others record it as it is', async () => {
  const microphone: MediaStreamTrack = Object.create(null)
  const through: MediaStreamTrack = Object.create(null)
  const order: Array<string> = []
  const close = vi.fn(async () => void order.push('closed'))
  const suspend = vi.fn(async () => void order.push('quiet'))
  const recorder = () => {
    const made: { state: RecordingState; stop: () => void } = {
      state: 'recording',
      stop: () => {
        made.state = 'inactive'
        order.push('stopped')
      },
    }
    return made
  }
  const connect = vi.fn()
  vi.stubGlobal(
    'MediaStream',
    class {
      constructor(readonly tracks: ReadonlyArray<MediaStreamTrack>) {}
    },
  )
  vi.stubGlobal(
    'AudioContext',
    class {
      state = 'running'
      close = close
      suspend = suspend
      resume = () => Promise.resolve()
      createMediaStreamDestination = () => ({
        stream: { getAudioTracks: () => [through] },
      })
      createMediaStreamSource = () => ({ connect })
    },
  )
  try {
    const plain = recordableSound([microphone], false)
    expect(plain.tracks).toEqual([microphone])
    plain.stopRecorder(recorder())
    plain.close()
    expect(order.splice(0)).toEqual(['stopped'])
    // A camera without a microphone has no sound to pass on.
    expect(recordableSound([], true).tracks).toEqual([])
    expect(connect).not.toHaveBeenCalled()
    const sound = recordableSound([microphone], true)
    expect(sound.tracks[0]).toBe(through)
    expect(connect).toHaveBeenCalledOnce()
    sound.close()
    expect(close).toHaveBeenCalledOnce()
    // The sound stops before the recorder, however often that is asked for,
    // and closes after it.
    order.length = 0
    const again = recordableSound([microphone], true)
    const made = recorder()
    again.stopRecorder(made)
    again.stopRecorder(made)
    again.close()
    expect(made.state).toBe('recording')
    await vi.waitFor(() =>
      expect(order).toEqual(['quiet', 'stopped', 'closed']),
    )
    expect(suspend).toHaveBeenCalledOnce()
  } finally {
    vi.unstubAllGlobals()
  }
})
