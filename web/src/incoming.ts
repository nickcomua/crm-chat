/**
 * Files another app hands to this one: on Android shared (shareIn.ts) or
 * picked there (photoApps.ts), and read a part at a time (Incoming.kt); on
 * the desktop those the app was started with (desktop/src/opened.rs). A photo
 * may still be in Google's cloud and a video may be hundreds of megabytes,
 * so the page says how far it is and can stop, and nothing is ever in its
 * memory whole.
 */
import * as Effect from 'effect/Effect'
import * as Schema from 'effect/Schema'
import { Command } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { sizeLabel } from './chatFace'
import { type Incoming, IncomingFile } from './incomingSchema'
import { Message } from './message'
import { invoke } from './telegram'
import { t, tCount } from './words'

type H = Html.H<Message>

/** Calls the Android app; undefined where it has no such call. */
export const app = (name: string, ...args: ReadonlyArray<unknown>): unknown => {
  const bridge: unknown = Reflect.get(globalThis, 'CrmAndroid')
  if (typeof bridge !== 'object' || bridge === null) {
    return undefined
  }
  const call: unknown = Reflect.get(bridge, name)
  return typeof call === 'function'
    ? Reflect.apply(call, bridge, args)
    : undefined
}

export const incomingOf = (
  id: string,
  about: ReadonlyArray<IncomingFile>,
): Incoming => ({
  id,
  about,
  files: about.map(() => 'Waiting'),
  part: new Blob(),
  quiet: 0,
})

const bytesOf = (base64: string): Uint8Array<ArrayBuffer> => {
  const text = atob(base64)
  const bytes = new Uint8Array(text.length)
  for (let at = 0; at < text.length; at += 1) {
    bytes[at] = text.charCodeAt(at)
  }
  return bytes
}

/** Whether they are the desktop app's: files it was started with (opened.rs). */
const isOpened = (id: string): boolean => id.startsWith('opened-')

/** How long one look at a file lasts: then the page says how far it is. */
const LOOK_MS = 300
const LONGEST_PAUSE_MS = 100

const sleep = (ms: number) => new Promise(resolve => setTimeout(resolve, ms))

/** Reads on in one file, for a moment. */
export const ReadIncoming = Command.make(
  'ReadIncoming',
  {
    args: {
      id: Schema.String,
      index: Schema.Number,
      part: Schema.instanceOf(Blob),
      quiet: Schema.Number,
    },
  },
  ({ id, index, part, quiet }) =>
    Effect.promise(async () => {
      const started = Date.now()
      const opened = async (offset: number): Promise<ArrayBuffer | string> => {
        try {
          return Schema.decodeUnknownSync(Schema.instanceOf(ArrayBuffer))(
            await invoke('read_opened_file', { id, index, offset }),
          )
        } catch {
          return '!'
        }
      }
      // Blobs, which the browser keeps on the disk when they are many.
      const come: Array<Blob> = []
      const answer = (state: 'Coming' | 'Done' | 'Failed') =>
        Message.GotIncoming({
          id,
          index,
          state,
          part: come.length === 0 ? part : new Blob([part, ...come]),
          quiet: come.length === 0 ? quiet + Date.now() - started : 0,
        })
      let pause = 4
      while (Date.now() - started < LOOK_MS) {
        const next = isOpened(id)
          ? await opened(come.reduce((sum, { size }) => sum + size, part.size))
          : app('readIncoming', id, index)
        if (next instanceof ArrayBuffer) {
          if (next.byteLength === 0) {
            return answer('Done')
          }
          come.push(new Blob([next]))
          continue
        }
        if (typeof next !== 'string' || next === '!') {
          return answer('Failed')
        }
        if (next === '') {
          return answer('Done')
        }
        if (next === '.') {
          await sleep(pause)
          pause = Math.min(LONGEST_PAUSE_MS, 2 * pause)
        } else {
          come.push(new Blob([bytesOf(next)]))
          pause = 4
          // The page goes on drawing between the parts.
          await sleep(0)
        }
      }
      return answer('Coming')
    }),
)

/** The command that reads on; none when there is nothing left to read. */
export const readOn = (incoming: Incoming) => {
  const index = incoming.files.indexOf('Waiting')
  return index < 0
    ? []
    : [
        ReadIncoming.make({
          id: incoming.id,
          index,
          part: incoming.part,
          quiet: incoming.quiet,
        }),
      ]
}

const ENDINGS: Readonly<Record<string, string>> = {
  'image/jpeg': 'jpg',
  'image/svg+xml': 'svg',
  'video/quicktime': 'mov',
  'video/3gpp': '3gp',
  'video/x-matroska': 'mkv',
  'audio/mpeg': 'mp3',
  'audio/mp4': 'm4a',
  'text/plain': 'txt',
  'text/x-vcard': 'vcf',
  'text/vcard': 'vcf',
}

// By a name's ending, where nobody says what a file is.
const TYPES: Readonly<Record<string, string>> = {
  jpg: 'image/jpeg',
  jpeg: 'image/jpeg',
  png: 'image/png',
  gif: 'image/gif',
  webp: 'image/webp',
  heic: 'image/heic',
  avif: 'image/avif',
  bmp: 'image/bmp',
  svg: 'image/svg+xml',
  mp4: 'video/mp4',
  m4v: 'video/mp4',
  webm: 'video/webm',
  mov: 'video/quicktime',
  mkv: 'video/x-matroska',
  '3gp': 'video/3gpp',
  mp3: 'audio/mpeg',
  m4a: 'audio/mp4',
  ogg: 'audio/ogg',
  opus: 'audio/ogg',
  flac: 'audio/flac',
  wav: 'audio/wav',
  pdf: 'application/pdf',
  txt: 'text/plain',
  vcf: 'text/vcard',
}

/** What a file is: by the other app's word, or by its name. */
export const typeOf = ({ name, mime }: IncomingFile): string =>
  mime === '' || mime === 'application/octet-stream' || mime.includes('*')
    ? (TYPES[/\.([^.]+)$/u.exec(name)?.[1]?.toLowerCase() ?? ''] ??
      'application/octet-stream')
    : mime

/** A file's name, made of its type where the other app gives none. */
export const nameOf = ({ name, mime }: IncomingFile, index: number): string => {
  if (name.trim() !== '') {
    return name
  }
  const [kind = '', rest = ''] = mime.split('/')
  const ending = ENDINGS[mime] ?? (/^[a-z0-9]{2,5}$/u.test(rest) ? rest : '')
  const word = ['image', 'video', 'audio'].includes(kind) ? kind : 'file'
  return `${word}-${index + 1}${ending === '' ? '' : `.${ending}`}`
}

/** With what a look at a file brought. */
export const cameIn = (
  incoming: Incoming,
  {
    index,
    state,
    part,
    quiet,
  }: {
    readonly index: number
    readonly state: 'Coming' | 'Done' | 'Failed'
    readonly part: Blob
    readonly quiet: number
  },
): Incoming => {
  const about = incoming.about[index]
  if (incoming.files[index] !== 'Waiting' || about === undefined) {
    return incoming
  }
  if (state === 'Coming') {
    return { ...incoming, part, quiet }
  }
  const file =
    state === 'Failed'
      ? 'Failed'
      : new File([part], nameOf(about, index), { type: typeOf(about) })
  return {
    ...incoming,
    files: incoming.files.map((known, at) => (at === index ? file : known)),
    part: new Blob(),
    quiet: 0,
  }
}

export const isReading = ({ files }: Incoming): boolean =>
  files.includes('Waiting')

export const filesRead = ({ files }: Incoming): ReadonlyArray<File> =>
  files.filter(file => file instanceof File)

export const failedCount = ({ files }: Incoming): number =>
  files.filter(file => file === 'Failed').length

/** The files that could not be read are read once more. */
export const readAgain = (incoming: Incoming): Incoming => ({
  ...incoming,
  files: incoming.files.map(file => (file === 'Failed' ? 'Waiting' : file)),
})

export const filesLine = (count: number): string =>
  tCount(count, '{count} file', '{count} files')

// From here on a file is said to be slow: most come within a second.
const SLOW_MS = 10_000

/** How far reading is, in words and as a bar. */
export const incomingProgress = (incoming: Incoming, h: H) => {
  if (!isReading(incoming)) {
    return null
  }
  const done = filesRead(incoming).reduce((sum, file) => sum + file.size, 0)
  const come = done + incoming.part.size
  const known = incoming.about.every(({ size }) => size !== undefined)
  const total = incoming.about.reduce((sum, { size }) => sum + (size ?? 0), 0)
  const percent =
    known && total > 0 ? Math.min(99, Math.floor((100 * come) / total)) : -1
  const label = t('Getting {files}…', {
    files: filesLine(incoming.about.length),
  })
  return h.div
    .key('incoming')
    .class('flex flex-col gap-1 px-1 py-1 text-[13px] text-tg-muted')
    .children(
      h.p
        .class('m-0')
        .attr('role', 'status')
        .children(
          percent >= 0
            ? `${label} ${percent}%`
            : come > 0
              ? `${label} ${sizeLabel(come)}`
              : label,
        ),
      h.div
        .class('h-1 overflow-hidden rounded-full bg-tg-hover')
        .attrs({
          role: 'progressbar',
          'aria-label': label,
          'aria-valuemin': '0',
          'aria-valuemax': '100',
          ...(percent < 0 ? {} : { 'aria-valuenow': String(percent) }),
        })
        .children(
          h.div
            .class(
              `h-full bg-tg-primary ${percent < 0 ? 'w-1/3 animate-pulse' : ''}`,
            )
            .attrs(percent < 0 ? {} : { style: `width:${percent}%` }),
        ),
      incoming.quiet >= SLOW_MS
        ? h.p
            .key('slow')
            .class('m-0')
            .children(
              t(
                'It takes long: the file may have to come from the internet first.',
              ),
            )
        : null,
    )
}
