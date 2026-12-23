/** The shapes of the app's own language (languages.ts). */
import * as Schema from 'effect/Schema'

/** As BCP 47 names them, which `Intl` and the `lang` attribute take. */
export const Language = Schema.Literals(['en', 'uk', 'ru'])
export type Language = typeof Language.Type

export const languageMessages = {
  ChoseLanguage: { language: Language },
  // Its words are here: from now on the app speaks it.
  LoadedLanguage: { language: Language },
  FailedLanguage: {},
}
