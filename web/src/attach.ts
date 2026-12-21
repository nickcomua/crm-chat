/**
 * The attach menu's state and messages: what the paper clip in the composer
 * opens. Schemas only, so `message.ts` can import it. The entries, their
 * handling and the view are in `attachMenu.ts`.
 */
import * as Schema from 'effect/Schema'

/**
 * Everything the menu can offer, in the order it shows. An entry is drawn
 * once `attachMenu.ts` has it in `ENTRIES`.
 */
export const ATTACH_KEYS = [
  'photo',
  'camera',
  'file',
  'music',
  'poll',
  'location',
  'contact',
  'sticker',
] as const
export const AttachKey = Schema.Literals(ATTACH_KEYS)
export type AttachKey = typeof AttachKey.Type

/** The chat the menu is open over; another chat opening closes it. */
export const AttachMenuState = Schema.Option(Schema.String)

/** The page's messages for the attach menu (merged into `message.ts`). */
export const attachMessages = {
  // The paper clip: open or close the menu.
  ClickedAttach: {},
  ClosedAttachMenu: {},
  // An entry that is not a file input (`run` in `attachMenu.ts`).
  ClickedAttachEntry: { key: AttachKey },
} as const
