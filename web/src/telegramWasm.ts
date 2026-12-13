// Browser host for the Rust Telegram client (crates/telegram-web).
//
// The client runs in a dedicated worker (telegramWorker.ts), with TDLib's
// databases in the Origin Private File System. This file starts the worker on
// the first command and forwards commands to it, so telegram.ts sends the
// same commands to either shell. Files are written as TDLib writes them;
// there is nothing to save from the page.

import type { Reply, Request } from './telegramProtocol'
import workerScript from './telegramWorker.ts?worker&url'

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null

const isReply = (value: unknown): value is Reply =>
  isRecord(value) &&
  typeof value['id'] === 'number' &&
  typeof value['ok'] === 'boolean'

type Pending = {
  resolve: (value: unknown) => void
  reject: (error: unknown) => void
}

let worker: Worker | undefined
let nextId = 0
const pending = new Map<number, Pending>()

// A worker that failed to start (for example a browser without JSPI or OPFS)
// fails every pending command; the next command starts a new one.
const failAll = (error: Error): void => {
  worker?.terminate()
  worker = undefined
  for (const waiter of pending.values()) {
    waiter.reject(error)
  }
  pending.clear()
}

const telegramWorker = (): Worker => {
  if (worker !== undefined) {
    return worker
  }
  // Started from a `blob:` URL that imports the worker's script, so the
  // worker runs under the page's Content Security Policy: a worker from the
  // site's own URL would have none, and could open a socket to any host.
  // The policy lets it reach only Telegram's WebSocket hosts.
  const script = new URL(workerScript, location.href).href
  const started = new Worker(
    URL.createObjectURL(
      new Blob([`import ${JSON.stringify(script)}`], {
        type: 'text/javascript',
      }),
    ),
    { type: 'module', name: 'telegram' },
  )
  started.addEventListener('message', (event: MessageEvent<unknown>) => {
    const reply = event.data
    if (!isReply(reply)) {
      return
    }
    const waiter = pending.get(reply.id)
    pending.delete(reply.id)
    if (reply.ok) {
      waiter?.resolve(reply.value)
    } else {
      waiter?.reject(reply.error)
    }
  })
  started.addEventListener('error', () => {
    failAll(new Error('could not load TDLib'))
  })
  worker = started
  return started
}

/** One desktop-shell command, run by the Rust client in a worker. */
export const wasmInvoke = (
  command: string,
  args: Record<string, unknown> = {},
): Promise<unknown> =>
  new Promise((resolve, reject) => {
    nextId += 1
    const request: Request = { id: nextId, command, args: JSON.stringify(args) }
    pending.set(request.id, { resolve, reject })
    telegramWorker().postMessage(request)
  })
