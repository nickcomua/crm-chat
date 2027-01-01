/*
 * The shapes of the account's own bio (`ownBio`, ownBio.ts,
 * docs/plans/people.md): what the Model keeps of its panel, and the panel's
 * messages, which `main.ts` and `message.ts` add to their own.
 */
import * as Schema from 'effect/Schema'

/** A bio and the network's rule for one (`BioText` in crates/core). */
export const BioText = Schema.Struct({
  text: Schema.String,
  // The most characters (Unicode code points), where the network names it.
  limit: Schema.optional(Schema.Number),
  // No line breaks.
  oneLine: Schema.Boolean,
  // A copy kept on this device, which may be old.
  stored: Schema.optional(Schema.Boolean),
})
export type BioText = typeof BioText.Type

/** The panel with the account's own bio. */
export const OwnBioPanel = Schema.Struct({
  accountId: Schema.String,
  title: Schema.String,
  // `Busy`: the new one is on its way to the network. `Failed`: the one of
  // now is not known, so there is nothing to change yet.
  status: Schema.Literals(['Loading', 'Loaded', 'Busy', 'Failed']),
  // As the network has it.
  saved: BioText,
  // As it is in the field.
  text: Schema.String,
  // Why the network did not take it, or did not give the one of now.
  note: Schema.String,
})
export type OwnBioPanel = typeof OwnBioPanel.Type

/** The panel's messages, which `message.ts` adds to its own. */
export const ownBioMessages = {
  // "Bio" on an account in Settings, Accounts.
  ClickedOwnBio: { accountId: Schema.String },
  LoadedOwnBio: { accountId: Schema.String, bio: BioText },
  // The network's own, after a stored one was shown.
  RefreshedOwnBio: { accountId: Schema.String, bio: BioText },
  UpdatedOwnBio: { value: Schema.String },
  ClickedSaveOwnBio: {},
  SavedOwnBio: { accountId: Schema.String, bio: BioText },
  FailedOwnBio: { accountId: Schema.String, error: Schema.String },
  ClosedOwnBio: {},
}
