import { keepLanguage } from './languageKept'
import type { Language } from './languageSchema'
import { inApp, invoke } from './telegram'

/**
 * Tells what shows notifications while nobody sees the page which language to
 * use: the shells (desktop/src/language.rs, which keeps it for Android's
 * Words.kt too) and the site's push worker. The document says it as well, for screen
 * readers, spelling and the browser's own offer to translate.
 */
export const tellLanguage = async (language: Language): Promise<void> => {
  document.documentElement.lang = language
  if (inApp()) {
    await invoke('desktop_language', { language })
  } else if ('caches' in globalThis) {
    await keepLanguage(language)
  }
}
