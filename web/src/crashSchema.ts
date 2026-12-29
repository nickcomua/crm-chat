/** The messages of the last crash's report (crash.ts). */
import * as Schema from 'effect/Schema'

export const crashMessages = {
  // None when all went well.
  LoadedCrashReport: { report: Schema.String },
  ClickedCopyCrashReport: {},
}
