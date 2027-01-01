/**
 * What the page keeps for "Log in again for native notifications", and its
 * messages. Schemas only, so the Model and the messages can use them
 * without importing the view (`cloneLogin.ts`).
 */
import * as Schema from 'effect/Schema'

/** The two-step password: shown as `<redacted>` wherever it is logged. */
const Secret = Schema.Redacted(Schema.String)

/** The dialog. The password is in it only until it is sent or closed. */
export const CloneDialog = Schema.Struct({
  accountId: Schema.String,
  step: Schema.Literals(['Ask', 'Password']),
  // What the person left themselves as a reminder of it.
  hint: Schema.String,
  secret: Secret,
  busy: Schema.Boolean,
  error: Schema.String,
})
export type CloneDialog = typeof CloneDialog.Type

/** Spread into `Message`. */
export const cloneMessages = {
  GotCloneWanted: { accountId: Schema.String, wanted: Schema.Boolean },
  ClickedLogInAgain: { accountId: Schema.String },
  ConfirmedLogInAgain: {},
  UpdatedClonePassword: { value: Secret },
  SubmittedClonePassword: {},
  // The new session waits for the account's two-step password.
  AskedClonePassword: { accountId: Schema.String, hint: Schema.String },
  // The new session has taken the old one's place.
  LoggedInAgain: { accountId: Schema.String },
  // The account goes on with the session it had.
  FailedLogInAgain: { accountId: Schema.String, error: Schema.String },
  ClosedCloneDialog: {},
}
