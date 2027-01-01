/** The shapes of the app's own language (languages.ts). */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'

/** As BCP 47 names them, which `Intl` and the `lang` attribute take. */
export const Language = Schema.Literals(['en', 'uk'])
export type Language = typeof Language.Type

/**
 * The choice as it was kept. One the app no longer has is none, which is
 * English: it must not cost the settings it is kept with.
 */
export const KeptLanguage = Schema.UndefinedOr(Language).pipe(
  Schema.catchDecoding(() => Effect.succeed(Option.some(undefined))),
)

export const languageMessages = {
  ChoseLanguage: { language: Language },
  // Its words are here: from now on the app speaks it.
  LoadedLanguage: { language: Language },
  FailedLanguage: {},
}
