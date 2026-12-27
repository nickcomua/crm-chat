/** The dialog, the webcam and the updates of `camera.ts`. */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Queue from 'effect/Queue'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { type Component, Mount } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import type { CameraState } from './camera'
import { durationLabel } from './chatFace'
import { cameraIcon, switchCameraIcon, videoIcon } from './icons'
import type { Model } from './main'
import { Message } from './message'
import { recordableSound, videoNoteFormat } from './videoRecorder'
import { setSilent, silent, stopTracks } from './webKitGtk'
import { t } from './words'

type Step = Component.Step<Model, Message, never>
type Open = Option.Option.Value<typeof CameraState.Type>

/** What the webcam reports. */
export type CameraEvent =
  | {
      readonly kind: 'ready'
      readonly cameras: number
      readonly records: boolean
    }
  | { readonly kind: 'failed'; readonly error: string }
  | { readonly kind: 'tick'; readonly elapsed: number }
  | { readonly kind: 'took'; readonly file: File }

/** What went wrong with the camera, for the person. */
export const cameraFailure = (error: unknown): string => {
  const name = error instanceof DOMException ? error.name : ''
  return name === 'NotAllowedError'
    ? t('Allow the camera to take a photo.')
    : name === 'NotFoundError' || name === 'OverconstrainedError'
      ? t('No camera found.')
      : name === 'NotReadableError'
        ? t('Another app is using the camera.')
        : t('Could not open the camera.')
}

/** Whether this page records videos. */
const canRecord = (): boolean => videoNoteFormat() !== undefined

const fileName = (kind: string, extension: string): string => {
  const now = new Date()
  const two = (value: number) => String(value).padStart(2, '0')
  return `${kind}_${now.getFullYear()}${two(now.getMonth() + 1)}${two(now.getDate())}_${two(now.getHours())}${two(now.getMinutes())}${two(now.getSeconds())}.${extension}`
}

/**
 * Shows the webcam in this element's `<video>` and takes from it: a photo
 * each time `shots` grows, a video while `recording`. The camera goes off
 * when the element leaves the page.
 */
export const Webcam = Mount.makeStream(
  'Webcam',
  {
    args: {
      front: Schema.Boolean,
      shots: Schema.Number,
      recording: Schema.Boolean,
    },
  },
  (node: HTMLElement, first, changes) =>
    Stream.callback<CameraEvent>(
      Effect.fnUntraced(function* (queue) {
        let camera: MediaStream | undefined
        let recorder: MediaRecorder | undefined
        let sound: ReturnType<typeof recordableSound> | undefined
        let startedAt = 0
        let closed = false
        // Counts the openings: only the newest one's camera is kept.
        let opening = 0
        let current = first
        const send = (event: CameraEvent) => {
          Queue.offerUnsafe(queue, event)
        }
        const fail = (error: unknown) =>
          send({ kind: 'failed', error: cameraFailure(error) })
        const off = (stream: MediaStream | undefined) =>
          stopTracks(
            stream?.getTracks() ?? [],
            // One that opened too late never showed.
            stream === camera ? node.querySelector('video') : null,
          )
        yield* Effect.addFinalizer(() =>
          Effect.sync(() => {
            closed = true
            if (recorder?.state === 'recording') {
              // Closed while recording: what was recorded is dropped.
              recorder.onstop = null
              sound?.stopRecorder(recorder)
            }
            sound?.close()
            off(camera)
          }),
        )
        const open = async (front: boolean) => {
          opening += 1
          const mine = opening
          // A phone opens one camera at a time.
          off(camera)
          const records = canRecord()
          const video = {
            facingMode: front ? 'user' : 'environment',
            width: { ideal: 1920 },
            height: { ideal: 1080 },
          }
          const opened = await navigator.mediaDevices
            .getUserMedia({ video, audio: records })
            // No microphone, or not allowed: photos and silent videos.
            .catch((error: unknown) => {
              if (!records) {
                throw error
              }
              return navigator.mediaDevices.getUserMedia({ video })
            })
          if (closed || mine !== opening) {
            off(opened)
            return
          }
          camera = opened
          const shown = node.querySelector('video')
          if (shown !== null) {
            setSilent(shown, true)
            shown.srcObject = opened
            await shown.play().catch(() => undefined)
          }
          const devices = await navigator.mediaDevices
            .enumerateDevices()
            .catch(() => [])
          send({
            kind: 'ready',
            cameras: devices.filter(device => device.kind === 'videoinput')
              .length,
            records,
          })
        }
        const shoot = () => {
          const shown = node.querySelector('video')
          if (shown === null || shown.videoWidth === 0) {
            return
          }
          const canvas = document.createElement('canvas')
          canvas.width = shown.videoWidth
          canvas.height = shown.videoHeight
          canvas.getContext('2d')?.drawImage(shown, 0, 0)
          canvas.toBlob(
            blob => {
              if (blob === null) {
                fail(undefined)
              } else {
                send({
                  kind: 'took',
                  file: new File([blob], fileName('IMG', 'jpg'), {
                    type: 'image/jpeg',
                  }),
                })
              }
            },
            'image/jpeg',
            0.92,
          )
        }
        const record = () => {
          const format = videoNoteFormat()
          if (camera === undefined || format === undefined) {
            return
          }
          const chunks: Array<Blob> = []
          const recorded = recordableSound(camera.getAudioTracks())
          sound = recorded
          const output = new MediaStream([
            ...camera.getVideoTracks(),
            ...recorded.tracks,
          ])
          const made = new MediaRecorder(output, {
            mimeType: format,
            videoBitsPerSecond: 4_000_000,
          })
          made.ondataavailable = event => {
            if (event.data.size > 0) {
              chunks.push(event.data)
            }
          }
          made.onstop = () => {
            recorded.close()
            send(
              chunks.length === 0
                ? { kind: 'failed', error: t('Could not record a video.') }
                : {
                    kind: 'took',
                    file: new File(chunks, fileName('VID', 'mp4'), {
                      type: 'video/mp4',
                    }),
                  },
            )
          }
          made.start(1_000)
          recorder = made
          startedAt = performance.now()
        }
        const apply = (args: typeof first) => {
          const before = current
          current = args
          try {
            if (args.front !== before.front) {
              open(args.front).catch(fail)
            }
            if (args.shots !== before.shots) {
              shoot()
            }
            if (args.recording && !before.recording) {
              record()
            } else if (!args.recording && recorder?.state === 'recording') {
              sound?.stopRecorder(recorder)
            }
          } catch (error) {
            fail(error)
          }
        }
        const timer = setInterval(() => {
          if (recorder?.state === 'recording') {
            send({
              kind: 'tick',
              elapsed: (performance.now() - startedAt) / 1000,
            })
          }
        }, 250)
        yield* Effect.addFinalizer(() =>
          Effect.sync(() => clearInterval(timer)),
        )
        if (typeof navigator.mediaDevices?.getUserMedia === 'function') {
          open(first.front).catch(fail)
        } else {
          fail(undefined)
        }
        yield* Stream.runForEach(changes, args =>
          Effect.sync(() => apply(args)),
        ).pipe(Effect.forkScoped)
      }),
    ),
)

const change = ($: Step, next: (open: Open) => Open): Step =>
  $.evolve({ camera: open => Option.map(open, next) })

/** The attach menu's Camera, for the open chat. */
export const openCamera = ($: Step): Step =>
  $.evolve({
    camera: Option.map($.model.maybeOpenChatId, chatId => ({
      chatId,
      ready: false,
      records: false,
      cameras: 0,
      // A phone's browser starts with the camera on its back.
      front: false,
      shots: 0,
      recording: false,
      elapsed: 0,
      error: '',
    })),
  })

/**
 * The page's updates for the camera. `took` hands a photo or video to the
 * preview (`ChoseAttachment` in main.ts).
 */
export const cameraUpdates = (
  took: ($: Step, files: ReadonlyArray<File>) => Step,
) => ({
  ClosedCamera: ($: Step): Step => $.evolve({ camera: Option.none() }),
  OpenedCamera: (
    $: Step,
    {
      cameras,
      records,
    }: { readonly cameras: number; readonly records: boolean },
  ): Step => change($, open => ({ ...open, ready: true, cameras, records })),
  FailedCamera: ($: Step, { error }: { readonly error: string }): Step =>
    change($, open => ({ ...open, error, ready: false, recording: false })),
  ClickedShutter: ($: Step): Step =>
    change($, open => ({ ...open, shots: open.shots + 1 })),
  ClickedRecordVideo: ($: Step): Step =>
    change($, open => ({ ...open, recording: !open.recording, elapsed: 0 })),
  ClickedSwitchCamera: ($: Step): Step =>
    change($, open => ({ ...open, front: !open.front, ready: false })),
  TickedCamera: ($: Step, { elapsed }: { readonly elapsed: number }): Step =>
    change($, open => ({ ...open, elapsed })),
  TookMedia: ($: Step, { file }: { readonly file: File }): Step =>
    // Closed while the picture was made: it is not wanted any more.
    Option.isNone($.model.camera)
      ? $
      : took($.evolve({ camera: Option.none() }), [file]),
})

/** What Android's Back closes: the camera. */
export const cameraBack = (model: Model): Option.Option<Message> =>
  Option.map(model.camera, () => Message.ClosedCamera())

const roundButton =
  'flex cursor-pointer items-center justify-center rounded-tg-round border-0 p-0 text-white disabled:cursor-default disabled:opacity-40'

/** The webcam, with the shutter, Record and the camera switch. */
const webcam = (camera: Open, h: Html.H<Message>) =>
  h.div
    .key('webcam')
    .class('relative flex min-h-[12rem] items-center justify-center bg-black')
    .onMount(
      Webcam({
        front: camera.front,
        shots: camera.shots,
        recording: camera.recording,
      }).pipe(
        Mount.map(event =>
          event.kind === 'ready'
            ? Message.OpenedCamera({
                cameras: event.cameras,
                records: event.records,
              })
            : event.kind === 'failed'
              ? Message.FailedCamera({ error: event.error })
              : event.kind === 'tick'
                ? Message.TickedCamera({ elapsed: event.elapsed })
                : Message.TookMedia({ file: event.file }),
        ),
      ),
    )
    .children(
      h.video
        .key('view')
        // As a mirror shows it; what is sent is not mirrored.
        .class(`max-h-[60dvh] w-full ${camera.front ? '-scale-x-100' : ''}`)
        .attrs({ playsinline: '', autoplay: '', 'aria-label': t('Camera') })
        .prop('muted', silent().muted)
        .prop('volume', silent().volume),
      camera.error === ''
        ? null
        : h.p
            .key('error')
            .class('absolute m-0 px-6 text-center text-[15px] text-white')
            .attr('role', 'alert')
            .children(camera.error),
      camera.recording
        ? h.span
            .key('time')
            .class(
              'absolute top-3 rounded-tg-pill bg-black/55 px-3 py-1 text-[13px] text-white',
            )
            .children(durationLabel(camera.elapsed))
        : null,
      h.div
        .key('buttons')
        .class('absolute bottom-4 flex items-center gap-5')
        .children(
          camera.records
            ? h.button
                .key('record')
                .class(
                  `${roundButton} size-12 ${camera.recording ? 'bg-tg-danger' : 'bg-black/55 hover:bg-black/70'}`,
                )
                .attrs({
                  type: 'button',
                  'aria-label': camera.recording
                    ? t('Stop recording')
                    : t('Record a video'),
                })
                .disabled(!camera.ready)
                .on('click', Message.ClickedRecordVideo())
                .children(
                  camera.recording
                    ? h.span.class('size-4 rounded-[3px] bg-white')
                    : videoIcon(h),
                )
            : null,
          h.button
            .key('shutter')
            .class(
              `${roundButton} size-16 border-4 border-white bg-white/30 hover:bg-white/50`,
            )
            .attrs({ type: 'button', 'aria-label': t('Take a photo') })
            .disabled(!camera.ready || camera.recording)
            .on('click', Message.ClickedShutter()),
          camera.cameras > 1
            ? h.button
                .key('switch')
                .class(`${roundButton} size-12 bg-black/55 hover:bg-black/70`)
                .attrs({ type: 'button', 'aria-label': t('Switch camera') })
                .disabled(!camera.ready || camera.recording)
                .on('click', Message.ClickedSwitchCamera())
                .children(switchCameraIcon(h))
            : null,
        ),
    )

/** The Android app: which of the phone's two cameras apps to open. */
const phoneCamera = (h: Html.H<Message>) =>
  h.div
    .key('phone')
    .class('flex gap-2 p-4')
    .children(
      ...(
        [
          [t('Take a photo'), 'image/*', cameraIcon(h)],
          [t('Record a video'), 'video/*', videoIcon(h)],
        ] as const
      ).map(([label, accept, icon]) =>
        h.label
          .key(accept)
          .class(
            'flex flex-1 cursor-pointer flex-col items-center gap-2 rounded-tg-card bg-tg-hover px-3 py-5 text-center text-[14px] font-medium',
          )
          .children(
            h.span.class('flex text-tg-primary').children(icon),
            h.span.children(label),
            h.input
              .class('sr-only')
              .attrs({
                type: 'file',
                'aria-label': label,
                accept,
                capture: 'environment',
              })
              .on('change', ({ files }) => Message.ChoseAttachment({ files })),
          ),
      ),
    )

export const cameraDialog = (model: Model, h: Html.H<Message>) => {
  const camera = Option.getOrUndefined(model.camera)
  if (
    camera === undefined ||
    !Option.contains(model.maybeOpenChatId, camera.chatId)
  ) {
    return null
  }
  return h.div
    .class(
      'fixed inset-0 z-100 flex items-center justify-center bg-black/45 p-4',
    )
    .children(
      h.div
        .class(
          'tg-camera animate-menu-in w-full max-w-[34rem] overflow-hidden rounded-tg-panel bg-tg-panel text-tg-text shadow-tg-panel',
        )
        .attrs({
          role: 'dialog',
          'aria-modal': 'true',
          'aria-label': t('Camera'),
        })
        .children(
          model.androidApp ? phoneCamera(h) : webcam(camera, h),
          h.div
            .class('flex justify-end p-2')
            .children(
              h.button
                .class(
                  'cursor-pointer rounded-tg-button border-0 bg-transparent px-3 py-2 text-[14px] font-semibold case-tg-action text-tg-primary hover:bg-tg-hover',
                )
                .attrs({ type: 'button' })
                .on('click', Message.ClosedCamera())
                .children(t('Cancel')),
            ),
        ),
    )
}
