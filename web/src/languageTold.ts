import { keepLanguage } from './languageKept'
import type { Language } from './languageSchema'
import { inApp, invoke } from './telegram'

/**
 * Tells what shows notifications while nobody sees the page which language to
 * use: the shells (desktop/src/language.rs, which keeps it for Android's
 * Words.kt too) and the site's push worker.
 */
export const tellLanguage = async (language: Language): Promise<void> => {
  if (inApp()) {
    await invoke('desktop_language', { language })
  } else if ('caches' in globalThis) {
    await keepLanguage(language)
  }
}
