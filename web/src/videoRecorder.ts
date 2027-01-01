import * as Effect from 'effect/Effect'
import * as Queue from 'effect/Queue'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Mount } from 'effect/ui'

import { diag, since } from './diag'
import { onWebKitGtk, setSilent, stopTracks } from './webKitGtk'
import { t } from './words'

/*
 * Round video messages, recorded as Telegram's apps make them: a square
 * MPEG-4 video (H.264) with sound, at most a minute, which Telegram shows
 * in a circle. The camera shows in the circle while it records; each frame
 * is cropped to a square on a canvas, and the canvas and the microphone
 * are recorded together.
 */

/** The side of a recorded round video, in pixels (Telegram's apps: 384). */
export const VIDEO_NOTE_SIDE = 384
/** Telegram's limit on a round video message. */
export const VIDEO_NOTE_LIMIT_S = 60
// The still sent with it, for the circle until the video loads: as big as
// Telegram's thumbnails get (and `stillOf` in telegram.ts says).
const STILL_SIDE = 320

// What MediaRecorder may write, best first: Telegram's apps play round
// videos only as MPEG-4 with H.264. AAC sound where the browser has an AAC
// encoder (Android's WebView), else Opus (Chromium on Linux has no AAC
// encoder), else whatever MPEG-4 the browser makes (WebKitGTK).
const FORMATS = [
  'video/mp4;codecs=avc1.42E01E,mp4a.40.2',
  'video/mp4;codecs=avc1.42E01E,opus',
  'video/mp4;codecs=avc1,opus',
  'video/mp4',
] as const

/** The first format this browser records, or undefined: no round videos. */
export const videoNoteFormat = (
  supported: (type: string) => boolean = type =>
    typeof MediaRecorder !== 'undefined' && MediaRecorder.isTypeSupported(type),
): string | undefined => FORMATS.find(type => supported(type))

/** How long the sound may take to stop before the recorder is stopped. */
const QUIET_WITHIN_MS = 500

type RecordableSound = {
  readonly tracks: ReadonlyArray<MediaStreamTrack>
  /** Stops the recorder that records these tracks. */
  readonly stopRecorder: (
    recorder: Pick<MediaRecorder, 'state' | 'stop'>,
  ) => void
  /** Ends the sound, not the microphone, once the recorder is stopped. */
  readonly close: () => void
}

/**
 * The microphone's tracks as this page can record them. WebKitGTK (the
 * Linux app) writes an empty file for a microphone's own track as AAC, and
 * a whole one for the same sound through Web Audio.
 *
 * There the sound stops before the recorder. A recorder that stops lets go
 * of its end of the sound, on the sound's own thread if that is just bringing
 * more. That thread then waits for the page, and the page for it, as it
 * closes the sound: the app stands still for good.
 */
export const recordableSound = (
  tracks: ReadonlyArray<MediaStreamTrack>,
  webKitGtk = onWebKitGtk(),
): RecordableSound => {
  const stop = (recorder: Pick<MediaRecorder, 'state' | 'stop'>) => {
    if (recorder.state !== 'inactive') {
      recorder.stop()
    }
  }
  if (!webKitGtk || tracks.length === 0) {
    return { tracks, stopRecorder: stop, close: () => undefined }
  }
  const context = new AudioContext()
  context.resume().catch(() => undefined)
  const through = context.createMediaStreamDestination()
  context.createMediaStreamSource(new MediaStream([...tracks])).connect(through)
  let quiet: Promise<unknown> | undefined
  const end = () => {
    if (context.state !== 'closed') {
      context.close().catch(() => undefined)
    }
  }
  return {
    tracks: through.stream.getAudioTracks(),
    stopRecorder: recorder => {
      quiet ??= Promise.race([
        context.suspend().catch(() => undefined),
        new Promise(resolve => setTimeout(resolve, QUIET_WITHIN_MS)),
      ])
      quiet = quiet.then(() => stop(recorder))
    },
    close: () => {
      if (quiet === undefined) {
        end()
      } else {
        void quiet.then(end)
      }
    },
  }
}

/** Whether this page can record round video messages at all. */
export const canRecordVideoNotes = (): boolean =>
  typeof navigator !== 'undefined' &&
  typeof navigator.mediaDevices?.getUserMedia === 'function' &&
  typeof HTMLCanvasElement !== 'undefined' &&
  typeof HTMLCanvasElement.prototype.captureStream === 'function' &&
  videoNoteFormat() !== undefined

/**
 * The camera asked for: the front one (`user`) or the back one, square
 * enough for the circle. `strict` insists on that side (a flip), where the
 * first opening takes what the device has.
 */
export const cameraConstraints = (
  front: boolean,
  strict = false,
): MediaTrackConstraints => {
  const side = front ? 'user' : 'environment'
  return {
    facingMode: strict ? { exact: side } : side,
    width: { ideal: 640 },
    height: { ideal: 640 },
  }
}

/** The square in the middle of a `width` × `height` frame. */
export const centreSquare = (width: number, height: number) => {
  const side = Math.min(width, height)
  return {
    x: Math.round((width - side) / 2),
    y: Math.round((height - side) / 2),
    side,
  }
}

/** What the recorder reports. */
export type VideoRecordEvent =
  | { readonly kind: 'tick'; readonly elapsed: number }
  | {
      readonly kind: 'done'
      readonly file: File
      readonly duration: number
      readonly side: number
      readonly still: Blob | undefined
    }
  | { readonly kind: 'failed'; readonly error: string }
  // How many cameras the device has: the flip shows with two or more.
  | { readonly kind: 'cameras'; readonly count: number }
  // Which way the camera now faces, after a flip (or a flip that failed).
  | { readonly kind: 'facing'; readonly front: boolean }

const failure = (error: unknown): string => {
  const name = error instanceof DOMException ? error.name : ''
  return name === 'NotAllowedError'
    ? t('Allow the camera and microphone to record a video message.')
    : name === 'NotFoundError' || name === 'OverconstrainedError'
      ? t('No camera to record a video message with.')
      : t('Could not record a video message here.')
}

/**
 * Records a round video message while its circle is on screen: the
 * camera shows in the circle's `<video>`. `send` turns true to finish and
 * hand over the file; removing the element (Cancel, or leaving the chat)
 * discards the recording. Reports the elapsed time, and finishes by
 * itself at Telegram's minute.
 */
export const RecordVideo = Mount.makeStream(
  'RecordVideo',
  { args: { send: Schema.Boolean, front: Schema.Boolean } },
  (node: HTMLElement, first, changes) =>
    Stream.callback<VideoRecordEvent>(
      Effect.fnUntraced(function* (queue) {
        let camera: MediaStream | undefined
        let recorder: MediaRecorder | undefined
        let sound: RecordableSound | undefined
        let frame: number | undefined
        let startedAt: number | undefined
        let still: Blob | undefined
        let finished = false
        let wanted = first.send
        // The camera that shows (the front one mirrored, as Telegram's
        // apps show and send it), and the one last asked for.
        let front = first.front
        let asked = first.front
        // The circle went (Cancel, another chat) while the camera opened.
        let closed = false
        const canvas = document.createElement('canvas')
        canvas.width = VIDEO_NOTE_SIDE
        canvas.height = VIDEO_NOTE_SIDE
        const context = canvas.getContext('2d')
        const chunks: Array<Blob> = []
        const preview = () => node.querySelector('video')
        const stopCamera = () => {
          if (frame !== undefined) {
            cancelAnimationFrame(frame)
            frame = undefined
          }
          const shown = preview()
          stopTracks(camera?.getTracks() ?? [], shown)
          sound?.close()
          if (shown !== null) {
            shown.srcObject = null
          }
        }
        // Each frame of the camera, cropped to the square in its middle.
        const draw = () => {
          const shown = preview()
          if (shown !== null && context !== null && shown.videoWidth > 0) {
            const { x, y, side } = centreSquare(
              shown.videoWidth,
              shown.videoHeight,
            )
            // The front camera mirrored, as the circle shows it and as
            // Telegram's apps send it; the back one as it is.
            if (front) {
              context.setTransform(-1, 0, 0, 1, VIDEO_NOTE_SIDE, 0)
            } else {
              context.setTransform(1, 0, 0, 1, 0, 0)
            }
            context.drawImage(
              shown,
              x,
              y,
              side,
              side,
              0,
              0,
              VIDEO_NOTE_SIDE,
              VIDEO_NOTE_SIDE,
            )
          }
          frame = requestAnimationFrame(draw)
        }
        const takeStill = () => {
          const small = document.createElement('canvas')
          small.width = STILL_SIDE
          small.height = STILL_SIDE
          small
            .getContext('2d')
            ?.drawImage(canvas, 0, 0, STILL_SIDE, STILL_SIDE)
          small.toBlob(
            blob => {
              still = blob ?? undefined
            },
            'image/jpeg',
            0.82,
          )
        }
        let duration = 0
        let delivered = false
        // What was recorded goes to the page once the recorder has stopped,
        // whether Send stopped it or it stopped by itself (an encoder or a
        // track failing); the camera stops either way.
        const deliver = (current: MediaRecorder) => {
          stopCamera()
          if (delivered || closed) {
            return
          }
          delivered = true
          if (!finished || chunks.length === 0) {
            Queue.offerUnsafe(queue, {
              kind: 'failed',
              error: t('Could not record a video message here.'),
            })
            return
          }
          const type = current.mimeType.split(';')[0] || 'video/mp4'
          diag(
            `video note: ${chunks.length} chunks, ${since(startedAt ?? 0)} ms`,
          )
          Queue.offerUnsafe(queue, {
            kind: 'done',
            file: new File(chunks, `round-${Date.now()}.mp4`, { type }),
            duration,
            side: VIDEO_NOTE_SIDE,
            still,
          })
        }
        const finish = () => {
          if (finished || recorder === undefined || startedAt === undefined) {
            return
          }
          finished = true
          duration = (performance.now() - startedAt) / 1000
          if (recorder.state === 'inactive') {
            deliver(recorder)
          } else {
            sound?.stopRecorder(recorder)
          }
        }
        // First, so it runs however the circle goes, even while the camera
        // is still opening (the setup below can be interrupted then; what
        // it opens after that is closed at once, as `closed` says).
        yield* Effect.addFinalizer(() =>
          Effect.sync(() => {
            closed = true
            if (!finished && recorder !== undefined) {
              sound?.stopRecorder(recorder)
            }
            // Whatever happened, the camera and microphone end with the
            // circle.
            stopCamera()
          }),
        )
        yield* Effect.promise(async () => {
          try {
            const format = videoNoteFormat()
            if (format === undefined) {
              throw new Error('no format')
            }
            camera = await navigator.mediaDevices.getUserMedia({
              video: cameraConstraints(front),
              audio: true,
            })
            // Cancelled while the camera opened: it goes at once.
            if (closed) {
              stopCamera()
              return
            }
            const shown = preview()
            if (shown === null) {
              throw new Error('no preview')
            }
            setSilent(shown, true)
            shown.srcObject = camera
            await shown.play().catch(() => undefined)
            if (shown.videoWidth === 0) {
              // The first frame, or give up after a few seconds.
              await new Promise<void>((resolve, reject) => {
                const timeout = setTimeout(
                  () => reject(new Error('no frames')),
                  5_000,
                )
                shown.addEventListener(
                  'loadeddata',
                  () => {
                    clearTimeout(timeout)
                    resolve()
                  },
                  { once: true },
                )
              })
            }
            if (closed) {
              stopCamera()
              return
            }
            draw()
            // Two cameras or more: the flip shows.
            void navigator.mediaDevices
              .enumerateDevices()
              .then(devices =>
                Queue.offerUnsafe(queue, {
                  kind: 'cameras',
                  count: devices.filter(device => device.kind === 'videoinput')
                    .length,
                }),
              )
              .catch(() => undefined)
            sound = recordableSound(camera.getAudioTracks())
            const output = new MediaStream([
              ...canvas.captureStream(30).getVideoTracks(),
              ...sound.tracks,
            ])
            const made = new MediaRecorder(output, {
              mimeType: format,
              videoBitsPerSecond: 1_000_000,
              audioBitsPerSecond: 64_000,
            })
            made.ondataavailable = event => {
              if (event.data.size > 0) {
                chunks.push(event.data)
              }
            }
            made.onstop = () => deliver(made)
            made.onerror = () => deliver(made)
            made.start(1_000)
            recorder = made
            startedAt = performance.now()
            diag(`video note: recording ${format}`)
            setTimeout(takeStill, 300)
            if (wanted) {
              finish()
            }
          } catch (error) {
            stopCamera()
            Queue.offerUnsafe(queue, {
              kind: 'failed',
              error: failure(error),
            })
          }
        })
        const timer = setInterval(() => {
          if (startedAt === undefined || finished) {
            return
          }
          const elapsed = (performance.now() - startedAt) / 1000
          Queue.offerUnsafe(queue, { kind: 'tick', elapsed })
          if (elapsed >= VIDEO_NOTE_LIMIT_S) {
            finish()
          }
        }, 100)
        yield* Effect.addFinalizer(() =>
          Effect.sync(() => clearInterval(timer)),
        )
        // The other camera, while recording: the recorder records the
        // canvas, so it goes on, and the canvas draws from the new camera.
        // A phone opens one camera at a time, so the old one stops first;
        // the other one failing to open, the old one opens again.
        const flip = async (toFront: boolean) => {
          const current = camera
          if (current === undefined || closed || finished) {
            return
          }
          const audio = current.getAudioTracks()
          stopTracks(current.getVideoTracks(), preview())
          const open = (facing: boolean) =>
            navigator.mediaDevices.getUserMedia({
              video: cameraConstraints(facing, true),
            })
          let facing = toFront
          const opened = await open(toFront).catch(() => {
            facing = !toFront
            return open(!toFront).catch(() => undefined)
          })
          if (opened === undefined) {
            Queue.offerUnsafe(queue, {
              kind: 'failed',
              error: t('The camera stopped.'),
            })
            return
          }
          if (closed || finished) {
            for (const track of opened.getTracks()) {
              track.stop()
            }
            return
          }
          camera = new MediaStream([...opened.getVideoTracks(), ...audio])
          const shown = preview()
          if (shown !== null) {
            shown.srcObject = camera
            await shown.play().catch(() => undefined)
          }
          front = facing
          Queue.offerUnsafe(queue, { kind: 'facing', front: facing })
        }
        yield* Stream.runForEach(changes, next =>
          Effect.sync(() => {
            wanted = next.send
            if (next.send) {
              finish()
            }
            if (next.front !== asked) {
              asked = next.front
              void flip(next.front)
            }
          }),
        ).pipe(Effect.forkScoped)
      }),
    ),
)
