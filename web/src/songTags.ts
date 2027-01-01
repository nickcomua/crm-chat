/**
 * A music file's title, artist, album and cover, from the tags inside it:
 * ID3 (MP3, also AAC and WAV with one in front), MP4 atoms (M4A), FLAC and
 * Ogg (Vorbis, Opus) comments. Only the parts that hold tags are read, a
 * slice at a time, so a long file is never in memory whole. Written from the
 * formats' public descriptions: id3.org's ID3v2.2/2.3/2.4, the QuickTime
 * File Format, RFC 9639 (FLAC), and Xiph's Vorbis comment and Ogg (RFC 3533).
 *
 * Nothing here fails: a file with no tags, or broken ones, has its name for
 * a title.
 */

/** What the tags say; '' for what they do not. */
export type SongTags = {
  readonly title: string
  readonly artist: string
  readonly album: string
  readonly cover?: Blob | undefined
  /** Whether the title is the tags' own, not made from the file's name. */
  readonly tagged: boolean
}

type Found = {
  title?: string
  artist?: string
  album?: string
  cover?: Blob
}

// Tags larger than this (cover included) are not read.
const MAX_TAG = 24 * 1024 * 1024

const bytesOf = async (
  file: Blob,
  start: number,
  length: number,
): Promise<Uint8Array<ArrayBuffer>> =>
  new Uint8Array(await file.slice(start, start + length).arrayBuffer())

const latin1 = (bytes: Uint8Array): string =>
  new TextDecoder('windows-1252').decode(bytes)
const utf8 = (bytes: Uint8Array): string => new TextDecoder().decode(bytes)
const ascii = (bytes: Uint8Array, start: number, length: number): string =>
  String.fromCharCode(...bytes.subarray(start, start + length))

const be32 = (bytes: Uint8Array, at: number): number =>
  ((bytes[at] ?? 0) * 0x1000000 +
    ((bytes[at + 1] ?? 0) << 16) +
    ((bytes[at + 2] ?? 0) << 8) +
    (bytes[at + 3] ?? 0)) >>>
  0
const be24 = (bytes: Uint8Array, at: number): number => be32(bytes, at) >>> 8
const le32 = (bytes: Uint8Array, at: number): number =>
  ((bytes[at + 3] ?? 0) * 0x1000000 +
    ((bytes[at + 2] ?? 0) << 16) +
    ((bytes[at + 1] ?? 0) << 8) +
    (bytes[at] ?? 0)) >>>
  0
// ID3's sizes keep each byte's top bit clear.
const syncsafe = (bytes: Uint8Array, at: number): number =>
  ((bytes[at] ?? 0) << 21) |
  ((bytes[at + 1] ?? 0) << 14) |
  ((bytes[at + 2] ?? 0) << 7) |
  (bytes[at + 3] ?? 0)

const imageBlob = (
  bytes: Uint8Array<ArrayBuffer>,
  mime: string,
): Blob | undefined =>
  bytes.length === 0
    ? undefined
    : new Blob([bytes], {
        type: /^image\/(jpeg|png|webp|gif)$/.test(mime) ? mime : 'image/jpeg',
      })

/** Sets a tag the first time it is found, trimmed. */
const put = (
  found: Found,
  key: 'title' | 'artist' | 'album',
  value: string,
): void => {
  const text = value.replace(/\0+/g, ' ').trim()
  if (found[key] === undefined && text !== '') {
    found[key] = text
  }
}

// ── ID3 ────────────────────────────────────────────────────────────────────

/** Text in one of ID3's four encodings, up to its end. */
const id3Text = (encoding: number, bytes: Uint8Array): string => {
  if (encoding === 1 || encoding === 2) {
    const little = bytes[0] === 0xff && bytes[1] === 0xfe
    const marked = little || (bytes[0] === 0xfe && bytes[1] === 0xff)
    return new TextDecoder(little ? 'utf-16le' : 'utf-16be').decode(
      marked ? bytes.subarray(2) : bytes,
    )
  }
  return encoding === 3 ? utf8(bytes) : latin1(bytes)
}

/** Where a text in `encoding` that starts at `from` ends, and what follows. */
const afterText = (
  encoding: number,
  bytes: Uint8Array,
  from: number,
): number => {
  if (encoding === 1 || encoding === 2) {
    for (let at = from; at + 1 < bytes.length; at += 2) {
      if (bytes[at] === 0 && bytes[at + 1] === 0) {
        return at + 2
      }
    }
    return bytes.length
  }
  const end = bytes.indexOf(0, from)
  return end < 0 ? bytes.length : end + 1
}

/** Undoes ID3's unsynchronisation: a zero put in after each 0xFF. */
const resynced = (bytes: Uint8Array<ArrayBuffer>): Uint8Array<ArrayBuffer> => {
  const out = new Uint8Array(bytes.length)
  let length = 0
  for (let at = 0; at < bytes.length; at += 1) {
    out[length] = bytes[at] ?? 0
    length += 1
    if (bytes[at] === 0xff && bytes[at + 1] === 0) {
      at += 1
    }
  }
  return out.slice(0, length)
}

const TEXT_FRAMES: Record<string, 'title' | 'artist' | 'album'> = {
  TT2: 'title',
  TIT2: 'title',
  TP1: 'artist',
  TPE1: 'artist',
  TAL: 'album',
  TALB: 'album',
}

const readFrame = (
  found: Found,
  id: string,
  frame: Uint8Array<ArrayBuffer>,
): void => {
  const encoding = frame[0] ?? 0
  const text = TEXT_FRAMES[id]
  if (text !== undefined) {
    put(found, text, id3Text(encoding, frame.subarray(1)))
    return
  }
  if ((id !== 'APIC' && id !== 'PIC') || found.cover !== undefined) {
    return
  }
  // The picture's type ("JPG" in ID3v2.2, else a media type), its use, a
  // description, then its bytes.
  const typeEnd = id === 'PIC' ? 4 : afterText(0, frame, 1)
  const type = ascii(frame, 1, id === 'PIC' ? 3 : typeEnd - 2).toLowerCase()
  const mime =
    type === 'jpg' ? 'image/jpeg' : type === 'png' ? 'image/png' : type
  const cover = imageBlob(
    frame.slice(afterText(encoding, frame, typeEnd + 1)),
    mime,
  )
  if (cover !== undefined) {
    found.cover = cover
  }
}

const readId3 = async (file: Blob, found: Found): Promise<void> => {
  const header = await bytesOf(file, 0, 10)
  if (header.length < 10 || ascii(header, 0, 3) !== 'ID3') {
    return
  }
  const version = header[3] ?? 0
  const flags = header[5] ?? 0
  const size = syncsafe(header, 6)
  if (version < 2 || version > 4 || size > MAX_TAG) {
    return
  }
  const raw = await bytesOf(file, 10, size)
  // ID3v2.4 marks it on each frame instead.
  const tag = (flags & 0x80) !== 0 && version < 4 ? resynced(raw) : raw
  let at = 0
  if ((flags & 0x40) !== 0 && version > 2) {
    at = version === 4 ? syncsafe(tag, 0) : be32(tag, 0) + 4
  }
  const head = version === 2 ? 6 : 10
  while (at + head <= tag.length) {
    const id = ascii(tag, at, version === 2 ? 3 : 4)
    if (!/^[A-Z0-9]+$/.test(id)) {
      return
    }
    const length =
      version === 2
        ? be24(tag, at + 3)
        : version === 4
          ? syncsafe(tag, at + 4)
          : be32(tag, at + 4)
    const marks = version === 2 ? 0 : (tag[at + 9] ?? 0)
    const start = at + head
    // Compressed or encrypted frames are passed over.
    const packed = version === 4 ? (marks & 0x0c) !== 0 : (marks & 0xc0) !== 0
    if (!packed && length > 0) {
      const body = tag.slice(
        start + (version === 4 && (marks & 1) !== 0 ? 4 : 0),
        start + length,
      )
      readFrame(
        found,
        id,
        version === 4 && (marks & 2) !== 0 ? resynced(body) : body,
      )
    }
    at = start + length
  }
}

/** The 128 bytes at an old MP3's end. */
const readId3v1 = async (file: Blob, found: Found): Promise<void> => {
  if (file.size < 128) {
    return
  }
  const tag = await bytesOf(file, file.size - 128, 128)
  if (ascii(tag, 0, 3) === 'TAG') {
    put(found, 'title', latin1(tag.subarray(3, 33)))
    put(found, 'artist', latin1(tag.subarray(33, 63)))
    put(found, 'album', latin1(tag.subarray(63, 93)))
  }
}

// ── Vorbis comments (FLAC, Ogg) ────────────────────────────────────────────

/** A FLAC picture block: its type, media type, description, size, bytes. */
const readPicture = (found: Found, block: Uint8Array<ArrayBuffer>): void => {
  const mimeLength = be32(block, 4)
  const mime = ascii(block, 8, Math.min(mimeLength, 64))
  const afterMime = 8 + mimeLength
  const data = afterMime + 4 + be32(block, afterMime) + 16
  const cover = imageBlob(
    block.slice(data + 4, data + 4 + be32(block, data)),
    mime,
  )
  if (cover !== undefined && found.cover === undefined) {
    found.cover = cover
  }
}

const readComments = (found: Found, bytes: Uint8Array): void => {
  let at = 4 + le32(bytes, 0)
  const count = le32(bytes, at)
  at += 4
  for (let index = 0; index < count && at + 4 <= bytes.length; index += 1) {
    const length = le32(bytes, at)
    const comment = utf8(bytes.subarray(at + 4, at + 4 + length))
    at += 4 + length
    const equals = comment.indexOf('=')
    const name = comment.slice(0, equals).toLowerCase()
    const value = comment.slice(equals + 1)
    if (name === 'title' || name === 'artist' || name === 'album') {
      put(found, name, value)
    } else if (name === 'metadata_block_picture') {
      readPicture(
        found,
        Uint8Array.from(atob(value.trim()), char => char.charCodeAt(0)),
      )
    }
  }
}

const readFlac = async (file: Blob, found: Found): Promise<void> => {
  let at = 4
  for (;;) {
    const header = await bytesOf(file, at, 4)
    if (header.length < 4) {
      return
    }
    const type = (header[0] ?? 0) & 0x7f
    const length = be24(header, 1)
    if (type === 4 || type === 6) {
      const block = await bytesOf(file, at + 4, length)
      if (type === 4) {
        readComments(found, block)
      } else {
        readPicture(found, block)
      }
    }
    if (((header[0] ?? 0) & 0x80) !== 0) {
      return
    }
    at += 4 + length
  }
}

/** The comments are an Ogg stream's second packet, over one page or more. */
const readOgg = async (file: Blob, found: Found): Promise<void> => {
  const parts: Array<Uint8Array> = []
  let packet = 0
  let at = 0
  let size = 0
  while (packet < 2 && size < MAX_TAG) {
    const header = await bytesOf(file, at, 27 + 255)
    if (header.length < 27 || ascii(header, 0, 4) !== 'OggS') {
      return
    }
    const segments = header.subarray(27, 27 + (header[26] ?? 0))
    const length = segments.reduce((sum, segment) => sum + segment, 0)
    const start = at + 27 + segments.length
    const page = await bytesOf(file, start, length)
    let from = 0
    for (const segment of segments) {
      if (packet === 1) {
        parts.push(page.subarray(from, from + segment))
        size += segment
      }
      from += segment
      // A segment shorter than 255 ends its packet.
      if (segment < 255) {
        packet += 1
      }
    }
    at = start + length
  }
  const comments = new Uint8Array(
    await new Blob(parts.map(part => new Uint8Array(part))).arrayBuffer(),
  )
  const skip = ascii(comments, 0, 8) === 'OpusTags' ? 8 : 7
  if (skip === 8 || ascii(comments, 1, 6) === 'vorbis') {
    readComments(found, comments.subarray(skip))
  }
}

// ── MP4 ────────────────────────────────────────────────────────────────────

type Atom = {
  readonly type: string
  readonly start: number
  readonly end: number
}

/** The atoms between two places in the file, their headers read one by one. */
const atomsIn = async (
  file: Blob,
  start: number,
  end: number,
): Promise<ReadonlyArray<Atom>> => {
  const atoms: Array<Atom> = []
  let at = start
  while (at + 8 <= end && atoms.length < 512) {
    const header = await bytesOf(file, at, 16)
    const short = be32(header, 0)
    const head = short === 1 ? 16 : 8
    const size =
      short === 0
        ? end - at
        : short === 1
          ? be32(header, 8) * 0x100000000 + be32(header, 12)
          : short
    if (size < head) {
      break
    }
    atoms.push({
      type: latin1(header.subarray(4, 8)),
      start: at + head,
      end: Math.min(end, at + size),
    })
    at += size
  }
  return atoms
}

const readMp4 = async (file: Blob, found: Found): Promise<void> => {
  let inside: Atom = { type: '', start: 0, end: file.size }
  for (const type of ['moov', 'udta', 'meta', 'ilst']) {
    const next = (await atomsIn(file, inside.start, inside.end)).find(
      atom => atom.type === type,
    )
    if (next === undefined) {
      return
    }
    // `meta` starts with four bytes of version and flags.
    inside = type === 'meta' ? { ...next, start: next.start + 4 } : next
  }
  const names: Record<string, 'title' | 'artist' | 'album'> = {
    '©nam': 'title',
    '©ART': 'artist',
    '©alb': 'album',
  }
  for (const item of await atomsIn(file, inside.start, inside.end)) {
    const name = names[item.type]
    if (
      (name === undefined && item.type !== 'covr') ||
      item.end - item.start > MAX_TAG
    ) {
      continue
    }
    const data = (await atomsIn(file, item.start, item.end)).find(
      atom => atom.type === 'data',
    )
    if (data === undefined) {
      continue
    }
    const bytes = await bytesOf(file, data.start, data.end - data.start)
    // Its type (14 is PNG), a locale, then the value.
    const value = bytes.slice(8)
    if (name !== undefined) {
      put(found, name, utf8(value))
    } else if (found.cover === undefined) {
      const cover = imageBlob(
        value,
        be24(bytes, 1) === 14 ? 'image/png' : 'image/jpeg',
      )
      if (cover !== undefined) {
        found.cover = cover
      }
    }
  }
}

// ── The file ───────────────────────────────────────────────────────────────

/** A file's name without its extension. */
export const titleFromName = (name: string): string =>
  name
    .replace(/\.[a-z0-9]{1,5}$/i, '')
    .replace(/_/g, ' ')
    .trim() || 'Audio'

/** Reads a music file's tags; its name stands in for a missing title. */
export const readTags = async (file: Blob, name: string): Promise<SongTags> => {
  const found: Found = {}
  try {
    const start = await bytesOf(file, 0, 12)
    if (ascii(start, 0, 3) === 'ID3') {
      await readId3(file, found)
    } else if (ascii(start, 0, 4) === 'fLaC') {
      await readFlac(file, found)
    } else if (ascii(start, 0, 4) === 'OggS') {
      await readOgg(file, found)
    } else if (ascii(start, 4, 4) === 'ftyp') {
      await readMp4(file, found)
    }
    if (found.title === undefined) {
      await readId3v1(file, found)
    }
  } catch {
    // Broken tags: what was read before them stands.
  }
  // "Artist - Title.mp3", the usual name of a file without tags.
  const plain = titleFromName(name)
  const dash = plain.indexOf(' - ')
  const guess =
    found.title === undefined && found.artist === undefined && dash > 0
      ? {
          artist: plain.slice(0, dash).trim(),
          title: plain.slice(dash + 3).trim(),
        }
      : { artist: '', title: plain }
  return {
    title: found.title ?? (guess.title === '' ? plain : guess.title),
    artist: found.artist ?? guess.artist,
    album: found.album ?? '',
    tagged: found.title !== undefined,
    ...(found.cover === undefined ? {} : { cover: found.cover }),
  }
}

// The extensions a shell may hand over without a media type.
const MUSIC: Record<string, string> = {
  mp3: 'audio/mpeg',
  m4a: 'audio/mp4',
  m4b: 'audio/mp4',
  aac: 'audio/aac',
  flac: 'audio/flac',
  ogg: 'audio/ogg',
  oga: 'audio/ogg',
  opus: 'audio/ogg',
  wav: 'audio/wav',
}

/** A music file's media type: its own, or by its extension; else ''. */
export const musicType = (file: {
  readonly name: string
  readonly type: string
}): string =>
  file.type.startsWith('audio/')
    ? file.type
    : file.type === '' || file.type === 'application/octet-stream'
      ? (MUSIC[file.name.split('.').at(-1)?.toLowerCase() ?? ''] ?? '')
      : ''

/** A cover as a JPEG at most `side` pixels wide and high. */
export const smallCover = async (
  cover: Blob,
  side: number,
): Promise<
  | { readonly blob: Blob; readonly width: number; readonly height: number }
  | undefined
> => {
  const url = URL.createObjectURL(cover)
  try {
    const image = new Image()
    image.src = url
    await image.decode()
    const scale = Math.min(
      1,
      side / Math.max(image.naturalWidth, image.naturalHeight, 1),
    )
    const width = Math.max(1, Math.round(image.naturalWidth * scale))
    const height = Math.max(1, Math.round(image.naturalHeight * scale))
    const canvas = document.createElement('canvas')
    canvas.width = width
    canvas.height = height
    canvas.getContext('2d')?.drawImage(image, 0, 0, width, height)
    const blob = await new Promise<Blob | null>(resolve =>
      canvas.toBlob(resolve, 'image/jpeg', 0.85),
    )
    return blob === null ? undefined : { blob, width, height }
  } catch {
    return undefined
  } finally {
    URL.revokeObjectURL(url)
  }
}
