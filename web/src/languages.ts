/** Choosing the app's own language, in Settings. The words are words.ts's. */
import * as Effect from 'effect/Effect'
import { Command, type Component } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { Language } from './languageSchema'
import type { Model, Settings } from './main'
import { Message } from './message'
import { panelHint, panelSelect } from './panelParts'
import { loadLanguage, t } from './words'

type Step = Component.Step<Model, Message, never>

const LoadLanguage = Command.make(
  'LoadLanguage',
  { args: { language: Language } },
  ({ language }) =>
    Effect.tryPromise(() => loadLanguage(language)).pipe(
      Effect.match({
        onSuccess: () => Message.LoadedLanguage({ language }),
        onFailure: () => Message.FailedLanguage(),
      }),
    ),
)

export const languageUpdates = (steps: {
  readonly storeSettings: (step: Step, settings: Settings) => Step
}) => ({
  ChoseLanguage: (
    $: Step,
    { language }: { readonly language: Language },
  ): Step => $.run(LoadLanguage.make({ language })),
  LoadedLanguage: (
    $: Step,
    { language }: { readonly language: Language },
  ): Step => steps.storeSettings($, { ...$.model.settings, language }),
  FailedLanguage: ($: Step): Step =>
    $.evolve({ notice: t('This language could not be loaded.') }),
})

/** Each in its own words: who cannot read the app finds theirs. */
const names: Readonly<Record<Language, string>> = {
  en: 'English',
  uk: 'Українська',
  ru: 'Русский',
}

/** Settings' row for it. */
export const languageSettings = (model: Model, h: Html.H<Message>) => {
  const language = model.settings.language ?? 'en'
  return h.div
    .key('language')
    .class('flex flex-col gap-2 px-3 py-2')
    .children(
      panelSelect(
        {
          // English too, for who got into a language they do not read.
          label:
            language === 'en' ? t('Language') : `${t('Language')} (Language)`,
          value: language,
          options: Language.literals.map(id => [id, names[id]] as const),
        },
        value =>
          Message.ChoseLanguage({
            language: Language.literals.find(id => id === value) ?? 'en',
          }),
        h,
      ),
      language === 'en'
        ? null
        : panelHint(
            t(
              'Only a part of the app is in this language yet; the rest is in English.',
            ),
            h,
          ),
    )
}
