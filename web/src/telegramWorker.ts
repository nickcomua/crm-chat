// Dedicated worker that runs the Rust Telegram client (crates/telegram-web).
//
// The client is `crm_chat_telegram::Client`, the desktop shell's code, built
// for wasm32-unknown-emscripten with TDLib linked into the same module. It
// exposes the desktop's Tauri commands as `invoke(command, argsJson)`;
// telegramWasm.ts forwards them here from the page.
//
// TDLib's databases live in the Origin Private File System (Emscripten's
// WasmFS OPFS backend). The module opens OPFS files with sync access handles,
// which only a dedicated worker has, and each file allows one handle at a
// time. So the module runs here, and one tab at a time holds the storage lock.

import type { Reply, Request } from './telegramProtocol'
import { english } from './words'

// Under the site's base path: / in the shells, /crm-chat/ on GitHub Pages.
// Absolute: this worker starts from a `blob:` URL (telegramWasm.ts), which
// a root-relative path cannot be resolved against.
const TDLIB_DIR = new URL(
  `${import.meta.env.BASE_URL}tdlib/`,
  self.location.origin,
).href
const WASM_JS = `${TDLIB_DIR}crm-chat-telegram-web.js`

// One tab owns TDLib's files. A reloading page releases the lock when its
// worker ends; a second tab gives up after this long.
const STORAGE_LOCK = 'crm-chat-tdlib'
const STORAGE_LOCK_WAIT_MS = 10_000

type WebModule = {
  open: () => Promise<unknown>
  invoke: (command: string, args: string) => Promise<unknown>
}

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null

const isModule = (value: unknown): value is WebModule =>
  isRecord(value) &&
  typeof value['open'] === 'function' &&
  typeof value['invoke'] === 'function'

const isFactory = (
  value: unknown,
): value is (options: Record<string, unknown>) => Promise<unknown> =>
  typeof value === 'function'

const isRequest = (value: unknown): value is Request =>
  isRecord(value) &&
  typeof value['id'] === 'number' &&
  typeof value['command'] === 'string' &&
  typeof value['args'] === 'string'

// Holds the storage lock for the life of this worker.
const holdStorageLock = (): Promise<void> =>
  new Promise((resolve, reject) => {
    navigator.locks
      .request(
        STORAGE_LOCK,
        { signal: AbortSignal.timeout(STORAGE_LOCK_WAIT_MS) },
        () => {
          resolve()
          return new Promise<never>(() => undefined)
        },
      )
      .catch(() => {
        reject(new Error(english('Telegram is open in another tab')))
      })
  })

const load = async (): Promise<WebModule> => {
  await holdStorageLock()
  const imported: unknown = await import(/* @vite-ignore */ WASM_JS).catch(
    () => undefined,
  )
  const factory = isRecord(imported) ? imported['default'] : undefined
  if (!isFactory(factory)) {
    throw new Error('could not load TDLib')
  }
  const created = await factory({
    locateFile: (path: string) => `${TDLIB_DIR}${path}`,
  })
  if (!isModule(created)) {
    throw new Error('could not load TDLib')
  }
  await created.open()
  return created
}

const module = load()
// Requests wait for `module`; an unhandled rejection here would be reported
// twice.
module.catch(() => undefined)

const reply = (message: Reply): void => {
  postMessage(message)
}

addEventListener('message', (event: MessageEvent<unknown>) => {
  const request = event.data
  if (!isRequest(request)) {
    return
  }
  module
    .then(loaded => loaded.invoke(request.command, request.args))
    .then(
      value => reply({ id: request.id, ok: true, value }),
      (error: unknown) => reply({ id: request.id, ok: false, error }),
    )
})
