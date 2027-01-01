// The site's service worker, for Web Push only (docs/plans/web-push.md).
//
// Registered once per account, at the scope push/<account>/ (push.ts): each
// scope has its own subscription, so each account its own address, and the
// worker reads its account from its scope. No page lives under those scopes,
// so this worker controls no page and handles no requests.
//
// It cannot run the Telegram client (that needs the tab's dedicated worker),
// so a push shows what it says (pushNotice.ts); the page catches up when it
// opens.

import * as Option from 'effect/Option'
import * as Predicate from 'effect/Predicate'
import * as Schema from 'effect/Schema'

import { newMessage } from './languageKept'
import { BARE_TITLE, hidesWords, keptLockState } from './lockNotices'
import {
  NOTIFIED_PARAM,
  NoticeData,
  type NotifiedMessage,
  accountOfScope,
  pushAction,
  siteOfScope,
} from './pushNotice'
import { showsPush } from './pushOwn'

// The few worker types used here; the project's lib is the DOM's.
type ExtendableEvent = Event & {
  waitUntil: (promise: Promise<unknown>) => void
}
type PushEvent = ExtendableEvent & {
  readonly data: { text: () => string } | null
}
type NotificationEvent = ExtendableEvent & {
  readonly notification: Notification
}
type WindowClient = {
  readonly url: string
  readonly focused: boolean
  readonly visibilityState: DocumentVisibilityState
  focus: () => Promise<WindowClient>
  postMessage: (message: unknown) => void
}
type WorkerScope = {
  readonly registration: ServiceWorkerRegistration
  readonly clients: {
    matchAll: (options: {
      type: 'window'
      includeUncontrolled: boolean
    }) => Promise<ReadonlyArray<WindowClient>>
    openWindow: (url: string) => Promise<WindowClient | null>
  }
  skipWaiting: () => Promise<void>
  addEventListener: (type: string, listener: (event: never) => void) => void
}

const isWorkerScope = (value: unknown): value is WorkerScope =>
  Predicate.hasProperty(value, 'registration') &&
  Predicate.hasProperty(value, 'clients')

const scope: unknown = globalThis
if (!isWorkerScope(scope)) {
  throw new Error('push-sw.js runs as a service worker only')
}
const worker = scope

const account = Option.getOrElse(
  accountOfScope(worker.registration.scope),
  () => '',
)

/** Windows of this site, whatever controls them. */
const siteWindows = async (): Promise<ReadonlyArray<WindowClient>> => {
  const site = siteOfScope(worker.registration.scope)
  const all = await worker.clients.matchAll({
    type: 'window',
    includeUncontrolled: true,
  })
  return all.filter(
    client =>
      client.url.startsWith(site) &&
      !client.url.startsWith(`${site}push/`) &&
      !client.url.includes('preview.html'),
  )
}

const onPush = async (event: PushEvent): Promise<void> => {
  const action = pushAction(account, event.data?.text() ?? '')
  if (action._tag === 'Nothing') {
    return
  }
  if (action._tag === 'Close') {
    const shown = await worker.registration.getNotifications({
      tag: action.tag,
    })
    for (const notification of shown) {
      notification.close()
    }
    return
  }
  // The page is in front: it shows the message itself.
  const windows = await siteWindows()
  if (
    windows.some(
      client => client.focused && client.visibilityState === 'visible',
    )
  ) {
    return
  }
  if (!(await showsPush(account, action))) {
    return
  }
  const data: NoticeData = { account, chatId: action.chatId }
  const bare = hidesWords(await keptLockState(), windows.length)
  await worker.registration.showNotification(bare ? BARE_TITLE : action.title, {
    body: bare || action.body === '' ? await newMessage() : action.body,
    tag: action.tag,
    silent: action.silent,
    data,
  })
}

const decodeData = Schema.decodeUnknownOption(NoticeData)

const onClick = async (event: NotificationEvent): Promise<void> => {
  event.notification.close()
  const chatId = Option.match(decodeData(event.notification.data), {
    onNone: () => '',
    onSome: data => data.chatId,
  })
  const windows = await siteWindows()
  const open = windows[0]
  if (open !== undefined) {
    await open.focus()
    if (chatId !== '') {
      const message: NotifiedMessage = { type: 'crm:notified-chat', chatId }
      open.postMessage(message)
    }
    return
  }
  const site = new URL(siteOfScope(worker.registration.scope))
  if (chatId !== '') {
    site.searchParams.set(NOTIFIED_PARAM, chatId)
  }
  await worker.clients.openWindow(site.href)
}

worker.addEventListener('install', () => {
  void worker.skipWaiting()
})

worker.addEventListener('push', (event: PushEvent) => {
  event.waitUntil(onPush(event))
})

worker.addEventListener('notificationclick', (event: NotificationEvent) => {
  event.waitUntil(onClick(event))
})

// The push service changed the address: subscribe again. The page registers
// the new endpoint with the network when it next starts (push.ts).
worker.addEventListener('pushsubscriptionchange', (event: ExtendableEvent) => {
  event.waitUntil(
    worker.registration.pushManager
      .subscribe({ userVisibleOnly: true })
      .then(() => undefined)
      .catch(() => undefined),
  )
})
