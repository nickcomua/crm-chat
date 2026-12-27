/**
 * Whether a file sent as a plain file is a video, music or a GIF, and so plays
 * where it is: by what the sender's app called it, by its name, and, when
 * neither says, by its first bytes. Senders' apps are often wrong: a phone's
 * MOV comes as `application/octet-stream`, a recording without an extension.
 */
import type { ChatLine, Media } from './chatFace'

export type Playable = {
  readonly kind: 'video' | 'audio' | 'animation'
  readonly mime: string
}

const VIDEO: Record<string, string> = {
  mp4: 'video/mp4',
  m4v: 'video/mp4',
  mov: 'video/quicktime',
  qt: 'video/quicktime',
  webm: 'video/webm',
  mkv: 'video/x-matroska',
  avi: 'video/x-msvideo',
  '3gp': 'video/3gpp',
  '3g2': 'video/3gpp2',
  ts: 'video/mp2t',
  mts: 'video/mp2t',
  m2ts: 'video/mp2t',
  mpg: 'video/mpeg',
  mpeg: 'video/mpeg',
  vob: 'video/mpeg',
  wmv: 'video/x-ms-wmv',
  asf: 'video/x-ms-asf',
  flv: 'video/x-flv',
  ogv: 'video/ogg',
}

const AUDIO: Record<string, string> = {
  mp3: 'audio/mpeg',
  m4a: 'audio/mp4',
  m4b: 'audio/mp4',
  aac: 'audio/aac',
  ogg: 'audio/ogg',
  oga: 'audio/ogg',
  opus: 'audio/ogg',
  flac: 'audio/flac',
  wav: 'audio/wav',
  aif: 'audio/aiff',
  aiff: 'audio/aiff',
  aifc: 'audio/aiff',
  amr: 'audio/amr',
  wma: 'audio/x-ms-wma',
  weba: 'audio/webm',
  mka: 'audio/x-matroska',
}

// Lists of what to play, notes and the like, under a sound's or video's name.
const NOT_MEDIA =
  /^(?:audio|video)\/(?:x-)?(?:mpegurl|scpls|ms-wax|ms-wvx|midi?|vnd\.dlna\.mpeg-tts)$/

const extensionOf = (name: string): string =>
  /\.([a-z0-9]{1,5})$/i.exec(name.trim())?.[1]?.toLowerCase() ?? ''

const byName = (name: string): Playable | undefined => {
  const extension = extensionOf(name)
  const video = Object.hasOwn(VIDEO, extension) ? VIDEO[extension] : undefined
  const audio = Object.hasOwn(AUDIO, extension) ? AUDIO[extension] : undefined
  return video !== undefined
    ? { kind: 'video', mime: video }
    : audio !== undefined
      ? { kind: 'audio', mime: audio }
      : undefined
}

/**
 * What a file plays as, by its type and name. A type that names a sound or a
 * video is believed. So is one that names anything else (a `.ts` of
 * `text/plain` or `text/x-typescript` is a program), but for the types that
 * say nothing.
 */
export const playableAs = (file: {
  readonly name: string
  readonly mime: string
}): Playable | undefined => {
  const mime = file.mime.toLowerCase().split(';')[0]?.trim() ?? ''
  const named = byName(file.name)
  if (
    mime === 'image/gif' ||
    (saysNothing(mime) && extensionOf(file.name) === 'gif')
  ) {
    return { kind: 'animation', mime: 'image/gif' }
  }
  if (/^(?:audio|video)\//.test(mime)) {
    // `.ts` is a program's more often than a recording's: a system that goes
    // by the name says `video/mp2t` of both, and the first bytes tell.
    if (NOT_MEDIA.test(mime) || extensionOf(file.name) === 'ts') {
      return undefined
    }
    return { kind: mime.startsWith('video/') ? 'video' : 'audio', mime }
  }
  return saysNothing(mime) && extensionOf(file.name) !== 'ts'
    ? named
    : undefined
}

const saysNothing = (mime: string): boolean =>
  mime === '' ||
  mime === 'application/ogg' ||
  mime === 'application/mp4' ||
  /^(?:application|binary)\/(?:x-)?(?:octet-stream|binary|unknown|download)$/.test(
    mime,
  )

/** Whether only a file's first bytes can tell if it plays. */
export const mayPlay = (file: {
  readonly name: string
  readonly mime: string
}): boolean => {
  if (playableAs(file) !== undefined) {
    return false
  }
  const extension = extensionOf(file.name)
  const mime = file.mime.toLowerCase()
  return extension === 'ts'
    ? mime === 'video/mp2t' || saysNothing(mime)
    : saysNothing(mime) && !KNOWN_OTHER.has(extension)
}

// Files whose name says well enough that they do not play.
const KNOWN_OTHER = new Set(
  'pdf txt md csv json xml html htm zip rar 7z gz tar xz bz2 zst iso dmg apk exe msi deb rpm jar doc docx xls xlsx ppt pptx odt ods odp rtf epub ttf otf woff woff2 jpg jpeg png webp heic avif svg bmp tif tiff psd torrent sqlite db bin dat log ini toml yaml yml sh py js css c h cpp rs go java kt swift'.split(
    ' ',
  ),
)

/** How many of a file's first bytes `playableByBytes` looks at. */
export const HEAD_BYTES = 4096

const text = (bytes: Uint8Array, from: number, to: number): string =>
  String.fromCharCode(...bytes.subarray(from, to))

/** What a file plays as, by its first bytes. */
export const playableByBytes = (bytes: Uint8Array): Playable | undefined => {
  const video = (mime: string): Playable => ({ kind: 'video', mime })
  const audio = (mime: string): Playable => ({ kind: 'audio', mime })
  const at = (index: number) => bytes[index] ?? -1
  const start = text(bytes, 0, 4)
  if (text(bytes, 4, 8) === 'ftyp') {
    const brand = text(bytes, 8, 12)
    return /^(?:heic|heix|hevc|mif1|msf1|avif|avis)$/.test(brand)
      ? undefined
      : /^M4[AB] $/.test(brand)
        ? audio('audio/mp4')
        : /^3g/.test(brand)
          ? video('video/3gpp')
          : brand === 'qt  '
            ? video('video/quicktime')
            : video('video/mp4')
  }
  // An old QuickTime file begins with its index or its data.
  if (/^(?:moov|mdat|wide)$/.test(text(bytes, 4, 8))) {
    return video('video/quicktime')
  }
  if (start === '\x1a\x45\xdf\xa3') {
    const head = text(bytes, 0, 64)
    const webm = head.includes('webm')
    // Its tracks come soon after: one without a picture is a sound.
    const whole = String.fromCharCode(...bytes.subarray(0, HEAD_BYTES))
    const picture = /V_(?:VP|MPEG|AV1|MS|THEORA|QUICKTIME|UNCOMPRESSED)/.test(
      whole,
    )
    return !picture && /A_[A-Z]/.test(whole)
      ? audio(webm ? 'audio/webm' : 'audio/x-matroska')
      : video(webm ? 'video/webm' : 'video/x-matroska')
  }
  if (start === 'RIFF' || start === 'RF64') {
    const form = text(bytes, 8, 12)
    return form === 'AVI '
      ? video('video/x-msvideo')
      : form === 'WAVE'
        ? audio('audio/wav')
        : undefined
  }
  if (start === 'OggS') {
    return text(bytes, 0, 256).includes('theora')
      ? video('video/ogg')
      : audio('audio/ogg')
  }
  if (start === 'GIF8') {
    return { kind: 'animation', mime: 'image/gif' }
  }
  if (start === 'fLaC') {
    return audio('audio/flac')
  }
  if (start === 'FORM' && /^AIF[FC]$/.test(text(bytes, 8, 12))) {
    return audio('audio/aiff')
  }
  if (text(bytes, 0, 5) === '#!AMR') {
    return audio('audio/amr')
  }
  if (text(bytes, 0, 3) === 'FLV') {
    return video('video/x-flv')
  }
  // ASF: WMV and WMA alike; a video names its stream type in its header.
  if (start === '\x30\x26\xb2\x75') {
    return String.fromCharCode(...bytes).includes(
      '\xc0\xef\x19\xbc\x4d\x5b\xcf\x11\xa8\xfd\x00\x80\x5f\x5c\x44\x2b',
    )
      ? video('video/x-ms-wmv')
      : audio('audio/x-ms-wma')
  }
  if (start === '\x00\x00\x01\xba' || start === '\x00\x00\x01\xb3') {
    return video('video/mpeg')
  }
  // Packets of 188 bytes, each begun by the same byte.
  if (at(0) === 0x47 && at(188) === 0x47 && at(376) === 0x47) {
    return video('video/mp2t')
  }
  // The same with a time before each packet, as cameras write it.
  if (at(4) === 0x47 && at(196) === 0x47 && at(388) === 0x47) {
    return video('video/mp2t')
  }
  if (text(bytes, 0, 3) === 'ID3') {
    return audio('audio/mpeg')
  }
  if (at(0) === 0xff) {
    // ADTS has no layer; MPEG audio has one, and a rate that is no nonsense.
    if ((at(1) & 0xf6) === 0xf0) {
      return audio('audio/aac')
    }
    if (
      (at(1) & 0xe0) === 0xe0 &&
      // Layer I, which nobody uses, reads as the mark of UTF-16 text.
      at(1) !== 0xfe &&
      (at(1) & 0x06) !== 0 &&
      (at(1) & 0x18) !== 0x08 &&
      (at(2) & 0xf0) !== 0xf0 &&
      (at(2) & 0x0c) !== 0x0c
    ) {
      return audio('audio/mpeg')
    }
  }
  return undefined
}

/**
 * A message's media as it plays: a file that is a video or music has that
 * kind, and a type the players know. `seen` is what the first bytes said of
 * a file only they could tell of.
 */
export const asPlayed = (media: Media, seen?: Playable): Media => {
  if (media.kind !== 'document' || media.secret || media.destroyed === true) {
    return media
  }
  const as = playableAs(media) ?? seen
  return as === undefined ? media : { ...media, kind: as.kind, mime: as.mime }
}

/** A line with its media as it plays. */
export const lineAsPlayed = (line: ChatLine, seen?: Playable): ChatLine => {
  if (line.media === undefined) {
    return line
  }
  const media = asPlayed(line.media, seen)
  return media === line.media ? line : { ...line, media }
}
