// The site's service worker for videos that play while they download
// (mediaPieces.ts). It answers only the addresses under stream/, and leaves
// every other request of the page to the browser.
//
// The Telegram client runs in the page's own worker, so the bytes come from
// the page that plays them. It is registered when a video is first played
// (webStream.ts); the push workers (pushWorker.ts) have narrower scopes.

import * as Option from 'effect/Option'
import * as Predicate from 'effect/Predicate'
import * as Schema from 'effect/Schema'

import {
  CLAIM,
  PieceGiven,
  type PieceWanted,
  pieceResponse,
  streamedFile,
  wantedBytes,
} from './mediaPieces'

// The few worker types used here; the project's lib is the DOM's.
type ExtendableEvent = Event & {
  waitUntil: (promise: Promise<unknown>) => void
}
type FetchEvent = ExtendableEvent & {
  readonly request: Request
  readonly clientId: string
  respondWith: (response: Promise<Response>) => void
}
type MessageFromPage = ExtendableEvent & { readonly data: unknown }
type PageClient = {
  postMessage: (message: unknown, transfer: Array<Transferable>) => void
}
type WorkerScope = {
  readonly registration: ServiceWorkerRegistration
  readonly clients: {
    get: (id: string) => Promise<PageClient | undefined>
    claim: () => Promise<void>
  }
  skipWaiting: () => Promise<void>
  addEventListener: (type: string, listener: (event: never) => void) => void
}

const isWorkerScope = (value: unknown): value is WorkerScope =>
  Predicate.hasProperty(value, 'registration') &&
  Predicate.hasProperty(value, 'clients')

const scope: unknown = globalThis
if (!isWorkerScope(scope)) {
  throw new Error('media-sw.js runs as a service worker only')
}
const worker = scope

/** Longer than the network waits for a piece (crates/telegram). */
const PIECE_WAIT_MS = 35_000

const decodePiece = Schema.decodeUnknownOption(PieceGiven)

const ask = (
  page: PageClient,
  wanted: PieceWanted,
): Promise<PieceGiven | undefined> =>
  new Promise(resolve => {
    const { port1, port2 } = new MessageChannel()
    const done = (piece: PieceGiven | undefined) => {
      clearTimeout(timer)
      port1.close()
      resolve(piece)
    }
    const timer = setTimeout(() => done(undefined), PIECE_WAIT_MS)
    port1.addEventListener('message', (event: MessageEvent<unknown>) => {
      done(Option.getOrUndefined(decodePiece(event.data)))
    })
    port1.start()
    page.postMessage(wanted, [port2])
  })

const answer = async (
  event: FetchEvent,
  file: NonNullable<ReturnType<typeof streamedFile>>,
): Promise<Response> => {
  const bytes = wantedBytes(event.request.headers.get('range'))
  if (bytes === undefined) {
    return new Response(null, { status: 416 })
  }
  const page = await worker.clients.get(event.clientId)
  if (page === undefined) {
    return new Response(null, { status: 404 })
  }
  const piece = await ask(page, {
    type: 'crm:file-piece',
    account: file.account,
    fileId: file.fileId,
    ...bytes,
  })
  return pieceResponse(file.mime, bytes.offset, piece)
}

worker.addEventListener('install', () => {
  void worker.skipWaiting()
})

worker.addEventListener('activate', (event: ExtendableEvent) => {
  event.waitUntil(worker.clients.claim())
})

worker.addEventListener('message', (event: MessageFromPage) => {
  if (event.data === CLAIM) {
    event.waitUntil(worker.clients.claim())
  }
})

worker.addEventListener('fetch', (event: FetchEvent) => {
  const file = streamedFile(worker.registration.scope, event.request.url)
  if (file !== undefined) {
    event.respondWith(answer(event, file))
  }
})
