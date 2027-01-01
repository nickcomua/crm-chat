// A picked file streamed to the account's client before it is sent.
//
// The file crosses to the client (Tauri commands in the desktop and Android
// apps, the wasm worker in the browser) one piece at a time, so the page
// never holds the whole file or its base64: in the Android app a 96 MB file
// sent in one command killed the WebView's renderer, and the app with it.
// The client writes the pieces in order to a part file
// (crates/telegram/src/parts.rs), and the send names the part instead of
// carrying the bytes.
//
// In the Linux app a piece goes as its bytes, Tauri's raw IPC. Elsewhere it is
// base64 inside a JSON command. Raw does not help on Android: the WebView
// cannot read a request's body, so Tauri posts every call through its
// JavaScript bridge as JSON, with bytes as an array of numbers (about 3.6
// characters a byte, base64 is 1.33).

import { t } from './words'

// `invoke` here is one account's (telegram.ts): command names come without
// their network, `upload_part`, and go to the account's network's client.
type Invoke = (
  command: string,
  args?: Record<string, unknown>,
) => Promise<unknown>

/** One piece as its bytes, where the shell takes them so (`rawPiece` in
 *  telegram.ts): `upload_part` without base64. */
export type SendPiece = (
  bytes: ArrayBuffer,
  offset: number,
  part: string | undefined,
) => Promise<unknown>

/** How much of a file one command carries: 2 MiB, under 3 MB of base64. */
export const PIECE_BYTES = 2 * 1024 * 1024

const unreadable = (): Error => new Error(t('The file could not be read.'))

const refused = (): Error =>
  new Error(t('Telegram could not complete the request.'))

/** A blob's bytes as base64, encoded by the browser itself. */
export const readBase64 = (blob: Blob): Promise<string> =>
  new Promise((resolve, reject) => {
    const reader = new FileReader()
    reader.onload = () => {
      const url = String(reader.result)
      resolve(url.slice(url.indexOf(',') + 1))
    }
    reader.onerror = () => reject(unreadable())
    reader.readAsDataURL(blob)
  })

const bytesOf = (blob: Blob): Promise<ArrayBuffer> =>
  blob.arrayBuffer().catch(() => Promise.reject(unreadable()))

// The file streaming now, if any: files stream one after another, so an
// album or a quick second send holds one piece in memory, not one per file.
let streaming: Promise<unknown> = Promise.resolve()

const inTurn = <A>(work: () => Promise<A>): Promise<A> => {
  const turn = streaming.then(work, work)
  streaming = turn.catch(() => undefined)
  return turn
}

/** Removes a streamed part that will not be sent. */
export const dropPart = (
  invoke: Invoke,
  id: string,
  part: string,
): Promise<void> =>
  invoke('upload_abort', { id, part }).then(
    () => undefined,
    () => undefined,
  )

/**
 * Streams a file to the client `pieceBytes` at a time and resolves to the
 * part's name, which the upload then names. A small file is one piece. When
 * a piece fails the part is removed and the error passed on.
 */
export const streamFile = (
  invoke: Invoke,
  id: string,
  file: Blob,
  pieceBytes: number = PIECE_BYTES,
  raw?: SendPiece,
): Promise<string> =>
  inTurn(async () => {
    let part: string | undefined
    try {
      for (
        let offset = 0;
        part === undefined || offset < file.size;
        offset += pieceBytes
      ) {
        const piece = file.slice(offset, offset + pieceBytes)
        const named =
          raw === undefined
            ? await invoke('upload_part', {
                id,
                ...(part === undefined ? {} : { part }),
                offset,
                data: await readBase64(piece),
              })
            : await raw(await bytesOf(piece), offset, part)
        if (typeof named !== 'string') {
          throw refused()
        }
        part = named
      }
      return part
    } catch (error) {
      if (part !== undefined) {
        await dropPart(invoke, id, part)
      }
      throw error
    }
  })

// The last send of each batch of files picked together.
const batches = new Map<string, Promise<unknown>>()

/**
 * Sends one file of a batch once the files before it are sent, so they
 * arrive in the order they were picked; the files are prepared meanwhile. A
 * file that fails holds up none after it. Called in the batch's order.
 */
export const inOrder = <A, B>(
  batch: string | undefined,
  prepared: Promise<A>,
  send: (prepared: A) => Promise<B>,
): Promise<B> => {
  if (batch === undefined) {
    return prepared.then(send)
  }
  const before = batches.get(batch) ?? Promise.resolve()
  const sent = Promise.all([prepared, before.catch(() => undefined)]).then(
    ([ready]) => send(ready),
  )
  // The next waits for this one, whatever became of it.
  const settled = sent.then(
    () => undefined,
    () => undefined,
  )
  batches.set(batch, settled)
  void settled.then(() => {
    if (batches.get(batch) === settled) {
      batches.delete(batch)
    }
  })
  return sent
}

/**
 * `work`'s result, or `fallback` once `ms` pass after `before` is over: a
 * slow media element never holds a message back for long.
 */
export const withinAfter = <A>(
  before: Promise<unknown>,
  ms: number,
  work: Promise<A>,
  fallback: A,
): Promise<A> => {
  const late = before
    .catch(() => undefined)
    .then(() => new Promise<A>(resolve => setTimeout(resolve, ms, fallback)))
  return Promise.race([work, late])
}
