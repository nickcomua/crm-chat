/** Photos picked in another app of the phone (photoApps.ts). */
import * as Schema from 'effect/Schema'

import { Incoming, IncomingFile } from './incomingSchema'

/** What the photo is for; the Android app keeps it, as JSON, while the other
 *  app is open, and this page may have to be loaded again meanwhile. */
export const PhotoPurpose = Schema.Union([
  Schema.TaggedStruct('Message', { chatId: Schema.String }),
  Schema.TaggedStruct('Replace', {
    chatId: Schema.String,
    messageId: Schema.String,
  }),
  Schema.TaggedStruct('OwnPhoto', {}),
  Schema.TaggedStruct('Story', {}),
  Schema.TaggedStruct('Room', {}),
  Schema.TaggedStruct('Wallpaper', {}),
  Schema.TaggedStruct('Poll', { index: Schema.Number }),
])
export type PhotoPurpose = typeof PhotoPurpose.Type

/** The phone's photo apps, as the Android app lists them (PhotoApps.kt). */
export const PhotoApps = Schema.Struct({
  apps: Schema.Array(
    Schema.Struct({
      component: Schema.String,
      name: Schema.String,
      icon: Schema.String,
    }),
  ),
  /** There are more, for Android's own list. */
  others: Schema.Boolean,
})
export type PhotoApps = typeof PhotoApps.Type

export const noPhotoApps: PhotoApps = { apps: [], others: false }

export const PickedAbout = Schema.Struct({
  id: Schema.String,
  purpose: Schema.fromJsonString(PhotoPurpose),
  over: Schema.Number,
  refused: Schema.Number,
  files: Schema.Array(IncomingFile),
})

export const Picked = Schema.Struct({
  id: Schema.String,
  purpose: PhotoPurpose,
  incoming: Incoming,
})
export type Picked = typeof Picked.Type

export const photoAppMessages = {
  LoadedPhotoApps: { photoApps: PhotoApps },
  /** `component`: '' for Android's list of all of them. */
  ClickedPhotoApp: { component: Schema.String, purpose: PhotoPurpose },
  PickedIn: {},
  GotPicked: {
    id: Schema.String,
    purpose: PhotoPurpose,
    over: Schema.Number,
    refused: Schema.Number,
    files: Schema.Array(IncomingFile),
  },
  ClickedReadPickedAgain: {},
  ClickedWithoutUnread: {},
  ClosedPicked: {},
}
