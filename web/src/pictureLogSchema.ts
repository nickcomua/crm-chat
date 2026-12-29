/** The messages and the state of the list of pictures that failed
 *  (pictureLog.ts). */
import * as Schema from 'effect/Schema'

export const PictureReport = Schema.Struct({
  /** How many it has; none: nothing is shown. */
  count: Schema.Number,
  text: Schema.String,
})
export type PictureReport = typeof PictureReport.Type

export const pictureLogMessages = {
  LoadedPictureReport: { report: PictureReport },
  ClickedCopyPictureReport: {},
}
