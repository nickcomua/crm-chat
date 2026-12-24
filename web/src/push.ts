// The page's side of Web Push in the browser (docs/plans/web-push.md): asks
// for permission, keeps one service worker registration and subscription
// per account (pushWorker.ts), hands each subscription to the account's
// network, and takes a clicked notification's chat. The desktop and Android
// apps have their own notifications; none of this runs there.

import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'

import {
  NOTIFIED_PARAM,
  NotifiedMessage,
  PUSH_SCOPE_DIR,
  scopeFor,
  tagFor,
} from './pushNotice'
import pushWorkerUrl from './pushWorker.ts?worker&url'
import { type PushAddress, inApp, setPushAddress } from './telegram'
import { t } from './words'

/** Why notifications could not be turned on, as the page says it. */
export class PushUnavailable extends Error {}

/** This browser can show notifications from a push: not the apps. */
export const pushSupported = (): boolean =>
  !inApp() &&
  typeof navigator !== 'undefined' &&
  'serviceWorker' in navigator &&
  typeof Notification !== 'undefined' &&
  'PushManager' in globalThis

/** The site's base URL: where index.html is. */
const siteBase = (): string =>
  new URL(import.meta.env.BASE_URL, location.origin).href

/** Where the address last given to an account's network is kept. */
const registeredKey = (account: string): string => `crm-chat.push.${account}`

const registered = (account: string): string | null => {
  try {
    return localStorage.getItem(registeredKey(account))
  } catch {
    return null
  }
}

const remember = (account: string, endpoint: string | null): void => {
  try {
    if (endpoint === null) {
      localStorage.removeItem(registeredKey(account))
    } else {
      localStorage.setItem(registeredKey(account), endpoint)
    }
  } catch {
    // Without storage the address is given again at the next start.
  }
}

const base64url = (buffer: ArrayBuffer | null): string => {
  if (buffer === null) {
    return ''
  }
  let binary = ''
  for (const byte of new Uint8Array(buffer)) {
    binary += String.fromCharCode(byte)
  }
  return btoa(binary).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '')
}

/** The address a network is given: the subscription's endpoint and keys. */
const addressOf = (subscription: PushSubscription): PushAddress => ({
  endpoint: subscription.endpoint,
  p256dh: base64url(subscription.getKey('p256dh')),
  auth: base64url(subscription.getKey('auth')),
})

/** Resolves once the registration has an active worker. */
const activated = (
  registration: ServiceWorkerRegistration,
): Promise<ServiceWorkerRegistration> => {
  if (registration.active !== null) {
    return Promise.resolve(registration)
  }
  const installing = registration.installing ?? registration.waiting
  if (installing === null) {
    return Promise.resolve(registration)
  }
  return new Promise((resolve, reject) => {
    installing.addEventListener('statechange', () => {
      if (installing.state === 'activated') {
        resolve(registration)
      } else if (installing.state === 'redundant') {
        reject(new PushUnavailable(t('The notification worker did not start.')))
      }
    })
  })
}

/**
 * The account's subscription, made if there is none, and given to its
 * network when its endpoint is not the one given last.
 */
const subscribeAccount = async (account: string): Promise<void> => {
  const registration = await activated(
    await navigator.serviceWorker.register(
      new URL(pushWorkerUrl, location.href).href,
      {
        scope: scopeFor(siteBase(), account),
        // The dev server serves the worker as a module; a build, as one
        // self-contained script.
        type: import.meta.env.DEV ? 'module' : 'classic',
        updateViaCache: 'none',
      },
    ),
  )
  const subscription =
    (await registration.pushManager.getSubscription()) ??
    (await registration.pushManager.subscribe({ userVisibleOnly: true }))
  if (registered(account) === subscription.endpoint) {
    return
  }
  await setPushAddress(account, addressOf(subscription))
  remember(account, subscription.endpoint)
}

const registrationOf = (
  account: string,
): Promise<ServiceWorkerRegistration | undefined> => {
  const scope = scopeFor(siteBase(), account)
  return navigator.serviceWorker.getRegistration(scope).then(found =>
    // Without one of its own the browser names the worker of the whole
    // site (webStream.ts), which is not for pushes.
    found?.scope === scope ? found : undefined,
  )
}

/**
 * Asks for permission (the switch's click is the gesture browsers need),
 * then subscribes each account.
 */
export const enablePush = async (
  accounts: ReadonlyArray<string>,
): Promise<void> => {
  if (!pushSupported()) {
    throw new PushUnavailable(t('This browser cannot show notifications.'))
  }
  const permission = await Notification.requestPermission()
  if (permission !== 'granted') {
    throw new PushUnavailable(
      t(
        'Notifications are blocked for this site. Allow them in the browser’s site settings.',
      ),
    )
  }
  for (const account of accounts) {
    await subscribeAccount(account)
  }
}

/**
 * Subscribes accounts without asking: at start and after a login, while
 * the setting is on. Nothing when the browser no longer allows it.
 */
export const registerPush = async (
  accounts: ReadonlyArray<string>,
): Promise<void> => {
  if (!pushSupported() || Notification.permission !== 'granted') {
    return
  }
  for (const account of accounts) {
    await subscribeAccount(account)
  }
}

/**
 * Stops an account's pushes: its network forgets the address (best effort:
 * before a logout, which ends the session anyway), then the subscription,
 * the worker and its notifications go.
 */
export const forgetPush = async (account: string): Promise<void> => {
  if (!pushSupported()) {
    return
  }
  const registration = await registrationOf(account)
  if (registration === undefined) {
    remember(account, null)
    return
  }
  if (registered(account) !== null) {
    await setPushAddress(account, null).catch(() => undefined)
  }
  remember(account, null)
  const subscription = await registration.pushManager.getSubscription()
  await subscription?.unsubscribe().catch(() => false)
  for (const notification of await registration.getNotifications()) {
    notification.close()
  }
  await registration.unregister()
}

/** Every account's pushes stop: the setting turned off. */
export const disablePush = async (
  accounts: ReadonlyArray<string>,
): Promise<void> => {
  for (const account of accounts) {
    await forgetPush(account)
  }
}

/** A chat opened in the page: its notification comes down. */
export const closeChatNotifications = async (
  account: string,
  chatId: string,
): Promise<void> => {
  if (!pushSupported()) {
    return
  }
  const registration = await registrationOf(account)
  const shown =
    (await registration?.getNotifications({ tag: tagFor(account, chatId) })) ??
    []
  for (const notification of shown) {
    notification.close()
  }
}

// The chat of a clicked notification, until the page takes it.
let notifiedChat: string | undefined

/** Takes the chat a clicked notification asked for, once. */
export const takeNotifiedChat = (): string | undefined => {
  const chat = notifiedChat
  notifiedChat = undefined
  return chat
}

const decodeNotified = Schema.decodeUnknownOption(NotifiedMessage)

/**
 * Listens for clicked notifications: the chat in the address the site was
 * opened with (`?chat=`), or one the worker posts to this open tab. Each
 * also fires `event` on the window, as the Android app does, so an
 * already-started page takes it (`NotifiedChat`).
 */
export const listenForNotifiedChats = (event: string): void => {
  if (inApp() || typeof location === 'undefined') {
    return
  }
  const url = new URL(location.href)
  const fromUrl = url.searchParams.get(NOTIFIED_PARAM)
  if (fromUrl !== null && !url.pathname.includes(`/${PUSH_SCOPE_DIR}`)) {
    notifiedChat = fromUrl
    url.searchParams.delete(NOTIFIED_PARAM)
    history.replaceState(history.state, '', url.href)
  }
  if (typeof navigator === 'undefined' || !('serviceWorker' in navigator)) {
    return
  }
  navigator.serviceWorker.addEventListener('message', message => {
    Option.map(decodeNotified(message.data), ({ chatId }) => {
      notifiedChat = chatId
      // Where the app listens (HtmlSubscription.onCustomEvent).
      document.dispatchEvent(new CustomEvent(event))
    })
  })
  // Messages from a worker that controls no page wait for this.
  navigator.serviceWorker.startMessages()
}
