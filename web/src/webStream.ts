/**
 * The page's side of the website's media worker (mediaWorker.ts): a video
 * plays while it downloads. Where the browser has no service worker, or the
 * network gives no pieces of a file, the page waits for the whole of it, as
 * before.
 */
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'

import {
  CLAIM,
  type PieceGiven,
  PieceWanted,
  streamAddress,
  streamedFile,
} from './mediaPieces'
import mediaWorkerUrl from './mediaWorker.ts?worker&url'

/** A piece of a file, from the account's network. */
export type GetPiece = (
  account: string,
  fileId: number,
  offset: number,
  length: number,
) => Promise<PieceGiven>

/** The worker takes the page over within this, or the video plays whole. */
const TAKEN_OVER_MS = 5_000

const siteBase = (): string =>
  new URL(import.meta.env.BASE_URL, location.origin).href

const decodeWanted = Schema.decodeUnknownOption(PieceWanted)

let listening = false
const listen = (get: GetPiece): void => {
  if (listening) {
    return
  }
  listening = true
  navigator.serviceWorker.addEventListener('message', event => {
    const wanted = Option.getOrUndefined(decodeWanted(event.data))
    const port = event.ports[0]
    if (wanted === undefined || port === undefined) {
      return
    }
    get(wanted.account, wanted.fileId, wanted.offset, wanted.length).then(
      piece => port.postMessage(piece, [piece.bytes]),
      () => port.postMessage(null),
    )
  })
  navigator.serviceWorker.startMessages()
}

/** Resolves once the media worker answers this page's requests. */
const takenOver = async (): Promise<boolean> => {
  const workers = navigator.serviceWorker
  if (workers.controller !== null) {
    return true
  }
  const registration = await workers.register(
    new URL(mediaWorkerUrl, location.href).href,
    {
      scope: siteBase(),
      type: import.meta.env.DEV ? 'module' : 'classic',
      updateViaCache: 'none',
    },
  )
  return new Promise(resolve => {
    const done = (taken: boolean) => {
      clearTimeout(timer)
      workers.removeEventListener('controllerchange', changed)
      resolve(taken)
    }
    const changed = () => done(true)
    const timer = setTimeout(
      () => done(workers.controller !== null),
      TAKEN_OVER_MS,
    )
    workers.addEventListener('controllerchange', changed)
    // One that runs already does not take over a page loaded past it (a
    // reload with Shift) by itself.
    registration.active?.postMessage(CLAIM)
  })
}

/** Where the file plays from as it comes; undefined when it cannot. */
export const webStreamUrl = async (
  account: string,
  fileId: number,
  mime: string,
  get: GetPiece,
): Promise<string | undefined> => {
  if (
    typeof navigator === 'undefined' ||
    !('serviceWorker' in navigator) ||
    streamedFile(
      siteBase(),
      streamAddress(siteBase(), account, fileId, mime),
    ) === undefined
  ) {
    return undefined
  }
  try {
    // The network says so first when it has no pieces.
    await get(account, fileId, 0, 1)
    listen(get)
    return (await takenOver())
      ? streamAddress(siteBase(), account, fileId, mime)
      : undefined
  } catch {
    return undefined
  }
}

/** The file such an address is of, to save the whole of it. */
export const fileOfStream = (url: string) => streamedFile(siteBase(), url)
