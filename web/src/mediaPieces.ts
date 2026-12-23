/**
 * What the site's page and its media worker (mediaWorker.ts) say to each
 * other, and how a player's request becomes a piece of a file. The website
 * has no server that could give a video as it downloads, so the worker
 * answers the player, with pieces the page gets from the network.
 */
import * as Schema from 'effect/Schema'

/** The files' addresses, under the site's base path. */
export const STREAM_DIR = 'stream/'

/** The most bytes of one answer; the player asks on from there. */
export const PIECE_BYTES = 512 * 1024

export const PieceWanted = Schema.Struct({
  type: Schema.Literal('crm:file-piece'),
  account: Schema.String,
  fileId: Schema.Number,
  offset: Schema.Number,
  length: Schema.Number,
})
export type PieceWanted = typeof PieceWanted.Type

export const PieceGiven = Schema.Struct({
  bytes: Schema.instanceOf(ArrayBuffer),
  total: Schema.Number,
})
export type PieceGiven = typeof PieceGiven.Type

/** The page asks an active worker to take it over. */
export const CLAIM = 'crm:claim'

/** Where a file plays from; `base` is the site's. */
export const streamAddress = (
  base: string,
  account: string,
  fileId: number,
  mime: string,
): string =>
  new URL(
    `${STREAM_DIR}${encodeURIComponent(`${account}/${fileId}/${mime}`)}`,
    base,
  ).href

/** The file of such an address; undefined for any other. */
export const streamedFile = (
  base: string,
  url: string,
):
  | { readonly account: string; readonly fileId: number; readonly mime: string }
  | undefined => {
  const start = new URL(STREAM_DIR, base).href
  if (!url.startsWith(start)) {
    return undefined
  }
  const match = /^([^/]+)\/(-?\d+)\/((?:video|audio)\/[\w.+-]+)$/.exec(
    decodeURIComponent(url.slice(start.length)),
  )
  const [, account, fileId, mime] = match ?? []
  return account === undefined || fileId === undefined || mime === undefined
    ? undefined
    : { account, fileId: Number(fileId), mime }
}

/** Which bytes a player asks for first: none for what is no such range. */
export const wantedBytes = (
  range: string | null,
): { readonly offset: number; readonly length: number } | undefined => {
  const match = /^bytes=(\d+)-(\d*)$/.exec(range?.trim() ?? '')
  if (match === null) {
    return undefined
  }
  const offset = Number(match[1])
  const last = match[2] === '' ? Infinity : Number(match[2])
  return last < offset
    ? undefined
    : { offset, length: Math.min(PIECE_BYTES, last - offset + 1) }
}

/** The answer to a player for the piece at `offset`. */
export const pieceResponse = (
  mime: string,
  offset: number,
  piece: PieceGiven | undefined,
): Response => {
  if (piece === undefined) {
    return new Response(null, { status: 404 })
  }
  const count = piece.bytes.byteLength
  if (count === 0) {
    return new Response(null, {
      status: offset >= piece.total ? 416 : 404,
      headers: { 'Content-Range': `bytes */${piece.total}` },
    })
  }
  return new Response(piece.bytes, {
    status: 206,
    headers: {
      'Content-Type': mime,
      'Content-Length': String(count),
      'Content-Range': `bytes ${offset}-${offset + count - 1}/${piece.total}`,
      'Accept-Ranges': 'bytes',
      'Cache-Control': 'no-store',
      'X-Content-Type-Options': 'nosniff',
    },
  })
}
