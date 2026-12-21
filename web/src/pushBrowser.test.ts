import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest'

import {
  PushUnavailable,
  closeChatNotifications,
  enablePush,
  forgetPush,
  listenForNotifiedChats,
  registerPush,
  takeNotifiedChat,
} from './push'

// push.ts against a fake browser: a service worker container whose
// registrations each hold one subscription, the Notification permission,
// and the network's `set_push_address` (docs/plans/web-push.md).

const { setPushAddress } = vi.hoisted(() => ({ setPushAddress: vi.fn() }))

vi.mock('./telegram', () => ({
  inApp: () => false,
  setPushAddress,
}))

type FakeSubscription = {
  endpoint: string
  getKey: (name: string) => ArrayBuffer | null
  unsubscribe: () => Promise<boolean>
}

type FakeRegistration = {
  scope: string
  active: object | null
  installing: null
  waiting: null
  pushManager: {
    getSubscription: () => Promise<FakeSubscription | null>
    subscribe: (options: object) => Promise<FakeSubscription>
  }
  getNotifications: (filter?: {
    tag?: string
  }) => Promise<ReadonlyArray<{ tag: string; close: () => void }>>
  unregister: () => Promise<boolean>
}

const registrations = new Map<string, FakeRegistration>()
const closed: Array<string> = []
const unsubscribed: Array<string> = []
let endpoints = 0
let permission: NotificationPermission = 'default'
let answer: NotificationPermission = 'granted'
const shown: Array<string> = []
let fromWorker: ((message: { data: unknown }) => void) | undefined

const bytes = (values: ReadonlyArray<number>): ArrayBuffer =>
  new Uint8Array(values).buffer

const fakeRegistration = (scope: string): FakeRegistration => {
  let subscription: FakeSubscription | null = null
  return {
    scope,
    active: {},
    installing: null,
    waiting: null,
    pushManager: {
      getSubscription: () => Promise.resolve(subscription),
      subscribe: () => {
        endpoints += 1
        const endpoint = `https://push.example/${endpoints}`
        subscription = {
          endpoint,
          getKey: name =>
            name === 'p256dh' ? bytes([251, 255, 0]) : bytes([1, 2, 3, 4]),
          unsubscribe: () => {
            unsubscribed.push(endpoint)
            subscription = null
            return Promise.resolve(true)
          },
        }
        return Promise.resolve(subscription)
      },
    },
    getNotifications: filter =>
      Promise.resolve(
        shown
          .filter(tag => filter?.tag === undefined || filter.tag === tag)
          .map(tag => ({ tag, close: () => closed.push(tag) })),
      ),
    unregister: () => {
      registrations.delete(scope)
      return Promise.resolve(true)
    },
  }
}

beforeEach(() => {
  registrations.clear()
  closed.length = 0
  unsubscribed.length = 0
  shown.length = 0
  endpoints = 0
  permission = 'default'
  answer = 'granted'
  setPushAddress.mockReset()
  setPushAddress.mockResolvedValue(undefined)
  localStorage.clear()
  Reflect.set(globalThis, 'PushManager', class {})
  Reflect.set(
    globalThis,
    'Notification',
    class {
      static get permission() {
        return permission
      }
      static requestPermission() {
        permission = answer
        return Promise.resolve(answer)
      }
    },
  )
  Reflect.set(navigator, 'serviceWorker', {
    register: (_url: string, options: { scope: string }) => {
      const scope = options.scope
      const registration = registrations.get(scope) ?? fakeRegistration(scope)
      registrations.set(scope, registration)
      return Promise.resolve(registration)
    },
    getRegistration: (scope: string) =>
      Promise.resolve(registrations.get(scope)),
    addEventListener: (
      _type: string,
      listener: (message: { data: unknown }) => void,
    ) => {
      fromWorker = listener
    },
    startMessages: () => undefined,
  })
})

afterEach(() => {
  Reflect.deleteProperty(navigator, 'serviceWorker')
  Reflect.deleteProperty(globalThis, 'PushManager')
  Reflect.deleteProperty(globalThis, 'Notification')
})

const site = `${location.origin}/`

describe('turning notifications on', () => {
  test('asks, then registers one worker per account and gives each its own address', async () => {
    await enablePush(['ann', 'bea'])
    expect([...registrations.keys()]).toEqual([
      `${site}push/ann/`,
      `${site}push/bea/`,
    ])
    expect(setPushAddress.mock.calls).toEqual([
      [
        'ann',
        { endpoint: 'https://push.example/1', p256dh: '-_8A', auth: 'AQIDBA' },
      ],
      [
        'bea',
        { endpoint: 'https://push.example/2', p256dh: '-_8A', auth: 'AQIDBA' },
      ],
    ])
  })

  test('refused: nothing is registered, and the page is told why', async () => {
    answer = 'denied'
    await expect(enablePush(['ann'])).rejects.toBeInstanceOf(PushUnavailable)
    expect(registrations.size).toBe(0)
    expect(setPushAddress).not.toHaveBeenCalled()
  })
})

describe('at start', () => {
  test('an address the network has is not given again (Telegram limits it)', async () => {
    await enablePush(['ann'])
    await registerPush(['ann'])
    await registerPush(['ann'])
    expect(setPushAddress).toHaveBeenCalledTimes(1)
  })

  test('a failed registration is tried again next time', async () => {
    setPushAddress.mockRejectedValueOnce('FLOOD_WAIT_60')
    await expect(enablePush(['ann'])).rejects.toBe('FLOOD_WAIT_60')
    await registerPush(['ann'])
    expect(setPushAddress).toHaveBeenCalledTimes(2)
  })

  test('without permission, nothing is asked or registered', async () => {
    await registerPush(['ann'])
    expect(permission).toBe('default')
    expect(registrations.size).toBe(0)
  })
})

describe('turning off or logging out', () => {
  test('the network forgets the address, then the subscription and worker go', async () => {
    await enablePush(['ann'])
    shown.push('ann:7')
    await forgetPush('ann')
    expect(setPushAddress.mock.calls.at(-1)).toEqual(['ann', null])
    expect(unsubscribed).toEqual(['https://push.example/1'])
    expect(closed).toEqual(['ann:7'])
    expect(registrations.size).toBe(0)
    expect(localStorage.getItem('crm-chat.push.ann')).toBeNull()
  })

  test('an account that never subscribed asks the network nothing', async () => {
    await forgetPush('ann')
    expect(setPushAddress).not.toHaveBeenCalled()
  })
})

test("opening a chat closes that chat's notification only", async () => {
  await enablePush(['ann'])
  shown.push('ann:7', 'ann:8')
  await closeChatNotifications('ann', 'ann:7')
  expect(closed).toEqual(['ann:7'])
})

test('the site opened by a notification takes its chat from the address, once', async () => {
  history.replaceState(null, '', '/?chat=ann%3A7')
  listenForNotifiedChats('crm:notified-chat')
  expect(location.search).toBe('')
  expect(takeNotifiedChat()).toBe('ann:7')
  expect(takeNotifiedChat()).toBeUndefined()
})

describe('a notification tapped while the site is open', () => {
  test('reaches the document, where the app listens', () => {
    const heard = vi.fn()
    document.addEventListener('crm:test-notified', heard)
    listenForNotifiedChats('crm:test-notified')
    fromWorker?.({ data: { type: 'crm:notified-chat', chatId: 'ann:7' } })
    document.removeEventListener('crm:test-notified', heard)
    expect(heard).toHaveBeenCalledTimes(1)
    expect(takeNotifiedChat()).toBe('ann:7')
  })
})
