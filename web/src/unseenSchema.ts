/**
 * What the page keeps of an open chat's unseen mentions and reactions
 * (`unseen.ts`), and their messages. Schemas only, for `main.ts` and
 * `message.ts`.
 */
import * as Schema from 'effect/Schema'

/** As `UnseenKind` in crates/core. */
export const UnseenKind = Schema.Literals(['mention', 'reaction'])
export type UnseenKind = typeof UnseenKind.Type

const Ids = Schema.Array(Schema.String)

export const Unseen = Schema.Struct({
  chatId: Schema.String,
  // The messages' ids, oldest first.
  mention: Ids,
  reaction: Ids,
  // Asked of the network, and no answer yet.
  asking: Schema.Array(UnseenKind),
})
export type Unseen = typeof Unseen.Type

/** The first and the last message on the screen, by their ids. */
export const Shown = Schema.Struct({ from: Schema.String, to: Schema.String })
export type Shown = typeof Shown.Type

export const unseenMessages = {
  LoadedUnseen: { chatId: Schema.String, kind: UnseenKind, ids: Ids },
  ClickedUnseen: { kind: UnseenKind },
  // A right click or a long press on the button.
  SawAllUnseen: { kind: UnseenKind },
}
