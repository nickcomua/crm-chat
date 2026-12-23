/** The shapes of what loads by itself (autoLoad.ts). */
import * as Schema from 'effect/Schema'

/** When something loads by itself. */
export const LoadsWhen = Schema.Literals(['always', 'unmetered', 'never'])
export type LoadsWhen = typeof LoadsWhen.Type

export const AutoLoad = Schema.Struct({ photos: LoadsWhen, gifs: LoadsWhen })
export type AutoLoad = typeof AutoLoad.Type

export const autoLoadMessages = {
  // The device went on or off mobile data.
  ChangedMobileData: { mobile: Schema.Boolean },
  ChoseAutoLoad: { what: Schema.Literals(['photos', 'gifs']), when: LoadsWhen },
}
