/** The shapes of the app lock (appLock.ts): its model and its messages. */
import * as Schema from 'effect/Schema'

/** Written digits and codes: redacted, so that no log can have them. */
const Secret = Schema.Redacted(Schema.String)

/** How the lock is kept on this device: no PIN, only what one is held to. */
export const StoredLock = Schema.Struct({
  salt: Schema.String,
  hash: Schema.String,
  rounds: Schema.Number,
  // The code that opens the app once the PIN is forgotten.
  recovery: Schema.String,
  // Minutes without a touch; 0: as soon as the app is left; -1: by hand and
  // at the start only.
  idle: Schema.Number,
  fingerprint: Schema.Boolean,
  // Notifications say names and text while the app is locked too.
  showWords: Schema.optionalKey(Schema.Boolean),
  // Wrong tries in a row, and until when none is taken (ms).
  wrong: Schema.Number,
  waitUntil: Schema.Number,
})
export type StoredLock = typeof StoredLock.Type

export const AppLock = Schema.Struct({
  // None: no lock is set.
  stored: Schema.Option(StoredLock),
  locked: Schema.Boolean,
  // The kept lock cannot be read: the app stays shut.
  broken: Schema.Boolean,
  canFingerprint: Schema.Boolean,
  entry: Secret,
  // The lock screen asks for the recovery code in place of the PIN.
  recovering: Schema.Boolean,
  busy: Schema.Boolean,
  note: Schema.String,
  // Settings' form: a new PIN and once more, or the PIN of now to take the
  // lock away.
  form: Schema.Literals(['None', 'New', 'Remove']),
  pin: Secret,
  again: Secret,
  // Shown once, to be written down.
  code: Schema.Option(Secret),
})
export type AppLock = typeof AppLock.Type

export const appLockMessages = {
  // Settings.
  OpenedLockForm: { form: AppLock.fields.form },
  UpdatedLockField: {
    field: Schema.Literals(['entry', 'pin', 'again']),
    value: Secret,
  },
  SavedLock: {},
  MadeLock: { stored: StoredLock, code: Secret },
  RemovedLock: {},
  WroteDownCode: {},
  ChoseLockIdle: { idle: Schema.Number },
  ToggledFingerprint: {},
  ToggledLockWords: {},
  // The lock screen.
  LockedApp: {},
  TriedLock: {},
  AnsweredLock: {
    right: Schema.Boolean,
    at: Schema.Number,
    // No try was taken: the wait is not over.
    waits: Schema.Boolean,
  },
  ToggledRecovery: {},
  AskedFingerprint: {},
  AnsweredFingerprint: { passed: Schema.Boolean },
}
