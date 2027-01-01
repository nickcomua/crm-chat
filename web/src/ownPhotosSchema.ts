/*
 * The shapes of the account's own photos and a group's (`ownPhotos`,
 * ownPhotos.ts, docs/plans/people.md): what the Model keeps of the photos
 * panel, and its messages, which `main.ts` and `message.ts` add to their
 * own. A photo carries a message (`ChatLine`), as profile photos do.
 */
import * as Schema from 'effect/Schema'

import { ChatLine } from './chatFace'

/**
 * The photos panel: the account's own profile's photos, or a group's
 * (`chatId`), newest (the current one) first.
 */
export const OwnPhotosPanel = Schema.Struct({
  accountId: Schema.String,
  chatId: Schema.optional(Schema.String),
  title: Schema.String,
  // `Busy`: a change is on its way to the network.
  status: Schema.Literals(['Loading', 'Loaded', 'Busy']),
  photos: Schema.Array(ChatLine),
  // What the network said to the last change it refused, or a failure.
  note: Schema.String,
})
export type OwnPhotosPanel = typeof OwnPhotosPanel.Type

/** What a change does: a new photo, an older one current, one gone. */
export const OwnPhotoChange = Schema.Union([
  Schema.TaggedStruct('Add', { file: Schema.instanceOf(File) }),
  Schema.TaggedStruct('Set', { photo: Schema.String }),
  Schema.TaggedStruct('Delete', { photo: Schema.String }),
])
export type OwnPhotoChange = typeof OwnPhotoChange.Type

/** The panel's messages, which `message.ts` adds to its own. */
export const ownPhotoMessages = {
  // "Photos" on an account in Settings, Accounts.
  ClickedOwnPhotos: { accountId: Schema.String },
  // "Change photo" on a group's or channel's profile.
  ClickedChatOwnPhotos: {},
  LoadedOwnPhotos: {
    accountId: Schema.String,
    chatId: Schema.optional(Schema.String),
    photos: Schema.Array(ChatLine),
  },
  FailedOwnPhotos: {
    accountId: Schema.String,
    chatId: Schema.optional(Schema.String),
    error: Schema.String,
  },
  // "Add photo": the picked picture, made a square JPEG before it goes.
  ChoseOwnPhoto: { files: Schema.Array(Schema.instanceOf(File)) },
  // "Set photo" on an older one: the current one again.
  ClickedSetOwnPhoto: { photo: Schema.String },
  ClickedDeleteOwnPhoto: { photo: Schema.String },
  ClosedOwnPhotos: {},
}
