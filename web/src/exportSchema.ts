/** The shapes of saving a chat to files (export.ts). */
import * as Schema from 'effect/Schema'

import { Network } from './networks'

export const ExportProgress = Schema.Struct({
  messages: Schema.Number,
  files: Schema.Number,
  missing: Schema.Number,
})
export type ExportProgress = typeof ExportProgress.Type

export const ExportPanel = Schema.Struct({
  accountId: Schema.String,
  network: Network,
  chatId: Schema.String,
  title: Schema.String,
  media: Schema.Boolean,
  status: Schema.Literals(['Asking', 'Running', 'Done']),
  progress: ExportProgress,
  // Where it went, once it is there.
  folder: Schema.String,
  note: Schema.String,
})
export type ExportPanel = typeof ExportPanel.Type

export const exportMessages = {
  ClickedExport: { chatId: Schema.String },
  ToggledExportMedia: {},
  StartedExport: {},
  ProgressedExport: { progress: ExportProgress },
  // Empty: no folder was picked, or it was stopped.
  FinishedExport: {
    folder: Schema.String,
    progress: Schema.Option(ExportProgress),
  },
  FailedExport: { error: Schema.String },
  // Stops a running one; closes the panel otherwise.
  ClosedExport: {},
}
