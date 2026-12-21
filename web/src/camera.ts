/**
 * Taking a photo or a video on the spot: the attach menu's Camera. In the
 * Android app the phone's own camera app takes it (MediaPicker.kt); on a
 * computer, and in a browser, the page shows the webcam. Schemas only, so
 * `message.ts` can import it; the view, Commands and updates are in
 * `cameraView.ts`.
 */
import * as Schema from 'effect/Schema'

export const CameraState = Schema.Option(
  Schema.Struct({
    chatId: Schema.String,
    // The webcam shows, and a photo can be taken.
    ready: Schema.Boolean,
    // Whether this browser can record a video too.
    records: Schema.Boolean,
    // How many cameras there are; two or more can be switched.
    cameras: Schema.Number,
    front: Schema.Boolean,
    // How many photos were asked for.
    shots: Schema.Number,
    recording: Schema.Boolean,
    elapsed: Schema.Number,
    error: Schema.String,
  }),
)

/** The page's messages for the camera (merged into `message.ts`). */
export const cameraMessages = {
  ClosedCamera: {},
  OpenedCamera: { cameras: Schema.Number, records: Schema.Boolean },
  FailedCamera: { error: Schema.String },
  ClickedShutter: {},
  ClickedRecordVideo: {},
  ClickedSwitchCamera: {},
  TickedCamera: { elapsed: Schema.Number },
  // A photo or a video: it goes to the preview, like a picked file.
  TookMedia: { file: Schema.instanceOf(File) },
} as const
