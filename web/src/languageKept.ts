/**
 * The language as the site's push worker knows it (pushWorker.ts): it reads no
 * localStorage, so the choice is kept in a cache, as the lock's state is
 * (lockNotices.ts). The worker says one text of its own. It loads this file,
 * which imports nothing of the page (that part is languageTold.ts).
 */
import type { Language } from './languageSchema'

const NEW_MESSAGE: Readonly<Record<Language, string>> = {
  en: 'New message',
  uk: 'Нове повідомлення',
}

const CACHE = 'crm-chat-language'
const KEY = 'https://crm-chat.invalid/language'

export const keepLanguage = async (language: Language): Promise<void> => {
  // English is what none kept means.
  if (language !== 'en' || (await caches.has(CACHE))) {
    await (await caches.open(CACHE)).put(KEY, new Response(language))
  }
}

/** What a notification says that does not say what came. */
export const newMessage = async (): Promise<string> => {
  if (!(await caches.has(CACHE))) {
    return NEW_MESSAGE.en
  }
  const kept = await (await caches.open(CACHE)).match(KEY)
  return (await kept?.text()) === 'uk' ? NEW_MESSAGE.uk : NEW_MESSAGE.en
}
