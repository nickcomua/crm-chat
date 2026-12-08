// The Telegram application this client signs in as (my.telegram.org). An
// application ID and hash name the client, not a user, and are not secret:
// every Telegram client ships its own. The website, its GitHub Pages copy and
// the desktop shell (which opens the same page) are built with these values.
// A static host has no other way to give them to the page.
export const telegramApp = {
  apiId: 705358,
  apiHash: 'b42da5cdb314426cc57cbc09386af1d4',
} as const
