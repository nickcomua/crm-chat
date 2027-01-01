// The Telegram application this client signs in as (my.telegram.org). An
// application ID and hash name the client, not a user, and are not secret:
// every Telegram client ships its own. The website, its GitHub Pages copy and
// the desktop shell (which opens the same page) are built with these values.
// A static host has no other way to give them to the page.
// The Android app is the same application: its FCM pushes come from our own
// Firebase project (docs/plans/android-native-push.md).
export const telegramApp: { readonly apiId: number; readonly apiHash: string } =
  {
    apiId: 705358,
    apiHash: 'b42da5cdb314426cc57cbc09386af1d4',
  }

// The Android app's bridge (MainActivity.kt) is there before the page runs.
export const inAndroidApp = (): boolean =>
  typeof Reflect.get(globalThis, 'CrmAndroid') === 'object'
