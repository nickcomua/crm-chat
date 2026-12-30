/** What another app shares into this one (shareIn.ts). */
import * as Schema from 'effect/Schema'

import { Incoming, IncomingFile } from './incomingSchema'
import { Contact } from './places'

/** A share as the Android app describes it (ShareIn.kt). */
export const ShareAbout = Schema.Struct({
  id: Schema.String,
  text: Schema.String,
  html: Schema.String,
  /** The subject: a page's title, a mail's. */
  title: Schema.String,
  /** The chat picked in Android's share sheet itself, or ''. */
  chat: Schema.String,
  /** The last file is a picture of what the text links to. */
  picture: Schema.Boolean,
  /** Files beyond as many as one share brings. */
  over: Schema.Number,
  /** Files this app may not take: its own, by another app's word. */
  refused: Schema.Number,
  files: Schema.Array(IncomingFile),
})
export type ShareAbout = typeof ShareAbout.Type

export const Shared = Schema.Struct({
  about: ShareAbout,
  incoming: Incoming,
  /** The one contact its only file is, once read. */
  contact: Schema.Option(Contact),
  /** All of it as text, for a chat whose network has no contact message; the
   *  text shared with it says then only what the contact does not. */
  plain: Schema.optional(Schema.String),
  query: Schema.String,
  picked: Schema.Array(Schema.String),
  comment: Schema.String,
  /** The link's picture goes too. */
  withPicture: Schema.Boolean,
  /** Where it goes once its files are read: to be sent from there by the
   *  person, or, picked with ticks, sent at once. */
  going: Schema.Option(
    Schema.Struct({
      chatIds: Schema.Array(Schema.String),
      send: Schema.Boolean,
    }),
  ),
})
export type Shared = typeof Shared.Type

export const shareInMessages = {
  SharedIn: {},
  GotShared: { about: ShareAbout },
  DroppedFiles: { files: Schema.Array(Schema.instanceOf(File)) },
  ReadSharedCard: { id: Schema.String, contact: Schema.Option(Contact) },
  UpdatedSharedQuery: { value: Schema.String },
  UpdatedSharedComment: { value: Schema.String },
  ToggledSharedPicture: {},
  ToggledSharedChat: { chatId: Schema.String },
  ChoseSharedChat: { chatId: Schema.String },
  ClickedSendShared: {},
  ClickedReadSharedAgain: {},
  ClosedShared: {},
  ClickedAddShortcut: { chatId: Schema.String },
}
