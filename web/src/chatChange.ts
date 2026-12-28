/** What a chat list's row can be made: a schema alone, for `message.ts`. */
import * as Schema from 'effect/Schema'

export const ChatChange = Schema.Literals([
  'Pin',
  'Unpin',
  'Archive',
  'Unarchive',
  // Undo of a pinned chat's Archive, which unpinned it (undo.ts).
  'UnarchivePinned',
  'Mute',
  'Unmute',
  'Read',
  'Unread',
])
export type ChatChange = typeof ChatChange.Type
