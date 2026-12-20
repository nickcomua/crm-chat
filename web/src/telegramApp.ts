// The Telegram application this client signs in as (my.telegram.org). An
// application ID and hash name the client, not a user, and are not secret:
// every Telegram client ships its own. The website, its GitHub Pages copy and
// the desktop shell (which opens the same page) are built with these values.
// A static host has no other way to give them to the page.
const ownApp = {
  apiId: 705358,
  apiHash: 'b42da5cdb314426cc57cbc09386af1d4',
}

// The Android app signs in as Telegram for Android, with the ID and hash its
// source publishes (DrKLO/Telegram, BuildVars.java), as Telegram's forks
// do. Telegram sends FCM pushes only for an application it holds an FCM
// credential for, and this one is the only such application available
// (docs/plans/android-native-push.md).
const telegramAndroid = {
  apiId: 4,
  apiHash: '014b35b6184100b085b0d0572f9b5103',
}

// The Android app's bridge (MainActivity.kt) is there before the page runs.
export const inAndroidApp = (): boolean =>
  typeof Reflect.get(globalThis, 'CrmAndroid') === 'object'

export const telegramApp: { readonly apiId: number; readonly apiHash: string } =
  inAndroidApp() ? telegramAndroid : ownApp
