/**
 * The card a link in the composer will get (docs/plans/telegram-gaps.md,
 * 30): what is known of it and what was chosen. Schemas only, so
 * `message.ts` can import it; `linkCard.ts` does the rest.
 */
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'

import { LinkPreview } from './chatFace'
import { LinkChoice } from './sendOptions'

export const LinkCardState = Schema.Struct({
  // The chat and the links it is about: other links start over.
  key: Schema.String,
  choice: LinkChoice,
  card: Schema.Option(LinkPreview),
})
export type LinkCardState = typeof LinkCardState.Type

export const initialLinkCard: LinkCardState = {
  key: '',
  choice: {},
  card: Option.none(),
}

export const linkCardMessages = {
  PausedAtLink: { key: Schema.String },
  LoadedLinkCard: {
    key: Schema.String,
    choice: LinkChoice,
    card: Schema.optional(LinkPreview),
  },
  ChoseLinkCard: { choice: LinkChoice },
}
