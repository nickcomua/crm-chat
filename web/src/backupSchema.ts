/**
 * What the page keeps for "Restore earlier messages" in Messenger's
 * encrypted chats, and its messages. Schemas only, so the Model and the
 * messages can use them without importing the view (`backup.ts`).
 */
import * as Schema from 'effect/Schema'

/** A PIN or a recovery code: shown as `<redacted>` wherever it is logged. */
const Secret = Schema.Redacted(Schema.String)

/** crates/core's `BackupState`. */
export const BackupState = Schema.Literals([
  // Not in this version: nothing is offered.
  'off',
  // Earlier messages can be restored.
  'missing',
  // A restore was begun, and its last answer never came.
  'unfinished',
  // Earlier messages come as the person scrolls up.
  'ready',
])
export type BackupState = typeof BackupState.Type

/** crates/core's `BackupCheck`: asking it uses no PIN attempt. */
export const BackupCheck = Schema.Struct({
  pin: Schema.Boolean,
  attempts: Schema.NullOr(Schema.Number),
  // Why a PIN would not be sent now.
  refusal: Schema.NullOr(Schema.String),
})
export type BackupCheck = typeof BackupCheck.Type

export const BackupMethod = Schema.Literals(['code', 'pin', 'finish'])
export type BackupMethod = typeof BackupMethod.Type

/** The dialog. What is typed is in it only until it is sent or closed. */
export const BackupDialog = Schema.Struct({
  accountId: Schema.String,
  chatId: Schema.String,
  method: Schema.Literals(['code', 'pin']),
  secret: Secret,
  // What is typed shows.
  shown: Schema.Boolean,
  busy: Schema.Literals(['No', 'Checking', 'Restoring']),
  // What the last check said; a PIN is sent only after one, and each PIN
  // needs a new one.
  check: Schema.Option(BackupCheck),
  error: Schema.String,
})
export type BackupDialog = typeof BackupDialog.Type

/** Spread into `Message`. */
export const backupMessages = {
  GotBackupState: { accountId: Schema.String, state: BackupState },
  ClickedRestoreEarlier: { chatId: Schema.String },
  ClosedBackupDialog: {},
  ChoseBackupMethod: { method: Schema.Literals(['code', 'pin']) },
  UpdatedBackupSecret: { value: Secret },
  ToggledBackupSecret: {},
  ClickedBackupCheck: {},
  CheckedBackup: { accountId: Schema.String, check: BackupCheck },
  SubmittedBackup: {},
  RestoredBackup: { accountId: Schema.String },
  // A check or a restore that failed; nothing is tried again by itself.
  FailedBackup: { accountId: Schema.String, error: Schema.String },
}
